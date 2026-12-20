export function normalizeResultStats(stats = {}) {
    return {
        error: Array.isArray(stats.error) ? stats.error.map(String) : [],
        success: Array.isArray(stats.success) ? stats.success.map(String) : [],
        skip: Array.isArray(stats.skip) ? stats.skip.map(String) : [],
    };
}

const headings = { error: 'ERRORS', success: 'SUCCESS', skip: 'SKIPPED' };

export function resultLogEntries(stats, result = {}) {
    // A single archive may produce several files. Never zip the filtered outputs to the success list.
    const paths = new Map();
    for (const path of result.sourcePaths || []) {
        if (typeof path !== 'string') continue;
        const name = path.split(/[\\/]/).pop().normalize('NFC');
        paths.set(name, paths.has(name) ? null : path);
    }
    const saved = result.stats?.successPaths;
    const entries = [];
    for (const type of Object.keys(headings)) {
        stats[type].forEach((text, index) => {
            let path;
            if (type === 'success') {
                if (Array.isArray(saved) && saved.length === stats.success.length) path = saved[index];
                else if (paths.size) {
                    const source = paths.get(text.normalize('NFC'));
                    if (source) path = result.pathMap?.[source] || source;
                }
            }
            entries.push({ type, text, path: typeof path === 'string' && path !== text ? path : '' });
        });
    }
    return entries;
}

export function filterResultLog(entries, query = '') {
    const needle = query.trim().normalize('NFC').toLowerCase();
    if (!needle) return entries;
    return entries.filter(({ text, path }) => text.normalize('NFC').toLowerCase().includes(needle)
        || (path && path.normalize('NFC').toLowerCase().includes(needle)));
}

export function resultLogText(entries) {
    const rows = [];
    let previous;
    for (const { type, text } of entries) {
        if (type !== previous) {
            if (previous) rows.push('');
            rows.push('[' + headings[type] + ']');
            previous = type;
        }
        rows.push(text);
    }
    return rows.join('\n');
}

export function resultLogLines(stats, query = '') {
    const text = resultLogText(filterResultLog(resultLogEntries(stats), query));
    return text ? text.split('\n') : [];
}

export function formatResultLog(stats = {}) {
    return resultLogText(resultLogEntries(normalizeResultStats(stats)));
}

export function resultLogWindow(count, top, height, rowHeight) {
    const size = Math.ceil(height / rowHeight) + 12;
    const start = Math.max(0, Math.min(count - size, Math.floor(top / rowHeight) - 6));
    return { start, end: Math.min(start + size, count) };
}

export function canContinueResult(result, outputPaths = []) {
    return Boolean(result) && !result.cancelled
        && Array.isArray(outputPaths)
        && outputPaths.some(path => typeof path === 'string' && path.trim());
}

export async function filterExistingResultPaths(paths = [], exists, active = () => true) {
    if (!Array.isArray(paths) || typeof exists !== 'function') return [];
    const unique = [...new Set(paths.filter(path => typeof path === 'string' && path.trim()))];
    const verified = new Array(unique.length);
    let next = 0;
    async function checkFiles() {
        while (next < unique.length && active()) {
            const index = next++;
            try {
                verified[index] = Boolean(await exists(unique[index]));
            } catch {
                verified[index] = false;
            }
        }
    }
    await Promise.all(Array.from({ length: Math.min(8, unique.length) }, checkFiles));
    return unique.filter((_, index) => verified[index]);
}
