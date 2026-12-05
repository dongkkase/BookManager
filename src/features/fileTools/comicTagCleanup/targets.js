import { isComicTagCleanupPath } from '../../../fileTools.js';
import { resolveReadingActionPaths } from '../../../folderReadingActions.js';
import { normalizeMetadataFilePath } from '../../../audiobookCoverPolicy.js';
import { mergeComicTagValues } from '../../../metadata/comicTagValues.js';

export function resolveComicTagCleanupPaths(menu, selectedEntries = []) {
    if (!menu || (!['folder', 'library'].includes(menu.type) && !isComicTagCleanupPath(menu.file?.full_path || menu.file?.path))) return [];
    return resolveReadingActionPaths(menu, selectedEntries.filter(entry => entry.isDirectory || isComicTagCleanupPath(entry.full_path || entry.path)));
}

export function applyComicTagCleanupToMetadata(items, paths, tagIds) {
    const changed = new Set(paths.map(normalizeMetadataFilePath));
    const removed = new Set(tagIds);
    return items.map(item => {
        if (!changed.has(normalizeMetadataFilePath(item.filepath || item.path))) return item;
        const metadata = { ...item.metadata };
        for (const field of ['Genre', 'Tags']) {
            const values = String(metadata[field] || '').split(/[,\r\n]+/).map(value => value.trim()).filter(Boolean);
            const remaining = values.filter(value => !removed.has(JSON.stringify([field, value.normalize('NFC')])));
            if (remaining.length !== values.length) metadata[field] = remaining.join(', ');
        }
        return { ...item, metadata };
    });
}

export function applyComicTagAdditionToMetadata(items, results) {
    const saved = new Map(results.filter(result => result.status === 'saved').map(result => [normalizeMetadataFilePath(result.path), result]));
    return items.map(item => {
        const result = saved.get(normalizeMetadataFilePath(item.filepath || item.path));
        if (!result) return item;
        const metadata = { ...item.metadata };
        for (const [field, value] of Object.entries(result.changes || {})) {
            if (field === 'Genre' || field === 'Tags') {
                if (String(metadata[field] || '') === String(result.before?.[field] || '')) metadata[field] = value;
                else {
                    const before = new Set(String(result.before?.[field] || '').split(/[,\r\n]+/u).map(value => value.trim().normalize('NFKC').toLowerCase()));
                    const added = value.split(/[,\r\n]+/u).filter(value => !before.has(value.trim().normalize('NFKC').toLowerCase())).join(', ');
                    metadata[field] = mergeComicTagValues(metadata[field], added);
                }
            } else if (['Volume', 'Number', 'Count'].includes(field) && String(metadata[field] || '') === String(result.before?.[field] || '')) {
                metadata[field] = value;
            }
        }
        return { ...item, metadata };
    });
}
