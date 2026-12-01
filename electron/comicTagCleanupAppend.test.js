import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { randomBytes, createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import test from 'node:test';
import { replaceZipEntry, listZipEntriesFromFile, createZipEntryAppend } from './core/zipArchive.js';
import { inspectComicTags, cleanComicTags, runCleanup } from './comicTagCleanup/core.js';
import { openArchive } from './epubOptimizer/archive.js';
import { planCleanup, tagKey } from './comicTagCleanup/model.js';
import { listRecoveryRecords, resolveRecoveryRecord, createCleanupTransaction, markerFor } from './comicTagCleanup/safety.js';

const failure = code => Object.assign(new Error(code), { code });

async function fixture(t, metadata = `<ComicInfo><Summary>${'x'.repeat(90 * 1024)}</Summary><Genre>Remove, Keep</Genre><Tags>Tag</Tags></ComicInfo>`) {
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'tag-append-')));
    t.after(() => fs.rm(directory, { recursive: true, force: true }));
    const filePath = path.join(directory, 'book.cbz');
    const recoveryDirectory = path.join(directory, 'recovery');
    await fs.writeFile(filePath, Buffer.alloc(0));
    await replaceZipEntry(filePath, 'nested/ComicInfo.xml', metadata);
    await replaceZipEntry(filePath, 'page.jpg', randomBytes(1024 * 1024));
    const original = await fs.readFile(filePath);
    const stat = await fs.stat(filePath);
    const plan = planCleanup([await inspectComicTags(filePath)], [tagKey('Genre', 'Remove')], { backup: false });
    const target = plan.targets[0];
    return { directory, filePath, recoveryDirectory, original, stat, target, plan };
}

async function interrupt(state, length = 72 * 1024) {
    const result = await runCleanup([state.target], { backup: false, recoveryDirectory: state.recoveryDirectory,
        appendFile: async (handle, bytes, start) => {
            const count = length < 0 ? bytes.length + length : Math.min(length, bytes.length);
            if (count) await handle.write(bytes, 0, count, start);
            throw failure('ECONNRESET');
        },
    });
    assert.equal(result.stopped, true);
    assert.equal(result.results[0].recoveryRequired, true);
    const [record] = await listRecoveryRecords(state.recoveryDirectory);
    return record;
}

test('append preserves every original byte and file identity, without copying the CBZ when backup is disabled', async t => {
    const state = await fixture(t);
    t.mock.method(fs, 'copyFile', () => assert.fail('A full copy is not required without backup'));
    const saved = await cleanComicTags(state.target, { backup: false, recoveryDirectory: state.recoveryDirectory });
    const current = await fs.readFile(state.filePath);
    assert.deepEqual(current.subarray(0, state.original.length), state.original);
    assert.equal((await fs.stat(state.filePath)).ino, state.stat.ino);
    assert.equal(saved.addedBytes, state.plan.growthBytes);
    assert.equal(saved.addedBytes, state.plan.temporaryBytes);
    assert.equal(current.length, state.original.length + saved.addedBytes);
    assert.ok(saved.addedBytes < state.original.length / 5);
    assert.deepEqual((await inspectComicTags(state.filePath)).fields, { Genre: 'Keep', Tags: 'Tag' });
    const next = planCleanup([await inspectComicTags(state.filePath)], [tagKey('Tags', 'Tag')], { backup: false });
    await cleanComicTags(next.targets[0], { backup: false, recoveryDirectory: state.recoveryDirectory });
    assert.deepEqual((await fs.readFile(state.filePath)).subarray(0, current.length), current);
    assert.equal((await listZipEntriesFromFile(state.filePath)).filter(entry => entry.name.endsWith('ComicInfo.xml')).length, 1);
    assert.equal(planCleanup([await inspectComicTags(state.filePath)], [tagKey('Tags', 'Tag')]).count, 0);
    assert.equal((await fs.readdir(state.directory)).some(name => name.startsWith('.bookmanager-tags-') || name === 'bak'), false);
});

