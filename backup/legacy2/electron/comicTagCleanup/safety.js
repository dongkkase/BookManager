import fs from 'node:fs/promises';
import path from 'node:path';
import { createHash, randomUUID } from 'node:crypto';
import os from 'node:os';
import { fingerprintFile, sameStat, checkCancelled, openArchive } from '../epubOptimizer/archive.js';
import { recoverAppend } from './append.js';
import { archiveFingerprint, verifyComicSource } from './verify.js';
import { resolveSafePath } from './safePath.js';

const failure = code => Object.assign(new Error(code), { code });
export const MARKER_PREFIX = '.bookmanager-tag-cleanup-';

export function comparablePath(value, platform = process.platform) {
    if (platform !== 'win32') return path.posix.resolve(value);
    let normalized = path.win32.normalize(value);
    if (/^\\\\\?\\UNC\\/i.test(normalized)) normalized = `\\\\${normalized.slice(8)}`;
    else if (/^\\\\\?\\[a-z]:\\/i.test(normalized)) normalized = normalized.slice(4);
    return normalized.toLowerCase();
}

export function markerFor(filePath, platform = process.platform) {
    const paths = platform === 'win32' ? path.win32 : path.posix;
    const name = paths.basename(comparablePath(filePath, platform)).normalize('NFC').toLowerCase();
    const hash = createHash('sha256').update(name).digest('hex').slice(0, 32);
    return paths.join(paths.dirname(filePath), `${MARKER_PREFIX}${hash}.json`);
}

export async function assertNoPendingCleanup(filePath) {
    const markerPath = markerFor(filePath);
    try { await fs.lstat(markerPath); }
    catch (error) { if (error.code === 'ENOENT') return; throw error; }
    throw Object.assign(failure('TAG_RECOVERY_REQUIRED'), { markerPath });
}

export async function syncFile(filePath) {
    const handle = await fs.open(filePath, 'r+');
    try { await handle.sync(); }
    finally { await handle.close(); }
}

export async function syncDirectory(directory, platform = process.platform) {
    if (platform === 'win32') return false;
    let handle;
    try {
        handle = await fs.open(directory, 'r');
        await handle.sync();
        return true;
    } catch (error) {
        if (['EINVAL', 'ENOTSUP', 'EOPNOTSUPP', 'ENOSYS'].includes(error.code)) return false;
        throw error;
    } finally { await handle?.close(); }
}

export function checkAvailableSpace(space, required) {
    const { bavail, bsize } = space;
    const valid = value => typeof value === 'bigint' ? value >= 0n : Number.isSafeInteger(value) && value >= 0;
    if (!valid(bavail) || !valid(bsize) || !bsize || !Number.isSafeInteger(required) || required < 0) throw failure('TAG_SPACE_UNKNOWN');
    if (BigInt(bavail) * BigInt(bsize) < BigInt(required)) throw failure('ENOSPC');
}

async function safeDirectory(directory) {
    await fs.mkdir(directory, { recursive: true });
    const stat = await fs.lstat(directory);
    if (!stat.isDirectory() || stat.isSymbolicLink()) throw failure('TAG_UNSAFE_PATH');
    return resolveSafePath(directory, stat);
}

