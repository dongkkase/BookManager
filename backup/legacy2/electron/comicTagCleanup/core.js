import fs from 'node:fs/promises';
import { constants } from 'node:fs';
import path from 'node:path';
import { createHash } from 'node:crypto';
import { XMLSerializer } from '@xmldom/xmldom';
import { parseComicXmlDocument, parseComicInfoXml } from '../comicInfoXml.js';
import { readComicMetadata } from '../comicMetadataXml.js';
import { openArchive, readEntry, sameStat, checkCancelled } from '../epubOptimizer/archive.js';
import { replaceZipEntryAppendOnly } from '../core/zipArchive.js';
import { readPreparedAppend, assertHandlePath, APPEND_LIMIT } from './append.js';
import { archiveFingerprint, appendedFingerprint } from './verify.js';
import { TAG_FIELDS, EDIT_FIELDS, summarizeTags } from './model.js';
import { containsPath } from './scope.js';
import { resolveSafePath } from './safePath.js';
import { comparablePath, MARKER_PREFIX, assertNoPendingCleanup, syncFile, syncDirectory,
    checkAvailableSpace, createCleanupTransaction, readPendingCleanup, cleanupFinishedTransaction } from './safety.js';

const serializer = new XMLSerializer();
const failure = code => Object.assign(new Error(code), { code });
const digest = value => createHash('sha256').update(value).digest('hex');
const snapshot = stat => Object.fromEntries(['size', 'mtimeMs', 'ctimeMs', 'ino', 'dev'].map(key => [key, stat[key]]));

function readTagDocument(xml, mode) {
    parseComicInfoXml(xml);
    const document = parseComicXmlDocument(xml);
    const nodes = new Map();
    for (const node of Array.from(document.documentElement.childNodes)) {
        const field = (mode === 'add' ? [...EDIT_FIELDS, 'Series'] : TAG_FIELDS).find(field => field.toLowerCase() === node.localName?.toLowerCase());
        if (!field || node.namespaceURI) continue;
        if (Array.from(node.childNodes).some(child => ![3, 4].includes(child.nodeType))) throw failure('TAG_XML_AMBIGUOUS');
        nodes.set(field, node);
    }
    return { document, nodes, fields: Object.fromEntries((mode === 'add' ? [...EDIT_FIELDS, 'Series'] : TAG_FIELDS).map(field => [field, nodes.get(field)?.textContent || ''])) };
}

export function patchTags(xml, changes, mode) {
    const { document, nodes } = readTagDocument(xml, mode);
    for (const [field, value] of Object.entries(changes)) {
        if (!(mode === 'add' ? EDIT_FIELDS : TAG_FIELDS).includes(field) || typeof value !== 'string'
            || (mode !== 'add' && !nodes.has(field))) throw failure('TAG_INVALID_PLAN');
        if (/[\u0000-\u0008\u000b\u000c\u000e-\u001f\uFFFE\uFFFF\uD800-\uDFFF]/u.test(value)) throw failure('TAG_INVALID_PLAN');
        const node = nodes.get(field) || document.createElement(field);
        if (!value) {
            node.parentNode?.removeChild(node);
            continue;
        }
        if (!node.parentNode) document.documentElement.appendChild(node);
        while (node.firstChild) node.removeChild(node.firstChild);
        node.appendChild(document.createTextNode(value));
    }
    const output = serializer.serializeToString(document);
    readTagDocument(output, mode);
    return output;
}

async function regularFile(filePath) {
    const stat = await fs.lstat(filePath);
    if (!stat.isFile() || stat.isSymbolicLink() || stat.nlink !== 1) throw failure('TAG_UNSAFE_PATH');
    await resolveSafePath(filePath, stat);
    return stat;
}

export async function inspectComicTags(filePath, options = {}) {
    return (await readInspection(filePath, options))?.file || null;
}

