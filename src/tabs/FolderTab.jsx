import React, { useEffect, useState, useRef, useMemo, useCallback, useLayoutEffect } from 'react';
import { createPortal } from 'react-dom';
import { FaIcon } from '../components/FaIcon';
import MenuSurface, { useMenuSurfaceOpen } from '../components/MenuSurface';
import { CoverArtwork } from '../components/CoverArtwork';
import { UiIcon } from '../components/UiIcon';
import { useReducedMotion } from '../hooks/useReducedMotion';
import workingImage from '../images/app.png';
import workingAnimation from '../images/rainbow cat remix.gif';
import leftSidebarIcon from '../images/left_sidebar.svg';
import { FolderSidebar } from '../components/folder/FolderSidebar';
import { ReadingCollectionsDialog } from '../components/folder/ReadingCollections';
import { ReadingDashboard } from '../components/folder/ReadingDashboard';
import { membershipSummary, readingListRequest, updateReadingSelection } from '../readingListBatches.js';
import { useReadingLists } from '../hooks/useReadingLists';
import { useAnnotationCatalog } from '../hooks/useAnnotationCatalog';
import { getAuthorCatalog } from '../authorCatalog';
import { useAuthorBookDetails } from '../hooks/useAuthorBookDetails';
import { useAuthorProfiles } from '../hooks/useAuthorProfiles';
import { RecentReadingToolbar } from '../components/folder/RecentReadingToolbar';
import { AuthorsBrowser } from '../components/folder/AuthorsBrowser';
import AnnotationsBrowser from '../components/folder/AnnotationsBrowser';
import { defaultRecentListOptions, filterRecentListFiles, recentListExtension, sortRecentListFiles } from '../recentReadingListState';
import '../styles/ReadingLists.css';
import { FileTableView } from '../components/folder/FileTableView';
import { ThumbnailView } from '../components/folder/ThumbnailView';
import { TileView } from '../components/folder/TileView';
import { DetailPanel } from '../components/folder/DetailPanel';
import { DetailPanelDisclosure } from '../components/folder/DetailPanelDisclosure';
import { DetailActionsMenu } from '../components/folder/DetailActionsMenu';
import { FolderCoverPreviewContext } from '../components/folder/FolderCoverPreviewContext';
import { createFolderCoverPreviewStore, folderPreviewMetadataUpdate } from '../folderCoverPreviewStore';
import { FolderToolbar, FolderLayoutMenu, FolderMoreMenu } from '../components/folder/FolderToolbar';
import { ToolbarSelect } from '../components/folder/ToolbarDropdown';
import { FolderPathBar } from '../components/folder/FolderPathBar';
import { FolderCharacterIndex } from '../components/folder/FolderCharacterIndex';
import { createFolderCharacterIndexBuilder } from '../folderCharacterIndex';
import { RatingEditorDialog } from '../components/folder/RatingEditorDialog';
import { supportsRatingEditor } from '../ratingPolicy';
import { supportsCoverEditor, resolveCoverEditorTargets } from '../coverEditorBatch';
import { FolderTagSearchDialog } from '../components/folder/FolderTagSearchDialog';
import { MissingVolumesDialog } from '../components/folder/MissingVolumesDialog';
import { MultiRenameDialog } from '../components/MultiRenameDialog';
import { ReadiveTransferDialog } from '../components/ReadiveTransferDialog';
import { resolveReadivePaths } from '../readiveTransferPolicy';
import { BOOKMANAGER_PATHS_MIME } from '../appShell';
import { trackTelemetry } from '../telemetry.js';
import { isEpubOptimizerPath, isTextCleanerPath, isComicTagCleanupPath } from '../fileTools';
import { resolveComicTagCleanupPaths } from '../features/fileTools/comicTagCleanup/targets';
import { extractCoreTitle } from '../utils/folderUtils';
import {
  basename,
  joinPath,
  parentPath,
  replaceBasename,
} from '../utils/folderPath';
import { useModalAccessibility } from '../hooks/useModalAccessibility';
import { usePreviewRows } from '../hooks/usePreviewRows';
import { useFolderScan } from '../hooks/useFolderScan';
import { useListDuplicateCheck } from '../hooks/useListDuplicateCheck';
import { useFolderMouseNavigation } from '../hooks/useFolderMouseNavigation';
import { useFolderSearchHistory } from '../hooks/useFolderSearchHistory';
import { useConfigSaveNotice } from '../hooks/useConfigSaveNotice';
import { useFileSelection } from '../hooks/useFileSelection';
import { folderSelectionTarget, summarizeFolderContents, summarizeFolderSelection } from '../folderSelectionState';
import {
  clampDetailHeight,
    clampDetailWidth,
    DEFAULT_DETAIL_HEIGHT,
    fitAutoDetailHeight,
  clampSidebarWidth,
    normalizeDetailPanelPosition,
  resolveDetailHeight,
    resolveDetailWidth,
  resolveSidebarWidth,
} from '../folderLayout';
import { shouldDisableFolderToggles } from '../folderToggleState';
import { isLibraryContext, resolveLastSelectedLibrary } from '../libraryState';
import {
  addFavoriteEntry,
  normalizeFavorites,
  removeFavoriteEntry,
  serializeFavorites,
} from '../favoriteState';
import {
  clampContextMenuPosition,
  isFavoriteFolder,
  replaceTreePath,
} from '../folderContextState';
import {
  resolveSelectionAfterDelete,
} from '../folderTreeState';
import {
    FOLDER_GROUP_KEYS,
  filterFolderFiles,
  normalizeSavedLayouts,
} from '../folderToolbarState';
import {
  createDefaultColumnLayout,
    moveColumn,
  normalizeColumnLayout,
  serializeColumnLayout,
} from '../folderColumnLayout';
import {
  attachViewerStatus,
  createViewerStatusReader,
    createCachedViewerStatusMapper,
  isViewerStatusStorageKey,
  viewerBookmarkStatusText,
  viewerReadingStatusText,
} from '../viewerStatusState';
import { createFolderReadingStatesLoader, createReadingStatePathKeyResolver, sameReadingStateFiles } from '../folderReadingStates';
import { applyReadingActionStates, resolveReadingActionPaths } from '../folderReadingActions';
import { createLibraryMoveProgress } from '../libraryMoveProgress';
import { buildLibraryItems } from '../libraryPresentation';
import {
    DEFAULT_VIEW_SCALE,
  MAX_VIEW_SCALE_BY_MODE,
    createFolderGroupingCache,
  normalizeViewMode,
  normalizeViewScales,
} from '../folderViewState';
import {
  fileOperationErrorKind,
    folderEntryOperationTargets,
  protectedRenameName,
} from '../fileActionPolicy';
import {
  buildRenameMap,
} from '../multiRenamePolicy';
import {
  findMissingVolumes,
} from '../missingVolumesPolicy';
import { createMissingVolumesCheck, missingVolumesLibraryScope } from '../missingVolumesCheck';
import { createCoverPreviewQueue, createFolderPoller } from '../folderAsyncWork';
import {
  applyConflictChoice,
  createLibraryMovePlans,
    expandLibraryMovePlans,
    libraryMoveFolderSources,
} from '../libraryMovePolicy';
import { normalizeLibraryKey } from '../folderLibraryStatus';
import { hasMetadataSavedPathForFolder } from '../folderMetadataRefreshPolicy';
import {
  normalizeLibraryEntries,
  syncLibraryConfig,
} from '../settingsPolicy';
import {
  formatPrimaryShortcut,
  hasPrimaryModifier,
  isApplePlatform,
  isShortcutKey,
  shouldHandleGlobalShortcut,
} from '../interactionPolicy';
import { currentLibraryWork, updateFolderIndex } from '../libraryIndexWork';
import { matchesLibraryRequest } from '../appLockState';
import { emitStatusState } from '../statusState';
import { recentReadingTimeText } from '../recentReadingState';
import {
  addGotoPathHistory,
  normalizeGotoPathHistory,
} from '../folderPathHistory';
import {
    getFolderLocation,
    moveFolderNavigation,
    parentFolderPath,
    pushFolderNavigation,
    rememberFolderLocation,
    resolveFolderLocation,
} from '../folderNavigationState';
import { FolderQuickFilters, ItemJump } from '../components/folder/FolderBrowseControls.jsx';
import { browseFilter, browseFilterChoices, foldFileGroups, nextCollapsedGroups } from '../folderBrowseState.js';
import '../styles/FolderTab.css';
import '../styles/CollectionWorkspace.css';
import '../styles/WorkspaceNavigation.css';
import '../styles/FolderDialogs.css';

const VISIBLE_COVER_REQUEST_LIMIT = 32;
const COVER_PREVIEW_QUEUE_LIMIT = 96;
const COVER_PREVIEW_CONCURRENCY = 2;
const LIBRARY_SEARCH_RESULT_LIMIT = 3000;
const CONTENT_SEARCH_RESULT_LIMIT = 3000;
const RECENT_READING_LIMIT = 50;
const FOLDER_SEARCH_SCOPES = new Set(['metadata', 'content', 'all']);
const MISSING_BACKGROUND_SCAN_DELAY_MS = 2500;
const EXTERNAL_VIEWER_EXTENSIONS = {
  comic: new Set(['.zip', '.cbz', '.rar', '.cbr', '.7z', '.cb7']),
  epub: new Set(['.epub']),
  pdf: new Set(['.pdf']),
  text: new Set(['.txt', '.text', '.log', '.md']),
};

const coverPreviewFilePath = file => file?.full_path || file?.path || '';

const coverPreviewRequestKey = file => {
  const filePath = coverPreviewFilePath(file);
  if (!filePath) return '';
  const mtime = file?.mtime ?? file?.modified ?? '';
  const size = file?.size ?? '';
  return `${filePath}|${mtime}|${size}`;
};

const isPathInsideLibrary = (filePath = '', libraryPath = '') => {
  const pathKey = normalizeLibraryKey(filePath);
  const libraryKey = normalizeLibraryKey(libraryPath);
  return Boolean(pathKey && libraryKey && (pathKey === libraryKey || pathKey.startsWith(`${libraryKey}/`)));
};

const fileExtension = (filePath = '') => {
  const fileName = String(filePath || '').split(/[\\/]/).pop() || '';
  const match = fileName.toLowerCase().match(/\.[^.]+$/);
  return match ? match[0] : '';
};

const viewerTypeForFile = (filePath = '') => {
  const extension = fileExtension(filePath);
  if (!extension) return '';
  for (const [viewerType, extensions] of Object.entries(EXTERNAL_VIEWER_EXTENSIONS)) {
    if (extensions.has(extension)) return viewerType;
  }
  return '';
};

const configuredViewerPath = (viewerPath = '') => String(viewerPath || '').trim();

const normalizeFolderSearchScope = value => (
  FOLDER_SEARCH_SCOPES.has(value) ? value : 'metadata'
);

const mergeLibrarySearchResults = (metadataRows = [], contentRows = []) => {
  const rows = [];
  const indexByPath = new Map();
  for (const row of [...metadataRows, ...contentRows]) {
    const filePath = row?.full_path || row?.path || '';
    const key = normalizeLibraryKey(filePath);
    if (!key) continue;
    const existingIndex = indexByPath.get(key);
    if (existingIndex === undefined) {
      indexByPath.set(key, rows.length);
      rows.push(row);
    } else {
      rows[existingIndex] = { ...row, ...rows[existingIndex] };
    }
  }
  return rows.slice(0, LIBRARY_SEARCH_RESULT_LIMIT);
};

const typeSpecificViewerPath = (config, filePath) => {
  const viewerType = viewerTypeForFile(filePath);
  return viewerType ? configuredViewerPath(config?.viewer_paths?.[viewerType]) : '';
};

const viewerErrorMessage = result => result?.message || result?.error || '';
const READING_LIST_KINDS = ['dashboard', 'completed', 'favorites', 'recent-added', 'recent-updated', 'wishlist', 'collections', 'collection', 'authors', 'annotations'];

function FolderScanFeedback({ compact, message, progress, onCancel, t }) {
    const reducedMotion = useReducedMotion();
    const caption = message || t('msg_loading_list');
    const percent = progress > 0 ? Math.min(100, Math.round(progress)) : null;
    return (
        <div className={`folder-scan-feedback ${compact ? 'is-compact' : 'is-empty'}`}>
            {!compact && <img src={reducedMotion ? workingImage : workingAnimation} alt="" />}
            <span className="folder-scan-caption" role="status" aria-live="polite" title={caption}>{caption}</span>
            <div className="workspace-progress">
                <div className="workspace-meter" role="progressbar" aria-label={t('msg_processing_overlay')}
                    aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent ?? undefined}>
                    <span style={percent === null ? undefined : { width: percent + '%' }} />
                </div>
                {percent !== null && <strong>{percent}%</strong>}
                <button className="ui-button" type="button" onClick={() => void onCancel()}>
                    <UiIcon name="Square" size={12} />
                    {t('cancel_btn')}
                </button>
            </div>
        </div>
    );
}

function createFolderResizeGuide(axis, position) {
  if (typeof document === 'undefined') return null;
  const guide = document.createElement('div');
  guide.className = `folder-resize-guide is-${axis}`;
  document.body.appendChild(guide);
  updateFolderResizeGuide(guide, axis, position);
  return guide;
}

function updateFolderResizeGuide(guide, axis, position) {
  if (!guide) return;
  const rounded = Math.round(Number(position) || 0);
  if (axis === 'x') {
    guide.style.transform = `translate3d(${rounded}px, 0, 0)`;
  } else {
    guide.style.transform = `translate3d(0, ${rounded}px, 0)`;
  }
}

function SlidingSearchPlaceholder({ text }) {
  const viewportRef = useRef(null);
  const textRef = useRef(null);
  const [overflowDistance, setOverflowDistance] = useState(0);

  useLayoutEffect(() => {
    const viewport = viewportRef.current;
    const textNode = textRef.current;
    if (!viewport || !textNode) return undefined;

    let active = true;
    let frameId = null;
    const measureOverflow = () => {
      frameId = null;
      if (!active) return;
      const width = viewport.getBoundingClientRect().width;
      const nextDistance = width > 0 ? Math.max(0, Math.ceil(textNode.getBoundingClientRect().width - width)) : 0;
      setOverflowDistance(current => current === nextDistance ? current : nextDistance);
    };
    const scheduleMeasure = () => {
      if (!active) return;
      if (frameId !== null) window.cancelAnimationFrame(frameId);
      frameId = window.requestAnimationFrame(measureOverflow);
    };

    measureOverflow();
    const observer = typeof ResizeObserver === 'function' ? new ResizeObserver(scheduleMeasure) : null;
    if (observer) {
      observer.observe(viewport);
      observer.observe(textNode);
    } else {
      window.addEventListener('resize', scheduleMeasure);
    }
    document.fonts?.ready?.then(scheduleMeasure);

    return () => {
      active = false;
      if (frameId !== null) window.cancelAnimationFrame(frameId);
      observer?.disconnect();
      window.removeEventListener('resize', scheduleMeasure);
    };
  }, [text]);

  const animationDuration = Math.max(7, 3 + overflowDistance / 22);
  return (
    <span
      className={`search-placeholder-viewport ${overflowDistance > 0 ? 'is-overflowing' : ''}`}
      ref={viewportRef}
      aria-hidden="true"
      style={{
        '--search-placeholder-offset': `${-overflowDistance}px`,
        '--search-placeholder-duration': `${animationDuration.toFixed(2)}s`,
      }}
    >
      <span className="search-placeholder-text" ref={textRef}>{text}</span>
    </span>
  );
}

const FolderSearchInput = React.memo(function FolderSearchInput({
    inputRef,
    initialQuery = '',
    onApplyQuery,
    onLiveQuery,
    onClearQuery,
    shortcutLabel,
    searchPlaceholder,
    librarySearchLoading,
    clearLabel,
    searchLabel,
    searchHistory,
    onRemoveSearchHistory,
    onClearSearchHistory,
    historyLabel,
    historyEmptyLabel,
    historyDeleteLabel,
    historyClearLabel,
}) {
    const [searchQuery, setSearchQuery] = useState(initialQuery);
    const [showHistory, setShowHistory] = useState(false);
    const isComposingRef = useRef(false);
    const formRef = useRef(null);
    const historyRef = useRef(null);
    const pendingHistoryFocusRef = useRef(null);
    const historyId = React.useId();

    useEffect(() => {
        if (!showHistory) return;
        const closeOnOutsideClick = event => {
            if (!formRef.current?.contains(event.target)) setShowHistory(false);
        };
        document.addEventListener('pointerdown', closeOnOutsideClick);
        return () => document.removeEventListener('pointerdown', closeOnOutsideClick);
    }, [showHistory]);

    useEffect(() => {
        if (!showHistory || pendingHistoryFocusRef.current === null) return;
        const items = historyRef.current?.querySelectorAll('.folder-search-history-query');
        const index = Math.min(pendingHistoryFocusRef.current, (items?.length || 1) - 1);
        pendingHistoryFocusRef.current = null;
        if (items?.length) items[index].focus();
        else inputRef.current?.focus();
    }, [inputRef, searchHistory, showHistory]);

    const executeSearch = query => {
        setSearchQuery(query);
        inputRef.current?.focus();
        setShowHistory(false);
        onApplyQuery(query);
    };

    const submitSearch = () => {
        if (isComposingRef.current) return;
        const inputValue = inputRef.current?.value ?? searchQuery;
        executeSearch(inputValue.trim());
    };

    const handleSubmit = event => {
        event.preventDefault();
        submitSearch();
    };

    const handleKeyDown = event => {
        if (
            event.nativeEvent?.isComposing
            || event.nativeEvent?.keyCode === 229
            || isComposingRef.current
        ) {
            if (event.key === 'Enter') event.preventDefault();
            return;
        }
        if (event.key === 'ArrowDown' && searchHistory.length > 0) {
            event.preventDefault();
            event.stopPropagation();
            if (showHistory) {
                historyRef.current?.querySelector('.folder-search-history-query')?.focus();
            } else {
                pendingHistoryFocusRef.current = 0;
                setShowHistory(true);
            }
        }
    };

    const handleFormKeyDown = event => {
        if (event.target.tagName === 'BUTTON') event.stopPropagation();
        if (event.key === 'Escape' && showHistory && !isComposingRef.current && !event.nativeEvent?.isComposing) {
            event.preventDefault();
            event.stopPropagation();
            inputRef.current?.focus();
            setShowHistory(false);
        }
    };

    const handleHistoryKeyDown = event => {
        event.stopPropagation();
        if (event.key === 'Escape') {
            handleFormKeyDown(event);
            return;
        }
        if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
        event.preventDefault();
        const items = [...historyRef.current.querySelectorAll('.folder-search-history-query')];
        const current = event.target.closest('li')?.querySelector('.folder-search-history-query');
        const index = items.indexOf(current);
        const nextIndex = index + (event.key === 'ArrowDown' ? 1 : -1);
        if (nextIndex < 0 || nextIndex >= items.length) inputRef.current?.focus();
        else items[nextIndex].focus();
    };

    const clearSearch = () => {
        isComposingRef.current = false;
        setSearchQuery('');
        onClearQuery();
        inputRef.current?.focus();
        setShowHistory(false);
    };

    return (
        <form
            ref={formRef}
            className="search-input-wrap"
            role="search"
            aria-label={searchLabel}
            onBlur={event => {
                if (!event.currentTarget.contains(event.relatedTarget)) setShowHistory(false);
            }}
            onKeyDown={handleFormKeyDown}
            onSubmit={handleSubmit}
        >
            <button
                type="submit"
                className="search-submit-btn"
                aria-label={searchLabel}
                title={`${searchLabel} (Enter)`}
            >
                <UiIcon name="Search" size={16} />
            </button>
            <div className="folder-search-entry">
                <input
                    type="text"
                    className="search-input"
                    ref={inputRef}
                    placeholder={searchPlaceholder}
                    value={searchQuery}
                    aria-label={searchPlaceholder}
                    aria-busy={librarySearchLoading}
                    aria-controls={showHistory ? historyId : undefined}
                    autoComplete="off"
                    onFocus={() => setShowHistory(!onLiveQuery || searchHistory.length > 0)}
                    onClick={() => setShowHistory(!onLiveQuery || searchHistory.length > 0)}
                    onChange={event => {
                        setSearchQuery(event.target.value);
                        if (onLiveQuery) {
                            setShowHistory(false);
                            if (!isComposingRef.current) onLiveQuery(event.target.value);
                        }
                    }}
                    onKeyDown={handleKeyDown}
                    onCompositionStart={() => {
                        isComposingRef.current = true;
                    }}
                    onCompositionEnd={event => {
                        isComposingRef.current = false;
                        setSearchQuery(event.currentTarget.value);
                        onLiveQuery?.(event.currentTarget.value);
                    }}
                />
                {!searchQuery && <SlidingSearchPlaceholder key={searchPlaceholder} text={searchPlaceholder} />}
            </div>
            {searchQuery ? (
                <button
                    type="button"
                    className="search-clear-btn"
                    onClick={clearSearch}
                    aria-label={clearLabel}
                    title={clearLabel}
                >
                    <UiIcon name="X" size={15} />
                </button>
            ) : <kbd className="folder-search-shortcut" aria-hidden="true">{shortcutLabel}</kbd>}
            <button
                type="button"
                className="folder-search-history-trigger"
                aria-label={historyLabel}
                title={historyLabel}
                aria-expanded={showHistory}
                aria-controls={showHistory ? historyId : undefined}
                onClick={() => setShowHistory(current => !current)}
                onKeyDown={handleKeyDown}
            >
                <UiIcon name="History" size={16} />
            </button>
            {showHistory && (
                <div
                    id={historyId}
                    ref={historyRef}
                    className="folder-search-history"
                    role="region"
                    aria-label={historyLabel}
                    onKeyDown={handleHistoryKeyDown}
                >
                    <div className="folder-search-history-header">
                        <span>{historyLabel} <span className="folder-search-history-count">{searchHistory.length}/20</span></span>
                        {searchHistory.length > 0 && (
                            <button type="button" onPointerDown={event => event.preventDefault()} onClick={() => {
                                pendingHistoryFocusRef.current = 0;
                                inputRef.current?.focus({ preventScroll: true });
                                onClearSearchHistory();
                            }}>{historyClearLabel}</button>
                        )}
                    </div>
                    {searchHistory.length === 0 ? (
                        <div className="folder-search-history-empty">{historyEmptyLabel}</div>
                    ) : (
                        <ul className="folder-search-history-list">
                            {searchHistory.map((query, index) => (
                                <li key={query}>
                                    <button
                                        type="button"
                                        className="folder-search-history-query"
                                        title={query}
                                        onClick={() => executeSearch(query)}
                                    >
                                        <UiIcon name="History" size={16} />
                                        <span>{query}</span>
                                    </button>
                                    <button
                                        type="button"
                                        className="folder-search-history-delete"
                                        aria-label={`${historyDeleteLabel}: ${query}`}
                                        title={historyDeleteLabel}
                                        onPointerDown={event => event.preventDefault()}
                                        onClick={() => {
                                            pendingHistoryFocusRef.current = index;
                                            inputRef.current?.focus({ preventScroll: true });
                                            onRemoveSearchHistory(query);
                                        }}
                                    >
                                        <UiIcon name="X" size={15} />
                                    </button>
                                </li>
                            ))}
                        </ul>
                    )}
                </div>
            )}
        </form>
    );
});

const EMPTY_CATALOG_SELECTION = [];

