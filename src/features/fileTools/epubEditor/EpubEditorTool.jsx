import { useGuideGuard } from '../../../hooks/useGuideGuard';
import React, { useCallback, useEffect, useMemo, useRef, useState, lazy, Suspense } from 'react';
import { SmoothCoverImage } from '../../../components/SmoothCoverImage';
import { createPortal } from 'react-dom';
import { EditorContent, useEditor } from '@tiptap/react';
import { EditorState, Selection } from '@tiptap/pm/state';
import { closeHistory } from '@tiptap/pm/history';
import { FaIcon } from '../../../components/FaIcon';
import { getCurrentLanguage } from '../../../utils/i18n';
import { isFilePathDrag, droppedPathsFromDataTransfer } from '../../../appShell';
import { createChapter, duplicateChapter, newId, paragraph, createProjectValidator, inspectProject, textContent, chapterXhtml, chapterBodyTitle, safeLink, walkDocument } from '../../../../electron/epubEditor/model';
import { editorExtensions } from './extensions';
import SearchPanel from './SearchPanel';
import { SearchHighlights, configureEditorSearch } from './search';
import { editorText as l } from './labels';
import Inspector from './Inspector';
import FeatureToolbar, { ShortcutHelp } from './FeatureToolbar';
import ContextToolbar from './ContextToolbar';
import ElementDragHandle from './ElementDragHandle';
import EditorIcon from './EditorIcon';
import EditorDialog from './EditorDialog';
import TextColorDialog from './TextColorDialog';
import CharacterDialog from './CharacterDialog';
import QuoteContextMenu from './QuoteContextMenu';
import { QUOTE_CHARACTERS, QUOTE_PAIRS, insertQuote, insertQuotePair, wrapWithQuotes } from './quotes';
import MediaDialog from './MediaDialog';
import DividerDialog from './DividerDialog';
import ContentTemplates from './ContentTemplates';
import ParagraphFormatsDialog from './ParagraphFormatsDialog';
import { applyParagraphFormat, paragraphFormatFromSelection, selectedParagraphFormat } from './paragraphFormats';
import { templateInsertionTransaction } from './templateInsertion';
import { authoringCss, parseMediaUrl } from '../../../../electron/epubEditor/authoring';
import { dividerCss } from '../../../../electron/epubEditor/dividers';
import { clearAuthorFormatting, toggleScript } from './richFormatting';
import { normalizePastedColor } from './textColors';
import TextImportDialog from './TextImportDialog';
import MergeChaptersDialog from './MergeChaptersDialog';
import BlankLinesDialog from './BlankLinesDialog';
import { applyBlankLineUpdates } from './blankLines';
import { createRecoverySync } from './recoverySync';
import { splitProjectChapter, importTextChapters, mergeProjectChapters, contentHistoryEntry, restoredChapters } from './chapterOperations';
import { TablePicker, TableRangeDialog, tableCommands } from './TableTools';
import { shortcuts, shortcutLabel, matchesShortcut } from './shortcuts';
import { ASSET_DRAG, readAssetDrag, assetDropTransaction } from './assetDrop';
import useChapterScroll from './useChapterScroll';
import useChapterDrag from './useChapterDrag';
import { CHAPTER_DRAG } from './chapterDrag';
import useEditorZoom from './useEditorZoom';
import { ZOOM_PRESETS } from './editorZoom';
import useWorkspacePanels from './useWorkspacePanels';
import useAssetDropIndicator from './useAssetDropIndicator';
import PreviewViewport, { PreviewDeviceToolbar } from './PreviewViewport.jsx';
import { attachPreviewAudio } from './previewAudio';
import RecentProjects from './RecentProjects';
import EditorStart from './EditorStart';
import ProjectChecks from './ProjectChecks';
import AssetPreviewDialog from './AssetPreviewDialog';
import ImageAttributesDialog from './ImageAttributesDialog';
import TtsDialog from './TtsDialog';
import AudioRangeDialog from './AudioRangeDialog';
import { audioRangeTransaction, captureAudioRangeSelection } from './audioRanges';
import { ttsAnnotationTransaction, ttsHistoryEntry, restoreTtsSettings } from './ttsEditing';
import './epubEditor.css';
import './workspace.css';
import './dialogs.css';

const SourceWorkspace = lazy(() => import('./SourceWorkspace'));
const ImageEditorDialog = lazy(() => import('./ImageEditorDialog'));

async function request(payload) {
    if (!window.electronAPI?.epubEditor) throw Object.assign(new Error(l('browserOnly')), { code: 'browserOnly' });
    const result = await window.electronAPI.epubEditor(payload);
    if (!result?.ok) throw Object.assign(new Error(result?.error?.message || l('error')), { code: result?.error?.code });
    return result;
}

function IconButton({ icon, label, active, children, ...props }) {
    return <button type="button" className={`ee-icon-button${active ? ' is-active' : ''}`} title={label} aria-label={label} aria-pressed={active == null ? undefined : active} {...props}>{icon ? <FaIcon name={icon} size={14} /> : children}</button>;
}

function Notice({ value, onClose }) {
    return value ? <div className={`ee-notice is-${value.type || 'error'}`} role="status"><span>{value.text}</span><IconButton icon="xmark" label={l('close')} onClick={onClose} /></div> : null;
}

export default function EpubEditorTool({ onBack, showToast, registerBeforeLeave }) {
    const [session, setSession] = useState(null);
    const [recent, setRecent] = useState([]);
    const [busy, setBusy] = useState(false);
    const [notice, setNotice] = useState(null);
    const homeTask = useRef(false);
    const homeOperation = useRef(null);
    const [homeProgress, setHomeProgress] = useState(0);
    const listRequest = useRef(0);
    useEffect(() => window.electronAPI?.onEpubEditorProgress?.(event => {
        if (event.operationId === homeOperation.current) setHomeProgress(event.value);
    }), []);
    useEffect(() => {
        if (!session) return registerBeforeLeave?.(async () => !homeTask.current);
    }, [registerBeforeLeave, session]);
    const refresh = useCallback(() => {
        const sequence = ++listRequest.current;
        if (window.electronAPI?.epubEditor) request({ action: 'list' }).then(result => { if (sequence === listRequest.current) setRecent(result.projects); }).catch(error => { if (sequence === listRequest.current) setNotice({ text: l(error.code) }); });
    }, []);
    useEffect(() => { if (!session) refresh(); }, [session, refresh]);
    const open = async payload => {
        if (homeTask.current) return;
        homeTask.current = true;
        listRequest.current += 1;
        setBusy(true);
        setHomeProgress(0);
        homeOperation.current = newId('op');
        setNotice(null);
        try {
            const result = await request({ ...payload, operationId: homeOperation.current, language: getCurrentLanguage() });
            if (!result.canceled) setSession(result);
            else refresh();
        } catch (error) { if (error.code !== 'CANCELED') setNotice({ text: l(error.code) }); refresh(); }
        finally { homeTask.current = false; homeOperation.current = null; setBusy(false); }
    };
    const manageRecovery = async (action, item) => {
        if (homeTask.current) return null;
        homeTask.current = true;
        listRequest.current += 1;
        setBusy(true);
        setNotice(null);
        try {
            const result = await request({ action, id: item.id, language: getCurrentLanguage() });
            setRecent(result.projects);
            setNotice({ type: 'success', text: l(action === 'recoveryDelete' ? 'projectDeleted' : 'projectDuplicated') });
            return result;
        } catch (error) {
            const message = l(error.code);
            setNotice({ text: message });
            if (error.code === 'RECOVERY_MISSING') refresh();
            return { error: message };
        } finally { homeTask.current = false; setBusy(false); }
    };
    const rejectDrop = event => {
        if (event.defaultPrevented || event.dataTransfer.types.includes('application/x-prosemirror')) return;
        if (event.dataTransfer.types.includes(ASSET_DRAG) || event.dataTransfer.types.includes(CHAPTER_DRAG)) return;
        event.preventDefault();
        event.stopPropagation();
        event.dataTransfer.dropEffect = 'none';
        if (event.type === 'drop') setNotice({ text: l('unsupportedDrop') });
    };
    return <section className="epub-editor-tool" onDragOver={rejectDrop} onDrop={rejectDrop}>
        {session ? <Workspace key={session.sessionId} initial={session} onHome={() => setSession(null)} onBack={onBack} showToast={showToast} registerBeforeLeave={registerBeforeLeave} /> : <>
            <header className="ee-welcome-header"><button className="ee-button" disabled={busy} onClick={onBack}><FaIcon name="chevronLeft" />{l('back')}</button><span className="ee-brand"><FaIcon name="bookOpen" />{l('editor')}</span><button className="ee-button" disabled={busy} onClick={() => open({ action: 'open' })}><FaIcon name="folderOpen" />{l('open')}</button></header>
            <Notice value={notice} onClose={() => setNotice(null)} />
            <div className="ee-welcome-scroll">
                <EditorStart latest={recent[0]} busy={busy} open={open} />
                {busy && <div role="status" className="ee-loading">{l('working')}{homeProgress > 0 && ` ${homeProgress}%`}{homeOperation.current && homeProgress > 0 && homeProgress < 100 && <button className="ee-button" onClick={() => request({ action: 'cancel', operationId: homeOperation.current }).catch(error => setNotice({ text: l(error.code) }))}>{l('cancel')}</button>}</div>}
                <RecentProjects projects={recent} busy={busy} onOpen={id => open({ action: 'restore', id })} onManage={manageRecovery} />
                <p className="ee-local"><FaIcon name="desktop" />{l('local')}</p>
            </div>
        </>}
    </section>;
}

function Workspace({ initial, ...props }) {
    const urls = useRef({});
    const [ready, setReady] = useState(false);
    const [error, setError] = useState(null);
    const loadAsset = useCallback(async asset => {
        const result = await request({ action: 'asset', sessionId: initial.sessionId, assetId: asset.id });
        const url = URL.createObjectURL(new Blob([result.data], { type: result.mime }));
        urls.current[asset.id] = url;
        return url;
    }, [initial.sessionId]);
    useEffect(() => {
        let disposed = false;
        (async () => {
            try {
                for (const asset of initial.project.assets) {
                    if (disposed) return;
                    const url = await loadAsset(asset);
                    if (disposed) { URL.revokeObjectURL(url); return; }
                }
                if (!disposed) setReady(true);
            } catch (e) { if (!disposed) setError(l(e.code)); }
        })();
        return () => { disposed = true; for (const url of Object.values(urls.current)) URL.revokeObjectURL(url); };
    }, [initial, loadAsset]);
    if (!ready) return <div className="ee-loading" role="status">{error || l('working')}{error && <button className="ee-button" onClick={async () => { await request({ action: 'close', sessionId: initial.sessionId }); props.onHome(); }}>{l('leave')}</button>}</div>;
    return <Studio initial={initial} assetUrls={urls} loadAsset={loadAsset} {...props} />;
}

