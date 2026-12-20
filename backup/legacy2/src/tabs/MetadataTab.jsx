import { useGuideGuard } from '../hooks/useGuideGuard';
import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { CoverArtwork } from '../components/CoverArtwork';
import { SmoothCoverImage } from '../components/SmoothCoverImage';
import { CoverPreviewDialog } from '../components/folder/CoverPreviewDialog';
import { AudiobookMetadataEditor } from '../components/metadata/AudiobookMetadataEditor';
import { BookMetadataEditor } from '../components/metadata/BookMetadataEditor';
import { ComicMetadataEditor } from '../components/metadata/ComicMetadataEditor';
import { PdfMetadataEditor } from '../components/metadata/PdfMetadataEditor';
import { MetadataSearchSettingsDialog } from '../components/metadata/MetadataSearchSettingsDialog';
import { TagInput, splitTagValues, joinTagValues } from '../components/metadata/MetadataTagInput';
import { ResultLogDialog } from '../components/ResultLogDialog';
import { createToolbarState, emitToolbarState } from '../toolbarState';
import { beginPathAnalysis, emitStatusState } from '../statusState';
import {
    adjacentSelectionAfterRemoval,
    applyBatchMetadataFields,
    applyCombinedGenreTagsValue,
    applyInferredMetadataField,
    applySeriesAutoMetadata,
    buildLatestMetadataBatch,
    buildMetadataSeriesGroupOptions,
    clampMetadataNumber,
    cleanMetadataSummary,
    combinedGenreTagsValue,
    formatMetadataModifiedDate,
    inferMetadataFromArchiveName,
    isDecimalMetadataField,
    normalizeMetadataAutoNumber,
    normalizeMetadataDecimal,
    splitCombinedGenreTags,
    stepMetadataSequence,
} from '../metadataPolicy';
import { splitMetadataFileDisplayName } from '../metadataFilename';
import { formatQueueCount } from '../archiveWorkspace';
import { metadataDraftChanged, metadataQueueAddition, retainMetadataDrafts, savedMetadataTargets } from '../metadataQueue';
import { useTaskViewport } from '../hooks/useTaskViewport';
import { treeGeometry, treeWindow } from '../taskListWindow';
import { UiIcon } from '../components/UiIcon';
import { ArchiveEmpty } from '../components/ArchiveEmpty';
import '../styles/MetadataTab.css';
import '../styles/MetadataWorkspace.css';
import { DRAG_DROP_IMAGES, selectRandomResource } from '../resourcePolicy';
import { shouldPlayCompletionSound } from '../completionSoundPolicy';
import { isMotionReduced, subscribeMotionPreference } from '../motionPolicy';
import {
  hasPrimaryModifier as hasPlatformPrimaryModifier,
  isTextEntryTarget,
} from '../interactionPolicy';
import { partitionSkippedFiles } from '../notificationPolicy';
import {
  ALL_METADATA_API_SOURCES,
    UNIFIED_METADATA_API_SOURCE,
  apiSourceHasRequiredKey,
    metadataSearchSourcesForBookType,
    metadataSearchQueryForItem,
  metadataFromApiResult,
  preferredMetadataApiSource,
} from '../metadataApiPolicy';
import { metadataSearchResultKey, searchMetadata } from '../metadataSearch';
import {
    filterMetadataSearchResults,
    isMetadataSearchTagExcluded,
    metadataSearchResultTags,
    metadataSearchSettingType,
    metadataWithoutExcludedSearchTags,
    normalizeMetadataSearchSettings,
    toggleMetadataSearchExcludedTag,
} from '../metadataSearchSettings';
import { comicVineSearchThumbnail, createComicVineSearchEnricher, mergeComicVineSearchEnrichment } from '../comicVineSearchEnrichment';
import {
  AUDIOBOOK_BASIC_FIELDS,
  AUDIOBOOK_CREATOR_FIELDS,
  AUDIOBOOK_META_FIELD_IDS,
  AUDIOBOOK_META_FIELDS,
  AUDIOBOOK_SAVE_FIELD_IDS,
  AUDIOBOOK_SEARCHABLE_SELECT_FIELDS,
  AUDIOBOOK_SECTION_TABS,
  AUDIOBOOK_TRACK_FIELDS,
} from '../metadata/audiobookMetadataFields';
import {
  BOOK_BASIC_FIELDS,
  BOOK_CREATOR_FIELDS,
  BOOK_META_FIELD_IDS,
  BOOK_META_FIELDS,
  BOOK_OTHER_FIELDS,
  BOOK_PUBLISHER_FIELDS,
  BOOK_SEARCHABLE_SELECT_FIELDS,
  BOOK_SECTION_TABS,
    TXT_BASIC_FIELDS,
    TXT_META_FIELDS,
    TXT_META_FIELD_IDS,
} from '../metadata/bookMetadataFields';
import {
  PDF_BASIC_FIELDS,
  PDF_DOCUMENT_FIELDS,
  PDF_META_FIELD_IDS,
  PDF_META_FIELDS,
  PDF_PUBLISHER_FIELDS,
  PDF_RIGHTS_FIELDS,
  PDF_SEARCHABLE_SELECT_FIELDS,
  PDF_SECTION_TABS,
} from '../metadata/pdfMetadataFields';
import {
  BASIC_FIELDS,
  CREATOR_FIELDS,
  META_FIELD_IDS,
  META_FIELDS,
  OTHER_FIELDS,
  PUBLISHER_FIELDS,
    TAG_FIELDS,
  SEARCHABLE_SELECT_FIELDS,
  SECTION_TABS,
} from '../metadata/comicMetadataFields';
import { resolveBookType } from '../metadata/metadataTypes';
import { applyComicTagCleanupToMetadata, applyComicTagAdditionToMetadata } from '../features/fileTools/comicTagCleanup/targets.js';
import {
  normalizeMetadataFilePath,
  successfulAudioCoverTargets,
} from '../audiobookCoverPolicy';
import {
    applySuccessfulTxtMetadataSave,
    applyTxtSeriesCover,
    isTxtMetadataItem,
    resetTxtMetadataDraft,
    shouldAutoUseTxtSearchCover,
    successfulTxtMetadataTargets,
    txtMetadataCoverForSeries,
    withTxtCoverChange,
} from '../txtMetadataPolicy';

const DEFAULT_GENRE_OPTIONS = [
  '액션', '모험', '코미디', '드라마', '판타지',
  'SF', '미스터리', '공포', '스릴러', '심리',
  '로맨스', '일상', '학원', '스포츠', '역사',
  '군사', '범죄', '추리', '초자연', '마법',
  '이세계', '포스트 아포칼립스', '사이버펑크', '메카', '무협',
  '사무라이', '닌자', '요리', '의료', '음악',
  '게임', '도박', '생존', '비극', '패러디',
];

const DEFAULT_TAG_OPTIONS = [
  '복수', '토너먼트', '퀘스트', '여행', '수사',
  '변치 작전', '생존', '시간 여행', '타임 루프', '평행세계',
  '환생', '회귀', '빙의', '안티히어로', '악역 주인공',
  '천재 주인공', '먼치킨', '약자 성장형', '선택받은 자', '스승',
  '라이벌', '팀워크', '의형제', '가족', '마법 체계',
  '길드', '던전', '아카데미', '왕국', '제국',
  '수련', '무림', '멸망 세계', '사이보그', '우주 여행',
  '우정', '배신', '삼각관계', '짝사랑',
];

const METADATA_COVER_CACHE_LIMIT = 50;
const METADATA_COVER_CACHE_BYTE_LIMIT = 64 * 1024 * 1024;

function isMetadataTextInput(target) {
  return isTextEntryTarget(target);
}

function shortcutCode(event) {
  if (/^Key[A-Z]$/.test(event.code || '')) return event.code;
  return `Key${String(event.key || '').toUpperCase()}`;
}

function isMacPlatform() {
  return /Mac|iPhone|iPad|iPod/i.test(navigator.platform || navigator.userAgent || '');
}

function hasPrimaryModifier(event) {
  return hasPlatformPrimaryModifier(event, isMacPlatform() ? 'MacIntel' : 'Win32');
}

function groupItems(items) {
  const groups = new Map();
  for (const item of items) {
    const group = item.group || 'Files';
    if (!groups.has(group)) groups.set(group, []);
    groups.get(group).push(item);
  }
  return [...groups.entries()].map(([name, children]) => ({ name, children }));
}

function metadataTreeNodeKey(node) {
  if (!node) return '';
  return node.type === 'group' ? `group:${node.groupName}` : `file:${node.id}`;
}

function metadataTreeVisibleNodes(groupedItems, collapsedGroups) {
  return groupedItems.flatMap(group => {
    const groupNode = { type: 'group', groupName: group.name };
    if (collapsedGroups.has(group.name)) return [groupNode];
    return [
      groupNode,
      ...group.children.map(file => ({
        type: 'file',
        id: file.id,
        groupName: group.name,
      })),
    ];
  });
}

function isMetadataTreeTarget(target) {
  return Boolean(target?.closest?.('.meta-left-panel'));
}

function metadataModifiedDate(item) {
  const value = item?.metadata?.ComicZipModifiedDate
    || item?.metadata?.PdfMetadataDate
    || item?.metadata?.PdfModifyDate;
  return formatMetadataModifiedDate(value, 'No Data');
}

function uniqueSelectOptions(options = [], currentValue = '') {
  const values = new Set();
  for (const option of options) values.add(String(option ?? ''));
  values.add(String(currentValue ?? ''));
  return [...values];
}

function isSearchableSelectField(fieldId, bookType = 'comic') {
  if (bookType === 'pdf') return PDF_SEARCHABLE_SELECT_FIELDS.has(fieldId);
  if (bookType === 'book') return BOOK_SEARCHABLE_SELECT_FIELDS.has(fieldId);
  if (bookType === 'audio') return AUDIOBOOK_SEARCHABLE_SELECT_FIELDS.has(fieldId);
  return SEARCHABLE_SELECT_FIELDS.has(fieldId);
}

function AutoHeightTextarea({ className = 'meta-input', value = '', onChange }) {
  const ref = useRef(null);

  useLayoutEffect(() => {
    const node = ref.current;
    if (!node) return;
    node.style.height = 'auto';
    node.style.height = `${Math.max(80, node.scrollHeight)}px`;
  }, [value]);

  return (
    <textarea
      ref={ref}
      className={`${className} meta-auto-height-textarea`}
      value={value || ''}
      onChange={event => onChange(event.target.value)}
    />
  );
}

function pickMetadataFields(metadata = {}, fieldIds = [], extraFieldIds = []) {
  const allowed = new Set([...fieldIds, ...extraFieldIds]);
  return Object.fromEntries(
    Object.entries(metadata || {}).filter(([key]) => allowed.has(key)),
  );
}

function trimMetadataCoverCache(items = [], activeFilePath = '') {
    const withCovers = items.filter(item => item.coverDataUrl);
    const coverBytes = item => item.coverDataUrl.length * 2;
    if (withCovers.length <= METADATA_COVER_CACHE_LIMIT
        && withCovers.reduce((sum, item) => sum + coverBytes(item), 0) <= METADATA_COVER_CACHE_BYTE_LIMIT) return items;

    const keep = new Set();
    let retainedBytes = 0;
    for (const item of withCovers.sort((left, right) => {
        if (left.filepath === activeFilePath) return -1;
        if (right.filepath === activeFilePath) return 1;
        return (right.coverLoadedAt || 0) - (left.coverLoadedAt || 0);
    })) {
        if (keep.size >= METADATA_COVER_CACHE_LIMIT) break;
        const bytes = coverBytes(item);
        // Keep the active preview even when it alone exceeds the string-memory budget.
        if (item.filepath !== activeFilePath && retainedBytes + bytes > METADATA_COVER_CACHE_BYTE_LIMIT) continue;
        keep.add(item.filepath);
        retainedBytes += bytes;
    }

    return items.map(item => {
        if (!item.coverDataUrl || keep.has(item.filepath)) return item;
        const { coverDataUrl, coverLoadedAt, epubCoverResolution, ...rest } = item;
        return rest;
    });
}

function fileNameFromPath(filePath = '') {
  return String(filePath || '').split(/[\\/]/).filter(Boolean).pop() || String(filePath || '');
}

function mergeComicVineDetail(result, detail) {
    const populatedFields = value => Object.fromEntries(Object.entries(value || {}).filter(([, field]) => (
        field !== undefined && field !== null && field !== ''
        && (typeof field !== 'string' || field.trim() !== '')
        && (!Array.isArray(field) || field.length > 0)
    )));
    const merged = {
        ...result,
        ...populatedFields(detail),
        metadata: { ...result.metadata, ...populatedFields(detail.metadata) },
        id: result.id,
        ID: result.ID,
        apiSource: result.apiSource || 'Vine',
        comicVineDetailResolved: true,
        comicVineDetailLoading: false,
        comicVineDetailError: '',
    };
    const nextCover = detail.coverUrl || detail.CoverUrl;
    if (nextCover && nextCover !== (result.coverUrl || result.CoverUrl)) {
        const currentCover = result.coverUrl || result.CoverUrl;
        if (result.coverCacheUrl && detail.CoverUrls?.includes(currentCover)) {
            merged.coverUrl = currentCover;
            merged.CoverUrl = currentCover;
            merged.metadata.CoverUrl = currentCover;
            merged.coverCacheUrl = result.coverCacheUrl;
        } else {
            merged.coverCacheUrl = detail.coverCacheUrl || '';
            merged.coverDataUrl = detail.coverDataUrl || '';
        }
    }
    return merged;
}

function apiResultCoverUrl(result = {}) {
  return result?.coverUrl
    || result?.CoverUrl
    || result?.coverCacheUrl
    || result?.coverDataUrl
    || result?.metadata?.coverUrl
    || result?.metadata?.CoverUrl
    || result?.metadata?.coverCacheUrl
    || result?.metadata?.coverDataUrl
    || '';
}

function ridiOriginalCoverUrl(result = {}, fallbackUrl = '') {
  const directId = String(result?.b_id || result?.id || result?.metadata?.b_id || result?.metadata?.id || '').match(/\d+/)?.[0];
  const linkId = String(result?.Web || result?.link || result?.metadata?.Web || result?.metadata?.link || '').match(/\/books\/(\d+)/)?.[1];
  const coverId = String(fallbackUrl || '').match(/\/cover\/(\d+)/)?.[1];
  const id = directId || linkId || coverId;
  return id ? `https://img.ridicdn.net/cover/${id}/xxlarge?dpi=xxhdpi#1` : '';
}

function apiResultCoverUrlForUse(result = {}, apiSource = '') {
  const coverUrl = apiResultCoverUrl(result);
    if ((result.apiSource || apiSource) === '리디북스') return ridiOriginalCoverUrl(result, coverUrl) || coverUrl;
  return coverUrl;
}

function isEpubFilePath(filePath = '') {
  return /\.epub$/i.test(String(filePath || '').trim());
}

const LANGUAGE_LABELS = {
  ko: '한국어 (ko)',
  en: 'English (en)',
  ja: '日本語 (ja)',
  zh: '中文 (zh)',
  'zh-CN': '简体中文 (zh-CN)',
  'zh-TW': '繁體中文 (zh-TW)',
  fr: 'Français (fr)',
  de: 'Deutsch (de)',
  es: 'Español (es)',
};

function languageIsoFromConfig(value = '') {
  const normalized = String(value || '').trim().toLowerCase();
  if (normalized.startsWith('ko')) return 'ko';
  if (normalized.startsWith('ja')) return 'ja';
  if (normalized.startsWith('en')) return 'en';
  if (normalized.startsWith('zh-cn')) return 'zh-CN';
  if (normalized.startsWith('zh-tw')) return 'zh-TW';
  if (normalized.startsWith('zh')) return 'zh';
  return normalized || 'ko';
}

