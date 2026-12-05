import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { EventEmitter } from 'node:events';
import { LibraryDB } from './database/library_db.js';
import { replaceZipEntry, listZipEntries, readZipEntry } from './core/zipArchive.js';
import { inspectComicTags, runCleanup } from './comicTagCleanup/core.js';
import { planTagAddition, inferTagToolNumbers, validateTagAdditions } from './comicTagCleanup/addition.js';
import { registerComicTagCleanupIpc } from './comicTagCleanup/ipc.js';
import { listRecoveryRecords, resolveRecoveryRecord } from './comicTagCleanup/safety.js';
import { mergeComicTagValues } from '../src/metadata/comicTagValues.js';

async function fixture(t, metadata = '<ComicInfo><Series>작품</Series><Genre>Fantasy, FANTASY</Genre><Tags>한글</Tags><Title>Keep</Title><Pages><Page Image="0" Bookmark="keep"/></Pages></ComicInfo>') {
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'comic-tag-add-')));
    t.after(() => fs.rm(directory, { recursive: true, force: true }));
    const filePath = path.join(directory, '작품 03권.cbz');
    await fs.writeFile(filePath, Buffer.alloc(0));
    await replaceZipEntry(filePath, 'page.jpg', 'image bytes');
    if (metadata) await replaceZipEntry(filePath, 'ComicInfo.xml', metadata);
    return { directory, filePath, before: await fs.readFile(filePath) };
}

test('addition deduplicates case and Unicode variants without splitting slash tags', () => {
    assert.equal(mergeComicTagValues('Fantasy, FANTASY, 한글', `Ｆａｎｔａｓｙ, ${'한글'.normalize('NFD')}, Action/Adventure\n완결`), 'Fantasy, 한글, Action/Adventure, 완결');
    for (const value of [null, [], { Notes: 'bad' }, { Tags: 12 }, { Genre: 'a\0b' }, { Tags: 'x'.repeat(20001) }]) {
        assert.throws(() => validateTagAdditions(value), { code: 'TAG_INVALID_PLAN' });
    }
    assert.throws(() => validateTagAdditions({ Tags: 'x' }, 'true'), { code: 'TAG_INVALID_PLAN' });
});

test('number inference keeps filename gaps, groups matching series and leaves ambiguous totals alone', () => {
    const book = (filePath, fields = {}) => ({ path: filePath, stat: { size: 100 }, fields: { Genre: '', Tags: '', Volume: '', Number: '', Count: '', ...fields } });
    const files = [book('/one/작품 01권.cbz'), book('/one/작품 03권 (완결).cbz'), book('/one/다른 작품 09권.cbz'),
        book('/two/작품 02권.cbz'), book('/one/웹툰 001화.cbz'), book('/one/웹툰 010화.cbz')];
    const plan = planTagAddition(files, {}, { autoNumber: true });
    assert.deepEqual(plan.targets[0].changes, { Volume: '1', Count: '3' });
    assert.deepEqual(plan.targets[1].changes, { Volume: '3', Count: '3' });
    assert.equal(plan.targets[2].changes.Count, '9');
    assert.equal(plan.targets[3].changes.Count, '3');
    assert.deepEqual(plan.targets[4].changes, { Number: '1', Count: '10' });
    assert.equal(inferTagToolNumbers('/one/작품 01-10권.cbz'), null);
    assert.equal(inferTagToolNumbers('/one/작품 1.5권.cbz'), null);
    assert.equal(inferTagToolNumbers('/one/작품 1.2.3화.cbz'), null);
    assert.deepEqual(inferTagToolNumbers('/one/작품 1.5화.cbz').fields, { Number: '1.5' });
    assert.deepEqual(inferTagToolNumbers('C:\\Books\\Story Vol. 02 Ch. 012.cbz').fields, { Volume: '2', Number: '12' });
    const mixed = planTagAddition([book('/one/작품 01권.cbz', { Series: '작품', Count: '20' }), book('/one/외전.cbz', { Series: '작품', Count: '20' })], { Tags: '완결' }, { autoNumber: true });
    assert.equal(mixed.numberSkipped, 2);
    assert.equal(mixed.targets[0].changes.Count, undefined);
    assert.equal(mixed.targets[1].changes.Volume, undefined);
    const untouched = planTagAddition(files, { Tags: '완결' });
    assert.ok(untouched.targets.every(target => Object.keys(target.changes).join() === 'Tags'));
});

