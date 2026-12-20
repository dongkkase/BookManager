import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { spawnSync } from 'node:child_process';
import { replaceZipEntry, listZipEntries, readZipEntry } from './core/zipArchive.js';
import { inspectComicTags, scanComicTags, cleanComicTags, runCleanup, patchTags } from './comicTagCleanup/core.js';
import { tagKey, planCleanup, summarizeTags } from './comicTagCleanup/model.js';
import { parseComicXmlDocument } from './comicInfoXml.js';
import { XMLSerializer } from '@xmldom/xmldom';
import { listRecoveryRecords, resolveRecoveryRecord } from './comicTagCleanup/safety.js';

const xml = `<?xml version="1.0" encoding="utf-8"?>
<ComicInfo xmlns:c="urn:test" c:source="keep">
    <Title>A &amp; B</Title><Genre>Action, Unwanted, Action/Adventure</Genre>
    <Tags><![CDATA[Unwanted, Wanted, unwanted]]></Tags>
    <CommunityRating>4.50</CommunityRating><AgeRating>Custom label</AgeRating>
    <Pages><Page Image="0" Bookmark="Keep" c:flag="true"/></Pages>
    <!-- keep --><c:Extra><Genre>Unwanted</Genre></c:Extra>
</ComicInfo>`;
const selected = [tagKey('Genre', 'Unwanted'), tagKey('Tags', 'Unwanted')];

async function fixture(t, name = 'book.cbz', metadata = xml) {
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'comic-tag-cleanup-')));
    t.after(() => fs.rm(directory, { recursive: true, force: true }));
    const filePath = path.join(directory, name);
    await fs.writeFile(filePath, Buffer.alloc(0));
    await replaceZipEntry(filePath, 'nested/ComicInfo.xml', metadata);
    await replaceZipEntry(filePath, 'pages/001.jpg', Buffer.from(Array.from({ length: 8192 }, (_, i) => i % 251)));
    await replaceZipEntry(filePath, 'ComicBook.xml', '<ComicBook><Genre>Unwanted</Genre></ComicBook>');
    const archive = await fs.readFile(filePath);
    const comment = Buffer.from('Original archive comment');
    archive.writeUInt16LE(comment.length, archive.length - 2);
    await fs.writeFile(filePath, Buffer.concat([archive, comment]));
    const before = await fs.readFile(filePath);
    const inspected = await inspectComicTags(filePath);
    const target = planCleanup([inspected], selected).targets[0];
    return { directory, filePath, before, target };
}

const entryBytes = (data, name) => readZipEntry(data, listZipEntries(data).find(entry => entry.name === name));

test('cleanup changes only selected whole fields and preserves all unrelated XML nodes and values', () => {
    const updated = patchTags(xml, { Genre: 'Action, Action/Adventure', Tags: 'Wanted, unwanted' });
    const serializer = new XMLSerializer();
    const unrelated = source => Array.from(parseComicXmlDocument(source).documentElement.childNodes)
        .filter(node => !['Genre', 'Tags'].includes(node.nodeName)).map(node => serializer.serializeToString(node));
    assert.deepEqual(unrelated(updated), unrelated(xml));
    assert.match(updated, /<CommunityRating>4.50<\/CommunityRating>/);
    assert.match(updated, /<c:Extra><Genre>Unwanted<\/Genre>/);
    assert.equal(Array.from(parseComicXmlDocument(patchTags(xml, { Genre: '' })).documentElement.childNodes).some(node => node.nodeName === 'Genre'), false);
});

test('tag counts are per file, fields are separate and slash/case differences are preserved', () => {
    const files = [{ path: '/one.cbz', stat: { size: 12 }, fields: { Genre: 'A, A, A/B', Tags: 'a, A' } },
        { path: '/two.cbz', stat: { size: 20 }, fields: { Genre: 'A', Tags: '' } }];
    const summary = summarizeTags(files);
    assert.equal(summary.find(item => item.id === tagKey('Genre', 'A')).count, 2);
    const plan = planCleanup(files, [tagKey('Genre', 'A')]);
    assert.equal(plan.count, 2);
    assert.equal(plan.backupBytes, 32);
    assert.equal(plan.targets[0].changes.Genre, 'A/B');
    assert.equal(plan.targets[0].changes.Tags, undefined);
    assert.equal(plan.temporaryBytes, 2 * 1024 * 1024);
    assert.equal(plan.growthBytes, 4 * 1024 * 1024);
});

