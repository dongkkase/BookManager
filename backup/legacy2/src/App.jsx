import React, { useState, useEffect, useCallback, useMemo, useRef } from 'react';
import { UiIcon } from './components/UiIcon';
import { ToolHeadingHost } from './components/ToolHeading';
import { WorkspaceMenu } from './components/WorkspaceMenu';
import { TaskDropFan } from './components/TaskDropFan';
import { formatQueueCount, formatQueueSize } from './archiveWorkspace';
import { checkAllButtonState } from './toolbarState';
import { JOB_TABS, TAB_ICONS, isMenuShortcut, taskDropSnapshot } from './workspaceCommands';
import { formatPrimaryShortcut } from './interactionPolicy';
import { TabBar } from './components/TabBar';
import { UpdateDialog } from './components/UpdateDialog';
import { SettingsModal } from './components/SettingsModal';
import { currentLibraryWork, stopLibraryWork, updateFolderIndex } from './libraryIndexWork';
import { WorkspaceLock } from './components/WorkspaceLock';
import { AppLockOverlay } from './components/AppLockOverlay';
import { AppSupportActions } from './components/AppSupportActions';
import { AudiobookMiniPlayer } from './components/AudiobookMiniPlayer';
import { FaIcon } from './components/FaIcon';
import { FileDropHoverOverlay } from './components/FileDropHoverOverlay';
import { Toast } from './components/Toast';
import { TooltipLayer } from './components/TooltipLayer';
import { useConfig } from './hooks/useConfig';
import { useI18n } from './hooks/useI18n';
import { canLeaveForGuide } from './hooks/useGuideGuard';
import { useReleaseUpdates } from './hooks/useReleaseUpdates';
import { useLockScanQueue } from './hooks/useLockScanQueue';
import { translateKnownText } from './utils/i18n';
import {
  DISCORD_URL,
  MANUAL_URL,
  RELEASES_URL,
  TABS,
  canAcceptGlobalDrop,
  canAcceptTabDrop,
  droppedPathsFromDataTransfer,
  formatAppTitle,
  isExternalFileDrag,
  isFileToolbarEnabled,
  normalizeDroppedPaths,
  preserveFilenamePaths,
  resolveTabId,
} from './appShell';
import {
  createToastDescriptor,
  shouldShowToast,
  toastIdentity,
} from './toastPolicy';
import {
  acceptsWorkUpdate,
  isLibraryIndexingPhase,
  resolveEffectiveWorkingTab,
  shouldCollectLibraryScanSlideItem,
  shouldUseLibraryScanSlide,
} from './appLockState';
import { resolveUpdateInfo, shouldOpenUpdatePage } from './updatePolicy';
import { classifyDroppedEntries, resolveMetadataDropPaths, resolveTaskDropMode } from './dropPolicy';
import { settingsEffects } from './settingsPolicy';
import { libraryReadingStorageScopeKey, pruneLibraryReadingStorage } from './libraryReadingStorage';
import { useAppAppearance } from './hooks/useAppAppearance';
import { AppearanceControls } from './components/AppearanceControls';
import { ToolbarDropdown } from './components/folder/ToolbarDropdown';
import { applyMotionPreference } from './motionPolicy.js';
import { installBundledFontFaces } from './bundledFonts';
import { trackTelemetry } from './telemetry.js';
import {
  initialAudioMiniPlayerState,
  reduceAudioMiniPlayerState,
} from './audioMiniPlayerState';
import './styles/App.css';
import './styles/AppAppearance.css';
import './styles/Workspace.css';
import './styles/WorkspaceSurfaces.css';
import './styles/SettingsWorkspace.css';

function lazyTab(loader, exportName) {
  return React.memo(React.lazy(() => loader().then(module => ({
    default: exportName ? module[exportName] : module.default,
  }))));
}

const MemoFolderTab = lazyTab(() => import('./tabs/FolderTab'), 'FolderTab');
const MemoOrganizerTab = lazyTab(() => import('./tabs/OrganizerTab'));
const MemoRenamerTab = lazyTab(() => import('./tabs/RenamerTab'));
const MemoMetadataTab = lazyTab(() => import('./tabs/MetadataTab'));
const MemoToolsTab = lazyTab(() => import('./tabs/ToolsTab'));
const MemoSharingTab = lazyTab(() => import('./tabs/SharingTab'));
const MemoReleaseTab = lazyTab(() => import('./tabs/ReleaseTab'));

const LANGUAGE_NAMES = { ko: '한국어', en: 'English', ja: '日本語' };

function TabLoading({ t }) {
  return <div className="app-tab-loading">{t('msg_loading_list')}</div>;
}

function isSameStatusState(left = {}, right = {}) {
  const keys = new Set([...Object.keys(left || {}), ...Object.keys(right || {})]);
  for (const key of keys) {
    if (left?.[key] !== right?.[key]) return false;
  }
  return true;
}