test('addition backs up original bytes, preserves pages and images, creates fields and is idempotent', async t => {
    const { filePath, before } = await fixture(t);
    const additions = { Genre: 'fantasy, Action', Tags: `${'한글'.normalize('NFD')}, 완결` };
    const plan = planTagAddition([await inspectComicTags(filePath, { mode: 'add' })], additions, { autoNumber: true });
    const result = await runCleanup(plan.targets);
    assert.equal(result.results[0].status, 'saved', JSON.stringify(result));
    assert.deepEqual(await fs.readFile(result.results[0].backupPath), before);
    const after = await fs.readFile(filePath);
    assert.deepEqual(after.subarray(0, before.length), before);
    const xml = readZipEntry(after, listZipEntries(after).find(entry => entry.name === 'ComicInfo.xml')).toString();
    assert.match(xml, /<Pages><Page Image="0" Bookmark="keep"\/><\/Pages>/);
    assert.match(xml, /<Title>Keep<\/Title>/);
    const current = await inspectComicTags(filePath, { mode: 'add' });
    assert.equal(current.fields.Genre, 'Fantasy, Action');
    assert.equal(current.fields.Tags, '한글, 완결');
    assert.equal(current.fields.Volume, '3');
    assert.equal(current.fields.Count, '3');
    assert.equal(planTagAddition([current], additions, { autoNumber: true }).count, 0);
    assert.ok(plan.growthBytes >= after.length - before.length);
});

test('addition creates missing XML and recovers incomplete appends to original bytes', async t => {
    const { filePath, before, directory } = await fixture(t, null);
    assert.equal(await inspectComicTags(filePath), null);
    const target = planTagAddition([await inspectComicTags(filePath, { mode: 'add' })], { Tags: '완결' }).targets[0];
    const recoveryDirectory = path.join(directory, 'recovery');
    const failed = await runCleanup([target], { backup: false, recoveryDirectory, appendFile: async (handle, bytes, start) => {
        await handle.write(bytes, 0, 15, start);
        throw Object.assign(new Error('lost connection'), { code: 'ECONNRESET' });
    } });
    assert.equal(failed.results[0].recoveryRequired, true);
    const [pending] = await listRecoveryRecords(recoveryDirectory);
    assert.equal((await resolveRecoveryRecord(recoveryDirectory, pending.id)).state, 'original');
    assert.deepEqual(await fs.readFile(filePath), before);
    const success = await runCleanup(planTagAddition([await inspectComicTags(filePath, { mode: 'add' })], { Tags: '완결' }).targets);
    assert.equal(success.results[0].status, 'saved', JSON.stringify(success));
    assert.equal((await inspectComicTags(filePath)).fields.Tags, '완결');
});

test('real addition IPC validates requests, owns plans and ignores injected changes at apply', async t => {
    const { filePath } = await fixture(t, null);
    let handler;
    const service = registerComicTagCleanupIpc({ ipcMain: { handle: (_, callback) => { handler = callback; } }, getLibraries: () => [], getDbPath: () => null });
    t.after(() => service.dispose());
    const sender = Object.assign(new EventEmitter(), { id: 1, isDestroyed: () => false, send: () => {} });
    const call = (action, payload = {}) => handler({ sender }, { action, ...payload });
    assert.equal((await call('scan', { paths: [filePath], mode: 'add' })).fileCount, 1);
    assert.equal((await call('preview', { additions: { Notes: 'bad' } })).code, 'TAG_INVALID_PLAN');
    const preview = await call('preview', { additions: { Tags: '완결' }, autoNumber: false });
    assert.equal(preview.count, 1);
    const saved = await call('apply', { previewId: preview.id, additions: { Tags: 'bad' }, autoNumber: true });
    assert.equal(saved.results[0].status, 'saved', JSON.stringify(saved));
    assert.equal((await inspectComicTags(filePath)).fields.Tags, '완결');
    assert.equal((await inspectComicTags(filePath, { mode: 'add' })).fields.Count, '');
    assert.equal((await call('apply', { previewId: preview.id })).code, 'TAG_RESCAN_REQUIRED');
});

