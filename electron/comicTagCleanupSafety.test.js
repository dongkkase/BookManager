import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { replaceZipEntry } from './core/zipArchive.js';
import { inspectComicTags, cleanComicTags, runCleanup, scanComicTags } from './comicTagCleanup/core.js';
import { planCleanup, tagKey } from './comicTagCleanup/model.js';
import { comparablePath, markerFor, checkAvailableSpace, syncDirectory, createCleanupTransaction,
    listRecoveryRecords, resolveRecoveryRecord } from './comicTagCleanup/safety.js';

const failure = code => Object.assign(new Error(code), { code });

async function fixture(t) {
    const root = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'tag-storage-safety-')));
    t.after(() => fs.rm(root, { recursive: true, force: true }));
    const library = path.join(root, 'library');
    const recoveryDirectory = path.join(root, 'recovery');
    await fs.mkdir(library);
    const paths = ['one.cbz', 'two.cbz'].map(name => path.join(library, name));
    for (const filePath of paths) {
        await fs.writeFile(filePath, Buffer.alloc(0));
        await replaceZipEntry(filePath, 'ComicInfo.xml', '<ComicInfo><Genre>Remove, Keep</Genre><Tags>Tag</Tags></ComicInfo>');
        await replaceZipEntry(filePath, '001.jpg', Buffer.alloc(8192, 17));
    }
    const originals = await Promise.all(paths.map(filePath => fs.readFile(filePath)));
    const files = await Promise.all(paths.map(filePath => inspectComicTags(filePath)));
    return { root, library, recoveryDirectory, paths, originals, targets: planCleanup(files, [tagKey('Genre', 'Remove')]).targets };
}

test('Windows drive, UNC and extended-length spellings share the same lock identity', () => {
    assert.equal(comparablePath('C:/Books/book.cbz', 'win32'), comparablePath('\\\\?\\c:\\books\\BOOK.CBZ', 'win32'));
    assert.equal(comparablePath('\\\\NAS\\Books\\a.cbz', 'win32'), comparablePath('\\\\?\\UNC\\nas\\books\\A.CBZ', 'win32'));
    assert.equal(path.win32.basename(markerFor('C:/Books/book.cbz', 'win32')), path.win32.basename(markerFor('c:\\books\\BOOK.CBZ', 'win32')));
    assert.equal(path.win32.basename(markerFor('\\\\NAS\\Books\\한글.CBZ', 'win32')), path.posix.basename(markerFor('/mnt/books/한글.cbz'.normalize('NFD'), 'linux')));
    assert.notEqual(comparablePath('/Books/a.cbz', 'linux'), comparablePath('/Books/A.cbz', 'linux'));
    assert.notEqual(comparablePath('C:\\one\\a.cbz', 'win32'), comparablePath('C:\\two\\a.cbz', 'win32'));
    assert.notEqual(comparablePath('\\\\nas1\\books\\a.cbz', 'win32'), comparablePath('\\\\nas2\\books\\a.cbz', 'win32'));
});

test('invalid NAS capacity information fails closed and BigInt capacity does not overflow', () => {
    for (const space of [{ bavail: NaN, bsize: 4096 }, { bavail: Infinity, bsize: 4096 }, { bavail: -1, bsize: 4096 }, { bavail: 1, bsize: 0 }, { bavail: undefined, bsize: 4096 }]) {
        assert.throws(() => checkAvailableSpace(space, 100), { code: 'TAG_SPACE_UNKNOWN' });
    }
    assert.throws(() => checkAvailableSpace({ bavail: 1n, bsize: 4096n }, 8192), { code: 'ENOSPC' });
    assert.doesNotThrow(() => checkAvailableSpace({ bavail: 2n ** 60n, bsize: 4096n }, 2 ** 32));
});

test('unsupported directory flush is distinguished from an I/O failure; Windows does not open directory handles', async t => {
    let opens = 0;
    let code = 'EINVAL';
    t.mock.method(fs, 'open', async () => { opens += 1; throw failure(code); });
    assert.equal(await syncDirectory('/unused', 'win32'), false);
    assert.equal(opens, 0);
    assert.equal(await syncDirectory('/unused', 'linux'), false);
    code = 'EIO';
    await assert.rejects(syncDirectory('/unused', 'linux'), { code: 'EIO' });
});

