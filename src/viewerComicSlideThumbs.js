export function slideThumbLayout(pageCount, spread, getStepSizeForIndex) {
    if (!spread || typeof getStepSizeForIndex !== 'function') {
        const step = spread ? 2 : 1;
        return {
            count: Math.ceil(pageCount / step),
            pageAt: index => Math.min(index * step, pageCount),
        };
    }
    // For mixed single pages and spreads only the start indexes are needed offscreen.
    const starts = [0];
    for (let page = 0; page < pageCount;) {
        page += getStepSizeForIndex(page) >= 2 && page + 1 < pageCount ? 2 : 1;
        starts.push(page);
    }
    return { count: starts.length - 1, pageAt: index => starts[index] };
}

export function buildSlideThumbGroups({
    items = [],
    spread = false,
    readingDirection = 'ltr',
    getStepSizeForIndex,
    layout = slideThumbLayout(Array.isArray(items) ? items.length : 0, spread, getStepSizeForIndex),
    first = 0,
    end = layout.count,
} = {}) {
    const groups = [];
    for (let index = first; index < Math.min(end, layout.count); index += 1) {
        const groupStartIndex = layout.pageAt(index);
        const pageIndexes = [groupStartIndex];
        if (layout.pageAt(index + 1) === groupStartIndex + 2) {
            pageIndexes.push(groupStartIndex + 1);
            if (readingDirection === 'rtl') pageIndexes.reverse();
        }
        groups.push({
            groupStartIndex,
            pageIndexes,
            items: pageIndexes.map(pageIndex => items[pageIndex]),
        });
    }

    return groups;
}

export function buildComicSlideThumbGroups({ pages = [], ...options } = {}) {
    return buildSlideThumbGroups({
        ...options,
        items: pages,
    }).map(group => ({
        groupStartIndex: group.groupStartIndex,
        pageIndexes: group.pageIndexes,
        pages: group.items,
    }));
}
