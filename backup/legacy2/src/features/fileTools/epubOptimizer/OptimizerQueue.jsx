import React, { useId, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { ToolArtwork, useToolArtwork } from '../../../components/ToolArtwork';
import { UiIcon } from '../../../components/UiIcon';
import { TaskTableRows } from '../../../components/TaskTableRows';
import { useTaskViewport } from '../../../hooks/useTaskViewport';
import { splitMetadataFileDisplayName } from '../../../metadataFilename';
import { formatBytes, isCancelled } from './state';
import './optimizerQueue.css';

export const cardLimit = 4;
const fileOrder = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });
const searchKey = value => value.normalize('NFC').toLocaleLowerCase();

function fileStatus(file) {
    if (file.error) return 'failed';
    if (file.settingsChanged) return 'changedSettings';
    if (isCancelled(file.outcome)) return 'cancelled';
    if (file.outcome?.error) return 'failed';
    return file.outcome?.status || (file.analysis ? 'ready' : 'pending');
}

function savingRate(estimate) {
    return estimate?.originalSize > 0 ? estimate.savedBytes / estimate.originalSize : 0;
}

function matchingFiles(files, estimates, query, filter, order) {
    const needle = searchKey(query.trim());
    const matches = files.filter(file => {
        if (needle && !searchKey(file.path).includes(needle)) return false;
        if (filter === 'queueChecked') return file.checked;
        if (filter === 'queueUnchecked') return !file.checked;
        if (filter === 'queueIssues') return ['failed', 'cancelled'].includes(fileStatus(file));
        return true;
    });
    if (order === 'queueName') matches.sort((a, b) => fileOrder.compare(a.name, b.name));
    if (['queueSavings', 'sortSize', 'queueRatio'].includes(order)) {
        const value = file => {
            const estimate = estimates.get(file.path);
            if (!estimate) return -1;
            if (order === 'queueRatio') return savingRate(estimate);
            return order === 'queueSavings' ? estimate.savedBytes : estimate.originalSize;
        };
        matches.sort((a, b) => value(b) - value(a));
    }
    return matches;
}

function BookTitle({ file }) {
    const { head, tail } = splitMetadataFileDisplayName(file.name);
    return <span className="renamer-file-name" title={file.path}>
        <span>{head}</span><span>{tail}</span>
    </span>;
}