for (const code of ['EBUSY', 'EPERM', 'EACCES', 'ECONNRESET', 'EPIPE', 'ENOTCONN']) {
    test(`${code} during append stops the batch and retains both originals, backup and prepared output`, async t => {
        const state = await fixture(t);
        const result = await runCleanup(state.targets, { recoveryDirectory: state.recoveryDirectory, appendFile: async () => { throw failure(code); } });
        assert.equal(result.stopped, true);
        assert.equal(result.remaining, 1);
        const error = result.results[0];
        assert.equal(error.recoveryRequired, true);
        assert.equal(error.replacementAttempted, true);
        for (let i = 0; i < state.paths.length; i += 1) assert.deepEqual(await fs.readFile(state.paths[i]), state.originals[i]);
        assert.deepEqual(await fs.readFile(error.backupPath), state.originals[0]);
        assert.ok(await fs.stat(path.join(error.temporaryDirectory, 'append.bin')));
        assert.ok(await fs.stat(error.markerPath));
        const pending = await listRecoveryRecords(state.recoveryDirectory);
        assert.equal(pending.length, 1);
        const resolution = await resolveRecoveryRecord(state.recoveryDirectory, pending[0].id);
        assert.equal(resolution.state, 'original');
        assert.deepEqual(await fs.readFile(state.paths[0]), state.originals[0]);
        assert.deepEqual(await fs.readFile(error.backupPath), state.originals[0]);
        assert.equal((await listRecoveryRecords(state.recoveryDirectory)).length, 0);
    });
}

test('a NAS append that succeeds but returns an error is never retried or reported as an unchanged file', async t => {
    const state = await fixture(t);
    let calls = 0;
    const result = await runCleanup(state.targets, { recoveryDirectory: state.recoveryDirectory,
        appendFile: async (handle, bytes, start) => { calls += 1; await handle.write(bytes, 0, bytes.length, start); throw failure('ENOENT'); },
    });
    assert.equal(calls, 1);
    assert.equal(result.stopped, true);
    assert.equal(result.results[0].recoveryRequired, true);
    assert.notDeepEqual(await fs.readFile(state.paths[0]), state.originals[0]);
    assert.deepEqual(await fs.readFile(state.paths[1]), state.originals[1]);
    await assert.rejects(inspectComicTags(state.paths[0]), { code: 'TAG_RECOVERY_REQUIRED' });
    const pending = await listRecoveryRecords(state.recoveryDirectory);
    assert.equal((await resolveRecoveryRecord(state.recoveryDirectory, pending[0].id)).state, 'saved');
    assert.equal((await inspectComicTags(state.paths[0])).fields.Genre, 'Keep');
});

test('NAS disconnect keeps an accessible recovery record even when the library is unavailable', async t => {
    const state = await fixture(t);
    const offline = path.join(state.root, 'offline');
    const result = await runCleanup(state.targets, { recoveryDirectory: state.recoveryDirectory,
        appendFile: async () => { await fs.rename(state.library, offline); throw failure('ECONNRESET'); },
    });
    assert.equal(result.stopped, true);
    assert.equal((await listRecoveryRecords(state.recoveryDirectory)).length, 1);
    const error = result.results[0];
    assert.deepEqual(await fs.readFile(path.join(offline, 'one.cbz')), state.originals[0]);
    assert.deepEqual(await fs.readFile(error.backupPath.replace(state.library, offline)), state.originals[0]);
    assert.ok(await fs.stat(path.join(error.temporaryDirectory.replace(state.library, offline), 'append.bin')));
    const [record] = await listRecoveryRecords(state.recoveryDirectory);
    await assert.rejects(resolveRecoveryRecord(state.recoveryDirectory, record.id), { code: 'ENOENT' });
    await fs.rename(offline, state.library);
    await resolveRecoveryRecord(state.recoveryDirectory, record.id);
    assert.equal((await inspectComicTags(state.paths[0])).fields.Genre, 'Remove, Keep');
});

test('a missing source after an uncertain append is reported and never automatically overwritten', async t => {
    const state = await fixture(t);
    const result = await runCleanup(state.targets, { recoveryDirectory: state.recoveryDirectory,
        appendFile: async (_handle, _bytes, _start, destination) => { await fs.rename(destination, `${destination}.server-moved`); throw failure('EIO'); },
    });
    const error = result.results[0];
    assert.deepEqual(await fs.readFile(error.backupPath), state.originals[0]);
    assert.ok(await fs.stat(path.join(error.temporaryDirectory, 'append.bin')));
    const scan = await scanComicTags([state.library]);
    assert.ok(scan.issues.some(issue => issue.path === state.paths[0] && issue.code === 'TAG_RECOVERY_REQUIRED'));
    const [record] = await listRecoveryRecords(state.recoveryDirectory);
    await assert.rejects(resolveRecoveryRecord(state.recoveryDirectory, record.id), { code: 'ENOENT' });
    await assert.rejects(fs.stat(state.paths[0]), { code: 'ENOENT' });
    assert.ok(await fs.stat(error.markerPath));
});

