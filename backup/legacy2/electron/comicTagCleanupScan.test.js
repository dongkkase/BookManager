import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { crc32, listZipEntries } from './core/zipArchive.js';
import { inspectComicTags, scanComicTags, runCleanup } from './comicTagCleanup/core.js';
import { planCleanup, tagKey } from './comicTagCleanup/model.js';
import { containsPath, librariesForPaths, validateScanPaths } from './comicTagCleanup/scope.js';

function comic(pages = 300) {
    const entries = [{ name: 'nested/ComicInfo.xml', data: Buffer.from('<ComicInfo><Genre>Remove, Keep</Genre><Tags>Tag</Tags></ComicInfo>') },
        ...Array.from({ length: pages }, (_, index) => ({ name: `pages/${index}.jpg`, data: Buffer.alloc(1024, index % 251) }))];
    let offset = 0;
    const locals = [];
    const records = [];
    for (const { name, data } of entries) {
        const nameBytes = Buffer.from(name);
        const local = Buffer.alloc(30);
        local.writeUInt32LE(0x04034b50);
        local.writeUInt16LE(20, 4);
        local.writeUInt16LE(0x800, 6);
        local.writeUInt32LE(crc32(data), 14);
        local.writeUInt32LE(data.length, 18);
        local.writeUInt32LE(data.length, 22);
        local.writeUInt16LE(nameBytes.length, 26);
        const central = Buffer.alloc(46);
        central.writeUInt32LE(0x02014b50);
        central.writeUInt16LE(20, 4);
        local.copy(central, 6, 4, 28);
        central.writeUInt32LE(offset, 42);
        locals.push(local, nameBytes, data);
        records.push(central, nameBytes);
        offset += local.length + nameBytes.length + data.length;
    }
    const central = Buffer.concat(records);
    const end = Buffer.alloc(22);
    end.writeUInt32LE(0x06054b50);
    end.writeUInt16LE(entries.length, 8);
    end.writeUInt16LE(entries.length, 10);
    end.writeUInt32LE(central.length, 12);
    end.writeUInt32LE(offset, 16);
    return Buffer.concat([...locals, central, end]);
}

async function fixture(t, count = 1) {
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'tag-scan-test-')));
    t.after(() => fs.rm(directory, { recursive: true, force: true }));
    const bytes = comic();
    const paths = Array.from({ length: count }, (_, index) => path.join(directory, `${index}.cbz`));
    for (const filePath of paths) await fs.writeFile(filePath, bytes);
    return { directory, paths, bytes };
}

test('metadata listing keeps the same snapshot while avoiding per-image file reads', async t => {
    const { directory, paths } = await fixture(t);
    const open = fs.open.bind(fs);
    let reads = 0;
    t.mock.method(fs, 'open', async (...args) => {
        const handle = await open(...args);
        const read = handle.read.bind(handle);
        t.mock.method(handle, 'read', (...args) => { reads += 1; return read(...args); });
        return handle;
    });
    const full = await inspectComicTags(paths[0]);
    const fullReads = reads;
    reads = 0;
    const scan = await scanComicTags([directory]);
    assert.deepEqual(scan.files, [full]);
    assert.ok(reads <= 10 && reads < fullReads / 50, `${reads} listing reads vs ${fullReads} full reads`);
    t.diagnostic(`300-page fixture: ${fullReads} full-inspection reads -> ${reads} metadata-listing reads`);
});

test('metadata listing and saving leave unrelated image headers untouched', async t => {
    const { directory, paths, bytes } = await fixture(t);
    const image = listZipEntries(bytes).find(entry => entry.name === 'pages/0.jpg');
    bytes.writeUInt32LE(0, image.localHeaderOffset);
    await fs.writeFile(paths[0], bytes);
    const scan = await scanComicTags(paths);
    assert.equal(scan.files.length, 1);
    const result = await runCleanup(planCleanup(scan.files, [tagKey('Genre', 'Remove')]).targets);
    assert.equal(result.results[0].status, 'saved');
    assert.deepEqual((await fs.readFile(paths[0])).subarray(0, bytes.length), bytes);
    assert.deepEqual(await fs.readFile(result.results[0].backupPath), bytes);
});

test('mixed folder/file inputs inspect only selected CBZ files once and reject paths outside the real library', async t => {
    const { directory, paths } = await fixture(t, 3);
    const folder = path.join(directory, 'series');
    await fs.mkdir(folder);
    const child = path.join(folder, 'child.cbz');
    await fs.rename(paths[1], child);
    const scan = await scanComicTags([folder, child, paths[0], folder], { libraries: [directory] });
    assert.equal(scan.scanned, 2);
    assert.equal(scan.files.length, 2);
    assert.ok(!scan.files.some(file => file.path === paths[2]));
    const outside = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'tag-scan-outside-')));
    t.after(() => fs.rm(outside, { recursive: true, force: true }));
    await fs.copyFile(paths[0], path.join(outside, 'outside.cbz'));
    const link = path.join(directory, 'escape');
    await fs.symlink(outside, link);
    const unsafe = await scanComicTags([path.join(link, 'outside.cbz')], { libraries: [directory] });
    assert.equal(unsafe.files.length, 0);
    assert.equal(unsafe.issues[0].code, 'TAG_INVALID_SCOPE');
    const backup = path.join(directory, 'bak');
    await fs.mkdir(backup);
    await fs.copyFile(paths[0], path.join(backup, 'copy.cbz'));
    assert.equal((await scanComicTags([backup], { libraries: [directory] })).files.length, 0);
});