for (const genre of ['Remove', 'Remove\n유지 &amp; &lt; &gt;\nKeep', '<![CDATA[Remove, Keep < & >]]>']) {
    test(`append estimate includes XML serialization for ${genre}`, async t => {
        const state = await fixture(t, `<ComicInfo><Genre>${genre}</Genre><Tags>Tag</Tags></ComicInfo>`);
        const saved = await cleanComicTags(state.target, { backup: false, recoveryDirectory: state.recoveryDirectory });
        assert.equal(saved.addedBytes, state.plan.growthBytes);
    });
}

for (const length of [0, 1, 65556, 65557, 72 * 1024, -1]) {
    test(`interrupted append of ${length} bytes restores only the verified partial tail`, async t => {
        const state = await fixture(t);
        const record = await interrupt(state, length);
        assert.deepEqual((await fs.readFile(state.filePath)).subarray(0, state.original.length), state.original);
        await assert.rejects(inspectComicTags(state.filePath), { code: 'TAG_RECOVERY_REQUIRED' });
        const resolved = await resolveRecoveryRecord(state.recoveryDirectory, record.id);
        assert.equal(resolved.state, 'original');
        assert.deepEqual(await fs.readFile(state.filePath), state.original);
        assert.equal((await inspectComicTags(state.filePath)).fields.Genre, 'Remove, Keep');
        assert.equal((await listRecoveryRecords(state.recoveryDirectory)).length, 0);
    });
}

test('a process exit during a large append is recoverable even when the ZIP footer is no longer readable', async t => {
    const state = await fixture(t);
    const script = `import { cleanComicTags } from ${JSON.stringify(new URL('./comicTagCleanup/core.js', import.meta.url).href)};
await cleanComicTags(${JSON.stringify(state.target)}, { backup: false, recoveryDirectory: ${JSON.stringify(state.recoveryDirectory)}, appendFile: async (handle, bytes, start) => { await handle.write(bytes, 0, 72 * 1024, start); process.exit(19); } });`;
    const child = spawnSync(process.execPath, ['--input-type=module', '-e', script], { encoding: 'utf8', timeout: 10000 });
    assert.equal(child.status, 19, child.stderr);
    assert.equal((await listZipEntriesFromFile(state.filePath)).length, 0);
    const [record] = await listRecoveryRecords(state.recoveryDirectory);
    assert.equal((await resolveRecoveryRecord(state.recoveryDirectory, record.id)).state, 'original');
    assert.deepEqual(await fs.readFile(state.filePath), state.original);
});

for (const kind of ['original-byte', 'tail-byte', 'extra-tail', 'prepared-data', 'replaced-inode', 'missing-marker', 'other-marker']) {
    test(`recovery refuses ${kind} and leaves all current bytes untouched`, async t => {
        const state = await fixture(t);
        const record = await interrupt(state);
        const bytes = await fs.readFile(state.filePath);
        if (kind === 'original-byte' || kind === 'tail-byte') {
            bytes[kind === 'original-byte' ? 30 : state.original.length + 50] ^= 255;
            await fs.writeFile(state.filePath, bytes);
        } else if (kind === 'extra-tail') await fs.appendFile(state.filePath, Buffer.alloc(128 * 1024));
        else if (kind === 'prepared-data') {
            const created = JSON.parse((await fs.readFile(record.journalPath, 'utf8')).split('\n')[0]);
            await fs.writeFile(created.outputPath, 'changed payload');
        } else if (kind === 'replaced-inode') {
            await fs.rename(state.filePath, state.filePath + '.old');
            await fs.writeFile(state.filePath, bytes);
        } else if (kind === 'missing-marker') await fs.unlink(markerFor(state.filePath));
        else {
            const marker = JSON.parse(await fs.readFile(markerFor(state.filePath), 'utf8'));
            await fs.writeFile(markerFor(state.filePath), JSON.stringify({ ...marker, id: 'other' }));
        }
        const before = await fs.readFile(state.filePath);
        await assert.rejects(resolveRecoveryRecord(state.recoveryDirectory, record.id));
        assert.deepEqual(await fs.readFile(state.filePath), before);
        assert.equal((await listRecoveryRecords(state.recoveryDirectory)).length, 1);
    });
}