function MetadataTab({ config, saveConfig, t, showToast }) {
    const metadataTabRef = useRef(null);
  useEffect(() => {
    const timer = window.setTimeout(() => {
      window.dispatchEvent(new CustomEvent('bookmanager:tab-ready', { detail: { tabId: 'metadata' } }));
    }, 0);
    return () => window.clearTimeout(timer);
  }, []);

  const initialApiSource = preferredMetadataApiSource(config, 'comic');
  const dragDropImage = useMemo(() => selectRandomResource(DRAG_DROP_IMAGES), []);
  const [fileList, setFileList] = useState([]);
    useGuideGuard(() => fileList.some(metadataDraftChanged));
    useEffect(() => {
        const onMetadataSaved = event => {
            const additions = event.detail?.comicTagAddition;
            if (additions?.length) setFileList(items => applyComicTagAdditionToMetadata(items, additions));
            const cleanup = event.detail?.comicTagCleanup;
            if (!cleanup?.paths?.length || !cleanup.tagIds?.length) return;
            setFileList(items => applyComicTagCleanupToMetadata(items, cleanup.paths, cleanup.tagIds));
        };
        window.addEventListener('bookmanager:metadata-saved', onMetadataSaved);
        return () => window.removeEventListener('bookmanager:metadata-saved', onMetadataSaved);
    }, []);
  const saveLockRef = useRef(false);
  const [selectedFileId, setSelectedFileId] = useState(null);
  const selectedFileIdRef = useRef(selectedFileId);
  const latestMetadataRequestRef = useRef(0);
  const latestMetadataLoadingRef = useRef(false);
  selectedFileIdRef.current = selectedFileId;
  const [selectedGroup, setSelectedGroup] = useState('');
  const [collapsedGroups, setCollapsedGroups] = useState(() => new Set());
  const treeContainerRef = useRef(null);
  const apiSearchInputRef = useRef(null);
  const metadataTreeKeyboardActiveRef = useRef(false);
  const [searchQuery, setSearchQuery] = useState('');
  const [apiSource, setApiSource] = useState(initialApiSource);
  const [applyEmpty, setApplyEmpty] = useState(false);
  const [activeSection, setActiveSection] = useState('basic');
  const [batchMetadataByFileId, setBatchMetadataByFileId] = useState({});
  const [isWorking, setIsWorking] = useState(false);
  const [statusMessage, setStatusMessage] = useState(t('status_wait'));
  const [progress, setProgress] = useState(0);
  const [lastResult, setLastResult] = useState(null);
  const [publisherOptions, setPublisherOptions] = useState([]);
  const [savedSeriesGroupOptions, setSavedSeriesGroupOptions] = useState([]);
    const [searchSettingsOpen, setSearchSettingsOpen] = useState(false);
    const [clearingSearchCache, setClearingSearchCache] = useState(false);
    const [searchCacheError, setSearchCacheError] = useState('');
    const clearEditorCache = async () => {
        if (clearingSearchCache) return;
        setClearingSearchCache(true);
        setSearchCacheError('');
        try {
            const result = await window.electronAPI?.clearApiCache?.();
            if (result?.success === false) throw new Error(result.error || t('meta_cache_clear_failed'));
            showToast?.({ key: 'msg_cache_cleared' });
        } catch (error) {
            setSearchCacheError(error.message || t('meta_cache_clear_failed'));
        } finally {
            setClearingSearchCache(false);
        }
    };
  const [apiSearch, setApiSearch] = useState({ open: false, loading: false, results: [], error: '', actualQuery: '', page: 1, apiSource: initialApiSource, query: '', cached: false });
    const apiSearchRequestRef = useRef(0);
    const comicVineDetailsRef = useRef({ requestId: 0, requests: new Map() });
    const comicVineEnrichmentRef = useRef(null);
    const searchSettings = useMemo(() => normalizeMetadataSearchSettings(config?.metadata_search_settings), [config?.metadata_search_settings]);
    const saveSearchSettings = useCallback(async settings => {
        await saveConfig({ metadata_search_settings: normalizeMetadataSearchSettings(settings) });
    }, [saveConfig]);
    const closeApiSearch = useCallback(() => {
        apiSearchRequestRef.current += 1;
        setApiSearch(prev => ({ ...prev, open: false, loading: false }));
    }, []);
  const [taskPhase, setTaskPhase] = useState('idle');
    const saveShortcut = isMacPlatform() ? '⌘S' : 'Ctrl+S';
    const saveAllShortcut = isMacPlatform() ? '⌘⇧S' : 'Ctrl+Shift+S';
  const formScrollRef = useRef(null);
    useEffect(() => subscribeMotionPreference(() => {
        if (!isMotionReduced()) return;
        const scroller = formScrollRef.current;
        scroller?.scrollTo({ top: scroller.scrollTop, behavior: 'instant' });
    }), []);
  const sectionRefs = useRef({});
  const coverLoadRequestsRef = useRef(new Set());
  const [epubImagesByFilePath, setEpubImagesByFilePath] = useState({});
    const epubImagesByFilePathRef = useRef(epubImagesByFilePath);
    epubImagesByFilePathRef.current = epubImagesByFilePath;
  const batchMetadata = useMemo(
    () => selectedFileId ? (batchMetadataByFileId[selectedFileId] || {}) : {},
    [batchMetadataByFileId, selectedFileId],
  );
  const setBatchMetadata = useCallback((updater) => {
    if (!selectedFileId) return;
    setBatchMetadataByFileId(prev => {
      const current = prev[selectedFileId] || {};
      const next = typeof updater === 'function' ? updater(current) : updater;
      return { ...prev, [selectedFileId]: next || {} };
    });
  }, [selectedFileId]);
  const rememberSeriesGroupOptions = useCallback((values = []) => {
    setSavedSeriesGroupOptions(prev => buildMetadataSeriesGroupOptions({
      savedOptions: [...values, ...prev],
    }).filter(Boolean));
  }, []);
  const language = config?.language || config?.lang || 'ko';
  const defaultLanguageISO = useMemo(
    () => languageIsoFromConfig(config?.language || config?.lang || 'ko'),
    [config?.language, config?.lang],
  );
  const text = useCallback((key, fallback, values) => {
    const translated = t?.(key, values);
    return translated && translated !== key ? translated : fallback;
  }, [t]);
  const apiSourceLabel = useCallback((source) => {
        if (source === UNIFIED_METADATA_API_SOURCE) return text('api_source_unified', '통합검색');
    const entry = ALL_METADATA_API_SOURCES.find(item => item.value === source);
    return entry ? text(entry.labelKey, entry.value) : source;
  }, [text]);
  const localizedOptions = useCallback((key, fallback) => {
    const translated = t?.(key);
    return translated && typeof translated === 'object' && !Array.isArray(translated)
      ? Object.values(translated)
      : fallback;
  }, [t]);
  const genreOptions = useMemo(() => localizedOptions('meta_genres', DEFAULT_GENRE_OPTIONS), [localizedOptions]);
  const tagOptions = useMemo(() => localizedOptions('meta_tags', DEFAULT_TAG_OPTIONS), [localizedOptions]);
  const combinedTagOptions = useMemo(
    () => uniqueSelectOptions([...genreOptions, ...tagOptions], '').filter(Boolean),
    [genreOptions, tagOptions],
  );
  const seriesGroupOptions = useMemo(() => buildMetadataSeriesGroupOptions({
    savedOptions: savedSeriesGroupOptions,
    items: fileList,
    batchMetadata: { SeriesGroup: batchMetadata.SeriesGroup },
  }), [batchMetadata.SeriesGroup, fileList, savedSeriesGroupOptions]);
  const publisherSelectOptions = useMemo(() => {
    const values = new Set();
    for (const option of publisherOptions) {
      const value = String(option || '').trim();
      if (value) values.add(value);
    }
    for (const item of fileList) {
      const value = String(item.metadata?.Publisher || '').trim();
      if (value) values.add(value);
    }
    const batchValue = String(batchMetadata.Publisher || '').trim();
    if (batchValue) values.add(batchValue);
    return [...values];
  }, [batchMetadata.Publisher, fileList, publisherOptions]);
  const fieldLabel = useCallback(field => text(field.labelKey, field.label || field.id), [text]);
  const sectionLabel = useCallback(section => text(section.labelKey, section.id), [text]);
  const optionLabel = useCallback((field, option) => {
    if (!option) return '';
    if (option === 'Unknown') return text('comicinfo_unknown', 'Unknown');
    if (field.id === 'LanguageISO') return LANGUAGE_LABELS[option] || option;
    const key = field.id === 'Format'
      ? 'meta_formats'
      : field.id === 'AgeRating'
        ? 'meta_age'
        : field.id === 'Manga'
          ? 'meta_manga'
          : field.id === 'BlackAndWhite' ? 'meta_yes_no' : '';
    if (!key) return option;
    const translated = t?.(key);
    return translated && typeof translated === 'object' ? translated[option] || option : option;
  }, [t]);
  const tagRules = useMemo(() => {
    const rules = {};
    for (const line of String(config?.api_keys?.tag_rules || '').split(/\r?\n/)) {
      if (!line.includes('->')) continue;
      const [sources, target] = line.split('->');
      const mapped = String(target || '').trim();
      for (const source of sources.split(',')) {
        const key = source.trim().toLowerCase();
        if (key) rules[key] = mapped;
      }
    }
    return rules;
  }, [config?.api_keys?.tag_rules]);

  useEffect(() => {
    const removeProgress = window.electronAPI?.onTaskProgress?.((data) => {
      if (data?.task?.startsWith('metadata:')) {
        setProgress(data.progress ?? 0);
        if (data.message) setStatusMessage(data.message);
      }
    });
    return () => {
      if (typeof removeProgress === 'function') removeProgress();
    };
  }, []);

  const activeItem = useMemo(
    () => fileList.find(item => item.id === selectedFileId) || null,
    [fileList, selectedFileId]
  );

  useEffect(() => {
    const filePath = activeItem?.filepath;
    if (activeItem?.txtCoverChange?.type === 'reset') return undefined;
    if (!filePath || activeItem.coverDataUrl || coverLoadRequestsRef.current.has(filePath)) return undefined;
    const loadMetadataCover = window.electronAPI?.loadMetadataCover;
    if (!loadMetadataCover) return undefined;

    let cancelled = false;
    coverLoadRequestsRef.current.add(filePath);
    const coverChange = activeItem.txtCoverChange || activeItem.epubCoverChange || activeItem.audioCoverChange;
    const coverRequest = coverChange?.type === 'file'
        ? window.electronAPI.loadMetadataImageFile(coverChange.filePath)
        : coverChange?.type === 'entry'
        ? window.electronAPI.loadMetadataEpubImage(filePath, coverChange.entryName)
        : loadMetadataCover(filePath, {
            ignoreAudioCoverOverride: activeItem.audioCoverChange?.type === 'reset',
        });
    coverRequest
      .then(coverDataUrl => {
        if (cancelled || !coverDataUrl) return;
        const coverLoadedAt = Date.now();
        setFileList(prev => trimMetadataCoverCache(prev.map(item => (
          item.filepath === filePath ? { ...item, coverDataUrl, coverLoadedAt } : item
        )), filePath));
      })
      .catch(() => {});

    return () => {
      cancelled = true;
        coverLoadRequestsRef.current.delete(filePath);
    };
  }, [activeItem?.audioCoverChange, activeItem?.epubCoverChange, activeItem?.coverDataUrl, activeItem?.filepath, activeItem?.textCoverRevision, activeItem?.txtCoverChange]);

  const groupedItems = useMemo(() => groupItems(fileList), [fileList]);
    const folderSummary = useMemo(() => {
        if (!selectedGroup) return null;
        const files = groupedItems.find(group => group.name === selectedGroup)?.children;
        if (!files) return null;
        return {
            count: files.length,
            checked: files.reduce((count, file) => file.checked === false ? count : count + 1, 0),
        };
    }, [groupedItems, selectedGroup]);
  const visibleTreeNodes = useMemo(
    () => metadataTreeVisibleNodes(groupedItems, collapsedGroups),
    [groupedItems, collapsedGroups],
  );
  const selectedTreeKey = useMemo(
    () => selectedGroup ? `group:${selectedGroup}` : selectedFileId ? `file:${selectedFileId}` : '',
    [selectedFileId, selectedGroup],
  );
    const toolbarState = useMemo(() => createToolbarState(fileList, item => item.checked !== false), [fileList]);
    const { checkedCount } = toolbarState;
    const allItemsChecked = toolbarState.hasItems && toolbarState.allChecked;
  const activeBookType = useMemo(() => resolveBookType(activeItem || {}), [activeItem]);
  const activeMetadataWriteSupported = activeItem?.metadataWriteSupported !== false;
  const activeMetadataWriteMessage = activeItem?.metadataWriteMessage || '';
  const activeIsEpub = isEpubFilePath(activeItem?.filepath || activeItem?.path || activeItem?.name);
    const activeIsTxt = isTxtMetadataItem(activeItem);
    const canUseApiCover = Boolean(activeItem) && activeMetadataWriteSupported && (
        activeBookType === 'audio' || (activeBookType === 'book' && (activeIsEpub || activeIsTxt))
    );
  const activeEpubImageState = activeItem?.filepath ? epubImagesByFilePath[activeItem.filepath] || {} : {};
  const activeEpubImages = activeEpubImageState.images || [];
  const isSameActiveBookType = (item) => Boolean(activeItem) && resolveBookType(item || {}) === activeBookType;
    const metadataApiEnabledKey = ALL_METADATA_API_SOURCES.map(source => config?.metadata_api_enabled?.[source.value] !== false).join(',');
    const metadataApiKeysKey = JSON.stringify(config?.api_keys || {});
    const currentApiSources = useMemo(() => metadataSearchSourcesForBookType(activeBookType, config?.metadata_api_enabled), [activeBookType, metadataApiEnabledKey]);
    useEffect(() => {
        closeApiSearch();
        return () => { apiSearchRequestRef.current += 1; };
    }, [activeBookType, metadataApiEnabledKey, closeApiSearch]);
  const currentMetadataConfig = useMemo(() => (
    activeBookType === 'pdf'
      ? {
        sectionTabs: PDF_SECTION_TABS,
        metaFields: PDF_META_FIELDS,
        metaFieldIds: PDF_META_FIELD_IDS,
        fields: {
          basic: PDF_BASIC_FIELDS,
          publisher: PDF_PUBLISHER_FIELDS,
          document: PDF_DOCUMENT_FIELDS,
          rights: PDF_RIGHTS_FIELDS,
        },
      }
      : activeBookType === 'audio'
      ? {
        sectionTabs: AUDIOBOOK_SECTION_TABS,
        metaFields: AUDIOBOOK_META_FIELDS,
        metaFieldIds: AUDIOBOOK_META_FIELD_IDS,
        fields: {
          basic: AUDIOBOOK_BASIC_FIELDS,
          creators: AUDIOBOOK_CREATOR_FIELDS,
          track: AUDIOBOOK_TRACK_FIELDS,
        },
      }
      : activeBookType === 'book'
      ? {
        sectionTabs: BOOK_SECTION_TABS,
        metaFields: activeIsTxt ? TXT_META_FIELDS : BOOK_META_FIELDS,
        metaFieldIds: activeIsTxt ? TXT_META_FIELD_IDS : BOOK_META_FIELD_IDS,
        fields: {
          basic: activeIsTxt ? TXT_BASIC_FIELDS : BOOK_BASIC_FIELDS,
          creators: BOOK_CREATOR_FIELDS,
          publisher: BOOK_PUBLISHER_FIELDS,
          other: BOOK_OTHER_FIELDS,
        },
      }
      : {
        sectionTabs: SECTION_TABS,
        metaFields: META_FIELDS,
        metaFieldIds: META_FIELD_IDS,
        fields: {
          basic: BASIC_FIELDS,
          creators: CREATOR_FIELDS,
          publisher: PUBLISHER_FIELDS,
          tags: TAG_FIELDS,
          other: OTHER_FIELDS,
        },
      }
  ), [activeBookType, activeIsTxt]);
  const currentSectionTabs = currentMetadataConfig.sectionTabs;
  const currentMetaFields = currentMetadataConfig.metaFields;
  const currentMetaFieldIds = currentMetadataConfig.metaFieldIds;
    const siblings = useMemo(() => groupedItems.find(dir => dir.name === (activeItem?.group || 'Files'))?.children || [], [groupedItems, activeItem?.group]);
    const siblingIndex = activeItem ? siblings.findIndex(item => item.id === activeItem.id) : -1;
    const seriesCount = activeItem ? siblings.filter(item => resolveBookType(item) === activeBookType).length : 0;
    const seriesStatus = t('workspace.metaBatchSize', [seriesCount]);
    const seriesTooltip = key => `${t(key)} ${t('workspace.metaSeriesHint')}`;

  const currentMetadataExtraFieldIds = activeBookType === 'comic'
    ? ['ComicZipAddedDate', 'ComicZipModifiedDate']
    : [];
  const selectApiSource = useCallback((nextSource) => {
    if (!nextSource) return;
    setApiSource(nextSource);
  }, []);

    useEffect(() => {
        emitToolbarState('metadata', toolbarState);
    }, [toolbarState]);
  useEffect(() => {
    emitStatusState('metadata', {
      message: statusMessage,
      progress,
      phase: taskPhase,
      canRun: false,
      canCancel: taskPhase === 'analyzing' || taskPhase === 'executing',
    });
  }, [progress, statusMessage, taskPhase]);

  useEffect(() => {
        if (activeItem) setSearchQuery(metadataSearchQueryForItem(activeItem));
  }, [activeItem?.id, activeItem?.metadata?.Series, activeItem?.metadata?.Title]);

  useEffect(() => {
    const filePath = activeItem?.filepath;
    if (activeBookType !== 'book' || !activeIsEpub || !filePath) return undefined;
        if (epubImagesByFilePathRef.current[filePath]?.loaded) return undefined;
    const listMetadataEpubImages = window.electronAPI?.listMetadataEpubImages;
    if (typeof listMetadataEpubImages !== 'function') return undefined;

    let cancelled = false;
    const request = {};
    setEpubImagesByFilePath(prev => ({
      ...prev,
      [filePath]: {
        ...(prev[filePath] || {}),
        loading: true,
        error: '',
        request,
      },
    }));
    listMetadataEpubImages(filePath)
      .then(result => {
        if (cancelled) return;
        setEpubImagesByFilePath(prev => {
            if (prev[filePath]?.request !== request) return prev;
            return {
                ...prev,
                [filePath]: {
                    loading: false,
                    loaded: true,
                    error: '',
                    images: result?.images || [],
                    coverEntryName: result?.coverEntryName || '',
                },
            };
        });
      })
      .catch(error => {
        if (cancelled) return;
        setEpubImagesByFilePath(prev => {
            if (prev[filePath]?.request !== request) return prev;
            return {
                ...prev,
                [filePath]: {
                    loading: false,
                    loaded: true,
                    error: error.message || text('meta_epub_images_failed', 'EPUB 이미지 목록을 불러오지 못했습니다.'),
                    images: [],
                    coverEntryName: '',
                },
            };
        });
      });

    return () => {
      cancelled = true;
            setEpubImagesByFilePath(prev => {
                if (prev[filePath]?.request !== request || !prev[filePath]?.loading) return prev;
                return { ...prev, [filePath]: { ...prev[filePath], loading: false } };
            });
    };
  }, [
    activeBookType,
    activeIsEpub,
    activeItem?.filepath,
    text,
  ]);

  useEffect(() => {
    const nextSource = preferredMetadataApiSource(config, activeBookType);
    if (!nextSource) return;
    setApiSource(nextSource);
    setApiSearch(prev => prev.open ? prev : { ...prev, apiSource: nextSource });
  }, [
    activeBookType,
    metadataApiKeysKey,
    metadataApiEnabledKey,
    config?.last_meta_api,
    config?.preferred_meta_api_book,
    config?.preferred_meta_api_comic,
    config?.preferred_meta_api_pdf,
    config?.preferred_meta_api_audio,
  ]);

  const updateItem = (id, updater) => {
    setFileList(prev => prev.map(item => item.id === id ? updater(item) : item));
  };

  const updateActiveMetadata = (field, value) => {
    if (!activeItem) return;
    updateItem(activeItem.id, item => ({
      ...item,
      metadata: {
        ...(item.metadata || {}),
        [field]: value,
      },
    }));
  };

  const updateBatchMetadata = (field, value) => {
    setBatchMetadata(prev => ({ ...prev, [field]: value }));
  };

  const analyzePaths = useCallback(async (paths, replaceList) => {
    const cleanPaths = [...new Set((paths || []).filter(Boolean))];
    if (cleanPaths.length === 0) return;

    const finishAnalysis = beginPathAnalysis('metadata', t('t3_msg_analyzing'));
    if (!finishAnalysis) return;
    try {
        setIsWorking(true);
        setTaskPhase('analyzing');
        setProgress(0);
        setStatusMessage(t('t3_msg_analyzing'));

        let result;
        try {
            result = await window.electronAPI.analyzeMetadata(cleanPaths, {
                lang: config?.language || config?.lang || 'ko',
                languageISO: defaultLanguageISO,
                includeCovers: false,
            });
        } finally {
            // Explicit replacement also clears on failure, but stopping it must preserve the draft.
            if (!result?.cancelled) replaceList?.();
        }
        if (result?.cancelled) {
            setStatusMessage(t('msg_cancelled'));
            showToast?.(t('msg_cancelled'));
            return;
        }
        setLastResult(null);
        coverLoadRequestsRef.current.clear();
      setPublisherOptions(prev => uniqueSelectOptions([...(result.publisherOptions || []), ...prev], '').filter(Boolean));
      rememberSeriesGroupOptions(result.seriesGroupOptions || []);
        const { additions, firstId } = metadataQueueAddition(replaceList ? [] : fileList, result.items || []);
        if (additions.length) {
            const rows = additions.map(item => {
                const metadata = {
                    ...(item.metadata || {}),
                    LanguageISO: isTxtMetadataItem(item)
                        ? item.metadata?.LanguageISO ?? defaultLanguageISO
                        : item.metadata?.LanguageISO || defaultLanguageISO,
                };
                return { ...item, metadata, savedMetadata: metadata };
            });
            setFileList(prev => prev.concat(rows));
        }
        if (firstId != null) {
            setSelectedFileId(firstId);
            setSelectedGroup('');
        }
      if (result.skippedFiles?.length) {
        setStatusMessage(`${t('msg_unsupported_format')}: ${result.skippedFiles.join(', ')}`);
        const skipped = partitionSkippedFiles(result.skippedFiles);
        if (skipped.nested.length > 0) {
          await window.electronAPI?.showMessage?.({
            type: 'warning',
            title: t('dlg_warn'),
            message: `${t('msg_nested_archive')}${skipped.nested.join('\n')}`,
            language: config?.language || config?.lang || 'ko',
          });
        }
        if (skipped.unsupported.length > 0) {
          await window.electronAPI?.showMessage?.({
            type: 'warning',
            title: t('dlg_warn'),
            message: `${t('msg_unsupported_format')}${skipped.unsupported.join('\n')}`,
            language: config?.language || config?.lang || 'ko',
          });
        }
      } else {
        setStatusMessage(t('msg_done'));
      }
    } catch (error) {
      showToast?.(`${t('msg_failed')}: ${error.message}`);
      setStatusMessage(`${t('msg_failed')}: ${error.message}`);
    } finally {
      setProgress(0);
      setIsWorking(false);
      setTaskPhase('idle');
      finishAnalysis();
    }
  }, [config?.language, config?.lang, defaultLanguageISO, fileList, rememberSeriesGroupOptions, showToast, t]);

  const handleSelectFiles = useCallback(async () => {
    const paths = await window.electronAPI.selectFiles(t('add_file'), [{
      name: 'Books and audiobooks',
      extensions: [
        'zip', 'cbz', 'cbr', '7z', 'rar',
        'epub', 'pdf', 'txt',
        '3gp', 'aac', 'aif', 'aiff', 'amr', 'caf', 'flac', 'm4a', 'm4b',
        'mp3', 'oga', 'ogg', 'opus', 'wav', 'wave', 'webm',
      ],
    }]);
    await analyzePaths(paths);
  }, [analyzePaths, t]);

  const handleSelectFolder = useCallback(async () => {
    const folderPath = await window.electronAPI.selectFolder(t('add_folder'));
    if (folderPath) await analyzePaths([folderPath]);
  }, [analyzePaths, t]);

  const handleClear = useCallback(() => {
    setFileList([]);
    setSelectedFileId(null);
    setSelectedGroup('');
    setCollapsedGroups(new Set());
    setBatchMetadataByFileId({});
    setEpubImagesByFilePath({});
    setPublisherOptions([]);
    setLastResult(null);
    setSearchSettingsOpen(false);
    coverLoadRequestsRef.current.clear();
    setStatusMessage(t('status_wait'));
    setProgress(0);
  }, [t]);

  useEffect(() => {
    const handleReset = event => {
      if (event.detail?.tabs?.includes('metadata') && !isWorking) handleClear();
    };
    window.addEventListener('bookmanager:reset-task-tabs', handleReset);
    return () => window.removeEventListener('bookmanager:reset-task-tabs', handleReset);
  }, [handleClear, isWorking]);

  const handleRemoveChecked = useCallback(() => {
    setFileList(prev => {
      const removedIds = prev.filter(item => item.checked !== false).map(item => item.id);
      const next = prev.filter(item => item.checked === false);
        const retainedPaths = new Set(next.map(item => item.filepath));
        setEpubImagesByFilePath(images => Object.fromEntries(
            Object.entries(images).filter(([filePath]) => retainedPaths.has(filePath)),
        ));
      setSelectedFileId(adjacentSelectionAfterRemoval(prev, removedIds, selectedFileId));
      setSelectedGroup('');
      setBatchMetadataByFileId(values => retainMetadataDrafts(values, removedIds));
      return next;
    });
  }, [selectedFileId]);

    const handleToggleAllChecked = useCallback(targetChecked => {
        setFileList(prev => {
            const checked = targetChecked ?? !prev.every(item => item.checked !== false);
            return prev.map(item => (item.checked !== false) === checked ? item : { ...item, checked });
        });
    }, []);

  const toggleGroupCollapsed = useCallback((groupName) => {
    setCollapsedGroups(prev => {
      const next = new Set(prev);
      if (next.has(groupName)) next.delete(groupName);
      else next.add(groupName);
      return next;
    });
  }, []);

  const setGroupCollapsed = useCallback((groupName, collapsed) => {
    setCollapsedGroups(prev => {
      const next = new Set(prev);
      if (collapsed) next.add(groupName);
      else next.delete(groupName);
      return next;
    });
  }, []);

  const activateMetadataTreeKeyboard = useCallback(() => {
    metadataTreeKeyboardActiveRef.current = true;
  }, []);

  const deactivateMetadataTreeKeyboard = useCallback(() => {
    metadataTreeKeyboardActiveRef.current = false;
  }, []);

  const focusMetadataTree = useCallback(() => {
    activateMetadataTreeKeyboard();
    treeContainerRef.current?.focus({ preventScroll: true });
  }, [activateMetadataTreeKeyboard]);

  const handleGroupClick = useCallback((groupName) => {
    focusMetadataTree();
    setSelectedGroup(groupName);
    setSelectedFileId(null);
    toggleGroupCollapsed(groupName);
  }, [focusMetadataTree, toggleGroupCollapsed]);

  const selectTreeNode = useCallback((node) => {
    if (!node) return;
    if (node.type === 'group') {
      setSelectedGroup(node.groupName);
      setSelectedFileId(null);
      return;
    }
    setSelectedGroup('');
    setSelectedFileId(node.id);
  }, []);

  useEffect(() => {
    window.dispatchEvent(new CustomEvent('bookmanager:working-state', {
      detail: { tabId: 'metadata', isWorking },
    }));
    return () => window.dispatchEvent(new CustomEvent('bookmanager:working-state', {
      detail: { tabId: 'metadata', isWorking: false },
    }));
  }, [isWorking]);

  const handleCopyField = (fieldId) => {
    const value = batchMetadata[fieldId];
    if (!activeItem) return;
    if (!applyEmpty && (value === undefined || value === null || String(value).trim() === '')) return;
    updateActiveMetadata(fieldId, value ?? '');
  };

    const handleCopyFieldToBatch = (fieldId) => {
        if (!activeItem) return;
        updateBatchMetadata(fieldId, activeItem.metadata?.[fieldId] ?? '');
    };

  const handleApplyBatchToActive = () => {
    if (!activeItem) return;
    updateItem(activeItem.id, item => {
      const metadata = { ...(item.metadata || {}) };
      for (const field of currentMetaFields) {
        const value = batchMetadata[field.id];
        if (applyEmpty || (value !== undefined && value !== null && String(value).trim() !== '')) {
          metadata[field.id] = value ?? '';
        }
      }
      return { ...item, metadata };
    });
    showToast?.({ key: 't3_msg_applied_series_tag' });
  };

  const getCommaValues = splitTagValues;

  const toggleCommaValue = (target, fieldId, option) => {
    const source = target === 'batch' ? batchMetadata : activeItem?.metadata;
    const values = new Set(getCommaValues(source?.[fieldId]));
    if (values.has(option)) values.delete(option);
    else values.add(option);
    const nextValue = joinTagValues([...values]);
    if (target === 'batch') updateBatchMetadata(fieldId, nextValue);
    else updateActiveMetadata(fieldId, nextValue);
  };

  const handleApplyBatchToSeries = () => {
    if (!activeItem || isWorking || saveLockRef.current) return;
    const hasTxtCover = Boolean(txtMetadataCoverForSeries(activeItem));
    const hasBatchData = currentMetaFields.some(field => {
      const value = batchMetadata[field.id];
      return applyEmpty || (value !== undefined && value !== null && String(value).trim() !== '');
    });
    if (!hasBatchData && !hasTxtCover) {
      showToast?.(t('t3_msg_no_data_copy'));
      return;
    }
    if (hasTxtCover) {
        for (const item of fileList) {
            if (item.id !== activeItem.id && item.group === activeItem.group && isTxtMetadataItem(item)) {
                coverLoadRequestsRef.current.delete(item.filepath);
            }
        }
    }
    setFileList(prev => {
        const items = hasBatchData ? prev.map(item => {
            if (item.group !== activeItem.group || !isSameActiveBookType(item)) return item;
            const copiedMetadata = applyBatchMetadataFields(item.metadata || {}, batchMetadata, currentMetaFieldIds, applyEmpty);
            const inferred = inferTitleParts(item);
            return { ...item, metadata: applySeriesAutoMetadata(copiedMetadata, inferred, {
                preserveNumber: isTxtMetadataItem(item),
            }) };
        }) : prev;
        return hasTxtCover
            ? trimMetadataCoverCache(applyTxtSeriesCover(items, activeItem), activeItem.filepath)
            : items;
    });
    showToast?.({ key: 't3_msg_applied_series_all' });
  };

  const handleCopyMyToBatch = () => {
    if (!activeItem) return;
    setBatchMetadata(pickMetadataFields(
      activeItem.metadata || {},
      currentMetaFieldIds,
      currentMetadataExtraFieldIds,
    ));
  };

  const handleResetActive = async () => {
    if (!activeItem) return;
    const response = await window.electronAPI?.showMessage?.({
      type: 'question',
      title: t('dlg_warn'),
      message: text('t3_msg_reset_series_confirm', '이 시리즈 전체의 메타데이터를 원래 상태로 초기화하시겠습니까?'),
      buttons: 'yes-no',
      defaultChoice: 'no',
      language,
    });
    if (response !== 'yes') return;
    for (const item of fileList) {
        if (item.group === activeItem.group && isTxtMetadataItem(item)) {
            coverLoadRequestsRef.current.delete(item.filepath);
        }
    }
    setFileList(prev => prev.map(item => {
        if (item.group !== activeItem.group || !isSameActiveBookType(item)) return item;
        return isTxtMetadataItem(item)
            ? resetTxtMetadataDraft(item)
            : { ...item, metadata: { ...(item.originalMetadata || {}) } };
    }));
    showToast?.({ key: 't3_msg_reset_series_done' });
  };

  const applyMetadataToBatch = (metadata = {}) => {
    const normalized = pickMetadataFields(
        metadataWithoutExcludedSearchTags(metadata, searchSettings[metadataSearchSettingType(activeItem)], normalizeMetadata),
      currentMetaFieldIds,
      currentMetadataExtraFieldIds,
    );
    setBatchMetadata(prev => ({ ...prev, ...normalized }));
  };

  const applyMetadataToSeries = (metadata = {}) => {
    if (!activeItem) return;
    const normalized = pickMetadataFields(
        metadataWithoutExcludedSearchTags(metadata, searchSettings[metadataSearchSettingType(activeItem)], normalizeMetadata),
      currentMetaFieldIds,
      currentMetadataExtraFieldIds,
    );
    setFileList(prev => prev.map(item => item.group === activeItem.group && isSameActiveBookType(item) ? {
      ...item,
      metadata: applySeriesAutoMetadata(
        { ...(item.metadata || {}), ...normalized },
        inferTitleParts(item),
                { preserveNumber: isTxtMetadataItem(item) },
      ),
    } : item));
  };

  const normalizeTagText = useCallback((value) => {
    if (!value || Object.keys(tagRules).length === 0) return value || '';
    const next = [];
    for (const part of String(value).split(',')) {
      const original = part.trim();
      if (!original) continue;
      const mapped = tagRules[original.toLowerCase()] ?? original;
      if (mapped && !next.includes(mapped)) next.push(mapped);
    }
    return next.join(', ');
  }, [tagRules]);

  const normalizeMetadata = useCallback((metadata = {}) => {
    const normalized = {
      ...metadata,
      Genre: normalizeTagText(metadata.Genre),
      Tags: normalizeTagText(metadata.Tags),
    };
    if (metadata.Summary !== undefined || metadata.summary !== undefined) {
      normalized.Summary = cleanMetadataSummary(metadata.Summary ?? metadata.summary ?? '');
    }
    return normalized;
  }, [normalizeTagText]);

    useEffect(() => {
        if (!apiSearch.open || apiSearch.loading) {
            comicVineEnrichmentRef.current?.worker.cancel();
            comicVineEnrichmentRef.current = null;
            return;
        }
        const requestId = apiSearch.requestId;
        if (comicVineEnrichmentRef.current?.requestId !== requestId) {
            comicVineEnrichmentRef.current?.worker.cancel();
            const worker = createComicVineSearchEnricher({
                fetchCredits: window.electronAPI?.fetchComicVineCredits,
                fetchCovers: window.electronAPI?.fetchComicVineCovers,
                cacheCover: window.electronAPI?.cacheMetadataRemoteCover,
                isCancelled: () => apiSearchRequestRef.current !== requestId,
                onUpdate: (resultKey, update) => {
                    if (apiSearchRequestRef.current !== requestId) return;
                    setApiSearch(prev => {
                        if (!prev.open || prev.requestId !== requestId) return prev;
                        return {
                            ...prev,
                            results: prev.results.map(item => metadataSearchResultKey(item, prev.apiSource) === resultKey
                                ? mergeComicVineSearchEnrichment(item, update) : item),
                        };
                    });
                },
            });
            comicVineEnrichmentRef.current = { requestId, worker };
        }
        comicVineEnrichmentRef.current.worker.enqueue(apiSearch.results, apiSearch.apiSource);
    }, [apiSearch.open, apiSearch.loading, apiSearch.requestId, apiSearch.results, apiSearch.apiSource]);

    useEffect(() => () => {
        apiSearchRequestRef.current += 1;
        comicVineEnrichmentRef.current?.worker.cancel();
    }, []);

    const fetchMetadataResults = useCallback(async ({ source = apiSource, query = searchQuery, page = 1 } = {}) => {
        const cleanQuery = String(query || '').trim();
        if (!cleanQuery) return;
        const requestId = ++apiSearchRequestRef.current;
        const isCancelled = () => apiSearchRequestRef.current !== requestId;
        selectApiSource(source);
        const searchState = {
            requestId,
            open: true,
            results: [],
            error: '',
            failures: [],
            hasNext: false,
            actualQuery: cleanQuery,
            query: cleanQuery,
            page,
            apiSource: source,
            cached: false,
        };
        if (!apiSourceHasRequiredKey(source, config?.api_keys || {})) {
            setApiSearch({
                ...searchState,
                loading: false,
                error: text('api_key_missing', '환경설정에서 API 키를 입력해주세요.'),
            });
            return;
        }
        setApiSearch({ ...searchState, loading: true });
        try {
            const result = await searchMetadata({
                apiSource: source,
                query: cleanQuery,
                page,
                bookType: activeBookType,
                apiKeys: config?.api_keys || {},
                metadataApiEnabled: config?.metadata_api_enabled,
            }, options => window.electronAPI.fetchMetadata({ ...options, deferComicVineEnrichment: true }), { isCancelled });
            if (isCancelled()) return;
            let error = '';
            if (result.success === false) {
                error = result.code === 'ALL_APIS_FAILED'
                    ? text('meta_search_all_failed', '모든 API 검색에 실패했습니다.')
                    : result.code === 'NO_ENABLED_APIS'
                        ? text('meta_search_no_enabled_api', '사용 가능한 검색 API가 없습니다.')
                        : result.code === 'API_DISABLED'
                            ? text('api_provider_disabled', '{api} 검색 소스가 비활성화되어 있습니다.', { api: source })
                        : result.error || text('meta_search_failed', '검색에 실패했습니다.');
            }
            setApiSearch({
                ...searchState,
                loading: false,
                results: (result.results || []).map(item => (item.apiSource || source) === 'Vine'
                    ? { ...item, comicVineEnrichmentDeferred: true } : item),
                error,
                failures: result.failures || [],
                hasNext: Boolean(result.hasNext),
                actualQuery: result.actualQuery || cleanQuery,
                cached: Boolean(result.cached),
            });
        } catch (error) {
            if (isCancelled()) return;
            setApiSearch({
                ...searchState,
                loading: false,
                error: error.message || text('meta_search_failed', '검색에 실패했습니다.'),
            });
        }
    }, [activeBookType, apiSource, config?.api_keys, config?.metadata_api_enabled, searchQuery, selectApiSource, text]);

  const handleSearchApi = async (page = 1) => {
    const query = searchQuery.trim();
    if (!query) {
      setStatusMessage(text('t3_msg_search_keyword_required', '검색어를 입력해주세요.'));
      showToast?.({ key: 't3_msg_search_keyword_required' });
      return;
    }
    await fetchMetadataResults({ source: apiSource, query, page });
  };

  const handleSelectApiResult = async (result) => {
    if (isWorking || saveLockRef.current) return;
    applyMetadataToBatch(metadataFromApiResult(result, {
      bookType: activeBookType,
            isTextMetadata: activeIsTxt,
            defaultComicReadingDirection: 'YesAndRightToLeft',
            inferMissingLanguageFromTitle: true,
      query: apiSearch.query || searchQuery,
    }));
    closeApiSearch();
    setStatusMessage(text('t3_msg_loaded_search_result_batch', '검색 결과를 일괄 편집창에 불러왔습니다.'));
    showToast?.({ key: 't3_msg_applied_series_tag' });
    if (shouldAutoUseTxtSearchCover(activeItem) && apiResultCoverUrl(result)) {
        saveLockRef.current = true;
        setIsWorking(true);
        try {
            await handleUseApiCoverResult(result, { autoForEmptyTxt: true });
        } finally {
            saveLockRef.current = false;
            setIsWorking(false);
        }
    }
  };

  const updateActiveEpubCoverChange = useCallback((coverChange, coverDataUrl = '') => {
    if (!activeItem || activeBookType !== 'book') return;
    const activeFilePath = activeItem.filepath || '';
    const coverLoadedAt = coverDataUrl ? Date.now() : undefined;
    setFileList(prev => trimMetadataCoverCache(prev.map(item => {
      if (item.id !== activeItem.id) return item;
      const next = { ...item };
      if (coverChange) next.epubCoverChange = coverChange;
      else delete next.epubCoverChange;
      if (coverDataUrl) {
        next.coverDataUrl = coverDataUrl;
        next.coverLoadedAt = coverLoadedAt;
        delete next.epubCoverResolution;
      } else {
        delete next.coverDataUrl;
        delete next.coverLoadedAt;
        delete next.epubCoverResolution;
      }
      return next;
    }), activeFilePath));
  }, [activeBookType, activeItem]);

  const handleSelectEpubCoverEntry = async (entryName) => {
    if (!activeItem || activeBookType !== 'book' || !activeIsEpub || !entryName) return;
    const loadMetadataEpubImage = window.electronAPI?.loadMetadataEpubImage;
    if (typeof loadMetadataEpubImage !== 'function') return;
    try {
      setStatusMessage(text('meta_epub_cover_loading', 'EPUB 표지를 불러오는 중...'));
      const coverDataUrl = await loadMetadataEpubImage(activeItem.filepath, entryName);
      if (!coverDataUrl) throw new Error(text('meta_epub_cover_empty', '선택한 이미지를 표지로 불러오지 못했습니다.'));
      const image = activeEpubImages.find(item => item.name === entryName);
      updateActiveEpubCoverChange({
        type: 'entry',
        entryName,
        label: image?.label || fileNameFromPath(entryName),
      }, coverDataUrl);
      setStatusMessage(text('meta_epub_cover_entry_done', 'EPUB 내부 이미지를 새 표지로 선택했습니다.'));
    } catch (error) {
      const message = error.message || text('meta_epub_cover_failed', 'EPUB 표지 변경 준비에 실패했습니다.');
      setStatusMessage(message);
      showToast?.(message);
    }
  };

  const handleSelectLocalEpubCover = async () => {
    if (!activeItem || activeBookType !== 'book' || !activeIsEpub) return;
    try {
      const filePath = await window.electronAPI?.selectFile?.(
        text('meta_epub_cover_select_file', '표지 이미지 선택'),
        [{ name: 'Images', extensions: ['jpg', 'jpeg', 'png', 'webp', 'gif', 'bmp'] }],
      );
      if (!filePath) return;
      const coverDataUrl = await window.electronAPI?.loadMetadataImageFile?.(filePath);
      if (!coverDataUrl) throw new Error(text('meta_epub_cover_file_empty', '선택한 이미지 파일을 표지로 사용할 수 없습니다.'));
      updateActiveEpubCoverChange({
        type: 'file',
        filePath,
        label: fileNameFromPath(filePath),
      }, coverDataUrl);
      setStatusMessage(text('meta_epub_cover_file_done', '로컬 이미지 파일을 새 표지로 선택했습니다.'));
    } catch (error) {
      const message = error.message || text('meta_epub_cover_failed', 'EPUB 표지 변경 준비에 실패했습니다.');
      setStatusMessage(message);
      showToast?.(message);
    }
  };

  const handleResetEpubCoverChange = () => {
    if (!activeItem || activeBookType !== 'book' || !activeIsEpub) return;
    const filePath = activeItem.filepath || '';
    if (filePath) coverLoadRequestsRef.current.delete(filePath);
    updateActiveEpubCoverChange(null, '');
    setStatusMessage(text('meta_epub_cover_reset_done', 'EPUB 표지 변경을 취소했습니다.'));
  };

    const updateActiveTxtCoverChange = useCallback((coverChange, coverDataUrl = '', { onlyIfEmpty = false } = {}) => {
        if (!activeItem || !activeIsTxt) return;
        coverLoadRequestsRef.current.delete(activeItem.filepath);
        setFileList(prev => trimMetadataCoverCache(prev.map(item => {
            if (item.id !== activeItem.id) return item;
            if (onlyIfEmpty && (
                !shouldAutoUseTxtSearchCover(item)
                || item.textCoverRevision !== activeItem.textCoverRevision
            )) return item;
            return withTxtCoverChange(item, coverChange, coverDataUrl);
        }), activeItem.filepath));
    }, [activeIsTxt, activeItem]);

    const handleSelectLocalTxtCover = async () => {
        if (!activeItem || !activeIsTxt) return;
        try {
            const filePath = await window.electronAPI?.selectFile?.(
                text('txt_cover_choose', '표지 이미지 선택'),
                [{ name: 'Images', extensions: ['jpg', 'jpeg', 'png', 'webp', 'gif', 'bmp'] }],
            );
            if (!filePath) return;
            const coverDataUrl = await window.electronAPI?.loadMetadataImageFile?.(filePath);
            if (!coverDataUrl) throw new Error(text('audio_cover_file_empty', '선택한 이미지를 표지로 사용할 수 없습니다.'));
            updateActiveTxtCoverChange({ type: 'file', filePath, label: fileNameFromPath(filePath) }, coverDataUrl);
            setStatusMessage(text('txt_cover_replace_pending', '저장하면 TXT 표지가 교체됩니다.'));
        } catch (error) {
            const message = error.message || text('txt_cover_failed', 'TXT 표지를 불러오지 못했습니다.');
            setStatusMessage(message);
            showToast?.(message);
        }
    };

    const handleRemoveTxtCover = () => {
        updateActiveTxtCoverChange({ type: 'reset' });
        setStatusMessage(text('txt_cover_remove_pending', '저장하면 TXT 표지가 삭제됩니다.'));
    };

    const handleCancelTxtCoverChange = () => {
        updateActiveTxtCoverChange(null);
        setStatusMessage(text('txt_cover_cancelled', 'TXT 표지 변경을 취소했습니다.'));
    };

  const updateActiveAudioCoverChange = useCallback((coverChange, coverDataUrl = '') => {
    if (!activeItem || activeBookType !== 'audio') return;
    const activeFilePath = activeItem.filepath || '';
    const coverLoadedAt = coverDataUrl ? Date.now() : undefined;
    setFileList(prev => trimMetadataCoverCache(prev.map(item => {
      if (item.id !== activeItem.id) return item;
      const next = { ...item };
      if (coverChange) next.audioCoverChange = coverChange;
      else delete next.audioCoverChange;
      if (coverDataUrl) {
        next.coverDataUrl = coverDataUrl;
        next.coverLoadedAt = coverLoadedAt;
      } else {
        delete next.coverDataUrl;
        delete next.coverLoadedAt;
      }
      return next;
    }), activeFilePath));
  }, [activeBookType, activeItem]);

  const handleSelectLocalAudioCover = async () => {
    if (!activeItem || activeBookType !== 'audio') return;
    try {
      const filePath = await window.electronAPI?.selectFile?.(
        text('audio_cover_select_file', '오디오북 표지 이미지 선택'),
        [{ name: 'Images', extensions: ['jpg', 'jpeg', 'png', 'webp', 'gif', 'bmp'] }],
      );
      if (!filePath) return;
      const coverDataUrl = await window.electronAPI?.loadMetadataImageFile?.(filePath);
      if (!coverDataUrl) throw new Error(text('audio_cover_file_empty', '선택한 이미지를 표지로 사용할 수 없습니다.'));
      updateActiveAudioCoverChange({
        type: 'file',
        filePath,
        label: fileNameFromPath(filePath),
      }, coverDataUrl);
      setStatusMessage(text('audio_cover_replace_pending', '저장하면 오디오북 썸네일이 교체됩니다.'));
    } catch (error) {
      const message = error.message || text('audio_cover_replace_failed', '오디오북 썸네일 교체 준비에 실패했습니다.');
      setStatusMessage(message);
      showToast?.(message);
    }
  };

  const handleResetAudioCoverChange = async () => {
    if (!activeItem || activeBookType !== 'audio') return;
    const filePath = activeItem.filepath || '';
    const resetPersistedOverride = activeItem.audioCoverOverride === true;
    try {
      coverLoadRequestsRef.current.delete(filePath);
      const coverDataUrl = await window.electronAPI?.loadMetadataCover?.(filePath, {
        ignoreAudioCoverOverride: resetPersistedOverride,
      }) || '';
      updateActiveAudioCoverChange(
        resetPersistedOverride
          ? { type: 'reset', label: text('audio_cover_original', '원본 임베디드 표지') }
          : null,
        coverDataUrl,
      );
      setStatusMessage(resetPersistedOverride
        ? text('audio_cover_reset_pending', '저장하면 원본 임베디드 표지로 복원됩니다.')
        : text('audio_cover_change_cancelled', '오디오북 썸네일 변경을 취소했습니다.'));
    } catch (error) {
      const message = error.message || text('audio_cover_reset_failed', '원본 표지를 불러오지 못했습니다.');
      setStatusMessage(message);
      showToast?.(message);
    }
  };

  const handleExportAudioCover = async () => {
    if (!activeItem || activeBookType !== 'audio') return;
    if (!activeItem.coverDataUrl) {
      setStatusMessage(text('audio_cover_export_empty', '저장할 오디오북 썸네일이 없습니다.'));
      return;
    }
    try {
      const result = await window.electronAPI?.exportMetadataCover?.({
        filePath: activeItem.filepath || '',
        coverDataUrl: activeItem.coverDataUrl,
        title: text('audio_cover_export', '오디오북 썸네일 내보내기'),
      });
      if (result?.cancelled) return;
      if (!result?.success) throw new Error(text('audio_cover_export_empty', '저장할 오디오북 썸네일이 없습니다.'));
      const message = text('audio_cover_export_done', '오디오북 썸네일을 저장했습니다.');
      setStatusMessage(message);
      showToast?.(message);
    } catch (error) {
      const message = error.message || text('audio_cover_export_failed', '오디오북 썸네일 저장에 실패했습니다.');
      setStatusMessage(message);
      showToast?.(message);
    }
  };

  const handleUseApiCoverResult = async (result, { autoForEmptyTxt = false } = {}) => {
    if (!canUseApiCover) return;
    const coverUrl = apiResultCoverUrl(result);
    if (!coverUrl) {
      setStatusMessage(text('meta_epub_cover_api_empty', '선택한 검색 결과에 사용할 표지가 없습니다.'));
      return;
    }
    const originalUrl = apiResultCoverUrlForUse(result, apiSearch.apiSource);
        const requestId = apiSearchRequestRef.current;
    try {
      setStatusMessage(text('meta_epub_cover_api_loading', '검색 API 표지를 저장하는 중...'));
      const cached = await window.electronAPI?.cacheMetadataRemoteCover?.(originalUrl);
      if (!cached?.filePath) throw new Error(text('meta_epub_cover_api_failed', '검색 API 표지를 로컬 캐시에 저장하지 못했습니다.'));
        const updateCoverChange = activeBookType === 'audio'
            ? updateActiveAudioCoverChange
            : activeIsTxt ? updateActiveTxtCoverChange : updateActiveEpubCoverChange;
      updateCoverChange({
        type: 'file',
        filePath: cached.filePath,
        label: result?.title || result?.metadata?.Title || fileNameFromPath(cached.filePath),
      }, cached.coverCacheUrl || coverUrl, { onlyIfEmpty: autoForEmptyTxt });
            if (apiSearchRequestRef.current === requestId) closeApiSearch();
        setStatusMessage(activeBookType === 'audio'
            ? text('audio_cover_replace_pending', '저장하면 오디오북 썸네일이 교체됩니다.')
            : activeIsTxt
                ? text('txt_cover_replace_pending', '저장하면 TXT 표지가 교체됩니다.')
                : text('meta_epub_cover_api_done', '검색 API 표지를 새 EPUB 표지로 선택했습니다.'));
    } catch (error) {
      const message = error.message || text('meta_epub_cover_api_failed', '검색 API 표지를 로컬 캐시에 저장하지 못했습니다.');
      setStatusMessage(message);
      showToast?.(message);
    }
  };

  const inferTitleParts = (item) => {
    const inferred = inferMetadataFromArchiveName(
      item.name || item.filepath || '',
      config?.language || config?.lang || 'ko',
    );
    return {
      ...inferred,
      PageCount: item.pageCount ? normalizeMetadataAutoNumber(item.pageCount) : '',
    };
  };

  const applyAutoFieldToSeries = (field) => {
    if (!activeItem) return;
    setFileList(prev => prev.map(item => {
      if (item.group !== activeItem.group || !isSameActiveBookType(item)) return item;
      const inferred = inferTitleParts(item);
      return {
        ...item,
        metadata: applyInferredMetadataField(item.metadata || {}, inferred, field),
      };
    }));
    const messageKey = {
      Title: 't3_msg_auto_title_done',
      Volume: 't3_msg_auto_vol_done',
      Number: 't3_msg_auto_chap_done',
      PageCount: 't3_msg_auto_pages_done',
    }[field];
    if (messageKey) showToast?.({ key: messageKey });
  };

  const handleAutoMatchSeries = async () => {
    if (!activeItem) return;
        const query = metadataSearchQueryForItem(activeItem);
    setSearchQuery(query);
    setIsWorking(true);
    setStatusMessage(text('t3_msg_auto_matching', '시리즈 자동 매칭 중...'));
    try {
      const result = await searchMetadata({
        apiSource,
        query,
        page: 1,
        bookType: activeBookType,
        apiKeys: config?.api_keys || {},
        metadataApiEnabled: config?.metadata_api_enabled,
      }, options => window.electronAPI.fetchMetadata(options));
      if (result?.success === false) {
        setStatusMessage(result.code === 'API_DISABLED'
            ? text('api_provider_disabled', '{api} 검색 소스가 비활성화되어 있습니다.', { api: apiSource })
            : result.code === 'NO_ENABLED_APIS'
                ? text('meta_search_no_enabled_api', '사용 가능한 검색 API가 없습니다.')
                : result.error || text('t3_msg_auto_match_failed', '자동 매칭에 실패했습니다.'));
        return;
      }
      const first = filterMetadataSearchResults(result.results || [], searchSettings[metadataSearchSettingType(activeItem)])[0];
      if (!first) {
        setStatusMessage(text('t3_msg_auto_match_empty', '자동 매칭 결과가 없습니다.'));
        showToast?.(t('t3_msg_no_search_result'));
        return;
      }
            const firstMetadata = metadataFromApiResult(first, {
                bookType: activeBookType,
                isTextMetadata: activeIsTxt,
                query,
            });
      applyMetadataToSeries(firstMetadata);
      setBatchMetadata(pickMetadataFields(
        metadataWithoutExcludedSearchTags(firstMetadata, searchSettings[metadataSearchSettingType(activeItem)], normalizeMetadata),
        currentMetaFieldIds,
        currentMetadataExtraFieldIds,
      ));
      setStatusMessage(text('t3_msg_auto_match_applied', '시리즈 자동 매칭을 적용했습니다.'));
      showToast?.({ key: 't3_msg_auto_match_done' });
    } catch (error) {
      setStatusMessage(text('t3_msg_auto_match_failed_detail', '자동 매칭 실패: {msg}', { msg: error.message }));
    } finally {
      setIsWorking(false);
    }
  };

  const resolveRidiPublishDate = useCallback(async (result) => {
    const bookId = result?.id || result?.b_id;
        const requestId = apiSearchRequestRef.current;
        const resultKey = metadataSearchResultKey(result, '리디북스');
    const existingPubDate = result?.metadata?.PubDate || result?.PubDate;
    const existingIsbn = result?.metadata?.ISBN || result?.ISBN || result?.isbn;
    if (!bookId || (existingPubDate && existingIsbn)) return;

    const detail = typeof window.electronAPI?.fetchRidiBookDetail === 'function'
      ? await window.electronAPI.fetchRidiBookDetail(bookId)
      : { PubDate: await window.electronAPI?.fetchRidiPublishDate?.(bookId) };
        if (apiSearchRequestRef.current !== requestId) return;
    const pubDate = detail?.PubDate || existingPubDate || '';
    const isbn = detail?.ISBN || existingIsbn || '';
    if (!pubDate && !isbn) {
      setApiSearch(prev => ({
        ...prev,
        results: prev.results.map(item => (
                    metadataSearchResultKey(item, prev.apiSource) === resultKey ? { ...item, ridiDetailResolved: true } : item
        )),
      }));
      return;
    }
    const [year = '', month = '', day = ''] = String(pubDate || '').split('-');
    setApiSearch(prev => ({
      ...prev,
      results: prev.results.map(item => (
                metadataSearchResultKey(item, prev.apiSource) === resultKey
          ? {
              ...item,
              ridiDetailResolved: true,
              ISBN: isbn,
              isbn,
              PubDate: pubDate,
              Year: year,
              Month: month ? String(Number(month)) : '',
              Day: day ? String(Number(day)) : '',
              metadata: {
                ...(item.metadata || {}),
                ISBN: isbn,
                PubDate: pubDate,
                Year: year,
                Month: month ? String(Number(month)) : '',
                Day: day ? String(Number(day)) : '',
              },
            }
          : item
      )),
    }));
  }, []);

    const resolveComicVineDetail = useCallback((result) => {
        const bookId = result?.id || result?.ID;
        if (!bookId || result.comicVineDetailResolved) return;
        const requestId = apiSearchRequestRef.current;
        const resultKey = metadataSearchResultKey(result, 'Vine');
        if (comicVineDetailsRef.current.requestId !== requestId) {
            comicVineDetailsRef.current = { requestId, requests: new Map() };
        }
        const requests = comicVineDetailsRef.current.requests;
        if (requests.has(resultKey)) return requests.get(resultKey);
        const updateResult = update => {
            if (apiSearchRequestRef.current !== requestId) return;
            setApiSearch(prev => {
                if (!prev.open || prev.requestId !== requestId) return prev;
                return {
                    ...prev,
                    results: prev.results.map(item => (
                        metadataSearchResultKey(item, prev.apiSource) === resultKey ? update(item) : item
                    )),
                };
            });
        };
        updateResult(item => ({ ...item, comicVineDetailLoading: true, comicVineDetailError: '' }));
        const pending = (async () => {
            try {
                const response = await window.electronAPI?.fetchComicVineDetail?.(bookId, { deferImages: true });
                if (!response?.success || !response.result) {
                    throw new Error(response?.error || text('api_provider_request_failed', 'Comic Vine에 연결하지 못했습니다. 잠시 후 다시 검색하세요.', { api: 'Comic Vine' }));
                }
                updateResult(item => mergeComicVineDetail(item, response.result));
            } catch (error) {
                updateResult(item => ({
                    ...item,
                    comicVineDetailLoading: false,
                    comicVineDetailError: error.message || text('meta_search_failed', '검색에 실패했습니다.'),
                }));
            }
        })();
        requests.set(resultKey, pending);
        return pending;
    }, [text]);

  const handleLoadLatest = async () => {
    if (!activeItem || isWorking || latestMetadataLoadingRef.current) return;
    const title = String(activeItem.metadata?.Title || '').trim();
    if (!title) {
      setStatusMessage(text('t3_msg_load_latest_empty', '불러올 최신권 메타데이터가 없습니다.'));
      showToast?.({ key: 't3_msg_load_latest_empty' });
      return;
    }

    const requestId = latestMetadataRequestRef.current + 1;
    const activeId = activeItem.id;
    latestMetadataRequestRef.current = requestId;
    latestMetadataLoadingRef.current = true;
    setIsWorking(true);
    setStatusMessage(text('t3_msg_load_latest_loading', '라이브러리에서 최신권 메타데이터를 찾는 중...'));
    try {
      const result = await window.electronAPI?.loadLatestSeriesMetadata?.({
        title,
        bookType: activeBookType,
        excludePath: activeItem.filepath || activeItem.path || '',
      });
      if (latestMetadataRequestRef.current !== requestId || selectedFileIdRef.current !== activeId) return;
      if (!result?.metadata) {
        setStatusMessage(text('t3_msg_load_latest_empty', '불러올 최신권 메타데이터가 없습니다.'));
        showToast?.({ key: 't3_msg_load_latest_empty' });
        return;
      }

      const latestBatch = buildLatestMetadataBatch(
        result.metadata,
        currentMetaFieldIds,
        currentMetadataExtraFieldIds,
      );
      if (Object.keys(latestBatch).length === 0) {
        setStatusMessage(text('t3_msg_load_latest_empty', '불러올 최신권 메타데이터가 없습니다.'));
        showToast?.({ key: 't3_msg_load_latest_empty' });
        return;
      }
      setBatchMetadata(latestBatch);
      setStatusMessage(text('t3_msg_load_latest_done', '최신권 메타데이터를 일괄 편집창에 불러왔습니다.'));
      showToast?.({ key: 't3_msg_load_latest_done' });
    } catch (error) {
      if (latestMetadataRequestRef.current !== requestId || selectedFileIdRef.current !== activeId) return;
      const message = text('t3_msg_load_latest_failed', '최신권 메타데이터를 불러오지 못했습니다: {msg}', {
        msg: error?.message || String(error),
      });
      setStatusMessage(message);
      showToast?.(message);
    } finally {
      if (latestMetadataRequestRef.current === requestId) {
        latestMetadataLoadingRef.current = false;
        setIsWorking(false);
      }
    }
  };

  const sanitizeItemForSave = (item) => {
    const itemBookType = resolveBookType(item || {});
    const fieldIds = itemBookType === 'pdf'
      ? PDF_META_FIELD_IDS
      : itemBookType === 'audio'
        ? AUDIOBOOK_SAVE_FIELD_IDS
        : itemBookType === 'book'
          ? (isTxtMetadataItem(item) ? TXT_META_FIELD_IDS : BOOK_META_FIELD_IDS)
          : META_FIELD_IDS;
    const extraFieldIds = itemBookType === 'comic' ? ['ComicZipAddedDate', 'ComicZipModifiedDate'] : [];
    const payload = {
      id: item.id,
      filepath: item.filepath || item.path || '',
      path: item.path || item.filepath || '',
      name: item.name || '',
      checked: item.checked !== false,
      bookType: itemBookType,
      pageCount: item.pageCount || '',
      metadata: pickMetadataFields(item.metadata || {}, fieldIds, extraFieldIds),
    };
    if (itemBookType === 'book' && isEpubFilePath(payload.filepath) && item.epubCoverChange) {
      payload.epubCoverChange = item.epubCoverChange;
    }
    if (isTxtMetadataItem(item)) {
        payload.textContentHash = item.textContentHash || '';
        if (item.txtCoverChange) payload.txtCoverChange = item.txtCoverChange;
    }
    if (itemBookType === 'audio' && item.audioCoverChange) {
      payload.audioCoverChange = item.audioCoverChange;
    }
    return payload;
  };

  const handleSave = async (all = false) => {
    if (saveLockRef.current) return;
    if (!all && activeItem?.metadataWriteSupported === false) {
      const message = activeItem.metadataWriteMessage || t('msg_unsupported_format');
      setStatusMessage(message);
      showToast?.(message);
      return;
    }
    const targets = all
      ? fileList.filter(item => item.checked !== false)
      : activeItem ? [{ ...activeItem, checked: true }] : [];
    const saveTargets = targets.map(sanitizeItemForSave);
    if (saveTargets.length === 0) {
      setStatusMessage(t('msg_no_targets'));
      await window.electronAPI?.showMessage?.({
        type: 'warning',
        title: t('dlg_warn'),
        message: t('msg_no_targets'),
        language: config?.language || config?.lang || 'ko',
      });
      return;
    }

    saveLockRef.current = true;
    setIsWorking(true);
    setTaskPhase('executing');
    setProgress(0);
    setLastResult(null);
    setStatusMessage(t('msg_processing_overlay'));
    window.dispatchEvent(new CustomEvent('bookmanager:reset-task-tabs', {
      detail: { tabs: ['organizer', 'renamer'] },
    }));

    try {
      const result = await window.electronAPI.saveMetadata(saveTargets, {
        lang: config?.language || config?.lang || 'ko',
      });
      setLastResult(result);
      if (result.cancelled && !result.stats?.success?.length) {
        setStatusMessage(t('msg_cancelled'));
        return;
      }
      const success = result.stats?.success?.length || 0;
      const errors = result.stats?.error?.length || 0;
      const skip = result.stats?.skip?.length || 0;
      const completed = success + skip + errors;
      if (success > 0) {
        window.dispatchEvent(new CustomEvent('bookmanager:metadata-saved', {
          detail: {
            paths: result.stats?.successPaths || [],
          },
        }));
        const successfulTxtTargets = successfulTxtMetadataTargets(saveTargets, result.stats?.successPaths);
        if (successfulTxtTargets.length > 0) {
            const targetsByPath = new Map(successfulTxtTargets.map(item => [
                normalizeMetadataFilePath(item.filepath || item.path), item,
            ]));
            const updatesByPath = new Map((result.textMetadataUpdates || []).map(item => [
                normalizeMetadataFilePath(item.filepath || item.path), item,
            ]));
            for (const item of successfulTxtTargets) {
                coverLoadRequestsRef.current.delete(item.filepath || item.path);
            }
            setFileList(prev => prev.map(item => {
                const key = normalizeMetadataFilePath(item.filepath || item.path);
                const savedTarget = targetsByPath.get(key);
                return savedTarget
                    ? applySuccessfulTxtMetadataSave(item, savedTarget, updatesByPath.get(key))
                    : item;
            }));
        }
        const successfulAudioTargets = successfulAudioCoverTargets(
          saveTargets,
          result.stats?.successPaths,
        );
        if (successfulAudioTargets.length > 0) {
          const changesByPath = new Map(successfulAudioTargets.map(item => [
            normalizeMetadataFilePath(item.filepath || item.path),
            item.audioCoverChange,
          ]));
          for (const item of successfulAudioTargets) {
            coverLoadRequestsRef.current.delete(item.filepath || item.path);
          }
          setFileList(prev => prev.map(item => {
            const filePath = item.filepath || item.path;
            const coverChange = changesByPath.get(normalizeMetadataFilePath(filePath));
            if (!coverChange) return item;
            const next = {
              ...item,
              audioCoverOverride: false,
              coverOverridePath: '',
            };
            delete next.audioCoverChange;
            if (coverChange.type === 'reset') {
              delete next.coverDataUrl;
              delete next.coverLoadedAt;
            }
            return next;
          }));
        }
      }
        const savedGroupTargets = savedMetadataTargets(targets, result.stats, normalizeMetadataFilePath);
        if (savedGroupTargets.length) {
            const committed = new Map(savedGroupTargets.map(item => [item.id, item]));
            setFileList(prev => prev.map(item => {
                const target = committed.get(item.id);
                if (!target) return item;
                const next = { ...item, savedMetadata: isTxtMetadataItem(item) ? item.metadata : target.metadata };
                if (target.epubCoverChange && item.epubCoverChange === target.epubCoverChange) {
                    delete next.epubCoverChange;
                }
                return next;
            }));
        }
      rememberSeriesGroupOptions(savedGroupTargets.map(item => item.metadata?.SeriesGroup));
      const message = result.cancelled
        ? t('msg_cancelled')
        : all
          ? t('t3_msg_save_all_done', { success_count: success, fail_count: errors })
          : (errors ? `${t('msg_failed')}: ${result.stats.error.join(' / ')}` : t('t3_msg_save_single_done'));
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
        language: config?.language || config?.lang || 'ko',
      });
    } finally {
      saveLockRef.current = false;
      setProgress(0);
      setStatusMessage(t('status_wait'));
      setIsWorking(false);
      setTaskPhase('idle');
    }
  };

    const isSequenceStepperField = (fieldId) => (
        ['Number', 'AlternateNumber', 'StoryArcNumber'].includes(fieldId)
        || (fieldId === 'Volume' && activeBookType !== 'comic')
    );
    const canBumpField = (fieldId, value) => (
        !isSequenceStepperField(fieldId) || stepMetadataSequence(value, 1) !== null
    );

  const bumpField = (fieldId, delta, target = 'active') => {
    const source = target === 'batch' ? batchMetadata : activeItem?.metadata;
    const rawValue = source?.[fieldId];
        if (isSequenceStepperField(fieldId)) {
            const next = stepMetadataSequence(rawValue, delta);
            if (next === null) return;
            if (target === 'batch') updateBatchMetadata(fieldId, next);
            else updateActiveMetadata(fieldId, next);
            return;
        }
    const dateDefaults = { Year: new Date().getFullYear(), Month: new Date().getMonth() + 1, Day: new Date().getDate() };
    const current = Number.parseInt(rawValue, 10);
    const base = Number.isFinite(current) ? current : (dateDefaults[fieldId] || 0);
    const next = clampMetadataNumber(fieldId, base + delta);
    if (target === 'batch') updateBatchMetadata(fieldId, String(next));
    else updateActiveMetadata(fieldId, String(next));
  };

  useEffect(() => {
    const handleDelete = async (event) => {
        if (metadataTabRef.current?.closest('[hidden]')) return;
        if (event.isComposing || event.keyCode === 229 || document.querySelector('.ui-command-layer, .ui-palette-menu, .workspace-language-menu[data-menu-state="open"], .result-log-overlay, .app-container[data-suspended], .meta-search-settings-dialog[open]')) return;
      if (event.key !== 'Delete' || apiSearch.open || isWorking || isMetadataTextInput(event.target)) return;
      if (!selectedFileId && !selectedGroup) return;
      event.preventDefault();
      if (selectedGroup) {
        const response = await window.electronAPI?.showMessage?.({
          type: 'question',
          title: t('dlg_warn'),
          message: t('t3_msg_delete_series_group'),
          buttons: 'yes-no',
          defaultChoice: 'no',
          language: config?.language || config?.lang || 'ko',
        });
        if (response !== 'yes') return;
      }
      setFileList(prev => {
        const removedIds = selectedGroup
          ? prev.filter(item => item.group === selectedGroup).map(item => item.id)
          : [selectedFileId];
        const nextId = adjacentSelectionAfterRemoval(prev, removedIds, selectedFileId);
        setSelectedFileId(nextId);
        setSelectedGroup('');
        const removed = new Set(removedIds);
        const next = prev.filter(item => !removed.has(item.id));
        setBatchMetadataByFileId(values => retainMetadataDrafts(values, removedIds));
        const retainedPaths = new Set(next.map(item => item.filepath));
        setEpubImagesByFilePath(images => Object.fromEntries(
            Object.entries(images).filter(([filePath]) => retainedPaths.has(filePath)),
        ));
        return next;
      });
    };
    window.addEventListener('keydown', handleDelete, true);
    return () => window.removeEventListener('keydown', handleDelete, true);
  }, [apiSearch.open, config?.lang, config?.language, isWorking, selectedFileId, selectedGroup, t]);

  useEffect(() => {
    const handleMetadataTreeKeyDown = (event) => {
        if (metadataTabRef.current?.closest('[hidden]')) return;
        if (event.isComposing || event.keyCode === 229 || document.querySelector('.ui-command-layer, .ui-palette-menu, .workspace-language-menu[data-menu-state="open"], .result-log-overlay, .app-container[data-suspended], .meta-search-settings-dialog[open]')) return;
      if (!['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(event.key)) return;
      const treeIsActive = isMetadataTreeTarget(event.target) || metadataTreeKeyboardActiveRef.current;
      if (
        apiSearch.open
        || event.defaultPrevented
        || event.repeat
        || isWorking
        || isMetadataTextInput(event.target)
        || !treeIsActive
        || event.ctrlKey
        || event.metaKey
        || event.altKey
        || event.shiftKey
      ) {
        return;
      }
      if (visibleTreeNodes.length === 0) return;

      event.preventDefault();
      event.stopPropagation();

      if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
        const currentIndex = visibleTreeNodes.findIndex(node => metadataTreeNodeKey(node) === selectedTreeKey);
        const nextIndex = currentIndex === -1
          ? (event.key === 'ArrowUp' ? visibleTreeNodes.length - 1 : 0)
          : event.key === 'ArrowUp'
            ? Math.max(0, currentIndex - 1)
            : Math.min(visibleTreeNodes.length - 1, currentIndex + 1);
        selectTreeNode(visibleTreeNodes[nextIndex]);
        return;
      }

      const selectedNode = visibleTreeNodes.find(node => metadataTreeNodeKey(node) === selectedTreeKey);
      if (!selectedNode) return;

      if (event.key === 'ArrowLeft') {
        if (selectedNode.type === 'group') {
          setGroupCollapsed(selectedNode.groupName, true);
        } else {
          setSelectedGroup(selectedNode.groupName);
          setSelectedFileId(null);
          setGroupCollapsed(selectedNode.groupName, true);
        }
        return;
      }

      if (event.key === 'ArrowRight' && selectedNode.type === 'group') {
        setGroupCollapsed(selectedNode.groupName, false);
      }
    };

    window.addEventListener('keydown', handleMetadataTreeKeyDown, true);
    return () => window.removeEventListener('keydown', handleMetadataTreeKeyDown, true);
  }, [apiSearch.open, isWorking, selectTreeNode, selectedTreeKey, setGroupCollapsed, visibleTreeNodes]);

  useEffect(() => {
    const handleAppAction = (event) => {
      if (event.detail?.activeTab !== 'metadata') return;
      const action = event.detail?.action;
      if (isWorking) return;
      if (action === 'add-folder') handleSelectFolder();
      else if (action === 'add-file') handleSelectFiles();
      else if (action === 'drop-paths' || action === 'load-paths') {
            const paths = event.detail?.paths;
            if (!paths?.length) return;
            const replace = action === 'drop-paths' && event.detail?.dropMode === 'replace';
            analyzePaths(paths, replace ? handleClear : undefined);
        }
      else if (action === 'remove-selected') handleRemoveChecked();
      else if (action === 'clear-all') handleClear();
      else if (action === 'toggle-all') handleToggleAllChecked(event.detail.targetChecked);
    };

    window.addEventListener('bookmanager:action', handleAppAction);
    return () => window.removeEventListener('bookmanager:action', handleAppAction);
  }, [analyzePaths, handleClear, handleRemoveChecked, handleSelectFiles, handleSelectFolder, handleToggleAllChecked, isWorking]);

  useEffect(() => {
    const handleShortcut = (event) => {
        if (metadataTabRef.current?.closest('[hidden]')) return;
        if (event.isComposing || event.keyCode === 229 || document.querySelector('.ui-command-layer, .ui-palette-menu, .workspace-language-menu[data-menu-state="open"], .result-log-overlay, .app-container[data-suspended], .meta-search-settings-dialog[open]')) return;
      if (apiSearch.open || event.defaultPrevented || event.repeat) return;
      const code = shortcutCode(event);
      if (hasPrimaryModifier(event) && !event.altKey && code === 'KeyF') {
        event.preventDefault();
        event.stopPropagation();
        apiSearchInputRef.current?.focus();
        return;
      }

      const isSaveShortcut = hasPrimaryModifier(event) && !event.altKey;

      if (isSaveShortcut && code === 'KeyS') {
        event.preventDefault();
        event.stopPropagation();
        if (isWorking) return;
        if (event.shiftKey) {
          if (checkedCount > 0) handleSave(true);
        } else if (activeItem) {
          handleSave(false);
        }
        return;
      }

      if (event.ctrlKey || event.metaKey || event.altKey || event.shiftKey || isMetadataTextInput(event.target) || isWorking) return;
      if (code === 'KeyS' && searchQuery.trim()) {
        event.preventDefault();
        event.stopPropagation();
        handleSearchApi(1);
      } else if (code === 'KeyD' && activeItem) {
        event.preventDefault();
        event.stopPropagation();
        handleLoadLatest();
      } else if (code === 'KeyX' && activeItem) {
        event.preventDefault();
        event.stopPropagation();
        handleApplyBatchToActive();
      } else if (code === 'KeyC' && activeItem) {
        event.preventDefault();
        event.stopPropagation();
        handleApplyBatchToSeries();
      }
    };

    window.addEventListener('keydown', handleShortcut, true);
    return () => window.removeEventListener('keydown', handleShortcut, true);
  }, [activeItem, apiSearch.open, apiSource, applyEmpty, batchMetadata, checkedCount, config?.api_keys, fileList, isWorking, searchQuery]);

  const renderFieldInput = (field, value, onChange, className = 'meta-input') => {
    if (field.type === 'textarea') {
      if (field.id === 'Summary') {
        return <AutoHeightTextarea className={className} value={value ?? ''} onChange={onChange} />;
      }
      return <textarea className={className} rows="3" value={value ?? ''} onChange={event => onChange(event.target.value)} />;
    }
    if (field.type === 'select') {
      if (isSearchableSelectField(field.id, activeBookType)) {
        const options = field.id === 'SeriesGroup'
          ? seriesGroupOptions
          : field.id === 'Publisher'
            ? publisherSelectOptions
            : field.options;
        return (
          <SearchableSelect
            className={className}
            value={value ?? ''}
            options={uniqueSelectOptions(options, value)}
            optionLabel={option => optionLabel(field, option)}
            allowCustom={field.id === 'SeriesGroup' || field.id === 'Publisher' || field.id === 'AgeRating'}
            onChange={onChange}
          />
        );
      }
      const options = uniqueSelectOptions(field.options, value);
      return (
        <select className={className} value={value ?? ''} onChange={event => onChange(event.target.value)}>
          {options.map(option => <option key={option} value={option}>{optionLabel(field, option)}</option>)}
        </select>
      );
    }
    return (
      <input
        type="text"
        inputMode={field.type === 'decimal' ? 'decimal' : field.type === 'number' ? 'numeric' : undefined}
        className={className}
        value={value ?? ''}
        onChange={event => onChange(event.target.value)}
        onBlur={event => {
            const nextValue = event.target.value.trim();
            if (activeBookType === 'comic' && field.id === 'Volume') {
                const integer = /^[+-]?\d+$/.test(nextValue) ? Number(nextValue) : NaN;
                const validInteger = Number.isInteger(integer) && integer >= -2147483648 && integer <= 2147483647;
                onChange(validInteger ? String(integer) : nextValue);
                return;
            }
            if (!nextValue) return;
            if (field.type === 'number') {
                onChange(clampMetadataNumber(field.id, nextValue));
            } else if (field.type === 'decimal' || (activeBookType !== 'comic' && isDecimalMetadataField(field.id))) {
                onChange(normalizeMetadataDecimal(nextValue));
            }
        }}
      />
    );
  };

    const renderCopyButtons = (onCopyToOriginal, onCopyToBatch, label) => {
        const toOriginalLabel = `${label}: ${t('t3_tt_copy_field_to_orig')}`;
        const toBatchLabel = `${label}: ${t('t3_tt_copy_field_to_batch')}`;
        return (
            <div className="meta-col-btn">
                <button
                    type="button"
                    className="meta-copy-btn"
                    title={toOriginalLabel}
                    aria-label={toOriginalLabel}
                    onClick={onCopyToOriginal}
                    disabled={!activeItem}
                >
                    <UiIcon name="ArrowLeft" size={14} />
                </button>
                <button
                    type="button"
                    className="meta-copy-btn"
                    title={toBatchLabel}
                    aria-label={toBatchLabel}
                    onClick={onCopyToBatch}
                    disabled={!activeItem}
                >
                    <UiIcon name="ArrowRight" size={14} />
                </button>
            </div>
        );
    };

  const renderFieldRows = (fields) => (
    fields.map((field) => (
      <div className={`meta-form-row ${field.type === 'textarea' ? 'tall' : ''}`} key={field.id} data-meta-field={field.id}>
        <div className="meta-col-label">{fieldLabel(field)}</div>
        <div className="meta-col-my meta-field-with-stepper">
          {renderFieldInput(field, activeItem?.metadata?.[field.id] ?? '', value => updateActiveMetadata(field.id, value))}
          {(field.type === 'number' || isSequenceStepperField(field.id)) && (
            <div className="meta-stepper">
                <button type="button" aria-label={`${fieldLabel(field)} −`} onClick={() => bumpField(field.id, -1)} disabled={!activeItem || !canBumpField(field.id, activeItem.metadata?.[field.id])}><UiIcon name="Minus" size={15} /></button>
                <button type="button" aria-label={`${fieldLabel(field)} +`} onClick={() => bumpField(field.id, 1)} disabled={!activeItem || !canBumpField(field.id, activeItem.metadata?.[field.id])}><UiIcon name="Plus" size={15} /></button>
            </div>
          )}
        </div>
        {renderCopyButtons(() => handleCopyField(field.id), () => handleCopyFieldToBatch(field.id), fieldLabel(field))}
        <div className="meta-col-res meta-field-with-stepper">
          {renderFieldInput(field, batchMetadata[field.id] ?? '', value => updateBatchMetadata(field.id, value), 'meta-input res')}
          {(field.type === 'number' || isSequenceStepperField(field.id)) && (
            <div className="meta-stepper">
                <button type="button" aria-label={`${fieldLabel(field)} −`} onClick={() => bumpField(field.id, -1, 'batch')} disabled={!canBumpField(field.id, batchMetadata[field.id])}><UiIcon name="Minus" size={15} /></button>
                <button type="button" aria-label={`${fieldLabel(field)} +`} onClick={() => bumpField(field.id, 1, 'batch')} disabled={!canBumpField(field.id, batchMetadata[field.id])}><UiIcon name="Plus" size={15} /></button>
            </div>
          )}
        </div>
      </div>
    ))
  );

  const renderDualTextarea = (fieldId, label, placeholder = text('enter_after_input', '입력 후 Enter...'), options = {}) => {
    const showLabel = options.showLabel !== false;
    return (
      <div className={`meta-tag-editor ${showLabel ? '' : 'no-label'}`.trim()}>
        {showLabel && <div className="meta-tag-label">{label}</div>}
        <div className="meta-tag-columns">
          <TagInput
            className="meta-input meta-tag-box"
            placeholder={placeholder}
            value={activeItem?.metadata?.[fieldId] || ''}
            onChange={value => updateActiveMetadata(fieldId, value)}
            disabled={!activeItem}
          />
          {renderCopyButtons(() => handleCopyField(fieldId), () => handleCopyFieldToBatch(fieldId), label)}
          <TagInput
            className="meta-input res meta-tag-box"
            placeholder={placeholder}
            value={batchMetadata[fieldId] || ''}
            onChange={value => updateBatchMetadata(fieldId, value)}
          />
        </div>
        <button
          className="meta-series-apply-btn"
          onClick={() => {
            if (!activeItem) return;
            const value = batchMetadata[fieldId] || activeItem.metadata?.[fieldId] || '';
            setFileList(prev => prev.map(item => item.group === activeItem.group && isSameActiveBookType(item) ? {
              ...item,
              metadata: { ...(item.metadata || {}), [fieldId]: value },
            } : item));
          }}
          disabled={!activeItem}
        >
          <UiIcon name="Layers" size={15} />{t('t3_btn_apply_series_tag')}
        </button>
      </div>
    );
  };

  const updateActiveGenreTags = (value) => {
    if (!activeItem) return;
    updateItem(activeItem.id, item => ({
      ...item,
      metadata: applyCombinedGenreTagsValue(item.metadata || {}, value),
    }));
  };

  const updateBatchGenreTags = (value) => {
    setBatchMetadata(prev => applyCombinedGenreTagsValue(prev || {}, value));
  };

  const handleCopyGenreTags = () => {
    if (!activeItem) return;
    const value = combinedGenreTagsValue(batchMetadata);
    if (!applyEmpty && !value.trim()) return;
    updateActiveGenreTags(value);
  };

    const handleCopyGenreTagsToBatch = () => {
        if (!activeItem) return;
        updateBatchGenreTags(combinedGenreTagsValue(activeItem.metadata));
    };

  const toggleCombinedTagValue = (option) => {
    const values = new Set(splitTagValues(combinedGenreTagsValue(activeItem?.metadata)));
    if (values.has(option)) values.delete(option);
    else values.add(option);
    updateActiveGenreTags(joinTagValues([...values]));
  };

  const renderCombinedChoiceGrid = (options) => {
    const activeValues = new Set(splitTagValues(combinedGenreTagsValue(activeItem?.metadata)));
    return (
      <div className="meta-choice-grid">
        {options.map(option => (
          <label key={option} className="meta-choice">
            <input
              type="checkbox"
              checked={activeValues.has(option)}
              onChange={() => toggleCombinedTagValue(option)}
              disabled={!activeItem}
            />
            {option}
          </label>
        ))}
      </div>
    );
  };

  const renderCombinedGenreTags = (label, options, placeholder = text('enter_after_input', '입력 후 Enter...')) => (
    <>
      <div className="meta-choice-row">
        <div className="meta-tag-label">{label}</div>
        {renderCombinedChoiceGrid(options)}
      </div>
      <div className="meta-tag-editor no-label">
        <div className="meta-tag-columns">
          <TagInput
            className="meta-input meta-tag-box"
            placeholder={placeholder}
            value={combinedGenreTagsValue(activeItem?.metadata)}
            onChange={updateActiveGenreTags}
            disabled={!activeItem}
          />
          {renderCopyButtons(handleCopyGenreTags, handleCopyGenreTagsToBatch, label)}
          <TagInput
            className="meta-input res meta-tag-box"
            placeholder={placeholder}
            value={combinedGenreTagsValue(batchMetadata)}
            onChange={updateBatchGenreTags}
          />
        </div>
        <button
          className="meta-series-apply-btn"
          onClick={() => {
            if (!activeItem) return;
            const value = combinedGenreTagsValue(batchMetadata) || combinedGenreTagsValue(activeItem.metadata);
            const split = splitCombinedGenreTags(value);
            setFileList(prev => prev.map(item => item.group === activeItem.group && isSameActiveBookType(item) ? {
              ...item,
              metadata: { ...(item.metadata || {}), ...split },
            } : item));
          }}
          disabled={!activeItem}
        >
          <UiIcon name="Layers" size={15} />{t('t3_btn_apply_series_tag')}
        </button>
      </div>
    </>
  );

  const renderChoiceGrid = (fieldId, options) => {
    const activeValues = new Set(getCommaValues(activeItem?.metadata?.[fieldId]));
    return (
      <div className="meta-choice-grid">
        {options.map(option => (
          <label key={option} className="meta-choice">
            <input
              type="checkbox"
              checked={activeValues.has(option)}
              onChange={() => toggleCommaValue('active', fieldId, option)}
              disabled={!activeItem}
            />
            {option}
          </label>
        ))}
      </div>
    );
  };

  const renderSeparatedTagField = (fieldId, label, options, placeholder = text('enter_after_input', '입력 후 Enter...')) => (
    <>
      <div className="meta-choice-row">
        <div className="meta-tag-label">{label}</div>
        {renderChoiceGrid(fieldId, options)}
      </div>
      {renderDualTextarea(fieldId, label, placeholder, { showLabel: false })}
    </>
  );

  const scrollToSection = (sectionId) => {
    setActiveSection(sectionId);
    const section = sectionRefs.current[sectionId];
    const scroller = formScrollRef.current;
    if (!section || !scroller) return;
    scroller.scrollTo({ top: section.offsetTop - 8, behavior: isMotionReduced() ? 'instant' : 'smooth' });
  };

  const syncActiveSection = () => {
    const scroller = formScrollRef.current;
    if (!scroller) return;
    let nextSection = currentSectionTabs[0].id;
    for (const section of currentSectionTabs) {
      const node = sectionRefs.current[section.id];
      if (node && node.offsetTop <= scroller.scrollTop + 90) nextSection = section.id;
    }
    setActiveSection(nextSection);
  };

  const renderAllSections = () => {
    const renderTxtCoverField = () => {
        if (!activeIsTxt || !activeItem) return null;
        const pendingReset = activeItem.txtCoverChange?.type === 'reset';
        const pendingCoverName = activeItem.txtCoverChange?.label
            || fileNameFromPath(activeItem.txtCoverChange?.filePath);
        const hasCover = Boolean(activeItem.coverDataUrl || activeItem.textCoverPath || activeItem.coverOverridePath);
        return (
            <div className="meta-form-row meta-epub-cover-row">
                <div className="meta-col-label">{text('txt_cover_label', '표지')}</div>
                <div className="meta-epub-cover-field">
                    <div className="meta-epub-cover-thumb-box meta-cover-slot">
                        <CoverArtwork src={activeItem.coverDataUrl} className="meta-cover-image" fallbackAlt={text('txt_cover_empty', '등록된 표지가 없습니다.')} onLoad={fitMetadataCover} smooth />
                    </div>
                    <div className="meta-epub-cover-tools">
                        <div className="meta-epub-cover-buttons">
                            <button type="button" className="meta-btn" onClick={handleSelectLocalTxtCover} disabled={isWorking}>
                                <UiIcon name="FilePlus2" size={15} />
                                <span>{text('txt_cover_choose', '표지 이미지 선택')}</span>
                            </button>
                            <button type="button" className="meta-btn meta-remove-cover" onClick={handleRemoveTxtCover} disabled={isWorking || pendingReset || !hasCover}>
                                <UiIcon name="Trash2Outline" size={15} />
                                <span>{text('txt_cover_remove', '표지 삭제')}</span>
                            </button>
                            <button type="button" className="meta-btn" onClick={handleCancelTxtCoverChange} disabled={isWorking || !activeItem.txtCoverChange}>
                                <UiIcon name="RotateCcw" size={15} />
                                <span>{text('txt_cover_cancel', '변경 취소')}</span>
                            </button>
                        </div>
                        <div className="meta-epub-cover-status" title={pendingCoverName || undefined}>
                            {pendingReset
                                ? text('txt_cover_remove_pending', '저장하면 TXT 표지가 삭제됩니다.')
                                : activeItem.txtCoverChange
                                    ? `${text('txt_cover_replace_pending', '저장하면 TXT 표지가 교체됩니다.')} ${pendingCoverName}`
                                    : hasCover ? text('txt_cover_saved', '저장된 TXT 표지를 사용합니다.') : text('txt_cover_empty', '등록된 표지가 없습니다.')}
                        </div>
                    </div>
                </div>
            </div>
        );
    };

    const renderEpubCoverField = () => {
      if (activeBookType !== 'book' || !activeIsEpub || !activeItem) return null;
      const pendingCoverName = activeItem.epubCoverChange?.label
        || activeItem.epubCoverChange?.entryName
        || fileNameFromPath(activeItem.epubCoverChange?.filePath);
      const coverResolution = activeItem.coverDataUrl ? activeItem.epubCoverResolution : null;
      const handleCoverImageLoad = (event) => {
        fitMetadataCover(event);
        const { naturalWidth, naturalHeight } = event.currentTarget;
        if (!naturalWidth || !naturalHeight) return;
        updateItem(activeItem.id, item => {
          if (
            item.epubCoverResolution?.width === naturalWidth
            && item.epubCoverResolution?.height === naturalHeight
          ) {
            return item;
          }
          return {
            ...item,
            epubCoverResolution: {
              width: naturalWidth,
              height: naturalHeight,
            },
          };
        });
      };
      return (
        <div className="meta-form-row meta-epub-cover-row">
          <div className="meta-col-label">{text('meta_epub_cover_label', '표지')}</div>
          <div className="meta-epub-cover-field">
            <div className="meta-epub-cover-thumb-box meta-cover-slot">
                <CoverArtwork src={activeItem.coverDataUrl} className="meta-cover-image" fallbackAlt={text('meta_epub_cover_missing', '등록된 표지가 없습니다.')} onLoad={handleCoverImageLoad} smooth />
            </div>
            <div className="meta-epub-cover-tools">
              <select
                className="meta-epub-cover-select meta-input"
                data-menu-max-width="520"
                aria-label={text('meta_epub_cover_select_internal', 'EPUB 내부 이미지 선택')}
                value={activeItem.epubCoverChange?.type === 'entry' ? activeItem.epubCoverChange.entryName : ''}
                onChange={event => handleSelectEpubCoverEntry(event.target.value)}
                disabled={isWorking || activeEpubImageState.loading || activeEpubImages.length === 0}
              >
                <option value="">
                  {activeEpubImageState.loading
                    ? text('meta_epub_images_loading', 'EPUB 이미지 로드 중...')
                    : text('meta_epub_cover_select_internal', 'EPUB 내부 이미지 선택')}
                </option>
                {activeEpubImages.map(image => (
                  <option key={image.name} value={image.name}>
                    {image.isCover
                      ? `${image.label} (${text('meta_epub_current_cover', '현재 표지')})`
                      : image.label}
                  </option>
                ))}
              </select>
              <div className="meta-epub-cover-buttons">
                <button
                  type="button"
                  className="meta-btn"
                  onClick={handleSelectLocalEpubCover}
                  disabled={isWorking}
                  title={text('meta_epub_cover_file', '로컬 이미지 선택')}
                >
                  <UiIcon name="FilePlus2" size={15} />
                  <span>{text('meta_epub_cover_file_short', '파일')}</span>
                </button>
                <button
                  type="button"
                  className="meta-btn"
                  onClick={handleResetEpubCoverChange}
                  disabled={isWorking || !activeItem.epubCoverChange}
                  title={text('meta_epub_cover_reset', '표지 변경 취소')}
                >
                  <UiIcon name="RotateCcw" size={15} />
                  <span>{text('meta_epub_cover_reset_short', '원본')}</span>
                </button>
              </div>
              <div className={`meta-epub-cover-status ${activeEpubImageState.error ? 'error' : ''}`} title={activeEpubImageState.error || pendingCoverName || undefined}>
                {activeEpubImageState.error
                  || (activeItem.epubCoverChange
                    ? `${text('meta_epub_cover_pending_prefix', '저장 시 표지 변경')}: ${pendingCoverName}`
                    : activeItem.coverDataUrl ? text('meta_epub_cover_original', '저장된 EPUB 표지를 사용합니다.') : text('meta_epub_cover_missing', '등록된 표지가 없습니다.'))}
              </div>
              {activeItem.coverDataUrl && <div className="meta-epub-cover-resolution">
                <span>{text('meta_epub_cover_resolution', '해상도')}</span>
                <strong>
                  {coverResolution?.width && coverResolution?.height
                    ? `${coverResolution.width} × ${coverResolution.height}`
                    : text('meta_epub_cover_resolution_unknown', '확인 중')}
                </strong>
              </div>}
            </div>
          </div>
        </div>
      );
    };

    const renderAudioCoverField = () => {
      if (activeBookType !== 'audio' || !activeItem) return null;
      const pendingCoverName = activeItem.audioCoverChange?.label
        || fileNameFromPath(activeItem.audioCoverChange?.filePath);
      const pendingReset = activeItem.audioCoverChange?.type === 'reset';
      return (
        <div className="meta-form-row meta-epub-cover-row meta-audio-cover-row">
          <div className="meta-col-label">{text('audio_cover_label', '썸네일')}</div>
          <div className="meta-epub-cover-field">
            <div className="meta-epub-cover-thumb-box meta-cover-slot">
                <CoverArtwork src={activeItem.coverDataUrl} className="meta-cover-image" fallbackAlt={t('audio_no_cover')} onLoad={fitMetadataCover} smooth />
            </div>
            <div className="meta-epub-cover-tools">
              <div className="meta-epub-cover-buttons">
                <button
                  type="button"
                  className="meta-btn"
                  onClick={handleExportAudioCover}
                  disabled={isWorking || !activeItem.coverDataUrl}
                  data-tooltip={t(activeItem.coverDataUrl ? 't3_tt_audio_cover_export' : 't3_tt_audio_cover_export_empty')}
                >
                  <UiIcon name="Download" size={15} />
                  <span>{text('audio_cover_export_short', '이미지 내보내기')}</span>
                </button>
                <button
                  type="button"
                  className="meta-btn"
                  onClick={handleSelectLocalAudioCover}
                  disabled={isWorking || !activeMetadataWriteSupported}
                  data-tooltip={activeMetadataWriteSupported
                      ? t('t3_tt_audio_cover_find')
                      : activeMetadataWriteMessage || t('metadata_audio_write_unsupported')}
                >
                  <UiIcon name="FilePlus2" size={15} />
                  <span>{text('audio_cover_replace_short', '이미지 찾기')}</span>
                </button>
                <button
                  type="button"
                  className="meta-btn"
                  onClick={handleResetAudioCoverChange}
                  disabled={isWorking || !activeMetadataWriteSupported || pendingReset || (!activeItem.audioCoverChange && !activeItem.audioCoverOverride)}
                  title={text('audio_cover_reset', '원본 임베디드 표지로 복원')}
                >
                  <UiIcon name="RotateCcw" size={15} />
                  <span>{text('audio_cover_reset_short', '원본')}</span>
                </button>
              </div>
              <div className="meta-epub-cover-status" title={pendingCoverName || undefined}>
                {pendingReset
                  ? text('audio_cover_reset_pending', '저장하면 원본 임베디드 표지로 복원됩니다.')
                  : activeItem.audioCoverChange
                    ? `${text('audio_cover_pending_prefix', '저장 시 썸네일 교체')}: ${pendingCoverName}`
                    : activeItem.audioCoverOverride
                      ? text('audio_cover_custom_active', '사용자 지정 썸네일을 사용하고 있습니다.')
                      : activeItem.coverDataUrl ? text('audio_cover_embedded_active', '오디오 파일의 임베디드 표지를 사용합니다.') : t('audio_no_cover')}
              </div>
            </div>
          </div>
        </div>
      );
    };

    const editorProps = {
      fields: currentMetadataConfig.fields,
      combinedTagOptions,
      genreOptions,
      renderCombinedGenreTags,
      renderCoverField: activeBookType === 'audio' ? renderAudioCoverField : activeIsTxt ? renderTxtCoverField : renderEpubCoverField,
        isTextMetadata: activeIsTxt,
        storageNotice: activeIsTxt ? text('txt_metadata_storage_note', '메타데이터는 앱 DB에, 표지는 TXT 전용 폴더에 저장됩니다. 내용이 같은 파일은 이름이나 경로가 바뀌어도 다시 추가하거나 스캔하면 연결됩니다.') : '',
        originalColumnLabel: activeIsTxt ? text('txt_metadata_column', 'DB 메타데이터') : undefined,
      renderChoiceGrid,
      renderDualTextarea,
      renderFieldRows,
      renderSeparatedTagField,
      sectionLabel,
      sectionRefs,
      sectionTabs: currentSectionTabs,
      tagOptions,
      t,
    };
    if (activeBookType === 'pdf') {
      return <PdfMetadataEditor key={`pdf-${activeItem?.id || 'none'}`} {...editorProps} />;
    }
    if (activeBookType === 'audio') {
      return <AudiobookMetadataEditor key={`audio-${activeItem?.id || 'none'}`} {...editorProps} />;
    }
    return activeBookType === 'book'
      ? <BookMetadataEditor key={`book-${activeItem?.id || 'none'}`} {...editorProps} />
      : <ComicMetadataEditor key={`comic-${activeItem?.id || 'none'}`} {...editorProps} />;
  };

  return (
    <div ref={metadataTabRef} className="metadata-tab">
      {fileList.length === 0 ? (
        <div className="meta-empty-drop">
            <ArchiveEmpty image={dragDropImage} title={t('tab3')} note={t('workspace.metaType')}
                onFolder={handleSelectFolder} onFiles={handleSelectFiles} t={t} />
        </div>
      ) : (
      <>
      <aside className="meta-left-panel">
        <button
          type="button"
          className={`meta-tree-toggle-all ${allItemsChecked ? 'active' : ''}`}
          aria-pressed={allItemsChecked || (checkedCount > 0 ? 'mixed' : false)}
          onClick={() => handleToggleAllChecked(!allItemsChecked)}
          disabled={fileList.length === 0 || isWorking}
          title={t('toggle_all')}
        >
          <span className="meta-tree-toggle-label">
            <UiIcon name="ListTree" size={17} />
            <span>{t('workspace.metaTaskList')}</span>
            <small>{fileList.length.toLocaleString()}</small>
          </span>
          <span className="meta-tree-toggle-count">{t('workspace.metaCheck', [checkedCount.toLocaleString()])}</span>
        </button>

        <div className="meta-summary" title={activeItem?.filepath || selectedGroup || undefined}>
            <div className="meta-preview-img-box meta-cover-slot">
                {activeItem ? (
                    <CoverArtwork src={activeItem.coverDataUrl} className="meta-cover-image" smooth onLoad={fitMetadataCover}
                        fallbackAlt={activeBookType === 'audio' ? t('audio_no_cover')
                            : activeIsTxt ? text('txt_cover_empty', '등록된 표지가 없습니다.') : t('no_image')} />
                ) : (
                    <CoverArtwork isDirectory className="meta-cover-image" />
                )}
            </div>
            {activeItem ? (
                <div>
                    <strong>{activeItem.name}</strong>
                    <span>
                        {t(`metadata_search_settings.${metadataSearchSettingType(activeItem)}`)}
                        {activeItem.pageCount > 0 && activeBookType !== 'audio' && <> · {formatQueueCount(t, language, 'numPages', activeItem.pageCount)}</>}
                    </span>
                    <span>{activeBookType === 'comic' ? 'ComicInfo' : activeItem.name.split('.').pop().toUpperCase()} · {metadataModifiedDate(activeItem).slice(0, 10)}</span>
                    {!activeMetadataWriteSupported && <b>{activeMetadataWriteMessage || t('msg_unsupported_format')}</b>}
                </div>
            ) : (
                <div>
                    <strong>{selectedGroup || t('workspace.metaTaskList')}</strong>
                    <span>{formatQueueCount(t, language, 'numFiles', folderSummary?.count ?? fileList.length)}</span>
                    <span>{t('workspace.metaCheck', [(folderSummary?.checked ?? checkedCount).toLocaleString(language)])}</span>
                </div>
            )}
        </div>

        <MetadataTaskTree
            treeContainerRef={treeContainerRef} groupedItems={groupedItems} collapsedGroups={collapsedGroups}
            activeItem={activeItem} selectedTreeKey={selectedTreeKey} selectedGroup={selectedGroup}
            handleGroupClick={handleGroupClick} activateMetadataTreeKeyboard={activateMetadataTreeKeyboard}
            onSelect={id => { focusMetadataTree(); setSelectedGroup(''); setSelectedFileId(id); }}
            updateItem={updateItem} t={t}
        />
      </aside>

      <main
        className="meta-right-panel"
        onFocusCapture={deactivateMetadataTreeKeyboard}
        onMouseDownCapture={deactivateMetadataTreeKeyboard}
      >
        <div className="meta-search-bar">
            <label className="meta-search-field">
                <span className="meta-search-label">{t('workspace.metaSearch')}</span>
                <select
                    className="meta-api-select" aria-label={t('t3_search_api')}
                    value={apiSource}
                    onChange={(event) => selectApiSource(event.target.value)}
                >
                    {currentApiSources.map(source => <option key={source.value} value={source.value}>{apiSourceLabel(source.value)}</option>)}
                </select>
            </label>
            <div className="meta-search-field">
                <UiIcon name="Search" size={16} />
                <input
                    ref={apiSearchInputRef}
                    type="text"
                    className="meta-search-input" aria-label={t('t3_search_query')}
                    placeholder={t('t3_search_ph')}
                    value={searchQuery}
                    onChange={(event) => setSearchQuery(event.target.value)}
                    onKeyDown={(event) => {
                        if (event.key !== 'Enter' || event.defaultPrevented || event.isComposing || event.shiftKey) return;
                        if (!searchQuery.trim() || isWorking) return;
                        event.preventDefault();
                        handleSearchApi(1);
                    }}
                />
                <button type="button" className="meta-settings-trigger" disabled={isWorking}
                    aria-label={t('metadata_search_settings.title')} data-tooltip={t('metadata_search_settings.title')}
                    onClick={() => { setSearchCacheError(''); setSearchSettingsOpen(true); }}>
                    <UiIcon name="Settings" size={16} />
                </button>
            </div>
            <button className="meta-search-btn" onClick={() => handleSearchApi(1)} disabled={isWorking || !searchQuery.trim()}>
                {t('t3_btn_search')} <kbd>S</kbd>
            </button>
        </div>

        <div className="meta-tools-bar">
          <div className="meta-section-tabs">
            {currentSectionTabs.map(tab => (
              <button
                key={tab.id}
                aria-pressed={activeSection === tab.id}
                className={activeSection === tab.id ? 'active' : ''}
                onClick={() => scrollToSection(tab.id)}
              >
                {sectionLabel(tab).replace(/\s*\n\s*/g, ' ')}
              </button>
            ))}
          </div>
          <div className="meta-nav-center">
              <button type="button" className="meta-nav-btn" aria-label={t('t3_btn_prev')} title={t('t3_btn_prev')}
                  disabled={siblingIndex <= 0} onClick={() => setSelectedFileId(siblings[siblingIndex - 1].id)}>
                  <UiIcon name="ChevronLeft" size={15} />
              </button>
              <span>{siblingIndex + 1} / {activeItem ? siblings.length : 0}</span>
              <button type="button" className="meta-nav-btn" aria-label={t('t3_btn_next')} title={t('t3_btn_next')}
                  disabled={siblingIndex < 0 || siblingIndex >= siblings.length - 1}
                  onClick={() => setSelectedFileId(siblings[siblingIndex + 1].id)}>
                  <UiIcon name="ChevronRight" size={15} />
              </button>
          </div>
          <div className="meta-top-actions">
            <div className="meta-top-action-buttons">
                <button className="meta-btn" data-tooltip={seriesTooltip('t3_tt_reset_series')} onClick={handleResetActive} disabled={!activeItem}>
                    <UiIcon name="RotateCcw" size={15} />{t('workspace.metaReset')}
                </button>
                <button className="meta-btn" data-tooltip={t('t3_tt_load_latest')} onClick={handleLoadLatest} disabled={!activeItem || isWorking}>
                    <UiIcon name="CloudDownload" size={15} />{t('workspace.metaLatest')}<kbd>D</kbd>
                </button>
                <button className="meta-btn" data-tooltip={t('t3_tt_copy_orig')} onClick={handleCopyMyToBatch} disabled={!activeItem}>
                    <UiIcon name="CopyOutline" size={15} />{t('workspace.metaCopy')}
                </button>
                <button className="meta-btn-primary" data-tooltip={t('t3_tt_apply_all')} onClick={handleApplyBatchToActive} disabled={!activeItem}>
                    <UiIcon name="ArrowLeft" size={15} />{t('workspace.metaApply')}<kbd>X</kbd>
                </button>
                <button className="meta-btn-primary" data-tooltip={seriesTooltip('t3_tt_apply_series')} onClick={handleApplyBatchToSeries} disabled={!activeItem || isWorking}>
                    <UiIcon name="Layers" size={15} />{t('workspace.metaSeries')}<kbd>C</kbd>
                </button>
            </div>
          </div>
        </div>
        <div className="meta-headline">
            <span>{t('workspace.metaFields')}</span>
            <div><strong>{activeIsTxt ? text('txt_metadata_column', 'DB 메타데이터') : t('t3_col_orig')}</strong><span title={activeItem?.filepath}>{activeItem?.name}</span></div>
            <UiIcon name="ArrowLeftRight" size={16} />
            <div>
                <strong>{t('t3_col_res')}</strong>
                <label className="meta-checkbox-label">
                    <input type="checkbox" checked={applyEmpty} onChange={(event) => setApplyEmpty(event.target.checked)} />
                    {t('t3_apply_empty')}
                </label>
            </div>
        </div>

        <div className="meta-form-area">
          <div className="meta-form-scroll" ref={formScrollRef} onScroll={syncActiveSection}>
            {renderAllSections()}
          </div>
          {!activeItem && (
            <button
              type="button"
              className="meta-selection-overlay"
              onClick={() => window.electronAPI?.showMessage?.({
                type: 'info',
                title: t('msg_notice'),
                message: t('t3_msg_sel'),
                language: config?.language || config?.lang || 'ko',
              })}
            >
              {t('t3_msg_sel')}
            </button>
          )}
        </div>

        <div className="meta-target-status">
            {activeItem && <span title={t('workspace.metaSeriesHint')}>
                <UiIcon name="Layers3" size={14} /><span>{activeItem.group}</span> ·
                <b>{seriesStatus}</b>
            </span>}
            {!activeMetadataWriteSupported
                ? <strong>{activeMetadataWriteMessage || t('msg_unsupported_format')}</strong>
                : <span>{t('workspace.metaSaveHint')}</span>}
        </div>
      </main>
        <div className="meta-bottom-bar" onFocusCapture={deactivateMetadataTreeKeyboard}
            onMouseDownCapture={deactivateMetadataTreeKeyboard}>
          <div className="meta-bottom-left">
            <button className="meta-btn-magic" data-tooltip={seriesTooltip('t3_tt_auto_match')}
                onClick={handleAutoMatchSeries} disabled={!activeItem || isWorking}>
                <UiIcon name="Sparkles" size={15} /> {t('t3_auto_match')}
            </button>
            <button className="meta-btn" data-tooltip={seriesTooltip('t3_tt_auto_title')}
                onClick={() => applyAutoFieldToSeries('Title')} disabled={!activeItem}>
                {t('t3_auto_title')}
            </button>
            {activeBookType !== 'audio' && (
                <button className="meta-btn" data-tooltip={seriesTooltip(activeBookType === 'comic' ? 't3_tt_auto_vol' : 't3_tt_auto_series_number')}
                    onClick={() => applyAutoFieldToSeries('Volume')} disabled={!activeItem}>
                    {activeBookType === 'comic' ? t('t3_auto_vol') : text('t3_auto_series_number', '자동 시리즈번호 입력')}
                </button>
            )}
            {activeBookType === 'comic' && (
              <>
                <button className="meta-btn" data-tooltip={seriesTooltip('t3_tt_auto_chap')}
                    onClick={() => applyAutoFieldToSeries('Number')} disabled={!activeItem}>
                    {t('t3_auto_chap')}
                </button>
                <button className="meta-btn" data-tooltip={seriesTooltip('t3_tt_auto_pages')}
                    onClick={() => applyAutoFieldToSeries('PageCount')} disabled={!activeItem}>
                    {t('t3_auto_pages')}
                </button>
              </>
            )}
          </div>
          <div className="meta-bottom-right">
            <button className="meta-btn-save" title={activeMetadataWriteSupported ? `${t('workspace.metaTargetOne')} · ${saveShortcut}` : activeMetadataWriteMessage}
                onClick={() => handleSave(false)} disabled={!activeItem || isWorking || !activeMetadataWriteSupported}>
                <UiIcon name="Save" size={15} />{t('t3_save')}<kbd>{saveShortcut}</kbd>
            </button>
            <button className="meta-btn-save" title={saveAllShortcut} onClick={() => handleSave(true)}
                disabled={checkedCount === 0 || isWorking}>
                <UiIcon name="Save" size={15} />{t('t3_save_all')} · {checkedCount.toLocaleString()}<kbd>{saveAllShortcut}</kbd>
            </button>
          </div>
        </div>

      {searchSettingsOpen && <MetadataSearchSettingsDialog
          settings={searchSettings} initialType={metadataSearchSettingType(activeItem)}
          onSave={saveSearchSettings} onClose={() => setSearchSettingsOpen(false)}
          onClearCache={clearEditorCache} clearingCache={clearingSearchCache} cacheError={searchCacheError}
          searchLoading={isWorking} repeatSearch={false} t={t} />}
      {lastResult && (
        <ResultLogDialog
          result={lastResult}
            metadata
          onClose={() => setLastResult(null)}
          t={t}
        />
      )}
      {apiSearch.open && (
        <MetadataSearchDialog
          state={apiSearch}
          apiSource={apiSource}
          apiSources={currentApiSources}
          bookType={activeBookType}
            searchSettings={searchSettings}
            searchSettingType={metadataSearchSettingType(activeItem)}
            onSaveSearchSettings={saveSearchSettings}
          t={t}
          onClose={closeApiSearch}
          onSelect={handleSelectApiResult}
          onUseCover={canUseApiCover ? handleUseApiCoverResult : null}
          onSearch={fetchMetadataResults}
          onResolveRidiDate={resolveRidiPublishDate}
            onResolveComicVineDetail={resolveComicVineDetail}
          minWidth={config?.metadata_search_min_width}
          minHeight={config?.metadata_search_min_height}
          sourceFilePath={activeItem?.filepath || ''}
          sourceCoverDataUrl={activeItem?.coverDataUrl || ''}
          showToast={showToast}
        />
      )}
      </>
      )}
    </div>
  );
}