export async function createCleanupTransaction(filePath, recoveryDirectory, options = {}) {
    const id = randomUUID();
    const directory = path.dirname(filePath);
    const markerPath = markerFor(filePath);
    const backup = options.backup !== false;
    const backupDirectory = backup ? path.join(directory, 'bak', `tag-cleanup-${id}`) : null;
    const journalRoot = await safeDirectory(recoveryDirectory || path.join(directory, '.bookmanager-tag-recovery'));
    const temporaryDirectory = path.join(options.version === 3 ? journalRoot : directory, `.bookmanager-tags-${id}`);
    const journalPath = path.join(journalRoot, `${id}.jsonl`);
    const method = options.method === 'append' ? 'append' : 'replace';
    const details = { version: method === 'append' ? (options.version === 3 ? 3 : 2) : 1, method, id, host: os.hostname(), pid: process.pid, sourcePath: filePath, markerPath, backup, backupDirectory,
        backupPath: backup ? path.join(backupDirectory, path.basename(filePath)) : null,
        temporaryDirectory, outputPath: path.join(temporaryDirectory, method === 'append' ? 'append.bin' : 'result.cbz'), journalPath };
    let marker;
    try { marker = await fs.open(markerPath, 'wx', 0o600); }
    catch (error) {
        if (error.code === 'EEXIST') throw Object.assign(failure('TAG_RECOVERY_REQUIRED'), { markerPath });
        throw error;
    }
    const assertOwner = async () => {
        const stat = await fs.lstat(markerPath);
        if (!stat.isFile() || stat.isSymbolicLink() || stat.size > 32768) throw failure('TAG_RECOVERY_REQUIRED');
        const current = JSON.parse(await fs.readFile(markerPath, 'utf8'));
        if (current.id !== id) throw failure('TAG_RECOVERY_REQUIRED');
    };
    const release = async () => {
        await assertOwner();
        await fs.unlink(markerPath);
        await syncDirectory(directory);
    };
    let journal;
    try {
        await marker.writeFile(`${JSON.stringify(details)}\n`);
        await marker.sync();
        await marker.close();
        marker = null;
        await syncDirectory(directory);
        journal = await fs.open(journalPath, 'wx', 0o600);
        const record = async (stage, data = {}) => {
            await journal.writeFile(`${JSON.stringify({ stage, at: new Date().toISOString(), ...data })}\n`);
            await journal.sync();
        };
        await record('created', details);
        await syncDirectory(journalRoot);
        return { ...details, record, assertOwner, release, close: () => journal.close() };
    } catch (error) {
        await marker?.close().catch(() => {});
        await journal?.close().catch(() => {});
        error.markerPath = markerPath;
        error.journalPath = journalPath;
        error.recoveryRequired = true;
        throw error;
    }
}

export async function readPendingCleanup(markerPath) {
    const stat = await fs.lstat(markerPath);
    if (!stat.isFile() || stat.isSymbolicLink() || stat.size > 32768) throw failure('TAG_RECOVERY_REQUIRED');
    const record = JSON.parse(await fs.readFile(markerPath, 'utf8'));
    const directory = path.dirname(markerPath);
    if (typeof record.sourcePath !== 'string' || comparablePath(path.dirname(record.sourcePath)) !== comparablePath(directory)
        || comparablePath(markerFor(record.sourcePath)) !== comparablePath(markerPath)) throw failure('TAG_RECOVERY_REQUIRED');
    return { path: record.sourcePath, markerPath, journalPath: record.journalPath, backup: record.backup !== false,
        backupDirectory: record.backupDirectory, code: 'TAG_RECOVERY_REQUIRED' };
}

async function readJournal(journalPath) {
    const stat = await fs.lstat(journalPath);
    if (!stat.isFile() || stat.isSymbolicLink() || stat.size > 128 * 1024) throw failure('TAG_RECOVERY_REQUIRED');
    const records = [];
    for (const line of (await fs.readFile(journalPath, 'utf8')).split('\n').filter(Boolean)) {
        try { records.push(JSON.parse(line)); } catch { continue; }
    }
    return records;
}

async function removeFinishedTemporaryFiles(journalPath, records) {
    const created = records[0];
    const last = records.at(-1);
    if (created?.stage !== 'created' || !['completed', 'aborted', 'resolved'].includes(last?.stage)) return false;
    if (last.temporaryCleaned === true) return true;
    if (!/^[a-f0-9-]{36}$/i.test(created.id) || !path.isAbsolute(created.sourcePath || '')
        || path.basename(journalPath) !== `${created.id}.jsonl`) return false;
    const method = created.method || (created.version === 1 ? 'replace' : undefined);
    if (method === 'append' ? ![2, 3].includes(created.version) : method !== 'replace' || created.version !== 1) return false;
    const parent = created.version === 3 ? path.dirname(journalPath) : path.dirname(created.sourcePath);
    const directory = path.join(parent, `.bookmanager-tags-${created.id}`);
    const name = method === 'append' ? 'append.bin' : 'result.cbz';
    const outputPath = path.join(directory, name);
    if (created.temporaryDirectory !== directory || created.outputPath !== outputPath) return false;
    try {
        await fs.lstat(markerFor(created.sourcePath));
        return false;
    } catch (error) { if (error.code !== 'ENOENT') throw error; }
    // A missing NAS mount must not be mistaken for successful removal.
    const parentStat = await fs.lstat(parent);
    if (!parentStat.isDirectory() || parentStat.isSymbolicLink()) return false;
    await resolveSafePath(parent, parentStat);
    let stat;
    try { stat = await fs.lstat(directory); }
    catch (error) { if (error.code !== 'ENOENT') throw error; }
    if (stat) {
        if (!stat.isDirectory() || stat.isSymbolicLink()) return false;
        await resolveSafePath(directory, stat);
        const contents = await fs.readdir(directory);
        if (contents.some(item => item !== name)) return false;
        if (contents.includes(name)) {
            const outputStat = await fs.lstat(outputPath);
            if (!outputStat.isFile() || outputStat.isSymbolicLink() || outputStat.nlink !== 1) return false;
            await fs.unlink(outputPath);
        }
        await fs.rmdir(directory);
    }
    const journal = await fs.open(journalPath, 'a');
    try {
        await journal.writeFile(`\n${JSON.stringify({ ...last, at: new Date().toISOString(), temporaryCleaned: true })}\n`);
        await journal.sync();
    } finally { await journal.close(); }
    return true;
}

