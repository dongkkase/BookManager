import { ALL, ROOT } from './library.js';
import { sampleExcerpt } from './bookContent.js';

// Counts and comparison candidates from the final preview. No device or archive is scanned.
const ready = { totalCount: 94216, readyCount: 88021, tokenCount: 361902, totalBytes: Math.round(1.2 * 1024 ** 3),
    statusCounts: { ocr_required: 6181 }, failedCount: 14 };
const empty = { totalCount: 0, readyCount: 0, tokenCount: 0, totalBytes: 0, statusCounts: {}, failedCount: 0 };
const examples = [
    { id: 4, absent: ['3', '6'], suffix: '.cbz', ratio: 100, mb: 85.2 },
    { id: 8, absent: ['2'], suffix: ' (소장판).cbz', ratio: 80, mb: 104.5 },
    { id: 13, absent: ['4', '5'], suffix: '.zip', ratio: 100, mb: 79.2 },
];
const normalize = text => String(text || '').normalize('NFC').toLowerCase();

function scopes(paths) {
    return [...new Set((paths || []).map(path => typeof path === 'string' ? path : path.path).filter(Boolean))];
}

export function scoped(store, paths) {
    const list = scopes(paths);
    if (!list.length || list.includes(ALL) || list.includes(ROOT)) return store.catalog();
    return list.filter(dir => !list.some(other => dir.startsWith(other + '/'))).flatMap(store.getBooks);
}

function search(store, query, paths, { limit = 3000 } = {}, content = false) {
    const words = normalize(query).trim().replace(/^#/, '').split(/\s+/).filter(Boolean);
    if (!words.length) return [];
    const rows = [];
    for (const file of scoped(store, paths)) {
        const text = content ? sampleExcerpt(file) : [file.title, file.name, file.author, file.genre, file.publisher, file.tags].join(' ');
        if (!text) continue;
        const value = normalize(text);
        if (!words.every(word => value.includes(word))) continue;
        rows.push({ ...file, cover: rows.length < 250 ? store.art.cover(file) : file.cover });
        if (rows.length >= limit) break;
    }
    return rows;
}

export function createLibraryIndex(store, wait = ms => new Promise(resolve => setTimeout(resolve, ms))) {
    let built = true;
    let current;
    const status = () => ({
        ...(built ? ready : empty), running: Boolean(current), dbPath: '/가상 데이터/내용 검색',
        progress: current?.progress || { running: false },
    });
    const stop = () => {
        current = null;
        store.events.emit('onContentIndexProgress', { running: false });
        return status();
    };
    const start = async (paths, { force } = {}) => {
        if (current) return status();
        const job = {};
        current = job;
        const total = built && !force ? 186 : ready.totalCount;
        const books = [0, 1, 2, 6, 7].map(store.byId).filter(Boolean);
        try {
            for (let i = 0; i < 32; i++) {
                if (current !== job) return status();
                job.progress = { running: true, total, processed: Math.floor(total * i / 32),
                    currentPath: books[i % books.length]?.path || '', failed: 0 };
                store.events.emit('onContentIndexProgress', job.progress);
                await wait(120);
            }
            if (current === job) built = true;
        } finally {
            if (current === job) stop();
        }
        return status();
    };
    return {
        searchLibraryFiles: (query, paths, options) => search(store, query, paths, options),
        searchLibraryContent: (query, paths, options) => built ? search(store, query, paths, options, true) : [],
        getContentIndexStatus: status,
        startContentIndex: start,
        stopContentIndex: stop,
        clearContentIndex() {
            built = false;
            return stop();
        },
        checkMissingVolumes(paths) {
            const roots = scopes(paths);
            const missing = [];
            for (const { id, absent } of examples) {
                const file = store.byId(id);
                if (file && roots.some(path => path === ALL || file.path.startsWith(path + '/'))) {
                    missing.push({ series: file.series, missing: [...absent], folder_path: file.folder_path });
                }
            }
            return { success: true, missing, fileCount: scoped(store, paths).length, cancelled: false };
        },
        checkFileDuplicates(files) {
            const candidates = new Set(files.map(file => file.path || file.full_path));
            const matches = [];
            for (const { id, suffix, ratio, mb } of examples) {
                const file = store.byId(id);
                if (!file || !candidates.has(file.path)) continue;
                const name = file.title + suffix;
                const match = { path: '/보관함/만화/' + name, name, ratio, size: Math.round(mb * 1048576) };
                matches.push({ path: file.path, dup_count: 1, max_ratio: ratio, duplicate_matches: [match] });
            }
            return { files: matches, cancelled: false };
        },
    };
}
