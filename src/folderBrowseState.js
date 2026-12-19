export function fileExtensionLabel(file) {
    if (file?.isDirectory) return '';
    const name = String(file?.name || '');
    const extension = file?.ext || (name.includes('.') ? name.slice(name.lastIndexOf('.') + 1) : '');
    return String(extension).replace(/^\./, '').toUpperCase();
}

export function browseFilterChoices(files, index) {
    const counts = new Map();
    const labels = new Map();
    for (const file of files) {
        if (file?.isDirectory) continue;
        // Indexed libraries repeat a small set of raw extensions on most rows.
        const key = file?.ext;
        let ext = key && labels.get(key);
        if (ext == null || !key) {
            ext = fileExtensionLabel(file);
            if (key) labels.set(key, ext);
        }
        if (ext) counts.set(ext, (counts.get(ext) || 0) + 1);
    }
    return {
        formats: [...counts.entries()].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])),
        initials: index(files),
    };
}

export function toggleBrowseFormat(selection, format) {
    const formats = selection.formats || [];
    return {
        ...selection,
        formats: formats.includes(format) ? formats.filter(value => value !== format) : [...formats, format],
    };
}

export function browseFilter(files, selection, labelFor) {
    const { initial, formats, status } = selection;
    if (!initial && !formats?.length && !status) return files;
    return files.filter(file => (
        (!initial || labelFor(file) === initial)
        && (!formats?.length || formats.includes(fileExtensionLabel(file)))
        && (!status || (!file.isDirectory && readingStatusKey(file.viewerStatus) === status))
    ));
}

function readingStatusKey(status) {
    if (status?.isCompleted) return 'completed';
    return status?.hasReadingProgress ? 'reading' : 'unread';
}

export function foldFileGroups(groups, collapsed) {
    if (!collapsed?.size) return groups;
    return groups.map(group => group.name && collapsed.has(group.name)
        ? { name: group.name, files: [], count: group.files.length, collapsed: true }
        : group);
}

export function nextCollapsedGroups(groups, name) {
    const next = new Set(groups);
    if (next.has(name)) next.delete(name);
    else next.add(name);
    return next;
}

export function pathAtPosition(files, input) {
    const position = Number(input);
    if (!Number.isSafeInteger(position) || position < 1 || position > files.length) return '';
    return files[position - 1].path;
}

export function collectionContents(file, t) {
    if (!Number.isInteger(file.folderCount)) return t('reading_lists.count', [file.count ?? 0]);
    return t('workspace.collectionCounts', [file.folderCount, Math.max(0, file.count - file.folderCount)]);
}
