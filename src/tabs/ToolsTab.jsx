import React, { Suspense, lazy, useCallback, useEffect, useRef, useState } from 'react';
import { TelemetryErrorBoundary } from '../components/TelemetryErrorBoundary';
import { UiIcon } from '../components/UiIcon';
import { useReducedMotion } from '../hooks/useReducedMotion';
import cat from '../images/rainbow cat remix.gif';
import still from '../images/app.png';
import { FaIcon } from '../components/FaIcon';
import { isFilePathDrag } from '../appShell';
import { CATALOG_TOOLS, FILE_TOOL_CATEGORIES, fileToolsByCategory, resolveFileToolPathAction } from '../fileTools';
import { trackTelemetry } from '../telemetry.js';
import '../styles/ToolsTab.css';

const TextCleanerTool = lazy(() => import('./TextCleanerTool'));
const EpubEditorTool = lazy(() => import('../features/fileTools/epubEditor/EpubEditorTool'));
const CoverEditorTool = lazy(() => import('../features/fileTools/coverEditor/CoverEditorTool'));
const EpubOptimizerTool = lazy(() => import('../features/fileTools/epubOptimizer/EpubOptimizerTool'));
const FilenameOptimizerTool = lazy(() => import('../features/fileTools/filenameOptimizer/FilenameOptimizerTool'));
const ComicTagCleanupTool = lazy(() => import('../features/fileTools/comicTagCleanup/ComicTagCleanupTool'));

const fileListTools = new Map([
    ['cover-editor', CoverEditorTool],
    ['epub-optimizer', EpubOptimizerTool],
    ['filename-optimizer', FilenameOptimizerTool],
]);

const toolCards = {
    'text-cleaner': ['FileText', 'toolText'],
    'epub-editor': ['NotebookPen', 'toolEpub'],
    'filename-optimizer': ['FilePenLine', 'toolFilename'],
    'archive-organizer': ['FileArchive', 'toolArchive'],
    'inner-renamer': ['FilePenLine', 'toolRenamer'],
    'cover-editor': ['ImageOutline', 'toolCover'],
    'epub-optimizer': ['SlidersHorizontal', 'toolOptimize'],
    'metadata-manager': ['Tags', 'toolMetadata'],
    'comic-tag-cleanup': ['Minus', 'toolRemoveTags'],
    'comic-tag-add': ['Plus', 'toolAddTags'],
};

const categoryHeadings = {
    text: 'workspace.toolsText',
    'archive-image': 'workspace.toolsArchive',
    'document-ai': 'workspace.toolsMetadata',
};

const categories = FILE_TOOL_CATEGORIES.map(category => ({
    ...category,
    tools: fileToolsByCategory(category.id),
}));
const plannedTools = categories.flatMap(category => category.tools.filter(tool => tool.status !== 'available'));
const availableGroups = categories.map(category => ({
    ...category,
    tools: category.tools.filter(tool => tool.status === 'available')
        .sort((a, b) => Number(b.target.type === 'tab') - Number(a.target.type === 'tab')),
})).filter(category => category.tools.length);

function ToolItem({ tool, onOpenTab, onOpenTool, t }) {
    const [icon, hint] = toolCards[tool.id] || ['Wrench'];
    return (
        <button type="button" className="file-tool-item" data-tool-id={tool.id}
            onClick={() => tool.target.type === 'tab' ? onOpenTab(tool.target.tabId) : onOpenTool(tool.target.toolId)}>
            <span className="file-tool-icon"><UiIcon name={icon} size={21} /></span>
            <span>
                <strong>{t(tool.labelKey)}</strong>
                {hint && <small>{t(`workspace.${hint}`)}</small>}
            </span>
            <UiIcon name="ChevronRight" size={16} />
        </button>
    );
}

function LoadingTool({ t }) {
    const reduced = useReducedMotion();
    return <div className="file-tools-loading" role="status">
        <img src={reduced ? still : cat} alt="" />
        {t('tools.loading')}
    </div>;
}

function ToolScreen({ children, t, onBack }) {
    const fallback = <div className="file-tools-loading" role="alert">
        <UiIcon name="AlertCircle" size={30} />
        {t('workspace.toolUnavailable')}
        <button type="button" className="ui-button" onClick={onBack}>{t('workspace.toCatalog')}</button>
    </div>;
    return <TelemetryErrorBoundary fallback={fallback}>
        <Suspense fallback={<LoadingTool t={t} />}>{children}</Suspense>
    </TelemetryErrorBoundary>;
}

