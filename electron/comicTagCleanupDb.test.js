import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { Worker } from 'node:worker_threads';
import { LibraryDB } from './database/library_db.js';
import { replaceZipEntry } from './core/zipArchive.js';
import { inspectComicTags, runCleanup } from './comicTagCleanup/core.js';
import { planCleanup, tagKey } from './comicTagCleanup/model.js';
import { listRecoveryRecords } from './comicTagCleanup/safety.js';

test('worker updates only tag fields and file stats while retaining cover, ratings and reading records', async t => {
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'tag-cleanup-db-')));
    const dbPath = path.join(directory, 'library.db');
    const database = new LibraryDB({ dbPath });
    t.after(async () => { await database.close(); await fs.rm(directory, { recursive: true, force: true }); });
    const filePath = path.join(directory, '만화.cbz');
    await fs.writeFile(filePath, Buffer.alloc(0));
    await replaceZipEntry(filePath, 'ComicInfo.xml', '<ComicInfo><Title>Book</Title><Genre>Remove, Keep</Genre><Tags>Tag</Tags></ComicInfo>');
    await replaceZipEntry(filePath, 'page.jpg', 'page bytes');
    await database.upsertFileInfo({ path: filePath, ext: '.cbz', title: 'Book', genre: 'Remove, Keep', tags: 'Tag',
        rating: '8', rating_override: '8', thumb_path: '/cache/cover.webp', cover_override_path: '/cache/custom.webp', comicinfo_version: 2 });
    await database.upsertReadingState(filePath, { pageIndex: 12, pageCount: 40 });
    const before = database.getConnection().prepare('SELECT * FROM files WHERE path = ?').get(database.normalizeFilePath(filePath));
    const readingBefore = database.getConnection().prepare('SELECT * FROM reading_states').all();
    const targets = planCleanup([await inspectComicTags(filePath)], [tagKey('Genre', 'Remove')]).targets;
    const result = await new Promise((resolve, reject) => {
        const worker = new Worker(new URL('./comicTagCleanup/worker.js', import.meta.url), { workerData: { action: 'apply', targets, dbPath } });
        let result;
        worker.on('message', message => { if (message.type === 'error') reject(new Error(JSON.stringify(message.error))); if (message.type === 'result') result = message.result; });
        worker.once('error', reject);
        worker.once('exit', code => code === 0 && result ? resolve(result) : reject(new Error(`Worker exited: ${code}`)));
    });
    assert.equal(result.results[0].status, 'saved');
    assert.equal(result.results[0].warning, undefined);
    const after = database.getConnection().prepare('SELECT * FROM files WHERE path = ?').get(database.normalizeFilePath(filePath));
    assert.equal(after.genre, 'Keep');
    assert.equal(after.tags, 'Tag');
    assert.equal(after.size, (await fs.stat(filePath)).size);
    for (const key of Object.keys(before).filter(key => !['genre', 'tags', 'mtime', 'size'].includes(key))) assert.deepEqual(after[key], before[key], key);
    assert.deepEqual(database.getConnection().prepare('SELECT * FROM reading_states').all(), readingBefore);
    assert.equal((await database.commitComicTagCleanup(path.join(directory, 'unindexed.cbz'), { genre: '', tags: '', mtime: 1, size: 1 })).changes, 0);

    const recoveryDirectory = path.join(directory, 'recovery');
    const uncertain = await runCleanup(planCleanup([await inspectComicTags(filePath)], [tagKey('Tags', 'Tag')]).targets, {
        recoveryDirectory, appendFile: async (handle, bytes, start) => {
            await handle.write(bytes, 0, bytes.length, start);
            throw Object.assign(new Error('simulated lost NAS response'), { code: 'ECONNRESET' });
        },
    });
    assert.equal(uncertain.results[0].recoveryRequired, true);
    assert.equal(database.getConnection().prepare('SELECT tags FROM files WHERE path = ?').get(database.normalizeFilePath(filePath)).tags, 'Tag');
    const [pending] = await listRecoveryRecords(recoveryDirectory);
    const recovery = await new Promise((resolve, reject) => {
        const worker = new Worker(new URL('./comicTagCleanup/worker.js', import.meta.url), { workerData: {
            action: 'resolveRecovery', recoveryId: pending.id, recoveryDirectory, dbPath,
        } });
        let result;
        worker.on('message', message => { if (message.type === 'error') reject(new Error(JSON.stringify(message.error))); if (message.type === 'result') result = message.result; });
        worker.once('error', reject);
        worker.once('exit', code => code === 0 && result ? resolve(result) : reject(new Error(`Worker exited: ${code}`)));
    });
    assert.equal(recovery.state, 'saved');
    assert.equal(recovery.warning, undefined);
    const recovered = database.getConnection().prepare('SELECT * FROM files WHERE path = ?').get(database.normalizeFilePath(filePath));
    assert.equal(recovered.tags, '');
    assert.equal(recovered.genre, 'Keep');
    for (const key of Object.keys(before).filter(key => !['genre', 'tags', 'mtime', 'size'].includes(key))) assert.deepEqual(recovered[key], before[key], key);
    assert.deepEqual(database.getConnection().prepare('SELECT * FROM reading_states').all(), readingBefore);
});
