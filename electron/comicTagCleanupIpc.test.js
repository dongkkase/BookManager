import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { EventEmitter } from 'node:events';
import test from 'node:test';
import { registerComicTagCleanupIpc } from './comicTagCleanup/ipc.js';
import { replaceZipEntry } from './core/zipArchive.js';
import { planCleanup, tagKey } from './comicTagCleanup/model.js';
import { inspectComicTags, runCleanup } from './comicTagCleanup/core.js';

const sender = id => Object.assign(new EventEmitter(), { id, isDestroyed: () => false, send() {} });

test('real worker requires a registered scope, owner preview and one-use plan before writing', async t => {
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'tag-cleanup-ipc-')));
    t.after(() => fs.rm(directory, { recursive: true, force: true }));
    const filePath = path.join(directory, 'book.cbz');
    await fs.writeFile(filePath, Buffer.alloc(0));
    await replaceZipEntry(filePath, 'ComicInfo.xml', '<ComicInfo><Genre>Remove, Keep</Genre><Tags>Keep</Tags></ComicInfo>');
    await replaceZipEntry(filePath, 'page.png', 'page bytes');
    const before = await fs.readFile(filePath);
    let handler;
    let libraries = [directory];
    const service = registerComicTagCleanupIpc({ ipcMain: { handle: (_channel, fn) => { handler = fn; } }, getLibraries: () => libraries, getDbPath: () => null });
    t.after(() => service.dispose());
    const owner = { sender: sender(1) };
    const other = { sender: sender(2) };
    const call = (action, values = {}, event = owner) => handler(event, { action, operationId: 'test', ...values });
    assert.equal((await call('apply', { previewId: 'forged' })).code, 'TAG_RESCAN_REQUIRED');
    assert.equal((await call('scan', { roots: [os.tmpdir()] })).code, 'TAG_INVALID_SCOPE');
    const scan = await call('scan', { roots: [directory] });
    assert.equal(scan.fileCount, 1);
    assert.equal(scan.files, undefined);
    assert.deepEqual(await fs.readFile(filePath), before);
    assert.equal((await call('preview', { selectedIds: [tagKey('Tags', 'Nonexistent')] })).code, 'TAG_INVALID_PLAN');
    const preview = await call('preview', { selectedIds: [tagKey('Genre', 'Remove')] });
    assert.equal(preview.count, 1);
    assert.equal(preview.targets, undefined);
    assert.equal(preview.samples[0].after.Genre, 'Keep');
    assert.equal((await call('apply', { previewId: preview.id }, other)).code, 'TAG_RESCAN_REQUIRED');
    assert.equal((await call('apply', { previewId: 'other' })).code, 'TAG_PREVIEW_REQUIRED');
    libraries = [];
    assert.equal((await call('apply', { previewId: preview.id })).code, 'TAG_RESCAN_REQUIRED');
    libraries = [directory];
    const result = await call('apply', { previewId: preview.id, backup: false });
    assert.equal(result.results[0].status, 'saved', JSON.stringify(result));
    assert.deepEqual(await fs.readFile(result.results[0].backupPath), before);
    assert.equal((await call('apply', { previewId: preview.id })).code, 'TAG_RESCAN_REQUIRED');
    const rescan = await call('scan', { roots: [directory] });
    assert.equal(rescan.scanned, 1);
    assert.ok(!rescan.tags.some(tag => tag.id === tagKey('Genre', 'Remove')));
    owner.sender.emit('did-navigate');
    assert.equal((await call('preview', { selectedIds: [tagKey('Genre', 'Keep')] })).code, 'TAG_RESCAN_REQUIRED');
});

test('backup choice is validated and fixed in the latest preview before the real worker writes', async t => {
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'tag-backup-choice-ipc-')));
    t.after(() => fs.rm(directory, { recursive: true, force: true }));
    const filePath = path.join(directory, 'book.cbz');
    await fs.writeFile(filePath, Buffer.alloc(0));
    await replaceZipEntry(filePath, 'ComicInfo.xml', '<ComicInfo><Genre>Remove, Keep</Genre></ComicInfo>');
    let handler;
    const service = registerComicTagCleanupIpc({ ipcMain: { handle: (_channel, fn) => { handler = fn; } }, getLibraries: () => [], getDbPath: () => null });
    t.after(() => service.dispose());
    const owner = { sender: sender(1) };
    const call = (action, values = {}) => handler(owner, { action, ...values });
    assert.equal((await call('scan', { paths: [filePath] })).fileCount, 1);
    const selectedIds = [tagKey('Genre', 'Remove')];
    const first = await call('preview', { selectedIds });
    assert.equal(first.backup, true);
    for (const backup of ['false', null, 0]) assert.equal((await call('preview', { selectedIds, backup })).code, 'TAG_INVALID_PLAN');
    assert.equal((await call('apply', { previewId: first.id })).code, 'TAG_PREVIEW_REQUIRED');
    const preview = await call('preview', { selectedIds, backup: false });
    assert.equal(preview.backup, false);
    assert.equal(preview.backupBytes, 0);
    assert.ok(preview.temporaryBytes > 0);
    assert.equal((await call('apply', { previewId: first.id })).code, 'TAG_PREVIEW_REQUIRED');
    const result = await call('apply', { previewId: preview.id, backup: true });
    assert.equal(result.results[0].status, 'saved', JSON.stringify(result));
    assert.equal(result.results[0].backup, false);
    assert.equal(result.results[0].backupPath, undefined);
    await assert.rejects(fs.stat(path.join(directory, 'bak')), { code: 'ENOENT' });
    assert.equal((await inspectComicTags(filePath)).fields.Genre, 'Keep');
});

