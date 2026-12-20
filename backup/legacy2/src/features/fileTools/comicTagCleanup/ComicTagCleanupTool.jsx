import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useToolHeading } from '../../../components/ToolHeading';
import { ToolArtwork, useToolArtwork } from '../../../components/ToolArtwork';
import { UiIcon } from '../../../components/UiIcon';
import { FaIcon } from '../../../components/FaIcon';
import { emitStatusState } from '../../../statusState';
import { createToolbarState, emitToolbarState } from '../../../toolbarState';
import { droppedPathsFromDataTransfer, isFilePathDrag, normalizeDroppedPaths } from '../../../appShell';
import { FileDropHoverOverlay } from '../../../components/FileDropHoverOverlay';
import { resolveFileDropMode } from '../../../dropPolicy';
import { DRAG_DROP_IMAGES, selectRandomResource } from '../../../resourcePolicy';
import { translate } from '../../../utils/i18n';
import { cleanupText, cleanupError } from './labels';
import TagAdditionEditor from './TagAdditionEditor';
import './comicTagCleanup.css';

const pageSize = 50;
const pathName = value => value.replace(/[\\/]+$/, '').split(/[\\/]/).pop() || value;
const bytes = value => {
    const unit = value >= 1024 ** 3 ? 'GiB' : value >= 1024 ** 2 ? 'MiB' : 'KiB';
    return `${(value / 1024 ** ({ GiB: 3, MiB: 2, KiB: 1 }[unit])).toFixed(1)} ${unit}`;
};

function Pagination({ page, count, onChange, disabled, text }) {
    const total = Math.max(1, Math.ceil(count / pageSize));
    if (total === 1) return null;
    return <nav className="comic-tag-pagination">
        <button disabled={disabled || page === 0} onClick={() => onChange(page - 1)}>{text('previous')}</button>
        <span>{text('page', { page: page + 1, total })}</span>
        <button disabled={disabled || page >= total - 1} onClick={() => onChange(page + 1)}>{text('next')}</button>
    </nav>;
}

