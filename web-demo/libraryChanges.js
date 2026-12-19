import { ROOT } from './library.js';

const parent = path => path.slice(0, path.lastIndexOf('/'));
const leaf = path => path.slice(path.lastIndexOf('/') + 1);
const invalid = name => !name || name === '.' || name === '..' || name.includes('\\');
const isBookPath = path => typeof path === 'string' && path.startsWith(ROOT + '/') &&
    path.slice(1).split('/').length >= 3 && !path.slice(1).split('/').some(invalid);

function freePath(find, path) {
    const lastDot = path.lastIndexOf('.');
    const end = lastDot > path.lastIndexOf('/') + 1 ? lastDot : path.length;
    let number = 0;
    let result;
    do { result = path.slice(0, end) + '_' + ++number + path.slice(end); } while (find(result));
    return result;
}

export function createLibraryChanges(store) {
    const { find, changed, recentChanged } = store;
    const history = [];
    function notify() {
        changed();
        recentChanged();
    }

    function apply(plans, rename = false, requestId) {
        const completedMoves = [];
        const errors = [];
        let skippedCount = 0;
        for (const plan of plans) {
            const { src, conflictAction } = plan;
            let dest = plan.dest?.normalize('NFC');
            const row = find(src);
            if (!row || !isBookPath(src) || !isBookPath(dest) || src === dest || dest.startsWith(src + '/') ||
                src.startsWith(dest + '/') || (rename && parent(src) !== parent(dest))) {
                errors.push('가상 서재 경로를 확인해 주세요. ' + src);
                continue;
            }
            if (find(dest)) {
                if (rename) {
                    errors.push('같은 이름이 있습니다. ' + leaf(dest));
                    continue;
                }
                if (conflictAction === 'rename') dest = freePath(find, dest);
                else if (conflictAction === 'overwrite' && !find(dest).isDirectory && !row.isDirectory) store.remove([dest], false);
                else {
                    skippedCount++;
                    continue;
                }
            }
            if (!store.relocate(row, dest)) {
                errors.push('경로를 변경할 수 없습니다. ' + leaf(src));
                continue;
            }
            completedMoves.push({ src, dest, recursive: row.isDirectory });
        }
        if (completedMoves.length) notify();
        const successCount = completedMoves.length;
        if (successCount && requestId) {
            const { src, dest } = completedMoves.at(-1);
            store.events.emit('onTaskProgress', {
                task: 'folder:libraryMove', requestId, libraryPhase: 'moving', currentFile: src, destinationFile: dest,
                processedCount: plans.length, totalCount: plans.length, progress: 100,
            });
        }
        return { success: !errors.length, successCount, skippedCount, errors, completedMoves };
    }
    function multiRenameFiles(mapping) {
        const result = apply(Object.entries(mapping).map(([src, dest]) => ({ src, dest })), true);
        if (result.successCount) {
            history.push(result.completedMoves.map(({ src, dest }) => ({ src: dest, dest: src })).reverse());
            if (history.length > 10) history.shift();
        }
        return result;
    }
    return {
        multiRenameFiles,
        renameFile(path, destination) {
            const next = destination.includes('/') ? destination : parent(path) + '/' + destination;
            const result = multiRenameFiles({ [path]: next });
            return { ...result, oldPath: path, newPath: next, path: next, file: find(next), message: result.errors[0] };
        },
        undoRename() {
            if (!history.length) return { success: false, successCount: 0, errors: [], message: '되돌릴 이름 변경이 없습니다.' };
            const last = history.pop();
            const result = apply(last, true);
            if (result.errors.length) {
                const done = new Set(result.completedMoves.map(move => move.src));
                history.push(last.filter(move => !done.has(move.src)));
            }
            return result;
        },
        findLibraryMoveConflicts: plans => ({
            success: true,
            conflicts: plans.flatMap(({ src, dest }, index) => src !== dest && find(dest) ? [{ src, dest, index }] : []),
        }),
        expandFolderMove: (from, to) => ({
            success: Boolean(find(from)?.isDirectory),
            plans: store.getBooks(from).map(({ path }) => ({ src: path, dest: to + path.slice(from.length) })),
        }),
        executeLibraryMove: (plans, options) => apply(plans, false, options?.requestId),
        applyLibraryMoveIndex: () => ({ success: true }),
        removeEmptyTree(path) {
            if (!find(path)?.isDirectory || !isBookPath(path) || store.getBooks(path).length) return { removed: false };
            return { removed: Boolean(store.remove([path]).length) };
        },
        deleteFiles(paths) {
            const deleted = store.remove(paths);
            const removed = new Set(deleted);
            const errors = paths.filter(path => !removed.has(path)).map(path => '삭제할 수 없는 가상 경로입니다. ' + path);
            return { success: !errors.length, deleted, errors };
        },
    };
}
