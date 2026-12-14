import React, { useState, useEffect, useCallback, useMemo, useRef } from 'react';
import { TabBar } from './components/TabBar';
import { SettingsModal } from './components/SettingsModal';
import { AppLockOverlay } from './components/AppLockOverlay';
import { AppSupportActions } from './components/AppSupportActions';
import { AudiobookMiniPlayer } from './components/AudiobookMiniPlayer';
import { FaIcon } from './components/FaIcon';
import { FileDropHoverOverlay } from './components/FileDropHoverOverlay';
import { Toast } from './components/Toast';
import { TooltipLayer } from './components/TooltipLayer';
import { useConfig } from './hooks/useConfig';
import { useI18n } from './hooks/useI18n';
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
  isLibraryIndexingPhase,
  resolveEffectiveWorkingTab,
  shouldCollectLibraryScanSlideItem,
  shouldUseLibraryScanSlide,
} from './appLockState';
import { resolveUpdateInfo, shouldOpenUpdatePage } from './updatePolicy';
import { classifyDroppedEntries, resolveMetadataDropPaths, resolveTaskDropMode } from './dropPolicy';
import { settingsEffects } from './settingsPolicy';
import { libraryReadingStorageScopeKey, pruneLibraryReadingStorage } from './libraryReadingStorage';
import { fontVarsForConfig } from './fontPolicy';
import { applyMotionPreference } from './motionPolicy.js';
import { installBundledFontFaces } from './bundledFonts';
import { trackTelemetry } from './telemetry.js';
import {
  initialAudioMiniPlayerState,
  reduceAudioMiniPlayerState,
} from './audioMiniPlayerState';
import './styles/App.css';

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
  const [loadedTabs, setLoadedTabs] = useState(() => new Set(['folder']));
    const [readiveConnectionAttention, setReadiveConnectionAttention] = useState(null);
  const [showSettings, setShowSettings] = useState(false);
    const [isLanguageSaving, setIsLanguageSaving] = useState(false);
  const [settingsInitialTab, setSettingsInitialTab] = useState('basic');
    const [settingsInitialFocus, setSettingsInitialFocus] = useState(null);
  const [settingsNavigationRequest, setSettingsNavigationRequest] = useState(0);
  const [toast, setToast] = useState(null);
  const [appVersion, setAppVersion] = useState('');
  const [isUpdating, setIsUpdating] = useState(false);
  const [workingTab, setWorkingTab] = useState(null);
  const [toolbarStates, setToolbarStates] = useState({});
  const [statusStates, setStatusStates] = useState({});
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
  const dropInteractionBlocked = isAppLocked || showSettings;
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
      const { tabId, ...state } = event.detail || {};
      if (!tabId) return;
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
      const thumbnail = event.detail || {};
      pushLockScanItem({
        src: thumbnail.src || '',
        name: thumbnail.name || thumbnail.path || '',
        path: thumbnail.path || '',
      });
    };
    window.addEventListener('bookmanager:folder-thumbnail-ready', handleThumbnailReady);
    const removeFolderFileReady = window.electronAPI?.onFolderFileReady?.(data => {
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
    const applyServerStatus = status => {
      if (isMounted && status) setServerStatus(status);
    };
    window.electronAPI?.getServerStatus?.().then(applyServerStatus).catch(() => {});
    const cleanup = window.electronAPI?.onServerLog?.(data => {
      if (data?.status) applyServerStatus(data.status);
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
    const tabIndex = TABS.findIndex(tab => tab.id === tabId);
    if (tabIndex < 0) return;
        setReadiveConnectionAttention(null);
    setActiveTab(tabId);
        if (tabId !== activeTab) trackTelemetry('menu_opened', { menu: tabId, source });
    scheduleLastTabSave(tabId, tabIndex, '마지막 탭 저장');
  }, [activeTab, scheduleLastTabSave]);

  const handleTabDrop = useCallback((tabId, dataTransfer) => {
    if (!canAcceptTabDrop(tabId, isAppLocked)) return;
    const paths = droppedPathsFromDataTransfer(dataTransfer, tabId === 'tools' ? preserveFilenamePaths : normalizeDroppedPaths);
    if (paths.length === 0) return;
    handleTabChange(tabId, 'drop');
    dispatchTabAction(tabId, {
      action: tabId === 'folder' ? 'drop-paths' : 'load-paths',
      activeTab: tabId,
      paths,
    });
  }, [dispatchTabAction, handleTabChange, isAppLocked]);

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
      if (tabIndex < 0 || isAppLocked) return;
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
      }
    };
    window.addEventListener('bookmanager:navigate', handleNavigate);
    return () => window.removeEventListener('bookmanager:navigate', handleNavigate);
  }, [activeTab, dispatchTabAction, isAppLocked, scheduleLastTabSave]);

  const openSettings = useCallback((tab = 'basic', source = 'menu', focus = null) => {
    setSettingsInitialTab(tab);
        setSettingsInitialFocus(tab === 'folder' && focus === 'library-setup' ? focus : null);
    setSettingsNavigationRequest(current => current + 1);
    setShowSettings(true);
        if (!showSettings) trackTelemetry('menu_opened', { menu: 'settings', source });
  }, [showSettings]);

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
      setWorkingTab(current => nextWorking ? tabId : current === tabId ? null : current);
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
    event.dataTransfer.dropEffect = canAcceptGlobalDrop(activeTab, dropInteractionBlocked) ? 'copy' : 'none';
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
    if (!canAcceptGlobalDrop(activeTab, dropInteractionBlocked)) return;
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
    let acceptedPaths = [...classified.files, ...classified.folders];
    if (activeTab === 'metadata' && classified.files.length > 0) {
      const choice = await window.electronAPI?.chooseMetadataDrop?.({
        title: t('msg_drop_folders_title'),
        message: t('msg_drop_folders_desc'),
        language,
      });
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
                    Promise.resolve(window.electronAPI?.updateFolderIndex?.(folders, {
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
        if (isLanguageSaving || nextLanguage === language || !supportedLanguages.includes(nextLanguage)) return;
        setIsLanguageSaving(true);
        try {
            await setConfig({ language: nextLanguage, lang: nextLanguage });
        } catch (error) {
            showToast({ key: 'config_save_failed', values: { msg: error?.message || String(error) } });
        } finally {
            setIsLanguageSaving(false);
        }
    };

  const translatedTabs = TABS.map(tab => ({
    ...tab,
    label: t(tab.labelKey),
  }));
  const appStyle = useMemo(() => fontVarsForConfig(config || {}), [config?.font_family, config?.font_scale]);
  const activeToolbarState = toolbarStates[activeTab] || {
    totalCount: 0,
    checkedCount: 0,
    hasItems: false,
    allChecked: true,
  };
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
  const canStopAnalysis = activeStatus.phase === 'analyzing' && activeStatus.canCancel === true;
  const showRunButton = activeTab === 'organizer'
    || activeTab === 'renamer'
    || canStopAnalysis
    || ((activeTab === 'folder' || activeStatus.canCancel === true)
        && ['executing', 'cancelling'].includes(activeStatus.phase));
  const isExecuting = activeStatus.phase === 'executing' || canStopAnalysis;
  const isCancelling = activeStatus.phase === 'cancelling';
  const showProgress = lockStatus.phase !== 'idle';
  const handleVersionClick = useCallback(async () => {
    if (updateInfo.available) {
      const response = await window.electronAPI?.showMessage?.({
        type: 'question',
        title: t('msg_update_prompt_title'),
        message: t('msg_update_install_prompt', [updateInfo.latestVersion]),
        buttons: 'yes-no',
        defaultChoice: 'no',
        language,
      });
      if (!shouldOpenUpdatePage(response)) return;

      setIsUpdating(true);
      try {
        const result = await window.electronAPI?.installUpdate?.({
          latestVersion: updateInfo.latestVersion,
          assets: updateInfo.assets || [],
        });
        if (!result?.success) {
          const errorKeyByCode = {
            NOT_PACKAGED: 'msg_update_not_packaged',
            UNSUPPORTED_PLATFORM: 'msg_update_unsupported',
            ASSET_NOT_FOUND: 'msg_update_asset_missing',
            DOWNLOAD_URL_BLOCKED: 'msg_update_asset_missing',
            TARGET_NOT_FOUND: 'msg_update_target_missing',
            TARGET_NOT_WRITABLE: 'msg_update_target_not_writable',
            EXTRACTED_APP_NOT_FOUND: 'msg_update_extract_missing',
          };
          const errorKey = errorKeyByCode[result?.code];
          const message = errorKey
            ? t(errorKey)
            : t('msg_update_failed', [result?.message || result?.code || 'Unknown error']);
          await window.electronAPI?.showMessage?.({
            type: 'error',
            title: t('msg_update_prompt_title'),
            message,
            language,
          });
        }
      } catch (error) {
        await window.electronAPI?.showMessage?.({
          type: 'error',
          title: t('msg_update_prompt_title'),
          message: t('msg_update_failed', [error.message || String(error)]),
          language,
        });
      } finally {
        setIsUpdating(false);
      }
      return;
    }

    const response = await window.electronAPI?.showMessage?.({
      type: 'question',
      title: t('msg_update_prompt_title'),
      message: t('msg_update_prompt'),
      buttons: 'yes-no',
      defaultChoice: 'no',
      language,
    });
    if (!shouldOpenUpdatePage(response)) return;
    window.electronAPI?.openExternal?.(
      updateInfo.available && updateInfo.url ? updateInfo.url : RELEASES_URL,
    );
  }, [language, t, updateInfo]);

  return (
    <div
      className={`app-container ${language}`}
      style={appStyle}
      onDragEnter={handleGlobalDragEnter}
      onDragLeave={handleGlobalDragLeave}
      onDragOver={handleGlobalDragOver}
      onDrop={handleGlobalDrop}
      onDragEnd={resetFileDropHover}
    >
      <div className="top-menu-bar">
        <div className="top-menu-left">
          <button className="top-btn" disabled={!fileToolbarEnabled} onClick={() => dispatchAppAction('add-folder')}><FaIcon name="folder-plus" />{t('add_folder')}</button>
          <button className="top-btn" disabled={!fileToolbarEnabled} onClick={() => dispatchAppAction('add-file')}><FaIcon name="file-circle-plus" />{t('add_file')}</button>
          <button className="top-btn top-btn-danger" disabled={!fileToolbarEnabled || activeToolbarState.checkedCount === 0} onClick={() => dispatchAppAction('remove-selected')}><FaIcon name="minusCircle" />{t('remove_sel')}</button>
          <button className="top-btn top-btn-danger" disabled={!fileToolbarEnabled || !activeToolbarState.hasItems} onClick={() => dispatchAppAction('clear-all')}><FaIcon name="folderMinus" />{t('clear_all')}</button>
          <button className="top-btn" disabled={!fileToolbarEnabled || !activeToolbarState.hasItems} onClick={() => dispatchAppAction('toggle-all')}><FaIcon name={activeToolbarState.allChecked ? 'checkSquare' : 'square'} />{t('toggle_all')}</button>
        </div>
        <div className="top-menu-right">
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
            title="Discord"
            aria-label={t('btn_issue')}
            onClick={() => window.electronAPI?.openExternal?.(DISCORD_URL)}
          >
            <FaIcon name="discord" />
            {t('btn_issue')}
          </button>
          <button className="top-btn" onClick={() => window.electronAPI?.openExternal?.(MANUAL_URL)}><FaIcon name="bookOpen" />{t('btn_manual')}</button>
            <label
                className="top-btn top-btn-icon top-language-switcher"
                title={`${t('lang_lbl')} ${LANGUAGE_NAMES[language]}`}
            >
                <FaIcon name="language" />
                <select
                    aria-label={t('lang_lbl')}
                    aria-busy={isLanguageSaving}
                    value={language}
                    disabled={!config || isAppLocked || showSettings || isLanguageSaving}
                    onChange={event => handleQuickLanguageChange(event.target.value)}
                >
                    {supportedLanguages.map(value => (
                        <option key={value} value={value} lang={value}>{LANGUAGE_NAMES[value]}</option>
                    ))}
                </select>
            </label>
          <button
            className="top-btn top-btn-icon top-btn-settings"
            title={t('settings_btn')}
            aria-label={t('settings_btn')}
            disabled={isAppLocked || isLanguageSaving}
            onClick={handleSettings}
          >
            <FaIcon name="gear" />
          </button>
        </div>
      </div>
      
      <div className="tab-bar-row">
        <TabBar
          tabs={translatedTabs}
          activeTab={activeTab}
          onTabChange={handleTabChange}
          onTabDrop={handleTabDrop}
          disabled={isAppLocked}
          releaseNotice={releaseUpdates.unread[0]}
          t={t}
        />
        <AppSupportActions t={t} showToast={showToast} />
      </div>
      
      <div className="app-content" ref={fileDropAreaRef}>
        <div className={`app-tab-panel ${activeTab === 'folder' && isWorking ? 'is-working' : ''}`} hidden={activeTab !== 'folder'}>
          {loadedTabs.has('folder') && (
            <React.Suspense fallback={<TabLoading t={t} />}>
              <MemoFolderTab config={config} saveConfig={setConfig} t={t} showToast={showToast} />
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
              <MemoToolsTab config={config} saveConfig={setConfig} t={t} onOpenTab={handleTabChange} showToast={showToast} />
            </React.Suspense>
          )}
        </div>
        <div className="app-tab-panel" hidden={activeTab !== 'sharing'}>
          {loadedTabs.has('sharing') && (
            <React.Suspense fallback={<TabLoading t={t} />}>
                <MemoSharingTab config={config} saveConfig={setConfig} t={t} showToast={showToast} attentionRequest={readiveConnectionAttention} isActive={activeTab === 'sharing'} />
            </React.Suspense>
          )}
        </div>
        <div className="app-tab-panel" hidden={activeTab !== 'releases'}>
          {loadedTabs.has('releases') && (
            <React.Suspense fallback={<TabLoading t={t} />}>
              <MemoReleaseTab t={t} isActive={activeTab === 'releases'} releases={releaseUpdates.releases}
                  loading={releaseUpdates.loading} loadError={releaseUpdates.error} unread={releaseUpdates.unread}
                  onViewed={releaseUpdates.markViewed} />
            </React.Suspense>
          )}
        </div>
        {showFileDropHover && <FileDropHoverOverlay opensViewer={activeTab === 'folder'} dropMode={fileDropMode} t={t} />}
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
      </div>

      <div className="app-bottom-bar">
        <div className="app-status-area">
          {runningServers.length > 0 && (
            <>
                <span className="app-server-status" title={serverTooltip}>
                    <FaIcon name="towerBroadcast" size={14} />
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
          {lockStatusMessage && lockStatusMessage !== standbyLabel && (
            <span className="app-status-message">{lockStatusMessage}</span>
          )}
          {showProgress && (
            <div className="app-progress">
              <div className="app-progress-fill" style={{ width: `${lockStatus.progress}%` }} />
            </div>
          )}
        </div>
        {showRunButton && (
          <button
            className={`app-run-button ${isExecuting || isCancelling ? 'cancel' : ''}`}
            disabled={isCancelling || (!isExecuting && (isAppLocked || !activeStatus.canRun))}
            onClick={() => dispatchAppAction(isExecuting ? 'cancel-current' : 'run-current')}
          >
            <FaIcon name={isExecuting || isCancelling ? 'stopCircle' : 'rocket'} size={16} />
            {isCancelling ? t('cancel_wait') : isExecuting ? t('cancel_btn') : t('run_btn')}
          </button>
        )}
        {audioMiniPlayerState && (
          <AudiobookMiniPlayer
            state={audioMiniPlayerState}
            language={language}
            onControl={handleAudioMiniPlayerControl}
          />
        )}
      </div>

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
      <Toast toast={toast} onClose={() => setToast(null)} t={t} />
      <TooltipLayer />
    </div>
  );
}

export default App;