for (const kind of ['file', 'marker']) {
    test(`a ${kind} change immediately before rollback prevents truncation`, async t => {
        const state = await fixture(t);
        const record = await interrupt(state);
        let expected = await fs.readFile(state.filePath);
        await assert.rejects(resolveRecoveryRecord(state.recoveryDirectory, record.id, {
            testHook: async stage => {
                if (stage !== 'beforeRollback') return;
                if (kind === 'file') {
                    await fs.appendFile(state.filePath, 'external write');
                    expected = await fs.readFile(state.filePath);
                } else {
                    const marker = JSON.parse(await fs.readFile(markerFor(state.filePath), 'utf8'));
                    await fs.writeFile(markerFor(state.filePath), JSON.stringify({ ...marker, id: 'other' }));
                }
            },
        }));
        assert.deepEqual(await fs.readFile(state.filePath), expected);
    });
}

for (const stage of ['record-sync', 'truncate-response']) {
    test(`recovery interrupted at ${stage} stays blocked and can be verified again`, async t => {
        const state = await fixture(t);
        const record = await interrupt(state);
        const partial = await fs.readFile(state.filePath);
        const open = fs.open.bind(fs);
        let injected = false;
        t.mock.method(fs, 'open', async (filePath, flags, ...args) => {
            const handle = await open(filePath, flags, ...args);
            if (stage === 'record-sync' && filePath === record.journalPath && flags === 'a' && !injected) {
                injected = true;
                t.mock.method(handle, 'sync', async () => { throw failure('EIO'); });
            }
            if (stage === 'truncate-response' && filePath === state.filePath && flags === 'r+' && !injected) {
                const truncate = handle.truncate.bind(handle);
                t.mock.method(handle, 'truncate', async size => { injected = true; await truncate(size); throw failure('ECONNRESET'); });
            }
            return handle;
        });
        await assert.rejects(resolveRecoveryRecord(state.recoveryDirectory, record.id));
        assert.equal(injected, true);
        assert.deepEqual(await fs.readFile(state.filePath), stage === 'record-sync' ? partial : state.original);
        assert.ok(await fs.stat(markerFor(state.filePath)));
        t.mock.restoreAll();
        assert.equal((await resolveRecoveryRecord(state.recoveryDirectory, record.id)).state, 'original');
        assert.deepEqual(await fs.readFile(state.filePath), state.original);
    });
}

test('cancellation during append finishes verification of the current file before stopping', async t => {
    const state = await fixture(t);
    let cancel = false;
    const result = await runCleanup([state.target, state.target], { backup: false, recoveryDirectory: state.recoveryDirectory,
        shouldCancel: () => cancel, testHook: async stage => { if (stage === 'appendChunk') cancel = true; },
    });
    assert.equal(result.cancelled, true);
    assert.equal(result.remaining, 1);
    assert.equal(result.results[0].status, 'saved');
    assert.equal((await inspectComicTags(state.filePath)).fields.Genre, 'Keep');
});