test('missing ComicInfo inherits existing legacy metadata without altering the legacy XML', async t => {
    const { filePath } = await fixture(t, null);
    const legacy = '<ComicBook><Title>Legacy title</Title><Genre>Fantasy</Genre><Writer>Author</Writer></ComicBook>';
    await replaceZipEntry(filePath, 'ComicBook.xml', legacy);
    const file = await inspectComicTags(filePath, { mode: 'add' });
    assert.equal(file.fields.Genre, 'Fantasy');
    const result = await runCleanup(planTagAddition([file], { Tags: '완결' }).targets);
    assert.equal(result.results[0].status, 'saved', JSON.stringify(result));
    const archive = await fs.readFile(filePath);
    const entries = listZipEntries(archive);
    assert.equal(readZipEntry(archive, entries.find(entry => entry.name === 'ComicBook.xml')).toString(), legacy);
    const xml = readZipEntry(archive, entries.find(entry => entry.name === 'ComicInfo.xml')).toString();
    assert.match(xml, /<Title>Legacy title<\/Title>/);
    assert.match(xml, /<Writer>Author<\/Writer>/);
});

for (const outcome of ['normal', 'saved', 'original']) {
    test(`addition updates indexed numbers and preserves unrelated state after ${outcome} writes`, async t => {
        const { directory, filePath } = await fixture(t, '<ComicInfo><Genre>Fantasy</Genre><Tags>Keep</Tags></ComicInfo>');
        const dbPath = path.join(directory, 'library.db');
        const database = new LibraryDB({ dbPath });
        t.after(() => database.close());
        await database.upsertFileInfo({ path: filePath, ext: '.cbz', title: 'Keep title', genre: 'Fantasy', tags: 'Keep',
            volume: '99', number: '12', volume_count: '99', rating: '8', rating_override: '8',
            thumb_path: '/cache/cover.webp', comicinfo_version: 2 });
        await database.upsertReadingState(filePath, { pageIndex: 12, pageCount: 40 });
        const connection = database.getConnection();
        const row = () => connection.prepare('SELECT * FROM files WHERE path = ?').get(database.normalizeFilePath(filePath));
        const before = row();
        const readingBefore = connection.prepare('SELECT * FROM reading_states').all();
        const recoveryDirectory = path.join(directory, 'recovery');
        let handler;
        const service = registerComicTagCleanupIpc({ ipcMain: { handle: (_, callback) => { handler = callback; } },
            getLibraries: () => [], getDbPath: () => dbPath, getRecoveryDirectory: () => recoveryDirectory });
        t.after(() => service.dispose());
        const sender = Object.assign(new EventEmitter(), { id: 1, isDestroyed: () => false, send: () => {} });
        const call = (action, payload = {}) => handler({ sender }, { action, ...payload });
        if (outcome === 'normal') {
            await call('scan', { paths: [filePath], mode: 'add' });
            const preview = await call('preview', { additions: { Tags: '완결' }, autoNumber: true });
            const result = await call('apply', { previewId: preview.id });
            assert.equal(result.results[0].status, 'saved', JSON.stringify(result));
            assert.equal(result.results[0].warning, undefined);
        } else {
            const plan = planTagAddition([await inspectComicTags(filePath, { mode: 'add' })], { Tags: '완결' }, { autoNumber: true });
            const result = await runCleanup(plan.targets, { backup: false, recoveryDirectory, appendFile: async (handle, bytes, start) => {
                await handle.write(bytes, 0, outcome === 'saved' ? bytes.length : 15, start);
                throw Object.assign(new Error('lost connection'), { code: 'ECONNRESET' });
            } });
            assert.equal(result.results[0].recoveryRequired, true);
            const [pending] = await listRecoveryRecords(recoveryDirectory);
            const resolved = await call('resolveRecovery', { recoveryId: pending.id });
            assert.equal(resolved.state, outcome, JSON.stringify(resolved));
            assert.equal(resolved.warning, undefined);
        }
        const after = row();
        assert.equal(after.tags, outcome === 'original' ? 'Keep' : 'Keep, 완결');
        assert.equal(after.volume, outcome === 'original' ? before.volume : '3');
        assert.equal(after.volume_count, outcome === 'original' ? before.volume_count : '3');
        assert.equal(after.number, before.number);
        for (const key of Object.keys(before).filter(key => !['tags', 'volume', 'volume_count', 'mtime', 'size'].includes(key))) {
            assert.deepEqual(after[key], before[key], key);
        }
        assert.deepEqual(connection.prepare('SELECT * FROM reading_states').all(), readingBefore);
    });
}