function FolderTab({ config, saveConfig, t, showToast, onPanelChange, onHelp, onBeginFileDrag, active = true }) {
    const saveConfigWithNotice = useConfigSaveNotice(saveConfig, showToast);
  const runtimePlatform = typeof navigator !== 'undefined' ? navigator.platform : '';

  useEffect(() => {
    const timer = window.setTimeout(() => {
      window.dispatchEvent(new CustomEvent('bookmanager:tab-ready', { detail: { tabId: 'folder' } }));
    }, 0);
    return () => window.clearTimeout(timer);
  }, []);

  // --- 폴더 상태 ---
  const [selectedFolderPath, setSelectedFolderPath] = useState('');
  const { scanning, scanProgress, scanFailed, scanCancelled, statusMessage, scanFolder, cancelScan, getCachedFiles, updateCachedFiles, clearCache: clearFolderCache } = useFolderScan(t);
  const selectedFolderPathRef = useRef('');
  const mainAreaRef = useRef(null);
  const rightPanelRef = useRef(null);
  const viewContainerRef = useRef(null);
  const panelResizingRef = useRef(false);
    const detailResizeCleanupRef = useRef(null);
  const viewScrollPositionsRef = useRef({ table: 0, tile: 0, thumbnail: 0 });
    const folderLocationsRef = useRef(new Map());
    const folderLocationContextRef = useRef(null);
    const folderLocationSequenceRef = useRef(0);
    const folderLocationRestoreRef = useRef(null);
    const restoredFolderSelectionRef = useRef(0);
    const [folderLocationRestore, setFolderLocationRestore] = useState(null);
    const [characterIndexNavigation, setCharacterIndexNavigation] = useState(null);
  const hasShownMissingToastRef = useRef(false);
    const missingCheckRef = useRef(null);
    const missingCheckContextRef = useRef(null);
    const missingLocalRevisionRef = useRef(0);
    const missingAutoAttemptRef = useRef('');
  const missingLocalTimerRef = useRef(null);
  const lastMissingLocalToastRef = useRef({ folderPath: '', timestamp: 0 });
  const backgroundLibraryScanCancelRef = useRef(null);
  const folderStatusItemRef = useRef({ currentItem: '', currentItemName: '' });
  const activeLibraryScanKeyRef = useRef('');
  const libraryScanUiHeartbeatRef = useRef(0);
  const preparingDuplicatesRef = useRef(false);
  const libraryPhaseRef = useRef('');
  const conflictResolverRef = useRef(null);
  const restoredLayoutRef = useRef(false);
  const restoredColumnLayoutRef = useRef(false);
  const restoredViewSettingsRef = useRef(false);
  const restoredFolderPathRef = useRef(false);
  const internalFileActionRef = useRef(false);
  const watchedMtimeRef = useRef(null);
  const lastFolderPanelRef = useRef('list');
  const pendingMetadataRefreshRef = useRef(false);
    const coverPreviewQueueRef = useRef(null);
    const coverPreviewStore = useMemo(() => createFolderCoverPreviewStore({
        onEvict: key => coverPreviewQueueRef.current?.forgetKey(key),
    }), []);
    if (!coverPreviewQueueRef.current) {
        coverPreviewQueueRef.current = createCoverPreviewQueue({
            concurrency: COVER_PREVIEW_CONCURRENCY,
            queueLimit: COVER_PREVIEW_QUEUE_LIMIT,
            requestLimit: VISIBLE_COVER_REQUEST_LIMIT,
            keyForFile: coverPreviewRequestKey,
            load: file => file.collectionId
                ? window.electronAPI.readingLists({ operation: 'preview', id: file.collectionId })
                : window.electronAPI.getFilePreview(coverPreviewFilePath(file), { force: false }),
            resultFlushDelay: 120,
            onResults: entries => {
                const folders = new Map();
                for (const { result, file, context } of entries) {
                    if (!result?.success || !result.file || (!file.isDirectory && !result.file.cover)) continue;
                    if (Boolean(file.isDirectory) !== Boolean(result.file.isDirectory)) continue;
                    const updatedFile = {
                        ...file,
                        ...result.file,
                        path: file.path,
                        full_path: file.full_path || result.file.full_path || result.file.path,
                    };
                    if (context.updateFilePreview) context.updateFilePreview(updatedFile);
                    else {
                        coverPreviewStore.publish(file, result.file);
                        const metadataUpdate = folderPreviewMetadataUpdate(file, result.file);
                        if (!metadataUpdate) continue;
                        const key = JSON.stringify([context.folderPath, context.scanOptions]);
                        if (!folders.has(key)) folders.set(key, { context, files: [] });
                        folders.get(key).files.push(metadataUpdate);
                    }
                }
                for (const { context, files } of folders.values()) {
                    context.updateCachedFiles(context.folderPath, context.scanOptions, files);
                }
            },
        });
    }
    const folderPollContextRef = useRef(null);

  // --- UI 토글 상태 ---
  const [isSidebarVisible, setIsSidebarVisible] = useState(true);
  const [leftPanelWidth, setLeftPanelWidth] = useState(240);
  const [rightPanelWidth, setRightPanelWidth] = useState(900);
  const [viewContainerWidth, setViewContainerWidth] = useState(900);
    const [detailPanelHeight, setDetailPanelHeight] = useState(config?.folder_detail_panel_height);
    const [detailContentHeight, setDetailContentHeight] = useState(DEFAULT_DETAIL_HEIGHT);
    const manualDetailHeight = Number(detailPanelHeight) > 0;
    const [contentAreaHeight, setContentAreaHeight] = useState(0);
    const [firstRowHeight, setFirstRowHeight] = useState(0);
    const [detailPanelPosition, setDetailPanelPosition] = useState(() => normalizeDetailPanelPosition(config?.folder_detail_panel_position));
    const [detailPanelWidth, setDetailPanelWidth] = useState(config?.folder_detail_panel_width);
    const isDetailPanelRight = detailPanelPosition === 'right';
    const nextDetailPosition = isDetailPanelRight ? 'bottom' : 'right';
    const visibleDetailPanelWidth = resolveDetailWidth(detailPanelWidth, rightPanelWidth);
  const [isDetailPanelCollapsed, setIsDetailPanelCollapsed] = useState(false);

  // --- 뷰 상태 ---
    const [viewMode, setViewMode] = useState('thumbnail'); // 'table' | 'thumbnail' | 'tile'
  const [sortKey, setSortKey] = useState('name');
  const [sortOrder, setSortOrder] = useState('asc');
  const [groupKey, setGroupKey] = useState('none');
    const [browseSelection, setBrowseSelection] = useState({});
    const [foldedGroups, setFoldedGroups] = useState({});
  const [metadataMissingOnly, setMetadataMissingOnly] = useState(false);
  const [folderTagSelections, setFolderTagSelections] = useState([]);
  const [folderTagMatchMode, setFolderTagMatchMode] = useState('all');
  const [showFolderTagSearchDialog, setShowFolderTagSearchDialog] = useState(false);
  const [folderTagCategories, setFolderTagCategories] = useState([]);
  const [folderTagDatabaseFileCount, setFolderTagDatabaseFileCount] = useState(0);
  const [folderTagSearchResults, setFolderTagSearchResults] = useState([]);
  const [folderTagLoading, setFolderTagLoading] = useState(false);
  const [folderTagFacetScopeKey, setFolderTagFacetScopeKey] = useState('');
  const [folderTagResultScopeKey, setFolderTagResultScopeKey] = useState('');
  const [includeSubfolders, setIncludeSubfolders] = useState(false);
    const [filesOnly, setFilesOnly] = useState(false);
  const [enableDupCheck, setEnableDupCheck] = useState(false);
  const [preparingDuplicates, setPreparingDuplicates] = useState(false);
  const [duplicatePreparationStatus, setDuplicatePreparationStatus] = useState('');
  const [duplicatePreparationProgress, setDuplicatePreparationProgress] = useState(0);
  const [folderTaskCancelling, setFolderTaskCancelling] = useState(false);
  const [libraryTaskMode, setLibraryTaskMode] = useState(null);
  const [libraryScanStateMap, setLibraryScanStateMap] = useState({});
  const [missingData, setMissingData] = useState([]);
  const [isCheckingMissing, setIsCheckingMissing] = useState(false);
    const [missingRefreshVersion, setMissingRefreshVersion] = useState(0);
  const [treeRefreshToken, setTreeRefreshToken] = useState(0);
    const [isRefreshingTree, setIsRefreshingTree] = useState(false);
    const refreshingTreeRef = useRef(false);
    const [itemScales, setItemScales] = useState(normalizeViewScales);
  const [showLayoutDialog, setShowLayoutDialog] = useState(false);
    const [layoutEditorTarget, setLayoutEditorTarget] = useState('');
    const layoutDeleteBusyRef = useRef(false);
  const [showMissingDialog, setShowMissingDialog] = useState(false);
  const [columnLayout, setColumnLayout] = useState(createDefaultColumnLayout);
  const [contextMenu, setContextMenu] = useState(null);
    const [readingActionBusy, setReadingActionBusy] = useState(false);
    const readingActionBusyRef = useRef(false);
    const [readiveTransferPaths, setReadiveTransferPaths] = useState(null);
    const [ratingEditorTarget, setRatingEditorTarget] = useState(null);
  const [showMultiRenameDialog, setShowMultiRenameDialog] = useState(false);
  const [showContentIndexDialog, setShowContentIndexDialog] = useState(false);
  const [gotoPathDraft, setGotoPathDraft] = useState('');
  const [gotoPathHistory, setGotoPathHistory] = useState(() => (
    normalizeGotoPathHistory(config?.folder_goto_history, runtimePlatform)
  ));
  const [showGotoPathHistory, setShowGotoPathHistory] = useState(false);
  const [seriesMovePreview, setSeriesMovePreview] = useState(null);
  const [libraryMoveRequest, setLibraryMoveRequest] = useState(null);
    const lastLibraryMoveTargetRef = useRef(null);
  const [moveConflict, setMoveConflict] = useState(null);
  const [textInputDialog, setTextInputDialog] = useState(null);
  const [viewerStatusVersion, setViewerStatusVersion] = useState(0);
  const [folderSource, setFolderSource] = useState('folder');
    const [recentReadingFiles, setRecentReadingFiles] = useState([]);
    const [recentReadingLoading, setRecentReadingLoading] = useState(false);
    const [recentReadingLoaded, setRecentReadingLoaded] = useState(false);
    const [recentReadingError, setRecentReadingError] = useState(false);
    const recentReadingRequestRef = useRef(0);
    const isRecentReading = folderSource === 'recent-reading';
    const readingListKind = READING_LIST_KINDS.includes(folderSource) ? folderSource : '';
    const isDashboard = readingListKind === 'dashboard';
    const isAnnotations = readingListKind === 'annotations';
    const isCatalogView = isDashboard || readingListKind === 'authors' || isAnnotations;
    const isFavoritesView = readingListKind === 'favorites';
    const isCollectionView = readingListKind === 'collections' || readingListKind === 'collection';
    const isReadingList = isRecentReading || Boolean(readingListKind);
    const authorBackRef = useRef(null);
    const [canGoBackFromAuthor, setCanGoBackFromAuthor] = useState(false);
    const handleAuthorBackActionChange = useCallback(action => {
        authorBackRef.current = action;
        setCanGoBackFromAuthor(Boolean(action));
    }, []);
    const isAuthorDetail = readingListKind === 'authors' && canGoBackFromAuthor;
    const isCompletedList = readingListKind === 'completed';
    const isRecentList = isRecentReading || readingListKind.startsWith('recent-');
    const [recentListOptionsByKind, setRecentListOptionsByKind] = useState({});
    const recentListOptions = useMemo(() => recentListOptionsByKind[folderSource] || defaultRecentListOptions(folderSource), [folderSource, recentListOptionsByKind]);
    const [selectedCollectionId, setSelectedCollectionId] = useState('');
    const collectionFolderOriginRef = useRef(null);
    const collectionRootLocationRef = useRef(null);
    const pendingShelfLocationRef = useRef(null);
    const [collectionDialog, setCollectionDialog] = useState(null);
    const [listMembershipBusy, setListMembershipBusy] = useState(false);
    const listMembershipBusyRef = useRef(false);
    const [wishlistMembership, setWishlistMembership] = useState(null);
    const favoriteEntries = useMemo(() => normalizeFavorites(config || {}), [config?.folder_favorites, config?.favorites]);
    const favoriteFiles = useMemo(() => favoriteEntries.map(entry => ({
        ...entry,
        full_path: entry.path,
        folder_path: parentFolderPath(entry.path),
        title: entry.name,
        isDirectory: true,
        is_folder: true,
        size: 0,
        cover: '',
    })), [favoriteEntries]);
    const libraryEntriesKey = JSON.stringify(normalizeLibraryEntries(config || {}));
    const libraryEntries = useMemo(() => JSON.parse(libraryEntriesKey), [libraryEntriesKey]);
    const libraryPathsKey = JSON.stringify(libraryEntries.map(entry => entry.path));
    const libraries = useMemo(() => JSON.parse(libraryPathsKey), [libraryPathsKey]);
    const readingLibraryPathsRef = useRef(null);
    readingLibraryPathsRef.current = config && !config.library_data_prune_pending && Array.isArray(config.libraries) ? libraries : null;
    const catalogLanguage = config?.language || config?.lang || 'ko';
    const readingLists = useReadingLists(isCatalogView ? 'library-catalog' : readingListKind === 'collection' ? selectedCollectionId : readingListKind === 'wishlist' ? 'want-to-read' : readingListKind, t, isFavoritesView ? favoriteFiles : null, libraries, catalogLanguage);
    const { mutate: mutateList, refresh: refreshReadingList, refreshOverview: refreshReadingOverview } = readingLists;
    const readingListError = readingLists.error;
    const dashboardStatus = isDashboard && readingLists.catalogLoaded
        ? t('reading_lists.dashboard_status', [readingLists.catalogFiles.length.toLocaleString(catalogLanguage), libraries.length.toLocaleString(catalogLanguage)])
        : '';
    useEffect(() => {
        onPanelChange?.({ visible: isSidebarVisible, width: leftPanelWidth, dashboardStatus });
    }, [isSidebarVisible, leftPanelWidth, dashboardStatus, onPanelChange]);
    const catalogAuthors = useMemo(() => getAuthorCatalog(readingLists.catalogFiles, catalogLanguage), [readingLists.catalogFiles, catalogLanguage]);
    const authorProfileStore = useAuthorProfiles(catalogAuthors);
    const authorCount = catalogAuthors.length;
    const authorBookCount = useMemo(() => {
        const paths = new Set();
        for (const author of catalogAuthors) for (const file of author.books) paths.add(file.full_path || file.path);
        return paths.size;
    }, [catalogAuthors]);
    const { catalog: annotationCatalog, refresh: refreshAnnotations, deleteAnnotation } = useAnnotationCatalog(readingLists.catalogFiles);
    const annotationOriginRef = useRef(null);
    const activeCollection = readingLists.collections.find(collection => collection.id === selectedCollectionId);
    const readingListTitle = isFavoritesView ? t('folder.sidebar.favorites') : isRecentReading ? t('folder.recent.title')
        : isCompletedList ? t('dashboard.finished_shelf')
        : readingListKind === 'collection' ? activeCollection?.name || t('reading_lists.collections')
            : t(`reading_lists.${readingListKind.replaceAll('-', '_')}`);
    const [folderNavigation, setFolderNavigation] = useState({ entries: [], index: -1 });
    const folderNavigationRef = useRef(folderNavigation);
    const folderNavigationRequestRef = useRef(0);
    const upFolderPath = isReadingList ? '' : parentFolderPath(selectedFolderPath);
  const gotoPathInputRef = useRef(null);
  const gotoPathHistoryRef = useRef(gotoPathHistory);
  const textInputResolverRef = useRef(null);
  const closeTextInputDialog = useCallback((value = null) => {
    const resolver = textInputResolverRef.current;
    textInputResolverRef.current = null;
    setTextInputDialog(null);
    resolver?.(value);
  }, []);
  const requestTextInput = useCallback(options => new Promise(resolve => {
    textInputResolverRef.current?.(null);
    textInputResolverRef.current = resolve;
    setTextInputDialog({
      title: options?.title || '',
      message: options?.message || '',
      initialValue: options?.initialValue || '',
      inputId: options?.inputId || 'folder-text-input',
        validate: options?.validate,
    });
  }), []);
  const closeTopOverlay = useCallback(() => {
        if (ratingEditorTarget || collectionDialog) return true;
    if (moveConflict) return true;
    if (textInputDialog) {
      closeTextInputDialog(null);
      return true;
    }
    if (readiveTransferPaths) setReadiveTransferPaths(null);
    else if (showMultiRenameDialog) setShowMultiRenameDialog(false);
    else if (showFolderTagSearchDialog) setShowFolderTagSearchDialog(false);
    else if (showContentIndexDialog) setShowContentIndexDialog(false);
    else if (libraryMoveRequest) setLibraryMoveRequest(null);
    else if (seriesMovePreview) setSeriesMovePreview(null);
    else if (showLayoutDialog) setShowLayoutDialog(false);
    else if (showMissingDialog) setShowMissingDialog(false);
    else if (contextMenu) setContextMenu(null);
    else return false;
    return true;
  }, [
        ratingEditorTarget,
        collectionDialog,
    contextMenu,
    readiveTransferPaths,
    libraryMoveRequest,
    moveConflict,
    seriesMovePreview,
    textInputDialog,
    closeTextInputDialog,
    showFolderTagSearchDialog,
    showContentIndexDialog,
    showLayoutDialog,
    showMissingDialog,
    showMultiRenameDialog,
  ]);

  // --- 검색 상태 ---
    const handleSearchHistorySaveError = useCallback(error => {
        console.error('검색 기록 저장 실패:', error);
        showToast?.({ key: 'folder_search_history_save_error' });
    }, [showToast, t]);
    const {
        searchHistory,
        rememberSearchQuery,
        removeSearchQuery,
        clearSearchHistory,
    } = useFolderSearchHistory(config, saveConfig, handleSearchHistorySaveError);
  const [appliedSearchQuery, setAppliedSearchQuery] = useState('');
  const [searchSubmitToken, setSearchSubmitToken] = useState(0);
  const [searchResetToken, setSearchResetToken] = useState(0);
    const [searchHere, setSearchHere] = useState(false);
    const [searchWarning, setSearchWarning] = useState('');
  const [librarySearchResults, setLibrarySearchResults] = useState([]);
  const [librarySearchLoading, setLibrarySearchLoading] = useState(false);
  const [showContentIndexSearchHint, setShowContentIndexSearchHint] = useState(false);
  const [searchScope, setSearchScope] = useState(() => normalizeFolderSearchScope(config?.folder_search_scope));
  const [contentIndexStatus, setContentIndexStatus] = useState(null);
  const [contentIndexActionLoading, setContentIndexActionLoading] = useState(false);
  const contentIndexProgress = contentIndexStatus?.progress || {};
  const contentIndexRunning = Boolean(contentIndexStatus?.running || contentIndexProgress.running);
  const contentIndexButtonLabel = contentIndexRunning
    ? t('folder_content_index_running', [
      Number(contentIndexProgress.processed) || 0,
      Number(contentIndexProgress.total) || 0,
    ])
    : t('folder_content_index_manage');
  const searchInputRef = useRef(null);
  const librarySearchRequestRef = useRef(0);
  const folderTagRequestRef = useRef(0);
  const folderTagDatabaseScopes = useMemo(() => (
    libraries.length > 0
      ? libraries
      : (selectedFolderPath ? [selectedFolderPath] : [])
  ), [libraries, selectedFolderPath]);
  const folderTagDatabaseScopeKey = useMemo(
    () => JSON.stringify(folderTagDatabaseScopes),
    [folderTagDatabaseScopes],
  );
  const searchPlaceholder = isReadingList
    ? t(isRecentReading ? 'folder.recent.search' : 'reading_lists.search')
    : libraries.length === 0 || searchHere
      ? t('folder_search_ph')
      : searchScope === 'content'
        ? t('folder_search_content_ph')
        : searchScope === 'all'
          ? t('folder_search_all_ph')
          : t('folder_search_library_ph');
  const normalizedSearchQuery = appliedSearchQuery.trim();
  const isLibrarySearchActive = !isReadingList && normalizedSearchQuery.length > 0 && libraries.length > 0 && !searchHere;
  const applySearchQuery = useCallback(query => {
    setAppliedSearchQuery(query);
    setSearchSubmitToken(token => token + 1);
    setShowContentIndexSearchHint(false);
        rememberSearchQuery(query);
  }, [rememberSearchQuery]);
  const clearAppliedSearchQuery = useCallback(() => {
    setShowContentIndexSearchHint(false);
    setAppliedSearchQuery('');
  }, []);
  const openFolderTagSearch = useCallback(async () => {
    const requestId = folderTagRequestRef.current + 1;
    const hasCachedFacets = folderTagFacetScopeKey === folderTagDatabaseScopeKey;
    folderTagRequestRef.current = requestId;
    setShowFolderTagSearchDialog(true);
    setFolderTagLoading(!hasCachedFacets);
    try {
      const result = await window.electronAPI?.getLibraryTagFacets?.(folderTagDatabaseScopes);
      if (folderTagRequestRef.current !== requestId) return;
      setFolderTagCategories(Array.isArray(result?.categories) ? result.categories : []);
      setFolderTagDatabaseFileCount(Math.max(0, Number(result?.totalCount) || 0));
      setFolderTagFacetScopeKey(folderTagDatabaseScopeKey);
    } catch (error) {
      if (folderTagRequestRef.current !== requestId) return;
      console.error('태그 메타데이터 조회 실패:', error);
      showToast?.({ key: 'folder_tag_load_error', values: [error?.message || t('msg_failed')] });
    } finally {
      if (folderTagRequestRef.current === requestId) {
        setFolderTagLoading(false);
      }
    }
  }, [
    folderTagDatabaseScopeKey,
    folderTagDatabaseScopes,
    folderTagFacetScopeKey,
    showToast,
    t,
  ]);
  const applyFolderTagSearch = useCallback(async ({ selections, matchMode }) => {
    if (!Array.isArray(selections) || selections.length === 0) {
      folderTagRequestRef.current += 1;
      setFolderTagSelections([]);
      setFolderTagMatchMode(matchMode);
      setFolderTagSearchResults([]);
      setFolderTagResultScopeKey('');
      setFolderTagLoading(false);
      setShowFolderTagSearchDialog(false);
      return;
    }

    const requestId = folderTagRequestRef.current + 1;
    folderTagRequestRef.current = requestId;
    setFolderTagLoading(true);
    try {
      const rows = await window.electronAPI?.searchLibraryTags?.(
        folderTagDatabaseScopes,
        selections,
        matchMode,
      );
      if (folderTagRequestRef.current !== requestId) return;
      setFolderTagSelections(selections);
      setFolderTagMatchMode(matchMode);
      setFolderTagSearchResults(Array.isArray(rows) ? rows : []);
      setFolderTagResultScopeKey(folderTagDatabaseScopeKey);
      setShowFolderTagSearchDialog(false);
    } catch (error) {
      if (folderTagRequestRef.current !== requestId) return;
      console.error('태그 검색 실패:', error);
      showToast?.({ key: 'folder_tag_load_error', values: [error?.message || t('msg_failed')] });
    } finally {
      if (folderTagRequestRef.current === requestId) {
        setFolderTagLoading(false);
      }
    }
  }, [folderTagDatabaseScopeKey, folderTagDatabaseScopes, showToast, t]);
  const resetSearchQuery = useCallback(() => {
    setShowContentIndexSearchHint(false);
    setAppliedSearchQuery('');
    setSearchResetToken(token => token + 1);
  }, []);
  const handleSearchScopeChange = useCallback(value => {
    const nextScope = normalizeFolderSearchScope(value);
    setShowContentIndexSearchHint(false);
    setSearchScope(nextScope);
    setAppliedSearchQuery('');
    setLibrarySearchResults([]);
    saveConfig?.({ folder_search_scope: nextScope }).catch(error => {
      console.error('검색 범위 저장 실패:', error);
    });
  }, [saveConfig]);

  const refreshContentIndexStatus = useCallback(async () => {
    try {
      const status = await window.electronAPI?.getContentIndexStatus?.(libraries);
      if (status) setContentIndexStatus(status);
      return status;
    } catch (error) {
      console.error('내용 인덱스 상태 조회 실패:', error);
      showToast?.({ key: 'folder_content_index_error', values: [error?.message || t('msg_failed')] });
      return null;
    }
  }, [libraries, showToast, t]);

  const openContentIndexDialog = useCallback(() => {
    setShowContentIndexDialog(true);
    void refreshContentIndexStatus();
  }, [refreshContentIndexStatus]);

  const runContentIndexAction = useCallback(async force => {
    setContentIndexActionLoading(true);
    try {
      const status = await window.electronAPI?.startContentIndex?.(libraries, { force });
      if (status) setContentIndexStatus(status);
    } catch (error) {
      console.error('내용 인덱싱 실패:', error);
      showToast?.({ key: 'folder_content_index_error', values: [error?.message || t('msg_failed')] });
    } finally {
      setContentIndexActionLoading(false);
      void refreshContentIndexStatus();
    }
  }, [libraries, refreshContentIndexStatus, showToast, t]);

  const stopContentIndex = useCallback(async () => {
    try {
      await window.electronAPI?.stopContentIndex?.();
    } catch (error) {
      console.error('내용 인덱싱 중지 실패:', error);
    }
  }, []);

  const clearContentIndex = useCallback(async () => {
    setContentIndexActionLoading(true);
    try {
      const status = await window.electronAPI?.clearContentIndex?.();
      if (status) {
        setContentIndexStatus(status);
        setSearchSubmitToken(token => token + 1);
      }
    } catch (error) {
      console.error('내용 인덱스 삭제 실패:', error);
      showToast?.({ key: 'folder_content_index_error', values: [error?.message || t('msg_failed')] });
    } finally {
      setContentIndexActionLoading(false);
    }
  }, [showToast, t]);

  useEffect(() => window.electronAPI?.onContentIndexProgress?.(progress => {
    setContentIndexStatus(current => ({
      ...(current || {}),
      progress,
      running: Boolean(progress?.running),
    }));
  }), []);

  useEffect(() => {
    preparingDuplicatesRef.current = preparingDuplicates;
  }, [preparingDuplicates]);

  useEffect(() => {
    folderTagRequestRef.current += 1;
    setFolderTagSelections([]);
    setFolderTagCategories([]);
    setFolderTagDatabaseFileCount(0);
    setFolderTagSearchResults([]);
    setFolderTagLoading(false);
    setFolderTagFacetScopeKey('');
    setFolderTagResultScopeKey('');
    setShowFolderTagSearchDialog(false);
  }, [folderTagDatabaseScopeKey]);

  const scanOptions = useMemo(() => ({
    includeSubfolders,
    includeDirectories: true,
    enableDupCheck,
    dupFolders: config?.dup_check_folders || [],
    fastInitial: true,
  }), [includeSubfolders, enableDupCheck, config?.dup_check_folders]);

  const resetCoverPreviewQueue = useCallback(() => {
        coverPreviewQueueRef.current.reset();
        coverPreviewStore.clear();
  }, [coverPreviewStore]);

    useEffect(() => resetCoverPreviewQueue, [resetCoverPreviewQueue]);

    const coverPreviewScope = readingListKind === 'wishlist' || isCollectionView || isFavoritesView
        ? `reading-list:${readingListKind}:${selectedCollectionId}:${readingLists.previewRevision}`
        : isLibrarySearchActive || isReadingList ? '' : selectedFolderPath;

  useEffect(() => {
    selectedFolderPathRef.current = selectedFolderPath;
        coverPreviewQueueRef.current.setScope(coverPreviewScope);
    }, [coverPreviewScope, selectedFolderPath]);

  useEffect(() => {
    const nextHistory = normalizeGotoPathHistory(config?.folder_goto_history, runtimePlatform);
    gotoPathHistoryRef.current = nextHistory;
    setGotoPathHistory(nextHistory);
  }, [config?.folder_goto_history, runtimePlatform]);

  useEffect(() => {
    if (document.activeElement !== gotoPathInputRef.current) {
      setGotoPathDraft(selectedFolderPath);
    }
  }, [selectedFolderPath]);

  // 파일 데이터 가져오기 (캐시에서)
  const getCurrentFileData = useCallback(() => {
    if (!selectedFolderPath) return [];
    return getCachedFiles(selectedFolderPath, scanOptions) || [];
  }, [getCachedFiles, selectedFolderPath, scanOptions]);

  useEffect(() => {
    const requestId = librarySearchRequestRef.current + 1;
    librarySearchRequestRef.current = requestId;
    setSearchWarning('');
    if (!isLibrarySearchActive) {
      setLibrarySearchResults(current => current.length === 0 ? current : []);
      setLibrarySearchLoading(false);
      setShowContentIndexSearchHint(false);
      return undefined;
    }

    let disposed = false;
    setLibrarySearchLoading(true);
    setShowContentIndexSearchHint(false);
    const search = async () => {
      try {
        const metadataPromise = searchScope === 'content'
          ? Promise.resolve([])
          : window.electronAPI?.searchLibraryFiles?.(
            normalizedSearchQuery,
            libraries,
            { limit: LIBRARY_SEARCH_RESULT_LIMIT },
          );
        const contentPromise = searchScope === 'metadata'
          ? Promise.resolve([])
          : window.electronAPI?.searchLibraryContent?.(
            normalizedSearchQuery,
            libraries,
            { limit: CONTENT_SEARCH_RESULT_LIMIT },
          );
        const contentIndexStatusPromise = searchScope === 'metadata'
          ? Promise.resolve(null)
          : window.electronAPI?.getContentIndexStatus?.(libraries);
        const [metadataResult, contentResult, contentIndexStatusResult] = await Promise.allSettled([
          metadataPromise || Promise.resolve([]),
          contentPromise || Promise.resolve([]),
          contentIndexStatusPromise || Promise.resolve(null),
        ]);
        if (
          (searchScope === 'metadata' && metadataResult.status === 'rejected')
          || (searchScope === 'content' && contentResult.status === 'rejected')
          || (metadataResult.status === 'rejected' && contentResult.status === 'rejected')
        ) {
          throw metadataResult.reason || contentResult.reason;
        }
        if (metadataResult.status === 'rejected') {
          console.warn('메타데이터 검색 실패:', metadataResult.reason);
        }
        if (contentResult.status === 'rejected') {
          console.warn('내용 검색 실패:', contentResult.reason);
        }
        const metadataRows = metadataResult.status === 'fulfilled' ? metadataResult.value : [];
        const contentRows = contentResult.status === 'fulfilled' ? contentResult.value : [];
        const rows = mergeLibrarySearchResults(
          Array.isArray(metadataRows) ? metadataRows : [],
          Array.isArray(contentRows) ? contentRows : [],
        );
        const resolvedContentIndexStatus = contentIndexStatusResult.status === 'fulfilled'
          ? contentIndexStatusResult.value
          : null;
        const contentIndexIsEmpty = Boolean(resolvedContentIndexStatus)
          && (
            Number(resolvedContentIndexStatus.totalCount || 0) === 0
            || Number(resolvedContentIndexStatus.tokenCount || 0) === 0
          );
        const shouldShowContentIndexHint = searchScope !== 'metadata'
          && contentResult.status === 'fulfilled'
          && (contentIndexIsEmpty || rows.length === 0);
        if (
          disposed
          || librarySearchRequestRef.current !== requestId
        ) return;
        setSearchWarning(metadataResult.status === 'rejected' ? 'workspace.metadataSearchFailed'
            : contentResult.status === 'rejected' ? 'workspace.contentSearchFailed' : '');
        React.startTransition(() => {
          setLibrarySearchResults(current => (
            librarySearchRequestRef.current === requestId
              ? (Array.isArray(rows) ? rows : [])
              : current
          ));
          setShowContentIndexSearchHint(current => (
            librarySearchRequestRef.current === requestId
              ? shouldShowContentIndexHint
              : current
          ));
        });
        setLibrarySearchLoading(false);
      } catch (error) {
        if (
          !disposed
          && librarySearchRequestRef.current === requestId
        ) {
          console.error('라이브러리 검색 실패:', error);
          setSearchWarning('workspace.librarySearchFailed');
          if (searchScope !== 'metadata') {
            showToast?.({ key: 'folder_content_index_error', values: [error?.message || t('msg_failed')] });
          }
          React.startTransition(() => {
            setLibrarySearchResults(current => (
              librarySearchRequestRef.current === requestId ? [] : current
            ));
            setShowContentIndexSearchHint(current => (
              librarySearchRequestRef.current === requestId ? false : current
            ));
          });
          setLibrarySearchLoading(false);
        }
      }
    };
    void search();

    return () => {
      disposed = true;
    };
  }, [isLibrarySearchActive, libraries, normalizedSearchQuery, searchScope, searchSubmitToken, showToast, t]);

  useEffect(() => {
    const refreshViewerStatus = () => {
      setViewerStatusVersion(version => version + 1);
    };
    const handleStorage = event => {
      if (isViewerStatusStorageKey(event.key)) refreshViewerStatus();
    };
    window.addEventListener('storage', handleStorage);
    window.addEventListener('focus', refreshViewerStatus);
    return () => {
      window.removeEventListener('storage', handleStorage);
      window.removeEventListener('focus', refreshViewerStatus);
    };
  }, []);

    const loadRecentReading = useCallback(async () => {
        const requestId = ++recentReadingRequestRef.current;
        setRecentReadingLoading(true);
        try {
            const files = await window.electronAPI?.listRecentReading?.(RECENT_READING_LIMIT);
            if (requestId !== recentReadingRequestRef.current) return;
            setRecentReadingFiles(Array.isArray(files) ? files : []);
            setRecentReadingLoaded(true);
            setRecentReadingError(false);
        } catch (error) {
            if (requestId === recentReadingRequestRef.current) {
                setRecentReadingError(true);
                console.error('최근 읽은 항목 조회 실패:', error);
            }
        } finally {
            if (requestId === recentReadingRequestRef.current) setRecentReadingLoading(false);
        }
    }, []);

    useEffect(() => {
        void loadRecentReading();
        let refreshTimer = 0;
        const removeListener = window.electronAPI?.onRecentReadingChanged?.(() => {
            if (refreshTimer) window.clearTimeout(refreshTimer);
            refreshTimer = window.setTimeout(() => {
                refreshTimer = 0;
                void loadRecentReading();
            }, 150);
        });
        return () => {
            recentReadingRequestRef.current += 1;
            if (refreshTimer) window.clearTimeout(refreshTimer);
            removeListener?.();
        };
    }, [loadRecentReading]);

    const refreshActiveReadingList = useCallback(() => (
        isDashboard ? Promise.all([refreshReadingList(), refreshReadingOverview(), loadRecentReading()])
            : isRecentReading ? loadRecentReading() : refreshReadingList()
    ), [isDashboard, isRecentReading, loadRecentReading, refreshReadingList, refreshReadingOverview]);

  // 필터링된 파일 데이터
    const currentFolderEntries = useMemo(() => getCurrentFileData(), [getCurrentFileData]);
    const currentFolderFileData = useMemo(
        () => currentFolderEntries.filter(file => !file.isDirectory),
        [currentFolderEntries],
    );
  const isFolderTagSearchActive = folderTagSelections.length > 0
    && folderTagResultScopeKey === folderTagDatabaseScopeKey;
  const normalRawFileData = isCatalogView ? EMPTY_CATALOG_SELECTION : isReadingList
    ? isRecentReading ? recentReadingFiles : readingLists.files
    : isLibrarySearchActive
      ? librarySearchResults
      : currentFolderEntries;
  const activeRawFileData = useMemo(() => {
    if (isReadingList) return normalRawFileData;
    if (!isFolderTagSearchActive) return normalRawFileData;
    if (!isLibrarySearchActive) {
        if (!searchHere) return folderTagSearchResults;
        const activePaths = new Set(normalRawFileData.map(file => file.full_path || file.path));
        return folderTagSearchResults.filter(file => activePaths.has(file.full_path || file.path));
    }
    const searchResultPaths = new Set(librarySearchResults.map(file => file.full_path || file.path));
    return folderTagSearchResults.filter(file => searchResultPaths.has(file.full_path || file.path));
  }, [
    folderTagSearchResults,
    isFolderTagSearchActive,
    isLibrarySearchActive,
    isReadingList,
    librarySearchResults,
    searchHere,
    normalRawFileData,
  ]);
    const showingFolderList = !isReadingList && !isLibrarySearchActive && (!isFolderTagSearchActive || searchHere);
    const isListDuplicateScope = isReadingList || isLibrarySearchActive || isFolderTagSearchActive;
    const listDuplicateScopeKey = JSON.stringify([
        folderSource, selectedCollectionId, isReadingList ? '' : selectedFolderPath,
        isLibrarySearchActive ? normalizedSearchQuery : '',
        isFolderTagSearchActive ? [folderTagSelections, folderTagMatchMode] : [],
    ]);
    const onListDuplicateError = useCallback(error => {
        showToast?.(`${t('msg_failed')}: ${error.message}`);
    }, [showToast, t]);
    const listDuplicateCheck = useListDuplicateCheck({
        files: isListDuplicateScope ? activeRawFileData : undefined,
        enabled: isListDuplicateScope && enableDupCheck,
        scopeKey: listDuplicateScopeKey,
        dupFolders: config?.dup_check_folders || [],
        onError: onListDuplicateError,
    });
    const refreshListDuplicates = listDuplicateCheck.refresh;
    const activeDuplicateFileData = isListDuplicateScope ? listDuplicateCheck.files : activeRawFileData;
    const readingScopeRef = useRef(null);
    const readingFilesScope = useMemo(() => {
        const scopeKey = `${folderSource}:${selectedFolderPath}`;
        const previous = readingScopeRef.current;
        if (previous?.scopeKey === scopeKey && sameReadingStateFiles(previous.files, activeRawFileData)) return previous.files;
        // Retain just the identity of a large scope. The initial scan's full rows
        // and cover cache can then be collected once metadata arrives.
        const files = activeRawFileData.length > 3000
            ? activeRawFileData.map(file => ({ path: file.full_path || file.path, isDirectory: file.isDirectory }))
            : activeRawFileData;
        readingScopeRef.current = { scopeKey, files };
        return files;
    }, [activeRawFileData, folderSource, selectedFolderPath]);
    const currentReadingScopeRef = useRef(readingFilesScope);
    currentReadingScopeRef.current = readingFilesScope;
    const readingFilesScopeKey = `${folderSource}:${selectedFolderPath}`;
    const currentReadingScopeKeyRef = useRef(readingFilesScopeKey);
    currentReadingScopeKeyRef.current = readingFilesScopeKey;
    const readingStatesLoaderRef = useRef(null);
    const [readingStatesSnapshot, setReadingStatesSnapshot] = useState(null);
    useEffect(() => {
        if (!window.electronAPI?.getReadingStates) return undefined;
        const loader = createFolderReadingStatesLoader({
            platform: runtimePlatform,
            request: paths => window.electronAPI.getReadingStates(paths),
            onChange: setReadingStatesSnapshot,
            isCurrent: files => currentReadingScopeRef.current === files,
        });
        readingStatesLoaderRef.current = loader;
        loader.setFiles(currentReadingScopeRef.current, currentReadingScopeKeyRef.current);
        const removeListener = window.electronAPI.onRecentReadingChanged?.(event => loader.refresh(event));
        const refresh = () => loader.refresh();
        window.addEventListener('focus', refresh);
        return () => {
            loader.dispose();
            if (readingStatesLoaderRef.current === loader) readingStatesLoaderRef.current = null;
            removeListener?.();
            window.removeEventListener('focus', refresh);
        };
    }, [runtimePlatform]);
    useEffect(() => {
        readingStatesLoaderRef.current?.setFiles(readingFilesScope, readingFilesScopeKey);
    }, [readingFilesScope, readingFilesScopeKey]);
    const viewerStatusReader = useMemo(() => createViewerStatusReader(), [viewerStatusVersion]);
    const mapViewerStatus = useMemo(() => createCachedViewerStatusMapper(viewerStatusReader), [viewerStatusReader]);
    const dashboardRecentFiles = useMemo(() => isDashboard
        ? recentReadingFiles.map(file => mapViewerStatus(file, file.readingState))
        : EMPTY_CATALOG_SELECTION, [isDashboard, mapViewerStatus, recentReadingFiles]);
    const getReadingStatePathKey = useMemo(() => createReadingStatePathKeyResolver(runtimePlatform), [runtimePlatform]);
    const lastStatusRows = useRef(null);
  const fileDataWithViewerStatus = useMemo(() => {
    if (activeDuplicateFileData.length === 0) {
        lastStatusRows.current = null;
        return activeDuplicateFileData;
    }
    const reader = viewerStatusReader;
    const statesByPath = readingStatesSnapshot?.files === readingFilesScope ? readingStatesSnapshot.statesByPath : null;
    const rows = activeDuplicateFileData.map(file => {
        if (file.isDirectory) return file;
        const pathKey = statesByPath ? getReadingStatePathKey(file) : null;
        if (!isRecentReading) return mapViewerStatus(file, statesByPath?.has(pathKey) ? statesByPath.get(pathKey) : file.readingState);
        const readingFile = statesByPath?.has(pathKey) ? { ...file, readingState: statesByPath.get(pathKey) } : file;
        return attachViewerStatus(
            isRecentReading
                ? {
                    ...readingFile,
                    recentReadingText: recentReadingTimeText(
                        file.lastReadAt,
                        t,
                        Date.now(),
                        config?.language || config?.lang || 'ko',
                    ),
                }
                : readingFile,
            reader,
        );
    });
    // A batch that only confirms missing reading records leaves the visible
    // rows unchanged. Avoid rebuilding all filter counts, groups and jump keys.
    const previous = lastStatusRows.current;
    if (previous?.length === rows.length && rows.every((file, index) => previous[index] === file)) return previous;
    lastStatusRows.current = rows;
    return rows;
  }, [activeDuplicateFileData, config?.lang, config?.language, getReadingStatePathKey, isRecentReading, mapViewerStatus, readingFilesScope, readingStatesSnapshot, t, viewerStatusReader]);
  const localSearchQuery = isLibrarySearchActive ? '' : appliedSearchQuery;
    const recentListExtensions = useMemo(() => isRecentList ? [...new Set([
        ...activeRawFileData.map(recentListExtension), recentListOptions.extension,
    ].filter(Boolean))].sort() : [], [activeRawFileData, isRecentList, recentListOptions.extension]);
    const matchingFileData = useMemo(() => {
        const files = filterFolderFiles(fileDataWithViewerStatus, {
            query: localSearchQuery,
            metadataMissingOnly: (!isReadingList || isCollectionView || isFavoritesView) && metadataMissingOnly,
            filesOnly: (!isReadingList || isCollectionView || isFavoritesView) && filesOnly,
        });
        return isRecentList ? filterRecentListFiles(files, folderSource, recentListOptions) : files;
    }, [fileDataWithViewerStatus, filesOnly, folderSource, isCollectionView, isFavoritesView, isReadingList, isRecentList, localSearchQuery, metadataMissingOnly, recentListOptions]);
    const browseScope = JSON.stringify([folderSource, isReadingList ? '' : selectedFolderPath, selectedCollectionId]);
    const showBrowseFilters = !isReadingList || isFavoritesView || isCollectionView;
    const browseIndex = useMemo(() => createFolderCharacterIndexBuilder(catalogLanguage), [catalogLanguage]);
    const browseChoices = useMemo(() => showBrowseFilters
        ? browseFilterChoices(matchingFileData, browseIndex) : null, [showBrowseFilters, matchingFileData, browseIndex]);
    const activeBrowseSelection = browseSelection.scope === browseScope ? browseSelection : {};
    const filteredFileData = useMemo(() => showBrowseFilters && browseSelection.scope === browseScope
        ? browseFilter(matchingFileData, browseSelection, browseIndex.labelFor)
        : matchingFileData, [browseScope, showBrowseFilters, matchingFileData, browseSelection, browseIndex]);
    const groupScope = JSON.stringify([browseScope, groupKey]);
  const folderTagSearchButtonLabel = folderTagSelections.length > 0
    ? `${t('folder_tag_search_button_title')} · ${t('folder_tag_selected_count', [folderTagSelections.length])}`
    : t('folder_tag_search_button_title');

  const handleVisibleFilesChange = useCallback((visibleFiles = []) => {
        if (!coverPreviewScope) return;
        if (!window.electronAPI?.getFilePreview && readingListKind !== 'collections') return;
        const queue = coverPreviewQueueRef.current;
        queue.setScope(coverPreviewScope);
        const files = Array.isArray(visibleFiles) ? visibleFiles : [];
        if (readingListKind === 'wishlist' || isCollectionView || isFavoritesView) {
            queue.enqueue(files.filter(file => file.isDirectory && file.exists !== false), {
                updateFilePreview: readingLists.updateFilePreview,
            });
            return;
        }
        queue.enqueue(files.map(file => coverPreviewStore.resolve(file)), {
            folderPath: selectedFolderPath,
            scanOptions,
            updateCachedFiles,
        });
    }, [coverPreviewScope, coverPreviewStore, isCollectionView, isFavoritesView, readingListKind, readingLists.updateFilePreview, scanOptions, selectedFolderPath, updateCachedFiles]);
  const savedLayouts = useMemo(
    () => normalizeSavedLayouts(config?.folder_saved_layouts),
    [config?.folder_saved_layouts],
  );
    const groupFiles = useMemo(() => createFolderGroupingCache(), []);
  const unfoldedFileData = useMemo(
    () => isRecentList || isCompletedList
      ? [{ name: '', files: isCompletedList ? filteredFileData : sortRecentListFiles(filteredFileData, recentListOptions) }]
      : readingListKind && !isCollectionView && !isFavoritesView
        ? groupFiles(filteredFileData, 'none', 'readingListAddedAt', 'desc')
      : groupFiles(filteredFileData, groupKey, sortKey, sortOrder, {
          fallbackGroupName: t('folder_group_uncategorized'),
        }),
    [filteredFileData, groupFiles, groupKey, isCollectionView, isCompletedList, isFavoritesView, isRecentList, readingListKind, recentListOptions, sortKey, sortOrder, t],
  );
    const groupedFileData = useMemo(() => foldFileGroups(unfoldedFileData,
        foldedGroups.scope === groupScope ? foldedGroups.names : null), [unfoldedFileData, foldedGroups, groupScope]);
    const toggleFileGroup = useCallback(name => {
        setFoldedGroups(current => ({
            scope: groupScope,
            names: nextCollapsedGroups(current.scope === groupScope ? current.names : [], name),
        }));
    }, [groupScope]);
  const displayedFileData = useMemo(
    () => groupedFileData.length === 1 ? groupedFileData[0].files : groupedFileData.flatMap(group => group.files),
    [groupedFileData],
  );
    const characterIndexLocale = typeof navigator !== 'undefined'
        ? navigator.language
        : config?.language || config?.lang || 'ko';
    const buildCharacterIndex = useMemo(() => createFolderCharacterIndexBuilder(characterIndexLocale), [characterIndexLocale]);
    const characterIndexEntries = useMemo(
        () => buildCharacterIndex(displayedFileData),
        [buildCharacterIndex, displayedFileData],
    );

  // --- 선택 상태 ---
  const {
    fileLookup,
    selectedFileSet,
    selectedFiles,
    activeSelectedPath,
    selectedFileData,
    selectFile,
    toggleFile,
    rangeSelect,
    clearSelection,
    selectAll,
    deselectAll,
    invertSelection,
    selectPaths,
    moveActiveSelection,
  } = useFileSelection(displayedFileData);

    useEffect(() => {
        const shareArtwork = ({ detail }) => {
            if (!(detail?.entries instanceof Map) || !Array.isArray(detail.paths)) return;
            for (const path of detail.paths.slice(0, 50)) {
                const file = fileLookup.getFile(path);
                if (!file || file.isDirectory) continue;
                const preview = coverPreviewStore.resolve(file);
                detail.entries.set(path, { cover: preview.cover, size: preview.size });
            }
        };
        window.addEventListener('bookmanager:tool-artwork', shareArtwork);
        return () => window.removeEventListener('bookmanager:tool-artwork', shareArtwork);
    }, [fileLookup, coverPreviewStore]);
    const { remaining, selectedFilesTotalBytes, selectedFileBytes, selectedEntryObjects, selectedFileObjects, hasSelectedDirectories } = useMemo(
        () => summarizeFolderSelection(displayedFileData, selectedFiles, selectedFileSet, fileLookup),
        [displayedFileData, selectedFiles, selectedFileSet, fileLookup],
    );
    useEffect(() => {
        if (scanning || folderLocationRestoreRef.current || !remaining) return;
        selectPaths(remaining, { activePath: activeSelectedPath });
    }, [scanning, remaining, selectPaths, activeSelectedPath]);
    const changeBrowseFilters = useCallback(next => {
        clearSelection();
        setBrowseSelection({ ...next, scope: browseScope });
        setFoldedGroups({});
        const scroller = viewContainerRef.current?.querySelector('.file-table-container, .thumbnail-grid, .tile-grid');
        if (scroller) scroller.scrollTop = 0;
    }, [clearSelection, browseScope]);
    const clearBrowseFilters = useCallback(() => {
        changeBrowseFilters({});
        setMetadataMissingOnly(false);
        setFilesOnly(false);
        setFolderTagSelections([]);
        setFolderTagSearchResults([]);
        resetSearchQuery();
    }, [changeBrowseFilters, resetSearchQuery]);
    const changeRecentListOptions = useCallback(patch => {
        clearSelection();
        setRecentListOptionsByKind(current => ({
            ...current,
            [folderSource]: { ...(current[folderSource] || defaultRecentListOptions(folderSource)), ...patch },
        }));
    }, [clearSelection, folderSource]);
    const resetRecentListOptions = useCallback(() => {
        changeRecentListOptions(defaultRecentListOptions(folderSource));
        resetSearchQuery();
        showToast?.({ key: 'reading_lists.filters_reset' });
    }, [changeRecentListOptions, folderSource, resetSearchQuery, showToast]);
  const activeSelectedFile = selectedFileData();
    const {
        file: authorBookFile, selectedPath: authorBookPath, selectFile: selectAuthorBookFile,
        patchFiles: patchAuthorBooks, error: authorBookError,
    } = useAuthorBookDetails({
        enabled: isAuthorDetail,
        scopeKey: JSON.stringify([libraryPathsKey, localSearchQuery]),
        revision: readingLists.previewRevision,
    });
    const handleAuthorBookSelect = useCallback(file => {
        selectAuthorBookFile(file);
        if (file) setIsDetailPanelCollapsed(false);
    }, [selectAuthorBookFile]);
    const detailSelectedFile = isDashboard ? null : isCatalogView
        ? (authorBookFile ? mapViewerStatus(authorBookFile, authorBookFile.readingState) : null)
        : activeSelectedFile?.collectionId ? null : activeSelectedFile || null;
    const hasBatchSelection = !isCatalogView && selectedEntryObjects.length > 1;
    const showDetailPanel = Boolean(detailSelectedFile)
        || (!isCatalogView && readingListKind !== 'collections' && filteredFileData.length > 0);
    useEffect(() => {
        if (authorBookError) showToast?.({ key: 'reading_lists.book_details_failed' });
    }, [authorBookError, showToast, t]);
    const fitFirstRow = !manualDetailHeight && !isCatalogView && !isDetailPanelRight && viewMode !== 'table';
    const preferredDetailHeight = resolveDetailHeight(detailPanelHeight, contentAreaHeight);
    const fittedDetailHeight = !manualDetailHeight && detailSelectedFile && !hasBatchSelection
        ? clampDetailHeight(Math.min(preferredDetailHeight, detailContentHeight), contentAreaHeight)
        : preferredDetailHeight;
    const visibleDetailPanelHeight = fitFirstRow
        ? fitAutoDetailHeight(fittedDetailHeight, contentAreaHeight, firstRowHeight)
        : fittedDetailHeight;
    const countHiddenFolders = showingFolderList && filesOnly && !isFolderTagSearchActive
        && !localSearchQuery && !metadataMissingOnly && !activeBrowseSelection.initial
        && !activeBrowseSelection.formats?.length && !activeBrowseSelection.status;
    const totalEntries = countHiddenFolders ? currentFolderEntries : filteredFileData;
    const folderTotals = useMemo(() => {
        const totals = summarizeFolderContents(totalEntries, { recursive: showingFolderList });
        return countHiddenFolders ? { ...totals, folderCount: 0 } : totals;
    }, [totalEntries, showingFolderList, countHiddenFolders]);
    const { folderCount } = folderTotals;
    const itemScale = itemScales[viewMode] || DEFAULT_VIEW_SCALE;
  const scaleMax = MAX_VIEW_SCALE_BY_MODE[viewMode] || MAX_VIEW_SCALE_BY_MODE.table;

    const folderLocationLayoutKey = JSON.stringify([sortKey, sortOrder, groupKey, itemScale, includeSubfolders, filesOnly, localSearchQuery, metadataMissingOnly, browseSelection, foldedGroups, viewContainerWidth]);
    folderLocationContextRef.current = { isReadingList, isLibrarySearchActive, selectedFiles, activeSelectedPath, viewMode, layoutKey: folderLocationLayoutKey };
    const captureShelfLocation = useCallback(revealPath => {
        const scroller = viewContainerRef.current?.querySelector('.file-table-container, .thumbnail-grid, .tile-grid');
        const context = folderLocationContextRef.current;
        if (!scroller || !context.isReadingList) return null;
        return {
            revealPath,
            selectedPaths: context.selectedFiles.includes(revealPath) ? context.selectedFiles : [revealPath],
            query: searchInputRef.current?.value || '',
            viewMode: context.viewMode,
            scrollTop: scroller.scrollTop,
            scrollLeft: scroller.scrollLeft,
        };
    }, []);
    const rememberCurrentFolderLocation = useCallback(() => {
        const context = folderLocationContextRef.current;
        const folderPath = selectedFolderPathRef.current;
        if (!folderPath || context.isReadingList || context.isLibrarySearchActive || folderLocationRestoreRef.current) return;
        const scroller = viewContainerRef.current?.querySelector('.file-table-container, .thumbnail-grid, .tile-grid');
        if (!scroller) return;
        rememberFolderLocation(folderLocationsRef.current, folderPath, {
            selectedPaths: context.selectedFiles,
            activePath: context.activeSelectedPath,
            viewMode: context.viewMode,
            layoutKey: context.layoutKey,
            scrollTop: scroller.scrollTop,
            scrollLeft: scroller.scrollLeft,
            scrollTops: { ...viewScrollPositionsRef.current, [context.viewMode]: scroller.scrollTop },
        });
    }, []);

    const cancelFolderLocationRestore = useCallback(() => {
        folderLocationRestoreRef.current = null;
        setFolderLocationRestore(null);
        setCharacterIndexNavigation(null);
    }, []);

    const handleCharacterIndexNavigate = useCallback(entry => {
        if (fileLookup.getIndex(entry.path) === undefined) return;
        const scroller = viewContainerRef.current?.querySelector('.file-table-container, .thumbnail-grid, .tile-grid');
        if (!scroller) return;
        cancelFolderLocationRestore();
        setCharacterIndexNavigation({
            id: ++folderLocationSequenceRef.current,
            revealPath: entry.path,
            revealAlign: 'start',
            scrollTop: scroller.scrollTop,
            scrollLeft: scroller.scrollLeft,
            files: displayedFileData,
            viewMode,
        });
    }, [cancelFolderLocationRestore, fileLookup, displayedFileData, viewMode]);

    const prepareFolderLocationRestore = useCallback((folderPath, options = {}) => {
        rememberCurrentFolderLocation();
        const location = getFolderLocation(folderLocationsRef.current, folderPath) || {};
        const request = {
            id: ++folderLocationSequenceRef.current,
            folderPath,
            location,
            revealPath: options.revealPath || '',
            ready: false,
        };
        viewScrollPositionsRef.current = { table: 0, tile: 0, thumbnail: 0, ...location.scrollTops };
        folderLocationRestoreRef.current = request;
        setFolderLocationRestore(request);
        return request;
    }, [rememberCurrentFolderLocation]);

    const completeFolderLocationScan = useCallback(request => {
        if (folderLocationRestoreRef.current !== request || selectedFolderPathRef.current !== request.folderPath) return;
        const readyRequest = { ...request, ready: true };
        folderLocationRestoreRef.current = readyRequest;
        setFolderLocationRestore(readyRequest);
    }, []);

    const navigationRestore = useMemo(() => {
        if (!folderLocationRestore?.ready || folderLocationRestore.folderPath !== selectedFolderPath || isReadingList) return null;
        return {
            id: folderLocationRestore.id,
            ...resolveFolderLocation(folderLocationRestore.location, displayedFileData, {
                viewMode,
                layoutKey: folderLocationLayoutKey,
                revealPath: folderLocationRestore.revealPath,
            }),
        };
    }, [displayedFileData, folderLocationLayoutKey, folderLocationRestore, isReadingList, selectedFolderPath, viewMode]);

    useEffect(() => {
        if (!navigationRestore || restoredFolderSelectionRef.current === navigationRestore.id) return;
        restoredFolderSelectionRef.current = navigationRestore.id;
        selectPaths(navigationRestore.selectedPaths, { activePath: navigationRestore.activePath });
    }, [navigationRestore, selectPaths]);

    const handleNavigationRestore = useCallback(id => {
        setCharacterIndexNavigation(current => current?.id === id ? null : current);
        if (folderLocationRestoreRef.current?.id !== id) return;
        cancelFolderLocationRestore();
    }, [cancelFolderLocationRestore]);

    useEffect(() => {
        if (isReadingList || !selectedFolderPath) cancelFolderLocationRestore();
    }, [cancelFolderLocationRestore, isReadingList, selectedFolderPath]);

    const saveFolderPage = useCallback((source, collectionId = '', folderPath = '', libraryRoot = false) => {
        restoredFolderPathRef.current = true;
        const updates = {
            folder_last_source: source,
            folder_last_collection_id: source === 'collection' ? collectionId : '',
            ...(source === 'folder' && folderPath ? { folder_last_path: folderPath } : {}),
            ...(libraryRoot && folderPath ? { last_selected_library: folderPath } : {}),
        };
        saveConfig?.(updates).catch(error => {
            console.error('마지막 탐색 페이지 저장 실패:', error);
        });
    }, [saveConfig]);

  const handleSelectRecentReading = useCallback(() => {
    pendingShelfLocationRef.current = null;
    collectionFolderOriginRef.current = null;
    rememberCurrentFolderLocation();
    cancelFolderLocationRestore();
    folderNavigationRequestRef.current += 1;
    setFolderSource('recent-reading');
    saveFolderPage('recent-reading');
    clearSelection();
    resetSearchQuery();
    void loadRecentReading();
  }, [cancelFolderLocationRestore, clearSelection, loadRecentReading, rememberCurrentFolderLocation, resetSearchQuery, saveFolderPage]);

    const handleSelectReadingList = useCallback((kind, collectionId = '', source = 'navigation', returning = null) => {
        if (kind === 'annotations' && !isAnnotations) {
            annotationOriginRef.current = source ? { kind: folderSource, collectionId: selectedCollectionId } : null;
        }
        if (kind === 'collection' && readingListKind === 'collections') {
            collectionRootLocationRef.current = captureShelfLocation(`collection://${collectionId}`);
        } else if (kind !== 'collection') {
            collectionRootLocationRef.current = null;
        }
        pendingShelfLocationRef.current = returning ? { ...returning, kind, collectionId } : null;
        collectionFolderOriginRef.current = null;
        rememberCurrentFolderLocation();
        cancelFolderLocationRestore();
        folderNavigationRequestRef.current += 1;
        setFolderSource(kind);
        if (source && kind !== readingListKind && ['dashboard', 'authors', 'annotations'].includes(kind)) {
            trackTelemetry('menu_opened', { menu: kind, source });
        }
        setSelectedCollectionId(collectionId);
        saveFolderPage(kind, collectionId);
        clearSelection();
        resetSearchQuery();
        if (returning?.query) setAppliedSearchQuery(returning.query);
        setContextMenu(null);
        if (kind === readingListKind && collectionId === selectedCollectionId && !['dashboard', 'authors', 'annotations'].includes(kind)) void refreshReadingList();
    }, [cancelFolderLocationRestore, captureShelfLocation, clearSelection, folderSource, isAnnotations, readingListKind, refreshReadingList, rememberCurrentFolderLocation, resetSearchQuery, saveFolderPage, selectedCollectionId]);

    const handleSearchAuthor = useCallback(name => {
        authorBackRef.current?.();
        handleSelectReadingList('authors');
        setAppliedSearchQuery(name);
    }, [handleSelectReadingList]);

    const changeListMembership = useCallback(async (action, paths, { preserveSelection = false } = {}) => {
        if (!paths.length || listMembershipBusyRef.current) return;
        listMembershipBusyRef.current = true;
        setListMembershipBusy(true);
        try {
            const result = await mutateList({ operation: action.endsWith('-remove') ? 'remove' : 'add', paths, id: action.startsWith('wishlist-') ? 'want-to-read' : selectedCollectionId });
            const partial = membershipSummary(result, t);
            if (!preserveSelection && !result.pendingCount && !result.errors?.length) clearSelection();
            if (partial) {
                showToast?.(partial);
                return;
            }
            const message = action.endsWith('-remove') ? 'removed' : result.matchedCount === 0 ? 'no_books' : 'added';
            showToast?.({ key: `reading_lists.${action.startsWith('wishlist-') ? `wishlist_${message}` : message}`, values: [result.changes] });
        } catch (error) {
            showToast?.(error.message || t('reading_lists.save_failed'));
        } finally {
            listMembershipBusyRef.current = false;
            setListMembershipBusy(false);
        }
    }, [clearSelection, mutateList, selectedCollectionId, showToast, t]);

    const removeRecentReading = useCallback(async filePath => {
        if (!filePath) return;
        const result = await window.electronAPI?.removeRecentReading?.(filePath);
        if (result?.success !== false) {
            recentReadingRequestRef.current += 1;
            setRecentReadingLoading(false);
            setRecentReadingFiles(current => current.filter(file => (file.full_path || file.path) !== filePath));
            clearSelection();
        }
    }, [clearSelection]);

    const clearRecentReading = useCallback(async () => {
        if (recentReadingFiles.length === 0) return;
        const response = await window.electronAPI?.showMessage?.({
            type: 'question',
            title: t('folder.recent.clear'),
            message: t('folder.recent.clear_confirm'),
            buttons: 'yes-no',
            defaultChoice: 'no',
            language: config?.language || config?.lang || 'ko',
        });
        if (response !== 'yes') return;
        const result = await window.electronAPI?.clearRecentReading?.();
        if (result?.success !== false) {
            recentReadingRequestRef.current += 1;
            setRecentReadingLoading(false);
            setRecentReadingFiles([]);
            clearSelection();
        }
    }, [clearSelection, config?.lang, config?.language, recentReadingFiles.length, t]);

  useEffect(() => {
    if (isLibrarySearchActive || isReadingList) clearSelection();
  }, [clearSelection, isLibrarySearchActive, isReadingList, normalizedSearchQuery, searchSubmitToken]);

    useEffect(() => {
        const request = pendingShelfLocationRef.current;
        if (!request || readingListKind !== request.kind || selectedCollectionId !== request.collectionId) return;
        if (!readingLists.listLoaded && !readingLists.error) return;
        pendingShelfLocationRef.current = null;
        if (readingLists.error) return;
        const paths = request.selectedPaths.filter(path => fileLookup.getIndex(path) !== undefined);
        selectPaths(paths, { activePath: request.revealPath });
        setCharacterIndexNavigation({
            id: ++folderLocationSequenceRef.current,
            files: displayedFileData,
            viewMode,
            scrollTop: request.viewMode === viewMode ? request.scrollTop : 0,
            scrollLeft: request.viewMode === viewMode ? request.scrollLeft : 0,
            revealPath: request.revealPath,
        });
    }, [readingListKind, selectedCollectionId, readingLists.listLoaded, readingLists.error, displayedFileData, fileLookup, selectPaths, viewMode]);

  useEffect(() => {
    if (!config || restoredLayoutRef.current) return;
    const mainWidth = mainAreaRef.current?.clientWidth || 1200;
    setLeftPanelWidth(resolveSidebarWidth(config.folder_left_panel_width ?? (onPanelChange ? 224 : undefined), mainWidth));
    setDetailPanelHeight(config.folder_detail_panel_height);
    setDetailPanelPosition(normalizeDetailPanelPosition(config.folder_detail_panel_position));
    setDetailPanelWidth(config.folder_detail_panel_width);
    restoredLayoutRef.current = true;
  }, [config]);

  useEffect(() => {
    if (!config || restoredColumnLayoutRef.current) return;
    setColumnLayout(normalizeColumnLayout(config.folder_column_layout));
    restoredColumnLayoutRef.current = true;
  }, [config]);

  useEffect(() => {
    if (!config || restoredViewSettingsRef.current) return;
    setViewMode(normalizeViewMode(config.folder_view_mode));
    setItemScales(normalizeViewScales(config.folder_item_scales));
    setSortKey(config.folder_sort_key || 'name');
    setSortOrder(config.folder_sort_order === 'desc' ? 'desc' : 'asc');
    setGroupKey(config.folder_group_key || 'none');
    restoredViewSettingsRef.current = true;
  }, [config]);

  useEffect(() => {
    if (!restoredViewSettingsRef.current) return undefined;
    const timer = window.setTimeout(() => {
      saveConfigWithNotice({
        folder_view_mode: viewMode,
        folder_item_scales: normalizeViewScales(itemScales),
        folder_sort_key: sortKey,
        folder_sort_order: sortOrder,
        folder_group_key: groupKey,
      });
    }, 250);
    return () => window.clearTimeout(timer);
  }, [groupKey, itemScales, saveConfigWithNotice, sortKey, sortOrder, viewMode]);

  const updateRightPanelWidth = useCallback(() => {
    const panel = rightPanelRef.current;
    if (!panel) return;
    const width = Math.max(320, Math.round(panel.clientWidth || 900));
    setRightPanelWidth(current => current === width ? current : width);
  }, []);

  const updateViewContainerWidth = useCallback(() => {
    const container = viewContainerRef.current;
    if (!container) return;
    const width = Math.max(320, Math.round(container.clientWidth || 900));
    setViewContainerWidth(current => current === width ? current : width);
    const panel = rightPanelRef.current;
    if (!panel || !panel.clientHeight) return;
    const barHeight = panel.querySelector('.right-bottom-bar')?.offsetHeight || 0;
    const top = container.getBoundingClientRect().top - panel.getBoundingClientRect().top - panel.clientTop;
    setContentAreaHeight(Math.max(0, Math.floor(panel.clientHeight - top - barHeight)));
  }, []);

  useEffect(() => {
    const updateWidth = () => {
      if (!panelResizingRef.current) updateRightPanelWidth();
    };
    updateWidth();
    const panel = rightPanelRef.current;
    if (!panel) return undefined;
    if (typeof ResizeObserver !== 'function') {
      window.addEventListener('resize', updateWidth);
      return () => window.removeEventListener('resize', updateWidth);
    }
    const observer = new ResizeObserver(updateWidth);
    observer.observe(panel);
    return () => observer.disconnect();
  }, [isSidebarVisible, updateRightPanelWidth]);

  useEffect(() => {
    const updateWidth = () => {
      if (!panelResizingRef.current) updateViewContainerWidth();
    };
    updateWidth();
    const container = viewContainerRef.current;
    if (!container) return undefined;
    if (typeof ResizeObserver !== 'function') {
      window.addEventListener('resize', updateWidth);
      return () => window.removeEventListener('resize', updateWidth);
    }
    const observer = new ResizeObserver(updateWidth);
    observer.observe(container);
    if (rightPanelRef.current) observer.observe(rightPanelRef.current);
    return () => observer.disconnect();
  }, [isSidebarVisible, updateViewContainerWidth, viewMode]);

  useEffect(() => {
    const removeProgress = window.electronAPI?.onTaskProgress?.(data => {
      if (data?.task === 'folder:scan') {
        return;
      }
      if (data?.task !== 'folder:updateIndex') return;
      const work = currentLibraryWork();
      if (!matchesLibraryRequest(work?.requestId, data) || data.phase === 'idle') return;
      const progress = Math.max(0, Math.min(100, Number(data.progress) || 0));
      const activeLibraryScanKey = activeLibraryScanKeyRef.current;
      const nowMs = Date.now();
      if (activeLibraryScanKey && nowMs - libraryScanUiHeartbeatRef.current >= 5000) {
        libraryScanUiHeartbeatRef.current = nowMs;
        const checkedAt = new Date(nowMs).toISOString();
        setLibraryScanStateMap(prev => {
          const current = prev[activeLibraryScanKey];
          if (!current || current.status !== 'scanning') return prev;
          return {
            ...prev,
            [activeLibraryScanKey]: {
              ...current,
              status: 'scanning',
              needsScan: false,
              lastCheckedAt: checkedAt,
            },
          };
        });
      }
      const isMetadataOnlyMode = work.libraryTaskMode === 'metadata';
      const fallbackMessage = isMetadataOnlyMode
        ? t('folder_optimizing', [0, 0])
        : t('dup_scan_start');
      const message = data.message || fallbackMessage;
      const libraryPhase = isMetadataOnlyMode
        ? 'metadata'
        : data.libraryPhase || 'indexing';
      libraryPhaseRef.current = libraryPhase;
      setDuplicatePreparationStatus(message);
      setDuplicatePreparationProgress(progress);
      if (data.currentFile || data.currentFileName) {
        folderStatusItemRef.current = {
          currentItem: data.currentFile || folderStatusItemRef.current.currentItem,
          currentItemName: data.currentFileName || data.currentFile || folderStatusItemRef.current.currentItemName,
        };
      }
      emitStatusState('folder', {
        task: data.task,
        display: 'library-slide',
        message,
        progress,
        requestId: work.requestId,
        phase: work.phase,
        libraryPhase,
        libraryTaskMode: work.libraryTaskMode,
        indeterminate: data.indeterminate,
        total: data.total,
        currentItem: folderStatusItemRef.current.currentItem,
        currentItemName: folderStatusItemRef.current.currentItemName,
      });
    });
    return () => {
      if (typeof removeProgress === 'function') removeProgress();
    };
  }, [folderTaskCancelling, libraryTaskMode, t]);

  useEffect(() => {
    window.dispatchEvent(new CustomEvent('bookmanager:working-state', {
      detail: { tabId: 'folder', isWorking: preparingDuplicates },
    }));
    if (preparingDuplicates) {
      const work = currentLibraryWork();
      if (!work) return;
      emitStatusState('folder', {
        requestId: work.requestId,
        task: 'folder:updateIndex',
        display: 'library-slide',
        message: duplicatePreparationStatus || t('dup_scan_start'),
        progress: duplicatePreparationProgress,
        phase: folderTaskCancelling ? 'cancelling' : work.phase,
        libraryPhase: libraryPhaseRef.current || (libraryTaskMode === 'metadata' ? 'metadata' : 'indexing'),
        libraryTaskMode,
        currentItem: folderStatusItemRef.current.currentItem,
        currentItemName: folderStatusItemRef.current.currentItemName,
      });
      return;
    }
  }, [duplicatePreparationProgress, duplicatePreparationStatus, folderTaskCancelling, libraryTaskMode, preparingDuplicates, t]);

  useEffect(() => {
    return () => {
      window.dispatchEvent(new CustomEvent('bookmanager:working-state', {
        detail: { tabId: 'folder', isWorking: false },
      }));
      emitStatusState('folder', {
        message: t('status_wait'),
        progress: 0,
        phase: 'idle',
      });
    };
  }, [t]);

  // --- 사이드바 상태 ---

  const refreshLibraryScanStates = useCallback(async (targetFolders = libraries) => {
    const folders = [...new Set((targetFolders || []).filter(Boolean))];
    if (folders.length === 0) {
      setLibraryScanStateMap({});
      return;
    }
    try {
      const states = await window.electronAPI?.getLibraryScanStates?.(folders);
      if (!Array.isArray(states)) return;
      setLibraryScanStateMap(prev => {
        const next = { ...prev };
        const activeLibraryScanKey = preparingDuplicatesRef.current ? activeLibraryScanKeyRef.current : '';
        for (const state of states) {
          const key = normalizeLibraryKey(state.libraryPath || state.library_path);
          if (!key) continue;
          next[key] = activeLibraryScanKey === key && prev[key]?.status === 'scanning'
            ? {
                ...prev[key],
                ...state,
                status: 'scanning',
                needsScan: false,
                lastCheckedAt: state.lastCheckedAt || prev[key].lastCheckedAt,
              }
            : state;
        }
        for (const key of Object.keys(next)) {
          if (!folders.some(folder => normalizeLibraryKey(folder) === key)) delete next[key];
        }
        return next;
      });
    } catch (error) {
      console.error('라이브러리 스캔 상태 조회 실패:', error);
    }
  }, [libraries]);

  const markLibraryScanStatesCancelled = useCallback((targetFolders = null) => {
    const targetKeys = Array.isArray(targetFolders)
      ? new Set(targetFolders.filter(Boolean).map(normalizeLibraryKey))
      : null;
    const checkedAt = new Date().toISOString();
    setLibraryScanStateMap(prev => {
      let changed = false;
      const next = { ...prev };
      for (const [key, state] of Object.entries(next)) {
        const shouldMark = targetKeys ? targetKeys.has(key) : state?.status === 'scanning';
        if (!shouldMark) continue;
        next[key] = {
          ...(state || {}),
          status: 'cancelled',
          needsScan: true,
          lastCheckedAt: checkedAt,
        };
        changed = true;
      }
      return changed ? next : prev;
    });
  }, []);

  useEffect(() => {
    refreshLibraryScanStates();
    const timer = window.setInterval(() => refreshLibraryScanStates(), 60000);
    return () => window.clearInterval(timer);
  }, [refreshLibraryScanStates]);

  const removeLibrary = useCallback(async (path) => {
    if (saveConfig) {
      await saveConfig(syncLibraryConfig({}, libraryEntries.filter(entry => entry.path !== path)));
    }
  }, [libraryEntries, saveConfig]);

  const addFavorite = useCallback(async (path) => {
    if (saveConfig) {
      const nextFavorites = addFavoriteEntry(favoriteEntries, path);
      if (nextFavorites !== favoriteEntries) {
        await saveConfig(serializeFavorites(nextFavorites));
      }
    }
  }, [favoriteEntries, saveConfig]);

  const removeFavorite = useCallback(async (path) => {
    if (saveConfig) {
      await saveConfig(serializeFavorites(removeFavoriteEntry(favoriteEntries, path)));
    }
  }, [favoriteEntries, saveConfig]);

    const [savingPathFavorite, setSavingPathFavorite] = useState(false);
    const pathFavoriteSavingRef = useRef(false);
    const togglePathFavorite = useCallback(async () => {
        if (!saveConfig || !selectedFolderPath || isReadingList || pathFavoriteSavingRef.current) return;
        pathFavoriteSavingRef.current = true;
        setSavingPathFavorite(true);
        try {
            if (isFavoriteFolder(favoriteEntries, selectedFolderPath)) {
                await saveConfig(serializeFavorites(favoriteEntries.filter(entry => !isFavoriteFolder([entry], selectedFolderPath))));
            } else {
                await addFavorite(selectedFolderPath);
            }
        } catch (error) {
            showToast?.(error?.message || t('msg_failed'));
        } finally {
            pathFavoriteSavingRef.current = false;
            setSavingPathFavorite(false);
        }
    }, [addFavorite, favoriteEntries, isReadingList, saveConfig, selectedFolderPath, showToast, t]);

  // --- refs ---
  const fileTableRef = useRef(null);

    const missingLibraryScope = missingVolumesLibraryScope([...libraries, ...(config?.dup_check_folders || [])]);
    const missingLibraryKey = missingLibraryScope.key;
    const missingLibraryFolders = useMemo(() => missingLibraryScope.folders, [missingLibraryKey]);
    const missingConfigReady = Boolean(config);
    missingCheckContextRef.current = {
        libraryKey: missingLibraryKey,
        folders: missingLibraryFolders,
        files: currentFolderFileData,
        selectedFolderPath,
        preparingDuplicates,
        showToast,
        t,
        language: config?.language || config?.lang || 'ko',
    };

    const getMissingVolumesCheck = useCallback(() => {
        if (!missingCheckRef.current) {
            missingCheckRef.current = createMissingVolumesCheck({
                onBusy: setIsCheckingMissing,
                onResult: result => setMissingData(result.missing),
                onError: error => {
                    const current = missingCheckContextRef.current;
                    current.showToast?.(`${current.t('msg_failed')}: ${error.message}`);
                },
                stop: () => window.electronAPI?.stopTask?.('folder:missingVolumes'),
            });
        }
        return missingCheckRef.current;
    }, []);

    const cancelMissingVolumesCheck = useCallback(async () => {
        await missingCheckRef.current?.cancel();
        setFolderTaskCancelling(false);
    }, []);

    const invalidateMissingVolumesCheck = useCallback(() => {
        missingCheckRef.current?.invalidate();
        setMissingData([]);
    }, []);

    const runMissingVolumesCheck = useCallback(async (manual = false) => {
        const current = missingCheckContextRef.current;
        if (!current || current.preparingDuplicates) return;
        const key = current.folders.length > 0
            ? current.libraryKey
            : `local:${current.selectedFolderPath}:${missingLocalRevisionRef.current}`;
        const result = await getMissingVolumesCheck().run(key, async () => {
            if (current.folders.length > 0) {
                return window.electronAPI?.checkMissingVolumes?.(current.folders, { indexOnly: !manual });
            }
            const files = missingCheckContextRef.current.files || [];
            return { missing: findMissingVolumes(files), fileCount: files.length, cancelled: false };
        });
        if (!result) return;
        const latest = missingCheckContextRef.current;
        if (latest.libraryKey !== current.libraryKey
            || (current.folders.length === 0 && latest.selectedFolderPath !== current.selectedFolderPath)) return;
        if (manual) {
            if (result.missing.length > 0) setShowMissingDialog(true);
            else await window.electronAPI?.showMessage?.({
                type: 'info',
                title: latest.t('tf_dlg_missing_title'),
                message: latest.t('msg_no_missing_vols'),
                language: latest.language,
            });
        } else if (result.missing.length > 0 && !hasShownMissingToastRef.current) {
            hasShownMissingToastRef.current = true;
            latest.showToast?.({ key: 'tf_toast_missing', values: [result.missing.length] });
        }
    }, [getMissingVolumesCheck]);

    useEffect(() => {
        backgroundLibraryScanCancelRef.current = cancelMissingVolumesCheck;
        return () => {
            missingCheckRef.current?.dispose();
            missingCheckRef.current = null;
            backgroundLibraryScanCancelRef.current = null;
        };
    }, [cancelMissingVolumesCheck]);

    useEffect(() => {
        missingCheckRef.current?.cancel();
        missingAutoAttemptRef.current = '';
        invalidateMissingVolumesCheck();
    }, [invalidateMissingVolumesCheck, missingLibraryKey]);

    useEffect(() => {
        if (!missingConfigReady || missingLibraryKey === '[]' || scanning || preparingDuplicates) return undefined;
        const attemptKey = `${missingLibraryKey}:${missingRefreshVersion}`;
        if (missingAutoAttemptRef.current === attemptKey) return undefined;
        if (getMissingVolumesCheck().hasResult(missingLibraryKey)) return undefined;
        const timer = window.setTimeout(() => {
            missingAutoAttemptRef.current = attemptKey;
            runMissingVolumesCheck();
        }, MISSING_BACKGROUND_SCAN_DELAY_MS);
        return () => window.clearTimeout(timer);
    }, [getMissingVolumesCheck, missingConfigReady, missingLibraryKey, missingRefreshVersion, preparingDuplicates, runMissingVolumesCheck, scanning]);

    useEffect(() => {
        if (!missingConfigReady || missingLibraryKey !== '[]') return undefined;
        missingLocalRevisionRef.current += 1;
        invalidateMissingVolumesCheck();
        if (scanning || preparingDuplicates) return undefined;
        const timer = window.setTimeout(() => runMissingVolumesCheck(), MISSING_BACKGROUND_SCAN_DELAY_MS);
        return () => window.clearTimeout(timer);
    }, [currentFolderFileData, invalidateMissingVolumesCheck, missingConfigReady, missingLibraryKey, preparingDuplicates, runMissingVolumesCheck, scanning, selectedFolderPath]);

    useEffect(() => {
        const invalidate = () => {
            invalidateMissingVolumesCheck();
            setMissingRefreshVersion(value => value + 1);
        };
        window.addEventListener('bookmanager:metadata-saved', invalidate);
        return () => window.removeEventListener('bookmanager:metadata-saved', invalidate);
    }, [invalidateMissingVolumesCheck]);

  const scheduleLocalMissingToast = useCallback((folderPath, missing) => {
    if (missingLocalTimerRef.current) window.clearTimeout(missingLocalTimerRef.current);
    if (!folderPath || missing.length === 0) return;
    const now = Date.now();
    const previous = lastMissingLocalToastRef.current;
    if (previous.folderPath === folderPath && now - previous.timestamp < 5000) return;
    missingLocalTimerRef.current = window.setTimeout(() => {
      lastMissingLocalToastRef.current = { folderPath, timestamp: Date.now() };
      showToast?.({ key: 'tf_local_missing_alert', values: [missing.length] });
    }, 1000);
  }, [showToast]);

  // 폴더 변경 핸들러
  const handleFolderChange = useCallback(async (folderPath, options = {}) => {
    pendingShelfLocationRef.current = null;
    folderNavigationRequestRef.current += 1;
    const nextFolderPath = String(folderPath || '');
    if (options.fromFavorites) {
        collectionFolderOriginRef.current = { kind: 'favorites', path: nextFolderPath, location: captureShelfLocation(nextFolderPath) };
    } else if (options.collectionId) {
        collectionFolderOriginRef.current = { id: options.collectionId, path: nextFolderPath, location: captureShelfLocation(nextFolderPath) };
    } else if (!isPathInsideLibrary(nextFolderPath, collectionFolderOriginRef.current?.path)) {
        collectionFolderOriginRef.current = null;
    }
    const locationRequest = prepareFolderLocationRestore(nextFolderPath, options);
    setFolderSource('folder');
    selectedFolderPathRef.current = nextFolderPath;
    setSelectedFolderPath(nextFolderPath);
    const nextNavigation = options.navigationState
        || pushFolderNavigation(folderNavigationRef.current, nextFolderPath);
    folderNavigationRef.current = nextNavigation;
    setFolderNavigation(nextNavigation);
    setGotoPathDraft(nextFolderPath);
    setShowGotoPathHistory(false);
    clearSelection();
    resetSearchQuery();
    saveFolderPage('folder', '', nextFolderPath, options.source === 'library');
    const files = await scanFolder(nextFolderPath, locationRequest.location.viewMode
        ? { ...scanOptions, fastInitial: false }
        : scanOptions);
    if (selectedFolderPathRef.current !== nextFolderPath) return;
    completeFolderLocationScan(locationRequest);
    const localMissing = findMissingVolumes((files || []).filter(file => !file.isDirectory));
    scheduleLocalMissingToast(nextFolderPath, localMissing);
  }, [captureShelfLocation, completeFolderLocationScan, prepareFolderLocationRestore, scanOptions, scanFolder, clearSelection, resetSearchQuery, saveFolderPage, scheduleLocalMissingToast]);

  const handleSafeFolderNavigation = useCallback(async (folderPath, options = {}) => {
    if (!folderPath) return false;
    const requestId = ++folderNavigationRequestRef.current;
    if (options.skipExistsCheck !== true) {
        let stat;
        try {
            stat = await window.electronAPI?.stat?.(folderPath);
        } catch {
            // A disconnected volume is also an unavailable destination.
        }
        if (!stat?.isDirectory) {
            if (requestId === folderNavigationRequestRef.current && ['tree', 'library', 'shortcut'].includes(options.source)) {
                showToast?.({ key: 'fm_error_desc', tone: 'error' });
            }
            return false;
        }
    }
    if (requestId !== folderNavigationRequestRef.current) return false;
    if (options.fromNavigationState && folderNavigationRef.current !== options.fromNavigationState) return false;
    await handleFolderChange(folderPath, options);
    return true;
  }, [handleFolderChange, showToast, t]);

    useEffect(() => () => {
        folderNavigationRequestRef.current += 1;
        restoredFolderPathRef.current = false;
    }, []);

  useEffect(() => {
    if (!config || restoredFolderPathRef.current || scanning || preparingDuplicates) return undefined;
    const savedSource = config.folder_last_source;
    const savedCollectionId = typeof config.folder_last_collection_id === 'string' ? config.folder_last_collection_id.trim() : '';
    if (savedSource === 'collection' && savedCollectionId && !readingLists.overviewLoaded && !readingLists.overviewError) return undefined;
    restoredFolderPathRef.current = true;
    if (savedSource === 'recent-reading') {
        handleSelectRecentReading();
        return undefined;
    }
    if (READING_LIST_KINDS.includes(savedSource)) {
        const missingCollection = savedSource === 'collection' && (!savedCollectionId
            || !readingLists.overviewError && !readingLists.collections.some(collection => collection.collectionId === savedCollectionId));
        handleSelectReadingList(missingCollection ? 'collections' : savedSource, savedSource === 'collection' && !missingCollection ? savedCollectionId : '', null);
        return undefined;
    }
    const candidates = [
      config.folder_last_path,
      config.last_folder_path,
      config.last_selected_folder_path,
      config.last_selected_library,
      libraries[0],
    ].filter(Boolean);
    const uniqueCandidates = [...new Set(candidates)];
    if (uniqueCandidates.length === 0) {
        handleSelectReadingList('dashboard', '', null);
        return undefined;
    }

    const restoreLastFolder = async () => {
      for (const folderPath of uniqueCandidates) {
        const requestId = folderNavigationRequestRef.current + 1;
        if (await handleSafeFolderNavigation(folderPath)) return;
        if (requestId !== folderNavigationRequestRef.current) return;
      }
    };
    restoreLastFolder();
  }, [config, handleSafeFolderNavigation, handleSelectReadingList, handleSelectRecentReading, libraries, preparingDuplicates, readingLists.collections, readingLists.overviewError, readingLists.overviewLoaded, scanning]);

  const handlePathNavigation = useCallback(async (targetPathValue, options = {}) => {
    const targetPath = String(targetPathValue || '').trim();
    if (!targetPath) return false;
    const requestId = folderNavigationRequestRef.current + 1;
    if (await handleSafeFolderNavigation(targetPath, options)) {
        if (selectedFolderPathRef.current !== targetPath) return true;
      const currentHistory = gotoPathHistoryRef.current;
      const nextHistory = addGotoPathHistory(currentHistory, targetPath, runtimePlatform);
      const historyChanged = nextHistory.length !== currentHistory.length
        || nextHistory.some((path, index) => path !== currentHistory[index]);
      gotoPathHistoryRef.current = nextHistory;
      setGotoPathHistory(nextHistory);
      setGotoPathDraft(targetPath);
      setShowGotoPathHistory(false);
      if (historyChanged) {
        saveConfig?.({ folder_goto_history: nextHistory }).catch(error => {
          console.error('최근 이동 경로 저장 실패:', error);
        });
      }
      return true;
    }
    if (requestId !== folderNavigationRequestRef.current) return false;
    if (options.fromNavigationState && folderNavigationRef.current !== options.fromNavigationState) return false;
    await window.electronAPI?.showMessage?.({
      type: 'warning',
      title: t('fm_error'),
      message: t('fm_error_desc'),
      language: config?.language || config?.lang || 'ko',
    });
    return false;
  }, [config?.lang, config?.language, handleSafeFolderNavigation, runtimePlatform, saveConfig, t]);

    const handleFolderHistoryNavigation = useCallback(async direction => {
        if (readingListKind === 'authors') {
            if (direction < 0) authorBackRef.current?.();
            return;
        }
        if (direction < 0 && readingListKind === 'completed') {
            handleSelectReadingList('dashboard', '', 'back');
            return;
        }
        if (direction < 0 && readingListKind === 'collection') {
            handleSelectReadingList('collections', '', 'back', collectionRootLocationRef.current);
            return;
        }
        if (isReadingList) return;
        const origin = collectionFolderOriginRef.current;
        if (direction < 0 && origin?.path === selectedFolderPathRef.current) {
            handleSelectReadingList(origin.kind || 'collection', origin.id, 'back', origin.location);
            return;
        }
        const currentNavigation = folderNavigationRef.current;
        const nextNavigation = moveFolderNavigation(currentNavigation, direction);
        if (nextNavigation.index === currentNavigation.index) return;
        await handlePathNavigation(nextNavigation.entries[nextNavigation.index], {
            navigationState: nextNavigation,
            fromNavigationState: currentNavigation,
        });
    }, [handlePathNavigation, handleSelectReadingList, isReadingList, readingListKind]);

    const handleParentFolderNavigation = useCallback(async () => {
        if (readingListKind === 'completed') {
            handleSelectReadingList('dashboard', '', 'back');
            return;
        }
        if (readingListKind === 'collection') {
            handleSelectReadingList('collections', '', 'back', collectionRootLocationRef.current);
            return;
        }
        if (isReadingList) return;
        const childPath = selectedFolderPathRef.current;
        const origin = collectionFolderOriginRef.current;
        if (origin?.path === childPath) {
            handleSelectReadingList(origin.kind || 'collection', origin.id, 'back', origin.location);
            return;
        }
        const targetPath = parentFolderPath(childPath);
        if (targetPath) await handlePathNavigation(targetPath, { revealPath: childPath });
    }, [handlePathNavigation, handleSelectReadingList, isReadingList, readingListKind]);

  const focusGotoPathInput = useCallback(() => {
    setContextMenu(null);
    setGotoPathDraft(selectedFolderPath);
    setShowGotoPathHistory(true);
    window.requestAnimationFrame(() => {
      gotoPathInputRef.current?.focus();
      gotoPathInputRef.current?.select();
    });
  }, [selectedFolderPath]);

  const runInternalFileAction = useCallback(async action => {
    internalFileActionRef.current = true;
    try {
      return await action();
    } finally {
      window.setTimeout(async () => {
        if (selectedFolderPath && selectedFolderPathRef.current === selectedFolderPath) {
          try {
            const stat = await window.electronAPI?.stat?.(selectedFolderPath);
            if (selectedFolderPathRef.current === selectedFolderPath) {
                watchedMtimeRef.current = stat?.isDirectory ? stat.mtime : null;
            }
          } catch {
            if (selectedFolderPathRef.current === selectedFolderPath) watchedMtimeRef.current = null;
          }
        }
        internalFileActionRef.current = false;
      }, 1500);
    }
  }, [selectedFolderPath]);

    folderPollContextRef.current = {
        folderPath: selectedFolderPath, scanning, preparingDuplicates, scanFolder, scanOptions, invalidateMissingVolumesCheck,
        refreshSearchResults: () => {
            if (isLibrarySearchActive) {
                librarySearchRequestRef.current += 1;
                setSearchSubmitToken(value => value + 1);
            }
            if (isFolderTagSearchActive) void applyFolderTagSearch({ selections: folderTagSelections, matchMode: folderTagMatchMode });
        },
    };
    useEffect(() => {
        watchedMtimeRef.current = null;
        if (!selectedFolderPath) return undefined;
        const poller = createFolderPoller({
            readStat: () => window.electronAPI?.stat?.(selectedFolderPath),
            mtimeRef: watchedMtimeRef,
            canPoll: () => !internalFileActionRef.current
                && folderPollContextRef.current.folderPath === selectedFolderPath
                && !folderPollContextRef.current.scanning
                && !folderPollContextRef.current.preparingDuplicates
                && !mainAreaRef.current?.closest?.('[hidden]'),
            onChange: async isCurrent => {
                const context = folderPollContextRef.current;
                setTreeRefreshToken(current => current + 1);
                resetCoverPreviewQueue();
                await context.scanFolder(selectedFolderPath, { ...context.scanOptions, force: true });
                if (!isCurrent()) return;
                context.invalidateMissingVolumesCheck();
                setMissingRefreshVersion(value => value + 1);
                folderPollContextRef.current.refreshSearchResults();
            },
        });
        const handleActiveTabChanged = event => {
            if (event.detail?.activeTab === 'folder') void poller.poll();
        };
        void poller.poll();
        const timer = window.setInterval(poller.poll, 10000);
        window.addEventListener('bookmanager:active-tab-changed', handleActiveTabChanged);
        return () => {
            poller.dispose();
            window.clearInterval(timer);
            window.removeEventListener('bookmanager:active-tab-changed', handleActiveTabChanged);
        };
    }, [resetCoverPreviewQueue, selectedFolderPath]);

    useEffect(() => window.electronAPI?.onRatingsChanged?.(changes => {
        const pathKey = value => String(value || '').replace(/\\/g, '/').normalize('NFC');
        const ratings = new Map(changes.map(item => [pathKey(item.filePath), String(item.rating)]));
        const updateRating = files => files.map(file => ratings.has(pathKey(file.full_path || file.path))
            ? { ...file, rating: ratings.get(pathKey(file.full_path || file.path)) } : file);
        setLibrarySearchResults(updateRating);
        setFolderTagSearchResults(updateRating);
        setRecentReadingFiles(updateRating);
        patchAuthorBooks(changes.map(item => ({ path: item.filePath, rating: String(item.rating) })));
        updateCachedFiles(selectedFolderPath, scanOptions, changes.map(item => ({ path: item.filePath, rating: String(item.rating) })));
    }), [patchAuthorBooks, selectedFolderPath, scanOptions, updateCachedFiles]);

  // 누락 권수 확인
  const checkMissingVolumes = useCallback(async () => {
    if (isCheckingMissing || preparingDuplicates) return;
    await runMissingVolumesCheck(true);
  }, [isCheckingMissing, preparingDuplicates, runMissingVolumesCheck]);

  const isFolderTabVisible = useCallback(() => (
    !mainAreaRef.current?.closest?.('[hidden]')
  ), []);

  const canFocusGotoPath = useCallback(() => (
    !document.querySelector('.modal-overlay')
    && !document.querySelector('.ui-command-layer, .ui-palette-menu, .workspace-language-menu[data-menu-state="open"]')
    && !document.querySelector('.app-lock-screen')
    && !document.querySelector('.app-library-scan-slide')
    && !document.querySelector('.detail-cover-preview-dialog[open]')
    && !document.querySelector('.author-editor-dialog[open]')
    && !mainAreaRef.current?.closest('.folder-tab')?.querySelector('.folder-dialog-backdrop')
  ), []);

    useFolderMouseNavigation({
        isVisible: isFolderTabVisible,
        canNavigate: () => (!isReadingList || isCollectionView || isAuthorDetail || isCompletedList) && canFocusGotoPath(),
        onNavigate: handleFolderHistoryNavigation,
    });

    const removeDeletedEntries = useCallback(paths => {
        if (!Array.isArray(paths) || paths.length === 0) return;
        const normalizePath = value => {
            let normalized = String(value || '');
            if (/^win/i.test(runtimePlatform)) normalized = normalized.replace(/\\/g, '/').toLowerCase();
            if (/mac|darwin/i.test(runtimePlatform)) normalized = normalized.normalize('NFC');
            return normalized.replace(/\/+$/, '');
        };
        const deletedPaths = paths.map(normalizePath).filter(Boolean);
        const keepEntry = file => {
            const filePath = normalizePath(file.full_path || file.path);
            return !deletedPaths.some(deleted => filePath === deleted || filePath.startsWith(`${deleted}/`));
        };
        librarySearchRequestRef.current += 1;
        folderTagRequestRef.current += 1;
        recentReadingRequestRef.current += 1;
        setLibrarySearchResults(files => files.filter(keepEntry));
        setFolderTagSearchResults(files => files.filter(keepEntry));
        setRecentReadingFiles(files => files.filter(keepEntry));
        setLibrarySearchLoading(false);
        setFolderTagLoading(false);
        setRecentReadingLoading(false);
        setFolderTagFacetScopeKey('');
        clearFolderCache();
    }, [clearFolderCache, runtimePlatform]);

  const handleRefresh = useCallback(async () => {
    resetCoverPreviewQueue();
    if (isListDuplicateScope && enableDupCheck) refreshListDuplicates();
    if (isReadingList) {
        await refreshActiveReadingList();
        return;
    }
    if (isLibrarySearchActive) {
        librarySearchRequestRef.current += 1;
        setSearchSubmitToken(value => value + 1);
    }
    const tagRefresh = isFolderTagSearchActive
        ? applyFolderTagSearch({ selections: folderTagSelections, matchMode: folderTagMatchMode })
        : Promise.resolve();
    if (isListDuplicateScope || !selectedFolderPath) {
        await tagRefresh;
        return;
    }
    const files = await scanFolder(selectedFolderPath, { ...scanOptions, force: true });
    scheduleLocalMissingToast(selectedFolderPath, findMissingVolumes((files || []).filter(file => !file.isDirectory)));
    invalidateMissingVolumesCheck();
    setMissingRefreshVersion(value => value + 1);
    await tagRefresh;
  }, [applyFolderTagSearch, enableDupCheck, folderTagMatchMode, folderTagSelections, invalidateMissingVolumesCheck, isFolderTagSearchActive, isLibrarySearchActive, isListDuplicateScope, isReadingList, refreshActiveReadingList, refreshListDuplicates, resetCoverPreviewQueue, selectedFolderPath, scanFolder, scanOptions, scheduleLocalMissingToast]);

    const executeRatingEdit = useCallback(async request => {
        const result = await runInternalFileAction(() => window.electronAPI.saveRating(request));
        if (result?.success) {
            const pathKey = value => String(value || '').replace(/\\/g, '/').normalize('NFC');
            const updateRating = files => files.map(file => pathKey(file.full_path || file.path) === pathKey(result.filePath)
                ? { ...file, rating: String(result.rating) } : file);
            setLibrarySearchResults(updateRating);
            setFolderTagSearchResults(updateRating);
            setRecentReadingFiles(updateRating);
            patchAuthorBooks([{ path: result.filePath, rating: String(result.rating) }]);
            updateCachedFiles(selectedFolderPath, scanOptions, [{
                path: ratingEditorTarget?.path || result.filePath,
                rating: String(result.rating),
            }]);
            // Rating changes do not affect covers; keep their cache and mounted images intact.
            const saved = t(result.storage === 'file' ? 'rating_saved_file' : 'rating_saved_database');
            const reason = result.fallbackReason === 'This file format cannot store a rating.'
                ? t('workspace.unsupportedRating') : result.fallbackReason;
            showToast?.(result.storage === 'database' && reason ? `${saved} ${reason}` : saved);
        }
        return result;
    }, [patchAuthorBooks, ratingEditorTarget, runInternalFileAction, scanOptions, selectedFolderPath, showToast, t, updateCachedFiles]);

    useEffect(() => {
        const handleMetadataSaved = event => {
            const paths = Array.isArray(event.detail?.paths) ? event.detail.paths : [];
            if (paths.length === 0) return;
            setTreeRefreshToken(value => value + 1);
            const hasCurrentFolderFile = hasMetadataSavedPathForFolder({
                paths,
                selectedFolderPath,
                includeSubfolders,
                includeFolderPreviews: true,
            });
            if (!hasCurrentFolderFile && !isLibrarySearchActive && !isFolderTagSearchActive && !isReadingList) return;
            pendingMetadataRefreshRef.current = true;
            if (!isFolderTabVisible()) return;
            pendingMetadataRefreshRef.current = false;
            handleRefresh();
        };
        window.addEventListener('bookmanager:metadata-saved', handleMetadataSaved);
        return () => window.removeEventListener('bookmanager:metadata-saved', handleMetadataSaved);
    }, [handleRefresh, includeSubfolders, isFolderTabVisible, isFolderTagSearchActive, isLibrarySearchActive, isReadingList, selectedFolderPath]);

  useEffect(() => {
    const handleActiveTabChanged = event => {
      if (event.detail?.activeTab !== 'folder') return;
      if (!pendingMetadataRefreshRef.current) return;
      pendingMetadataRefreshRef.current = false;
      handleRefresh();
    };
    window.addEventListener('bookmanager:active-tab-changed', handleActiveTabChanged);
    return () => window.removeEventListener('bookmanager:active-tab-changed', handleActiveTabChanged);
  }, [handleRefresh]);

  const handleSmartRefresh = useCallback(async (force = false) => {
    if (scanning || preparingDuplicates) return;
    if (isReadingList || isLibrarySearchActive || isFolderTagSearchActive) {
        await handleRefresh();
        return;
    }
    if (!selectedFolderPath) return;
    const stat = await window.electronAPI?.stat?.(selectedFolderPath);
    if (!force && stat?.isDirectory && watchedMtimeRef.current === stat.mtime) return;
    if (stat?.isDirectory) watchedMtimeRef.current = stat.mtime;
    await handleRefresh();
  }, [handleRefresh, isFolderTagSearchActive, isLibrarySearchActive, isReadingList, preparingDuplicates, scanning, selectedFolderPath]);

  const handleIncludeSubfoldersChange = useCallback(async () => {
    if (shouldDisableFolderToggles(scanning, preparingDuplicates)) return;
    const nextValue = !includeSubfolders;
    setIncludeSubfolders(nextValue);
    clearSelection();
    if (!selectedFolderPath) return;
    const nextOptions = { ...scanOptions, includeSubfolders: nextValue, force: true };
    resetCoverPreviewQueue();
    await scanFolder(selectedFolderPath, nextOptions);
  }, [
    clearSelection,
    includeSubfolders,
    preparingDuplicates,
    resetCoverPreviewQueue,
    scanFolder,
    scanOptions,
    scanning,
    selectedFolderPath,
  ]);

  const handleDupCheckChange = useCallback(async () => {
    if (shouldDisableFolderToggles(scanning, preparingDuplicates)) return;
    const nextValue = !enableDupCheck;
    const dupFolders = config?.dup_check_folders || [];
    setEnableDupCheck(nextValue);
    clearSelection();

    if (isListDuplicateScope || !selectedFolderPath) return;
    const nextOptions = {
      ...scanOptions,
      enableDupCheck: nextValue,
      dupFolders,
      force: true,
    };
    resetCoverPreviewQueue();
    await scanFolder(selectedFolderPath, nextOptions);
  }, [
    clearSelection,
    config?.dup_check_folders,
    enableDupCheck,
    isListDuplicateScope,
    preparingDuplicates,
    resetCoverPreviewQueue,
    scanFolder,
    scanOptions,
    scanning,
    selectedFolderPath,
  ]);

    const resetFolderFilters = () => {
        const resetSubfolders = showingFolderList && includeSubfolders;
        if (resetSubfolders && shouldDisableFolderToggles(scanning, preparingDuplicates)) return;
        changeBrowseFilters({});
        setFilesOnly(false);
        setMetadataMissingOnly(false);
        if (resetSubfolders) void handleIncludeSubfoldersChange();
    };

    const folderRefreshBusy = isRefreshingTree || scanning || preparingDuplicates
        || librarySearchLoading || folderTagLoading
        || (isDashboard && (recentReadingLoading || readingLists.overviewLoading))
        || (isReadingList && (isRecentReading ? recentReadingLoading : readingLists.loading));

    const handleRefreshTree = useCallback(async () => {
        if (refreshingTreeRef.current || folderRefreshBusy) return;
        refreshingTreeRef.current = true;
        setIsRefreshingTree(true);
        try {
            setTreeRefreshToken(current => current + 1);
            await handleRefresh();
        } finally {
            refreshingTreeRef.current = false;
            setIsRefreshingTree(false);
        }
    }, [folderRefreshBusy, handleRefresh]);

    const handleLibrarySelect = useCallback(folderPath => (
        handleSafeFolderNavigation(folderPath, { source: 'library' })
    ), [handleSafeFolderNavigation]);

  const openLibrarySettings = useCallback((options) => {
    window.dispatchEvent(new CustomEvent('bookmanager:open-settings', {
      detail: { tab: 'folder', ...(options?.focus === 'library-setup' ? { focus: 'library-setup' } : {}) },
    }));
  }, []);

  const runLibraryIndexAction = useCallback(async (folderPath, optimizeMetadata = false, options = {}) => {
    if (!folderPath || preparingDuplicates || scanning) return;
    let wasCancelled = false;
    let shouldRefreshIndexedFolder = false;
    let shouldShowSuccessToast = false;
    const choice = options.skipPrompt
      ? (options.mode === 'force' ? 'force' : 'smart')
      : await window.electronAPI?.chooseLibrarySyncMode?.({
          title: optimizeMetadata ? t('menu_optimize_meta') : t('setting_update_index'),
          message: t('msg_optimize_desc', [basename(folderPath)]),
          language: config?.language || config?.lang || 'ko',
        });
    if (!choice || choice === 'cancel') return;

    await backgroundLibraryScanCancelRef.current?.();
    await saveConfig?.({ last_selected_library: folderPath });
    folderStatusItemRef.current = {
      currentItem: folderPath,
      currentItemName: basename(folderPath),
    };
    activeLibraryScanKeyRef.current = normalizeLibraryKey(folderPath);
    libraryScanUiHeartbeatRef.current = Date.now();
    const scanStartedAt = new Date().toISOString();
    setLibraryScanStateMap(prev => {
      const key = normalizeLibraryKey(folderPath);
      return {
        ...prev,
        [key]: {
          ...(prev[key] || {}),
          libraryPath: folderPath,
          status: 'scanning',
          needsScan: false,
          lastCheckedAt: scanStartedAt,
        },
      };
    });
    preparingDuplicatesRef.current = true;
    libraryPhaseRef.current = optimizeMetadata && !options.showIndexingVisual ? 'metadata' : 'indexing';
    setPreparingDuplicates(true);
    setLibraryTaskMode(optimizeMetadata
      ? (options.showIndexingVisual ? 'metadata-initial' : 'metadata')
      : 'index');
    setDuplicatePreparationStatus(optimizeMetadata ? t('folder_optimizing', [0, 0]) : t('dup_scan_start'));
    setDuplicatePreparationProgress(0);
    try {
      const shouldForceMetadata = optimizeMetadata && (
        typeof options.forceMetadata === 'boolean'
          ? options.forceMetadata
          : choice === 'force'
      );
      const result = await updateFolderIndex(window.electronAPI,
        [folderPath],
        {
          mode: choice,
          optimizeMetadata,
          metadataOnly: optimizeMetadata && !options.showIndexingVisual,
          forceMetadata: shouldForceMetadata,
          skipCoverExtraction: false,
          priorityFolder: selectedFolderPath,
          language: config?.language || config?.lang || 'ko',
        },
      );
      if (result?.success === false) throw new Error(result.message || t('msg_failed'));
      if (result?.cancelled) {
        wasCancelled = true;
        return;
      }
      shouldRefreshIndexedFolder = true;
      shouldShowSuccessToast = true;
    } catch (error) {
      await window.electronAPI?.showMessage?.({
        type: 'error',
        title: t('dlg_err'),
        message: `${t('msg_failed')}:\n${error.message}`,
        language: config?.language || config?.lang || 'ko',
      });
    } finally {
      preparingDuplicatesRef.current = false;
      setPreparingDuplicates(false);
      setFolderTaskCancelling(false);
      setLibraryTaskMode(null);
      setDuplicatePreparationStatus('');
      setDuplicatePreparationProgress(0);
      folderStatusItemRef.current = { currentItem: '', currentItemName: '' };
      await refreshLibraryScanStates([folderPath]);
        invalidateMissingVolumesCheck();
        setMissingRefreshVersion(value => value + 1);
      if (wasCancelled) markLibraryScanStatesCancelled([folderPath]);
      activeLibraryScanKeyRef.current = '';
      libraryScanUiHeartbeatRef.current = 0;
      libraryPhaseRef.current = '';
      emitStatusState('folder', {
        message: t('status_wait'),
        progress: 0,
        phase: 'idle',
      });
    }
    if (!shouldRefreshIndexedFolder) return;
    const shouldResetIncludeSubfolders = options.resetIncludeSubfoldersOnComplete === true;
    const nextIncludeSubfolders = optimizeMetadata
      ? (shouldResetIncludeSubfolders ? false : true)
      : includeSubfolders;
    const refreshOptions = {
      ...scanOptions,
      includeSubfolders: nextIncludeSubfolders,
      force: false,
      refresh: true,
    };
    if (includeSubfolders !== nextIncludeSubfolders) setIncludeSubfolders(nextIncludeSubfolders);
    folderNavigationRequestRef.current += 1;
    const locationRequest = prepareFolderLocationRestore(folderPath);
    selectedFolderPathRef.current = folderPath;
    setSelectedFolderPath(folderPath);
    setFolderSource('folder');
    saveFolderPage('folder', '', folderPath);
    const nextNavigation = pushFolderNavigation(folderNavigationRef.current, folderPath);
    folderNavigationRef.current = nextNavigation;
    setFolderNavigation(nextNavigation);
    setGotoPathDraft(folderPath);
    setShowGotoPathHistory(false);
    clearSelection();
    resetSearchQuery();
    await scanFolder(folderPath, {
      ...refreshOptions,
      fastInitial: false,
      silent: true,
      suppressEvents: true,
      reportTaskProgress: false,
      reportFileReady: false,
    });
    completeFolderLocationScan(locationRequest);
    if (shouldShowSuccessToast) showToast?.({ key: 'setting_update_index_msg' });
  }, [
    completeFolderLocationScan,
    config?.language,
    config?.lang,
    clearSelection,
    markLibraryScanStatesCancelled,
    preparingDuplicates,
    prepareFolderLocationRestore,
    refreshLibraryScanStates,
    resetSearchQuery,
    saveFolderPage,
    saveConfig,
    scanFolder,
    scanOptions,
    scanning,
    selectedFolderPath,
    showToast,
    includeSubfolders,
    isCheckingMissing,
    invalidateMissingVolumesCheck,
    t,
  ]);

  const handleCancelCurrentTask = useCallback(async () => {
    if (!preparingDuplicates && !scanning && !isCheckingMissing) return;
    setFolderTaskCancelling(true);
    setDuplicatePreparationStatus(t('cancel_wait'));
    const isLibraryScanTask = preparingDuplicates;
    emitStatusState('folder', {
      task: preparingDuplicates ? 'folder:updateIndex' : isCheckingMissing ? 'folder:missingVolumes' : 'folder:scan',
      display: isLibraryScanTask ? 'library-slide' : '',
      message: t('cancel_wait'),
      progress: duplicatePreparationProgress || scanProgress,
      phase: 'cancelling',
      libraryPhase: isLibraryScanTask ? (libraryPhaseRef.current || (libraryTaskMode === 'metadata' ? 'metadata' : 'indexing')) : '',
      libraryTaskMode,
    });
    if (isCheckingMissing && !preparingDuplicates) {
        await backgroundLibraryScanCancelRef.current?.();
        emitStatusState('folder', { message: t('status_wait'), progress: 0, phase: 'idle' });
        return;
    }
    await Promise.all([
      window.electronAPI?.stopTask?.('folder:updateIndex'),
      cancelScan(),
    ]);
    await refreshLibraryScanStates();
    markLibraryScanStatesCancelled();
  }, [cancelScan, duplicatePreparationProgress, isCheckingMissing, libraryTaskMode, markLibraryScanStatesCancelled, preparingDuplicates, refreshLibraryScanStates, scanProgress, scanning, t]);

  const handleAddFolderFromToolbar = useCallback(async () => {
    const folderPath = await window.electronAPI?.selectFolder?.(t('add_folder'));
    if (folderPath) await handleFolderChange(folderPath);
  }, [handleFolderChange, t]);

  const handleAddFileFromToolbar = useCallback(async () => {
    const paths = await window.electronAPI?.selectArchives?.(t('add_file'));
    const firstParent = parentPath(paths?.[0]);
    if (firstParent) await handleFolderChange(firstParent);
  }, [handleFolderChange, t]);

  const handleFileSelect = useCallback((filePath, event, index) => {
    if (Array.isArray(filePath)) {
      if (filePath.length > 0) selectFile(filePath[0]);
      else clearSelection();
      return;
    }
    if (!filePath) return;
    viewContainerRef.current?.focus({ preventScroll: true });
    if (event?.shiftKey) {
      rangeSelect(filePath, null, index);
    } else if (hasPrimaryModifier(event, runtimePlatform)) {
      toggleFile(filePath, null, index);
    } else {
      selectFile(filePath, null, index);
    }
  }, [clearSelection, rangeSelect, runtimePlatform, selectFile, toggleFile]);

    const handleFileNavigationKeyDown = useCallback(event => {
        if (!['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(event.key)) return;
        if (event.defaultPrevented || event.isComposing || event.nativeEvent?.isComposing
            || event.altKey || event.ctrlKey || event.metaKey || isCatalogView
            || contextMenu || showLayoutDialog || !isFolderTabVisible() || !canFocusGotoPath()) return;
        const container = viewContainerRef.current;
        if (!container?.contains(event.target)
            || event.target.closest('input, textarea, select, button, a, [contenteditable], [role="menu"], [role="dialog"], [role="slider"]')) return;
        if (viewMode === 'table' && (event.key === 'ArrowLeft' || event.key === 'ArrowRight')) return;
        const scroller = container.querySelector('.file-table-container, .thumbnail-grid, .tile-grid');
        if (!scroller) return;
        const currentIndex = fileLookup.getIndex(activeSelectedPath) ?? -1;
        const columnCount = viewMode === 'table' ? 1 : Number(scroller.dataset.navigationColumns) || 1;
        const nextIndex = folderSelectionTarget(groupedFileData, currentIndex, event.key, columnCount);
        if (nextIndex < 0) return;
        event.preventDefault();
        event.stopPropagation();
        cancelFolderLocationRestore();
        const nextPath = moveActiveSelection(nextIndex - currentIndex, event.shiftKey);
        if (!nextPath) return;
        setCharacterIndexNavigation({
            id: ++folderLocationSequenceRef.current,
            revealPath: nextPath,
            scrollTop: scroller.scrollTop,
            scrollLeft: scroller.scrollLeft,
            files: displayedFileData,
            viewMode,
        });
    }, [activeSelectedPath, canFocusGotoPath, cancelFolderLocationRestore, contextMenu, displayedFileData, fileLookup,
        groupedFileData, isCatalogView, isFolderTabVisible, moveActiveSelection, showLayoutDialog, viewMode]);

    const handleCoverPreviewNavigate = useCallback(direction => {
        if (isCatalogView || !isFolderTabVisible() || (direction !== -1 && direction !== 1)) return;
        const currentIndex = fileLookup.getIndex(activeSelectedPath) ?? -1;
        if (currentIndex < 0) return;
        let nextIndex = currentIndex + direction;
        while (nextIndex >= 0 && nextIndex < displayedFileData.length && displayedFileData[nextIndex].collectionId) {
            nextIndex += direction;
        }
        if (nextIndex < 0 || nextIndex >= displayedFileData.length) return;
        cancelFolderLocationRestore();
        const nextPath = moveActiveSelection(nextIndex - currentIndex);
        const scroller = viewContainerRef.current?.querySelector('.file-table-container, .thumbnail-grid, .tile-grid');
        if (!nextPath || !scroller) return;
        setCharacterIndexNavigation({
            id: ++folderLocationSequenceRef.current,
            revealPath: nextPath,
            scrollTop: scroller.scrollTop,
            scrollLeft: scroller.scrollLeft,
            files: displayedFileData,
            viewMode,
        });
    }, [activeSelectedPath, cancelFolderLocationRestore, displayedFileData, fileLookup, isCatalogView,
        isFolderTabVisible, moveActiveSelection, viewMode]);

  const ensureActiveSelectionVisible = useCallback(() => {
    if (folderLocationRestoreRef.current) return;
    const selectedPath = isAuthorDetail ? authorBookPath : activeSelectedPath;
    if (!selectedPath) return;
    const container = viewContainerRef.current;
    if (!container) return;
    const targetPath = String(selectedPath);
    const activeElement = Array.from(container.querySelectorAll(isAuthorDetail ? '[data-author-book-path]' : '[data-file-path]'))
      .find(element => String(isAuthorDetail ? element.dataset.authorBookPath : element.dataset.filePath) === targetPath);
    if (!activeElement) return;
    activeElement.scrollIntoView({
      block: 'nearest',
      inline: 'nearest',
    });
  }, [activeSelectedPath, authorBookPath, isAuthorDetail]);

  useEffect(() => {
    if (folderLocationRestoreRef.current) return;
    if (!(isAuthorDetail ? authorBookPath : activeSelectedPath)) return;
    let frame = 0;
    let nestedFrame = 0;
    frame = window.requestAnimationFrame(() => {
      nestedFrame = window.requestAnimationFrame(ensureActiveSelectionVisible);
    });
    return () => {
      if (frame) window.cancelAnimationFrame(frame);
      if (nestedFrame) window.cancelAnimationFrame(nestedFrame);
    };
  }, [activeSelectedPath, authorBookPath, isAuthorDetail, visibleDetailPanelHeight, detailPanelPosition, visibleDetailPanelWidth, isDetailPanelCollapsed, ensureActiveSelectionVisible, viewMode]);

    const contextWishlistPathsKey = JSON.stringify(contextMenu && contextMenu.type !== 'collection'
        ? resolveReadingActionPaths(contextMenu, selectedEntryObjects, { preserveNestedEntries: true })
        : []);
    useEffect(() => {
        setWishlistMembership(null);
        const paths = JSON.parse(contextWishlistPathsKey);
        if (!contextMenu || paths.length === 0) return;
        let active = true;
        const loadMembership = async () => {
            try {
                const result = await readingListRequest(window.electronAPI, { operation: 'membership', id: 'want-to-read', paths }, () => active);
                if (active && result?.success) {
                    setWishlistMembership({
                        menu: contextMenu,
                        pathsKey: contextWishlistPathsKey,
                        totalCount: result.totalCount,
                        memberCount: result.memberCount,
                    });
                }
            } catch {
                // Keep both actions disabled when membership cannot be determined.
            }
        };
        void loadMembership();
        return () => { active = false; };
    }, [contextMenu, contextWishlistPathsKey]);
    const wishlistMembershipReady = wishlistMembership?.menu === contextMenu
        && wishlistMembership?.pathsKey === contextWishlistPathsKey;
    const canAddToWishlist = wishlistMembershipReady && wishlistMembership.memberCount < wishlistMembership.totalCount;
    const canRemoveFromWishlist = wishlistMembershipReady && wishlistMembership.memberCount > 0;

  const closeContextMenu = useCallback(() => setContextMenu(null), []);

    useEffect(() => {
        if (contextMenu?.source !== 'detail') return;
        const targetPath = contextMenu.file?.full_path || contextMenu.file?.path;
        const detailPath = detailSelectedFile?.full_path || detailSelectedFile?.path;
        if (isDetailPanelCollapsed || hasBatchSelection || targetPath !== detailPath || contextMenu.position !== detailPanelPosition) {
            closeContextMenu();
        }
    }, [closeContextMenu, contextMenu, detailSelectedFile, detailPanelPosition, hasBatchSelection, isDetailPanelCollapsed]);

    const showDetailActions = useCallback((event, file) => {
        const anchor = event.currentTarget;
        setContextMenu(current => current?.source === 'detail' ? null : {
            type: 'file', source: 'detail', file, anchor, position: detailPanelPosition,
        });
    }, [detailPanelPosition]);

  const handleViewModeChange = useCallback(nextMode => {
    cancelFolderLocationRestore();
    const currentScroller = viewContainerRef.current?.querySelector(
      '.file-table-container, .thumbnail-grid, .tile-grid',
    );
    if (currentScroller) viewScrollPositionsRef.current[viewMode] = currentScroller.scrollTop;
    if (nextMode === viewMode) return;
    const scrollTop = viewScrollPositionsRef.current[nextMode] ?? viewScrollPositionsRef.current[viewMode] ?? 0;
    const bounds = currentScroller?.getBoundingClientRect();
    const firstItem = bounds && [...currentScroller.querySelectorAll('[data-file-path]')].find(element => {
        const row = element.getBoundingClientRect();
        return row.bottom > bounds.top && row.top < bounds.bottom;
    });
    setCharacterIndexNavigation({
        id: ++folderLocationSequenceRef.current,
        files: displayedFileData,
        revealPath: activeSelectedPath || firstItem?.dataset.filePath,
        scrollTop,
        scrollLeft: 0,
        viewMode: nextMode,
    });
    setViewMode(nextMode);
  }, [activeSelectedPath, cancelFolderLocationRestore, displayedFileData, viewMode]);

    const removeSelectedFavorites = useCallback(async () => {
        if (!saveConfig || !selectedEntryObjects.length) return;
        const paths = new Set(selectedEntryObjects.map(file => file.full_path || file.path));
        try {
            await saveConfig(serializeFavorites(favoriteEntries.filter(entry => !paths.has(entry.path))));
            clearSelection();
        } catch (error) {
            showToast?.(error?.message || t('msg_failed'));
        }
    }, [clearSelection, favoriteEntries, saveConfig, selectedEntryObjects, showToast, t]);

  const openSelectedInExplorer = useCallback(async () => {
    if (activeSelectedFile?.collectionId) return;
    const target = activeSelectedFile?.full_path || activeSelectedFile?.path || selectedFolderPath;
    if (target) await window.electronAPI?.showInFolder?.(target);
  }, [activeSelectedFile, selectedFolderPath]);

  const openFolderPath = useCallback(async (folderPath) => {
    if (folderPath) await window.electronAPI?.openInExplorer?.(folderPath);
  }, []);

  const openFileInViewer = useCallback(async (file) => {
    if (file?.collectionId) {
        handleSelectReadingList('collection', file.collectionId);
        return;
    }
    const target = typeof file === 'string' ? file : file?.full_path || file?.path;
    if (!target) return;
    if (file?.isDirectory) {
        await handleSafeFolderNavigation(target, readingListKind === 'collection' ? { collectionId: selectedCollectionId } : { fromFavorites: isFavoritesView });
        return;
    }
    const explicitViewerPath = typeSpecificViewerPath(config, target);
    let explicitViewerResult = null;
    if (explicitViewerPath) {
      try {
        explicitViewerResult = await window.electronAPI?.openWithViewer?.(explicitViewerPath, target);
      } catch (error) {
        explicitViewerResult = { success: false, message: error.message || String(error) };
      }
      if (explicitViewerResult?.success) return;
      await window.electronAPI?.showMessage?.({
        type: 'error',
        title: t('dlg_err'),
        message: viewerErrorMessage(explicitViewerResult) || t('msg_failed'),
        language: config?.language || config?.lang || 'ko',
      });
      return;
    }

    let internalResult = null;
    try {
      internalResult = await window.electronAPI?.openInternalViewer?.(target);
    } catch (error) {
      internalResult = { success: false, message: error.message || String(error) };
    }
    if (internalResult?.success) return;

    await window.electronAPI?.showMessage?.({
      type: 'error',
      title: t('dlg_err'),
      message: viewerErrorMessage(internalResult) || t('msg_failed'),
      language: config?.language || config?.lang || 'ko',
    });
  }, [config, handleSafeFolderNavigation, handleSelectReadingList, isFavoritesView, readingListKind, selectedCollectionId, t]);

  const openSelectedInViewer = useCallback(async () => {
    await openFileInViewer(activeSelectedFile);
  }, [activeSelectedFile, openFileInViewer]);

  const handleFileOpen = useCallback(async (file, event, index) => {
    if (!file?.path) return;
    selectFile(file.path, null, index);
    await openFileInViewer(file);
  }, [openFileInViewer, selectFile]);

  const handleDroppedPaths = useCallback(async (paths) => {
    if (document.querySelector('.cover-editor-backdrop, .rating-editor-backdrop')) return;
    try {
      for (const droppedPath of paths || []) {
        const stat = await window.electronAPI?.stat?.(droppedPath);
        if (document.querySelector('.cover-editor-backdrop, .rating-editor-backdrop')) return;
        if (stat?.isDirectory) {
          await handleFolderChange(droppedPath);
          return;
        }
        if (stat?.isFile) {
          if ((paths?.length || 0) > 1) showToast?.({ key: 'folder.drop.first_file_only' });
          await new Promise(resolve => window.setTimeout(resolve, 0));
            if (document.querySelector('.cover-editor-backdrop, .rating-editor-backdrop')) return;
          await openFileInViewer(droppedPath);
          return;
        }
      }
    } catch (error) {
      console.error('드롭 경로 처리 실패:', error);
      showToast?.(error?.message || t('msg_failed'));
    }
  }, [handleFolderChange, openFileInViewer, showToast, t]);

  const deleteSelectedFiles = useCallback(async () => {
    const entries = folderEntryOperationTargets(selectedEntryObjects);
    const targets = entries.map(file => file.full_path || file.path);
    if (targets.length === 0) return;
    const folderCount = entries.filter(file => file.isDirectory).length;
    const response = await window.electronAPI?.showMessage?.({
      type: 'question',
      title: t('dlg_warn'),
      message: folderCount > 0
          ? t('dlg_del_entries_msg', [folderCount, entries.length - folderCount])
          : t('dlg_del_file_msg', [targets.length]),
      buttons: 'yes-no',
      defaultChoice: 'no',
      language: config?.language || config?.lang || 'ko',
    });
    if (response !== 'yes') return;
    const result = await runInternalFileAction(
      () => window.electronAPI?.deleteFiles?.(targets),
    );
    removeDeletedEntries(result?.deleted);
    if (result?.errors?.length || (result?.success === false && !result.cancelled)) {
      await window.electronAPI?.showMessage?.({
        type: 'error',
        title: t('dlg_err'),
        message: result.errors?.join('\n') || result.message || t('msg_failed'),
        language: config?.language || config?.lang || 'ko',
      });
    }
    if (result?.cancelled && !result.deleted?.length) {
      if (result.errors?.length) {
        if (folderCount > 0) setTreeRefreshToken(current => current + 1);
        await handleRefresh();
      }
      return;
    }
    if (folderCount > 0) {
        const removedFolders = [];
        for (const entry of entries.filter(file => file.isDirectory)) {
            const path = entry.full_path || entry.path;
            if (result?.deleted?.includes(path)) removedFolders.push(path);
        }
        const wasRemoved = path => removedFolders.some(folder => replaceTreePath(path, folder, `${folder}.removed`) !== path);
        const configPatch = {
            ...serializeFavorites(favoriteEntries.filter(entry => !wasRemoved(entry.path))),
            ...syncLibraryConfig({}, libraryEntries.filter(entry => !wasRemoved(entry.path))),
            dup_check_folders: (config?.dup_check_folders || []).filter(path => !wasRemoved(path)),
        };
        if (removedFolders.length > 0) await saveConfig?.(configPatch);
        setTreeRefreshToken(current => current + 1);
    }
    clearSelection();
    await handleRefresh();
  }, [clearSelection, config?.language, config?.lang, config?.dup_check_folders, favoriteEntries, handleRefresh, libraryEntries, removeDeletedEntries, runInternalFileAction, saveConfig, selectedEntryObjects, t]);

  const renameSelectedFile = useCallback(async (file = activeSelectedFile) => {
    const target = file?.full_path || file?.path;
    if (!target || file?.isDirectory) return;
    const oldName = String(target).split(/[\\/]/).pop() || '';
    const inputName = await requestTextInput({
      title: t('msg_rename_title'),
      message: t('msg_rename_desc'),
      initialValue: oldName,
      inputId: 'folder-file-rename-input',
    });
    if (inputName === null) return;
    const policy = protectedRenameName(oldName, inputName);
    if (!policy.valid) {
      if (policy.reason === 'empty' || policy.reason === 'same') return;
      await window.electronAPI?.showMessage?.({
        type: 'warning',
        title: t('msg_rename_title'),
        message: t('msg_err_rename_fail', [t('msg_rename_dup')]),
        language: config?.language || config?.lang || 'ko',
      });
      return;
    }
    const nextPath = replaceBasename(target, policy.name);
    if (await window.electronAPI?.exists?.(nextPath)) {
      showToast?.({ key: 'msg_rename_dup' });
      return;
    }
    const result = await runInternalFileAction(
      () => window.electronAPI?.renameFile?.(target, nextPath),
    );
    if (!result?.success) {
      const kind = fileOperationErrorKind(result);
      const detail = kind === 'permission'
        ? `${t('dlg_err')}: ${result?.message || 'Permission denied'}`
        : result?.message || t('msg_failed');
      await window.electronAPI?.showMessage?.({
        type: 'error',
        title: t('msg_rename_title'),
        message: t('msg_err_rename_fail', [detail]),
        language: config?.language || config?.lang || 'ko',
      });
      return;
    }
    showToast?.({ key: 'msg_rename_success' });
    await handleRefresh();
    selectFile(nextPath);
  }, [activeSelectedFile, config?.language, config?.lang, handleRefresh, requestTextInput, runInternalFileAction, selectFile, showToast, t]);

  const undoLastRename = useCallback(async () => {
    const result = await window.electronAPI?.undoRename?.();
    if (!result?.success) {
      await window.electronAPI?.showMessage?.({
        type: 'warning',
        title: t('dlg_warn'),
        message: result?.message || result?.errors?.join(' / ') || t('tf_undo_fail'),
        language: config?.language || config?.lang || 'ko',
      });
      return;
    }
    showToast?.(`${t('tf_undo_success')} (${result.successCount || 0} files)`);
    clearSelection();
    handleRefresh();
  }, [clearSelection, config?.language, config?.lang, handleRefresh, showToast, t]);

  const groupSelectedBySeries = useCallback(async () => {
    const plans = selectedFileObjects.flatMap(file => {
      const source = file.full_path || file.path;
      const coreTitle = extractCoreTitle(file.name || basename(source));
      if (!source || !coreTitle || basename(parentPath(source)).toLowerCase() === coreTitle.toLowerCase()) return [];
      return [{ src: source, dest: joinPath(parentPath(source), coreTitle, basename(source)) }];
    });
    if (plans.length === 0) {
      showToast?.({ key: 'tf_empty_no_data' });
      return;
    }
    setSeriesMovePreview(plans);
  }, [selectedFileObjects, showToast, t]);

  const forceUpdateSelectedFiles = useCallback(async contextFile => {
    if (!selectedFolderPath) return;
    const contextPath = contextFile?.full_path || contextFile?.path;
    const targets = selectedFileObjects.length > 0 && (!contextPath || selectedFileSet.has(contextPath))
      ? selectedFileObjects
      : [contextFile].filter(file => file && !file.isDirectory);
    if (targets.length === 0) return;

    const refreshed = [];
    for (const file of targets) {
      const filePath = file.full_path || file.path;
      if (!filePath) continue;
      const result = await window.electronAPI?.getFilePreview?.(filePath, { force: true });
      if (result?.success && result.file) {
        refreshed.push({
          ...file,
          ...result.file,
          path: file.path,
          full_path: file.full_path || result.file.full_path || result.file.path,
        });
      }
    }
    if (refreshed.length > 0) {
      updateCachedFiles(selectedFolderPath, scanOptions, refreshed);
      showToast?.(`${t('action_update_files')} (${refreshed.length})`);
    }
  }, [scanOptions, selectedFileObjects, selectedFileSet, selectedFolderPath, showToast, t, updateCachedFiles]);

  const executeSeriesMove = useCallback(async plans => {
    const result = await runInternalFileAction(
      () => window.electronAPI?.executeLibraryMove?.(plans),
    );
    setSeriesMovePreview(null);
    if (result?.successCount > 0) {
      showToast?.({ key: 'msg_series_grouped', values: [result.successCount] });
      clearSelection();
      handleRefresh();
    } else {
      await window.electronAPI?.showMessage?.({
        type: 'error',
        title: t('dlg_err'),
        message: result?.errors?.join('\n') || t('tf_empty_no_data'),
        language: config?.language || config?.lang || 'ko',
      });
    }
  }, [clearSelection, config?.language, config?.lang, handleRefresh, runInternalFileAction, showToast, t]);

  const requestConflictChoice = useCallback(conflict => new Promise(resolve => {
    conflictResolverRef.current = resolve;
    setMoveConflict(conflict);
  }), []);

  const resolveConflictChoice = useCallback(choice => {
    const resolve = conflictResolverRef.current;
    conflictResolverRef.current = null;
    setMoveConflict(null);
    resolve?.(choice);
  }, []);

  const emitLibraryMoveProgress = useCallback((message, progress, itemPath = '', options = {}) => {
    const currentItem = itemPath || folderStatusItemRef.current.currentItem || '';
    const currentItemName = currentItem ? basename(currentItem) : folderStatusItemRef.current.currentItemName;
    folderStatusItemRef.current = { currentItem, currentItemName };
    emitStatusState('folder', {
      task: 'folder:libraryMove',
      display: 'library-slide',
      message,
      progress,
      phase: options.phase || 'analyzing',
      libraryPhase: options.libraryPhase || 'moving',
      libraryTaskMode: 'move',
      currentItem,
      currentItemName,
        currentItemCover: options.currentItemCover || '',
      slideItemReady: options.slideItemReady ?? Boolean(currentItem),
    });
  }, []);

  const clearLibraryMoveProgress = useCallback(() => {
    folderStatusItemRef.current = { currentItem: '', currentItemName: '' };
    emitStatusState('folder', {
      message: t('status_wait'),
      progress: 0,
      phase: 'idle',
    });
  }, [t]);

  const executeLibraryMovePlans = useCallback(async (plans, options = {}) => {
    options.onStage?.('conflicts', 8);
    const conflictResponse = await window.electronAPI?.findLibraryMoveConflicts?.(plans);
    const conflicts = conflictResponse?.success !== false && Array.isArray(conflictResponse?.conflicts)
      ? conflictResponse.conflicts
      : null;
    const resolvedPlans = [];
    const plannedDestinations = new Map();
    let batchChoice = null;
    const conflictsByIndex = new Map((conflicts || []).map(conflict => [conflict.index, conflict]));
    for (let index = 0; index < plans.length; index += 1) {
      const plan = plans[index];
      const destinationKey = normalizeLibraryKey(plan.dest);
      const plannedDestination = plannedDestinations.get(destinationKey);
      const existingConflict = conflicts ? conflictsByIndex.get(index) : await window.electronAPI?.exists?.(plan.dest);
      const conflict = existingConflict || plannedDestination;
      if (!conflict) {
        resolvedPlans.push(batchChoice ? applyConflictChoice(plan, batchChoice) : plan);
        plannedDestinations.set(destinationKey, plan);
        continue;
      }
      let choice = batchChoice;
      if (!choice) {
        options.onConflictWait?.(plan);
        const destinationPath = plannedDestination ? plannedDestination.src : plan.dest;
        const [sourcePreview, destinationPreview] = await Promise.all([
            window.electronAPI?.getFilePreview?.(plan.src, { force: false }),
            window.electronAPI?.getFilePreview?.(destinationPath, { force: false }),
        ]);
        const response = await requestConflictChoice({
            plan,
            source: sourcePreview?.file || { name: basename(plan.src), path: plan.src },
            destination: destinationPreview?.file || { name: basename(destinationPath), path: destinationPath },
            plannedDestination: Boolean(plannedDestination),
        });
        choice = response?.action || 'skip';
        if (response?.applyToAll) batchChoice = choice;
      }
      options.onStage?.('conflicts', 12);
      resolvedPlans.push(applyConflictChoice(plan, choice));
      if (choice === 'overwrite') plannedDestinations.set(destinationKey, plan);
    }

    options.onStage?.('moving', 25);
    return runInternalFileAction(
      () => window.electronAPI?.executeLibraryMove?.(resolvedPlans, { requestId: options.requestId }),
    );
  }, [requestConflictChoice, runInternalFileAction]);

  const moveSelectedToLibrary = useCallback(async plans => {
    if (!Array.isArray(plans) || plans.length === 0) return;
    if (libraries.length === 0) {
      await window.electronAPI?.showMessage?.({
        type: 'warning',
        title: t('dlg_warn'),
        message: t('warn_no_library'),
        language: config?.language || config?.lang || 'ko',
      });
      return;
    }
    const targetLibrary = plans[0]?.targetLibrary;
    if (!targetLibrary) return;
    const targetLibraryName = buildLibraryItems([targetLibrary], libraryEntries)[0].name;
        lastLibraryMoveTargetRef.current = targetLibrary;
    const firstMoveItem = plans[0]?.src || plans[0]?.full_path || plans[0]?.path || '';
    const requestId = `library-move-${Date.now()}-${Math.random().toString(36).slice(2)}`;
    const moveProgress = createLibraryMoveProgress({
        requestId,
        files: selectedEntryObjects,
        getPreview: filePath => window.electronAPI?.getFilePreview?.(filePath, { force: false }),
        onProgress: data => emitLibraryMoveProgress(
            t(data.libraryPhase === 'indexing' ? 'library_move_status_indexing_progress' : 'library_move_status_moving_progress', [
                data.processedCount, data.totalCount, data.percent, targetLibraryName,
            ]),
            data.progress,
            data.currentFile,
            data,
        ),
    });
    const removeMoveProgress = window.electronAPI?.onTaskProgress?.(moveProgress.handle);
    emitLibraryMoveProgress(t('library_move_status_prepare'), 2, firstMoveItem);
    try {
      setLibraryMoveRequest(null);
        await saveConfig?.({ last_selected_library: targetLibrary, last_library_move_target: targetLibrary });
      const folderPlans = plans.filter(plan => plan.folderMode);
      const executablePlans = await expandLibraryMovePlans(plans, window.electronAPI);
      const result = await executeLibraryMovePlans(executablePlans, {
        requestId,
        onStage: (stage, progress) => {
          const currentItem = executablePlans[0]?.src || firstMoveItem;
          if (stage === 'conflicts') {
            emitLibraryMoveProgress(t('library_move_status_conflicts', [executablePlans.length]), progress, currentItem);
          } else if (stage === 'moving') {
            emitLibraryMoveProgress(t('library_move_status_moving', [executablePlans.length, targetLibraryName]), progress, currentItem);
          }
        },
        onConflictWait: () => {
          clearLibraryMoveProgress();
        },
      });
      if (result?.successCount > 0) {
        emitLibraryMoveProgress(t('library_move_status_refreshing'), 70, executablePlans[0]?.src || firstMoveItem);
        let selectedFolderRemoved = false;
        if (folderPlans.length > 0) {
          for (const plan of folderPlans) await window.electronAPI?.removeEmptyTree?.(plan.src);
        } else if (selectedFolderPath) {
          await window.electronAPI?.removeEmptyTree?.(selectedFolderPath);
          selectedFolderRemoved = !(await window.electronAPI?.exists?.(selectedFolderPath));
        }
        showToast?.({ key: 'msg_move_lib_done', values: [result.successCount] });
        clearSelection();
        const completedMoves = Array.isArray(result.completedMoves) ? result.completedMoves : [];
        const affectedLibraries = [...new Set([
          targetLibrary,
          ...libraries.filter(library => completedMoves.some(move => (
            isPathInsideLibrary(move.src, library) || isPathInsideLibrary(move.dest, library)
          ))),
        ])];
        emitLibraryMoveProgress(t('library_move_status_indexing'), 78, targetLibrary, {
          libraryPhase: 'indexing',
          slideItemReady: false,
        });
        const indexResult = await window.electronAPI?.applyLibraryMoveIndex?.({
          completedMoves,
          libraries,
            requestId,
        });
        if (indexResult?.success === false) throw new Error(indexResult.message || t('msg_failed'));
        await refreshLibraryScanStates(affectedLibraries);
        emitLibraryMoveProgress(t('library_move_status_refreshing'), 94, targetLibrary);
        if (folderPlans.length > 0) {
          const destination = folderPlans.length === 1 ? folderPlans[0].dest : targetLibrary;
          await handleFolderChange(destination);
        } else if (selectedFolderRemoved) {
          const fallbackFolder = parentPath(selectedFolderPath);
          if (fallbackFolder && await window.electronAPI?.exists?.(fallbackFolder)) {
            await handleFolderChange(fallbackFolder);
          } else {
            folderNavigationRequestRef.current += 1;
            selectedFolderPathRef.current = '';
            setSelectedFolderPath('');
            clearSelection();
          }
        } else {
          await handleRefresh();
        }
        setTreeRefreshToken(current => current + 1);
      }
      if (result?.errors?.length > 0) {
        await window.electronAPI?.showMessage?.({
          type: 'error',
          title: t('dlg_err'),
          message: result?.errors?.join('\n') || t('msg_failed'),
          language: config?.language || config?.lang || 'ko',
        });
      }
    } catch (error) {
      await window.electronAPI?.showMessage?.({
        type: 'error',
        title: t('dlg_err'),
        message: error.message || t('msg_failed'),
        language: config?.language || config?.lang || 'ko',
      });
    } finally {
        removeMoveProgress?.();
        moveProgress.dispose();
      clearLibraryMoveProgress();
    }
  }, [clearLibraryMoveProgress, clearSelection, config?.language, config?.lang, emitLibraryMoveProgress, executeLibraryMovePlans, handleFolderChange, handleRefresh, libraries, libraryEntries, refreshLibraryScanStates, saveConfig, selectedEntryObjects, selectedFolderPath, showToast, t]);

    const rememberLibraryMoveTarget = useCallback(targetLibrary => {
        lastLibraryMoveTargetRef.current = targetLibrary;
        saveConfig?.({ last_library_move_target: targetLibrary }).catch(error => {
            console.error('마지막 이동 대상 라이브러리 저장 실패:', error);
        });
    }, [saveConfig]);

  const openLibraryMoveDialog = useCallback(async () => {
    if (libraries.length === 0) {
      await window.electronAPI?.showMessage?.({
        type: 'warning',
        title: t('dlg_warn'),
        message: t('warn_no_library'),
        language: config?.language || config?.lang || 'ko',
      });
      return;
    }
    if (selectedFileObjects.length === 0) return;
    setLibraryMoveRequest({
      sources: selectedFileObjects,
      folderMode: false,
    });
  }, [config?.language, config?.lang, libraries.length, selectedFileObjects, t]);

  const sendSelectedFilesToTab = useCallback(tabId => {
    const paths = folderEntryOperationTargets(selectedEntryObjects)
        .map(file => file.full_path || file.path);
    if (paths.length === 0) return;
    window.dispatchEvent(new CustomEvent('bookmanager:navigate', {
      detail: { tabId, paths },
    }));
  }, [selectedEntryObjects]);

  const handleFileDragStart = useCallback((event, file) => {
    if (file?.collectionId) {
        event.preventDefault();
        return;
    }
    const targetPath = file?.full_path || file?.path;
    const draggedEntries = targetPath && selectedFileSet.has(file.path)
      ? folderEntryOperationTargets(selectedEntryObjects)
      : [file];
    const paths = [...new Set(draggedEntries
      .map(entry => entry?.full_path || entry?.path)
      .filter(Boolean))];
    if (paths.length === 0 || !event.dataTransfer) {
      event.preventDefault();
      return;
    }
    event.dataTransfer.effectAllowed = 'copy';
    event.dataTransfer.setData(BOOKMANAGER_PATHS_MIME, JSON.stringify(paths));
    event.dataTransfer.setData('text/plain', paths.join('\n'));
    onBeginFileDrag?.(draggedEntries);
  }, [onBeginFileDrag, selectedEntryObjects, selectedFileSet]);

  const executeMultiRename = useCallback(async rows => {
    const renameMap = buildRenameMap(rows);
    const targetCount = Object.keys(renameMap).length;
    if (targetCount === 0) return { success: false, successCount: 0, errors: [] };
    const result = await runInternalFileAction(
      () => window.electronAPI?.multiRenameFiles?.(renameMap),
    );
    await handleRefresh();
    if (result?.errors?.length > 0) {
      await window.electronAPI?.showMessage?.({
        type: 'warning',
        title: t('dlg_warn'),
        message: t('msg_multi_rename_errors', [
          result.successCount || 0,
          result.errors.slice(0, 10).join('\n'),
        ]),
        language: config?.language || config?.lang || 'ko',
      });
    } else if (result?.successCount > 0) {
      showToast?.({ key: 'msg_multi_rename_done', values: [result.successCount] });
    }
    return result;
  }, [config?.language, config?.lang, handleRefresh, runInternalFileAction, showToast, t]);

  const showFileContextMenu = useCallback((event, file, index) => {
    event.preventDefault();
    if (file?.path && !selectedFileSet.has(file.path)) {
      selectFile(file.path, null, index);
    }
    setContextMenu(file?.collectionId ? {
        type: 'collection', x: event.clientX, y: event.clientY, file,
    } : file?.isDirectory ? {
        type: 'folder',
        source: 'list',
        x: event.clientX,
        y: event.clientY,
        folderPath: file.full_path || file.path,
        file,
    } : { type: 'file', x: event.clientX, y: event.clientY, file });
  }, [selectFile, selectedFileSet]);

    const showSelectedFileActions = useCallback(event => {
        if (!activeSelectedFile) return;
        event.stopPropagation();
        const rect = event.currentTarget.getBoundingClientRect();
        showFileContextMenu({ preventDefault() {}, clientX: rect.left, clientY: rect.bottom + 4 }, activeSelectedFile);
    }, [activeSelectedFile, showFileContextMenu]);

  const showFolderContextMenu = useCallback((event, folderPath, siblingPaths = []) => {
    event.preventDefault();
    setContextMenu({
      type: 'folder',
      x: event.clientX,
      y: event.clientY,
      folderPath,
      siblingPaths,
    });
  }, []);

  const showLibraryContextMenu = useCallback((event, folderPath) => {
    event.preventDefault();
    const anchor = event.currentTarget?.closest?.('.library-menu-btn')?.getBoundingClientRect();
    const [{ name }] = buildLibraryItems([folderPath], libraryEntries);
    setContextMenu({ type: 'library', x: anchor?.right ?? event.clientX, y: anchor?.bottom ?? event.clientY, folderPath, name });
  }, [libraryEntries]);

  const showFolderError = useCallback(async (messageKey, detail) => {
    await window.electronAPI?.showMessage?.({
      type: 'error',
      title: t('dlg_err'),
      message: t(messageKey, [detail]),
      language: config?.language || config?.lang || 'ko',
    });
  }, [config?.language, config?.lang, t]);

  const refreshContextFolder = useCallback(async folderPath => {
    if (!folderPath) return;
    setTreeRefreshToken(current => current + 1);
    if (selectedFolderPath && isPathInsideLibrary(folderPath, selectedFolderPath)) {
      resetCoverPreviewQueue();
      await scanFolder(selectedFolderPath, { ...scanOptions, force: true });
    }
  }, [resetCoverPreviewQueue, scanFolder, scanOptions, selectedFolderPath]);

  const renameContextFolder = useCallback(async folderPath => {
    if (!folderPath) return;
    const oldName = basename(folderPath);
    const input = await requestTextInput({
      title: t('dlg_ren_folder_title'),
      message: t('dlg_ren_folder_msg'),
      initialValue: oldName,
      inputId: 'folder-tree-rename-input',
    });
    if (input === null) return;
    const nextName = input.trim();
    if (!nextName) return;
    if (nextName === oldName) {
      await showFolderError('dlg_err_ren_folder', t('msg_rename_dup'));
      return;
    }

    const nextPath = replaceBasename(folderPath, nextName);
    if (await window.electronAPI?.exists?.(nextPath)) {
      await showFolderError('dlg_err_ren_folder', t('msg_rename_dup'));
      return;
    }

    const result = await runInternalFileAction(
      () => window.electronAPI?.renameFile?.(folderPath, nextPath),
    );
    if (!result?.success) {
      await showFolderError('dlg_err_ren_folder', result?.message || t('msg_failed'));
      return;
    }

    const configPatch = {};
    const renamedPath = path => replaceTreePath(path, folderPath, nextPath);
    if (favoriteEntries.some(entry => renamedPath(entry.path) !== entry.path)) {
        Object.assign(configPatch, serializeFavorites(favoriteEntries.map(entry => ({
            ...entry,
            path: renamedPath(entry.path),
            name: entry.path === folderPath && entry.name === oldName ? nextName : entry.name,
        }))));
    }
    if (libraryEntries.some(entry => renamedPath(entry.path) !== entry.path)) {
        Object.assign(configPatch, syncLibraryConfig({}, libraryEntries.map(entry => ({
            ...entry,
            path: renamedPath(entry.path),
        }))));
    }
    if ((config?.dup_check_folders || []).some(path => renamedPath(path) !== path)) {
        configPatch.dup_check_folders = config.dup_check_folders.map(renamedPath);
    }
    if (Object.keys(configPatch).length > 0) {
      await saveConfig?.(configPatch);
    }

    const nextSelection = replaceTreePath(selectedFolderPath, folderPath, nextPath);
    setTreeRefreshToken(current => current + 1);
    if (nextSelection !== selectedFolderPath) {
      await handleFolderChange(nextSelection);
    } else {
        await handleRefresh();
        if (selectedFileSet.has(folderPath)) selectFile(nextPath);
    }
  }, [config?.dup_check_folders, favoriteEntries, handleFolderChange, handleRefresh, libraryEntries, requestTextInput, runInternalFileAction, saveConfig, selectFile, selectedFileSet, selectedFolderPath, showFolderError, t]);

  const markFolderPanelFocus = useCallback(panel => {
    lastFolderPanelRef.current = panel;
  }, []);

  const isExplorerPanelActive = useCallback(() => {
    const activeElement = document.activeElement;
    return lastFolderPanelRef.current === 'explorer'
      || Boolean(activeElement?.closest?.('.folder-left-panel, .folder-sidebar'));
  }, []);

    const handleRefreshShortcut = useCallback(async () => {
        await handleRefreshTree();
    }, [handleRefreshTree]);

  const handleRenameShortcut = useCallback(async () => {
    if (activeSelectedFile?.collectionId) {
        setCollectionDialog({ initialCollectionId: activeSelectedFile.collectionId, initialAction: 'rename' });
        return;
    }
    if (isExplorerPanelActive()) {
      await renameContextFolder(selectedFolderPath);
      return;
    }
    if (activeSelectedFile?.isDirectory) {
        await renameContextFolder(activeSelectedFile.full_path || activeSelectedFile.path);
    } else if (hasSelectedDirectories) {
        await renameSelectedFile();
    } else if (selectedFileObjects.length > 0) {
      setShowMultiRenameDialog(true);
    }
  }, [activeSelectedFile, hasSelectedDirectories, isExplorerPanelActive, renameContextFolder, renameSelectedFile, selectedFileObjects.length, selectedFolderPath]);

  const deleteContextFolder = useCallback(async menu => {
    const folderPath = menu?.folderPath;
    if (!folderPath) return;
    const response = await window.electronAPI?.showMessage?.({
      type: 'question',
      title: t('dlg_del_folder_title'),
      message: t('dlg_del_folder_msg', [basename(folderPath)]),
      buttons: 'yes-no',
      defaultChoice: 'no',
      language: config?.language || config?.lang || 'ko',
    });
    if (response !== 'yes') return;

    const result = await runInternalFileAction(
      () => window.electronAPI?.deleteFiles?.([folderPath]),
    );
    removeDeletedEntries(result?.deleted);
    if (result?.errors?.length || (!result?.success && !result?.cancelled)) {
      await showFolderError('dlg_del_err', result?.errors?.join('\n') || result?.message || t('msg_failed'));
    }
    if (!result?.deleted?.includes(folderPath) && (result?.cancelled || !result?.success)) {
      if (result?.errors?.length || !result?.cancelled) {
        setTreeRefreshToken(current => current + 1);
        await handleRefresh();
      }
      return;
    }

    if (isFavoriteFolder(favoriteEntries, folderPath)) {
      await removeFavorite(folderPath);
    }
    if (libraries.includes(folderPath)) {
      await removeLibrary(folderPath);
    }
    const nextSelection = resolveSelectionAfterDelete(folderPath, menu.siblingPaths);
    setTreeRefreshToken(current => current + 1);
    if (nextSelection && await window.electronAPI?.exists?.(nextSelection)) {
      await handleFolderChange(nextSelection);
    } else {
      folderNavigationRequestRef.current += 1;
      selectedFolderPathRef.current = '';
      setSelectedFolderPath('');
      clearSelection();
    }
  }, [clearSelection, config?.language, config?.lang, favoriteEntries, handleFolderChange, handleRefresh, libraries, removeDeletedEntries, removeFavorite, removeLibrary, runInternalFileAction, showFolderError, t]);

  const moveContextFolderToLibrary = useCallback(async menu => {
    const sources = libraryMoveFolderSources(menu, selectedEntryObjects);
    if (sources.length === 0) return;
    if (libraries.length === 0) {
      await window.electronAPI?.showMessage?.({
        type: 'warning',
        title: t('dlg_warn'),
        message: t('warn_no_library'),
        language: config?.language || config?.lang || 'ko',
      });
      return;
    }
    const availableLibraries = libraries.filter(library => !sources.some(source => isPathInsideLibrary(library, source)));
    if (availableLibraries.length === 0) return;
    setLibraryMoveRequest({
      sources,
      folderMode: true,
      libraries: availableLibraries,
    });
  }, [config?.language, config?.lang, libraries, selectedEntryObjects, t]);

  const sendFolderToTab = useCallback((folderPath, tabId) => {
    if (!folderPath) return;
    window.dispatchEvent(new CustomEvent('bookmanager:navigate', {
      detail: { tabId, paths: [folderPath] },
    }));
  }, []);

    const openReadiveSharing = useCallback(() => {
        setReadiveTransferPaths(null);
        if (!isFolderTabVisible()) return;
        window.dispatchEvent(new CustomEvent('bookmanager:navigate', {
            detail: { tabId: 'sharing', focus: 'readive-connection' },
        }));
    }, [isFolderTabVisible]);

    const changeReadingProgress = useCallback(async (menu, action) => {
        if (readingActionBusyRef.current) return;
        const paths = resolveReadingActionPaths(menu, selectedEntryObjects);
        if (paths.length === 0) return;
        readingActionBusyRef.current = true;
        setReadingActionBusy(true);
        showToast?.(t('folder.reading.updating'));
        try {
            const result = await updateReadingSelection(window.electronAPI, paths, action);
            applyReadingActionStates(window.localStorage, result.states, runtimePlatform, readingLibraryPathsRef.current);
            setViewerStatusVersion(version => version + 1);
            readingStatesLoaderRef.current?.refresh();
            if (result.errors.length > 0) {
                const summary = t('folder.reading.partial', [result.states.length, result.errors.length]);
                const viewerOpen = result.errors.some(error => error.code === 'READING_VIEWER_OPEN');
                showToast?.(viewerOpen ? `${summary} ${t('folder.reading.viewer_open')}` : summary);
            } else if (result.states.length > 0) {
                showToast?.({ key: action === 'mark-read' ? 'folder.reading.marked' : 'folder.reading.reset_done', values: [result.states.length] });
            } else {
                showToast?.({ key: 'folder.reading.no_files' });
            }
        } catch (error) {
            showToast?.({ key: 'folder.reading.failed', values: [error?.message || t('msg_failed')] });
        } finally {
            readingActionBusyRef.current = false;
            setReadingActionBusy(false);
        }
    }, [runtimePlatform, selectedEntryObjects, showToast, t]);

  const handleContextAction = useCallback(async (action, menu = contextMenu) => {
    closeContextMenu();
    if (!menu) return;

    if (action === 'wishlist-add' || action === 'wishlist-remove' || action === 'collection-remove') {
        await changeListMembership(action, resolveReadingActionPaths(menu, selectedEntryObjects, { preserveNestedEntries: true }), {
            preserveSelection: menu.source === 'detail' && !(action === 'wishlist-remove' && readingListKind === 'wishlist'),
        });
    } else if (action === 'collection-add') {
        const paths = resolveReadingActionPaths(menu, selectedEntryObjects, { preserveNestedEntries: true });
        if (paths.length) setCollectionDialog({ paths });
    } else if (action === 'mark-read' || action === 'reset-progress') {
        await changeReadingProgress(menu, action);
    } else if (action === 'edit-rating' && supportsRatingEditor(menu.file)) {
        setRatingEditorTarget(menu.file);
    } else if (action === 'edit-cover' && (supportsCoverEditor(menu.file) || menu.type === 'folder')) {
        const paths = menu.type === 'folder'
            ? resolveReadingActionPaths(menu, selectedEntryObjects)
            : resolveCoverEditorTargets(menu.file, menu.source === 'detail' ? [menu.file] : selectedEntryObjects).map(file => file.full_path || file.path);
        if (paths.length > 0) {
            window.dispatchEvent(new CustomEvent('bookmanager:navigate', {
                detail: { tabId: 'tools', toolId: 'cover-editor', paths, source: 'folder', mode: 'append' },
            }));
        }
    } else if (action === 'send-readive') {
        const paths = resolveReadivePaths(menu, selectedEntryObjects);
        if (!paths.length) return;
        try {
            const status = await window.electronAPI.getReadiveStatus();
            if (!isFolderTabVisible()) return;
            if (!status?.running || !status.devices?.length) openReadiveSharing();
            else setReadiveTransferPaths(paths);
        } catch {
            if (!isFolderTabVisible()) return;
            openReadiveSharing();
            showToast?.({ key: 'readive.status_failed' });
        }
    } else if (action === 'remove-recent') {
      await removeRecentReading(menu.file?.full_path || menu.file?.path);
    } else if (action === 'refresh-recent') {
      await loadRecentReading();
    } else if (action === 'sync-library' && isLibraryContext(menu)) {
      await runLibraryIndexAction(menu.folderPath, false);
    } else if (action === 'optimize-library' && isLibraryContext(menu)) {
      await runLibraryIndexAction(menu.folderPath, true);
    } else if (action === 'remove-library' && isLibraryContext(menu)) {
      await removeLibrary(menu.folderPath);
    } else if (action === 'open-folder') {
        if (isFavoritesView && menu.source === 'list') {
            await handleSafeFolderNavigation(menu.folderPath, { fromFavorites: true });
        } else {
            handleFolderChange(menu.folderPath || selectedFolderPath);
        }
    } else if (action === 'open-explorer') {
      await openFolderPath(menu.folderPath || selectedFolderPath);
    } else if (action === 'favorite-folder') {
      await addFavorite(menu.folderPath || selectedFolderPath);
    } else if (action === 'unfavorite-folder') {
        if (isFavoritesView && menu.source === 'list') await removeSelectedFavorites();
        else await removeFavorite(menu.folderPath || selectedFolderPath);
    } else if (action === 'refresh-folder') {
      await refreshContextFolder(menu.folderPath || selectedFolderPath);
    } else if (action === 'rename-folder') {
      await renameContextFolder(menu.folderPath);
    } else if (action === 'delete-folder') {
      if (menu.source === 'list') await deleteSelectedFiles();
      else await deleteContextFolder(menu);
    } else if (action === 'move-folder-library') {
      await moveContextFolderToLibrary(menu);
    } else if (action === 'send-organizer') {
      if (menu.source === 'list') sendSelectedFilesToTab('organizer');
      else sendFolderToTab(menu.folderPath, 'organizer');
    } else if (action === 'send-renamer') {
      if (menu.source === 'list') sendSelectedFilesToTab('renamer');
      else sendFolderToTab(menu.folderPath, 'renamer');
    } else if (action === 'send-metadata') {
      if (menu.source === 'list') sendSelectedFilesToTab('metadata');
      else sendFolderToTab(menu.folderPath, 'metadata');
    } else if (action === 'show-file') {
      const target = menu.file?.full_path || menu.file?.path;
      if (target) await window.electronAPI?.showInFolder?.(target);
    } else if (action === 'view-file') {
      await openFileInViewer(menu.file);
    } else if (action === 'update-files') {
      await forceUpdateSelectedFiles(menu.file);
    } else if (action === 'delete-file') {
      await deleteSelectedFiles();
    } else if (action === 'rename-file') {
      await renameSelectedFile(menu.file);
    } else if (action === 'undo-rename') {
      await undoLastRename();
    } else if (action === 'group-series') {
      await groupSelectedBySeries();
    } else if (action === 'move-library') {
      await openLibraryMoveDialog();
    } else if (action === 'multi-rename') {
      if (hasSelectedDirectories) await renameSelectedFile(menu.file);
      else setShowMultiRenameDialog(true);
    } else if (action === 'send-file-organizer') {
      sendSelectedFilesToTab('organizer');
    } else if (action === 'send-file-renamer') {
      sendSelectedFilesToTab('renamer');
    } else if (action === 'send-file-metadata') {
        if (menu.source === 'detail') sendFolderToTab(menu.file?.full_path || menu.file?.path, 'metadata');
        else sendSelectedFilesToTab('metadata');
    } else if (action === 'send-file-text-cleaner') {
      const target = menu.file?.full_path || menu.file?.path;
      if (isTextCleanerPath(target)) {
        window.dispatchEvent(new CustomEvent('bookmanager:navigate', {
          detail: { tabId: 'tools', toolId: 'text-cleaner', paths: [target] },
        }));
      }
    } else if (action === 'send-filename-optimizer') {
        const paths = resolveReadingActionPaths(menu, selectedEntryObjects, { preserveNestedEntries: true });
        if (paths.length) {
            window.dispatchEvent(new CustomEvent('bookmanager:navigate', {
                detail: { tabId: 'tools', toolId: 'filename-optimizer', paths, source: 'folder', mode: 'append' },
            }));
        }
    } else if (action === 'send-comic-tag-cleanup' || action === 'send-comic-tag-add') {
        const paths = resolveComicTagCleanupPaths(menu, selectedEntryObjects);
        if (paths.length) {
            window.dispatchEvent(new CustomEvent('bookmanager:navigate', {
                detail: { tabId: 'tools', toolId: action === 'send-comic-tag-add' ? 'comic-tag-add' : 'comic-tag-cleanup', paths, source: 'folder', mode: 'append' },
            }));
        }
    } else if (action === 'send-file-epub-optimizer' && isEpubOptimizerPath(menu.file?.full_path || menu.file?.path)) {
        const paths = resolveCoverEditorTargets(menu.file, selectedEntryObjects)
            .map(file => file.full_path || file.path).filter(isEpubOptimizerPath);
        if (paths.length > 0) {
            window.dispatchEvent(new CustomEvent('bookmanager:navigate', {
                detail: { tabId: 'tools', toolId: 'epub-optimizer', paths, source: 'folder', mode: 'append' },
            }));
        }
    } else if (action === 'select-all') {
      selectAll();
    } else if (action === 'invert-selection') {
      invertSelection();
    } else if (action === 'refresh-list') {
      await handleRefresh();
    }
  }, [addFavorite, changeListMembership, changeReadingProgress, closeContextMenu, contextMenu, deleteContextFolder, deleteSelectedFiles, forceUpdateSelectedFiles, groupSelectedBySeries, handleFolderChange, handleRefresh, handleSafeFolderNavigation, hasSelectedDirectories, invertSelection, isFavoritesView, isFolderTabVisible, loadRecentReading, moveContextFolderToLibrary, openFileInViewer, openFolderPath, openLibraryMoveDialog, openReadiveSharing, readingListKind, refreshContextFolder, removeFavorite, removeLibrary, removeRecentReading, removeSelectedFavorites, renameContextFolder, renameSelectedFile, runLibraryIndexAction, selectAll, selectedEntryObjects, selectedFolderPath, sendFolderToTab, sendSelectedFilesToTab, showToast, t, undoLastRename]);

  useEffect(() => {
    const handleKeyDown = (event) => {
      if (!isFolderTabVisible() || showLayoutDialog || event.isComposing || event.keyCode === 229) return;
        if (document.querySelector('.ui-command-layer, .ui-palette-menu, .workspace-language-menu[data-menu-state="open"], .app-container[data-suspended]')) return;
      if (
        !event.defaultPrevented
        && !event.repeat
        && hasPrimaryModifier(event, runtimePlatform)
        && isShortcutKey(event, 'l')
        && canFocusGotoPath()
      ) {
        event.preventDefault();
        focusGotoPathInput();
        return;
      }
      if (event.key === 'Escape' && closeTopOverlay()) {
        event.preventDefault();
        event.stopPropagation();
        return;
      }
      if (!shouldHandleGlobalShortcut(event)) return;

        if (isCatalogView) {
            if (event.key === 'F5') {
                event.preventDefault();
                handleRefreshShortcut();
            } else if (hasPrimaryModifier(event, runtimePlatform) && isShortcutKey(event, 'f')) {
                event.preventDefault();
                searchInputRef.current?.focus();
            }
            return;
        }

      if (event.key === 'F1') {
        event.preventDefault();
        sendSelectedFilesToTab('organizer');
      } else if (event.key === 'F2') {
        event.preventDefault();
        sendSelectedFilesToTab('renamer');
      } else if (event.key === 'F3') {
        event.preventDefault();
        sendSelectedFilesToTab('metadata');
      } else if (event.key === 'F5') {
        event.preventDefault();
        handleRefreshShortcut();
      } else if (hasPrimaryModifier(event, runtimePlatform) && isShortcutKey(event, 'a')) {
        event.preventDefault();
        cancelFolderLocationRestore();
        selectAll();
      } else if (hasPrimaryModifier(event, runtimePlatform) && isShortcutKey(event, 'i')) {
        event.preventDefault();
        cancelFolderLocationRestore();
        invertSelection();
      } else if (hasPrimaryModifier(event, runtimePlatform) && isShortcutKey(event, 'z')) {
        event.preventDefault();
        undoLastRename();
      } else if (hasPrimaryModifier(event, runtimePlatform) && isShortcutKey(event, 'f')) {
        event.preventDefault();
        searchInputRef.current?.focus();
      } else if (event.shiftKey && isShortcutKey(event, 'r')) {
        event.preventDefault();
        handleRenameShortcut();
      } else if (event.key === 'Escape') {
        cancelFolderLocationRestore();
        clearSelection();
        closeContextMenu();
      } else if (event.key === 'Delete' || event.key === 'Backspace') {
        event.preventDefault();
        if (isFavoritesView) void removeSelectedFavorites();
        else if (isRecentReading) removeRecentReading(activeSelectedPath);
        else if (activeSelectedFile?.collectionId) {
            setCollectionDialog({ initialCollectionId: activeSelectedFile.collectionId, initialAction: 'delete' });
        }
        else if (readingListKind === 'wishlist' || readingListKind === 'collection') {
            void changeListMembership(readingListKind === 'wishlist' ? 'wishlist-remove' : 'collection-remove', selectedEntryObjects.map(file => file.full_path || file.path));
        } else if (!isReadingList) deleteSelectedFiles();
      } else if (event.key === 'Enter') {
        event.preventDefault();
        if (activeSelectedFile?.isDirectory) openSelectedInViewer();
        else openSelectedInExplorer();
      } else if (event.key === '1') {
        handleViewModeChange('table');
      } else if (event.key === '2') {
        handleViewModeChange('tile');
      } else if (event.key === '3') {
        handleViewModeChange('thumbnail');
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    window.addEventListener('click', closeContextMenu);
    return () => {
      window.removeEventListener('keydown', handleKeyDown);
      window.removeEventListener('click', closeContextMenu);
    };
  }, [activeSelectedFile, activeSelectedPath, cancelFolderLocationRestore, canFocusGotoPath, clearSelection, closeContextMenu, closeTopOverlay, deleteSelectedFiles, focusGotoPathInput, handleRefreshShortcut, handleRenameShortcut, handleViewModeChange, invertSelection, isCatalogView, isFavoritesView, isFolderTabVisible, isReadingList, isRecentReading, readingListKind, changeListMembership, selectedEntryObjects, openSelectedInExplorer, openSelectedInViewer, removeRecentReading, removeSelectedFavorites, runtimePlatform, selectAll, sendSelectedFilesToTab, showLayoutDialog, undoLastRename]);

  useEffect(() => {
    const handleAppAction = (event) => {
      if (event.detail?.activeTab !== 'folder') return;
      const action = event.detail?.action;
      if (action === 'cancel-current') {
        handleCancelCurrentTask();
        return;
      }
      if (preparingDuplicates || scanning) return;
        if (isDashboard && ['remove-selected', 'clear-all', 'toggle-all', 'invert-selection'].includes(action)) return;
      if (action === 'toggle-navigation') setIsSidebarVisible(visible => !visible);
      else if (action === 'refresh-navigation') handleRefreshShortcut();
      else if (action === 'open-shelf') {
          if (event.detail.shelf === 'recent-reading') handleSelectRecentReading();
          else if (READING_LIST_KINDS.includes(event.detail.shelf)) handleSelectReadingList(event.detail.shelf);
      }
      else if (action === 'add-folder') handleAddFolderFromToolbar();
      else if (action === 'add-file') handleAddFileFromToolbar();
      else if (action === 'drop-paths') handleDroppedPaths(event.detail?.paths);
      else if (action === 'remove-selected') deleteSelectedFiles();
      else if (action === 'clear-all') clearSelection();
      else if (action === 'toggle-all') {
        if (selectedFiles.length >= displayedFileData.length && displayedFileData.length > 0) deselectAll();
        else selectAll();
      } else if (action === 'invert-selection') invertSelection();
    };

    window.addEventListener('bookmanager:action', handleAppAction);
    return () => window.removeEventListener('bookmanager:action', handleAppAction);
  }, [
    clearSelection,
    deleteSelectedFiles,
    deselectAll,
    displayedFileData.length,
    handleAddFileFromToolbar,
    handleAddFolderFromToolbar,
    handleCancelCurrentTask,
    handleDroppedPaths,
    handleRefreshShortcut,
    handleSelectReadingList,
    handleSelectRecentReading,
    invertSelection,
    isDashboard,
    preparingDuplicates,
    selectAll,
    selectedFiles.length,
    scanning,
  ]);

  const startHorizontalResize = useCallback((event) => {
    if (event.button !== 0 || !isSidebarVisible) return;
    const panel = mainAreaRef.current?.querySelector('.folder-left-panel');
    if (panel && parseFloat(window.getComputedStyle(panel).marginLeft) < -0.5) return;
    event.preventDefault();
    const startX = event.clientX;
    const startWidth = leftPanelWidth;
    const containerWidth = mainAreaRef.current?.clientWidth || 1200;
    const containerLeft = mainAreaRef.current?.getBoundingClientRect?.().left || 0;
    const guide = createFolderResizeGuide('x', containerLeft + startWidth);
    let frameId = 0;
    let pendingGuidePosition = containerLeft + startWidth;

    const scheduleWidth = width => {
      pendingGuidePosition = containerLeft + width;
      if (frameId) return;
      frameId = window.requestAnimationFrame(() => {
        frameId = 0;
        updateFolderResizeGuide(guide, 'x', pendingGuidePosition);
      });
    };

    const cleanup = () => {
      if (frameId) {
        window.cancelAnimationFrame(frameId);
        frameId = 0;
      }
      guide?.remove();
      panelResizingRef.current = false;
      document.body.classList.remove('is-resizing-panel', 'is-resizing-folder-horizontal');
      window.removeEventListener('mousemove', handleMove);
      window.removeEventListener('mouseup', handleUp);
    };

    const handleMove = (moveEvent) => {
      moveEvent.preventDefault();
      const nextWidth = startWidth + moveEvent.clientX - startX;
      scheduleWidth(clampSidebarWidth(nextWidth, containerWidth));
    };

    const handleUp = (upEvent) => {
      const nextWidth = startWidth + upEvent.clientX - startX;
      const savedWidth = clampSidebarWidth(nextWidth, containerWidth);
      cleanup();
      setLeftPanelWidth(current => current === savedWidth ? current : savedWidth);
      window.requestAnimationFrame(() => {
        updateRightPanelWidth();
        updateViewContainerWidth();
      });
      saveConfig?.({ folder_left_panel_width: savedWidth }).catch(error => {
        console.error('폴더 좌우 splitter 저장 실패:', error);
      });
    };

    panelResizingRef.current = true;
    document.body.classList.add('is-resizing-panel', 'is-resizing-folder-horizontal');
    window.addEventListener('mousemove', handleMove);
    window.addEventListener('mouseup', handleUp);
  }, [isSidebarVisible, leftPanelWidth, saveConfig, updateRightPanelWidth, updateViewContainerWidth]);

    useEffect(() => () => detailResizeCleanupRef.current?.(), []);

    const detailToggleLabel = t(isDetailPanelCollapsed ? 'folder.detail.expand' : 'folder.detail.collapse');
    const toggleDetailPanel = () => setIsDetailPanelCollapsed(current => !current);
    const changeDetailPanelPosition = useCallback(position => {
        const nextPosition = normalizeDetailPanelPosition(position);
        if (nextPosition === detailPanelPosition) return;
        detailResizeCleanupRef.current?.();
        setIsDetailPanelCollapsed(false);
        setDetailPanelPosition(nextPosition);
        void saveConfigWithNotice({ folder_detail_panel_position: nextPosition });
    }, [detailPanelPosition, saveConfigWithNotice]);

    const startDetailResize = useCallback(event => {
        if (event.button !== 0) return;
        event.preventDefault();
        detailResizeCleanupRef.current?.();
        const panel = rightPanelRef.current;
        const panelRect = panel?.getBoundingClientRect();
        const axis = isDetailPanelRight ? 'x' : 'y';
        const startPointer = isDetailPanelRight ? event.clientX : event.clientY;
        const startSize = isDetailPanelRight ? visibleDetailPanelWidth : visibleDetailPanelHeight;
        const containerSize = isDetailPanelRight ? panel?.clientWidth || 900 : contentAreaHeight;
        const panelEnd = isDetailPanelRight
            ? (panelRect?.right || window.innerWidth) - (panel?.clientLeft || 0)
            : (panelRect?.bottom || window.innerHeight) - (panel?.clientTop || 0);
        const clampSize = isDetailPanelRight ? clampDetailWidth : clampDetailHeight;
        const guide = createFolderResizeGuide(axis, panelEnd - startSize);
        const resizingClass = isDetailPanelRight ? 'is-resizing-folder-horizontal' : 'is-resizing-folder-vertical';
        let frameId = 0;
        let pendingSize = startSize;

        const nextSize = pointerEvent => clampSize(startSize - (
            (isDetailPanelRight ? pointerEvent.clientX : pointerEvent.clientY) - startPointer
        ), containerSize);
        const cleanup = () => {
            if (frameId) window.cancelAnimationFrame(frameId);
            guide?.remove();
            panelResizingRef.current = false;
            detailResizeCleanupRef.current = null;
            document.body.classList.remove('is-resizing-panel', resizingClass);
            window.removeEventListener('mousemove', handleMove);
            window.removeEventListener('mouseup', handleUp);
            window.removeEventListener('blur', cleanup);
        };
        const handleMove = moveEvent => {
            moveEvent.preventDefault();
            pendingSize = nextSize(moveEvent);
            if (frameId) return;
            frameId = window.requestAnimationFrame(() => {
                frameId = 0;
                updateFolderResizeGuide(guide, axis, panelEnd - pendingSize);
            });
        };
        const handleUp = upEvent => {
            const savedSize = nextSize(upEvent);
            cleanup();
            if (isDetailPanelRight) setDetailPanelWidth(savedSize);
            else setDetailPanelHeight(savedSize);
            window.requestAnimationFrame(updateViewContainerWidth);
            void saveConfigWithNotice({
                [isDetailPanelRight ? 'folder_detail_panel_width' : 'folder_detail_panel_height']: savedSize,
            });
        };

        detailResizeCleanupRef.current = cleanup;
        panelResizingRef.current = true;
        document.body.classList.add('is-resizing-panel', resizingClass);
        window.addEventListener('mousemove', handleMove);
        window.addEventListener('mouseup', handleUp);
        window.addEventListener('blur', cleanup);
    }, [contentAreaHeight, visibleDetailPanelHeight, isDetailPanelRight, saveConfigWithNotice, updateViewContainerWidth, visibleDetailPanelWidth]);

  const handleSort = useCallback((key, toggleSameKey = true) => {
        if (isRecentList) {
            changeRecentListOptions({
                sortKey: key,
                sortOrder: recentListOptions.sortKey === key && toggleSameKey && recentListOptions.sortOrder === 'asc' ? 'desc' : 'asc',
            });
            return;
        }
    if (sortKey === key && toggleSameKey) {
      setSortOrder(prev => prev === 'asc' ? 'desc' : 'asc');
    } else {
      setSortKey(key);
      setSortOrder('asc');
    }
  }, [changeRecentListOptions, isRecentList, recentListOptions, sortKey]);

  const handleToggleSortOrder = useCallback(() => {
    setSortOrder(current => current === 'asc' ? 'desc' : 'asc');
  }, []);

  const handleSaveLayout = useCallback(async () => {
    const name = (await requestTextInput({
      title: t('menu_save_layout'),
      message: t('dlg_save_lay_msg'),
      initialValue: '',
      inputId: 'folder-layout-save-input',
    }))?.trim();
    if (!name) return;
    const currentLayouts = config?.folder_saved_layouts && typeof config.folder_saved_layouts === 'object'
      ? { ...config.folder_saved_layouts }
      : {};
    if (currentLayouts[name]) {
      const response = await window.electronAPI?.showMessage?.({
        type: 'question',
        title: t('dlg_warn'),
        message: `${name}\n${t('lbl_conflict_desc')}`,
        buttons: 'yes-no',
        defaultChoice: 'no',
        language: config?.language || config?.lang || 'ko',
      });
      if (response !== 'yes') return;
    }
    currentLayouts[name] = {
      sortKey,
      sortOrder,
      groupKey,
      columns: serializeColumnLayout(columnLayout),
    };
    await saveConfigWithNotice({ folder_saved_layouts: currentLayouts });
  }, [columnLayout, config?.folder_saved_layouts, config?.language, config?.lang, groupKey, requestTextInput, saveConfigWithNotice, sortKey, sortOrder, t]);

    const handleAddLayout = useCallback(async layout => {
        const currentLayouts = config?.folder_saved_layouts || {};
        const name = (await requestTextInput({
            title: t('layout_add_title'),
            message: t('dlg_save_lay_msg'),
            initialValue: '',
            inputId: 'folder-layout-add-input',
            validate: value => {
                const trimmed = value.trim();
                if (!trimmed) return t('dlg_save_lay_msg');
                return Object.hasOwn(currentLayouts, trimmed) ? t('layout_name_exists') : '';
            },
        }))?.trim();
        if (!name) return null;
        await saveConfig?.({
            folder_saved_layouts: {
                ...currentLayouts,
                [name]: { ...layout, columns: serializeColumnLayout(layout.columns) },
            },
        });
        return name;
    }, [config?.folder_saved_layouts, requestTextInput, saveConfig, t]);

    const handleDeleteLayout = useCallback(async name => {
        if (!name || !savedLayouts.includes(name) || layoutDeleteBusyRef.current) return false;
        layoutDeleteBusyRef.current = true;
        try {
            const response = await window.electronAPI?.showMessage?.({
                type: 'question',
                title: t('menu_del_layout'),
                message: t('layout_delete_confirm', [name]),
                buttons: 'yes-no',
                defaultChoice: 'no',
                language: config?.language || config?.lang || 'ko',
            });
            if (response !== 'yes') return false;
            const currentLayouts = { ...(config?.folder_saved_layouts || {}) };
            delete currentLayouts[name];
            await saveConfig?.({ folder_saved_layouts: currentLayouts });
            return true;
        } catch (error) {
            showToast?.({ key: 'config_save_failed', values: { msg: error?.message || String(error) } });
            return false;
        } finally {
            layoutDeleteBusyRef.current = false;
        }
    }, [config?.folder_saved_layouts, config?.language, config?.lang, saveConfig, savedLayouts, showToast, t]);

  const handleApplyLayout = useCallback(name => {
    const layout = config?.folder_saved_layouts?.[name];
    if (!layout || typeof layout !== 'object') return;
    if (layout.sortKey) setSortKey(layout.sortKey);
    if (layout.sortOrder) setSortOrder(layout.sortOrder);
    if (layout.groupKey) setGroupKey(layout.groupKey);
    if (layout.columns) {
      const nextColumns = normalizeColumnLayout(layout.columns);
      setColumnLayout(nextColumns);
      saveConfigWithNotice({ folder_column_layout: serializeColumnLayout(nextColumns) });
    }
  }, [config?.folder_saved_layouts, saveConfigWithNotice]);

    const handleApplyColumnLayout = useCallback(async changes => {
        const updates = {};
        const current = changes.find(entry => entry.name === '')?.layout;
        const savedChanges = changes.filter(entry => entry.name !== '');
        if (current) {
            updates.folder_column_layout = serializeColumnLayout(current.columns);
            updates.folder_sort_key = current.sortKey;
            updates.folder_sort_order = current.sortOrder;
            updates.folder_group_key = current.groupKey;
        }
        if (savedChanges.length > 0) {
            updates.folder_saved_layouts = {
                ...(config?.folder_saved_layouts || {}),
                ...Object.fromEntries(savedChanges.map(({ name, layout }) => [name, {
                    ...config?.folder_saved_layouts?.[name],
                    ...layout,
                    columns: serializeColumnLayout(layout.columns),
                }])),
            };
        }
        if (Object.keys(updates).length === 0) return;
        await saveConfig?.(updates);
        if (current) {
            setColumnLayout(normalizeColumnLayout(current.columns));
            setSortKey(current.sortKey);
            setSortOrder(current.sortOrder);
            setGroupKey(current.groupKey);
        }
    }, [config?.folder_saved_layouts, saveConfig]);

    const measureDetailContent = useCallback(height => {
        if (height > 0) setDetailContentHeight(Math.min(height, DEFAULT_DETAIL_HEIGHT));
    }, []);
    const handleDetailContentHeightChange = isDetailPanelRight || isDetailPanelCollapsed || manualDetailHeight
        ? undefined : measureDetailContent;

  const handleColumnLayoutChange = useCallback((nextLayout, persist = false) => {
    const normalized = normalizeColumnLayout(nextLayout);
    setColumnLayout(normalized);
    if (persist) {
      saveConfig?.({ folder_column_layout: serializeColumnLayout(normalized) }).catch(error => {
        console.error('폴더 컬럼 레이아웃 저장 실패:', error);
      });
    }
  }, [saveConfig]);

    const openLayoutEditor = (name = '') => {
        setLayoutEditorTarget(name);
        setShowLayoutDialog(true);
    };

  const handleExportCsv = useCallback(async () => {
    if (filteredFileData.length === 0) {
      await window.electronAPI?.showMessage?.({
        type: 'info',
        title: t('dlg_exp_title'),
        message: t('dlg_exp_no_data'),
        language: config?.language || config?.lang || 'ko',
      });
      return;
    }
    const filePath = await window.electronAPI?.saveFile?.(t('dlg_exp_title'), [
      { name: 'CSV', extensions: ['csv'] },
    ], 'My_Library_Export.csv');
    if (!filePath) return;
    const exportColumns = columnLayout.filter(column => column.visible);
    const headers = exportColumns.map(column => t(column.labelKey));
    const rows = unfoldedFileData.flatMap(group => group.files).map(file => exportColumns.map(column => {
      if (column.key === 'folder_path') return file.folder_path || parentPath(file.full_path || file.path);
      if (column.key === 'author') return file.author || file.writer || '';
      if (column.key === 'cover') return coverPreviewStore.resolve(file).cover ? t('folder_cover_img') : '';
      if (column.key === 'viewer_reading_status') return viewerReadingStatusText(file.viewerStatus, t);
      if (column.key === 'viewer_bookmark_status') return viewerBookmarkStatusText(file.viewerStatus, t);
      return file[column.key] ?? '';
    }));
    const result = await window.electronAPI?.exportCsv?.(filePath, headers, rows);
    await window.electronAPI?.showMessage?.({
      type: result?.success ? 'info' : 'error',
      title: result?.success ? t('dlg_exp_title') : t('dlg_err'),
      message: result?.success ? t('dlg_exp_done') : t('dlg_err_occurred', [result?.message || t('msg_failed')]),
      language: config?.language || config?.lang || 'ko',
    });
  }, [columnLayout, config?.language, config?.lang, coverPreviewStore, filteredFileData, unfoldedFileData, t]);

    const showingFolderScan = showingFolderList && scanning;
    const listFeedback = showingFolderScan ? (
        <FolderScanFeedback
            compact={filteredFileData.length > 0}
            message={statusMessage}
            progress={scanProgress}
            onCancel={cancelScan}
            t={t}
        />
    ) : isLibrarySearchActive && librarySearchLoading ? (
        <span role="status">{t('folder_searching_libraries')}</span>
    ) : null;
    const selectionStatusParts = isDashboard || isCatalogView || listFeedback
        ? undefined
        : formatStatusParts(t, catalogLanguage, folderTotals, selectedFiles.length, selectedFilesTotalBytes);
    const selectionLabel = selectedFiles.length > 0
        ? t('workspace.chosenCount', [selectedFiles.length.toLocaleString(catalogLanguage)])
        : t('workspace.selectAll');

  // View Stack
  const renderViewStack = () => {
    const viewNavigationRestore = characterIndexNavigation?.files === displayedFileData
        && characterIndexNavigation.viewMode === viewMode
        ? characterIndexNavigation
        : navigationRestore;
    const props = {
      fileData: filteredFileData,
      groupedData: groupedFileData,
      fileLookup,
      onToggleGroup: toggleFileGroup,
      selectedFiles,
      selectedFileSet,
      activeSelectedPath,
      navigationRestore: viewNavigationRestore,
      onNavigationRestore: handleNavigationRestore,
      sortKey,
      sortOrder,
      groupKey,
      onSelect: handleFileSelect,
      onOpenFile: handleFileOpen,
      onDragSelect: selectPaths,
      onFileDragStart: handleFileDragStart,
      onContextMenu: showFileContextMenu,
      onClearSelection: clearSelection,
      onVisibleFilesChange: handleVisibleFilesChange,
        onFirstRowHeightChange: fitFirstRow ? setFirstRowHeight : undefined,
      onScroll: event => {
        viewScrollPositionsRef.current[viewMode] = event.currentTarget.scrollTop;
      },
      t,
    };
    switch (viewMode) {
      case 'thumbnail': return <ThumbnailView {...props} scale={itemScale} />;
      case 'tile': return <TileView {...props} scale={itemScale} />;
      case 'table':
      default: return <FileTableView ref={fileTableRef} files={filteredFileData} groupedData={groupedFileData} onToggleGroup={toggleFileGroup} selectedFiles={selectedFiles} selectedFileSet={selectedFileSet} activeSelectedPath={activeSelectedPath} navigationRestore={viewNavigationRestore} onNavigationRestore={handleNavigationRestore} onSelect={handleFileSelect} onOpenFile={handleFileOpen} onDragSelect={selectPaths} onFileDragStart={handleFileDragStart} onContextMenu={showFileContextMenu} onClearSelection={clearSelection} onVisibleFilesChange={handleVisibleFilesChange} onScroll={props.onScroll} onSort={handleSort} t={t} sortKey={isRecentList ? recentListOptions.sortKey : sortKey} sortOrder={isRecentList ? recentListOptions.sortOrder : sortOrder} groupKey={isRecentList ? 'none' : groupKey} columnLayout={columnLayout} onColumnLayoutChange={handleColumnLayoutChange} scale={itemScale} />;
    }
  };

    const renderSearchInput = (placeholder = searchPlaceholder) => (
        <FolderSearchInput
            key={searchResetToken}
            initialQuery={appliedSearchQuery}
            inputRef={searchInputRef}
            onApplyQuery={applySearchQuery}
            onLiveQuery={isAnnotations ? setAppliedSearchQuery : undefined}
            onClearQuery={clearAppliedSearchQuery}
            shortcutLabel={isApplePlatform(runtimePlatform) ? '⌘ F' : 'Ctrl F'}
            searchPlaceholder={placeholder}
            librarySearchLoading={librarySearchLoading}
            clearLabel={t('folder_search_clear')}
            searchLabel={t('btn_search')}
            searchHistory={searchHistory}
            onRemoveSearchHistory={removeSearchQuery}
            onClearSearchHistory={clearSearchHistory}
            historyLabel={t('folder_search_history')}
            historyEmptyLabel={t('folder_search_history_empty')}
            historyDeleteLabel={t('folder_search_history_delete')}
            historyClearLabel={t('folder_search_history_clear')}
        />
    );

    const returnFromAnnotations = () => {
        const origin = annotationOriginRef.current;
        if (origin?.kind === 'recent-reading') return handleSelectRecentReading();
        if (origin?.kind === 'folder' && selectedFolderPath) {
            return handleSafeFolderNavigation(selectedFolderPath, { source: 'shortcut' });
        }
        const kind = origin?.kind === 'collection' && !readingLists.collections.some(item => item.id === origin.collectionId)
            ? 'collections' : origin?.kind;
        handleSelectReadingList(READING_LIST_KINDS.includes(kind) ? kind : 'dashboard', kind === 'collection' ? origin.collectionId : '', 'back');
    };

  return (
    <FolderCoverPreviewContext.Provider value={coverPreviewStore}>
    <div className="folder-tab">
      <div
        className="folder-main-area"
        data-shelf={isDashboard ? 'dashboard' : folderSource}
        data-catalog={isCatalogView || undefined}
        data-path-open={showGotoPathHistory ? '' : undefined}
        ref={mainAreaRef}
        style={{ '--folder-sidebar-width': `${leftPanelWidth}px` }}
      >
        {/* Left Panel */}
          <div
            id="folder-explorer-panel"
            className={`folder-left-panel${isSidebarVisible ? '' : ' is-collapsed'}`}
            style={{ flexBasis: `${leftPanelWidth}px`, width: `${leftPanelWidth}px` }}
            inert={isSidebarVisible ? undefined : ''}
            aria-hidden={!isSidebarVisible}
            onMouseDownCapture={() => markFolderPanelFocus('explorer')}
            onFocusCapture={() => markFolderPanelFocus('explorer')}
          >
            <div className="sidebar-container">
              <FolderSidebar
                libraries={libraries}
                libraryEntries={libraryEntries}
                favorites={favoriteEntries}
                selectedFolderPath={selectedFolderPath}
                onSelectFolder={handleSafeFolderNavigation}
                onSelectLibraryFolder={handleLibrarySelect}
                onRemoveLibrary={removeLibrary}
                onFolderContextMenu={showFolderContextMenu}
                onLibraryContextMenu={showLibraryContextMenu}
                onOpenLibrarySettings={openLibrarySettings}
                onSyncLibrary={runLibraryIndexAction}
                recentReadingSelected={isRecentReading}
                recentReadingCount={recentReadingFiles.length}
                onSelectRecentReading={handleSelectRecentReading}
                readingListSelected={readingListKind}
                recentAddedCount={readingLists.recentAddedCount}
                recentUpdatedCount={readingLists.recentUpdatedCount}
                wishlistCount={readingLists.wishlistCount}
                collectionCount={readingLists.collections.length}
                authorCount={authorCount}
                annotationCount={annotationCatalog.entries.length}
                onSelectReadingList={handleSelectReadingList}
                missingCount={missingData.length}
                onCheckMissingVolumes={checkMissingVolumes}
                isCheckingMissing={isCheckingMissing}
                missingCheckDisabled={preparingDuplicates}
                libraryScanStateMap={libraryScanStateMap}
                refreshToken={treeRefreshToken}
                onRefresh={handleRefreshTree}
                refreshing={folderRefreshBusy}
                refreshDisabled={folderRefreshBusy}
                t={t}
              />
            </div>
            <div className="workspace-library-actions">
                <button type="button" onClick={openLibrarySettings}>
                    <UiIcon name="FolderPlus" size={15} /><span>{t('workspace.manage')}</span>
                </button>
                <button type="button" className="ui-icon-button" data-tooltip={t('workspace.help')}
                    aria-label={t('workspace.help')} onClick={onHelp}>
                    <UiIcon name="CircleHelp" />
                </button>
            </div>
          </div>
          <div
            className={`folder-resizer folder-resizer-vertical${isSidebarVisible ? '' : ' is-collapsed'}`}
            role="separator"
            aria-orientation="vertical"
            inert={isSidebarVisible ? undefined : ''}
            aria-hidden={!isSidebarVisible}
            onMouseDown={startHorizontalResize}
          />

        {/* List and detail panes */}
        <div
            className={`folder-right-panel folder-content-area${isDetailPanelRight ? ' is-detail-right' : ''}`}
            ref={rightPanelRef}
            style={{ '--folder-right-panel-width': `${rightPanelWidth}px` }}
            onMouseDownCapture={() => markFolderPanelFocus('list')}
            onFocusCapture={() => markFolderPanelFocus('list')}
        >
            <div className="folder-browser-pane">
              <div className="right-toolbar">
              <FolderPathBar
                value={gotoPathDraft}
                idleLocation={isRecentList || isCompletedList || readingListKind === 'wishlist' ? readingListTitle : ''}
                virtualLocation={isCatalogView || isFavoritesView ? readingListTitle : isCollectionView ? `${t('reading_lists.collections')}${readingListKind === 'collection' ? ` / ${activeCollection?.name || ''}` : ''}` : ''}
                history={gotoPathHistory}
                inputRef={gotoPathInputRef}
                isOpen={showGotoPathHistory}
                onChange={setGotoPathDraft}
                onNavigate={handlePathNavigation}
                onOpenChange={setShowGotoPathHistory}
                canFavorite={!isReadingList && Boolean(selectedFolderPath && saveConfig) && gotoPathDraft.trim() === selectedFolderPath.trim()}
                isFavorite={isFavoriteFolder(favoriteEntries, selectedFolderPath)}
                favoriteDisabled={savingPathFavorite}
                onToggleFavorite={togglePathFavorite}
                shortcutLabel={formatPrimaryShortcut('L', runtimePlatform)}
                canGoBack={isAuthorDetail || isCompletedList || readingListKind === 'collection' || (!isReadingList && (folderNavigation.index > 0 || Boolean(collectionFolderOriginRef.current)))}
                canGoForward={!isReadingList && folderNavigation.index < folderNavigation.entries.length - 1}
                canGoUp={isCompletedList || readingListKind === 'collection' || Boolean(upFolderPath) || (!isReadingList && collectionFolderOriginRef.current?.path === selectedFolderPath)}
                onBack={() => void handleFolderHistoryNavigation(-1)}
                onForward={() => void handleFolderHistoryNavigation(1)}
                onUp={handleParentFolderNavigation}
                onRefresh={() => isReadingList ? handleRefresh() : handleSmartRefresh(true)}
                refreshDisabled={folderRefreshBusy || (!isReadingList && !selectedFolderPath)}
                t={t}
              />
            <div className="right-toolbar-left">
              {!onPanelChange && <button
                type="button"
                className={`toggle-btn folder-list-sidebar-toggle ${isSidebarVisible ? 'active' : ''}`}
                onClick={() => setIsSidebarVisible(visible => !visible)}
                title={t(isSidebarVisible ? 'folder_sidebar_on' : 'folder_sidebar_off')}
                aria-label={t(isSidebarVisible ? 'folder_sidebar_on' : 'folder_sidebar_off')}
                aria-pressed={isSidebarVisible}
                aria-expanded={isSidebarVisible}
                aria-controls="folder-explorer-panel"
              >
                <img
                  className="folder-list-sidebar-toggle-icon"
                  src={leftSidebarIcon}
                  alt=""
                  aria-hidden="true"
                />
              </button>}
              
                {isRecentList && <RecentReadingToolbar
                    inline
                    kind={folderSource}
                    options={recentListOptions}
                    extensions={recentListExtensions}
                    onChange={changeRecentListOptions}
                    onReset={resetRecentListOptions}
                    count={filteredFileData.length}
                    total={activeRawFileData.length}
                    t={t}
                />}
              {showBrowseFilters && (
                <FolderToolbar
                  t={t}
                  sortKey={sortKey}
                  sortOrder={sortOrder}
                  onSort={handleSort}
                  onToggleSortOrder={handleToggleSortOrder}
                  groupKey={groupKey}
                  setGroupKey={setGroupKey}
                  filters={{
                      selection: activeBrowseSelection,
                      formats: browseChoices.formats,
                      initials: browseChoices.initials,
                      onChange: changeBrowseFilters,
                      onReset: resetFolderFilters,
                      count: filteredFileData.length,
                      folderCount,
                      showingFolderList,
                      includeSubfolders: showingFolderList && includeSubfolders,
                      filesOnly,
                      metadataMissingOnly,
                      scanBusy: shouldDisableFolderToggles(scanning, preparingDuplicates),
                      onToggleSubfolders: handleIncludeSubfoldersChange,
                      onToggleFilesOnly: () => {
                          clearSelection();
                          setFilesOnly(value => !value);
                      },
                      onToggleMetadata: () => setMetadataMissingOnly(value => !value),
                  }}
                />
              )}
                {browseChoices && <FolderQuickFilters
                    formats={browseChoices.formats}
                    selection={activeBrowseSelection}
                    onChange={changeBrowseFilters}
                    t={t}
                />}
                {(!isCatalogView || showDetailPanel) && !isDashboard && <div className="folder-view-tools">
                    {showBrowseFilters && (
                        <FolderLayoutMenu
                            t={t}
                            savedLayouts={savedLayouts}
                            onEditLayout={openLayoutEditor}
                            onSaveLayout={handleSaveLayout}
                            onDeleteLayout={handleDeleteLayout}
                            onApplyLayout={handleApplyLayout}
                        />
                    )}
                    {!isCatalogView && (
                        <div className="view-controls">
                            {[
                                ['table', 'menu_detail', 'List'],
                                ['thumbnail', 'menu_thumbnail', 'LayoutGrid'],
                                ['tile', 'menu_tile', 'Rows3'],
                            ].map(([mode, label, icon]) => (
                                <button key={mode} type="button"
                                    className={`view-icon-btn${viewMode === mode ? ' active' : ''}`}
                                    data-tooltip={t(label)}
                                    aria-label={t(label)}
                                    aria-pressed={viewMode === mode}
                                    onClick={() => handleViewModeChange(mode)}
                                >
                                    <UiIcon name={icon} size={16} />
                                </button>
                            ))}
                        </div>
                    )}
                    {showBrowseFilters && (
                        <FolderMoreMenu
                            t={t}
                            collectionRoot={readingListKind === 'collections'}
                            onEditLayout={openLayoutEditor}
                            onExportCsv={handleExportCsv}
                            detailPosition={nextDetailPosition}
                            onMoveDetails={() => changeDetailPanelPosition(nextDetailPosition)}
                            hasResults={displayedFileData.length > 0}
                            onSelectAll={selectAll}
                            duplicateEnabled={enableDupCheck}
                            duplicateBusy={listDuplicateCheck.busy}
                            scanBusy={shouldDisableFolderToggles(scanning, preparingDuplicates)}
                            onToggleDuplicates={handleDupCheckChange}
                            onCheckMissing={checkMissingVolumes}
                            checkingMissing={isCheckingMissing}
                            canRename={selectedFileObjects.length > 0 && !hasSelectedDirectories}
                            onRename={() => setShowMultiRenameDialog(true)}
                        />
                    )}
                    {showDetailPanel && (
                        <button type="button" className="folder-detail-panel-toggle"
                            onClick={toggleDetailPanel}
                            data-tooltip={detailToggleLabel}
                            aria-label={detailToggleLabel}
                            aria-expanded={!isDetailPanelCollapsed}
                            aria-controls="folder-detail-panel"
                        >
                            <UiIcon name={isDetailPanelRight ? 'PanelRight' : 'PanelBottom'} size={17} />
                        </button>
                    )}
                    {!isCatalogView && <button type="button" className="browse-actions"
                        aria-haspopup="menu" disabled={!activeSelectedFile}
                        onClick={showSelectedFileActions}>
                        <UiIcon name={readingListKind === 'collections' ? 'Layers' : 'Wrench'} size={15} />
                        <span>{t(readingListKind === 'collections' ? 'reading_lists.manage' : 'workspace.folderCommands')}</span>
                    </button>}
                </div>}
            </div>

            <div className="right-toolbar-right">
              {isCollectionView && <button type="button" className="refresh-btn recent-reading-clear-button" onClick={() => setCollectionDialog({})}>
                  <FaIcon name={readingLists.collections.length ? 'gear' : 'plus'} size={12} />
                  {t(readingLists.collections.length ? 'reading_lists.manage' : 'reading_lists.create')}
              </button>}
              {!isDashboard && !isAnnotations && <div className="folder-search-control">
                {!isReadingList && libraries.length > 0 && (
                    <ToolbarSelect
                        className="browse-search-location"
                        menuClassName="folder-search-menu"
                        chevron
                        label={t('workspace.searchPlace')}
                        value={searchHere ? 'here' : 'libraries'}
                        options={[
                            { value: 'here', label: t('workspace.searchHere') },
                            { value: 'libraries', label: t('workspace.searchLibraries') },
                        ]}
                        onChange={value => {
                            if (searchHere === (value === 'here')) return;
                            librarySearchRequestRef.current += 1;
                            setSearchHere(value === 'here');
                            clearBrowseFilters();
                        }}
                    />
                )}
                {!isReadingList && libraries.length > 0 && !searchHere && (
                    <ToolbarSelect
                        className="folder-search-scope"
                        menuClassName="folder-search-menu"
                        chevron
                        label={t('folder_search_scope')}
                        value={searchScope}
                        options={[
                            { value: 'metadata', label: t('folder_search_scope_metadata') },
                            { value: 'content', label: t('folder_search_scope_content') },
                            { value: 'all', label: t('folder_search_scope_all') },
                        ]}
                        onChange={value => {
                            if (value !== searchScope) handleSearchScopeChange(value);
                        }}
                    />
                )}
                {renderSearchInput()}
                {!isReadingList && <div className="content-index-control">
                    <button
                        type="button"
                        className={`content-index-btn ${contentIndexRunning ? 'is-running' : ''}`}
                        onClick={openContentIndexDialog}
                        title={contentIndexButtonLabel}
                        aria-label={contentIndexButtonLabel}
                        aria-haspopup="dialog"
                        aria-busy={contentIndexRunning}
                    >
                        {contentIndexRunning ? (
                            <span className="content-index-spinner" aria-hidden="true">
                                <FaIcon name="spinner" size={12} />
                            </span>
                        ) : (
                            <UiIcon name="Database" size={16} />
                        )}
                    </button>
                    {showContentIndexSearchHint && (
                        <div className="content-index-search-hint" role="status" aria-live="polite">
                            {t('folder_content_index_search_hint')}
                        </div>
                    )}
                </div>}
              </div>}
              {!isReadingList && (
                <button
                  type="button"
                  className={`folder-tag-search-btn ${folderTagSelections.length > 0 ? 'active' : ''}`}
                  onClick={openFolderTagSearch}
                  title={folderTagSearchButtonLabel}
                  aria-label={folderTagSearchButtonLabel}
                  aria-pressed={folderTagSelections.length > 0}
                >
                  <UiIcon name="Tags" size={15} />
                  <span>{t('folder_tag_search_button').replace(/^#/, '')}</span>
                  {folderTagSelections.length > 0 && (
                    <strong aria-label={t('folder_tag_selected_count', [folderTagSelections.length])}>
                      {folderTagSelections.length}
                    </strong>
                  )}
                </button>
              )}
              {isRecentReading && (
                <button
                  className="refresh-btn recent-reading-clear-button is-danger"
                  onClick={() => void clearRecentReading()}
                  title={t('folder.recent.clear')}
                  disabled={recentReadingFiles.length === 0}
                >
                  <FaIcon name="trash" size={11} />
                  <span>{t('folder.recent.clear')}</span>
                </button>
              )}
            </div>
          </div>

            {isRecentList && <p className="reading-list-note">{t(`reading_lists.${isRecentReading ? 'recent_reading_hint' : readingListKind === 'recent-added' ? 'recent_added_hint' : 'recent_updated_hint'}`)}</p>}


            {isLibrarySearchActive && !librarySearchLoading && (searchWarning || librarySearchResults.length >= LIBRARY_SEARCH_RESULT_LIMIT) && (
                <div className="browse-notice" role="status">
                    <UiIcon name="AlertCircle" size={15} />
                    {searchWarning && <span>{t(searchWarning)}</span>}
                    {librarySearchResults.length >= LIBRARY_SEARCH_RESULT_LIMIT && (
                        <span>{t('workspace.searchReturned')} {librarySearchResults.length.toLocaleString(catalogLanguage)} · {t('workspace.noteLimit')}</span>
                    )}
                    {searchWarning && <button type="button" onClick={() => setSearchSubmitToken(current => current + 1)}>{t('action_refresh')}</button>}
                </div>
            )}
          <div
            className={`view-container${characterIndexEntries.length > 0 ? ' has-character-index' : ''}`}
            tabIndex={isCatalogView ? -1 : 0}
            onKeyDown={handleFileNavigationKeyDown}
            onPointerDownCapture={event => {
                if (event.button < 3) cancelFolderLocationRestore();
                if (event.button === 0 && !isCatalogView
                    && !event.target.closest('input, textarea, select, button, a, [contenteditable]')) {
                    event.currentTarget.focus({ preventScroll: true });
                }
            }}
            onWheelCapture={cancelFolderLocationRestore}
            ref={viewContainerRef}
            style={{ '--folder-view-width': `${viewContainerWidth}px` }}
            aria-busy={isReadingList ? (isRecentReading ? recentReadingLoading : readingLists.loading || (isDashboard && readingLists.overviewLoading)) : Boolean(listFeedback)}
          >
            {readingListKind && !isDashboard && readingListError ? (
                <div className="recent-reading-state" role="alert">
                    <span>{readingListError}</span>
                    <button type="button" onClick={() => void refreshActiveReadingList()}>{t('action_refresh')}</button>
                </div>
            ) : (isRecentReading && recentReadingLoading && !recentReadingLoaded) || (readingListKind && !isDashboard && readingLists.loading && !readingLists.files.length) ? (
               <div className="recent-reading-state" role="status">
                 <FaIcon name="spinner" className="content-index-spinner" size={15} />
                 <span>{t(isRecentReading ? 'folder.recent.loading' : 'reading_lists.loading')}</span>
               </div>
             ) : isDashboard ? (
                <ReadingDashboard
                    t={t}
                    active={active}
                    catalogReady={readingLists.catalogLoaded}
                    overviewReady={readingLists.overviewLoaded}
                    catalogError={readingListError}
                    overviewError={readingLists.overviewError}
                    onRefreshCatalog={refreshReadingList}
                    onRefreshOverview={refreshReadingOverview}
                    onGoToPath={focusGotoPathInput}
                    onOpenLibrary={() => handleLibrarySelect(resolveLastSelectedLibrary(libraries, config?.last_selected_library))}
                    onDetails={file => {
                        handleSelectRecentReading();
                        selectFile(file.path || file.full_path);
                        setIsDetailPanelCollapsed(false);
                    }}
                    language={catalogLanguage}
                    files={readingLists.catalogFiles}
                    recentFiles={dashboardRecentFiles}
                    annotationCatalog={annotationCatalog}
                    onRefreshAnnotations={refreshAnnotations}
                    libraries={libraryEntries}
                    collections={readingLists.collections}
                    wishlistCount={readingLists.wishlistCount}
                    recentAddedCount={readingLists.recentAddedCount}
                    recentLoading={recentReadingLoading || (!recentReadingLoaded && !recentReadingError)}
                    recentError={recentReadingError ? t('reading_lists.load_failed') : ''}
                    onRefreshRecent={loadRecentReading}
                    onOpenFile={openFileInViewer}
                    onNavigate={kind => kind === 'recent-reading' ? handleSelectRecentReading() : handleSelectReadingList(kind)}
                    onOpenLibrarySettings={openLibrarySettings}
                />
             ) : isCatalogView ? (
                readingListKind === 'authors'
                    ? <AuthorsBrowser key={libraryPathsKey} files={readingLists.files} profileStore={authorProfileStore} query={localSearchQuery} language={config?.language || config?.lang || 'ko'} thumbnailScale={itemScales.thumbnail} onOpenFile={openFileInViewer} onSelectBook={handleAuthorBookSelect} selectedBookPath={authorBookPath} onBackActionChange={handleAuthorBackActionChange} t={t} />
                    : <AnnotationsBrowser
                        key={libraryPathsKey}
                        catalog={annotationCatalog}
                        onRefresh={refreshAnnotations}
                        onDelete={deleteAnnotation}
                        query={localSearchQuery}
                        renderSearch={renderSearchInput}
                        onResetSearch={resetSearchQuery}
                        onBack={returnFromAnnotations}
                        language={catalogLanguage}
                        onOpenFile={openFileInViewer}
                    />
             ) : !filteredFileData.length && listFeedback ? (
                showingFolderScan ? listFeedback : <div className="recent-reading-state">{listFeedback}</div>
             ) : !filteredFileData.length && showingFolderList && (scanFailed || scanCancelled) ? (
                <div className="browse-empty" role={scanFailed ? 'alert' : 'status'}>
                    <UiIcon name={scanFailed ? 'FolderX' : 'FolderSync'} size={32} />
                    <strong>{t(scanFailed ? 'workspace.folderOffline' : 'folder_library_scan_cancelled')}</strong>
                    <span>{selectedFolderPath}</span>
                    <button type="button" onClick={() => void handleRefresh()}>{t('action_refresh')}</button>
                </div>
             ) : !filteredFileData.length && (normalizedSearchQuery || showBrowseFilters && (
                    isFolderTagSearchActive || filesOnly || metadataMissingOnly || matchingFileData.length > 0
                )) ? (
                <div className="browse-empty" role="status">
                    <UiIcon name="Search" size={32} />
                    <strong>{t(searchWarning || 'workspace.noMatches')}</strong>
                    {normalizedSearchQuery && <span>{normalizedSearchQuery}</span>}
                    <button type="button" onClick={clearBrowseFilters}>{t('workspace.resetFilters')}</button>
                </div>
             ) : !isReadingList && !filteredFileData.length ? (
                <div className="browse-empty" role="status">
                    <UiIcon name="FolderOpen" size={34} />
                    <strong>{t(selectedFolderPath ? 'workspace.emptyFolder' : 'folder.status.no_folder')}</strong>
                    {selectedFolderPath && <span>{selectedFolderPath}</span>}
                    {upFolderPath && <button type="button" onClick={handleParentFolderNavigation}>{t('folder.goto.up')}</button>}
                </div>
             ) : isReadingList && filteredFileData.length === 0 ? (
               <div className="recent-reading-state">
                 <FaIcon name={isFavoritesView ? 'star' : 'bookOpen'} size={22} />
                 <span>{t(isFavoritesView ? 'folder.sidebar.empty_favorites' : isRecentReading ? 'folder.recent.empty' : readingListKind === 'collections' ? 'reading_lists.collections_empty' : readingListKind === 'wishlist' ? 'reading_lists.wishlist_empty' : 'reading_lists.empty')}</span>
               </div>
             ) : renderViewStack()}
             {characterIndexEntries.length > 0 && (
                <FolderCharacterIndex
                    entries={characterIndexEntries}
                    onNavigate={handleCharacterIndexNavigate}
                    scrollContainerRef={viewContainerRef}
                    t={t}
                />
             )}
          </div>
          <div className="right-bottom-bar">
            {!isDashboard && (
                <button type="button" className="folder-detail-position-button"
                    data-position={nextDetailPosition}
                    data-tooltip={t(`folder.detail.${nextDetailPosition}`)}
                    aria-label={t(`folder.detail.${nextDetailPosition}`)}
                    onClick={() => changeDetailPanelPosition(nextDetailPosition)}
                >
                    <UiIcon name={isDetailPanelRight ? 'PanelBottom' : 'PanelRight'} size={17} />
                </button>
            )}
            <div className="status-info" title={selectionStatusParts?.join(' · ')}>
              {isDashboard ? dashboardStatus : isCatalogView
                ? readingListKind === 'authors'
                    ? t('reading_lists.authors_status', [authorCount.toLocaleString(catalogLanguage), authorBookCount.toLocaleString(catalogLanguage)])
                    : t('reading_lists.annotations_status', [annotationCatalog.entries.length.toLocaleString(catalogLanguage)])
                : listFeedback
                ? filteredFileData.length > 0 && listFeedback
                : <span className="folder-status-totals">
                    {selectionStatusParts.map((part, index) => (
                        <span key={index}>
                            {index > 0 && <span className="folder-status-dot"> · </span>}
                            <span className="folder-status-label">{part}</span>
                        </span>
                    ))}
                </span>}
            </div>
            {!isCatalogView && displayedFileData.length > 0 && (
                <button type="button" className="browse-select-all"
                    aria-label={selectedFiles.length ? selectionLabel + ', ' + t('workspace.clearChoices') : selectionLabel}
                    title={t(selectedFiles.length ? 'workspace.clearChoices' : 'workspace.selectAll')}
                    data-selected={selectedFiles.length > 0} onClick={selectedFiles.length ? clearSelection : selectAll}>
                    {selectionLabel}{selectedFiles.length > 0 && <UiIcon name="X" size={13} />}
                </button>
            )}
            {!isCatalogView && (
                <div className="folder-status-tools">
                    <span className="scale-label">{t('folder_item_size')}</span>
                    <input
                        type="range"
                        className="scale-slider"
                        aria-label={t('folder_item_size')}
                        min="10"
                        max={scaleMax}
                        value={itemScale}
                        onChange={e => setItemScales(prev => ({ ...prev, [viewMode]: Number(e.target.value) }))}
                    />
                    <ItemJump key={browseScope} files={displayedFileData} onNavigate={handleCharacterIndexNavigate} t={t} />
                </div>
            )}
          </div>
            </div>
          {showDetailPanel && (
            <>
              <div className={`folder-detail-resizer-row ${isDetailPanelCollapsed ? 'is-collapsed' : 'is-expanded'}${isDetailPanelRight ? ' is-right' : ''}`}>
                <div
                  className="folder-resizer folder-resizer-horizontal"
                  role="separator"
                  aria-orientation={isDetailPanelRight ? 'vertical' : 'horizontal'}
                  aria-label={t('folder.detail.resize')}
                  aria-disabled={isDetailPanelCollapsed}
                  onMouseDown={isDetailPanelCollapsed ? undefined : startDetailResize}
                />
                <button type="button" className="folder-detail-edge-toggle"
                    onClick={toggleDetailPanel}
                    data-tooltip={detailToggleLabel}
                    aria-label={detailToggleLabel}
                    aria-expanded={!isDetailPanelCollapsed}
                    aria-controls="folder-detail-panel"
                >
                    <UiIcon name={isDetailPanelRight
                        ? (isDetailPanelCollapsed ? 'ChevronLeft' : 'ChevronRight')
                        : (isDetailPanelCollapsed ? 'ChevronUp' : 'ChevronDown')} size={15} />
                </button>
              </div>
                <DetailPanelDisclosure
                    label={t(hasBatchSelection ? 'workspace.allSelectedBooks' : 'folder.detail.heading')}
                    open={!isDetailPanelCollapsed}
                    position={detailPanelPosition}
                    size={isDetailPanelRight ? visibleDetailPanelWidth : visibleDetailPanelHeight}
                    onSettled={ensureActiveSelectionVisible}
                >
                    <DetailPanel position={detailPanelPosition}
                        onSearchAuthor={handleSearchAuthor}
                        onClearSelection={isCatalogView ? () => handleAuthorBookSelect(null) : clearSelection}
                        onSelectionActions={isCatalogView ? undefined : showSelectedFileActions}
                        selection={hasBatchSelection ? {
                            entries: selectedEntryObjects,
                            fileCount: selectedFileObjects.length,
                            fileSize: formatBytes(selectedFileBytes),
                            readingList: isReadingList,
                            busy: readingActionBusy,
                            onAction: action => handleContextAction(action, {
                                type: hasSelectedDirectories ? 'folder' : 'file',
                                source: 'list',
                                file: detailSelectedFile,
                            }),
                        } : null}
                        selectedFile={detailSelectedFile}
                        previewIndex={!isCatalogView && activeSelectedPath ? fileLookup.getIndex(activeSelectedPath) : 0}
                        previewCount={isCatalogView ? 1 : displayedFileData.length}
                        onNavigatePreview={isCatalogView ? undefined : handleCoverPreviewNavigate}
                        onEditRating={supportsRatingEditor(detailSelectedFile) ? () => setRatingEditorTarget(detailSelectedFile) : undefined}
                        onOpenFile={openFileInViewer}
                        onMore={showDetailActions}
                        moreMenuOpen={contextMenu?.source === 'detail'}
                        onContentHeightChange={handleDetailContentHeightChange}
                        t={t}
                    />
                </DetailPanelDisclosure>
            </>
          )}
        </div>
      </div>
      {readiveTransferPaths && <ReadiveTransferDialog paths={readiveTransferPaths} t={t} onClose={() => setReadiveTransferPaths(null)} onOpenSharing={openReadiveSharing} />}
        {ratingEditorTarget && <RatingEditorDialog file={ratingEditorTarget} t={t} onSave={executeRatingEdit} onClose={() => setRatingEditorTarget(null)} />}
        {collectionDialog && (
            <ReadingCollectionsDialog paths={collectionDialog.paths || null} collections={readingLists.collections} t={t}
                initialCollectionId={collectionDialog.initialCollectionId} initialAction={collectionDialog.initialAction}
                mutate={async request => {
                    const result = await mutateList(request);
                    if (request.operation === 'delete' && request.id === selectedCollectionId && readingListKind === 'collection') {
                        handleSelectReadingList('collections');
                    }
                    return result;
                }} onClose={() => setCollectionDialog(null)} />
        )}
        <DetailActionsMenu
            open={contextMenu?.source === 'detail'}
            anchor={contextMenu?.source === 'detail' ? contextMenu.anchor : null}
            label={t('folder.detail.more_actions')}
            onClose={closeContextMenu}
            onAction={handleContextAction}
            items={[
                { action: 'wishlist-add', label: t('reading_lists.wishlist_add'), icon: 'bookmark', disabled: listMembershipBusy || !canAddToWishlist },
                { action: 'wishlist-remove', label: t('reading_lists.wishlist_remove'), icon: 'trash', danger: true, disabled: listMembershipBusy || !canRemoveFromWishlist },
                { action: 'collection-add', label: t('reading_lists.collection_add'), icon: 'layers', disabled: listMembershipBusy },
                { action: 'mark-read', label: t('folder.reading.mark_read'), icon: 'bookOpen', disabled: readingActionBusy, separator: true },
                { action: 'reset-progress', label: t('folder.reading.reset_progress'), icon: 'arrowRotateLeft', disabled: readingActionBusy },
                { action: 'edit-rating', label: t('rating_editor_title'), icon: 'star', disabled: !supportsRatingEditor(contextMenu?.file), separator: true },
                { action: 'send-file-metadata', label: t('folder.detail.edit_metadata'), icon: 'fileLines' },
                { action: 'edit-cover', label: t('folder.detail.edit_cover'), icon: 'image', disabled: !supportsCoverEditor(contextMenu?.file) },
            ]}
        />
        <ContextMenu open={Boolean(contextMenu) && contextMenu.source !== 'detail'} x={contextMenu?.x} y={contextMenu?.y}
            libraryName={contextMenu?.type === 'library' ? contextMenu.name : ''}>
            {contextMenu && <>
            {contextMenu.type === 'collection' ? <>
                <ContextMenuItem label={t('reading_lists.open')} icon="folderOpen" onClick={() => {
                    handleSelectReadingList('collection', contextMenu.file.collectionId);
                }} />
                {['rename', 'delete'].map(action => <ContextMenuItem key={action} danger={action === 'delete'} label={t(`reading_lists.${action}`)} onClick={() => {
                    setCollectionDialog({ initialCollectionId: contextMenu.file.collectionId, initialAction: action });
                    closeContextMenu();
                }} />)}
            </> : <>
            {contextMenu.type === 'library' && <>
                <ContextMenuItem onClick={() => handleContextAction('sync-library')} icon={<UiIcon name="RefreshCw" size={15} />} label={t('setting_update_index')} />
                <ContextMenuItem onClick={() => handleContextAction('optimize-library')} icon={<UiIcon name="Tags" size={15} />} label={t('menu_optimize_meta')} />
                <div className="folder-context-menu-separator" role="separator" />
                <ContextMenuItem icon={<UiIcon name="SlidersHorizontal" size={15} />} label={t('folder_library_manage')} onClick={() => {
                    closeContextMenu();
                    openLibrarySettings();
                }} />
                <div className="folder-context-menu-separator" role="separator" />
            </>}
            <ContextMenuSubmenu label={t('reading_lists.add')} icon={contextMenu.type === 'library' ? <UiIcon name="Plus" size={15} /> : 'plus'}>
                <ContextMenuItem onClick={() => handleContextAction('wishlist-add')} disabled={listMembershipBusy || !canAddToWishlist} label={t('reading_lists.wishlist_add')} />
                <ContextMenuItem onClick={() => handleContextAction('wishlist-remove')} danger={contextMenu.type === 'file' || contextMenu.source === 'list'} disabled={listMembershipBusy || !canRemoveFromWishlist} label={t('reading_lists.wishlist_remove')} />
                {readingListKind === 'collection' && (contextMenu.type === 'file' || contextMenu.source === 'list') ? (
                    <ContextMenuItem onClick={() => handleContextAction('collection-remove')} danger disabled={listMembershipBusy} label={t('reading_lists.collection_remove')} />
                ) : (
                    <ContextMenuItem onClick={() => handleContextAction('collection-add')} label={t('reading_lists.collection_add')} />
                )}
            </ContextMenuSubmenu>
            {contextMenu.type !== 'library' && <div className="folder-context-menu-separator" role="separator" />}
          {contextMenu.type === 'library' ? (
            <>
                <ContextMenuSubmenu label={t('tools.context_menu')} icon={<UiIcon name="FileText" size={15} />}>
                    <ContextMenuItem onClick={() => handleContextAction('send-filename-optimizer')} icon="fileSignature" label={t('tools.item.filename_optimizer')} />
                    <ContextMenuItem onClick={() => handleContextAction('send-comic-tag-cleanup')} icon="sliders" label={t('tools.item.comic_tag_cleanup')} />
                    <ContextMenuItem onClick={() => handleContextAction('send-comic-tag-add')} icon="plus" label={t('tools.item.comic_tag_add')} />
                </ContextMenuSubmenu>
                <ContextMenuItem onClick={() => handleContextAction('open-explorer')} icon={<UiIcon name="FolderOpen" size={15} />} label={t('action_open_exp')} />
                <div className="folder-context-menu-separator" role="separator" />
                <ContextMenuItem onClick={() => handleContextAction('remove-library')} icon={<UiIcon name="Trash2" size={15} />} danger label={t('folder.sidebar.remove_library')} />
            </>
          ) : contextMenu.type === 'folder' ? (
            <>
              <ContextMenuItem onClick={() => handleContextAction('send-readive')} label={t('readive.send')} />
              <ContextMenuItem onClick={() => handleContextAction('open-folder')} icon="folderOpen" label={t('action_open_folder')} />
                <div className="folder-context-menu-separator" role="separator" />
                <ContextMenuItem onClick={() => handleContextAction('mark-read')} disabled={readingActionBusy} label={t('folder.reading.mark_read')} />
                <ContextMenuItem onClick={() => handleContextAction('reset-progress')} disabled={readingActionBusy} label={t('folder.reading.reset_progress')} />
                <div className="folder-context-menu-separator" role="separator" />
              <ContextMenuItem
                onClick={() => handleContextAction(
                  isFavoriteFolder(favoriteEntries, contextMenu.folderPath)
                    ? 'unfavorite-folder'
                    : 'favorite-folder'
                )}
                label={isFavoriteFolder(favoriteEntries, contextMenu.folderPath)
                  ? t('action_fav_rem')
                  : t('action_fav_add')}
                icon={isFavoriteFolder(favoriteEntries, contextMenu.folderPath) ? 'star' : 'pin'}
                danger={contextMenu.source === 'list' && isFavoriteFolder(favoriteEntries, contextMenu.folderPath)}
                shortcut={isFavoritesView && contextMenu.source === 'list' ? 'Del' : ''}
              />
              <div className="folder-context-menu-separator" />
              <ContextMenuItem onClick={() => handleContextAction('open-explorer')} icon="folderOpen" label={t('action_open_exp')} />
              <ContextMenuItem onClick={() => handleContextAction('rename-folder')} label={t('action_ren_folder')} shortcut="Shift+R" />
              {!libraries.includes(contextMenu.folderPath) && libraries.length > 0 && (
                <ContextMenuItem onClick={() => handleContextAction('move-folder-library')} label={t('action_move_folder_to_library')} />
              )}
              <div className="folder-context-menu-separator" />
              <ContextMenuItem onClick={() => handleContextAction('send-organizer')} label={t('action_flatten_structure')} shortcut="F1" />
              <ContextMenuItem onClick={() => handleContextAction('send-renamer')} label={t('action_inner_ren')} shortcut="F2" />
              <ContextMenuItem onClick={() => handleContextAction('send-metadata')} label={t('action_meta_edit')} shortcut="F3" />
                <ContextMenuSubmenu label={t('tools.context_menu')} icon="fileLines">
                    <ContextMenuItem onClick={() => handleContextAction('edit-cover')} icon="image" label={t('cover_editor_open_tool')} />
                    <ContextMenuItem onClick={() => handleContextAction('send-filename-optimizer')} icon="fileSignature" label={t('tools.item.filename_optimizer')} />
                    <ContextMenuItem onClick={() => handleContextAction('send-comic-tag-cleanup')} icon="sliders" label={t('tools.item.comic_tag_cleanup')} />
                    <ContextMenuItem onClick={() => handleContextAction('send-comic-tag-add')} icon="plus" label={t('tools.item.comic_tag_add')} />
                </ContextMenuSubmenu>
              <div className="folder-context-menu-separator" />
              <ContextMenuItem onClick={() => handleContextAction('delete-folder')} danger label={t(contextMenu.source === 'list' && selectedEntryObjects.length > 1 ? 'action_del_entries' : isFavoritesView && contextMenu.source === 'list' ? 'dlg_del_folder_title' : 'action_del_folder')} shortcut={isFavoritesView && contextMenu.source === 'list' ? '' : 'Del'} />
                <div className="folder-context-menu-separator" role="separator" />
              <ContextMenuItem onClick={() => handleContextAction('refresh-folder')} label={t('action_refresh')} shortcut="F5" />
            </>
          ) : (
            <>
              <ContextMenuItem onClick={() => handleContextAction('send-readive')} label={t('readive.send')} />
              <ContextMenuItem onClick={() => handleContextAction('view-file')} label={t('action_view')} />
                <div className="folder-context-menu-separator" role="separator" />
                <ContextMenuItem onClick={() => handleContextAction('mark-read')} disabled={readingActionBusy} label={t('folder.reading.mark_read')} />
                <ContextMenuItem onClick={() => handleContextAction('reset-progress')} disabled={readingActionBusy} label={t('folder.reading.reset_progress')} />
                <div className="folder-context-menu-separator" role="separator" />
                {supportsRatingEditor(contextMenu.file) && <ContextMenuItem onClick={() => handleContextAction('edit-rating')} icon="star" label={t('rating_editor_title')} />}
                {supportsRatingEditor(contextMenu.file) && (
                    <div className="folder-context-menu-separator" role="separator" />
                )}
              {!isReadingList && (
                <>
                  <ContextMenuItem onClick={() => handleContextAction('send-file-organizer')} label={t('action_flatten_structure')} shortcut="F1" />
                  <ContextMenuItem onClick={() => handleContextAction('send-file-renamer')} label={t('action_inner_ren')} shortcut="F2" />
                  <ContextMenuItem onClick={() => handleContextAction('send-file-metadata')} label={t('action_meta_edit')} shortcut="F3" />
                </>
              )}
                <ContextMenuSubmenu label={t('tools.context_menu')} icon="fileLines">
                    {supportsCoverEditor(contextMenu.file) && <ContextMenuItem onClick={() => handleContextAction('edit-cover')} icon="image" label={t('cover_editor_open_tool')} />}
                    <ContextMenuItem onClick={() => handleContextAction('send-filename-optimizer')} icon="fileSignature" label={t('tools.item.filename_optimizer')} />
                    <ContextMenuItem
                        onClick={() => handleContextAction('send-comic-tag-cleanup')}
                        disabled={!isComicTagCleanupPath(contextMenu.file?.full_path || contextMenu.file?.path)}
                        icon="sliders"
                        label={t('tools.item.comic_tag_cleanup')}
                    />
                    <ContextMenuItem
                        onClick={() => handleContextAction('send-comic-tag-add')}
                        disabled={!isComicTagCleanupPath(contextMenu.file?.full_path || contextMenu.file?.path)}
                        icon="plus"
                        label={t('tools.item.comic_tag_add')}
                    />
                    <ContextMenuItem
                        onClick={() => handleContextAction('send-file-epub-optimizer')}
                        disabled={!isEpubOptimizerPath(contextMenu.file?.full_path || contextMenu.file?.path)}
                        icon="sliders"
                        label={t('tools.item.epub_optimizer')}
                    />
                    {!isReadingList && <ContextMenuItem
                        onClick={() => handleContextAction('send-file-text-cleaner')}
                        disabled={!isTextCleanerPath(contextMenu.file?.full_path || contextMenu.file?.path)}
                        icon="fileLines"
                        label={t('tools.item.text_cleaner')}
                    />}
                </ContextMenuSubmenu>
              {!isReadingList && (
                <>
                  {!hasSelectedDirectories && (
                      <>
                          <ContextMenuItem onClick={() => handleContextAction('update-files')} label={t('action_update_files')} />
                          <div className="folder-context-menu-separator" />
                          <ContextMenuItem onClick={() => handleContextAction('group-series')} label={t('action_group_by_series')} />
                          <ContextMenuItem onClick={() => handleContextAction('move-library')} label={t('action_move_file_to_library')} />
                      </>
                  )}
                  <div className="folder-context-menu-separator" />
                  <ContextMenuItem onClick={() => handleContextAction('delete-file')} danger label={t(hasSelectedDirectories ? 'action_del_entries' : 'action_del_files')} shortcut="Del" />
                  <ContextMenuItem onClick={() => handleContextAction('multi-rename')} label={t(hasSelectedDirectories ? 'msg_rename_title' : 'tf_menu_rename_multi')} shortcut="Shift+R" />
                  <ContextMenuItem onClick={() => handleContextAction('undo-rename')} label={t('tf_undo_rename')} shortcut={formatPrimaryShortcut('Z', runtimePlatform)} />
                </>
              )}
              <ContextMenuItem onClick={() => handleContextAction('show-file')} icon="folderOpen" label={t('action_open_exp')} />
              {isRecentReading && (
                <ContextMenuItem onClick={() => handleContextAction('remove-recent')} danger icon="trash" label={t('folder.recent.remove')} />
              )}
              <div className="folder-context-menu-separator" />
              <ContextMenuItem onClick={() => handleContextAction('select-all')} label={t('action_sel_all')} shortcut={formatPrimaryShortcut('A', runtimePlatform)} />
              <ContextMenuItem onClick={() => handleContextAction('invert-selection')} label={t('action_inv_sel')} />
              <ContextMenuItem
                onClick={() => handleContextAction(isRecentReading ? 'refresh-recent' : 'refresh-list')}
                label={t('action_refresh')}
                shortcut="F5"
              />
            </>
          )}
            </>}
            </>}
        </ContextMenu>
      
      {showMissingDialog && (
        <MissingVolumesDialog
          missingData={missingData}
          onClose={() => setShowMissingDialog(false)}
          onGoToFolder={(path) => {
            setShowMissingDialog(false);
            setGroupKey('folder');
            handleFolderChange(path);
          }}
          t={t}
        />
      )}
      {showLayoutDialog && (
        <LayoutEditDialog
          layout={{ columns: columnLayout, sortKey, sortOrder, groupKey }}
          savedLayouts={config?.folder_saved_layouts || {}}
          initialTarget={layoutEditorTarget}
          onApply={handleApplyColumnLayout}
            onAdd={handleAddLayout}
            onDelete={handleDeleteLayout}
            textInputDialogOpen={Boolean(textInputDialog)}
          onClose={() => setShowLayoutDialog(false)}
          t={t}
        />
      )}
      {showMultiRenameDialog && (
        <MultiRenameDialog
          files={selectedFileObjects}
            undoShortcut={formatPrimaryShortcut('Z', runtimePlatform)}
          onExecute={executeMultiRename}
          onClose={() => setShowMultiRenameDialog(false)}
          t={t}
        />
      )}
      {showContentIndexDialog && (
        <ContentIndexDialog
          status={contentIndexStatus}
          actionLoading={contentIndexActionLoading}
          libraryCount={libraries.length}
          onRefresh={refreshContentIndexStatus}
          onBuild={() => runContentIndexAction(false)}
          onRebuild={() => runContentIndexAction(true)}
          onStop={stopContentIndex}
          onClear={clearContentIndex}
          onClose={() => setShowContentIndexDialog(false)}
          t={t}
        />
      )}
      {showFolderTagSearchDialog && (
        <FolderTagSearchDialog
          categories={folderTagCategories}
          totalFileCount={folderTagDatabaseFileCount}
          loading={folderTagLoading}
          selections={folderTagSelections}
          matchMode={folderTagMatchMode}
          onApply={applyFolderTagSearch}
          onClose={() => setShowFolderTagSearchDialog(false)}
          t={t}
        />
      )}
      {textInputDialog && (
        <TextInputDialog
          {...textInputDialog}
          onConfirm={value => closeTextInputDialog(value)}
          onClose={() => closeTextInputDialog(null)}
          t={t}
        />
      )}
      {seriesMovePreview && (
        <MovePreviewDialog
          plans={seriesMovePreview}
          onConfirm={() => executeSeriesMove(seriesMovePreview)}
          onClose={() => setSeriesMovePreview(null)}
          t={t}
        />
      )}
      {libraryMoveRequest && (
        <LibraryMoveDialog
          sources={libraryMoveRequest.sources}
          folderMode={libraryMoveRequest.folderMode}
          libraries={libraryMoveRequest.libraries || libraries}
          initialValue={resolveLastSelectedLibrary(
            libraryMoveRequest.libraries || libraries,
            lastLibraryMoveTargetRef.current || config?.last_library_move_target || config?.last_selected_library,
          )}
          onSelectionChange={rememberLibraryMoveTarget}
          onConfirm={moveSelectedToLibrary}
          onClose={() => setLibraryMoveRequest(null)}
          t={t}
        />
      )}
      {moveConflict && (
        <MoveConflictDialog
          key={`${moveConflict.plan.src}:${moveConflict.plan.dest}`}
          conflict={moveConflict}
          onChoose={resolveConflictChoice}
          t={t}
        />
      )}
    </div>
    </FolderCoverPreviewContext.Provider>
  );
}

function ContextMenu({ open, x, y, libraryName, children }) {
  const menuRef = useRef(null);
  const [position, setPosition] = useState({ x, y });

  useLayoutEffect(() => {
    const menu = menuRef.current;
    if (!open || !menu) return;
    setPosition(clampContextMenuPosition(
      x,
      y,
      menu.offsetWidth,
      menu.offsetHeight,
      window.innerWidth,
      window.innerHeight,
    ));
  }, [open, x, y, libraryName]);

  return (
    <MenuSurface
        open={open}
      ref={menuRef}
      className={libraryName ? 'folder-context-menu folder-library-menu' : 'folder-context-menu'}
        role="menu"
        aria-label={libraryName || undefined}
      style={{ left: position.x, top: position.y }}
      onClick={event => event.stopPropagation()}
    >
      {libraryName && <>
          <strong className="folder-library-menu-title" title={libraryName}>{libraryName}</strong>
          <div className="folder-context-menu-separator" role="separator" />
      </>}
      {children}
    </MenuSurface>
  );
}

function ContextMenuSubmenu({ label, icon = '', children }) {
    const parentOpen = useMenuSurfaceOpen();
  const [open, setOpen] = useState(false);
  const [placement, setPlacement] = useState('right');
  const [position, setPosition] = useState({ left: -10000, top: -10000 });
  const triggerRef = useRef(null);
  const panelRef = useRef(null);
  const closeTimerRef = useRef(null);

  const cancelClose = () => {
    if (closeTimerRef.current) window.clearTimeout(closeTimerRef.current);
    closeTimerRef.current = null;
  };

  const showSubmenu = () => {
    cancelClose();
    setOpen(true);
  };

  const scheduleClose = () => {
    cancelClose();
    closeTimerRef.current = window.setTimeout(() => setOpen(false), 120);
  };

  useEffect(() => () => cancelClose(), []);

    useLayoutEffect(() => {
        if (parentOpen) return;
        cancelClose();
        setOpen(false);
    }, [parentOpen]);

  useLayoutEffect(() => {
    if (!open || !triggerRef.current || !panelRef.current) return;
    const gap = 2;
    const margin = 8;
    const triggerRect = triggerRef.current.getBoundingClientRect();
    const panelRect = panelRef.current.getBoundingClientRect();
    const fitsRight = triggerRect.right + gap + panelRect.width <= window.innerWidth - margin;
    const nextPlacement = fitsRight ? 'right' : 'left';
    const nextLeft = fitsRight
      ? triggerRect.right + gap
      : Math.max(margin, triggerRect.left - panelRect.width - gap);
    const nextTop = Math.min(
      Math.max(margin, triggerRect.top - 4),
      Math.max(margin, window.innerHeight - panelRect.height - margin),
    );
    setPlacement(nextPlacement);
    setPosition({ left: nextLeft, top: nextTop });
  }, [open]);

  return (
    <div
      className="folder-context-submenu"
      onMouseEnter={showSubmenu}
      onMouseLeave={scheduleClose}
    >
      <button
        ref={triggerRef}
        type="button"
        className="folder-context-submenu-trigger"
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen(current => !current)}
        onFocus={showSubmenu}
      >
        {icon && (
          <span className="folder-context-menu-icon">
            {React.isValidElement(icon) ? icon : <FaIcon name={icon} size={12} />}
          </span>
        )}
        <span className="folder-context-menu-label">{label}</span>
        <FaIcon name="chevronRight" size={10} />
      </button>
      {typeof document !== 'undefined' && createPortal(
        <MenuSurface
            open={open}
            origin={placement === 'left' ? 'top right' : 'top left'}
          ref={panelRef}
          className={`folder-context-menu folder-context-submenu-flyout is-${placement}`}
          style={{ left: position.left, top: position.top }}
          role="menu"
          onMouseEnter={cancelClose}
          onMouseLeave={scheduleClose}
        >
          {children}
        </MenuSurface>,
        document.body,
      )}
    </div>
  );
}

function ContextMenuItem({ label, shortcut = '', icon = '', onClick, disabled = false, danger = false }) {
    const resolvedIcon = icon || (danger ? 'trash' : '');
  return (
    <button type="button" className={`folder-context-menu-item${danger ? ' is-danger' : ''}`} onClick={onClick} disabled={disabled}>
      {resolvedIcon && (
        <span className="folder-context-menu-icon">
          {React.isValidElement(resolvedIcon) ? resolvedIcon : <FaIcon name={resolvedIcon} size={12} />}
        </span>
      )}
      <span className="folder-context-menu-label">{label}</span>
        {shortcut && <span className="folder-context-menu-shortcut">{shortcut}</span>}
    </button>
  );
}

function ContentIndexPath({ dbPath, t }) {
    const [copyStatus, setCopyStatus] = useState('');
    useEffect(() => {
        if (!copyStatus) return;
        const timer = window.setTimeout(() => setCopyStatus(''), 2200);
        return () => window.clearTimeout(timer);
    }, [copyStatus]);

    const copyPath = async () => {
        try {
            await navigator.clipboard.writeText(dbPath);
            setCopyStatus('copied');
        } catch {
            setCopyStatus('copyFailed');
        }
    };

    return (
        <div className="content-index-path-row">
            <span>{t('folder_content_index_path')}</span>
            <code title={dbPath}>{dbPath || '-'}</code>
            <div className="content-index-copy-actions" data-status={copyStatus}>
                <span role="status">{copyStatus && t('workspace.' + copyStatus)}</span>
                <button
                    type="button"
                    className="ui-icon-button content-index-copy"
                    aria-label={t('workspace.copyIndexPath')}
                    data-tooltip={t('workspace.copyIndexPath')}
                    disabled={!dbPath.trim()}
                    onClick={copyPath}
                >
                    <UiIcon name={copyStatus === 'copied' ? 'Check' : 'Copy'} />
                </button>
            </div>
        </div>
    );
}

function ContentIndexDialog({
  status,
  actionLoading,
  libraryCount,
  onRefresh,
  onBuild,
  onRebuild,
  onStop,
  onClear,
  onClose,
  t,
}) {
  const [clearConfirm, setClearConfirm] = useState(false);
  const progress = status?.progress || {};
  const running = Boolean(status?.running || progress.running);
  const total = Number(progress.total) || 0;
  const processed = Number(progress.processed) || 0;
  const progressPercent = total > 0 ? Math.min(100, Math.round((processed / total) * 100)) : 0;
  const statusCounts = status?.statusCounts || {};
  const skippedDocumentCount = Number(statusCounts.ocr_required || 0)
    + Number(statusCounts.encrypted || 0)
    + Number(statusCounts.unsupported || 0);
  const searchableDocumentCount = Math.max(
    0,
    (Number(status?.readyCount) || 0) - Number(statusCounts.empty || 0),
  );
  const failedDocumentCount = Math.max(
    Number(status?.failedCount) || 0,
    Number(progress.failed) || 0,
  );

  const confirmClear = async () => {
    if (!clearConfirm) {
      setClearConfirm(true);
      return;
    }
    await onClear();
    setClearConfirm(false);
  };

  return (
    <div className="folder-dialog-backdrop" onMouseDown={onClose}>
      <section
        className="content-index-dialog"
        data-folder-modal
        role="dialog"
        aria-modal="true"
        aria-labelledby="content-index-dialog-title"
        onMouseDown={event => event.stopPropagation()}
      >
        <div className="dialog-titlebar">
          <span id="content-index-dialog-title">{t('folder_content_index_title')}</span>
          <button type="button" onClick={onClose} aria-label={t('btn_close')}>×</button>
        </div>
        <div className="content-index-dialog-body">
          <p className="content-index-description">{t('folder_content_index_description')}</p>
          <ContentIndexPath key={status?.dbPath} dbPath={status?.dbPath || ''} t={t} />
          <div className="content-index-summary">
            <div><span>{t('folder_content_index_documents')}</span><strong>{Number(status?.totalCount) || 0}</strong></div>
            <div><span>{t('folder_content_index_searchable')}</span><strong>{searchableDocumentCount}</strong></div>
            <div><span>{t('folder_content_index_tokens')}</span><strong>{Number(status?.tokenCount || 0).toLocaleString()}</strong></div>
            <div><span>{t('folder_content_index_size')}</span><strong>{formatBytes(Number(status?.totalBytes) || 0)}</strong></div>
            <div><span>{t('folder_content_index_skipped')}</span><strong>{skippedDocumentCount}</strong></div>
            <div><span>{t('folder_content_index_failed')}</span><strong>{failedDocumentCount}</strong></div>
          </div>
          {Number(status?.offlineLibraryCount) > 0 && (
            <div className="content-index-warning">
              {t('folder_content_index_offline', [status.offlineLibraryCount])}
            </div>
          )}
          {Number(statusCounts.truncated) > 0 && (
            <div className="content-index-warning">
              {t('folder_content_index_truncated', [statusCounts.truncated])}
            </div>
          )}
          {running && (
            <div className="content-index-progress" aria-live="polite">
              <div className="content-index-progress-label">
                <span>{t('folder_content_index_running', [processed, total])}</span>
                <strong>{progressPercent}%</strong>
              </div>
              <progress max="100" value={progressPercent} />
              <div className="content-index-current" title={progress.currentPath || ''}>
                {progress.currentPath || t('folder_scan_prep')}
              </div>
            </div>
          )}
          {!running && Number(status?.totalCount || 0) === 0 && (
            <div className="content-index-hint">{t('folder_content_index_empty_hint')}</div>
          )}
          <div className="content-index-note">{t('folder_content_index_note')}</div>
        </div>
        <div className="layout-dialog-footer content-index-footer">
          <button type="button" onClick={onRefresh} disabled={actionLoading}>{t('folder_content_index_refresh')}</button>
          {!running ? (
            <>
              <button type="button" className="primary" onClick={onBuild} disabled={actionLoading || libraryCount === 0}>
                {t('folder_content_index_build')}
              </button>
              <button type="button" onClick={onRebuild} disabled={actionLoading || libraryCount === 0}>
                {t('folder_content_index_rebuild')}
              </button>
            </>
          ) : (
            <button type="button" className="danger" onClick={onStop}>{t('folder_content_index_stop')}</button>
          )}
          <button
            type="button"
            className="danger"
            onClick={confirmClear}
            disabled={actionLoading || running}
          >
            {clearConfirm ? t('folder_content_index_clear_confirm') : t('folder_content_index_clear')}
          </button>
          <button type="button" className="secondary" onClick={onClose}>{t('btn_close')}</button>
        </div>
      </section>
    </div>
  );
}

function createEditableLayout(layout) {
    const columns = normalizeColumnLayout(layout?.columns);
    return {
        columns,
        sortKey: columns.some(column => column.key === layout?.sortKey && column.sortable !== false)
            ? layout.sortKey : 'name',
        sortOrder: layout?.sortOrder === 'desc' ? 'desc' : 'asc',
        groupKey: FOLDER_GROUP_KEYS.includes(layout?.groupKey) ? layout.groupKey : 'none',
    };
}

function layoutEditSignature(layout) {
    return JSON.stringify({ ...layout, columns: serializeColumnLayout(layout.columns) });
}

function LayoutEditDialog({ layout, savedLayouts, initialTarget = '', onApply, onAdd, onDelete, textInputDialogOpen = false, onClose, t }) {
    const [entries, setEntries] = useState(() => [
        { name: '', layout },
        ...normalizeSavedLayouts(savedLayouts).map(name => ({ name, layout: savedLayouts[name] })),
    ].map(entry => {
        const normalized = createEditableLayout(entry.layout);
        return { name: entry.name, layout: normalized, applied: layoutEditSignature(normalized) };
    }));
    const [targetName, setTargetName] = useState(initialTarget);
    const [isApplying, setIsApplying] = useState(false);
    const [saveError, setSaveError] = useState('');
    const [dragKey, setDragKey] = useState('');
    const [dropTarget, setDropTarget] = useState(null);
    const applyingRef = useRef(false);
    const dragKeyRef = useRef('');
    const listRef = useRef(null);
    const addButtonRef = useRef(null);
    const activeEntry = entries.find(entry => entry.name === targetName) || entries[0];
    const draft = activeEntry.layout.columns;
    const changedEntries = entries.filter(entry => layoutEditSignature(entry.layout) !== entry.applied);
    const hasChanges = changedEntries.length > 0;
    const groupLabels = {
        none: t('menu_none'), folder_path: t('menu_folder'), ext: t('col_ext'),
        series: t('col_series'), author_series: `${t('col_writer')} + ${t('col_series')}`,
        title: t('col_title'), author: t('col_writer'), publisher: t('col_publisher'), genre: t('col_genre'),
    };
    const updateLayout = update => setEntries(current => current.map(entry => (
        entry.name === activeEntry.name ? { ...entry, layout: update(entry.layout) } : entry
    )));
    const setDraft = update => updateLayout(current => ({ ...current, columns: update(current.columns) }));

    useEffect(() => {
        const handleEscape = event => {
            if (event.key !== 'Escape' || textInputDialogOpen) return;
            event.preventDefault();
            event.stopImmediatePropagation();
            if (!applyingRef.current) onClose();
        };
        window.addEventListener('keydown', handleEscape, true);
        return () => window.removeEventListener('keydown', handleEscape, true);
    }, [onClose, textInputDialogOpen]);

    const endDrag = () => {
        dragKeyRef.current = '';
        setDragKey('');
        setDropTarget(null);
    };

    const targetForEvent = (event, key) => {
        const rect = event.currentTarget.getBoundingClientRect();
        return { key, position: event.clientY < rect.top + rect.height / 2 ? 'before' : 'after' };
    };

    const dropColumn = (event, key) => {
        const sourceKey = dragKeyRef.current;
        if (!sourceKey || applyingRef.current) return;
        event.preventDefault();
        event.stopPropagation();
        const target = targetForEvent(event, key);
        if (sourceKey !== key) {
            setDraft(current => {
                const source = current.find(column => column.key === sourceKey);
                if (!source) return current;
                const next = current.filter(column => column.key !== sourceKey);
                const index = next.findIndex(column => column.key === target.key);
                if (index < 0) return current;
                next.splice(index + (target.position === 'after' ? 1 : 0), 0, source);
                return next;
            });
        }
        endDrag();
    };

    const moveWithKeyboard = (event, key) => {
        if (!['ArrowUp', 'ArrowDown'].includes(event.key) || applyingRef.current) return;
        event.preventDefault();
        event.stopPropagation();
        const direction = event.key === 'ArrowUp' ? -1 : 1;
        setDraft(current => moveColumn(current, current.findIndex(column => column.key === key), direction));
        requestAnimationFrame(() => {
            const handle = listRef.current?.querySelector(`[data-column-key="${key}"] .layout-column-drag-handle`);
            handle?.focus({ preventScroll: true });
            handle?.scrollIntoView({ block: 'nearest' });
        });
    };

    const apply = async () => {
        if (!hasChanges || applyingRef.current) return;
        applyingRef.current = true;
        setIsApplying(true);
        setSaveError('');
        try {
            await onApply(changedEntries.map(entry => ({ name: entry.name, layout: entry.layout })));
            setEntries(current => current.map(entry => ({ ...entry, applied: layoutEditSignature(entry.layout) })));
        } catch (error) {
            setSaveError(t('config_save_failed').replace('{msg}', error?.message || String(error)));
        } finally {
            applyingRef.current = false;
            setIsApplying(false);
        }
    };

    const add = async () => {
        if (applyingRef.current) return;
        applyingRef.current = true;
        setIsApplying(true);
        setSaveError('');
        endDrag();
        const addedLayout = createEditableLayout(activeEntry.layout);
        try {
            const name = await onAdd(addedLayout);
            if (!name) return;
            setEntries(current => [...current, {
                name,
                layout: addedLayout,
                applied: layoutEditSignature(addedLayout),
            }]);
            setTargetName(name);
        } catch (error) {
            setSaveError(t('config_save_failed').replace('{msg}', error?.message || String(error)));
        } finally {
            applyingRef.current = false;
            setIsApplying(false);
            requestAnimationFrame(() => addButtonRef.current?.focus({ preventScroll: true }));
        }
    };

    const remove = async () => {
        if (!activeEntry.name || applyingRef.current) return;
        applyingRef.current = true;
        setIsApplying(true);
        setSaveError('');
        endDrag();
        const name = activeEntry.name;
        try {
            if (!await onDelete(name)) return;
            setEntries(current => current.filter(entry => entry.name !== name));
            setTargetName('');
            requestAnimationFrame(() => addButtonRef.current?.focus({ preventScroll: true }));
        } catch (error) {
            setSaveError(t('config_save_failed').replace('{msg}', error?.message || String(error)));
        } finally {
            applyingRef.current = false;
            setIsApplying(false);
        }
    };

    return (
        <div className="folder-dialog-backdrop" onMouseDown={() => { if (!applyingRef.current) onClose(); }}>
            <div
                className="layout-dialog layout-edit-dialog"
                data-folder-modal
                onMouseDown={event => event.stopPropagation()}
                onKeyDown={event => event.stopPropagation()}
            >
                <div className="dialog-titlebar">
                    <span>{t('dlg_edit_lay_title')}</span>
                    <button type="button" onClick={onClose} disabled={isApplying} aria-label={t('btn_close')}>×</button>
                </div>
                <div className="layout-dialog-body">
                    <label className="layout-editor-target" htmlFor="layout-edit-target">
                        <span>{t('layout_edit_target')}</span>
                        <select
                            id="layout-edit-target"
                            value={activeEntry.name}
                            disabled={isApplying}
                            onChange={event => {
                                endDrag();
                                setTargetName(event.target.value);
                                setSaveError('');
                            }}
                        >
                            {entries.map(entry => (
                                <option key={entry.name} value={entry.name}>
                                    {entry.name || t('layout_current')}{layoutEditSignature(entry.layout) !== entry.applied ? ' *' : ''}
                                </option>
                            ))}
                        </select>
                    </label>
                    <div className="layout-editor-options">
                        <label htmlFor="layout-edit-group">
                            <span>{t('layout_group')}</span>
                            <select id="layout-edit-group" value={activeEntry.layout.groupKey} disabled={isApplying}
                                onChange={event => updateLayout(current => ({ ...current, groupKey: event.target.value }))}>
                                {FOLDER_GROUP_KEYS.map(key => <option key={key} value={key}>{groupLabels[key]}</option>)}
                            </select>
                        </label>
                        <label htmlFor="layout-edit-sort">
                            <span>{t('layout_sort')}</span>
                            <select id="layout-edit-sort" value={activeEntry.layout.sortKey} disabled={isApplying}
                                onChange={event => updateLayout(current => ({ ...current, sortKey: event.target.value }))}>
                                {draft.filter(column => column.sortable !== false).map(column => (
                                    <option key={column.key} value={column.key}>{t(column.labelKey).replace(/[☐☑]\s*/, '')}</option>
                                ))}
                            </select>
                        </label>
                        <label htmlFor="layout-edit-order">
                            <span>{t('layout_sort_order')}</span>
                            <select id="layout-edit-order" value={activeEntry.layout.sortOrder} disabled={isApplying}
                                onChange={event => updateLayout(current => ({ ...current, sortOrder: event.target.value }))}>
                                <option value="asc">{t('layout_order_asc')}</option>
                                <option value="desc">{t('layout_order_desc')}</option>
                            </select>
                        </label>
                    </div>
                    <div className="layout-dialog-label">{t('dlg_edit_lay_msg')}</div>
                    <div
                        ref={listRef}
                        className="layout-column-list"
                        onDragEnd={endDrag}
                        onDragLeave={event => {
                            if (!event.currentTarget.contains(event.relatedTarget)) setDropTarget(null);
                        }}
                    >
                        {draft.map(column => {
                            const label = column.key === 'dup_count'
                                ? t(column.labelKey).replace(/[☐☑]\s*/, '') : t(column.labelKey);
                            return (
                                <div
                                    key={column.key}
                                    data-column-key={column.key}
                                    className={`layout-column-row${column.visible ? '' : ' is-hidden'}${dragKey === column.key ? ' is-dragging' : ''}${dropTarget?.key === column.key ? ` drop-${dropTarget.position}` : ''}`}
                                    onDragOver={event => {
                                        if (!dragKeyRef.current || applyingRef.current) return;
                                        event.preventDefault();
                                        event.stopPropagation();
                                        event.dataTransfer.dropEffect = 'move';
                                        setDropTarget(dragKeyRef.current === column.key ? null : targetForEvent(event, column.key));
                                    }}
                                    onDrop={event => dropColumn(event, column.key)}
                                >
                                    <button
                                        type="button"
                                        className="layout-column-drag-handle"
                                        draggable={!isApplying}
                                        disabled={isApplying}
                                        aria-label={`${t('column_reorder')}: ${label}`}
                                        aria-keyshortcuts="ArrowUp ArrowDown"
                                        title={t('layout_column_reorder_hint')}
                                        onDragStart={event => {
                                            event.stopPropagation();
                                            dragKeyRef.current = column.key;
                                            event.dataTransfer.effectAllowed = 'move';
                                            event.dataTransfer.setData('text/plain', column.key);
                                            const row = event.currentTarget.closest('.layout-column-row');
                                            event.dataTransfer.setDragImage(row, 12, row.offsetHeight / 2);
                                            setDragKey(column.key);
                                            setDropTarget(null);
                                        }}
                                        onKeyDown={event => moveWithKeyboard(event, column.key)}
                                    >
                                        <FaIcon name="grip-vertical" size={12} />
                                    </button>
                                    <span className="layout-column-name" id={`layout-column-${column.key}`} title={label}>{label}</span>
                                    <button
                                        type="button"
                                        role="switch"
                                        className="settings-provider-switch"
                                        aria-checked={column.visible}
                                        aria-labelledby={`layout-column-${column.key}`}
                                        disabled={isApplying}
                                        onClick={() => setDraft(current => current.map(item => (
                                            item.key === column.key ? { ...item, visible: !item.visible } : item
                                        )))}
                                    >
                                        <span aria-hidden="true" />
                                    </button>
                                </div>
                            );
                        })}
                    </div>
                    {saveError && <div className="layout-dialog-error" role="alert">{saveError}</div>}
                </div>
                <div className="layout-dialog-footer">
                    <button type="button" className="secondary" onClick={onClose} disabled={isApplying}>{t('btn_cancel')}</button>
                    <button type="button" ref={addButtonRef} className="secondary layout-add-button" onClick={add} disabled={isApplying}>{t('btn_add')}</button>
                    {activeEntry.name && <button type="button" className="secondary danger layout-delete-button" onClick={remove} disabled={isApplying}>{t('btn_remove')}</button>}
                    <button type="button" className="primary" onClick={apply} disabled={!hasChanges || isApplying} aria-busy={isApplying}>{t('settings.apply')}</button>
                </div>
            </div>
        </div>
    );
}

function TextInputDialog({ title, message, initialValue = '', inputId = 'folder-text-input', validate, onConfirm, onClose, t }) {
  const [draft, setDraft] = useState(initialValue);
    const [validationError, setValidationError] = useState('');
  const inputRef = useRef(null);

  useEffect(() => {
    window.requestAnimationFrame(() => {
      inputRef.current?.focus();
      inputRef.current?.select();
    });
  }, []);

  const submit = event => {
    event.preventDefault();
        const error = validate?.(draft) || '';
        setValidationError(error);
        if (error) {
            inputRef.current?.focus();
            return;
        }
    onConfirm(draft);
  };

  return (
    <div className="folder-dialog-backdrop" onMouseDown={onClose}>
      <form
        className="text-input-dialog"
        data-folder-modal
        onSubmit={submit}
        onMouseDown={event => event.stopPropagation()}
        onKeyDown={event => {
          if (event.key === 'Escape') onClose();
        }}
      >
        <div className="dialog-titlebar">
          <span>{title}</span>
          <button type="button" onClick={onClose}>×</button>
        </div>
        <div className="text-input-dialog-body">
          <label htmlFor={inputId}>{message}</label>
          <input
            id={inputId}
            ref={inputRef}
            className="text-input-dialog-input"
            type="text"
            value={draft}
            aria-invalid={Boolean(validationError)}
            aria-describedby={validationError ? `${inputId}-error` : undefined}
            onChange={event => {
                setDraft(event.target.value);
                setValidationError('');
            }}
          />
            {validationError && <div id={`${inputId}-error`} className="layout-dialog-error" role="alert">{validationError}</div>}
        </div>
        <div className="layout-dialog-footer">
          <button type="button" className="text-input-cancel" onClick={onClose}>{t('btn_cancel')}</button>
            <button type="submit" className="text-input-confirm">{t('btn_ok')}</button>
        </div>
      </form>
    </div>
  );
}

function MovePreviewDialog({ plans, onConfirm, onClose, t }) {
    const modal = useModalAccessibility(true, onClose);
    const range = usePreviewRows(plans.length, 58);
  return (
    <div className="folder-dialog-backdrop" onMouseDown={onClose}>
      <div ref={modal} role="dialog" aria-modal="true" aria-label={t('action_group_by_series')}
        className="file-action-dialog series-move-dialog" data-folder-modal onMouseDown={event => event.stopPropagation()}>
        <div className="dialog-titlebar">
          <span>{t('action_group_by_series')}</span>
          <button onClick={onClose}>×</button>
        </div>
        <div className="file-action-dialog-body">
          <div>{t('msg_group_proceed', [plans.length])}</div>
          <div className="file-action-list" role="list" aria-label={t('lbl_preview_move')} {...range.viewportProps}>
            {range.before > 0 && <i aria-hidden="true" style={{ display: 'block', height: range.before }} />}
            {plans.slice(range.start, range.end).map((plan, index) => (
                <div key={plan.src} data-preview-row role="listitem" aria-setsize={plans.length} aria-posinset={range.start + index + 1}>
                    <strong title={plan.src}>{plan.src}</strong>
                    <span title={plan.dest}>→ {plan.dest}</span>
                </div>
            ))}
            {range.after > 0 && <i aria-hidden="true" style={{ display: 'block', height: range.after }} />}
          </div>
        </div>
        <div className="layout-dialog-footer">
            <button className="series-move-cancel" onClick={onClose}>{t('btn_cancel')}</button>
            <button className="series-move-confirm" onClick={onConfirm}>{t('btn_ok')}</button>
        </div>
      </div>
    </div>
  );
}

function LibraryMoveDialog({ sources, folderMode, libraries, initialValue, onSelectionChange, onConfirm, onClose, t }) {
  const [selected, setSelected] = useState(initialValue || libraries[0] || '');
  const [createCurrentFolder, setCreateCurrentFolder] = useState(true);
  const plans = useMemo(
    () => createLibraryMovePlans(sources, selected, { createCurrentFolder, folderMode }),
    [createCurrentFolder, folderMode, selected, sources],
  );
    const modal = useModalAccessibility(true, onClose);
    const range = usePreviewRows(plans.length);
    const excluded = sources.length - plans.length;
  const modeLabel = folderMode ? t('library_move_mode_folder') : t('library_move_mode_file');

  return (
    <div className="folder-dialog-backdrop" onMouseDown={onClose}>
      <div ref={modal} role="dialog" aria-modal="true" aria-label={t('dlg_move_lib_title')}
        className="file-action-dialog library-move-dialog" data-folder-modal onMouseDown={event => event.stopPropagation()}>
        <div className="dialog-titlebar library-move-titlebar">
          <span className="library-move-title"><FaIcon name="folderOpen" size={13} />{t('dlg_move_lib_title')}</span>
          <button className="library-move-close" onClick={onClose} aria-label={t('btn_cancel')}><FaIcon name="xmark" size={13} /></button>
        </div>
        <div className="file-action-dialog-body library-move-body">
          <div className="library-move-summary">
            <div className="library-move-summary-item">
              <span>{t('library_move_count')}</span>
              <strong>{t('library_move_count_value', [sources.length])}</strong>
            </div>
            <div className="library-move-summary-item">
              <span>{t('library_move_mode')}</span>
              <strong>{modeLabel}</strong>
            </div>
            <div className="library-move-summary-item">
              <span>{t('library_move_destination')}</span>
              <strong title={selected}>{selected || '-'}</strong>
            </div>
          </div>
          <section className="library-move-section library-move-target-section">
            <div className="library-move-section-title">
              <label className="library-move-section-label" htmlFor="library-move-select">
                <FaIcon name="folder" size={12} />
                <span>{t('lbl_select_lib')}</span>
              </label>
            </div>
            <select
              id="library-move-select" data-initial-focus
              value={selected}
                onChange={event => {
                    const targetLibrary = event.target.value;
                    setSelected(targetLibrary);
                    onSelectionChange?.(targetLibrary);
                }}
            >
              {libraries.map(library => <option key={library} value={library}>{library}</option>)}
            </select>
          </section>
          {!folderMode && (
            <label className="library-move-folder-option library-move-option-card">
              <input
                type="checkbox"
                checked={createCurrentFolder}
                onChange={event => setCreateCurrentFolder(event.target.checked)}
              />
              <span className="library-move-option-text">
                <strong>{t('library_move_option')}</strong>
                <span>{t('chk_create_folder')}</span>
              </span>
            </label>
          )}
          <section className="library-move-section library-move-preview-section">
            <div className="library-move-section-title">
              <strong className="library-move-section-label">
                <FaIcon name="list" size={12} />
                <span>{t('lbl_preview_move')}</span>
              </strong>
              <span className="library-move-preview-count" role="status">
                  {excluded > 0 && <span className="move-excluded">{t('workspace.samePaths', [excluded])}</span>}
                  {t('library_move_preview_count', [plans.length])}
              </span>
            </div>
            <div className="library-move-preview" role="list" aria-label={t('lbl_preview_move')} {...range.viewportProps}>
              <div className="library-move-preview-head">
                <span>{t('col_source_path')}</span>
                <span>{t('col_dest_path')}</span>
              </div>
              {plans.length === 0 && <p className="move-empty">{t('workspace.checkMoveTarget')}</p>}
              {range.before > 0 && <div aria-hidden="true" style={{ height: range.before }} />}
              {plans.slice(range.start, range.end).map((plan, index) => (
                <div className="library-move-preview-row" key={plan.src} data-preview-row
                    role="listitem" aria-setsize={plans.length} aria-posinset={range.start + index + 1}>
                  <span className="library-move-path-text" title={plan.src}>{plan.src}</span>
                  <span className="library-move-path-text" title={plan.dest}>{plan.dest}</span>
                </div>
              ))}
              {range.after > 0 && <div aria-hidden="true" style={{ height: range.after }} />}
            </div>
          </section>
        </div>
        <div className="layout-dialog-footer library-move-footer">
          <button className="library-move-cancel" onClick={onClose}>{t('btn_cancel')}</button>
            <button className="library-move-confirm" disabled={!selected || plans.length === 0} onClick={() => onConfirm(plans)}>{t('btn_ok')}</button>
        </div>
      </div>
    </div>
  );
}

function MoveConflictDialog({ conflict, onChoose, t }) {
    const { plan, source, destination } = conflict;
    const [applyToAll, setApplyToAll] = useState(false);
    const dialogRef = useRef(null);
    const skipRef = useRef(null);
    const choose = action => onChoose({ action, applyToAll });
    useEffect(() => {
        const previousFocus = document.activeElement;
        skipRef.current?.focus();
        return () => previousFocus?.focus?.();
    }, []);
    return (
        <div className="folder-dialog-backdrop">
            <div ref={dialogRef} className="file-action-dialog move-conflict-dialog" data-folder-modal role="dialog" aria-modal="true"
                aria-labelledby="move-conflict-title" aria-describedby="move-conflict-description"
                onKeyDown={event => {
                    event.stopPropagation();
                    if (event.key === 'Escape') {
                        event.preventDefault();
                        onChoose({ action: 'skip', applyToAll: false });
                    }
                    if (event.key === 'Tab') {
                        const controls = [...dialogRef.current.querySelectorAll('button, input')];
                        const first = controls[0];
                        const last = controls[controls.length - 1];
                        if (event.shiftKey && document.activeElement === first) {
                            event.preventDefault();
                            last?.focus();
                        } else if (!event.shiftKey && document.activeElement === last) {
                            event.preventDefault();
                            first?.focus();
                        }
                    }
                }}>
                <div className="dialog-titlebar">
                    <span id="move-conflict-title">{t('dlg_conflict_title')}</span>
                </div>
                <div className="move-conflict-body">
                    <div className="move-conflict-heading">
                        <strong>{basename(plan.dest)}</strong>
                        <p id="move-conflict-description">{t('lbl_conflict_desc')}</p>
                    </div>
                    <div className="move-conflict-compare">
                        <ConflictFileCard title={t('move_conflict_source')} file={source} filePath={plan.src} t={t} />
                        <ConflictFileCard title={t(conflict.plannedDestination ? 'move_conflict_pending' : 'move_conflict_destination')}
                            file={destination} filePath={plan.dest} t={t} />
                    </div>
                </div>
                <div className="move-conflict-footer">
                    <label className="move-conflict-apply-all">
                        <input type="checkbox" checked={applyToAll} onChange={event => setApplyToAll(event.target.checked)} />
                        <span>{t('move_conflict_apply_all')}</span>
                    </label>
                    <div className="move-conflict-actions">
                        <button type="button" className="move-conflict-overwrite" onClick={() => choose('overwrite')}>
                            <strong>{t('btn_overwrite')}</strong><span>{t('move_conflict_overwrite_hint')}</span>
                        </button>
                        <button type="button" className="move-conflict-rename" onClick={() => choose('rename')}>
                            <strong>{t('btn_rename_new')}</strong><span>{t('move_conflict_rename_hint')}</span>
                        </button>
                        <button ref={skipRef} type="button" onClick={() => choose('skip')}>
                            <strong>{t('btn_skip')}</strong><span>{t('move_conflict_skip_hint')}</span>
                        </button>
                    </div>
                </div>
            </div>
        </div>
    );
}

function ConflictFileCard({ title, file, filePath, t }) {
    return (
        <section className="move-conflict-card">
            <strong>{title}</strong>
            <div className="move-conflict-cover">
                <CoverArtwork src={file?.cover} isDirectory={file?.isDirectory} alt={file?.name || ''} fallbackAlt={t('folder_no_cover')} smooth />
            </div>
            <dl className="move-conflict-facts">
                <div><dt>{t('move_conflict_size')}</dt><dd>{file?.size == null ? '-' : formatBytes(file.size)}</dd></div>
                <div><dt>{t('move_conflict_resolution')}</dt><dd>{file?.resolution || '-'}</dd></div>
            </dl>
            <span className="move-conflict-path" title={filePath}>{filePath}</span>
        </section>
    );
}

function formatBytes(bytes) {
  if (!bytes) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let size = bytes;
  let index = 0;
  while (size >= 1024 && index < units.length - 1) {
    size /= 1024;
    index += 1;
  }
  return `${size.toFixed(index === 0 ? 0 : 1)} ${units[index]}`;
}

function formatStatusParts(t, language, { folderCount, fileCount, totalBytes, pending }, selectedCount, selectedBytes) {
    const parts = [];
    if (folderCount > 0) parts.push(t('workspace.directoryTotals', [folderCount.toLocaleString(language)]));
    if (fileCount == null || totalBytes == null) {
        parts.push(t(pending ? 'workspace.countingFiles' : 'workspace.unknownFileTotals'));
    } else {
        parts.push(t('workspace.fileTotals', [fileCount.toLocaleString(language), formatBytes(totalBytes)]));
    }
    const totals = parts.join(' · ');
    if (!selectedCount) return [totals];
    return [totals, t('workspace.selectedSize', [selectedBytes == null ? '—' : formatBytes(selectedBytes)])];
}

export { FolderTab };