test('verified cleanup retains an identical full backup, image bytes, legacy XML and original XML location', async t => {
    const { filePath, before, target, directory } = await fixture(t);
    const result = await cleanComicTags(target);
    assert.equal(result.status, 'saved');
    assert.deepEqual(await fs.readFile(result.backupPath), before);
    const after = await fs.readFile(filePath);
    assert.deepEqual(entryBytes(after, 'pages/001.jpg'), entryBytes(before, 'pages/001.jpg'));
    assert.deepEqual(entryBytes(after, 'ComicBook.xml'), entryBytes(before, 'ComicBook.xml'));
    assert.match(entryBytes(after, 'nested/ComicInfo.xml').toString(), /<Genre>Action, Action\/Adventure<\/Genre>/);
    assert.match(entryBytes(after, 'nested/ComicInfo.xml').toString(), /<Tags>Wanted, unwanted<\/Tags>/);
    const record = JSON.parse(await fs.readFile(path.join(path.dirname(result.backupPath), 'original.json'), 'utf8'));
    assert.equal(record.sourcePath, filePath);
    assert.equal(record.version, 3);
    assert.equal(record.archiveHash.length, 64);
    assert.ok(await fs.stat(path.join(path.dirname(result.backupPath), 'committed.json')));
    assert.equal((await fs.readdir(directory)).some(name => name.startsWith('.bookmanager-tags-')), false);
    assert.equal(planCleanup([(await inspectComicTags(filePath))], selected).count, 0);
});

test('scan is read-only, deduplicates overlapping roots and excludes backups and symbolic links', async t => {
    const { filePath, before, directory } = await fixture(t);
    await fs.mkdir(path.join(directory, 'bak'));
    await fs.copyFile(filePath, path.join(directory, 'bak', 'copy.cbz'));
    await fs.symlink(filePath, path.join(directory, 'link.cbz'));
    const scan = await scanComicTags([directory, directory]);
    assert.equal(scan.scanned, 1);
    assert.equal(scan.files.length, 1);
    assert.equal(scan.tags.find(item => item.id === selected[0]).count, 1);
    assert.deepEqual(await fs.readFile(filePath), before);
});

test('corrupt output is rejected before replacement and retains a verified backup', async t => {
    const { filePath, before, target } = await fixture(t);
    let backupPath;
    await assert.rejects(cleanComicTags(target, { testHook: async (stage, files) => {
        if (stage !== 'beforeVerify') return;
        backupPath = files.backupPath;
        const bytes = await fs.readFile(files.outputPath);
        bytes[bytes.length - 1] ^= 255;
        await fs.writeFile(files.outputPath, bytes);
    } }), { code: 'TAG_VERIFY_FAILED' });
    assert.deepEqual(await fs.readFile(filePath), before);
    assert.deepEqual(await fs.readFile(backupPath), before);
});

test('cancellation immediately before commit preserves the original and retained backup', async t => {
    const { filePath, before, target } = await fixture(t);
    let cancel = false;
    let backupPath;
    await assert.rejects(cleanComicTags(target, { shouldCancel: () => cancel, testHook: async (stage, files) => {
        if (stage === 'beforeCommit') { cancel = true; backupPath = files.backupPath; }
    } }), { code: 'TASK_CANCELLED' });
    assert.deepEqual(await fs.readFile(filePath), before);
    assert.deepEqual(await fs.readFile(backupPath), before);
});

test('failed append never removes the original and never deletes its backup', async t => {
    const { filePath, before, target } = await fixture(t);
    let backupPath;
    await assert.rejects(cleanComicTags(target, { appendFile: async () => { throw Object.assign(new Error('locked'), { code: 'EACCES' }); } }), error => {
        backupPath = error.backupPath;
        return error.code === 'EACCES' && !error.committed;
    });
    assert.deepEqual(await fs.readFile(filePath), before);
    assert.deepEqual(await fs.readFile(backupPath), before);
});

test('incomplete backups are never presented as verified originals and no replacement is attempted', async t => {
    const { filePath, before, target } = await fixture(t);
    t.mock.method(fs, 'copyFile', async (_source, destination) => {
        await fs.writeFile(destination, before.subarray(0, 30));
        throw Object.assign(new Error('full'), { code: 'ENOSPC' });
    });
    const result = await runCleanup([target], { appendFile: () => assert.fail('An unverified backup must never permit replacement') });
    assert.equal(result.stopped, true);
    assert.equal(result.results[0].backupPath, undefined);
    assert.deepEqual(await fs.readFile(filePath), before);
});

test('metadata saving preserves existing image bytes without decoding or repairing them', async t => {
    const { directory, filePath, before } = await fixture(t);
    const bytes = Buffer.from(before);
    const image = listZipEntries(bytes).find(entry => entry.name === 'pages/001.jpg');
    const position = image.localHeaderOffset + 30 + bytes.readUInt16LE(image.localHeaderOffset + 26) + bytes.readUInt16LE(image.localHeaderOffset + 28);
    bytes[position] ^= 255;
    await fs.writeFile(filePath, bytes);
    const target = planCleanup([await inspectComicTags(filePath)], selected).targets[0];
    const saved = await cleanComicTags(target);
    assert.deepEqual((await fs.readFile(filePath)).subarray(0, bytes.length), bytes);
    assert.deepEqual(await fs.readFile(saved.backupPath), bytes);
    assert.equal((await inspectComicTags(filePath)).fields.Genre, target.changes.Genre);
});

test('batch cancellation includes a completed backup location and counts the interrupted file as remaining', async t => {
    const { target } = await fixture(t);
    let cancel = false;
    const result = await runCleanup([target], { shouldCancel: () => cancel, testHook: async stage => { if (stage === 'beforeCommit') cancel = true; } });
    assert.equal(result.cancelled, true);
    assert.equal(result.remaining, 1);
    assert.equal(result.results[0].status, 'cancelled');
    assert.ok(result.results[0].backupPath);
});

