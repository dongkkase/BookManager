import React, { useEffect, useMemo, useRef, useState } from 'react';
import { FaIcon } from '../../../components/FaIcon';
import { groupRows } from './state';

const pageSize = 150;

function Highlight({ row }) {
    const { name, newName } = row;
    let start = 0;
    let end = 0;
    while (start < name.length && name[start] === newName[start]) start++;
    while (end < Math.min(name.length, newName.length) - start && name.at(-end - 1) === newName.at(-end - 1)) end++;
    return <>{newName.slice(0, start)}<mark>{newName.slice(start, newName.length - end)}</mark>{newName.slice(newName.length - end)}</>;
}

function NameEditor({ row, text, onEdit, disabled }) {
    const [editing, setEditing] = useState(false);
    const label = text('edit', { name: row.name });
    const active = useRef(false);
    const commit = value => {
        if (!active.current) return;
        active.current = false;
        setEditing(false);
        if (value !== row.newName) onEdit(row, value);
    };
    if (!editing) return <button type="button" className="filename-edit" disabled={disabled} title={row.newName} aria-label={label}
        onClick={() => { active.current = true; setEditing(true); }}>
        <span><Highlight row={row} /></span><FaIcon name="pen" size={10} aria-hidden="true" />
    </button>;
    return <input autoFocus type="text" className="renamer-input-custom" defaultValue={row.newName} aria-label={label}
        disabled={disabled} onKeyDown={event => {
            if (event.nativeEvent.isComposing) return;
            if (event.key === 'Escape' || event.key === 'Enter') {
                event.preventDefault();
                commit(event.key === 'Escape' ? row.newName : event.currentTarget.value);
            }
        }} onBlur={event => commit(event.target.value)} />;
}

function FilenameRow({ row, t, text, onEdit, updateRows, disabled }) {
    const status = row.conflict ? t('tf_status_conflict') : row.code === 'checking' || row.code === 'UNCHANGED'
        ? text(row.code) : row.code ? t('tf_status_invalid') : row.review ? text('review') : t('tf_status_ok');
    const reason = row.originalSuggestion === row.newName ? 'reason_' + row.reason : 'edited';
    return <tr data-file-path={row.path}>
        <td><label className="renamer-file-cell">
            <input type="checkbox" checked={row.checked} disabled={disabled || Boolean(row.code) || row.conflict}
                onChange={() => updateRows(rows => rows.map(entry => entry === row ? { ...row, checked: !row.checked } : entry))} />
            <span className="renamer-file-name" title={row.path}>{row.name}</span>
        </label></td>
        <td><NameEditor row={row} text={text} onEdit={onEdit} disabled={disabled} /></td>
        <td className="renamer-cell-center" title={text(reason)}>{text(reason)}</td>
        <td className="renamer-cell-center" title={text(row.code) || status}>
            <span className={row.code === 'checking' || row.code === 'UNCHANGED' ? 'filename-pending'
                : row.conflict || row.code ? 'renamer-error-text' : row.review ? 'renamer-keep-name' : 'filename-ready'}>{status}</span>
        </td>
        <td className="renamer-cell-center"><button type="button" className="renamer-archive-delete-btn"
            disabled={disabled} title={t('cover_editor_tool_remove_hint')} aria-label={t('cover_editor_tool_remove_file', [row.name])}
            onClick={() => updateRows(rows => rows.filter(entry => entry !== row))}>
            <FaIcon name="trash" size={11} aria-hidden="true" />
        </button></td>
    </tr>;
}

export default function FilenameTable({ rows, t, text, onEdit, updateRows, disabled }) {
    const [page, setPage] = useState(0);
    const [collapsed, setCollapsed] = useState({});
    const table = useRef(null);
    const groups = useMemo(() => groupRows(rows), [rows]);
    const visible = useMemo(() => groups.flatMap(([folder, list]) => collapsed[folder] ? list.slice(0, 1) : list), [groups, collapsed]);
    const pages = Math.ceil(visible.length / pageSize);
    const current = Math.min(page, pages - 1);
    const pageGroups = groupRows(visible.slice(current * pageSize, (current + 1) * pageSize));
    const totals = new Map(groups);
    useEffect(() => { table.current.scrollTop = 0; }, [current]);

    return <>
        <div ref={table} className="renamer-table-wrapper cover-editor-file-table" tabIndex={0} aria-label={text('files')}>
            <table className="renamer-table">
                <thead><tr>
                    <th scope="col">{t('tf_col_old_name')}</th><th scope="col">{t('tf_col_new_name')}</th>
                    <th scope="col" className="filename-reason">{text('reason')}</th>
                    <th scope="col" className="filename-status">{t('tf_col_status')}</th>
                    <th scope="col" className="filename-remove">{t('cover_editor_tool_remove')}</th>
                </tr></thead>
                {pageGroups.map(([directory, entries]) => <tbody key={directory}>
                    <tr className="cover-editor-group-row"><td colSpan={5}>
                        <div className="cover-editor-group-heading">
                            <button type="button" className="cover-editor-group-select" disabled={disabled} title={directory}
                                aria-label={t(collapsed[directory] ? 'cover_editor_group_expand' : 'cover_editor_group_collapse', [directory])}
                                aria-expanded={!collapsed[directory]} onClick={() => setCollapsed(prev => ({ ...prev, [directory]: !prev[directory] }))}>
                                <FaIcon name={collapsed[directory] ? 'angleRight' : 'angleDown'} aria-hidden="true" />
                                <FaIcon name="folderOpen" aria-hidden="true" />
                                <span className="cover-editor-group-name">{directory.split(/[\\/]/).filter(Boolean).at(-1) || directory}</span>
                                <span className="cover-editor-group-path">{directory}</span>
                            </button>
                            <span className="cover-editor-group-count">{t('cover_editor_group_count', [
                                totals.get(directory).filter(row => row.checked).length, totals.get(directory).length,
                            ])}</span>
                            <button type="button" className="cover-editor-group-remove" disabled={disabled}
                                title={t('cover_editor_group_remove', [directory])} aria-label={t('cover_editor_group_remove', [directory])}
                                onClick={() => updateRows(list => list.filter(row => row.directory !== directory))}>
                                <FaIcon name="trash" size={11} aria-hidden="true" />
                            </button>
                        </div>
                    </td></tr>
                    {!collapsed[directory] && entries.map(row => <FilenameRow key={row.path} row={row} t={t} text={text}
                        onEdit={onEdit} updateRows={updateRows} disabled={disabled} />)}
                </tbody>)}
            </table>
        </div>
        {pages > 1 && <div className="renamer-table-count filename-pages">
            <button type="button" disabled={disabled || !current} onClick={() => setPage(current - 1)}>{text('previous')}</button>
            {current + 1} / {pages}
            <button type="button" disabled={disabled || current >= pages - 1} onClick={() => setPage(current + 1)}>{text('next')}</button>
        </div>}
    </>;
}
