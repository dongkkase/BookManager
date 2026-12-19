import React, { memo, useId, useLayoutEffect, useRef, useState } from 'react';
import { useTaskViewport } from '../../hooks/useTaskViewport';
import { FaIcon } from '../FaIcon';

export const AudioTrackList = memo(function AudioTrackList({ queue, duration, disabled, onOpen, t }) {
    const list = useRef(null);
    const id = useId();
    const { items, currentIndex } = queue;
    const [cursor, setCursor] = useState(currentIndex);
    const { start, end, before, after, revealIndex } = useTaskViewport(
        list, items.length, '.audiobook-queue-item', { estimate: 44, revision: items },
    );

    useLayoutEffect(() => {
        const index = Math.max(0, currentIndex);
        setCursor(index);
        if (list.current?.clientHeight) {
            revealIndex(index);
            return;
        }
        // A newly mounted native dialog gets its first layout after showModal().
        const frame = requestAnimationFrame(() => revealIndex(index));
        return () => cancelAnimationFrame(frame);
    }, [currentIndex, items, revealIndex]);

    const open = item => {
        if (!item || item.current || disabled) return;
        onOpen(item.fileName);
    };

    const navigate = event => {
        if (!items.length) return;
        const keys = { ArrowUp: cursor - 1, ArrowDown: cursor + 1, Home: 0, End: items.length - 1 };
        if (event.key === 'Enter' || event.key === ' ') {
            if (!event.repeat) open(items[cursor]);
        } else if (Object.hasOwn(keys, event.key)) {
            const next = Math.max(0, Math.min(keys[event.key], items.length - 1));
            setCursor(next);
            revealIndex(next);
        } else {
            return;
        }
        event.stopPropagation();
        event.preventDefault();
    };

    if (!items.length) return <p className="audiobook-empty">{t('noQueue')}</p>;
    return (
        <div
            className="audiobook-queue-list"
            role="listbox"
            aria-label={t('playlist')}
            tabIndex={0}
            ref={list}
            onKeyDown={navigate}
            onFocus={event => {
                if (event.currentTarget.matches(':focus-visible')) revealIndex(cursor);
            }}
            aria-activedescendant={cursor >= start && cursor < end ? `${id}-${cursor}` : undefined}
        >
            <div role="presentation" style={{ height: before }} />
            {items.slice(start, end).map((item, offset) => {
                const index = start + offset;
                return (
                    <div
                        key={item.fileName}
                        role="option"
                        id={`${id}-${index}`}
                        aria-posinset={index + 1}
                        aria-setsize={items.length}
                        aria-current={item.current || undefined}
                        aria-disabled={disabled || item.current || undefined}
                        aria-selected={index === cursor}
                        className={`audiobook-queue-item${item.current ? ' is-current' : ''}`}
                        title={item.fileName}
                        onClick={() => {
                            setCursor(index);
                            open(item);
                        }}
                    >
                        <span className="audiobook-queue-index">
                            {item.current ? <FaIcon name="volumeHigh" size={14} /> : String(index + 1).padStart(2, '0')}
                        </span>
                        <span className="audiobook-queue-name">{item.title || item.fileName}</span>
                        {item.current && <span className="audiobook-current-label">{t('currentTrack')}</span>}
                        <span className="audiobook-queue-type">
                            {item.current && duration ? duration : item.extension?.replace(/^\./, '').toUpperCase()}
                        </span>
                    </div>
                );
            })}
            <div role="presentation" style={{ height: after }} />
        </div>
    );
});
