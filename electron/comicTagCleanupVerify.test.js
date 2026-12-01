import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { createHash, randomBytes } from 'node:crypto';
import { deflateRawSync } from 'node:zlib';
import test from 'node:test';
import { crc32, replaceZipEntryAppendOnly } from './core/zipArchive.js';
import { openArchive } from './epubOptimizer/archive.js';
import { verifyComicSource } from './comicTagCleanup/verify.js';
import { inspectComicTags, runCleanup } from './comicTagCleanup/core.js';
import { planCleanup, tagKey } from './comicTagCleanup/model.js';

function comic(entries) {
    const locals = [], records = [];
    let offset = 0;
    for (const { name, data, method = 0, descriptor = false } of entries) {
        const nameBytes = Buffer.from(name);
        const compressed = method === 8 ? deflateRawSync(data) : data;
        const header = Buffer.alloc(30), central = Buffer.alloc(46), extra = Buffer.from([1, 2, 3, 4]);
        header.writeUInt32LE(0x04034b50); header.writeUInt16LE(20, 4);
        header.writeUInt16LE(0x800 | (descriptor ? 8 : 0), 6); header.writeUInt16LE(method, 8);
        header.writeUInt32LE(crc32(data), 14); header.writeUInt32LE(compressed.length, 18); header.writeUInt32LE(data.length, 22);
        header.writeUInt16LE(nameBytes.length, 26); header.writeUInt16LE(extra.length, 28);
        central.writeUInt32LE(0x02014b50); central.writeUInt16LE(20, 4); header.copy(central, 6, 4, 28); central.writeUInt32LE(offset, 42);
        const trailer = Buffer.alloc(descriptor ? 16 : 0);
        if (descriptor) {
            trailer.writeUInt32LE(0x08074b50); header.copy(trailer, 4, 14, 26);
            header.fill(0, 14, 26);
        }
        locals.push(header, nameBytes, extra, compressed, trailer); records.push(central, nameBytes);
        offset += header.length + nameBytes.length + extra.length + compressed.length + trailer.length;
    }
    const central = Buffer.concat(records), end = Buffer.alloc(22), comment = Buffer.from('archive comment');
    end.writeUInt32LE(0x06054b50); end.writeUInt16LE(entries.length, 8); end.writeUInt16LE(entries.length, 10);
    end.writeUInt32LE(central.length, 12); end.writeUInt32LE(offset, 16); end.writeUInt16LE(comment.length, 20);
    return Buffer.concat([...locals, central, end, comment]);
}

async function fixture(t, entries) {
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'tag-verify-')));
    t.after(() => fs.rm(directory, { recursive: true, force: true }));
    const filePath = path.join(directory, 'book.cbz');
    const bytes = comic(entries);
    await fs.writeFile(filePath, bytes);
    const archive = await openArchive(filePath, { localEntryFilter: () => false });
    const handle = await fs.open(filePath, 'r');
    t.after(() => handle.close());
    return { filePath, bytes, archive, handle };
}

for (const method of [0, 8]) {
    test(`source CRC verification and hashing share sequential reads for method ${method}`, async t => {
        const data = randomBytes(16 * 1024);
        const entries = Array.from({ length: 300 }, (_, index) => ({ name: `pages/${index}.jpg`, data, method, descriptor: index % 2 === 0 }));
        entries.push({ name: 'empty/', data: Buffer.alloc(0) });
        const { handle, bytes, archive } = await fixture(t, entries);
        const read = handle.read.bind(handle);
        let calls = 0, readBytes = 0;
        t.mock.method(handle, 'read', async (buffer, offset, length, position) => {
            assert.ok(length <= 1024 * 1024, 'Read buffers must stay bounded');
            assert.equal(position, readBytes, 'Source validation must never reread or seek backwards');
            const result = await read(buffer, offset, length, position);
            calls += 1; readBytes += result.bytesRead;
            return result;
        });
        const hash = await verifyComicSource(handle, archive);
        assert.equal(hash.digest('hex'), createHash('sha256').update(bytes).digest('hex'));
        assert.equal(readBytes, bytes.length);
        assert.equal(calls, Math.ceil(bytes.length / (1024 * 1024)));
        t.diagnostic(`${entries.length} entries, ${calls} reads, ${readBytes} bytes read once`);
    });
}

for (const method of [0, 8]) {
    test(`method ${method} accepts partial reads and entries larger than the read buffer`, async t => {
        const { handle, bytes, archive } = await fixture(t, [
            { name: 'large.jpg', data: randomBytes(2 * 1024 * 1024 + 19), method },
            { name: 'last.jpg', data: Buffer.from('last image'), method },
        ]);
        const read = handle.read.bind(handle);
        t.mock.method(handle, 'read', (buffer, offset, length, position) => read(buffer, offset, Math.min(length, 13 * 1024), position));
        assert.equal((await verifyComicSource(handle, archive)).digest('hex'), createHash('sha256').update(bytes).digest('hex'));
    });
}

