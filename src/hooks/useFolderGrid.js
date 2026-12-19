import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { createFolderGridLayout } from '../folderGridLayout.js';
import { useFolderNavigationRestore } from './useFolderNavigationRestore.js';

export function useFolderGrid({
    containerRef, groups, scale, tiles = false, fileLookup, navigationRestore,
    onNavigationRestore, onScroll, onVisibleFilesChange, onFirstRowHeightChange,
}) {
    const [viewport, setViewport] = useState({ width: 0, height: 0, fontSize: 13, scrollTop: 0 });
    const padding = 18;
    const gapX = 16;
    const gapY = tiles ? 12 : 20;
    const size = Number(scale) || 50;
    const desired = Math.round(tiles ? Math.max(260, 234 + size * 1.8) : 72 + size * 0.52 + Math.max(0, size - 75));
    const available = Math.max(1, viewport.width - padding * 2);
    const columnCount = Math.max(1, Math.floor((available + gapX) / (desired + gapX)));
    const columnWidth = Math.max(1, Math.min(tiles ? available : desired * 1.16, (available + gapX) / columnCount - gapX));
    const imageWidth = tiles ? Math.min(Math.round(52 + size * 0.56), columnWidth * 0.36) : columnWidth;
    const imageHeight = Math.round(imageWidth * 1.5);
    const itemHeight = tiles ? Math.max(imageHeight + 18, Math.ceil(viewport.fontSize * 8.5))
        : imageHeight + Math.ceil(10 + viewport.fontSize * 2.9);
    const rowHeight = itemHeight + gapY;
    const height = viewport.height || 600;
    const layout = useMemo(() => createFolderGridLayout(groups, {
        columnCount, columnWidth, rowHeight, horizontalGap: gapX, verticalGap: gapY, padding, viewportHeight: height,
    }), [groups, columnCount, columnWidth, rowHeight, gapY, height]);

    const first = layout.boundsAt(0);
    const firstRowBottom = viewport.width && first ? first.top + first.height : 0;
    useLayoutEffect(() => {
        onFirstRowHeightChange?.(firstRowBottom);
    }, [firstRowBottom, onFirstRowHeightChange]);

    const setScroll = useCallback(scrollTop => {
        setViewport(current => current.scrollTop === scrollTop ? current : { ...current, scrollTop });
    }, []);
    useLayoutEffect(() => {
        const container = containerRef.current;
        if (!container) return undefined;
        const measure = () => {
            const style = getComputedStyle(container);
            const rail = parseFloat(style.getPropertyValue('--folder-character-index-space')) || 0;
            const width = Math.max(0, container.clientWidth - rail);
            const height = container.clientHeight;
            if (!width || !height) return;
            setViewport({ width, height, fontSize: parseFloat(style.fontSize) || 13, scrollTop: container.scrollTop });
        };
        measure();
        const observer = new ResizeObserver(measure);
        observer.observe(container);
        const appearance = new MutationObserver(measure);
        appearance.observe(document.documentElement, { attributes: true, attributeFilter: ['style'] });
        return () => {
            observer.disconnect();
            appearance.disconnect();
        };
    }, [containerRef]);

    const previous = useRef(null);
    useLayoutEffect(() => {
        const container = containerRef.current;
        const before = previous.current;
        let scrollTop = viewport.scrollTop;
        if (!navigationRestore && before && before.groups === groups && before.layout !== layout && before.scrollTop > 0) {
            const first = before.layout.visible(before.scrollTop, 0).find(row => row.file);
            const next = first && layout.boundsAt(first.fileIndex);
            if (next) scrollTop = layout.physicalTop(next.top - (first.top - before.scrollTop));
        }
        if (container && viewport.width && scrollTop !== viewport.scrollTop) {
            container.scrollTop = scrollTop;
            setScroll(container.scrollTop);
        }
        previous.current = { groups, layout, scrollTop };
    }, [containerRef, layout, viewport.width, viewport.scrollTop, groups, navigationRestore, setScroll]);

    const path = navigationRestore?.revealPath;
    const revealBounds = useMemo(() => {
        if (!path) return null;
        let i = fileLookup?.getIndex(path);
        if (i === undefined) {
            let offset = 0;
            for (const group of groups) {
                const index = group.files.findIndex(file => file.path === path);
                if (index !== -1) { i = index + offset; break; }
                offset += group.files.length;
            }
        }
        return i === undefined ? null : layout.revealBounds(i);
    }, [groups, fileLookup, layout, path]);
    useFolderNavigationRestore({
        containerRef, navigationRestore, onNavigationRestore, revealBounds,
        viewportReady: viewport.width > 0 && viewport.height > 0,
        onScrollPositionChange: position => setScroll(position.scrollTop),
    });

    const virtualRows = useMemo(() => viewport.width ? layout.visible(viewport.scrollTop) : [],
        [layout, viewport.scrollTop, viewport.width]);
    const paths = useRef(null);
    useEffect(() => {
        const items = virtualRows.filter(row => row.file).map(row => row.file);
        if (paths.current?.callback === onVisibleFilesChange && paths.current?.items.length === items.length
            && items.every((item, i) => paths.current.items[i] === item)) return;
        paths.current = { callback: onVisibleFilesChange, items };
        onVisibleFilesChange?.(items);
    }, [onVisibleFilesChange, virtualRows]);
    const handleGridScroll = event => {
        setScroll(event.currentTarget.scrollTop);
        onScroll?.(event);
    };
    return {
        layout, virtualRows, handleGridScroll, columnCount, columnWidth, padding,
        imageWidth, imageHeight, itemHeight, gapX, gapY,
    };
}
