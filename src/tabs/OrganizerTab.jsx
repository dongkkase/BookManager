import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { FaIcon } from '../components/FaIcon';
import MenuSurface from '../components/MenuSurface';
import { MultiRenameDialog } from '../components/MultiRenameDialog';
import { ArchiveEmpty } from '../components/ArchiveEmpty';
import { ResultLogDialog } from '../components/ResultLogDialog';
import { filterExistingResultPaths } from '../resultLog';
import { UiIcon } from '../components/UiIcon';
import { treeGeometry, treeWindow } from '../taskListWindow';
import { useTaskViewport } from '../hooks/useTaskViewport';
import { useOrganizerOutputCheck } from '../hooks/useOrganizerOutputCheck';
import { archiveQueueState, organizerOutput } from '../archiveWorkspace';
import { emitToolbarState } from '../toolbarState';
import { beginPathAnalysis, emitStatusState } from '../statusState';
import { useFileSelection } from '../hooks/useFileSelection';
import { useRafRubberSelection } from '../hooks/useRafRubberSelection';
import {
  applyImmediateSingleSelection,
  isPlainPrimaryClick,
} from '../selectionVisualFeedback';
import {
    applyOrganizerFilenameAction,
    assignOrganizerSeriesOutputPaths,
  defaultOutputPath,
  filenameOutputPath,
    groupOrganizerItems,
    organizerOutputFolderName,
  preserveOrganizerExtractedTitle,
  removeOrganizerItems,
  sanitizeOrganizerName,
  titleOutputPath,
} from '../organizerPolicy';
import '../styles/OrganizerTab.css';
import { DRAG_DROP_IMAGES, selectRandomResource } from '../resourcePolicy';
import { shouldPlayCompletionSound } from '../completionSoundPolicy';
import { hasPrimaryModifier, isShortcutKey, shouldHandleGlobalShortcut } from '../interactionPolicy';
import { partitionSkippedFiles } from '../notificationPolicy';

function stripFilenameExtension(filename) {
  const value = String(filename || '');
  const index = value.lastIndexOf('.');
  return index > 0 ? value.slice(0, index) : value;
}

function organizerVolumeRenameFile(item, volume, config) {
    const itemKey = encodeURIComponent(String(item.id || item.filepath || item.name || 'item'));
    const volumeKey = encodeURIComponent(String(volume.id || volume.original_path || volume.new_name || 'volume'));
    return {
        path: `organizer://${itemKey}/${volumeKey}`,
        ...organizerOutput(item, volume, config?.target_format),
        renameFolderName: organizerOutputFolderName(item.out_path),
        itemId: item.id,
        volumeId: volume.id,
    };
}

function hydrateOrganizerItem(item) {
  return {
    ...item,
    volumes: (item.volumes || []).map(preserveOrganizerExtractedTitle),
  };
}

