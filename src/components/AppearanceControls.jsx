import React, { useEffect, useId, useLayoutEffect, useRef, useState } from 'react';
import {
    ACCENT_SWATCHES, APP_BACKGROUNDS, APP_MODES, APP_RADII, APP_SLIDERS, APP_STYLES,
    nextChoice, swatchInk, workspaceAppearance,
} from '../appAppearance';
import { UiIcon } from './UiIcon';

const modeIcons = { light: 'Sun', dark: 'Moon', system: 'Monitor' };
const swatchStyles = Object.fromEntries(Object.entries(ACCENT_SWATCHES)
    .map(([key, color]) => [key, { backgroundColor: color, color: swatchInk(color) }]));
const groups = [
    { key: 'app_color_mode', label: 'theme', options: APP_MODES },
    { key: 'app_accent', label: 'accent', options: Object.keys(ACCENT_SWATCHES), columns: 16 },
    { key: 'app_style', label: 'style', options: APP_STYLES },
    { key: 'app_background', label: 'background', options: APP_BACKGROUNDS, columns: 5 },
    { key: 'app_radius', label: 'radius', options: APP_RADII },
];

const ChoiceGroup = React.memo(function ChoiceGroup({ group, value, change, t }) {
    const { key, label, options, columns } = group;
    const [hovered, setHovered] = useState(null);
    const caption = t('workspace.' + label);
    const iconOnly = columns || label === 'radius';
    const select = option => {
        if (option !== value) change({ [key]: option });
    };
    const navigate = event => {
        if (event.ctrlKey || event.metaKey || event.altKey || event.nativeEvent.isComposing) return;
        const next = nextChoice(options, value, event.key, columns);
        if (!next) return;
        event.preventDefault();
        setHovered(null);
        select(next);
        event.currentTarget.querySelector('[data-choice="' + next + '"]')?.focus();
    };

    return (
        <div className="ui-appearance-group">
            <div className="ui-palette-label">
                {caption}
                {iconOnly && <span>{t('workspace.' + (hovered || value))}</span>}
            </div>
            <div className={'ui-choice-row ui-choices-' + label} role="radiogroup" aria-label={caption}
                onKeyDown={navigate} onPointerLeave={() => setHovered(null)}>
                {options.map(option => {
                    const selected = option === value;
                    const name = t('workspace.' + option);
                    const swatch = label === 'accent' ? swatchStyles[option] : null;
                    return (
                        <button key={option} type="button" role="radio" aria-checked={selected} aria-label={name}
                            tabIndex={selected ? 0 : -1} data-choice={option} data-swatch={swatch ? option : undefined}
                            onPointerEnter={iconOnly ? () => setHovered(option) : undefined}
                            onClick={event => {
                                event.currentTarget.focus({ preventScroll: true });
                                select(option);
                            }}>
                            {label === 'theme' && <UiIcon name={modeIcons[option]} size={15} />}
                            {!iconOnly && name}
                            {swatch && (
                                <span style={swatch}>
                                    {selected && <UiIcon name="Check" size={13} />}
                                </span>
                            )}
                            {label === 'background' && <span data-app-background={option}>
                                {selected && <UiIcon name="Check" size={14} />}
                            </span>}
                            {label === 'radius' && <span />}
                        </button>
                    );
                })}
            </div>
        </div>
    );
});

function AppearanceMenu({ id, appearance, t, close }) {
    const { settings, change, flush } = appearance;
    const menu = useRef(null);

    useLayoutEffect(() => {
        const panel = menu.current;
        const fit = () => {
            const bounds = panel.parentElement.getBoundingClientRect();
            panel.style.setProperty('--palette-shift', Math.max(0, panel.offsetWidth - bounds.right) + 'px');
            panel.style.setProperty('--palette-room', (window.innerHeight - bounds.bottom - 24) + 'px');
        };
        fit();
        window.addEventListener('resize', fit);
        panel.querySelector('[data-swatch][aria-checked="true"]')?.focus({ preventScroll: true });
        return () => {
            window.removeEventListener('resize', fit);
            flush();
        };
    }, [flush]);

    return (
        <div className="ui-palette-menu" ref={menu} id={id} role="dialog" aria-label={t('workspace.appearance')}>
            <div className="ui-palette-header">
                <strong>{t('workspace.appearance')}</strong>
                <button type="button" data-tooltip={t('workspace.resetHint')} onClick={() => change(workspaceAppearance())}>
                    <UiIcon name="RotateCcw" size={14} />
                    {t('workspace.resetAppearance')}
                </button>
                <button type="button" aria-label={t('workspace.close')} onClick={close}>
                    <UiIcon name="X" />
                </button>
            </div>
            <div className="ui-palette-scroll">
                {groups.map(group => <ChoiceGroup key={group.key} group={group}
                    value={settings[group.key]} change={change} t={t} />)}
                <div className="ui-appearance-sliders">
                    {Object.entries(APP_SLIDERS).map(([key, { label, min, max, step }]) => (
                        <label key={key}>
                            <span>{t('workspace.' + label)}</span>
                            <input type="range" name={key} min={min} max={max} step={step} value={settings[key]}
                                aria-label={t('workspace.' + label)} aria-valuetext={settings[key] + '%'}
                                style={{ '--fill': (settings[key] - min) * 100 / (max - min) + '%' }}
                                onChange={event => change({ [key]: event.target.valueAsNumber }, true)}
                                onPointerUp={flush} onKeyUp={flush} onBlur={flush} />
                            <span aria-hidden="true">{settings[key]}%</span>
                        </label>
                    ))}
                </div>
            </div>
        </div>
    );
}

export function AppearanceControls({ appearance, disabled, t }) {
    const { mode, change } = appearance;
    const [open, setOpen] = useState(false);
    const id = useId();
    const anchor = useRef(null);
    const host = useRef(null);
    const label = t('workspace.palette');
    const toggle = t(mode === 'dark' ? 'workspace.toLight' : 'workspace.toDark');

    const closeMenu = () => {
        setOpen(false);
        anchor.current?.focus();
    };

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
            closeMenu();
        }
    };

    return (
        <>
            <div className="ui-palette" ref={host} onKeyDown={handleKey}>
                <button type="button" ref={anchor} className="ui-icon-button" disabled={disabled}
                    aria-label={label} aria-haspopup="dialog" data-tooltip={open ? undefined : t('workspace.appearance')} aria-expanded={open}
                    aria-controls={open ? id : undefined} onClick={() => setOpen(value => !value)}>
                    <UiIcon name="Palette" />
                </button>
                {open && !disabled && (
                    <AppearanceMenu id={id} appearance={appearance} t={t} close={closeMenu} />
                )}
            </div>
            <button type="button" className="ui-icon-button" disabled={disabled} aria-label={toggle}
                data-tooltip={toggle} onClick={() => change({ app_color_mode: mode === 'dark' ? 'light' : 'dark' })}>
                <UiIcon name={mode === 'dark' ? 'Sun' : 'Moon'} />
            </button>
        </>
    );
}
