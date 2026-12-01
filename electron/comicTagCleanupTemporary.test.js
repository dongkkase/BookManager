import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { createCleanupTransaction, cleanupFinishedTransaction, listRecoveryRecords, resolveRecoveryRecord } from './comicTagCleanup/safety.js';
import { replaceZipEntry } from './core/zipArchive.js';
import { inspectComicTags, runCleanup } from './comicTagCleanup/core.js';
import { planCleanup, tagKey } from './comicTagCleanup/model.js';

async function fixture(t, version = 3, stage = 'aborted') {
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'tag-temporary-')));
    t.after(() => fs.rm(directory, { recursive: true, force: true }));
    const filePath = path.join(directory, 'book.cbz');
    const recoveryDirectory = path.join(directory, 'recovery');
    await fs.writeFile(filePath, Buffer.alloc(0));
    await replaceZipEntry(filePath, 'ComicInfo.xml', '<ComicInfo><Genre>Remove, Keep</Genre></ComicInfo>');
    const original = await fs.readFile(filePath);
    const transaction = await createCleanupTransaction(filePath, recoveryDirectory, { version, method: version === 1 ? 'replace' : 'append' });
    await fs.mkdir(transaction.temporaryDirectory);
    await fs.writeFile(transaction.outputPath, 'prepared data');
    await fs.mkdir(transaction.backupDirectory, { recursive: true });
    await fs.writeFile(transaction.backupPath, original);
    if (['aborted', 'completed', 'resolved'].includes(stage)) await transaction.release();
    await transaction.record(stage);
    await transaction.close();
    return { directory, filePath, recoveryDirectory, original, transaction };
}

for (const version of [1, 2, 3]) {
    for (const stage of ['completed', 'aborted', 'resolved']) {
        test(`version ${version} ${stage} removes only its preparation file and empty directory`, async t => {
            const state = await fixture(t, version, stage);
            assert.equal(await cleanupFinishedTransaction(state.transaction.journalPath), true);
            await assert.rejects(fs.stat(state.transaction.temporaryDirectory), { code: 'ENOENT' });
            assert.deepEqual(await fs.readFile(state.filePath), state.original);
            assert.deepEqual(await fs.readFile(state.transaction.backupPath), state.original);
            const records = (await fs.readFile(state.transaction.journalPath, 'utf8')).trim().split('\n').filter(Boolean).map(JSON.parse);
            assert.equal(records.at(-1).stage, stage);
            assert.equal(records.at(-1).temporaryCleaned, true);
        });
    }
}

for (const stage of ['prepared', 'append-started', 'recovery-required']) {
    test(`${stage} keeps its recovery data`, async t => {
        const state = await fixture(t, 3, stage);
        assert.equal(await cleanupFinishedTransaction(state.transaction.journalPath), false);
        assert.equal((await listRecoveryRecords(state.recoveryDirectory, { cleanupFinished: true })).length, 1);
        assert.equal(await fs.readFile(state.transaction.outputPath, 'utf8'), 'prepared data');
    });
}

for (const kind of ['unknown-file', 'directory-symlink', 'file-symlink', 'forged-path', 'pending-marker']) {
    test(`cleanup preserves ${kind}`, async t => {
        const state = await fixture(t);
        const { transaction } = state;
        if (kind === 'unknown-file') await fs.writeFile(path.join(transaction.temporaryDirectory, 'notes.txt'), 'user file');
        else if (kind === 'directory-symlink') {
            await fs.rename(transaction.temporaryDirectory, transaction.temporaryDirectory + '.kept');
            await fs.symlink(transaction.temporaryDirectory + '.kept', transaction.temporaryDirectory, process.platform === 'win32' ? 'junction' : 'dir');
        } else if (kind === 'file-symlink') {
            await fs.unlink(transaction.outputPath);
            await fs.symlink(state.filePath, transaction.outputPath);
        } else if (kind === 'forged-path') {
            const records = (await fs.readFile(transaction.journalPath, 'utf8')).trim().split('\n').map(JSON.parse);
            records[0].outputPath = state.filePath;
            await fs.writeFile(transaction.journalPath, records.map(row => JSON.stringify(row)).join('\n') + '\n');
        } else await fs.writeFile(transaction.markerPath, JSON.stringify(transaction));
        assert.equal(await cleanupFinishedTransaction(transaction.journalPath), false);
        assert.ok(await fs.lstat(transaction.temporaryDirectory));
        assert.deepEqual(await fs.readFile(state.filePath), state.original);
        assert.deepEqual(await fs.readFile(transaction.backupPath), state.original);
    });
}

test('finished artifacts are retried after an unlink failure and are not probed again once cleaned', async t => {
    const state = await fixture(t, 2);
    const unlink = fs.unlink.bind(fs);
    t.mock.method(fs, 'unlink', async filePath => {
        if (filePath === state.transaction.outputPath) throw Object.assign(new Error('Busy'), { code: 'EBUSY' });
        return unlink(filePath);
    });
    assert.equal(await cleanupFinishedTransaction(state.transaction.journalPath), false);
    assert.ok(await fs.stat(state.transaction.outputPath));
    t.mock.restoreAll();
    await listRecoveryRecords(state.recoveryDirectory, { cleanupFinished: true });
    await assert.rejects(fs.stat(state.transaction.temporaryDirectory), { code: 'ENOENT' });
    const lstat = fs.lstat.bind(fs);
    t.mock.method(fs, 'lstat', async filePath => {
        assert.notEqual(filePath, state.transaction.temporaryDirectory);
        return lstat(filePath);
    });
    await listRecoveryRecords(state.recoveryDirectory, { cleanupFinished: true });
});

for (const mode of ['cancel', 'before-write-error', 'partial-write']) {
    test(`${mode} deletes preparation only after the transaction is safely finished`, async t => {
        const state = await fixture(t);
        await cleanupFinishedTransaction(state.transaction.journalPath);
        const target = planCleanup([await inspectComicTags(state.filePath)], [tagKey('Genre', 'Remove')]).targets[0];
        let cancelled = false;
        let outputPath;
        const result = await runCleanup([target], { backup: false, recoveryDirectory: state.recoveryDirectory,
            shouldCancel: () => cancelled,
            testHook: async (stage, files) => {
                if (stage !== 'beforeCommit') return;
                outputPath = files.outputPath;
                if (mode === 'cancel') cancelled = true;
                if (mode === 'before-write-error') throw Object.assign(new Error('No space'), { code: 'ENOSPC' });
            },
            ...(mode === 'partial-write' ? { appendFile: async (handle, bytes, start) => {
                await handle.write(bytes, 0, 10, start);
                throw Object.assign(new Error('Disconnected'), { code: 'ECONNRESET' });
            } } : {}),
        });
        if (mode === 'partial-write') {
            assert.equal(result.results[0].recoveryRequired, true);
            assert.ok(await fs.stat(outputPath));
            const [pending] = await listRecoveryRecords(state.recoveryDirectory, { cleanupFinished: true });
            assert.equal((await resolveRecoveryRecord(state.recoveryDirectory, pending.id)).state, 'original');
        }
        await assert.rejects(fs.stat(path.dirname(outputPath)), { code: 'ENOENT' });
        assert.deepEqual(await fs.readFile(state.filePath), state.original);
    });
}
