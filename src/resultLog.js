export function normalizeResultStats(stats = {}) {
    return {
        error: Array.isArray(stats.error) ? stats.error.map(String) : [],
        success: Array.isArray(stats.success) ? stats.success.map(String) : [],
        skip: Array.isArray(stats.skip) ? stats.skip.map(String) : [],
    };
}

export function resultLogLines(stats, query = '') {
    const needle = query.trim().normalize('NFC').toLowerCase();
    const rows = [];
    for (const [type, heading] of [['error', 'ERRORS'], ['success', 'SUCCESS'], ['skip', 'SKIPPED']]) {
        let started = false;
        for (const text of stats[type]) {
            if (needle && !text.normalize('NFC').toLowerCase().includes(needle)) continue;
            if (!started) {
                if (rows.length) rows.push('');
                rows.push('[' + heading + ']');
                started = true;
            }
            if (text.includes('\n')) {
                for (const line of text.split('\n')) rows.push(line);
            } else rows.push(text);
        }
    }
    return rows;
}

export function formatResultLog(stats = {}) {
    return resultLogLines(normalizeResultStats(stats)).join('\n');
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