test('explicit paths cannot include backups, hidden entries or linked files when no libraries are registered', async t => {
    const { directory, paths, bytes } = await fixture(t);
    const excluded = [];
    for (const name of ['bak', '.hidden']) {
        const folder = path.join(directory, name);
        const filePath = path.join(folder, 'copy.cbz');
        await fs.mkdir(folder);
        await fs.writeFile(filePath, bytes);
        excluded.push(folder, filePath);
    }
    const link = path.join(directory, 'linked.cbz');
    await fs.symlink(paths[0], link);
    excluded.push(link);
    const scan = await scanComicTags([...paths, ...excluded]);
    assert.deepEqual(scan.files.map(file => file.path), paths);
    assert.equal(scan.issueCount, excluded.length);
    assert.ok(scan.issues.every(issue => issue.code === 'TAG_UNSAFE_PATH'));
    for (const filePath of [paths[0], ...excluded.filter(filePath => filePath.endsWith('.cbz'))]) {
        assert.deepEqual(await fs.readFile(filePath), bytes);
    }
});

for (const cancel of [false, true]) {
    test(`inspection uses at most two active files and closes them after ${cancel ? 'cancellation' : 'completion'}`, async t => {
        const { directory } = await fixture(t, 6);
        const open = fs.open.bind(fs);
        const active = new Map();
        let peak = 0;
        let cancelled = false;
        t.mock.method(fs, 'open', async (filePath, ...args) => {
            const handle = await open(filePath, ...args);
            const close = handle.close.bind(handle);
            const read = handle.read.bind(handle);
            active.set(filePath, (active.get(filePath) || 0) + 1);
            peak = Math.max(peak, active.size);
            t.mock.method(handle, 'read', async (...args) => {
                await new Promise(resolve => setTimeout(resolve, 2));
                return read(...args);
            });
            t.mock.method(handle, 'close', async () => {
                await close();
                const remaining = active.get(filePath) - 1;
                if (remaining) active.set(filePath, remaining);
                else active.delete(filePath);
            });
            return handle;
        });
        const operation = scanComicTags([directory], { shouldCancel: () => cancelled, onProgress: () => { if (cancel) cancelled = true; } });
        if (cancel) await assert.rejects(operation, { code: 'TASK_CANCELLED' });
        else assert.equal((await operation).files.length, 6);
        assert.equal(peak, 2);
        assert.equal(active.size, 0);
    });
}

test('registered scope checks distinguish sibling prefixes and Windows UNC shares', () => {
    assert.equal(containsPath('C:\\Books', 'c:/books/series/one.cbz', 'win32'), true);
    assert.equal(containsPath('C:\\Books', 'c:/books-extra/one.cbz', 'win32'), false);
    assert.equal(containsPath('\\\\NAS\\Books', '\\\\?\\UNC\\nas\\books\\one.cbz', 'win32'), true);
    assert.equal(containsPath('\\\\NAS\\Books', '\\\\NAS\\Other\\one.cbz', 'win32'), false);
    assert.equal(containsPath('/books', '/books/../outside.cbz', 'linux'), false);
    assert.throws(() => librariesForPaths([null], ['/books']), { code: 'TAG_INVALID_SCOPE' });
    assert.deepEqual(librariesForPaths(['/books/a.cbz'], ['/books', '/unrelated']), ['/books']);
});

test('explicit scan paths require nonempty absolute paths and support Windows drives and NAS shares', () => {
    const folder = '/Volumes/drive2/_test/#진상을 말씀드립니다';
    assert.deepEqual(validateScanPaths([folder, folder], 'darwin'), [folder]);
    const windows = ['C:\\Books\\GON (곤)', '\\\\NAS\\Books\\(작가)CLAMP', '\\\\?\\UNC\\NAS\\Books\\book.cbz'];
    assert.deepEqual(validateScanPaths(windows, 'win32'), windows);
    for (const invalid of [undefined, null, [], 'folder', [null], [42], [''], ['relative/folder'], ['/books\0/file.cbz'], new Array(1), new Array(100001)]) {
        assert.throws(() => validateScanPaths(invalid, 'darwin'), { code: 'TAG_INVALID_SCOPE' });
    }
    assert.throws(() => validateScanPaths(['C:relative'], 'win32'), { code: 'TAG_INVALID_SCOPE' });
});

test('an explicitly registered directory alias keeps working without following unregistered links', async t => {
    const { directory, paths } = await fixture(t);
    const aliases = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'tag-scan-alias-')));
    t.after(() => fs.rm(aliases, { recursive: true, force: true }));
    const alias = path.join(aliases, 'library');
    await fs.symlink(directory, alias);
    const scan = await scanComicTags([alias, path.join(alias, '0.cbz')], { libraries: [alias] });
    assert.equal(scan.files.length, 1);
    assert.equal(scan.files[0].path, paths[0]);
    assert.equal(scan.issueCount, 0);
    const unregistered = await scanComicTags([alias], { libraries: [aliases] });
    assert.equal(unregistered.files.length, 0);
    assert.equal(unregistered.issues[0].code, 'TAG_UNSAFE_PATH');
});