async function readInspection(filePath, options = {}) {
    checkCancelled(options);
    await assertNoPendingCleanup(filePath);
    const stat = await regularFile(filePath);
    const archive = await openArchive(filePath, options.metadataOnly ? {
        localEntryFilter: entry => (options.mode === 'add' ? ['comicinfo.xml', 'comicbook.xml', 'comet.xml'] : ['comicinfo.xml'])
            .includes(path.posix.basename(entry.name).toLowerCase()),
    } : {});
    const candidates = archive.entries.filter(entry => path.posix.basename(entry.name).toLowerCase() === 'comicinfo.xml');
    if (!candidates.length && options.mode !== 'add') return null;
    if (candidates.length > 1) throw failure('TAG_XML_AMBIGUOUS');
    const entry = candidates[0];
    const legacy = !entry ? await readComicMetadata(archive.entries, entry => readEntry(filePath, entry, 2 * 1024 * 1024)) : null;
    const bytes = entry ? await readEntry(filePath, entry, 2 * 1024 * 1024) : Buffer.from(legacy?.comicInfoXml || '<ComicInfo/>');
    const xml = new TextDecoder('utf-8', { fatal: true }).decode(bytes);
    const { document, nodes, fields } = readTagDocument(xml, options.mode);
    const xmlLayout = { size: Buffer.byteLength(serializer.serializeToString(document)), fields: {},
        rootExpansion: document.documentElement.childNodes.length ? 0 : document.documentElement.nodeName.length + 2 };
    for (const [field, node] of nodes) {
        const empty = node.cloneNode(false);
        empty.appendChild(document.createTextNode(''));
        xmlLayout.fields[field] = { before: Buffer.byteLength(serializer.serializeToString(node)), empty: Buffer.byteLength(serializer.serializeToString(empty)) };
    }
    const entryName = entry?.name || 'ComicInfo.xml';
    const nameBytes = Buffer.byteLength(entryName);
    const appendOverheadBytes = archive.entries.reduce((sum, item) => sum + item.centralRecord.length, 0)
        - (entry?.centralRecord.length || 0) + 46 + nameBytes + 30 + nameBytes + 22 + archive.comment.length;
    if (!sameStat(stat, await regularFile(filePath))) throw failure('SOURCE_CHANGED');
    return { archive, xml, file: { path: filePath, stat: snapshot(stat), entryName, xmlHash: digest(bytes), fields, xmlLayout, appendOverheadBytes,
        ...(options.mode === 'add' ? { mode: 'add', xmlMissing: !entry } : {}) } };
}

