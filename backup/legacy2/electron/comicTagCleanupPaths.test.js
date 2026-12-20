import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { replaceZipEntry } from './core/zipArchive.js';
import { inspectComicTags, runCleanup } from './comicTagCleanup/core.js';
import { tagKey, planCleanup } from './comicTagCleanup/model.js';
import { resolveSafePath } from './comicTagCleanup/safePath.js';
import { markerFor, listRecoveryRecords, resolveRecoveryRecord } from './comicTagCleanup/safety.js';

async function fixture(t) {
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'tag-paths-')));
    t.after(() => fs.rm(directory, { recursive: true, force: true }));
    const filePath = path.join(directory, 'book.cbz');
    await fs.writeFile(filePath, Buffer.alloc(0));
    await replaceZipEntry(filePath, 'ComicInfo.xml', '<ComicInfo><Genre>학원, 드라마</Genre><Tags>학원물, e북</Tags></ComicInfo>');
    await replaceZipEntry(filePath, 'page.jpg', 'unchanged image');
    const original = await fs.readFile(filePath);
    const target = planCleanup([await inspectComicTags(filePath)], [tagKey('Tags', 'e북')]).targets[0];
    return { directory, filePath, original, target };
}

for (const backup of [false, true]) {
    test(`profile path case aliases allow cleanup with backup=${backup}`, async t => {
        const state = await fixture(t);
        const profile = path.join(state.directory, 'BookManager');
        await fs.mkdir(profile);
        const alias = path.join(state.directory, 'bookmanager');
        try { await fs.lstat(alias); }
        catch (error) {
            if (error.code === 'ENOENT') return t.skip('Requires a case-insensitive filesystem.');
            throw error;
        }
        const recoveryDirectory = path.join(alias, 'recovery');
        const result = await runCleanup([state.target], { backup, recoveryDirectory });
        assert.equal(result.results[0].status, 'saved', JSON.stringify(result));
        assert.equal(result.remaining, 0);
        assert.deepEqual((await inspectComicTags(state.filePath)).fields, { Genre: '학원, 드라마', Tags: '학원물' });
        assert.equal(result.results[0].journalPath, await fs.realpath(result.results[0].journalPath));
        assert.deepEqual((await fs.readFile(state.filePath)).subarray(0, state.original.length), state.original);
        if (backup) assert.deepEqual(await fs.readFile(result.results[0].backupPath), state.original);
    });
}

for (const kind of ['leaf', 'parent']) {
    test(`a real ${kind} directory symlink remains blocked before modifying the CBZ`, async t => {
        const state = await fixture(t);
        const actual = path.join(state.directory, 'actual');
        const alias = path.join(state.directory, 'alias');
        await fs.mkdir(path.join(actual, 'recovery'), { recursive: true });
        await fs.symlink(actual, alias, process.platform === 'win32' ? 'junction' : 'dir');
        const recoveryDirectory = kind === 'leaf' ? alias : path.join(alias, 'recovery');
        const result = await runCleanup([state.target], { backup: false, recoveryDirectory });
        assert.equal(result.results[0].code, 'TAG_UNSAFE_PATH');
        assert.equal(result.results[0].stage, 'prepare');
        assert.equal(result.results[0].replacementAttempted, false);
        assert.deepEqual(await fs.readFile(state.filePath), state.original);
        await assert.rejects(fs.lstat(markerFor(state.filePath)), { code: 'ENOENT' });
    });
}

test('a different canonical file identity cannot be accepted as a spelling alias', async t => {
    const state = await fixture(t);
    const other = path.join(state.directory, 'other.cbz');
    await fs.copyFile(state.filePath, other);
    const realpath = fs.realpath.bind(fs);
    t.mock.method(fs, 'realpath', filePath => filePath === state.filePath ? Promise.resolve(other) : realpath(filePath));
    await assert.rejects(resolveSafePath(state.filePath), { code: 'SOURCE_CHANGED' });
    assert.deepEqual(await fs.readFile(state.filePath), state.original);
});

test('an ancestor symlink followed by dot-dot is still rejected', async t => {
    const state = await fixture(t);
    await fs.mkdir(path.join(state.directory, 'nested'));
    await fs.symlink(path.join(state.directory, 'nested'), path.join(state.directory, 'alias'), process.platform === 'win32' ? 'junction' : 'dir');
    const alias = state.directory + path.sep + 'alias' + path.sep + '..' + path.sep + 'book.cbz';
    await assert.rejects(resolveSafePath(alias), { code: 'TAG_UNSAFE_PATH' });
});

test('recovery accepts the same profile directory through its case alias', async t => {
    const state = await fixture(t);
    const profile = path.join(state.directory, 'BookManager');
    await fs.mkdir(profile);
    const alias = path.join(state.directory, 'bookmanager');
    try { await fs.lstat(alias); }
    catch (error) { if (error.code === 'ENOENT') return t.skip('Requires a case-insensitive filesystem.'); throw error; }
    const recoveryDirectory = path.join(alias, 'recovery');
    const result = await runCleanup([state.target], { backup: false, recoveryDirectory,
        appendFile: async (handle, bytes, start) => {
            await handle.write(bytes, 0, bytes.length, start);
            throw Object.assign(new Error('Lost write response'), { code: 'ECONNRESET' });
        },
    });
    assert.equal(result.results[0].recoveryRequired, true);
    const [pending] = await listRecoveryRecords(recoveryDirectory);
    const resolved = await resolveRecoveryRecord(recoveryDirectory, pending.id);
    assert.equal(resolved.state, 'saved');
    assert.equal((await inspectComicTags(state.filePath)).fields.Tags, '학원물');
    assert.equal((await listRecoveryRecords(recoveryDirectory)).length, 0);
});
