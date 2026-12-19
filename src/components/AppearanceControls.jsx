import React, { useEffect, useId, useLayoutEffect, useRef, useState } from 'react';
import { APP_ACCENTS, nextAccent } from '../appAppearance';
import { UiIcon } from './UiIcon';

export function AppearanceControls({ appearance, disabled, t }) {
    const { mode, accent, change } = appearance;
    const [open, setOpen] = useState(false);
    const id = useId();
    const anchor = useRef(null);
    const host = useRef(null);
    const label = t('workspace.palette');
    const toggle = t(mode === 'dark' ? 'workspace.toLight' : 'workspace.toDark');

    useLayoutEffect(() => {
        if (open) host.current?.querySelector('[aria-checked="true"]')?.focus({ preventScroll: true });
    }, [open]);

    useEffect(() => {
        if (disabled) setOpen(false);
        if (!open) return;
        const outside = event => {
            if (!host.current?.contains(event.target)) setOpen(false);
        };
        const close = () => setOpen(false);
        window.addEventListener('pointerdown', outside, true);
        window.addEventListener('focusin', outside);
        window.addEventListener('blur', close);
        return () => {
            window.removeEventListener('pointerdown', outside, true);
            window.removeEventListener('focusin', outside);
            window.removeEventListener('blur', close);
        };
    }, [open, disabled]);

    const handleKey = event => {
        if (!open || event.nativeEvent.isComposing || event.keyCode === 229) return;
        event.stopPropagation();
        if (event.key === 'Escape') {
            event.preventDefault();
            setOpen(false);
            anchor.current?.focus();
            return;
        }
        const next = nextAccent(accent, event.key);
        if (!next || event.ctrlKey || event.metaKey || event.altKey) return;
        event.preventDefault();
        change({ app_accent: next });
        host.current.querySelector('[data-swatch="' + next + '"]')?.focus();
    };

    return (
        <>
            <div className="ui-palette" ref={host} onKeyDown={handleKey}>
                <button type="button" ref={anchor} className="ui-icon-button" disabled={disabled}
                    aria-label={label} data-tooltip={open ? undefined : label} aria-expanded={open}
                    aria-controls={open ? id : undefined} onClick={() => setOpen(value => !value)}>
                    <UiIcon name="Palette" />
                </button>
                {open && !disabled && (
                    <div className="ui-palette-menu" id={id} role="radiogroup" aria-label={label}>
                        <div className="ui-palette-label">
                            <strong>{label}</strong>
                            <span>{t('workspace.' + mode)}</span>
                        </div>
                        <div className="ui-swatches">
                            {Object.entries(APP_ACCENTS).map(([name, colors]) => (
                                <button key={name} type="button" role="radio" aria-checked={name === accent}
                                    tabIndex={name === accent ? 0 : -1} data-swatch={name}
                                    style={{ '--swatch': colors[mode][0] }}
                                    onClick={() => change({ app_accent: name })}>
                                    <span>{name === accent && <UiIcon name="Check" />}</span>
                                    {t('workspace.' + name)}
                                </button>
                            ))}
                        </div>
                    </div>
                )}
            </div>
            <button type="button" className="ui-icon-button" disabled={disabled} aria-label={toggle}
                data-tooltip={toggle} onClick={() => change({ app_color_mode: mode === 'dark' ? 'light' : 'dark' })}>
                <UiIcon name={mode === 'dark' ? 'Sun' : 'Moon'} />
            </button>
        </>
    );
}
