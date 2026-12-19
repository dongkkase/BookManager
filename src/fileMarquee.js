export function listGesture({ button, ctrlKey, metaKey, shiftKey, onControl, path, selected, onHandle, draggable }) {
    if (button !== 0 || onControl) return 'ignore';
    if (path && draggable && !ctrlKey && !metaKey && !shiftKey && (selected || onHandle)) return 'file';
    return 'area';
}

export function edgeScrollSpeed(y, top, bottom) {
    if (bottom <= top) return 0;
    const band = Math.min((bottom - top) / 3, 54);
    const distance = Math.min(y - top, bottom - y);
    if (distance >= band) return 0;
    const factor = Math.min(1, (band - distance) / band);
    return (y < (top + bottom) / 2 ? -1 : 1) * (2 + 27 * factor * factor);
}

export function listRectangle(start, end) {
    return {
        left: Math.min(start.x, end.x),
        right: Math.max(start.x, end.x),
        top: Math.min(start.y, end.y),
        bottom: Math.max(start.y, end.y),
    };
}

export function intersectTableRows(rows, rowHeight, headerHeight, tableWidth, rect, accept) {
    if (rect.right < 0 || rect.left > tableWidth || rowHeight <= 0) return;
    const first = Math.max(0, Math.floor((rect.top - headerHeight) / rowHeight));
    const last = Math.min(rows.length - 1, Math.floor((rect.bottom - headerHeight) / rowHeight));
    for (let i = first; i <= last; i += 1) {
        if (rows[i].type === 'file' && rows[i].file.path) accept(rows[i].file.path, rows[i].fileIndex);
    }
}

export function collectMarqueePaths(intersect, start, end, base) {
    const paths = new Set(base);
    let activePath = '';
    intersect(listRectangle(start, end), path => {
        paths.add(path);
        if (!activePath || end.y >= start.y) activePath = path;
    });
    return { paths: Array.from(paths), activePath };
}
