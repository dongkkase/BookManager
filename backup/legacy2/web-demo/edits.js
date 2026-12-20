import { remapCoverReadingState } from '../electron/coverReadingState.js';
import { textBook } from './bookContent.js';

const sampleText = '제1장　검은 숲\n\n    그날, 숲으로 난 길에 낯선\n발자국이 하나 있었다.\n\n   소년은    한동안 그 자리에\n서 있었다.\n\n“여기서   기다려.”\n\n  누군가 낮은 목소리로 말했다.';
const byteCount = text => new TextEncoder().encode(text).length;
const backupPath = file => file.folder_path + '/bak/' + file.name;

export function samplePicker(store, notify) {
    const extensions = filters => (filters || []).flatMap(row => row.extensions || []).map(ext => ext.toLowerCase());
    const paths = filters => {
        const allowed = extensions(filters);
        const ids = allowed.length === 1 && allowed[0] === 'txt' ? [2] : [4, 8, 13, 16, 0, 1, 2, 6, 27];
        return ids.map(store.byId).filter(file => file && (!allowed.length || allowed.includes('*')
            || allowed.includes(file.format.toLowerCase()))).map(file => file.path);
    };
    let selected = 0;
    return {
        selectFiles: (title, filters) => {
            const matches = paths(filters);
            notify(matches.length ? `예시 파일 ${matches.length}개를 선택했습니다.` : '이 형식의 예시 파일이 없습니다.');
            return matches;
        },
        selectFile: (title, filters) => {
            if (extensions(filters).some(ext => ['jpg', 'png', 'jpeg', 'webp'].includes(ext))) {
                const id = [5, 9, 12, 16, 1][selected++ % 5];
                notify('예시 이미지 · ' + store.byId(id)?.title);
                return `/가상 이미지/${id}.png`;
            }
            const path = paths(filters)[0];
            notify(path ? '예시 파일 · ' + path.split('/').at(-1) : '이 형식의 예시 파일이 없습니다.');
            return path || '';
        },
    };
}