for (const kind of ['backupPath', 'outputPath']) {
    test(`a changed ${kind} after validation prevents the original from being replaced`, async t => {
        const state = await fixture(t);
        let calls = 0;
        await assert.rejects(cleanComicTags(state.targets[0], { recoveryDirectory: state.recoveryDirectory,
            appendFile: async () => { calls += 1; }, testHook: async (stage, files) => {
                if (stage === 'beforeCommit') await replaceZipEntry(files[kind], 'unexpected.txt', 'changed after validation');
            },
        }), { code: 'TAG_VERIFY_FAILED' });
        assert.equal(calls, 0);
        assert.deepEqual(await fs.readFile(state.paths[0]), state.originals[0]);
    });
}

test('exclusive markers stop another process and recovery refuses a still-running transaction', async t => {
    const state = await fixture(t);
    const first = await createCleanupTransaction(state.paths[0], state.recoveryDirectory);
    t.after(() => first.close());
    await assert.rejects(createCleanupTransaction(state.paths[0], state.recoveryDirectory), { code: 'TAG_RECOVERY_REQUIRED' });
    await assert.rejects(resolveRecoveryRecord(state.recoveryDirectory, first.id), { code: 'TAG_RECOVERY_BUSY' });
    assert.deepEqual(await fs.readFile(state.paths[0]), state.originals[0]);
});

test('an external edit during recovery is never replaced and keeps the unresolved marker', async t => {
    const state = await fixture(t);
    const result = await runCleanup([state.targets[0]], { recoveryDirectory: state.recoveryDirectory, appendFile: async () => { throw failure('EPERM'); } });
    await replaceZipEntry(state.paths[0], 'external.txt', 'user change');
    const external = await fs.readFile(state.paths[0]);
    const [record] = await listRecoveryRecords(state.recoveryDirectory);
    await assert.rejects(resolveRecoveryRecord(state.recoveryDirectory, record.id), { code: 'TAG_RECOVERY_REQUIRED' });
    assert.deepEqual(await fs.readFile(state.paths[0]), external);
    assert.ok(await fs.stat(result.results[0].markerPath));
});

test('an interrupted journal tail can be resolved without rewriting or deleting its history', async t => {
    const state = await fixture(t);
    const result = await runCleanup([state.targets[0]], { recoveryDirectory: state.recoveryDirectory, appendFile: async () => { throw failure('EBUSY'); } });
    const journalPath = result.results[0].journalPath;
    await fs.appendFile(journalPath, '{"stage":"incomplete');
    const before = await fs.readFile(journalPath);
    const [record] = await listRecoveryRecords(state.recoveryDirectory);
    await resolveRecoveryRecord(state.recoveryDirectory, record.id);
    assert.deepEqual((await fs.readFile(journalPath)).subarray(0, before.length), before);
    assert.equal((await listRecoveryRecords(state.recoveryDirectory)).length, 0);
});