function MetadataTaskTree({
    treeContainerRef, groupedItems, collapsedGroups, activeItem, selectedTreeKey, selectedGroup,
    handleGroupClick, activateMetadataTreeKeyboard, onSelect, updateItem, t,
}) {
    const { view, reveal } = useTaskViewport(treeContainerRef, groupedItems.length, '.meta-tree-file', {
        rootSelector: '.meta-tree-dir-button', estimate: 54, revision: collapsedGroups,
    });
    const geometry = useMemo(() => {
        const groups = groupedItems.map(dir => ({ ...dir, id: dir.name, volumes: dir.children }));
        const expanded = new Set(groups.filter(dir => !collapsedGroups.has(dir.id)).map(dir => dir.id));
        return treeGeometry(groups, expanded, view.root, view.unit);
    }, [groupedItems, collapsedGroups, view.root, view.unit]);
    const { entries, tail } = treeWindow(geometry, view);
    const selectedRow = geometry.byId.get(selectedGroup || activeItem?.group || 'Files');
    const selectedIndex = activeItem ? selectedRow?.group.children.findIndex(file => file.id === activeItem.id) : -1;
    const offset = (selectedRow?.start ?? 0) + (selectedIndex >= 0 ? view.root + selectedIndex * view.unit : 0);
    useLayoutEffect(() => {
        const tree = treeContainerRef.current;
        if (!selectedTreeKey || !tree) return;
        const selectedElement = Array.from(tree.querySelectorAll('[data-meta-tree-key]'))
            .find(element => element.dataset.metaTreeKey === selectedTreeKey);
        if (selectedElement) selectedElement.scrollIntoView({ block: 'nearest' });
        else reveal(offset, selectedIndex >= 0 ? view.unit : view.root, selectedIndex >= 0 ? view.root : 0);
    }, [treeContainerRef, selectedTreeKey, view.unit, view.root, view.height, offset, selectedIndex, reveal]);

    return (
        <div
          className="meta-tree-container"
          ref={treeContainerRef}
          aria-label={t('workspace.metaTaskList')}
          tabIndex={0}
          onFocus={activateMetadataTreeKeyboard}
          onMouseDownCapture={activateMetadataTreeKeyboard}
        >
          <ul className="meta-tree">
              {entries.map(({ item: dir, gap, start, end, before, after }) => {
                const collapsed = collapsedGroups.has(dir.name);
                return (
                <React.Fragment key={dir.name}>
                {gap > 0 && <li aria-hidden="true" style={{ height: gap }} />}
                <li className={`meta-tree-dir ${selectedGroup === dir.name ? 'selected' : ''}`}>
                  <button
                    type="button"
                    className="meta-tree-dir-button"
                    data-meta-tree-key={`group:${dir.name}`}
                    aria-expanded={!collapsed}
                    title={dir.name}
                    onClick={() => handleGroupClick(dir.name)}
                  >
                    <UiIcon className="meta-tree-chevron" name={collapsed ? 'ChevronRight' : 'ChevronDown'} size={14} />
                    <UiIcon className="meta-tree-icon" name={collapsed ? 'Folder' : 'FolderOpen'} size={16} />
                    <span className="meta-dir-name">{dir.name}</span>
                    <small>{dir.children.length.toLocaleString()}</small>
                  </button>
                  {!collapsed && <ul style={{ paddingTop: before, paddingBottom: after }}>
                    {dir.children.slice(start, end).map((file, index) => {
                      const displayName = splitMetadataFileDisplayName(file.name);
                      const extension = displayName.tail.match(/\.[^./\\]+$/)?.[0] || '';
                      const suffix = displayName.tail.slice(0, displayName.tail.length - extension.length);
                      return (
                        <li
                          key={file.id}
                          className={`meta-tree-file ${activeItem?.id === file.id ? 'selected' : ''}`}
                          data-meta-tree-key={`file:${file.id}`}
                          onClick={() => onSelect(file.id)}
                          aria-current={activeItem?.id === file.id ? 'true' : undefined}
                          aria-posinset={start + index + 1} aria-setsize={dir.children.length}
                          title={file.filepath}
                        >
                          <input
                            type="checkbox"
                            checked={file.checked !== false} aria-label={file.name}
                            onClick={event => event.stopPropagation()}
                            onChange={(event) => {
                              event.stopPropagation();
                              updateItem(file.id, item => ({ ...item, checked: item.checked === false }));
                            }}
                          />
                          <span className="meta-tree-file-text">
                            <span className="meta-tree-file-name" title={file.name}>
                              <span className="meta-tree-file-name-head">{displayName.head}</span>
                              <span className="meta-tree-file-name-tail">{suffix}</span>
                            </span>
                            <span className="meta-tree-file-date">
                              <span>{metadataModifiedDate(file)}</span>
                            </span>
                          </span>
                          <span className="meta-file-state">
                              {extension && <small>{extension.slice(1).toUpperCase()}</small>}
                              {metadataDraftChanged(file) && <i role="img" aria-label={t('workspace.metaDraft')} title={t('workspace.metaDraft')} />}
                              {file.metadataWriteSupported === false && <span title={file.metadataWriteMessage || t('msg_unsupported_format')}><UiIcon name="AlertCircle" size={12} /></span>}
                          </span>
                        </li>
                      );
                    })}
                  </ul>}
                </li>
                </React.Fragment>
              )})}
              {tail > 0 && <li aria-hidden="true" style={{ height: tail }} />}
          </ul>
        </div>
    );
}

