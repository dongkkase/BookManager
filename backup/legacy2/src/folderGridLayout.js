// Keep the physical scroll box comfortably below Chromium's element height limit.
const MAX_SCROLL_HEIGHT = 8_000_000;

function firstIndex(items, before) {
    let first = 0;
    let last = items.length;
    while (first < last) {
        const middle = (first + last) >>> 1;
        if (before(items[middle])) first = middle + 1;
        else last = middle;
    }
    return first;
}

export function createFolderGridLayout(groups, {
    columnCount, columnWidth, rowHeight, horizontalGap, verticalGap, padding, viewportHeight, headerHeight = 36,
}) {
    let top = padding;
    let index = 0;
    const columns = Math.max(1, columnCount);
    const stride = columnWidth + horizontalGap;
    const itemHeight = rowHeight - verticalGap;
    const blocks = groups.map(group => {
        const block = { group, top, index };
        if (group.name) top += headerHeight;
        block.itemsTop = top;
        top += Math.ceil(group.files.length / columns) * rowHeight;
        index += group.files.length;
        block.bottom = top;
        block.endIndex = index;
        return block;
    });
    const logicalHeight = Math.max(1, top + padding);
    const height = Math.min(logicalHeight, MAX_SCROLL_HEIGHT);
    const extent = Math.max(0, height - viewportHeight);
    const ratio = extent > 0 ? (logicalHeight - viewportHeight) / extent : 1;
    const logicalTop = scroll => Math.min(extent, Math.max(0, scroll)) * ratio;
    const physicalTop = y => Math.min(extent, Math.max(0, y / ratio));
    const getBlock = i => blocks[firstIndex(blocks, block => block.endIndex <= i)];
    const itemTop = (block, i) => block.itemsTop + Math.floor((i - block.index) / columns) * rowHeight;
    const boundsAt = i => {
        const block = getBlock(i);
        if (i < 0 || !block) return null;
        const y = itemTop(block, i);
        return {
            top: y, height: itemHeight, width: columnWidth,
            left: padding + ((i - block.index) % columns) * stride,
            file: block.group.files[i - block.index],
        };
    };
    const revealBounds = i => {
        const bounds = boundsAt(i);
        if (!bounds) return null;
        return {
            top: bounds.top / ratio,
            height: viewportHeight - (viewportHeight - bounds.height) / ratio,
        };
    };

    // Only visit rows that intersect the requested interval. A drag uses the same
    // coordinates as drawing, including group gaps and a partially filled last row.
    function visit(start, end, onItem, onHeader) {
        const from = firstIndex(blocks, block => block.bottom < start);
        for (let b = from; b < blocks.length && blocks[b].top <= end; b += 1) {
            const block = blocks[b];
            if (block.group.name && block.itemsTop >= start) onHeader?.(block);
            const firstRow = Math.max(0, Math.floor((start - block.itemsTop) / rowHeight));
            const lastRow = Math.floor((end - block.itemsTop) / rowHeight);
            const stop = Math.min(block.endIndex, block.index + (lastRow + 1) * columns);
            for (let i = block.index + firstRow * columns; i < stop; i += 1) {
                const y = itemTop(block, i);
                if (y + itemHeight < start) continue;
                const x = padding + ((i - block.index) % columns) * stride;
                onItem(block.group.files[i - block.index], i, x, y);
            }
        }
    }
    function visible(scrollTop, overscan = rowHeight * 2) {
        const start = logicalTop(scrollTop);
        const offset = start - Math.max(0, Math.min(extent, scrollTop));
        const result = [];
        visit(start - overscan, start + viewportHeight + overscan, (file, fileIndex, left, y) => {
            result.push({
                type: 'file', file, key: file.path || 'file:' + fileIndex, fileIndex, left,
                top: y - offset, width: columnWidth, height: itemHeight,
            });
        }, block => result.push({
            type: 'group', group: block.group, key: 'group:' + block.group.name,
            top: block.top - offset, height: headerHeight,
        }));
        return result;
    }
    function intersect({ top, bottom, left, right }, accept) {
        visit(top, bottom, (file, i, x) => {
            if (x <= right && x + columnWidth >= left && file.path) accept(file.path, i);
        });
    }
    return { height, logicalHeight, ratio, logicalTop, physicalTop, visible, boundsAt, revealBounds, intersect };
}
