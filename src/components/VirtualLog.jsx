import React, { useLayoutEffect, useRef, useState } from 'react';
import { resultLogWindow } from '../resultLog';
import { isShortcutKey } from '../interactionPolicy';

export function VirtualLog({ items, label, renderItem, copyText }) {
    const viewport = useRef(null);
    const [position, setPosition] = useState({ top: 0, height: 320, unit: renderItem ? 61 : 22 });
    const selected = useRef(false);
    const [allSelected, showSelection] = useState(false);
    const setAllSelected = value => {
        selected.current = value;
        showSelection(value);
    };
    const virtual = items.length > 250;
    const { start, end } = virtual
        ? resultLogWindow(items.length, position.top, position.height, position.unit)
        : { start: 0, end: items.length };

    useLayoutEffect(() => {
        const element = viewport.current;
        element.scrollTop = 0;
        element.scrollLeft = 0;
        setAllSelected(false);
        if (!virtual) return;
        const measure = () => {
            // A native dialog has no layout until showModal() runs in its parent.
            const unit = element.querySelector('[role="listitem"]')?.getBoundingClientRect().height;
            if (!unit || !element.clientHeight) return;
            setPosition({ top: element.scrollTop, height: element.clientHeight, unit });
        };
        measure();
        const observer = new ResizeObserver(measure);
        observer.observe(element);
        return () => observer.disconnect();
    }, [items, virtual]);

    return (
        <div ref={viewport} tabIndex={0} role="list" aria-label={label}
            className="result-log-content virtual-log" data-selected={allSelected || undefined}
            data-virtual={virtual || undefined} data-plain={!renderItem || undefined}
            onScroll={virtual ? event => {
                const top = event.currentTarget.scrollTop;
                setPosition(current => current.top === top ? current : { ...current, top });
            } : undefined}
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
                event.clipboardData.setData('text/plain', copyText());
            }}>
            <div style={virtual ? { height: position.unit * items.length, paddingTop: position.unit * start } : undefined}>
                {items.slice(start, end).map((item, i) => (
                    <div role="listitem" aria-setsize={items.length} aria-posinset={start + i + 1}
                        key={start + i}>{renderItem ? renderItem(item) : item}</div>
                ))}
            </div>
        </div>
    );
}
