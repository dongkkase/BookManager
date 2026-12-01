import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import test from 'node:test';
import { replaceZipEntry, listZipEntries, readZipEntry } from './core/zipArchive.js';
import { inspectComicTags, cleanComicTags, runCleanup } from './comicTagCleanup/core.js';
import { planCleanup, tagKey } from './comicTagCleanup/model.js';
import { listRecoveryRecords, resolveRecoveryRecord, markerFor } from './comicTagCleanup/safety.js';

async function fixture(t) {
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'tag-optional-backup-')));
    t.after(() => fs.rm(directory, { recursive: true, force: true }));
    const library = path.join(directory, 'library');
    const recoveryDirectory = path.join(directory, 'recovery');
    await fs.mkdir(library);
    const paths = ['one.cbz', 'two.cbz'].map(name => path.join(library, name));
    for (const filePath of paths) {
        await fs.writeFile(filePath, Buffer.alloc(0));
        await replaceZipEntry(filePath, 'ComicInfo.xml', '<ComicInfo><Title>Keep title</Title><Genre>Remove, Keep</Genre><Tags>Tag</Tags></ComicInfo>');
        await replaceZipEntry(filePath, 'page.jpg', Buffer.from(Array.from({ length: 8192 }, (_, i) => i % 251)));
    }
    const originals = await Promise.all(paths.map(filePath => fs.readFile(filePath)));
    const files = await Promise.all(paths.map(filePath => inspectComicTags(filePath)));
    const plan = planCleanup(files, [tagKey('Genre', 'Remove')], { backup: false });
    return { library, recoveryDirectory, paths, originals, files, plan };
}

test('optional backup plan reports no backup space and saves without retaining copies', async t => {
    const state = await fixture(t);
    assert.equal(state.plan.backup, false);
    assert.equal(state.plan.backupBytes, 0);
    assert.ok(state.plan.temporaryBytes < state.originals[0].length);
    assert.equal(state.plan.growthBytes, state.plan.temporaryBytes * 2);
    const defaultPlan = planCleanup(state.files, [tagKey('Genre', 'Remove')]);
    assert.equal(defaultPlan.backup, true);
    assert.equal(defaultPlan.backupBytes, state.originals.reduce((sum, bytes) => sum + bytes.length, 0));
    const stages = [];
    const result = await cleanComicTags(state.plan.targets[0], { backup: false, recoveryDirectory: state.recoveryDirectory, onStage: stage => stages.push(stage) });
    assert.equal(result.status, 'saved');
    assert.equal(result.backup, false);
    assert.equal(result.backupPath, undefined);
    assert.ok(!stages.includes('backup'));
    assert.deepEqual((await inspectComicTags(state.paths[0])).fields, { Genre: 'Keep', Tags: 'Tag' });
    const entry = bytes => readZipEntry(bytes, listZipEntries(bytes).find(item => item.name === 'page.jpg'));
    assert.deepEqual(entry(await fs.readFile(state.paths[0])), entry(state.originals[0]));
    assert.deepEqual(await fs.readFile(state.paths[1]), state.originals[1]);
    assert.deepEqual((await fs.readdir(state.library)).sort(), ['one.cbz', 'two.cbz']);
    const records = (await fs.readFile(result.journalPath, 'utf8')).trim().split('\n').filter(Boolean).map(line => JSON.parse(line));
    assert.equal(records[0].backup, false);
    assert.equal(records[0].backupPath, null);
    assert.equal(records[0].backupDirectory, null);
    assert.equal(records.at(-1).stage, 'completed');
});

test('without backup only append data and its preparation copy plus headroom is required and zero free space still stops before writing', async t => {
    const state = await fixture(t);
    let available = 0n;
    t.mock.method(fs, 'statfs', async () => ({ bavail: available, bsize: 1n }));
    const target = state.plan.targets[0];
    await assert.rejects(cleanComicTags(target, { backup: false }), { code: 'ENOSPC' });
    available = BigInt(target.appendBytes * 2 + 16 * 1024 * 1024);
    await assert.rejects(cleanComicTags(target), { code: 'ENOSPC' });
    assert.deepEqual(await fs.readFile(state.paths[0]), state.originals[0]);
    assert.deepEqual((await fs.readdir(state.library)).sort(), ['one.cbz', 'two.cbz']);
    assert.equal((await cleanComicTags(target, { backup: false })).status, 'saved');
});

