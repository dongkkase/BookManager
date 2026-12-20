import { filenameKey, suggestFilename, validateFilename } from '../electron/filenameOptimizer/policy.js';
import { estimateOptimization, resourceRemovalSelected, resourceSettings } from '../electron/epubOptimizer/model.js';
import { planCleanup, summarizeTags } from '../electron/comicTagCleanup/model.js';
import { planTagAddition } from '../electron/comicTagCleanup/addition.js';
import { basename, parentPath, replaceBasename } from '../src/utils/folderPath.js';

export const NAME_INBOX = '/가상 파일/이름 정리';
const sampleNames = ['ㄷㅗㅅㅣ의 밤.cbz', '달의 뒷면.cbz'.normalize('NFD'), '별의 ㅎㅏㅇㅎㅐㅈㅏ.epub', '여름의 문장.epub'.normalize('NFD'),
    '.기억의 정원.epub'.normalize('NFD'), '시간 수집가.bak.epub'.normalize('NFD')];
const initialNames = () => sampleNames.map((name, index) =>
    NAME_INBOX + (index < 2 || index === 4 ? '/' : index === 5 ? '/bak/' : '/전자책/') + name);
const resources = [
    ['Images/scene-01.jpg', 'image', .38, 'image/jpeg'], ['Fonts/Body.ttf', 'font', .25, 'font/ttf'],
    ['Images/cover.jpg', 'image', .19, 'image/jpeg'], ['Text/chapter-01.xhtml', 'text', .1, 'application/xhtml+xml'],
    ['Images/unused.png', 'image', .08, 'image/png'],
];
const backup = file => file.folder_path + '/bak/' + file.name;

function initialAnalysis(file) {
    return {
        filePath: file.path, fingerprint: 'epub-' + file.id, size: file.size, version: '3.0', warnings: [],
        resources: resources.map(([name, kind, ratio, mediaType], index) => ({
            name, kind, mediaType, compressedSize: Math.round(file.size * ratio),
            originalSize: Math.round(file.size * ratio * (kind === 'image' ? 1 : 3)),
            canRecompress: true, canOptimize: kind !== 'text', canRemove: index === 4, isCover: index === 2,
            usage: index === 4 ? 'unused' : index === 2 ? 'protected' : 'referenced',
            ...(kind === 'image' ? { width: 1900, height: 2900 } : {}),
        })),
    };
}