test('legacy replacement journals without method or backup flags still require and verify the original backup', async t => {
    const state = await fixture(t);
    const transaction = await createCleanupTransaction(state.filePath, state.recoveryDirectory);
    await fs.mkdir(transaction.backupDirectory, { recursive: true });
    await fs.copyFile(state.filePath, transaction.backupPath);
    const originalHash = createHash('sha256').update(state.original).digest('hex');
    await transaction.record('original-verified', { originalHash });
    await transaction.record('backup-verified', { backupPath: transaction.backupPath, originalHash });
    await transaction.record('recovery-required');
    await transaction.close();
    const records = (await fs.readFile(transaction.journalPath, 'utf8')).trim().split('\n').map(line => JSON.parse(line));
    delete records[0].method;
    delete records[0].backup;
    await fs.writeFile(transaction.journalPath, records.map(record => JSON.stringify(record)).join('\n') + '\n');
    await fs.writeFile(transaction.backupPath, 'damaged backup');
    await assert.rejects(resolveRecoveryRecord(state.recoveryDirectory, transaction.id), { code: 'TAG_VERIFY_FAILED' });
    assert.deepEqual(await fs.readFile(state.filePath), state.original);
    await fs.writeFile(transaction.backupPath, state.original);
    assert.equal((await resolveRecoveryRecord(state.recoveryDirectory, transaction.id)).state, 'original');
});

test('version 2 interrupted appends remain recoverable with their full-file hashes', async t => {
    const state = await fixture(t);
    const archive = await openArchive(state.filePath);
    const payload = createZipEntryAppend(archive, 'nested/ComicInfo.xml', '<ComicInfo><Genre>Keep</Genre></ComicInfo>');
    const hash = bytes => createHash('sha256').update(bytes).digest('hex');
    const transaction = await createCleanupTransaction(state.filePath, state.recoveryDirectory, { backup: false, method: 'append' });
    assert.equal(transaction.version, 2);
    await transaction.record('original-verified', { originalHash: hash(state.original), stat: state.target.stat });
    await fs.mkdir(transaction.temporaryDirectory);
    await fs.writeFile(transaction.outputPath, payload);
    await transaction.record('prepared', { originalHash: hash(state.original), outputHash: hash(Buffer.concat([state.original, payload])), appendHash: hash(payload), appendBytes: payload.length });
    await transaction.record('append-started');
    await fs.appendFile(state.filePath, payload.subarray(0, 25));
    await transaction.record('recovery-required');
    await transaction.close();
    assert.equal((await resolveRecoveryRecord(state.recoveryDirectory, transaction.id)).state, 'original');
    assert.deepEqual(await fs.readFile(state.filePath), state.original);
});

for (const length of [0, 1, Number.MAX_SAFE_INTEGER]) {
    test(`recovery verifies a fresh read handle after NAS flush and rollback (${length} appended bytes)`, async t => {
        const state = await fixture(t);
        const record = await interrupt(state, length);
        const open = fs.open.bind(fs);
        t.mock.method(fs, 'open', async (filePath, flags, ...args) => {
            const handle = await open(filePath, flags, ...args);
            if (filePath === state.filePath && flags === 'r+') {
                const initial = await handle.stat();
                const stat = handle.stat.bind(handle);
                const sync = handle.sync.bind(handle);
                let synced = false;
                t.mock.method(handle, 'sync', async () => {
                    await sync();
                    const current = await fs.stat(filePath);
                    await fs.utimes(filePath, current.atime, new Date(current.mtimeMs + 2000));
                    synced = true;
                });
                t.mock.method(handle, 'stat', async () => {
                    const current = await stat();
                    if (synced) { current.mtimeMs = initial.mtimeMs; current.ctimeMs = initial.ctimeMs; }
                    return current;
                });
            }
            return handle;
        });
        const resolved = await resolveRecoveryRecord(state.recoveryDirectory, record.id);
        assert.equal(resolved.state, length === Number.MAX_SAFE_INTEGER ? 'saved' : 'original');
        assert.equal((await inspectComicTags(state.filePath)).fields.Genre, resolved.state === 'saved' ? 'Keep' : 'Remove, Keep');
        if (resolved.state === 'original') assert.deepEqual(await fs.readFile(state.filePath), state.original);
        assert.equal((await listRecoveryRecords(state.recoveryDirectory)).length, 0);
    });
}