function App() {
  const [activeTab, setActiveTab] = useState('folder');
    const [activeTool, setActiveTool] = useState(null);
    const [toolHeading, setToolHeading] = useState(null);
    const [dragSnapshot, setDragSnapshot] = useState(null);
    const beginFileDrag = useCallback(entries => setDragSnapshot(taskDropSnapshot(entries)), []);
    const endFileDrag = useCallback(() => setDragSnapshot(null), []);
    const [panel, setPanel] = useState({ visible: true, width: 240 });
    const [menu, setMenu] = useState(null);
    const menuTrigger = useRef(null);
    const openHelp = useCallback(() => setMenu('help'), []);
    const navigationBlocked = useRef(false);
    const pendingWorkingTab = useRef(null);
    const lastControl = useRef(null);
  const [loadedTabs, setLoadedTabs] = useState(() => new Set(['folder']));
    const [readiveConnectionAttention, setReadiveConnectionAttention] = useState(null);
  const [showSettings, setShowSettings] = useState(false);
    const languageSaving = useRef(false);
    const [isLanguageSaving, setIsLanguageSaving] = useState(false);
    const [languageMenuOpen, setLanguageMenuOpen] = useState(false);
  const [settingsInitialTab, setSettingsInitialTab] = useState('basic');
    const [settingsInitialFocus, setSettingsInitialFocus] = useState(null);
  const [settingsNavigationRequest, setSettingsNavigationRequest] = useState(0);
  const [toast, setToast] = useState(null);
  const [appVersion, setAppVersion] = useState('');
    const [updateRequest, setUpdateRequest] = useState(null);
    const updatePending = useRef(false);
    const preparedUpdate = useRef(null);
    const updateTrigger = useRef(null);
    const isUpdating = updateRequest?.phase === 'preparing';
    const modalBlocked = useRef(false);
  const [workingTab, setWorkingTab] = useState(null);
  const [toolbarStates, setToolbarStates] = useState({});
  const [statusStates, setStatusStates] = useState({});
    const lastStatusEvents = useRef({});
    const dropRequest = useRef(0);
  const [serverStatus, setServerStatus] = useState(null);
  const [audioMiniPlayerState, setAudioMiniPlayerState] = useState(null);
  const [fileDropHoverTab, setFileDropHoverTab] = useState(null);
    const [fileDropMode, setFileDropMode] = useState('append');
    const releaseUpdates = useReleaseUpdates();
    const updateInfo = useMemo(() => resolveUpdateInfo(appVersion, releaseUpdates.result), [appVersion, releaseUpdates.result]);
  const { config, saveConfig: setConfig, reloadConfig } = useConfig();
    const { t, language, changeLanguage, supportedLanguages } = useI18n(config);

    React.useLayoutEffect(() => {
        applyMotionPreference(config?.motion_preference);
    }, [config?.motion_preference]);

    const readingStorageScopeKey = config?.library_data_prune_pending ? null : libraryReadingStorageScopeKey(config?.libraries);
    useEffect(() => {
        if (readingStorageScopeKey === null) return;
        pruneLibraryReadingStorage(window.localStorage, JSON.parse(readingStorageScopeKey));
    }, [readingStorageScopeKey]);

  useEffect(() => {
    const listBundledFonts = window.electronAPI?.listBundledFonts;
    if (!listBundledFonts) return undefined;
    let cancelled = false;
    listBundledFonts()
      .then(fonts => {
        if (!cancelled && Array.isArray(fonts)) installBundledFontFaces(fonts);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, []);
  const didRestoreTab = useRef(false);
  const lastToast = useRef(null);
  const lastTabSaveTimer = useRef(null);
  const readyTabsRef = useRef(new Set());
  const pendingTabActionsRef = useRef(new Map());
  const fileDragDepthRef = useRef(0);
    const fileDropAreaRef = useRef(null);
  const effectiveWorkingTab = useMemo(
    () => resolveEffectiveWorkingTab(workingTab, statusStates, activeTab),
    [activeTab, statusStates, workingTab],
  );
  const isAppLocked = Boolean(effectiveWorkingTab);
  const isWorking = effectiveWorkingTab === activeTab;
    const dropInteractionBlocked = isAppLocked || showSettings || Boolean(updateRequest || menu);
    const backgroundInert = dropInteractionBlocked ? '' : undefined;

    React.useLayoutEffect(() => {
        modalBlocked.current = showSettings || Boolean(updateRequest);
        navigationBlocked.current = isAppLocked || modalBlocked.current;
        if (navigationBlocked.current) {
            setMenu(null);
            setDragSnapshot(null);
        }
        if (isAppLocked && updateRequest && !updatePending.current) setUpdateRequest(null);
    }, [isAppLocked, showSettings, updateRequest]);

    useEffect(() => {
        const toggleMenu = event => {
            if (!isMenuShortcut(event, navigator.platform, dropInteractionBlocked)) return;
            if (document.querySelector('dialog[open], [aria-modal="true"]:not([aria-hidden="true"] [aria-modal], [hidden] [aria-modal]), .menu-surface, .ui-palette-menu')) return;
            event.preventDefault();
            menuTrigger.current?.focus();
            setMenu('commands');
        };
        window.addEventListener('keydown', toggleMenu);
        return () => window.removeEventListener('keydown', toggleMenu);
    }, [dropInteractionBlocked]);
  const fileDropHoverEnabled = canAcceptGlobalDrop(activeTab, dropInteractionBlocked);
  const showFileDropHover = fileDropHoverTab === activeTab && fileDropHoverEnabled;
  const effectiveWorkingStatus = effectiveWorkingTab ? statusStates[effectiveWorkingTab] : null;
  const isLibraryScanSlideActive = shouldUseLibraryScanSlide(effectiveWorkingTab, effectiveWorkingStatus || {});
  const {
    activateLockScanQueue,
    lockThumbnailIndex,
    lockThumbnails,
    pushLockScanItem,
  } = useLockScanQueue({
    isAppLocked,
    isLibraryScanSlideActive,
  });

  useEffect(() => {
    window.electronAPI?.setRuntimeState?.({
      isWorking: isAppLocked,
      language,
      activeTab,
    });
  }, [activeTab, isAppLocked, language]);

  useEffect(() => {
    const api = window.electronAPI;
    if (!api?.getAudioMiniPlayerState && !api?.onAudioMiniPlayerState) return undefined;

    let active = true;
    let initialStateResolved = !api?.getAudioMiniPlayerState;
    let queuedEvents = [];
    const handleMiniPlayerState = event => {
      if (!active) return;
      if (!initialStateResolved) queuedEvents.push(event);
      setAudioMiniPlayerState(current => reduceAudioMiniPlayerState(current, event));
    };
    const removeMiniPlayerListener = api.onAudioMiniPlayerState?.(handleMiniPlayerState);

    if (api.getAudioMiniPlayerState) {
      Promise.resolve()
        .then(() => api.getAudioMiniPlayerState())
        .then(snapshot => {
          if (!active) return;
          const initialState = initialAudioMiniPlayerState(snapshot);
          const pendingEvents = queuedEvents;
          queuedEvents = [];
          initialStateResolved = true;
          setAudioMiniPlayerState(
            pendingEvents.reduce(reduceAudioMiniPlayerState, initialState),
          );
        })
        .catch(() => {
          initialStateResolved = true;
          queuedEvents = [];
        });
    }

    return () => {
      active = false;
      queuedEvents = [];
      if (typeof removeMiniPlayerListener === 'function') removeMiniPlayerListener();
    };
  }, []);

  const handleAudioMiniPlayerControl = useCallback(command => (
    window.electronAPI?.controlAudioMiniPlayer?.(command)
  ), []);

  useEffect(() => {
    if (!config || didRestoreTab.current) return;
    setActiveTab(resolveTabId(config.last_tab_id, config.last_tab_index));
    didRestoreTab.current = true;
  }, [config]);

  useEffect(() => {
    setLoadedTabs(current => {
      if (current.has(activeTab)) return current;
      const next = new Set(current);
      next.add(activeTab);
      return next;
    });
  }, [activeTab]);

  const dispatchTabAction = useCallback((tabId, detail) => {
    if (!tabId || !detail) return;
    if (readyTabsRef.current.has(tabId)) {
      window.dispatchEvent(new CustomEvent('bookmanager:action', { detail }));
      return;
    }

    const pending = pendingTabActionsRef.current.get(tabId) || [];
    pending.push(detail);
    pendingTabActionsRef.current.set(tabId, pending);
    setLoadedTabs(current => {
      if (current.has(tabId)) return current;
      const next = new Set(current);
      next.add(tabId);
      return next;
    });
  }, []);

  useEffect(() => {
    const handleTabReady = event => {
      const tabId = event.detail?.tabId;
      if (!tabId) return;
      readyTabsRef.current.add(tabId);
      const pending = pendingTabActionsRef.current.get(tabId) || [];
      pendingTabActionsRef.current.delete(tabId);
      for (const detail of pending) {
        window.dispatchEvent(new CustomEvent('bookmanager:action', { detail }));
      }
    };
    window.addEventListener('bookmanager:tab-ready', handleTabReady);
    return () => window.removeEventListener('bookmanager:tab-ready', handleTabReady);
  }, []);

  useEffect(() => () => {
    if (lastTabSaveTimer.current) window.clearTimeout(lastTabSaveTimer.current);
  }, []);

  useEffect(() => {
    let isMounted = true;
    window.electronAPI?.getAppVersion?.()
      .then(version => {
        if (isMounted) setAppVersion(String(version || ''));
      })
      .catch(error => {
        console.error('앱 버전 로드 실패:', error);
      });
    return () => {
      isMounted = false;
    };
  }, []);

  useEffect(() => {
    const handleStatusState = (event) => {
      const { tabId, sequence, ...state } = event.detail || {};
      if (!TABS.some(tab => tab.id === tabId) || !acceptsWorkUpdate(lastStatusEvents.current[tabId], event.detail)) return;
      lastStatusEvents.current[tabId] = event.detail;
      navigationBlocked.current = modalBlocked.current || Boolean(resolveEffectiveWorkingTab(pendingWorkingTab.current, lastStatusEvents.current));
      setStatusStates(current => (
        isSameStatusState(current[tabId], state)
          ? current
          : { ...current, [tabId]: state }
      ));
      if (shouldUseLibraryScanSlide(tabId, state)) {
        activateLockScanQueue();
      }
      if (shouldCollectLibraryScanSlideItem(tabId, state)) {
        pushLockScanItem({
            src: state.currentItemCover || '',
          path: state.currentItem || '',
          name: state.currentItemName || state.currentItem || '',
        });
      }
    };
    window.addEventListener('bookmanager:status-state', handleStatusState);
    return () => window.removeEventListener('bookmanager:status-state', handleStatusState);
  }, [activateLockScanQueue, pushLockScanItem]);

  useEffect(() => {
    const handleThumbnailReady = (event) => {
      if (currentLibraryWork()) return;
      const thumbnail = event.detail || {};
      pushLockScanItem({
        src: thumbnail.src || '',
        name: thumbnail.name || thumbnail.path || '',
        path: thumbnail.path || '',
      });
    };
    window.addEventListener('bookmanager:folder-thumbnail-ready', handleThumbnailReady);
    const removeFolderFileReady = window.electronAPI?.onFolderFileReady?.(data => {
      const owner = lastStatusEvents.current.folder;
      if (!shouldUseLibraryScanSlide('folder', owner) || isLibraryIndexingPhase(owner)) return;
      if (data?.requestId !== owner.requestId || (owner.requestId != null && data?.libraryPhase !== 'metadata')) return;
      const file = data?.file || {};
      pushLockScanItem({
        src: file.cover || '',
        name: file.name || file.filename || file.path || '',
        path: file.path || '',
      });
    });
    return () => {
      window.removeEventListener('bookmanager:folder-thumbnail-ready', handleThumbnailReady);
      if (typeof removeFolderFileReady === 'function') removeFolderFileReady();
    };
  }, [pushLockScanItem]);

  useEffect(() => {
    let isMounted = true;
    let receivedServerEvent = false;
    window.electronAPI?.getServerStatus?.().then(status => {
        if (isMounted && !receivedServerEvent && status) setServerStatus(status);
    }).catch(() => {});
    const cleanup = window.electronAPI?.onServerLog?.(data => {
        if (!isMounted || !data?.status) return;
        receivedServerEvent = true;
        setServerStatus(data.status);
    });
    return () => {
      isMounted = false;
      if (typeof cleanup === 'function') cleanup();
    };
  }, []);

  useEffect(() => {
    const handleToolbarState = (event) => {
      const { tabId, ...state } = event.detail || {};
      if (!tabId) return;
      setToolbarStates(current => ({ ...current, [tabId]: state }));
    };
    window.addEventListener('bookmanager:toolbar-state', handleToolbarState);
    return () => window.removeEventListener('bookmanager:toolbar-state', handleToolbarState);
  }, []);

  const appTitle = formatAppTitle(appVersion);
  useEffect(() => {
    document.title = appTitle;
  }, [appTitle]);

  const scheduleLastTabSave = useCallback((tabId, tabIndex, errorLabel) => {
    if (lastTabSaveTimer.current) window.clearTimeout(lastTabSaveTimer.current);
    lastTabSaveTimer.current = window.setTimeout(() => {
      lastTabSaveTimer.current = null;
      setConfig({ last_tab_id: tabId, last_tab_index: tabIndex }).catch(error => {
        console.error(`${errorLabel} 실패:`, error);
      });
    }, 250);
  }, [setConfig]);

  const handleTabChange = useCallback((tabId, source = 'menu') => {
    if (navigationBlocked.current) return;
    const tabIndex = TABS.findIndex(tab => tab.id === tabId);
    if (tabIndex < 0) return;
        setReadiveConnectionAttention(null);
    setActiveTab(tabId);
        if (tabId !== activeTab) trackTelemetry('menu_opened', { menu: tabId, source });
    scheduleLastTabSave(tabId, tabIndex, '마지막 탭 저장');
  }, [activeTab, scheduleLastTabSave]);

  const handleTabDrop = useCallback((tabId, dataTransfer, snapshot) => {
    setDragSnapshot(null);
    if (navigationBlocked.current || !canAcceptTabDrop(tabId, dropInteractionBlocked, dataTransfer)) return;
    const paths = snapshot || droppedPathsFromDataTransfer(dataTransfer, tabId === 'tools' ? preserveFilenamePaths : normalizeDroppedPaths);
    if (paths.length === 0) return;
    handleTabChange(tabId, 'drop');
    dispatchTabAction(tabId, {
      action: tabId === 'folder' ? 'drop-paths' : 'load-paths',
      activeTab: tabId,
      paths,
    });
  }, [dispatchTabAction, dropInteractionBlocked, handleTabChange]);

  useEffect(() => {
    window.dispatchEvent(new CustomEvent('bookmanager:active-tab-changed', {
      detail: { activeTab },
    }));
  }, [activeTab]);

  useEffect(() => {
    const handleNavigate = (event) => {
      const tabId = event.detail?.tabId;
      const paths = tabId === 'tools' ? preserveFilenamePaths(event.detail?.paths) : normalizeDroppedPaths(event.detail?.paths);
      const tabIndex = TABS.findIndex(tab => tab.id === tabId);
      if (tabIndex < 0 || navigationBlocked.current || dropInteractionBlocked) return;
            setReadiveConnectionAttention(tabId === 'sharing' && event.detail?.focus === 'readive-connection' ? {} : null);
      setActiveTab(tabId);
            if (tabId !== activeTab) trackTelemetry('menu_opened', { menu: tabId, source: 'navigation' });
      scheduleLastTabSave(tabId, tabIndex, '자동 전달 탭 저장');
      if (paths.length > 0) {
        dispatchTabAction(tabId, {
            action: 'load-paths',
            activeTab: tabId,
            paths,
            toolId: event.detail?.toolId,
            mode: event.detail?.mode,
            source: event.detail?.source,
        });
      } else if (tabId === 'tools' && event.detail?.toolId) {
        dispatchTabAction(tabId, { action: 'open-tool', activeTab: tabId, toolId: event.detail.toolId });
      }
    };
    window.addEventListener('bookmanager:navigate', handleNavigate);
    return () => window.removeEventListener('bookmanager:navigate', handleNavigate);
  }, [activeTab, dispatchTabAction, dropInteractionBlocked, scheduleLastTabSave]);

  const openSettings = useCallback((tab = 'basic', source = 'menu', focus = null) => {
    if (isAppLocked || updatePending.current || updateRequest || languageSaving.current) return;
    setSettingsInitialTab(tab);
        setSettingsInitialFocus(tab === 'folder' && focus === 'library-setup' ? focus : null);
    setSettingsNavigationRequest(current => current + 1);
    setShowSettings(true);
        if (!showSettings) trackTelemetry('menu_opened', { menu: 'settings', source });
  }, [isAppLocked, showSettings, updateRequest]);

  const handleSettings = useCallback(() => {
    openSettings('basic');
  }, [openSettings]);

  useEffect(() => {
    const handleOpenSettings = event => {
      openSettings(event.detail?.tab || 'basic', 'navigation', event.detail?.focus);
    };
    window.addEventListener('bookmanager:open-settings', handleOpenSettings);
    return () => window.removeEventListener('bookmanager:open-settings', handleOpenSettings);
  }, [openSettings]);

  useEffect(() => window.electronAPI?.onOpenSettings?.(request => {
    openSettings(request?.tab || 'basic', 'navigation');
  }), [openSettings]);

  const showToast = useCallback((input, duration = 2500) => {
    if (!input) return;
    const descriptor = createToastDescriptor(input, duration);
    const identity = toastIdentity(descriptor);
    const shownAt = Date.now();
    if (!shouldShowToast(lastToast.current, identity, shownAt)) return;
    lastToast.current = { identity, shownAt };
    setToast({
      ...descriptor,
      id: `${Date.now()}-${Math.random()}`,
    });
  }, []);

  const dispatchAppAction = useCallback((action) => {
    dispatchTabAction(activeTab, { action, activeTab });
  }, [activeTab, dispatchTabAction]);

  useEffect(() => {
    const handleWorkingState = (event) => {
      const tabId = event.detail?.tabId;
      const nextWorking = Boolean(event.detail?.isWorking);
      if (!TABS.some(tab => tab.id === tabId)) return;
      if (nextWorking) pendingWorkingTab.current = tabId;
      else if (pendingWorkingTab.current === tabId) pendingWorkingTab.current = null;
      navigationBlocked.current = modalBlocked.current || Boolean(resolveEffectiveWorkingTab(pendingWorkingTab.current, lastStatusEvents.current));
      setWorkingTab(pendingWorkingTab.current);
    };
    window.addEventListener('bookmanager:working-state', handleWorkingState);
    return () => window.removeEventListener('bookmanager:working-state', handleWorkingState);
  }, []);

  const resetFileDropHover = useCallback(() => {
    fileDragDepthRef.current = 0;
    setFileDropHoverTab(null);
        setFileDropMode('append');
  }, []);

  useEffect(() => {
    dropRequest.current += 1;
    resetFileDropHover();
  }, [activeTab, dropInteractionBlocked, resetFileDropHover]);

  const handleGlobalDragEnter = useCallback((event) => {
    if (document.querySelector('.cover-editor-backdrop, .rating-editor-backdrop')) {
        resetFileDropHover();
        return;
    }
    if (!fileDropHoverEnabled || !isExternalFileDrag(event.dataTransfer)) return;
    event.preventDefault();
    fileDragDepthRef.current += 1;
    setFileDropHoverTab(activeTab);
        setFileDropMode(resolveTaskDropMode(activeTab, event.clientY, fileDropAreaRef.current?.getBoundingClientRect()));
  }, [activeTab, fileDropHoverEnabled, resetFileDropHover]);

  const handleGlobalDragLeave = useCallback(() => {
    fileDragDepthRef.current = Math.max(0, fileDragDepthRef.current - 1);
    if (fileDragDepthRef.current === 0) setFileDropHoverTab(null);
  }, []);

  const handleGlobalDragOver = useCallback((event) => {
    event.preventDefault();
    if (document.querySelector('.cover-editor-backdrop, .rating-editor-backdrop')) {
        event.dataTransfer.dropEffect = 'none';
        resetFileDropHover();
        return;
    }
    event.dataTransfer.dropEffect = canAcceptGlobalDrop(activeTab, dropInteractionBlocked, event.dataTransfer) ? 'copy' : 'none';
    if (fileDropHoverEnabled && isExternalFileDrag(event.dataTransfer)) {
      if (fileDragDepthRef.current === 0) fileDragDepthRef.current = 1;
      setFileDropHoverTab(activeTab);
            setFileDropMode(resolveTaskDropMode(activeTab, event.clientY, fileDropAreaRef.current?.getBoundingClientRect()));
    }
  }, [activeTab, dropInteractionBlocked, fileDropHoverEnabled, resetFileDropHover]);

  const handleGlobalDrop = useCallback(async (event) => {
    event.preventDefault();
    resetFileDropHover();
    if (document.querySelector('.cover-editor-backdrop, .rating-editor-backdrop')) return;
    if (navigationBlocked.current || !canAcceptGlobalDrop(activeTab, dropInteractionBlocked, event.dataTransfer)) return;
    const request = ++dropRequest.current;
    const stale = () => request !== dropRequest.current || navigationBlocked.current
        || Boolean(document.querySelector('.cover-editor-backdrop, .rating-editor-backdrop, .ui-command-layer, .workspace-lock, .result-log-overlay'));
        const dropMode = resolveTaskDropMode(activeTab, event.clientY, fileDropAreaRef.current?.getBoundingClientRect());
      const paths = normalizeDroppedPaths(
      droppedPathsFromDataTransfer(event.dataTransfer),
    );
    if (paths.length === 0) return;
    const entries = await Promise.all(paths.map(async droppedPath => ({
      path: droppedPath,
      ...(await window.electronAPI?.stat?.(droppedPath)),
    })));
    if (document.querySelector('.cover-editor-backdrop, .rating-editor-backdrop')) return;
    if (stale()) return;
    const classified = classifyDroppedEntries(entries, {
      includeDocuments: activeTab === 'metadata',
      includeViewerFiles: activeTab === 'folder',
    });
    if (classified.unsupported.length > 0) {
      await window.electronAPI?.showMessage?.({
        type: 'warning',
        title: t('dlg_warn'),
        message: `${t('msg_unsupported_format')}${classified.unsupported.join('\n')}`,
        language,
      });
    }
    if (stale()) return;
    let acceptedPaths = [...classified.files, ...classified.folders];
    if (activeTab === 'metadata' && classified.files.length > 0) {
      const choice = await window.electronAPI?.chooseMetadataDrop?.({
        title: t('msg_drop_folders_title'),
        message: t('msg_drop_folders_desc'),
        language,
      });
      if (stale()) return;
      acceptedPaths = resolveMetadataDropPaths(classified, choice);
    }
    if (acceptedPaths.length === 0) return;
    if (document.querySelector('.cover-editor-backdrop, .rating-editor-backdrop')) return;
    dispatchTabAction(activeTab, { action: 'drop-paths', activeTab, paths: acceptedPaths, ...(activeTab !== 'folder' ? { dropMode } : {}) });
  }, [activeTab, dispatchTabAction, dropInteractionBlocked, language, resetFileDropHover, showToast, t]);

    const handleSettingsClose = useCallback(async savedConfig => {
        setShowSettings(false);
        const savedLang = savedConfig?.language || savedConfig?.lang || config?.language || config?.lang || 'ko';
        await changeLanguage(savedLang);
    }, [changeLanguage, config]);

    const handleSettingsSave = useCallback(async (updatedConfig) => {
        let savedConfig;
        try {
            savedConfig = await setConfig(updatedConfig) || updatedConfig;
        } catch (error) {
            const savedLang = config?.language || config?.lang || 'ko';
            await Promise.allSettled([changeLanguage(savedLang), reloadConfig()]);
            const messages = {
                ko: '설정을 저장하지 못했습니다. 다시 적용해 주세요.',
                en: 'Could not save settings. Please apply again.',
                ja: '設定を保存できませんでした。もう一度適用してください。',
            };
            const pausedMessages = {
                ko: ' 끄기로 한 오류 보고·사용 통계는 앱을 닫을 때까지 꺼진 상태입니다.',
                en: ' Reporting you turned off stays off until the app closes.',
                ja: ' オフにしたエラー報告・利用統計は、アプリを閉じるまで停止したままです。',
            };
            const reportingPaused = typeof error?.message === 'string' && error.message.includes('CONFIG_SAVE_FAILED:')
                && (updatedConfig.telemetry_error_reports === false || updatedConfig.telemetry_usage_stats === false);
            showToast(`${messages[savedLang] || messages.ko}${reportingPaused ? pausedMessages[savedLang] || pausedMessages.ko : ''}`, 6000);
            const saveError = error instanceof Error ? error : new Error(String(error));
            saveError.settingsSaveNotified = true;
            throw saveError;
        }
        const effects = settingsEffects(config || {}, savedConfig);
        const nextLang = savedConfig.language || savedConfig.lang || updatedConfig.language || updatedConfig.lang;
        if (nextLang) {
            try {
                await changeLanguage(nextLang);
            } catch (error) {
                console.error('저장된 설정 언어 적용 실패:', error);
            }
        }
        if (effects.resetTaskTabs) {
            window.dispatchEvent(new CustomEvent('bookmanager:reset-task-tabs', {
                detail: { tabs: ['organizer', 'renamer', 'metadata'] },
            }));
            showToast({ key: 'msg_settings_changed_clear' });
        }
        if (effects.librariesChanged) {
            setActiveTab('folder');
            try {
                savedConfig = await setConfig({ last_tab_id: 'folder', last_tab_index: 0 }) || savedConfig;
            } catch (error) {
                console.error('라이브러리 변경 후 기본 탭 저장 실패:', error);
            }
            const folders = savedConfig.dup_check_folders || updatedConfig.dup_check_folders || [];
            if (folders.length > 0) {
                try {
                    Promise.resolve(updateFolderIndex(window.electronAPI, folders, {
                        priorityFolder: savedConfig.last_selected_library || updatedConfig.last_selected_library,
                        optimizeMetadata: true,
                        forceMetadata: false,
                        mode: 'smart',
                        language: nextLang,
                    })).catch(error => {
                        console.error('라이브러리 인덱스 갱신 실패:', error);
                    });
                } catch (error) {
                    console.error('라이브러리 인덱스 갱신 실패:', error);
                }
            }
        }
        if (effects.restartRecommended) {
            try {
                const response = await window.electronAPI?.showMessage?.({
                    type: 'question',
                    title: t('msg_restart_title'),
                    message: t('msg_restart_desc'),
                    buttons: 'yes-no',
                    defaultChoice: 'no',
                    language: nextLang,
                });
                if (response === 'yes') await window.electronAPI?.relaunchApp?.();
            } catch (error) {
                console.error('설정 변경 후 재시작 안내 실패:', error);
            }
        }
        return savedConfig;
    }, [changeLanguage, config, reloadConfig, setConfig, showToast, t]);

  const handleSettingsLanguagePreview = useCallback((nextLanguage) => {
    changeLanguage(nextLanguage).catch(error => {
      console.error('언어 미리보기 적용 실패:', error);
    });
  }, [changeLanguage]);

    const handleQuickLanguageChange = async nextLanguage => {
        if (languageSaving.current || nextLanguage === language || !supportedLanguages.includes(nextLanguage)) return;
        languageSaving.current = true;
        setIsLanguageSaving(true);
        try {
            await setConfig({ language: nextLanguage, lang: nextLanguage });
        } catch (error) {
            showToast({ key: 'config_save_failed', values: { msg: error?.message || String(error) } });
        } finally {
            languageSaving.current = false;
            setIsLanguageSaving(false);
        }
    };

    const openWorkspaceTab = target => {
        handleTabChange(target);
        if (target === 'tools' && activeTab === 'tools' && activeTool === 'epub-editor' && !navigationBlocked.current) {
            dispatchTabAction('tools', { action: 'tool-catalog', activeTab: 'tools' });
        }
    };
    const openSupportLink = async target => {
        try {
            if (!window.electronAPI?.openExternal) throw new Error('Missing link handler');
            const result = target === 'manual'
                ? await window.electronAPI.openExternal(MANUAL_URL)
                : await window.electronAPI.openExternal(DISCORD_URL);
            if (result === false || result?.success === false) throw new Error('External link failed');
        } catch {
            showToast({ key: 'viewer.link.open_external_failed' });
        }
    };
    const chooseCommand = ({ type, target, fromGuide }) => {
        if (navigationBlocked.current) return;
        if (fromGuide && type !== 'help' && !canLeaveForGuide()) {
            showToast(t('workspace.guideBlocked'));
            return;
        }
        if (type === 'help' && target === 'keyboard') {
            setMenu('keyboard');
            return;
        }
        setMenu(null);
        if (type === 'setting') openSettings(target);
        if (type === 'tab') openWorkspaceTab(target);
        if (type === 'shelf') {
            handleTabChange('folder');
            dispatchTabAction('folder', { action: 'open-shelf', activeTab: 'folder', shelf: target });
        }
        if (type === 'tool') {
            handleTabChange('tools');
            dispatchTabAction('tools', { action: 'open-tool', activeTab: 'tools', toolId: target });
        }
        if (type === 'help') void openSupportLink(target);
    };
    const cancelWork = async () => {
        if (effectiveWorkingTab === 'folder' && currentLibraryWork()) {
            return stopLibraryWork(window.electronAPI);
        }
        if (effectiveWorkingTab === 'metadata') {
            const response = await window.electronAPI.stopTask('metadata');
            if (!response?.success) throw new Error(response?.message || 'task_cancel_not_found');
            return;
        }
        dispatchTabAction(effectiveWorkingTab, { activeTab: effectiveWorkingTab, action: 'cancel-current' });
    };
    const panelLabel = t(panel.visible ? 'workspace.hideSidebar' : 'workspace.showSidebar');
    const menuShortcut = formatPrimaryShortcut('K', navigator.platform);

  const translatedTabs = TABS.map(tab => ({
    ...tab,
    label: t(tab.labelKey),
  }));
    const appearance = useAppAppearance(config, setConfig, showToast, language);
  const activeToolbarState = toolbarStates[activeTab] || {
    totalCount: 0,
    checkedCount: 0,
    hasItems: false,
    allChecked: true,
  };
    const checkAllButton = checkAllButtonState(activeToolbarState);
  const fileToolbarEnabled = isFileToolbarEnabled(activeTab, isAppLocked, activeToolbarState);
  const activeStatus = statusStates[activeTab] || {
    message: t('status_wait'),
    progress: 0,
    phase: 'idle',
    canRun: false,
  };
  const lockStatus = effectiveWorkingTab
    ? statusStates[effectiveWorkingTab] || activeStatus
    : activeStatus;
  const lockStatusMessage = translateKnownText(lockStatus.message, language);
  const standbyLabel = t('status_wait');
  const statusIconLabel = isAppLocked ? t('msg_processing_overlay') : standbyLabel;
  const lockMessage = lockStatusMessage || t('msg_processing_overlay') || t('status_wait');
  const lockCurrentItem = lockStatus.currentItem || '';
  const lockCurrentItemName = lockStatus.currentItemName || lockCurrentItem;
  const lockAriaLabel = [lockMessage, lockCurrentItem].filter(Boolean).join(' ');
  const useLibraryScanSlide = shouldUseLibraryScanSlide(effectiveWorkingTab, lockStatus);
  const lockIsLibraryIndexing = useLibraryScanSlide && isLibraryIndexingPhase(lockStatus);
  const lockThumbnailItems = lockThumbnails.length > 0 && !lockIsLibraryIndexing
    ? (useLibraryScanSlide
      ? lockThumbnails.slice(-5)
      : [...lockThumbnails.slice(lockThumbnailIndex), ...lockThumbnails.slice(0, lockThumbnailIndex)]
        .slice(0, Math.min(8, lockThumbnails.length)))
    : [];
  const runningServers = ['OPDS', 'Web', 'WebDAV'].filter(type => serverStatus?.[type]?.running);
  const serverTooltip = runningServers
    .map(type => `${type}: ${serverStatus?.[type]?.url || ''}`)
    .join('\n');
    const showRunButton = !isAppLocked && (activeTab === 'organizer' || activeTab === 'renamer');
  const showProgress = lockStatus.phase !== 'idle';
    const handleVersionClick = event => {
        if (navigationBlocked.current || updatePending.current || menu) return;
        updateTrigger.current = event.currentTarget;
        setUpdateRequest({
            info: preparedUpdate.current || updateInfo,
            version: appVersion,
            phase: preparedUpdate.current ? 'waiting' : 'confirm',
            defaultChoice: 'no',
        });
    };
    const closeUpdate = () => {
        setUpdateRequest(null);
        const trigger = updateTrigger.current;
        updateTrigger.current = null;
        requestAnimationFrame(() => {
            if (!navigationBlocked.current && trigger?.isConnected) trigger.focus({ preventScroll: true });
        });
    };
    const answerUpdate = async response => {
        if (!updateRequest || updatePending.current) return;
        if (!shouldOpenUpdatePage(response) || updateRequest.phase === 'waiting') {
            closeUpdate();
            return;
        }
        if (isAppLocked || showSettings) return;
        const { info } = updateRequest;
        updatePending.current = true;
        try {
            if (!info.available) {
                const result = await window.electronAPI.openExternal(RELEASES_URL);
                if (result === false || result?.success === false) throw new Error('External link failed');
                closeUpdate();
                return;
            }
            setUpdateRequest({ ...updateRequest, phase: 'preparing', error: null });
            const result = await window.electronAPI.installUpdate({
                latestVersion: info.latestVersion,
                assets: info.assets || [],
            });
            if (!result?.success) {
                setUpdateRequest({ ...updateRequest, phase: 'confirm', error: result || {} });
                return;
            }
            preparedUpdate.current = info;
            setUpdateRequest({ ...updateRequest, phase: 'waiting', error: null });
        } catch (error) {
            setUpdateRequest({ ...updateRequest, phase: 'confirm', error: error || {} });
        } finally {
            updatePending.current = false;
        }
    };
  return (
    <div
      className={`app-container ${language}`}
      style={{ '--workspace-panel': panel.width + 'px' }}
      data-suspended={dropInteractionBlocked ? '' : undefined}
      onFocusCapture={event => {
          if (isAppLocked) return;
          lastControl.current = {
              target: event.target,
              library: event.target.closest('.library-list-item')?.querySelector('.library-list-main'),
          };
      }}
      onDragEnter={handleGlobalDragEnter}
      onDragLeave={handleGlobalDragLeave}
      onDragOver={handleGlobalDragOver}
      onDrop={handleGlobalDrop}
      onDragEnd={resetFileDropHover}
      onDropCapture={event => {
          if (!event.target.closest('.workspace-fan')) endFileDrag();
      }}
    >
        <header className="workspace-header" inert={backgroundInert}>
            <div className="workspace-brand">
                <button className="workspace-home" aria-label={'BookManager · ' + t('workspace.dashboard')}
                    onClick={() => chooseCommand({ type: 'shelf', target: 'dashboard' })}>
                    <svg width="26" height="26" viewBox="0 0 36 36" fill="currentColor" aria-hidden="true">
                        <path d="M2 6.3c6.7-.2 11.1 1.2 14.7 5.1v20.2c-4.2-3.6-8.4-4.9-14.7-4.8z" />
                        <path d="M19.3 11.4C23 7.5 28 6 34 6.3v20.5c-6-.1-10.6 1.3-14.7 4.8Z" opacity=".54" />
                        <path d="M19.3 11.4C21.6 7.3 25 4.5 29.1 3v20.4c-3.7 1.9-7.5 4.3-9.8 8.2Z" />
                    </svg>
                    <span>BookManager</span>
                </button>
                {activeTab === 'folder' && (
                    <button className="ui-icon-button" aria-label={panelLabel} data-tooltip={panelLabel}
                        aria-expanded={panel.visible} onClick={() => dispatchAppAction('toggle-navigation')}>
                        <UiIcon name={panel.visible ? 'PanelLeftClose' : 'PanelLeftOpen'} />
                    </button>
                )}
            </div>
            <TabBar tabs={translatedTabs} activeTab={activeTab} onTabChange={openWorkspaceTab}
                onTabDrop={handleTabDrop} disabled={dropInteractionBlocked}
                releaseNotice={releaseUpdates.unread[0]} t={t} />
            <div className="workspace-utilities">
                <button ref={menuTrigger} className="ui-button is-tonal workspace-menu-button"
                    onClick={() => setMenu('commands')} aria-haspopup="dialog" aria-label={t('workspace.menu')}
                    data-tooltip={t('workspace.search') + ' · ' + menuShortcut}>
                    <UiIcon name="Grid2X2" size={14} /><span>{t('workspace.menu')}</span>
                </button>
                {activeTab === 'folder' && (
                    <button className="ui-icon-button" data-tooltip={t('workspace.refresh') + ' · F5'}
                        aria-label={t('workspace.refresh')} onClick={() => dispatchAppAction('refresh-navigation')}>
                        <UiIcon name="RefreshCw" />
                    </button>
                )}
                <AppearanceControls appearance={appearance} disabled={!config || dropInteractionBlocked} t={t} />
                <button className="ui-icon-button" data-tooltip={t('workspace.keyboard')}
                    aria-label={t('workspace.keyboard')} aria-haspopup="dialog" onClick={() => setMenu('keyboard')}>
                    <UiIcon name="Keyboard" />
                </button>
                <ToolbarDropdown
                    className="top-language-switcher"
                    buttonClassName="ui-icon-button"
                    buttonLabel={t('workspace.changeLanguage')}
                    tooltip={isLanguageSaving ? undefined : `${t('workspace.changeLanguage')} · ${LANGUAGE_NAMES[language]}`}
                    icon="Languages"
                    iconOnly
                    menuTitle={t('workspace.changeLanguage')}
                    menuClassName="workspace-language-menu"
                    align="end"
                    open={languageMenuOpen}
                    setOpen={open => setLanguageMenuOpen(open && !isLanguageSaving)}
                    busy={isLanguageSaving}
                    disabled={!config || dropInteractionBlocked}
                >
                    {supportedLanguages.map(value => (
                        <button
                            key={value}
                            type="button"
                            role="menuitemradio"
                            tabIndex={-1}
                            lang={value}
                            data-value={value}
                            aria-checked={language === value}
                            className="dropdown-item"
                            onClick={() => {
                                setLanguageMenuOpen(false);
                                void handleQuickLanguageChange(value);
                            }}
                        >
                            <span className="dropdown-item-label">{LANGUAGE_NAMES[value]}</span>
                            {language === value && <UiIcon name="Check" size={15} />}
                        </button>
                    ))}
                </ToolbarDropdown>
                <button className="ui-icon-button top-btn-settings" data-tooltip={t('settings_btn')}
                    aria-label={t('settings_btn')} aria-haspopup="dialog" aria-expanded={showSettings}
                    disabled={isAppLocked || isLanguageSaving} onClick={handleSettings}>
                    <UiIcon name="Settings" />
                </button>
            </div>
        </header>
        {(JOB_TABS.includes(activeTab) || activeToolbarState.fileActionsEnabled) && (
            <div className="workspace-toolbar" data-queue={activeTab} role="group" aria-label={t('workspace.actions')} inert={backgroundInert}>
                {activeTab === 'tools' && <div className="workspace-tool-title" ref={setToolHeading} />}
                {JOB_TABS.includes(activeTab) && (
                    <h1 className="workspace-queue-title">
                        <UiIcon name={TAB_ICONS[activeTab]} size={22} />
                        {translatedTabs.find(tab => tab.id === activeTab)?.label}
                        <span className="queue-count">{formatQueueCount(t, language, activeTab === 'organizer' ? 'numGroups' : 'numFiles',
                            activeToolbarState.groupCount ?? activeToolbarState.totalCount ?? 0)}</span>
                    </h1>
                )}
                <button className="ui-button" disabled={!fileToolbarEnabled} onClick={() => dispatchAppAction('add-folder')}>
                    <UiIcon name="FolderPlus" />{t('add_folder')}
                </button>
                <button className="ui-button" disabled={!fileToolbarEnabled} onClick={() => dispatchAppAction('add-file')}>
                    <UiIcon name="FilePlus2" />{t('add_file')}
                </button>
                <button className="ui-button" disabled={!fileToolbarEnabled || !activeToolbarState.hasItems}
                    aria-pressed={checkAllButton.pressed} title={t('toggle_all')}
                    onClick={() => dispatchTabAction(activeTab, { action: 'toggle-all', activeTab, targetChecked: checkAllButton.targetChecked })}>
                    <UiIcon name={checkAllButton.icon} />
                    {t(checkAllButton.labelKey)}
                </button>
                <button className="ui-button is-danger" disabled={!fileToolbarEnabled || activeToolbarState.checkedCount === 0}
                    data-tooltip={t('workspace.removeNote')} onClick={() => dispatchAppAction('remove-selected')}>
                    <UiIcon name="Trash2Outline" />{t('workspace.checkRemove')}
                </button>
                <button className="ui-button is-danger" disabled={!fileToolbarEnabled || !activeToolbarState.hasItems} onClick={() => dispatchAppAction('clear-all')}>
                    <UiIcon name="X" />{t('clear_all')}
                </button>
            </div>
        )}
      <div className="app-content" ref={fileDropAreaRef} inert={menu || showSettings || updateRequest ? '' : undefined}>
        <div className={`app-tab-panel ${activeTab === 'folder' && isWorking ? 'is-working' : ''}`} hidden={activeTab !== 'folder'}>
          {loadedTabs.has('folder') && (
            <React.Suspense fallback={<TabLoading t={t} />}>
              <MemoFolderTab active={activeTab === 'folder' && !dropInteractionBlocked} config={config} saveConfig={setConfig} t={t} showToast={showToast} onPanelChange={setPanel} onHelp={openHelp} onBeginFileDrag={beginFileDrag} />
            </React.Suspense>
          )}
        </div>
        <div className={`app-tab-panel ${activeTab === 'organizer' && isWorking ? 'is-working' : ''}`} hidden={activeTab !== 'organizer'}>
          {loadedTabs.has('organizer') && (
            <React.Suspense fallback={<TabLoading t={t} />}>
              <MemoOrganizerTab config={config} t={t} showToast={showToast} />
            </React.Suspense>
          )}
        </div>
        <div className={`app-tab-panel ${activeTab === 'renamer' && isWorking ? 'is-working' : ''}`} hidden={activeTab !== 'renamer'}>
          {loadedTabs.has('renamer') && (
            <React.Suspense fallback={<TabLoading t={t} />}>
              <MemoRenamerTab config={config} saveConfig={setConfig} t={t} showToast={showToast} />
            </React.Suspense>
          )}
        </div>
        <div className={`app-tab-panel ${activeTab === 'metadata' && isWorking ? 'is-working' : ''}`} hidden={activeTab !== 'metadata'}>
          {loadedTabs.has('metadata') && (
            <React.Suspense fallback={<TabLoading t={t} />}>
              <MemoMetadataTab config={config} saveConfig={setConfig} t={t} showToast={showToast} />
            </React.Suspense>
          )}
        </div>
        <div className={`app-tab-panel ${activeTab === 'tools' && isWorking ? 'is-working' : ''}`} hidden={activeTab !== 'tools'}>
          {loadedTabs.has('tools') && (
            <React.Suspense fallback={<TabLoading t={t} />}>
              <ToolHeadingHost.Provider value={toolHeading}>
                  <MemoToolsTab config={config} saveConfig={setConfig} t={t} onOpenTab={handleTabChange} showToast={showToast} onToolChange={setActiveTool} />
              </ToolHeadingHost.Provider>
            </React.Suspense>
          )}
        </div>
        <div className="app-tab-panel" hidden={activeTab !== 'sharing'}>
          {loadedTabs.has('sharing') && (
            <React.Suspense fallback={<TabLoading t={t} />}>
                <MemoSharingTab config={config} saveConfig={setConfig} reloadConfig={reloadConfig} t={t} showToast={showToast} attentionRequest={readiveConnectionAttention} isActive={activeTab === 'sharing'} />
            </React.Suspense>
          )}
        </div>
        <div className="app-tab-panel" hidden={activeTab !== 'releases'}>
          {loadedTabs.has('releases') && (
            <React.Suspense fallback={<TabLoading t={t} />}>
              <MemoReleaseTab t={t} isActive={activeTab === 'releases'} releases={releaseUpdates.releases}
                  loading={releaseUpdates.loading} loadError={releaseUpdates.error} unread={releaseUpdates.unread}
                  refreshing={releaseUpdates.refreshing} onRefresh={releaseUpdates.refreshNow}
                  appVersion={appVersion} updateInfo={updateInfo} onVersionClick={handleVersionClick}
                  blocked={dropInteractionBlocked} onChoose={chooseCommand} showToast={showToast}
                  onViewed={releaseUpdates.markViewed} />
            </React.Suspense>
          )}
        </div>
        {showFileDropHover && <FileDropHoverOverlay opensViewer={activeTab === 'folder'} dropMode={fileDropMode} t={t} />}
      </div>

        {isAppLocked && (
            <WorkspaceLock tab={effectiveWorkingTab} status={lockStatus} t={t} returnFocus={lastControl.current}
                onCancel={cancelWork}>
                <AppLockOverlay
                    isAppLocked={isAppLocked}
                    useLibraryScanSlide={useLibraryScanSlide}
                    lockIsLibraryIndexing={lockIsLibraryIndexing}
                    lockThumbnailItems={lockThumbnailItems}
                    lockAriaLabel={lockAriaLabel}
                    lockCurrentItem={lockCurrentItem}
                    lockCurrentItemName={lockCurrentItemName}
                    lockMessage={lockMessage}
                />
            </WorkspaceLock>
        )}

        {showRunButton && (
            <div className="archive-run-bar" inert={backgroundInert}>
                <div className="archive-totals" role="status">
                    <strong>{formatQueueCount(t, language, 'checkedItems', activeToolbarState.checkedCount)}</strong>
                    <span>{formatQueueCount(t, language, activeTab === 'organizer' ? 'numEntries' : 'numPages', activeToolbarState.outputCount || 0)}</span>
                    <span>{formatQueueSize(activeToolbarState.sizeMb)}</span>
                    {activeToolbarState.marked > 0 && <b>{t('workspace.numMarked', [activeToolbarState.marked])}</b>}
                </div>
                <div className="archive-run-note" tabIndex={0} data-tooltip={t('workspace.sourceReplacement') + ' ' + t('workspace.skipNote')}>
                    <UiIcon name="Info" size={14} />
                    <span>{t(config?.backup_on ? 'workspace.keptBackup' : 'workspace.noBackup')}</span>
                    <span>{t('workspace.queueReset', [t(activeTab === 'organizer' ? 'workspace.resetOrganizer' : 'workspace.resetRenamer')])}</span>
                </div>
                <button className="app-run-button" disabled={!activeStatus.canRun}
                    onClick={() => dispatchAppAction('run-current')}>
                    <UiIcon name="Play" />{t('run_btn')}
                </button>
            </div>
        )}
      <div className="app-bottom-bar" inert={menu || showSettings || updateRequest ? '' : undefined}>
        <div className="app-status-area">
          {runningServers.length > 0 && (
            <>
                <span className="app-server-status" tabIndex={0} role="img" aria-label={serverTooltip} data-tooltip={serverTooltip}>
                    <FaIcon name="towerBroadcast" size={14} />
                    <span>{runningServers.join(' · ')}</span>
                </span>
                <span aria-hidden="true">·</span>
            </>
          )}
          <span className="app-status-message" role="img" aria-label={statusIconLabel} title={statusIconLabel}>
            {isAppLocked ? (
                <FaIcon name="spinner" className="app-status-spinner" />
            ) : (
                <svg className="app-standby-icon" viewBox="0 0 40 40" aria-hidden="true" focusable="false">
                    <circle cx="20" cy="20" r="18" fill="none" stroke="currentColor" strokeWidth="4" />
                    <circle cx="20" cy="20" r="6" fill="currentColor" />
                </svg>
            )}
          </span>
          {!isAppLocked && activeTab === 'folder' && panel.dashboardStatus && (
              <span className="app-status-message">{panel.dashboardStatus}</span>
          )}
          {lockStatusMessage && lockStatusMessage !== standbyLabel && (
            <span className="app-status-message">{lockStatusMessage}</span>
          )}
          {showProgress && (
            <div className="app-progress">
              <div className="app-progress-fill" style={{ width: `${lockStatus.progress}%` }} />
            </div>
          )}
        </div>
        <div className="workspace-support" inert={backgroundInert}>
              <button
                className={`top-btn top-btn-version ${updateInfo.available ? 'update-available' : ''}`}
                disabled={isAppLocked || isUpdating}
                onClick={handleVersionClick}
              >
                {updateInfo.available && <FaIcon name="gift" />}
                {isUpdating
                  ? t('msg_update_downloading')
                  : updateInfo.available
                  ? t('msg_update_available', [appVersion || '-', updateInfo.latestVersion])
                  : `Version ${appVersion || '-'}`}
              </button>
              <button
                className="top-btn"
                data-tooltip={t('btn_issue') + ' · Discord'}
                aria-label={t('btn_issue')}
                onClick={() => openSupportLink('issue')}
              >
                <FaIcon name="discord" />
                <span>{t('btn_issue')}</span>
              </button>
              <button className="top-btn" aria-label={t('btn_manual')} data-tooltip={t('btn_manual')} onClick={() => openSupportLink('manual')}><UiIcon name="BookOpen" size={15} /><span>{t('btn_manual')}</span></button>
            {menu !== 'help' && <AppSupportActions t={t} showToast={showToast} />}
        </div>
        {audioMiniPlayerState && (
          <AudiobookMiniPlayer
            state={audioMiniPlayerState}
            language={language}
            onControl={handleAudioMiniPlayerControl}
          />
        )}
      </div>

        {dragSnapshot?.count > 0 && !dropInteractionBlocked && (
            <TaskDropFan snapshot={dragSnapshot} tabs={translatedTabs} onDrop={handleTabDrop} onClose={endFileDrag} t={t} />
        )}
        {updateRequest && <UpdateDialog request={updateRequest} t={t} onAnswer={answerUpdate} />}
      {menu && !isAppLocked && !showSettings && !updateRequest && (
          <WorkspaceMenu key={menu} kind={menu} t={t} showToast={showToast} onChoose={chooseCommand} onClose={() => setMenu(null)} />
      )}
      {showSettings && (
        <SettingsModal 
          config={config} 
          initialTab={settingsInitialTab}
          initialFocus={settingsInitialFocus}
          navigationRequest={settingsNavigationRequest}
          onClose={handleSettingsClose}
          onSave={handleSettingsSave}
          onPersistViewerPaths={setConfig}
          onLanguagePreviewChange={handleSettingsLanguagePreview}
          t={t}
          showToast={showToast}
        />
      )}
      <Toast toast={toast} onClose={setToast} t={t} />
      <TooltipLayer />
    </div>
  );
}

export default App;