export async function scanComicTags(roots, options = {}) {
    const files = [];
    const issues = [];
    let issueCount = 0;
    let scanned = 0;
    let completed = 0;
    let missingXml = 0;
    const visited = new Set();
    const queued = new Set();
    const active = new Set();
    let interrupted;
    const reported = new Set();
    const pending = new Map((options.recoveryRecords || []).map(record => [comparablePath(record.path), record]));
    const report = (filePath, error) => {
        const key = comparablePath(filePath);
        if (reported.has(key)) return;
        reported.add(key);
        issueCount += 1;
        if (issues.length < 100) issues.push({ path: filePath, code: error.code || 'TAG_SCAN_FAILED',
            ...(error.markerPath ? { markerPath: error.markerPath } : {}),
            ...(error.journalPath ? { journalPath: error.journalPath } : {}),
            ...(error.backupDirectory ? { backupDirectory: error.backupDirectory } : {}) });
    };
    const libraryRoots = [];
    for (const library of options.libraries || []) {
        checkCancelled(options);
        try { libraryRoots.push({ original: library, real: await fs.realpath(library) }); }
        catch (error) { report(library, error); }
    }
    async function inspect(filePath) {
        try {
            const record = pending.get(comparablePath(filePath));
            if (record) { report(filePath, record); return; }
            const file = await inspectComicTags(filePath, { ...options, metadataOnly: true });
            if (file) files.push(file);
            else missingXml += 1;
        } catch (error) {
            if (error.code === 'TASK_CANCELLED') interrupted = error;
            else report(filePath, error);
        } finally {
            completed += 1;
            options.onProgress?.({ phase: 'scan', completed, currentItem: filePath });
        }
    }
    async function enqueue(filePath) {
        checkCancelled(options);
        if (interrupted) throw interrupted;
        const key = comparablePath(filePath);
        if (queued.has(key)) return;
        queued.add(key);
        scanned += 1;
        const task = inspect(filePath).catch(error => { interrupted = error; }).finally(() => active.delete(task));
        active.add(task);
        if (active.size >= 2) await Promise.race(active);
    }
    async function visit(directory) {
        checkCancelled(options);
        const directoryKey = comparablePath(directory);
        if (visited.has(directoryKey)) return;
        visited.add(directoryKey);
        let entries;
        try { entries = await fs.opendir(directory); }
        catch (error) { report(directory, error); return; }
        for await (const entry of entries) {
            checkCancelled(options);
            if (entry.name.startsWith(MARKER_PREFIX) && entry.name.endsWith('.json')) {
                const markerPath = path.join(directory, entry.name);
                try { const record = await readPendingCleanup(markerPath); report(record.path, record); }
                catch { report(markerPath, { code: 'TAG_RECOVERY_REQUIRED', markerPath }); }
                continue;
            }
            if (entry.name.startsWith('.') || entry.name.toLowerCase() === 'bak' || entry.isSymbolicLink()) continue;
            const filePath = path.join(directory, entry.name);
            if (entry.isDirectory()) await visit(filePath);
            else if (entry.isFile() && /\.cbz$/i.test(entry.name)) await enqueue(filePath);
        }
    }
    try {
        for (const root of roots) {
            checkCancelled(options);
            if (interrupted) throw interrupted;
            try {
                let stat = await fs.lstat(root);
                const canonical = await fs.realpath(root);
                if (stat.isSymbolicLink()) {
                    if (!options.libraries?.some(library => comparablePath(library) === comparablePath(root))) throw failure('TAG_UNSAFE_PATH');
                    stat = await fs.stat(canonical);
                    if (!stat.isDirectory()) throw failure('TAG_UNSAFE_PATH');
                }
                if (options.libraries && !libraryRoots.some(library => containsPath(library.original, root) && containsPath(library.real, canonical))) throw failure('TAG_INVALID_SCOPE');
                if (options.libraries && libraryRoots.every(library => !containsPath(library.real, canonical)
                    || path.relative(library.real, canonical).split(path.sep).some(part => part.startsWith('.') || part.toLowerCase() === 'bak'))) throw failure('TAG_UNSAFE_PATH');
                if (!options.libraries && path.relative(path.parse(canonical).root, canonical).split(path.sep)
                    .some(part => part.startsWith('.') || part.toLowerCase() === 'bak')) throw failure('TAG_UNSAFE_PATH');
                if (stat.isDirectory()) await visit(canonical);
                else if (stat.isFile() && /\.cbz$/i.test(root)) await enqueue(canonical);
                else throw failure('TAG_UNSUPPORTED_FILE');
            } catch (error) {
                if (error.code === 'TASK_CANCELLED') throw error;
                report(root, error);
            }
        }
    } finally {
        await Promise.all(active);
    }
    if (interrupted) throw interrupted;
    checkCancelled(options);
    files.sort((left, right) => left.path < right.path ? -1 : left.path > right.path ? 1 : 0);
    return { files, tags: summarizeTags(files), scanned, missingXml, issueCount, issues,
        recoveryRecords: (options.recoveryRecords || []).slice(0, 100), recoveryCount: options.recoveryRecords?.length || 0 };
}

