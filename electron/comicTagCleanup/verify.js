import { createHash } from 'node:crypto';
import { Readable } from 'node:stream';
import { createInflateRaw } from 'node:zlib';
import { checkCancelled } from '../epubOptimizer/archive.js';

const invalid = () => Object.assign(new Error('EPUB_INVALID'), { code: 'EPUB_INVALID' });

export function archiveFingerprint(archive) {
    const hash = createHash('sha256');
    for (const entry of archive.entries) hash.update(entry.centralRecord);
    return hash.update(archive.comment).digest('hex');
}

export function appendedFingerprint(originalHash, appendHash) {
    return createHash('sha256').update(`${originalHash}:${appendHash}`).digest('hex');
}
const crcTable = new Uint32Array(256);
for (let index = 0; index < crcTable.length; index += 1) {
    let value = index;
    for (let bit = 0; bit < 8; bit += 1) value = value & 1 ? 0xedb88320 ^ (value >>> 1) : value >>> 1;
    crcTable[index] = value >>> 0;
}

// Hash the same bounded, sequential reads used to validate headers and image contents.
export async function verifyComicSource(handle, archive, options = {}) {
    const hash = createHash('sha256');
    const buffer = Buffer.alloc(1024 * 1024);
    let position = 0;
    let buffered = 0;
    let consumed = 0;
    async function* chunks(length, copy = false) {
        if (!Number.isSafeInteger(length) || length < 0 || position + length > archive.stat.size) throw invalid();
        while (length) {
            checkCancelled(options);
            if (consumed === buffered) {
                const result = await handle.read(buffer, 0, Math.min(buffer.length, archive.stat.size - position), position);
                if (!result.bytesRead) throw invalid();
                buffered = result.bytesRead;
                consumed = 0;
                hash.update(buffer.subarray(0, buffered));
            }
            const count = Math.min(length, buffered - consumed);
            const chunk = buffer.subarray(consumed, consumed + count);
            consumed += count;
            position += count;
            length -= count;
            // Inflaters may retain input while the reader fills its next buffer.
            yield copy ? Buffer.from(chunk) : chunk;
        }
    }
    const skipTo = async end => { for await (const chunk of chunks(end - position)) { /* Included in the archive hash. */ } };
    const read = async length => {
        const result = Buffer.alloc(length);
        let offset = 0;
        for await (const chunk of chunks(length)) { chunk.copy(result, offset); offset += chunk.length; }
        return result;
    };

    for (let index = 0; index < archive.entries.length; index += 1) {
        checkCancelled(options);
        const entry = archive.entries[index];
        const next = archive.entries[index + 1]?.localHeaderOffset ?? archive.centralOffset;
        await skipTo(entry.localHeaderOffset);
        const local = await read(30);
        if (local.readUInt32LE(0) !== 0x04034b50 || local.readUInt16LE(6) !== entry.flags || local.readUInt16LE(8) !== entry.method) throw invalid();
        const nameLength = local.readUInt16LE(26);
        const extraLength = local.readUInt16LE(28);
        const dataStart = position + nameLength + extraLength;
        if (dataStart + entry.compressedSize > next || next <= entry.localHeaderOffset) throw invalid();
        if (!(await read(nameLength)).equals(entry.nameBuffer)) throw invalid();
        if (!(entry.flags & 8) && (local.readUInt32LE(14) !== entry.crc || local.readUInt32LE(18) !== entry.compressedSize || local.readUInt32LE(22) !== entry.uncompressedSize)) throw invalid();
        await skipTo(dataStart);
        if (!entry.compressedSize) {
            if (entry.uncompressedSize || entry.crc) throw invalid();
            continue;
        }
        let size = 0;
        let crc = 0xffffffff;
        const verifyChunk = chunk => {
            checkCancelled(options);
            size += chunk.length;
            if (size > entry.uncompressedSize) throw invalid();
            for (let offset = 0; offset < chunk.length; offset += 1) crc = crcTable[(crc ^ chunk[offset]) & 255] ^ (crc >>> 8);
        };
        if (entry.method === 0) {
            for await (const chunk of chunks(entry.compressedSize)) verifyChunk(chunk);
        } else {
            const source = Readable.from(chunks(entry.compressedSize, true), { objectMode: false, highWaterMark: buffer.length });
            const inflater = source.pipe(createInflateRaw({ chunkSize: 64 * 1024 }));
            source.on('error', error => inflater.destroy(error));
            try {
                for await (const chunk of inflater) verifyChunk(chunk);
            } finally {
                source.destroy();
                inflater.destroy();
            }
        }
        if (size !== entry.uncompressedSize || ((crc ^ 0xffffffff) >>> 0) !== entry.crc) throw invalid();
    }
    await skipTo(archive.stat.size);
    return hash;
}