function Studio({ initial, assetUrls, loadAsset, onHome, onBack, showToast, registerBeforeLeave }) {
    const [project, setProject] = useState(initial.project);
    const projectRef = useRef(project);
    const validateEditingProject = useMemo(() => {
        const validate = createProjectValidator();
        validate(initial.project);
        return validate;
    }, [initial.project]);
    const syncRecovery = useMemo(() => createRecoverySync(initial.project, payload => request({ action: 'recover', sessionId: initial.sessionId, ...payload })), [initial.project, initial.sessionId]);
    const [chapterId, setChapterId] = useState(project.chapters[0].id);
    const chapterRef = useRef(chapterId);
    const [mode, setMode] = useState('edit');
    const [sourceTab, setSourceTab] = useState('source');
    const [dialog, setDialog] = useState(initial.importWarnings ? 'epubImport' : null);
    const [imageEditTarget, setImageEditTarget] = useState(null);
    const [paragraphFormats, setParagraphFormats] = useState([]);
    const [paragraphFormatSeed, setParagraphFormatSeed] = useState(null);
    const [footnoteText, setFootnoteText] = useState('');
    const [leftTab, setLeftTab] = useState('chapters');
    const [rightTab, setRightTab] = useState('properties');
    const { workspaceRef, compact, focusMode, setFocusMode, showStructure, setShowStructure, showInspector, setShowInspector } = useWorkspacePanels();
    const [chapterQuery, setChapterQuery] = useState('');
    const [assetQuery, setAssetQuery] = useState('');
    const [assetKind, setAssetKind] = useState('all');
    const [previewAssetId, setPreviewAssetId] = useState(null);
    const previewAsset = previewAssetId && project.assets.find(asset => asset.id === previewAssetId);
    const [compareSource, setCompareSource] = useState(true);
    const [viewport, setViewport] = useState({ id: 'responsive', width: 768, height: 1024 });
    const [previewZoom, setPreviewZoom] = useState('fit');
    const [previewScale, setPreviewScale] = useState(1);
    const [previewTheme, setPreviewTheme] = useState('light');
    const [zoom, setZoom] = useState(100);
    const [dirty, setDirty] = useState(false);
    const [recoveryRevision, setRecoveryRevision] = useState(project.revision);
    const recoveryRef = useRef(project.revision);
    const [savedRevision, setSavedRevision] = useState(initial.savedRevision);
    useGuideGuard(() => dirty || project.revision !== savedRevision);
    const [busy, setBusy] = useState(null);
    const busyRef = useRef(null);
    const [progress, setProgress] = useState(0);
    const [notice, setNotice] = useState(null);
    const [importResult, setImportResult] = useState(null);
    const [dropTarget, setDropTarget] = useState(null);
    const pendingDrop = useRef(null);
    const draggedAsset = useRef(null);
    const textTarget = useRef(null);
    const [issues, setIssues] = useState(null);
    const [exportedPath, setExportedPath] = useState(null);
    const [searchOpen, setSearchOpen] = useState(false);
    const [searchScope, setSearchScope] = useState('chapter');
    const [query, setQuery] = useState('');
    const [replacement, setReplacement] = useState('');
    const [linkOpen, setLinkOpen] = useState(false);
    const [linkValue, setLinkValue] = useState('https://');
    const [, setSelectionTick] = useState(0);
    const [, setHistoryTick] = useState(0);
    const editorRef = useRef(null);
    const pendingRef = useRef(false);
    const commitTimer = useRef(null);
    const states = useRef(new Map());
    const chapterSelection = useRef(0);
    const characterCounts = useRef(new WeakMap());
    const codeStates = useRef(new Map());
    const history = useRef({ undo: [], redo: [] });
    const stageRef = useRef(null);
    const contextToolbarRef = useRef(null);
    const previewAnchor = useRef(null);
    const previewAudioCleanup = useRef(null);
    const operationRef = useRef(null);
    const taskRef = useRef(Promise.resolve());
    const chapter = project.chapters.find(item => item.id === chapterId) || project.chapters[0];
    const chapterIndex = project.chapters.findIndex(item => item.id === chapter.id);
    const chapterCharacters = content => {
        if (!characterCounts.current.has(content)) characterCounts.current.set(content, textContent(content).length);
        return characterCounts.current.get(content);
    };
    const report = useCallback(error => { if (error.code !== 'CANCELED') setNotice({ text: l(error.code) }); }, []);
    useEffect(() => {
        let active = true;
        request({ action: 'paragraphFormatList' }).then(result => { if (active) setParagraphFormats(result.formats); }).catch(error => { if (active) report(error); });
        return () => { active = false; };
    }, [report]);
    const install = useCallback(next => {
        projectRef.current = next;
        setProject(next);
        setIssues(null);
        setExportedPath(null);
    }, []);
    const commitEditor = useCallback(() => {
        clearTimeout(commitTimer.current);
        const currentEditor = editorRef.current;
        if (!pendingRef.current || !currentEditor || currentEditor.isDestroyed) return projectRef.current;
        if (currentEditor.view.composing) {
            commitTimer.current = setTimeout(commitEditor, 100);
            return projectRef.current;
        }
        pendingRef.current = false;
        setDirty(false);
        const current = projectRef.current;
        const content = currentEditor.getJSON();
        const next = { ...current, revision: current.revision + 1, chapters: current.chapters.map(item => item.id === chapterRef.current ? { ...item, content } : item) };
        install(next);
        return next;
    }, [install]);
    const flush = useCallback(async () => {
        // Let the editor observe the last DOM mutation before taking a save or navigation snapshot.
        await Promise.resolve();
        const currentEditor = editorRef.current;
        while (currentEditor && !currentEditor.isDestroyed && currentEditor.view.composing) await new Promise(resolve => setTimeout(resolve, 30));
        return commitEditor();
    }, [commitEditor]);
    const extensions = useMemo(() => [...editorExtensions(id => assetUrls.current[id]), SearchHighlights], [assetUrls]);
    const editor = useEditor({
        extensions, content: project.chapters[0].content,
        immediatelyRender: true,
        onUpdate: () => {
            pendingRef.current = true;
            setDirty(true);
            clearTimeout(commitTimer.current);
            commitTimer.current = setTimeout(commitEditor, 350);
        },
        onSelectionUpdate: () => setSelectionTick(value => value + 1),
        onTransaction: ({ transaction }) => {
            if (pendingDrop.current?.chapterId === chapterRef.current) pendingDrop.current.position = transaction.mapping.map(pendingDrop.current.position, 1);
            setSelectionTick(value => value + 1);
        },
        editorProps: {
            attributes: { role: 'textbox', 'aria-multiline': 'true', 'aria-label': l('manuscript'), spellcheck: 'false' },
            transformPastedHTML: html => {
                const document = new DOMParser().parseFromString(html, 'text/html');
                document.querySelectorAll('script,style,iframe,object,embed').forEach(node => node.remove());
                document.querySelectorAll('*').forEach(node => {
                    const color = normalizePastedColor(node.style.color);
                    const background = normalizePastedColor(node.style.backgroundColor);
                    node.removeAttribute('style');
                    const colors = [color && `color:${color}`, background && `background-color:${background}`].filter(Boolean).join(';');
                    if (colors) node.setAttribute('style', colors);
                    for (const attr of Array.from(node.attributes)) if (attr.name.startsWith('on')) node.removeAttribute(attr.name);
                    if (node.tagName === 'A' && !safeLink(node.getAttribute('href') || '')) node.removeAttribute('href');
                });
                return document.body.innerHTML;
            },
        },
    }, []);
    editorRef.current = editor;
    const assetDrop = useAssetDropIndicator({ editor, stageRef, chapterId, mode, disabled: !!busy || !!dialog || mode !== 'edit' });
    useEffect(() => {
        if (!searchOpen || mode !== 'edit') configureEditorSearch(editor, '');
    }, [editor, chapterId, searchOpen, mode]);
    const recover = useCallback(async () => {
        const snapshot = await flush();
        const result = await syncRecovery(snapshot);
        recoveryRef.current = Math.max(recoveryRef.current, result.revision);
        setRecoveryRevision(recoveryRef.current);
        return snapshot;
    }, [flush, syncRecovery]);
    useEffect(() => registerBeforeLeave?.(async () => {
        try {
            await taskRef.current;
            await recover();
            await request({ action: 'close', sessionId: initial.sessionId });
            return true;
        } catch (error) { report(error); return false; }
    }), [registerBeforeLeave, recover, initial.sessionId, report]);
    useEffect(() => {
        if (project.revision <= recoveryRef.current && !dirty) return undefined;
        const timer = setTimeout(() => { recover().catch(report); }, 900);
        return () => clearTimeout(timer);
    }, [project.revision, dirty, recover, report]);
    useEffect(() => () => clearTimeout(commitTimer.current), []);
    useEffect(() => window.electronAPI?.onEpubEditorProgress?.(event => {
        if (event.operationId === operationRef.current) setProgress(event.value);
    }), []);
    useEffect(() => {
        const beforeUnload = event => {
            if (pendingRef.current || projectRef.current.revision > recoveryRef.current || busyRef.current) {
                event.preventDefault();
                event.returnValue = '';
            }
        };
        window.addEventListener('beforeunload', beforeUnload);
        const unsubscribe = window.electronAPI?.onEpubEditorFlush?.(async () => {
            try {
                await taskRef.current;
                await recover();
                await request({ action: 'finishUnload' });
            } catch (error) { report(error); }
        });
        return () => { window.removeEventListener('beforeunload', beforeUnload); unsubscribe?.(); };
    }, [recover, report]);
    useEffect(() => { stageRef.current?.querySelectorAll('.ee-paper audio').forEach(audio => audio.pause()); editor?.emit('mediaPlaybackStop'); }, [mode, chapterId]);
    useEffect(() => () => { previewAudioCleanup.current?.(); previewAudioCleanup.current = null; }, [mode, chapterId]);
    useEffect(() => { editor?.setEditable(!busy && mode === 'edit', false); }, [editor, busy, mode]);
    useEffect(() => {
        const reset = () => { setDropTarget(null); draggedAsset.current = null; };
        for (const name of ['dragend', 'drop', 'blur']) window.addEventListener(name, reset);
        return () => { for (const name of ['dragend', 'drop', 'blur']) window.removeEventListener(name, reset); };
    }, []);
    const update = useCallback(fn => {
        const current = commitEditor();
        install({ ...fn(current), revision: current.revision + 1 });
    }, [commitEditor, install]);
    const selectChapter = async (id, edge) => {
        const selection = ++chapterSelection.current;
        await flush();
        if (!editor || editor.isDestroyed || selection !== chapterSelection.current || id === chapterRef.current) return;
        const next = projectRef.current.chapters.find(item => item.id === id);
        if (!next) return;
        states.current.set(chapterRef.current, { state: editor.state, ...chapterScroll.capture() });
        const cached = states.current.get(id);
        let state = cached?.state || EditorState.create({ schema: editor.schema, doc: editor.schema.nodeFromJSON(next.content), plugins: editor.state.plugins });
        if (edge) state = state.apply(state.tr.setSelection(edge === 'end' ? Selection.atEnd(state.doc) : Selection.atStart(state.doc)).setMeta('addToHistory', false));
        chapterScroll.enter({ id, edge, scroll: cached?.scroll, previewScroll: cached?.previewScroll, previewCanvasScroll: cached?.previewCanvasScroll, previewCanvasLeft: cached?.previewCanvasLeft });
        editor.view.updateState(state);
        chapterRef.current = id;
        setChapterId(id);
        setSelectionTick(value => value + 1);
    };
    const navigateChapter = async direction => {
        if (busyRef.current || dialog || dropTarget || editor?.view.composing) return;
        const chapters = projectRef.current.chapters;
        const next = chapters[chapters.findIndex(item => item.id === chapterRef.current) + direction];
        if (next) {
            try { await selectChapter(next.id, direction > 0 ? 'start' : 'end'); }
            catch (error) { report(error); }
        }
    };
    const editorZoom = useEditorZoom({ stageRef, chapterId, mode, zoom: mode === 'preview' ? previewZoom === 'fit' ? previewScale * 100 : previewZoom : zoom, setZoom: mode === 'preview' ? setPreviewZoom : setZoom, minimum: mode === 'preview' ? 5 : 50, disabled: !!busy || !!dialog || !!dropTarget });
    const chapterScroll = useChapterScroll({ stageRef, editor, chapterId, mode, disabled: !!busy || !!dialog || !!dropTarget, onNavigate: navigateChapter, onZoom: editorZoom.onWheel });
    const changeStructure = async fn => {
        await flush();
        const current = projectRef.current;
        const chapters = fn(current.chapters);
        if (chapters === current.chapters) return;
        history.current.undo.push(current.chapters);
        if (history.current.undo.length > 30) history.current.undo.shift();
        history.current.redo = [];
        install({ ...current, chapters, revision: current.revision + 1 });
        setHistoryTick(value => value + 1);
        if (!chapters.some(item => item.id === chapterRef.current)) await selectChapter(chapters[0].id);
    };
    const chapterDrag = useChapterDrag({ disabled: !!busy || !!dialog || leftTab !== 'chapters' || !showStructure || !!chapterQuery.trim(), onMove: fn => { void changeStructure(fn).catch(report); } });
    const captureStates = () => new Map(states.current).set(chapterRef.current, { state: editor.state, scroll: stageRef.current?.scrollTop || 0 });
    const activateContent = (chapters, selectedId, affectedIds, savedStates) => {
        clearTimeout(commitTimer.current);
        pendingRef.current = false;
        setDirty(false);
        // History entries retain these maps, including each chapter's typing history.
        states.current = new Map(states.current);
        for (const id of affectedIds) {
            states.current.delete(id);
            codeStates.current.delete(`chapterCss-${id}`);
            const cached = savedStates?.get(id);
            const item = chapters.find(value => value.id === id);
            if (cached && item && cached.state.doc.eq(editor.schema.nodeFromJSON(item.content))) states.current.set(id, cached);
        }
        const target = chapters.find(item => item.id === selectedId) || chapters[0];
        const cached = states.current.get(target.id);
        editor.view.updateState(cached?.state || EditorState.create({ schema: editor.schema, doc: editor.schema.nodeFromJSON(target.content), plugins: editor.state.plugins }));
        chapterRef.current = target.id;
        setChapterId(target.id);
        setSelectionTick(value => value + 1);
        requestAnimationFrame(() => { if (stageRef.current) stageRef.current.scrollTop = cached?.scroll || 0; editor.view.focus(); });
    };
    const applyContentStructure = (result, { preserveWorkspace = false, operation } = {}) => {
        const current = projectRef.current;
        const existing = new Set(current.chapters);
        const chapters = result.chapters.map(item => existing.has(item) ? item : { ...item, content: editor.schema.nodeFromJSON(item.content).toJSON() });
        const next = { ...current, chapters, revision: current.revision + 1 };
        validateEditingProject(next);
        const savedStates = captureStates();
        const entry = contentHistoryEntry(current.chapters, chapters, chapterRef.current, savedStates);
        if (operation) entry.operation = operation;
        history.current.undo.push(entry);
        if (history.current.undo.length > 30) history.current.undo.shift();
        history.current.redo = [];
        states.current = savedStates;
        install(next);
        activateContent(chapters, result.selectedId, entry.ids);
        setHistoryTick(value => value + 1);
        if (!preserveWorkspace) {
            setMode('edit');
            setLeftTab('chapters');
            setChapterQuery('');
            setShowStructure(true);
        }
    };
    const restoreStructure = async direction => {
        try {
            await flush();
            const from = history.current[direction];
            if (!from.length) return;
            const current = projectRef.current;
            const entry = from.at(-1);
            const chapters = restoredChapters(current.chapters, entry);
            const restored = restoreTtsSettings({ ...current, chapters }, entry);
            setNotice(null);
            const atomic = !Array.isArray(entry);
            const savedStates = captureStates();
            const inverse = entry.ttsSnapshot ? ttsHistoryEntry(current, restored, chapterRef.current, savedStates) : atomic ? contentHistoryEntry(current.chapters, chapters, chapterRef.current, savedStates) : current.chapters;
            if (entry.operation) inverse.operation = entry.operation;
            history.current[direction === 'undo' ? 'redo' : 'undo'].push(inverse);
            from.pop();
            install({ ...restored, revision: current.revision + 1 });
            setHistoryTick(value => value + 1);
            if (atomic) {
                states.current = savedStates;
                activateContent(chapters, entry.focusId, entry.ids, entry.editorStates);
                if (['removeBlankLines', 'replaceBookSearch'].includes(entry.operation)) editor.view.dispatch(closeHistory(editor.state.tr).setMeta('addToHistory', false));
            } else if (!chapters.some(item => item.id === chapterRef.current)) await selectChapter(chapters[0].id);
        } catch (error) { report(error); }
    };
    const atomicHistoryAvailable = direction => !!history.current[direction].length && !Array.isArray(history.current[direction].at(-1));
    const restoreEditing = direction => {
        const current = commitEditor();
        const entry = history.current[direction].at(-1);
        if (entry?.ttsSnapshot || ['removeBlankLines', 'replaceBookSearch'].includes(entry?.operation)) {
            let ready = false;
            try {
                const checked = ['removeBlankLines', 'replaceBookSearch'].includes(entry.operation) ? { ...entry, ids: [...new Set([...entry.ids, chapterRef.current])] } : entry;
                restoredChapters(current.chapters, checked);
                restoreTtsSettings(current, entry);
                ready = true;
            } catch {}
            if (ready) return restoreStructure(direction);
        }
        return editor.can()[direction]() ? editor.chain().focus()[direction]().run() : atomicHistoryAvailable(direction) && restoreStructure(direction);
    };
    const applyTtsSettings = async ({ dictionary, annotation }) => {
        await flush();
        const current = projectRef.current;
        const transaction = ttsAnnotationTransaction(editor.state, annotation);
        const content = transaction.doc.toJSON();
        const dictionaryChanged = JSON.stringify(current.tts?.dictionary || []) !== JSON.stringify(dictionary);
        if (!transaction.docChanged && !dictionaryChanged) { setDialog(null); return; }
        const next = {
            ...current,
            tts: { ...current.tts, dictionary },
            chapters: transaction.docChanged ? current.chapters.map(item => item.id === chapterRef.current ? { ...item, content } : item) : current.chapters,
            revision: current.revision + 1,
        };
        validateEditingProject(next);
        const savedStates = captureStates();
        const entry = ttsHistoryEntry(current, next, chapterRef.current, savedStates);
        history.current.undo.push(entry);
        if (history.current.undo.length > 30) history.current.undo.shift();
        history.current.redo = [];
        states.current = savedStates;
        install(next);
        activateContent(next.chapters, chapterRef.current, entry.ids);
        editor.view.dispatch(editor.state.tr.setSelection(Selection.fromJSON(editor.state.doc, transaction.selection.toJSON())).setMeta('addToHistory', false));
        setHistoryTick(value => value + 1);
        setDialog(null);
    };
    const openTextImport = async () => {
        await flush();
        textTarget.current = { chapterId: chapterRef.current, position: editor.state.selection.from };
        setDialog('textImport');
    };
    const openBlankLines = async () => {
        try { await flush(); setDialog('blankLines'); }
        catch (error) { report(error); }
    };
    const applyBlankLines = async (result, revision) => {
        await flush();
        if (projectRef.current.revision !== revision) throw Object.assign(new Error(), { code: 'CHAPTER_HISTORY_CHANGED' });
        if (result.count) {
            applyContentStructure({
                chapters: applyBlankLineUpdates(projectRef.current.chapters, result.updates),
                selectedId: chapterRef.current,
            }, { preserveWorkspace: true, operation: 'removeBlankLines' });
            editor.view.dispatch(closeHistory(editor.state.tr).setMeta('addToHistory', false));
            setNotice({ type: 'success', text: l('blankLinesRemoved').replace('{count}', result.count.toLocaleString()) });
        }
        setDialog(null);
    };
    const applyTextImport = async (document, title, placement) => {
        await flush();
        if (textTarget.current?.chapterId !== chapterRef.current) throw Object.assign(new Error(), { code: 'INVALID_PROJECT' });
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        applyContentStructure(importTextChapters(projectRef.current.chapters, chapterRef.current, editor.state, document, title, placement, textTarget.current.position));
        setDialog(null);
        setNotice({ type: 'success', text: l('textImported') });
    };
    const splitChapter = async () => {
        try {
            await flush();
            applyContentStructure(splitProjectChapter(projectRef.current.chapters, chapterRef.current, editor.state));
            setNotice({ type: 'success', text: l('chapterSplit') });
        } catch (error) { report(error); }
    };
    const openMergeChapters = async () => {
        await flush();
        if (projectRef.current.chapters.length < 2) { setNotice({ text: l('MERGE_RANGE_REQUIRED') }); return; }
        setDialog('mergeChapters');
    };
    const mergeChapters = async (startId, endId, options) => {
        await flush();
        applyContentStructure(mergeProjectChapters(projectRef.current.chapters, startId, endId, options));
        setDialog(null);
        setNotice({ type: 'success', text: l('chaptersMerged') });
    };
    const runTask = (name, fn) => {
        if (busyRef.current) return Promise.resolve();
        busyRef.current = name;
        setBusy(name);
        setProgress(0);
        setNotice(null);
        operationRef.current = newId('op');
        const task = (async () => {
            try { await fn(operationRef.current); } catch (error) { report(error); }
            finally { busyRef.current = null; setBusy(null); operationRef.current = null; }
        })();
        taskRef.current = task;
        return task;
    };
    const replaceBookSearch = calculate => runTask('replaceBookSearch', async () => {
        const snapshot = await flush();
        const result = await calculate(snapshot.chapters);
        await flush();
        if (projectRef.current.revision !== snapshot.revision) throw Object.assign(new Error(), { code: 'CHAPTER_HISTORY_CHANGED' });
        if (result.count) {
            const updates = new Map(result.updates.map(item => [item.id, item.content]));
            applyContentStructure({
                chapters: snapshot.chapters.map(item => updates.has(item.id) ? { ...item, content: updates.get(item.id) } : item),
                selectedId: chapterRef.current,
            }, { preserveWorkspace: true, operation: 'replaceBookSearch' });
            editor.view.dispatch(closeHistory(editor.state.tr).setMeta('addToHistory', false));
        }
        setNotice({ type: 'success', text: l('searchBookReplaced').replace('{count}', result.count.toLocaleString()).replace('{chapters}', result.updates.length.toLocaleString()) });
    });
    const save = (saveAs = false) => runTask('save', async operationId => {
        const snapshot = await flush();
        const result = await syncRecovery.save(snapshot, () => request({ action: 'save', sessionId: initial.sessionId, project: snapshot, saveAs, operationId }));
        if (!result.canceled) {
            setSavedRevision(result.revision);
            if (!result.recoveryWarning) { recoveryRef.current = result.revision; setRecoveryRevision(result.revision); }
            setNotice({ type: 'success', text: l('savedToast') });
            showToast?.(l('savedToast'), 'success');
        }
    });
    const exportBook = () => runTask('export', async operationId => {
        const snapshot = await recover();
        const checks = inspectProject(snapshot);
        setIssues(checks);
        if (checks.some(issue => issue.severity === 'error')) throw Object.assign(new Error(), { code: 'VALIDATION_FAILED' });
        const result = await request({ action: 'export', sessionId: initial.sessionId, project: snapshot, operationId });
        if (!result.canceled) { setExportedPath(result.filePath); setNotice({ type: 'success', text: l('exportedToast') }); }
    });
    const previewInViewer = () => runTask('previewViewer', async operationId => {
        const snapshot = await recover();
        const checks = inspectProject(snapshot);
        if (checks.some(issue => issue.severity === 'error')) {
            setIssues(checks);
            throw Object.assign(new Error(), { code: 'VALIDATION_FAILED' });
        }
        await request({ action: 'previewViewer', sessionId: initial.sessionId, project: snapshot, operationId });
        setNotice({ type: 'success', text: l('viewerPreviewOpened') });
    });
    const leave = destination => runTask('recover', async () => {
        await recover();
        await request({ action: 'close', sessionId: initial.sessionId });
        destination();
    });
    const addAsset = (kind, asCover = false) => runTask('addAsset', async () => {
        await flush();
        const result = await request({ action: 'addAsset', sessionId: initial.sessionId, kind });
        if (result.canceled) return;
        await loadAsset(result.asset);
        update(current => ({ ...current, assets: [...current.assets, result.asset], ...(asCover ? { cover: { ...current.cover, mode: 'image', assetId: result.asset.id } } : {}) }));
        if (kind === 'image' && !asCover) editor.chain().focus().insertContent({ type: 'image', attrs: { assetId: result.asset.id, width: 100, align: 'center', alt: '' } }).run();
        if (kind === 'audio') editor.chain().focus().insertContent({ type: 'audio', attrs: { assetId: result.asset.id, title: result.asset.name, kind: 'effect', loop: false } }).run();
        setLeftTab('assets');
    });
    const importRangeAudio = async () => {
        await flush();
        const result = await request({ action: 'addAsset', sessionId: initial.sessionId, kind: 'audio' });
        if (result.canceled) return null;
        await loadAsset(result.asset);
        update(current => ({ ...current, assets: [...current.assets, result.asset] }));
        return result.asset;
    };
    const applyAudioRange = async (snapshot, settings, source) => {
        await flush();
        editor.view.dispatch(audioRangeTransaction(editor.state, snapshot, settings, source));
        editor.view.focus();
        setDialog(null);
    };
    const openAudioRange = () => { commitEditor(); setDialog('audioRange'); };
    const unlinkAudioRange = () => {
        const snapshot = captureAudioRangeSelection(editor.state);
        if (snapshot.existing) void applyAudioRange(snapshot, null).catch(report);
    };
    const openImageEditor = () => {
        if (!editor.isActive('image')) return;
        const image = editor.getAttributes('image');
        setImageEditTarget({ nodeId: image.id, assetId: image.assetId, chapterId: chapterRef.current });
        setDialog('imageEdit');
    };
    const applyEditedImage = async blob => {
        const findTarget = () => {
            let target;
            if (imageEditTarget?.chapterId !== chapterRef.current || editor.isDestroyed) return null;
            editor.state.doc.descendants((node, pos) => { if (node.type.name === 'image' && node.attrs.id === imageEditTarget.nodeId && node.attrs.assetId === imageEditTarget.assetId) target = { node, pos }; });
            return target;
        };
        if (!findTarget()) throw Object.assign(new Error(), { code: 'IMAGE_SELECTION_REQUIRED' });
        await flush();
        const result = await request({ action: 'editImage', sessionId: initial.sessionId, assetId: imageEditTarget.assetId, data: new Uint8Array(await blob.arrayBuffer()) });
        await loadAsset(result.asset);
        const target = findTarget();
        if (!target) throw Object.assign(new Error(), { code: 'IMAGE_SELECTION_REQUIRED' });
        update(current => ({ ...current, assets: [...current.assets, result.asset] }));
        editor.view.dispatch(closeHistory(editor.state.tr).setNodeMarkup(target.pos, undefined, { ...target.node.attrs, assetId: result.asset.id }));
        editor.view.dispatch(closeHistory(editor.state.tr));
        editor.commands.focus();
    };
    const insertDroppedAssets = (assets, target) => {
        if (!target || target.chapterId !== chapterRef.current || editor.isDestroyed) return;
        const transaction = assetDropTransaction(editor.state, assets, target.position);
        if (transaction) { editor.view.dispatch(transaction); editor.view.focus(); }
    };
    const importAssets = (source, target) => runTask('importAssets', async () => {
        pendingDrop.current = target;
        try {
            await flush();
            const result = await request({ ...source, sessionId: initial.sessionId });
            if (result.canceled) return;
            if (result.assets.length) {
                update(current => ({ ...current, assets: [...current.assets, ...result.assets] }));
                setAssetQuery('');
                setAssetKind('all');
            }
            const loaded = [];
            for (const asset of result.assets) {
                try { await loadAsset(asset); loaded.push(asset); }
                catch (error) { result.rejected.push({ name: asset.name, code: error.code || 'FILE_FAILED' }); }
            }
            insertDroppedAssets(loaded, pendingDrop.current);
            setLeftTab('assets');
            setShowStructure(true);
            setImportResult(result);
            await recover();
        } finally { pendingDrop.current = null; }
    });
    const isBodyDrop = event => mode === 'edit' && !!event.target.closest?.('.ee-stage') && !event.target.closest?.('input, textarea, button, .ee-footnotes, .ee-paper-label');
    const handleAssetDragOver = event => {
        const internal = event.dataTransfer.types.includes(ASSET_DRAG);
        if (!internal && !isFilePathDrag(event.dataTransfer)) {
            if (editor.view.dragging || event.dataTransfer.types.includes(CHAPTER_DRAG)) event.stopPropagation();
            return;
        }
        event.preventDefault();
        event.stopPropagation();
        const target = isBodyDrop(event) ? 'body' : 'assets';
        const asset = internal ? draggedAsset.current || readAssetDrag(event.dataTransfer, initial.sessionId, projectRef.current.assets) : null;
        const allowed = !busyRef.current && !dialog && (!internal || target === 'body' && !!asset);
        const position = allowed && target === 'body' ? assetDrop.show({ left: event.clientX, top: event.clientY }) : null;
        const accepted = allowed && (target !== 'body' || !!position);
        if (!accepted || target !== 'body') assetDrop.clear();
        event.dataTransfer.dropEffect = accepted ? 'copy' : 'none';
        setDropTarget(accepted ? target : null);
    };
    const captureAssetDragOver = event => {
        if (dialog === 'textImport' && event.target.closest?.('.ee-text-import')) return;
        if (event.dataTransfer.types.includes(ASSET_DRAG) || isFilePathDrag(event.dataTransfer)) handleAssetDragOver(event);
    };
    const handleAssetDrop = event => {
        if (dialog === 'textImport' && event.target.closest?.('.ee-text-import')) return;
        const internal = event.dataTransfer.types.includes(ASSET_DRAG);
        if (!internal && !isFilePathDrag(event.dataTransfer)) return;
        event.preventDefault();
        event.stopPropagation();
        setDropTarget(null);
        assetDrop.clear();
        draggedAsset.current = null;
        if (busyRef.current || dialog) return;
        const position = isBodyDrop(event) ? assetDrop.locate({ left: event.clientX, top: event.clientY }) : null;
        const target = position ? { chapterId: chapterRef.current, position: position.position } : null;
        if (internal) {
            const asset = readAssetDrag(event.dataTransfer, initial.sessionId, projectRef.current.assets);
            if (asset) insertDroppedAssets([asset], target);
            else setNotice({ text: l('ASSET_MISSING') });
        } else {
            const paths = droppedPathsFromDataTransfer(event.dataTransfer);
            if (!paths.length) { setNotice({ text: l('INVALID_ASSET_PATH') }); return; }
            void importAssets({ action: 'importAssets', paths }, target);
        }
    };
    const switchMode = async next => { await flush(); setMode(next); };
    const checkBook = async () => { const snapshot = await flush(); setIssues(inspectProject(snapshot)); };
    const openFootnote = () => { setFootnoteText(editor.getAttributes('footnote').text || ''); setDialog('footnote'); };
    const editAction = fn => () => { setMode('edit'); fn(); };
    const openElementProperties = () => {
        setShowInspector(true);
        setRightTab('properties');
        requestAnimationFrame(() => {
            const panel = stageRef.current?.closest('.ee-workspace')?.querySelector('.ee-inspector .ee-panel-body');
            if (!panel) return;
            panel.scrollTop = 0;
            const target = panel.querySelector('[data-element-properties]');
            target?.focus({ preventScroll: true });
            target?.scrollIntoView({ block: 'nearest' });
        });
    };
    const focusTextFormatting = () => {
        if (compact) setShowInspector(false);
        requestAnimationFrame(() => stageRef.current?.closest('.ee-studio')?.querySelector('.ee-font-controls select')?.focus());
    };
    const useParagraphFormat = format => {
        editor.commands.focus();
        const applied = applyParagraphFormat(editor, format);
        if (!applied) setNotice({ text: l('paragraphFormatUnavailable') });
        return applied;
    };
    const actions = {
        save: () => save(), saveAs: () => save(true), export: exportBook, inspect: checkBook,
        undo: () => restoreEditing('undo'),
        redo: () => restoreEditing('redo'),
        importText: openTextImport, splitChapter, mergeChapters: openMergeChapters,
        ...Object.fromEntries(['bold', 'italic', 'underline', 'strike'].map(key => [key, editAction(() => editor.chain().focus().toggleMark(key).run())])),
        ...Object.fromEntries(['superscript', 'subscript'].map(key => [key, editAction(() => { editor.commands.focus(); toggleScript(editor, key); })])),
        color: editAction(() => { if (editor.can().setColor('#000000')) setDialog('textColor'); }),
        textBackground: editAction(() => { if (editor.can().setBackgroundColor('#fff176')) setDialog('textBackground'); }),
        ...Object.fromEntries(['paragraphFormat', 'textStyles', 'highlight'].map(key => [key, editAction(() => { requestAnimationFrame(() => stageRef.current?.closest('.ee-studio')?.querySelector(`[data-editor-menu="${key}"]`)?.click()); })])),
        paragraphFormats: editAction(() => { setParagraphFormatSeed(null); setDialog('paragraphFormats'); }),
        paragraphFormatCreate: editAction(() => { setParagraphFormatSeed(paragraphFormatFromSelection(editor)); setDialog('paragraphFormats'); }),
        specialCharacters: editAction(() => setDialog('characters')), emoji: editAction(() => setDialog('emoji')),
        ...Object.fromEntries(QUOTE_CHARACTERS.map(({ command }) => [command, editAction(() => { editor.commands.focus(); insertQuote(editor, command); })])),
        ...Object.fromEntries(QUOTE_PAIRS.map(({ command }) => [command, editAction(() => { editor.commands.focus(); wrapWithQuotes(editor, command); })])),
        ...Object.fromEntries(QUOTE_PAIRS.map(({ shortcutCommand }) => [shortcutCommand, editAction(() => { editor.commands.focus(); insertQuotePair(editor, shortcutCommand); })])),
        media: editAction(() => setDialog('media')), editMedia: editAction(() => setDialog('media')),
        imageProperties: openElementProperties, audioProperties: openElementProperties, cellProperties: openElementProperties,
        imageAlt: editAction(() => setDialog('imageAlt')), imageSize: editAction(() => setDialog('imageSize')), imageEdit: editAction(openImageEditor),
        openMedia: () => { const media = parseMediaUrl(editor.getAttributes('media').url); if (media) window.electronAPI?.openExternal?.(media.url); },
        paragraph: editAction(() => { if (editor.can().setParagraph()) editor.chain().focus().clearParagraphFormat().setParagraph().run(); }),
        ...Object.fromEntries([1, 2, 3, 4, 5, 6].map(level => [`heading${level}`, editAction(() => { if (editor.can().setHeading({ level })) editor.chain().focus().clearParagraphFormat().setHeading({ level }).run(); })])),
        ...Object.fromEntries(['left', 'center', 'right', 'justify'].map(key => [key, editAction(() => editor.chain().focus().setTextAlign(key).run())])),
        increaseIndent: editAction(() => editor.chain().focus().increaseParagraphIndent().run()),
        decreaseIndent: editAction(() => editor.chain().focus().decreaseParagraphIndent().run()),
        firstLineIndent: editAction(() => editor.chain().focus().setFirstLineIndent(1).run()),
        hangingIndent: editAction(() => editor.chain().focus().setFirstLineIndent(-1).run()),
        noFirstLineIndent: editAction(() => editor.chain().focus().setFirstLineIndent(0).run()),
        inheritFirstLineIndent: editAction(() => editor.chain().focus().setFirstLineIndent(null).run()),
        bulletList: editAction(() => editor.chain().focus().toggleBulletList().run()), orderedList: editAction(() => editor.chain().focus().toggleOrderedList().run()),
        blockquote: editAction(() => editor.chain().focus().toggleBlockquote().run()), codeBlock: editAction(() => editor.chain().focus().toggleCodeBlock().run()),
        reset: editAction(() => { editor.commands.focus(); clearAuthorFormatting(editor); }),
        horizontalRule: editAction(() => setDialog('divider')),
        columns: editAction(() => editor.chain().focus().insertContent({ type: 'columns', content: [1, 2].map(() => ({ type: 'column', content: [paragraph()] })) }).run()),
        addImage: editAction(() => addAsset('image')), addAudio: editAction(() => {
            const snapshot = captureAudioRangeSelection(editor.state);
            if (snapshot.existing || snapshot.text) openAudioRange();
            else addAsset('audio');
        }), addTable: editAction(() => setDialog('table')),
        attachAudio: editAction(openAudioRange), editAudioRange: editAction(openAudioRange), unlinkAudioRange: editAction(unlinkAudioRange),
        templates: editAction(() => { commitEditor(); setDialog('templates'); }),
        tts: editAction(() => { commitEditor(); setDialog('tts'); }),
        removeBlankLines: editAction(openBlankLines),
        footnote: editAction(openFootnote), selectCells: () => { if (editor.isActive('table')) setDialog('range'); },
        ...Object.fromEntries(tableCommands.map(key => [key, () => { if (editor.can()[key]()) editor.chain().focus()[key]().run(); }])),
        link: editAction(() => { if (!linkOpen) editor.commands.scrollIntoView(); setLinkValue(editor.getAttributes('link').href || 'https://'); setLinkOpen(value => !value); }),
        search: editAction(() => {
            if (compact) { setShowStructure(false); setShowInspector(false); }
            if (!searchOpen && !editor.state.selection.empty) {
                const selected = editor.state.doc.textBetween(editor.state.selection.from, editor.state.selection.to, '\n');
                if (selected.length <= 200 && !selected.includes('\n')) setQuery(selected);
            }
            setSearchOpen(true);
            requestAnimationFrame(() => stageRef.current?.closest('.ee-studio')?.querySelector('.ee-search input')?.focus());
        }),
        commonCss: () => { setSourceTab('commonCss'); switchMode('source'); }, chapterCss: () => { setSourceTab('chapterCss'); switchMode('source'); },
        source: () => { setSourceTab('source'); switchMode('source'); }, preview: () => switchMode('preview'), previewViewer: previewInViewer,
        focusMode: () => setFocusMode(value => !value),
        shortcuts: () => setDialog('shortcuts'), toolbar: () => {
            if (!contextToolbarRef.current?.focus()) [...(stageRef.current?.closest('.ee-studio')?.querySelectorAll('.ee-toolbar button:not(:disabled)') || [])].find(button => !button.closest('[hidden], [popover]') && button.getClientRects().length)?.focus();
        },
    };
    useEffect(() => {
        const keydown = event => {
            if (!stageRef.current?.getClientRects().length || event.isComposing || editor?.view.composing || event.getModifierState?.('AltGraph') || busyRef.current || dialog || event.target.closest('dialog, [popover]')) return;
            if (event.key === 'Escape' && event.target.closest('.ee-context-toolbar, .ee-block-trigger')) return;
            if (event.key === 'Escape' && event.target.closest('.tiptap')) { contextToolbarRef.current?.dismiss(); return; }
            if (event.key === 'Escape' && event.target.closest('.ee-toolbar, .ee-table-toolbar, .ee-search')) { setSearchOpen(false); setLinkOpen(false); editor.commands.focus(); return; }
            const command = Object.keys(shortcuts).find(key => matchesShortcut(event, shortcuts[key]));
            if (!command || !actions[command]) return;
            if (command === 'search' && mode === 'source') return;
            const global = ['save', 'saveAs', 'shortcuts', 'toolbar', 'importText', 'mergeChapters', 'previewViewer', 'focusMode', 'search'].includes(command);
            if (!global && (mode !== 'edit' || !event.target.closest('.tiptap, .ee-toolbar, .ee-table-toolbar, .ee-context-toolbar') || event.target.closest('input, textarea, select'))) return;
            event.preventDefault();
            event.stopPropagation();
            actions[command]();
        };
        window.addEventListener('keydown', keydown, true);
        return () => window.removeEventListener('keydown', keydown, true);
    });
    const needsProof = mode === 'preview' || (mode === 'source' && compareSource);
    const previewSource = useMemo(() => {
        if (!needsProof) return '';
        const doc = chapterXhtml(chapter, project, { inlineStyles: true, resolveAsset: asset => assetUrls.current[asset.id] || '' });
        return doc.replace('<head>', '<head><meta http-equiv="Content-Security-Policy" content="default-src \'none\'; img-src blob: data:; font-src blob:; media-src blob:; style-src \'unsafe-inline\';" />');
    }, [chapter, project, assetUrls, needsProof]);
    const insertAsset = asset => {
        setMode('edit');
        if (compact) setShowStructure(false);
        if (asset.kind === 'image') editor.chain().focus().insertContent({ type: 'image', attrs: { assetId: asset.id, width: 100, align: 'center', alt: '' } }).run();
        else if (asset.kind === 'audio') editor.chain().focus().insertContent({ type: 'audio', attrs: { assetId: asset.id, title: asset.name, kind: 'effect', loop: false } }).run();
        else update(current => ({ ...current, style: { ...current.style, font: `font-${asset.id}` } }));
    };
    const showPanel = panel => {
        const left = panel === 'assets';
        if (left) {
            setLeftTab(panel);
            setShowStructure(true);
        } else {
            setRightTab(panel);
            setShowInspector(true);
        }
        requestAnimationFrame(() => {
            const area = left ? '.ee-sidebar' : '.ee-inspector';
            stageRef.current?.closest('.ee-studio')?.querySelector(`${area} [aria-selected="true"]`)?.focus({ preventScroll: true });
        });
    };
    const selectIssue = async issue => {
        try {
            if (issue.chapterId) {
                await selectChapter(issue.chapterId);
                if (chapterRef.current !== issue.chapterId) return;
            }
            if (issue.code.startsWith('CSS_')) {
                setSourceTab(issue.chapterId ? 'chapterCss' : 'commonCss');
                setMode('source');
                return;
            }
            setMode('edit');
            if (issue.code === 'TOC_EMPTY') {
                setLeftTab('chapters');
                setShowStructure(true);
            }
            showPanel(issue.code === 'FONT_MISSING' ? 'styles'
                : issue.chapterId || issue.code === 'TOC_EMPTY' ? 'properties' : 'book');
            if (issue.nodeId) {
                editor.state.doc.descendants((node, pos) => {
                    if (node.attrs.id === issue.nodeId) editor.chain().focus().setNodeSelection(pos).scrollIntoView().run();
                });
            }
        } catch (error) {
            report(error);
        }
    };
    const outline = [];
    const linkTargets = [];
    if (linkOpen) for (const item of project.chapters) {
        linkTargets.push({ href: `epub:${item.id}`, title: item.title });
        walkDocument(item.content, node => {
            if (node.type === 'heading' && node.attrs?.id) linkTargets.push({ href: `epub:${item.id}#${node.attrs.id}`, title: `${item.title} › ${textContent(node) || l('heading')}` });
        });
    }
    editor?.state.doc.descendants((node, position) => {
        if (['heading', 'image', 'table', 'columns', 'audio', 'media', 'footnote'].includes(node.type.name)) outline.push({ node, position });
    });
    const status = dirty || project.revision > recoveryRevision ? 'unsaved' : project.revision === savedRevision ? 'saved' : 'recovered';
    const matchingChapters = useMemo(() => project.chapters.map((item, index) => ({ item, index })).filter(({ item }) => item.title.toLocaleLowerCase().includes(chapterQuery.trim().toLocaleLowerCase())), [project.chapters, chapterQuery]);
    const matchingAssets = useMemo(() => project.assets.filter(asset => (assetKind === 'all' || asset.kind === assetKind) && asset.name.toLocaleLowerCase().includes(assetQuery.trim().toLocaleLowerCase())), [project.assets, assetQuery, assetKind]);
    const s = project.style;
    const paperStyle = { '--book-font': s.font, '--book-size': `${s.fontSize}px`, '--book-line': s.lineHeight, '--book-gap': `${s.paragraphGap}em`, '--book-indent': `${s.indent}em`, '--book-color': s.color, '--book-accent': s.accent, '--book-bg': s.background, '--book-heading': `${s.headingScale}em`, zoom: zoom / 100 };
    if (!editor) return <div className="ee-loading">{l('working')}</div>;
    const linkForm = linkOpen ? <form className="ee-link-form" onSubmit={event => { event.preventDefault(); if (!safeLink(linkValue)) { setNotice({ text: l('INVALID_LINK') }); return; } const chain = editor.chain().focus().extendMarkRange('link'); if (editor.state.selection.empty && !editor.isActive('link')) chain.insertContent({ type: 'text', text: linkTargets.find(item => item.href === linkValue)?.title || linkValue, marks: [{ type: 'link', attrs: { href: linkValue } }] }); else chain.setLink({ href: linkValue }); chain.run(); setLinkOpen(false); }}><input aria-label={l('linkTarget')} placeholder={l('external')} value={linkValue.startsWith('epub:') ? '' : linkValue} onChange={event => setLinkValue(event.target.value)} /><select aria-label={l('internal')} value={linkValue.startsWith('epub:') ? linkValue : ''} onChange={event => setLinkValue(event.target.value)}><option value="">{l('internal')}</option>{linkTargets.map(item => <option key={item.href} value={item.href}>{item.title}</option>)}</select><button className="ee-button" type="submit">{l('apply')}</button><button type="button" className="ee-button" onClick={() => { editor.chain().focus().extendMarkRange('link').unsetLink().run(); setLinkOpen(false); }}>{l('unlink')}</button><IconButton icon="xmark" label={l('close')} onClick={() => { setLinkOpen(false); editor.view.focus(); }} /></form> : null;
    return <div ref={workspaceRef} className={`ee-studio${compact ? ' is-compact' : ''}${focusMode ? ' is-focused' : ''}${dropTarget ? ` is-drop-${dropTarget}` : ''}`} onDragEnterCapture={captureAssetDragOver} onDragOverCapture={captureAssetDragOver} onDragEnter={handleAssetDragOver} onDragOver={handleAssetDragOver} onDragLeave={event => { if (!event.currentTarget.contains(event.relatedTarget)) { setDropTarget(null); assetDrop.clear(); } }} onDropCapture={handleAssetDrop} onDrop={event => { if (event.defaultPrevented) event.stopPropagation(); }}>
        <style>{project.assets.filter(asset => asset.kind === 'font').map(asset => `@font-face{font-family:font-${asset.id};src:url("${assetUrls.current[asset.id]}");}`).join('\n') + authoringCss('.ee-paper .tiptap ') + authoringCss('.ee-format-menu ') + dividerCss('.ee-paper .tiptap ')}</style>
        <header className="ee-header">
            <IconButton icon="chevronLeft" label={l('back')} disabled={!!busy} onClick={() => leave(onBack)} />
            <div className="ee-book-identity"><span className="ee-book-mark"><FaIcon name="bookOpen" size={18} /></span><div><strong title={project.metadata.title}>{project.metadata.title || l('newBook')}</strong><small className={`ee-save-status is-${status}`} title={l(`${status}Hint`)}>{l(status)} · EPUB 3{project.metadata.author && ` · ${project.metadata.author}`}</small></div></div>
            <div className="ee-header-actions"><button className="ee-button" title={shortcutLabel('shortcuts')} onClick={actions.shortcuts}><EditorIcon command="shortcuts" />{l('shortcuts')}</button><button className="ee-button" disabled={!!busy} onClick={() => leave(onHome)}>{l('leave')}</button><button className="ee-button" disabled={!!busy} title={shortcutLabel('save')} onClick={() => save()}><FaIcon name="floppy" />{l('save')}</button><IconButton icon="copy" label={`${l('saveAs')} (${shortcutLabel('saveAs')})`} disabled={!!busy} onClick={() => save(true)} /><button className="ee-button" disabled={!!busy} title={shortcutLabel('inspect')} onClick={checkBook}><FaIcon name="circleCheck" />{l('inspect')}</button><button className="ee-button ee-primary" disabled={!!busy} title={shortcutLabel('export')} onClick={exportBook}><FaIcon name="download" />{l('export')}</button></div>
        </header>
        <Notice value={notice} onClose={() => setNotice(null)} />
        {dialog === 'epubImport' && <EditorDialog title={l('epubImported')} onClose={() => setDialog(null)} footer={<button className="ee-button ee-primary" onClick={() => setDialog(null)}>{l('close')}</button>}>
            <p>{l('epubImportedHint')}</p>
            <p>{l('epubImportedCount').replace('{chapters}', project.chapters.length).replace('{assets}', project.assets.length)}</p>
            {initial.importWarnings.map(item => <details key={item.code}><summary>{l(item.code)} ({item.count})</summary><ul>{item.names.map(name => <li key={name}>{name}</li>)}</ul></details>)}
        </EditorDialog>}
        {importResult && <section className="ee-import-result" role="status"><div className="ee-section-heading"><p>{importResult.assets.length} {l('assetsImported')}</p><IconButton icon="xmark" label={l('close')} onClick={() => setImportResult(null)} /></div>{importResult.rejected.length > 0 && <><p>{l('assetsRejected')}</p><ul>{importResult.rejected.map((item, index) => <li key={index}>{item.name || l('file')} — {l(item.code)}</li>)}</ul></>}</section>}
        <div className="ee-mode-bar" inert={busy ? '' : undefined}>
            <IconButton data-panel-toggle="structure" icon="list" label={l('toggleStructure')} active={showStructure} aria-expanded={showStructure} onClick={() => setShowStructure(!showStructure)} />
            <div className="ee-modes" role="group" aria-label={l('editor')}>
                {['edit', 'source'].map(value => <button key={value} type="button"
                    data-mode={value} aria-pressed={mode === value} onClick={() => switchMode(value)}>
                    <EditorIcon command={value} />{l(value === 'edit' ? 'manuscript' : value)}
                </button>)}
                <div className="ee-panel-links" role="group" aria-label={l('panelLinks')}>
                    {['assets', 'book', 'styles'].map(panel => <button key={panel} type="button"
                        data-panel={panel} aria-expanded={panel === 'assets'
                            ? showStructure && leftTab === panel : showInspector && rightTab === panel}
                        onClick={() => showPanel(panel)}>{l(panel)}</button>)}
                </div>
                <button type="button" data-mode="preview" aria-pressed={mode === 'preview'} onClick={() => switchMode('preview')}>
                    <EditorIcon command="preview" />{l('preview')}
                </button>
                <button type="button" disabled={!!busy} title={`${l('viewerPreviewHint')} (${shortcutLabel('previewViewer')})`}
                    onClick={previewInViewer}><EditorIcon command="previewViewer" />{l('previewViewer')}</button>
            </div>
            {mode === 'edit' && <select className="ee-zoom" aria-label={l('zoom')} title={l('zoomHint')} value={zoom} onChange={event => { chapterScroll.enter(null); editorZoom.change(Number(event.target.value)); }}>{[...new Set([...ZOOM_PRESETS, zoom])].sort((a, b) => a - b).map(value => <option key={value} value={value}>{value}%</option>)}</select>}
            <button type="button" className="ee-focus-toggle ee-button" aria-pressed={focusMode} title={`${l('focusModeHint')} (${shortcutLabel('focusMode')})`} onClick={actions.focusMode}><EditorIcon command={focusMode ? 'exitFocusMode' : 'focusMode'} />{l(focusMode ? 'exitFocusMode' : 'focusMode')}</button>
            <IconButton data-panel-toggle="inspector" icon="sliders" label={l('toggleInspector')} active={showInspector} aria-expanded={showInspector} onClick={() => setShowInspector(!showInspector)} />
        </div>
        {mode === 'edit' && <div className="ee-tool-rack" inert={busy ? '' : undefined}>
            <FeatureToolbar editor={editor} project={project} actions={actions} defaultColor={editor.isActive('heading') ? project.style.accent : project.style.color} canMergeChapters={project.chapters.length > 1} canUndoStructure={atomicHistoryAvailable('undo')} canRedoStructure={atomicHistoryAvailable('redo')} paragraphFormats={paragraphFormats} onApplyParagraphFormat={useParagraphFormat} />
            {searchOpen && <SearchPanel editor={editor} chapters={project.chapters} chapterId={chapterId} scope={searchScope} onScopeChange={setSearchScope} onSelectChapter={async id => { await selectChapter(id); return chapterRef.current === id; }} onReplaceBook={replaceBookSearch} query={query} onQueryChange={setQuery} replacement={replacement} onReplacementChange={setReplacement} disabled={!!busy} onClose={() => setSearchOpen(false)} />}
        </div>}
        <div className={`ee-workspace${showStructure ? '' : ' without-structure'}${showInspector ? '' : ' without-inspector'}`} inert={busy ? '' : undefined}>
            <aside className="ee-sidebar" aria-label={l('chapters')} hidden={!showStructure}><div className="ee-panel-tabs" role="tablist" aria-label={l('chapters')}>{['chapters', 'outline', 'assets'].map(tab => <button key={tab} role="tab" aria-selected={leftTab === tab} onClick={() => setLeftTab(tab)}>{l(tab)}</button>)}{compact && <IconButton icon="xmark" label={l('close')} onClick={() => setShowStructure(false)} />}</div>
                <div className={`ee-panel-body${leftTab === 'chapters' ? ' is-chapters' : ''}`}>
                    {leftTab === 'chapters' && <>
                        <div className="ee-section-heading"><h3>{l('chapters')} <span>{project.chapters.length}</span></h3><IconButton icon="plus" label={l('addChapter')} onClick={async () => { setChapterQuery(''); const item = createChapter(`${l('chapter')} ${project.chapters.length + 1}`); await changeStructure(items => [...items, item]); await selectChapter(item.id); }} /></div>
                        <div className="ee-chapter-import-actions"><button className="ee-button" title={shortcutLabel('importText')} onClick={actions.importText}><EditorIcon command="importText" />{l('importText')}</button><button className="ee-button" title={shortcutLabel('splitChapter')} disabled={mode !== 'edit'} onMouseDown={event => event.preventDefault()} onClick={actions.splitChapter}><EditorIcon command="splitChapter" />{l('splitChapter')}</button><button className="ee-button" title={shortcutLabel('mergeChapters')} disabled={project.chapters.length < 2} onClick={actions.mergeChapters}><EditorIcon command="mergeChapters" />{l('mergeChapters')}</button></div>
                        <div className="ee-panel-search"><input type="search" aria-label={l('chapterSearch')} placeholder={l('chapterSearch')} value={chapterQuery} onChange={event => setChapterQuery(event.target.value)} /><span>{matchingChapters.length} / {project.chapters.length}</span></div>
                        <div className="ee-chapter-list" {...chapterDrag.listProps}>{!matchingChapters.length && <p className="ee-empty-state">{l('chapterNoResults')}</p>}{matchingChapters.map(({ item, index }) => <button key={item.id} {...chapterDrag.rowProps(item.id)} aria-current={chapter.id === item.id ? 'true' : undefined} title={item.title} className={`ee-chapter${chapter.id === item.id ? ' is-active' : ''}${chapterDrag.rowClass(item.id)}`} onClick={() => { selectChapter(item.id); if (compact) setShowStructure(false); }}><span className="ee-chapter-number">{String(index + 1).padStart(2, '0')}</span><span>{item.title || l('chapter')}<small>{chapterCharacters(item.content).toLocaleString()} {l('chars')}</small></span><FaIcon name="gripVertical" size={10} /></button>)}</div>
                        <div className="ee-chapter-actions"><IconButton icon="copy" label={l('duplicate')} onClick={async () => { setChapterQuery(''); await flush(); const original = projectRef.current.chapters.find(item => item.id === chapterRef.current); const copy = duplicateChapter(original); copy.title += ' (2)'; await changeStructure(items => { const next = [...items]; next.splice(items.findIndex(item => item.id === original.id) + 1, 0, copy); return next; }); await selectChapter(copy.id); }} />{[-1, 1].map(direction => <IconButton key={direction} icon={direction < 0 ? 'angleUp' : 'angleDown'} label={l(direction < 0 ? 'moveUp' : 'moveDown')} disabled={project.chapters.findIndex(item => item.id === chapter.id) + direction < 0 || project.chapters.findIndex(item => item.id === chapter.id) + direction >= project.chapters.length} onClick={() => changeStructure(items => { const next = [...items]; const index = next.findIndex(item => item.id === chapter.id); [next[index], next[index + direction]] = [next[index + direction], next[index]]; return next; })} />)}<IconButton icon="trash" label={l('remove')} disabled={project.chapters.length < 2} onClick={() => setDialog('deleteChapter')} /></div>
                        <div className="ee-chapter-actions"><IconButton icon="rotateLeft" label={l('undoBook')} disabled={!history.current.undo.length} onClick={() => restoreStructure('undo')} /><IconButton icon="rotateRight" label={l('redoBook')} disabled={!history.current.redo.length} onClick={() => restoreStructure('redo')} /></div>
                    </>}
                    {leftTab === 'outline' && <><h3>{chapter.title}</h3>{!outline.length && <p className="ee-empty-state">{l('outlineEmpty')}</p>}{outline.map(({ node, position }) => <button className="ee-outline-item" key={position} onClick={() => { setMode('edit'); editor.chain().focus().setNodeSelection(position).scrollIntoView().run(); }}><FaIcon name={node.type.name === 'image' ? 'image' : node.type.name === 'table' ? 'tableCells' : 'layers'} /><span>{node.type.name === 'heading' ? node.textContent || l('heading') : l(node.type.name)}</span></button>)}</>}
                    {leftTab === 'assets' && <>
                        <h3>{l('assets')}</h3>
                        <div className="ee-asset-actions">
                            <button className="ee-button" onClick={() => importAssets({ action: 'addAsset', kind: 'image', multiple: true })}><FaIcon name="image" />{l('importImage')}</button>
                            <button className="ee-button" onClick={() => addAsset('font')}><FaIcon name="file" />{l('addFont')}</button>
                            <button className="ee-button" onClick={actions.addAudio}><EditorIcon command="addAudio" />{l('addAudio')}</button>
                        </div>
                        <div className="ee-asset-drop-zone"><FaIcon name="download" /><span>{l('dropIntoAssets')}</span><small>PNG · JPEG · WebP · MP3 · M4A · TTF · OTF · WOFF · WOFF2</small></div>
                        <p className="ee-muted">{l(project.assets.length ? 'assetHint' : 'noAssets')}</p>
                        {project.assets.length > 0 && <div className="ee-asset-filters"><input type="search" aria-label={l('assetSearch')} placeholder={l('assetSearch')} value={assetQuery} onChange={event => setAssetQuery(event.target.value)} /><select aria-label={l('assetFilter')} value={assetKind} onChange={event => setAssetKind(event.target.value)}>{['all', 'image', 'audio', 'font'].map(kind => <option key={kind} value={kind}>{l(kind === 'all' ? 'chars_all' : kind)}</option>)}</select><small>{matchingAssets.length} / {project.assets.length}</small></div>}
                        {project.assets.length > 0 && !matchingAssets.length && <p className="ee-empty-state">{l('assetNoResults')}</p>}
                        <div className="ee-assets">{matchingAssets.map(asset => <div key={asset.id} className="ee-asset-item">
                            <button
                                aria-label={asset.name}
                                title={asset.kind === 'font' ? asset.name : `${asset.name} · ${l('assetDragHint')}`}
                                draggable={asset.kind === 'image' || asset.kind === 'audio'}
                                onDragStart={event => {
                                    draggedAsset.current = asset;
                                    event.dataTransfer.setData(ASSET_DRAG, JSON.stringify({ sessionId: initial.sessionId, assetId: asset.id }));
                                    event.dataTransfer.effectAllowed = 'copy';
                                }}
                                onClick={() => insertAsset(asset)}
                            >{asset.kind === 'image' ? <SmoothCoverImage draggable={false} src={assetUrls.current[asset.id]} alt="" /> : <strong style={{ fontFamily: `font-${asset.id}` }}>{asset.kind === 'audio' ? <EditorIcon command="addAudio" /> : 'Aa'}</strong>}<span>{asset.name}</span></button>
                            <button type="button" className="ee-preview-asset" title={l('assetPreview')}
                                aria-label={`${l('assetPreview')} · ${asset.name}`}
                                onClick={() => { setPreviewAssetId(asset.id); setDialog('assetPreview'); }}>
                                <FaIcon name="eye" size={12} />
                            </button>
                        </div>)}</div>
                    </>}
                </div>
                <button className="ee-sidebar-book" onClick={() => { setRightTab('book'); setShowInspector(true); }}><FaIcon name="book" />{l('book')}<FaIcon name="chevronRight" size={10} /></button>
            </aside>
            <main className={`ee-main is-${mode}`}>
                {mode === 'preview' && <PreviewDeviceToolbar viewport={viewport} onViewportChange={value => { chapterScroll.enter(null); setViewport(value); }} zoom={previewZoom} scale={previewScale} onZoomChange={value => { chapterScroll.enter(null); if (value === 'fit') setPreviewZoom('fit'); else { setPreviewZoom(value); editorZoom.change(value); } }} theme={previewTheme} onThemeChange={setPreviewTheme} />}
                <div className={`ee-stage${mode === 'source' && compareSource ? ' with-proof' : ''}`} ref={stageRef} onDragLeave={event => { if (!event.currentTarget.contains(event.relatedTarget)) assetDrop.clear(); }}>
                    {mode !== 'source' && (chapterIndex > 0 || mode === 'preview') && <button type="button" className="ee-chapter-boundary is-previous" disabled={chapterIndex === 0} onClick={() => navigateChapter(-1)}><FaIcon name="angleUp" /><span><strong>{l('previousChapter')}{chapterIndex > 0 && ` · ${project.chapters[chapterIndex - 1].title || l('chapter')}`}</strong><small>{l('scrollPreviousChapter')}</small></span></button>}
                    <div className="ee-paper" hidden={mode !== 'edit'} style={paperStyle}>
                        <div className="ee-paper-label">{String(project.chapters.findIndex(item => item.id === chapter.id) + 1).padStart(2, '0')} / {l('chapter')}</div>
                        {!chapterBodyTitle(chapter) && <input className="ee-chapter-title" aria-label={l('chapterTitle')} placeholder={l('chapterTitle')} value={chapter.title} onChange={event => update(current => ({ ...current, chapters: current.chapters.map(item => item.id === chapter.id ? { ...item, title: event.target.value } : item) }))} />}
                        <EditorContent editor={editor} />
                        {outline.some(item => item.node.type.name === 'footnote') && <section className="ee-footnotes"><h3>{l('footnote')}</h3>{outline.filter(item => item.node.type.name === 'footnote').map(({ node, position }, index) => <button key={node.attrs.id} onClick={() => { editor.commands.setNodeSelection(position); setFootnoteText(node.attrs.text); setDialog('footnote'); }}><sup>{index + 1}</sup><span>{node.attrs.text || l('FOOTNOTE_EMPTY')}</span></button>)}</section>}

                    </div>
                    {mode === 'preview' && <PreviewViewport viewport={viewport} zoom={previewZoom} onScaleChange={setPreviewScale} theme={previewTheme}><iframe key={chapter.id} title={l('preview')} sandbox="allow-same-origin" srcDoc={previewSource} onLoad={event => {
                        const doc = event.currentTarget.contentDocument;
                        chapterScroll.onPreviewLoad(event.currentTarget);
                        if (previewAnchor.current) { doc?.getElementById(previewAnchor.current)?.scrollIntoView(); previewAnchor.current = null; }
                        previewAudioCleanup.current?.();
                        previewAudioCleanup.current = attachPreviewAudio(event.currentTarget);
                        doc?.addEventListener('click', click => {
                            const anchor = click.target.closest('a');
                            if (!anchor) return;
                            click.preventDefault();
                            const match = /^([^/]+)\.xhtml(?:#(.+))?$/.exec(anchor.getAttribute('href'));
                            const local = anchor.getAttribute('href');
                            if (local?.startsWith('#')) { doc.getElementById(local.slice(1))?.scrollIntoView(); return; }
                            if (!match) { const media = parseMediaUrl(local); if (media) window.electronAPI?.openExternal?.(media.url); return; }
                            if (match[1] === chapterRef.current) { if (match[2]) doc.getElementById(match[2])?.scrollIntoView(); else doc.documentElement.scrollTop = 0; }
                            else { previewAnchor.current = match[2]; selectChapter(match[1]); }
                        });
                    }} /></PreviewViewport>}
                    {mode === 'source' && <Suspense fallback={<p className="ee-muted">{l('working')}</p>}><SourceWorkspace compare={compareSource} setCompare={setCompareSource} codeStates={codeStates.current} project={project} chapter={chapter} tab={sourceTab} setTab={setSourceTab} update={update} onPreview={() => switchMode('preview')} onViewerPreview={previewInViewer} busy={!!busy} /></Suspense>}
                    {mode === 'source' && compareSource && <iframe className="ee-source-proof" title={l('preview')}
                        sandbox="allow-same-origin" srcDoc={previewSource} onLoad={event => {
                            event.currentTarget.contentDocument?.addEventListener('click', click => {
                                if (click.target.closest('a')) click.preventDefault();
                            });
                        }} />}
                    {mode !== 'source' && (chapterIndex < project.chapters.length - 1 || mode === 'preview') && <button type="button" className="ee-chapter-boundary is-next" disabled={chapterIndex === project.chapters.length - 1} onClick={() => navigateChapter(1)}><FaIcon name="angleDown" /><span><strong>{l('nextChapter')}{chapterIndex < project.chapters.length - 1 && ` · ${project.chapters[chapterIndex + 1].title || l('chapter')}`}</strong><small>{l('scrollNextChapter')}</small></span></button>}
                </div>
                <ElementDragHandle editor={editor} stageRef={stageRef} chapterId={chapterId} enabled={!busy && !dialog && mode === 'edit'} />
                <ContextToolbar editor={editor} stageRef={stageRef} enabled={!busy && !dialog && mode === 'edit'} actions={actions} defaultColor={editor.isActive('heading') ? project.style.accent : project.style.color} linkOpen={linkOpen} linkForm={linkForm} onCloseLink={() => setLinkOpen(false)} apiRef={contextToolbarRef} />
                <QuoteContextMenu editor={editor} enabled={mode === 'edit' && !dialog && !busy} actions={actions} />
                <footer className="ee-document-footer">
                    <button type="button" disabled={!chapterIndex} onClick={() => navigateChapter(-1)}><FaIcon name="chevronLeft" size={11} />{l('previousChapter')}</button>
                    <span aria-live="polite">{chapterIndex + 1} / {project.chapters.length} · {chapter.title}</span><span>{chapterCharacters(chapter.content).toLocaleString()} {l('chars')}<i />EPUB 3</span>
                    <button type="button" disabled={chapterIndex >= project.chapters.length - 1}
                        onClick={() => navigateChapter(1)}>{l('nextChapter')}<FaIcon name="chevronRight" size={11} /></button>
                </footer>
            </main>
            <Inspector onClose={compact ? () => setShowInspector(false) : undefined} hidden={!showInspector} tab={rightTab} setTab={setRightTab} project={project} update={update} editor={editor} chapter={chapter} assetUrls={assetUrls.current} onAddAsset={addAsset} onCss={actions.commonCss} onChapterCss={actions.chapterCss} onFootnote={openFootnote} onMedia={actions.media} onAudioRange={openAudioRange} onUnlinkAudioRange={unlinkAudioRange} onFormat={focusTextFormatting} editing={mode === 'edit'} />
        </div>
        {issues && <ProjectChecks issues={issues} project={project} onSelect={selectIssue} close={() => setIssues(null)} />}
        {exportedPath && <div className="ee-export-result"><span>{exportedPath}</span><button className="ee-button" onClick={() => window.electronAPI?.openInternalViewer?.(exportedPath)}>{l('openResult')}</button><IconButton icon="xmark" label={l('close')} onClick={() => setExportedPath(null)} /></div>}
        {['imageAlt', 'imageSize'].includes(dialog) && <ImageAttributesDialog editor={editor} mode={dialog === 'imageAlt' ? 'alt' : 'size'} onClose={() => setDialog(null)} />}
        {dialog === 'assetPreview' && previewAsset && <AssetPreviewDialog asset={previewAsset} url={assetUrls.current[previewAsset.id]}
            sample={project.metadata.title || l('newBook')} insert={insertAsset}
            close={() => { setPreviewAssetId(null); setDialog(null); }} />}
        {dialog === 'imageEdit' && imageEditTarget && <Suspense fallback={<EditorDialog title={l('imageEdit')} onClose={() => setDialog(null)}><p role="status">{l('working')}</p></EditorDialog>}><ImageEditorDialog src={assetUrls.current[imageEditTarget.assetId]} loadSource={async () => { const result = await request({ action: 'asset', sessionId: initial.sessionId, assetId: imageEditTarget.assetId }); return new Blob([result.data], { type: result.mime }); }} onApply={applyEditedImage} onClose={() => { setDialog(null); setImageEditTarget(null); }} /></Suspense>}
        {dialog === 'deleteChapter' && <EditorDialog title={l('deleteChapterTitle')} className="ee-recent-delete-dialog" onClose={() => setDialog(null)} onSubmit={event => {
            event.preventDefault();
            setDialog(null);
            void changeStructure(items => items.length > 1 ? items.filter(item => item.id !== chapter.id) : items).catch(report);
        }} footer={<>
            <button type="button" className="ee-button" autoFocus onClick={() => setDialog(null)}>{l('cancel')}</button>
            <button type="submit" className="ee-button ee-danger">{l('remove')}</button>
        </>}>
            <p className="ee-recent-delete-title">{chapter.title}</p>
            <p>{l('deleteChapter')}</p>
        </EditorDialog>}
        {dialog === 'mergeChapters' && <MergeChaptersDialog chapters={project.chapters} chapterId={chapterId} onMerge={mergeChapters} onClose={() => setDialog(null)} />}
        {dialog === 'blankLines' && <BlankLinesDialog project={project} chapterId={chapterId} onApply={applyBlankLines} onClose={() => setDialog(null)} />}
        {dialog === 'textImport' && <TextImportDialog readText={options => request({ action: 'readText', sessionId: initial.sessionId, operationId: newId('op'), ...options })} onApply={applyTextImport} onClose={() => setDialog(null)} />}
        {dialog === 'table' && <TablePicker onClose={() => setDialog(null)} onInsert={(rows, cols, withHeaderRow) => { setDialog(null); editor.chain().focus().insertTable({ rows, cols, withHeaderRow }).run(); }} />}
        {dialog === 'range' && <TableRangeDialog editor={editor} onClose={() => setDialog(null)} />}
        {dialog === 'shortcuts' && <ShortcutHelp actions={actions} onClose={() => setDialog(null)} />}
        {dialog === 'textColor' && <TextColorDialog editor={editor} defaultColor={editor.isActive('heading') ? project.style.accent : project.style.color} onClose={() => setDialog(null)} />}
        {dialog === 'paragraphFormats' && <ParagraphFormatsDialog editor={editor} seed={paragraphFormatSeed} selectedId={selectedParagraphFormat(editor)?.id} request={request} onLibrary={setParagraphFormats} onApply={useParagraphFormat} onClose={() => setDialog(null)} />}
        {dialog === 'textBackground' && <TextColorDialog editor={editor} background defaultColor={project.style.color} onClose={() => setDialog(null)} />}
        {['characters', 'emoji'].includes(dialog) && <CharacterDialog editor={editor} emoji={dialog === 'emoji'} onClose={() => setDialog(null)} />}
        {dialog === 'media' && <MediaDialog editor={editor} onClose={() => setDialog(null)} />}
        {dialog === 'divider' && <DividerDialog editor={editor} onClose={() => setDialog(null)} />}
        {dialog === 'audioRange' && <AudioRangeDialog editor={editor} project={project} assetUrls={assetUrls.current} onImport={importRangeAudio} onApply={applyAudioRange} onClose={() => setDialog(null)} />}
        {dialog === 'tts' && <TtsDialog editor={editor} project={project} onApply={applyTtsSettings} onClose={() => setDialog(null)} onPreviewViewer={() => { setDialog(null); void previewInViewer(); }} />}
        {dialog === 'templates' && <ContentTemplates editor={editor} chapterId={chapterId} chapterTitle={chapter.title} projectAssets={project.assets} projectUrls={assetUrls.current} request={payload => request({ ...payload, sessionId: initial.sessionId })} onClose={() => setDialog(null)} onInsert={async value => {
            const transaction = templateInsertionTransaction(editor.state, value.content, chapterId);
            await Promise.all(value.assets.map(loadAsset));
            if (value.assets.length) update(current => ({ ...current, assets: [...current.assets, ...value.assets] }));
            editor.view.dispatch(transaction);
            editor.view.dispatch(closeHistory(editor.state.tr));
            editor.commands.focus();
        }} />}
        {dialog === 'footnote' && <EditorDialog title={l('footnote')} onClose={() => setDialog(null)} onSubmit={event => { event.preventDefault(); if (editor.isActive('footnote')) editor.chain().focus().updateAttributes('footnote', { text: footnoteText }).run(); else editor.chain().focus().insertContent({ type: 'footnote', attrs: { id: newId(), text: footnoteText } }).run(); setDialog(null); }} footer={<button className="ee-button ee-primary" type="submit">{l('apply')}</button>}><p className="ee-muted">{l('footnoteHint')}</p><label className="ee-field"><span>{l('footnoteText')}</span><textarea rows={6} maxLength={20000} value={footnoteText} onChange={event => setFootnoteText(event.target.value)} autoFocus /></label></EditorDialog>}
        {busy && <div className="ee-busy" role="status"><FaIcon name="spinner" className="ee-busy-spinner" /><span>{l(busy === 'previewViewer' ? 'viewerPreviewPreparing' : 'working')}</span>{['save', 'export', 'previewViewer'].includes(busy) && <><progress max="100" value={progress} /><button className="ee-button" onClick={() => request({ action: 'cancel', operationId: operationRef.current }).catch(report)}>{l('cancel')}</button></>}</div>}
        {assetDrop.indicator && createPortal(<div aria-hidden="true" className={`ee-asset-drop-cursor${assetDrop.indicator.inline ? ' is-inline' : ' is-block'}${assetDrop.indicator.alignEnd ? ' align-end' : ''}${assetDrop.indicator.labelBelow ? ' label-below' : ''}`} style={assetDrop.indicator.rect}><span>{l('dropInsertionPoint')}</span></div>, document.body)}
        {dropTarget && <div className="ee-drop-hint" role="status"><FaIcon name="download" /><span>{l(dropTarget === 'body' ? 'dropIntoBody' : 'dropIntoAssets')}</span></div>}
    </div>;
}