async function writeRecord(filePath, value) {
    const handle = await fs.open(filePath, 'wx', 0o600);
    try {
        await handle.writeFile(JSON.stringify(value, null, 4), 'utf8');
        await handle.sync();
    } finally { await handle.close(); }
    await syncDirectory(path.dirname(filePath));
}

async function inspectBackup(filePath, expected, options) {
    try {
        // Settle NAS copy metadata before taking the backup's comparison snapshot.
        const handle = await fs.open(filePath, 'r');
        await handle.close();
        const inspected = await readInspection(filePath, { ...options, metadataOnly: true });
        if (!inspected || inspected.file.stat.size !== expected.stat.size
            || inspected.file.xmlHash !== expected.xmlHash
            || archiveFingerprint(inspected.archive) !== expected.archiveHash) throw failure('TAG_VERIFY_FAILED');
        return inspected.file.stat;
    } catch (error) {
        if (['EPUB_INVALID', 'INVALID_COMICINFO'].includes(error.code)) throw failure('TAG_VERIFY_FAILED');
        throw error;
    }
}

export async function cleanComicTags(target, options = {}) {
    options = { ...options, mode: target.mode };
    const filePath = target.path;
    const directory = path.dirname(filePath);
    const keepBackup = options.backup !== false;
    let transaction;
    let backupPath;
    let committed = false;
    let replacementAttempted = false;
    try {
        checkCancelled(options);
        const pending = options.recoveryRecords?.find(record => comparablePath(record.path) === comparablePath(filePath));
        if (pending) throw Object.assign(failure('TAG_RECOVERY_REQUIRED'), pending);
        options.onStage?.('verifySource');
        const inspection = await readInspection(filePath, { ...options, metadataOnly: true });
        const current = inspection?.file;
        if (!current || !sameStat(current.stat, target.stat) || current.xmlHash !== target.xmlHash || current.entryName !== target.entryName) throw failure('SOURCE_CHANGED');
        const original = inspection.archive;
        const xml = patchTags(inspection.xml, target.changes, target.mode);
        if (Buffer.byteLength(xml) > 2 * 1024 * 1024) throw failure('EPUB_TOO_LARGE');
        const originalHash = archiveFingerprint(original);
        let appendBytes;
        let savedStat;
        let backupStat;
        await replaceZipEntryAppendOnly(filePath, target.entryName, xml, {
            removeMatchingBasename: true,
            shouldCancel: options.shouldCancel,
            beforeWrite: async ({ handle, stat, appendBuffer }) => {
                await assertHandlePath(handle, filePath, target.stat);
                appendBytes = appendBuffer.length;
                if (appendBytes > APPEND_LIMIT || stat.size + appendBytes > 2 * 1024 * 1024 * 1024) throw failure('EPUB_TOO_LARGE');
                const appendHash = digest(appendBuffer);
                const outputHash = appendedFingerprint(originalHash, appendHash);
                options.onStage?.('prepare');
                checkAvailableSpace(await fs.statfs(directory, { bigint: true }), (keepBackup ? stat.size : 0) + appendBytes * 2 + 16 * 1024 * 1024);
                transaction = await createCleanupTransaction(filePath, options.recoveryDirectory, { backup: keepBackup, method: 'append', version: 3 });
                await transaction.record('original-verified', { originalHash, stat: target.stat,
                    ...(target.mode === 'add' ? { numberFields: Object.keys(target.changes).filter(field => ['Volume', 'Number', 'Count'].includes(field)) } : {}) });
                const { backupDirectory, temporaryDirectory, outputPath } = transaction;
                if (keepBackup) {
                    options.onStage?.('backup');
                    const backupRoot = path.join(directory, 'bak');
                    await fs.mkdir(backupRoot, { recursive: true });
                    const rootStat = await fs.lstat(backupRoot);
                    if (!rootStat.isDirectory() || rootStat.isSymbolicLink()) throw failure('TAG_UNSAFE_PATH');
                    await resolveSafePath(backupRoot, rootStat);
                    await fs.mkdir(backupDirectory);
                    const pendingBackup = path.join(backupDirectory, 'original.partial');
                    await fs.copyFile(filePath, pendingBackup, constants.COPYFILE_EXCL);
                    await syncFile(pendingBackup);
                    if (!sameStat(target.stat, await regularFile(filePath))) throw failure('SOURCE_CHANGED');
                    const verifiedBackup = path.join(backupDirectory, path.basename(filePath));
                    await fs.rename(pendingBackup, verifiedBackup);
                    await syncFile(verifiedBackup);
                    backupStat = await inspectBackup(verifiedBackup, { ...current, archiveHash: originalHash }, options);
                    backupPath = verifiedBackup;
                    await writeRecord(path.join(backupDirectory, 'original.json'), { version: 3, sourcePath: filePath, backupPath,
                        archiveHash: originalHash, before: target.fields, changes: target.changes });
                    await transaction.record('backup-verified', { backupPath, originalHash });
                }
                await fs.mkdir(temporaryDirectory);
                options.onStage?.('write');
                const prepared = await fs.open(outputPath, 'wx', 0o600);
                try { await prepared.writeFile(appendBuffer); await prepared.sync(); }
                finally { await prepared.close(); }
                await syncDirectory(temporaryDirectory);
                await options.testHook?.('beforeVerify', { outputPath, backupPath });
                await readPreparedAppend(outputPath, appendBytes, appendHash);
                await transaction.record('prepared', { outputHash, originalHash, appendHash, appendBytes });
                await options.testHook?.('beforeCommit', { outputPath, backupPath });
                if (keepBackup && !sameStat(backupStat, await regularFile(backupPath))) {
                    backupPath = undefined;
                    throw failure('TAG_VERIFY_FAILED');
                }
                await readPreparedAppend(outputPath, appendBytes, appendHash);
                await assertHandlePath(handle, filePath, target.stat);
                checkCancelled(options);
                await transaction.assertOwner();
                await transaction.record('append-started');
                replacementAttempted = true;
                options.onStage?.('append');
            },
            ...(options.appendFile ? { writeAppend: (handle, bytes, start) => options.appendFile(handle, bytes, start, filePath, options) } : {}),
            afterWrite: async ({ handle }) => {
                committed = true;
                await options.testHook?.('appendChunk', { written: appendBytes, total: appendBytes });
                await options.testHook?.('afterCommit', { outputPath: transaction.outputPath, backupPath });
                await handle.sync();
            },
        });
        options.onStage?.('verifyOutput');
        // Close the writer before reopening: SMB may finalize timestamps only on close.
        const verificationHandle = await fs.open(filePath, 'r');
        try {
            savedStat = await assertHandlePath(verificationHandle, filePath);
            if (savedStat.ino !== target.stat.ino || savedStat.dev !== target.stat.dev) throw failure('SOURCE_CHANGED');
            if (savedStat.size !== target.stat.size + appendBytes) throw failure('TAG_VERIFY_FAILED');
            const output = await openArchive(filePath, { localEntryFilter: item => item.name === target.entryName });
            if (output.entries.length !== original.entries.length + (target.xmlMissing ? 1 : 0) || !output.comment.equals(original.comment)) throw failure('TAG_VERIFY_FAILED');
            const originalEntries = new Map(original.entries.map(item => [item.name, item]));
            for (const item of output.entries) {
                if (item.name === target.entryName) {
                    const savedXml = await readEntry(filePath, item, 2 * 1024 * 1024);
                    if (!savedXml.equals(Buffer.from(xml))) throw failure('TAG_VERIFY_FAILED');
                    const savedFields = readTagDocument(savedXml.toString('utf8'), target.mode).fields;
                    if (Object.keys(target.fields).some(field => savedFields[field] !== (target.changes[field] ?? target.fields[field]))) throw failure('TAG_VERIFY_FAILED');
                } else if (!originalEntries.has(item.name) || !item.centralRecord.equals(originalEntries.get(item.name).centralRecord)) throw failure('TAG_VERIFY_FAILED');
            }
            await assertHandlePath(verificationHandle, filePath, savedStat);
        } finally { await verificationHandle.close(); }
        if (keepBackup) await writeRecord(path.join(transaction.backupDirectory, 'committed.json'), { sourcePath: filePath, completedAt: new Date().toISOString() });
        await transaction.record('verified');
        await transaction.release();
        await transaction.record('completed');
        await cleanupFinishedTransaction(transaction.journalPath);
        return { status: 'saved', path: filePath, backup: keepBackup, method: 'append', addedBytes: appendBytes, backupPath, journalPath: transaction.journalPath,
            fields: { ...target.fields, ...target.changes }, changes: target.changes, before: target.fields, stat: snapshot(savedStat) };
    } catch (error) {
        error.backupPath = backupPath;
        error.committed = committed;
        error.replacementAttempted = replacementAttempted;
        if (transaction) {
            error.journalPath = transaction.journalPath;
            error.markerPath = transaction.markerPath;
            error.backupDirectory = transaction.backupDirectory;
            error.temporaryDirectory = transaction.temporaryDirectory;
            await transaction.record(replacementAttempted ? 'recovery-required' : 'failed', { code: error.code || 'TAG_SAVE_FAILED', committed }).catch(() => {});
            if (!replacementAttempted) {
                try {
                    await transaction.release();
                    await transaction.record('aborted');
                    await cleanupFinishedTransaction(transaction.journalPath);
                }
                catch { error.recoveryRequired = true; }
            } else error.recoveryRequired = true;
        }
        throw error;
    } finally {
        await transaction?.close().catch(() => {});
    }
}