export const OptimizerQueue = React.memo(function OptimizerQueue({ files, estimates, selectedFile, select, checkedCount, changeList, toggleAll,
    backup, setBackup, locked, text, t, errorText }) {
    const id = useId();
    const tableRef = useRef(null);
    const anchor = useRef(null);
    const [compare, setCompare] = useState(false);
    const [query, setQuery] = useState('');
    const [filter, setFilter] = useState('queueAll');
    const [order, setOrder] = useState('queueAdded');
    const cards = files.length <= cardLimit;
    const filtered = Boolean(query.trim()) || filter !== 'queueAll';
    const sidebar = !cards && !compare;
    const list = useMemo(() => !filtered && order === 'queueAdded' ? files : matchingFiles(files, estimates, query, filter, order),
        [files, estimates, query, filter, order, filtered]);
    const selectedIndex = list.indexOf(selectedFile);
    const checked = filtered ? list.filter(file => file.checked).length : checkedCount;
    const allChecked = checked > 0 && checked === list.length;
    const rows = useTaskViewport(tableRef, list.length, '[data-optimizer-path]', { estimate: 52, revision: compare });
    // 표지 조회는 한 번에 50개까지다. 100행 이하의 비가상 목록도 현재 위치를 따라간다.
    const first = Math.min(Math.max(0, list.length - 50), Math.max(0, Math.floor(rows.view.top / rows.view.unit / 10) * 10 - 8));
    const paths = useMemo(() => list.slice(first, first + 50).map(file => file.path), [list, first]);
    const artwork = useToolArtwork(paths);
    const { unit } = rows.view;
    const previous = useRef({ compare, filter, query, order, unit });
    useLayoutEffect(() => {
        const before = previous.current;
        previous.current = { compare, filter, query, order, unit };
        if (cards) return;
        if (before.filter !== filter || before.query !== query || before.order !== order) {
            anchor.current = null;
            tableRef.current.scrollTop = 0;
        }
        // 행 높이가 달라지면 가상 목록의 위아래 공백도 새 높이로 갱신된 뒤에 맞춘다.
        const resized = before.compare !== compare || before.unit !== unit;
        const restored = !filtered && (before.filter !== filter || before.query !== query);
        if (selectedIndex >= 0 && (resized || restored)) {
            rows.revealIndex(selectedIndex);
        }
    }, [compare, cards, filter, query, order, filtered, selectedIndex, rows.revealIndex, unit]);

    const clearFilters = () => {
        setQuery('');
        setFilter('queueAll');
    };
    const checkMatches = only => {
        anchor.current = null;
        if (only && filter === 'queueUnchecked') setFilter('queueChecked');
        const matches = new Set(list.map(file => file.path));
        changeList(current => current.map(file => {
            const next = matches.has(file.path) ? only || !allChecked : !only && file.checked;
            return file.checked === next ? file : { ...file, checked: next };
        }));
    };
    const checkFile = (index, range) => {
        const target = list[index];
        const start = range ? list.findIndex(file => file.path === anchor.current) : -1;
        const rangePaths = new Set(start < 0 ? [target.path] : list.slice(Math.min(start, index), Math.max(start, index) + 1).map(file => file.path));
        anchor.current = target.path;
        changeList(current => current.map(file => rangePaths.has(file.path) ? { ...file, checked: !target.checked } : file));
    };
    const focusBook = index => {
        select(list[index].path);
        tableRef.current.focus({ preventScroll: true });
        if (cards) tableRef.current.querySelectorAll('[data-optimizer-path]')[index]?.scrollIntoView({ block: 'nearest' });
        else rows.revealIndex(index);
    };
    const handleTableKey = event => {
        if (locked || event.target !== tableRef.current || !list.length) return;
        const jump = Math.max(1, Math.floor((rows.view.height - rows.view.header) / rows.view.unit));
        let next;
        if (event.key === 'ArrowDown' || (cards && event.key === 'ArrowRight')) next = selectedIndex + 1;
        else if (event.key === 'ArrowUp' || (cards && event.key === 'ArrowLeft')) next = selectedIndex - 1;
        else if (event.key === 'PageDown') next = selectedIndex + jump;
        else if (event.key === 'PageUp') next = selectedIndex - jump;
        else if (event.key === 'Home') next = 0;
        else if (event.key === 'End') next = list.length - 1;
        else if (event.key === ' ' && selectedIndex >= 0) checkFile(selectedIndex, event.shiftKey);
        else if (compare && (event.key === 'Enter' || event.key === 'Escape')) setCompare(false);
        else return;
        event.preventDefault();
        if (next !== undefined) focusBook(Math.max(0, Math.min(list.length - 1, next)));
    };
    const checkLabel = filtered ? text(allChecked ? 'uncheckMatches' : 'checkMatches', { count: list.length })
        : t(allChecked ? 'workspace.uncheckAll' : 'workspace.checkAll');
    const checkControl = <label data-tooltip={checkLabel}>
        <input type="checkbox" checked={allChecked} disabled={locked || !list.length}
            ref={input => { if (input) input.indeterminate = checked > 0 && !allChecked; }}
            aria-label={checkLabel} onChange={() => {
                anchor.current = null;
                if (filtered) checkMatches(false);
                else toggleAll();
            }} />
        {cards ? text('checked', { count: checkedCount }) : null}
    </label>;
    const backupControl = <label className="epub-optimizer-backup" data-tooltip={text('backupHint')}>
        <input type="checkbox" checked={backup} disabled={locked} onChange={event => setBackup(event.target.checked)} />
        {text('backup')}
    </label>;

    return <section className={'cover-editor-tool-files epub-optimizer-files ' + (cards ? 'is-cards' : compare ? 'is-comparing' : 'is-sidebar')} aria-label={text('files')}>
        <div className="epub-optimizer-queue-header">
            <h3><UiIcon name="ListTree" />{text('files')}<span className="epub-optimizer-count">{files.length}</span></h3>
            {cards ? <>
                <span className="epub-optimizer-queue-hint">{text('queueHint')}</span>
                <div className="epub-optimizer-checks">{backupControl}{checkControl}</div>
            </> : <>
                <span className="epub-queue-help" tabIndex={0} role="img" aria-label={text('queueRangeHint')} data-tooltip={text('queueRangeHint')}><UiIcon name="CircleHelp" size={14} /></span>
                <button className="ui-button epub-optimizer-action" type="button" aria-pressed={compare} aria-controls={id}
                    aria-label={text(compare ? 'editQueue' : 'compareQueue')} data-tooltip={text(compare ? 'compareHint' : 'compareQueue')}
                    disabled={locked} onClick={() => setCompare(value => !value)}>
                    <UiIcon name={compare ? 'PanelRight' : 'Columns3'} size={14} /><span>{text(compare ? 'editQueue' : 'compareQueue')}</span>
                </button>
            </>}
        </div>
        {!cards && <div className="epub-queue-tools">
            <label className="epub-optimizer-search">
                <UiIcon name="Search" size={15} />
                <input type="search" value={query} aria-label={text('queueSearch')} placeholder={text('queueSearch')} disabled={locked}
                    onChange={event => setQuery(event.target.value)}
                    onKeyDown={event => {
                        if (event.nativeEvent.isComposing) return;
                        if (event.key === 'Escape') { event.preventDefault(); clearFilters(); }
                        if ((event.key === 'Enter' || event.key === 'ArrowDown') && list.length) { event.preventDefault(); focusBook(0); }
                    }} />
            </label>
            <div className="epub-optimizer-checks">
                {checkControl}
                <select value={filter} aria-label={text('queueFilter')} disabled={locked} onChange={event => setFilter(event.target.value)}>
                    {['queueAll', 'queueChecked', 'queueUnchecked', 'queueIssues'].map(key => <option key={key} value={key}>{text(key)}</option>)}
                </select>
                <select value={order} aria-label={text('queueOrder')} disabled={locked} onChange={event => setOrder(event.target.value)}>
                    {['queueAdded', 'queueName', 'sortSize', 'queueSavings', 'queueRatio'].map(key => <option key={key} value={key}>{text(key)}</option>)}
                </select>
            </div>
            {filtered && <div className="epub-queue-matches">
                <span role="status">{text('queueShown', { count: list.length })}</span>
                <button type="button" className="ui-button" data-tooltip={text('onlyMatchesHint')} disabled={locked || !list.length}
                    onClick={() => checkMatches(true)}>{text('onlyMatches')}</button>
                <button type="button" className="ui-icon-button" disabled={locked} onClick={clearFilters} aria-label={text('resetResourceFilters')}
                    data-tooltip={text('resetResourceFilters')}><UiIcon name="RotateCcw" size={14} /></button>
            </div>}
        </div>}
        <div ref={tableRef} id={id} className="renamer-table-wrapper cover-editor-file-table" tabIndex={0} aria-label={text('files')} onKeyDown={handleTableKey}>
            <table className="renamer-table">
                {sidebar && <colgroup><col /><col style={{ width: '32px' }} /></colgroup>}
                <thead className={!compare ? 'epub-optimizer-sr-only' : undefined}><tr>
                    <th scope="col">{t('col_name')}</th>
                    {!sidebar && <>
                        <th scope="col" style={{ width: '12%' }}>{text('originalSize')}</th>
                        <th scope="col" style={{ width: '13%' }}>{text('estimatedSize')}</th>
                        <th scope="col" style={{ width: '12%' }}>{text('estimatedSaving')}</th>
                        {compare && <th scope="col" style={{ width: '15%' }}>{text('estimatedRatio')}</th>}
                        <th scope="col" style={{ width: '13%' }}>{t('tf_col_status')}</th>
                    </>}
                    <th scope="col" style={{ width: '5em' }}>{t('cover_editor_tool_remove')}</th>
                </tr></thead><tbody>
                <TaskTableRows columns={sidebar ? 2 : compare ? 7 : 6} items={list} rows={rows}>{(file, index) => {
                    const estimate = estimates.get(file.path);
                    const status = fileStatus(file);
                    const percent = Math.round(savingRate(estimate) * 1000) / 10;
                    const hint = file.error || (file.outcome?.error ? errorText(file.outcome) : file.outcome?.outputPath) || text(status);
                    return <tr data-optimizer-path={file.path} key={file.path} className={selectedFile === file ? 'selected' : ''} aria-selected={selectedFile === file}
                        onClick={event => {
                            if (locked || event.target.closest('input, button')) return;
                            focusBook(index);
                            if (compare && event.detail === 2) setCompare(false);
                        }}>
                        <td><div className="renamer-file-cell">
                            <input type="checkbox" className="cover-editor-file-check" checked={file.checked} disabled={locked} aria-label={file.name}
                                onChange={event => checkFile(index, event.nativeEvent.shiftKey)} />
                            <ToolArtwork src={artwork.get(file.path)?.cover} icon="BookOpen" />
                            {sidebar ? <div className="epub-queue-book">
                                <BookTitle file={file} />
                                <div className="epub-queue-sizes" title={hint}>
                                    {estimate && <span>{formatBytes(estimate.originalSize)} <UiIcon name="ArrowRight" size={12} /> {formatBytes(estimate.estimatedSize)}</span>}
                                    {status !== 'ready' ? <b data-file-status={status}>{text(status)}</b> :
                                        estimate?.savedBytes > 0 && <b title={text('estimatedSaving')}>−{formatBytes(estimate.savedBytes)}</b>}
                                </div>
                            </div> : <BookTitle file={file} />}
                        </div></td>
                        {!sidebar && <>
                            <td className="renamer-cell-center" title={text('originalSize')}>{estimate ? formatBytes(estimate.originalSize) : '—'}</td>
                            <td className="renamer-cell-center" title={text('estimatedSize')}>{estimate ? formatBytes(estimate.estimatedSize) : '—'}</td>
                            <td className="renamer-cell-center" title={text('estimatedSaving')}>{estimate ? formatBytes(estimate.savedBytes) : '—'}</td>
                            {compare && <td className="renamer-cell-center">
                                {estimate ? <span className="epub-queue-rate">
                                    <span aria-hidden="true"><i style={{ width: percent + '%' }} /></span>{percent}%
                                </span> : '—'}
                            </td>}
                            <td className="renamer-cell-center" data-file-status={status} title={hint}>{text(status)}</td>
                        </>}
                        <td className="renamer-cell-center"><button type="button" className="cover-editor-file-remove" disabled={locked}
                            aria-label={t('cover_editor_tool_remove_file', [file.name])} data-tooltip={t('cover_editor_tool_remove_hint')}
                            onClick={() => changeList(current => current.filter(entry => entry.path !== file.path))}><UiIcon name="Trash2Outline" size={15} /></button></td>
                    </tr>;
                }}</TaskTableRows>
            </tbody></table>
            {!list.length && <div className="epub-queue-empty" role="status">
                <UiIcon name="SearchX" size={23} />{text('queueEmpty')}
                <button type="button" className="ui-button" disabled={locked} onClick={clearFilters}>{text('resetResourceFilters')}</button>
            </div>}
        </div>
        {!cards && <div className="epub-queue-footer">
            {filtered && (checkedCount > checked || selectedIndex < 0) && <div className="epub-queue-hidden">
                {checkedCount > checked && <span role="status">{text('hiddenChecked', { count: checkedCount - checked })}</span>}
                {selectedIndex < 0 && <button className="ui-button" type="button" disabled={locked} onClick={clearFilters}>{text('backToBook')}</button>}
            </div>}
            <div className="epub-optimizer-checks">
                {backupControl}<strong>{text('checked', { count: checkedCount })}</strong>
            </div>
        </div>}
    </section>;
});
