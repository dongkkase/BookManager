import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useToolHeading } from '../../../components/ToolHeading';
import { ArchiveEmpty } from '../../../components/ArchiveEmpty';
import { UiIcon } from '../../../components/UiIcon';
import { FaIcon } from '../../../components/FaIcon';
import { FileDropHoverOverlay } from '../../../components/FileDropHoverOverlay';
import { ResultLogDialog } from '../../../components/ResultLogDialog';
import { droppedPathsFromDataTransfer, isFilePathDrag, preserveFilenamePaths } from '../../../appShell';
import { createToolbarState, emitToolbarState } from '../../../toolbarState';
import { emitStatusState } from '../../../statusState';
import { resolveFileDropMode } from '../../../dropPolicy';
import { shouldPlayCompletionSound } from '../../../completionSoundPolicy';
import dragDropImage from '../../../images/draganddrop.png';
import FilenameTable from './FilenameTable';
import { filenameText } from './labels';
import { applyLog, changeRows, checkRows, defaultOptions, editRow, previewRows, scanOptions } from './state';
import '../../../styles/RenamerTab.css';
import '../../../styles/CoverEditorDialog.css';
import './filenameOptimizer.css';

const empty = { paths: [], rows: [], errors: [], scanned: 0, scanId: '' };
const newId = () => crypto.randomUUID();
const api = request => window.electronAPI.filenameOptimizer(request);

function changedPaths(paths, moves) {
    const changed = new Map(moves.map(move => [move.src, move.dest]));
    if (changed.size) window.dispatchEvent(new CustomEvent('bookmanager:metadata-saved', {
        detail: { paths: moves.flatMap(move => [move.src, move.dest]) },
    }));
    return paths.map(path => changed.get(path) || path);
}

function Options({ options, setOptions, disabled, text }) {
    const set = (key, value) => setOptions(current => ({ ...current, [key]: value }));
    const checkbox = key => <label className="renamer-checkbox-label" title={text(key + 'Hint') || undefined}>
        <input type="checkbox" checked={options[key]}
            disabled={(key === 'nfc' && !options.jamo) || (key === 'jamo' && !options.nfc)}
            onChange={event => set(key, event.target.checked)} />{text(key)}
    </label>;
    return <fieldset className="filename-options" disabled={disabled}>
        <div className="filename-options-group">
            <strong>{text('scope')}</strong>
            <select className="renamer-select" aria-label={text('scope')} value={options.scope} onChange={event => set('scope', event.target.value)}>
                {['all', 'books', 'custom'].map(key => <option value={key} key={key}>{text(key)}</option>)}
            </select>
            {options.scope === 'custom' && <input type="text" className="renamer-input-custom" aria-label={text('extensions')} placeholder="txt, zip, cbz"
                value={options.custom} aria-invalid={!scanOptions(options)} onChange={event => set('custom', event.target.value)} />}
            {checkbox('recursive')}{checkbox('includeHidden')}{checkbox('includeBackup')}
        </div>
        <div className="filename-options-group">
            <strong>{text('rules')}</strong>{checkbox('nfc')}{checkbox('jamo')}
            <span className="cover-editor-note">{text('jamoHint')}</span>
        </div>
        <p className="filename-scope-note"><UiIcon name="Info" size={16} />{text('scopeHint')}</p>
    </fieldset>;
}