export async function runCleanup(targets, options = {}) {
    const results = [];
    let cancelled = false;
    let stopped = false;
    for (const target of targets) {
        if (options.shouldCancel?.()) { cancelled = true; break; }
        let currentStage;
        const progress = stage => {
            currentStage = stage;
            options.onProgress?.({ phase: 'apply', stage, completed: results.length, total: targets.length, currentItem: target.path });
        };
        progress('verifySource');
        try {
            const result = await cleanComicTags(target, { ...options, onStage: progress, onProgress: undefined });
            try { await options.updateMetadata?.(result); }
            catch { result.warning = 'TAG_INDEX_FAILED'; }
            results.push(result);
        } catch (error) {
            if (error.code === 'TASK_CANCELLED' && !error.recoveryRequired && !error.replacementAttempted) {
                cancelled = true;
                if (error.backupPath) results.push({ status: 'cancelled', path: target.path, code: error.code, backupPath: error.backupPath, journalPath: error.journalPath });
                break;
            }
            results.push({ status: 'error', path: target.path, stage: currentStage, code: error.code || 'TAG_SAVE_FAILED', backupPath: error.backupPath,
                committed: error.committed === true, replacementAttempted: error.replacementAttempted === true,
                recoveryRequired: error.recoveryRequired === true || error.code === 'TAG_RECOVERY_REQUIRED',
                journalPath: error.journalPath, markerPath: error.markerPath, backupDirectory: error.backupDirectory, temporaryDirectory: error.temporaryDirectory });
            const isolated = ['SOURCE_CHANGED', 'TAG_UNSAFE_PATH', 'TAG_XML_AMBIGUOUS', 'INVALID_COMICINFO',
                'EPUB_INVALID', 'EPUB_TOO_LARGE', 'EPUB_ZIP_UNSUPPORTED', 'EPUB_UNSAFE_ARCHIVE', 'EPUB_ENCRYPTED'];
            if (error.recoveryRequired || !isolated.includes(error.code)) { stopped = true; break; }
        }
    }
    return { results, cancelled, stopped, remaining: targets.length - results.filter(result => result.status !== 'cancelled').length };
}