export async function cleanupFinishedTransaction(journalPath) {
    try {
        const canonical = await resolveSafePath(journalPath);
        return await removeFinishedTemporaryFiles(canonical, await readJournal(canonical));
    } catch { return false; }
}

export async function listRecoveryRecords(recoveryDirectory, options = {}) {
    if (!recoveryDirectory) return [];
    let entries;
    try { entries = await fs.readdir(recoveryDirectory); }
    catch (error) { if (error.code === 'ENOENT') return []; throw error; }
    const journalRoot = options.cleanupFinished ? await resolveSafePath(recoveryDirectory) : recoveryDirectory;
    const pending = [];
    for (const name of entries) {
        if (!/^[a-f0-9-]{36}\.jsonl$/i.test(name)) continue;
        const journalPath = path.join(journalRoot, name);
        const records = await readJournal(journalPath);
        const created = records[0];
        const last = records.at(-1);
        if (created?.stage !== 'created') continue;
        if (['completed', 'aborted', 'resolved'].includes(last?.stage)) {
            if (options.cleanupFinished) await removeFinishedTemporaryFiles(journalPath, records).catch(() => {});
            continue;
        }
        pending.push({ id: created.id, path: created.sourcePath, journalPath, backupDirectory: created.backupDirectory,
            backup: created.backup !== false, markerPath: created.markerPath, code: 'TAG_RECOVERY_REQUIRED' });
    }
    return pending;
}

