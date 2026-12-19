export function nextSelectionIndex(length, currentIndex, direction) {
    if (length <= 0) return -1;
    return Math.max(0, Math.min(length - 1, currentIndex + direction));
}

export function folderSelectionTarget(groups, currentIndex, key, columnCount = 1) {
    if (!['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(key)) return -1;
    const groupSizes = (Array.isArray(groups) ? groups : [])
        .map(group => Array.isArray(group?.files) ? group.files.length : 0)
        .filter(size => size > 0);
    const length = groupSizes.reduce((total, size) => total + size, 0);
    if (length === 0) return -1;
    if (!Number.isInteger(currentIndex) || currentIndex < 0 || currentIndex >= length) return 0;
    if (key === 'ArrowLeft' || key === 'ArrowRight') {
        return nextSelectionIndex(length, currentIndex, key === 'ArrowLeft' ? -1 : 1);
    }

    const requestedColumns = Number(columnCount);
    const columns = Number.isFinite(requestedColumns) ? Math.max(1, Math.floor(requestedColumns)) : 1;
    let groupIndex = 0;
    let groupStart = 0;
    while (currentIndex >= groupStart + groupSizes[groupIndex]) {
        groupStart += groupSizes[groupIndex];
        groupIndex += 1;
    }
    const groupSize = groupSizes[groupIndex];
    const localIndex = currentIndex - groupStart;
    const column = localIndex % columns;
    const rowStart = localIndex - column;

    if (key === 'ArrowUp') {
        if (rowStart > 0) return groupStart + rowStart - columns + column;
        if (groupIndex === 0) return currentIndex;
        const previousSize = groupSizes[groupIndex - 1];
        const previousRowStart = Math.floor((previousSize - 1) / columns) * columns;
        return groupStart - previousSize + Math.min(previousRowStart + column, previousSize - 1);
    }

    const nextRowStart = rowStart + columns;
    if (nextRowStart < groupSize) return groupStart + Math.min(nextRowStart + column, groupSize - 1);
    if (groupIndex === groupSizes.length - 1) return currentIndex;
    return groupStart + groupSize + Math.min(column, groupSizes[groupIndex + 1] - 1);
}

export function createFileSelectionLookup(files = []) {
    let indexByPath = null;
    const getIndex = filePath => {
        if (!indexByPath) {
            indexByPath = new Map();
            files.forEach((file, index) => {
                const filePath = file?.path;
                if (filePath) indexByPath.set(filePath, index);
            });
        }
        return indexByPath.get(filePath);
    };
    return {
        getIndex,
        getFile: filePath => files[getIndex(filePath)],
    };
}

export function selectedFilesSize(files = [], selectedPaths = []) {
    const selected = new Set(selectedPaths);
    return files.reduce((sum, file) => (
        selected.has(file.path) ? sum + (Number(file.size) || 0) : sum
    ), 0);
}

function entryPath(file) {
    const path = file.path || file.full_path || '';
    const normalized = path.startsWith('/') ? path : path.replaceAll('\\', '/');
    return normalized.endsWith('/') ? normalized.replace(/\/+$/, '') : normalized;
}

function hasCountedParent(file, directories) {
    if (file.folder_path && directories.has(file.folder_path)) return true;
    const path = entryPath(file);
    for (let i = path.lastIndexOf('/'); i > 0; i = path.lastIndexOf('/', i - 1)) {
        if (directories.has(path.slice(0, i))) return true;
    }
    return false;
}

export function summarizeFolderContents(files, { recursive = true } = {}) {
    let folderCount = 0;
    let fileCount = 0;
    let totalBytes = 0;
    let pending = false;
    let incomplete = false;
    const directories = new Set();
    for (const file of files) {
        if (!file.isDirectory) continue;
        folderCount += 1;
        if (recursive && !file.collectionId) directories.add(entryPath(file));
    }

    // An expanded list can contain both a directory total and individual files under it.
    for (const file of files) {
        if (directories.size && hasCountedParent(file, directories)) continue;
        if (!file.isDirectory) fileCount += 1;
        else if (recursive && !file.collectionId) {
            if (file.recursiveFileCount === null) incomplete = true;
            else if (file.recursiveFileCount === undefined) pending = true;
            else fileCount += file.recursiveFileCount;
        }
        if (file.size == null && file.isDirectory && recursive && !file.collectionId) totalBytes = null;
        else if (totalBytes !== null) totalBytes += Number(file.size) || 0;
    }
    return { folderCount, fileCount: pending || incomplete ? null : fileCount, totalBytes, pending: pending && !incomplete };
}

export function summarizeFolderSelection(files, paths, pathSet, lookup) {
    const inOrder = paths.length === files.length && pathSet.size === files.length &&
        files.every((file, index) => file?.path && file.path === paths[index]);
    const entries = [];
    let selectedFileBytes = 0;
    let hasSelectedDirectories = false;
    let remaining = null;
    for (let i = 0; i < paths.length; i++) {
        const file = inOrder ? files[i] : lookup.getFile(paths[i]);
        if (!file) {
            remaining ??= paths.slice(0, i);
            continue;
        }
        remaining?.push(paths[i]);
        const size = Number(file.size) || 0;
        if (file.collectionId) continue;
        entries.push(file);
        if (file.isDirectory) hasSelectedDirectories = true;
        else selectedFileBytes += size;
    }
    return {
        remaining,
        selectedFilesTotalBytes: hasSelectedDirectories ? summarizeFolderContents(entries).totalBytes : selectedFileBytes,
        selectedFileBytes,
        hasSelectedDirectories,
        selectedEntryObjects: entries,
        selectedFileObjects: hasSelectedDirectories ? entries.filter(file => !file.isDirectory) : entries,
    };
}
