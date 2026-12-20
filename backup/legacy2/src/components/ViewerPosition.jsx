import React, { useRef, useState } from 'react';

export function ViewerPosition({ current, count, direction, disabled, label, onNavigate, onReturn }) {
    const [draft, setDraft] = useState(null);
    const pointer = useRef(null);
    const limit = Math.max(1, count);
    const page = Math.max(1, Math.min(limit, Number(draft) || current));
    const cancel = () => {
        pointer.current = null;
        setDraft(null);
    };
    const commit = (value, returnFocus) => {
        cancel();
        if (!disabled && value && Number(value) > 0) {
            onNavigate(Math.min(limit, Number(value)) - 1);
        }
        if (returnFocus) onReturn();
    };

    return (
        <div
            role="group"
            className="viewer-position"
            aria-label={label}
            onKeyDown={event => {
                if (event.nativeEvent.isComposing) return;
                if (event.key === 'Escape' || event.key === 'Enter') {
                    event.stopPropagation();
                    event.preventDefault();
                    commit(event.key === 'Enter' ? draft : null, true);
                }
            }}
        >
            <input
                type="text"
                inputMode="numeric"
                value={disabled ? '' : draft ?? page}
                aria-label={label}
                disabled={disabled}
                maxLength={String(limit).length}
                onChange={event => setDraft(event.target.value.replace(/[^0-9]/g, ''))}
                onFocus={event => event.target.select()}
                onBlur={() => setDraft(null)}
            />
            <span>/ {disabled ? '–' : count}</span>
            <input
                type="range"
                dir={direction}
                aria-label={label}
                min={1}
                max={limit}
                value={page}
                disabled={disabled || limit < 2}
                onPointerDown={event => {
                    if (event.button !== 0 || !event.isPrimary) return;
                    event.currentTarget.setPointerCapture(event.pointerId);
                    pointer.current = event.pointerId;
                }}
                onChange={event => {
                    // Dragging previews a number without rendering intermediate pages.
                    if (pointer.current != null) setDraft(event.target.value);
                    else commit(event.target.value, false);
                }}
                onPointerUp={event => {
                    if (pointer.current === event.pointerId) commit(event.currentTarget.value, true);
                }}
                onLostPointerCapture={cancel}
                onPointerCancel={cancel}
                onBlur={cancel}
            />
            <strong>{disabled ? '–' : Math.round(page * 100 / limit) + '%'}</strong>
        </div>
    );
}