export default function ComicTagCleanupTool({ config, onBack, openRequest, registerBeforeLeave, onSwitch, mode = 'remove' }) {
    const toolHeading = useToolHeading();
    const restored = openRequest?.tagScope;
    const isAddition = mode === 'add';
    const text = useMemo(() => cleanupText(config?.language || config?.lang, mode), [config?.language, config?.lang, mode]);
    const t = key => translate(key, config?.language || config?.lang);
    const dragDropImage = useMemo(() => selectRandomResource(DRAG_DROP_IMAGES), []);
    const libraries = useMemo(() => config?.libraries || [], [config?.libraries]);
    const [roots, setRoots] = useState(() => restored?.roots ?? []);
    const [paths, setPaths] = useState(() => restored?.paths ?? []);
    const [scope, setScope] = useState(() => restored?.scope ?? 'paths');
    const [excludedPaths, setExcludedPaths] = useState(() => restored?.excludedPaths ?? new Set());
    const [requestVersion, setRequestVersion] = useState(0);
    const [dragging, setDragging] = useState(false);
    const [dropMode, setDropMode] = useState('append');
    const [notice, setNotice] = useState('');
    const [scopePage, setScopePage] = useState(() => restored?.scopePage ?? 0);
    const [scopeQuery, setScopeQuery] = useState(() => restored?.scopeQuery ?? '');
    const [scopeExpanded, setScopeExpanded] = useState(true);
    const scopeListRef = useRef(null);
    const pendingRequests = useRef([]);
    const lastOpenRequest = useRef(null);
    const [scan, setScan] = useState(null);
    const [selected, setSelected] = useState(new Set());
    const [additions, setAdditions] = useState(() => restored?.additions ?? { Genre: '', Tags: '' });
    const [autoNumber, setAutoNumber] = useState(false);
    const [backup, setBackup] = useState(() => restored?.backup ?? true);
    const [query, setQuery] = useState('');
    const [field, setField] = useState('');
    const [resultPage, setResultPage] = useState(0);
    const [preview, setPreview] = useState(null);
    const previewRef = useRef(null);
    const [result, setResult] = useState(null);
    const [recovery, setRecovery] = useState(null);
    const [error, setError] = useState('');
    const [task, setTask] = useState(null);
    const taskRef = useRef(null);
    const mounted = useRef(true);
    const busy = Boolean(task);
    const updateTask = useCallback(value => { taskRef.current = value; if (mounted.current) setTask(value); }, []);
    const cancel = useCallback(() => {
        if (!['scan', 'apply'].includes(taskRef.current?.action) || taskRef.current.cancelling) return;
        updateTask({ ...taskRef.current, cancelling: true });
        void window.electronAPI.comicTagCleanup({ action: 'cancel' }).catch(() => {});
    }, [updateTask]);

    useEffect(() => {
        mounted.current = true;
        const beforeUnload = event => {
            if (!taskRef.current) return;
            event.preventDefault();
            event.returnValue = '';
        };
        const action = event => { if (event.detail?.activeTab === 'tools' && event.detail.action === 'cancel-current') cancel(); };
        window.addEventListener('beforeunload', beforeUnload);
        window.addEventListener('bookmanager:action', action);
        const unsubscribe = window.electronAPI.onComicTagCleanupProgress(progress => {
            if (taskRef.current?.operationId === progress.operationId) updateTask({ ...taskRef.current, ...progress });
        });
        return () => {
            mounted.current = false;
            unsubscribe?.();
            window.removeEventListener('beforeunload', beforeUnload);
            window.removeEventListener('bookmanager:action', action);
            void window.electronAPI.comicTagCleanup({ action: 'close' }).catch(() => {});
            emitStatusState('tools', {});
            emitToolbarState('tools', { ...createToolbarState(), fileActionsEnabled: false });
        };
    }, [cancel, updateTask]);
    useEffect(() => {
        emitToolbarState('tools', {
            ...createToolbarState(scope === 'paths' ? paths : libraries, value => scope === 'paths' ? !excludedPaths.has(value) : roots.includes(value)),
            fileActionsEnabled: true,
            fileActionsBusy: busy,
        });
    }, [scope, paths, libraries, roots, excludedPaths, busy]);
    useEffect(() => {
        const reset = () => setDragging(false);
        for (const event of ['dragend', 'drop', 'blur']) window.addEventListener(event, reset);
        return () => { for (const event of ['dragend', 'drop', 'blur']) window.removeEventListener(event, reset); };
    }, []);
    useEffect(() => registerBeforeLeave?.(() => !taskRef.current), [registerBeforeLeave]);
    useEffect(() => {
        if (!task) { emitStatusState('tools', {}); return; }
        emitStatusState('tools', {
            phase: task.cancelling ? 'cancelling' : task.action === 'apply' ? 'executing' : 'analyzing',
            message: task.cancelling ? text('cancelling') : text(task.action === 'collect' ? 'adding' : task.action === 'apply' ? 'applying' : 'scanning', { count: task.completed || 0, total: task.total || 0 }),
            progress: task.total ? (task.completed || 0) / task.total * 100 : 0,
            currentItem: task.currentItem || '', canCancel: ['scan', 'apply'].includes(task.action),
        });
    }, [task, text]);

    const request = useCallback(async (action, payload) => {
        if (taskRef.current) return null;
        const operationId = crypto.randomUUID();
        updateTask({ action, operationId });
        setError('');
        try {
            const response = await window.electronAPI.comicTagCleanup({ action, operationId, ...payload });
            if (!mounted.current) return null;
            if (response?.error) {
                if (response.code !== 'TASK_CANCELLED') setError(cleanupError(response.code, text));
                return null;
            }
            return response;
        } catch (error) {
            if (mounted.current) setError(error.message);
            return null;
        } finally { updateTask(null); }
    }, [text, updateTask]);
    const invalidate = useCallback(() => {
        setScan(null); setPreview(null); setSelected(new Set()); setResult(null); setNotice('');
    }, []);
    const inspect = useCallback(async explicitScope => {
        if (taskRef.current) return;
        invalidate();
        const response = await request('scan', { ...(explicitScope || (scope === 'paths' ? { paths: paths.filter(value => !excludedPaths.has(value)) } : { roots })), mode });
        if (response) { setScan(response); setRecovery(response); }
    }, [paths, roots, scope, excludedPaths, request, invalidate, mode]);
    useEffect(() => {
        if (openRequest && openRequest !== lastOpenRequest.current) {
            lastOpenRequest.current = openRequest;
            if (openRequest.tagScope) {
                if (openRequest.tagScope.inspected) void inspect();
                return;
            }
            pendingRequests.current.push(openRequest);
        }
        if (taskRef.current || !pendingRequests.current.length) return;
        let next = paths;
        let excluded = excludedPaths;
        let nextNotice = '';
        for (const incoming of pendingRequests.current.splice(0)) {
            next = normalizeDroppedPaths([...(incoming.mode === 'replace' ? [] : next), ...(incoming.paths || [])]);
            if (incoming.mode === 'replace') excluded = new Set();
            nextNotice = incoming.notice || '';
        }
        if (!next.length) return;
        setExcludedPaths(excluded);
        setPaths(next); setScope('paths'); setScopePage(0); setScopeQuery(''); setScopeExpanded(true);
        invalidate();
        const checked = next.filter(value => !excluded.has(value));
        if (checked.length) void inspect({ paths: checked });
        setNotice(nextNotice);
    }, [openRequest, task, paths, excludedPaths, inspect, invalidate, requestVersion]);
    const receivePaths = useCallback(async (incoming, mode = 'append', picker) => {
        if (taskRef.current) return;
        updateTask({ action: 'collect' });
        setDragging(false); setError(''); setNotice('');
        try {
            const candidates = normalizeDroppedPaths((picker ? await picker() : incoming) || []);
            const accepted = [];
            for (const filePath of candidates) {
                const stat = await window.electronAPI.stat(filePath);
                if (!mounted.current) return;
                if (stat?.isDirectory || (stat?.isFile && /\.cbz$/i.test(filePath))) accepted.push(filePath);
            }
            if (!mounted.current) return;
            const notice = accepted.length < candidates.length ? text('unsupportedPaths', { count: candidates.length - accepted.length }) : '';
            if (accepted.length) {
                pendingRequests.current.push({ paths: accepted, mode, notice });
                setRequestVersion(value => value + 1);
            }
            setNotice(notice);
        } catch (error) {
            if (mounted.current) setError(error.message);
        } finally { updateTask(null); }
    }, [text, updateTask]);
    const addFiles = () => receivePaths([], 'append', () => window.electronAPI.selectFiles(t('add_file'), [{ name: 'CBZ', extensions: ['cbz'] }]));
    const addFolder = () => receivePaths([], 'append', async () => {
        const folder = await window.electronAPI.selectFolder(t('add_folder'));
        return folder ? [folder] : [];
    });
    const changeScope = next => {
        if (taskRef.current) return;
        setScope(next); setScopeQuery(''); setScopePage(0); invalidate();
    };
    const removePath = target => {
        if (taskRef.current) return;
        setPaths(current => target ? current.filter(value => value !== target) : []);
        setExcludedPaths(current => new Set([...current].filter(value => target && value !== target)));
        setScopePage(0); invalidate();
    };
    const toggleTarget = target => {
        if (taskRef.current) return;
        if (scope === 'paths') setExcludedPaths(current => {
            const next = new Set(current);
            if (next.has(target)) next.delete(target); else next.add(target);
            return next;
        });
        else setRoots(current => current.includes(target) ? current.filter(value => value !== target) : [...current, target]);
        invalidate();
    };
    const targetCount = scope === 'paths' ? paths.filter(value => !excludedPaths.has(value)).length : roots.length;
    const scopeItems = scope === 'paths' ? paths : libraries;
    const allTargetsChecked = scopeItems.length > 0 && targetCount === scopeItems.length;
    const toggleAll = () => {
        if (taskRef.current) return;
        if (scope === 'paths') setExcludedPaths(allTargetsChecked ? new Set(paths) : new Set());
        else setRoots(allTargetsChecked ? [] : [...libraries]);
        invalidate();
    };
    useEffect(() => {
        const action = event => {
            if (event.detail?.activeTab !== 'tools' || taskRef.current) return;
            switch (event.detail.action) {
                case 'add-file': void addFiles(); break;
                case 'add-folder': void addFolder(); break;
                case 'toggle-all': toggleAll(); break;
                case 'clear-all':
                    if (scope === 'paths') removePath();
                    else { setRoots([]); invalidate(); }
                    break;
                case 'remove-selected':
                    if (scope === 'paths') { setPaths(current => current.filter(value => excludedPaths.has(value))); setScopePage(0); }
                    else setRoots([]);
                    invalidate();
                    break;
                default: break;
            }
        };
        window.addEventListener('bookmanager:action', action);
        return () => window.removeEventListener('bookmanager:action', action);
    });
    const dragOver = event => {
        if (!isFilePathDrag(event.dataTransfer)) return;
        event.preventDefault(); event.stopPropagation();
        event.dataTransfer.dropEffect = taskRef.current ? 'none' : 'copy';
        setDropMode(resolveFileDropMode(event.clientY, event.currentTarget.getBoundingClientRect()));
        setDragging(!taskRef.current);
    };
    const drop = event => {
        if (!isFilePathDrag(event.dataTransfer)) return;
        event.preventDefault(); event.stopPropagation(); setDragging(false);
        void receivePaths(droppedPathsFromDataTransfer(event.dataTransfer), resolveFileDropMode(event.clientY, event.currentTarget.getBoundingClientRect()));
    };
    const changeSelection = id => {
        setSelected(current => { const next = new Set(current); if (next.has(id)) next.delete(id); else next.add(id); return next; });
        setPreview(null);
    };
    const execute = async () => {
        if (!preview) return;
        const tagIds = [...selected];
        setRecovery(null);
        const response = await request('apply', { previewId: preview.id });
        setPreview(null); setScan(null); setSelected(new Set()); setResultPage(0);
        if (response) {
            setResult(response);
            const paths = response.results.filter(item => item.status === 'saved' || item.committed || item.replacementAttempted).map(item => item.path);
            if (paths.length) window.dispatchEvent(new CustomEvent('bookmanager:metadata-saved', { detail: {
                paths, ...(isAddition ? { comicTagAddition: response.results.filter(item => item.status === 'saved') }
                    : { comicTagCleanup: { tagIds, paths: response.results.filter(item => item.status === 'saved').map(item => item.path) } }),
            } }));
        }
    };
    const checkRecovery = async () => {
        const response = await request('recovery');
        if (response) setRecovery(response);
    };
    const resolveRecovery = async recoveryId => {
        setScan(null); setPreview(null); setSelected(new Set());
        const response = await request('resolveRecovery', { recoveryId });
        if (response) {
            if (response.path) window.dispatchEvent(new CustomEvent('bookmanager:metadata-saved', { detail: { paths: [response.path] } }));
            await checkRecovery();
            if (response.warning) setError(cleanupError(response.warning, text));
        }
    };
    const filtered = useMemo(() => (scan?.tags || []).filter(tag => (!field || tag.field === field) && tag.value.toLocaleLowerCase().includes(query.toLocaleLowerCase())), [scan, field, query]);
    const groups = useMemo(() => ['Genre', 'Tags'].map(field => ({ field, tags: filtered.filter(tag => tag.field === field) }))
        .filter(group => group.tags.length), [filtered]);
    const filteredScope = useMemo(() => {
        const query = scopeQuery.normalize('NFC').toLocaleLowerCase();
        return scopeItems.filter(value => value.normalize('NFC').toLocaleLowerCase().includes(query));
    }, [scopeItems, scopeQuery]);
    const currentScopePage = Math.min(scopePage, Math.max(0, Math.ceil(filteredScope.length / pageSize) - 1));
    const scopeRows = useMemo(() => filteredScope.slice(currentScopePage * pageSize, (currentScopePage + 1) * pageSize),
        [filteredScope, currentScopePage]);
    const filePaths = useMemo(() => scope === 'paths' && scopeExpanded ? scopeRows : [], [scope, scopeRows, scopeExpanded]);
    const artwork = useToolArtwork(filePaths);
    useEffect(() => { if (scopeListRef.current) scopeListRef.current.scrollTop = 0; }, [currentScopePage, scopeQuery, scope]);
    useEffect(() => {
        if (!preview) return;
        previewRef.current?.focus({ preventScroll: true });
        previewRef.current?.scrollIntoView({ block: 'start' });
    }, [preview]);

    return <section className="comic-tag-tool" aria-labelledby="comic-tag-title" aria-busy={busy}
        onDragEnter={dragOver} onDragOver={dragOver} onDrop={drop}
        onDragLeave={event => { if (!event.currentTarget.contains(event.relatedTarget)) setDragging(false); }}>
        {toolHeading(<header>
            <button type="button" onClick={onBack} disabled={busy} aria-label={text('back')} title={text('back')}>
                <UiIcon name="ArrowLeft" size={17} />
            </button>
            <h1 id="comic-tag-title" title={text('description')}><UiIcon name="Tags" size={20} />{text('title')}</h1>
        </header>)}
        <div className="comic-tag-workspace">
            <aside className="comic-tag-scope" aria-label={text('scope')}>
                <div className="comic-tag-panel-heading">
                    <h2><FaIcon name="folderOpen" />{text('scope')}</h2>
                    <button className="comic-tag-collapse" disabled={busy} aria-expanded={scopeExpanded} aria-controls="comic-tag-target-list" title={text(scopeExpanded ? 'collapseTargets' : 'expandTargets')}
                        aria-label={text(scopeExpanded ? 'collapseTargets' : 'expandTargets')}
                        onClick={() => setScopeExpanded(value => !value)}>
                        <FaIcon name={scopeExpanded ? 'angleUp' : 'angleDown'} size={11} />
                    </button>
                </div>
                <div className="comic-tag-scope-tabs" role="group" aria-label={text('scope')}>
                    <button disabled={busy} aria-pressed={scope === 'paths'} aria-label={text('addedPaths', { count: paths.length })} onClick={() => changeScope('paths')}>{text('addedFiles')}<span>{paths.length}</span></button>
                    <button disabled={busy} aria-pressed={scope === 'libraries'} onClick={() => changeScope('libraries')}>{text('libraries')}</button>
                </div>
                <div className="comic-tag-add-actions">
                    <button disabled={busy} onClick={addFolder}><FaIcon name="folderPlus" size={12} />{t('add_folder')}</button>
                    <button disabled={busy} onClick={addFiles}><FaIcon name="fileCirclePlus" size={12} />{t('add_file')}</button>
                </div>
                <button className={`comic-tag-toggle-all${allTargetsChecked ? ' is-checked' : ''}`} disabled={busy || !scopeItems.length} onClick={toggleAll}>
                    <span><FaIcon name={allTargetsChecked ? 'checkSquare' : 'square'} size={12} />{t('toggle_all')}</span>
                    <span className="comic-tag-muted">{targetCount}/{scopeItems.length}</span>
                </button>
                <div id="comic-tag-target-list" hidden={!scopeExpanded}>
                    <div className="comic-tag-target-toolbar">
                        <label className="comic-tag-search"><FaIcon name="search" size={12} />
                            <input type="search" aria-label={text('searchTargets')} placeholder={text('searchTargets')} value={scopeQuery} disabled={busy}
                                onChange={event => { setScopeQuery(event.target.value); setScopePage(0); }} />
                        </label>
                    </div>
                    <div ref={scopeListRef} className="comic-tag-target-viewport" tabIndex={0} role="region" aria-label={text('scope')}>
                        {scope === 'libraries' ? <fieldset disabled={busy} className="comic-tag-roots" aria-label={text('libraries')}>
                            {scopeRows.map(root => <label key={root} title={root}>
                                <input type="checkbox" checked={roots.includes(root)} onChange={() => toggleTarget(root)} />
                                <FaIcon name="folder" size={13} /><span className="comic-tag-target-name"><strong>{pathName(root)}</strong><small>{root}</small></span>
                            </label>)}
                        </fieldset> : <ul className="comic-tag-scope-paths">{scopeRows.map(filePath => <li key={filePath}>
                            <label title={filePath}>
                                <input type="checkbox" disabled={busy} checked={!excludedPaths.has(filePath)} onChange={() => toggleTarget(filePath)} />
                                <ToolArtwork src={artwork.get(filePath)?.cover} icon={/\.cbz$/i.test(filePath) ? 'FileArchive' : 'Folder'} />
                                <span className="comic-tag-target-name"><strong>{pathName(filePath)}</strong>
                                    <small>{artwork.get(filePath)?.size > 0 && `${bytes(artwork.get(filePath).size)} · `}{filePath}</small>
                                </span>
                            </label>
                            <button className="comic-tag-remove" disabled={busy} title={text('removePath')} aria-label={`${text('removePath')}: ${filePath}`} onClick={() => removePath(filePath)}><FaIcon name="xmark" size={12} /></button>
                        </li>)}</ul>}
                        {!filteredScope.length && <p className="comic-tag-target-empty">{text(!scopeItems.length ? scope === 'libraries' ? 'noLibraries' : 'addHint' : 'emptyTargets')}</p>}
                    </div>
                    <div className="comic-tag-target-footer">
                        <span className="comic-tag-muted">{text('targetShowing', { shown: filteredScope.length, total: scopeItems.length })}</span>
                        {scope === 'paths' && <button disabled={busy || !paths.length} onClick={() => removePath()} title={text('clearPaths')} aria-label={text('clearPaths')}><FaIcon name="trash" size={11} /></button>}
                    </div>
                    <Pagination page={currentScopePage} count={filteredScope.length} onChange={setScopePage} disabled={busy} text={text} />
                </div>
                <div className="comic-tag-scope-actions">
                    <button className="comic-tag-primary" disabled={busy || !targetCount} onClick={() => inspect()}><FaIcon name="search" size={12} />{text('scan')}</button>
                    <button disabled={busy} onClick={checkRecovery}><FaIcon name="clock" size={12} />{text('checkRecovery')}</button>
                    {onSwitch && <button type="button" className="comic-tag-switch" disabled={busy}
                        onClick={() => onSwitch({ scope, paths, roots, excludedPaths, scopePage, scopeQuery, additions, backup, inspected: Boolean(scan) })}>
                        <UiIcon name={isAddition ? 'Minus' : 'Plus'} size={15} />
                        {t(isAddition ? 'workspace.tagRemoveMode' : 'workspace.tagAddMode')}
                    </button>}
                    <details className="comic-tag-inspection-help"><summary>{text('inspectionHelp')}</summary><p>{text('pathsHint')}</p><p>{text('scanHint')}</p><p>{text('limits')}</p></details>
                </div>
            </aside>
            <div className="comic-tag-main">
                <main className="comic-tag-scroll" aria-label={text('choose')}>
                    {error && <p className="comic-tag-error" role="alert">{error}</p>}
                    {notice && <p className="comic-tag-notice" role="status">{notice}</p>}
                    {recovery && <section className={`comic-tag-panel comic-tag-recovery${recovery.recoveryCount ? '' : ' is-empty'}`} aria-label={text('checkRecovery')}>
                        <h2>{!recovery.recoveryCount && <FaIcon name="circleCheck" size={12} />}{recovery.recoveryCount ? text('recoveryTitle', { count: recovery.recoveryCount }) : text('noRecovery')}</h2>
                        {recovery.recoveryCount > 0 && <><p>{text('recoveryHint')}</p><ul className="comic-tag-results">
                            {(recovery.recoveryRecords || []).map(item => <li key={item.journalPath}>
                                <strong className="comic-tag-path">{item.path}</strong>
                                {item.backupDirectory && <p className="comic-tag-path">{item.backupDirectory}</p>}
                                {item.backup === false && <p>{text('noBackup')}</p>}
                                <button disabled={busy} onClick={() => window.electronAPI.showInFolder(item.journalPath)}>{text('showJournal')}</button>
                                <button disabled={busy} onClick={() => resolveRecovery(item.id)}>{text('verifyRecovery')}</button>
                            </li>)}
                        </ul></>}
                    </section>}
                    {busy && <section className="comic-tag-panel" role="status">
                        <strong>{task.cancelling ? text('cancelling') : text(task.action === 'collect' ? 'adding' : task.action === 'apply' ? 'applying' : 'scanning', { count: task.completed || 0, total: task.total || 0 })}</strong>
                        {task.stage && <p>{text(task.stage)}</p>}<p className="comic-tag-path">{task.currentItem}</p>
                        {['scan', 'apply'].includes(task.action) && <button disabled={task.cancelling} onClick={cancel}>{text('cancel')}</button>}
                    </section>}
                    {!scan && !result && !busy && <div className="comic-tag-empty">
                        <img src={dragDropImage} alt="" />
                        <strong>{targetCount ? text('readyToInspect') : t('drag_drop')}</strong>
                        <p>{text(targetCount ? 'readyHint' : 'addHint')}</p>
                    </div>}
                    {scan && <section className="comic-tag-panel comic-tag-selection">
                        <h2>{text('choose')}</h2>
                        <p>{text('summary', { scanned: scan.scanned, files: scan.fileCount, missing: scan.missingXml, issues: scan.issueCount })}</p>
                        <p>{text('matchHint')}</p>
                        <div className="comic-tag-backup-option">
                            <label><input type="checkbox" checked={backup} disabled={busy} onChange={event => {
                                setBackup(event.target.checked); setPreview(null);
                            }} />{text('backupOption')}</label>
                            {!backup && <p className="comic-tag-backup-warning">{text('noBackupHint')}</p>}
                        </div>
                        {scan.issueCount > 0 && <details><summary>{text('issues')}</summary><ul>{scan.issues.map((issue, index) => <li key={index}><span className="comic-tag-path">{issue.path}</span> — {cleanupError(issue.code, text)}</li>)}</ul></details>}
                        {isAddition ? <>
                            <TagAdditionEditor additions={additions} autoNumber={autoNumber} tags={scan.tags || []} disabled={busy} text={text}
                                onChange={value => { setAdditions(value); setPreview(null); }}
                                onAutoNumberChange={value => { setAutoNumber(value); setPreview(null); }} />
                            <div className="comic-tag-filters">
                                <button className="comic-tag-primary" disabled={busy || !scan.fileCount || (!autoNumber && !additions.Genre && !additions.Tags)}
                                    onClick={async () => setPreview(await request('preview', { additions, autoNumber, backup }))}>
                                    <FaIcon name="eye" size={12} />{text('preview')}
                                </button>
                            </div>
                        </> : <>
                        <div className="comic-tag-filters">
                            <label className="comic-tag-search"><FaIcon name="search" size={12} />
                                <input type="search" aria-label={text('search')} placeholder={text('search')} value={query} disabled={busy} onChange={event => setQuery(event.target.value)} />
                            </label>
                            <select aria-label={text('field')} value={field} disabled={busy} onChange={event => setField(event.target.value)}>
                                <option value="">{text('all')}</option><option value="Genre">{text('Genre')}</option><option value="Tags">{text('Tags')}</option>
                            </select>
                            <span className="comic-tag-selected-count">{text('selected', { count: selected.size })}</span>
                            <button disabled={busy || !selected.size} onClick={() => { setSelected(new Set()); setPreview(null); }}>{text('clear')}</button>
                            <button className="comic-tag-primary" disabled={busy || !selected.size} onClick={async () => setPreview(await request('preview', { selectedIds: [...selected], backup }))}><FaIcon name="eye" size={12} />{text('preview')}</button>
                        </div>
                        {groups.map(group => <section className="comic-tag-group" key={group.field} aria-label={text(group.field)}>
                            <h3>{text(group.field)}<span className="comic-tag-muted">{group.tags.length.toLocaleString()}</span></h3>
                            <div className="comic-tag-cloud">{group.tags.map(tag => <button
                                type="button" className="comic-tag-chip" key={tag.id}
                                disabled={busy} aria-pressed={selected.has(tag.id)}
                                aria-label={`${text(tag.field)}: ${tag.value}, ${text('count')}: ${tag.count.toLocaleString()}`}
                                title={`${text('count')}: ${tag.count.toLocaleString()}`}
                                onClick={() => changeSelection(tag.id)}
                            >
                                <span className="comic-tag-chip-name">{tag.value}</span>
                                <span className="comic-tag-chip-count" aria-hidden="true">{tag.count.toLocaleString()}</span>
                            </button>)}</div>
                        </section>)}
                        {!filtered.length && <p>{text('empty')}</p>}
                        </>}
                    </section>}
                    {preview && <section ref={previewRef} className="comic-tag-panel comic-tag-preview" tabIndex={-1} aria-labelledby="comic-tag-preview-title">
                        <h2 id="comic-tag-preview-title">{text('previewCount', { count: preview.count })}</h2>
                        <p>{text(preview.backup === false ? 'spaceWithoutBackup' : 'space', { backup: bytes(preview.backupBytes), temporary: bytes(preview.temporaryBytes), growth: bytes(preview.growthBytes) })}</p>
                        <p className={`comic-tag-backup-note${preview.backup === false ? ' comic-tag-backup-warning' : ''}`}>{text(preview.backup === false ? 'noBackupHint' : 'backupHint')}</p>
                        <p>{text('appendHint')}</p>
                        {isAddition && preview.numberSkipped > 0 && <p role="status">{text('numberSkipped', { count: preview.numberSkipped })}</p>}
                        {!preview.count && <p role="status">{text('noChanges')}</p>}
                        <h3>{text('samples')}</h3>
                        <div className="comic-tag-samples">{preview.samples.map(sample => <article key={sample.path}>
                            <strong className="comic-tag-path">{sample.path}</strong>
                            {(isAddition ? ['Volume', 'Number', 'Count', 'Genre', 'Tags'] : ['Genre', 'Tags']).filter(key => sample.before[key] !== sample.after[key]).map(key => <div key={key}>
                                <span>{text(key)}</span>
                            <p>{text('before')}: {sample.before[key] || text('removed')}</p>
                            <UiIcon name="ArrowRight" size={16} />
                            <p>{text('after')}: {sample.after[key] || text('removed')}</p>
                            </div>)}
                        </article>)}</div>
                    </section>}
                    {result && <section className="comic-tag-panel" aria-label={text('results')}>
                        <h2>{text('results')}</h2>
                        <p>{text('resultSummary', { saved: result.results.filter(item => item.status === 'saved').length, errors: result.results.filter(item => item.status === 'error').length, remaining: result.remaining })}</p>
                        {result.stopped && <p className="comic-tag-error">{text('stopped')}</p>}
                        {result.cancelled && <p>{text('cancelledSummary')}</p>}
                        <p>{text('rescan')}</p>
                        <ul className="comic-tag-results">{result.results.slice(resultPage * pageSize, (resultPage + 1) * pageSize).map(item => <li key={item.path}>
                            <strong className="comic-tag-path">{item.path}</strong><p>{item.status === 'saved' ? text('saved') : cleanupError(item.code, text, item)}</p>
                            {item.status === 'error' && item.stage && <p>{text('failedStage', { stage: text(item.stage) })}</p>}
                            {item.backup === false && <p>{text('noBackup')}</p>}
                            {item.warning && <p className="comic-tag-error">{cleanupError(item.warning, text)}</p>}
                            {item.recoveryRequired && <p className="comic-tag-error">{text('recoveryRequired')}</p>}
                            {item.journalPath && <button onClick={() => window.electronAPI.showInFolder(item.journalPath)}>{text('showJournal')}</button>}
                            {item.backupPath && <><p>{text('backupPath')}: <span className="comic-tag-path">{item.backupPath}</span></p>
                                <button onClick={() => window.electronAPI.showInFolder(item.backupPath)}>{text('showBackup')}</button></>}
                        </li>)}</ul>
                        <Pagination page={resultPage} count={result.results.length} onChange={setResultPage} disabled={busy} text={text} />
                    </section>}
                </main>
                {preview && <footer className="comic-tag-bottom-bar">
                    <button className="comic-tag-apply" disabled={busy || !preview.count} onClick={execute}>
                        <FaIcon name="floppy" />{text(preview.backup === false ? 'applyWithoutBackup' : 'apply')}
                    </button>
                </footer>}
            </div>
        </div>
        {dragging && <FileDropHoverOverlay dropMode={dropMode} t={t} />}
    </section>;
}