export default function ToolsTab({ config, saveConfig, t, onOpenTab, showToast, onToolChange }) {
    const [activeToolId, setActiveToolId] = useState(null);
    const [openRequest, setOpenRequest] = useState(null);
    const beforeToolChange = useRef(null);
    const switching = useRef(false);
    const restoreTool = useRef(null);
    useEffect(() => {
        if (activeToolId || !restoreTool.current) return;
        globalThis.document?.querySelector(`.file-tool-item[data-tool-id="${restoreTool.current}"]`)?.focus();
        restoreTool.current = null;
    }, [activeToolId]);
    useEffect(() => { onToolChange?.(activeToolId); }, [activeToolId, onToolChange]);
    const registerBeforeLeave = useCallback(handler => {
        beforeToolChange.current = handler;
        return () => { if (beforeToolChange.current === handler) beforeToolChange.current = null; };
    }, []);

    const changeTool = useCallback(async (toolId, source, request = null) => {
        if (switching.current || (toolId === activeToolId && !request)) return;
        if (toolId && !CATALOG_TOOLS.some(tool => tool.target.toolId === toolId)) return;
        switching.current = true;
        try {
            if (toolId !== activeToolId && beforeToolChange.current && !await beforeToolChange.current()) return;
            if (!toolId) restoreTool.current = activeToolId;
            setActiveToolId(toolId);
            if (toolId && toolId !== activeToolId) trackTelemetry('tool_opened', { tool: toolId, source });
            setOpenRequest(current => request ? { ...request, token: (current?.token || 0) + 1 } : null);
        } catch {
            showToast?.(t('workspace.toolExitError'));
        } finally {
            switching.current = false;
        }
    }, [activeToolId, showToast, t]);

    const handleOpenTool = useCallback(toolId => changeTool(toolId, 'catalog'), [changeTool]);

    const handleOpenTab = useCallback(tabId => {
        onOpenTab(tabId, 'catalog');
    }, [onOpenTab]);

    const handleBack = useCallback(() => {
        restoreTool.current = activeToolId;
        setOpenRequest(null);
        setActiveToolId(null);
    }, [activeToolId]);

    useEffect(() => {
        const handleAction = event => {
            if (event.detail?.activeTab !== 'tools') return;
            if (event.detail.action === 'tool-catalog') {
                void changeTool(null);
                return;
            }
            if (event.detail.action === 'open-tool' && event.detail.toolId) {
                void handleOpenTool(event.detail.toolId);
                return;
            }
            const action = resolveFileToolPathAction(event.detail, activeToolId);
            if (action) void changeTool(action.toolId, action.source, action.request);
        };
        window.addEventListener('bookmanager:action', handleAction);
        window.dispatchEvent(new CustomEvent('bookmanager:tab-ready', { detail: { tabId: 'tools' } }));
        return () => window.removeEventListener('bookmanager:action', handleAction);
    }, [activeToolId, handleOpenTool, changeTool]);

    const handleDragOver = useCallback(event => {
        if (!isFilePathDrag(event.dataTransfer)) return;
        event.preventDefault();
        event.stopPropagation();
        event.dataTransfer.dropEffect = 'none';
    }, []);

    if (activeToolId === 'epub-editor') {
        return (
            <ToolScreen key={activeToolId} t={t} onBack={handleBack}>
                <EpubEditorTool t={t} onBack={handleBack} showToast={showToast} registerBeforeLeave={registerBeforeLeave} />
            </ToolScreen>
        );
    }

    const ActiveTool = fileListTools.get(activeToolId);
    if (ActiveTool) {
        return (
            <ToolScreen key={activeToolId} t={t} onBack={handleBack}>
                <ActiveTool
                    config={config}
                    saveConfig={saveConfig}
                    t={t}
                    onBack={handleBack}
                    openRequest={openRequest}
                    showToast={showToast}
                    registerBeforeLeave={registerBeforeLeave}
                />
            </ToolScreen>
        );
    }

    if (activeToolId === 'comic-tag-cleanup' || activeToolId === 'comic-tag-add') {
        return (
            <ToolScreen key={activeToolId} t={t} onBack={handleBack}>
                <ComicTagCleanupTool key={activeToolId} mode={activeToolId === 'comic-tag-add' ? 'add' : 'remove'}
                    config={config} onBack={handleBack} openRequest={openRequest} registerBeforeLeave={registerBeforeLeave}
                    onSwitch={tagScope => changeTool(activeToolId === 'comic-tag-add' ? 'comic-tag-cleanup' : 'comic-tag-add', 'catalog', { tagScope })} />
            </ToolScreen>
        );
    }

    if (activeToolId === 'text-cleaner') {
        return (
            <FileToolDropArea t={t}>
                <ToolScreen key={activeToolId} t={t} onBack={handleBack}>
                    <TextCleanerTool
                        t={t}
                        onBack={handleBack}
                        openRequest={openRequest}
                        showToast={showToast}
                        registerBeforeLeave={registerBeforeLeave}
                    />
                </ToolScreen>
            </FileToolDropArea>
        );
    }

    return (
        <section
            className="file-tools-tab"
            aria-labelledby="file-tools-title"
            onDragEnter={handleDragOver}
            onDragOver={handleDragOver}
            onDrop={handleDragOver}
        >
            <div className="file-tools-scroll-area">
                <header className="file-tools-header">
                    <div>
                        <h1 id="file-tools-title">{t('tools.title')}</h1>
                        <p>{t('workspace.toolIntro')}</p>
                    </div>
                    <button type="button" className="ui-button"
                        onClick={() => window.dispatchEvent(new CustomEvent('bookmanager:open-settings', { detail: { tab: 'processing' } }))}>
                        <UiIcon name="Settings" size={16} />{t('workspace.fileToolSettings')}
                    </button>
                </header>
                <div className="file-tools-grid">
                    {availableGroups.map(category => (
                        <section key={category.id} className="file-tools-category" data-group={category.id}>
                            <h2>{t(categoryHeadings[category.id] || category.labelKey)}
                                <span>{t('workspace.toolsLength', [category.tools.length])}</span>
                            </h2>
                            {category.tools.map(tool => (
                                <ToolItem key={tool.id} tool={tool} onOpenTab={handleOpenTab} onOpenTool={handleOpenTool} t={t} />
                            ))}
                        </section>
                    ))}
                </div>
                {plannedTools.length > 0 && <section className="file-tools-upcoming">
                    <h2>{t('tools.status.planned')}</h2>
                    <ul>{plannedTools.map(tool => <li key={tool.id} data-tool-id={tool.id}>
                        {t(tool.labelKey)}{tool.status === 'next' && <strong>{t('tools.status.next')}</strong>}
                    </li>)}</ul>
                </section>}
            </div>
        </section>
    );
}