export async function resolveRecoveryRecord(recoveryDirectory, id, options = {}) {
    if (!recoveryDirectory || typeof id !== 'string' || !/^[a-f0-9-]{36}$/i.test(id)) throw failure('TAG_INVALID_REQUEST');
    const journalPath = path.join(await resolveSafePath(recoveryDirectory), `${id}.jsonl`);
    const records = await readJournal(journalPath);
    const created = records[0];
    const last = records.at(-1);
    if (created?.stage !== 'created' || created.id !== id || !path.isAbsolute(created.sourcePath)
        || comparablePath(markerFor(created.sourcePath)) !== comparablePath(created.markerPath)) throw failure('TAG_RECOVERY_REQUIRED');
    if (created.version === 3 && created.journalPath !== journalPath) throw failure('TAG_RECOVERY_REQUIRED');
    if (['completed', 'aborted', 'resolved'].includes(last?.stage)) {
        await cleanupFinishedTransaction(journalPath);
        return { resolved: true };
    }
    if (created.method && !['append', 'replace'].includes(created.method)) throw failure('TAG_RECOVERY_REQUIRED');
    if (created.method === 'append' && (![2, 3].includes(created.version) || created.host !== os.hostname())) throw failure('TAG_RECOVERY_BUSY');
    if (!['failed', 'recovery-required'].includes(last?.stage)) {
        if (created.host !== os.hostname() || !Number.isSafeInteger(created.pid) || created.pid <= 0) throw failure('TAG_RECOVERY_BUSY');
        try { process.kill(created.pid, 0); throw failure('TAG_RECOVERY_BUSY'); }
        catch (error) { if (error.code !== 'ESRCH') throw failure('TAG_RECOVERY_BUSY'); }
    }
    const originalHash = records.find(record => record.stage === 'original-verified')?.originalHash;
    const outputHash = records.find(record => record.stage === 'prepared')?.outputHash;
    const backup = records.find(record => record.stage === 'backup-verified');
    const keepBackup = created.backup !== false;
    if (!originalHash || (keepBackup ? !backup || backup.backupPath !== created.backupPath
        : created.backupPath !== null || created.backupDirectory !== null || backup)) throw failure('TAG_RECOVERY_REQUIRED');
    const checkedHash = async filePath => {
        const before = await fs.lstat(filePath);
        if (!before.isFile() || before.isSymbolicLink() || before.nlink !== 1) throw failure('TAG_UNSAFE_PATH');
        await resolveSafePath(filePath, before);
        await syncFile(filePath);
        const flushed = await fs.lstat(filePath);
        if (['size', 'ino', 'dev'].some(key => before[key] !== flushed[key])) throw failure('SOURCE_CHANGED');
        let hash;
        if (created.version === 3) {
            const archive = await openArchive(filePath, { localEntryFilter: () => false });
            const handle = await fs.open(filePath, 'r');
            try { await verifyComicSource(handle, archive, options); }
            finally { await handle.close(); }
            hash = archiveFingerprint(archive);
        } else hash = await fingerprintFile(filePath, options);
        if (!sameStat(flushed, await fs.lstat(filePath))) throw failure('SOURCE_CHANGED');
        return { hash, stat: flushed };
    };
    if (keepBackup && (await checkedHash(created.backupPath)).hash !== originalHash) throw failure('TAG_VERIFY_FAILED');
    const assertOwner = async () => {
        await readPendingCleanup(created.markerPath);
        const value = JSON.parse(await fs.readFile(created.markerPath, 'utf8'));
        if (value.id !== id) throw failure('TAG_RECOVERY_REQUIRED');
    };
    const appendRecord = async (stage, data = {}) => {
        const handle = await fs.open(journalPath, 'a');
        try {
            await handle.writeFile(`\n${JSON.stringify({ stage, at: new Date().toISOString(), ...data })}\n`);
            await handle.sync();
        } finally { await handle.close(); }
    };
    let source;
    if (created.method === 'append') {
        const stat = await fs.lstat(created.sourcePath);
        if (!stat.isFile() || stat.isSymbolicLink() || stat.nlink !== 1) throw failure('TAG_UNSAFE_PATH');
        await resolveSafePath(created.sourcePath, stat);
        await syncFile(created.sourcePath);
        const handle = await fs.open(created.sourcePath, 'r');
        try {
            source = await recoverAppend(handle, created, records, appendRecord, { ...options, assertOwner });
            await syncDirectory(path.dirname(created.sourcePath));
        } catch (error) {
            await appendRecord('recovery-required', { code: error.code || 'TAG_RECOVERY_REQUIRED' }).catch(() => {});
            throw error;
        } finally { await handle.close(); }
    } else source = await checkedHash(created.sourcePath);
    if (source.hash !== originalHash && source.hash !== outputHash) throw failure('TAG_RECOVERY_REQUIRED');
    checkCancelled(options);
    let marker;
    try { marker = await readPendingCleanup(created.markerPath); }
    catch (error) { if (error.code !== 'ENOENT') throw error; }
    if (marker) {
        await assertOwner();
        if (!sameStat(source.stat, await fs.lstat(created.sourcePath))) throw failure('TAG_RECOVERY_REQUIRED');
        await fs.unlink(created.markerPath);
        await syncDirectory(path.dirname(created.sourcePath));
    }
    const handle = await fs.open(journalPath, 'a');
    try {
        await handle.writeFile(`\n${JSON.stringify({ stage: 'resolved', at: new Date().toISOString(), sourceHash: source.hash })}\n`);
        await handle.sync();
    } finally { await handle.close(); }
    await cleanupFinishedTransaction(journalPath);
    const numberFields = records.find(record => record.stage === 'original-verified')?.numberFields;
    return { resolved: true, path: created.sourcePath, state: source.hash === originalHash ? 'original' : 'saved',
        ...(Array.isArray(numberFields) ? { numberFields: numberFields.filter(field => ['Volume', 'Number', 'Count'].includes(field)) } : {}) };
}