export function createEdits(store, workshop, wait = ms => new Promise(resolve => setTimeout(resolve, ms))) {
    const { sources, find } = workshop;
    const images = new Map();
    const { art, seed } = store;
    const update = (path, patch) => {
        if (sources.has(path)) sources.set(path, { ...find(path), ...patch });
        else store.update(path, patch);
    };
    const inspect = path => {
        const file = find(path);
        if (!file || file.isDirectory) throw new Error('데모 서재에 없는 파일입니다.');
        const kind = ({ EPUB: 'epub', TXT: 'text', PDF: 'pdf', M4B: 'audio' })[file.format] || 'comic';
        const comic = kind === 'comic';
        const inside = comic || kind === 'epub';
        return {
            filePath: path, name: file.name, version: String(file.coverVersion || 0), kind,
            storage: kind === 'text' || kind === 'pdf' ? 'database' : 'file', size: file.size,
            canAdd: inside, canRenumber: comic, canSelectArchiveImage: inside,
            conversion: ['RAR', 'CBR'].includes(file.format), coverDataUrl: kind === 'text' && !file.coverVersion ? '' : art.cover(file),
            coverEntry: inside ? '0000.jpg' : '', pageCount: file.page_count,
        };
    };
    const sample = index => {
        const id = Number.isInteger(index) && index >= 0 ? index % art.samples.length : 4;
        const imagePath = `/가상 이미지/${id}.png`;
        const tile = seed.coverTiles.find(row => row.index === id);
        const image = {
            imagePath, imageVersion: 'tile-' + id, dataUrl: art.samples[id],
            width: tile.w, height: tile.h, size: art.sizes?.[id] || 0,
        };
        images.set(imagePath, image);
        return image;
    };
    const internalIndex = (path, name) => (find(path)?.id || 0) + (parseInt(name, 10) || 0);
    const entryName = index => String(index).padStart(4, '0') + '.jpg';
    function listImages({ filePath, offset, limit, version }) {
        const file = inspect(filePath);
        const total = file.kind === 'epub' ? 6 : file.pageCount;
        return {
            filePath, version, offset, limit, total, hasNext: offset + limit < total,
            entries: Array.from({ length: Math.max(0, Math.min(limit, total - offset)) }, (_, i) => ({
                name: entryName(offset + i), size: Math.round(file.size / total),
            })),
        };
    }

    async function apply({ filePath, version, imagePath, imageVersion, mode, backup, renumber }) {
        await wait(80);
        const original = inspect(filePath);
        const file = find(filePath);
        const image = images.get(imagePath);
        if (!image || image.imageVersion !== imageVersion || original.version !== version) {
            throw new Error('미리 본 가상 파일이 변경되었습니다. 다시 확인해 주세요.');
        }
        const add = original.canAdd && mode === 'add';
        const pageCount = file.page_count + Number(add);
        const destination = original.conversion ? filePath.replace(/\.[^.]+$/, '.cbz') : filePath;
        const patch = {
            cover: image.dataUrl, coverVersion: Number(version) + 1, coverEntry: imagePath,
            page_count: pageCount, pages: pageCount, renumber: original.canRenumber && renumber,
        };
        let readingAdjustment;
        if (add) {
            readingAdjustment = {
                sourcePath: filePath, filePath: destination, format: original.kind,
                pageOffset: 1, pageCount, previousUpdatedAt: file.readingState?.updatedAt,
            };
            if (file.readingState) {
                patch.readingState = remapCoverReadingState(file.readingState, readingAdjustment);
                readingAdjustment.readingState = patch.readingState;
            }
        }
        if (original.conversion) {
            if (find(destination)) throw new Error('같은 이름의 가상 파일이 있습니다.');
            sources.set(destination, { ...file, ...patch, format: 'CBZ', ext: '.cbz', name: destination.split('/').pop(),
                path: destination, full_path: destination });
        } else update(filePath, patch);
        if (!sources.has(filePath)) store.changed();
        return {
            success: true, sourcePath: filePath, filePath: destination, readingAdjustment,
            backupPath: backup && original.storage === 'file' && !original.conversion ? backupPath(file) : '',
        };
    }

    return {
        inspectCoverEditor: inspect,
        previewCoverEditorImage: path => sample(parseInt(path.split('/').at(-1), 10)),
        previewCoverEditorClipboardImage: () => sample(6),
        previewCoverEditorImportedImage: () => ({ cancelled: true }),
        listCoverEditorArchiveImages: listImages,
        previewCoverEditorArchiveThumbnails: ({ filePath, entryNames }) => ({
            entries: entryNames.map(name => {
                const image = sample(internalIndex(filePath, name));
                return { ...image, name, thumbnail: image.dataUrl, thumbnailDataUrl: image.dataUrl };
            }),
        }),
        previewCoverEditorArchiveImage: ({ filePath, entryName }) => sample(internalIndex(filePath, entryName)),
        cacheMetadataRemoteCover: url => {
            const image = sample(art.samples.indexOf(url));
            return { ...image, thumbnail: image.dataUrl, filePath: image.imagePath };
        },
        previewCoverEditorMetadataImage: ({ imageUrl }) => sample(art.samples.indexOf(imageUrl)),
        releaseCoverEditorImages: () => {},
        applyCoverEditor: apply,
        loadTextCleanerFile: path => {
            const file = find(path);
            if (file?.format !== 'TXT') return { ok: false };
            const text = file.text ?? (file.id === 2 ? sampleText : textBook(file));
            const size = byteCount(text);
            return {
                ok: true, filePath: path, text, encoding: file.encoding || 'utf-8', byteLength: size,
                snapshot: { size, revision: file.textRevision || 0 },
            };
        },
        saveTextCleanerFile: ({ filePath, snapshot, text, backup }) => {
            const file = find(filePath);
            if (file?.format !== 'TXT' || snapshot?.revision !== (file.textRevision || 0) || typeof text !== 'string') {
                return { ok: false, error: { code: 'SOURCE_CHANGED' } };
            }
            const encoding = 'utf-8-bom';
            const size = byteCount(text) + 3;
            const revision = snapshot.revision + 1;
            update(filePath, { text, size, encoding, textRevision: revision });
            store.changed();
            return { ok: true, encoding, byteLength: size, snapshot: { revision, size }, backupPath: backup ? backupPath(file) : '' };
        },
    };
}