for (const stage of ['partialBackup', 'verifiedBackup', 'preparedOutput', 'replacedSource']) {
    test(`${stage} flush failure stops processing and retains the recoverable files`, async t => {
        const state = await fixture(t);
        const open = fs.open.bind(fs);
        let injected = false;
        t.mock.method(fs, 'open', async (filePath, flags, ...args) => {
            const handle = await open(filePath, flags, ...args);
            const matches = stage === 'partialBackup' ? filePath.endsWith('original.partial')
                : stage === 'verifiedBackup' ? filePath.includes(`${path.sep}bak${path.sep}`) && filePath.endsWith('.cbz')
                    : stage === 'preparedOutput' ? filePath.endsWith('append.bin') : filePath === state.paths[0];
            if ((flags === 'r+' || stage === 'preparedOutput' && flags === 'wx') && matches && !injected) {
                injected = true;
                t.mock.method(handle, 'sync', async () => { throw failure('EIO'); });
            }
            return handle;
        });
        const result = await runCleanup(state.targets, { recoveryDirectory: state.recoveryDirectory });
        assert.equal(injected, true);
        assert.equal(result.stopped, true);
        assert.equal(result.remaining, 1);
        assert.equal(result.results[0].code, 'EIO');
        assert.deepEqual(await fs.readFile(state.paths[1]), state.originals[1]);
        if (stage === 'replacedSource') {
            assert.equal(result.results[0].committed, true);
            assert.equal(result.results[0].recoveryRequired, true);
            assert.deepEqual(await fs.readFile(result.results[0].backupPath), state.originals[0]);
            assert.equal((await listRecoveryRecords(state.recoveryDirectory)).length, 1);
        } else {
            assert.equal(result.results[0].replacementAttempted, false);
            assert.deepEqual(await fs.readFile(state.paths[0]), state.originals[0]);
            assert.equal((await listRecoveryRecords(state.recoveryDirectory)).length, 0);
            const backupNames = await fs.readdir(result.results[0].backupDirectory);
            assert.ok(backupNames.includes(stage === 'partialBackup' ? 'original.partial' : 'one.cbz'));
        }
    });
}

test('failure to durably record append intent prevents replacement even with verified output', async t => {
    const state = await fixture(t);
    const open = fs.open.bind(fs);
    let attempted = false;
    let injected = false;
    t.mock.method(fs, 'open', async (filePath, flags, ...args) => {
        const handle = await open(filePath, flags, ...args);
        if (filePath.endsWith('.jsonl') && flags === 'wx') {
            const writeFile = handle.writeFile.bind(handle);
            t.mock.method(handle, 'writeFile', async data => {
                if (data.includes('"stage":"append-started"')) { injected = true; throw failure('ENOSPC'); }
                return writeFile(data);
            });
        }
        return handle;
    });
    const result = await runCleanup(state.targets, { recoveryDirectory: state.recoveryDirectory,
        appendFile: async () => { attempted = true; },
    });
    assert.equal(injected, true);
    assert.equal(attempted, false);
    assert.equal(result.stopped, true);
    assert.deepEqual(await fs.readFile(state.paths[0]), state.originals[0]);
    assert.deepEqual(await fs.readFile(result.results[0].backupPath), state.originals[0]);
    await assert.rejects(fs.stat(result.results[0].temporaryDirectory), { code: 'ENOENT' });
});

test('post-append corruption keeps the backup and blocks automatic recovery', async t => {
    const state = await fixture(t);
    const result = await runCleanup(state.targets, { recoveryDirectory: state.recoveryDirectory,
        testHook: async stage => { if (stage === 'afterCommit') await fs.writeFile(state.paths[0], 'simulated storage corruption'); },
    });
    assert.equal(result.stopped, true);
    assert.equal(result.results[0].code, 'TAG_VERIFY_FAILED');
    assert.equal(result.results[0].recoveryRequired, true);
    assert.deepEqual(await fs.readFile(result.results[0].backupPath), state.originals[0]);
    assert.deepEqual(await fs.readFile(state.paths[1]), state.originals[1]);
    const [record] = await listRecoveryRecords(state.recoveryDirectory);
    await assert.rejects(resolveRecoveryRecord(state.recoveryDirectory, record.id), { code: 'TAG_RECOVERY_REQUIRED' });
    assert.equal(await fs.readFile(state.paths[0], 'utf8'), 'simulated storage corruption');
    assert.ok(await fs.stat(result.results[0].markerPath));
});

test('cancellation with failed lock cleanup remains a recovery error rather than a completed cancellation', async t => {
    const state = await fixture(t);
    const unlink = fs.unlink.bind(fs);
    let cancel = false;
    t.mock.method(fs, 'unlink', async filePath => {
        if (filePath === markerFor(state.paths[0])) throw failure('EACCES');
        return unlink(filePath);
    });
    const result = await runCleanup(state.targets, { recoveryDirectory: state.recoveryDirectory,
        shouldCancel: () => cancel, testHook: async stage => { if (stage === 'beforeCommit') cancel = true; },
    });
    assert.equal(result.stopped, true);
    assert.equal(result.results[0].status, 'error');
    assert.equal(result.results[0].recoveryRequired, true);
    assert.equal((await listRecoveryRecords(state.recoveryDirectory)).length, 1);
    assert.deepEqual(await fs.readFile(state.paths[0]), state.originals[0]);
    assert.deepEqual(await fs.readFile(result.results[0].backupPath), state.originals[0]);
});
