import { organizerOutput } from '../src/archiveWorkspace.js';
import { makeExamples, organizerItem, renamerItem, metadataItem } from './examples.js';
import { createJobs } from './jobs.js';

const coverChoices = [4, 8, 13, 16, 0, 2, 6, 3, 7, 11, 1, 3, 5, 9, 10, 14, 15, 17, 18, 19];
const providers = ['리디북스', '문피아', '한국웹툰', 'YES24', 'Google Books', 'Anilist', 'MangaBaka', 'Vine',
    'Goodreads', 'Hardcover', 'Open Library', 'iTunes', 'Kobo', 'LubimyCzytac', 'RanobeDB'];
const archive = /\.(cbz|cbr|cb7|zip|7z|rar)$/i;
const freshStats = () => ({ success: [], error: [], skip: [], successPaths: [] });
const nameOf = value => value.split('/').at(-1);

export function createWorkshop(store, wait) {
    const { examples, sources } = makeExamples(store);
    const savedNames = new Map();
    const savedMetadata = new Map();
    const jobs = createJobs(store.events, wait);
    const find = path => sources.get(path) || store.find(path);
    const cover = path => store.art.cover(find(path));
    // Library items keep their identity through file and folder renames. Tool examples reuse cover IDs.
    const keyFor = file => sources.has(file.path) ? file.path : file.id;
    const inspect = file => metadataItem(file, store.art.cover(file), savedMetadata.get(keyFor(file)));
    const expand = paths => {
        const files = new Map();
        for (const path of paths) {
            const row = find(path);
            if (!row) continue;
            if (row.isDirectory) {
                for (const file of store.getBooks(path)) files.set(file.path, file);
            } else files.set(path, row);
        }
        return [...files.values()];
    };
    async function analyze(name, paths) {
        const all = expand(paths);
        const files = name === 'metadata' ? all : all.filter(file => archive.test(file.path));
        if (files.length > (name === 'metadata' ? 3000 : 500)) {
            throw new Error('웹 데모에서는 한 번에 압축 파일 500개 또는 메타데이터 3,000개까지 분석할 수 있습니다.');
        }
        if (!await jobs.run(name, 'analyze', files)) return { items: [], cancelled: true };
        const items = files.map(file => {
            if (name === 'organizer') return organizerItem(file);
            if (name === 'renamer') return renamerItem(file, savedNames.get(keyFor(file)));
            return inspect(file);
        });
        return {
            items, skippedFiles: files.length ? [] : all.map(file => file.name),
            publisherOptions: [...new Set(files.map(file => file.publisher))], seriesGroupOptions: ['밤의 도시'],
        };
    }
    async function executeOrganizer(items, options = {}) {
        const checked = items.filter(item => item.checked);
        const createdFiles = [];
        const stats = freshStats();
        if (!await jobs.run('organizer', 'execute', checked)) return { cancelled: true, stats, createdFiles };
        for (const item of checked) {
            const source = find(item.filepath);
            if (!source) {
                stats.error.push(item.name);
                continue;
            }
            for (const volume of item.volumes) {
                const { displayPath: path, name, extension } = organizerOutput(item, volume, options.target_format);
                if (find(path)) {
                    stats.skip.push(path);
                    continue;
                }
                sources.set(path, {
                    ...source, path, full_path: path, name, title: name.slice(0, -extension.length),
                    folder_path: item.out_path, ext: extension, format: extension.slice(1).toUpperCase(),
                    volumes: undefined, pages: volume.image_count, page_count: volume.image_count,
                });
                createdFiles.push(path);
                stats.success.push(name);
            }
        }
        return { createdFiles, stats };
    }
    async function executeRenamer(items, options = {}) {
        const checked = items.filter(item => item.checked);
        const stats = freshStats();
        const outputFiles = [];
        const pathMap = {};
        if (!await jobs.run('renamer', 'execute', checked)) return { cancelled: true, stats, outputFiles, pathMap };
        for (const item of checked) {
            const row = find(item.filepath);
            const entries = item.entries.filter(entry => !entry.deleteChecked);
            if (!row || !entries.length) {
                stats.error.push(item.name);
                continue;
            }
            const ext = options.target_format && options.target_format !== 'none' ? '.' + options.target_format : row.ext;
            const path = item.filepath.slice(0, -row.ext.length) + ext;
            const output = entries.map(entry => {
                const original = entry.originalPath || entry.oldName;
                const prefix = options.flattenFolders ? '' : original.slice(0, original.lastIndexOf('/') + 1);
                return { oldName: entry.newName, originalPath: prefix + entry.newName, size_kb: entry.size_kb };
            });
            if (new Set(output.map(file => file.originalPath)).size !== output.length || (path !== item.filepath && find(path))) {
                stats.error.push(row.name);
                continue;
            }
            savedNames.set(path === row.path ? keyFor(row) : path, output);
            const patch = { page_count: output.length, pages: output.length, missingPages: '' };
            if (sources.has(item.filepath) || path !== item.filepath) {
                sources.set(path, { ...row, ...patch, name: nameOf(path), path, full_path: path, ext, format: ext.slice(1).toUpperCase() });
            } else {
                store.update(path, patch);
            }
            outputFiles.push(path);
            pathMap[item.filepath] = path;
            stats.success.push(nameOf(path));
        }
        if (outputFiles.length) store.changed();
        return { stats, outputFiles, pathMap };
    }
    async function saveMetadata(items) {
        const stats = freshStats();
        if (!await jobs.run('metadata', 'save', items)) return { cancelled: true, stats };
        for (const item of items) {
            const row = find(item.filepath);
            if (!row || !inspect(row).metadataWriteSupported) {
                stats.error.push(item.name);
                continue;
            }
            const fields = { ...item.metadata };
            if (row.book_type === 'comic' || row.format === 'PDF') fields.ComicZipModifiedDate = new Date().toISOString();
            const patch = {
                title: fields.Title || row.title, series: fields.Series || row.series,
                writer: fields.Writer || '', author: fields.Writer || '', genre: fields.Genre || '',
                publisher: fields.Publisher || '', tags: fields.Tags || '', summary: fields.Summary || '',
                volume: fields.Volume ?? row.volume, number: fields.Number ?? row.number, count: fields.Count ?? row.count,
                has_metadata: true, incomplete: false,
            };
            savedMetadata.set(keyFor(row), fields);
            if (sources.has(item.filepath)) sources.set(item.filepath, { ...row, ...patch });
            else store.update(item.filepath, patch);
            stats.success.push(item.name);
            stats.successPaths.push(item.filepath);
        }
        if (stats.successPaths.length) store.changed();
        return { stats };
    }
    function fetchMetadata({ query, page = 1, apiSource }) {
        const text = String(query || '').trim().replace(/ \d+[권화].*$/, '');
        const entry = store.catalog().find(file => text.includes(file.series) || file.title.includes(text));
        const titles = !entry ? [] : entry.id === 4
            ? ['도시의 밤', 'City After Dark', '도시의 밤 단행본', '도시의 밤 [연재]', '도시의 밤 외전', '도시의 밤 소장판']
            : [entry.title, entry.title + ' 단행본', entry.title + ' 소장판'];
        return {
            success: true, page, hasNext: page < 2 && titles.length > 0,
            results: titles.map((title, i) => {
                if (page > 1) title += ' 특별판';
                const variant = (Math.max(0, providers.indexOf(apiSource)) + i + (page - 1) * 6) % coverChoices.length;
                const coverUrl = store.art.samples[variant === 0 ? entry.id % 24 : coverChoices[variant]];
                const metadata = {
                    ...inspect(entry).metadata, Title: title, Series: title, Tags: '수사, 평행세계, 시간',
                    Summary: entry.summary || '막차가 끊기면 지도가 바뀌는 도시. 수인은 사라진 역을 찾아 골목으로 들어선다.',
                    Count: '8', LanguageISO: 'ko', AgeRating: '전체이용가', Year: '2025', Month: '11', Day: '12',
                };
                return {
                    id: page * 100 + i, apiSource, title, metadata, ridiDetailResolved: true, author: entry.author,
                    publisher: entry.publisher, rating: 4.5, coverUrl, highQualityCoverCacheUrl: coverUrl,
                };
            }),
        };
    }
    const operations = {
        analyzeOrganizer: paths => analyze('organizer', paths),
        analyzeRenamer: paths => analyze('renamer', paths),
        analyzeMetadata: paths => analyze('metadata', paths),
        exists: path => !!find(path),
        stat: path => {
            const row = find(path);
            return { path, exists: !!row, isFile: !!row && !row.isDirectory, isDirectory: !!row?.isDirectory,
                size: row?.size || 0, mtime: row?.mtime || 0 };
        },
        executeOrganizer, executeRenamer, saveMetadata, fetchMetadata,
        stopTask: name => jobs.stop(name),
        updateFolderIndex: async (folders, options = {}) => {
            const mode = options.metadataOnly ? 'metadata' : 'index';
            const scenarios = store.seed.workScenarios;
            const books = scenarios.metadata.ids.map(store.byId).filter(Boolean);
            const { requestId } = options;
            const ok = await jobs.run('folder:updateIndex', 'execute', folders, (frame, i, steps) => {
                const ready = mode === 'metadata' || i >= 9;
                const file = books[i % books.length];
                const task = scenarios[ready ? 'metadata' : 'index'];
                const done = Math.floor(i * task.total / steps);
                const libraryPhase = ready ? 'metadata' : 'indexing';
                const payload = {
                    ...frame, task: 'folder:updateIndex', requestId, libraryPhase,
                    message: task.caption + ' (' + done + '/' + task.total + ')', total: task.total, current: done,
                    currentFile: file?.path || '', currentFileName: file?.name || '',
                };
                store.events.emit('onTaskProgress', payload);
                if (ready && file) {
                    store.events.emit('onFolderFileReady', {
                        requestId, libraryPhase, folderPath: file.folder_path, file: store.preview(file),
                    });
                }
            });
            if (ok) store.changed();
            return { success: true, cancelled: !ok };
        },
        extractArchiveImage: (path, entry) => ({
            success: !!find(path), dataUrl: /(?:cover|0000)/i.test(entry) ? cover(path) : './samples/comic.png',
        }),
        loadMetadataCover: cover,
        loadLatestSeriesMetadata: () => ({ metadata: { ...inspect(find(examples.metadata[0])).metadata, Title: '도시의 밤 08권', Volume: '8' } }),
        listMetadataEpubImages: () => ({ images: [{ name: 'cover.jpg' }, { name: 'front.jpg' }] }),
        loadMetadataEpubImage: (path, name) => name === 'cover.jpg' ? cover(path) : store.art.samples[3],
        loadMetadataImageFile: () => store.art.samples[4],
        fetchImageDataUrl: url => store.art.samples.includes(url) ? url : '',
        parseFilename: name => ({ title: nameOf(name).replace(/\.[^.]+$/, '') }),
    };
    function patchMetadata(file, patch) {
        const fields = { ...inspect(file).metadata, ...patch, ComicZipModifiedDate: new Date().toISOString() };
        savedMetadata.set(keyFor(file), fields);
        const changes = {
            tags: fields.Tags ?? file.tags, genre: fields.Genre ?? file.genre, volume: fields.Volume || '',
            count: fields.Count || '', number: fields.Number || '', has_metadata: true, incomplete: false,
        };
        if (sources.has(file.path)) sources.set(file.path, { ...file, ...changes });
        else store.update(file.path, changes);
    }
    return { operations, examples, sources, find, expand, jobs, patchMetadata };
}