test('hash includes old metadata records and ZIP directories retained by repeated appends', async t => {
    const { filePath, handle } = await fixture(t, [{ name: 'ComicInfo.xml', data: Buffer.from('<ComicInfo><Genre>Old</Genre></ComicInfo>') }]);
    for (const genre of ['Next', 'Last']) await replaceZipEntryAppendOnly(filePath, 'ComicInfo.xml', `<ComicInfo><Genre>${genre}</Genre></ComicInfo>`);
    const archive = await openArchive(filePath, { localEntryFilter: () => false });
    const bytes = await fs.readFile(filePath);
    assert.equal((await verifyComicSource(handle, archive)).digest('hex'), createHash('sha256').update(bytes).digest('hex'));
});

for (const changed of ['signature', 'flags', 'method', 'crc', 'compressed-size', 'size', 'name', 'extra', 'data']) {
    test(`sequential verification rejects changed ${changed}`, async t => {
        const { filePath, handle, bytes, archive } = await fixture(t, [{ name: 'page.jpg', data: Buffer.from('image bytes') }]);
        const positions = { signature: 0, flags: 6, method: 8, crc: 14, 'compressed-size': 18, size: 22, name: 30, extra: 28, data: 30 + 8 + 4 };
        bytes[positions[changed]] ^= 255;
        await fs.writeFile(filePath, bytes);
        await assert.rejects(verifyComicSource(handle, archive), { code: 'EPUB_INVALID' });
    });
}

test('deflated size and CRC failures cannot pass the combined verification', async t => {
    const { handle, archive } = await fixture(t, [{ name: 'page.jpg', data: Buffer.alloc(2 * 1024 * 1024, 65), method: 8, descriptor: true }]);
    archive.entries[0].uncompressedSize -= 1;
    await assert.rejects(verifyComicSource(handle, archive), { code: 'EPUB_INVALID' });
    archive.entries[0].uncompressedSize += 1;
    archive.entries[0].crc ^= 1;
    await assert.rejects(verifyComicSource(handle, archive), { code: 'EPUB_INVALID' });
});

for (const mode of ['cancel', 'truncated', 'read-error']) {
    test(`source ${mode} stops verification before a hash can be accepted`, async t => {
        const { handle, archive } = await fixture(t, [{ name: 'page.jpg', data: randomBytes(2 * 1024 * 1024), method: 8 }]);
        const read = handle.read.bind(handle);
        let reads = 0;
        t.mock.method(handle, 'read', async (...args) => {
            reads += 1;
            if (reads === 2 && mode === 'read-error') throw Object.assign(new Error('read failed'), { code: 'EIO' });
            if (reads === 2 && mode === 'truncated') return { bytesRead: 0 };
            return read(...args);
        });
        await assert.rejects(verifyComicSource(handle, archive, { shouldCancel: () => mode === 'cancel' && reads > 0 }),
            { code: mode === 'cancel' ? 'TASK_CANCELLED' : mode === 'read-error' ? 'EIO' : 'EPUB_INVALID' });
    });
}

test('a silently corrupted backup is not published or used to authorize a save', async t => {
    const { filePath, bytes } = await fixture(t, [{ name: 'ComicInfo.xml', data: Buffer.from('<ComicInfo><Genre>Remove, Keep</Genre></ComicInfo>') }]);
    const target = planCleanup([await inspectComicTags(filePath)], [tagKey('Genre', 'Remove')]).targets[0];
    const damaged = Buffer.from(bytes); damaged[40] ^= 255;
    t.mock.method(fs, 'copyFile', async (_source, destination) => fs.writeFile(destination, damaged));
    const result = await runCleanup([target]);
    assert.equal(result.results[0].code, 'TAG_VERIFY_FAILED');
    assert.equal(result.results[0].backupPath, undefined);
    assert.equal(result.results[0].replacementAttempted, false);
    assert.deepEqual(await fs.readFile(filePath), bytes);
});

for (const backup of [false, true]) {
    test(`metadata save deletes all selected fields without reading image payloads (backup: ${backup})`, async t => {
        const { filePath } = await fixture(t, [
            { name: 'ComicInfo.xml', data: Buffer.from('<ComicInfo><Title>Keep</Title><Genre>광고</Genre><Tags>광고, 제거</Tags></ComicInfo>') },
            { name: 'page.jpg', data: Buffer.alloc(16 * 1024 * 1024, 42) },
        ]);
        const ids = [tagKey('Genre', '광고'), tagKey('Tags', '광고'), tagKey('Tags', '제거')];
        const target = planCleanup([await inspectComicTags(filePath)], ids).targets[0];
        const open = fs.open.bind(fs);
        let readBytes = 0;
        t.mock.method(fs, 'open', async (name, flags, ...args) => {
            const handle = await open(name, flags, ...args);
            if (name.endsWith('.cbz')) {
                const read = handle.read.bind(handle);
                t.mock.method(handle, 'read', async (...args) => {
                    const result = await read(...args);
                    readBytes += result.bytesRead;
                    return result;
                });
            }
            return handle;
        });
        const result = await runCleanup([target], { backup });
        assert.equal(result.results[0].status, 'saved');
        assert.ok(readBytes < 1024 * 1024, `Read ${readBytes} bytes while saving metadata`);
        const checked = await inspectComicTags(filePath, { metadataOnly: true });
        assert.deepEqual(checked.fields, { Genre: '', Tags: '' });
        assert.equal(planCleanup([checked], ids).count, 0);
    });
}

