import { isComicTagCleanupPath } from '../../../fileTools.js';
import { resolveReadingActionPaths } from '../../../folderReadingActions.js';
import { normalizeMetadataFilePath } from '../../../audiobookCoverPolicy.js';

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
