import React, { useEffect, useId, useLayoutEffect, useRef, useState } from 'react';
import {
    ACCENT_SWATCHES, APP_MODES, APP_RADII, APP_SLIDERS, APP_STYLES, BASIC_BACKGROUNDS,
    BASIC_PATTERNS, PATTERN_SLIDERS, WORLD_PATTERNS, nextChoice, patternDensity, patternImage,
    patternSize, swatchInk, workspaceAppearance,
} from '../appAppearance';
import { UiIcon } from './UiIcon';

const modeIcons = { light: 'Sun', dark: 'Moon', system: 'Monitor' };
const swatchStyles = Object.fromEntries(Object.entries(ACCENT_SWATCHES)
    .map(([key, color]) => [key, { backgroundColor: color, color: swatchInk(color) }]));
const groups = [
    { key: 'app_color_mode', label: 'theme', options: APP_MODES },
    { key: 'app_accent', label: 'accent', options: Object.keys(ACCENT_SWATCHES), columns: 16 },
    { key: 'app_style', label: 'style', options: APP_STYLES },
];
const radiusGroup = { key: 'app_radius', label: 'radius', options: APP_RADII };
const backgroundGroups = {
    basic: { key: 'app_background', label: 'background', title: 'basicBackgrounds', options: BASIC_BACKGROUNDS, columns: 5 },
    world: { key: 'app_background', label: 'background', title: 'worldPatterns', options: WORLD_PATTERNS, columns: 3 },
};
const densityOnly = { app_pattern_density: PATTERN_SLIDERS.app_pattern_density };

const PatternSwatch = React.memo(function PatternSwatch({ id, mode, selected }) {
    const style = mode ? {
        '--app-pattern': patternImage(id, mode),
        '--app-pattern-size': patternSize(id, 30),
    } : undefined;
    return (
        <span data-app-background={id} style={style}>
            {selected && <UiIcon name="Check" size={14} />}
        </span>
    );
});

const ChoiceGroup = React.memo(function ChoiceGroup({ group, value, change, t, mode, browse }) {
    const { key, label, options, columns } = group;
    const [preview, setPreview] = useState(null);
    const caption = t('workspace.' + label);
    const iconOnly = columns || label === 'radius';
    const world = group === backgroundGroups.world;
    const tabStop = options.includes(value) ? value : options[0];
    const select = option => {
        if (option !== value) change({ [key]: option });
    };
    const navigate = event => {
        if (event.ctrlKey || event.metaKey || event.altKey || event.nativeEvent.isComposing) return;
        const next = nextChoice(options, tabStop, event.key, columns);
        if (!next) return;
        event.preventDefault();
        setPreview(null);
        select(next);
        event.currentTarget.querySelector('[data-choice="' + next + '"]')?.focus();
    };

    return (
        <div className="ui-appearance-group">
            <div className="ui-palette-label">
                {browse ? (
                    <div className="ui-background-groups" role="group" aria-label={caption}>
                        {Object.entries(backgroundGroups).map(([id, section]) => (
                            <button key={id} type="button" data-background-group={id}
                                aria-pressed={section === group} onClick={() => browse(id)}>
                                {t('workspace.' + section.title)}
                            </button>
                        ))}
                    </div>
                ) : caption}
                {iconOnly && <span>{t('workspace.' + (preview || value))}</span>}
            </div>
            <div className={'ui-choice-row ui-choices-' + label + (world ? ' ui-world-patterns' : '')}
                role="radiogroup" aria-label={group.title ? t('workspace.' + group.title) : caption}
                onKeyDown={navigate} onPointerLeave={() => setPreview(null)} onBlur={() => setPreview(null)}>
                {options.map((option, index) => {
                    const selected = option === value;
                    const name = t('workspace.' + option);
                    const swatch = label === 'accent' ? swatchStyles[option] : null;
                    const country = world && t('workspace.' + option.slice(0, 2));
                    const button = (
                        <button key={option} type="button" role="radio" aria-checked={selected}
                            aria-label={country ? country + ' · ' + name : name}
                            tabIndex={tabStop === option ? 0 : -1} data-choice={option} data-swatch={swatch ? option : undefined}
                            onPointerEnter={iconOnly ? () => setPreview(option) : undefined}
                            onFocus={iconOnly ? () => setPreview(option) : undefined}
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
                            {label === 'background' && <PatternSwatch id={option} selected={selected} mode={world ? mode : null} />}
                            {label === 'radius' && <span />}
                        </button>
                    );
                    if (!world || index % columns) return button;
                    return <React.Fragment key={option}>
                        <small aria-hidden="true">{country}</small>
                        {button}
                    </React.Fragment>;
                })}
            </div>
        </div>
    );
});

function AppearanceSliders({ appearance, controls, t }) {
    const { settings, change, flush, mode } = appearance;
    return (
        <div className="ui-appearance-sliders">
            {Object.entries(controls).map(([key, { label, min, max, step }]) => {
                const value = key === 'app_pattern_density' ? settings[key] ?? patternDensity(mode) : settings[key];
                const name = t('workspace.' + label);
                return (
                    <label key={key}>
                        <span>{name}</span>
                        <input type="range" name={key} min={min} max={max} step={step} value={value}
                            aria-label={name} aria-valuetext={value + '%'}
                            style={{ '--fill': (value - min) * 100 / (max - min) + '%' }}
                            onChange={event => change({ [key]: event.target.valueAsNumber }, true)}
                            onPointerUp={flush} onKeyUp={flush} onBlur={flush} />
                        <span aria-hidden="true">{value}%</span>
                    </label>
                );
            })}
        </div>
    );
}

function AppearanceMenu({ id, appearance, t, close }) {
    const { settings, change, flush, mode } = appearance;
    const [browsing, browse] = useState(null);
    const background = settings.app_background;
    const active = WORLD_PATTERNS.includes(background) ? 'world' : 'basic';
    const section = browsing ?? active;
    const controls = active === 'world' || BASIC_PATTERNS.includes(background) ? PATTERN_SLIDERS : densityOnly;
    const resetPattern = () => change(Object.fromEntries(
        Object.entries(controls).map(([key, { initial }]) => [key, initial]),
    ));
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
                <button type="button" data-tooltip={t('workspace.resetHint')} onClick={() => {
                    browse(null);
                    change(workspaceAppearance());
                }}>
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
                <div className="ui-appearance-group">
                    <ChoiceGroup group={backgroundGroups[section]} value={background}
                        change={change} t={t} mode={mode} browse={browse} />
                    {section === active && background !== 'plain' && (
                        <div className="ui-pattern-options">
                            <AppearanceSliders appearance={appearance} t={t} controls={controls} />
                            <button type="button" aria-label={t('workspace.resetPattern')} data-tooltip={t('workspace.resetPattern')}
                                onClick={resetPattern}>
                                <UiIcon name="RotateCcw" size={14} />
                            </button>
                        </div>
                    )}
                </div>
                <ChoiceGroup group={radiusGroup} value={settings.app_radius} change={change} t={t} />
                <AppearanceSliders appearance={appearance} t={t} controls={APP_SLIDERS} />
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