test('only the owner can cancel and simultaneous scans/writes are rejected', async t => {
    let handler;
    let worker;
    const messages = [];
    const service = registerComicTagCleanupIpc({ ipcMain: { handle: (_channel, fn) => { handler = fn; } },
        getLibraries: () => ['/library'], getDbPath: () => null,
        createWorker: () => {
            worker = Object.assign(new EventEmitter(), { postMessage: message => messages.push(message) });
            return worker;
        },
    });
    t.after(() => service.dispose());
    const owner = { sender: sender(1) };
    const other = { sender: sender(2) };
    const scan = handler(owner, { action: 'scan', roots: ['/library'] });
    assert.equal((await handler(other, { action: 'cancel' })).cancelled, false);
    assert.equal((await handler(other, { action: 'scan', roots: ['/library'] })).code, 'TAG_BUSY');
    assert.equal((await handler(owner, { action: 'cancel' })).cancelled, true);
    assert.deepEqual(messages, [{ type: 'cancel' }]);
    worker.emit('message', { type: 'error', error: { code: 'TASK_CANCELLED', error: 'cancelled' } });
    assert.equal((await scan).code, 'TASK_CANCELLED');
});

test('explicit context paths authorize a subfolder or individual file without expanding to the whole library', async t => {
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'tag-cleanup-paths-ipc-')));
    t.after(() => fs.rm(directory, { recursive: true, force: true }));
    const folder = path.join(directory, 'series');
    await fs.mkdir(folder);
    const selected = path.join(folder, 'selected.cbz');
    const unselected = path.join(directory, 'unselected.cbz');
    for (const filePath of [selected, unselected]) {
        await fs.writeFile(filePath, Buffer.alloc(0));
        await replaceZipEntry(filePath, 'ComicInfo.xml', '<ComicInfo><Genre>Remove, Keep</Genre></ComicInfo>');
    }
    const before = await fs.readFile(unselected);
    let handler;
    const service = registerComicTagCleanupIpc({ ipcMain: { handle: (_channel, fn) => { handler = fn; } },
        getLibraries: () => [directory], getDbPath: () => null });
    t.after(() => service.dispose());
    const owner = { sender: sender(1) };
    const call = (action, values = {}) => handler(owner, { action, ...values });
    assert.equal((await call('scan', { paths: ['relative/folder'] })).code, 'TAG_INVALID_SCOPE');
    assert.equal((await call('scan', { paths: [null] })).code, 'TAG_INVALID_SCOPE');
    assert.equal((await call('scan', { paths: null, roots: [directory] })).code, 'TAG_INVALID_SCOPE');
    assert.equal((await call('scan', { paths: [folder, selected, selected] })).fileCount, 1);
    assert.equal((await call('scan', { paths: [selected] })).fileCount, 1);
    const preview = await call('preview', { selectedIds: [tagKey('Genre', 'Remove')] });
    assert.equal(preview.count, 1);
    assert.equal(preview.samples[0].path, selected);
    const result = await call('apply', { previewId: preview.id });
    assert.equal(result.results[0].status, 'saved');
    assert.deepEqual(await fs.readFile(unselected), before);
});

