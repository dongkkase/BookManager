import fs from 'node:fs/promises';
import path from 'node:path';
import { randomUUID } from 'node:crypto';
import { appendRenameHistory, commitRenameOperation, executeMultiRename, renameFileVersion, undoRename } from '../fsOperations.js';
import { filenameKey, validateFilename } from './policy.js';
import { fileIdentity } from './scan.js';

export async function checkTarget(row, newName) {
    if (!row || !validateFilename(row.name, newName)) return { code: 'INVALID' };
    if (row.name === newName) return { code: 'UNCHANGED' };
    const target = path.join(row.directory, newName);
    try {
        // A dangling link is still an occupied name.
        await fs.lstat(target);
        return { code: 'EEXIST' };
    } catch (error) {
        if (error.code !== 'ENOENT') throw error;
    }
    return { target };
}

async function renameCandidate(row, newName) {
    const { target, code } = await checkTarget(row, newName);
    if (code) return { code };
    const [parent, original] = await Promise.all([fs.realpath(row.directory), fs.lstat(row.path)]);
    if (parent !== row.directoryRealPath || !original.isFile() || fileIdentity(original) !== row.identity) {
        return { code: 'RESCAN' };
    }
    const result = executeMultiRename({ [row.path]: target });
    if (!result.success) return { code: 'FAILED', error: result.errors[0] };
    return { move: result.completedMoves[0], version: renameFileVersion(original) };
}

export async function applyFilenames(rows, items, { loadHistory, saveHistory, syncPathChanges, signal, onProgress }) {
    if (!Array.isArray(items) || !items.length || items.length > rows.size) return { code: 'INVALID' };
    const sources = new Set();
    const targets = new Set();
    for (const item of items) {
        const row = rows.get(item?.path);
        if (!row || sources.has(row.path) || !validateFilename(row.name, item.newName)) return { code: 'INVALID' };
        const key = path.join(row.directoryRealPath, filenameKey(item.newName));
        if (targets.has(key)) return { code: 'EEXIST' };
        targets.add(key);
        sources.add(row.path);
    }

    const moves = [];
    const versions = {};
    const errors = [];
    let lastReport = 0;
    for (const { path: source, newName } of items) {
        if (signal.aborted) break;
        if (Date.now() - lastReport >= 80) {
            lastReport = Date.now();
            onProgress?.({ currentPath: source, completed: moves.length + errors.length, total: items.length });
        }
        try {
            const result = await renameCandidate(rows.get(source), newName);
            if (result.move) {
                moves.push(result.move);
                versions[result.move.dest] = result.version;
            } else errors.push({ path: source, ...result });
        } catch (error) {
            errors.push({ path: source, code: error.code || 'FAILED', error: error.message });
        }
    }
    const cancelled = moves.length + errors.length < items.length;
    if (!moves.length) return { moves, errors, cancelled };

    const previousHistory = loadHistory();
    const mapping = Object.fromEntries(moves.map(move => [move.dest, move.src]));
    const nextHistory = appendRenameHistory(previousHistory, mapping);
    const undoId = randomUUID();
    nextHistory.at(-1).optimizerId = undoId;
    nextHistory.at(-1).optimizerVersions = versions;
    const committed = await commitRenameOperation({
        completedMoves: moves, previousHistory, nextHistory, saveHistory, syncPathChanges,
        rollbackPathChanges: () => undoRename([nextHistory.at(-1)]),
    });
    if (!committed.success) {
        const restored = new Set(committed.rollback.completedMoves?.map(move => move.dest));
        for (const move of moves) {
            errors.push({ path: move.src, code: restored.has(move.src) ? 'ROLLED_BACK' : 'CHECK_DISK', error: committed.error.message });
        }
        return { moves: [], errors, cancelled, rescan: true };
    }
    for (const move of moves) rows.delete(move.src);
    return { moves, errors, cancelled, undoId };
}
