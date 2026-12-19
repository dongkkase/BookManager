import React, { useLayoutEffect, useRef, useState } from 'react';
import { resultLogWindow } from '../resultLog';
import { isShortcutKey } from '../interactionPolicy';

export function VirtualLog({ lines, label }) {
    const viewport = useRef(null);
    const [position, setPosition] = useState({ top: 0, height: 320, unit: 22 });
    const selected = useRef(false);
    const [allSelected, showSelection] = useState(false);
    const setAllSelected = value => {
        selected.current = value;
        showSelection(value);
    };
    const { start, end } = resultLogWindow(lines.length, position.top, position.height, position.unit);

    useLayoutEffect(() => {
        const element = viewport.current;
        element.scrollTop = 0;
        setAllSelected(false);
        const measure = () => {
            const unit = parseFloat(getComputedStyle(element).lineHeight);
            setPosition({ top: element.scrollTop, height: element.clientHeight, unit });
        };
        measure();
        const observer = new ResizeObserver(measure);
        observer.observe(element);
        return () => observer.disconnect();
    }, [lines]);

    return (
        <div ref={viewport} tabIndex={0} role="list" aria-label={label}
            className="result-log-content virtual-log" data-selected={allSelected || undefined}
            onScroll={event => {
                const top = event.currentTarget.scrollTop;
                setPosition(current => ({ ...current, top }));
            }}
            onMouseDown={() => setAllSelected(false)}
            onBlur={() => setAllSelected(false)}
            onKeyDown={event => {
                if (event.nativeEvent.isComposing) return;
                if ((event.ctrlKey || event.metaKey) && isShortcutKey(event, 'a')) {
                    event.preventDefault();
                    window.getSelection()?.removeAllRanges();
                    setAllSelected(true);
                }
            }}
            onCopy={event => {
                if (!selected.current) return;
                event.preventDefault();
                event.clipboardData.setData('text/plain', lines.join('\n'));
            }}>
            <div style={{ height: position.unit * lines.length, paddingTop: position.unit * start }}>
                {lines.slice(start, end).map((line, i) => (
                    <div role="listitem" aria-setsize={lines.length} aria-posinset={start + i + 1}
                        key={start + i} style={{ height: position.unit }}>{line}</div>
                ))}
            </div>
        </div>
    );
}