test('explicit folders work without registered libraries and preserve unrelated files and original backups', async t => {
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'tag-cleanup-unregistered-ipc-')));
    t.after(() => fs.rm(directory, { recursive: true, force: true }));
    const registered = path.join(directory, 'registered');
    await fs.mkdir(registered);
    const folders = ['GON (곤)', '#진상을 말씀드립니다', '(작가)CLAMP'].map(name => path.join(directory, name));
    const selected = [];
    for (const folder of folders) {
        await fs.mkdir(folder);
        selected.push(path.join(folder, 'book.cbz'));
    }
    const unselected = path.join(registered, 'unselected.cbz');
    const originals = new Map();
    for (const filePath of [...selected, unselected]) {
        await fs.writeFile(filePath, Buffer.alloc(0));
        await replaceZipEntry(filePath, 'ComicInfo.xml', '<ComicInfo><Genre>Remove, Keep</Genre><Tags>Keep</Tags></ComicInfo>');
        await replaceZipEntry(filePath, 'page.png', 'page bytes');
        originals.set(filePath, await fs.readFile(filePath));
    }
    let handler;
    let libraries = [];
    const service = registerComicTagCleanupIpc({ ipcMain: { handle: (_channel, fn) => { handler = fn; } },
        getLibraries: () => libraries, getDbPath: () => null });
    t.after(() => service.dispose());
    const owner = { sender: sender(1) };
    const call = (action, values = {}) => handler(owner, { action, ...values });
    assert.equal((await call('scan', { roots: folders })).code, 'TAG_INVALID_SCOPE');
    const scan = await call('scan', { paths: [...folders, selected[0]] });
    assert.equal(scan.fileCount, selected.length, JSON.stringify(scan));
    assert.equal(scan.issueCount, 0);
    for (const filePath of selected) assert.deepEqual(await fs.readFile(filePath), originals.get(filePath));
    libraries = [registered];
    const preview = await call('preview', { selectedIds: [tagKey('Genre', 'Remove')] });
    assert.equal(preview.count, selected.length);
    libraries = [];
    const result = await call('apply', { previewId: preview.id });
    assert.equal(result.results.length, selected.length, JSON.stringify(result));
    for (const item of result.results) {
        assert.equal(item.status, 'saved', JSON.stringify(item));
        assert.ok(selected.includes(item.path));
        assert.deepEqual(await fs.readFile(item.backupPath), originals.get(item.path));
        assert.deepEqual((await inspectComicTags(item.path)).fields, { Genre: 'Keep', Tags: 'Keep' });
    }
    assert.deepEqual(await fs.readFile(unselected), originals.get(unselected));
    const rescan = await call('scan', { paths: folders });
    assert.equal(rescan.fileCount, selected.length);
    assert.ok(!rescan.tags.some(tag => tag.id === tagKey('Genre', 'Remove')));
    assert.equal((await call('scan', { paths: [selected[0]] })).fileCount, 1);
});

test('recovery uses only the application journal directory, works offline and invalidates old previews', async t => {
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'tag-cleanup-recovery-ipc-')));
    t.after(() => fs.rm(directory, { recursive: true, force: true }));
    const library = path.join(directory, 'library');
    const recoveryDirectory = path.join(directory, 'recovery');
    await fs.mkdir(library);
    const filePath = path.join(library, 'book.cbz');
    await fs.writeFile(filePath, Buffer.alloc(0));
    await replaceZipEntry(filePath, 'ComicInfo.xml', '<ComicInfo><Genre>Remove, Keep</Genre></ComicInfo>');
    const original = await fs.readFile(filePath);
    const files = [await inspectComicTags(filePath)];
    let handler;
    const service = registerComicTagCleanupIpc({ ipcMain: { handle: (_channel, fn) => { handler = fn; } },
        getLibraries: () => [library], getDbPath: () => null, getRecoveryDirectory: () => recoveryDirectory });
    t.after(() => service.dispose());
    const owner = { sender: sender(1) };
    const call = (action, values = {}) => handler(owner, { action, operationId: 'recovery-test', ...values });
    assert.equal((await call('scan', { roots: [library] })).fileCount, 1);
    const preview = await call('preview', { selectedIds: [tagKey('Genre', 'Remove')] });
    await runCleanup(planCleanup(files, [tagKey('Genre', 'Remove')]).targets, { recoveryDirectory,
        appendFile: async () => { throw Object.assign(new Error('locked'), { code: 'EPERM' }); } });
    const offline = path.join(directory, 'offline');
    await fs.rename(library, offline);
    const pending = await call('recovery', { recoveryDirectory: path.join(directory, 'renderer-forged') });
    assert.equal(pending.recoveryCount, 1);
    assert.equal(pending.recoveryRecords[0].path, filePath);
    assert.equal((await call('resolveRecovery', { recoveryId: '../../outside' })).code, 'TAG_INVALID_REQUEST');
    assert.equal((await call('resolveRecovery', { recoveryId: pending.recoveryRecords[0].id })).code, 'ENOENT');
    assert.equal((await call('apply', { previewId: preview.id })).code, 'TAG_RESCAN_REQUIRED');
    await fs.rename(offline, library);
    assert.equal((await call('scan', { roots: [library] })).fileCount, 0);
    const resolved = await call('resolveRecovery', { recoveryId: pending.recoveryRecords[0].id });
    assert.equal(resolved.state, 'original');
    assert.deepEqual(await fs.readFile(filePath), original);
    assert.equal((await call('recovery')).recoveryCount, 0);
    assert.equal((await call('scan', { roots: [library] })).fileCount, 1);
});