for (const kind of ['corrupt-output', 'external-edit', 'cancel']) {
    test(`without backup ${kind} prevents replacement and retains the current source`, async t => {
        const state = await fixture(t);
        let cancelled = false;
        let replaced = false;
        let expected = state.originals[0];
        await assert.rejects(cleanComicTags(state.plan.targets[0], { backup: false, recoveryDirectory: state.recoveryDirectory,
            shouldCancel: () => cancelled,
            appendFile: async () => { replaced = true; },
            testHook: async (stage, files) => {
                if (kind === 'corrupt-output' && stage === 'beforeVerify') await fs.writeFile(files.outputPath, 'invalid zip');
                if (stage !== 'beforeCommit') return;
                if (kind === 'external-edit') {
                    expected = Buffer.concat([expected, Buffer.from('external edit')]);
                    await fs.writeFile(state.paths[0], expected);
                }
                if (kind === 'cancel') cancelled = true;
            },
        }), { code: kind === 'corrupt-output' ? 'TAG_VERIFY_FAILED' : kind === 'external-edit' ? 'SOURCE_CHANGED' : 'TASK_CANCELLED' });
        assert.equal(replaced, false);
        assert.deepEqual(await fs.readFile(state.paths[0]), expected);
        await assert.rejects(fs.stat(path.join(state.library, 'bak')), { code: 'ENOENT' });
        assert.equal((await listRecoveryRecords(state.recoveryDirectory)).length, 0);
    });
}

for (const renamed of [false, true]) {
    test(`without backup uncertain append keeps a journal and verifies ${renamed ? 'saved' : 'original'} content before unlocking`, async t => {
        const state = await fixture(t);
        let calls = 0;
        const result = await runCleanup(state.plan.targets, { backup: false, recoveryDirectory: state.recoveryDirectory,
            appendFile: async (handle, bytes, start) => {
                calls += 1;
                if (renamed) await handle.write(bytes, 0, bytes.length, start);
                throw Object.assign(new Error('simulated lost connection'), { code: 'ECONNRESET' });
            },
        });
        assert.equal(calls, 1);
        assert.equal(result.stopped, true);
        assert.equal(result.remaining, 1);
        assert.equal(result.results[0].recoveryRequired, true);
        assert.equal(result.results[0].backupPath, undefined);
        await assert.rejects(fs.stat(path.join(state.library, 'bak')), { code: 'ENOENT' });
        assert.deepEqual(await fs.readFile(state.paths[1]), state.originals[1]);
        await assert.rejects(inspectComicTags(state.paths[0]), { code: 'TAG_RECOVERY_REQUIRED' });
        const [record] = await listRecoveryRecords(state.recoveryDirectory);
        assert.equal(record.backup, false);
        assert.equal(record.backupDirectory, null);
        assert.equal((await resolveRecoveryRecord(state.recoveryDirectory, record.id)).state, renamed ? 'saved' : 'original');
        assert.equal((await inspectComicTags(state.paths[0])).fields.Genre, renamed ? 'Keep' : 'Remove, Keep');
    });
}

test('without backup unexpected content after replacement stays blocked and is never automatically overwritten', async t => {
    const state = await fixture(t);
    const unexpected = Buffer.from('unexpected file contents');
    const result = await runCleanup(state.plan.targets, { backup: false, recoveryDirectory: state.recoveryDirectory,
        testHook: async stage => { if (stage === 'afterCommit') await fs.writeFile(state.paths[0], unexpected); },
    });
    assert.equal(result.stopped, true);
    assert.equal(result.results[0].recoveryRequired, true);
    const [record] = await listRecoveryRecords(state.recoveryDirectory);
    await assert.rejects(resolveRecoveryRecord(state.recoveryDirectory, record.id), { code: 'TAG_RECOVERY_REQUIRED' });
    assert.deepEqual(await fs.readFile(state.paths[0]), unexpected);
    assert.deepEqual(await fs.readFile(state.paths[1]), state.originals[1]);
    assert.ok(await fs.stat(markerFor(state.paths[0])));
});

for (const stage of ['beforeCommit', 'afterCommit']) {
    test(`without backup process exit ${stage} leaves a readable source and a verifiable journal`, async t => {
        const state = await fixture(t);
        const script = `import { cleanComicTags } from ${JSON.stringify(new URL('./comicTagCleanup/core.js', import.meta.url).href)};
await cleanComicTags(${JSON.stringify(state.plan.targets[0])}, { backup: false, recoveryDirectory: ${JSON.stringify(state.recoveryDirectory)}, testHook: async stage => { if (stage === ${JSON.stringify(stage)}) process.exit(19); } });`;
        const child = spawnSync(process.execPath, ['--input-type=module', '-e', script], { encoding: 'utf8', timeout: 10000 });
        assert.equal(child.status, 19, child.stderr);
        const [record] = await listRecoveryRecords(state.recoveryDirectory);
        assert.equal((await resolveRecoveryRecord(state.recoveryDirectory, record.id)).state, stage === 'beforeCommit' ? 'original' : 'saved');
        assert.equal((await inspectComicTags(state.paths[0])).fields.Genre, stage === 'beforeCommit' ? 'Remove, Keep' : 'Keep');
        await assert.rejects(fs.stat(path.join(state.library, 'bak')), { code: 'ENOENT' });
    });
}