function SearchableSelect({ className, value, options, optionLabel, allowCustom = false, onChange }) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState('');
  const [activeIndex, setActiveIndex] = useState(0);
  const currentValue = String(value ?? '');
  const normalizedOptions = useMemo(() => uniqueSelectOptions(options, currentValue), [currentValue, options]);
  const currentLabel = optionLabel(currentValue) || currentValue;
  const filteredOptions = useMemo(() => {
    const normalizedQuery = query.trim().toLowerCase();
    if (!normalizedQuery) return normalizedOptions;
    return normalizedOptions.filter((option) => {
      const optionValue = String(option || '').toLowerCase();
      const label = String(optionLabel(option) || option || '').toLowerCase();
      return optionValue.includes(normalizedQuery) || label.includes(normalizedQuery);
    });
  }, [normalizedOptions, optionLabel, query]);

  useEffect(() => {
    if (!open) setQuery(currentLabel);
  }, [currentLabel, open]);

  useEffect(() => {
    setActiveIndex(0);
  }, [query, normalizedOptions.length]);

  const chooseOption = useCallback((option) => {
    const nextValue = String(option ?? '');
    onChange(nextValue);
    setQuery(optionLabel(nextValue) || nextValue);
    setOpen(false);
  }, [onChange, optionLabel]);

  const commitCustomValue = useCallback(() => {
    if (!allowCustom) {
      setQuery(currentLabel);
      setOpen(false);
      return;
    }
    onChange(query === currentLabel ? currentValue : query);
    setOpen(false);
  }, [allowCustom, currentLabel, currentValue, onChange, query]);

  return (
    <div className={`meta-searchable-select ${open ? 'open' : ''}`}>
      <input
        type="text"
        className={className}
        value={open ? query : currentLabel}
        role="combobox"
        aria-expanded={open}
        aria-autocomplete="list"
        onFocus={(event) => {
          setQuery(currentLabel);
          setOpen(true);
          event.currentTarget.select();
        }}
        onChange={(event) => {
          const nextQuery = event.target.value;
          setQuery(nextQuery);
          setOpen(true);
          if (allowCustom) onChange(nextQuery);
        }}
        onBlur={commitCustomValue}
        onKeyDown={(event) => {
          if (event.key === 'ArrowDown') {
            event.preventDefault();
            setOpen(true);
            setActiveIndex(index => Math.min(index + 1, Math.max(filteredOptions.length - 1, 0)));
          } else if (event.key === 'ArrowUp') {
            event.preventDefault();
            setActiveIndex(index => Math.max(index - 1, 0));
          } else if (event.key === 'Enter') {
            if (open && filteredOptions[activeIndex] !== undefined) {
              event.preventDefault();
              chooseOption(filteredOptions[activeIndex]);
            }
          } else if (event.key === 'Escape') {
            event.preventDefault();
            setQuery(currentLabel);
            setOpen(false);
          }
        }}
      />
      <span className="meta-searchable-arrow"><UiIcon name="ChevronDown" size={13} /></span>
      {open && (
        <div className="meta-searchable-options" role="listbox">
          {filteredOptions.length > 0 ? filteredOptions.map((option, index) => {
            const label = optionLabel(option) || option || '-';
            return (
              <button
                type="button"
                key={`${option}-${index}`}
                className={`meta-searchable-option ${index === activeIndex ? 'active' : ''}`}
                onMouseDown={(event) => {
                  event.preventDefault();
                  chooseOption(option);
                }}
                role="option"
                aria-selected={String(option ?? '') === currentValue}
              >
                <span>{String(option ?? '') === currentValue && <UiIcon name="Check" size={14} />}</span>
                <span>{label}</span>
              </button>
            );
          }) : (
            <div className="meta-searchable-empty">No Data</div>
          )}
        </div>
      )}
    </div>
  );
}

