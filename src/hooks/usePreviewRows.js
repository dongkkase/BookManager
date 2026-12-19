import { useLayoutEffect, useRef, useState } from 'react';
import { resultLogWindow } from '../resultLog.js';

// Only the presentation is windowed. Callers keep the entire plan for validation and execution.
export function usePreviewRows(count, estimatedHeight = 34) {
    const viewport = useRef(null);
    const [view, setView] = useState({ top: 0, height: 300, unit: estimatedHeight });
    const virtual = count > 100;
    useLayoutEffect(() => {
        const container = viewport.current;
        if (!container || !virtual) return undefined;
        const measure = () => {
            const unit = container.querySelector('[data-preview-row]')?.getBoundingClientRect().height || estimatedHeight;
            setView({ top: container.scrollTop, height: container.clientHeight, unit });
        };
        measure();
        const observer = new ResizeObserver(measure);
        observer.observe(container);
        return () => observer.disconnect();
    }, [count, virtual, estimatedHeight]);

    const { start, end } = virtual ? resultLogWindow(count, view.top, view.height, view.unit) : { start: 0, end: count };
    return {
        start, end,
        before: start * view.unit,
        after: (count - end) * view.unit,
        viewportProps: {
            ref: viewport,
            tabIndex: 0,
            onScroll: virtual ? event => {
                const top = event.currentTarget.scrollTop;
                setView(current => current.top === top ? current : { ...current, top });
            } : undefined,
        },
    };
}
