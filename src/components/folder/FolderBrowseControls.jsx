import React, { useState } from 'react';
import { UiIcon } from '../UiIcon.jsx';
import { pathAtPosition } from '../../folderBrowseState.js';

export function FolderQuickFilters({ choices, selection, onChange, t }) {
    const { formats, initials } = choices;
    const selected = selection.formats || [];
    const toggleFormat = key => onChange({
        ...selection,
        formats: selected.includes(key) ? selected.filter(ext => ext !== key) : [...selected, key],
    });
    if (initials.length < 2 && formats.length < 2 && !selection.initial && !selected.length) return null;

    return (
        <div className="browse-filter-strip">
            {(initials.length > 1 || selection.initial) && (
                <div className="browse-initials" role="group" aria-label={t('workspace.initials')}>
                    <span>{t('workspace.initials')}</span>
                    <button type="button" aria-pressed={!selection.initial}
                        onClick={() => onChange({ ...selection, initial: '' })}>{t('workspace.allInitials')}</button>
                    {initials.map(({ label, count }) => (
                        <button type="button" key={label} aria-pressed={selection.initial === label}
                            title={label + ' · ' + count.toLocaleString()}
                            onClick={() => onChange({ ...selection, initial: selection.initial === label ? '' : label })}>
                            {label}
                        </button>
                    ))}
                </div>
            )}
            {(formats.length > 1 || selected.length > 0) && (
                <div className="browse-formats" role="group" aria-label={t('workspace.typeFilter')}>
                    {formats.map(([key, count]) => (
                        <button type="button" key={key} aria-pressed={selected.includes(key)}
                            title={key + ' · ' + count.toLocaleString()} onClick={() => toggleFormat(key)}>{key}</button>
                    ))}
                    {!!selected.length && <button type="button" aria-label={t('workspace.clearChoices')}
                        onClick={() => onChange({ ...selection, formats: [] })}><UiIcon name="X" size={13} /></button>}
                </div>
            )}
        </div>
    );
}

export function FileGroupToggle({ group, t, onToggle }) {
    const count = group.count ?? group.files.length;
    return (
        <button type="button" className="browse-group-toggle" aria-expanded={!group.collapsed}
            onClick={() => onToggle?.(group.name)}>
            <UiIcon name={group.collapsed ? 'ChevronRight' : 'ChevronDown'} size={14} />
            <UiIcon name="Layers" size={15} />
            <span>{t('group_header', [group.name, count.toLocaleString()])}</span>
        </button>
    );
}

export function ItemJump({ files, onNavigate, t }) {
    const [value, setValue] = useState('');
    if (files.length < 2) return null;
    const label = t('workspace.itemJump');
    const move = position => {
        const path = pathAtPosition(files, position);
        if (path) {
            setValue(String(position));
            onNavigate({ path });
        }
    };
    return (
        <form className="browse-jump" onSubmit={event => { event.preventDefault(); move(value); }}>
            <button type="button" aria-label={label + ' 1'} title={label + ' 1'} onClick={() => move(1)}>
                <UiIcon name="ChevronUp" size={15} />
            </button>
            <label>
                <span>{label}</span>
                <input type="number" inputMode="numeric" min={1} max={files.length}
                    value={value} placeholder="1" aria-label={label} onFocus={event => event.target.select()}
                    onChange={event => setValue(event.target.value)} />
            </label>
            <button type="button" aria-label={label + ' ' + files.length} title={label + ' ' + files.length.toLocaleString()}
                onClick={() => move(files.length)}>
                <UiIcon name="ChevronDown" size={15} />
            </button>
        </form>
    );
}
