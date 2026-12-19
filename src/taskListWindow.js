export function taskRows(count, top, height, unit, pin = -1) {
    if (count <= 100) return { start: 0, end: count, before: 0, after: 0 };
    const size = Math.ceil(height / unit) + 16;
    const start = Math.max(0, Math.min(count - size, Math.floor(top / unit) - 8));
    const end = Math.min(count, start + size);
    const pinned = pin >= 0 && pin < count && (pin < start || pin >= end) ? pin : -1;
    return { start, end, before: start * unit, after: (count - end) * unit, pinned };
}

export function treeGeometry(groups, expanded, rootHeight, unit) {
    let offset = 0;
    const byId = new Map();
    const rows = groups.map(group => {
        const start = offset;
        const count = expanded.has(group.id) ? group.volumes.length : 0;
        offset += rootHeight + count * unit;
        const row = { group, start, end: offset, count };
        byId.set(group.id, row);
        return row;
    });
    return { rows, height: offset, byId };
}

// Keep the real parent inside its full-height section so sticky positioning works while children unmount.
export function treeWindow(layout, view, focused) {
    const entries = [];
    const { top, height, unit, root } = view;
    let offset = 0;
    for (const row of layout.rows) {
        if (layout.rows.length > 64 && row.group.id !== focused
            && (row.start > top + height + 3 * root || row.end < top - 3 * root)) continue;
        const start = Math.max(0, Math.min(row.count, Math.floor((top - row.start - root) / unit) - 8));
        const end = Math.max(start, Math.min(row.count, Math.ceil((top + height - row.start) / unit) + 8));
        entries.push({
            item: row.group,
            gap: row.start - offset,
            start,
            end,
            before: start * unit,
            after: (row.count - end) * unit,
        });
        offset = row.end;
    }
    return { entries, tail: layout.height - offset };
}

export function revealTaskOffset(view, offset, size, sticky = 0) {
    const available = view.height - view.header;
    if (offset < view.top + sticky) return Math.max(0, offset - sticky);
    if (offset + size > view.top + available) return Math.max(0, offset + size - available);
    return view.top;
}