function OrganizerTab({ config, t, showToast }) {
  const runtimePlatform = typeof navigator !== 'undefined' ? navigator.platform : '';
  const language = config?.language || config?.lang || 'ko';

  useEffect(() => {
    const timer = window.setTimeout(() => {
      window.dispatchEvent(new CustomEvent('bookmanager:tab-ready', { detail: { tabId: 'organizer' } }));
    }, 0);
    return () => window.clearTimeout(timer);
  }, []);

  const [fileList, setFileList] = useState([]);
  const [expandedItems, setExpandedItems] = useState(new Set());
  const [isWorking, setIsWorking] = useState(false);
  const [statusMessage, setStatusMessage] = useState(t('status_wait'));
  const [progress, setProgress] = useState(0);
  const [lastResult, setLastResult] = useState(null);
  const [taskPhase, setTaskPhase] = useState('idle');
  const [selectedItemId, setSelectedItemId] = useState('');
  const [selectedItemIds, setSelectedItemIds] = useState([]);
  const executeLockRef = useRef(false);
  const tabRootRef = useRef(null);
  const treeBodyRef = useRef(null);
  const volumeSelectionBoxRef = useRef(null);
  const volumeRubberSelectRef = useRef({ active: false, moved: false, startX: 0, startY: 0 });
  const [skippedFiles, setSkippedFiles] = useState([]);
  const [showVolumeRenameDialog, setShowVolumeRenameDialog] = useState(false);
  const [openFolderMenuId, setOpenFolderMenuId] = useState('');
  const [openBatchMenuId, setOpenBatchMenuId] = useState('');
    const [isBatchFolderMenuOpen, setIsBatchFolderMenuOpen] = useState(false);
    const [isBatchFilenameMenuOpen, setIsBatchFilenameMenuOpen] = useState(false);
  const emptyImage = useMemo(
    () => selectRandomResource(DRAG_DROP_IMAGES),
    [],
  );
    const groupedItems = useMemo(() => groupOrganizerItems(fileList, runtimePlatform), [fileList, runtimePlatform]);
    const isAllExpanded = groupedItems.length > 0 && groupedItems.every(group => expandedItems.has(group.id));
  const visibleVolumeRows = useMemo(() => groupedItems.flatMap(group => (
    expandedItems.has(group.id)
      ? group.volumes.map(({ item, volume }) => ({
          ...organizerVolumeRenameFile(item, volume, config),
          item,
          volume,
        }))
      : []
  )), [config, expandedItems, groupedItems]);
    const visibleVolumeIndexByPath = useMemo(() => {
        const indices = new Map();
        visibleVolumeRows.forEach((row, index) => {
            if (!indices.has(row.path)) indices.set(row.path, index);
        });
        return indices;
    }, [visibleVolumeRows]);
  const {
    selectedFiles: selectedVolumePaths,
    activeSelectedPath: activeVolumePath,
    selectFile: selectVolumeRow,
    toggleFile: toggleVolumeRow,
    rangeSelect: rangeSelectVolumeRows,
    clearSelection: clearVolumeSelection,
    selectPaths: selectVolumePaths,
  } = useFileSelection(visibleVolumeRows);
    const selectedVolumePathSet = useMemo(() => new Set(selectedVolumePaths), [selectedVolumePaths]);
  const selectedVolumeRows = useMemo(() => (
    selectedVolumePaths
        .map(path => visibleVolumeRows[visibleVolumeIndexByPath.get(path)])
      .filter(Boolean)
    ), [selectedVolumePaths, visibleVolumeIndexByPath, visibleVolumeRows]);
    const [focusedGroup, setFocusedGroup] = useState('');
    const [showSkipped, setShowSkipped] = useState(false);
    const [conflictTarget, setConflictTarget] = useState(null);
    const checkedRows = useMemo(() => new Set(selectedItemIds), [selectedItemIds]);
    const conflicts = useOrganizerOutputCheck(groupedItems, config?.target_format, runtimePlatform,
        config?.deleteOriginal !== false, isWorking);
    const { view, reveal } = useTaskViewport(treeBodyRef, groupedItems.length, '.org-child-row', {
        rootSelector: '.org-root-row', estimate: 32, revision: visibleVolumeRows.length,
    });
    const layout = useMemo(() => treeGeometry(groupedItems, expandedItems, view.root, view.unit),
        [groupedItems, expandedItems, view.root, view.unit]);
    const tree = treeWindow(layout, view, focusedGroup);
    const goToConflict = () => {
        const current = conflicts.entries.findIndex(entry => entry.volume === selectedVolumeRows[0]?.volume);
        const next = conflicts.entries[(current + 1) % conflicts.entries.length];
        if (!next) return;
        setExpandedItems(previous => new Set(previous).add(next.groupId));
        setConflictTarget(next);
    };

    useLayoutEffect(() => {
        if (!conflictTarget) return;
        const row = layout.byId.get(conflictTarget.groupId);
        const target = visibleVolumeRows.find(item => item.volume === conflictTarget.volume);
        setConflictTarget(null);
        if (!row || !target) return;
        setSelectedItemId('');
        setSelectedItemIds([]);
        selectVolumeRow(target.path, target, visibleVolumeIndexByPath.get(target.path));
        treeBodyRef.current?.focus({ preventScroll: true });
        reveal(row.start + view.root + conflictTarget.index * view.unit, view.unit, view.root);
    }, [conflictTarget, layout, reveal, selectVolumeRow, view.root, view.unit, visibleVolumeIndexByPath, visibleVolumeRows]);

    useLayoutEffect(() => {
        if (!openBatchMenuId && !openFolderMenuId) return undefined;
        const container = treeBodyRef.current;
        const trigger = container?.querySelector('.org-row-menu-button.active');
        const menu = trigger?.parentElement?.querySelector('[role="menu"]');
        if (!trigger || !menu) return undefined;
        const position = () => {
            const body = container.getBoundingClientRect();
            const button = trigger.getBoundingClientRect();
            const below = body.bottom - button.bottom;
            const above = button.top - body.top - view.header;
            const flip = below < menu.scrollHeight + 4 && above > below;
            menu.classList.toggle('opens-above', flip);
            menu.style.maxHeight = Math.max(36, (flip ? above : below) - 4) + 'px';
        };
        position();
        container.addEventListener('scroll', position, { passive: true });
        window.addEventListener('resize', position);
        return () => {
            container.removeEventListener('scroll', position);
            window.removeEventListener('resize', position);
        };
    }, [openBatchMenuId, openFolderMenuId, view.header]);

  const isOrganizerTabVisible = useCallback(() => (
    !tabRootRef.current?.closest?.('[hidden]')
  ), []);

  useEffect(() => {
    const removeProgress = window.electronAPI?.onTaskProgress?.((data) => {
      if (data?.task?.startsWith('organizer:')) {
        setProgress(data.progress ?? 0);
        if (data.message) setStatusMessage(data.message);
      }
    });
    return () => {
      if (typeof removeProgress === 'function') removeProgress();
    };
  }, []);

  useEffect(() => {
    if (!openFolderMenuId && !openBatchMenuId && !isBatchFolderMenuOpen && !isBatchFilenameMenuOpen) return undefined;
    const closeRowMenus = event => {
      if (event.target?.closest?.('.org-row-menu-wrap')) return;
      setOpenFolderMenuId('');
      setOpenBatchMenuId('');
        setIsBatchFolderMenuOpen(false);
        setIsBatchFilenameMenuOpen(false);
    };
    const closeRowMenusOnEscape = event => {
      if (event.key !== 'Escape') return;
      setOpenFolderMenuId('');
      setOpenBatchMenuId('');
        setIsBatchFolderMenuOpen(false);
        setIsBatchFilenameMenuOpen(false);
    };
    document.addEventListener('pointerdown', closeRowMenus);
    document.addEventListener('keydown', closeRowMenusOnEscape);
    return () => {
      document.removeEventListener('pointerdown', closeRowMenus);
      document.removeEventListener('keydown', closeRowMenusOnEscape);
    };
  }, [isBatchFilenameMenuOpen, isBatchFolderMenuOpen, openBatchMenuId, openFolderMenuId]);

  const selectedCount = useMemo(() => fileList.filter(item => item.checked).length, [fileList]);

  useEffect(() => {
    emitToolbarState('organizer', archiveQueueState(fileList, groupedItems.length));
  }, [fileList, groupedItems.length]);

  useEffect(() => {
    emitStatusState('organizer', {
      message: statusMessage,
      progress,
      phase: taskPhase,
      canRun: selectedCount > 0,
      canCancel: taskPhase === 'executing',
    });
  }, [progress, selectedCount, statusMessage, taskPhase]);

  const analyzePaths = useCallback(async (paths, clearBeforeAnalysis) => {
    const cleanPaths = [...new Set((paths || []).filter(Boolean))];
    if (cleanPaths.length === 0) return;

    const finishAnalysis = beginPathAnalysis('organizer', t('msg_loading_list'));
    if (!finishAnalysis) return;
    try {
        clearBeforeAnalysis?.();
        setIsWorking(true);
        setTaskPhase('analyzing');
        setProgress(0);
        setStatusMessage(t('msg_loading_list'));
        setLastResult(null);
        setSkippedFiles([]);

      const result = await window.electronAPI.analyzeOrganizer(cleanPaths, {
        lang: language,
        fastAnalyze: true,
        maxAnalysisThreads: config?.max_threads || 2,
      });
      setFileList(prev => {
        const byPath = new Map(prev.map(item => [item.filepath, hydrateOrganizerItem(item)]));
        for (const item of result.items || []) {
          if (!byPath.has(item.filepath)) byPath.set(item.filepath, hydrateOrganizerItem(item));
        }
        return assignOrganizerSeriesOutputPaths([...byPath.values()], runtimePlatform);
      });
      setExpandedItems(prev => {
        const next = new Set(prev);
        for (const group of groupOrganizerItems(result.items || [], runtimePlatform)) next.add(group.id);
        return next;
      });
      setSkippedFiles(prev => [...new Set([...prev, ...(result.skippedFiles || [])])]);
      if (result.skippedFiles?.length) {
        setStatusMessage(`${t('msg_failed')}: ${result.skippedFiles.join(', ')}`);
        const skipped = partitionSkippedFiles(result.skippedFiles);
        if (skipped.nested.length > 0) {
          await window.electronAPI?.showMessage?.({
            type: 'warning',
            title: t('dlg_warn'),
            message: `${t('msg_nested_archive')}${skipped.nested.join('\n')}`,
            language,
          });
        }
        if (skipped.unsupported.length > 0) {
          await window.electronAPI?.showMessage?.({
            type: 'warning',
            title: t('dlg_warn'),
            message: `${t('msg_failed')}\n${skipped.unsupported.join('\n')}`,
            language,
          });
        }
      } else {
        setStatusMessage(t('msg_done'));
      }
    } catch (error) {
      showToast?.(`${t('msg_failed')}: ${error.message}`);
      setStatusMessage(`${t('msg_failed')}: ${error.message}`);
    } finally {
      setProgress(100);
      setIsWorking(false);
      setTaskPhase('idle');
      finishAnalysis();
    }
  }, [language, runtimePlatform, t]);

  const handleSelectFiles = useCallback(async () => {
    const paths = await window.electronAPI.selectArchives(t('add_file'));
    await analyzePaths(paths);
  }, [analyzePaths, t]);

  const handleSelectFolder = useCallback(async () => {
    const folderPath = await window.electronAPI.selectFolder(t('add_folder'));
    if (folderPath) await analyzePaths([folderPath]);
  }, [analyzePaths, t]);

  useEffect(() => {
    window.dispatchEvent(new CustomEvent('bookmanager:working-state', {
      detail: { tabId: 'organizer', isWorking },
    }));
    return () => window.dispatchEvent(new CustomEvent('bookmanager:working-state', {
      detail: { tabId: 'organizer', isWorking: false },
    }));
  }, [isWorking]);

  const handleToggleExpandAll = () => {
    if (isAllExpanded) {
      setExpandedItems(new Set());
    } else {
      setExpandedItems(new Set(groupedItems.map(item => item.id)));
    }
  };

  const handleToggleExpand = (id) => {
    setExpandedItems(prev => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const updateItem = (id, updater) => {
    const sourceIds = new Set(groupedItems.find(group => group.id === id)?.items.map(item => item.id) || [id]);
    setFileList(prev => prev.map(item => sourceIds.has(item.id) ? updater(item) : item));
  };

  const handleCheck = (id) => {
    const checked = !groupedItems.find(group => group.id === id)?.checked;
    updateItem(id, item => ({ ...item, checked }));
  };

  const handleOutPathChange = (id, outPath) => {
    updateItem(id, item => ({ ...item, out_path: outPath, out_path_user_set: true }));
  };

    const handleCopyOutputFolderName = async outputPath => {
        const folderName = organizerOutputFolderName(outputPath);
        if (!folderName) return;
        try {
            await navigator.clipboard.writeText(folderName);
            showToast?.({ key: 'org_folder_name_copied' });
        } catch {
            showToast?.({ key: 'org_folder_name_copy_failed' });
        }
    };

    const handleSearchOutputFolderName = async outputPath => {
        const folderName = organizerOutputFolderName(outputPath);
        if (!folderName) return;
        try {
            await window.electronAPI.searchEverything(folderName);
        } catch {
            showToast?.({ key: 'org_everything_search_failed' });
        }
    };

  const handleFolderMenuAction = (item, mode) => {
    setOpenFolderMenuId('');
    updateItem(item.id, source => ({
        ...source,
        out_path_user_set: true,
        out_path: mode === 'title' ? titleOutputPath(source, item.seriesTitle)
            : mode === 'filename' ? filenameOutputPath(source)
                : defaultOutputPath(source.filepath),
    }));
  };

  const openFolderRowMenu = useCallback((itemId) => {
    setIsBatchFolderMenuOpen(false);
    setIsBatchFilenameMenuOpen(false);
    setOpenBatchMenuId('');
    setOpenFolderMenuId(itemId);
  }, []);

  const closeFolderRowMenu = useCallback((itemId) => {
    setOpenFolderMenuId(current => current === itemId ? '' : current);
  }, []);

  const openBatchRowMenu = useCallback((itemId) => {
    setIsBatchFolderMenuOpen(false);
    setIsBatchFilenameMenuOpen(false);
    setOpenFolderMenuId('');
    setOpenBatchMenuId(itemId);
  }, []);

  const closeBatchRowMenu = useCallback((itemId) => {
    setOpenBatchMenuId(current => current === itemId ? '' : current);
  }, []);

    const openBatchFolderMenu = () => {
        if (isWorking || fileList.length === 0) return;
        setOpenFolderMenuId('');
        setOpenBatchMenuId('');
        setIsBatchFilenameMenuOpen(false);
        setIsBatchFolderMenuOpen(true);
    };

    const openBatchFilenameMenu = () => {
        if (isWorking || fileList.length === 0) return;
        setOpenFolderMenuId('');
        setOpenBatchMenuId('');
        setIsBatchFolderMenuOpen(false);
        setIsBatchFilenameMenuOpen(true);
    };

    const handleBatchFolderMenuAction = mode => {
        setIsBatchFolderMenuOpen(false);
        setFileList(prev => {
            const seriesTitles = new Map(groupOrganizerItems(prev, runtimePlatform).flatMap(group => (
                group.items.map(item => [item.id, group.seriesTitle])
            )));
            return prev.map(item => item.checked ? {
                ...item,
                out_path_user_set: true,
                out_path: mode === 'title' ? titleOutputPath(item, seriesTitles.get(item.id))
                    : mode === 'filename' ? filenameOutputPath(item)
                        : defaultOutputPath(item.filepath),
            } : item);
        });
    };

    const handleBatchMenuAction = (itemId, action) => {
        setOpenBatchMenuId('');
        setIsBatchFilenameMenuOpen(false);
        setFileList(prev => applyOrganizerFilenameAction(prev, action, {
            groupId: itemId,
            platform: runtimePlatform,
            language,
        }));
    };

    const renderBatchFilenameOptions = itemId => (
        <>
            <button type="button" role="menuitem" onClick={() => handleBatchMenuAction(itemId, 'volume')}>
                {t('org_batch_volume')}
            </button>
            <button type="button" role="menuitem" onClick={() => handleBatchMenuAction(itemId, 'chapter')}>
                {t('org_batch_chapter')}
            </button>
            <button type="button" role="menuitem" onClick={() => handleBatchMenuAction(itemId, 'original')}>
                {t('org_batch_original_name')}
            </button>
            <button type="button" role="menuitem" onClick={() => handleBatchMenuAction(itemId, 'folder')}>
                {t('org_batch_folder_name')}
            </button>
            <button type="button" role="menuitem" onClick={() => handleBatchMenuAction(itemId, 'extracted')}>
                {t('org_batch_extracted_title')}
            </button>
            <button type="button" role="menuitem" onClick={() => handleBatchMenuAction(itemId, 'folder-sequence')}>
                {t('org_batch_folder_sequence')}
            </button>
            <button type="button" role="menuitem" onClick={() => handleBatchMenuAction(itemId, 'folder-sequence-chapter')}>
                {t('org_batch_folder_sequence_chapter')}
            </button>
            <button type="button" role="menuitem" onClick={() => handleBatchMenuAction(itemId, 'folder-sequence-volume')}>
                {t('org_batch_folder_sequence_volume')}
            </button>
        </>
    );

  const handleClear = () => {
    setFileList([]);
    setExpandedItems(new Set());
    setLastResult(null);
    setSelectedItemId('');
    setSelectedItemIds([]);
    clearVolumeSelection();
    setSkippedFiles([]);
    setStatusMessage(t('status_wait'));
    setProgress(0);
  };

  useEffect(() => {
    const handleReset = event => {
      if (event.detail?.tabs?.includes('organizer') && !isWorking) handleClear();
    };
    window.addEventListener('bookmanager:reset-task-tabs', handleReset);
    return () => window.removeEventListener('bookmanager:reset-task-tabs', handleReset);
  }, [isWorking, t]);

  const removeByIds = useCallback((ids) => {
    const requestedIds = new Set((ids || []).filter(Boolean));
    if (requestedIds.size === 0) return;
    clearVolumeSelection();
    setFileList(prev => {
        const previousGroups = groupOrganizerItems(prev, runtimePlatform);
        const targetIds = previousGroups.flatMap(group => (
            group.items.filter(item => requestedIds.has(group.id) || requestedIds.has(item.id)).map(item => item.id)
        ));
        const firstRemovedGroupIndex = previousGroups.findIndex(group => (
            requestedIds.has(group.id) || group.items.some(item => requestedIds.has(item.id))
        ));
      const result = removeOrganizerItems(prev, targetIds);
        const nextGroups = groupOrganizerItems(result.items, runtimePlatform);
        const nextSelectedId = nextGroups.find(group => group.id === previousGroups[firstRemovedGroupIndex]?.id)?.id
            || nextGroups[Math.min(firstRemovedGroupIndex, nextGroups.length - 1)]?.id || '';
      setSelectedItemId(nextSelectedId);
      setSelectedItemIds(nextSelectedId ? [nextSelectedId] : []);
      setExpandedItems(current => {
        const remainingIds = new Set(nextGroups.map(group => group.id));
        return new Set([...current].filter(id => remainingIds.has(id)));
      });
      return result.items;
    });
  }, [clearVolumeSelection, runtimePlatform]);

  const handleRemoveChecked = useCallback(() => {
    removeByIds(fileList.filter(item => item.checked).map(item => item.id));
  }, [fileList, removeByIds]);

  const handleRemoveHighlighted = useCallback(() => {
    if (selectedVolumePaths.length > 0) return;
    const targetIds = selectedItemIds.length > 0 ? selectedItemIds : [selectedItemId].filter(Boolean);
    removeByIds(targetIds);
  }, [removeByIds, selectedItemId, selectedItemIds, selectedVolumePaths.length]);

  const handleSelectItemRow = useCallback((itemId) => {
    treeBodyRef.current?.focus({ preventScroll: true });
    setSelectedItemId(itemId);
    setSelectedItemIds([itemId]);
    clearVolumeSelection();
  }, [clearVolumeSelection]);

  const handleToggleItemRow = useCallback((itemId) => {
    treeBodyRef.current?.focus({ preventScroll: true });
    clearVolumeSelection();
    setSelectedItemIds(prev => {
      const exists = prev.includes(itemId);
      const next = exists ? prev.filter(id => id !== itemId) : [...prev, itemId];
      setSelectedItemId(exists ? (next[next.length - 1] || '') : itemId);
      return next;
    });
  }, [clearVolumeSelection]);

  const handleSelectAllItemRows = useCallback(() => {
    const itemIds = groupedItems.map(item => item.id);
    treeBodyRef.current?.focus({ preventScroll: true });
    setSelectedItemId(itemIds[itemIds.length - 1] || '');
    setSelectedItemIds(itemIds);
    clearVolumeSelection();
  }, [clearVolumeSelection, groupedItems]);

  const selectItemAtIndex = useCallback((index) => {
    if (groupedItems.length === 0) return false;
    const clampedIndex = Math.max(0, Math.min(index, groupedItems.length - 1));
    const itemId = groupedItems[clampedIndex]?.id;
    if (!itemId) return false;
    handleSelectItemRow(itemId);
    reveal(layout.rows[clampedIndex].start, view.root);
    return true;
  }, [groupedItems, handleSelectItemRow, layout, reveal, view.root]);

  const moveItemSelection = useCallback((direction) => {
    const currentIndex = selectedItemId
      ? groupedItems.findIndex(item => item.id === selectedItemId)
      : -1;
    const moved = selectItemAtIndex(currentIndex + direction);
    return moved;
  }, [groupedItems, selectItemAtIndex, selectedItemId]);

  const selectEdgeItem = useCallback((edge) => {
    const moved = selectItemAtIndex(edge === 'end' ? groupedItems.length - 1 : 0);
    return moved;
  }, [groupedItems.length, selectItemAtIndex]);

  const setSelectedItemsExpanded = useCallback((expanded) => {
    const targetIds = selectedItemIds.length > 0 ? selectedItemIds : [selectedItemId].filter(Boolean);
    if (targetIds.length === 0) return false;
    setExpandedItems(prev => {
      const next = new Set(prev);
      targetIds.forEach(id => {
        if (expanded) next.add(id);
        else next.delete(id);
      });
      return next;
    });
    return true;
  }, [selectedItemId, selectedItemIds]);

  const handleRootRowMouseDown = useCallback((itemId, event) => {
    if (event.button !== 0) return;
    if (event.target.closest('input, button, textarea, select, a')) return;
    treeBodyRef.current?.focus({ preventScroll: true });
  }, []);

  const handleRootRowClick = useCallback((itemId, event) => {
    if (event.target.closest('input, button, textarea, select, a')) return;
    if (hasPrimaryModifier(event, runtimePlatform)) {
      handleToggleItemRow(itemId);
      return;
    }
    handleSelectItemRow(itemId);
  }, [handleSelectItemRow, handleToggleItemRow, runtimePlatform]);

  const handleToggleAllChecked = useCallback(() => {
    setFileList(prev => {
      const allChecked = prev.length > 0 && prev.every(item => item.checked);
      return prev.map(item => ({ ...item, checked: !allChecked }));
    });
  }, []);

  const handleExecute = async () => {
    if (executeLockRef.current) return;
    if (selectedCount === 0) {
      setStatusMessage(t('msg_no_targets'));
      await window.electronAPI?.showMessage?.({
        type: 'warning',
        title: t('dlg_warn'),
        message: t('msg_no_targets'),
        language,
      });
      return;
    }

    executeLockRef.current = true;
    setIsWorking(true);
    setTaskPhase('executing');
    setProgress(0);
    setLastResult(null);
    setStatusMessage(t('msg_processing_overlay'));

    try {
      window.dispatchEvent(new CustomEvent('bookmanager:reset-task-tabs', {
        detail: { tabs: ['renamer', 'metadata'] },
      }));
      const result = await window.electronAPI.executeOrganizer(fileList, {
        lang: language,
        target_format: config?.target_format || 'none',
        backup_on: config?.backup_on || false,
        flatten_folders: config?.flatten_folders || false,
        webp_conversion: config?.webp_conversion || false,
        img_quality: config?.img_quality ?? config?.jpg_quality ?? 100,
        max_threads: config?.max_threads || 1,
      });
      const createdFiles = await filterExistingResultPaths(
        result.createdFiles,
        filePath => window.electronAPI?.exists?.(filePath),
      );
        const sourcePaths = fileList.filter(item => item.checked !== false).map(item => item.filepath);
        setLastResult({ ...result, createdFiles, sourcePaths });
      if (result.cancelled) {
        setStatusMessage(t('msg_cancelled'));
        return;
      }
      const success = result.stats?.success?.length || 0;
      const errors = result.stats?.error?.length || 0;
      const skip = result.stats?.skip?.length || 0;
      const completed = success + skip + errors;
      const message = t('msg_job_done', [success, skip, errors]);
      setStatusMessage(message);
      showToast?.(message);
      if (shouldPlayCompletionSound(config, completed, result.cancelled)) {
        window.electronAPI?.playSound?.(config?.completion_sound || 'Default.wav');
      }
    } catch (error) {
      await window.electronAPI?.showMessage?.({
        type: 'error',
        title: t('dlg_err'),
        message: `${t('msg_failed')}:\n${error.message}`,
        language,
      });
    } finally {
      executeLockRef.current = false;
      setProgress(0);
      setStatusMessage(t('status_wait'));
      setIsWorking(false);
      setTaskPhase('idle');
    }
  };

  const handleCancel = useCallback(async () => {
    if (taskPhase !== 'executing') return;
    setTaskPhase('cancelling');
    setStatusMessage(t('cancel_wait'));
    await window.electronAPI?.stopTask?.('organizer');
  }, [taskPhase, t]);

  const handleVolumeRowSelect = useCallback((row, event, index) => {
    if (!row?.path) return;
    setSelectedItemId('');
    setSelectedItemIds([]);
    if (event?.shiftKey) rangeSelectVolumeRows(row.path, row, index);
    else if (hasPrimaryModifier(event, runtimePlatform)) toggleVolumeRow(row.path, row, index);
    else selectVolumeRow(row.path, row, index);
  }, [rangeSelectVolumeRows, runtimePlatform, selectVolumeRow, toggleVolumeRow]);

  const getVolumeRubberContainer = useCallback(() => treeBodyRef.current, []);
  const volumeRubberSelection = useRafRubberSelection({
    getContainer: getVolumeRubberContainer,
    stateRef: volumeRubberSelectRef,
    itemSelector: '[data-volume-path]',
    itemPath: element => element.dataset.volumePath,
    selectionBoxRef: volumeSelectionBoxRef,
    onSelectPaths: selectVolumePaths,
  });

  const handleVolumeRowMouseDown = useCallback((row, event, index) => {
    if (event.button !== 0) return;
    treeBodyRef.current?.focus({ preventScroll: true });
    volumeRubberSelection.begin();
    volumeRubberSelectRef.current = {
      active: true,
      moved: false,
      startX: event.clientX,
      startY: event.clientY,
    };
    if (isPlainPrimaryClick(event)) {
      applyImmediateSingleSelection(treeBodyRef.current, event.currentTarget, '[data-volume-path]');
    }
    handleVolumeRowSelect(row, event, index);
  }, [handleVolumeRowSelect, volumeRubberSelection]);

  const startVolumeRubberSelection = useCallback((event) => {
    if (event.button !== 0) return;
    if (event.target.closest('input, button, textarea, select, a')) return;
    if (event.target.closest('.org-tree-row')) return;
    if (event.target.closest('.org-tree-header')) return;
    treeBodyRef.current?.focus({ preventScroll: true });
    setSelectedItemId('');
    setSelectedItemIds([]);
    clearVolumeSelection();
    volumeRubberSelection.begin();
    volumeRubberSelectRef.current = {
      active: true,
      moved: false,
      startX: event.clientX,
      startY: event.clientY,
    };
  }, [clearVolumeSelection, volumeRubberSelection]);

  const stopVolumeRubberSelection = useCallback(() => {
    volumeRubberSelection.commit();
    volumeRubberSelectRef.current = { active: false, moved: false, startX: 0, startY: 0 };
  }, [volumeRubberSelection]);

  const executeVolumeMultiRename = useCallback(async rows => {
    const renameRows = rows.filter(row => row.status === 'ok' && row.oldName !== row.newName);
    if (renameRows.length === 0) return { success: false, successCount: 0, errors: [] };
    const rowByPath = new Map(renameRows.map(row => [row.path, row]));
    setFileList(prev => prev.map(item => ({
      ...item,
      volumes: (item.volumes || []).map(volume => {
        const renameFile = organizerVolumeRenameFile(item, volume, config);
        const row = rowByPath.get(renameFile.path);
        if (!row) return volume;
        const preserved = preserveOrganizerExtractedTitle(volume);
        const safeName = sanitizeOrganizerName(stripFilenameExtension(row.newName));
        return safeName ? { ...preserved, new_name: safeName } : preserved;
      }),
    })));
    clearVolumeSelection();
    showToast?.(t('msg_multi_rename_done', [renameRows.length]));
    return { success: true, successCount: renameRows.length, errors: [] };
  }, [clearVolumeSelection, config, showToast, t]);

  const handleContinueToRenamer = useCallback((paths = []) => {
    if (paths.length === 0 || lastResult?.cancelled) return;
    setLastResult(null);
    window.dispatchEvent(new CustomEvent('bookmanager:navigate', {
      detail: { tabId: 'renamer', paths },
    }));
  }, [lastResult]);

  useEffect(() => {
    const handleAppAction = (event) => {
      if (event.detail?.activeTab !== 'organizer') return;
      const action = event.detail?.action;
      if (action === 'cancel-current') {
        handleCancel();
        return;
      }
      if (isWorking) return;
      if (action === 'add-folder') handleSelectFolder();
      else if (action === 'add-file') handleSelectFiles();
      else if (action === 'drop-paths' || action === 'load-paths') {
            const paths = event.detail?.paths;
            if (!paths?.length) return;
            const replace = action === 'drop-paths' && event.detail?.dropMode === 'replace';
            analyzePaths(paths, replace ? handleClear : undefined);
        }
      else if (action === 'run-current') handleExecute();
      else if (action === 'remove-selected') handleRemoveChecked();
      else if (action === 'clear-all') handleClear();
      else if (action === 'toggle-all') handleToggleAllChecked();
    };

    window.addEventListener('bookmanager:action', handleAppAction);
    return () => window.removeEventListener('bookmanager:action', handleAppAction);
  }, [analyzePaths, handleCancel, handleExecute, handleRemoveChecked, handleSelectFiles, handleSelectFolder, handleToggleAllChecked, isWorking]);

  const handleOrganizerKeyDown = useCallback((event) => {
    if (isWorking || showVolumeRenameDialog) return false;
    if (document.querySelector('.ui-command-layer, .ui-palette-menu, .workspace-language-menu[data-menu-state="open"], .result-log-overlay, .app-container[data-suspended]')) return false;
    if (!shouldHandleGlobalShortcut(event)) return false;
    if (event.target?.closest?.('.org-row-menu-wrap, button, input, select, textarea')) return false;
    if (hasPrimaryModifier(event, runtimePlatform) && isShortcutKey(event, 'a')) {
      event.preventDefault();
      handleSelectAllItemRows();
      return true;
    }
    if (!event.ctrlKey && !event.metaKey && !event.altKey && (event.key === 'ArrowUp' || event.key === 'ArrowDown')) {
      event.preventDefault();
      moveItemSelection(event.key === 'ArrowUp' ? -1 : 1);
      return true;
    }
    if (!event.ctrlKey && !event.metaKey && !event.altKey && (event.key === 'ArrowLeft' || event.key === 'ArrowRight')) {
      if (!setSelectedItemsExpanded(event.key === 'ArrowRight')) return false;
      event.preventDefault();
      return true;
    }
    if (!event.ctrlKey && !event.metaKey && !event.altKey && (event.key === 'Home' || event.key === 'End')) {
      event.preventDefault();
      selectEdgeItem(event.key === 'End' ? 'end' : 'start');
      return true;
    }
    if (event.key === 'Delete' || event.key === 'Backspace') {
      event.preventDefault();
      handleRemoveHighlighted();
      return true;
    }
    if (event.shiftKey && isShortcutKey(event, 'r') && selectedVolumeRows.length > 0) {
      event.preventDefault();
      setShowVolumeRenameDialog(true);
      return true;
    }
    return false;
  }, [handleRemoveHighlighted, handleSelectAllItemRows, isWorking, moveItemSelection, runtimePlatform, selectEdgeItem, selectedVolumeRows.length, setSelectedItemsExpanded, showVolumeRenameDialog]);

  const handleTreeBodyKeyDown = useCallback((event) => {
    if (handleOrganizerKeyDown(event)) event.stopPropagation();
  }, [handleOrganizerKeyDown]);

  useEffect(() => {
    const handleKeyDown = event => {
      if (!isOrganizerTabVisible()) return;
      handleOrganizerKeyDown(event);
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => {
      window.removeEventListener('keydown', handleKeyDown);
    };
  }, [handleOrganizerKeyDown, isOrganizerTabVisible]);

  return (
    <div className="organizer-tab" ref={tabRootRef}>
      <div className="org-local-toolbar">
        <button className="org-btn" title={t('org_expand_collapse_all')} aria-expanded={isAllExpanded} onClick={handleToggleExpandAll} disabled={fileList.length === 0}>
            <UiIcon name="ListTree" size={15} />
            {t(isAllExpanded ? 'workspace.closeTree' : 'workspace.expandTree')}
        </button>
        <div
            className="org-row-menu-wrap org-batch-folder-menu-wrap"
            onMouseEnter={openBatchFolderMenu}
            onMouseLeave={() => setIsBatchFolderMenuOpen(false)}
            onFocus={openBatchFolderMenu}
            onBlur={event => {
                if (!event.currentTarget.contains(event.relatedTarget)) setIsBatchFolderMenuOpen(false);
            }}
        >
            <button
                type="button"
                className={`org-btn org-batch-folder-menu-button ${isBatchFolderMenuOpen ? 'active' : ''}`}
                aria-haspopup="menu"
                aria-expanded={isBatchFolderMenuOpen}
                disabled={isWorking || fileList.length === 0}
                onClick={openBatchFolderMenu}
            >
                <UiIcon name="Folder" size={15} /> {t('org_batch_folder_menu')} <FaIcon name="angleDown" size={9} />
            </button>
            <MenuSurface open={isBatchFolderMenuOpen} className="org-row-menu org-batch-folder-menu" role="menu">
                {isBatchFolderMenuOpen && <>
                    <button type="button" role="menuitem" onClick={() => handleBatchFolderMenuAction('default')}>
                        {t('org_default_path')}
                    </button>
                    <button type="button" role="menuitem" onClick={() => handleBatchFolderMenuAction('title')}>
                        {t('org_title_path')}
                    </button>
                    <button type="button" role="menuitem" onClick={() => handleBatchFolderMenuAction('filename')}>
                        {t('org_filename_path')}
                    </button>
                </>}
            </MenuSurface>
        </div>
        <div
            className="org-row-menu-wrap org-batch-filename-menu-wrap"
            onMouseEnter={openBatchFilenameMenu}
            onMouseLeave={() => setIsBatchFilenameMenuOpen(false)}
            onFocus={openBatchFilenameMenu}
            onBlur={event => {
                if (!event.currentTarget.contains(event.relatedTarget)) setIsBatchFilenameMenuOpen(false);
            }}
        >
            <button
                type="button"
                className={`org-btn org-batch-filename-menu-button ${isBatchFilenameMenuOpen ? 'active' : ''}`}
                aria-haspopup="menu"
                aria-expanded={isBatchFilenameMenuOpen}
                disabled={isWorking || fileList.length === 0}
                onClick={openBatchFilenameMenu}
            >
                <UiIcon name="FilePenLine" size={15} /> {t('org_batch_filename_menu')} <FaIcon name="angleDown" size={9} />
            </button>
            <MenuSurface open={isBatchFilenameMenuOpen} className="org-row-menu org-batch-filename-menu" role="menu">
                {isBatchFilenameMenuOpen && renderBatchFilenameOptions()}
            </MenuSurface>
        </div>
        <button className="org-btn" onClick={() => setShowVolumeRenameDialog(true)} disabled={isWorking || selectedVolumeRows.length === 0}>
            <UiIcon name="FilePenLine" size={15} /> {t('tf_menu_rename_multi')}
            {selectedVolumeRows.length > 0 && <span className="queue-count">{selectedVolumeRows.length}</span>}
        </button>
        <div className="org-toolbar-spacer" />
        {conflicts.failed && <span className="org-warning">{t('workspace.pathCheckFailed')}</span>}
        {conflicts.entries.length > 0 && (
            <button className="org-warning" type="button" onClick={goToConflict} data-tooltip={t('workspace.conflictHint')}>
                <UiIcon name="AlertTriangle" size={14} /> {t('workspace.conflictCount', [conflicts.entries.length])}
            </button>
        )}
        {skippedFiles.length > 0 && (
            <button type="button" className="org-warning" aria-expanded={showSkipped} aria-controls="org-skipped"
                onClick={() => setShowSkipped(previous => !previous)}>
                <UiIcon name="AlertCircle" size={14} /> {t('workspace.skippedAnalysis', [skippedFiles.length])}
            </button>
        )}
        <span className="org-summary">{t('org_group_summary', { groups: groupedItems.length, files: fileList.length })}</span>
      </div>

      <div className="org-content-area">
        {fileList.length === 0 ? (
          <div className="org-empty-state">
            <ArchiveEmpty image={emptyImage} title={t('tab1')} t={t}
                onFolder={handleSelectFolder} onFiles={handleSelectFiles} />
          </div>
        ) : (
          <div className="org-tree-container">
            <div
              ref={treeBodyRef}
              className="org-tree-body"
              tabIndex={0}
              onKeyDown={handleTreeBodyKeyDown}
              onMouseDown={startVolumeRubberSelection}
              onMouseMove={volumeRubberSelection.update}
              onMouseLeave={() => {
                stopVolumeRubberSelection();
              }}
              onMouseUp={() => {
                stopVolumeRubberSelection();
              }}
            >
              <div className="org-tree-header">
                <div className="org-col-name">{t('col_org_name')}</div>
                <div className="org-col-path">{t('col_org_path')}</div>
                <div className="org-col-count">{t('col_org_count')}</div>
                <div className="org-col-size">{t('col_org_size')}</div>
                <div className="org-col-actions">{t('btn_remove')}</div>
              </div>

              {tree.entries.map(({ item, gap, start, end, before, after }) => (
                <div key={item.id} className={`org-tree-item-group ${checkedRows.has(item.id) ? 'selected' : ''} ${selectedItemId === item.id ? 'active-selection' : ''}`}
                    style={{ marginTop: gap }}
                    onFocus={() => setFocusedGroup(item.id)}
                    onBlur={event => {
                        if (!event.currentTarget.contains(event.relatedTarget)) setFocusedGroup('');
                    }}>
                  <div
                    className="org-tree-row org-root-row"
                    onMouseDown={event => handleRootRowMouseDown(item.id, event)}
                    onClick={event => handleRootRowClick(item.id, event)}
                  >
                    <div
                      className="org-col-name"
                      title={item.directoryPath}
                      role="button"
                      tabIndex={0}
                      aria-expanded={expandedItems.has(item.id)}
                      onClick={event => {
                        if (hasPrimaryModifier(event, runtimePlatform)) return;
                        handleToggleExpand(item.id);
                      }}
                      onKeyDown={event => {
                        if (event.currentTarget === event.target && (event.key === 'Enter' || event.key === ' ')) {
                          event.preventDefault();
                          handleToggleExpand(item.id);
                        }
                      }}
                    >
                      <span className="org-expand-icon"><UiIcon name={expandedItems.has(item.id) ? 'ChevronDown' : 'ChevronRight'} size={14} /></span>
                      <input
                        type="checkbox"
                        checked={item.checked}
                        ref={element => { if (element) element.indeterminate = item.partiallyChecked; }}
                        aria-label={item.name}
                        onChange={() => handleCheck(item.id)}
                        onClick={(event) => event.stopPropagation()}
                      />
                      <span className="org-icon"><UiIcon name="Folder" size={17} /></span>
                      <span className="org-name-text">
                        <span className="org-title">{item.name}</span>
                        <span className="org-original-name">{item.items.map(sourceItem => sourceItem.name).join(', ')}</span>
                      </span>
                    </div>
                    <div className="org-col-path org-path-widget">
                      <input
                        type="text"
                        className="org-path-input"
                        aria-label={item.name + ' · ' + t('col_org_path')}
                        value={item.out_path || ''}
                        placeholder={item.mixedOutPaths ? t('org_mixed_output_paths') : ''}
                        onChange={(event) => handleOutPathChange(item.id, event.target.value)}
                        onClick={event => event.stopPropagation()}
                      />
                      <div
                        className="org-row-menu-wrap org-folder-menu-wrap"
                        onMouseEnter={() => openFolderRowMenu(item.id)}
                        onMouseLeave={() => closeFolderRowMenu(item.id)}
                        onFocus={() => openFolderRowMenu(item.id)}
                        onClick={event => event.stopPropagation()}
                      >
                        <button
                          type="button"
                          className={`org-row-menu-button org-folder-menu-button ${openFolderMenuId === item.id ? 'active' : ''}`}
                          aria-haspopup="menu"
                          aria-expanded={openFolderMenuId === item.id}
                          onClick={event => {
                            event.preventDefault();
                            event.stopPropagation();
                          }}
                        >
                          {t('org_folder_menu')} <FaIcon name="angleDown" size={9} />
                        </button>
                          <MenuSurface open={openFolderMenuId === item.id} className="org-row-menu org-folder-menu" role="menu">
                            {openFolderMenuId === item.id && <>
                            <button type="button" role="menuitem" onClick={() => handleFolderMenuAction(item, 'default')}>
                              {t('org_default_path')}
                            </button>
                            <button type="button" role="menuitem" onClick={() => handleFolderMenuAction(item, 'title')}>
                              {t('org_title_path')}
                            </button>
                            <button type="button" role="menuitem" onClick={() => handleFolderMenuAction(item, 'filename')}>
                              {t('org_filename_path')}
                            </button>
                            </>}
                          </MenuSurface>
                      </div>
                      <div
                        className="org-row-menu-wrap org-batch-menu-wrap"
                        onMouseEnter={() => openBatchRowMenu(item.id)}
                        onMouseLeave={() => closeBatchRowMenu(item.id)}
                        onFocus={() => openBatchRowMenu(item.id)}
                        onClick={event => event.stopPropagation()}
                      >
                        <button
                          type="button"
                          className={`org-row-menu-button org-batch-menu-button ${openBatchMenuId === item.id ? 'active' : ''}`}
                          aria-haspopup="menu"
                          aria-expanded={openBatchMenuId === item.id}
                          onClick={event => {
                            event.preventDefault();
                            event.stopPropagation();
                          }}
                        >
                          {t('org_batch_menu')} <FaIcon name="angleDown" size={9} />
                        </button>
                          <MenuSurface open={openBatchMenuId === item.id} className="org-row-menu org-batch-menu" role="menu">
                            {openBatchMenuId === item.id && renderBatchFilenameOptions(item.id)}
                          </MenuSurface>
                      </div>
                        <button
                            type="button"
                            className="org-path-action-button org-copy-folder-button"
                            title={t('org_copy_folder_name')}
                            aria-label={t('org_copy_folder_name')}
                            disabled={isWorking || !organizerOutputFolderName(item.out_path)}
                            onClick={event => {
                                event.stopPropagation();
                                handleCopyOutputFolderName(item.out_path);
                            }}
                        >
                            <UiIcon name="Copy" size={15} />
                        </button>
                        <button
                            type="button"
                            className="org-path-action-button org-search-folder-button"
                            title={t('org_search_folder_everything')}
                            aria-label={t('org_search_folder_everything')}
                            disabled={isWorking || !organizerOutputFolderName(item.out_path)}
                            onClick={event => {
                                event.stopPropagation();
                                handleSearchOutputFolderName(item.out_path);
                            }}
                        >
                            <UiIcon name="Search" size={15} />
                        </button>
                    </div>
                    <div className="org-col-count">{item.volumes?.length || 0}</div>
                    <div className="org-col-size">{Number(item.size_mb || 0).toFixed(1)} MB</div>
                    <div className="org-col-actions">
                      <button
                        type="button"
                        className="org-delete-row-btn"
                        title={t('btn_remove')}
                        aria-label={`${item.name || item.clean_title || ''} ${t('btn_remove')}`.trim()}
                        onClick={event => {
                          event.stopPropagation();
                          removeByIds([item.id]);
                        }}
                      >
                        <UiIcon name="Trash2" size={15} />
                      </button>
                    </div>
                  </div>

                  {before > 0 && <div aria-hidden="true" style={{ height: before }} />}
                  {item.volumes.slice(start, end).map(({ item: sourceItem, volume }) => {
                    const volumeRow = organizerVolumeRenameFile(sourceItem, volume, config);
                    const volumeIndex = visibleVolumeIndexByPath.get(volumeRow.path) ?? -1;
                    const isVolumeSelected = selectedVolumePathSet.has(volumeRow.path);
                    return (
                    <div
                      key={volumeRow.path}
                      className={`org-tree-row org-child-row ${isVolumeSelected ? 'selected' : ''} ${activeVolumePath === volumeRow.path ? 'active-selection' : ''}`}
                      data-volume-path={volumeRow.path}
                      onMouseDown={event => handleVolumeRowMouseDown(volumeRow, event, volumeIndex)}
                    >
                      <div className="org-col-name org-child-name">
                        <span className="org-indent" aria-hidden="true" />
                        <span className="org-icon"><UiIcon name="FileArchive" size={14} /></span>
                        <span className="org-volume-name" title={volumeRow.displayPath}>{volumeRow.name}</span>
                        <span className="org-original-name" title={sourceItem.filepath}>
                            {volume.original_basename && volume.original_basename !== 'Root_Files' ? volume.original_basename : sourceItem.name}
                        </span>
                        {conflicts.volumes.has(volume) && (
                            <span className="org-warning" title={t('workspace.conflictHint')}><UiIcon name="AlertTriangle" size={14} /></span>
                        )}
                        {volume.spinoff_folder && <span className="org-spinoff">SPINOFF</span>}
                      </div>
                    </div>
                    );
                  })}
                  {after > 0 && <div aria-hidden="true" style={{ height: after }} />}
                </div>
              ))}
                {tree.tail > 0 && <div aria-hidden="true" style={{ height: tree.tail }} />}
                <div
                  ref={volumeSelectionBoxRef}
                  className="org-drag-selection-box"
                  style={{ display: 'none' }}
                />
            </div>
          </div>
        )}
      </div>

      <div className="org-bottom-info">
          <span>{selectedVolumeRows.length
              ? t('workspace.selectedVolumes', [selectedVolumeRows.length])
              : t('workspace.selectedGroups', [selectedItemIds.length])}</span>
          <span>{t('workspace.treeKeys')}</span>
          <span><UiIcon name="Keyboard" size={14} />{t('workspace.volumeKeys')}</span>
      </div>
      {skippedFiles.length > 0 && showSkipped && (
          <div id="org-skipped" className="org-result-errors" tabIndex={0}>
              {skippedFiles.map(file => <div key={file}>{file}</div>)}
          </div>
      )}
      {showVolumeRenameDialog && (
        <MultiRenameDialog
            organizer
          files={selectedVolumeRows}
          exists={async () => false}
          onExecute={executeVolumeMultiRename}
          onClose={() => setShowVolumeRenameDialog(false)}
          t={t}
        />
      )}
      {lastResult && (
        <ResultLogDialog
          result={lastResult}
          outputPaths={lastResult.createdFiles}
          continueLabelKey="btn_continue_tab2"
          onClose={() => setLastResult(null)}
          verifyOutput={window.electronAPI?.exists}
          onContinue={handleContinueToRenamer}
          t={t}
        />
      )}
    </div>
  );
}

export { OrganizerTab };
export default OrganizerTab;
