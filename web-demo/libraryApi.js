import { collectFolderTagCategories, filterFilesByFolderTags } from '../src/folderTagFilter.js';
import { ALL, ROOT } from './library.js';
import { createLibraryIndex, scoped } from './libraryIndex.js';
import { createLibraryChanges } from './libraryChanges.js';
import { readingState } from './session.js';

const success = { success: true };
const missing = { success: false, error: '가상 서재에서 찾을 수 없습니다.' };
export function createLibraryApi(store, wait) {
    const { find, scan, children, config, preview, events, recent } = store;
    const stat = path => {
        const file = find(path);
        return { path, exists: !!file, isDirectory: !!file?.isDirectory, isFile: !!file?.isFile, size: file?.size || 0, mtime: file?.mtime || 0 };
    };
    return {
        stat,
        exists: path => !!find(path),
        getRoots: () => [ROOT, ALL],
        getSpecialPaths: () => ({ home: ROOT, documents: ROOT }),
        getLibraryScanStates: () => config.libraries.map((libraryPath, index) => ({
            libraryPath, status: 'indexed', needsScan: false, indexedCount: find(libraryPath)?.file_count || 0,
            lastCheckedAt: '2026-12-17T05:20:00Z',
            lastScannedAt: new Date(2026, 11, 17 - index, 14, 20).toISOString(),
        })),
        getLibraryFolderChildren: (root, path) => ({
            indexed: true, children: children(path || root).map(child => ({
                ...child, isFolder: true, childFolderCount: children(child.path).length,
                recursiveFileCount: child.file_count,
                directFileCount: child.file_count - children(child.path).reduce((total, row) => total + row.file_count, 0),
            })),
        }),
        readDir: path => path === ALL ? [] : scan(path).map(({ path, name, isDirectory, size }) => ({
            path, name, isDirectory, isFile: !isDirectory, size,
        })),
        scanFolder: (path, options = {}) => scan(path, options.includeSubfolders, options.includeDirectories),
        getFolderDetails: path => {
            const rows = store.getBooks(path);
            return { success: true, details: {
                fileCount: rows.length, folderCount: children(path).length, totalSize: rows.reduce((sum, book) => sum + book.size, 0),
                files: rows.slice(0, 8).map(preview),
            } };
        },
        cancelFolderDetails: () => success,
        getFilePreview: path => find(path) ? { success: true, file: preview(find(path)) } : missing,
        listRecentReading: limit => [...recent].slice(0, limit || 50).map(find).filter(Boolean).map(file => ({
            ...preview(file), lastReadAt: file.readingState?.lastReadAt,
        })),
        removeRecentReading: paths => {
            for (const path of [paths].flat()) recent.delete(path);
            store.recentChanged();
            return success;
        },
        clearRecentReading: () => {
            recent.clear();
            store.recentChanged();
            return success;
        },
        readingLists: request => ({ success: true, ...store.list(request) }),
        getReadingStates: paths => paths.map(path => find(path)?.readingState).filter(Boolean),
        updateReadingProgress: (paths, action) => {
            const states = [];
            const errors = [];
            for (const path of paths) {
                const file = find(path);
                if (!file?.isFile) {
                    errors.push({ filePath: path, message: missing.error });
                    continue;
                }
                const state = readingState(file, action === 'mark-read' ? 100 : 0,
                    file.readingState?.lastReadAt, new Date().toISOString());
                state.locator = { kind: 'normalized', normalizedPosition: state.scrollPercent / 100 };
                store.update(path, { readingState: state });
                states.push(state);
            }
            if (states.length) {
                store.changed();
                store.recentChanged();
            }
            return { success: !errors.length, states, errors };
        },
        ...createLibraryIndex(store, wait),
        getLibraryTagFacets: scopes => {
            const rows = scoped(store, scopes);
            return { totalCount: rows.length, categories: collectFolderTagCategories(rows) };
        },
        searchLibraryTags: (scopes, selections, mode) => filterFilesByFolderTags(scoped(store, scopes), selections, mode),
        searchAuthorProfiles: () => ({ success: true, profiles: [], results: [] }),
        searchAuthorPhotos: () => ({ success: true, photos: [], results: [] }),
        ...createLibraryChanges(store),
        saveRating: (path, rating) => {
            const file = store.update(path, { rating });
            if (!file) return missing;
            events.emit('onRatingsChanged', { paths: [path], rating });
            store.changed();
            return { success: true, file, rating };
        },
    };
}