export function createBatchTools(store, workshop, pause = ms => new Promise(resolve => setTimeout(resolve, ms))) {
    const names = initialNames();
    const optimized = new Map();
    const tasks = new Map();
    let undo;
    let candidates;
    let scanId;
    let tags;
    let plan;
    let seq = 0;
    async function tick(tool, operationId, rows, delay) {
        const job = {};
        tasks.set(tool, job);
        try {
            for (let step = 0; step <= 4; step++) {
                if (job.cancelled) return false;
                const completed = Math.floor(rows.length * step / 4);
                const currentPath = rows[Math.min(completed, rows.length - 1)]?.path;
                store.events.emit('on' + tool + 'Progress', {
                    operationId, total: rows.length, currentItem: currentPath, currentPath, scanned: completed, completed,
                });
                if (step < 4) await pause(delay);
            }
            return !job.cancelled;
        } finally {
            if (tasks.get(tool) === job) tasks.delete(tool);
        }
    }
    function cancel(tool) {
        const job = tasks.get(tool);
        if (job) job.cancelled = true;
        return { cancelled: Boolean(job) };
    }
    function analyzeNames(inputs, options) {
        const files = new Set();
        for (const input of inputs) {
            if (input === NAME_INBOX || names.includes(input)) {
                for (const path of names) {
                    if (input !== NAME_INBOX && path !== input) continue;
                    if (!options.recursive && parentPath(path) !== NAME_INBOX) continue;
                    if (!options.includeHidden && basename(path).startsWith('.')) continue;
                    if (!options.includeBackup && path.includes('/bak/')) continue;
                    files.add(path);
                }
            } else if (store.find(input)?.isDirectory) {
                for (const file of store.getBooks(input)) files.add(file.path);
            } else if (store.find(input)) files.add(input);
        }
        const rows = [];
        for (const path of files) {
            const name = basename(path);
            if (options.extensions?.length && !options.extensions.includes(name.slice(name.lastIndexOf('.')))) continue;
            if (!/[\u1100-\u11ffㄱ-ㅣ]/.test(name)) continue;
            const suggestion = suggestFilename(name, options);
            if (suggestion) rows.push({ path, directory: parentPath(path), name, ...suggestion });
        }
        return { scanned: files.size, rows, errors: [] };
    }
    const check = (path, newName) => {
        const target = replaceBasename(path, newName);
        if (!candidates?.has(path)) return { code: 'STALE' };
        if (!validateFilename(basename(path), newName)) return { code: 'INVALID' };
        if (names.some(other => other !== path && filenameKey(other) === filenameKey(target)) ||
            (store.find(target) && store.find(target) !== store.find(path))) return { code: 'EEXIST' };
        return { target };
    };
    async function filenameOptimizer(request) {
        const { operationId, action, paths, items } = request;
        const tool = 'FilenameOptimizer';
        if (action === 'release') {
            if (request.scanId === scanId) candidates = null;
            return cancel(tool);
        }
        if (action === 'cancel') return cancel(tool);
        if (action === 'scan') {
            const data = analyzeNames(paths, request.options || {});
            if (!await tick(tool, operationId, data.rows, 70)) return { cancelled: true };
            scanId = operationId;
            candidates = new Set(data.rows.map(row => row.path));
            return { scanId, ...data };
        }
        if (!candidates || scanId !== request.scanId) return { code: 'STALE' };
        if (action === 'check') return check(request.path, request.newName);
        if (action !== 'apply') return { code: 'INVALID' };
        const moves = [];
        const errors = [];
        if (!await tick(tool, operationId, items, 140)) return { cancelled: true, moves, errors };
        for (const { path, newName } of items) {
            const { code, target } = check(path, newName);
            const index = names.indexOf(path);
            if (code || index < 0) {
                errors.push({ path, code: code || 'STALE' });
                continue;
            }
            names[index] = target;
            moves.push({ src: path, dest: target });
            candidates.delete(path);
        }
        if (moves.length) undo = { id: 'names-' + ++seq, moves };
        return { moves, errors, undoId: moves.length ? undo.id : '' };
    }
    function undoNames(id) {
        if (!id || id !== undo?.id || undo.moves.some(move => !names.includes(move.dest))) return { code: 'UNDO_STALE' };
        const moves = undo.moves.map(({ src, dest }) => {
            names[names.indexOf(dest)] = src;
            return { src: dest, dest: src };
        });
        undo = null;
        return { success: true, moves };
    }

    async function comicTagCleanup(request) {
        const { action, operationId, mode } = request;
        const tool = 'ComicTagCleanup';
        if (action === 'cancel' || action === 'close') {
            if (action === 'close') tags = plan = null;
            return cancel(tool);
        }
        if (action === 'recovery') return { recoveryCount: 0, recoveries: [] };
        if (action === 'scan') {
            plan = tags = null;
            const rows = workshop.expand(request.paths || request.roots || []).filter(file => file.format === 'CBZ');
            if (!await tick(tool, operationId, rows, 105)) return { error: 'cancelled', code: 'TASK_CANCELLED' };
            const files = rows.map(file => ({
                path: file.path, stat: { size: file.size },
                fields: { Series: file.series, Genre: file.genre, Tags: file.tags, Volume: file.volume, Count: file.count || '', Number: file.number || '' },
                xmlLayout: { size: 1536, fields: {} }, appendOverheadBytes: 224,
            }));
            tags = { files, mode };
            return {
                scanned: rows.length, fileCount: files.length, tags: summarizeTags(files),
                missingXml: 0, issueCount: 0, issues: [], recoveryCount: 0,
            };
        }
        if (!tags) return { error: 'scan', code: 'TAG_SCAN_REQUIRED' };
        if (action === 'preview') {
            const options = { backup: request.backup, autoNumber: request.autoNumber };
            const changes = tags.mode === 'add' ? planTagAddition(tags.files, request.additions, options)
                : planCleanup(tags.files, request.selectedIds, options);
            plan = { ...changes, id: 'tag-plan-' + ++seq };
            const { targets, ...preview } = plan;
            return preview;
        }
        if (action !== 'apply' || !plan || request.previewId !== plan.id) return { error: 'preview', code: 'TAG_PREVIEW_REQUIRED' };
        const changes = plan;
        plan = null;
        const results = [];
        if (!await tick(tool, operationId, changes.targets, 305)) return { results, remaining: changes.count, cancelled: true };
        for (const { path, fields, changes: patch } of changes.targets) {
            const file = workshop.find(path);
            if (!file) {
                results.push({ path, status: 'error', code: 'ENOENT' });
                continue;
            }
            const next = { ...fields, ...patch };
            workshop.patchMetadata(file, patch);
            results.push({ path, status: 'saved', changes: patch, before: fields, after: next, backupPath: changes.backup ? backup(file) : '' });
        }
        store.changed();
        return { results, remaining: 0 };
    }

    async function epubOptimizer(request) {
        const { action, operationId, filePath, settings } = request;
        const tool = 'EpubOptimizer';
        if (action === 'cancel') return cancel(tool);
        const file = store.find(filePath);
        if (file?.format !== 'EPUB') return { error: '가상 EPUB을 찾을 수 없습니다.' };
        const data = optimized.get(file.id) || initialAnalysis(file);
        if (action === 'inspect') return structuredClone(data);
        if (action !== 'optimize' || request.expectedFingerprint !== data.fingerprint) return { error: '미리 본 버전이 바뀌었습니다.' };
        if (!await tick(tool, operationId, [file], 120)) return { status: 'cancelled' };
        const { originalSize, estimatedSize: outputSize, savedBytes } = estimateOptimization(data, settings);
        if (!savedBytes || outputSize >= originalSize) {
            return { status: 'unchanged', outputPath: null, backupPath: '', originalSize, outputSize: originalSize,
                savedBytes: 0, removedResources: [], warnings: [] };
        }
        const kept = data.resources.filter(row => !resourceRemovalSelected(row, settings));
        const removedResources = data.resources.filter(row => !kept.includes(row)).map(row => row.name);
        const total = kept.reduce((sum, row) => sum + row.compressedSize, 0);
        const next = kept.map(row => {
            const options = resourceSettings(row, settings, data);
            const scale = options.enabled && options.maxDimension && row.width
                ? Math.min(1, options.maxDimension / Math.max(row.width, row.height)) : 1;
            return { ...row, compressedSize: Math.round(row.compressedSize * outputSize / Math.max(1, total)),
                ...(row.width ? { width: Math.round(row.width * scale), height: Math.round(row.height * scale) } : {}) };
        });
        optimized.set(file.id, { ...data, fingerprint: 'revised-' + ++seq, resources: next, size: outputSize });
        store.update(filePath, { size: outputSize });
        store.changed();
        return {
            status: 'saved', outputPath: filePath, backupPath: request.backup ? backup(file) : '',
            originalSize, outputSize, savedBytes, warnings: [], removedResources,
        };
    }

    return { filenameOptimizer, comicTagCleanup, epubOptimizer, undoNames };
}
