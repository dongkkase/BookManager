import fs from 'node:fs/promises';
import path from 'node:path';
import { createHash } from 'node:crypto';
import { sameStat, checkCancelled, openArchive } from '../epubOptimizer/archive.js';
import { resolveSafePath } from './safePath.js';
import { archiveFingerprint, appendedFingerprint, verifyComicSource } from './verify.js';

const failure = code => Object.assign(new Error(code), { code });
const digest = bytes => createHash('sha256').update(bytes).digest('hex');
export const APPEND_LIMIT = 128 * 1024 * 1024;

export async function assertHandlePath(handle, filePath, expected) {
    const current = await fs.lstat(filePath);
    const opened = await handle.stat();
    if (!current.isFile() || current.isSymbolicLink() || current.nlink !== 1 || !sameStat(current, opened)
        || (expected && !sameStat(current, expected))) throw failure('SOURCE_CHANGED');
    return current;
}

export async function hashPrefix(handle, length, options = {}) {
    const hash = createHash('sha256');
    const buffer = Buffer.alloc(1024 * 1024);
    for (let position = 0; position < length;) {
        checkCancelled(options);
        const { bytesRead } = await handle.read(buffer, 0, Math.min(buffer.length, length - position), position);
        if (!bytesRead) throw failure('TAG_VERIFY_FAILED');
        hash.update(buffer.subarray(0, bytesRead));
        position += bytesRead;
    }
    return hash;
}

export async function readPreparedAppend(filePath, expectedBytes, expectedHash) {
    if (!Number.isSafeInteger(expectedBytes) || expectedBytes <= 0 || expectedBytes > APPEND_LIMIT) throw failure('TAG_VERIFY_FAILED');
    const stat = await fs.lstat(filePath);
    if (!stat.isFile() || stat.isSymbolicLink() || stat.nlink !== 1 || stat.size !== expectedBytes) throw failure('TAG_VERIFY_FAILED');
    await resolveSafePath(filePath, stat);
    const handle = await fs.open(filePath, 'r');
    try {
        // SMB can publish final timestamps when a newly written file is opened for reading.
        const opened = await assertHandlePath(handle, filePath);
        if (opened.size !== stat.size || opened.ino !== stat.ino || opened.dev !== stat.dev) throw failure('TAG_VERIFY_FAILED');
        const bytes = Buffer.alloc(expectedBytes);
        for (let offset = 0; offset < bytes.length;) {
            const { bytesRead } = await handle.read(bytes, offset, bytes.length - offset, offset);
            if (!bytesRead) throw failure('TAG_VERIFY_FAILED');
            offset += bytesRead;
        }
        if (digest(bytes) !== expectedHash) throw failure('TAG_VERIFY_FAILED');
        await assertHandlePath(handle, filePath, opened);
        return bytes;
    } finally { await handle.close(); }
}

export async function appendPrepared(handle, bytes, start, filePath, options = {}) {
    for (let offset = 0; offset < bytes.length;) {
        const stat = await assertHandlePath(handle, filePath);
        if (stat.size !== start + offset) throw failure('SOURCE_CHANGED');
        const { bytesWritten } = await handle.write(bytes, offset, Math.min(64 * 1024, bytes.length - offset), start + offset);
        if (!bytesWritten) throw failure('WRITE_FAILED');
        offset += bytesWritten;
        // Once writing starts, finish or preserve the journal; cancellation must not leave an unrecorded partial tail.
        await options.testHook?.('appendChunk', { written: offset, total: bytes.length });
    }
}

export async function recoverAppend(handle, created, records, record, options = {}) {
    const original = records.find(item => item.stage === 'original-verified');
    const prepared = records.find(item => item.stage === 'prepared');
    const initial = await assertHandlePath(handle, created.sourcePath);
    const size = original?.stat?.size;
    if (!Number.isSafeInteger(size) || size < 22 || initial.size < size
        || initial.ino !== original.stat.ino || initial.dev !== original.stat.dev) throw failure('TAG_RECOVERY_REQUIRED');
    const verifyOriginal = async (reader = handle) => {
        if (created.version !== 3) return (await hashPrefix(reader, size, options)).digest('hex');
        try {
            const archive = await openArchive(created.sourcePath, { archiveSize: size, localEntryFilter: () => false });
            if (archiveFingerprint(archive) !== original.originalHash) throw failure('TAG_RECOVERY_REQUIRED');
            await verifyComicSource(reader, archive, options);
            return original.originalHash;
        } catch (error) {
            if (error.code === 'TASK_CANCELLED') throw error;
            throw failure('TAG_RECOVERY_REQUIRED');
        }
    };
    if (await verifyOriginal() !== original.originalHash) throw failure('TAG_RECOVERY_REQUIRED');
    await assertHandlePath(handle, created.sourcePath, initial);
    if (initial.size === size) return { hash: original.originalHash, stat: initial };
    if (!records.some(item => item.stage === 'append-started') || !prepared
        || initial.size > size + prepared.appendBytes
        || created.outputPath !== path.join(path.dirname(created.version === 3 ? created.journalPath : created.sourcePath), `.bookmanager-tags-${created.id}`, 'append.bin')) throw failure('TAG_RECOVERY_REQUIRED');
    const payload = await readPreparedAppend(created.outputPath, prepared.appendBytes, prepared.appendHash);
    const outputHash = created.version === 3 ? appendedFingerprint(original.originalHash, prepared.appendHash)
        : (await hashPrefix(handle, size, options)).update(payload).digest('hex');
    if (outputHash !== prepared.outputHash) throw failure('TAG_RECOVERY_REQUIRED');
    const tailLength = initial.size - size;
    const buffer = Buffer.alloc(64 * 1024);
    for (let offset = 0; offset < tailLength;) {
        checkCancelled(options);
        const { bytesRead } = await handle.read(buffer, 0, Math.min(buffer.length, tailLength - offset), size + offset);
        if (!bytesRead || !buffer.subarray(0, bytesRead).equals(payload.subarray(offset, offset + bytesRead))) throw failure('TAG_RECOVERY_REQUIRED');
        offset += bytesRead;
    }
    await assertHandlePath(handle, created.sourcePath, initial);
    if (tailLength === payload.length) return { hash: prepared.outputHash, stat: initial };
    checkCancelled(options);
    // Only our exact, incomplete append may be removed. Unknown edits are never truncated.
    await record('rollback-started', { originalSize: size, partialSize: initial.size });
    await options.assertOwner();
    await assertHandlePath(handle, created.sourcePath, initial);
    await options.testHook?.('beforeRollback', { filePath: created.sourcePath });
    await options.assertOwner();
    await assertHandlePath(handle, created.sourcePath, initial);
    const writer = await fs.open(created.sourcePath, 'r+');
    try {
        await options.assertOwner();
        await assertHandlePath(writer, created.sourcePath, initial);
        await writer.truncate(size);
        await writer.sync();
    } finally { await writer.close(); }
    const reader = await fs.open(created.sourcePath, 'r');
    let restored;
    try {
        restored = await assertHandlePath(reader, created.sourcePath);
        if (restored.ino !== initial.ino || restored.dev !== initial.dev
            || restored.size !== size || await verifyOriginal(reader) !== original.originalHash) throw failure('TAG_RECOVERY_REQUIRED');
        await assertHandlePath(reader, created.sourcePath, restored);
    } finally { await reader.close(); }
    return { hash: original.originalHash, stat: restored };
}