test('NAS timestamps finalized on opening new backup and preparation files do not prevent saving', async t => {
    const { filePath } = await fixture(t, [{ name: 'ComicInfo.xml', data: Buffer.from('<ComicInfo><Genre>Remove, Keep</Genre></ComicInfo>') }]);
    const target = planCleanup([await inspectComicTags(filePath)], [tagKey('Genre', 'Remove')]).targets[0];
    const open = fs.open.bind(fs);
    const changed = new Set();
    t.mock.method(fs, 'open', async (name, flags, ...args) => {
        const handle = await open(name, flags, ...args);
        if (flags === 'r' && !changed.has(name) && (name.endsWith('append.bin') || name.includes(`${path.sep}bak${path.sep}`) && name.endsWith('.cbz'))) {
            changed.add(name);
            const stat = await handle.stat();
            await fs.utimes(name, stat.atime, new Date(stat.mtimeMs + 2000));
        }
        return handle;
    });
    const result = await runCleanup([target]);
    assert.equal(result.results[0].status, 'saved');
    assert.equal(changed.size, 2);
    assert.equal((await inspectComicTags(filePath)).fields.Genre, 'Keep');
});

for (const backup of [false, true]) {
    test(`post-save verification closes a writer with stale NAS timestamps before reading (backup: ${backup})`, async t => {
        const { filePath } = await fixture(t, [{ name: 'ComicInfo.xml', data: Buffer.from('<ComicInfo><Genre>Remove, Keep</Genre></ComicInfo>') }]);
        const target = planCleanup([await inspectComicTags(filePath)], [tagKey('Genre', 'Remove')]).targets[0];
        const open = fs.open.bind(fs);
        let writerClosed = false;
        let written = false;
        t.mock.method(fs, 'open', async (name, flags, ...args) => {
            const handle = await open(name, flags, ...args);
            if (name === filePath && flags === 'r+') {
                const stat = handle.stat.bind(handle);
                const write = handle.write.bind(handle);
                const close = handle.close.bind(handle);
                t.mock.method(handle, 'write', async (...args) => {
                    const result = await write(...args);
                    written = true;
                    return result;
                });
                t.mock.method(handle, 'stat', async () => {
                    const current = await stat();
                    if (written) { current.mtimeMs = target.stat.mtimeMs; current.ctimeMs = target.stat.ctimeMs; }
                    return current;
                });
                t.mock.method(handle, 'close', async () => {
                    await close();
                    const current = await fs.stat(filePath);
                    await fs.utimes(filePath, current.atime, new Date(current.mtimeMs + 2000));
                    writerClosed = true;
                });
            }
            return handle;
        });
        const result = await runCleanup([target], { backup, onProgress: progress => {
            if (progress.stage === 'verifyOutput') assert.equal(writerClosed, true);
        } });
        assert.equal(result.results[0].status, 'saved', JSON.stringify(result));
        assert.equal(writerClosed, true);
        assert.equal((await inspectComicTags(filePath)).fields.Genre, 'Keep');
        assert.equal(result.results[0].stat.mtimeMs, (await fs.stat(filePath)).mtimeMs);
    });
}

for (const mode of ['replaced-file', 'close-error']) {
    test(`post-save ${mode} remains unresolved and does not update the library`, async t => {
        const { filePath } = await fixture(t, [{ name: 'ComicInfo.xml', data: Buffer.from('<ComicInfo><Genre>Remove, Keep</Genre></ComicInfo>') }]);
        const target = planCleanup([await inspectComicTags(filePath)], [tagKey('Genre', 'Remove')]).targets[0];
        const open = fs.open.bind(fs);
        let injected = false;
        let updated = false;
        t.mock.method(fs, 'open', async (name, flags, ...args) => {
            const handle = await open(name, flags, ...args);
            if (name === filePath && flags === 'r+' && !injected) {
                injected = true;
                const close = handle.close.bind(handle);
                t.mock.method(handle, 'close', async () => {
                    await close();
                    if (mode === 'close-error') throw Object.assign(new Error('Lost close response'), { code: 'ECONNRESET' });
                    const saved = await fs.readFile(filePath);
                    await fs.rename(filePath, filePath + '.old');
                    await fs.writeFile(filePath, saved);
                });
            }
            return handle;
        });
        const result = await runCleanup([target], { backup: false, updateMetadata: () => { updated = true; } });
        assert.equal(injected, true);
        assert.equal(result.results[0].status, 'error');
        assert.equal(result.results[0].code, mode === 'close-error' ? 'ECONNRESET' : 'SOURCE_CHANGED');
        assert.equal(result.results[0].committed, true);
        assert.equal(result.results[0].recoveryRequired, true);
        assert.equal(updated, false);
    });
}