export default function FilenameOptimizerTool({ config, t, onBack, openRequest, showToast, registerBeforeLeave }) {
    const toolHeading = useToolHeading();
    const language = config?.language || config?.lang;
    const text = useCallback((key, values) => filenameText(key, values, language), [language]);
    const [list, setList] = useState(empty);
    const [options, setOptions] = useState(defaultOptions);
    const [busy, setBusy] = useState(false);
    const [undoId, setUndoId] = useState('');
    const [log, setLog] = useState(null);
    const [dialog, setDialog] = useState(null);
    const [drag, setDrag] = useState('');
    const mounted = useRef(true);
    const active = useRef(null);
    const scanId = useRef('');
    const pending = useRef([]);
    const lastRequest = useRef(null);
    const { rows, paths, errors, scanned } = list;
    const settings = useMemo(() => scanOptions(options), [options]);
    const stale = paths.length > 0 && (list.options !== options || !list.scanId);
    const checking = rows.some(row => row.code === 'checking');
    const locked = busy || Boolean(dialog);
    const editable = !locked && !stale;
    const available = stale ? [] : rows.filter(row => !row.code && !row.conflict);
    const toolbar = createToolbarState(available);
    const describe = error => (error.code === 'FAILED' && error.error) || text(error.code) || error.error || error.message || error.code || text('FAILED');

    const progress = useCallback(({ operationId, scanned, completed = 0, total, currentPath }) => {
        const task = active.current;
        if (!task || task.operationId !== operationId || task.kind === 'picker') return;
        const applying = task.kind === 'applying';
        emitStatusState('tools', {
            phase: task.cancelling ? 'cancelling' : applying || task.kind === 'undoing' ? 'executing' : 'analyzing',
            message: text(task.cancelling ? 'cancelling' : task.kind, { completed, total, count: scanned || 0 }),
            progress: total ? completed / total * 100 : 0,
            currentItem: currentPath || '', currentItemName: currentPath?.split(/[\\/]/).pop() || '',
            canCancel: task.kind !== 'undoing',
        });
    }, [text]);

    const cancel = () => {
        const task = active.current;
        if (!task || task.cancelling || !['scanning', 'applying'].includes(task.kind)) return;
        task.cancelling = true;
        progress(task);
        void api({ action: 'cancel', operationId: task.operationId }).catch(() => {});
    };

    const release = () => {
        if (scanId.current || active.current) {
            void api({ action: 'release', operationId: active.current?.operationId || newId(), scanId: scanId.current }).catch(() => {});
            scanId.current = '';
        }
    };

    useEffect(() => {
        mounted.current = true;
        const preventClose = event => {
            if (!active.current) return;
            event.preventDefault();
            event.returnValue = '';
        };
        window.addEventListener('beforeunload', preventClose);
        return () => {
            mounted.current = false;
            release();
            window.removeEventListener('beforeunload', preventClose);
            emitToolbarState('tools', { ...createToolbarState(), fileActionsEnabled: false });
            emitStatusState('tools', {});
        };
    }, []);
    useEffect(() => window.electronAPI.onFilenameOptimizerProgress(progress), [progress]);
    useEffect(() => registerBeforeLeave?.(() => !active.current && !dialog), [registerBeforeLeave, dialog]);
    useEffect(() => {
        emitToolbarState('tools', { ...toolbar, hasItems: paths.length > 0, fileActionsEnabled: true, fileActionsBusy: locked || checking });
    }, [rows, paths, locked, checking, stale]);

    const start = (kind, total) => {
        const task = { kind, operationId: newId(), total };
        active.current = task;
        setBusy(true);
        setDrag('');
        progress(task);
        return task.operationId;
    };
    const finish = () => {
        active.current = null;
        if (mounted.current) {
            setBusy(false);
            emitStatusState('tools', {});
        }
    };

    const scan = async (inputs, keepPrevious = false) => {
        const operationId = start('scanning');
        const result = await api({ action: 'scan', operationId, paths: inputs, options: settings });
        if (!mounted.current) return;
        if (result.cancelled) return showToast?.(text('cancelled'));
        if (result.code) return showToast?.(describe(result));
        scanId.current = result.scanId;
        const excluded = keepPrevious ? list.excluded : undefined;
        const candidates = excluded ? result.rows.filter(row => !excluded.has(row.path)) : result.rows;
        setList({ ...result, paths: inputs, options, excluded, rows: previewRows(candidates, keepPrevious ? rows : []) });
    };

    const add = async (providePaths, mode = 'append') => {
        if (active.current || dialog || checking) return;
        start('picker');
        try {
            const inputs = preserveFilenamePaths(await providePaths() || []);
            if (!inputs.length || !mounted.current) return;
            const append = mode === 'append';
            const combined = preserveFilenamePaths(append ? [...paths, ...inputs] : inputs);
            if (!settings) {
                setList({ ...empty, paths: combined });
                return;
            }
            await scan(combined, append && !stale);
        } catch (error) {
            if (mounted.current) showToast?.(describe(error));
        } finally {
            finish();
        }
    };

    const updateRows = update => {
        if (!active.current && !dialog) setList(current => changeRows(current, update));
    };
    const toggleAll = () => {
        if (!editable) return;
        updateRows(current => current.map(row => ({ ...row, checked: !toolbar.allChecked })));
    };
    const clear = () => {
        release();
        setList(empty);
    };

    useEffect(() => {
        if (openRequest && openRequest !== lastRequest.current) {
            lastRequest.current = openRequest;
            pending.current.push(openRequest);
        }
        if (active.current || locked || checking || !pending.current.length) return;
        const request = pending.current.shift();
        void add(() => request.paths, request.mode);
    }, [openRequest, locked, checking]);

    useEffect(() => {
        const handle = event => {
            if (event.detail?.activeTab !== 'tools') return;
            const action = event.detail.action;
            if (action === 'cancel-current') return cancel();
            if (locked || active.current || checking) return;
            if (action === 'add-folder') void add(async () => [await window.electronAPI.selectFolder(t('add_folder'))]);
            if (action === 'add-file') void add(() => window.electronAPI.selectFiles(t('add_file'), []));
            if (action === 'clear-all') clear();
            if (action === 'toggle-all') toggleAll();
            if (action === 'remove-selected') updateRows(current => current.filter(row => !row.checked));
        };
        window.addEventListener('bookmanager:action', handle);
        return () => window.removeEventListener('bookmanager:action', handle);
    });

    const edit = async (row, newName) => {
        if (!editable || active.current) return;
        const edited = editRow(row, newName);
        updateRows(current => current.map(entry => entry === row ? edited : entry));
        if (edited.code !== 'checking') return;
        const result = await api({ action: 'check', operationId: newId(), scanId: list.scanId, path: row.path, newName })
            .catch(() => ({ code: 'FAILED' }));
        if (mounted.current) updateRows(current => current.map(entry => entry === edited
            ? { ...entry, code: result.code || '', checked: !result.code } : entry));
    };

    const execute = async () => {
        if (active.current || !editable || checking) return;
        const items = rows.filter(row => row.checked).map(({ path, newName }) => ({ path, newName }));
        if (!items.length) return;
        const operationId = start('applying', items.length);
        try {
            const result = await api({ action: 'apply', operationId, scanId: list.scanId, items });
            if (!mounted.current) return;
            if (result.code) return showToast?.(describe(result));
            const output = applyLog(items, result, describe, text('cancelled'));
            const changed = new Set(result.moves.map(move => move.src));
            const failures = new Map(result.errors.map(error => [error.path, error.code]));
            const remaining = rows.filter(row => !changed.has(row.path)).map(row => failures.has(row.path)
                ? { ...row, checked: false, code: failures.get(row.path) } : row);
            setList({ ...list, rows: checkRows(remaining), paths: changedPaths(paths, result.moves), scanId: result.rescan ? '' : list.scanId });
            if (result.undoId) setUndoId(result.undoId);
            setLog(output);
            setDialog(output);
            if (shouldPlayCompletionSound(config || {}, result.moves.length, result.cancelled)) {
                void window.electronAPI.playSound?.(config?.completion_sound || 'Default.wav');
            }
        } catch (error) {
            if (mounted.current) showToast?.(describe(error));
        } finally {
            finish();
        }
    };

    const undo = async () => {
        if (active.current || locked || !undoId || checking) return;
        start('undoing');
        try {
            const result = await window.electronAPI.undoRename(undoId);
            if (!mounted.current) return;
            if (result.success || result.code === 'UNDO_STALE') setUndoId('');
            showToast?.(result.success ? t('tf_undo_success') : result.code ? describe(result) : t('tf_undo_fail'));
            if (result.moves?.length) {
                const inputs = changedPaths(paths, result.moves);
                setList({ ...empty, paths: inputs });
                if (inputs.length && settings) await scan(inputs);
            }
            if (result.errors?.length) setDialog({ stats: { error: result.errors } });
        } catch (error) {
            if (mounted.current) showToast?.(describe(error));
        } finally {
            finish();
        }
    };

    const dragEvent = event => {
        if (!isFilePathDrag(event.dataTransfer)) return;
        event.preventDefault();
        event.stopPropagation();
        const blocked = locked || checking || active.current;
        const mode = resolveFileDropMode(event.clientY, event.currentTarget.getBoundingClientRect());
        if (event.type === 'drop') {
            setDrag('');
            if (!blocked) {
                const inputs = droppedPathsFromDataTransfer(event.dataTransfer, preserveFilenamePaths);
                void add(() => inputs, mode);
            }
        } else {
            event.dataTransfer.dropEffect = blocked ? 'none' : 'copy';
            setDrag(blocked ? '' : mode);
        }
    };

    return <section className="cover-editor-tool-container" onDragEnter={dragEvent} onDragOver={dragEvent} onDrop={dragEvent}
        onDragEnd={() => setDrag('')} onDragLeave={event => { if (!event.currentTarget.contains(event.relatedTarget)) setDrag(''); }}>
        <div className="cover-editor-tool">
            <section className="cover-editor-dialog cover-editor-embedded filename-optimizer" aria-labelledby="filename-optimizer-title"
                aria-busy={busy} aria-hidden={locked ? 'true' : undefined} inert={locked ? '' : undefined}>
                {toolHeading(<header className="cover-editor-header" inert={locked ? true : undefined}>
                    <div className="cover-editor-tool-heading">
                        <button type="button" className="cover-editor-tool-back" disabled={locked} onClick={onBack}
                            aria-label={t('tools.back')} title={t('tools.back')}>
                            <UiIcon name="ArrowLeft" size={17} />
                        </button>
                        <h2 id="filename-optimizer-title"><UiIcon name="FilePenLine" size={20} />{t('tools.item.filename_optimizer')}</h2>
                    </div>
                    {undoId && <button type="button" className="filename-undo" disabled={locked || checking} onClick={undo}>
                        <FaIcon name="arrowRotateLeft" aria-hidden="true" /> {t('tf_undo_rename')}
                    </button>}
                </header>)}
                <div className="cover-editor-body">
                    <Options options={options} setOptions={setOptions} disabled={locked || checking} text={text} />
                    <section className="cover-editor-tool-files" aria-label={text('files')}>
                        <h3 className="filename-list-heading">
                            {text('files')}
                            {rows.length > 0 && !stale && <span>{t('workspace.checkedItems', [toolbar.checkedCount])}</span>}
                        </h3>
                        {paths.length > 0 && <div className="cover-editor-options-toolbar filename-overview">
                            <button type="button" className={'renamer-btn-toggle cover-editor-toggle-all' + (toolbar.allChecked && available.length ? ' active' : '')}
                                disabled={!editable || !available.length || checking} onClick={toggleAll}>
                                <FaIcon name="checkSquare" aria-hidden="true" />{t('toggle_all')}
                            </button>
                            <span className="filename-roots" title={paths.join('\n')}>{paths.length === 1 ? paths[0] : text('targets', { count: paths.length })}</span>
                            {errors.length > 0 && <button type="button" className="filename-errors" onClick={() => setDialog({
                                stats: { error: errors.map(error => error.path + '\n' + describe(error)) },
                            })}>{text('errors', { count: errors.length })}</button>}
                            <button type="button" className="renamer-btn-toggle" disabled={locked || checking || !settings} onClick={() => add(() => paths, 'replace')}>
                                <FaIcon name="rotateRight" aria-hidden="true" />{text('recheck')}
                            </button>
                        </div>}
                        {!paths.length && settings ? <ArchiveEmpty t={t} image={dragDropImage} title={text('files')}
                            note={text('scopeHint')} onFolder={() => add(async () => [await window.electronAPI.selectFolder(t('add_folder'))])}
                            onFiles={() => add(() => window.electronAPI.selectFiles(t('add_file'), []))} />
                            : rows.length && !stale ? <FilenameTable key={list.scanId} rows={rows} t={t} text={text}
                            onEdit={edit} updateRows={updateRows} disabled={locked} /> :
                            <div className="renamer-empty-state cover-editor-tool-empty">
                                <UiIcon name={stale ? 'RefreshCw' : !settings ? 'AlertCircle' : 'Check'} size={28} />
                                <p className="renamer-empty-text" role="status">{text(!settings ? 'enterExtensions' : stale ? 'stale' : 'noChanges')}</p>
                            </div>}
                        {paths.length > 0 && !stale && <div className="renamer-table-count" role="status">
                            {text('count', { scanned: scanned.toLocaleString(), total: rows.length, conflicts: rows.filter(row => row.conflict).length })}
                        </div>}
                    </section>
                </div>
                <footer className="cover-editor-footer">
                    <div className="cover-editor-footer-status">
                        <span>{text(rows.length && !stale ? 'hint' : !paths.length ? 'empty' : 'scopeHint')}</span>
                    </div>
                    {log && <button type="button" className="cover-editor-result-link" disabled={locked} onClick={() => setDialog(log)}>{text('results')}</button>}
                    <button type="button" className="cover-editor-save" disabled={!editable || checking || !toolbar.checkedCount} onClick={execute}>
                        {text('execute')}{!stale && toolbar.checkedCount > 0 ? ' (' + toolbar.checkedCount + ')' : ''}
                    </button>
                </footer>
            </section>
            {dialog && <div className="cover-editor-result-modal"><ResultLogDialog result={dialog} t={t} onClose={() => setDialog(null)} /></div>}
        </div>
        {drag && <FileDropHoverOverlay dropMode={drag} t={t} />}
    </section>;
}
