import { SCAN_TARGET_EXTENSIONS } from '../../../../electron/scanTargets.js';
import { filenameKey, validateFilename } from '../../../../electron/filenameOptimizer/policy.js';

export const defaultOptions = {
    scope: 'all', custom: '', recursive: true, includeHidden: false, includeBackup: false, nfc: true, jamo: true,
};

export function scanOptions(options) {
    const { scope, custom, ...rules } = options;
    if (!rules.nfc && !rules.jamo) return null;
    if (scope === 'books') return { ...rules, extensions: SCAN_TARGET_EXTENSIONS };
    if (scope === 'all') return { ...rules, extensions: [] };
    const extensions = custom.trim().split(/[\s,;]+/).map(value => value.replace(/^\*?\./, ''));
    if (extensions.some(value => !/^[\p{L}\p{N}_-]+$/u.test(value))) return null;
    return { ...rules, extensions: extensions.map(value => '.' + value) };
}

function destination(row) {
    return row.directory + '\0' + filenameKey(row.newName);
}

export function checkRows(rows) {
    const seen = new Set();
    const duplicates = new Set();
    for (const row of rows) {
        if (row.code && row.code !== 'EEXIST') continue;
        const key = destination(row);
        if (seen.has(key)) duplicates.add(key);
        seen.add(key);
    }
    return rows.map(row => {
        const conflict = row.code === 'EEXIST' || (!row.code && duplicates.has(destination(row)));
        const checked = !row.code && !conflict && row.checked;
        return row.conflict === conflict && checked === row.checked ? row : { ...row, conflict, checked };
    });
}

export function previewRows(rows, previous = []) {
    const old = new Map(previous.map(row => [row.path, row]));
    return checkRows(rows.map(row => {
        const before = old.get(row.path);
        const code = row.occupied ? 'EEXIST' : '';
        const same = before && before.originalSuggestion === row.newName;
        if (same && before.newName !== row.newName) return before;
        return { ...row, originalSuggestion: row.newName, code,
            checked: same ? before.checked : !row.review && !row.conflict };
    }));
}

export function changeRows(list, update) {
    const rows = checkRows(update(list.rows));
    if (rows.length === list.rows.length) return { ...list, rows };
    const remaining = new Set(rows.map(row => row.path));
    const excluded = new Set(list.excluded);
    for (const row of list.rows) {
        if (!remaining.has(row.path)) excluded.add(row.path);
    }
    return { ...list, rows, excluded };
}

export function editRow(row, newName) {
    const code = !validateFilename(row.name, newName) ? 'INVALID' : row.name === newName ? 'UNCHANGED' : 'checking';
    return { ...row, newName, code, conflict: false, checked: false };
}

export function groupRows(rows) {
    const groups = new Map();
    for (const row of rows) {
        if (!groups.has(row.directory)) groups.set(row.directory, []);
        groups.get(row.directory).push(row);
    }
    return [...groups.entries()];
}

export function applyLog(items, result, describe, cancelledText) {
    const stats = { success: [], skip: [], error: [] };
    const failures = new Map(result.errors.map(error => [error.path, error]));
    const moves = new Map(result.moves.map(move => [move.src, move.dest]));
    for (const item of items) {
        if (moves.has(item.path)) stats.success.push(item.path + ' → ' + moves.get(item.path));
        else if (failures.has(item.path)) stats.error.push(item.path + '\n' + describe(failures.get(item.path)));
        else stats.skip.push(item.path + '\n' + cancelledText);
    }
    return { stats, cancelled: result.cancelled };
}
