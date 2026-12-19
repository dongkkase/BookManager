import { useCallback, useLayoutEffect, useRef, useState } from 'react';
import { revealTaskOffset, taskRows } from '../taskListWindow.js';

// Scroll the native surface. Only the visible part of the task list is mounted.
export function useTaskViewport(ref, count, rowSelector, { rootSelector, estimate = 38, revision } = {}) {
    const [view, setView] = useState({ top: 0, height: 400, header: 32, root: 56, unit: estimate });
    const latest = useRef(view);
    const [pinned, setPinned] = useState(-1);
    useLayoutEffect(() => {
        const container = ref.current;
        if (!container || !count) return undefined;
        let frame = 0;
        const measure = () => {
            if (!container.clientHeight) return;
            const boxHeight = selector => selector && container.querySelector(selector)?.getBoundingClientRect().height;
            const current = latest.current;
            const next = {
                top: container.scrollTop,
                height: container.clientHeight,
                header: boxHeight('thead, .org-tree-header') || 0,
                root: boxHeight(rootSelector) || current.root,
                unit: boxHeight(rowSelector) || current.unit,
            };
            if (Object.keys(next).every(field => next[field] === current[field])) return;
            latest.current = next;
            setView(next);
        };
        const scroll = () => {
            if (frame) return;
            frame = requestAnimationFrame(() => {
                frame = 0;
                if (latest.current.top === container.scrollTop) return;
                latest.current = { ...latest.current, top: container.scrollTop };
                setView(latest.current);
            });
        };
        measure();
        const observer = new ResizeObserver(measure);
        for (const node of [container, container.querySelector(rowSelector),
            container.querySelector('thead, .org-tree-header'), rootSelector && container.querySelector(rootSelector)]) {
            if (node) observer.observe(node);
        }
        container.addEventListener('scroll', scroll, { passive: true });
        return () => {
            cancelAnimationFrame(frame);
            observer.disconnect();
            container.removeEventListener('scroll', scroll);
        };
    }, [ref, count, rowSelector, rootSelector, revision]);
    const reveal = useCallback((offset, size, sticky = 0) => {
        if (!ref.current) return;
        ref.current.scrollTop = revealTaskOffset({ ...latest.current, top: ref.current.scrollTop }, offset, size, sticky);
        latest.current = { ...latest.current, top: ref.current.scrollTop };
        setView(latest.current);
    }, [ref]);
    const revealIndex = useCallback(index => reveal(index * latest.current.unit, latest.current.unit), [reveal]);
    return { ...taskRows(count, view.top, view.height, view.unit, pinned), view, reveal, revealIndex, setPinned };
}