function FileToolDropArea({ t, children }) {
    const [dragHover, setDragHover] = useState(false);
    const dragDepthRef = useRef(0);
    const resetDragHover = useCallback(() => {
        dragDepthRef.current = 0;
        setDragHover(false);
    }, []);

    useEffect(() => {
        const events = ['dragend', 'drop', 'blur'];
        for (const event of events) window.addEventListener(event, resetDragHover);
        return () => {
            for (const event of events) window.removeEventListener(event, resetDragHover);
        };
    }, [resetDragHover]);

    return (
        <div
            className="file-tools-drop-area"
            onDragEnterCapture={event => {
                if (!isFilePathDrag(event.dataTransfer)) return;
                event.preventDefault();
                dragDepthRef.current += 1;
                setDragHover(true);
            }}
            onDragOverCapture={event => {
                if (!isFilePathDrag(event.dataTransfer)) return;
                event.preventDefault();
                dragDepthRef.current = Math.max(1, dragDepthRef.current);
                setDragHover(true);
            }}
            onDragLeaveCapture={() => {
                dragDepthRef.current = Math.max(0, dragDepthRef.current - 1);
                if (dragDepthRef.current === 0) setDragHover(false);
            }}
            onDropCapture={resetDragHover}
            onDragEndCapture={resetDragHover}
        >
            {children}
            {dragHover && (
                <div className="app-file-drop-hover" role="status" aria-live="polite">
                    <div className="app-file-drop-hover-card">
                        <FaIcon name="fileLines" size={32} />
                        <span>{t('tools.drop_text_file')}</span>
                    </div>
                </div>
            )}
        </div>
    );
}