function MetadataSearchDialog({
  state,
  apiSources,
  bookType = 'comic',
    searchSettings = {},
    searchSettingType = 'comic',
    onSaveSearchSettings,
  onClose,
  onSelect,
  onUseCover,
  onSearch,
  onResolveRidiDate,
    onResolveComicVineDetail,
  minWidth = 1050,
  minHeight = 780,
  sourceFilePath = '',
  sourceCoverDataUrl = '',
  t,
  showToast,
}) {
  const dialogRef = useRef(null);
  const resultRefs = useRef([]);
    const previewRef = useRef(null);
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [dialogApi, setDialogApi] = useState(state.apiSource || apiSources[0]?.value || '');
  const [dialogQuery, setDialogQuery] = useState(state.query || state.actualQuery || '');
  const [translatedResult, setTranslatedResult] = useState(null);
  const [showTranslated, setShowTranslated] = useState(false);
  const [translating, setTranslating] = useState(false);
  const [translationError, setTranslationError] = useState('');
  const [clearingCache, setClearingCache] = useState(false);
  const [cacheError, setCacheError] = useState('');
    const [settingsOpen, setSettingsOpen] = useState(false);
    const [coverPreview, setCoverPreview] = useState(null);
    const [savingTag, setSavingTag] = useState(false);
    const savingTagRef = useRef(false);
    const [settingsError, setSettingsError] = useState('');
    const settingsButtonRef = useRef(null);
    const activeSearchSettings = searchSettings[searchSettingType];
    const resultFilterKey = JSON.stringify([activeSearchSettings?.excludedTitleTerms, activeSearchSettings?.excludedResultTags]);
    const visibleResults = useMemo(() => filterMetadataSearchResults(state.results, activeSearchSettings), [state.results, activeSearchSettings]);
    const hiddenCount = (state.results?.length || 0) - visibleResults.length;
    const aiRequestRef = useRef(0);
  const [aiTitleCandidates, setAiTitleCandidates] = useState([]);
  const [aiTitleLoading, setAiTitleLoading] = useState(false);
  const [aiTitleError, setAiTitleError] = useState('');
  const [aiTitleMenuOpen, setAiTitleMenuOpen] = useState(false);
  const [aiTitleActiveIndex, setAiTitleActiveIndex] = useState(0);
  const dialogQueryInputRef = useRef(null);
    const dialogRequestRef = useRef(state.requestId);
    dialogRequestRef.current = state.requestId;
    useEffect(() => {
        dialogRequestRef.current = state.requestId;
        return () => { dialogRequestRef.current = null; };
    }, [state.requestId]);
  const resolvingRidiDates = useRef(new Set());
    // Share full image data between the results and preview only for this search.
    const coverRequests = useMemo(() => new Map(), [state.requestId, state.page, state.query, state.apiSource]);
    const rawSelected = visibleResults[selectedIndex];
    const comicVineDetailPending = Boolean(rawSelected && (rawSelected.apiSource || state.apiSource) === 'Vine'
        && (rawSelected.id || rawSelected.ID) && !rawSelected.comicVineDetailResolved && !rawSelected.comicVineDetailError);
    const selectedResultKey = rawSelected ? metadataSearchResultKey(rawSelected, state.apiSource) : '';
    const translationRequestRef = useRef(0);
    const selected = showTranslated && translatedResult?.key === selectedResultKey ? translatedResult.result : rawSelected;
    const selectedCoverUrl = selected ? apiResultCoverUrl(selected) : '';

    useLayoutEffect(() => {
        if (previewRef.current) previewRef.current.scrollTop = 0;
    }, [selectedResultKey]);

  useLayoutEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog?.animate || isMotionReduced()) return undefined;

    const animation = dialog.animate([
      {
        transform: 'translateY(14px) scale(0.985)',
        opacity: 0,
      },
      {
        transform: 'translateY(0) scale(1)',
        opacity: 1,
      },
    ], {
      duration: 220,
      easing: 'cubic-bezier(0.16, 1, 0.3, 1)',
      fill: 'both',
    });

    const unsubscribeMotion = subscribeMotionPreference(() => {
        if (isMotionReduced()) animation.cancel();
    });
    return () => {
        unsubscribeMotion();
        animation.cancel();
    };
  }, []);

  useEffect(() => {
    const previous = document.activeElement;
    const frame = window.requestAnimationFrame?.(() => {
        const dialog = dialogRef.current;
        if (dialog && !dialog.contains(document.activeElement)) dialog.focus({ preventScroll: true });
    });
    return () => {
      if (frame) window.cancelAnimationFrame?.(frame);
      if (previous?.isConnected) previous.focus?.({ preventScroll: true });
    };
  }, []);

  useEffect(() => {
    const handleEscape = (event) => {
        if (settingsOpen || coverPreview || event.defaultPrevented || event.isComposing || event.keyCode === 229) return;
        if (event.key === 'Tab' && dialogRef.current) {
            const dialog = dialogRef.current;
            const focusable = [...dialog.querySelectorAll('button, input, select, [tabindex="0"]')]
                .filter(element => !element.disabled && element.tabIndex >= 0 && element.getClientRects().length);
            const index = focusable.indexOf(document.activeElement);
            if (index < 0 || index === (event.shiftKey ? 0 : focusable.length - 1)) {
                event.preventDefault();
                (event.shiftKey ? focusable.at(-1) : focusable[0])?.focus();
            }
            return;
        }
      if (event.key !== 'Escape') return;
      event.preventDefault();
      event.stopPropagation();
      if (aiTitleMenuOpen) {
        setAiTitleMenuOpen(false);
        return;
      }
      onClose();
    };

    window.addEventListener('keydown', handleEscape, true);
    return () => window.removeEventListener('keydown', handleEscape, true);
  }, [aiTitleMenuOpen, onClose, settingsOpen, coverPreview]);

  useEffect(() => {
    aiRequestRef.current += 1;
    setAiTitleLoading(false);
    setAiTitleCandidates([]);
    setAiTitleError('');
    setAiTitleMenuOpen(false);
    setAiTitleActiveIndex(0);
    return () => { aiRequestRef.current += 1; };
  }, [sourceFilePath]);

  useEffect(() => {
    setSelectedIndex(0);
  }, [state.apiSource, state.page, state.query, resultFilterKey]);

  useEffect(() => {
    setSelectedIndex(prev => Math.min(prev, Math.max(0, visibleResults.length - 1)));
  }, [visibleResults.length]);

  useEffect(() => {
    resultRefs.current[selectedIndex]?.scrollIntoView?.({ block: 'nearest' });
  }, [selectedIndex, state.requestId, visibleResults.length]);

  useEffect(() => {
        translationRequestRef.current += 1;
    setTranslatedResult(null);
    setShowTranslated(false);
    setTranslating(false);
    setTranslationError('');
        return () => { translationRequestRef.current += 1; };
    }, [selectedResultKey, state.apiSource, state.query, state.page, state.requestId, rawSelected?.comicVineDetailResolved,
        rawSelected?.Writer, rawSelected?.Penciller, rawSelected?.metadata?.Writer, rawSelected?.metadata?.Penciller]);

  useEffect(() => {
    setDialogApi(state.apiSource || apiSources[0]?.value || '');
    setDialogQuery(state.query || state.actualQuery || '');
  }, [apiSources, state.actualQuery, state.apiSource, state.query]);

  useEffect(() => {
    const hasPubDate = selected?.PubDate || selected?.metadata?.PubDate;
    const hasIsbn = selected?.ISBN || selected?.isbn || selected?.metadata?.ISBN || selected?.metadata?.isbn;
        if ((selected?.apiSource || state.apiSource) !== '리디북스' || !selected || selected.ridiDetailResolved || (hasPubDate && hasIsbn)) return;
    const bookId = selected.id || selected.b_id;
        const detailKey = `${state.requestId}:${bookId}`;
        if (!bookId || resolvingRidiDates.current.has(detailKey)) return;
        resolvingRidiDates.current.add(detailKey);
        Promise.resolve(onResolveRidiDate?.(selected))
            .catch(() => {})
            .finally(() => resolvingRidiDates.current.delete(detailKey));
    }, [onResolveRidiDate, selected, state.apiSource, state.requestId]);

    useEffect(() => {
        if (!comicVineDetailPending || rawSelected.comicVineDetailLoading) return;
        onResolveComicVineDetail?.(rawSelected);
    }, [comicVineDetailPending, onResolveComicVineDetail, rawSelected, state.requestId]);

  const runSearch = (page = 1, query = dialogQuery) => {
    onSearch({ source: dialogApi, query, page });
  };

  const clearSearchCache = async () => {
    if (clearingCache) return;
        const requestId = dialogRequestRef.current;
    setClearingCache(true);
    setCacheError('');
    try {
      const response = await window.electronAPI?.clearApiCache?.();
            if (dialogRequestRef.current !== requestId) return;
      if (response?.success === false) {
        throw new Error(response.error || text('meta_cache_clear_failed', '검색 캐시를 비우지 못했습니다.'));
      }
      showToast?.({ key: 'msg_cache_cleared' });
      if (dialogQuery.trim()) runSearch(1);
    } catch (error) {
      setCacheError(error.message || text('meta_cache_clear_failed', '검색 캐시를 비우지 못했습니다.'));
    } finally {
      setClearingCache(false);
    }
  };

  const toggleTranslation = async () => {
    if (!rawSelected || translating || comicVineDetailPending) return;
    if (showTranslated) {
      setShowTranslated(false);
      setTranslationError('');
      return;
    }
        if (translatedResult?.key === selectedResultKey) {
      setShowTranslated(true);
      setTranslationError('');
      return;
    }
    setTranslating(true);
    setTranslationError('');
        const requestId = ++translationRequestRef.current;
    try {
      if (typeof window.electronAPI?.translateMetadata !== 'function') {
        throw new Error(text('meta_translate_unavailable', '번역 기능을 불러오지 못했습니다. BookManager를 완전히 종료한 뒤 다시 실행해주세요.'));
      }
      const response = await window.electronAPI.translateMetadata(rawSelected);
            if (translationRequestRef.current !== requestId) return;
      if (response === undefined || response === null) {
        throw new Error(text('meta_translate_no_response', '번역 IPC에서 응답이 없습니다. BookManager를 완전히 종료한 뒤 다시 실행해주세요.'));
      }
      if (!response?.success || !response.result) {
        throw new Error(response?.error || text('meta_translate_failed', '번역에 실패했습니다.'));
      }
            setTranslatedResult({
                key: selectedResultKey,
                result: { ...response.result, id: rawSelected.id, apiSource: rawSelected.apiSource || state.apiSource },
            });
      setShowTranslated(true);
    } catch (error) {
            if (translationRequestRef.current !== requestId) return;
      setTranslationError(error.message || text('meta_translate_failed', '번역에 실패했습니다.'));
    } finally {
            if (translationRequestRef.current === requestId) setTranslating(false);
    }
  };

  const text = (key, fallback, values) => {
    const translated = t?.(key, values);
    return translated && translated !== key ? translated : fallback;
  };

    const apiSourceLabel = (source) => {
        const entry = ALL_METADATA_API_SOURCES.find(item => item.value === source);
        return entry ? text(entry.labelKey, entry.value) : source;
    };

  const aiTitleKindLabel = (kind) => ({
    native: text('meta_ai_title_native', '원제'),
    english: text('meta_ai_title_english', '영문명'),
    korean: text('meta_ai_title_korean', '한글명'),
  })[kind] || kind;

  const selectAiTitleCandidate = (candidate) => {
    if (!candidate?.query) return;
    setDialogQuery(candidate.query);
    setAiTitleMenuOpen(false);
    setAiTitleError('');
    runSearch(1, candidate.query);
  };

  const identifyCoverTitles = async () => {
    if (aiTitleLoading) return;
    const request = ++aiRequestRef.current;
    setAiTitleLoading(true);
    setAiTitleError('');
    setAiTitleMenuOpen(false);
    try {
      const identify = window.electronAPI?.identifyMetadataCoverTitles;
      if (typeof identify !== 'function') {
        throw new Error(text('meta_ai_title_unavailable', 'AI 원제 찾기 기능을 불러오지 못했습니다. BookManager를 완전히 종료한 뒤 다시 실행해주세요.'));
      }
      const response = await identify({
        filePath: sourceFilePath,
        coverDataUrl: sourceCoverDataUrl,
      });
      if (request !== aiRequestRef.current) return;
      if (!response?.success) {
        throw new Error(response?.error || text('meta_ai_title_failed', '표지에서 제목을 찾지 못했습니다.'));
      }
      const candidates = Array.isArray(response.candidates)
        ? response.candidates.filter(candidate => candidate?.query)
        : [];
      if (candidates.length === 0) {
        throw new Error(text('meta_ai_title_empty', '선택할 수 있는 제목 후보가 없습니다.'));
      }
      setAiTitleCandidates(candidates);
      setAiTitleActiveIndex(0);
      setAiTitleMenuOpen(true);
      dialogQueryInputRef.current?.focus({ preventScroll: true });
    } catch (error) {
      if (request !== aiRequestRef.current) return;
      setAiTitleCandidates([]);
      setAiTitleError(error.message || text('meta_ai_title_failed', '표지에서 제목을 찾지 못했습니다.'));
    } finally {
      if (request === aiRequestRef.current) setAiTitleLoading(false);
    }
  };

  const handleAiTitleInputKeyDown = (event) => {
    if (event.isComposing || event.nativeEvent?.isComposing || event.keyCode === 229) return;
    if (aiTitleMenuOpen && aiTitleCandidates.length > 0) {
      if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
        event.preventDefault();
        const delta = event.key === 'ArrowDown' ? 1 : -1;
        setAiTitleActiveIndex(prev => (
          (prev + delta + aiTitleCandidates.length) % aiTitleCandidates.length
        ));
        return;
      }
      if (event.key === 'Enter') {
        event.preventDefault();
        selectAiTitleCandidate(aiTitleCandidates[aiTitleActiveIndex]);
        return;
      }
    }
    if (event.key === 'Enter') runSearch(1);
  };

  const metadataValue = (item, key, ...aliases) => {
    const candidates = [item?.[key], item?.metadata?.[key], ...aliases.map(alias => item?.[alias] ?? item?.metadata?.[alias])];
    return candidates.find(value => value !== undefined && value !== null && String(value).trim() !== '') || '';
  };

    const authorNames = (item) => [...new Set([
        metadataValue(item, 'author', 'Writer'),
        metadataValue(item, 'Penciller'),
    ].map(value => String(value).trim()).filter(Boolean))].join(', ');
    const isComicVineResult = item => (item?.apiSource || state.apiSource) === 'Vine';
    const comicVineCreditsNote = item => isComicVineResult(item) && item?.comicVineCreditsIssueId
        ? text('meta_comicvine_first_issue_credits', '첫 권 크레딧 기준') : '';

  const publicationDate = selected && (
    metadataValue(selected, 'PubDate')
    || [metadataValue(selected, 'Year'), metadataValue(selected, 'Month'), metadataValue(selected, 'Day')].filter(Boolean).join('-')
  );
    const selectedLanguage = selected ? metadataValue(selected, 'LanguageISO') : '';
  const selectedIsbn = selected ? metadataValue(selected, 'ISBN', 'isbn') : '';
    const selectedTags = selected ? metadataSearchResultTags(selected) : [];
    const selectedSource = selected ? apiSourceLabel(selected.apiSource || state.apiSource) : '';
    const separateCreators = isComicVineResult(selected);
    const credits = selected ? [
        [text('meta_writer', '작가'), separateCreators ? metadataValue(selected, 'Writer') : authorNames(selected)],
        [text('t3_f_pen', '그림 작가'), separateCreators && metadataValue(selected, 'Penciller')],
    ].filter(([, value]) => separateCreators || value) : [];
    const publicationFields = selected ? [
        [text('meta_publisher', '출판사'), metadataValue(selected, 'publisher', 'Publisher')],
        [text('meta_pub_date', '출간일'), publicationDate],
        [text('meta_genre', '장르'), metadataValue(selected, 'Genre')],
        [text('t3_f_isbn', 'ISBN'), selectedIsbn || (bookType === 'book' ? '—' : '')],
    ].filter(([, value]) => value) : [];
    const rating = selected && metadataValue(selected, 'rating', 'Rating', 'CommunityRating');
    const volumeCount = selected && metadataValue(selected, 'Count');
    const ageRating = selected && metadataValue(selected, 'AgeRating');
    const summary = selected && metadataValue(selected, 'summary', 'Summary');
    const toggleExcludedTag = async tag => {
        if (savingTagRef.current) return;
        savingTagRef.current = true;
        setSavingTag(true);
        setSettingsError('');
        try {
            await onSaveSearchSettings({
                ...searchSettings,
                [searchSettingType]: toggleMetadataSearchExcludedTag(activeSearchSettings, tag),
            });
        } catch (error) {
            setSettingsError(t('config_save_failed', { msg: error?.message || String(error) }));
        } finally {
            savingTagRef.current = false;
            setSavingTag(false);
        }
    };
  const link = selected && metadataValue(selected, 'link', 'Web');
  const openLink = () => {
    if (window.getSelection?.()?.toString()) return;
    if (/^https?:\/\//i.test(String(link || ''))) window.electronAPI?.openExternal?.(link);
  };

    const partialFailure = state.failures?.length && !state.error
        ? text('meta_search_partial_failed', '일부 API 검색에 실패했습니다: {sources}', {
            sources: state.failures.map(failure => apiSourceLabel(failure.apiSource)).join(', '),
        }) : '';
    const headerError = [...new Set([translationError, aiTitleError, cacheError, settingsError].filter(Boolean))].join('\n');
    const headerMessage = [headerError, partialFailure].filter(Boolean).join('\n');

  const dialogMinimumSize = {
    '--meta-search-min-width': `${Math.max(720, Number(minWidth) || 1050)}px`,
    '--meta-search-min-height': `${Math.max(560, Number(minHeight) || 780)}px`,
  };

  const moveSelectedResult = useCallback((delta) => {
    setSelectedIndex(prev => {
      const count = visibleResults.length;
      if (count === 0) return 0;
      const current = prev < 0 || prev >= count
        ? (delta > 0 ? -1 : count)
        : prev;
      return Math.max(0, Math.min(count - 1, current + delta));
    });
  }, [visibleResults.length]);

  const handleShortcut = useCallback((event) => {
    if (settingsOpen || coverPreview || savingTag || event.isComposing || event.keyCode === 229) return;
    if (event.defaultPrevented || event.repeat) return;
    const targetTag = String(event.target?.tagName || '').toUpperCase();
    const code = shortcutCode(event);
    if ((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey && code === 'KeyF') {
      event.preventDefault();
      event.stopPropagation();
      dialogQueryInputRef.current?.focus?.();
      return;
    }
    const isDialogTextInput = isMetadataTextInput(event.target) && dialogRef.current?.contains?.(event.target);
    if (event.target?.dataset?.aiTitleInput === 'true') return;
    if (event.target?.closest?.('.meta-api-header-error') && ['ArrowUp', 'ArrowDown'].includes(event.key)) return;
    if ((event.key === 'ArrowUp' || event.key === 'ArrowDown') && targetTag !== 'SELECT') {
      if (state.loading || visibleResults.length === 0) return;
      event.preventDefault();
      event.stopPropagation();
      moveSelectedResult(event.key === 'ArrowUp' ? -1 : 1);
      return;
    }
    if (event.ctrlKey || event.metaKey || event.altKey || event.shiftKey || isDialogTextInput) return;
    if (code === 'KeyS' && !state.loading && dialogQuery.trim()) {
      event.preventDefault();
      event.stopPropagation();
      runSearch(1);
    } else if (code === 'KeyX' && onUseCover && selected && selectedCoverUrl && !comicVineDetailPending) {
      event.preventDefault();
      event.stopPropagation();
      onUseCover(selected);
    } else if (code === 'KeyC' && selected && !comicVineDetailPending) {
      event.preventDefault();
      event.stopPropagation();
      onSelect(selected);
    }
  }, [comicVineDetailPending, dialogApi, dialogQuery, moveSelectedResult, onSearch, onSelect, onUseCover, selected, selectedCoverUrl, state.loading, visibleResults.length, settingsOpen, coverPreview, savingTag]);

  useEffect(() => {
    window.addEventListener('keydown', handleShortcut, true);
    return () => window.removeEventListener('keydown', handleShortcut, true);
  }, [handleShortcut]);

  return (
    <div
      className="meta-api-dialog-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        ref={dialogRef}
        className="meta-api-dialog"
        role="dialog" aria-modal="true"
        aria-label={text('meta_search_title', '메타데이터 검색')}
        style={dialogMinimumSize}
        tabIndex={-1}
        onKeyDownCapture={handleShortcut}
        onMouseDown={(event) => event.stopPropagation()}
      >
        <div className="meta-api-dialog-header">
          <div className="meta-api-dialog-heading">
            <strong>{t('workspace.metaSearch')}</strong>
            {state.actualQuery && state.actualQuery !== state.query && (
                <div className="meta-api-dialog-query" title={state.actualQuery}>{state.actualQuery}</div>
            )}
            {headerMessage && (
                <div className="meta-api-header-error" role={headerError ? 'alert' : 'status'}
                    title={partialFailure ? state.failures.map(failure => `${apiSourceLabel(failure.apiSource)}: ${failure.error || ''}`).join('\n') : undefined}>
                    <UiIcon name="AlertCircle" size={15} />
                    <span tabIndex={0}>{headerMessage}</span>
                </div>
            )}
            <button type="button" className="meta-search-close" onClick={onClose} aria-label={t('btn_close')}>
                <UiIcon name="X" size={17} />
            </button>
          </div>
          <div className="meta-api-search-controls">
            <label className="meta-api-source">
                <span>{t('metadata_search_settings.source')}</span>
                <select value={dialogApi} aria-label={t('t3_search_api')} onChange={event => setDialogApi(event.target.value)}>
                    {apiSources.map(source => <option key={source.value} value={source.value}>{text(source.labelKey, source.value)}</option>)}
                </select>
            </label>
            <div
              className="meta-ai-title-combobox"
              onBlur={event => {
                if (!event.currentTarget.contains(event.relatedTarget)) setAiTitleMenuOpen(false);
              }}
            >
              <UiIcon className="meta-query-icon" name="Search" size={16} />
              <input
                ref={dialogQueryInputRef}
                className="meta-ai-title-input"
                data-ai-title-input="true" aria-label={t('t3_search_query')}
                role="combobox"
                aria-autocomplete="list"
                aria-expanded={aiTitleMenuOpen}
                aria-controls="meta-ai-title-options"
                aria-activedescendant={aiTitleMenuOpen ? `meta-ai-title-option-${aiTitleActiveIndex}` : undefined}
                value={dialogQuery}
                onFocus={() => {
                  if (aiTitleCandidates.length > 0) setAiTitleMenuOpen(true);
                }}
                onChange={event => {
                  setDialogQuery(event.target.value);
                  setAiTitleMenuOpen(false);
                }}
                onKeyDown={handleAiTitleInputKeyDown}
              />
              {aiTitleMenuOpen && aiTitleCandidates.length > 0 && (
                <div
                  id="meta-ai-title-options"
                  className="meta-ai-title-options"
                  role="listbox"
                  aria-label={text('meta_ai_title_options', 'AI 제목 후보')}
                >
                  {aiTitleCandidates.map((candidate, index) => (
                    <button
                      key={`${candidate.kind}:${candidate.query}`}
                      id={`meta-ai-title-option-${index}`}
                      type="button"
                      className={`meta-ai-title-option ${index === aiTitleActiveIndex ? 'active' : ''}`}
                      role="option"
                      aria-selected={index === aiTitleActiveIndex}
                      onMouseDown={event => event.preventDefault()}
                      onMouseEnter={() => setAiTitleActiveIndex(index)}
                      onClick={() => selectAiTitleCandidate(candidate)}
                    >
                      <span>{aiTitleKindLabel(candidate.kind)}</span>
                      <strong>{candidate.title}</strong>
                      {candidate.author && <small>({candidate.author})</small>}
                    </button>
                  ))}
                </div>
              )}
            </div>
            <button
              type="button"
                ref={settingsButtonRef}
                className="meta-api-settings-btn"
                aria-label={t('metadata_search_settings.title')}
                data-tooltip={t('metadata_search_settings.title')}
                onClick={() => setSettingsOpen(true)}
                disabled={savingTag}
            >
                <UiIcon name="Settings" size={15} />
            </button>
            <button className="meta-run-search" onClick={() => runSearch(1)} disabled={state.loading || !dialogQuery.trim()}>
                {text('btn_search', '검색')} <kbd>S</kbd>
            </button>
            <button
              type="button"
              className="meta-ai-title-btn"
              aria-busy={aiTitleLoading}
              title={text('meta_ai_title_tip', '선택한 책의 표지를 AI로 분석해 원제·영문명·한글명을 찾습니다.')}
              onClick={identifyCoverTitles}
              disabled={state.loading || aiTitleLoading || !sourceFilePath}
            >
              <UiIcon name="Sparkles" size={15} />
                <span aria-hidden={aiTitleLoading}>{text('meta_ai_title_find', 'AI 원제 찾기')}</span>
                {aiTitleLoading && <span>{text('meta_ai_title_finding', '찾는 중...')}</span>}
            </button>
          </div>
        </div>
        <div className="meta-api-dialog-body">
          <div className="meta-api-results-panel">
            <div className="meta-results-heading">
                <strong>{t('workspace.metaResults')}</strong>
                <b aria-live="polite">{t(visibleResults.length === 1 ? 'search_result_one' : 'search_result_count', {
                    count: visibleResults.length.toLocaleString(),
                })}</b>
                {hiddenCount > 0 && <span>{t('workspace.metaHidden', [hiddenCount])}</span>}
                <span>{apiSourceLabel(state.apiSource)}</span>
            </div>
          <div className="meta-api-results" role="listbox" aria-label={t('workspace.metaResults')} aria-busy={state.loading}>
            {state.loading && <div className="meta-api-empty">{text('meta_search_loading', '검색 중...')}</div>}
            {state.error && <div className="meta-api-empty error" title={state.failures?.map(failure => `${apiSourceLabel(failure.apiSource)}: ${failure.error || ''}`).join('\n')}>{state.error}</div>}
            {!state.loading && !state.error && visibleResults.length === 0 && (
                <div className="meta-api-empty">
                    <UiIcon name="SearchX" size={33} />
                    {hiddenCount ? t('workspace.metaNoVisible') : text('meta_search_empty', '검색 결과가 없습니다.')}
                </div>
            )}
            {visibleResults.map((result, index) => (
              <button
                key={metadataSearchResultKey(result, state.apiSource)}
                ref={node => {
                  resultRefs.current[index] = node;
                }}
                type="button"
                className={`meta-api-result ${selectedIndex === index ? 'active' : ''}`}
                role="option"
                tabIndex={selectedIndex === index ? 0 : -1}
                aria-selected={selectedIndex === index}
                onClick={() => setSelectedIndex(index)}
              >
                <span className="meta-cover-slot meta-api-thumb-slot">
                    <RemoteCoverImage requests={coverRequests} src={comicVineSearchThumbnail(result)} className="meta-api-thumb" fallbackClassName="meta-api-no-cover" />
                </span>
                <span className="meta-api-result-content">
                  <span className="meta-result-source">
                      <span>{apiSourceLabel(result.apiSource || state.apiSource)}</span>
                      <span className="meta-api-rating"><UiIcon name="Star" size={12} />{result.rating || '-'}</span>
                  </span>
                  <strong title={result.title || undefined}>{result.title || '-'}</strong>
                    {isComicVineResult(result) && (
                        <span className="meta-api-result-meta" title={comicVineCreditsNote(result) || undefined}>
                            <span>{text('meta_writer', '작가')}: {metadataValue(result, 'Writer') || '-'}</span>
                            <span>{text('t3_f_pen', '그림 작가')}: {metadataValue(result, 'Penciller') || '-'}</span>
                        </span>
                    )}
                  <span className="meta-api-result-meta">
                    {!isComicVineResult(result) && <span>{authorNames(result) || '-'}</span>}
                    <span>{metadataValue(result, 'publisher', 'Publisher') || '-'}</span>
                  </span>
                </span>
              </button>
            ))}
          </div>
          <div className="meta-api-page-controls">
            <button onClick={() => runSearch(Math.max(1, (state.page || 1) - 1))} disabled={state.loading || (state.page || 1) <= 1}><UiIcon name="ChevronLeft" size={13} />{text('api_page_prev', '이전')}</button>
            <span className="meta-api-page-status">
              <strong>{text('api_page_info', `${state.page || 1} 페이지`, { page: state.page || 1 })}</strong>
            </span>
            <button onClick={() => runSearch((state.page || 1) + 1)} disabled={state.loading || !state.hasNext}>{text('api_page_next', '다음')}<UiIcon name="ChevronRight" size={13} /></button>
          </div>
          </div>
            <div className="meta-api-preview" ref={previewRef}>
                {selected ? (
                    <>
                        <div className={`meta-api-preview-main${!selectedCoverUrl && !publicationFields.length ? ' is-compact' : ''}`}>
                            <div className="meta-cover-slot meta-api-cover-slot">
                                <RemoteCoverImage requests={coverRequests} src={comicVineSearchThumbnail(rawSelected)}
                                    className="meta-api-large-cover" fallbackClassName="meta-api-large-no-cover"
                                    previewLabel={t('folder.detail.preview_title')}
                                    onPreview={cover => setCoverPreview({
                                        ...cover,
                                        alt: selected.title || metadataValue(selected, 'Title'),
                                        author: authorNames(selected),
                                    })} />
                            </div>
                            <div className="meta-api-book-source">
                                <div className="meta-api-origin">
                                    {link ? (
                                        <button type="button" className="meta-api-link" role="link" title={link}
                                            aria-label={`${selectedSource} ${text('meta_link', '링크')}`} onClick={openLink}>
                                            {selectedSource}<UiIcon name="ArrowUpRight" size={13} />
                                        </button>
                                    ) : <span>{selectedSource}</span>}
                                    {selectedLanguage && <small>{LANGUAGE_LABELS[selectedLanguage]?.split(' (')[0] || selectedLanguage}</small>}
                                </div>
                                <button
                                    type="button"
                                    className={`meta-api-translate-btn ${showTranslated ? 'original' : ''}`}
                                    aria-busy={translating}
                                    disabled={translating || comicVineDetailPending}
                                    onClick={toggleTranslation}
                                >
                                    <span aria-hidden={translating}>
                                        <UiIcon name="Languages" size={15} />
                                        {showTranslated ? text('btn_original_web', '원문') : text('btn_translate_web', '번역')}
                                    </span>
                                    <span aria-hidden={!translating}>
                                        <UiIcon name="Languages" size={15} />{text('btn_translating', '번역 중...')}
                                    </span>
                                </button>
                            </div>
                            <div className="meta-api-book-heading">
                                <h2>{selected.title || metadataValue(selected, 'Title') || '—'}</h2>
                                {credits.length > 0 && (
                                    <dl className="meta-api-byline">
                                        {credits.map(([role, name]) => (
                                            <div key={role}>
                                                <dt>{role}</dt>
                                                <dd><span title={name || undefined}>{name || '-'}</span></dd>
                                            </div>
                                        ))}
                                    </dl>
                                )}
                                {comicVineCreditsNote(selected) && <small className="meta-api-result-meta">{comicVineCreditsNote(selected)}</small>}
                                {comicVineDetailPending && <div role="status">{text('loading', '로딩 중...')}</div>}
                                {rawSelected?.comicVineDetailError && <div className="meta-api-detail-error" role="alert">{rawSelected.comicVineDetailError}</div>}
                                {(rating || volumeCount || ageRating) && (
                                    <div className="meta-api-highlights">
                                        {rating && <span title={text('meta_rating', '평점')} className="meta-api-rating">
                                            <UiIcon name="Star" size={14} />{rating}
                                        </span>}
                                        {volumeCount && <span><small>{text('meta_count', '전체권수')}</small>{volumeCount}</span>}
                                        {ageRating && <span title={text('meta_age_rating', '연령등급')}>{ageRating}</span>}
                                    </div>
                                )}
                            </div>
                            {publicationFields.length > 0 && (
                                <dl className="meta-api-facts">
                                    {publicationFields.map(([label, value]) => (
                                        <React.Fragment key={label}>
                                            <dt>{label}</dt>
                                            <dd>{value}</dd>
                                        </React.Fragment>
                                    ))}
                                </dl>
                            )}
                        </div>
                        {selectedTags.length > 0 && (
                            <section className="meta-search-tag-pick">
                                <h3><UiIcon name="Tags" size={16} />{text('meta_genre', '장르')} · {text('t3_f_tags_lbl', '태그')}</h3>
                                <span>{t('workspace.metaPickTags')}</span>
                                <div className="meta-api-preview-tags">
                                    {selectedTags.map(tag => {
                                        const excluded = isMetadataSearchTagExcluded(tag, activeSearchSettings);
                                        const tooltip = t(`metadata_search_settings.${excluded ? 'include_tag' : 'exclude_tag'}`);
                                        return <button key={tag} type="button" className={excluded ? 'excluded' : ''}
                                            aria-pressed={!excluded} aria-label={`${tag}: ${tooltip}`} data-tooltip={tooltip}
                                            disabled={savingTag} onClick={() => toggleExcludedTag(tag)}>
                                            <UiIcon name={excluded ? 'Minus' : 'Check'} size={12} />{tag}
                                        </button>;
                                    })}
                                </div>
                            </section>
                        )}
                        <section className="meta-api-summary-card">
                            <h3><UiIcon name="BookOpenText" size={16} />{text('meta_summary', '줄거리')}</h3>
                            <p className={summary ? '' : 'is-empty'}>{summary || t('info_no_summary')}</p>
                        </section>
                    </>
                ) : (
                    <div className="meta-api-empty">{text('meta_select_result', '결과를 선택하세요.')}</div>
                )}
            </div>
        </div>
        <div className="meta-api-dialog-footer">
          <div className="meta-api-cache-notice" data-tooltip={text('api_cache_notice', '빠른 표시를 위해 검색 결과는 7일간 캐싱됩니다.')} tabIndex={0}>
              <UiIcon name="Keyboard" size={15} />{t('workspace.metaResultHelp')}
          </div>
          <div className="meta-api-action-controls">
            <button onClick={onClose}>{text('btn_close', '닫기')}</button>
            {onUseCover && (
              <button
                className="cover"
                disabled={!selected || !selectedCoverUrl || comicVineDetailPending}
                onClick={() => selected && onUseCover(selected)}
              >
                <UiIcon name="ImageOutline" size={15} />{t('metadata_search_settings.useCover')}<kbd>X</kbd>
              </button>
            )}
            <button className="primary" title="C" disabled={!selected || comicVineDetailPending || savingTag} onClick={() => selected && onSelect(selected)}>
                <UiIcon name="Check" size={15} />{text('btn_select', '선택')}<kbd>C</kbd>
            </button>
          </div>
        </div>
      </div>
        {coverPreview && <CoverPreviewDialog {...coverPreview} t={t} onClose={() => setCoverPreview(null)} />}
        {settingsOpen && <MetadataSearchSettingsDialog
            settings={searchSettings} initialType={searchSettingType} onSave={onSaveSearchSettings}
            onClose={() => { setSettingsOpen(false); settingsButtonRef.current?.focus(); }}
            onClearCache={clearSearchCache} clearingCache={clearingCache} cacheError={cacheError}
            searchLoading={state.loading} t={t} />}
    </div>
  );
}

function fitMetadataCover({ currentTarget: image }) {
    if (image.naturalWidth && image.naturalHeight) {
        image.style.setProperty('--meta-cover-ratio', image.naturalWidth / image.naturalHeight);
    }
}

function RemoteCoverImage({ src, requests, className, fallbackClassName, previewLabel, onPreview }) {
    const url = String(src || '').trim();
    const preview = Boolean(onPreview);
    const [loaded, setLoaded] = useState(null);

    useEffect(() => {
        if (!url) {
            setLoaded(null);
            return;
        }
        let current = true;
        const load = async () => {
            let source = url;
            if (!url.startsWith('bookmanager-thumbnail:') && !/^(data:|file:|blob:)/i.test(url)) {
                if (!requests.has(url)) {
                    requests.set(url, window.electronAPI.fetchImageDataUrl(url));
                }
                source = await requests.get(url);
            }
            if (!current) return;
            if (preview && source) {
                // Keep the displayed cover until the selected image is ready to paint.
                const image = new Image();
                image.src = source;
                await image.decode();
            }
            if (current) setLoaded(source ? { url, src: source } : null);
        };
        load().catch(() => {
            requests.delete(url);
            if (current) setLoaded(null);
        });
        return () => { current = false; };
    }, [url, requests, preview]);

    if (!url || !loaded) return <CoverArtwork className={fallbackClassName} />;
    const artwork = <SmoothCoverImage src={loaded.src} alt="" className={className} draggable={false}
        onLoad={fitMetadataCover} onError={() => setLoaded(null)} />;
    if (!preview) return artwork;

    const openPreview = event => {
        const button = event.currentTarget;
        const image = button.querySelector('img');
        if (loaded.url !== url || !image?.naturalWidth) return;
        // The displayed bitmap may have been resampled to thumbnail size.
        onPreview({ src: loaded.src, sourceElement: image, returnFocusElement: button });
    };
    return (
        <button type="button" className="meta-api-cover-trigger" aria-haspopup="dialog" aria-label={previewLabel}
            disabled={loaded.url !== url} onClick={openPreview}>
            {artwork}
            <UiIcon name="ZoomIn" size={24} />
        </button>
    );
}

export { MetadataTab, MetadataSearchDialog };
export default MetadataTab;