test('external changes after preview or during processing are never overwritten', async t => {
    const { filePath, before, target } = await fixture(t);
    let external;
    await assert.rejects(cleanComicTags(target, { testHook: async stage => {
        if (stage !== 'beforeCommit') return;
        await replaceZipEntry(filePath, 'other.txt', 'External edit');
        external = await fs.readFile(filePath);
    } }), { code: 'SOURCE_CHANGED' });
    assert.deepEqual(await fs.readFile(filePath), external);
    assert.notDeepEqual(external, before);
    await assert.rejects(cleanComicTags(target), { code: 'SOURCE_CHANGED' });
});

test('disk errors stop remaining files and index failures are reported separately from saved files', async t => {
    const first = await fixture(t, 'first.cbz');
    const second = await fixture(t, 'second.cbz');
    const result = await runCleanup([first.target, second.target], { appendFile: async () => { throw Object.assign(new Error('full'), { code: 'ENOSPC' }); } });
    assert.equal(result.stopped, true);
    assert.equal(result.remaining, 1);
    assert.deepEqual(await fs.readFile(first.filePath), first.before);
    assert.deepEqual(await fs.readFile(second.filePath), second.before);
    const saved = await runCleanup([second.target], { updateMetadata: async () => { throw new Error('database unavailable'); } });
    assert.equal(saved.results[0].status, 'saved');
    assert.equal(saved.results[0].warning, 'TAG_INDEX_FAILED');
});

test('malformed/duplicate metadata and hard links are excluded without modification', async t => {
    const { directory, filePath } = await fixture(t);
    await replaceZipEntry(filePath, 'ComicInfo.xml', xml);
    const before = await fs.readFile(filePath);
    await assert.rejects(inspectComicTags(filePath), { code: 'TAG_XML_AMBIGUOUS' });
    assert.deepEqual(await fs.readFile(filePath), before);
    await fs.link(filePath, path.join(directory, 'hardlink.cbz'));
    await assert.rejects(inspectComicTags(filePath), { code: 'TAG_UNSAFE_PATH' });
    assert.throws(() => patchTags('<ComicInfo><Genre><custom>value</custom></Genre></ComicInfo>', { Genre: '' }), { code: 'TAG_XML_AMBIGUOUS' });
});

test('planning 30,000 files keeps exact counts and limits the preview to 20 examples', () => {
    const files = Array.from({ length: 30000 }, (_, index) => ({ path: `/library/${index}.cbz`, stat: { size: 100 }, fields: { Genre: 'Keep, Remove', Tags: 'Keep' } }));
    const summary = summarizeTags(files);
    assert.equal(summary.find(tag => tag.id === tagKey('Genre', 'Remove')).count, 30000);
    const result = planCleanup(files, [tagKey('Genre', 'Remove')]);
    assert.equal(result.count, 30000);
    assert.equal(result.backupBytes, 3000000);
    assert.equal(result.samples.length, 20);
});

for (const stage of ['beforeCommit', 'afterCommit']) {
    test(`process exit ${stage} leaves a complete original backup and a readable source path`, async t => {
        const { filePath, before, target, directory } = await fixture(t);
        const script = `import { cleanComicTags } from ${JSON.stringify(new URL('./comicTagCleanup/core.js', import.meta.url).href)};
await cleanComicTags(${JSON.stringify(target)}, { testHook: async stage => { if (stage === ${JSON.stringify(stage)}) process.exit(19); } });`;
        const child = spawnSync(process.execPath, ['--input-type=module', '-e', script], { encoding: 'utf8', timeout: 10000 });
        assert.equal(child.status, 19, child.stderr);
        const folders = await fs.readdir(path.join(directory, 'bak'));
        assert.equal(folders.length, 1);
        const backupDirectory = path.join(directory, 'bak', folders[0]);
        assert.deepEqual(await fs.readFile(path.join(backupDirectory, 'book.cbz')), before);
        const journals = await fs.readdir(path.join(directory, '.bookmanager-tag-recovery'));
        const journal = journals.find(name => name.endsWith('.jsonl'));
        assert.match(await fs.readFile(path.join(directory, '.bookmanager-tag-recovery', journal), 'utf8'), /"stage":"prepared"/);
        await assert.rejects(inspectComicTags(filePath), { code: 'TAG_RECOVERY_REQUIRED' });
        const scan = await scanComicTags([directory]);
        assert.equal(scan.scanned, 1);
        assert.equal(scan.issueCount, 1);
        assert.equal(scan.files.length, 0);
        const recoveryDirectory = path.join(directory, '.bookmanager-tag-recovery');
        const pending = await listRecoveryRecords(recoveryDirectory);
        assert.equal(pending.length, 1);
        await resolveRecoveryRecord(recoveryDirectory, pending[0].id);
        const current = await inspectComicTags(filePath);
        assert.equal(current.fields.Genre, stage === 'beforeCommit' ? target.fields.Genre : target.changes.Genre);
        if (stage === 'beforeCommit') assert.deepEqual(await fs.readFile(filePath), before);
    });
}
