import { useCallback, useEffect, useRef } from 'react';
import { collectMarqueePaths, edgeScrollSpeed, intersectTableRows, listGesture, listRectangle } from '../fileMarquee.js';

const HANDLE = '.thumbnail-cover-card, .thumb-label, .tile-cover-card, .tile-title, .cover-cell, .primary-cell';
const CONTROL = 'thead, .group-header-row, .folder-view-group-header, button, input, select, textarea, a, [contenteditable], [role="separator"]';

export function useFileMarquee({
    containerRef, stateRef, selectionBoxRef, selectedFileLookup, layout, tableRows, rowHeight, onDragSelect,
}) {
    const current = useRef(null);
    current.current = { selectedFileLookup, layout, tableRows, rowHeight, onDragSelect };
    const cleanup = useRef(null);
    const stop = useCallback(() => {
        cleanup.current?.();
        cleanup.current = null;
    }, []);
    useEffect(() => stop, [stop]);

    useEffect(() => {
        const container = containerRef?.current;
        if (!container) return;
        const updateModifier = event => {
            if (!['Control', 'Meta', 'Shift'].includes(event.key)) return;
            container.toggleAttribute('data-area-modifier', event.ctrlKey || event.metaKey || event.shiftKey);
        };
        const clearModifier = () => container.removeAttribute('data-area-modifier');
        window.addEventListener('keydown', updateModifier, true);
        window.addEventListener('keyup', updateModifier, true);
        window.addEventListener('blur', clearModifier);
        return () => {
            window.removeEventListener('keydown', updateModifier, true);
            window.removeEventListener('keyup', updateModifier, true);
            window.removeEventListener('blur', clearModifier);
            clearModifier();
        };
    }, [containerRef]);

    const begin = useCallback(event => {
        stop();
        const container = containerRef?.current;
        if (!container || event.button !== 0) return;
        const target = event.target;
        const item = target.closest('[data-file-path]');
        const path = item?.dataset.filePath;
        const settings = current.current;
        const box = selectionBoxRef.current;
        const bounds = container.getBoundingClientRect();
        const left = bounds.left + container.clientLeft;
        const top = bounds.top + container.clientTop;
        const edge = top + container.clientHeight;
        const mode = listGesture({
            path, selected: settings.selectedFileLookup.has(path), draggable: item?.draggable,
            button: event.button, ctrlKey: event.ctrlKey, metaKey: event.metaKey, shiftKey: event.shiftKey,
            onHandle: Boolean(target.closest(HANDLE)),
            onControl: Boolean(target.closest(CONTROL)) || event.clientX >= left + container.clientWidth || event.clientY >= edge,
        });
        const gesture = { mode, moved: false, path };
        stateRef.current = gesture;
        if (mode !== 'area') return;
        if (item) event.preventDefault();

        const header = container.querySelector('thead')?.offsetHeight || 0;
        const tableWidth = container.querySelector('table')?.offsetWidth || 0;
        const origin = { x: event.clientX, y: event.clientY };
        const base = event.ctrlKey || event.metaKey ? settings.selectedFileLookup : null;
        let pointer = origin;
        let frame = 0;
        let previousTime = 0;
        const project = (point, scroll) => ({
            x: Math.max(0, Math.min(container.clientWidth, point.x - left)) + container.scrollLeft,
            y: Math.max(header, Math.min(container.clientHeight, point.y - top)) + scroll,
        });
        const absoluteTop = () => current.current.layout?.logicalTop(container.scrollTop) ?? container.scrollTop;
        const start = project(origin, absoluteTop());

        const paint = time => {
            frame = 0;
            const velocity = edgeScrollSpeed(pointer.y, top + header, edge);
            const elapsed = previousTime ? Math.min(36, time - previousTime) : 16;
            previousTime = time;
            const oldTop = container.scrollTop;
            if (velocity) container.scrollTop += velocity * elapsed / 16;
            const scrollTop = absoluteTop();
            const rect = listRectangle(start, project(pointer, scrollTop));
            const y1 = Math.max(header, rect.top - scrollTop);
            const y2 = Math.min(container.clientHeight, rect.bottom - scrollTop);
            if (box) {
                box.style.display = 'block';
                box.style.left = rect.left + 'px';
                box.style.top = (container.scrollTop + y1) + 'px';
                box.style.width = (rect.right - rect.left) + 'px';
                box.style.height = Math.max(0, y2 - y1) + 'px';
            }
            // Only repaint mounted nodes. Enumerate the logical selection once, on mouseup.
            const marks = [];
            for (const node of container.querySelectorAll('[data-file-path]')) {
                const r = node.getBoundingClientRect();
                const y = r.top - top + scrollTop;
                const x = r.left - left + container.scrollLeft;
                const inside = x <= rect.right && x + r.width >= rect.left && y <= rect.bottom && y + r.height >= rect.top;
                marks.push([node, inside || base?.has(node.dataset.filePath)]);
            }
            for (const [node, inside] of marks) {
                node.dataset.marquee = inside ? 'in' : 'out';
            }
            if (velocity && container.scrollTop !== oldTop) frame = requestAnimationFrame(paint);
        };

        const move = e => {
            pointer = { x: e.clientX, y: e.clientY };
            if (!gesture.moved && Math.abs(pointer.x - origin.x) <= 3 && Math.abs(pointer.y - origin.y) <= 3) return;
            if (!gesture.moved) container.setAttribute('data-area-selecting', '');
            gesture.moved = true;
            e.preventDefault();
            if (!frame) frame = requestAnimationFrame(paint);
        };
        const commit = e => {
            if (e.button !== 0) return;
            stop();
            if (!gesture.moved) return;
            const latest = current.current;
            const intersect = latest.layout?.intersect || ((rect, accept) => (
                intersectTableRows(latest.tableRows, latest.rowHeight, header, tableWidth, rect, accept)
            ));
            const end = project({ x: e.clientX, y: e.clientY }, absoluteTop());
            const { paths, activePath } = collectMarqueePaths(intersect, start, end, base);
            latest.onDragSelect?.(paths, { activePath });
        };
        const cancel = () => {
            gesture.moved = true;
            stop();
        };
        const escape = e => {
            if (e.key !== 'Escape') return;
            e.stopImmediatePropagation();
            e.preventDefault();
            cancel();
        };
        const scroll = () => {
            if (gesture.moved && !frame) frame = requestAnimationFrame(paint);
        };
        window.addEventListener('mousemove', move, true);
        window.addEventListener('mouseup', commit, true);
        window.addEventListener('blur', cancel);
        window.addEventListener('keydown', escape, true);
        window.addEventListener('pointercancel', cancel, true);
        container.addEventListener('scroll', scroll);
        cleanup.current = () => {
            if (frame) cancelAnimationFrame(frame);
            if (box) box.style.display = 'none';
            if (gesture.moved) {
                container.removeAttribute('data-area-selecting');
                for (const node of container.querySelectorAll('[data-marquee]')) delete node.dataset.marquee;
            }
            window.removeEventListener('mousemove', move, true);
            window.removeEventListener('mouseup', commit, true);
            window.removeEventListener('blur', cancel);
            window.removeEventListener('keydown', escape, true);
            window.removeEventListener('pointercancel', cancel, true);
            container.removeEventListener('scroll', scroll);
        };
    }, [containerRef, selectionBoxRef, stateRef, stop]);

    const drag = useCallback((event, file, start) => {
        const gesture = stateRef.current;
        if (gesture.mode === 'area' || gesture.mode === 'ignore' || gesture.moved) {
            event.preventDefault();
            return;
        }
        gesture.moved = true;
        stop();
        start?.(event, file);
    }, [stateRef, stop]);

    return { begin, drag };
}
