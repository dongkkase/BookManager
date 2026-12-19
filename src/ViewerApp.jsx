import { epubTtsText, sliceEpubTtsEdits } from '../electron/epubTts.js';
import { selectionEpubTtsText } from './viewerEpubTts.js';
import React, { useCallback, useContext, useEffect, useImperativeHandle, useLayoutEffect, useMemo, useRef, useState } from 'react';
import ViewerPageCurlBook, { PAGE_CURL_SNAPSHOT_TIMEOUT } from './ViewerPageCurlBook';
import ViewerComicScroll from './ViewerComicScroll';
import { useComicPageRequest } from './useComicPageRequest';
import { comicBackgroundPageUrl, createComicPageRequest, limitComicPageData, observeComicThumbnail, retainComicImageSource } from './viewerComicResources';
import * as pdfjsLib from 'pdfjs-dist';
import pdfWorkerUrl from 'pdfjs-dist/build/pdf.worker.mjs?url';
import { loadViewerPdfDocument } from './viewerPdfLoader';
import { viewerPdfResourceOptions } from './viewerPdfResources';
import { pdfAutoSpreadStepSize, scanViewerPdfPageRatios } from './viewerPdfAutoFlow';
import { mergeReadiveResumeState, resolveReadiveResumePage } from './readiveViewerResume';
import { DEFAULT_HIGHLIGHT_COLOR, HIGHLIGHT_COLORS, normalizeHighlightColor } from './highlightColors.js';
import { isLibraryReadingStorageAllowed, pruneLibraryReadingStorage, readReadingPosition } from './libraryReadingStorage';
import { createViewerTtsRequests } from './viewerTtsRequests';
import { reportViewerTtsUsage } from './viewerTtsTelemetry';
import { normalizeSupertonicReading, prepareSupertonicPages, splitSupertonicRequests, supertonicReadingCacheKey } from '../electron/supertonicReading.js';
import { SupertonicTtsSettings } from './components/viewer/SupertonicTtsSettings';
import { useTts } from 'tts-react';
import { FaIcon } from './components/FaIcon';
import { TooltipLayer } from './components/TooltipLayer';
import MenuSurface from './components/MenuSurface';
import { CoverArtwork } from './components/CoverArtwork';
import { AudiobookViewer } from './components/viewer/AudiobookViewer';
import { ViewerScrollOptions, ViewerScrollPopover } from './components/viewer/ViewerScrollControls';
import EpubOriginalDocument, { canMeasureEpubTextTogether, EpubTextMeasurementFrame } from './components/viewer/EpubOriginalDocument';
import EpubSlideThumbWindow from './components/viewer/EpubSlideThumbWindow';
import EpubInlineMedia from './components/viewer/EpubInlineMedia';
import { EpubAudioControls } from './components/viewer/EpubAudioControls';
import { mapEpubAudioTracks } from './epubAudioContext';
import { loadViewerEpub } from './loadViewerEpub';
import { epubAudioBlockNodes, separateEpubAudioBlockImages, sliceEpubAudioBlock } from './epubAudioPagination';
import { useEpubAudioContext } from './useEpubAudioContext';
import { useEpubAudioPlayback } from './useEpubAudioPlayback';
import { restoreEpubOriginalScrollPosition } from './epubOriginalScrollRestore';
import { captureComicScrollPosition, normalizeComicScrollPosition, restoreComicScrollPosition } from './viewerComicScrollPosition';
import { buildEpubOpeningPages, buildOriginalEpubPages, captureEpubReadingPosition, epubOpeningChapters, resolveEpubReadingPosition } from './epubOriginalPagination';
import { normalizeScrollSettings } from './viewerScroll';
import { useViewerScroll } from './useViewerScroll';
import { normalizeViewerFlowMode, resolveViewerFlowMode, textPageOffsets, textPageIndexAtOffset, webtoonZoomForWidth, webtoonWidthReference, webtoonPageSize } from './viewerAutoFlow';
import { DEFAULT_READER_PAPER_SIZE, READER_PAPER_SIZES, normalizeReaderPaperSize, readerPageFrameSize } from './viewerReaderPageSize';
import { createWebtoonDetectionSession } from './viewerWebtoonDetection';
import { loadViewerWebtoonDecision } from './loadViewerWebtoonDecision';
import { applyMotionPreference } from './motionPolicy';
import { useReducedMotion } from './hooks/useReducedMotion';
import { Toast } from './components/Toast';
import { useReadingActivity } from './hooks/useReadingActivity';
import { useViewerTtsTransition } from './hooks/useViewerTtsTransition';
import { comicDownsampleTarget, paintComicDownsample } from './comicImageDownsample';
import { paintAmbientCanvasFromSource } from './viewerAmbient';
import ViewerComicPngThumbnail from './ViewerComicPngThumbnail';
import ViewerComicTiledPage from './ViewerComicTiledPage';
import useComicPngPage from './useComicPngPage';
import { normalizeViewerArrowKeyMode, viewerArrowKeyPageDelta } from './viewerArrowKeyPolicy';
import { buildComicSlideThumbGroups, buildSlideThumbGroups } from './viewerComicSlideThumbs';
import {
  buildFlipBookPageModel,
  buildFlipBookStructureKey,
  finishAndTurnFlipBookToPage,
  getFlipBookAmbientEntries,
  getFlipBookCurrentGroupEntries,
  getFlipBookNearbyGroupEntries,
  getSplitSpreadFrameStyle,
} from './viewerFlipBook';
import {
  adjacentSpreadPageStartIndex,
  adjacentSpreadSelectionIndex,
  resolveSpreadPageStartIndex,
} from './viewerSpreadNavigation';
import loadingCat from './images/rainbow cat remix.gif';
import { useAppearanceRoot } from './hooks/useAppAppearance';
import { ViewerPosition } from './components/ViewerPosition';
import fitWidthOrHeightIcon from './images/fit_width_or_height.svg';
import fitToPageIcon from './images/fit_to_page.svg';
import fullScreenIcon from './images/full_screen.svg';
import helpIcon from './images/help.svg';
import leftReadIcon from './images/left_read.svg';
import plusMinusIcon from './images/plus_minus.svg';
import readModeDoublePageIcon from './images/read_mode_double_page.svg';
import readModeAutoPageIcon from './images/read_mode_auto_page.svg';
import readModeOnePageIcon from './images/read_mode_one_page.svg';
import readModeScrollIcon from './images/read_mode_scroll.svg';
import showFullSizeIcon from './images/show_full_size.svg';
import listSearchIcon from './images/list_search.svg';
import personRunningIcon from './images/person-running.svg';
import slideNavigationIcon from './images/slide_navigation.svg';
import toolbarIcon from './images/toolbar.svg';
import voiceSelectionIcon from './images/voice_selection.svg';
import { getCurrentLanguage, setLanguage, translate } from './utils/i18n';
import './styles/AppAppearance.css';
import './styles/WorkspaceGuide.css';
import './styles/viewer.css';
import './styles/ViewerWorkspace.css';

const VIEWER_DIAGNOSTICS_DELAY_MS = 1500;
const VIEWER_RENDER_REFRESH_DELAY_MS = 60_000;

function viewerImageSource(image) {
    const source = image.currentSrc || image.src || '';
    return source.length > 1000 ? `${source.slice(0, 1000)}...` : source;
}

if (typeof window !== 'undefined') {
    window.addEventListener('error', event => {
        if (!(event.target instanceof HTMLImageElement)) return;

        console.error(`[Viewer] Image failed to load: ${viewerImageSource(event.target)}`);
    }, true);

    window.setTimeout(() => {
        const viewer = document.querySelector('.viewer-app');
        const images = Array.from(document.images);
        const loadedImages = images.filter(image => image.complete && image.naturalWidth > 0).length;
        const failedImages = images.filter(image => image.complete && image.naturalWidth === 0).length;
        const pendingImages = images.length - loadedImages - failedImages;
        const backgroundColor = element => element
            ? window.getComputedStyle(element).backgroundColor
            : null;

        console.info(`[Viewer] Initial visual state: ${JSON.stringify({
            headDisplay: backgroundColor(document.head) === null
                ? null
                : window.getComputedStyle(document.head).display,
            bodyBackground: backgroundColor(document.body),
            rootBackground: backgroundColor(document.getElementById('root')),
            viewerBackground: backgroundColor(viewer),
            misplacedStyleElements: document.querySelectorAll('body style, #root style').length,
            images: {
                total: images.length,
                loaded: loadedImages,
                failed: failedImages,
                pending: pendingImages,
            },
        })}`);
    }, VIEWER_DIAGNOSTICS_DELAY_MS);
}

pdfjsLib.GlobalWorkerOptions.workerSrc = pdfWorkerUrl;

function viewerText(key, fallback, values) {
  if (!key) return fallback;
  const translated = translate(key, getCurrentLanguage(), values);
  return translated && translated !== key ? translated : fallback;
}

function isMacShortcutPlatform() {
  if (typeof navigator === 'undefined') return false;
  const platform = navigator.userAgentData?.platform || navigator.platform || '';
  return /Mac|iPhone|iPad|iPod/i.test(platform);
}

function viewerShortcutLabel(keys) {
  const isMac = isMacShortcutPlatform();
  return keys
    .map(key => key === 'Mod' ? (isMac ? '⌘' : 'Ctrl') : key)
    .join(isMac ? '' : '+');
}

function isShortcutModifierEvent(event = {}) {
  return event.ctrlKey || event.metaKey;
}

function isPlainSpaceKeyEvent(event = {}) {
  return !event.ctrlKey
    && !event.metaKey
    && !event.altKey
    && (event.code === 'Space' || event.key === ' ' || event.key === 'Spacebar');
}

function stopKeyboardShortcutEvent(event) {
  event.preventDefault?.();
  event.stopPropagation?.();
  event.stopImmediatePropagation?.();
  event.nativeEvent?.stopImmediatePropagation?.();
}

const VIEW_MODES = [
  { id: 'width', label: '가로 맞춤', labelKey: 'viewer.fit.width', key: '7', iconSrc: fitWidthOrHeightIcon },
  { id: 'height', label: '높이 맞춤', labelKey: 'viewer.fit.height', key: '8', iconSrc: fitWidthOrHeightIcon, rotate: 90 },
  { id: 'fit', label: '전체 맞춤', labelKey: 'viewer.fit.fit', key: '9', iconSrc: showFullSizeIcon },
  { id: 'actual', label: '원본 크기', labelKey: 'viewer.fit.actual', key: '0', iconSrc: fitToPageIcon },
];
const FLOW_MODES = [
    { id: 'auto', label: '자동 보기', labelKey: 'viewer.read_mode.auto', iconSrc: readModeAutoPageIcon },
  { id: 'single', label: '한장보기', labelKey: 'viewer.read_mode.single', iconSrc: readModeOnePageIcon },
  { id: 'spread', label: '두장보기', labelKey: 'viewer.read_mode.spread', iconSrc: readModeDoublePageIcon },
  { id: 'scroll', label: '스크롤', labelKey: 'viewer.read_mode.scroll', iconSrc: readModeScrollIcon },
];
const COVER_DISPLAY_OPTIONS = [
    { id: 'spread', label: '두장보기에 포함', labelKey: 'viewer.settings.cover_in_spread', iconSrc: readModeDoublePageIcon },
    { id: 'single', label: '단독 표시', labelKey: 'viewer.settings.cover_alone', iconSrc: readModeOnePageIcon },
];
const EPUB_STYLE_OPTIONS = [
    { id: 'original', label: '원본 스타일', labelKey: 'viewer.settings.epub_style_original', icon: 'bookOpen' },
    { id: 'optimized', label: '읽기 최적화', labelKey: 'viewer.settings.epub_style_optimized', icon: 'sliders' },
];
const READING_DIRECTION_OPTIONS = [
    { id: 'ltr', label: '왼쪽에서 오른쪽', labelKey: 'viewer.settings.reading_ltr', iconSrc: leftReadIcon, rotate: 180 },
    { id: 'rtl', label: '오른쪽에서 왼쪽', labelKey: 'viewer.settings.reading_rtl', iconSrc: leftReadIcon },
];
const SLIDE_NAV_OPTIONS = [
    { id: 'show', label: '표시', labelKey: 'viewer.option.visibility_show', iconSrc: slideNavigationIcon },
    { id: 'hide', label: '숨기기', labelKey: 'viewer.option.visibility_hide', icon: 'eyeSlash' },
];
const THEMES = [
  { id: 'dark', label: '다크', bg: '#181818', fg: '#ededed', headerFg: '#b1b1b1', footerFg: '#a0a0a0' },
  { id: 'black', label: '블랙', bg: '#050505', fg: '#f1f1f1', headerFg: '#afafaf', footerFg: '#9c9c9c' },
  { id: 'paper', label: '종이', bg: '#f2ead9', fg: '#252018', headerFg: '#5e594e', footerFg: '#6f695d' },
  { id: 'sepia', label: '세피아', bg: '#d8c3a0', fg: '#24190d', headerFg: '#564936', footerFg: '#5e4f3c' },
  { id: 'white', label: '화이트', bg: '#f7f7f7', fg: '#202020', headerFg: '#5c5c5c', footerFg: '#6d6d6d' },
  { id: 'green', label: '그린', bg: '#dfeedd', fg: '#162018', headerFg: '#4e5a4f', footerFg: '#5e6a5f' },
];
const DEFAULT_READER_SETTINGS = {
    paperSize: DEFAULT_READER_PAPER_SIZE,
    epubStyle: 'original',
    epubOriginalTheme: 'original',
    epubOriginalVerticalPadding: 40,
    epubOriginalHorizontalPadding: 40,
  theme: 'dark',
  fontFamily: 'Noto Sans KR',
  fontScale: 100,
  lineHeightPercent: 40,
  lineHeightStep: 4,
  letterSpacing: 0,
  verticalPadding: 36,
  horizontalPadding: 42,
  paragraphSpacing: 28,
  textAlign: 'left',
  textDirection: 'horizontal',
  showHeader: true,
  showFooter: true,
  wrapMode: 'word',
  pageEffect: 'none',
  arrowKeyMode: 'reading-natural',
};
const DEFAULT_FONT_GROUPS = {
  epub: [],
  bundled: ['Noto Sans KR', 'Nanum Gothic', 'Nanum Gothic Coding', 'Jua'],
  system: ['Malgun Gothic', 'Segoe UI'],
};
const DEFAULT_VIEWER_BACKGROUND = {
  mode: 'solid',
  color: '#111111',
};
const VIEWER_TTS_SETTINGS_KEY = 'bookmanager-viewer-tts-settings';
const OPENAI_TTS_MODEL = 'gpt-4o-mini-tts';
const OPENAI_TTS_MAX_INPUT_LENGTH = 4000;
const REMOTE_TTS_PREFETCH_PAGE_LIMIT = 3;
const REMOTE_TTS_HISTORY_PAGE_LIMIT = 4;
const OPENAI_TTS_VOICES = [
  { id: 'marin', label: 'Marin' },
  { id: 'cedar', label: 'Cedar' },
  { id: 'alloy', label: 'Alloy' },
  { id: 'ash', label: 'Ash' },
  { id: 'ballad', label: 'Ballad' },
  { id: 'coral', label: 'Coral' },
  { id: 'echo', label: 'Echo' },
  { id: 'fable', label: 'Fable' },
  { id: 'nova', label: 'Nova' },
  { id: 'onyx', label: 'Onyx' },
  { id: 'sage', label: 'Sage' },
  { id: 'shimmer', label: 'Shimmer' },
  { id: 'verse', label: 'Verse' },
];
const OPENAI_TTS_VOICE_IDS = new Set(OPENAI_TTS_VOICES.map(voice => voice.id));
const SUPERTONIC_TTS_MAX_INPUT_LENGTH = 900;
const SUPERTONIC_TTS_VOICES = [
  { id: 'M1', label: 'Alex' },
  { id: 'M2', label: 'James' },
  { id: 'M3', label: 'Robert' },
  { id: 'M4', label: 'Sam' },
  { id: 'M5', label: 'Daniel' },
  { id: 'F1', label: 'Sarah' },
  { id: 'F2', label: 'Lily' },
  { id: 'F3', label: 'Jessica' },
  { id: 'F4', label: 'Olivia' },
  { id: 'F5', label: 'Emily' },
];
const SUPERTONIC_TTS_VOICE_IDS = new Set(SUPERTONIC_TTS_VOICES.map(voice => voice.id));
const GOOGLE_TTS_VOICES = [
  { id: 'ko-KR', label: 'Google 한국어', labelKey: 'viewer.tts.google_voice_ko' },
  { id: 'en-US', label: 'Google 영어(미국)', labelKey: 'viewer.tts.google_voice_en' },
  { id: 'ja-JP', label: 'Google 일본어', labelKey: 'viewer.tts.google_voice_ja' },
];
const GOOGLE_TTS_VOICE_IDS = new Set(GOOGLE_TTS_VOICES.map(voice => voice.id));
const DEFAULT_TTS_SETTINGS = {
  engine: 'system',
  rate: 1,
  voiceURI: '',
  supertonicVoice: 'M1',
  openaiVoice: 'marin',
  googleVoice: 'ko-KR',
  autoAdvance: false,
};
const TTS_VOICE_PREVIEW_TEXT = {
  ko: '안녕하세요! 오늘 하루 어떠세요?',
  en: 'Hello! How are you today?',
  ja: 'こんにちは！今日はどうですか？',
};
const VIEWER_BACKGROUND_COLORS = [
  { id: 'charcoal', label: '차콜', labelKey: 'viewer.background_color.charcoal', color: '#111111' },
  { id: 'black', label: '블랙', labelKey: 'viewer.background_color.black', color: '#050505' },
  { id: 'white', label: '화이트', labelKey: 'viewer.background_color.white', color: '#f7f7f7' },
  { id: 'gray', label: '그레이', labelKey: 'viewer.background_color.gray', color: '#2b2b2b' },
  { id: 'navy', label: '네이비', labelKey: 'viewer.background_color.navy', color: '#101927' },
  { id: 'green', label: '그린', labelKey: 'viewer.background_color.green', color: '#101d17' },
  { id: 'wine', label: '와인', labelKey: 'viewer.background_color.wine', color: '#241116' },
  { id: 'paper', label: '종이', labelKey: 'viewer.background_color.paper', color: '#d8c3a0' },
];
const IMMERSIVE_GRADIENTS = [
  ['rgba(52, 152, 219, 0.48)', 'rgba(18, 26, 38, 0.96)'],
  ['rgba(155, 89, 182, 0.44)', 'rgba(30, 18, 38, 0.96)'],
  ['rgba(46, 204, 113, 0.38)', 'rgba(14, 32, 22, 0.96)'],
  ['rgba(231, 76, 60, 0.34)', 'rgba(38, 16, 18, 0.96)'],
  ['rgba(241, 196, 15, 0.3)', 'rgba(40, 34, 16, 0.96)'],
];
const LINE_HEIGHT_MAX_STEP = 16;
const WRAP_OPTIONS = [
  { id: 'word', label: '단어단위', labelKey: 'viewer.option.wrap_word' },
  { id: 'char', label: '글자단위', labelKey: 'viewer.option.wrap_char' },
];
const PAGE_EFFECT_OPTIONS = [
  { id: 'none', label: '효과없음', labelKey: 'viewer.option.effect_none' },
  { id: 'slide', label: '슬라이드', labelKey: 'viewer.option.effect_slide' },
  { id: 'fade', label: '페이드', labelKey: 'viewer.option.effect_fade' },
  { id: 'page', label: '책 넘김', labelKey: 'viewer.option.effect_page' },
];
const ARROW_KEY_MODE_OPTIONS = [
  { id: 'reading-natural', label: '읽기방향에 자연스럽게', labelKey: 'viewer.option.arrow_key_reading_natural' },
  { id: 'ltr', label: '왼쪽에서 오른쪽', labelKey: 'viewer.option.arrow_key_ltr' },
];
const TEXT_ALIGN_OPTIONS = [
  { id: 'left', label: '왼쪽 맞춤', labelKey: 'viewer.option.align_left' },
  { id: 'justify', label: '양쪽 맞춤', labelKey: 'viewer.option.align_justify' },
  { id: 'right', label: '오른쪽 맞춤', labelKey: 'viewer.option.align_right' },
];
const TEXT_DIRECTION_OPTIONS = [
  { id: 'horizontal', label: '수평', labelKey: 'viewer.option.direction_horizontal' },
  { id: 'vertical', label: '수직', labelKey: 'viewer.option.direction_vertical' },
];
const VISIBILITY_OPTIONS = [
  { id: 'show', label: '표시', labelKey: 'viewer.option.visibility_show' },
  { id: 'hide', label: '숨기기', labelKey: 'viewer.option.visibility_hide' },
];
const ZOOM_MIN = 10;
const ZOOM_MAX = 500;
const ZOOM_STEP = 10;
const COMIC_ZOOM_STEP = 5;
const COMIC_HIGH_QUALITY_RENDER_DELAY_MS = 120;
const WHEEL_ZOOM_BUTTON_MASK = 1 | 2;
const READER_ALLOWED_HTML_TAGS = new Set([
  'a', 'abbr', 'article', 'b', 'blockquote', 'br', 'caption', 'cite', 'code', 'dd', 'div',
  'dl', 'dt', 'em', 'figcaption', 'figure', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'hr',
  'i', 'img', 'li', 'ol', 'p', 'pre', 'q', 'rp', 'rt', 'ruby', 's', 'section', 'small',
  'span', 'strong', 'sub', 'sup', 'table', 'tbody', 'td', 'tfoot', 'th', 'thead', 'tr',
  'u', 'ul',
]);
const READER_STAGE_PADDING = 14;
const SLIDE_NAV_HEIGHT = 116;
const READER_BASE_FONT_SIZE = 16;
const LEGACY_READER_BASE_FONT_SIZE = 14;
const READER_FONT_SCALE_MIN = 50;
const READER_FONT_SCALE_MAX = 200;
const READER_MIXED_IMAGE_HEIGHT_RATIO = 0.62;
const READER_MIXED_IMAGE_LINE_RATIO = 0.58;
const READER_INLINE_IMAGE_LINE_RATIO = 0.18;
const READER_FOOTER_SPACE = 56;
const READER_PAGE_BOTTOM_GUARD = 28;
const READER_PAGE_FIT_SCALE_MIN = 0.58;
const READER_PAGE_FIT_SCALE_DEFAULT = 1.16;
const READER_PAGE_FIT_SCALE_MAX = 1.42;
const READER_PAGE_FIT_SCALE_STEP = 0.88;
const READER_PAGE_FIT_SCALE_RECOVERY_STEP = 1.08;
const READER_RENDER_OVERFLOW_TOLERANCE = 3;
const READER_RENDER_UNDERFILL_THRESHOLD = 0.82;
const READER_SLIDE_WINDOW_RADIUS = 80;
const SWIPE_MIN_DISTANCE = 64;
const SWIPE_AXIS_LOCK_RATIO = 1.35;
const SWIPE_MAX_DURATION = 900;
const READER_TITLE_ONLY_TAGS = new Set(['h1', 'h2', 'h3', 'h4', 'h5', 'h6']);
const BOOK_PAGE_TURN_DURATION = 600;
const BOOK_AMBIENT_FADE_CLEANUP_BUFFER = 80;
const PAGE_EFFECT_CLEANUP_BUFFER = 40;
const PAGE_EFFECT_PREPARE_TIMEOUT = 1800;
const PAGE_EFFECT_DURATIONS = {
  slide: 220,
  fade: 260,
};
const VIEWER_IMAGE_DECODE_STATE = new WeakMap();
const TEXT_SELECTION_PAGE_SELECTOR = '[data-reader-page-index], [data-reader-index], [data-pdf-page-index]';
const EMPTY_PAGE_TURN = {
  format: '',
  effect: 'none',
  direction: 'next',
  sequence: 0,
  active: false,
  phase: 'idle',
  fromIndex: 0,
  toIndex: 0,
  progress: 0,
  duration: 0,
};

function pageTransitionLayerEntries(pageTurn, format, currentIndex) {
  const normalizedCurrentIndex = Math.max(0, Number(currentIndex) || 0);
  if (!pageTurn.active || pageTurn.format !== format) {
    return [{ index: normalizedCurrentIndex, role: 'current' }];
  }
  return [
    { index: Math.max(0, Number(pageTurn.fromIndex) || 0), role: 'outgoing' },
    { index: Math.max(0, Number(pageTurn.toIndex) || 0), role: 'incoming' },
  ];
}

function viewerImageIsPrepared(image) {
  if (!image?.complete) return false;
  if (image.naturalWidth < 1 || image.naturalHeight < 1 || typeof image.decode !== 'function') return true;
  const decodeState = VIEWER_IMAGE_DECODE_STATE.get(image);
  if (decodeState === 'ready') return true;
  if (decodeState === 'pending') return false;
  VIEWER_IMAGE_DECODE_STATE.set(image, 'pending');
  image.decode()
    .catch(() => {})
    .finally(() => VIEWER_IMAGE_DECODE_STATE.set(image, 'ready'));
  return false;
}

function viewerElementsIncludingSelf(target, selector) {
  if (!target) return [];
  const elements = [...target.querySelectorAll(selector)];
  if (target.matches?.(selector)) elements.unshift(target);
  return elements;
}

function viewerPageTargetIsPrepared(targetLayer, format) {
  if (!targetLayer) return false;
  if (format === 'reader') {
    if ([...targetLayer.querySelectorAll('.viewer-epub-original-frame')].some(frame => frame.dataset.originalReady !== 'true')) return false;
    const images = [...targetLayer.querySelectorAll('img')];
    return images.every(viewerImageIsPrepared);
  }
  if (format === 'comic') {
    const loadingPlaceholders = viewerElementsIncludingSelf(targetLayer, '.viewer-comic-placeholder:not(.is-error)');
    if (loadingPlaceholders.length > 0) return false;
    const frames = viewerElementsIncludingSelf(targetLayer, '.viewer-comic-page-frame');
    if (frames.length < 1) {
      return viewerElementsIncludingSelf(targetLayer, '.viewer-comic-placeholder.is-error').length > 0;
    }
    return frames.every(frame => {
      if (frame.classList.contains('viewer-comic-tiled-page')) return frame.dataset.comicTiledReady === 'true';
      const image = frame.querySelector('.viewer-comic-image');
      const imageReady = Boolean(
        image?.naturalWidth > 0
        && image.naturalHeight > 0
        && viewerImageIsPrepared(image)
      );
      const highQualityExpected = frame.dataset.highQualityRender === 'true';
      return imageReady && (!highQualityExpected || frame.dataset.highQualitySettled === 'true');
    });
  }
  if (format === 'pdf') {
    const pages = viewerElementsIncludingSelf(targetLayer, '.viewer-pdf-page');
    if (pages.length < 1) return false;
    return pages.every(page => page.querySelector('.viewer-pdf-canvas-wrap.is-ready, .viewer-pdf-canvas-wrap.is-error'));
  }
  return true;
}

function viewerInitialRenderIsPrepared(root, { format, flowMode, pageIndex }) {
  if (!root) return false;
  if (root.querySelector('.viewer-error')) return true;

  const flipBook = root.querySelector('.viewer-flipbook-stage');
  if (flipBook) {
    const visibleItems = [...flipBook.querySelectorAll('[data-curl-visible="true"]')].filter(item => {
      const style = window.getComputedStyle?.(item);
      const rect = item.getBoundingClientRect?.();
      return style?.display !== 'none'
        && style?.visibility !== 'hidden'
        && (!rect || (rect.width > 0 && rect.height > 0));
    });
    if (visibleItems.length < 1) return false;
    return visibleItems.every(item => {
      const target = item.matches?.('[data-flipbook-index]')
        ? item
        : item.querySelector('[data-flipbook-index]');
      if (target?.classList?.contains('is-blank')) return true;
      return viewerPageTargetIsPrepared(target, format);
    });
  }

  if (flowMode === 'scroll') {
    const normalizedIndex = Math.max(0, Number(pageIndex) || 0);
    const targetSelector = format === 'comic'
      ? `.viewer-comic-scroll-page[data-page-index="${normalizedIndex}"], .viewer-comic-page-frame[data-page-index="${normalizedIndex}"], .viewer-comic-placeholder[data-page-index="${normalizedIndex}"]`
      : format === 'pdf'
        ? `.viewer-pdf-page[data-pdf-page-index="${normalizedIndex}"]`
        : `[data-reader-index="${normalizedIndex}"], [data-reader-page-index="${normalizedIndex}"]`;
    return viewerPageTargetIsPrepared(root.querySelector(targetSelector), format);
  }

  const currentLayer = root.querySelector('.viewer-page-transition-layer.is-current');
  return viewerPageTargetIsPrepared(currentLayer, format);
}

function clamp(value, min, max) {
  return Math.max(min, Math.min(max, value));
}

function clampNumber(value, min, max, fallback) {
  const number = Number(value);
  return clamp(Number.isFinite(number) ? number : fallback, min, max);
}

function fitScaleForViewMode(viewMode, widthScale, heightScale) {
  return viewMode === 'actual'
    ? 1
    : viewMode === 'height'
      ? heightScale
    : viewMode === 'fit'
      ? Math.min(widthScale, heightScale)
      : widthScale;
}

function normalizeTtsSettings(settings = {}) {
  const supertonicVoice = String(settings.supertonicVoice || DEFAULT_TTS_SETTINGS.supertonicVoice).trim().toUpperCase();
  const openaiVoice = String(settings.openaiVoice || DEFAULT_TTS_SETTINGS.openaiVoice).trim();
  const googleVoice = String(settings.googleVoice || DEFAULT_TTS_SETTINGS.googleVoice).trim();
  const engine = settings.engine === 'openai'
    ? 'openai'
    : settings.engine === 'google'
      ? 'google'
      : settings.engine === 'supertonic'
        ? 'supertonic'
        : 'system';
  return {
    engine,
    rate: clampNumber(settings.rate, 0.5, 2, DEFAULT_TTS_SETTINGS.rate),
    voiceURI: String(settings.voiceURI || ''),
    supertonicVoice: SUPERTONIC_TTS_VOICE_IDS.has(supertonicVoice) ? supertonicVoice : DEFAULT_TTS_SETTINGS.supertonicVoice,
    supertonicReading: normalizeSupertonicReading(settings.supertonicReading),
    openaiVoice: OPENAI_TTS_VOICE_IDS.has(openaiVoice) ? openaiVoice : DEFAULT_TTS_SETTINGS.openaiVoice,
    googleVoice: GOOGLE_TTS_VOICE_IDS.has(googleVoice) ? googleVoice : DEFAULT_TTS_SETTINGS.googleVoice,
    autoAdvance: settings.autoAdvance === true,
  };
}

function ttsVoicePreviewText(language = 'ko') {
  const normalizedLanguage = String(language || '')
    .trim()
    .replaceAll('_', '-')
    .toLowerCase()
    .split('-')[0];
  return TTS_VOICE_PREVIEW_TEXT[normalizedLanguage] || TTS_VOICE_PREVIEW_TEXT.ko;
}

const TTS_BRACKETED_TEXT_PATTERN = /\([^()]*\)|\[[^[\]]*\]|\{[^{}]*\}|（[^（）]*）|［[^［］]*］|【[^【】]*】/gu;
const TTS_BRACKET_CHARACTER_PATTERN = /[()\[\]{}（）［］【】]/gu;
const TTS_SPECIAL_CHARACTER_PATTERN = /[^\p{L}\p{N}\s.,!?;:。！？、'’]/gu;

function removeTtsBracketedText(text = '') {
  let result = String(text || '');
  let nextResult = result.replace(TTS_BRACKETED_TEXT_PATTERN, ' ');
  while (nextResult !== result) {
    result = nextResult;
    nextResult = result.replace(TTS_BRACKETED_TEXT_PATTERN, ' ');
  }
  return nextResult.replace(TTS_BRACKET_CHARACTER_PATTERN, ' ');
}

function normalizeTtsText(text = '', preserveDialogue = false) {
  return removeTtsBracketedText(text)
    .replace(/\u00a0/g, ' ')
    .replace(preserveDialogue ? /[^\p{L}\p{N}\s.,!?;:。！？、'‘’`"“”「」『』]/gu : TTS_SPECIAL_CHARACTER_PATTERN, ' ')
    .replace(/[ \t]+/g, ' ')
    .replace(/ *\n */g, '\n')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
}

function systemVoiceMatchesLanguage(voice, language) {
  const targetLanguage = String(language || '')
    .trim()
    .replaceAll('_', '-')
    .toLowerCase()
    .split('-')[0];
  const voiceLanguage = String(voice?.lang || '')
    .trim()
    .replaceAll('_', '-')
    .toLowerCase()
    .split('-')[0];
  return Boolean(targetLanguage && voiceLanguage && targetLanguage === voiceLanguage);
}

function splitTtsTextIntoChunks(text = '', maxLength = OPENAI_TTS_MAX_INPUT_LENGTH, preserveDialogue = false, prepared = false) {
    const source = prepared ? String(text || '').trim() : normalizeTtsText(text, preserveDialogue);
    if (preserveDialogue) return splitSupertonicRequests(source, maxLength);
  if (!source) return [];
  if (source.length <= maxLength) return [source];

  const chunks = [];
  let remaining = source;
  const delimiters = ['\n\n', '\n', '. ', '! ', '? ', '。', '！', '？', '다. ', '요. '];

  while (remaining.length > maxLength) {
    const slice = remaining.slice(0, maxLength);
    let cutIndex = -1;
    let cutLength = 0;
    for (const delimiter of delimiters) {
      const index = slice.lastIndexOf(delimiter);
      if (index > Math.floor(maxLength * 0.55) && index + delimiter.length > cutIndex + cutLength) {
        cutIndex = index;
        cutLength = delimiter.length;
      }
    }
    const cut = cutIndex >= 0 ? cutIndex + cutLength : maxLength;
    const chunk = remaining.slice(0, cut).trim();
    if (chunk) chunks.push(chunk);
    remaining = remaining.slice(cut).trim();
  }
  if (remaining) chunks.push(remaining);
  return chunks;
}

let detachedRemoteTtsAudio = null;
let detachedRemoteTtsToken = 0;
let detachedRemoteTtsCancel = null;
let detachedRemoteTtsRequests = null;

function isRemoteTtsEngine(engine) {
  return engine === 'openai' || engine === 'google' || engine === 'supertonic';
}

function getRemoteTtsApi(engine) {
  if (engine === 'supertonic') return window.viewerAPI?.createSupertonicTts;
  return engine === 'google'
    ? window.viewerAPI?.createGoogleTts
    : window.viewerAPI?.createOpenAiTts;
}

function detectViewerTtsLanguage(text = '', fallback = 'en') {
  if (/[가-힣ᄀ-ᇿ]/u.test(text)) return 'ko';
  if (/[぀-ヿ]/u.test(text)) return 'ja';
  if (/[A-Za-z]/u.test(text)) return 'en';
  return ['ko', 'en', 'ja'].includes(fallback) ? fallback : 'en';
}

function remoteTtsPayload(engine, text, settings, language = 'en') {
  if (engine === 'supertonic') {
    return {
      text,
      voice: settings.supertonicVoice,
      lang: detectViewerTtsLanguage(text, language),
      speed: 1,
      reading: normalizeSupertonicReading(settings.supertonicReading),
    };
  }
  if (engine === 'google') {
    return {
      text,
      voice: settings.googleVoice,
      speed: 1,
    };
  }
  return {
    text,
    model: OPENAI_TTS_MODEL,
    voice: settings.openaiVoice,
    speed: 1,
  };
}

function applyTtsAudioPlaybackRate(audio, rate) {
  if (!audio) return;
  const normalizedRate = clampNumber(rate, 0.5, 2, DEFAULT_TTS_SETTINGS.rate);
  audio.defaultPlaybackRate = normalizedRate;
  audio.playbackRate = normalizedRate;
}

function remoteTtsFallbackCode(engine) {
  if (engine === 'supertonic') return 'SUPERTONIC_TTS_FAILED';
  return engine === 'google' ? 'GOOGLE_TTS_ERROR' : 'OPENAI_TTS_ERROR';
}

function remoteTtsCode(engine, suffix) {
  if (engine === 'supertonic') return `SUPERTONIC_${suffix}`;
  if (engine === 'google') return `GOOGLE_TTS_${suffix}`;
  return `OPENAI_TTS_${suffix}`;
}

function remoteTtsMaxInputLength(engine) {
  return engine === 'supertonic' ? SUPERTONIC_TTS_MAX_INPUT_LENGTH : OPENAI_TTS_MAX_INPUT_LENGTH;
}

function remoteTtsVoiceCacheKey(settings, language) {
  const voice = settings.engine === 'supertonic'
    ? settings.supertonicVoice
    : settings.engine === 'google'
      ? settings.googleVoice
      : settings.openaiVoice;
  return `${settings.engine}:${voice}:${language}${settings.engine === 'supertonic' ? `:${supertonicReadingCacheKey(settings.supertonicReading)}` : ''}`;
}

function remoteTtsPageCacheKey(page, settings, language) {
  return JSON.stringify([
    remoteTtsVoiceCacheKey(settings, language),
    Number(page?.pageIndex) || 0,
    String(page?.text || '').trim(),
  ]);
}

function stopDetachedRemoteTtsAudio() {
    detachedRemoteTtsRequests?.cancel();
    detachedRemoteTtsRequests = null;
  detachedRemoteTtsCancel?.();
  const audio = detachedRemoteTtsAudio;
  if (audio) {
    audio.pause?.();
    audio.removeAttribute?.('src');
    audio.src = '';
    audio.load?.();
  }
  detachedRemoteTtsAudio = null;
  detachedRemoteTtsCancel = null;
}

function playDetachedRemoteTtsAudio(dataUrl, token, engine, rate, onPlaybackStart) {
  return new Promise((resolve, reject) => {
    if (typeof Audio !== 'function') {
      reject(Object.assign(new Error('Remote TTS is not available.'), {
        code: remoteTtsCode(engine, 'UNSUPPORTED'),
      }));
      return;
    }
    const audio = new Audio(dataUrl);
    applyTtsAudioPlaybackRate(audio, rate);
    let settled = false;
    let playbackStarted = false;
    const cleanup = () => {
      audio.onplaying = null;
      audio.onended = null;
      audio.onerror = null;
      if (detachedRemoteTtsCancel === cancel) detachedRemoteTtsCancel = null;
    };
    const finish = result => {
      if (settled) return;
      settled = true;
      cleanup();
      resolve(result);
    };
    const fail = error => {
      if (settled) return;
      settled = true;
      cleanup();
      reject(error);
    };
    const notifyPlaybackStart = () => {
      if (settled || playbackStarted || detachedRemoteTtsToken !== token) return;
      playbackStarted = true;
      onPlaybackStart?.();
    };
    const cancel = () => finish('cancelled');
    detachedRemoteTtsAudio = audio;
    detachedRemoteTtsCancel = cancel;
    audio.onplaying = notifyPlaybackStart;
    audio.onended = () => finish('ended');
    audio.onerror = () => fail(Object.assign(new Error('Remote TTS audio playback failed.'), {
      code: remoteTtsCode(engine, 'AUDIO_ERROR'),
    }));
    const playPromise = audio.play();
    if (playPromise?.then) {
      playPromise.then(notifyPlaybackStart).catch(fail);
    } else {
      notifyPlaybackStart();
    }
    if (detachedRemoteTtsToken !== token) finish('cancelled');
  });
}

function remoteTtsToastMessage(error, engine = 'openai') {
  if (engine === 'supertonic') {
    if (error?.code === 'SUPERTONIC_MODEL_MISSING') {
      return viewerText('viewer.tts.supertonic_model_missing', '환경설정 > TTS 설정에서 Supertonic 3 모델을 설치하세요.');
    }
    if (error?.code === 'SUPERTONIC_MODEL_INVALID' || error?.code === 'SUPERTONIC_ARCHIVE_INVALID') {
      return viewerText('viewer.tts.supertonic_model_invalid', 'Supertonic 3 모델 파일이 손상되었습니다. 환경설정에서 모델을 다시 설치하세요.');
    }
    if (error?.code === 'SUPERTONIC_UNSUPPORTED') {
      return viewerText('viewer.tts.supertonic_unsupported', '현재 뷰어에서는 Supertonic TTS를 사용할 수 없습니다.');
    }
    const supertonicMessage = String(error?.message || '').trim();
    if (supertonicMessage) {
      return viewerText('viewer.tts.supertonic_error_detail', 'Supertonic TTS 오류: {message}', { message: supertonicMessage });
    }
    return viewerText('viewer.tts.error', 'TTS 재생 중 오류가 발생했습니다.');
  }
  if (engine === 'google') {
    if (error?.code === 'GOOGLE_TTS_KEY_MISSING') {
      return viewerText('viewer.tts.google_key_missing', '환경설정 > TTS API Key 설정에서 Google TTS 인증 정보를 입력하세요.');
    }
    if (error?.code === 'GOOGLE_TTS_INVALID_KEY') {
      return viewerText('viewer.tts.google_invalid_key', 'Google TTS 인증 정보가 올바르지 않거나 Cloud Text-to-Speech 권한이 없습니다.');
    }
    if (error?.code === 'GOOGLE_TTS_OAUTH_REQUIRED') {
      return viewerText('viewer.tts.google_oauth_required', 'Google Cloud TTS는 API key만으로 재생할 수 없습니다. 환경설정 > TTS API Key 설정에 서비스 계정 JSON 또는 JSON 파일 경로를 입력하세요.');
    }
    if (error?.code === 'GOOGLE_TTS_CREDENTIAL_INVALID' || error?.code === 'GOOGLE_TTS_AUTH_FAILED') {
      return viewerText('viewer.tts.google_auth_failed', 'Google TTS 서비스 계정 인증에 실패했습니다. 서비스 계정 JSON과 Cloud Text-to-Speech 권한을 확인하세요.');
    }
    if (error?.code === 'GOOGLE_TTS_QUOTA') {
      return viewerText('viewer.tts.google_quota', 'Google TTS 사용량 한도에 도달했습니다. 결제 또는 사용량 제한을 확인하세요.');
    }
    if (error?.code === 'GOOGLE_TTS_UNSUPPORTED') {
      return viewerText('viewer.tts.google_unsupported', '현재 뷰어에서는 Google TTS를 사용할 수 없습니다.');
    }
    const googleMessage = String(error?.message || '').trim();
    if (googleMessage) {
      return viewerText('viewer.tts.google_error_detail', 'Google TTS 오류: {message}', { message: googleMessage });
    }
    return viewerText('viewer.tts.error', 'TTS 재생 중 오류가 발생했습니다.');
  }
  if (error?.code === 'OPENAI_TTS_KEY_MISSING') {
    return viewerText('viewer.tts.openai_key_missing', '환경설정 > TTS API Key 설정에서 OpenAI TTS API Key를 입력하세요.');
  }
  if (error?.code === 'OPENAI_TTS_INVALID_KEY') {
    return viewerText('viewer.tts.openai_invalid_key', 'OpenAI TTS API Key가 올바르지 않습니다.');
  }
  if (error?.code === 'OPENAI_TTS_QUOTA') {
    return viewerText('viewer.tts.openai_quota', 'OpenAI TTS 사용량 한도에 도달했습니다. 결제 또는 사용량 제한을 확인하세요.');
  }
  if (error?.code === 'OPENAI_TTS_UNSUPPORTED') {
    return viewerText('viewer.tts.openai_unsupported', '현재 뷰어에서는 OpenAI TTS를 사용할 수 없습니다.');
  }
  const message = String(error?.message || '').trim();
  if (message) {
    return viewerText('viewer.tts.openai_error_detail', 'OpenAI TTS 오류: {message}', { message });
  }
  return viewerText('viewer.tts.error', 'TTS 재생 중 오류가 발생했습니다.');
}

async function speakDetachedRemoteTts(
  text,
  settings,
  onToast,
  language = 'en',
  onPlaybackStart,
  shouldStartPlayback,
  prepared = false,
    onPlaybackUsage,
) {
  const createRemoteTts = getRemoteTtsApi(settings.engine);
  if (typeof createRemoteTts !== 'function') {
    onToast?.(remoteTtsToastMessage({ code: remoteTtsCode(settings.engine, 'UNSUPPORTED') }, settings.engine), 'warning');
    return;
  }
  const chunks = splitTtsTextIntoChunks(text, remoteTtsMaxInputLength(settings.engine), settings.engine === 'supertonic', prepared);
  if (chunks.length === 0) {
    onToast?.(viewerText('viewer.tts.no_text', '읽을 텍스트가 없습니다.'), 'warning');
    return;
  }
  detachedRemoteTtsToken += 1;
  const token = detachedRemoteTtsToken;
  stopDetachedRemoteTtsAudio();
    const requests = createViewerTtsRequests(window.viewerAPI?.cancelTts);
    detachedRemoteTtsRequests = requests;
  let playbackStarted = false;
  const notifyPlaybackStart = () => {
    if (playbackStarted) return;
    playbackStarted = true;
    onPlaybackStart?.();
  };
  try {
    for (const chunk of chunks) {
      if (detachedRemoteTtsToken !== token) return;
      const result = await requests.run(createRemoteTts, remoteTtsPayload(settings.engine, chunk, settings, language));
      if (detachedRemoteTtsToken !== token) return;
      if (!result?.success || !result.dataUrl) {
        throw Object.assign(new Error(result?.error || 'Remote TTS failed.'), { code: result?.code || remoteTtsFallbackCode(settings.engine) });
      }
      if (!playbackStarted && shouldStartPlayback?.() === false) return;
      const playbackResult = await playDetachedRemoteTtsAudio(
        result.dataUrl,
        token,
        settings.engine,
        settings.rate,
        () => {
            onPlaybackUsage?.(result.model);
            notifyPlaybackStart();
        },
      );
      if (playbackResult === 'cancelled') return;
    }
  } catch (error) {
    if (detachedRemoteTtsToken === token) onToast?.(remoteTtsToastMessage(error, settings.engine), 'error');
  }
}

function readerItemTtsText(item = {}) {
    if (typeof item === 'string') return normalizeTtsText(item, true);
    if (typeof item.ttsText === 'string') return item.ttsText;
    const parts = [];
    if (Array.isArray(item.blocks) && item.blocks.length > 0) {
        item.blocks.forEach(block => {
            if (block?.text) parts.push(epubTtsText(block.text, block.ttsEdits));
        });
    } else if (item.text) {
        parts.push(epubTtsText(item.text, item.ttsEdits));
    }
    return parts.join('\n\n').trim();
}

function getPageEffectDirection(targetIndex, currentIndex) {
  return targetIndex > currentIndex ? 'next' : 'previous';
}

function invertPageEffectDirection(direction) {
  return direction === 'next' ? 'previous' : 'next';
}

function getReadingAdjustedPageEffectDirection(direction, readingDirection) {
  return readingDirection === 'rtl' ? invertPageEffectDirection(direction) : direction;
}

function scaledPageSizeForViewMode({ viewMode, baseWidth, baseHeight, availableWidth, availableHeight, zoom }) {
  const widthScale = Math.max(0.02, Number(availableWidth) || 1) / Math.max(1, Number(baseWidth) || 1);
  const heightScale = Math.max(0.02, Number(availableHeight) || 1) / Math.max(1, Number(baseHeight) || 1);
  const fitScale = fitScaleForViewMode(viewMode, widthScale, heightScale);
  const scale = clamp(fitScale * ((Number(zoom) || 100) / 100), 0.02, 10);
  return {
    scale,
    width: Math.max(1, Math.floor((Number(baseWidth) || 1) * scale)),
    height: Math.max(1, Math.floor((Number(baseHeight) || 1) * scale)),
  };
}

function supportsHighQualityComicDownsample(page = {}) {
  const mime = String(page.mime || '').toLowerCase();
  const name = String(page.name || page.basename || '').toLowerCase();
  return ['image/jpeg', 'image/png', 'image/webp', 'image/bmp'].includes(mime)
    || /\.(?:jpe?g|png|webp|bmp)$/.test(name);
}

function dragPanOverflowStateForTarget(node, panTarget) {
  if (!node || !panTarget) return { canPanX: false, canPanY: false };
  const targetRect = panTarget.getBoundingClientRect?.();
  const viewportRect = node.getBoundingClientRect?.();
  if (!targetRect || !viewportRect) return { canPanX: false, canPanY: false };
  return {
        canPanX: (targetRect.width > viewportRect.width + 1 && node.scrollWidth > node.clientWidth + 1)
            || targetRect.left < viewportRect.left - 1 || targetRect.right > viewportRect.right + 1,
        canPanY: (targetRect.height > viewportRect.height + 1 && node.scrollHeight > node.clientHeight + 1)
            || targetRect.top < viewportRect.top - 1 || targetRect.bottom > viewportRect.bottom + 1,
  };
}

function zoomAnchorSelectorForTarget(target) {
    if (target?.closest?.('.viewer-flipbook-stage')) return '.viewer-flipbook-scale';
  const anchorNode = target?.closest?.('[data-page-index], [data-pdf-page-index], [data-reader-page-index], [data-reader-index]');
  if (!anchorNode) return null;
  const attributeName = ['data-page-index', 'data-pdf-page-index', 'data-reader-page-index', 'data-reader-index']
    .find(name => anchorNode.hasAttribute?.(name));
  const value = attributeName ? anchorNode.getAttribute?.(attributeName) : null;
  if (value == null) return null;
  const escapedValue = String(value).replace(/\\/g, '\\\\').replace(/"/g, '\\"');
    return `[${attributeName}="${escapedValue}"]${attributeName === 'data-pdf-page-index' ? ' .viewer-pdf-canvas' : ''}`;
}

function FadingFlipBookAmbientLayer({ bookStyle, entries, renderPage }) {
    const reducedMotion = useReducedMotion();
  const enabled = typeof renderPage === 'function' && entries.length > 0;
  const groupKey = buildFlipBookStructureKey(entries);
  const renderPageRef = useRef(renderPage);
  const layerIdRef = useRef(0);
  const activeGroupKeyRef = useRef(enabled ? groupKey : '');
  const [layers, setLayers] = useState(() => enabled ? [{
    id: 0,
    groupKey,
    entries,
    visible: true,
  }] : []);
  renderPageRef.current = renderPage;

  useEffect(() => {
    if (!enabled) {
      activeGroupKeyRef.current = '';
      setLayers([]);
      return undefined;
    }
    if (reducedMotion) {
        activeGroupKeyRef.current = groupKey;
        layerIdRef.current += 1;
        setLayers([{ id: layerIdRef.current, groupKey, entries, visible: true }]);
        return undefined;
    }
    if (activeGroupKeyRef.current === groupKey) return undefined;

    activeGroupKeyRef.current = groupKey;
    layerIdRef.current += 1;
    const nextLayerId = layerIdRef.current;
    setLayers(current => {
      const outgoingLayer = [...current].reverse().find(layer => layer.visible)
        || current[current.length - 1];
      return [
        ...(outgoingLayer ? [outgoingLayer] : []),
        { id: nextLayerId, groupKey, entries, visible: false },
      ];
    });

    let revealFrame = 0;
    const mountFrame = window.requestAnimationFrame(() => {
      revealFrame = window.requestAnimationFrame(() => {
        setLayers(current => current.map(layer => ({
          ...layer,
          visible: layer.id === nextLayerId,
        })));
      });
    });
    const cleanupTimer = window.setTimeout(() => {
      setLayers(current => current.filter(layer => layer.id === nextLayerId));
    }, BOOK_PAGE_TURN_DURATION + BOOK_AMBIENT_FADE_CLEANUP_BUFFER);

    return () => {
      window.cancelAnimationFrame(mountFrame);
      if (revealFrame) window.cancelAnimationFrame(revealFrame);
      window.clearTimeout(cleanupTimer);
    };
  }, [enabled, groupKey, reducedMotion]);

  if (!enabled || layers.length < 1) return null;
  return (
    <div
      className="viewer-flipbook-ambient-layer"
      style={{
        ...bookStyle,
        '--viewer-flipbook-ambient-fade-duration': `${BOOK_PAGE_TURN_DURATION}ms`,
      }}
      aria-hidden="true"
    >
      {layers.map(layer => (
        <div
          key={`flipbook-ambient-layer-${layer.id}-${layer.groupKey}`}
          className={viewerClassName(
            'viewer-flipbook-ambient-fade-layer',
            layer.visible && 'is-visible',
          )}
        >
          {getFlipBookAmbientEntries(layer.entries).map(entry => (
            <div
              key={`flipbook-ambient-${entry.bookIndex}-${entry.sourceIndex ?? 'blank'}`}
              className={viewerClassName(
                'viewer-flipbook-ambient-slot',
                entry.blank && 'is-blank',
                entry.splitSpread && 'is-split-spread',
                `is-${entry.side}-page`,
              )}
            >
              {entry.blank ? null : renderPageRef.current?.(entry.sourceIndex, entry)}
            </div>
          ))}
        </div>
      ))}
    </div>
  );
}

const ViewerFlipBookPageRenderContext = React.createContext({
  renderPageRef: null,
  pageRenderDependency: null,
  mountedBookIndexes: null,
  currentBookIndexes: null,
  nearbyBookIndexes: null,
  highQualityBookIndexes: null,
  visualScale: 1,
});

function ViewerFlipBookPageContent({ entry }) {
  const renderState = useContext(ViewerFlipBookPageRenderContext);
  if (renderState.mountedBookIndexes && !renderState.mountedBookIndexes.has(entry.bookIndex)) return null;
  return renderState.renderPageRef?.current?.(entry.sourceIndex, entry, {
    isCurrentGroup: renderState.currentBookIndexes?.has(entry.bookIndex) || false,
    isNearCurrent: renderState.nearbyBookIndexes?.has(entry.bookIndex) || false,
    shouldRenderHighQuality: renderState.highQualityBookIndexes?.has(entry.bookIndex) || false,
    visualScale: renderState.visualScale,
    onAmbientReady: renderState.onAmbientReady,
  }) || null;
}

function ViewerFlipBook({
  bookKey,
  className = '',
  pageClassName = '',
  pageFormat = '',
  pageCount,
  currentPageIndex,
  spread = false,
  readingDirection = 'ltr',
  pageSize,
  getStepSizeForIndex,
  shouldSplitSinglePage,
  absoluteNavigationKey = 0,
  visualScale = 1,
  renderKey,
  epubPageSet,
  epubSessionId,
  leafKey,
  provideNearbyPageState = false,
  initialRenderLoading = false,
  renderAmbientPage,
  pdfAmbient = false,
  renderPage,
  onPageIndexChange,
    canStartDrag,
    onPageTurnStart,
    onPageTurnCancel,
}) {
    const reducedMotion = useReducedMotion();
  const flipBookRef = useRef(null);
  const stageRef = useRef(null);
  const lastAbsoluteNavigationKeyRef = useRef(absoluteNavigationKey);
  const absoluteTargetBookIndexRef = useRef(null);
  const renderPageRef = useRef(renderPage);
  const pageChangeStateRef = useRef(null);
    const dragTargetBookIndexRef = useRef(null);
    const [dragTargetBookIndex, setDragTargetBookIndex] = useState(null);
  renderPageRef.current = renderPage;
    const pdfAmbientBookKeyRef = useRef(bookKey);
    pdfAmbientBookKeyRef.current = bookKey;
    const [pdfAmbientState, setPdfAmbientState] = useState(() => ({ bookKey, sources: {} }));
    const handlePdfAmbientReady = useCallback((index, source) => {
        if (pdfAmbientBookKeyRef.current !== bookKey) return;
        setPdfAmbientState(current => {
            const sources = current.bookKey === bookKey ? current.sources : {};
            if (!source && !sources[index]) return current;
            const next = { ...sources };
            if (source) next[index] = source;
            else delete next[index];
            return { bookKey, sources: next };
        });
    }, [bookKey]);
  const normalizedPageCount = Math.max(0, Number(pageCount) || 0);
  const normalizedPageSize = {
    width: Math.max(1, Math.round(Number(pageSize?.width) || 1)),
    height: Math.max(1, Math.round(Number(pageSize?.height) || 1)),
  };
  const normalizedVisualScale = Math.max(0.02, Number(visualScale) || 1);
  const model = useMemo(() => buildFlipBookPageModel({
    pageCount: normalizedPageCount,
    spread,
    readingDirection,
    getStepSizeForIndex,
    shouldSplitSinglePage,
  }), [getStepSizeForIndex, normalizedPageCount, readingDirection, shouldSplitSinglePage, spread]);
    // Page size changes update the existing leaves without restarting image requests.
  const structureKey = useMemo(() => buildFlipBookStructureKey(model.entries), [model.entries]);
  const currentSourceIndex = clamp(Number(currentPageIndex) || 0, 0, Math.max(0, normalizedPageCount - 1));
  const currentBookIndex = model.pageToBookIndex.get(currentSourceIndex) ?? 0;
  const flipBookMountKey = `${bookKey}-${spread ? 'spread' : 'single'}-${readingDirection}-${normalizedPageCount}-${structureKey}`;
  const displayedSourceIndexRef = useRef(currentSourceIndex);
  const [ambientBookIndex, setAmbientBookIndex] = useState(() => currentBookIndex);
  const [displayedBookIndex, setDisplayedBookIndex] = useState(() => currentBookIndex);
  const pageStateBookKeyRef = useRef(bookKey);
  const pageStateMountKeyRef = useRef(flipBookMountKey);
  const previousPageSet = useRef(epubPageSet);
  const pageStateMountKeyChanged = pageStateMountKeyRef.current !== flipBookMountKey;
  const pageStateBookKeyChanged = pageStateBookKeyRef.current !== bookKey;
  const preservedDisplayedSourceIndex = pageStateBookKeyChanged || previousPageSet.current !== epubPageSet
    ? currentSourceIndex
    : clamp(
      Number(displayedSourceIndexRef.current) || 0,
      0,
      Math.max(0, normalizedPageCount - 1),
    );
  const remappedDisplayedBookIndex = model.pageToBookIndex.get(preservedDisplayedSourceIndex)
    ?? currentBookIndex;
  const effectiveAmbientBookIndex = pageStateMountKeyChanged
    ? remappedDisplayedBookIndex
    : ambientBookIndex;
  const effectiveDisplayedBookIndex = pageStateMountKeyChanged
    ? remappedDisplayedBookIndex
    : displayedBookIndex;
  const initialBookIndexRef = useRef(currentBookIndex);
  const flipBookMountKeyRef = useRef(flipBookMountKey);
  if (flipBookMountKeyRef.current !== flipBookMountKey) {
    flipBookMountKeyRef.current = flipBookMountKey;
    initialBookIndexRef.current = remappedDisplayedBookIndex;
  }
  useLayoutEffect(() => {
    if (previousPageSet.current !== epubPageSet) {
        dragTargetBookIndexRef.current = null;
        setDragTargetBookIndex(null);
        absoluteTargetBookIndexRef.current = null;
    }
    pageStateBookKeyRef.current = bookKey;
    pageStateMountKeyRef.current = flipBookMountKey;
    previousPageSet.current = epubPageSet;
    displayedSourceIndexRef.current = preservedDisplayedSourceIndex;
    setAmbientBookIndex(remappedDisplayedBookIndex);
    setDisplayedBookIndex(remappedDisplayedBookIndex);
  }, [epubPageSet, flipBookMountKey]);
  const bookPixelWidth = normalizedPageSize.width * (spread ? 2 : 1);
  const bookPixelHeight = normalizedPageSize.height;
  const scaledBookPixelWidth = bookPixelWidth * normalizedVisualScale;
  const scaledBookPixelHeight = bookPixelHeight * normalizedVisualScale;
  const bookStyle = useMemo(() => ({
    width: `${bookPixelWidth}px`,
    height: `${bookPixelHeight}px`,
  }), [bookPixelHeight, bookPixelWidth]);
  const scaleStyle = useMemo(() => ({
    width: `${bookPixelWidth}px`,
    height: `${bookPixelHeight}px`,
    transform: normalizedVisualScale === 1 ? undefined : `scale(${normalizedVisualScale})`,
    transformOrigin: 'center center',
    willChange: normalizedVisualScale === 1 ? undefined : 'transform',
  }), [bookPixelHeight, bookPixelWidth, normalizedVisualScale]);
  const stageStyle = useMemo(() => ({
    minWidth: `${Math.ceil(scaledBookPixelWidth) + 24}px`,
    minHeight: `${Math.ceil(scaledBookPixelHeight) + 24}px`,
  }), [scaledBookPixelHeight, scaledBookPixelWidth]);
  pageChangeStateRef.current = { currentBookIndex, model, onPageIndexChange, spread };
    const handleDragTurnStart = useCallback(target => {
        const nextPageIndex = model.bookToPageIndex.get(target);
        if (!Number.isInteger(nextPageIndex) || onPageTurnStart?.(nextPageIndex) === false) return false;
        dragTargetBookIndexRef.current = target;
        setDragTargetBookIndex(target);
        setAmbientBookIndex(target);
        return true;
    }, [model, onPageTurnStart]);
    const handleDragTurnCancel = useCallback(() => {
        if (dragTargetBookIndexRef.current === null) return;
        dragTargetBookIndexRef.current = null;
        setDragTargetBookIndex(null);
        setAmbientBookIndex(flipBookRef.current?.pageFlip?.().getCurrentPageIndex?.() ?? currentBookIndex);
        onPageTurnCancel?.();
    }, [currentBookIndex, onPageTurnCancel]);
    useLayoutEffect(() => {
        if (stageRef.current?.querySelector('[data-curl-dragging]')) {
            flipBookRef.current?.pageFlip?.().getRender?.().finishAnimation?.();
        }
    }, [normalizedVisualScale]);
  const handlePageChange = useCallback(bookIndex => {
    const pageChangeState = pageChangeStateRef.current;
    if (typeof pageChangeState?.onPageIndexChange !== 'function') return;
    const normalizedBookIndex = Math.max(0, Number(bookIndex) || 0);
    if (normalizedBookIndex !== pageChangeState.currentBookIndex && normalizedBookIndex !== dragTargetBookIndexRef.current) return;
    if (absoluteTargetBookIndexRef.current != null) {
      if (normalizedBookIndex !== absoluteTargetBookIndexRef.current) return;
      absoluteTargetBookIndexRef.current = null;
    }
    const fallbackBookIndex = pageChangeState.spread ? normalizedBookIndex - (normalizedBookIndex % 2) : normalizedBookIndex;
    const nextPageIndex = pageChangeState.model.bookToPageIndex.get(normalizedBookIndex)
      ?? pageChangeState.model.bookToPageIndex.get(fallbackBookIndex);
    setAmbientBookIndex(normalizedBookIndex);
    setDisplayedBookIndex(normalizedBookIndex);
        dragTargetBookIndexRef.current = null;
        setDragTargetBookIndex(null);
    if (Number.isInteger(nextPageIndex)) {
      displayedSourceIndexRef.current = nextPageIndex;
      pageChangeState.onPageIndexChange(nextPageIndex);
    }
  }, []);
  useLayoutEffect(() => {
    if (lastAbsoluteNavigationKeyRef.current !== absoluteNavigationKey) {
      lastAbsoluteNavigationKeyRef.current = absoluteNavigationKey;
            const pageFlip = flipBookRef.current?.pageFlip?.();
            pageFlip?.getRender?.().finishAnimation?.();
            absoluteTargetBookIndexRef.current = pageFlip?.getCurrentPageIndex?.() === currentBookIndex ? null : currentBookIndex;
      return;
    }
    if (
      absoluteTargetBookIndexRef.current != null
      && absoluteTargetBookIndexRef.current !== currentBookIndex
    ) {
      absoluteTargetBookIndexRef.current = null;
    }
  }, [absoluteNavigationKey, currentBookIndex]);
  useEffect(() => {
    let frameId = 0;
    let disposed = false;
    const startedAt = window.performance?.now?.() || Date.now();
    const targetEntries = getFlipBookCurrentGroupEntries(model.entries, currentBookIndex);

    const requestFlip = () => {
      if (disposed) return;
      const pageFlip = flipBookRef.current?.pageFlip?.();
      if (!pageFlip) {
        frameId = window.requestAnimationFrame(requestFlip);
        return;
      }
      const displayedIndex = Math.max(0, Number(pageFlip.getCurrentPageIndex?.()) || 0);
      if (displayedIndex === currentBookIndex) {
        displayedSourceIndexRef.current = currentSourceIndex;
        setDisplayedBookIndex(currentBookIndex);
        if (absoluteTargetBookIndexRef.current === currentBookIndex) {
          absoluteTargetBookIndexRef.current = null;
        }
        return;
      }
      if (reducedMotion) {
          setAmbientBookIndex(currentBookIndex);
          finishAndTurnFlipBookToPage(pageFlip, currentBookIndex);
          return;
      }
      const targetReady = targetEntries.every(entry => {
        if (entry.blank) return true;
        const target = stageRef.current?.querySelector?.(`[data-flipbook-index="${entry.bookIndex}"]`);
        return viewerPageTargetIsPrepared(target, pageFormat);
      });
      const now = window.performance?.now?.() || Date.now();
      if (targetReady || now - startedAt >= PAGE_EFFECT_PREPARE_TIMEOUT) {
        setAmbientBookIndex(currentBookIndex);
        const isAbsoluteNavigation = absoluteTargetBookIndexRef.current === currentBookIndex;
        const singleTurnDistance = spread ? 2 : 1;
        const isFarNavigation = Math.abs(displayedIndex - currentBookIndex) > singleTurnDistance;
        if (isAbsoluteNavigation || isFarNavigation) {
          if (finishAndTurnFlipBookToPage(pageFlip, currentBookIndex)) {
            displayedSourceIndexRef.current = currentSourceIndex;
            setDisplayedBookIndex(currentBookIndex);
            if (isAbsoluteNavigation) absoluteTargetBookIndexRef.current = null;
          } else if (isAbsoluteNavigation) {
            absoluteTargetBookIndexRef.current = null;
          }
        } else {
          pageFlip.flip(currentBookIndex);
        }
        return;
      }
      frameId = window.requestAnimationFrame(requestFlip);
    };

    if (reducedMotion) requestFlip();
    else frameId = window.requestAnimationFrame(requestFlip);
    return () => {
      disposed = true;
      if (frameId) window.cancelAnimationFrame(frameId);
    };
  }, [currentBookIndex, currentSourceIndex, pageFormat, reducedMotion, spread, structureKey]);
  const pageRenderDependency = renderKey ?? renderPage;
  const ambientEntries = useMemo(
    () => getFlipBookCurrentGroupEntries(model.entries, effectiveAmbientBookIndex),
    [effectiveAmbientBookIndex, model.entries],
  );
  const currentGroupEntries = useMemo(
    () => getFlipBookCurrentGroupEntries(model.entries, currentBookIndex),
    [currentBookIndex, model.entries],
  );
  const displayedGroupEntries = useMemo(
    () => getFlipBookCurrentGroupEntries(model.entries, effectiveDisplayedBookIndex),
    [effectiveDisplayedBookIndex, model.entries],
  );
  const currentBookIndexes = useMemo(
    () => new Set(currentGroupEntries.map(entry => entry.bookIndex)),
    [currentGroupEntries],
  );
    const dragGroupEntries = useMemo(
        () => dragTargetBookIndex === null ? [] : getFlipBookCurrentGroupEntries(model.entries, dragTargetBookIndex),
        [dragTargetBookIndex, model.entries],
    );
  const nearbyBookIndexes = useMemo(() => {
    if (!provideNearbyPageState) return null;
    return new Set(
      getFlipBookNearbyGroupEntries(model.entries, currentBookIndex)
        .map(entry => entry.bookIndex),
    );
  }, [currentBookIndex, model.entries, provideNearbyPageState]);
  const preloadKey = `${flipBookMountKey}:${currentGroupEntries[0]?.groupStartIndex ?? currentBookIndex}`;
  const [nearbyPreloadState, setNearbyPreloadState] = useState(() => ({ key: preloadKey, phase: 0 }));
  const nearbyPreloadPhase = nearbyPreloadState.key === preloadKey ? nearbyPreloadState.phase : 0;
  useEffect(() => {
    if (!provideNearbyPageState) return undefined;
    if (initialRenderLoading || effectiveDisplayedBookIndex !== currentBookIndex) {
      setNearbyPreloadState(current => (
        current.key === preloadKey && current.phase === 0
          ? current
          : { key: preloadKey, phase: 0 }
      ));
      return undefined;
    }
    if (nearbyPreloadPhase >= 2) return undefined;

    let idleId = null;
    let timerId = null;
    let disposed = false;
    const advance = () => {
      if (disposed) return;
      setNearbyPreloadState(current => {
        const phase = current.key === preloadKey ? current.phase : 0;
        if (phase >= 2) return current;
        return { key: preloadKey, phase: Math.min(2, phase + 1) };
      });
    };
    if (typeof window.requestIdleCallback === 'function') {
      idleId = window.requestIdleCallback(advance, { timeout: 500 });
    } else {
      timerId = window.setTimeout(advance, 120);
    }
    return () => {
      disposed = true;
      if (idleId !== null) window.cancelIdleCallback?.(idleId);
      if (timerId !== null) window.clearTimeout(timerId);
    };
  }, [
    currentBookIndex,
    effectiveDisplayedBookIndex,
    initialRenderLoading,
    nearbyPreloadPhase,
    preloadKey,
    provideNearbyPageState,
  ]);
  const mountedBookIndexes = useMemo(() => {
    if (!provideNearbyPageState) return null;
    const indexes = new Set([
      ...currentGroupEntries.map(entry => entry.bookIndex),
      ...displayedGroupEntries.map(entry => entry.bookIndex),
            ...dragGroupEntries.map(entry => entry.bookIndex),
    ]);
    if (nearbyPreloadPhase >= 1) {
      nearbyBookIndexes?.forEach(bookIndex => indexes.add(bookIndex));
    }
    return indexes;
  }, [
    currentGroupEntries,
    displayedGroupEntries,
        dragGroupEntries,
    nearbyBookIndexes,
    nearbyPreloadPhase,
    provideNearbyPageState,
  ]);
  const highQualityBookIndexes = useMemo(() => {
    if (!provideNearbyPageState) return null;
    const indexes = new Set([
      ...currentGroupEntries.map(entry => entry.bookIndex),
      ...displayedGroupEntries.map(entry => entry.bookIndex),
            ...dragGroupEntries.map(entry => entry.bookIndex),
    ]);
    if (nearbyPreloadPhase >= 2) {
      nearbyBookIndexes?.forEach(bookIndex => indexes.add(bookIndex));
    }
    return indexes;
  }, [
    currentGroupEntries,
    displayedGroupEntries,
        dragGroupEntries,
    nearbyBookIndexes,
    nearbyPreloadPhase,
    provideNearbyPageState,
  ]);
  const pageRenderState = useMemo(() => ({
    renderPageRef,
    pageRenderDependency,
    mountedBookIndexes,
    currentBookIndexes,
    nearbyBookIndexes,
    highQualityBookIndexes,
    visualScale: normalizedVisualScale,
    onAmbientReady: pdfAmbient ? handlePdfAmbientReady : undefined,
  }), [
    currentBookIndexes,
    highQualityBookIndexes,
    mountedBookIndexes,
    nearbyBookIndexes,
    normalizedVisualScale,
    pageRenderDependency,
    pdfAmbient,
    handlePdfAmbientReady,
  ]);
  const renderBookLeaf = useCallback(index => {
    const entry = model.entries[index];
    return (
    <div
      key={leafKey?.(entry) ?? `flipbook-page-${entry.bookIndex}-${entry.sourceIndex ?? 'blank'}`}
      className={viewerClassName(
        'viewer-flipbook-page',
        pageClassName,
        entry.blank && 'is-blank',
        entry.splitSpread && 'is-split-spread',
        `is-${entry.side}-page`,
      )}
      data-flipbook-index={entry.bookIndex}
      data-source-page-index={entry.sourceIndex ?? ''}
      data-spread-segment={entry.splitSpread ? entry.side : undefined}
    >
      <div className={viewerClassName('viewer-flipbook-page-inner', `is-${entry.side}-page`)}>
        {entry.blank
          ? <div className="viewer-flipbook-blank-page" />
          : <ViewerFlipBookPageContent entry={entry} />}
      </div>
    </div>
    );
  }, [
    model.entries,
    pageClassName,
    leafKey,
  ]);
  if (normalizedPageCount <= 0 || !model.entries.length) return null;
  return (
    <div
      ref={stageRef}
      className={viewerClassName(className, 'viewer-flipbook-stage', spread ? 'is-spread' : 'is-single')}
      style={stageStyle}
    >
      <div className="viewer-flipbook-scale" style={scaleStyle}>
        <FadingFlipBookAmbientLayer
          key={pdfAmbient ? bookKey : 'ambient'}
          bookStyle={bookStyle}
          entries={ambientEntries}
          renderPage={pdfAmbient ? sourceIndex => (
            <PdfFlipBookAmbientPage source={pdfAmbientState.bookKey === bookKey ? pdfAmbientState.sources[sourceIndex] : null} />
          ) : renderAmbientPage}
        />
        <ViewerFlipBookPageRenderContext.Provider value={pageRenderState}>
          <ViewerPageCurlBook
            ref={flipBookRef}
            key={epubPageSet ? bookKey : flipBookMountKey}
            indexRevision={epubPageSet}
            epubSessionId={epubSessionId}
            initialRenderLoading={initialRenderLoading}
            className="viewer-flipbook"
            style={bookStyle}
            width={normalizedPageSize.width}
            height={normalizedPageSize.height}
            startPage={initialBookIndexRef.current}
            preparedPage={currentBookIndex}
            pageCount={model.entries.length}
            renderLeaf={renderBookLeaf}
            duration={BOOK_PAGE_TURN_DURATION}
            spread={spread}
            onPageChange={handlePageChange}
            canStartDrag={canStartDrag}
            onTurnStart={handleDragTurnStart}
            onTurnCancel={handleDragTurnCancel}
          />
        </ViewerFlipBookPageRenderContext.Provider>
      </div>
    </div>
  );
}

function storageKey(session, suffix) {
    if (suffix === 'state' && session?.retainOutsideLibrary === true && !session.preview) {
        return session.filePath ? `bookmanager-viewer-external-state:${session.filePath}` : '';
    }
  return session?.filePath ? `bookmanager-viewer-${suffix}:${session.filePath}` : '';
}

function viewerPrefsKey(sessionOrType) {
  const type = typeof sessionOrType === 'string' ? sessionOrType : sessionOrType?.type;
  return type ? `bookmanager-viewer-prefs:${type}` : '';
}

function readJson(key, fallback, libraryPaths) {
  if (!key) return fallback;
    if (!isLibraryReadingStorageAllowed(key, libraryPaths)) return fallback;
  try {
    const parsed = JSON.parse(window.localStorage.getItem(key) || '');
    return parsed && typeof parsed === 'object' ? parsed : fallback;
  } catch {
    return fallback;
  }
}

function saveJson(key, value, libraryPaths) {
  if (!key) return;
    if (!isLibraryReadingStorageAllowed(key, libraryPaths)) return;
  window.localStorage.setItem(key, JSON.stringify(value));
}

function viewerReadingLocator(session, state = {}) {
  if (session?.type === 'audio') {
    return { kind: 'audio-time', positionSeconds: Math.max(0, Number(state.positionSeconds) || 0) };
  }
    if (session?.type === 'epub' || session?.type === 'text') {
        return {
            kind: 'normalized',
            normalizedPosition: state.flowMode === 'scroll'
                ? clamp(Number(state.scrollPercent) || 0, 0, 100) / 100
                : clamp((Number(state.pageIndex) || 0) / Math.max(1, (Number(state.pageCount) || 1) - 1), 0, 1),
        };
    }
  return {
    kind: 'page',
    pageIndex: Math.max(0, Number(state.pageIndex) || 0),
    pageCount: Math.max(0, Number(state.pageCount) || 0),
  };
}

function isWebViewerMode() {
  if (typeof window === 'undefined') return false;
  const params = new URLSearchParams(window.location.search);
  return params.get('webViewer') === '1' || params.get('viewerApi') === 'web';
}

function fetchWebViewerJson(url, options = {}) {
  return fetch(url, { cache: 'no-store', ...options }).then(async response => {
    if (response.ok) return response.json();
    let message = `Request failed: ${response.status}`;
    try {
      const body = await response.json();
      if (body?.error) message = body.error;
    } catch {
      try {
        const text = await response.text();
        if (text) message = text;
      } catch {
        message = `Request failed: ${response.status}`;
      }
    }
    throw new Error(message);
  });
}

function blobToDataUrl(blob) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result || ''));
    reader.onerror = () => reject(reader.error || new Error('Blob conversion failed.'));
    reader.readAsDataURL(blob);
  });
}

function createWebViewerAPI() {
  const params = new URLSearchParams(window.location.search);
  let currentFilePath = params.get('file') || params.get('path') || '';
  let currentSession = null;
  let currentSessionPromise = null;

  const sessionQuery = () => {
    if (!currentFilePath) throw new Error('Viewer file path is required.');
    return `/api/viewer/session?file=${encodeURIComponent(currentFilePath)}`;
  };

  const ensureCurrentSession = async () => {
    if (currentSession) return currentSession;
    if (!currentSessionPromise) {
      currentSessionPromise = fetchWebViewerJson(sessionQuery()).then(session => {
        currentSession = session;
        return session;
      });
    }
    return currentSessionPromise;
  };

  const fullscreenState = () => ({ fullscreen: Boolean(document.fullscreenElement) });

  return {
    getConfig: async () => {
      const browserLanguage = (navigator.language || 'ko').split('-')[0];
      return { language: ['ko', 'en', 'ja'].includes(browserLanguage) ? browserLanguage : 'ko' };
    },
    onConfigChange: () => () => {},
    getFullscreenState: async () => fullscreenState(),
    onFullscreenChange: callback => {
      const handler = () => callback?.(fullscreenState());
      document.addEventListener('fullscreenchange', handler);
      return () => document.removeEventListener('fullscreenchange', handler);
    },
    toggleFullscreen: async () => {
      if (document.fullscreenElement) {
        await document.exitFullscreen?.();
      } else {
        await document.documentElement.requestFullscreen?.();
      }
      return fullscreenState();
    },
    closeWindow: () => {
      if (window.history.length > 1) {
        window.history.back();
      } else {
        window.close();
      }
    },
    getCurrentSession: ensureCurrentSession,
    onLoadSession: () => () => {},
    listBundledFonts: async () => [],
    listSystemFonts: async () => [],
    openAdjacent: async (sessionId, direction) => {
      const result = await fetchWebViewerJson(`/api/viewer/adjacent/${encodeURIComponent(sessionId)}?direction=${encodeURIComponent(direction)}`);
      currentSession = result.session || result;
      currentSessionPromise = Promise.resolve(currentSession);
      if (currentSession?.filePath) {
        currentFilePath = currentSession.filePath;
        const nextUrl = new URL(window.location.href);
        nextUrl.searchParams.set('file', currentFilePath);
        window.history.replaceState(null, '', nextUrl);
      }
      return { session: currentSession };
    },
    openAudioQueueItem: async (sessionId, fileName) => {
      const result = await fetchWebViewerJson(`/api/viewer/audio-queue-item/${encodeURIComponent(sessionId)}?fileName=${encodeURIComponent(fileName)}`);
      currentSession = result.session || result;
      currentSessionPromise = Promise.resolve(currentSession);
      if (currentSession?.filePath) {
        currentFilePath = currentSession.filePath;
        const nextUrl = new URL(window.location.href);
        nextUrl.searchParams.set('file', currentFilePath);
        window.history.replaceState(null, '', nextUrl);
      }
      return { session: currentSession };
    },
    listComicPages: sessionId => fetchWebViewerJson(`/api/viewer/comic-pages/${encodeURIComponent(sessionId)}`),
    getComicPage: async (sessionId, entryName) => {
      const response = await fetch(`/api/viewer/comic-page/${encodeURIComponent(sessionId)}?entry=${encodeURIComponent(entryName)}`, {
        cache: 'no-store',
      });
      if (!response.ok) throw new Error(`Comic page failed: ${response.status}`);
      return {
        name: entryName,
        dataUrl: await blobToDataUrl(await response.blob()),
      };
    },
    getDocumentData: sessionId => fetchWebViewerJson(`/api/viewer/document-data/${encodeURIComponent(sessionId)}`),
    getAudioData: sessionId => fetchWebViewerJson(`/api/viewer/audio-data/${encodeURIComponent(sessionId)}`),
    listAudioQueue: sessionId => fetchWebViewerJson(`/api/viewer/audio-queue/${encodeURIComponent(sessionId)}`),
    getEpubText: sessionId => fetchWebViewerJson(`/api/viewer/epub/${encodeURIComponent(sessionId)}`),
    getText: (sessionId, options = {}) => fetchWebViewerJson(`/api/viewer/text/${encodeURIComponent(sessionId)}?encoding=${encodeURIComponent(options.encoding || 'auto')}`),
    getSupertonicModelStatus: async () => ({ installed: false }),
    createSupertonicTts: async () => ({
      success: false,
      code: 'SUPERTONIC_UNSUPPORTED',
      error: 'Supertonic TTS is not available in web viewer mode.',
    }),
    createOpenAiTts: async () => ({
      success: false,
      code: 'OPENAI_TTS_UNSUPPORTED',
      error: 'OpenAI TTS is not available in web viewer mode.',
    }),
    createGoogleTts: async () => ({
      success: false,
      code: 'GOOGLE_TTS_UNSUPPORTED',
      error: 'Google TTS is not available in web viewer mode.',
    }),
    openExternal: async url => {
      const safeUrl = String(url || '').trim();
      if (!/^https?:\/\//i.test(safeUrl)) throw new Error('External URL was blocked.');
      if (!window.confirm(viewerText('viewer.link.open_external_confirm', '브라우저에서 외부 링크를 열까요?', { url: safeUrl }))) {
        return { success: false, canceled: true };
      }
      window.open(safeUrl, '_blank', 'noopener,noreferrer');
      return { success: true };
    },
  };
}

if (import.meta.env.MODE !== 'bookmanager-demo' && typeof window !== 'undefined' && !window.viewerAPI && isWebViewerMode()) {
  window.viewerAPI = createWebViewerAPI();
}

function normalizeViewerBackgroundSettings(settings = {}) {
  const color = VIEWER_BACKGROUND_COLORS.some(item => item.color === settings.color)
    ? settings.color
    : DEFAULT_VIEWER_BACKGROUND.color;
  return {
    mode: settings.mode === 'immersive' ? 'immersive' : 'solid',
    color,
  };
}

function lineHeightPercentFromStep(step) {
  return Math.round(((clamp(Number(step) || 1, 1, LINE_HEIGHT_MAX_STEP) - 1) / (LINE_HEIGHT_MAX_STEP - 1)) * 200);
}

function normalizeReaderSettings(settings = {}) {
  const merged = { ...DEFAULT_READER_SETTINGS, ...settings };
  const hasLineHeightPercent = Object.prototype.hasOwnProperty.call(settings, 'lineHeightPercent');
  const hasFontScale = Object.prototype.hasOwnProperty.call(settings, 'fontScale');
  const legacyFontSize = Number(settings.fontSize);
  const migratedFontScale = Number.isFinite(legacyFontSize)
    ? Math.round((legacyFontSize / LEGACY_READER_BASE_FONT_SIZE) * 100)
    : DEFAULT_READER_SETTINGS.fontScale;
  const lineHeightPercent = hasLineHeightPercent
    ? settings.lineHeightPercent
    : lineHeightPercentFromStep(merged.lineHeightStep);
  const { fontSize: _legacyFontSize, ...readerSettings } = merged;
  return {
    ...readerSettings,
    paperSize: normalizeReaderPaperSize(merged.paperSize),
    epubStyle: EPUB_STYLE_OPTIONS.some(item => item.id === merged.epubStyle) ? merged.epubStyle : DEFAULT_READER_SETTINGS.epubStyle,
    epubOriginalTheme: THEMES.some(item => item.id === merged.epubOriginalTheme) ? merged.epubOriginalTheme : 'original',
    epubOriginalVerticalPadding: clampNumber(merged.epubOriginalVerticalPadding, 0, 80, DEFAULT_READER_SETTINGS.epubOriginalVerticalPadding),
    epubOriginalHorizontalPadding: clampNumber(merged.epubOriginalHorizontalPadding, 0, 80, DEFAULT_READER_SETTINGS.epubOriginalHorizontalPadding),
    fontScale: clampNumber(
      hasFontScale ? settings.fontScale : migratedFontScale,
      READER_FONT_SCALE_MIN,
      READER_FONT_SCALE_MAX,
      DEFAULT_READER_SETTINGS.fontScale,
    ),
    lineHeightPercent: clampNumber(lineHeightPercent, 0, 200, DEFAULT_READER_SETTINGS.lineHeightPercent),
    lineHeightStep: clampNumber(merged.lineHeightStep, 1, LINE_HEIGHT_MAX_STEP, DEFAULT_READER_SETTINGS.lineHeightStep),
    letterSpacing: clampNumber(merged.letterSpacing, 0, 20, DEFAULT_READER_SETTINGS.letterSpacing),
    verticalPadding: clampNumber(merged.verticalPadding, 0, 80, DEFAULT_READER_SETTINGS.verticalPadding),
    horizontalPadding: clampNumber(merged.horizontalPadding, 0, 80, DEFAULT_READER_SETTINGS.horizontalPadding),
    paragraphSpacing: clampNumber(merged.paragraphSpacing, 0, 120, DEFAULT_READER_SETTINGS.paragraphSpacing),
    textAlign: TEXT_ALIGN_OPTIONS.some(item => item.id === merged.textAlign) ? merged.textAlign : DEFAULT_READER_SETTINGS.textAlign,
    textDirection: TEXT_DIRECTION_OPTIONS.some(item => item.id === merged.textDirection) ? merged.textDirection : DEFAULT_READER_SETTINGS.textDirection,
    showHeader: merged.showHeader !== false,
    showFooter: merged.showFooter !== false,
    wrapMode: WRAP_OPTIONS.some(item => item.id === merged.wrapMode) ? merged.wrapMode : DEFAULT_READER_SETTINGS.wrapMode,
    pageEffect: PAGE_EFFECT_OPTIONS.some(item => item.id === merged.pageEffect) ? merged.pageEffect : DEFAULT_READER_SETTINGS.pageEffect,
    arrowKeyMode: normalizeViewerArrowKeyMode(merged.arrowKeyMode),
  };
}

function uniqueFontNames(values = []) {
  return Array.from(new Set(
    values
      .map(value => String(value?.family || value?.name || value || '').trim())
      .filter(Boolean),
  ));
}

function normalizeFontGroups(groups = {}) {
  return {
    epub: uniqueFontNames(groups.epub || []),
    bundled: uniqueFontNames([...(groups.bundled || []), ...DEFAULT_FONT_GROUPS.bundled]),
    system: uniqueFontNames([...(groups.system || []), ...DEFAULT_FONT_GROUPS.system]),
  };
}

function fontOptionsFromGroups(fontGroups = {}, sessionType = '') {
  const normalizedGroups = normalizeFontGroups(fontGroups);
  const groups = [
    sessionType === 'epub'
      ? { id: 'epub', label: 'EPUB 폰트', labelKey: 'viewer.settings.font_group_epub', fonts: normalizedGroups.epub }
      : null,
    { id: 'bundled', label: '프로그램 제공 폰트', labelKey: 'viewer.settings.font_group_bundled', fonts: normalizedGroups.bundled },
    { id: 'system', label: '시스템 폰트', labelKey: 'viewer.settings.font_group_system', fonts: normalizedGroups.system },
  ].filter(Boolean);
  const options = [];
  const seenFonts = new Set();
  groups.forEach(group => {
    const fonts = group.fonts.filter(font => !seenFonts.has(font));
    if (fonts.length < 1) return;
    options.push({ id: `group:${group.id}`, kind: 'group', label: group.label, labelKey: group.labelKey });
    fonts.forEach(font => {
      seenFonts.add(font);
      options.push({ id: font, label: font });
    });
  });
  return options;
}

function normalizeEpubEntryPath(value = '') {
  return String(value || '').replace(/\\/g, '/').replace(/^\/+/, '').normalize('NFC').toLowerCase();
}

function epubTargetKey(entryName = '', anchor = '') {
  const normalizedEntryName = normalizeEpubEntryPath(entryName);
  const normalizedAnchor = String(anchor || '').trim();
  return normalizedEntryName ? `${normalizedEntryName}#${normalizedAnchor}` : '';
}

function immersiveGradientForPage(pageIndex = 0) {
  const pair = IMMERSIVE_GRADIENTS[Math.abs(Number(pageIndex) || 0) % IMMERSIVE_GRADIENTS.length];
  return `radial-gradient(circle at 28% 24%, ${pair[0]}, transparent 42%), radial-gradient(circle at 78% 72%, ${pair[1]}, transparent 48%), linear-gradient(135deg, #101010, #191919)`;
}

function splitSentences(text = '') {
  return String(text || '')
    .replace(/\s+/g, ' ')
    .split(/(?<=[.!?。！？]|다\.|요\.)\s+/u)
    .map(value => value.trim())
    .filter(Boolean);
}

function readerTextLength(value = '') {
  return Array.from(String(value || '')).length;
}

function estimateReaderLineCount(line = '', charsPerLine = 60, maxLines = Infinity) {
    const lineWidth = Math.max(1, charsPerLine);
    if (!Number.isFinite(maxLines)) return Math.max(1, Math.ceil(readerTextLength(line) / lineWidth));
    const characterLimit = Math.max(0, Math.floor(maxLines)) * lineWidth;
    let characterCount = 0;
    for (const character of String(line || '')) {
        characterCount += 1;
        if (characterCount > characterLimit) break;
    }
    return Math.max(1, Math.ceil(characterCount / lineWidth));
}

function splitReaderLine(line = '', charsPerLine = 60, lines = 1, wrapMode = 'word') {
    const source = String(line || '');
    const maxChars = Math.max(1, Math.floor(charsPerLine * Math.max(1, lines)));
    const lowerBound = Math.max(1, maxChars - charsPerLine);
    let characterCount = 0;
    let offset = 0;
    let wordOffset = 0;
    for (const character of source) {
        if (characterCount === maxChars) {
            const splitAt = wordOffset || offset;
            return [source.slice(0, splitAt).trimEnd(), source.slice(splitAt).trimStart()];
        }
        characterCount += 1;
        offset += character.length;
        if (wrapMode !== 'char' && characterCount > lowerBound && /\s/.test(character)) {
            wordOffset = offset;
        }
    }
    return [line, ''];
}

function splitReaderLineForPage(line = '', charsPerLine = 60, lines = 1, metrics = {}) {
  const wrapMode = metrics.wrapMode || 'word';
  const [head, tail] = splitReaderLine(line, charsPerLine, lines, wrapMode);
  const widowLineTolerance = Math.max(0, Math.floor(Number(metrics.widowLineTolerance) || 0));
  if (!tail || widowLineTolerance < 1) return [head, tail];

  const tailLines = estimateReaderBlockLineCost(tail, {
    ...metrics,
    charsPerLine,
    paragraphLineCost: 0,
  });
  if (tailLines > widowLineTolerance) return [head, tail];

  const [expandedHead, expandedTail] = splitReaderLine(
    line,
    charsPerLine,
    Math.max(1, Number(lines) || 1) + widowLineTolerance,
    wrapMode,
  );
  if (!expandedTail) return [expandedHead, ''];

  const expandedTailLines = estimateReaderBlockLineCost(expandedTail, {
    ...metrics,
    charsPerLine,
    paragraphLineCost: 0,
  });
  return expandedTailLines < tailLines ? [expandedHead, expandedTail] : [head, tail];
}

function paginateText(text = '', options = 1800) {
  const settings = typeof options === 'number' ? { maxChars: options } : (options || {});
  const maxChars = Math.max(320, Math.floor(Number(settings.maxChars) || 1800));
  const charsPerLine = Math.max(12, Math.floor(Number(settings.charsPerLine) || 60));
  const titleLines = Math.max(0, Math.floor(Number(settings.titleLines) || 0));
  const paragraphLineCost = Math.max(0, Number(settings.paragraphLineCost) || 0);
  const linesPerPage = Math.max(
    8,
    Math.floor(Number(settings.linesPerPage) || Math.ceil(maxChars / charsPerLine)),
  );
  const lineBudget = Math.max(6, linesPerPage - titleLines);
  const wrapMode = settings.wrapMode || 'word';
  const widowLineTolerance = Math.max(0, Math.floor(Number(settings.widowLineTolerance) || 0));
  const metrics = {
    charsPerLine,
    lineBudget,
    paragraphLineCost,
    widowLineTolerance,
    wrapMode,
  };
  const sourceLines = String(text || '').replace(/\r\n?/g, '\n').split('\n');
  const pages = [];
  let currentLines = [];
  let usedLines = 0;

  const flushPage = () => {
    while (currentLines.length > 0 && currentLines[0] === '') currentLines.shift();
    while (currentLines.length > 0 && currentLines[currentLines.length - 1] === '') currentLines.pop();
    const pageText = currentLines.join('\n').trim();
    if (pageText) pages.push(pageText);
    currentLines = [];
    usedLines = 0;
  };

  const addBlankLine = () => {
    if (currentLines.length === 0 || currentLines[currentLines.length - 1] === '') return;
    if (usedLines + paragraphLineCost > lineBudget) {
      flushPage();
      return;
    }
    currentLines.push('');
    usedLines += paragraphLineCost;
  };

  for (const sourceLine of sourceLines.length > 0 ? sourceLines : [String(text || '')]) {
    let line = String(sourceLine || '').trim();
    if (!line) {
      addBlankLine();
      continue;
    }

    while (line) {
      // Pagination only needs an exact count while the remainder can still fit.
      const estimatedLines = estimateReaderLineCount(line, charsPerLine, lineBudget + widowLineTolerance);
      const remainingLines = lineBudget - usedLines;
      if (usedLines > 0 && estimatedLines > remainingLines) {
        if (
          remainingLines > 0
          && widowLineTolerance > 0
          && estimatedLines - remainingLines <= widowLineTolerance
        ) {
          currentLines.push(line);
          usedLines += estimatedLines;
          line = '';
          continue;
        }
        if (remainingLines <= 0) {
          flushPage();
          continue;
        }
        if (estimatedLines <= lineBudget) {
          flushPage();
          continue;
        }
        const [head, tail] = splitReaderLineForPage(line, charsPerLine, Math.max(1, remainingLines), metrics);
        if (head) currentLines.push(head);
        flushPage();
        line = tail;
        continue;
      }
      if (usedLines === 0 && estimatedLines > lineBudget) {
        const [head, tail] = splitReaderLineForPage(line, charsPerLine, lineBudget, metrics);
        if (head) currentLines.push(head);
        flushPage();
        line = tail;
        continue;
      }
      currentLines.push(line);
      usedLines += estimatedLines;
      line = '';
    }
  }
  flushPage();
  return pages.length > 0 ? pages : [''];
}

function normalizeReaderBlocks(item = {}) {
  if (Array.isArray(item.blocks) && item.blocks.length > 0) return item.blocks;
  const text = typeof item === 'string' ? item : item.text;
  return [{ type: 'text', text: normalizeReaderDisplayText(text) }];
}

function normalizeReaderDisplayText(value = '') {
  return String(value || '')
    .replace(/<\s*br\s*\/?>/gi, '\n')
    .replace(/\bbr\s*\/>/gi, '\n');
}

function readerPaginationMetrics(options = {}) {
  const settings = typeof options === 'number' ? { maxChars: options } : (options || {});
  const maxChars = Math.max(320, Math.floor(Number(settings.maxChars) || 1800));
  const charsPerLine = Math.max(12, Math.floor(Number(settings.charsPerLine) || 60));
  const titleLines = Math.max(0, Math.floor(Number(settings.titleLines) || 0));
  const paragraphLineCost = Math.max(0, Number(settings.paragraphLineCost) || 0);
  const hasWidowLineTolerance = Object.prototype.hasOwnProperty.call(settings, 'widowLineTolerance');
  const linesPerPage = Math.max(
    8,
    Math.floor(Number(settings.linesPerPage) || Math.ceil(maxChars / charsPerLine)),
  );
  return {
    charsPerLine,
    lineBudget: Math.max(6, linesPerPage - titleLines),
    paragraphLineCost,
    mediaLineCost: Math.max(4, Math.ceil(Math.max(6, linesPerPage - titleLines) * READER_MIXED_IMAGE_LINE_RATIO)),
    lineAdvance: Math.max(10, Number(settings.lineAdvance) || 18),
    pageWidth: Math.max(160, Number(settings.pageWidth) || 560),
    fontSize: Math.max(10, Number(settings.fontSize) || 16),
    mixedImageMaxHeight: Math.max(0, Number(settings.mixedImageMaxHeight) || 0),
    widowLineTolerance: hasWidowLineTolerance
      ? Math.max(0, Math.floor(Number(settings.widowLineTolerance) || 0))
      : Math.max(2, Math.min(3, Math.floor(linesPerPage * 0.1))),
    wrapMode: settings.wrapMode || 'word',
  };
}

function estimateReaderBlockLineCost(text = '', metrics = {}) {
  const charsPerLine = Math.max(12, Math.floor(Number(metrics.charsPerLine) || 60));
  const paragraphLineCost = Math.max(0, Number(metrics.paragraphLineCost) || 0);
  const lines = normalizeReaderDisplayText(text).replace(/\r\n?/g, '\n').split('\n');
  let usedLines = 0;
  let hasContent = false;
  for (const sourceLine of lines) {
    const line = String(sourceLine || '').trim();
    if (!line) {
      if (hasContent) usedLines += paragraphLineCost;
      continue;
    }
    usedLines += estimateReaderLineCount(line, charsPerLine);
    hasContent = true;
  }
  return Math.max(1, usedLines);
}

function readerCssLengthToPixels(value = '', basePx = 0, fontPx = 16) {
  const normalized = String(value || '').trim().toLowerCase();
  if (!normalized || /^(?:auto|none|inherit|initial|unset)$/.test(normalized)) return 0;
  const match = normalized.match(/^(\d+(?:\.\d+)?)(%|px|em|rem|pt|pc|cm|mm|in|vh|vw|vmin|vmax)?$/);
  if (!match) return 0;
  const amount = Number(match[1]);
  const unit = match[2] || 'px';
  if (!Number.isFinite(amount) || amount <= 0) return 0;
  if (unit === '%') return basePx > 0 ? (basePx * amount) / 100 : 0;
  if (unit === 'em' || unit === 'rem') return amount * fontPx;
  if (unit === 'pt') return amount * (4 / 3);
  if (unit === 'pc') return amount * 16;
  if (unit === 'cm') return amount * 37.795;
  if (unit === 'mm') return amount * 3.7795;
  if (unit === 'in') return amount * 96;
  if (['vh', 'vw', 'vmin', 'vmax'].includes(unit)) return 0;
  return amount;
}

function readerImageNodesFromBlock(block = {}) {
  const imageNodes = [];
  const visit = node => {
    if (!node) return;
    if (node.tagName === 'img' || node.src) imageNodes.push(node);
    (node.children || []).forEach(visit);
  };
  if (block.type === 'image' || block.src) imageNodes.push(block);
  (block.nodes || []).forEach(visit);
  return imageNodes;
}

function cloneReaderNodeWithImagesOnly(node) {
  if (!node) return null;
  if (node.tagName === 'img' || node.src) {
    return {
      ...node,
      children: [],
    };
  }
  const children = (node.children || [])
    .map(cloneReaderNodeWithImagesOnly)
    .filter(Boolean);
  if (children.length < 1) return null;
  return {
    ...node,
    children,
  };
}

function readerImageOnlyNodesFromBlock(block = {}) {
  if (!Array.isArray(block.nodes)) return [];
  return block.nodes
    .map(cloneReaderNodeWithImagesOnly)
    .filter(Boolean);
}

function estimateReaderImageNodeLineCost(node = {}, metrics = {}, defaultLineCost = 0) {
  const lineAdvance = Math.max(10, Number(metrics.lineAdvance) || 18);
  const pageWidth = Math.max(160, Number(metrics.pageWidth) || 560);
  const maxHeightPx = Math.max(lineAdvance * 3, Number(metrics.mixedImageMaxHeight) || (lineAdvance * 12));
  const style = node.style || {};
  const fontPx = Math.max(10, Number(metrics.fontSize) || 16);
  const explicitHeight = readerCssLengthToPixels(style.height || style.maxHeight || '', maxHeightPx, fontPx);
  const explicitWidth = readerCssLengthToPixels(style.width || style.maxWidth || '', pageWidth, fontPx);
  const naturalWidth = Math.max(0, Number(node.naturalWidth) || Number(node.attributes?.['data-epub-image-width']) || 0);
  const naturalHeight = Math.max(0, Number(node.naturalHeight) || Number(node.attributes?.['data-epub-image-height']) || 0);
  const widthConstrainedHeight = naturalWidth > 0 && naturalHeight > 0
    ? (naturalHeight * Math.min(pageWidth, explicitWidth || naturalWidth)) / naturalWidth
    : 0;
  const estimatedHeight = explicitHeight || widthConstrainedHeight || explicitWidth;
  if (!estimatedHeight) return defaultLineCost;
  return Math.max(2, Math.ceil(Math.min(estimatedHeight, maxHeightPx) / lineAdvance) + 1);
}

function estimateReaderInlineImageLineCost(block = {}, metrics = {}) {
  const lineBudget = Math.max(6, Number(metrics.lineBudget) || 12);
  const defaultCost = Math.max(3, Math.ceil(lineBudget * READER_INLINE_IMAGE_LINE_RATIO));
  const maxInlineCost = Math.max(defaultCost, Math.ceil(lineBudget * 0.3));
  const imageCosts = readerImageNodesFromBlock(block)
    .map(node => estimateReaderImageNodeLineCost(node, metrics, 0))
    .filter(cost => cost > 0);
  const imageCost = imageCosts.length > 0 ? Math.max(...imageCosts) : defaultCost;
  return clamp(imageCost, 3, maxInlineCost);
}

function estimateReaderMediaLineCost(metrics = {}, block = {}) {
  const lineBudget = Math.max(6, Number(metrics.lineBudget) || 12);
  const mediaLineCost = Math.ceil(Number(metrics.mediaLineCost) || (lineBudget * READER_MIXED_IMAGE_LINE_RATIO));
  const explicitImageCosts = readerImageNodesFromBlock(block)
    .map(node => estimateReaderImageNodeLineCost(node, metrics, 0))
    .filter(cost => cost > 0);
  if (explicitImageCosts.length > 0) {
    return clamp(Math.max(...explicitImageCosts), 3, Math.max(4, lineBudget - 3));
  }
  return Math.max(4, Math.min(Math.max(4, lineBudget - 3), mediaLineCost));
}

function splitReaderTextForRemainingPage(text = '', metrics = {}, remainingLines = 0) {
  const lineBudget = Math.max(1, Math.floor(Number(remainingLines) || 0));
  if (lineBudget < 1) return ['', normalizeReaderDisplayText(text).trim()];
  const normalized = normalizeReaderDisplayText(text).replace(/[ \t\r\f\v]+/g, ' ').trim();
  const estimatedLines = estimateReaderBlockLineCost(normalized, metrics);
  if (!normalized || estimatedLines <= lineBudget) return [normalized, ''];
  return splitReaderLineForPage(
    normalized,
    Math.max(12, Number(metrics.charsPerLine) || 60),
    lineBudget,
    metrics,
  );
}

function cloneReaderBlockForPage(block = {}, text = '', preserveNodes = true, patch = {}, textOffset = 0) {
  return {
    type: block.type || 'text',
    text,
    src: block.src,
    alt: block.alt,
    name: block.name,
    tagName: block.tagName,
    style: block.style,
    className: block.className,
    nodes: preserveNodes ? block.nodes : undefined,
    ...(block.ttsEdits?.length ? { ttsEdits: sliceEpubTtsEdits(block.ttsEdits, text, textOffset) } : {}),
    attributes: block.attributes,
    anchors: block.anchors,
    hasImage: block.hasImage || block.type === 'image',
    ...(block.hasVideo ? { hasVideo: true } : {}),
    mediaOnly: block.mediaOnly || false,
    ...(block.hasAudio ? { hasAudio: true, audioTracks: block.audioTracks, nodes: preserveNodes && Array.isArray(block.nodes) ? epubAudioBlockNodes(block) : undefined } : {}),
    ...(!preserveNodes && block.hasAudio && Array.isArray(block.nodes) ? sliceEpubAudioBlock(block, text, textOffset) : {}),
    ...patch,
  };
}

function plainTextFromReaderNode(node) {
  if (!node) return '';
  if (node.type === 'text') return normalizeReaderDisplayText(node.text || '');
  if (node.tagName === 'br') return '\n';
  if (node.tagName === 'img') return '';
  return (node.children || []).map(plainTextFromReaderNode).join('');
}

function plainTextFromReaderBlock(block = {}) {
  if (block?.type === 'image') return block.alt || '';
  if (Array.isArray(block?.nodes) && block.nodes.length > 0) {
    return block.nodes.map(plainTextFromReaderNode).join('').replace(/\s+/g, ' ').trim();
  }
  return String(block?.text || '').trim();
}

function plainTextFromReaderItem(item = {}) {
  return normalizeReaderBlocks(item)
    .map(plainTextFromReaderBlock)
    .filter(Boolean)
    .join('\n\n')
    .trim();
}

function snippetForMatch(text = '', index = 0, length = 0, radius = 30) {
  const source = String(text || '').replace(/\s+/g, ' ').trim();
  const start = clamp(index - radius, 0, source.length);
  const end = clamp(index + length + radius, 0, source.length);
  const prefix = start > 0 ? '...' : '';
  const suffix = end < source.length ? '...' : '';
  return `${prefix}${source.slice(start, end)}${suffix}`;
}

function collectExactMatches(text = '', query = '') {
  const source = String(text || '');
  const needle = String(query || '');
  if (!source || !needle) return [];
  const matches = [];
  let index = source.indexOf(needle);
  while (index >= 0) {
    matches.push(index);
    index = source.indexOf(needle, index + Math.max(1, needle.length));
  }
  return matches;
}

function elementFromDomNode(node) {
  if (!node) return null;
  if (node.nodeType === 1) return node;
  return node.parentElement || null;
}

function closestSelectionPageNode(selection, target) {
  const targetElement = elementFromDomNode(target);
  const focusElement = elementFromDomNode(selection?.focusNode);
  const anchorElement = elementFromDomNode(selection?.anchorNode);
  return focusElement?.closest?.(TEXT_SELECTION_PAGE_SELECTOR)
    || targetElement?.closest?.(TEXT_SELECTION_PAGE_SELECTOR)
    || anchorElement?.closest?.(TEXT_SELECTION_PAGE_SELECTOR)
    || null;
}

function pageIndexFromSelectionNode(pageNode, fallbackIndex = 0) {
  const rawPageIndex = pageNode?.getAttribute?.('data-reader-page-index')
    ?? pageNode?.getAttribute?.('data-reader-index')
    ?? pageNode?.getAttribute?.('data-pdf-page-index');
  const pageIndex = Number(rawPageIndex);
  return Number.isFinite(pageIndex) ? pageIndex : fallbackIndex;
}

function isUsableClientRect(rect) {
  return rect
    && Number.isFinite(rect.left)
    && Number.isFinite(rect.top)
    && Number.isFinite(rect.right)
    && Number.isFinite(rect.bottom);
}

function selectionFocusPoint(selection, fallbackPoint) {
  if (typeof document !== 'undefined' && selection?.focusNode && document.createRange) {
    try {
      const range = document.createRange();
      const focusNode = selection.focusNode;
      const focusLength = focusNode.nodeType === 3
        ? focusNode.length
        : focusNode.childNodes?.length || 0;
      const focusOffset = clamp(Number(selection.focusOffset) || 0, 0, focusLength);
      range.setStart(focusNode, focusOffset);
      range.collapse(true);
      const rect = range.getClientRects?.()[0] || range.getBoundingClientRect?.();
      range.detach?.();
      if (isUsableClientRect(rect)) {
        return { x: rect.left, y: rect.top };
      }
    } catch {
      // Fall through to selection range or pointer position.
    }
  }
  if (selection?.rangeCount > 0) {
    try {
      const range = selection.getRangeAt(selection.rangeCount - 1);
      const rects = [...(range.getClientRects?.() || [])].filter(isUsableClientRect);
      const rect = rects[rects.length - 1] || range.getBoundingClientRect?.();
      if (isUsableClientRect(rect)) {
        return { x: rect.right, y: rect.top };
      }
    } catch {
      // Fall through to pointer position.
    }
  }
  return fallbackPoint;
}

function selectionToolbarPosition(point = {}, size = {}) {
    const viewportWidth = Math.max(1, window.innerWidth || document.documentElement?.clientWidth || 1);
    const viewportHeight = Math.max(1, window.innerHeight || document.documentElement?.clientHeight || 1);
    const margin = 10;
    const gap = 12;
    const toolbarWidth = Math.min(size.width || 300, Math.max(1, viewportWidth - margin * 2));
    const toolbarHeight = size.height || 129;
    const anchorX = Number(point.x) || viewportWidth / 2;
    const anchorY = Number(point.y) || viewportHeight / 2;
    const x = clamp(anchorX, margin + toolbarWidth / 2, viewportWidth - margin - toolbarWidth / 2);
    const aboveSpace = anchorY - margin - gap;
    const belowSpace = viewportHeight - anchorY - margin - gap;
    const placement = aboveSpace < toolbarHeight && belowSpace > aboveSpace ? 'below' : 'above';
    const top = clamp(
        placement === 'below' ? anchorY + gap : anchorY - gap - toolbarHeight,
        margin,
        Math.max(margin, viewportHeight - margin - toolbarHeight),
    );
    const y = placement === 'below' ? top - gap : top + toolbarHeight + gap;
    const submenuPlacement = viewportHeight - top - toolbarHeight < 125 ? 'above' : 'below';
    return { x, y, placement, submenuPlacement, anchorX, anchorY };
}

function selectionQueryText(text = '', maxLength = 1800) {
  return String(text || '').replace(/\s+/g, ' ').trim().slice(0, maxLength);
}

function renderMarkedText(text = '', pageIndex = 0, highlights = [], activeSearch = null) {
  const source = normalizeReaderDisplayText(text);
  const ranges = [];
  highlights
    .filter(item => Number(item.pageIndex) === pageIndex && item.text)
    .forEach(item => {
      const color = normalizeHighlightColor(item.color);
      collectExactMatches(source, item.text).forEach(index => {
        ranges.push({
          start: index,
          end: index + item.text.length,
          className: `viewer-text-highlight is-${color}`,
          title: item.text,
        });
      });
    });
  if (activeSearch?.text && Number(activeSearch.pageIndex) === pageIndex) {
    collectExactMatches(source, activeSearch.text).forEach(index => {
      ranges.push({
        start: index,
        end: index + activeSearch.text.length,
        className: 'viewer-text-search-hit',
        title: activeSearch.text,
      });
    });
  }
  if (ranges.length < 1) return source;
  ranges.sort((left, right) => left.start - right.start || right.end - left.end);
  const parts = [];
  let cursor = 0;
  ranges.forEach((range, index) => {
    if (range.start < cursor || range.start >= range.end) return;
    if (range.start > cursor) parts.push(source.slice(cursor, range.start));
    parts.push(
      <mark key={`mark-${pageIndex}-${range.start}-${range.end}-${index}`} className={range.className} title={range.title}>
        {source.slice(range.start, range.end)}
      </mark>,
    );
    cursor = range.end;
  });
  if (cursor < source.length) parts.push(source.slice(cursor));
  return parts;
}

function firstImageSrcFromReaderBlocks(blocks = []) {
  const stack = [...blocks];
  while (stack.length > 0) {
    const item = stack.shift();
    if (!item) continue;
    if (item.src) return item.src;
    if (Array.isArray(item.nodes)) stack.push(...item.nodes);
    if (Array.isArray(item.children)) stack.push(...item.children);
  }
  return '';
}

function readerPageNodeHasRenderedOverflow(pageNode, textDirection = 'horizontal') {
  return readerPageNodeRenderUsage(pageNode, textDirection).overflow;
}

function readerPageNodeRenderUsage(pageNode, textDirection = 'horizontal') {
  const body = pageNode?.querySelector?.('.viewer-reader-page-body');
  if (!body) return { fillRatio: 1, overflow: false };
  const tolerance = READER_RENDER_OVERFLOW_TOLERANCE;
  const bodyRect = body.getBoundingClientRect?.();
  if (!bodyRect || bodyRect.width <= 0 || bodyRect.height <= 0) {
    return { fillRatio: 1, overflow: false };
  }
  const contentRects = [...body.querySelectorAll('*')]
    .filter(node => !(node.matches?.('[data-epub-anchor]:empty')))
    .map(node => node.getBoundingClientRect?.())
    .filter(rect => rect && rect.width > 1 && rect.height > 1);
  const scrollOverflow = textDirection === 'vertical'
    ? body.scrollWidth > body.clientWidth + tolerance
    : body.scrollHeight > body.clientHeight + tolerance;
  if (contentRects.length < 1) return { fillRatio: 0, overflow: scrollOverflow };
  if (textDirection === 'vertical') {
    const minLeft = Math.min(...contentRects.map(rect => rect.left));
    const maxRight = Math.max(...contentRects.map(rect => rect.right));
    const contentWidth = Math.max(0, bodyRect.right - minLeft);
    return {
      fillRatio: clamp(contentWidth / Math.max(1, bodyRect.width), 0, 2),
      overflow: scrollOverflow || minLeft < bodyRect.left - tolerance || maxRight > bodyRect.right + tolerance,
    };
  }
  const maxBottom = Math.max(...contentRects.map(rect => rect.bottom));
  const minTop = Math.min(...contentRects.map(rect => rect.top));
  const contentHeight = Math.max(0, maxBottom - bodyRect.top);
  return {
    fillRatio: clamp(contentHeight / Math.max(1, bodyRect.height), 0, 2),
    overflow: scrollOverflow || minTop < bodyRect.top - tolerance || maxBottom > bodyRect.bottom + tolerance,
  };
}

function visibleRenderedEpubPages(rootNode) {
  return [...(rootNode?.querySelectorAll?.('.viewer-text-page.is-epub-reader:not(.is-scroll)') || [])]
    .filter(pageNode => !pageNode.closest?.('.viewer-flipbook-stage'));
}

function viewerClassName(...values) {
  return values
    .flatMap(value => String(value || '').split(/\s+/))
    .filter(Boolean)
    .join(' ');
}

function openReaderImagePreview(event, image) {
  event?.preventDefault?.();
  event?.stopPropagation?.();
  if (!image?.src || typeof image.onOpen !== 'function') return;
  image.onOpen({
    src: image.src,
    alt: image.alt || '',
  });
}

function handleReaderImagePreviewKeyDown(event, image) {
  if (event.key !== 'Enter' && event.key !== ' ') return;
  openReaderImagePreview(event, image);
}

function renderEpubHtmlNode(node, key, markContext = {}, extraClassName = '', extraProps = {}) {
  if (!node) return null;
  if (node.type === 'text') {
    return renderMarkedText(node.text || '', markContext.pageIndex, markContext.highlights || [], markContext.activeSearch);
  }
  const tagName = String(node.tagName || '').toLowerCase();
  if (!READER_ALLOWED_HTML_TAGS.has(tagName)) {
    return (node.children || []).map((child, index) => renderEpubHtmlNode(child, `${key}-${index}`, markContext));
  }
  const anchorProps = node.id ? { 'data-epub-anchor': node.id } : {};
    if (node.mediaUrl) {
        return <EpubInlineMedia
            key={key}
            url={node.mediaUrl}
            title={node.mediaTitle}
            active={markContext.mediaActive}
            className={extraClassName}
            {...anchorProps}
            {...extraProps}
        />;
    }
    if (node.audioTrackId) {
        if (node.audioControls === false) {
            return <span key={key} {...anchorProps} {...extraProps}
                data-epub-audio-id={node.audioTrackId} data-epub-audio-anchor={node.id}
                data-epub-audio-controls="false" aria-hidden="true"
                style={{ display: 'inline-block', width: 0, height: 0, padding: 0, margin: 0, border: 0, overflow: 'hidden', lineHeight: 0 }} />;
        }
        const playing = markContext.audioState?.trackId === node.audioTrackId && markContext.audioState.status === 'playing';
        const label = viewerText(playing ? 'viewer.epub_audio.pause' : 'viewer.epub_audio.play', playing ? '일시정지' : '재생');
        return (
            <button
                key={key}
                type="button"
                className="viewer-epub-audio-inline"
                data-epub-audio-id={node.audioTrackId}
                {...anchorProps}
                {...extraProps}
                aria-label={label}
                onClick={event => { event.stopPropagation(); markContext.onAudioRequest?.(node.audioTrackId); }}
            >
                <FaIcon name={playing ? 'pause' : 'music'} />
                {label}
            </button>
        );
    }
  if (tagName === 'br') return <br key={key} />;
  if (tagName === 'hr') {
    return <hr key={key} className={viewerClassName(extraClassName, 'viewer-reader-html-rule', node.className)} {...anchorProps} {...extraProps} />;
  }
  if (tagName === 'img') {
    const src = String(node.src || '');
    if (!src.startsWith('bookmanager-document://') && !src.startsWith('/api/viewer/epub-asset/')) return null;
    const previewable = Boolean(markContext.imagePreviewAllowed && !readerStylePreventsImageExpansion(node.style));
    const previewLabel = viewerText('viewer.common.image_preview', '이미지 크게 보기');
    const previewImage = {
      src,
      alt: node.alt || '',
      onOpen: markContext.onImagePreview,
    };
    return (
      <img
        key={key}
        {...(node.attributes || {})}
        {...anchorProps}
        {...extraProps}
        className={viewerClassName(extraClassName, 'viewer-reader-html-image', previewable && 'is-previewable', node.className)}
        src={src}
        alt={node.alt || ''}
        style={node.style || undefined}
        title={previewable ? previewLabel : undefined}
        role={previewable ? 'button' : undefined}
        tabIndex={previewable ? 0 : undefined}
        aria-label={previewable ? previewLabel : undefined}
        onClick={previewable ? event => openReaderImagePreview(event, previewImage) : undefined}
        onKeyDown={previewable ? event => handleReaderImagePreviewKeyDown(event, previewImage) : undefined}
      />
    );
  }
  const childMarkContext = {
    ...markContext,
    imagePreviewAllowed: Boolean(markContext.imagePreviewAllowed && !readerStylePreventsImageExpansion(node.style)),
  };
  const isInternalLink = tagName === 'a' && node.targetEntryName;
  const isExternalLink = tagName === 'a' && node.externalHref;
  const props = {
    key,
    className: viewerClassName(
      extraClassName,
      `viewer-reader-html-node viewer-reader-html-${tagName}`,
      (isInternalLink || isExternalLink) && 'viewer-reader-html-link',
      node.className,
    ),
    style: node.style || undefined,
    ...(node.attributes || {}),
    ...(node.audioControls === false ? { 'data-epub-audio-wrapper': 'hidden' } : {}),
    ...(node.audioRangeId ? { 'data-bookmanager-audio-range': node.audioRangeId } : {}),
    ...anchorProps,
    ...extraProps,
  };
  if (isInternalLink) {
    props.href = node.targetAnchor ? `#${node.targetAnchor}` : '#';
    props.onClick = event => {
      event.preventDefault();
      markContext.onInternalLink?.({
        entryName: node.targetEntryName,
        anchor: node.targetAnchor || '',
      });
    };
  } else if (isExternalLink) {
    props.href = node.externalHref;
    props.rel = 'noreferrer';
    props.onClick = event => {
      event.preventDefault();
      markContext.onExternalLink?.(node.externalHref);
    };
  }
  return React.createElement(
    tagName,
    props,
    (node.children || []).map((child, index) => renderEpubHtmlNode(child, `${key}-${index}`, childMarkContext)),
  );
}

function isReaderTitleOnlyBlock(block = {}) {
  const text = String(block.text || '').replace(/\s+/g, ' ').trim();
  if (!text) return true;
  const tagName = String(block.tagName || '').toLowerCase();
  return READER_TITLE_ONLY_TAGS.has(tagName) && text.length <= 80;
}

function readerSizeValuePreventsImageExpansion(value, propertyName = '') {
  const normalized = String(value || '').trim().toLowerCase();
  if (!normalized || /^(?:auto|none|inherit|initial|unset)$/.test(normalized)) return false;
  if (/^calc\(/.test(normalized)) return false;
  const match = normalized.match(/^(\d+(?:\.\d+)?)(%|px|em|rem|pt|pc|cm|mm|in|vh|vw|vmin|vmax)?$/);
  if (!match) return true;
  const amount = Number(match[1]);
  const unit = match[2] || 'px';
  if (!Number.isFinite(amount)) return false;
  if (unit === '%') {
    if ((propertyName === 'width' || propertyName === 'height') && amount >= 95) return false;
    if (propertyName === 'maxWidth' || propertyName === 'maxHeight') return amount < 95;
    return amount < 95;
  }
  if (['vh', 'vw', 'vmin', 'vmax'].includes(unit) && amount >= 70) return false;
  return amount > 0;
}

function readerStylePreventsImageExpansion(style = {}) {
  if (!style || typeof style !== 'object') return false;
  return ['width', 'maxWidth', 'height', 'maxHeight'].some(propertyName => (
    readerSizeValuePreventsImageExpansion(style[propertyName], propertyName)
  ));
}

function readerNodePreventsImageExpansion(node) {
  if (!node) return false;
  if (readerStylePreventsImageExpansion(node.style)) return true;
  return (node.children || []).some(readerNodePreventsImageExpansion);
}

function readerBlockPreventsImageExpansion(block = {}) {
  if (readerStylePreventsImageExpansion(block.style)) return true;
  return (block.nodes || []).some(readerNodePreventsImageExpansion);
}

function isReaderStandaloneImagePage(blocks = []) {
  const mediaBlocks = blocks.filter(block => block?.type === 'image' || block?.mediaOnly);
  if (mediaBlocks.length !== 1) return false;
  if (readerBlockPreventsImageExpansion(mediaBlocks[0])) return false;
  return blocks.every(block => block === mediaBlocks[0] || isReaderTitleOnlyBlock(block));
}

function readerMeasureBlocksFromPages(pages = []) {
  const blocks = [];
  pages.forEach((page, pageIndex) => {
    normalizeReaderBlocks(page).forEach((block, blockIndex) => {
      blocks.push({
        ...block,
        readerMeasureMeta: {
          pageIndex,
          blockIndex,
          name: page.name,
          chapterIndex: page.chapterIndex,
          title: page.title,
        },
      });
    });
  });
  return blocks;
}

function cleanReaderMeasureBlock(block = {}) {
  const { readerMeasureMeta: _readerMeasureMeta, ...cleanBlock } = block;
  return cleanBlock;
}

function buildMeasuredReaderPages(blocks = [], measurements = [], options = {}) {
  const pageContentHeight = Math.max(80, Number(options.pageContentHeight) || 0);
  const pages = [];
  let currentPage = null;
  let usedHeight = 0;

  const flushPage = () => {
    if (!currentPage || currentPage.blocks.length < 1) return;
    pages.push({
      ...currentPage,
      text: currentPage.blocks.map(block => block.text || '').filter(Boolean).join('\n\n'),
      hasImage: currentPage.blocks.some(block => block.hasImage),
      standaloneImage: isReaderStandaloneImagePage(currentPage.blocks),
    });
    currentPage = null;
    usedHeight = 0;
  };

  const startPage = meta => {
    currentPage = {
      blocks: [],
      name: meta.name,
      chapterIndex: Number.isInteger(meta.chapterIndex) ? meta.chapterIndex : undefined,
      title: meta.title || '',
    };
    usedHeight = 0;
  };

  measurements.forEach(measurement => {
    const block = blocks[measurement.index];
    if (!block) return;
    const meta = block.readerMeasureMeta || {};
    const cleanBlock = cleanReaderMeasureBlock(block);
    const normalizedChapterIndex = Number.isInteger(meta.chapterIndex) ? meta.chapterIndex : undefined;
    const sameChapter = currentPage
      && currentPage.name === meta.name
      && currentPage.chapterIndex === normalizedChapterIndex;
    if (!sameChapter) {
      flushPage();
      startPage(meta);
    }
    const firstHeight = Math.max(1, Number(measurement.firstHeight) || Number(measurement.outerHeight) || 1);
    const outerHeight = Math.max(firstHeight, Number(measurement.outerHeight) || firstHeight);
    let nextHeight = currentPage.blocks.length > 0 ? outerHeight : firstHeight;
    if (currentPage.blocks.length > 0 && usedHeight + nextHeight > pageContentHeight) {
      flushPage();
      startPage(meta);
      nextHeight = firstHeight;
    }
    currentPage.blocks.push(cleanBlock);
    usedHeight += nextHeight;
  });

  flushPage();
  return pages;
}

function paginateReaderChapter(chapter = {}, options = {}) {
  const blocks = normalizeReaderBlocks(chapter);
  const pages = [];
  const chapterTitle = chapter.title || chapter.name || '';
  const metrics = readerPaginationMetrics(options);
  let currentPageBlocks = [];
  let currentPageLineCost = 0;
    const audioTextOffsets = new WeakMap();
    const clonePageBlock = (block, text, preserveNodes, patch) => {
        const offset = audioTextOffsets.get(block) || 0;
        if (block.hasAudio || block.ttsEdits?.length) audioTextOffsets.set(block, offset + String(text || '').replace(/\s/gu, '').length);
        return cloneReaderBlockForPage(block, text, preserveNodes, patch, offset);
    };

  const flushTextPage = () => {
    if (currentPageBlocks.length < 1) return;
    pages.push({
      blocks: currentPageBlocks,
      text: currentPageBlocks.map(block => block.text || '').filter(Boolean).join('\n\n'),
      hasImage: currentPageBlocks.some(block => block.hasImage),
      standaloneImage: isReaderStandaloneImagePage(currentPageBlocks),
    });
    currentPageBlocks = [];
    currentPageLineCost = 0;
  };

  const addPackedBlock = (block, text, options = {}) => {
    const hasImage = options.hasImage || block.hasImage || block.type === 'image';
    if (hasImage && currentPageBlocks.some(pageBlock => pageBlock.hasImage)) {
      flushTextPage();
    }
    const lineCost = Math.max(1, Number(options.lineCost) || estimateReaderBlockLineCost(text, metrics));
    const spacingCost = currentPageBlocks.length > 0 ? metrics.paragraphLineCost : 0;
    const overflowTolerance = Math.max(0, Number(options.overflowTolerance) || 0);
    if (currentPageBlocks.length > 0 && currentPageLineCost + spacingCost + lineCost > metrics.lineBudget + overflowTolerance) {
      flushTextPage();
    }
    const nextSpacingCost = currentPageBlocks.length > 0 ? metrics.paragraphLineCost : 0;
    currentPageBlocks.push(clonePageBlock(block, text, options.preserveNodes !== false, {
      hasImage,
      mediaOnly: options.mediaOnly || block.mediaOnly || (hasImage && (!String(text || '').trim() || block.type === 'image')),
    }));
    currentPageLineCost += nextSpacingCost + lineCost;
  };

  const addSplittableTextBlock = (block, text, preserveNodes = true) => {
    const lineCost = estimateReaderBlockLineCost(text, metrics);
    const spacingCost = currentPageBlocks.length > 0 ? metrics.paragraphLineCost : 0;
    const remainingLines = metrics.lineBudget - currentPageLineCost - spacingCost;
    if (currentPageBlocks.length === 0 && lineCost > metrics.lineBudget) {
      const pageTexts = paginateText(text, options);
      pageTexts.forEach((pageText, index) => {
        if (index < pageTexts.length - 1) {
          pages.push({
            blocks: [clonePageBlock(block, pageText, false)],
            text: pageText,
          });
          return;
        }
        addPackedBlock(block, pageText, { preserveNodes: false });
      });
      return;
    }
    const overflowLines = lineCost - remainingLines;
    if (
      currentPageBlocks.length > 0
      && remainingLines > 0
      && overflowLines > 0
      && overflowLines <= metrics.widowLineTolerance
    ) {
      addPackedBlock(block, text, {
        preserveNodes,
        lineCost,
        overflowTolerance: metrics.widowLineTolerance,
      });
      return;
    }
    if (currentPageBlocks.length > 0 && lineCost > remainingLines && remainingLines >= 1) {
      const [head, tail] = splitReaderTextForRemainingPage(text, metrics, remainingLines);
      if (head && tail) {
        addPackedBlock(block, head, {
          preserveNodes: false,
          lineCost: estimateReaderBlockLineCost(head, metrics),
          overflowTolerance: metrics.widowLineTolerance,
        });
        flushTextPage();
        const tailPages = paginateText(tail, options);
        tailPages.forEach((pageText, index) => {
          if (index < tailPages.length - 1) {
            pages.push({
              blocks: [clonePageBlock(block, pageText, false)],
              text: pageText,
            });
            return;
          }
          addPackedBlock(block, pageText, { preserveNodes: false });
        });
        return;
      }
    }
    addPackedBlock(block, text, { preserveNodes });
  };

  for (const block of blocks) {
    if (block?.type === 'image' && block.src) {
      addPackedBlock({
        ...block,
        hasImage: true,
      }, block.alt || '', {
        hasImage: true,
        mediaOnly: true,
        lineCost: estimateReaderMediaLineCost(metrics, block),
      });
      continue;
    }
    const rawText = String(block?.text || '');
    const hasPreservedBlankText = rawText.includes('\u00a0') && !rawText.replace(/[\s\u00a0]+/g, '');
    const text = hasPreservedBlankText ? '\u00a0' : rawText.trim();
    if (block.hasVideo) {
        addPackedBlock(block, text, { preserveNodes: true, lineCost: estimateReaderMediaLineCost(metrics, block) });
        continue;
    }
    if (!text && block.hasAudio) {
        addPackedBlock(block, '', { preserveNodes: true, lineCost: 2 });
        continue;
    }
    if (!text && String(block?.tagName || '').toLowerCase() === 'hr') {
      addPackedBlock(block, '', {
        preserveNodes: true,
        lineCost: 1,
      });
      continue;
    }
    if (!text && Array.isArray(block?.nodes) && block.hasImage) {
      addPackedBlock(block, '', {
        hasImage: true,
        mediaOnly: true,
        lineCost: estimateReaderMediaLineCost(metrics, block),
      });
      continue;
    }
    if (!text) continue;
    if (hasPreservedBlankText) {
      addPackedBlock(block, text, {
        preserveNodes: true,
        lineCost: 1,
      });
      continue;
    }
    const preserveNodes = Array.isArray(block?.nodes);
    if (block.hasImage) {
      const imageOnlyNodes = readerImageOnlyNodesFromBlock(block);
        const separatedAudio = block.hasAudio ? separateEpubAudioBlockImages(block, imageOnlyNodes) : null;
      const imageOnlyBlock = imageOnlyNodes.length > 0
        ? {
            ...block,
            text: '',
            nodes: imageOnlyNodes,
            hasImage: true,
            mediaOnly: true,
            ...separatedAudio?.image,
          }
        : null;
      const textOnlyBlock = {
        ...block,
        hasImage: false,
        mediaOnly: false,
        nodes: undefined,
        ...separatedAudio?.text,
      };
      const textLineCost = estimateReaderBlockLineCost(text, metrics);
      const mediaLineCost = imageOnlyBlock ? estimateReaderMediaLineCost(metrics, imageOnlyBlock) : 0;
      if (
        imageOnlyBlock
        && text
        && (
          mediaLineCost >= Math.ceil(metrics.lineBudget * 0.32)
          || textLineCost + mediaLineCost > metrics.lineBudget
        )
      ) {
        addSplittableTextBlock(textOnlyBlock, text, false);
        addPackedBlock(imageOnlyBlock, '', {
          hasImage: true,
          mediaOnly: true,
          lineCost: mediaLineCost,
        });
        continue;
      }
      addPackedBlock(block, text, {
        hasImage: true,
        mediaOnly: !text,
        lineCost: Math.min(
          metrics.lineBudget,
          estimateReaderInlineImageLineCost(block, metrics) + estimateReaderBlockLineCost(text, metrics),
        ),
        preserveNodes,
      });
      continue;
    }
    addSplittableTextBlock(block, text, preserveNodes);
  }
  flushTextPage();
  if (pages.length === 0) {
    pages.push({
      blocks: [{ type: 'text', text: '' }],
      text: '',
    });
  }
  return pages.map((page, index) => ({
    ...page,
    name: chapter.name,
    chapterIndex: Number.isInteger(chapter.chapterIndex) ? chapter.chapterIndex : undefined,
    title: chapterTitle,
  }));
}

function ToolbarButton({ title, disabled = false, onClick, icon, iconSize = 14, iconSrc, iconRotate = 0, children, active = false, className = '', ariaExpanded, ariaControls, ariaHasPopup }) {
  const hasText = Boolean(children);
  return (
    <button
      type="button"
      className={`viewer-tool-button ${hasText ? 'has-text' : ''} ${active ? 'is-active' : ''} ${className}`.trim()}
        data-tooltip={title}
      aria-label={title}
      aria-expanded={ariaExpanded}
      aria-controls={ariaControls}
      aria-haspopup={ariaHasPopup}
      disabled={disabled}
      onMouseDown={event => {
        if (event.button === 0) event.preventDefault();
      }}
      onClick={onClick}
    >
        {icon ? <FaIcon name={icon} size={iconSize} /> : null}
      {iconSrc ? (
            <span
                className="viewer-tool-icon-image viewer-icon-mask"
                aria-hidden="true"
                style={{
                    maskImage: `url("${iconSrc}")`,
                    transform: iconRotate ? `rotate(${iconRotate}deg)` : undefined,
                }}
            />
      ) : null}
      {children ? <span>{children}</span> : null}
    </button>
  );
}

function ViewerDropdown({ value, options, onChange, onNotice, onPreview, previewingValue = '', previewTitle = '', renderOptionIcon, title = '', className = '', buttonIcon = '', buttonIconSrc = '', buttonLabel = '', focusSelectedOnOpen = false }) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef(null);
  const triggerRef = useRef(null);
  const selectedOptionRef = useRef(null);
  const selectableOptions = options.filter(option => option.kind !== 'group' && option.kind !== 'notice' && option.disabled !== true);
  const selectedIsSelectable = selectableOptions.some(option => option.id === value);
  const selected = options.find(option => option.id === value && option.kind !== 'group') || selectableOptions[0] || { id: '', label: '' };
  const selectedLabel = viewerText(selected.labelKey, selected.label);
  const displayedLabel = buttonLabel || selectedLabel;
  const hasButtonIcon = Boolean(buttonIcon || buttonIconSrc);
  const hasIconLabel = hasButtonIcon && Boolean(buttonLabel);
  const buttonTitle = title
    ? `${title}${buttonLabel ? `: ${displayedLabel}` : ''}`
    : displayedLabel;
  const closeAndRestoreFocus = useCallback(() => {
    setOpen(false);
    if (!focusSelectedOnOpen) return;
    window.requestAnimationFrame(() => triggerRef.current?.focus());
  }, [focusSelectedOnOpen]);

  useLayoutEffect(() => {
    if (!open || !focusSelectedOnOpen || !selectedIsSelectable || !selectedOptionRef.current) return;
    selectedOptionRef.current.focus({ preventScroll: true });
    selectedOptionRef.current.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
  }, [focusSelectedOnOpen, open, selectedIsSelectable, value]);

  useEffect(() => {
    if (!open) return undefined;
    const handlePointerDown = event => {
      if (!rootRef.current?.contains(event.target)) setOpen(false);
    };
    const handleKeyDown = event => {
      if (event.key === 'Escape') closeAndRestoreFocus();
    };
    document.addEventListener('pointerdown', handlePointerDown);
    document.addEventListener('keydown', handleKeyDown);
    return () => {
      document.removeEventListener('pointerdown', handlePointerDown);
      document.removeEventListener('keydown', handleKeyDown);
    };
  }, [closeAndRestoreFocus, open]);

  return (
    <div
      className={`viewer-dropdown ${open ? 'is-open' : ''} ${className}`.trim()}
      ref={rootRef}
      onKeyDown={event => {
        if (!open || !focusSelectedOnOpen || event.key !== 'Escape') return;
        event.preventDefault();
        event.stopPropagation();
        closeAndRestoreFocus();
      }}
    >
      <button
        ref={triggerRef}
        type="button"
        className={`viewer-dropdown-button ${hasButtonIcon && !hasIconLabel ? 'is-icon-only' : ''} ${hasIconLabel ? 'has-icon-label' : ''}`.trim()}
        data-tooltip={buttonTitle}
        aria-label={buttonTitle}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => setOpen(current => !current)}
      >
        {buttonIcon ? <FaIcon name={buttonIcon} /> : null}
        {buttonIconSrc ? <img className="viewer-dropdown-icon-image" src={buttonIconSrc} alt="" aria-hidden="true" /> : null}
        {renderOptionIcon?.(selected)}
        {!hasButtonIcon || hasIconLabel ? <span>{displayedLabel}</span> : null}
        <FaIcon name="caretDown" size={hasButtonIcon ? 8 : 11} />
      </button>
        <MenuSurface open={open} className="viewer-dropdown-menu" role="listbox">
          {open && options.map(option => (
            option.kind === 'group' ? (
              <div key={option.id} className="viewer-dropdown-group">
                {viewerText(option.labelKey, option.label)}
              </div>
            ) : option.kind === 'notice' ? (
              typeof onNotice === 'function' ? (
                <button
                  key={option.id}
                  type="button"
                  className="viewer-dropdown-notice is-action"
                  role="option"
                  aria-selected={false}
                  onClick={() => {
                    onNotice(option.id);
                    closeAndRestoreFocus();
                  }}
                >
                  <span>{viewerText(option.labelKey, option.label)}</span>
                  <FaIcon name="gear" className="viewer-dropdown-notice-icon" size={11} />
                </button>
              ) : (
                <div key={option.id} className="viewer-dropdown-notice" role="presentation">
                  {viewerText(option.labelKey, option.label)}
                </div>
              )
            ) : (
              <div key={option.id} className={`viewer-dropdown-option-row ${onPreview ? 'has-preview' : ''}`}>
                <button
                  ref={option.id === value ? selectedOptionRef : undefined}
                  type="button"
                  className={`viewer-dropdown-option ${option.id === selected.id ? 'is-selected' : ''}`}
                  role="option"
                  aria-selected={option.id === selected.id}
                  disabled={option.disabled === true}
                  onClick={() => {
                    if (option.disabled === true) return;
                    onChange(option.id);
                    closeAndRestoreFocus();
                  }}
                >
                    {renderOptionIcon?.(option)}
                  <span>{viewerText(option.labelKey, option.label)}</span>
                  {option.id === selected.id ? <FaIcon name="check" size={11} /> : null}
                </button>
                {onPreview ? (
                  <button
                    type="button"
                    className={`viewer-dropdown-option-preview ${previewingValue === option.id ? 'is-previewing' : ''}`}
                    data-tooltip={`${viewerText(option.labelKey, option.label)} ${previewTitle}`.trim()}
                    aria-label={`${viewerText(option.labelKey, option.label)} ${previewTitle}`.trim()}
                    onMouseDown={event => event.preventDefault()}
                    onClick={() => onPreview(option.id)}
                  >
                    <FaIcon
                      name={previewingValue === option.id ? 'spinner' : 'volumeHigh'}
                      className={previewingValue === option.id ? 'viewer-tts-progress-spinner' : ''}
                      size={11}
                    />
                  </button>
                ) : null}
              </div>
            )
          ))}
        </MenuSurface>
    </div>
  );
}

function ZoomControl({ zoom, step, onZoomChange, onReset, onWheel }) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef(null);

  useEffect(() => {
    if (!open) return undefined;
    const handleClick = event => {
      if (!rootRef.current?.contains(event.target)) setOpen(false);
    };
    const handleKeyDown = event => {
      if (event.key === 'Escape') setOpen(false);
    };
    document.addEventListener('click', handleClick);
    document.addEventListener('keydown', handleKeyDown);
    return () => {
      document.removeEventListener('click', handleClick);
      document.removeEventListener('keydown', handleKeyDown);
    };
  }, [open]);

  return (
    <div className={`viewer-zoom-control ${open ? 'is-open' : ''}`} ref={rootRef} onWheel={onWheel}>
      <ToolbarButton
        title={`${viewerText('viewer.zoom.title', '확대/축소')} (+ / -)`}
        iconSrc={plusMinusIcon}
        active={open}
        className="viewer-zoom-button"
        onClick={() => setOpen(current => !current)}
      >
        {`${zoom}%`}
      </ToolbarButton>
        <MenuSurface open={open} origin="top right" className="viewer-zoom-menu" role="dialog" aria-label={viewerText('viewer.zoom.dialog', '확대/축소 조절')}>
            {open && <>
          <span className="viewer-zoom-value">{zoom}%</span>
          <input
            className="viewer-zoom-range"
            type="range"
            min={ZOOM_MIN}
            max={ZOOM_MAX}
            step={step}
            value={zoom}
            data-tooltip={viewerText('viewer.zoom.ratio', '확대/축소 배율')}
            aria-label={viewerText('viewer.zoom.ratio', '확대/축소 배율')}
            onChange={event => onZoomChange(Number(event.target.value))}
          />
          <button type="button" className="viewer-zoom-reset" data-tooltip={viewerText('viewer.zoom.reset', '확대/축소 리셋')} onClick={onReset}>
            {viewerText('viewer.common.reset_short', '리셋')}
          </button>
            </>}
        </MenuSurface>
    </div>
  );
}

function ViewerTtsControls({ text = '', prefetchPages = [], previousPages = [], pageIndex = 0, pageCount = 0, language = 'ko', sessionId = '', sessionPreview = false, onMovePage, onMoveToPage, onOpenTtsSettings, onToast, closeMenu = false, onMenuOpen, onMenuOpenChange, onPlaybackChange, onReadingPlaybackChange, playbackRef }) {
  const [settings, setSettings] = useState(() => normalizeTtsSettings(readJson(VIEWER_TTS_SETTINGS_KEY, DEFAULT_TTS_SETTINGS)));
  const [availableVoices, setAvailableVoices] = useState(() => window.speechSynthesis?.getVoices?.() || []);
  const [ttsApiKeyState, setTtsApiKeyState] = useState({ openai: false, google: false });
  const [supertonicModelInstalled, setSupertonicModelInstalled] = useState(false);
  const [openAiState, setOpenAiState] = useState({ status: 'idle', currentChunk: 0, totalChunks: 0 });
    const [remoteReadingPlaying, setRemoteReadingPlaying] = useState(false);
  const [open, setOpen] = useState(false);
  const [rateOpen, setRateOpen] = useState(false);
    const [readingSettingsOpen, setReadingSettingsOpen] = useState(false);
    const ttsTransition = useViewerTtsTransition(open);
    useEffect(() => {
        if (closeMenu) setOpen(false);
    }, [closeMenu]);
    useEffect(() => {
        onMenuOpenChange?.(open);
        return () => onMenuOpenChange?.(false);
    }, [onMenuOpenChange, open]);
  const [pendingPlayAfterPageMove, setPendingPlayAfterPageMove] = useState(false);
  const [previewingVoiceValue, setPreviewingVoiceValue] = useState('');
  const suppressEndRef = useRef(false);
  const previousSpeechTextRef = useRef('');
  const previousTtsPageRef = useRef(null);
  const openAiRunRef = useRef(0);
  const openAiAudioRef = useRef(null);
  const openAiPlaybackCancelRef = useRef(null);
  const ttsRateRef = useRef(settings.rate);
  const systemRateRestartTimerRef = useRef(null);
  const voicePreviewRunRef = useRef(0);
  const voicePreviewCancelRef = useRef(null);
  const remoteTtsPageCacheRef = useRef(new Map());
  const remoteTtsPagePromiseRef = useRef(new Map());
    const remoteTtsPageRequestsRef = useRef(new Map());
    const cancelRemoteTtsRequests = useCallback(() => {
        for (const requests of remoteTtsPageRequestsRef.current.values()) requests.cancel();
        remoteTtsPageRequestsRef.current.clear();
        remoteTtsPagePromiseRef.current.clear();
    }, []);
  const remoteTtsCacheGenerationRef = useRef(0);
  const remoteTtsAllowedCacheKeysRef = useRef(new Set());
  const remoteTtsPrefetchRunRef = useRef(0);
  const remoteTtsPageWindowRef = useRef([]);
  const remoteTtsPageHandoffRef = useRef(new Set());
  const ttsSettingsRef = useRef(settings);
  const onMoveToPageRef = useRef(onMoveToPage);
  const speechText = String(text || '').trim();
  const normalizedPrefetchPages = useMemo(() => prefetchPages
    .slice(0, REMOTE_TTS_PREFETCH_PAGE_LIMIT)
    .map(page => ({
      pageIndex: Math.max(0, Number(page?.pageIndex) || 0),
      text: String(page?.text || '').trim(),
    }))
    .filter(page => page.text), [prefetchPages, settings.engine]);
    const normalizedPreviousPages = useMemo(() => previousPages
        .slice(0, REMOTE_TTS_HISTORY_PAGE_LIMIT)
        .map(page => ({
            pageIndex: Math.max(0, Number(page?.pageIndex) || 0),
            text: String(page?.text || '').trim(),
        }))
        .filter(page => page.text && page.pageIndex < pageIndex), [pageIndex, previousPages, settings.engine]);
  const nextSpeakablePage = normalizedPrefetchPages.find(page => page.pageIndex > pageIndex) || null;
  const hasText = speechText.length > 0;
  const hasPlayableText = hasText || Boolean(nextSpeakablePage);
  const isSupertonicEngine = settings.engine === 'supertonic';
  const isOpenAiEngine = settings.engine === 'openai';
  const isGoogleEngine = settings.engine === 'google';
  const isRemoteEngine = isRemoteTtsEngine(settings.engine);
  const updateSettings = useCallback(patch => {
    setSettings(current => normalizeTtsSettings({ ...current, ...patch }));
  }, []);
  const handleOpenTtsSettings = useCallback(() => {
    if (typeof onOpenTtsSettings !== 'function') return;
    Promise.resolve(onOpenTtsSettings()).catch(() => {});
  }, [onOpenTtsSettings]);
  const matchingAvailableVoices = useMemo(() => (
    availableVoices.filter(voice => systemVoiceMatchesLanguage(voice, language))
  ), [availableVoices, language]);
  const selectedVoice = useMemo(() => {
    return matchingAvailableVoices.find(voice => voice.voiceURI === settings.voiceURI || voice.name === settings.voiceURI) || undefined;
  }, [matchingAvailableVoices, settings.voiceURI]);

    const reportTtsUsage = useCallback((engine, model) => {
        if (!sessionPreview) reportViewerTtsUsage({ sessionId, engine, model });
    }, [sessionId, sessionPreview]);

  const {
    state,
    play,
    stop,
    pause,
    set: setSystemTts,
  } = useTts({
    children: speechText || ' ',
    lang: selectedVoice?.lang || language,
    voice: selectedVoice,
    rate: settings.rate,
    volume: 1,
    markTextAsSpoken: true,
    markBackgroundColor: 'rgba(52, 152, 219, 0.28)',
        onStart: () => {
            if (settings.engine === 'system') reportTtsUsage('system');
        },
    onEnd: () => {
      if (settings.engine !== 'system') return;
      if (suppressEndRef.current || !settings.autoAdvance || !nextSpeakablePage) return;
      setPendingPlayAfterPageMove(true);
      onMoveToPage?.(nextSpeakablePage.pageIndex);
    },
    onError: message => {
      onToast?.(message || viewerText('viewer.tts.error', 'TTS 재생 중 오류가 발생했습니다.'), 'error');
    },
  });
  const voices = state.voices?.length > 0 ? state.voices : availableVoices;
  const matchingSystemVoices = useMemo(() => (
    voices.filter(voice => systemVoiceMatchesLanguage(voice, language))
  ), [language, voices]);
  const remoteTtsPageWindow = useMemo(() => [
    { pageIndex, text: speechText },
    ...normalizedPrefetchPages,
  ].filter(page => page.text), [normalizedPrefetchPages, pageIndex, speechText]);
  const remoteTtsCacheConfigKey = remoteTtsVoiceCacheKey(settings, language);
  const remoteTtsAllowedCacheKeys = useMemo(() => new Set(
    remoteTtsPageWindow.map(page => remoteTtsPageCacheKey(page, settings, language)),
  ), [language, remoteTtsPageWindow, remoteTtsCacheConfigKey]);
    const remoteTtsRetainedCacheKeys = useMemo(() => new Set([
        ...remoteTtsAllowedCacheKeys,
        ...normalizedPreviousPages.map(page => remoteTtsPageCacheKey(page, settings, language)),
    ]), [language, normalizedPreviousPages, remoteTtsAllowedCacheKeys]);
  remoteTtsPageWindowRef.current = remoteTtsPageWindow;
  ttsSettingsRef.current = settings;
  onMoveToPageRef.current = onMoveToPage;
  const isOpenAiLoading = openAiState.status === 'loading';
  const isOpenAiPlaying = openAiState.status === 'playing';
  const isOpenAiPaused = openAiState.status === 'paused';
  const isActivelyPlaying = isRemoteEngine ? (isOpenAiLoading || isOpenAiPlaying) : state.isPlaying && !state.isPaused;
  const isTtsActive = (isRemoteEngine ? openAiState.status !== 'idle' : state.isPlaying || state.isPaused)
    || Boolean(previewingVoiceValue);
    useEffect(() => {
        onPlaybackChange?.(Boolean(isActivelyPlaying || previewingVoiceValue));
    }, [isActivelyPlaying, onPlaybackChange, previewingVoiceValue]);
    useEffect(() => () => onPlaybackChange?.(false), [onPlaybackChange]);
    const readingPlaying = !previewingVoiceValue && (isRemoteEngine ? remoteReadingPlaying : state.isPlaying && !state.isPaused);
    useEffect(() => {
        onReadingPlaybackChange?.(Boolean(readingPlaying));
    }, [onReadingPlaybackChange, readingPlaying]);
    useEffect(() => () => onReadingPlaybackChange?.(false), [onReadingPlaybackChange]);
  const canMovePrevious = pageIndex > 0;
  const canMoveNext = pageIndex < pageCount - 1;
  const hasOpenAiTtsApiKey = ttsApiKeyState.openai;
  const hasGoogleTtsApiKey = ttsApiKeyState.google;
  const apiKeyRequiredOption = useCallback(id => ({
    id,
    kind: 'notice',
    label: viewerText('viewer.tts.api_key_required', 'api key 설정이 필요합니다'),
  }), [language]);
  const supertonicVoiceOptions = useMemo(() => (
    supertonicModelInstalled
      ? SUPERTONIC_TTS_VOICES.map(voice => ({
        id: `supertonic:${voice.id}`,
        label: voice.label,
      }))
      : [{
        id: `supertonic:${settings.supertonicVoice}`,
        kind: 'notice',
        label: viewerText('viewer.tts.supertonic_model_required', '모델 설치가 필요합니다'),
      }]
  ), [language, settings.supertonicVoice, supertonicModelInstalled]);
  const openAiVoiceOptions = useMemo(() => (
    hasOpenAiTtsApiKey
      ? OPENAI_TTS_VOICES.map(voice => ({
        id: `openai:${voice.id}`,
        label: voice.label,
      }))
      : [apiKeyRequiredOption(`openai:${settings.openaiVoice}`)]
  ), [apiKeyRequiredOption, hasOpenAiTtsApiKey, settings.openaiVoice]);
  const googleVoiceOptions = useMemo(() => (
    hasGoogleTtsApiKey
      ? GOOGLE_TTS_VOICES.map(voice => ({
        id: `google:${voice.id}`,
        label: viewerText(voice.labelKey, voice.label),
      }))
      : [apiKeyRequiredOption(`google:${settings.googleVoice}`)]
  ), [apiKeyRequiredOption, hasGoogleTtsApiKey, language, settings.googleVoice]);
  const systemVoiceOptions = useMemo(() => [
    { id: 'system:', label: viewerText('viewer.tts.system_voice', '시스템 기본 음성') },
    ...matchingSystemVoices.map(voice => ({
      id: `system:${voice.voiceURI || voice.name}`,
      label: `${voice.name} (${voice.lang})`,
    })),
  ], [language, matchingSystemVoices]);
  const combinedVoiceOptions = useMemo(() => [
    { id: 'google-voices', kind: 'group', label: viewerText('viewer.tts.voice_group_google', 'Google 음성') },
    ...[...googleVoiceOptions].reverse(),
    { id: 'openai-voices', kind: 'group', label: viewerText('viewer.tts.voice_group_openai', 'OpenAI 음성') },
    ...[...openAiVoiceOptions].reverse(),
    { id: 'supertonic-voices', kind: 'group', label: viewerText('viewer.tts.voice_group_supertonic', 'Supertonic 3 로컬 음성') },
    ...[...supertonicVoiceOptions].reverse(),
    { id: 'system-voices', kind: 'group', label: viewerText('viewer.tts.voice_group_system', '시스템 음성') },
    ...[...systemVoiceOptions].reverse(),
  ], [googleVoiceOptions, language, openAiVoiceOptions, supertonicVoiceOptions, systemVoiceOptions]);
  const activeVoiceValue = isSupertonicEngine
    ? `supertonic:${settings.supertonicVoice}`
    : isOpenAiEngine
      ? `openai:${settings.openaiVoice}`
      : isGoogleEngine
        ? `google:${settings.googleVoice}`
        : selectedVoice
          ? `system:${selectedVoice.voiceURI || selectedVoice.name}`
          : 'system:';
  let activeVoiceLabel = selectedVoice
    ? `${selectedVoice.name}${selectedVoice.lang ? ` (${selectedVoice.lang})` : ''}`
    : viewerText('viewer.tts.system_voice', '시스템 기본 음성');
  if (isSupertonicEngine) {
    activeVoiceLabel = SUPERTONIC_TTS_VOICES.find(voice => voice.id === settings.supertonicVoice)?.label
      || settings.supertonicVoice;
  } else if (isOpenAiEngine) {
    activeVoiceLabel = OPENAI_TTS_VOICES.find(voice => voice.id === settings.openaiVoice)?.label
      || settings.openaiVoice;
  } else if (isGoogleEngine) {
    const googleVoice = GOOGLE_TTS_VOICES.find(voice => voice.id === settings.googleVoice);
    activeVoiceLabel = viewerText(googleVoice?.labelKey, googleVoice?.label || settings.googleVoice);
  }
  const remoteLoadingKey = isSupertonicEngine
    ? 'supertonic'
    : isGoogleEngine
      ? 'google'
      : 'openai';
  const remoteLoadingFallback = isSupertonicEngine ? 'Supertonic 생성 중' : isGoogleEngine ? 'Google 생성 중' : 'OpenAI 생성 중';
  const remoteTtsProgressLabel = openAiState.totalChunks > 1
    ? viewerText(`viewer.tts.${remoteLoadingKey}_loading_chunks`, `${remoteLoadingFallback} {current}/{total}`, {
      current: openAiState.currentChunk,
      total: openAiState.totalChunks,
    })
    : viewerText(`viewer.tts.${remoteLoadingKey}_loading`, remoteLoadingFallback);
  useEffect(() => {
    try {
        saveJson(VIEWER_TTS_SETTINGS_KEY, settings);
    } catch {
        onToast?.(viewerText('viewer.tts.supertonic_details.save_error', 'TTS 설정을 저장하지 못했습니다. 저장 공간을 확인하거나 가져온 스타일을 해제하세요.'), 'error');
    }
  }, [onToast, settings]);

  useEffect(() => {
    remoteTtsCacheGenerationRef.current += 1;
    remoteTtsPrefetchRunRef.current += 1;
    cancelRemoteTtsRequests();
    remoteTtsPageCacheRef.current.clear();
    remoteTtsPagePromiseRef.current.clear();
  }, [cancelRemoteTtsRequests, remoteTtsCacheConfigKey, sessionId]);

  useEffect(() => {
    remoteTtsAllowedCacheKeysRef.current = remoteTtsAllowedCacheKeys;
    for (const cacheKey of remoteTtsPageCacheRef.current.keys()) {
      if (!remoteTtsRetainedCacheKeys.has(cacheKey)) {
        remoteTtsPageCacheRef.current.delete(cacheKey);
      }
    }
    for (const [cacheKey, requests] of remoteTtsPageRequestsRef.current) {
        if (!remoteTtsAllowedCacheKeys.has(cacheKey)) {
            requests.cancel();
            remoteTtsPageRequestsRef.current.delete(cacheKey);
            remoteTtsPagePromiseRef.current.delete(cacheKey);
        }
    }
  }, [remoteTtsAllowedCacheKeys, remoteTtsRetainedCacheKeys]);

  useEffect(() => {
    if (!open) {
        setRateOpen(false);
        setReadingSettingsOpen(false);
    }
  }, [open]);

  useEffect(() => {
    let mounted = true;
    const applyTtsApiKeys = config => {
      const apiKeys = config?.api_keys || {};
      const hasOpenAiFlag = typeof config?.hasTtsOpenAiKey === 'boolean';
      const hasGoogleFlag = typeof config?.hasTtsGoogleKey === 'boolean';
      const next = {
        openai: hasOpenAiFlag ? config.hasTtsOpenAiKey : Boolean(String(apiKeys.tts_openai_key || '').trim()),
        google: hasGoogleFlag ? config.hasTtsGoogleKey : Boolean(String(apiKeys.tts_google_key || '').trim()),
      };
      if (mounted) setTtsApiKeyState(next);
      if (mounted && typeof config?.hasSupertonicModel === 'boolean') {
        setSupertonicModelInstalled(config.hasSupertonicModel);
      }
    };
    window.viewerAPI?.getConfig?.()
      .then(applyTtsApiKeys)
      .catch(() => {});
    const unsubscribe = window.viewerAPI?.onConfigChange?.(applyTtsApiKeys);
    return () => {
      mounted = false;
      unsubscribe?.();
    };
  }, []);

  useEffect(() => {
    let mounted = true;
    const applyStatus = status => {
      if (mounted) setSupertonicModelInstalled(status?.installed === true);
    };
    window.viewerAPI?.getSupertonicModelStatus?.()
      .then(applyStatus)
      .catch(() => {});
    const unsubscribe = window.viewerAPI?.onSupertonicModelStatus?.(applyStatus);
    return () => {
      mounted = false;
      unsubscribe?.();
    };
  }, []);

  useEffect(() => {
    const synth = window.speechSynthesis;
    if (!synth?.getVoices) return undefined;
    const updateVoices = () => setAvailableVoices(synth.getVoices() || []);
    updateVoices();
    synth.addEventListener?.('voiceschanged', updateVoices);
    return () => synth.removeEventListener?.('voiceschanged', updateVoices);
  }, []);

  const stopWithoutAutoAdvance = useCallback(() => {
    suppressEndRef.current = true;
    stop();
    window.setTimeout(() => {
      suppressEndRef.current = false;
    }, 0);
  }, [stop]);

  const stopOpenAiSpeech = useCallback((options = {}) => {
    openAiRunRef.current += 1;
    remoteTtsPrefetchRunRef.current += 1;
    cancelRemoteTtsRequests();
    remoteTtsPageHandoffRef.current.clear();
    openAiPlaybackCancelRef.current?.();
    const audio = openAiAudioRef.current;
    if (audio) {
      audio.pause?.();
      audio.removeAttribute?.('src');
      audio.src = '';
      audio.load?.();
    }
    openAiAudioRef.current = null;
    if (!options.skipState) {
      setOpenAiState({ status: 'idle', currentChunk: 0, totalChunks: 0 });
    }
  }, [cancelRemoteTtsRequests]);

  const loadRemoteTtsPageAudio = useCallback(async page => {
    const normalizedPage = {
      pageIndex: Math.max(0, Number(page?.pageIndex) || 0),
      text: String(page?.text || '').trim(),
    };
    const cacheKey = remoteTtsPageCacheKey(normalizedPage, settings, language);
    const cachedPage = remoteTtsPageCacheRef.current.get(cacheKey);
    if (cachedPage) return cachedPage;
    const pendingPage = remoteTtsPagePromiseRef.current.get(cacheKey);
    if (pendingPage) return pendingPage;
    const createRemoteTts = getRemoteTtsApi(settings.engine);
    if (typeof createRemoteTts !== 'function') {
      throw Object.assign(new Error('Remote TTS is not available.'), {
        code: remoteTtsCode(settings.engine, 'UNSUPPORTED'),
      });
    }
    const chunks = splitTtsTextIntoChunks(normalizedPage.text, remoteTtsMaxInputLength(settings.engine), settings.engine === 'supertonic', true);
    if (chunks.length === 0) {
      throw Object.assign(new Error('There is no text to synthesize.'), { code: 'TTS_NO_TEXT' });
    }
    const cacheGeneration = remoteTtsCacheGenerationRef.current;
    const requests = createViewerTtsRequests(window.viewerAPI?.cancelTts);
    remoteTtsPageRequestsRef.current.set(cacheKey, requests);
    const pagePromise = (async () => {
      const audioDataUrls = [];
        const audioModels = [];
      for (const chunk of chunks) {
        const result = await requests.run(createRemoteTts, remoteTtsPayload(settings.engine, chunk, settings, language));
        if (!result?.success || !result.dataUrl) {
          throw Object.assign(new Error(result?.error || 'Remote TTS failed.'), {
            code: result?.code || remoteTtsFallbackCode(settings.engine),
          });
        }
        audioDataUrls.push(result.dataUrl);
            audioModels.push(result.model);
      }
      const cachedResult = {
        cacheKey,
        pageIndex: normalizedPage.pageIndex,
        text: normalizedPage.text,
        audioDataUrls,
            audioModels,
      };
      if (
        remoteTtsCacheGenerationRef.current === cacheGeneration
        && remoteTtsAllowedCacheKeysRef.current.has(cacheKey)
      ) {
        remoteTtsPageCacheRef.current.set(cacheKey, cachedResult);
      }
      return cachedResult;
    })();
    remoteTtsPagePromiseRef.current.set(cacheKey, pagePromise);
    try {
      return await pagePromise;
    } finally {
      if (remoteTtsPageRequestsRef.current.get(cacheKey) === requests) {
          remoteTtsPageRequestsRef.current.delete(cacheKey);
      }
      if (remoteTtsPagePromiseRef.current.get(cacheKey) === pagePromise) {
        remoteTtsPagePromiseRef.current.delete(cacheKey);
      }
    }
  }, [language, settings]);

    const playOpenAiAudioDataUrl = useCallback((dataUrl, runId, engine, model) => new Promise((resolve, reject) => {
    if (typeof Audio !== 'function') {
      reject(Object.assign(new Error('Remote TTS is not available.'), {
        code: remoteTtsCode(engine, 'UNSUPPORTED'),
      }));
      return;
    }
    const audio = new Audio(dataUrl);
    applyTtsAudioPlaybackRate(audio, ttsRateRef.current);
    let settled = false;
        const notifyPlaybackStart = () => {
            if (settled || openAiRunRef.current !== runId) return;
            reportTtsUsage(engine, model);
            setRemoteReadingPlaying(true);
            setOpenAiState(current => ({ ...current, status: 'playing' }));
        };
    const cleanup = () => {
        setRemoteReadingPlaying(false);
      audio.onplaying = null;
        audio.onwaiting = null;
      audio.onpause = null;
      audio.onended = null;
      audio.onerror = null;
      if (openAiPlaybackCancelRef.current === cancel) openAiPlaybackCancelRef.current = null;
    };
    const finish = result => {
      if (settled) return;
      settled = true;
      cleanup();
      resolve(result);
    };
    const fail = error => {
      if (settled) return;
      settled = true;
      cleanup();
      reject(error);
    };
    const cancel = () => finish('cancelled');
    openAiPlaybackCancelRef.current = cancel;
    openAiAudioRef.current = audio;
        audio.onplaying = notifyPlaybackStart;
        audio.onwaiting = () => setRemoteReadingPlaying(false);
    audio.onpause = () => {
        setRemoteReadingPlaying(false);
      if (!audio.ended && openAiRunRef.current === runId) {
        setOpenAiState(current => ({ ...current, status: 'paused' }));
      }
    };
    audio.onended = () => finish('ended');
    audio.onerror = () => fail(Object.assign(new Error('Remote TTS audio playback failed.'), {
      code: remoteTtsCode(engine, 'AUDIO_ERROR'),
    }));
    const playPromise = audio.play();
    if (playPromise?.then) {
      playPromise
        .then(notifyPlaybackStart)
        .catch(fail);
    } else if (openAiRunRef.current === runId) {
        notifyPlaybackStart();
    }
    }), [reportTtsUsage]);

  const openAiTtsErrorMessage = useCallback(error => remoteTtsToastMessage(error, settings.engine), [language, settings.engine]);

  const prefetchRemoteTtsPages = useCallback(async () => {
    if (!settings.autoAdvance || !isRemoteTtsEngine(settings.engine)) return;
    const prefetchRunId = remoteTtsPrefetchRunRef.current + 1;
    remoteTtsPrefetchRunRef.current = prefetchRunId;
    for (const page of normalizedPrefetchPages) {
      if (remoteTtsPrefetchRunRef.current !== prefetchRunId) return;
      const cacheKey = remoteTtsPageCacheKey(page, settings, language);
      if (!remoteTtsAllowedCacheKeysRef.current.has(cacheKey)) return;
      try {
        await loadRemoteTtsPageAudio(page);
      } catch {
        return;
      }
    }
  }, [language, loadRemoteTtsPageAudio, normalizedPrefetchPages, settings]);

  const playOpenAiSpeech = useCallback(async () => {
    const initialPage = hasText ? { pageIndex, text: speechText } : nextSpeakablePage;
    if (!initialPage) {
      onToast?.(viewerText('viewer.tts.no_text', '읽을 텍스트가 없습니다.'), 'warning');
      return;
    }
    const createRemoteTts = getRemoteTtsApi(settings.engine);
    if (typeof createRemoteTts !== 'function') {
      onToast?.(remoteTtsToastMessage({ code: remoteTtsCode(settings.engine, 'UNSUPPORTED') }, settings.engine), 'warning');
      return;
    }
    const chunks = splitTtsTextIntoChunks(initialPage.text, remoteTtsMaxInputLength(settings.engine), settings.engine === 'supertonic', true);
    if (chunks.length === 0) {
      onToast?.(viewerText('viewer.tts.no_text', '읽을 텍스트가 없습니다.'), 'warning');
      return;
    }
    stopOpenAiSpeech();
    const runId = openAiRunRef.current + 1;
    openAiRunRef.current = runId;
    setOpenAiState({ status: 'loading', currentChunk: 1, totalChunks: chunks.length });
    if (initialPage.pageIndex !== pageIndex) {
      remoteTtsPageHandoffRef.current.add(initialPage.pageIndex);
      onMoveToPageRef.current?.(initialPage.pageIndex);
    }
    try {
      let targetPage = initialPage;
      while (targetPage) {
        const targetChunks = splitTtsTextIntoChunks(targetPage.text, remoteTtsMaxInputLength(settings.engine), settings.engine === 'supertonic', true);
        setOpenAiState({ status: 'loading', currentChunk: 1, totalChunks: targetChunks.length });
        const currentPageAudio = await loadRemoteTtsPageAudio(targetPage);
        if (openAiRunRef.current !== runId) return;
        const audioDataUrls = currentPageAudio.audioDataUrls;
        for (let index = 0; index < audioDataUrls.length; index += 1) {
          if (openAiRunRef.current !== runId) return;
          setOpenAiState({ status: 'loading', currentChunk: index + 1, totalChunks: audioDataUrls.length });
            const playbackResult = await playOpenAiAudioDataUrl(audioDataUrls[index], runId, settings.engine, currentPageAudio.audioModels[index]);
          if (playbackResult === 'cancelled' || openAiRunRef.current !== runId) return;
        }
        const liveSettings = ttsSettingsRef.current;
        const nextPage = liveSettings.engine === settings.engine && liveSettings.autoAdvance
          ? remoteTtsPageWindowRef.current.find(page => page.pageIndex > targetPage.pageIndex && page.text)
          : null;
        if (!nextPage) break;
        remoteTtsPageHandoffRef.current.add(nextPage.pageIndex);
        onMoveToPageRef.current?.(nextPage.pageIndex);
        targetPage = nextPage;
      }
      if (openAiRunRef.current !== runId) return;
      openAiAudioRef.current = null;
      setOpenAiState({ status: 'idle', currentChunk: 0, totalChunks: 0 });
    } catch (error) {
      if (openAiRunRef.current !== runId) return;
      openAiAudioRef.current = null;
      setOpenAiState({ status: 'idle', currentChunk: 0, totalChunks: 0 });
      if (error?.name === 'AbortError' || error?.code === 'TTS_CANCELLED') return;
      onToast?.(openAiTtsErrorMessage(error), 'error');
    }
  }, [hasText, language, loadRemoteTtsPageAudio, nextSpeakablePage, onToast, openAiTtsErrorMessage, pageIndex, playOpenAiAudioDataUrl, settings, speechText, stopOpenAiSpeech]);

  useEffect(() => {
    if (!isRemoteEngine || !settings.autoAdvance) {
      remoteTtsPrefetchRunRef.current += 1;
      return;
    }
    if (!isOpenAiPlaying) return;
    void prefetchRemoteTtsPages();
  }, [isOpenAiPlaying, isRemoteEngine, prefetchRemoteTtsPages, settings.autoAdvance]);

  const resumeOpenAiSpeech = useCallback(() => {
    const audio = openAiAudioRef.current;
    if (!audio) {
      void playOpenAiSpeech();
      return;
    }
    const playPromise = audio.play?.();
    if (playPromise?.then) {
      playPromise
        .then(() => setOpenAiState(current => ({ ...current, status: 'playing' })))
        .catch(error => onToast?.(openAiTtsErrorMessage(error), 'error'));
    } else {
      setOpenAiState(current => ({ ...current, status: 'playing' }));
    }
  }, [onToast, openAiTtsErrorMessage, playOpenAiSpeech]);

  const pauseOpenAiSpeech = useCallback(() => {
    const audio = openAiAudioRef.current;
    if (audio && !audio.paused) {
      audio.pause();
      setOpenAiState(current => ({ ...current, status: 'paused' }));
    }
  }, []);

  const playCurrentTts = useCallback(() => {
    if (isRemoteTtsEngine(settings.engine)) {
      void playOpenAiSpeech();
      return;
    }
    play();
  }, [play, playOpenAiSpeech, settings.engine]);

  const stopCurrentTtsWithoutAutoAdvance = useCallback(() => {
    if (systemRateRestartTimerRef.current) {
      window.clearTimeout(systemRateRestartTimerRef.current);
      systemRateRestartTimerRef.current = null;
    }
    if (isRemoteTtsEngine(settings.engine)) {
      stopOpenAiSpeech();
      return;
    }
    stopWithoutAutoAdvance();
  }, [settings.engine, stopOpenAiSpeech, stopWithoutAutoAdvance]);

  const stopVoicePreview = useCallback((options = {}) => {
    voicePreviewRunRef.current += 1;
    voicePreviewCancelRef.current?.();
    voicePreviewCancelRef.current = null;
    detachedRemoteTtsToken += 1;
    stopDetachedRemoteTtsAudio();
    window.speechSynthesis?.cancel?.();
    if (!options.skipState) setPreviewingVoiceValue('');
  }, []);

  const handleVoicePreview = useCallback(async (voiceValue, readingProfile = null) => {
    const previewText = readingProfile === 'sample'
        ? viewerText('viewer.tts.supertonic_details.sample_text', '그는 조용히 문을 열었다. ‘아무도 없겠지.’ “여기 있었구나. 하하하! 으아아아아악!”')
        : readingProfile === 'narration'
        ? viewerText('viewer.tts.supertonic_details.narration_sample', '저녁 햇살이 창가에 머물렀다. 그는 읽던 책을 덮고, 천천히 고개를 들었다.')
        : readingProfile === 'dialogue'
        ? viewerText('viewer.tts.supertonic_details.dialogue_sample', '여기 있었구나! 한참 찾았잖아. 준비됐으면 같이 나갈까?')
        : readingProfile === 'thought'
        ? viewerText('viewer.tts.supertonic_details.thought_sample', '이상하다. 분명 여기 두었는데. 조금 더 생각해 보자.')
        : ttsVoicePreviewText(language);
    setPendingPlayAfterPageMove(false);
    stopCurrentTtsWithoutAutoAdvance();
    stopVoicePreview();
    const previewRunId = voicePreviewRunRef.current + 1;
    voicePreviewRunRef.current = previewRunId;
    setPreviewingVoiceValue(voiceValue);
    try {
      if (voiceValue.startsWith('system:')) {
        const synth = window.speechSynthesis;
        if (!synth || typeof window.SpeechSynthesisUtterance !== 'function') {
          throw new Error('System TTS is not available.');
        }
        const voiceId = voiceValue.slice('system:'.length);
        const previewVoice = voices.find(voice => (
          systemVoiceMatchesLanguage(voice, language)
          && (voice.voiceURI === voiceId || voice.name === voiceId)
        ));
        await new Promise((resolve, reject) => {
          const utterance = new window.SpeechSynthesisUtterance(previewText);
          let settled = false;
          const cleanup = () => {
            utterance.onend = null;
            utterance.onerror = null;
            if (voicePreviewCancelRef.current === cancel) voicePreviewCancelRef.current = null;
          };
          const finish = () => {
            if (settled) return;
            settled = true;
            cleanup();
            resolve();
          };
          const fail = () => {
            if (settled) return;
            settled = true;
            cleanup();
            reject(new Error('System TTS preview failed.'));
          };
          const cancel = () => finish();
          voicePreviewCancelRef.current = cancel;
          if (previewVoice) utterance.voice = previewVoice;
          utterance.lang = previewVoice?.lang || language;
          utterance.rate = settings.rate;
          utterance.volume = 1;
          utterance.onend = finish;
          utterance.onerror = fail;
          synth.speak(utterance);
        });
      } else {
        const previewSettings = voiceValue.startsWith('supertonic:')
          ? normalizeTtsSettings({ ...settings, engine: 'supertonic', supertonicVoice: voiceValue.slice('supertonic:'.length) })
          : voiceValue.startsWith('google:')
            ? normalizeTtsSettings({ ...settings, engine: 'google', googleVoice: voiceValue.slice('google:'.length) })
            : normalizeTtsSettings({ ...settings, engine: 'openai', openaiVoice: voiceValue.slice('openai:'.length) });
        if (readingProfile && readingProfile !== 'sample') {
            previewSettings.supertonicReading = {
                ...previewSettings.supertonicReading,
                narration: previewSettings.supertonicReading[readingProfile],
                dialogueEnabled: false,
                thoughtEnabled: false,
            };
        } else if (!readingProfile && previewSettings.engine === 'supertonic') {
            previewSettings.supertonicReading = {
                ...previewSettings.supertonicReading,
                narration: { ...previewSettings.supertonicReading.narration, voice: '', customStyle: null },
                dialogueEnabled: false,
                thoughtEnabled: false,
            };
        }
        await speakDetachedRemoteTts(previewText, previewSettings, onToast, language);
      }
    } catch {
      if (voicePreviewRunRef.current === previewRunId) {
        onToast?.(viewerText('viewer.tts.error', 'TTS 재생 중 오류가 발생했습니다.'), 'error');
      }
    } finally {
      if (voicePreviewRunRef.current === previewRunId) {
        voicePreviewCancelRef.current = null;
        setPreviewingVoiceValue('');
      }
    }
  }, [language, onToast, settings, stopCurrentTtsWithoutAutoAdvance, stopVoicePreview, voices]);

  useEffect(() => () => {
    stopVoicePreview({ skipState: true });
  }, [stopVoicePreview]);

    useEffect(() => {
        previousSpeechTextRef.current = '';
        previousTtsPageRef.current = null;
        setPendingPlayAfterPageMove(false);
        stopVoicePreview();
        stopOpenAiSpeech();
    }, [sessionId, stopOpenAiSpeech, stopVoicePreview]);

  useEffect(() => {
    if (!pendingPlayAfterPageMove || !hasText) return undefined;
    const timer = window.setTimeout(() => {
      setPendingPlayAfterPageMove(false);
      playCurrentTts();
    }, isRemoteEngine ? 0 : 80);
    return () => window.clearTimeout(timer);
  }, [hasText, isRemoteEngine, pendingPlayAfterPageMove, playCurrentTts, speechText]);

  useEffect(() => {
    if (isRemoteTtsEngine(settings.engine)) {
      if (state.isPlaying || state.isPaused) stopWithoutAutoAdvance();
      return;
    }
    if (openAiState.status !== 'idle') stopOpenAiSpeech();
  }, [openAiState.status, settings.engine, state.isPaused, state.isPlaying, stopOpenAiSpeech, stopWithoutAutoAdvance]);

  useEffect(() => () => {
    if (systemRateRestartTimerRef.current) {
      window.clearTimeout(systemRateRestartTimerRef.current);
      systemRateRestartTimerRef.current = null;
    }
    stopOpenAiSpeech({ skipState: true });
  }, [stopOpenAiSpeech]);

  useEffect(() => {
    const previousText = previousSpeechTextRef.current;
    const previousPageIndex = previousTtsPageRef.current;
    const hasPreviousTarget = previousPageIndex != null || previousText;
    previousSpeechTextRef.current = speechText;
    previousTtsPageRef.current = pageIndex;
    if (isRemoteTtsEngine(settings.engine) && remoteTtsPageHandoffRef.current.has(pageIndex)) {
      remoteTtsPageHandoffRef.current.delete(pageIndex);
      return;
    }
    if (!hasPreviousTarget || pendingPlayAfterPageMove) return;
    if (previousText === speechText && previousPageIndex === pageIndex) return;
    if (!isTtsActive) return;
    const shouldRestart = isActivelyPlaying;
    setPendingPlayAfterPageMove(shouldRestart);
    stopCurrentTtsWithoutAutoAdvance();
  }, [isActivelyPlaying, isTtsActive, pageIndex, pendingPlayAfterPageMove, settings.engine, speechText, stopCurrentTtsWithoutAutoAdvance]);

  const handlePlayPause = useCallback(() => {
    if (!hasPlayableText) {
      onToast?.(viewerText('viewer.tts.no_text', '읽을 텍스트가 없습니다.'), 'warning');
      return;
    }
    if (previewingVoiceValue) stopVoicePreview();
    if (isRemoteEngine) {
      if (isOpenAiLoading) return;
      if (isOpenAiPlaying) {
        pauseOpenAiSpeech();
        return;
      }
      if (isOpenAiPaused) {
        resumeOpenAiSpeech();
        return;
      }
      void playOpenAiSpeech();
      return;
    }
    if (!hasText && nextSpeakablePage) {
      setPendingPlayAfterPageMove(true);
      onMoveToPage?.(nextSpeakablePage.pageIndex);
      return;
    }
    if (isActivelyPlaying) {
      pause();
      return;
    }
    play();
  }, [hasPlayableText, hasText, isActivelyPlaying, isOpenAiLoading, isOpenAiPaused, isOpenAiPlaying, isRemoteEngine, nextSpeakablePage, onMoveToPage, onToast, pause, pauseOpenAiSpeech, play, playOpenAiSpeech, previewingVoiceValue, resumeOpenAiSpeech, stopVoicePreview]);

  const handleTtsKeyDown = useCallback(event => {
    if (event.key === 'Escape') {
      stopKeyboardShortcutEvent(event);
      setOpen(false);
      return;
    }
    if (isPlainSpaceKeyEvent(event) && !event.target?.closest?.('.viewer-dropdown-menu, .viewer-tts-rate-popover, .viewer-supertonic-settings')) {
      stopKeyboardShortcutEvent(event);
      handlePlayPause();
      return;
    }
    event.stopPropagation?.();
  }, [handlePlayPause]);

  useEffect(() => {
    if (!open) return undefined;
    document.addEventListener('keydown', handleTtsKeyDown);
    return () => {
      document.removeEventListener('keydown', handleTtsKeyDown);
    };
  }, [handleTtsKeyDown, open]);

  const handleStop = useCallback(() => {
    remoteTtsPrefetchRunRef.current += 1;
    setPendingPlayAfterPageMove(false);
    stopVoicePreview();
    stopCurrentTtsWithoutAutoAdvance();
  }, [stopCurrentTtsWithoutAutoAdvance, stopVoicePreview]);

    useImperativeHandle(playbackRef, () => ({ stop: handleStop }), [handleStop]);

  const handleMove = useCallback(direction => {
    const shouldContinue = isActivelyPlaying;
    setPendingPlayAfterPageMove(shouldContinue);
    stopCurrentTtsWithoutAutoAdvance();
    onMovePage?.(direction);
  }, [isActivelyPlaying, onMovePage, stopCurrentTtsWithoutAutoAdvance]);

  const handleTtsRateChange = useCallback(value => {
    const nextRate = clampNumber(value, 0.5, 2, DEFAULT_TTS_SETTINGS.rate);
    const restartPending = Boolean(systemRateRestartTimerRef.current);
    const shouldRestartSystem = settings.engine === 'system'
      && ((state.isPlaying && !state.isPaused) || restartPending);
    const shouldStopSystem = settings.engine === 'system'
      && (state.isPlaying || state.isPaused);
    ttsRateRef.current = nextRate;
    setSystemTts.rate(nextRate);
    applyTtsAudioPlaybackRate(openAiAudioRef.current, nextRate);
    applyTtsAudioPlaybackRate(detachedRemoteTtsAudio, nextRate);
    updateSettings({ rate: nextRate });
    if (systemRateRestartTimerRef.current) {
      window.clearTimeout(systemRateRestartTimerRef.current);
      systemRateRestartTimerRef.current = null;
    }
    if (shouldStopSystem) stopWithoutAutoAdvance();
    if (shouldRestartSystem) {
      systemRateRestartTimerRef.current = window.setTimeout(() => {
        systemRateRestartTimerRef.current = null;
        play();
      }, 80);
    }
  }, [play, setSystemTts, settings.engine, state.isPaused, state.isPlaying, stopWithoutAutoAdvance, updateSettings]);

  const playTitle = isActivelyPlaying
    ? viewerText('viewer.tts.pause', 'TTS 일시정지')
    : viewerText('viewer.tts.play', 'TTS 재생');

  return (
    <div ref={ttsTransition.controlRef} className={`viewer-tts-control ${open ? 'is-open' : ''} ${ttsTransition.present ? 'has-menu' : ''}`}>
      <button
        type="button"
        className={`viewer-tool-button has-text viewer-tts-toggle-button ${open ? 'is-active' : ''}`}
        data-tooltip={viewerText('viewer.tts.menu', 'TTS 메뉴')}
        aria-label={viewerText('viewer.tts.menu', 'TTS 메뉴')}
        aria-haspopup="dialog"
        aria-expanded={open}
        onMouseDown={event => {
          if (event.button === 0) event.preventDefault();
        }}
        onClick={() => {
            if (!open) onMenuOpen?.();
            setOpen(current => !current);
        }}
      >
        <span>{viewerText('viewer.tts.title', 'TTS')}</span>
      </button>
        {ttsTransition.present && (
        <div
          ref={ttsTransition.menuRef}
          className="viewer-tts-menu"
          role="dialog"
          inert={open ? undefined : ''}
          aria-hidden={!open}
          aria-label={viewerText('viewer.tts.settings', 'TTS 설정')}
          onKeyDown={handleTtsKeyDown}
        >
            <span className="viewer-tts-label">{viewerText('viewer.tts.title', 'TTS')}</span>
          <div className={`viewer-tts-actions ${isSupertonicEngine ? 'has-reading-settings' : ''}`} aria-label={viewerText('viewer.tts.group', 'TTS')}>
            <button
              type="button"
              className="viewer-tts-action"
              data-tooltip={viewerText('viewer.tts.previous', '이전 페이지 읽기')}
              aria-label={viewerText('viewer.tts.previous', '이전 페이지 읽기')}
              disabled={!canMovePrevious}
              onClick={() => handleMove(-1)}
            >
              <FaIcon name="angleLeft" />
            </button>
            <button
              type="button"
              className={`viewer-tts-action ${isActivelyPlaying ? 'is-active' : ''}`}
              data-tooltip={isOpenAiLoading ? remoteTtsProgressLabel : `${playTitle} (Space)`}
              aria-label={playTitle}
              disabled={!hasPlayableText || isOpenAiLoading}
              onClick={handlePlayPause}
            >
              <FaIcon name={isOpenAiLoading ? 'spinner' : isActivelyPlaying ? 'pause' : 'play'} className={isOpenAiLoading ? 'viewer-tts-progress-spinner' : ''} />
            </button>
            <button
              type="button"
              className="viewer-tts-action"
              data-tooltip={viewerText('viewer.tts.stop', 'TTS 정지')}
              aria-label={viewerText('viewer.tts.stop', 'TTS 정지')}
              disabled={!isTtsActive}
              onClick={handleStop}
            >
              <FaIcon name="stopCircle" />
            </button>
            <button
              type="button"
              className="viewer-tts-action"
              data-tooltip={viewerText('viewer.tts.next', '다음 페이지 읽기')}
              aria-label={viewerText('viewer.tts.next', '다음 페이지 읽기')}
              disabled={!canMoveNext}
              onClick={() => handleMove(1)}
            >
              <FaIcon name="angleRight" />
            </button>
            <div className={`viewer-tts-rate-control ${rateOpen ? 'is-open' : ''}`}>
              <button
                type="button"
                className={`viewer-tts-action ${rateOpen ? 'is-active' : ''}`}
                data-tooltip={viewerText('viewer.tts.rate', '속도')}
                aria-label={viewerText('viewer.tts.rate', '속도')}
                aria-haspopup="dialog"
                aria-expanded={rateOpen}
                onClick={() => {
                    setReadingSettingsOpen(false);
                    setRateOpen(current => !current);
                }}
              >
                <span className="viewer-tts-rate-value">{settings.rate.toFixed(1)}x</span>
              </button>
                <MenuSurface open={rateOpen} origin="top center" className="viewer-tts-rate-popover" role="dialog" aria-label={viewerText('viewer.tts.rate', '속도')}>
                    {rateOpen && <>
                  <input
                    type="range"
                    min="0.5"
                    max="2"
                    step="0.1"
                    value={settings.rate}
                    data-tooltip={viewerText('viewer.tts.rate', '속도')}
                    aria-label={viewerText('viewer.tts.rate', '속도')}
                    onChange={event => handleTtsRateChange(Number(event.target.value))}
                  />
                  <output>{settings.rate.toFixed(1)}x</output>
                    </>}
                </MenuSurface>
            </div>
            <ViewerDropdown
              value={activeVoiceValue}
              options={combinedVoiceOptions}
              title={viewerText('viewer.tts.voice', '음성')}
              className="viewer-tts-voice-dropdown"
              buttonIconSrc={voiceSelectionIcon}
              buttonLabel={activeVoiceLabel}
              focusSelectedOnOpen
              previewingValue={previewingVoiceValue}
              previewTitle={viewerText('viewer.tts.voice_preview', '음성 미리듣기')}
              onNotice={typeof onOpenTtsSettings === 'function' ? handleOpenTtsSettings : undefined}
              onPreview={handleVoicePreview}
              onChange={voice => {
                stopCurrentTtsWithoutAutoAdvance();
                stopVoicePreview();
                setRateOpen(false);
                setReadingSettingsOpen(false);
                if (voice.startsWith('supertonic:')) {
                  updateSettings({ engine: 'supertonic', supertonicVoice: voice.slice('supertonic:'.length) });
                } else if (voice.startsWith('openai:')) {
                  updateSettings({ engine: 'openai', openaiVoice: voice.slice('openai:'.length) });
                } else if (voice.startsWith('google:')) {
                  updateSettings({ engine: 'google', googleVoice: voice.slice('google:'.length) });
                } else {
                  updateSettings({ engine: 'system', voiceURI: voice.slice('system:'.length) });
                }
              }}
            />
            <button
              type="button"
              className={`viewer-tts-action ${settings.autoAdvance ? 'is-active' : ''}`}
              data-tooltip={viewerText('viewer.tts.auto_advance', '페이지 끝에서 다음 페이지 읽기')}
              aria-label={viewerText('viewer.tts.auto_advance', '페이지 끝에서 다음 페이지 읽기')}
              aria-pressed={settings.autoAdvance}
              onClick={() => updateSettings({ autoAdvance: !settings.autoAdvance })}
            >
              <img className="viewer-tts-action-icon" src={personRunningIcon} alt="" aria-hidden="true" />
            </button>
            {isSupertonicEngine && (
                <button
                    type="button"
                    className={`viewer-tts-action viewer-tts-settings-toggle ${readingSettingsOpen ? 'is-active' : ''}`}
                    data-tooltip={viewerText('viewer.tts.supertonic_details.title', 'Supertonic 낭독 스타일')}
                    aria-label={viewerText('viewer.tts.supertonic_details.title', 'Supertonic 낭독 스타일')}
                    aria-haspopup="dialog"
                    aria-expanded={readingSettingsOpen}
                    onClick={() => {
                        setRateOpen(false);
                        setReadingSettingsOpen(current => !current);
                    }}
                >
                    <FaIcon name="gear" />
                </button>
            )}
            <button
                type="button"
                className="viewer-tts-action"
                data-tooltip={`${viewerText('viewer.common.close', '닫기')} (Esc)`}
                aria-label={viewerText('viewer.common.close', '닫기')}
                onClick={() => setOpen(false)}
            >
                <FaIcon name="xmark" />
            </button>
          </div>
            <MenuSurface
                open={isSupertonicEngine && readingSettingsOpen}
                className="viewer-tts-settings-popover"
                origin="top right"
                role="dialog"
                aria-label={viewerText('viewer.tts.supertonic_details.title', 'Supertonic 낭독 스타일')}
            >
                <SupertonicTtsSettings
                    value={settings.supertonicReading}
                    voices={SUPERTONIC_TTS_VOICES}
                    baseVoice={settings.supertonicVoice}
                    text={viewerText}
                    onChange={supertonicReading => {
                        setPendingPlayAfterPageMove(false);
                        stopCurrentTtsWithoutAutoAdvance();
                        stopVoicePreview();
                        updateSettings({ supertonicReading });
                    }}
                    onPreview={profile => handleVoicePreview(`supertonic:${settings.supertonicVoice}`, profile)}
                />
            </MenuSurface>
          {isRemoteEngine && isOpenAiLoading && (
            <div className="viewer-tts-progress" role="status" aria-live="polite">
              <FaIcon name="spinner" className="viewer-tts-progress-spinner" />
              <span>{remoteTtsProgressLabel}</span>
            </div>
          )}
        </div>)}
    </div>
  );
}

function BookmarkEditor({ bookmarks, onClose, onDelete }) {
  return (
    <div className="viewer-modal-backdrop" onMouseDown={onClose}>
      <div className="viewer-modal" role="dialog" aria-modal="true" aria-labelledby="viewer-bookmark-title" onMouseDown={event => event.stopPropagation()}>
        <div className="viewer-modal-header">
          <h2 id="viewer-bookmark-title">{viewerText('viewer.bookmark.edit_title', '책갈피 편집')}</h2>
          <button type="button" onClick={onClose} aria-label={viewerText('viewer.common.close', '닫기')}>
            <FaIcon name="xmark" />
          </button>
        </div>
        <div className="viewer-bookmark-editor-list">
          {bookmarks.length > 0 ? bookmarks.map(bookmark => (
            <div key={bookmark.id} className="viewer-bookmark-editor-row">
              <div>
                <strong>{bookmark.label}</strong>
                <span>{bookmark.createdAt}</span>
              </div>
              <button type="button" onClick={() => onDelete(bookmark.id)}>{viewerText('viewer.common.delete', '삭제')}</button>
            </div>
          )) : <div className="viewer-state">{viewerText('viewer.bookmark.empty', '저장된 책갈피가 없습니다.')}</div>}
        </div>
      </div>
    </div>
  );
}

function ViewerLookupPanel({ lookup, onClose }) {
  const webviewRef = useRef(null);
  const [loading, setLoading] = useState(true);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    if (!lookup?.url) return undefined;
    setLoading(true);
    setFailed(false);
    const webview = webviewRef.current;
    if (!webview) return undefined;
    const handleStart = () => {
      setLoading(true);
      setFailed(false);
    };
    const handleStop = () => {
      setLoading(false);
    };
    const handleFail = event => {
      if (event?.errorCode === -3) return;
      setLoading(false);
      setFailed(true);
    };
    webview.addEventListener('did-start-loading', handleStart);
    webview.addEventListener('did-stop-loading', handleStop);
    webview.addEventListener('did-fail-load', handleFail);
    return () => {
      webview.removeEventListener('did-start-loading', handleStart);
      webview.removeEventListener('did-stop-loading', handleStop);
      webview.removeEventListener('did-fail-load', handleFail);
    };
  }, [lookup?.url]);

  if (!lookup?.url) return null;

  return (
    <aside
      className="viewer-lookup-panel"
      role="complementary"
      aria-label={lookup.title || viewerText('viewer.lookup.title', '검색')}
    >
      <div className="viewer-lookup-header">
        <h2>{lookup.title || viewerText('viewer.lookup.title', '검색')}</h2>
        <button type="button" onClick={onClose} aria-label={viewerText('viewer.common.close', '닫기')}>
          <FaIcon name="xmark" />
        </button>
      </div>
      <div className="viewer-lookup-body">
        {loading && (
          <div className="viewer-lookup-status">
            {viewerText('viewer.lookup.loading', '검색 창을 여는 중입니다.')}
          </div>
        )}
        {failed && (
          <div className="viewer-lookup-status is-error">
            {viewerText('viewer.lookup.open_failed', '검색 창을 열 수 없습니다.')}
          </div>
        )}
        <webview
          ref={webviewRef}
          className="viewer-lookup-webview"
          src={lookup.url}
          partition="persist:bookmanager-lookup"
        />
      </div>
    </aside>
  );
}

function ViewerHelpModal({ open, onClose }) {
  const [activeTab, setActiveTab] = useState('shortcuts');

  useEffect(() => {
    if (open) setActiveTab('shortcuts');
  }, [open]);

  if (!open) return null;

  const shortcutRows = [
        { key: 'Tab', description: viewerText('viewer.help.shortcut_toolbar', '상단 툴바를 표시하거나 숨깁니다. 숨긴 상태에서는 창 위쪽에 마우스를 올려 잠시 표시할 수 있습니다.') },
    { key: '[ / ]', description: viewerText('viewer.help.shortcut_file', '이전파일과 다음파일로 이동합니다.') },
        { keys: ['← / →', '↑ / ↓', 'PageUp / PageDown'], description: viewerText('viewer.help.shortcut_page_group', '이전장과 다음장으로 이동합니다. 만화책의 좌우 키는 좌/우 방향키 설정을 따릅니다. ↑·PageUp은 이전, ↓·PageDown은 다음으로 이동하며, 스크롤 모드에서는 설정된 양만큼 본문을 스크롤합니다.') },
    { key: viewerText('viewer.help.shortcut_wheel_key', '마우스 휠'), description: viewerText('viewer.help.shortcut_wheel', '한장보기와 두장보기에서는 페이지를 넘기고, 스크롤에서는 본문을 스크롤합니다.') },
    { key: viewerText('viewer.help.shortcut_swipe_key', '스와이프'), description: viewerText('viewer.help.shortcut_swipe', '터치 화면에서 좌우로 스와이프해 이전장과 다음장으로 이동합니다.') },
        { key: viewerText('viewer.help.shortcut_page_drag_key', '페이지 드래그'), description: viewerText('viewer.help.shortcut_page_drag', '책넘김 효과에서는 페이지를 끌어서 넘깁니다. 텍스트 페이지는 바깥쪽 가장자리에서 끌고, 짧게 끌었다 놓으면 원래 페이지로 돌아옵니다.') },
        { key: 'Home / End', description: viewerText('viewer.help.shortcut_home_end', '현재 문서의 처음과 끝으로 이동합니다. 두장보기에서는 첫 펼침면과 마지막 펼침면으로, 스크롤 모드에서는 본문 맨 위와 맨 아래로 이동합니다.') },
        { key: 'Space', description: viewerText('viewer.help.shortcut_tts', 'TTS 도구 모음이 열린 동안 재생과 일시정지를 전환합니다.') },
    {
      keys: [
        '+ / -',
        `${viewerShortcutLabel(['Mod'])}+${viewerText('viewer.help.shortcut_wheel_key', '마우스 휠')}`,
        viewerText('viewer.help.shortcut_zoom_left_wheel', '좌클릭+마우스 휠'),
        viewerText('viewer.help.shortcut_zoom_right_wheel', '우클릭+마우스 휠'),
      ],
      description: viewerText('viewer.help.shortcut_zoom', 'Ctrl/⌘+휠 또는 마우스 버튼+휠은 페이지 위의 포인터를 기준으로 확대/축소합니다. 100% 미만 구간과 페이지 밖 여백에서는 화면 중앙을 기준으로 합니다. 툴바와 +/- 키는 항상 중앙을 기준으로 조절합니다.'),
    },
    { keys: ['0', '7', '8', '9'], description: viewerText('viewer.help.shortcut_fit_group', '원본 크기, 가로 맞춤, 높이 맞춤, 전체 맞춤으로 전환합니다.') },
    { key: 'B', description: viewerText('viewer.help.shortcut_bookmark', '현재 페이지를 책갈피로 추가합니다.') },
    { keys: [viewerShortcutLabel(['Mod', 'F']), 'L'], description: viewerText('viewer.help.shortcut_navigation_group', '목차 및 검색 패널을 열고 검색 입력 또는 목차 탭으로 이동합니다.') },
    { keys: ['Enter', 'F11', viewerText('viewer.help.shortcut_double_click_key', '더블클릭'), viewerText('viewer.help.shortcut_middle_click_key', '마우스 휠 클릭')], description: viewerText('viewer.help.shortcut_fullscreen_group', '뷰어 본문 또는 창 전체화면을 전환합니다.') },
    { key: 'Esc', description: viewerText('viewer.help.shortcut_escape', '뷰어 창을 닫습니다.') },
  ];
  const toolbarRows = [
        { iconSrc: toolbarIcon, title: viewerText('viewer.toolbar.visibility_group', '툴바 표시'), description: viewerText('viewer.help.shortcut_toolbar', '상단 툴바를 표시하거나 숨깁니다. 숨긴 상태에서는 창 위쪽에 마우스를 올려 잠시 표시할 수 있습니다.') },
    { icon: 'anglesLeft', title: viewerText('viewer.toolbar.previous_file', '이전파일 ({shortcut})', { shortcut: '[' }), description: viewerText('viewer.help.toolbar_previous_file', '현재 파일과 같은 목록에서 이전 파일을 엽니다.') },
    { icon: 'anglesRight', title: viewerText('viewer.toolbar.next_file', '다음파일 ({shortcut})', { shortcut: ']' }), description: viewerText('viewer.help.toolbar_next_file', '현재 파일과 같은 목록에서 다음 파일을 엽니다.') },
        { icon: 'backwardStep', title: viewerText('viewer.toolbar.first_page', '처음으로'), description: viewerText('viewer.help.toolbar_first_page', 'Home 키와 같이 현재 문서의 처음으로 이동합니다. 상단 툴바와 하단 탐색바에서 사용할 수 있습니다.') },
        { icon: 'angleLeft', title: viewerText('viewer.toolbar.previous_page', '이전장'), description: viewerText('viewer.help.toolbar_previous_page', '이전 페이지로 이동합니다. 스크롤 모드에서는 설정된 양만큼 위로 스크롤합니다.') },
        { icon: 'angleRight', title: viewerText('viewer.toolbar.next_page', '다음장'), description: viewerText('viewer.help.toolbar_next_page', '다음 페이지로 이동합니다. 스크롤 모드에서는 설정된 양만큼 아래로 스크롤합니다. 문서 끝에서는 다음 파일이 있으면 엽니다.') },
        { icon: 'forwardStep', title: viewerText('viewer.toolbar.last_page', '끝으로'), description: viewerText('viewer.help.toolbar_last_page', 'End 키와 같이 현재 문서의 끝으로 이동합니다. 두장보기에서는 마지막 펼침면을 표시하며, 다음 파일로 넘어가지 않습니다.') },
    { iconSrc: fitWidthOrHeightIcon, title: viewerText('viewer.fit.width', '가로 맞춤'), description: viewerText('viewer.help.toolbar_fit_width', '페이지를 뷰어의 가로 폭에 맞춥니다.') },
    { iconSrc: fitWidthOrHeightIcon, rotate: 90, title: viewerText('viewer.fit.height', '높이 맞춤'), description: viewerText('viewer.help.toolbar_fit_height', '페이지를 뷰어의 높이에 맞춥니다.') },
    { iconSrc: showFullSizeIcon, title: viewerText('viewer.fit.fit', '전체 맞춤'), description: viewerText('viewer.help.toolbar_fit_page', '페이지 전체가 보이도록 크기를 맞춥니다.') },
    { iconSrc: fitToPageIcon, title: viewerText('viewer.fit.actual', '원본 크기'), description: viewerText('viewer.help.toolbar_actual', '원본 크기 기준으로 표시합니다.') },
    { iconSrc: plusMinusIcon, title: viewerText('viewer.zoom.title', '확대/축소'), description: viewerText('viewer.help.toolbar_zoom', '배율 슬라이더와 리셋 버튼을 열어 확대/축소를 조절합니다.') },
    { iconSrc: readModeAutoPageIcon, title: viewerText('viewer.read_mode.auto', '자동 보기'), description: viewerText('viewer.help.toolbar_auto', '화면 비율에 맞춰 한장·두장보기를 전환하고, 가로 페이지는 단독으로 표시하며 웹툰은 스크롤로 읽습니다.') },
    { iconSrc: readModeOnePageIcon, title: viewerText('viewer.read_mode.single', '한장보기'), description: viewerText('viewer.help.toolbar_single', '한 페이지씩 읽습니다.') },
    { iconSrc: readModeDoublePageIcon, title: viewerText('viewer.read_mode.spread', '두장보기'), description: viewerText('viewer.help.toolbar_spread', '두 페이지를 펼침 형태로 읽습니다.') },
    { iconSrc: readModeScrollIcon, title: viewerText('viewer.read_mode.scroll', '스크롤'), description: viewerText('viewer.help.toolbar_scroll', '문서를 세로로 이어서 스크롤합니다.') },
        { text: 'TTS', title: viewerText('viewer.tts.title', 'TTS'), description: viewerText('viewer.help.toolbar_tts', 'EPUB/TXT에서 상단 TTS 도구 모음을 열어 현재 페이지 본문을 읽습니다. 도구 모음이 열린 동안 Space로 재생/일시정지를 전환하고, 다음/이전 페이지로 이동하면 새 페이지 본문부터 다시 읽습니다. 페이지 말머리는 읽지 않습니다.') },
        { iconSrc: leftReadIcon, title: viewerText('viewer.toolbar.reading_direction_group', '읽기방향'), description: viewerText('viewer.help.toolbar_direction', '만화책의 좌우 읽기 방향을 전환합니다. 하단 썸네일과 이동 버튼은 읽기 방향을 따르며, 상단 좌우 이동 버튼은 좌/우 방향키 설정을 따릅니다.') },
        { iconSrc: slideNavigationIcon, title: viewerText('viewer.toolbar.slide_nav_group', '슬라이드 탐색 바'), description: viewerText('viewer.help.toolbar_slide_nav', '하단 탐색바를 표시하거나 숨깁니다. 썸네일을 클릭해 해당 페이지나 펼침면으로 이동하고, 휠로 썸네일을 좌우로 탐색합니다. 양쪽 버튼으로 이전장·다음장 또는 문서의 처음·끝으로 이동할 수 있습니다.') },
    { text: 'Cover', title: viewerText('viewer.toolbar.cover_group', 'Cover'), description: viewerText('viewer.help.toolbar_cover', '만화책 두장보기에서 첫 장을 단독 표지로 처리합니다.') },
    { iconSrc: listSearchIcon, title: viewerText('viewer.navigation.title', '목차 및 검색'), description: viewerText('viewer.help.toolbar_navigation', '목차, 하이라이트, 검색 결과 패널을 엽니다.') },
    { icon: 'bookmark', title: viewerText('viewer.toolbar.bookmark', '책갈피'), description: viewerText('viewer.help.toolbar_bookmark', '책갈피 추가, 삭제, 편집 메뉴를 엽니다.') },
    { iconSrc: fullScreenIcon, title: viewerText('viewer.toolbar.fullscreen', '전체화면 전환'), description: viewerText('viewer.help.toolbar_fullscreen', '뷰어 창 전체화면을 전환합니다.') },
    { iconSrc: helpIcon, title: viewerText('viewer.toolbar.help', '사용법'), description: viewerText('viewer.help.toolbar_help', '뷰어 사용법 도움말을 엽니다.') },
    { icon: 'gear', title: viewerText('viewer.toolbar.settings_group', '설정'), description: viewerText('viewer.help.toolbar_settings', '뷰어 배경, 읽기, 표시 옵션을 조정합니다.') },
  ];
  const settingsRows = [
        { title: viewerText('viewer.settings.arrow_key_mode', '좌/우 방향키'), description: viewerText('viewer.help.settings_arrow_key_mode', '만화책에서 좌우 방향키와 상단 이동 버튼의 방향을 선택합니다. 읽기 방향을 따르거나, 읽기 방향과 관계없이 왼쪽은 이전장·오른쪽은 다음장으로 고정할 수 있습니다.') },
    { title: viewerText('viewer.settings.background', '배경'), description: viewerText('viewer.help.settings_background', '단색 배경 또는 페이지 색을 반영하는 몰입형 배경을 선택합니다.') },
    { title: viewerText('viewer.settings.theme', '테마'), description: viewerText('viewer.help.settings_theme', '텍스트와 PDF 뷰어의 기본 배경과 글자 색을 선택합니다.') },
    { title: viewerText('viewer.settings.font_scale', '글자 배율'), description: viewerText('viewer.help.settings_font_scale', 'EPUB/TXT 글자 크기를 제작자 스타일 비율을 유지한 채 조절합니다.') },
    { title: viewerText('viewer.settings.line_height', '줄간격'), description: viewerText('viewer.help.settings_line_height', 'EPUB/TXT 본문의 줄 사이 간격을 조절합니다.') },
    { title: viewerText('viewer.settings.letter_spacing', '글씨 간격'), description: viewerText('viewer.help.settings_letter_spacing', 'EPUB/TXT 본문의 글자 사이 간격을 조절합니다.') },
    { title: viewerText('viewer.settings.padding_y', '상/하 여백'), description: viewerText('viewer.help.settings_padding_y', 'EPUB/TXT 페이지의 위아래 여백을 조절합니다.') },
    { title: viewerText('viewer.settings.padding_x', '좌/우 여백'), description: viewerText('viewer.help.settings_padding_x', 'EPUB/TXT 페이지의 좌우 여백을 조절합니다.') },
    { title: viewerText('viewer.settings.paragraph_spacing', '문단 간격'), description: viewerText('viewer.help.settings_paragraph_spacing', 'EPUB/TXT 문단 사이 간격을 조절합니다.') },
    { title: viewerText('viewer.settings.text_align', '글 정렬'), description: viewerText('viewer.help.settings_text_align', '본문을 왼쪽, 양쪽, 오른쪽 맞춤으로 표시합니다.') },
    { title: viewerText('viewer.settings.text_direction', '텍스트 방향'), description: viewerText('viewer.help.settings_text_direction', '텍스트를 수평 또는 수직 방향으로 표시합니다.') },
    { title: viewerText('viewer.settings.hide_header', '머릿글 숨기기'), description: viewerText('viewer.help.settings_header', '페이지 상단 제목 표시 여부를 조절합니다.') },
    { title: viewerText('viewer.settings.hide_footer', '바닥글 숨기기'), description: viewerText('viewer.help.settings_footer', '페이지 번호 표시 여부를 조절합니다.') },
    { title: viewerText('viewer.settings.wrap', '줄바꿈'), description: viewerText('viewer.help.settings_wrap', '텍스트 줄바꿈 기준을 단어 또는 글자 단위로 선택합니다.') },
    { title: viewerText('viewer.settings.page_effect', '넘김효과'), description: viewerText('viewer.help.settings_page_effect', '페이지 이동 시 효과없음, 슬라이드, 페이드, 책 넘김 효과를 선택합니다.') },
  ];
  const navigationRows = [
    { title: viewerText('viewer.navigation.toc', '목차'), description: viewerText('viewer.help.navigation_toc', '파일에 포함된 목차를 표시하고 항목을 클릭하면 해당 위치로 이동합니다.') },
    { title: viewerText('viewer.navigation.search_placeholder', '책에서 찾기'), description: viewerText('viewer.help.navigation_search', '검색어를 입력하고 Enter를 누르면 정확히 일치하는 문자열을 찾습니다.') },
    { title: viewerText('viewer.navigation.search_results', '검색결과'), description: viewerText('viewer.help.navigation_results', '검색 결과는 앞뒤 문맥과 함께 표시되며 클릭하면 해당 페이지로 이동합니다.') },
    { title: viewerText('viewer.navigation.highlights', '하이라이트'), description: viewerText('viewer.help.navigation_highlights', '본문에서 추가한 하이라이트를 확인하고 이동하거나 삭제합니다.') },
  ];
  const contextRows = [
    { title: viewerText('viewer.help.context_open_title', '컨텍스트 메뉴 열기'), description: viewerText('viewer.help.context_open', '텍스트를 드래그하면 선택이 끝난 지점에 플로팅 툴바가 나옵니다. 만화책 두장보기에서는 페이지를 우클릭하면 컨텍스트 메뉴가 나옵니다.') },
    { title: viewerText('viewer.context.comic_single_page', '이 페이지를 단독장으로 분리'), description: viewerText('viewer.help.context_comic_single_page', '만화책 두장보기에서 순서가 어긋난 페이지를 단독 페이지로 분리해 이후 펼침 흐름을 다시 맞춥니다.') },
  ];
  const tabs = [
    { id: 'shortcuts', label: viewerText('viewer.help.tab_shortcuts', '단축키') },
    { id: 'toolbar', label: viewerText('viewer.help.tab_toolbar', '툴바') },
    { id: 'settings', label: viewerText('viewer.help.tab_settings', '설정') },
    { id: 'navigation', label: viewerText('viewer.help.tab_navigation', '목차 및 검색') },
    { id: 'context', label: viewerText('viewer.help.tab_context', '컨텍스트 메뉴') },
  ];
  const renderHelpIcon = item => {
    if (item.icon) return <FaIcon name={item.icon} />;
    if (item.iconSrc) {
      return (
        <img
          className="viewer-help-icon-image"
          src={item.iconSrc}
          alt=""
          aria-hidden="true"
          style={item.rotate ? { transform: `rotate(${item.rotate}deg)` } : undefined}
        />
      );
    }
    return <span>{item.text || ''}</span>;
  };
  const renderRows = rows => (
    <div className="viewer-help-list">
      {rows.map(row => (
        <div key={`${row.title}-${row.description}`} className="viewer-help-row">
          <div className="viewer-help-row-title">
            <span className="viewer-help-toolbar-icon">{renderHelpIcon(row)}</span>
            {row.title ? <strong>{row.title}</strong> : null}
          </div>
          <p>{row.description}</p>
        </div>
      ))}
    </div>
  );

  return (
    <div className="viewer-modal-backdrop viewer-help-backdrop" onMouseDown={onClose}>
      <div
        className="viewer-modal viewer-help-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="viewer-help-title"
        onMouseDown={event => event.stopPropagation()}
      >
        <div className="viewer-modal-header">
          <h2 id="viewer-help-title">{viewerText('viewer.help.title', '뷰어 사용법')}</h2>
          <button
            type="button"
            className="viewer-help-close"
            onClick={onClose}
            aria-label={viewerText('viewer.common.close', '닫기')}
            title={viewerText('viewer.common.close', '닫기')}
          >
            <FaIcon name="xmark" />
          </button>
        </div>
        <div className="viewer-help-tabs guide-topics" role="tablist">
          {tabs.map(tab => (
            <button
              key={tab.id}
              type="button"
              role="tab"
              aria-selected={activeTab === tab.id}
              className={activeTab === tab.id ? 'is-active' : ''}
              onClick={() => setActiveTab(tab.id)}
            >
              {tab.label}
            </button>
          ))}
        </div>
        <div className="viewer-help-content" role="tabpanel">
            {activeTab === 'shortcuts' && (
                <div className="guide-results viewer-help-shortcuts">
                    <section>
                        <dl>
                            {shortcutRows.map(row => (
                                <div key={row.key || row.keys.join('|')}>
                                    <dt>{row.description}</dt>
                                    <dd className="viewer-help-row-title viewer-help-shortcut-keys">
                                        {(row.keys || [row.key]).map(key => <kbd key={key}>{key}</kbd>)}
                                    </dd>
                                </div>
                            ))}
                        </dl>
                    </section>
                </div>
            )}
            {activeTab === 'toolbar' ? <>
                <p className="viewer-help-intro">{viewerText('viewer.help.toolbar_tooltips', '버튼에 마우스를 올리면 기능과 사용할 수 있는 단축키가 표시됩니다.')}</p>
                {renderRows(toolbarRows)}
            </> : null}
          {activeTab === 'settings' ? renderRows(settingsRows) : null}
          {activeTab === 'navigation' ? renderRows(navigationRows) : null}
          {activeTab === 'context' ? renderRows(contextRows) : null}
        </div>
      </div>
    </div>
  );
}

function ImageLightbox({ image, onClose }) {
  if (!image?.src) return null;
  return (
    <div className="viewer-image-lightbox-backdrop" onMouseDown={onClose}>
      <div className="viewer-image-lightbox" onMouseDown={event => event.stopPropagation()}>
        <button
          type="button"
          className="viewer-image-lightbox-close"
          onClick={onClose}
          aria-label={viewerText('viewer.common.close', '닫기')}
          title={viewerText('viewer.common.close', '닫기')}
        >
          <FaIcon name="xmark" />
        </button>
        <img src={image.src} alt={image.alt || ''} />
        {image.alt ? <div className="viewer-image-lightbox-caption">{image.alt}</div> : null}
      </div>
    </div>
  );
}

function PdfPageCanvas({ pdfDocument, pageNumber, containerWidth, containerHeight, pageSlots, viewMode, zoom, active, recycle = false, pageFrameWidth, onAmbientReady }) {
  const containerRef = useRef(null);
  const canvasRef = useRef(null);
  const ambientCanvasRef = useRef(null);
  const renderTaskRef = useRef(null);
  const pageProxyRef = useRef(null);
    const paintedPageRef = useRef(null);
    const [basePageSize, setBasePageSize] = useState(null);
    const [paintedPage, setPaintedPage] = useState(null);
  const [visible, setVisible] = useState(active || pageNumber <= 2);
  const [status, setStatus] = useState('idle');
  const [error, setError] = useState('');
    const [textLayer, setTextLayer] = useState(null);

  useEffect(() => {
    setVisible(active || pageNumber <= 2);
    setStatus('idle');
    setError('');
        setBasePageSize(null);
        setPaintedPage(null);
        paintedPageRef.current = null;
        setTextLayer(null);
    pageProxyRef.current = null;
    const ambientCanvas = ambientCanvasRef.current;
    const context = ambientCanvas?.getContext('2d');
    if (ambientCanvas && context) context.clearRect(0, 0, ambientCanvas.width, ambientCanvas.height);
  }, [pdfDocument, pageNumber]);

  useEffect(() => {
    if (active) setVisible(true);
  }, [active]);

  useEffect(() => {
    const node = containerRef.current;
    if (!node || (visible && !recycle)) return undefined;
    const root = node.closest('.viewer-content');
    const observer = new IntersectionObserver(entries => {
      const intersecting = entries.some(entry => entry.isIntersecting);
      if (recycle) setVisible(active || intersecting);
      else if (intersecting) setVisible(true);
    }, {
      root,
      rootMargin: '1400px 0px',
      threshold: 0.01,
    });
    observer.observe(node);
    return () => observer.disconnect();
  }, [active, pdfDocument, pageNumber, recycle, visible]);

    const scaleForPage = useCallback(baseViewport => {
        const slots = Math.max(1, Number(pageSlots) || 1);
        return scaledPageSizeForViewMode({
            viewMode,
            baseWidth: baseViewport.width,
            baseHeight: baseViewport.height,
            availableWidth: Number(pageFrameWidth) || Math.max(220, ((Number(containerWidth) || 900) - (slots > 1 ? 24 : 64)) / slots),
            availableHeight: Math.max(220, (Number(containerHeight) || 700) - 80),
            zoom,
        });
    }, [containerHeight, containerWidth, pageFrameWidth, pageSlots, viewMode, zoom]);

    const pageSize = useMemo(() => {
        if (basePageSize?.pdfDocument !== pdfDocument || basePageSize?.pageNumber !== pageNumber) return null;
        const size = scaleForPage(basePageSize);
        return { width: Math.floor(size.width), height: Math.floor(size.height) };
    }, [basePageSize, pageNumber, pdfDocument, scaleForPage]);
    const hasPaintedPage = visible && paintedPage?.pdfDocument === pdfDocument && paintedPage?.pageNumber === pageNumber;
    const displayStatus = !visible ? 'idle'
        : hasPaintedPage && status !== 'error' ? 'ready'
            : status === 'ready' ? 'loading' : status;
    const textLayerItems = textLayer?.pdfDocument === pdfDocument && textLayer?.pageNumber === pageNumber
        ? textLayer.items : [];

    useEffect(() => {
        if (!recycle || visible) return;
        for (const canvas of [canvasRef.current, ambientCanvasRef.current]) {
            if (!canvas) continue;
            canvas.width = 0;
            canvas.height = 0;
        }
        setPaintedPage(null);
        paintedPageRef.current = null;
        pageProxyRef.current?.cleanup?.();
        const pageNode = containerRef.current;
        const isPageSelected = () => {
            const selection = window.getSelection?.();
            if (!pageNode || !selection || selection.isCollapsed) return false;
            for (let index = 0; index < selection.rangeCount; index += 1) {
                if (selection.getRangeAt(index).intersectsNode(pageNode)) return true;
            }
            return false;
        };
        const releaseUnselectedText = () => {
            if (isPageSelected()) return;
            document.removeEventListener('selectionchange', releaseUnselectedText);
            setTextLayer(null);
        };
        if (isPageSelected()) document.addEventListener('selectionchange', releaseUnselectedText);
        else setTextLayer(null);
        setStatus('idle');
        return () => document.removeEventListener('selectionchange', releaseUnselectedText);
    }, [recycle, visible]);

  useEffect(() => {
    if (!pdfDocument || !visible) return undefined;
    let canceled = false;
        let pendingRenderTask = null;
        let stagingCanvas = null;

    const renderPage = async () => {
      setStatus('loading');
      setError('');
      try {
        const page = await pdfDocument.getPage(pageNumber);
        if (canceled) return;
        pageProxyRef.current = page;
        const baseViewport = page.getViewport({ scale: 1 });
                setBasePageSize(current => current?.pdfDocument === pdfDocument && current?.pageNumber === pageNumber
                    && current.width === baseViewport.width && current.height === baseViewport.height
                    ? current : { pdfDocument, pageNumber, width: baseViewport.width, height: baseViewport.height });
        const { scale } = scaleForPage(baseViewport);
        const viewport = page.getViewport({ scale });
        const nextPageSize = {
          width: Math.floor(viewport.width),
          height: Math.floor(viewport.height),
        };
        const canvas = canvasRef.current;
                if (!canvas) return;
                stagingCanvas = canvas.ownerDocument.createElement('canvas');
                const canvasContext = stagingCanvas.getContext('2d');
                if (!canvasContext) throw new Error('PDF canvas context unavailable.');
        const outputScale = Math.min(window.devicePixelRatio || 1, 2);
                stagingCanvas.width = Math.floor(viewport.width * outputScale);
                stagingCanvas.height = Math.floor(viewport.height * outputScale);
        const renderContext = {
          canvasContext,
          viewport,
        };
        if (outputScale !== 1) {
          renderContext.transform = [outputScale, 0, 0, outputScale, 0, 0];
        }
        const renderTask = page.render(renderContext);
                pendingRenderTask = renderTask;
        renderTaskRef.current = renderTask;
        await renderTask.promise;
        if (!canceled) {
                    const displayContext = canvas.getContext('2d');
                    if (!displayContext) throw new Error('PDF canvas context unavailable.');
                    canvas.width = stagingCanvas.width;
                    canvas.height = stagingCanvas.height;
                    displayContext.drawImage(stagingCanvas, 0, 0);
                    stagingCanvas.width = 0;
                    stagingCanvas.height = 0;
                    stagingCanvas = null;
                    if (renderTaskRef.current === renderTask) renderTaskRef.current = null;
                    paintedPageRef.current = { pdfDocument, pageNumber };
                    setPaintedPage(paintedPageRef.current);
          paintAmbientCanvasFromSource(ambientCanvasRef.current, canvas);
          setStatus('ready');
          const textContent = await page.getTextContent().catch(() => ({ items: [] }));
          if (canceled) return;
          const util = pdfjsLib.Util;
                    const items = (textContent.items || []).map((item, index) => {
            const transform = util?.transform
              ? util.transform(viewport.transform, item.transform)
              : item.transform;
            const fontSize = Math.max(6, Math.hypot(transform[2] || 0, transform[3] || 0) || Math.abs(transform[0] || 0) || 12);
            return {
              id: `${pageNumber}-${index}`,
              text: item.str || '',
              left: transform[4] || 0,
              top: Math.max(0, (transform[5] || 0) - fontSize),
              fontSize,
              width: Math.max(1, item.width ? item.width * scale : 1),
              height: Math.max(1, item.height ? item.height * scale : fontSize),
            };
                    }).filter(item => item.text);
                    setTextLayer({ pdfDocument, pageNumber, ...nextPageSize, items });
        }
      } catch (renderError) {
        if (canceled || renderError?.name === 'RenderingCancelledException') return;
                if (renderTaskRef.current === pendingRenderTask) renderTaskRef.current = null;
        setStatus('error');
        setError(renderError.message || String(renderError));
            } finally {
                if (stagingCanvas) {
                    stagingCanvas.width = 0;
                    stagingCanvas.height = 0;
                }
      }
    };

        const hasCurrentBitmap = paintedPageRef.current?.pdfDocument === pdfDocument
            && paintedPageRef.current?.pageNumber === pageNumber;
        const renderTimer = hasCurrentBitmap ? window.setTimeout(renderPage, 100) : null;
        if (!hasCurrentBitmap) renderPage();
    return () => {
      canceled = true;
            if (renderTimer !== null) window.clearTimeout(renderTimer);
            pendingRenderTask?.cancel?.();
            if (renderTaskRef.current === pendingRenderTask) renderTaskRef.current = null;
    };
  }, [pageNumber, pdfDocument, scaleForPage, visible]);

    useEffect(() => {
        if (!onAmbientReady || !hasPaintedPage || displayStatus !== 'ready' || !pageSize) return;
        const canvas = ambientCanvasRef.current;
        if (!canvas?.width || !canvas.height) return;
        onAmbientReady(pageNumber - 1, { canvas, ...pageSize });
        return () => onAmbientReady(pageNumber - 1, null);
    }, [displayStatus, hasPaintedPage, onAmbientReady, pageNumber, pageSize, paintedPage]);

  const canvasWrapStyle = pageSize
    ? {
      width: `${pageSize.width}px`,
      minHeight: `${pageSize.height}px`,
    }
    : undefined;

  return (
    <section
      ref={containerRef}
      className={`viewer-pdf-page ${active ? 'is-active' : ''}`}
      data-pdf-page-index={pageNumber - 1}
    >
      <div
                className={`viewer-pdf-canvas-wrap is-${displayStatus} ${displayStatus === 'error' ? 'is-error' : ''}`}
        style={canvasWrapStyle}
      >
        <canvas ref={ambientCanvasRef} className="viewer-ambient-canvas" aria-hidden="true" />
                <canvas ref={canvasRef} className="viewer-pdf-canvas" style={visible && pageSize
                    ? { width: `${pageSize.width}px`, height: `${pageSize.height}px` }
                    : { width: '0px', height: '0px' }} />
        {textLayerItems.length > 0 && (
          <div
            className="viewer-pdf-text-layer"
                        style={pageSize ? {
                            width: `${textLayer.width}px`,
                            height: `${textLayer.height}px`,
                            transform: `scale(${pageSize.width / textLayer.width}, ${pageSize.height / textLayer.height})`,
                            transformOrigin: '0 0',
                        } : undefined}
          >
            {textLayerItems.map(item => (
              <span
                key={item.id}
                style={{
                  left: `${item.left}px`,
                  top: `${item.top}px`,
                  fontSize: `${item.fontSize}px`,
                  width: `${item.width}px`,
                  height: `${item.height}px`,
                }}
              >
                {item.text}
              </span>
            ))}
          </div>
        )}
                {displayStatus !== 'ready' && (
          <div className="viewer-pdf-page-state">
                        {displayStatus === 'error'
              ? error || viewerText('viewer.common.pdf_page_unavailable', 'PDF page unavailable')
              : viewerText('viewer.common.loading', 'Loading...')}
          </div>
        )}
      </div>
      <div className="viewer-pdf-page-number">{pageNumber}</div>
    </section>
  );
}

function PdfFlipBookAmbientPage({ source }) {
    const canvasRef = useRef(null);
    useEffect(() => {
        const canvas = canvasRef.current;
        if (!canvas || !source?.canvas) return;
        const context = canvas.getContext('2d');
        if (!context) return;
        canvas.width = source.canvas.width;
        canvas.height = source.canvas.height;
        context.drawImage(source.canvas, 0, 0);
    }, [source]);
    if (!source) return null;
    return (
        <div className="viewer-flipbook-ambient-frame" style={{ width: `${source.width}px`, height: `${source.height}px` }}>
            <canvas ref={canvasRef} className="viewer-ambient-canvas viewer-flipbook-ambient-canvas" aria-hidden="true" />
        </div>
    );
}

function slideThumbPageLabel(pageIndexes = []) {
  const logicalPageIndexes = [...pageIndexes].sort((left, right) => left - right);
  const firstPageNumber = (logicalPageIndexes[0] ?? 0) + 1;
  const lastPageNumber = (logicalPageIndexes[logicalPageIndexes.length - 1] ?? 0) + 1;
  return firstPageNumber === lastPageNumber
    ? String(firstPageNumber)
    : `${firstPageNumber}–${lastPageNumber}`;
}

function PdfThumbnailCanvas({ pdfDocument, pageNumber }) {
  const itemRef = useRef(null);
  const canvasRef = useRef(null);
  const renderTaskRef = useRef(null);
  const [visible, setVisible] = useState(pageNumber <= 12);
  const [status, setStatus] = useState('idle');

  useEffect(() => {
    setVisible(pageNumber <= 12);
    setStatus('idle');
  }, [pdfDocument, pageNumber]);

  useEffect(() => {
    const node = itemRef.current;
    if (!node || visible) return undefined;
    const root = node.closest('.viewer-slide-strip');
    const observer = new IntersectionObserver(entries => {
      if (entries.some(entry => entry.isIntersecting)) setVisible(true);
    }, {
      root,
      rootMargin: '600px 0px',
      threshold: 0.01,
    });
    observer.observe(node);
    return () => observer.disconnect();
  }, [pdfDocument, pageNumber, visible]);

  useEffect(() => {
    if (!pdfDocument || !visible) return undefined;
    let canceled = false;

    const renderThumbnail = async () => {
      setStatus('loading');
      try {
        const page = await pdfDocument.getPage(pageNumber);
        if (canceled) return;
        const baseViewport = page.getViewport({ scale: 1 });
        const targetHeight = 70;
        const scale = targetHeight / Math.max(1, baseViewport.height);
        const viewport = page.getViewport({ scale });
        const canvas = canvasRef.current;
        const canvasContext = canvas?.getContext('2d');
        if (!canvas || !canvasContext) return;
        const outputScale = Math.min(window.devicePixelRatio || 1, 2);
        canvas.width = Math.floor(viewport.width * outputScale);
        canvas.height = Math.floor(viewport.height * outputScale);
        canvas.style.width = `${Math.floor(viewport.width)}px`;
        canvas.style.height = `${Math.floor(viewport.height)}px`;
        const renderContext = {
          canvasContext,
          viewport,
        };
        if (outputScale !== 1) {
          renderContext.transform = [outputScale, 0, 0, outputScale, 0, 0];
        }
        const renderTask = page.render(renderContext);
        renderTaskRef.current = renderTask;
        await renderTask.promise;
        if (!canceled) {
          renderTaskRef.current = null;
          setStatus('ready');
        }
      } catch {
        if (!canceled) {
          renderTaskRef.current = null;
          setStatus('error');
        }
      }
    };

    renderThumbnail();
    return () => {
      canceled = true;
      renderTaskRef.current?.cancel?.();
      renderTaskRef.current = null;
    };
  }, [pdfDocument, pageNumber, visible]);

  return (
    <span
      ref={itemRef}
      className={`viewer-slide-thumb-pdf-page is-${status}`}
      aria-hidden="true"
    >
      <canvas ref={canvasRef} />
    </span>
  );
}

function PdfSlideThumb({ pdfDocument, items = [], pageLabel, ariaPageLabel, active, onClick }) {
  const itemRef = useRef(null);
  const isSpread = items.length > 1;

  useEffect(() => {
    if (!active) return;
    itemRef.current?.scrollIntoView?.({ block: 'nearest', inline: 'center' });
  }, [active]);

  return (
    <button
      ref={itemRef}
      type="button"
      className={viewerClassName(
        'viewer-slide-thumb',
        'is-pdf',
        isSpread && 'is-spread',
        active && 'is-active',
      )}
      onClick={onClick}
      aria-current={active ? 'page' : undefined}
      aria-label={viewerText('viewer.navigation.go_page', '{page} 페이지로 이동', { page: ariaPageLabel || pageLabel })}
    >
      <span className="viewer-slide-thumb-canvas">
        {items.map(item => (
          <PdfThumbnailCanvas
            key={item.pageIndex}
            pdfDocument={pdfDocument}
            pageNumber={item.pageNumber}
          />
        ))}
      </span>
      <span>{pageLabel}</span>
    </button>
  );
}

function ComicNearbyPages({ pages, pageIndex, onImageSize }) {
    const reportSizeRef = useRef(onImageSize);
    reportSizeRef.current = onImageSize;
    useEffect(() => {
        let disposed = false;
        const images = [];
        for (let index = Math.max(0, pageIndex - 2); index <= Math.min(pages.length - 1, pageIndex + 3); index += 1) {
            const page = pages[index];
            if (!page?.pageUrl) continue;
            const image = new Image();
            image.onload = () => {
                if (!disposed) reportSizeRef.current(page.name, image.naturalWidth, image.naturalHeight);
            };
            const request = createComicPageRequest(comicBackgroundPageUrl(page.pageUrl));
            image.src = request.url;
            images.push({ image, request });
        }
        return () => {
            disposed = true;
            images.forEach(({ image, request }) => {
                image.onload = null;
                image.removeAttribute('src');
                request.release();
            });
        };
    }, [pages, pageIndex]);
    return null;
}

function ComicThumbnailImage({ item }) {
    return /\.png$/i.test(item.page?.name || '')
        ? <ViewerComicPngThumbnail item={item} />
        : <ComicOriginalThumbnailImage item={item} />;
}

function ComicOriginalThumbnailImage({ item }) {
    const retainedSource = useRef('');
    const canvasRef = useRef(null);
    const [ready, setReady] = useState(false);
    if (!ready) retainedSource.current = retainComicImageSource(retainedSource.current, item.src || '');
    const src = useComicPageRequest(ready ? '' : retainedSource.current);
    useEffect(() => {
        const canvas = canvasRef.current;
        return () => {
            if (canvas) canvas.width = canvas.height = 1;
            retainedSource.current = '';
        };
    }, []);
    return <>
        <canvas ref={canvasRef} aria-hidden="true" style={{ display: ready ? 'block' : 'none' }} />
        {!ready && <img
            src={src || undefined}
            alt=""
            aria-hidden="true"
            onLoad={event => {
                item.onLoad?.(event);
                // Other supported formats can animate; keep their original image alive.
                if (!/\.(?:jpe?g|bmp)$/i.test(item.page?.name || '')) return;
                const image = event.currentTarget;
                const canvas = canvasRef.current;
                const bounds = canvas?.parentElement?.getBoundingClientRect();
                const context = canvas?.getContext('2d');
                if (!context || !image.naturalWidth || !image.naturalHeight) return;
                const scale = Math.min((bounds?.width || 60) / image.naturalWidth, 70 / image.naturalHeight);
                const width = Math.max(1, Math.round(image.naturalWidth * scale));
                const height = Math.max(1, Math.round(image.naturalHeight * scale));
                const density = Math.min(2, window.devicePixelRatio || 1);
                canvas.width = Math.ceil(width * density);
                canvas.height = Math.ceil(height * density);
                canvas.style.width = `${width}px`;
                canvas.style.height = `${height}px`;
                context.drawImage(image, 0, 0, canvas.width, canvas.height);
                retainedSource.current = '';
                setReady(true);
            }}
            onError={() => {
                if (item.page?.pageUrl && !retainedSource.current.startsWith('data:')) item.onFallback?.();
            }}
        />}
    </>;
}

function ComicSlideThumb({ items = [], pageLabel, ariaPageLabel, active, navigationDirection = 'ltr', onClick }) {
  const itemRef = useRef(null);
  const [visible, setVisible] = useState(active);

  useEffect(() => observeComicThumbnail(itemRef.current, setVisible), []);

  const isSpread = items.length > 1;
  const ready = items.length > 0 && items.every(item => Boolean(item.src));

  useEffect(() => {
    if (!active) return;
    itemRef.current?.scrollIntoView?.({ block: 'nearest', inline: 'center' });
  }, [active, navigationDirection]);

  return (
    <button
      ref={itemRef}
      type="button"
      className={viewerClassName(
        'viewer-slide-thumb',
        'is-comic',
        isSpread && 'is-spread',
        active && 'is-active',
        ready ? 'is-ready' : 'is-idle',
      )}
      onClick={onClick}
      aria-current={active ? 'page' : undefined}
      aria-label={viewerText('viewer.navigation.go_page', '{page} 페이지로 이동', { page: ariaPageLabel || pageLabel })}
    >
      <span className="viewer-slide-thumb-canvas">
        {items.map(item => (
          <span
            key={`${item.page?.name || item.pageIndex}-${item.pageIndex}`}
            className="viewer-slide-thumb-comic-page"
          >
            {(visible || active) && item.src ? (
              <ComicThumbnailImage item={item} />
            ) : (
              <span className="viewer-slide-thumb-placeholder">{item.pageNumber}</span>
            )}
          </span>
        ))}
      </span>
      <span>{pageLabel}</span>
    </button>
  );
}

function ReaderSlideThumb({ items = [], pageLabel, ariaPageLabel, active, onClick, centerOnActive = true }) {
  const itemRef = useRef(null);
  const isSpread = items.length > 1;

  useEffect(() => {
    if (!active || !centerOnActive) return;
    itemRef.current?.scrollIntoView?.({ block: 'nearest', inline: 'center' });
  }, [active, centerOnActive]);

  return (
    <button
      ref={itemRef}
      type="button"
      className={viewerClassName(
        'viewer-slide-thumb',
        'is-reader',
        isSpread && 'is-spread',
        active && 'is-active',
      )}
      onClick={onClick}
      aria-current={active ? 'page' : undefined}
      aria-label={viewerText('viewer.navigation.go_page', '{page} 페이지로 이동', { page: ariaPageLabel || pageLabel })}
    >
      <span className="viewer-slide-thumb-canvas">
        {items.map(item => {
          const text = String(item.item?.title || item.item?.text || item.item || '').replace(/\s+/g, ' ').trim();
          return (
            <span
              key={item.pageIndex}
              className="viewer-slide-thumb-reader-page"
              aria-hidden="true"
            >
              <span className="viewer-slide-thumb-reader-preview">
                <strong>{item.pageNumber}</strong>
                <small>{text || viewerText('viewer.common.no_content', '내용 없음')}</small>
              </span>
            </span>
          );
        })}
      </span>
      <span>{pageLabel}</span>
    </button>
  );
}

function ViewerNavigationPanel({
  open,
  session,
  thumbnailSrc,
  author,
  searchInputRef,
  query,
  onQueryChange,
  onSearch,
  activeTab,
  onTabChange,
  tocItems,
  activeTocId,
  exactPageNumbers,
  highlights,
  searchResults,
  searchLoading,
  onClose,
  onTocClick,
  onHighlightClick,
  onHighlightDelete,
  onSearchClick,
}) {
  const tabs = [
    { id: 'toc', label: viewerText('viewer.navigation.toc', '목차') },
    { id: 'highlights', label: viewerText('viewer.navigation.highlights', '하이라이트') },
    { id: 'search', label: viewerText('viewer.navigation.search_results', '검색결과') },
  ];
  const renderSearchSnippet = result => {
    const snippet = String(result.snippet || '');
    const searchText = String(result.text || query || '');
    const index = searchText ? snippet.indexOf(searchText) : -1;
    if (index < 0) return snippet;
    return (
      <>
        {snippet.slice(0, index)}
        <mark>{snippet.slice(index, index + searchText.length)}</mark>
        {snippet.slice(index + searchText.length)}
      </>
    );
  };
  return (
    <aside className={`viewer-navigation-panel ${open ? 'is-open' : ''}`} aria-hidden={!open} inert={open ? undefined : ''}>
      <div className="viewer-navigation-header">
        <div className="viewer-navigation-thumb">
          <CoverArtwork src={thumbnailSrc} />
        </div>
        <div className="viewer-navigation-meta">
          <div className="viewer-navigation-title" title={session?.fileName || ''}>
            {session?.fileName || viewerText('viewer.navigation.no_file', '파일 없음')}
          </div>
          <div className="viewer-navigation-author">{author || '\u00a0'}</div>
          <form
            className="viewer-navigation-search"
            onSubmit={event => {
              event.preventDefault();
              onSearch(query);
            }}
          >
            <input
              ref={searchInputRef}
              type="search"
              value={query}
              placeholder={viewerText('viewer.navigation.search_placeholder', '책에서 찾기')}
              onChange={event => onQueryChange(event.target.value)}
            />
          </form>
        </div>
        <button
          type="button"
          className="viewer-navigation-close"
          title={viewerText('viewer.common.close', '닫기')}
          aria-label={viewerText('viewer.common.close', '닫기')}
          onClick={onClose}
        >
          <FaIcon name="xmark" />
        </button>
      </div>
      <div className="viewer-navigation-tabs" role="tablist">
        {tabs.map(tab => (
          <button
            key={tab.id}
            type="button"
            role="tab"
            aria-selected={activeTab === tab.id}
            className={activeTab === tab.id ? 'is-active' : ''}
            onClick={() => onTabChange(tab.id)}
          >
            {tab.label}
          </button>
        ))}
      </div>
      <div className="viewer-navigation-list">
        {activeTab === 'toc' && (
          tocItems.length > 0 ? tocItems.map(item => (
            <button
              key={item.id}
              type="button"
              className={`viewer-navigation-list-item ${activeTocId === item.id ? 'is-active' : ''}`.trim()}
              style={{ '--viewer-nav-depth': item.depth || 0 }}
              aria-current={activeTocId === item.id ? 'page' : undefined}
              onClick={() => onTocClick(item)}
            >
              <span>{item.title}</span>
              {exactPageNumbers && <small>{Number(item.pageIndex) + 1}p</small>}
            </button>
          )) : <div className="viewer-navigation-empty">{viewerText('viewer.navigation.empty_toc', '목차가 없습니다.')}</div>
        )}
        {activeTab === 'highlights' && (
          highlights.length > 0 ? highlights.map(highlight => (
            <div key={highlight.id} className="viewer-navigation-list-row">
              <button type="button" className="viewer-navigation-list-item" onClick={() => onHighlightClick(highlight)}>
                <span className="viewer-navigation-highlight-label">
                    {highlight.color === 'underline' || highlight.color === 'strikethrough' ? <FaIcon name={highlight.color} /> : (
                        <i className={`viewer-highlight-swatch is-${normalizeHighlightColor(highlight.color)}`} aria-hidden="true" />
                    )}
                  {highlight.snippet || highlight.text}
                </span>
                {exactPageNumbers && <small>{Number(highlight.pageIndex) + 1}p</small>}
              </button>
              <button
                type="button"
                className="viewer-navigation-delete"
                title={viewerText('viewer.common.delete', '삭제')}
                aria-label={viewerText('viewer.common.delete', '삭제')}
                onClick={() => onHighlightDelete(highlight.id)}
              >
                <FaIcon name="xmark" />
              </button>
            </div>
          )) : <div className="viewer-navigation-empty">{viewerText('viewer.navigation.empty_highlights', '하이라이트가 없습니다.')}</div>
        )}
        {activeTab === 'search' && (
          searchLoading ? <div className="viewer-navigation-empty">{viewerText('viewer.navigation.searching', '검색 중...')}</div> : (
            searchResults.length > 0 ? searchResults.map(result => (
              <button
                key={result.id}
                type="button"
                className="viewer-navigation-list-item is-search-result"
                onClick={() => onSearchClick(result)}
              >
                <span>{renderSearchSnippet(result)}</span>
                <small>{Number(result.pageIndex) + 1}p</small>
              </button>
            )) : <div className="viewer-navigation-empty">{viewerText('viewer.navigation.empty_search', '검색 결과가 없습니다.')}</div>
          )
        )}
      </div>
    </aside>
  );
}

// Keep the closed panel's scroll position without updating every TOC row on page turns.
const MemoizedViewerNavigationPanel = React.memo(ViewerNavigationPanel, (previous, next) =>
    !previous.open && !next.open && previous.session === next.session);

function ComicScrollPngPage(props) {
    const retainedSource = useRef('');
    retainedSource.current = retainComicImageSource(retainedSource.current, props.src || '');
    const source = retainedSource.current;
    const resource = useComicPngPage(source, props.page);
    const notifiedRef = useRef(null);
    const missingSourceRef = useRef(false);
    const reportError = () => props.onImageError?.({
        currentTarget: { currentSrc: source, getAttribute: () => source },
    });
    useEffect(() => {
        if (!source && !missingSourceRef.current) {
            missingSourceRef.current = true;
            props.onMissingSource?.();
        }
        if (resource.status === 'tiled' && notifiedRef.current !== resource.bitmap) {
            notifiedRef.current = resource.bitmap;
            props.onImageLoad?.({ currentTarget: { naturalWidth: resource.width, naturalHeight: resource.height } });
        } else if (resource.status === 'error' && notifiedRef.current !== resource.error) {
            notifiedRef.current = resource.error;
            reportError();
        }
    });
    if (resource.status === 'tiled') return <ViewerComicTiledPage
        bitmap={resource.bitmap}
        width={resource.width}
        height={resource.height}
        page={props.page}
        index={props.index}
        frameStyle={props.frameStyle}
        scrollRef={props.scrollRef}
        viewMode={props.viewMode}
        renderAmbientCanvas={props.renderAmbientCanvas}
        onError={reportError}
    />;
    if (resource.status === 'original') return <ComicPageFrame
        {...props}
        src={resource.url}
        onImageError={reportError}
    />;
    return <div className="viewer-comic-placeholder" data-page-index={props.index}>
        {viewerText('viewer.common.loading', 'Loading...')}
    </div>;
}

function ComicPageFrame({
  page,
  index,
  src: requestedSource,
  viewMode,
  imageClassName,
  frameStyle,
  imageStyle,
  imageFit = 'contain',
  imagePosition,
  highQuality = false,
  qualityScale = 1,
  renderAmbientCanvas = true,
  onImageLoad,
  onImageError,
  onMissingSource,
}) {
  const retainedSource = useRef('');
  retainedSource.current = retainComicImageSource(retainedSource.current, requestedSource || '');
  const src = useComicPageRequest(retainedSource.current);
  const missingSourceRequestedRef = useRef(false);
  useEffect(() => {
      if (retainedSource.current || missingSourceRequestedRef.current) return;
      missingSourceRequestedRef.current = true;
      onMissingSource?.();
  }, [src, onMissingSource]);
  const frameRef = useRef(null);
  const imageRef = useRef(null);
  const ambientCanvasRef = useRef(null);
  const qualityCanvasRef = useRef(null);
  const qualityScheduleRef = useRef(null);
    const qualityLayoutRef = useRef(null);
    useEffect(() => {
        qualityLayoutRef.current = { width: frameStyle?.width, height: frameStyle?.height, scale: qualityScale };
        qualityScheduleRef.current?.();
    }, [frameStyle?.width, frameStyle?.height, qualityScale]);
  const [qualityReady, setQualityReady] = useState(false);
  const [qualitySettled, setQualitySettled] = useState(!highQuality);

    useEffect(() => {
        const image = imageRef.current;
        const ambient = ambientCanvasRef.current;
        return () => {
            image?.removeAttribute('src');
            if (ambient) ambient.width = ambient.height = 1;
            retainedSource.current = '';
        };
    }, []);

  const paintAmbient = useCallback(image => {
    if (!renderAmbientCanvas) return false;
    return paintAmbientCanvasFromSource(ambientCanvasRef.current, image);
  }, [renderAmbientCanvas]);

  useEffect(() => {
    if (!renderAmbientCanvas) return;
    const image = imageRef.current;
    if (image?.complete && image.naturalWidth > 0) {
      paintAmbient(image);
    }
  }, [paintAmbient, renderAmbientCanvas, src]);

  useEffect(() => {
    const frame = frameRef.current;
    const canvas = qualityCanvasRef.current;
    if (!frame || !canvas) return undefined;

    let disposed = false;
    let generation = 0;
    let timerId = null;
    let observedDevicePixelSize = null;
    let cancelActiveRender = null;

    const releaseCanvas = () => {
      if (canvas.width !== 1) canvas.width = 1;
      if (canvas.height !== 1) canvas.height = 1;
    };
    const abortActiveRender = () => {
      cancelActiveRender?.();
      cancelActiveRender = null;
    };
    const renderHighQualityImage = async currentGeneration => {
      const image = imageRef.current;
      if (
        disposed
        || currentGeneration !== generation
        || !highQuality
        || !image?.complete
        || image.naturalWidth < 1
        || image.naturalHeight < 1
      ) return;

      const rect = frame.getBoundingClientRect();
      const hasObservedDevicePixelSize = Boolean(
        observedDevicePixelSize?.width > 0 && observedDevicePixelSize?.height > 0
      );
        const layout = qualityLayoutRef.current;
        const normalizedQualityScale = Math.max(0.02, Number(layout.scale) || 1);
        const styledWidth = Number.parseFloat(layout.width);
        const styledHeight = Number.parseFloat(layout.height);
      const measuredDisplayWidth = rect.width > 0
        ? rect.width
        : (Number.isFinite(styledWidth) ? styledWidth * normalizedQualityScale : rect.width);
      const measuredDisplayHeight = rect.height > 0
        ? rect.height
        : (Number.isFinite(styledHeight) ? styledHeight * normalizedQualityScale : rect.height);
      const target = comicDownsampleTarget({
        naturalWidth: image.naturalWidth,
        naturalHeight: image.naturalHeight,
        displayWidth: hasObservedDevicePixelSize
          ? observedDevicePixelSize.width * normalizedQualityScale
          : measuredDisplayWidth,
        displayHeight: hasObservedDevicePixelSize
          ? observedDevicePixelSize.height * normalizedQualityScale
          : measuredDisplayHeight,
        devicePixelRatio: hasObservedDevicePixelSize ? 1 : (window.devicePixelRatio || 1),
        fitMode: imageFit,
      });
      if (!target) {
        releaseCanvas();
        if (!disposed && currentGeneration === generation) {
          setQualityReady(false);
          setQualitySettled(true);
        }
        return;
      }

      let rejectResize = null;
      let resizeSettled = false;
      const cancelToken = new Promise((_resolve, reject) => {
        rejectResize = reject;
      });
      const cancelResize = () => {
        if (resizeSettled) return;
        resizeSettled = true;
        const error = new Error('Comic image resize canceled.');
        error.name = 'AbortError';
        rejectResize(error);
      };
      cancelActiveRender = cancelResize;

      try {
        const painted = await paintComicDownsample({ source: image, canvas, target, cancelToken });
        if (!disposed && currentGeneration === generation) {
          if (!painted) releaseCanvas();
          setQualityReady(painted);
          setQualitySettled(true);
        }
      } catch (error) {
        if (error?.name !== 'AbortError' && !disposed && currentGeneration === generation) {
          releaseCanvas();
          setQualityReady(false);
          setQualitySettled(true);
        }
      } finally {
        resizeSettled = true;
        if (cancelActiveRender === cancelResize) cancelActiveRender = null;
      }
    };
    const scheduleHighQualityRender = (delay = COMIC_HIGH_QUALITY_RENDER_DELAY_MS) => {
      if (disposed) return;
      generation += 1;
      const currentGeneration = generation;
      if (timerId !== null) window.clearTimeout(timerId);
      abortActiveRender();
      timerId = window.setTimeout(() => {
        timerId = null;
        void renderHighQualityImage(currentGeneration);
      }, Math.max(0, Number(delay) || 0));
    };

    if (!highQuality) {
      releaseCanvas();
      setQualityReady(false);
      return () => {
        disposed = true;
        generation += 1;
        qualityScheduleRef.current = null;
      };
    }

    qualityScheduleRef.current = scheduleHighQualityRender;
    const image = imageRef.current;
    if (image?.complete && image.naturalWidth > 0) scheduleHighQualityRender(0);
    let observer = null;
    let receivedInitialResize = false;
    const handleResize = entries => {
      const devicePixelBox = entries?.[0]?.devicePixelContentBoxSize;
      const devicePixelSize = devicePixelBox?.[0] || devicePixelBox;
      observedDevicePixelSize = devicePixelSize
        ? { width: devicePixelSize.inlineSize, height: devicePixelSize.blockSize }
        : null;
      scheduleHighQualityRender(receivedInitialResize ? COMIC_HIGH_QUALITY_RENDER_DELAY_MS : 0);
      receivedInitialResize = true;
    };
    const handleWindowResize = () => {
      observedDevicePixelSize = null;
      scheduleHighQualityRender();
    };
    if (typeof ResizeObserver === 'function') {
      observer = new ResizeObserver(handleResize);
      try {
        observer.observe(frame, { box: 'device-pixel-content-box' });
      } catch {
        observer.observe(frame);
      }
    }
    window.addEventListener('resize', handleWindowResize);

    return () => {
      disposed = true;
      generation += 1;
      if (timerId !== null) window.clearTimeout(timerId);
      abortActiveRender();
      observer?.disconnect?.();
      window.removeEventListener('resize', handleWindowResize);
      qualityScheduleRef.current = null;
    };
  }, [highQuality, imageFit, src]);

    useEffect(() => {
        const canvas = qualityCanvasRef.current;
        const releaseCanvas = () => {
            if (!canvas) return;
            if (canvas.width !== 1) canvas.width = 1;
            if (canvas.height !== 1) canvas.height = 1;
        };
        setQualityReady(false);
        setQualitySettled(!highQuality);
        releaseCanvas();
        return releaseCanvas;
    }, [highQuality, src]);

  return (
    <div
      key={page.name}
      ref={frameRef}
      data-page-index={index}
      data-high-quality-render={highQuality ? 'true' : undefined}
      data-high-quality-ready={qualityReady ? 'true' : undefined}
      data-high-quality-settled={qualitySettled ? 'true' : undefined}
      className={`viewer-comic-page-frame view-${viewMode}`}
      style={frameStyle}
    >
      {renderAmbientCanvas && (
        <span className="viewer-ambient-clip" aria-hidden="true">
          <canvas ref={ambientCanvasRef} className="viewer-ambient-canvas" />
        </span>
      )}
      <img
        ref={imageRef}
        className={imageClassName}
        crossOrigin={src.startsWith('bookmanager-comic:') ? 'anonymous' : undefined}
        src={src || undefined}
        alt={page.basename}
        draggable={false}
        style={imageStyle}
        onLoad={event => {
          paintAmbient(event.currentTarget);
          onImageLoad(event);
          qualityScheduleRef.current?.(0);
        }}
        onDragStart={event => event.preventDefault()}
        onError={event => {
          setQualityReady(false);
          onImageError?.(event);
        }}
      />
      <canvas
        ref={qualityCanvasRef}
        className="viewer-comic-quality-canvas"
        aria-hidden="true"
        style={{ objectFit: imageFit, objectPosition: imagePosition }}
      />
    </div>
  );
}

function ComicFlipBookAmbientPage({ src: requestedSource, frameStyle }) {
  const retainedSource = useRef('');
  retainedSource.current = retainComicImageSource(retainedSource.current, requestedSource || '');
  const src = useComicPageRequest(retainedSource.current);
  const imageRef = useRef(null);
  const ambientCanvasRef = useRef(null);

    useEffect(() => {
        const image = imageRef.current;
        const canvas = ambientCanvasRef.current;
        return () => {
            image?.removeAttribute('src');
            if (canvas) canvas.width = canvas.height = 1;
            retainedSource.current = '';
        };
    }, []);

  const paintAmbient = useCallback(image => {
    return paintAmbientCanvasFromSource(ambientCanvasRef.current, image);
  }, []);

  useEffect(() => {
    const image = imageRef.current;
    if (image?.complete && image.naturalWidth > 0) {
      paintAmbient(image);
    }
  }, [paintAmbient, src]);

  return (
    <div className="viewer-flipbook-ambient-frame" style={frameStyle}>
      <canvas ref={ambientCanvasRef} className="viewer-ambient-canvas viewer-flipbook-ambient-canvas" />
      <img
        ref={imageRef}
        className="viewer-flipbook-ambient-source"
        src={src}
        alt=""
        draggable={false}
        onLoad={event => paintAmbient(event.currentTarget)}
      />
    </div>
  );
}

function ReaderRangeSetting({ label, value, min, max, step = 1, unit = '', onChange }) {
  const numericValue = clampNumber(value, min, max, min);
  return (
    <label className="viewer-range-setting">
      <span>{label}</span>
      <strong>{numericValue}{unit}</strong>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={numericValue}
        onChange={event => onChange(Number(event.target.value))}
      />
    </label>
  );
}

function ReaderSegmentedSetting({ label, value, options, onChange, disabled = false }) {
  const shouldWrap = options.length > 4;
    const hasIcons = options.some(option => option.iconSrc || option.icon);
  return (
    <div className="viewer-setting-field">
      <span>{label}</span>
      <div
        className={`viewer-segmented-buttons ${shouldWrap ? 'is-wrapped' : ''} ${hasIcons ? 'has-option-icons' : ''}`.trim()}
        role="radiogroup"
        aria-label={label}
        style={{ '--viewer-segment-count': options.length }}
      >
        {options.map(option => (
          <button
            key={option.id}
            type="button"
            role="radio"
            aria-checked={value === option.id}
            disabled={disabled}
            className={value === option.id ? 'is-selected' : ''}
            onClick={() => onChange(option.id)}
          >
            {option.iconSrc && (
                <img
                    className="viewer-tool-icon-image"
                    src={option.iconSrc}
                    alt=""
                    aria-hidden="true"
                    style={option.rotate ? { transform: `rotate(${option.rotate}deg)` } : undefined}
                />
            )}
            {option.icon && <FaIcon name={option.icon} size={16} />}
            <span>{viewerText(option.labelKey, option.label)}</span>
          </button>
        ))}
      </div>
    </div>
  );
}

function ReaderPaperPreview({ paper }) {
    if (!paper.width || !paper.height) {
        return (
            <span className="viewer-paper-preview is-screen" aria-hidden="true">
                <FaIcon name="desktop" size={24} />
            </span>
        );
    }
    const height = 40;
    const width = height * paper.width / paper.height;
    return (
        <svg className="viewer-paper-preview" viewBox="0 0 48 48" aria-hidden="true" focusable="false">
            <rect className="viewer-paper-preview-sheet" x={(48 - width) / 2} y={4} width={width} height={height} rx={1} />
        </svg>
    );
}

function ReaderSettingsPanel({
  open,
  sessionType,
  settings,
  fontGroups,
  backgroundSettings,
  onBackgroundChange,
  onChange,
  onReset,
  onClose,
    viewMode,
    flowMode,
    effectiveFlowMode = flowMode,
    spreadCoverFirst,
    readingDirection,
    slideNavOpen,
    slideNavAvailable,
    onViewModeChange,
    onFlowModeChange,
    onSpreadCoverFirstChange,
    onReadingDirectionChange,
    onSlideNavChange,
    scrollSettings,
    onScrollSettingsChange,
    autoScrolling,
    onToggleAutoScroll,
    scrollControlsDisabled,
    autoScrollDisabled,
    epubOriginalAvailable,
}) {
  const theme = THEMES.find(item => item.id === settings.theme) || THEMES[0];
  const fontOptions = fontOptionsFromGroups(fontGroups, sessionType);
  const showReaderSettings = sessionType === 'epub' || sessionType === 'text';
    const originalStyle = sessionType === 'epub' && settings.epubStyle === 'original';
  const showComicSettings = sessionType === 'comic';
  const showPdfSettings = sessionType === 'pdf';
  const showBackgroundSettings = sessionType === 'comic' || sessionType === 'pdf' || sessionType === 'epub' || sessionType === 'text';
  return (
    <aside className={`viewer-settings-panel ${open ? 'is-open' : ''}`} aria-hidden={!open} inert={open ? undefined : ''}>
      <div className="viewer-settings-header">
        <h2>{showBackgroundSettings ? viewerText('viewer.settings.viewer', '뷰어 설정') : viewerText('viewer.settings.reading', '읽기 설정')}</h2>
        <button
          type="button"
          onClick={onClose}
          aria-label={viewerText('viewer.common.close', '닫기')}
          title={viewerText('viewer.common.close', '닫기')}
        >
          <FaIcon name="xmark" />
        </button>
      </div>
        {showBackgroundSettings && (
            <section className="viewer-settings-section viewer-common-view-settings">
                <h3>{viewerText('viewer.settings.common_view', '기본 보기')}</h3>
                {viewMode && (
                    <ReaderSegmentedSetting
                        label={viewerText('viewer.settings.page_fit', '페이지 맞춤')}
                        value={viewMode}
                        options={VIEW_MODES}
                        onChange={onViewModeChange}
                    />
                )}
                {flowMode && (
                    <ReaderSegmentedSetting
                        label={viewerText('viewer.settings.view_mode', '보기 모드')}
                        value={flowMode}
                        options={FLOW_MODES}
                        onChange={onFlowModeChange}
                    />
                )}
                {showComicSettings && (flowMode === 'auto' || effectiveFlowMode === 'spread') && (
                    <ReaderSegmentedSetting
                        label={viewerText('viewer.settings.cover_display', '커버 표시')}
                        value={spreadCoverFirst ? 'single' : 'spread'}
                        options={COVER_DISPLAY_OPTIONS}
                        onChange={value => onSpreadCoverFirstChange(value === 'single')}
                    />
                )}
                {showReaderSettings && (
                    <div className="viewer-setting-field viewer-paper-size-setting">
                        <span>{viewerText('viewer.settings.paper_size', '용지 판형')}</span>
                        <ViewerDropdown
                            title={viewerText('viewer.settings.paper_size', '용지 판형')}
                            value={settings.paperSize}
                            options={READER_PAPER_SIZES}
                            renderOptionIcon={paper => <ReaderPaperPreview paper={paper} />}
                            onChange={paperSize => onChange({ paperSize })}
                        />
                        <p className="viewer-setting-description">
                            {viewerText('viewer.settings.paper_size_help', '페이지 보기에서 선택한 책의 비율을 유지하며 창 안에 맞춥니다. 스크롤 보기에는 적용하지 않습니다.')}
                        </p>
                    </div>
                )}
                {effectiveFlowMode === 'scroll' && (
                    <ViewerScrollOptions
                        settings={scrollSettings}
                        onChange={onScrollSettingsChange}
                        autoScrolling={autoScrolling}
                        onToggleAutoScroll={onToggleAutoScroll}
                        disabled={scrollControlsDisabled}
                        autoScrollDisabled={autoScrollDisabled}
                    />
                )}
                {showComicSettings && (
                    <ReaderSegmentedSetting
                        label={viewerText('viewer.toolbar.reading_direction_group', '읽기방향')}
                        value={readingDirection}
                        options={READING_DIRECTION_OPTIONS}
                        onChange={onReadingDirectionChange}
                    />
                )}
                <ReaderSegmentedSetting
                    label={viewerText('viewer.toolbar.slide_nav_group', '슬라이드 탐색 바')}
                    value={slideNavOpen ? 'show' : 'hide'}
                    options={SLIDE_NAV_OPTIONS}
                    disabled={!slideNavAvailable}
                    onChange={value => onSlideNavChange(value === 'show')}
                />
            </section>
        )}
      {showBackgroundSettings && (
        <section className="viewer-settings-section">
          <h3>{viewerText('viewer.settings.background', '배경')}</h3>
          <div className="viewer-background-mode" role="group" aria-label={viewerText('viewer.settings.background_mode', '배경 모드')}>
            <button
              type="button"
              className={backgroundSettings.mode === 'solid' ? 'is-selected' : ''}
              onClick={() => onBackgroundChange({ mode: 'solid' })}
            >
              {viewerText('viewer.settings.solid', '단색')}
            </button>
            <button
              type="button"
              className={backgroundSettings.mode === 'immersive' ? 'is-selected' : ''}
              onClick={() => onBackgroundChange({ mode: 'immersive' })}
            >
              {viewerText('viewer.settings.immersive', '몰입형')}
            </button>
          </div>
          {backgroundSettings.mode === 'solid' && (
            <div className="viewer-background-swatches" aria-label={viewerText('viewer.settings.background_color', '배경색')}>
              {VIEWER_BACKGROUND_COLORS.map(item => (
                <button
                  key={item.id}
                  type="button"
                  className={backgroundSettings.color === item.color ? 'is-selected' : ''}
                  style={{ backgroundColor: item.color }}
                  title={viewerText(item.labelKey, item.label)}
                  aria-label={viewerText(item.labelKey, item.label)}
                  onClick={() => onBackgroundChange({ color: item.color })}
                />
              ))}
            </div>
          )}
        </section>
      )}
      {showComicSettings && (
        <section className="viewer-settings-section">
          <h3>{viewerText('viewer.settings.display', '표시')}</h3>
          <ReaderSegmentedSetting
            label={viewerText('viewer.settings.arrow_key_mode', '좌/우 방향키')}
            value={settings.arrowKeyMode}
            options={ARROW_KEY_MODE_OPTIONS}
            onChange={arrowKeyMode => onChange({ arrowKeyMode })}
          />
          <ReaderSegmentedSetting
            label={viewerText('viewer.settings.page_effect', '넘김효과')}
            value={settings.pageEffect}
            options={PAGE_EFFECT_OPTIONS}
            onChange={pageEffect => onChange({ pageEffect })}
          />
          <button type="button" className="viewer-settings-reset" onClick={onReset}>{viewerText('viewer.settings.reset', '초기화')}</button>
        </section>
      )}
      {showPdfSettings && (
        <section className="viewer-settings-section">
          <h3>{viewerText('viewer.settings.display', '표시')}</h3>
          <div className="viewer-setting-field">
            <span>{viewerText('viewer.settings.theme', '테마')}</span>
            <div className="viewer-theme-swatches" aria-label={viewerText('viewer.settings.theme', '테마')}>
              {THEMES.map(item => (
                <button
                  key={item.id}
                  type="button"
                  className={settings.theme === item.id && backgroundSettings.mode === 'solid' && backgroundSettings.color === item.bg ? 'is-selected' : ''}
                  style={{ '--viewer-theme-bg': item.bg, '--viewer-theme-fg': item.fg }}
                  title={viewerText(`viewer.theme.${item.id}`, item.label)}
                  aria-label={viewerText(`viewer.theme.${item.id}`, item.label)}
                  onClick={() => {
                    onChange({ theme: item.id });
                    onBackgroundChange({ mode: 'solid', color: item.bg });
                  }}
                >
                  <span>{viewerText(`viewer.theme.${item.id}`, item.label)}</span>
                </button>
              ))}
            </div>
          </div>
          <div className="viewer-theme-preview" style={{ background: theme.bg, color: theme.fg }}>
            {viewerText('viewer.settings.preview', 'Aa 가나다')}
          </div>
          <ReaderSegmentedSetting
            label={viewerText('viewer.settings.page_effect', '넘김효과')}
            value={settings.pageEffect}
            options={PAGE_EFFECT_OPTIONS}
            onChange={pageEffect => onChange({ pageEffect })}
          />
        </section>
      )}
      {showReaderSettings && (
        <>
            {sessionType === 'epub' && (
                <section className="viewer-settings-section viewer-epub-style-settings">
                    <ReaderSegmentedSetting
                        label={viewerText('viewer.settings.epub_style', 'EPUB 표시 방식')}
                        value={settings.epubStyle}
                        options={EPUB_STYLE_OPTIONS}
                        disabled={!epubOriginalAvailable}
                        onChange={epubStyle => onChange({ epubStyle })}
                    />
                    <p className="viewer-setting-description">
                        {settings.epubStyle === 'original'
                            ? viewerText('viewer.settings.epub_style_original_help', '책의 글꼴과 배치를 유지하며 테마와 바깥 여백을 조절할 수 있습니다. 원본 테마를 선택하면 책의 색상을 사용합니다.')
                            : viewerText('viewer.settings.epub_style_optimized_help', '본문을 읽기 편하게 정리하고 원하는 글꼴과 여백으로 조절합니다.')}
                    </p>
                </section>
            )}
            <section className="viewer-settings-section viewer-reader-effect-settings">
                <ReaderSegmentedSetting
                    label={viewerText('viewer.settings.page_effect', '넘김효과')}
                    value={settings.pageEffect}
                    options={PAGE_EFFECT_OPTIONS}
                    onChange={pageEffect => onChange({ pageEffect })}
                />
            </section>
            {originalStyle ? (
                <fieldset className="viewer-settings-section viewer-reader-settings-group viewer-original-appearance-settings">
                    <legend>{viewerText('viewer.settings.read', '읽기')}</legend>
                    <div className="viewer-setting-field">
                        <span>{viewerText('viewer.settings.theme', '테마')}</span>
                        <div className="viewer-theme-swatches" aria-label={viewerText('viewer.settings.theme', '테마')}>
                            {[{ id: 'original', label: '원본', bg: '#ffffff', fg: '#222222' }, ...THEMES].map(item => (
                                <button
                                    key={item.id}
                                    type="button"
                                    className={settings.epubOriginalTheme === item.id ? 'is-selected' : ''}
                                    style={{ '--viewer-theme-bg': item.bg, '--viewer-theme-fg': item.fg }}
                                    title={viewerText(`viewer.theme.${item.id}`, item.label)}
                                    aria-label={viewerText(`viewer.theme.${item.id}`, item.label)}
                                    aria-pressed={settings.epubOriginalTheme === item.id}
                                    onClick={() => onChange({ epubOriginalTheme: item.id })}
                                ><span>{viewerText(`viewer.theme.${item.id}`, item.label)}</span></button>
                            ))}
                        </div>
                    </div>
                    <ReaderRangeSetting
                        label={viewerText('viewer.settings.padding_y', '상/하 여백')}
                        value={settings.epubOriginalVerticalPadding}
                        min={0}
                        max={80}
                        unit="px"
                        onChange={epubOriginalVerticalPadding => onChange({ epubOriginalVerticalPadding })}
                    />
                    <ReaderRangeSetting
                        label={viewerText('viewer.settings.padding_x', '좌/우 여백')}
                        value={settings.epubOriginalHorizontalPadding}
                        min={0}
                        max={80}
                        unit="px"
                        onChange={epubOriginalHorizontalPadding => onChange({ epubOriginalHorizontalPadding })}
                    />
                </fieldset>
            ) : (
            <fieldset className="viewer-settings-section viewer-reader-settings-group">
                <legend>{viewerText('viewer.settings.read', '읽기')}</legend>
          <div className="viewer-setting-field">
            <span>{viewerText('viewer.settings.theme', '테마')}</span>
            <div className="viewer-theme-swatches" aria-label={viewerText('viewer.settings.theme', '테마')}>
              {THEMES.map(item => (
                <button
                  key={item.id}
                  type="button"
                  className={settings.theme === item.id ? 'is-selected' : ''}
                  style={{ '--viewer-theme-bg': item.bg, '--viewer-theme-fg': item.fg }}
                  title={viewerText(`viewer.theme.${item.id}`, item.label)}
                  aria-label={viewerText(`viewer.theme.${item.id}`, item.label)}
                  onClick={() => onChange({ theme: item.id })}
                >
                  <span>{viewerText(`viewer.theme.${item.id}`, item.label)}</span>
                </button>
              ))}
            </div>
          </div>
          <div className="viewer-theme-preview" style={{ background: theme.bg, color: theme.fg }}>
            {viewerText('viewer.settings.preview', 'Aa 가나다')}
          </div>
          <label>
            <span>{viewerText('viewer.settings.font', '글꼴')}</span>
            <ViewerDropdown
              value={settings.fontFamily}
              options={fontOptions}
              onChange={fontFamily => onChange({ fontFamily })}
            />
          </label>
          <ReaderRangeSetting
            label={viewerText('viewer.settings.font_scale', '글자 배율')}
            value={settings.fontScale}
            min={READER_FONT_SCALE_MIN}
            max={READER_FONT_SCALE_MAX}
            step={5}
            unit="%"
            onChange={fontScale => onChange({ fontScale })}
          />
          <ReaderRangeSetting
            label={viewerText('viewer.settings.line_height', '줄간격')}
            value={settings.lineHeightPercent}
            min={0}
            max={200}
            unit="%"
            onChange={lineHeightPercent => onChange({ lineHeightPercent })}
          />
          <ReaderRangeSetting
            label={viewerText('viewer.settings.letter_spacing', '글씨 간격')}
            value={settings.letterSpacing}
            min={0}
            max={20}
            unit="px"
            onChange={letterSpacing => onChange({ letterSpacing })}
          />
          <ReaderRangeSetting
            label={viewerText('viewer.settings.padding_y', '상/하 여백')}
            value={settings.verticalPadding}
            min={0}
            max={80}
            unit="px"
            onChange={verticalPadding => onChange({ verticalPadding })}
          />
          <ReaderRangeSetting
            label={viewerText('viewer.settings.padding_x', '좌/우 여백')}
            value={settings.horizontalPadding}
            min={0}
            max={80}
            unit="px"
            onChange={horizontalPadding => onChange({ horizontalPadding })}
          />
          <ReaderRangeSetting
            label={viewerText('viewer.settings.paragraph_spacing', '문단 간격')}
            value={settings.paragraphSpacing}
            min={0}
            max={120}
            unit="px"
            onChange={paragraphSpacing => onChange({ paragraphSpacing })}
          />
          <ReaderSegmentedSetting
            label={viewerText('viewer.settings.text_align', '글 정렬')}
            value={settings.textAlign}
            options={TEXT_ALIGN_OPTIONS}
            onChange={textAlign => onChange({ textAlign })}
          />
          <ReaderSegmentedSetting
            label={viewerText('viewer.settings.text_direction', '텍스트 방향')}
            value={settings.textDirection}
            options={TEXT_DIRECTION_OPTIONS}
            onChange={textDirection => onChange({ textDirection })}
          />
          <ReaderSegmentedSetting
            label={viewerText('viewer.settings.hide_header', '머릿글 숨기기')}
            value={settings.showHeader ? 'show' : 'hide'}
            options={VISIBILITY_OPTIONS}
            onChange={value => onChange({ showHeader: value === 'show' })}
          />
          <ReaderSegmentedSetting
            label={viewerText('viewer.settings.hide_footer', '바닥글 숨기기')}
            value={settings.showFooter ? 'show' : 'hide'}
            options={VISIBILITY_OPTIONS}
            onChange={value => onChange({ showFooter: value === 'show' })}
          />
          <ReaderSegmentedSetting
            label={viewerText('viewer.settings.wrap', '줄바꿈')}
            value={settings.wrapMode}
            options={WRAP_OPTIONS}
            onChange={wrapMode => onChange({ wrapMode })}
          />
            </fieldset>
            )}
            <button type="button" className="viewer-settings-reset" onClick={onReset}>{viewerText('viewer.settings.reset', '초기화')}</button>
        </>
      )}
    </aside>
  );
}

function ViewerApp() {
    const reducedMotion = useReducedMotion();
  const [session, setSession] = useState(null);
    const readingLibraryPathsRef = useRef(null);
    const readingLibraryConfigReadyRef = useRef(null);
    const [readiveResumePending, setReadiveResumePending] = useState(null);
    const [readiveResumeReady, setReadiveResumeReady] = useState(false);
  const [pages, setPages] = useState([]);
  const [pageIndex, setPageIndex] = useState(0);
  const [selectedPageIndex, setSelectedPageIndex] = useState(0);
  const [pageData, setPageData] = useState({});
  const [pageErrors, setPageErrors] = useState({});
  const [pageRatios, setPageRatios] = useState({});
  const [pageSizes, setPageSizes] = useState({});
  const [pdfDocument, setPdfDocument] = useState(null);
  const [pdfPageCount, setPdfPageCount] = useState(0);
    const [pdfPageRatioState, setPdfPageRatioState] = useState({ document: null, ratios: {} });
    const pdfPageRatios = useMemo(() => pdfPageRatioState.document === pdfDocument
        ? pdfPageRatioState.ratios : {}, [pdfDocument, pdfPageRatioState]);
  const [textContent, setTextContent] = useState('');
  const [epubChapters, setEpubChapters] = useState([]);
  const [epubToc, setEpubToc] = useState([]);
  const [epubMetadata, setEpubMetadata] = useState({});
  const [epubStylesheet, setEpubStylesheet] = useState('');
    const [epubAudioSettings, setEpubAudioSettings] = useState(() => {
        const saved = readJson('bookmanager-epub-audio', {});
        return { autoplay: saved.autoplay !== false, volume: clamp(Number.isFinite(saved.volume) ? saved.volume : 0.8, 0, 1), muted: saved.muted === true };
    });
    const [epubTtsActive, setEpubTtsActive] = useState(false);
    const [readingTtsPlaying, setReadingTtsPlaying] = useState(false);
    const [epubOriginalLayoutState, setEpubOriginalLayoutState] = useState({ key: '', layouts: {} });
    const [epubOpeningState, setEpubOpeningState] = useState(null);
    const pendingEpubJumpRef = useRef(null);
    const pendingEpubSearchRef = useRef(null);
    const epubPositionPendingRef = useRef(null);
    const epubStablePositionRef = useRef(null);
    const epubOriginalScrollRestoreRef = useRef({ cancel: null, position: null, generation: 0 });
  const [measuredEpubPagination, setMeasuredEpubPagination] = useState(null);
  const [pdfToc, setPdfToc] = useState([]);
    const [selectedFlowMode, setSelectedFlowMode] = useState('single');
    const [webtoonDecision, setWebtoonDecision] = useState(null);
    const webtoonDetectionRef = useRef(null);
    const textLayoutPositionRef = useRef(null);
    const previousFlowPositionRef = useRef(null);
    const [scrollSettings, setScrollSettings] = useState(() => normalizeScrollSettings());
    const [ttsMenuOpen, setTtsMenuOpen] = useState(false);
    const [ttsRequested, setTtsRequested] = useState(false);
  const [viewMode, setViewMode] = useState('fit');
  const [zoom, setZoom] = useState(100);
  const zoomStep = session?.type === 'comic' ? COMIC_ZOOM_STEP : ZOOM_STEP;
  const [readingDirection, setReadingDirection] = useState('ltr');
  const [spreadCoverFirst, setSpreadCoverFirst] = useState(true);
  const [readerSettings, setReaderSettings] = useState(normalizeReaderSettings());
  const [viewerBackground, setViewerBackground] = useState(normalizeViewerBackgroundSettings());
  const [pageTurn, setPageTurn] = useState(EMPTY_PAGE_TURN);
  const [absolutePageJumpSequence, setAbsolutePageJumpSequence] = useState(0);
  const [bookmarks, setBookmarks] = useState([]);
  const [bookmarkMenuOpen, setBookmarkMenuOpen] = useState(false);
  const [bookmarkEditorOpen, setBookmarkEditorOpen] = useState(false);
  const [comicSinglePageNames, setComicSinglePageNames] = useState([]);
  const [highlights, setHighlights] = useState([]);
  const [selectionMenu, setSelectionMenu] = useState(null);
    const selectionToolbarRef = useRef(null);
    const [selectionToolbarSize, setSelectionToolbarSize] = useState({ width: 300, height: 129 });
    const selectionToolbarLayout = selectionMenu?.kind === 'text-selection'
        ? selectionToolbarPosition({ x: selectionMenu.anchorX, y: selectionMenu.anchorY }, selectionToolbarSize)
        : null;
    const [selectionSubmenu, setSelectionSubmenu] = useState(null);
  const [selectionTtsLoading, setSelectionTtsLoading] = useState(false);
  const [navigationPanelOpen, setNavigationPanelOpen] = useState(false);
  const [navigationTab, setNavigationTab] = useState('toc');
  const [bookSearchQuery, setBookSearchQuery] = useState('');
  const [bookSearchResults, setBookSearchResults] = useState([]);
  const [bookSearchLoading, setBookSearchLoading] = useState(false);
  const [activeSearch, setActiveSearch] = useState(null);
  const [imageLightbox, setImageLightbox] = useState(null);
  const [lookupPanel, setLookupPanel] = useState(null);
  const [helpOpen, setHelpOpen] = useState(false);
  const [viewerToast, setViewerToast] = useState(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [isFullscreen, setIsFullscreen] = useState(false);
  const [viewerLanguage, setViewerLanguage] = useState(getCurrentLanguage());
    const [windowTheme, setWindowTheme] = useState(null);
    useAppearanceRoot(windowTheme, viewerLanguage);
  const [slideNavOpen, setSlideNavOpen] = useState(true);
  const [toolbarPinnedOpen, setToolbarPinnedOpen] = useState(true);
  const [toolbarPeekOpen, setToolbarPeekOpen] = useState(false);
  const [fontGroups, setFontGroups] = useState(() => normalizeFontGroups(DEFAULT_FONT_GROUPS));
  const [scrollPercent, setScrollPercent] = useState(0);
  const [readerViewport, setReaderViewport] = useState({ width: 900, height: 700 });
    const flowMode = resolveViewerFlowMode(selectedFlowMode, readerViewport,
        session?.type === 'comic' && webtoonDecision?.sessionId === session.id && webtoonDecision.decision === 'scroll');
  const [readerPageFitScale, setReaderPageFitScale] = useState(READER_PAGE_FIT_SCALE_DEFAULT);
  const [toolbarHeight, setToolbarHeight] = useState(42);
  const [loading, setLoading] = useState(false);
  const [initialRenderLoading, setInitialRenderLoading] = useState(true);
  const [initialRenderSequence, setInitialRenderSequence] = useState(0);
    const [showInitialRenderRefresh, setShowInitialRenderRefresh] = useState(false);
  const [viewerSessionResolved, setViewerSessionResolved] = useState(false);
  const [adjacentLoading, setAdjacentLoading] = useState(false);
  const [error, setError] = useState('');
    const flushReadingActivity = useReadingActivity({
        session,
        ready: Boolean(session) && session.type !== 'audio' && !loading && !initialRenderLoading && !error,
        playing: readingTtsPlaying,
    });
  const toolbarRef = useRef(null);
  const scrollRef = useRef(null);
  const readerMeasureRef = useRef(null);
  const pageIndexRef = useRef(0);
  const visibleReaderIndexRef = useRef(0);
  const loadingPagesRef = useRef(new Set());
  const loadSequenceRef = useRef(0);
  const adjacentLoadingRef = useRef(false);
  const documentAbortRef = useRef(null);
  const pdfDocumentRef = useRef(null);
  const pdfLoadingTaskRef = useRef(null);
  const pdfPendingScrollRef = useRef(null);
  const pageTurnTimerRef = useRef(null);
  const pageTurnCompletionRef = useRef(null);
  const pageTurnPendingRef = useRef(false);
  const pageTurnSequenceRef = useRef(0);
  const bookPageTurnTargetRef = useRef(null);
    const bookPageDragActiveRef = useRef(false);
  const toolbarPeekTimerRef = useRef(null);
  const lastPageHintRef = useRef('');
  const loadComicPageRef = useRef(null);
  const navigationSearchInputRef = useRef(null);
  const dragPanRef = useRef({
    active: false,
    pointerId: null,
    startX: 0,
    startY: 0,
    scrollLeft: 0,
    scrollTop: 0,
  });
  const swipeGestureRef = useRef(null);
  const wheelButtonStateRef = useRef(0);
  const suppressContextMenuRef = useRef(false);
  const scrollZoomAnchorSequenceRef = useRef(0);
    const scrollZoomAnchorCleanupRef = useRef(null);
    const scrollZoomAnchorApplyRef = useRef(null);
    const zoomValueRef = useRef(zoom);
  const scrollRestoreTokenRef = useRef(0);
    const comicScrollRestoreRef = useRef(null);
  const textSelectionPointerRef = useRef(null);
  const selectionTtsRunRef = useRef(0);
    const ttsPlaybackRef = useRef(null);
    const autoScrollUpdateTimeRef = useRef(0);
    const autoScrollPersistTimeRef = useRef(0);
    const autoScrollLocalSaveTimeRef = useRef(0);
    const previousAutoScrollingRef = useRef(false);
    const persistCurrentPositionRef = useRef(null);
    const {
        autoScrolling,
        toggleAutoScroll,
        stopAutoScroll,
        scrollByKeyboard,
        handleScrollWheel,
        cancelMotion,
    } = useViewerScroll({
        scrollRef,
        enabled: flowMode === 'scroll' && Boolean(session) && session.type !== 'audio'
            && !loading && !initialRenderLoading && !error,
        settings: scrollSettings,
        sessionKey: session?.id || session?.filePath || '',
        blocked: Boolean(ttsMenuOpen || helpOpen || bookmarkEditorOpen || bookmarkMenuOpen || imageLightbox || lookupPanel || selectionMenu || navigationPanelOpen),
    });
    const updateScrollSettings = useCallback(patch => {
        setScrollSettings(current => normalizeScrollSettings({ ...current, ...patch }));
    }, []);
    const handleToggleAutoScroll = useCallback(() => {
        if (!toggleAutoScroll()) return;
        selectionTtsRunRef.current += 1;
        setSelectionTtsLoading(false);
        ttsPlaybackRef.current?.stop();
    }, [toggleAutoScroll]);

  const restoreViewerFocus = useCallback(() => {
    window.requestAnimationFrame(() => {
      scrollRef.current?.focus?.({ preventScroll: true });
    });
  }, []);

  const clearToolbarPeekTimer = useCallback(() => {
    if (!toolbarPeekTimerRef.current) return;
    window.clearTimeout(toolbarPeekTimerRef.current);
    toolbarPeekTimerRef.current = null;
  }, []);

  const showToolbarPeek = useCallback(() => {
    if (toolbarPinnedOpen) return;
    clearToolbarPeekTimer();
    setToolbarPeekOpen(true);
  }, [clearToolbarPeekTimer, toolbarPinnedOpen]);

  const scheduleToolbarPeekClose = useCallback((delay = 900) => {
    if (toolbarPinnedOpen) return;
    clearToolbarPeekTimer();
    toolbarPeekTimerRef.current = window.setTimeout(() => {
      toolbarPeekTimerRef.current = null;
      setToolbarPeekOpen(false);
    }, delay);
  }, [clearToolbarPeekTimer, toolbarPinnedOpen]);

  const toggleToolbarPinned = useCallback(() => {
    clearToolbarPeekTimer();
    setToolbarPeekOpen(false);
    setToolbarPinnedOpen(current => !current);
    restoreViewerFocus();
  }, [clearToolbarPeekTimer, restoreViewerFocus]);

  useEffect(() => () => {
    clearToolbarPeekTimer();
  }, [clearToolbarPeekTimer]);

  const setPageIndexSynced = useCallback((nextIndex, options = {}) => {
    const normalizedIndex = Math.max(0, Number(nextIndex) || 0);
    const requestedSelectedPageIndex = Number(options.selectedPageIndex);
    const normalizedSelectedPageIndex = Number.isFinite(requestedSelectedPageIndex)
      ? Math.max(0, requestedSelectedPageIndex)
      : normalizedIndex;
    pageIndexRef.current = normalizedIndex;
    setPageIndex(normalizedIndex);
    setSelectedPageIndex(normalizedSelectedPageIndex);
  }, []);

  useEffect(() => {
    pageIndexRef.current = pageIndex;
  }, [pageIndex]);

  const isReaderDocument = session?.type === 'epub' || session?.type === 'text';
    const supportsViewControls = session?.type === 'comic' || session?.type === 'pdf'
        || (session?.type === 'epub' && (flowMode === 'scroll' || readerSettings.paperSize === 'screen'));
    const epubOriginalAvailable = session?.type === 'epub' && epubChapters.length > 0 && epubChapters.every(chapter => chapter.original?.html);
    const isOriginalEpub = Boolean(epubOriginalAvailable && readerSettings.epubStyle === 'original');
  const supportsNavigationPanel = session?.type === 'epub' || session?.type === 'pdf' || session?.type === 'text';
  const theme = THEMES.find(item => item.id === readerSettings.theme) || THEMES[0];
  const lineHeightPercent = readerSettings.lineHeightPercent;
  const lineHeight = 1 + (lineHeightPercent / 100);
  const readerFontScale = (Number(readerSettings.fontScale) || 100) / 100;
  const readerFontSize = READER_BASE_FONT_SIZE * readerFontScale * ((Number(zoom) || 100) / 100);
  const readerPageMetrics = useMemo(() => {
    const horizontalPadding = Number(readerSettings.horizontalPadding) || 0;
    const verticalPadding = Number(readerSettings.verticalPadding) || 0;
    const paragraphSpacing = Number(readerSettings.paragraphSpacing) || 0;
    const letterSpacing = Number(readerSettings.letterSpacing) || 0;
    const footerSpace = readerSettings.showFooter ? READER_FOOTER_SPACE : 0;
    const isVerticalText = readerSettings.textDirection === 'vertical';
    const pageOuterPadding = horizontalPadding * 2;
    const { width: pageFrameWidth, height: pageFrameHeight } = readerPageFrameSize({
        viewport: readerViewport,
        flowMode,
        paperSize: readerSettings.paperSize,
        widthFit: session?.type === 'epub' && viewMode === 'width',
        stagePadding: READER_STAGE_PADDING,
    });
    const pageWidth = Math.max(160, pageFrameWidth - pageOuterPadding);
    const charAdvance = (readerSettings.wrapMode === 'char'
      ? readerFontSize
      : readerFontSize * 0.62) + letterSpacing;
    const lineAdvance = readerFontSize * lineHeight;
    const availableHeight = Math.max(220, pageFrameHeight - (verticalPadding * 2) - footerSpace - READER_PAGE_BOTTOM_GUARD);
    const mixedImageMaxHeight = Math.max(140, Math.floor(availableHeight * READER_MIXED_IMAGE_HEIGHT_RATIO));
    const charsPerLine = isVerticalText
      ? Math.max(12, Math.floor(availableHeight / Math.max(6, charAdvance)))
      : Math.max(12, Math.floor(pageWidth / Math.max(6, charAdvance)));
    const linesPerPage = isVerticalText
      ? Math.max(8, Math.floor(pageWidth / Math.max(10, lineAdvance)))
      : Math.max(8, Math.floor(availableHeight / Math.max(10, lineAdvance)));
    const pageSafetyRatio = viewMode === 'height' ? 0.94 : 0.96;
    const renderFitScale = session?.type === 'epub' ? readerPageFitScale : 1;
    const safeLinesPerPage = Math.max(6, Math.floor(linesPerPage * pageSafetyRatio * renderFitScale));
    const maxCharRatio = (viewMode === 'height' ? 0.9 : 0.94) * renderFitScale;
    const widowLineTolerance = 0;
    return {
      charsPerLine,
      linesPerPage: safeLinesPerPage,
      maxChars: clamp(Math.floor(charsPerLine * safeLinesPerPage * maxCharRatio), 320, 2600),
      paragraphLineCost: paragraphSpacing / Math.max(10, lineAdvance),
      mediaLineCost: Math.max(4, Math.ceil(safeLinesPerPage * READER_MIXED_IMAGE_LINE_RATIO)),
      mixedImageMaxHeight,
      lineAdvance,
      pageWidth,
      pageFrameWidth,
      pageFrameHeight,
      fontSize: readerFontSize,
      widowLineTolerance,
      wrapMode: readerSettings.wrapMode,
    };
  }, [
    flowMode,
    lineHeight,
    readerFontSize,
    readerSettings.paperSize,
    readerSettings.horizontalPadding,
    readerSettings.letterSpacing,
    readerSettings.paragraphSpacing,
    readerSettings.showFooter,
    readerSettings.textDirection,
    readerSettings.verticalPadding,
    readerSettings.wrapMode,
    readerPageFitScale,
    readerViewport.height,
    readerViewport.width,
    session?.type,
    viewMode,
  ]);
    const epubOriginalScale = Math.max(0.1, (Number(zoom) || 100) / 100);
    const epubOriginalPageSize = useMemo(() => ({
        width: Math.max(120, Math.floor(readerPageMetrics.pageFrameWidth / epubOriginalScale)),
        height: Math.max(160, Math.floor(readerPageMetrics.pageFrameHeight / epubOriginalScale)),
    }), [epubOriginalScale, readerPageMetrics.pageFrameWidth, readerPageMetrics.pageFrameHeight]);
    const epubOriginalAppearance = useMemo(() => ({
        theme: THEMES.find(item => item.id === readerSettings.epubOriginalTheme) || null,
        verticalPadding: readerSettings.epubOriginalVerticalPadding,
        horizontalPadding: readerSettings.epubOriginalHorizontalPadding,
    }), [readerSettings.epubOriginalTheme, readerSettings.epubOriginalVerticalPadding, readerSettings.epubOriginalHorizontalPadding]);
    const epubOriginalLayoutKey = `${session?.id || ''}:${epubOriginalPageSize.width}:${epubOriginalPageSize.height}:${epubOriginalScale}:${epubOriginalAppearance.verticalPadding}:${epubOriginalAppearance.horizontalPadding}`;
    const epubOriginalLayouts = useMemo(() => epubOriginalLayoutState.key === epubOriginalLayoutKey
        ? epubOriginalLayoutState.layouts : {}, [epubOriginalLayoutState, epubOriginalLayoutKey]);
    const epubOriginalReady = flowMode === 'scroll' || epubChapters.every(chapter => epubOriginalLayouts[chapter.name]);
    const openingGroup = useMemo(() => isOriginalEpub && flowMode !== 'scroll' && epubOpeningState?.sessionId === session?.id
        ? epubOpeningChapters(epubChapters, epubOpeningState.state) : null, [epubChapters, epubOpeningState, flowMode, isOriginalEpub, session?.id]);
    const openingLayoutA = epubOriginalLayouts[openingGroup?.chapters[0]?.name];
    const openingLayoutB = epubOriginalLayouts[openingGroup?.chapters[1]?.name];
    const openingLayoutC = epubOriginalLayouts[openingGroup?.chapters[2]?.name];
    const openingPages = useMemo(() => {
        const layouts = [openingLayoutA, openingLayoutB, openingLayoutC];
        return buildEpubOpeningPages(openingGroup, Object.fromEntries((openingGroup?.chapters || []).map((chapter, index) => [chapter.name, layouts[index]])), flowMode === 'spread');
    }, [openingGroup, openingLayoutA, openingLayoutB, openingLayoutC, flowMode]);
    const readingOpeningPages = !epubOriginalReady && openingPages.length > 0;
    const deferEpubJump = useCallback((action, value) => {
        if (!readingOpeningPages) return false;
        pendingEpubJumpRef.current = { sessionId: session.id, action, value };
        return true;
    }, [readingOpeningPages, session]);
    useEffect(() => {
        if (isOriginalEpub && epubOriginalReady) setEpubOpeningState(null);
    }, [isOriginalEpub, epubOriginalReady]);
    const originalMeasurementGroups = useMemo(() => {
        const text = [];
        const other = [];
        if (isOriginalEpub && flowMode !== 'scroll' && epubChapters.length > 32) {
            for (const chapter of epubChapters) {
                if (!openingGroup?.chapters.includes(chapter) && canMeasureEpubTextTogether(chapter)) text.push(chapter);
                else other.push(chapter);
            }
        }
        return { text, other: text.length ? other : epubChapters };
    }, [epubChapters, isOriginalEpub, flowMode, openingGroup]);
    const textMeasurementDone = epubOriginalLayoutState.key === epubOriginalLayoutKey && epubOriginalLayoutState.textMeasured;
    const recordOriginalTextLayouts = useCallback(layouts => {
        setEpubOriginalLayoutState(current => ({
            key: epubOriginalLayoutKey,
            layouts: { ...(current.key === epubOriginalLayoutKey ? current.layouts : {}), ...layouts },
            textMeasured: true,
        }));
    }, [epubOriginalLayoutKey]);
    const recordOriginalLayout = useCallback((name, layout) => {
        setEpubOriginalLayoutState(current => {
            const layouts = current.key === epubOriginalLayoutKey ? current.layouts : {};
            if (layouts[name]) return current;
            return { key: epubOriginalLayoutKey, layouts: { ...layouts, [name]: layout },
                textMeasured: current.key === epubOriginalLayoutKey && current.textMeasured };
        });
    }, [epubOriginalLayoutKey]);
  const textPages = useMemo(() => paginateText(textContent, readerPageMetrics), [readerPageMetrics, textContent]);
    const textOffsets = useMemo(() => textPageOffsets(textPages), [textPages]);
  const textReaderItems = useMemo(() => textPages.map(text => ({ text })), [textPages]);
  const estimatedEpubPages = useMemo(() => (
    isOriginalEpub ? [] : epubChapters.flatMap((chapter, chapterIndex) => chapter.originalOnly ? [] : paginateReaderChapter({
      ...chapter,
      chapterIndex,
    }, {
      ...readerPageMetrics,
      titleLines: readerSettings.showHeader ? (viewMode === 'height' ? 2 : 1) : 0,
    }))
  ), [epubChapters, isOriginalEpub, readerPageMetrics, readerSettings.showHeader, viewMode]);
  const epubMeasurementBlocks = useMemo(
    () => readerMeasureBlocksFromPages(estimatedEpubPages),
    [estimatedEpubPages],
  );
  const epubMeasurementKey = useMemo(() => [
    session?.id || '',
    session?.filePath || '',
    estimatedEpubPages.length,
    epubMeasurementBlocks.length,
    flowMode,
    viewMode,
    zoom,
    readerViewport.width,
    readerViewport.height,
    readerSettings.fontFamily,
    readerSettings.paperSize,
    readerSettings.fontScale,
    readerSettings.horizontalPadding,
    readerSettings.letterSpacing,
    readerSettings.lineHeightPercent,
    readerSettings.paragraphSpacing,
    readerSettings.showFooter,
    readerSettings.showHeader,
    readerSettings.textAlign,
    readerSettings.textDirection,
    readerSettings.verticalPadding,
    readerSettings.wrapMode,
  ].join('|'), [
    estimatedEpubPages.length,
    epubMeasurementBlocks.length,
    flowMode,
    readerSettings.fontFamily,
    readerSettings.paperSize,
    readerSettings.fontScale,
    readerSettings.horizontalPadding,
    readerSettings.letterSpacing,
    readerSettings.lineHeightPercent,
    readerSettings.paragraphSpacing,
    readerSettings.showFooter,
    readerSettings.showHeader,
    readerSettings.textAlign,
    readerSettings.textDirection,
    readerSettings.verticalPadding,
    readerSettings.wrapMode,
    readerViewport.height,
    readerViewport.width,
    session?.filePath,
    session?.id,
    viewMode,
    zoom,
  ]);
  const epubMeasurementReady = measuredEpubPagination?.key === epubMeasurementKey
    && Array.isArray(measuredEpubPagination.pages)
    && measuredEpubPagination.pages.length > 0;
    const readyOriginalLayouts = epubOriginalReady ? epubOriginalLayouts : null;
    const originalEpubPages = useMemo(() => isOriginalEpub
        ? buildOriginalEpubPages(epubChapters, readyOriginalLayouts, { scroll: flowMode === 'scroll' })
        : [], [isOriginalEpub, epubChapters, readyOriginalLayouts, flowMode]);
    const epubPages = isOriginalEpub ? (readingOpeningPages ? openingPages : originalEpubPages) : epubMeasurementReady ? measuredEpubPagination.pages : estimatedEpubPages;
    const previousOpening = epubStablePositionRef.current;
    if (epubOriginalReady && isOriginalEpub && previousOpening?.openingLayoutKey === epubOriginalLayoutKey
        && previousOpening.flowMode === flowMode && previousOpening.position && previousOpening.pageIndex === pageIndex
        && !epubPositionPendingRef.current) {
        // Reconcile before rendering children so the first full spread never mounts at the temporary ordinal.
        const resolved = resolveEpubReadingPosition(epubPages, previousOpening.position);
        const target = flowMode === 'spread' ? Math.floor(resolved / 2) * 2 : resolved;
        if (pageIndex !== target) setPageIndex(target);
        if (selectedPageIndex !== resolved) setSelectedPageIndex(resolved);
    }
    const captureCurrentEpubPosition = useCallback(targetIndex => {
        const position = captureEpubReadingPosition(epubPages, targetIndex);
        if (!position || !isOriginalEpub || flowMode !== 'scroll') return position;
        const node = scrollRef.current;
        const chapterNode = node?.querySelector(`[data-reader-index="${targetIndex}"]`);
        if (!chapterNode) return position;
        const bounds = chapterNode.getBoundingClientRect();
        return {
            ...position,
            chapterProgress: clamp((node.getBoundingClientRect().top - bounds.top) / Math.max(1, bounds.height), 0, 1),
            textQuote: '',
        };
    }, [epubPages, flowMode, isOriginalEpub]);
    const readerHighlights = useMemo(() => session?.type === 'epub' ? highlights.map(highlight => highlight.epubPosition
        ? { ...highlight, pageIndex: resolveEpubReadingPosition(epubPages, highlight.epubPosition) } : highlight) : highlights, [epubPages, highlights, session?.type]);
    const epubLayoutReady = isOriginalEpub ? epubOriginalReady || readingOpeningPages : flowMode === 'scroll' || epubMeasurementBlocks.length === 0 || epubMeasurementReady;
  const epubPageIndexByTarget = useMemo(() => {
    const pageIndexByTarget = new Map();
    epubPages.forEach((page, index) => {
      const entryName = page.name || '';
      const entryKey = epubTargetKey(entryName, '');
      if (entryKey && !pageIndexByTarget.has(entryKey)) pageIndexByTarget.set(entryKey, index);
      (page.anchors || []).forEach(anchor => pageIndexByTarget.set(epubTargetKey(entryName, anchor), index));
      (page.blocks || []).forEach(block => {
        (block.anchors || []).forEach(anchor => {
          const key = epubTargetKey(entryName, anchor);
          if (key && !pageIndexByTarget.has(key)) pageIndexByTarget.set(key, index);
        });
      });
    });
    return pageIndexByTarget;
  }, [epubPages]);
  const flowItems = session?.type === 'comic'
    ? pages
    : session?.type === 'epub'
      ? epubPages
      : session?.type === 'text'
        ? textReaderItems
        : [];
  const pageCount = session?.type === 'pdf' ? pdfPageCount : flowItems.length;
  const pageCountReadyForNavigation = pageCount > 0 && !(
    session?.type === 'epub' && !epubLayoutReady
  );
    const epubAudioMapping = useMemo(() => mapEpubAudioTracks(epubChapters, epubPages), [epubChapters, epubPages]);
    const epubAudioPlaylist = useEpubAudioContext({
        rootRef: scrollRef,
        mapping: epubAudioMapping,
        enabled: session?.type === 'epub' && !loading && !initialRenderLoading && !error && epubLayoutReady,
        sessionKey: session?.id || '',
        flowMode,
        pageIndex,
    });
    const epubAudioPlayer = useEpubAudioPlayback({
        playlist: epubAudioPlaylist,
        pageKey: flowMode === 'scroll' ? 'scroll' : `${flowMode}:${pageIndex}`,
        sessionKey: session?.id || '',
        enabled: session?.type === 'epub' && !loading && !epubTtsActive && !selectionTtsLoading,
        autoplay: epubAudioSettings.autoplay,
        volume: epubAudioSettings.volume,
        muted: epubAudioSettings.muted,
        pauseScope: 'session',
    });
    const updateEpubAudioSettings = useCallback(patch => {
        setEpubAudioSettings(current => {
            const next = { ...current, ...patch };
            saveJson('bookmanager-epub-audio', next);
            return next;
        });
    }, []);
    const requestEpubAudio = trackId => {
        if (epubAudioPlayer.currentTrack?.id === trackId && ['playing', 'loading'].includes(epubAudioPlayer.status)) epubAudioPlayer.pause();
        else epubAudioPlayer.playTrack(trackId);
    };
    const epubActiveLayoutKey = `${isOriginalEpub ? epubOriginalLayoutKey : epubMeasurementKey}:${readerSettings.epubStyle}:${flowMode}:${readingOpeningPages ? openingGroup.start : 'all'}`;
    useLayoutEffect(() => {
        if (session?.type !== 'epub' || loading || !readiveResumeReady) return;
        const previous = epubStablePositionRef.current;
        if (previous?.sessionId === session.id && previous.key !== epubActiveLayoutKey && !epubPositionPendingRef.current) {
            epubPositionPendingRef.current = { ...previous };
        }
        if (!epubLayoutReady || epubPages.length === 0) return;
        const pending = epubPositionPendingRef.current;
        if (pending?.sessionId === session.id && pending.position) {
            const resolvedIndex = resolveEpubReadingPosition(epubPages, pending.position);
            const target = flowMode === 'spread' ? Math.floor(resolvedIndex / 2) * 2 : resolvedIndex;
            if (pageIndex !== target || selectedPageIndex !== resolvedIndex) {
                setPageIndexSynced(target, { selectedPageIndex: resolvedIndex });
                return;
            }
            if (flowMode === 'scroll' && isOriginalEpub && pending.restoreChapter) {
                const restore = epubOriginalScrollRestoreRef.current;
                const generation = ++restore.generation;
                restore.cancel?.();
                restore.position = pending.position;
                const token = ++scrollRestoreTokenRef.current;
                restore.cancel = restoreEpubOriginalScrollPosition(scrollRef.current, { ...pending.position, pageIndex: target }, {
                    isCurrent: () => restore.generation === generation && scrollRestoreTokenRef.current === token,
                    onFinish: () => {
                        if (restore.generation !== generation) return;
                        restore.cancel = null;
                        restore.position = null;
                        persistCurrentPositionRef.current?.();
                    },
                });
            } else if (flowMode === 'scroll') {
                window.requestAnimationFrame(() => {
                    const node = scrollRef.current;
                    if (!node) return;
                    if (pending.flowMode === 'scroll' && pending.original === isOriginalEpub) {
                        node.scrollTop = Math.max(0, node.scrollHeight - node.clientHeight) * (pending.scrollPercent || 0) / 100;
                    } else {
                        const chapterNode = node.querySelector(`[data-reader-index="${target}"]`);
                        if (chapterNode) node.scrollTop += chapterNode.getBoundingClientRect().top - node.getBoundingClientRect().top
                            + (isOriginalEpub ? chapterNode.getBoundingClientRect().height * (pending.position.chapterProgress || 0) : 0);
                    }
                });
            }
            epubPositionPendingRef.current = null;
        }
        epubStablePositionRef.current = {
            sessionId: session.id,
            key: epubActiveLayoutKey,
            pageIndex,
            selectedPageIndex,
            openingLayoutKey: readingOpeningPages ? epubOriginalLayoutKey : null,
            position: epubOriginalScrollRestoreRef.current.position
                || (selectedFlowMode === 'auto' && (pending?.position
                    || (previous?.key === epubActiveLayoutKey && previous.pageIndex === pageIndex
                        && previous.selectedPageIndex === selectedPageIndex && previous.position)))
                || captureCurrentEpubPosition(selectedPageIndex),
            original: isOriginalEpub,
            flowMode,
            scrollPercent,
        };
    }, [captureCurrentEpubPosition, epubActiveLayoutKey, epubLayoutReady, epubOriginalLayoutKey, epubPages, flowMode, isOriginalEpub, loading, pageIndex, readingOpeningPages, readiveResumeReady, scrollPercent, selectedFlowMode, selectedPageIndex, session, setPageIndexSynced]);
    useEffect(() => () => {
        const restore = epubOriginalScrollRestoreRef.current;
        restore.generation += 1;
        restore.cancel?.();
        restore.cancel = null;
        restore.position = null;
    }, [session?.id, flowMode, isOriginalEpub]);
    useEffect(() => {
        setShowInitialRenderRefresh(false);
        if (!initialRenderLoading) return undefined;

        const timerId = window.setTimeout(() => {
            setShowInitialRenderRefresh(true);
        }, VIEWER_RENDER_REFRESH_DELAY_MS);
        return () => window.clearTimeout(timerId);
    }, [initialRenderLoading, initialRenderSequence]);

  useEffect(() => {
    if (!initialRenderLoading || !viewerSessionResolved) return undefined;
    if (error || !session || (!loading && pageCount < 1)) {
      setInitialRenderLoading(false);
      return undefined;
    }
    if (loading) return undefined;
    if (
      session.type === 'epub' && !epubLayoutReady
    ) {
      return undefined;
    }

    const loadSequence = loadSequenceRef.current;
    const format = session.type === 'comic'
      ? 'comic'
      : session.type === 'pdf'
        ? 'pdf'
        : 'reader';
    let disposed = false;
    let frameId = 0;
    let readyFrameCount = 0;

    const checkInitialRender = () => {
      if (disposed || loadSequenceRef.current !== loadSequence) return;
      const ready = viewerInitialRenderIsPrepared(scrollRef.current, {
        format,
        flowMode,
        pageIndex,
      });
      readyFrameCount = ready ? readyFrameCount + 1 : 0;
      if (readyFrameCount >= 3) {
        setInitialRenderLoading(false);
        return;
      }
      frameId = window.requestAnimationFrame(checkInitialRender);
    };
    const startPolling = () => {
      if (disposed || loadSequenceRef.current !== loadSequence) return;
      frameId = window.requestAnimationFrame(checkInitialRender);
    };

    if (format === 'reader') {
      Promise.resolve(document.fonts?.ready)
        .catch(() => {})
        .then(startPolling);
    } else {
      startPolling();
    }
    return () => {
      disposed = true;
      if (frameId) window.cancelAnimationFrame(frameId);
    };
  }, [
    epubMeasurementBlocks.length,
    epubMeasurementReady,
    epubLayoutReady,
    error,
    flowMode,
    initialRenderLoading,
    initialRenderSequence,
    loading,
    pageCount,
    pageIndex,
    session,
    viewerSessionResolved,
  ]);
    const prepareReaderSpeech = session?.type !== 'epub' || ((ttsRequested || ttsMenuOpen) && epubLayoutReady);
    const ttsPageTexts = useMemo(() => prepareReaderSpeech ? prepareSupertonicPages(flowItems.map(readerItemTtsText)) : [], [flowItems, prepareReaderSpeech]);
    const ttsPageTextAt = useCallback(targetPageIndex => {
        const indexes = flowMode === 'spread' ? [targetPageIndex, targetPageIndex + 1] : [targetPageIndex];
        return indexes
            .filter(index => index >= 0 && index < flowItems.length)
            .map(index => ttsPageTexts[index])
            .filter(Boolean)
            .join('\n\n').trim();
    }, [flowItems, flowMode, ttsPageTexts]);
  const ttsPageWindow = useMemo(() => {
    if (!isReaderDocument || !ttsPageTexts.length) return [];
    const pageStep = flowMode === 'spread' ? 2 : 1;
    const speakablePages = [{ pageIndex, text: ttsPageTextAt(pageIndex) }];
    for (
      let targetPageIndex = pageIndex + pageStep;
      targetPageIndex < flowItems.length && speakablePages.length < REMOTE_TTS_PREFETCH_PAGE_LIMIT + 1;
      targetPageIndex += pageStep
    ) {
      const text = ttsPageTextAt(targetPageIndex);
      if (!text) continue;
      speakablePages.push({ pageIndex: targetPageIndex, text });
    }
    return speakablePages;
  }, [flowItems, flowMode, isReaderDocument, pageIndex, ttsPageTextAt, ttsPageTexts]);
  const currentTtsText = ttsPageWindow[0]?.text || '';
  const ttsPrefetchPages = useMemo(() => ttsPageWindow.slice(1), [ttsPageWindow]);
    const ttsPreviousPages = useMemo(() => {
        if (!isReaderDocument || !ttsPageTexts.length) return [];
        const pageStep = flowMode === 'spread' ? 2 : 1;
        const previousPages = [];
        for (
            let targetPageIndex = pageIndex - pageStep;
            targetPageIndex >= 0 && previousPages.length < REMOTE_TTS_HISTORY_PAGE_LIMIT;
            targetPageIndex -= pageStep
        ) {
            const text = ttsPageTextAt(targetPageIndex);
            if (text) previousPages.push({ pageIndex: targetPageIndex, text });
        }
        return previousPages;
    }, [flowItems, flowMode, isReaderDocument, pageIndex, ttsPageTextAt, ttsPageTexts]);
  const currentPercent = flowMode === 'scroll'
    ? Math.round(scrollPercent)
    : pageCount > 0
      ? Math.round(((pageIndex + 1) / pageCount) * 100)
      : 0;
  const progressText = useMemo(() => {
    if (!session) return '';
    if (session.type === 'epub' && (!epubLayoutReady || readingOpeningPages)) return 'EPUB';
    if (session.type === 'pdf') return pdfPageCount > 0 ? `${pageIndex + 1} / ${pdfPageCount} · PDF` : 'PDF';
    if (flowMode === 'scroll') return `${currentPercent}%`;
    return pageCount > 0 ? `${pageIndex + 1} / ${pageCount} · ${currentPercent}%` : session.type.toUpperCase();
  }, [currentPercent, epubLayoutReady, flowMode, pageCount, pageIndex, pdfPageCount, readingOpeningPages, session]);
  const hasPreviousBook = Boolean(session?.adjacent?.hasPrevious);
  const hasNextBook = Boolean(session?.adjacent?.hasNext);
  const comicSinglePageNameSet = useMemo(() => new Set(comicSinglePageNames), [comicSinglePageNames]);
  const isComicSinglePage = useCallback(index => {
    const page = pages[index];
    return Boolean(page?.name && comicSinglePageNameSet.has(page.name));
  }, [comicSinglePageNameSet, pages]);
  const showViewerToast = useCallback((message, tone = 'info') => {
    const normalizedMessage = String(message || '').trim();
    if (!normalizedMessage) return;
    setViewerToast({ id: Date.now(), message: normalizedMessage, tone, duration: 3200 });
  }, []);
  const showNextBookHint = useCallback(() => {
    if (!hasNextBook) return;
    showViewerToast(viewerText(
      'viewer.toast.next_book_hint',
      '마지막 페이지입니다. 다음장 입력을 한 번 더 하면 다음 파일이 열립니다.'
    ));
  }, [hasNextBook, showViewerToast, viewerLanguage]);
  const clearNativeSelection = useCallback(() => {
    window.getSelection?.()?.removeAllRanges?.();
    scrollRef.current?.querySelectorAll('.viewer-epub-original-frame').forEach(frame => frame.contentWindow?.getSelection?.()?.removeAllRanges?.());
  }, []);
  const updateReaderSettings = patch => {
    cancelMotion();
    const originalPaddingChanged = isOriginalEpub && ['epubOriginalVerticalPadding', 'epubOriginalHorizontalPadding']
        .some(key => Object.hasOwn(patch, key) && patch[key] !== readerSettings[key]);
    if (originalPaddingChanged) {
        const position = epubOriginalScrollRestoreRef.current.position
            || epubPositionPendingRef.current?.position
            || captureCurrentEpubPosition(pageIndexRef.current);
        epubPositionPendingRef.current = {
            sessionId: session.id,
            position,
            original: true,
            flowMode,
            scrollPercent,
            restoreChapter: flowMode === 'scroll',
        };
        if (flowMode === 'scroll') epubOriginalScrollRestoreRef.current.position = position;
        setActiveSearch(null);
        setBookSearchResults([]);
    }
    if (session?.type === 'epub' && patch.epubStyle && patch.epubStyle !== readerSettings.epubStyle) {
        epubPositionPendingRef.current = {
            sessionId: session.id,
            position: captureCurrentEpubPosition(pageIndexRef.current),
            original: isOriginalEpub,
            flowMode,
            scrollPercent,
        };
        setInitialRenderLoading(true);
        setInitialRenderSequence(current => current + 1);
        setActiveSearch(null);
        setBookSearchResults([]);
    }
    if (patch?.pageEffect === 'page') {
        if (selectedFlowMode !== 'auto') setSelectedFlowMode('spread');
      showViewerToast(viewerText(
        'viewer.toast.page_turn_effect_notice',
        '책넘김 효과는 두장보기에서 적용되며, 몰입형 배경과 함께 사용할 수 있습니다.'
      ));
    }
    setReaderSettings(current => normalizeReaderSettings({ ...current, ...patch }));
  };
  const updateFlowMode = nextFlowMode => {
    cancelMotion();
    setSelectedFlowMode(normalizeViewerFlowMode(nextFlowMode));
    if (!['auto', 'spread'].includes(nextFlowMode) && readerSettings.pageEffect === 'page') {
      setReaderSettings(current => normalizeReaderSettings({ ...current, pageEffect: 'slide' }));
    }
  };
  const updateViewerBackground = patch => {
    setViewerBackground(current => normalizeViewerBackgroundSettings({ ...current, ...patch }));
  };
  const createScrollZoomAnchor = useCallback(event => {
    const node = scrollRef.current;
    if (!node) return null;
    const rect = node.getBoundingClientRect();
    const clientX = Number.isFinite(event?.clientX) ? event.clientX : rect.left + node.clientWidth / 2;
    const clientY = Number.isFinite(event?.clientY) ? event.clientY : rect.top + node.clientHeight / 2;
    const offsetX = clamp(clientX - rect.left, 0, Math.max(0, node.clientWidth));
    const offsetY = clamp(clientY - rect.top, 0, Math.max(0, node.clientHeight));
    const target = event?.target || document.elementFromPoint(clientX, clientY);
        let targetSelector = node.contains(target) ? zoomAnchorSelectorForTarget(target) : null;
        const hitRect = targetSelector ? node.querySelector(targetSelector)?.getBoundingClientRect() : null;
        if (hitRect && (clientX < hitRect.left || clientX > hitRect.right
            || clientY < hitRect.top || clientY > hitRect.bottom)) {
            targetSelector = null;
        }
        if (!targetSelector) {
            let nearestDistance = Infinity;
            // Background and page gutters use the nearest visible page as the zoom plane.
            node.querySelectorAll('.viewer-flipbook-scale, [data-page-index], [data-pdf-page-index], [data-reader-page-index], [data-reader-index]').forEach(candidate => {
                const selector = zoomAnchorSelectorForTarget(candidate);
                const candidateRect = selector ? node.querySelector(selector)?.getBoundingClientRect() : null;
                if (!candidateRect || candidateRect.width <= 0 || candidateRect.height <= 0) return;
                if (candidateRect.right <= rect.left || candidateRect.left >= rect.right
                    || candidateRect.bottom <= rect.top || candidateRect.top >= rect.bottom) return;
                const dx = Math.max(candidateRect.left - clientX, 0, clientX - candidateRect.right);
                const dy = Math.max(candidateRect.top - clientY, 0, clientY - candidateRect.bottom);
                const distance = dx * dx + dy * dy;
                if (distance < nearestDistance) {
                    nearestDistance = distance;
                    targetSelector = selector;
                }
            });
        }
    const targetNode = targetSelector ? node.querySelector?.(targetSelector) : null;
    const targetRect = targetNode?.getBoundingClientRect?.();
    return {
        centered: !event,
      offsetX,
      offsetY,
      ratioX: (node.scrollLeft + offsetX) / Math.max(1, node.scrollWidth),
      ratioY: (node.scrollTop + offsetY) / Math.max(1, node.scrollHeight),
      target: targetSelector && targetRect
        ? {
          selector: targetSelector,
                    ratioX: (clientX - targetRect.left) / Math.max(1, targetRect.width),
                    ratioY: (clientY - targetRect.top) / Math.max(1, targetRect.height),
        }
        : null,
    };
  }, []);
    const restoreScrollZoomAnchor = useCallback(anchor => {
        scrollZoomAnchorCleanupRef.current?.();
        const node = scrollRef.current;
        if (!anchor || !node) return;
        const sequence = scrollZoomAnchorSequenceRef.current + 1;
        scrollZoomAnchorSequenceRef.current = sequence;
        let disposed = false;
        let frameId = null;
        let attempts = 0;
        let observer = null;
        let observedTarget = null;
        let timeoutId = null;
        const inputEvents = ['pointerdown', 'touchstart', 'wheel', 'keydown'];
        const cleanup = () => {
            if (disposed) return;
            disposed = true;
            observer?.disconnect();
            if (frameId !== null) window.cancelAnimationFrame(frameId);
            if (timeoutId !== null) window.clearTimeout(timeoutId);
            inputEvents.forEach(type => window.removeEventListener(type, cleanup, true));
            if (scrollZoomAnchorCleanupRef.current === cleanup) {
                scrollZoomAnchorCleanupRef.current = null;
                scrollZoomAnchorApplyRef.current = null;
            }
        };
        const scheduleAnchor = () => {
            if (!disposed && frameId === null) {
                frameId = window.requestAnimationFrame(applyAnchor);
            }
        };
        const applyAnchor = () => {
            if (frameId !== null) window.cancelAnimationFrame(frameId);
            frameId = null;
            if (disposed || scrollZoomAnchorSequenceRef.current !== sequence) return;
            if (scrollRef.current !== node) {
                cleanup();
                return;
            }
            // Use available scrolling first; translate only the distance beyond its limits.
            if (anchor.target) node.style.removeProperty('--viewer-zoom-translate');
            const nextScrollWidth = Math.max(1, node.scrollWidth);
            const nextScrollHeight = Math.max(1, node.scrollHeight);
            const maxScrollLeft = Math.max(0, nextScrollWidth - node.clientWidth);
            const maxScrollTop = Math.max(0, nextScrollHeight - node.clientHeight);
            const viewportRect = node.getBoundingClientRect();
            const offsetX = anchor.centered ? node.clientWidth / 2 : anchor.offsetX;
            const offsetY = anchor.centered ? node.clientHeight / 2 : anchor.offsetY;
            const targetNode = anchor.target?.selector ? node.querySelector?.(anchor.target.selector) : null;
            if (observer && targetNode !== observedTarget) {
                if (observedTarget) observer.unobserve(observedTarget);
                observedTarget = targetNode;
                if (observedTarget) observer.observe(observedTarget);
            }
            const targetRect = targetNode?.getBoundingClientRect?.();
            if (targetRect && targetRect.width > 0 && targetRect.height > 0) {
                node.scrollLeft = clamp(
                    node.scrollLeft + targetRect.left - viewportRect.left + (anchor.target.ratioX * targetRect.width) - offsetX,
                    0,
                    maxScrollLeft
                );
                node.scrollTop = clamp(
                    node.scrollTop + targetRect.top - viewportRect.top + (anchor.target.ratioY * targetRect.height) - offsetY,
                    0,
                    maxScrollTop
                );
                const scrolledRect = targetNode.getBoundingClientRect();
                let translateX = viewportRect.left + offsetX - scrolledRect.left - (anchor.target.ratioX * scrolledRect.width);
                let translateY = viewportRect.top + offsetY - scrolledRect.top - (anchor.target.ratioY * scrolledRect.height);
                for (let pass = 0; pass < 3; pass += 1) {
                    if (pass === 0 && Math.abs(translateX) <= 0.01 && Math.abs(translateY) <= 0.01) break;
                    const scrollLeftBeforeTranslation = node.scrollLeft;
                    const scrollTopBeforeTranslation = node.scrollTop;
                    node.style.setProperty('--viewer-zoom-translate', `${translateX}px ${translateY}px`);
                    // Scrollbars can change centered layout after applying the translation.
                    const translatedRect = targetNode.getBoundingClientRect();
                    const remainingX = viewportRect.left + (anchor.centered ? node.clientWidth / 2 : offsetX)
                        - translatedRect.left - (anchor.target.ratioX * translatedRect.width);
                    const remainingY = viewportRect.top + (anchor.centered ? node.clientHeight / 2 : offsetY)
                        - translatedRect.top - (anchor.target.ratioY * translatedRect.height);
                    if (Math.abs(remainingX) <= 0.01 && Math.abs(remainingY) <= 0.01) break;
                    // A negative translation can shrink overflow and clamp the scroll back.
                    // Fold that scroll into the translation instead of chasing the moving limit.
                    if (translateX < 0 && remainingX < -0.01 && node.scrollLeft > 0
                        && node.scrollLeft < scrollLeftBeforeTranslation) {
                        translateX -= node.scrollLeft;
                        node.scrollLeft = 0;
                    }
                    if (translateY < 0 && remainingY < -0.01 && node.scrollTop > 0
                        && node.scrollTop < scrollTopBeforeTranslation) {
                        translateY -= node.scrollTop;
                        node.scrollTop = 0;
                    }
                    translateX += remainingX;
                    translateY += remainingY;
                }
            } else {
                node.scrollLeft = clamp((anchor.ratioX * nextScrollWidth) - offsetX, 0, maxScrollLeft);
                node.scrollTop = clamp((anchor.ratioY * nextScrollHeight) - offsetY, 0, maxScrollTop);
            }
            attempts += 1;
            if (attempts < 9) scheduleAnchor();
        };
        scrollZoomAnchorCleanupRef.current = cleanup;
        scrollZoomAnchorApplyRef.current = applyAnchor;
        inputEvents.forEach(type => window.addEventListener(type, cleanup, { capture: true, passive: true }));
        if (typeof ResizeObserver === 'function') {
            observer = new ResizeObserver(applyAnchor);
            observer.observe(node);
            // Earlier pages can move the target without changing its own size.
            if (node.firstElementChild) observer.observe(node.firstElementChild);
            node.querySelectorAll('.viewer-pdf-stage.is-scroll .viewer-pdf-page').forEach(page => observer.observe(page));
        }
        timeoutId = window.setTimeout(cleanup, 1500);
        scheduleAnchor();
    }, []);
    const webtoonZoomRef = useRef(null);
    useLayoutEffect(() => {
        zoomValueRef.current = zoom;
        scrollZoomAnchorApplyRef.current?.();
    });
    useEffect(() => () => scrollZoomAnchorCleanupRef.current?.(), []);
    const setZoomValue = useCallback((value, automatic = false, savedAnchor = null) => {
        cancelMotion();
        const anchor = savedAnchor || createScrollZoomAnchor();
        const nextZoom = clamp(Number(value) || 100, ZOOM_MIN, ZOOM_MAX);
        if (!automatic && webtoonZoomRef.current) {
            webtoonZoomRef.current.manual = true;
            webtoonZoomRef.current.requestedZoom = nextZoom;
        }
        zoomValueRef.current = nextZoom;
        setZoom(nextZoom);
        restoreScrollZoomAnchor(anchor);
    }, [cancelMotion, createScrollZoomAnchor, restoreScrollZoomAnchor]);
    const adjustZoom = useCallback((delta, event) => {
        cancelMotion();
        const currentZoom = Number(zoomValueRef.current) || 100;
        const nextZoom = clamp(currentZoom + delta, ZOOM_MIN, ZOOM_MAX);
        if (webtoonZoomRef.current) {
            webtoonZoomRef.current.manual = true;
            webtoonZoomRef.current.requestedZoom = nextZoom;
        }
        let anchor = createScrollZoomAnchor(currentZoom < 100 || nextZoom < 100 ? undefined : event);
        if (anchor && !anchor.centered && (!anchor.target
            || anchor.target.ratioX < 0 || anchor.target.ratioX > 1
            || anchor.target.ratioY < 0 || anchor.target.ratioY > 1)) {
            // A point in the page margin must not pull a small image out of view.
            anchor = createScrollZoomAnchor();
        }
        zoomValueRef.current = nextZoom;
        setZoom(nextZoom);
        restoreScrollZoomAnchor(anchor);
    }, [cancelMotion, createScrollZoomAnchor, restoreScrollZoomAnchor]);
  const adjustZoomAtPoint = useCallback((delta, event) => {
    adjustZoom(delta, event);
  }, [adjustZoom]);
  const handleZoomWheel = useCallback(event => {
    event.preventDefault();
    event.stopPropagation();
    if (event.deltaY < 0) adjustZoom(zoomStep);
    else if (event.deltaY > 0) adjustZoom(-zoomStep);
  }, [adjustZoom, zoomStep]);
  const handleSlideNavWheel = useCallback(event => {
    event.preventDefault();
    event.stopPropagation();
    const isRtl = event.currentTarget.dir === 'rtl';
    const horizontalDelta = event.deltaY
      ? (isRtl ? -event.deltaY : event.deltaY)
      : event.deltaX;
    if (!horizontalDelta) return;
    event.currentTarget.scrollBy({ left: horizontalDelta, behavior: 'auto' });
  }, []);

  useEffect(() => {
    const element = toolbarRef.current;
    if (!element) return undefined;
    const updateToolbarHeight = () => {
      setToolbarHeight(Math.max(42, Math.ceil(element.getBoundingClientRect().height || 42)));
    };
    updateToolbarHeight();
    if (typeof ResizeObserver === 'function') {
      const observer = new ResizeObserver(updateToolbarHeight);
      observer.observe(element);
      return () => observer.disconnect();
    }
    window.addEventListener('resize', updateToolbarHeight);
    return () => window.removeEventListener('resize', updateToolbarHeight);
  }, []);

  useEffect(() => {
    let mounted = true;
    let configChanged = false;
    const applyViewerLanguage = config => {
      const nextLanguage = setLanguage(config?.language || config?.lang || 'ko');
      if (mounted) {
        applyMotionPreference(config?.motion_preference);
        if (config?.app_color_mode || config?.app_accent) {
            setWindowTheme({ app_color_mode: config.app_color_mode, app_accent: config.app_accent });
        }
        if (config && Object.prototype.hasOwnProperty.call(config, 'readingLibraryPaths')) {
          readingLibraryPathsRef.current = config.readingLibraryPaths;
          pruneLibraryReadingStorage(window.localStorage, config.readingLibraryPaths);
        }
        setViewerLanguage(current => current === nextLanguage ? current : nextLanguage);
      }
    };
    readingLibraryConfigReadyRef.current = Promise.resolve(window.viewerAPI?.getConfig?.())
      .then(config => { if (!configChanged) applyViewerLanguage(config); })
      .catch(() => {});
    const unsubscribeConfig = window.viewerAPI?.onConfigChange?.(config => {
      configChanged = true;
      applyViewerLanguage(config);
    });
    window.viewerAPI?.getFullscreenState?.()
      .then(state => {
        if (mounted && typeof state?.fullscreen === 'boolean') {
          setIsFullscreen(state.fullscreen);
        }
      })
      .catch(() => {});
    const unsubscribe = window.viewerAPI?.onFullscreenChange?.(state => {
      if (typeof state?.fullscreen === 'boolean') {
        setIsFullscreen(state.fullscreen);
      }
    });
    return () => {
      mounted = false;
      unsubscribeConfig?.();
      unsubscribe?.();
    };
  }, []);

  const persistState = useCallback((patch = {}) => {
    if (!session || session.type === 'audio' || loading || !readiveResumeReady || !pageCountReadyForNavigation || epubPositionPendingRef.current) return;
        if (autoScrolling && Object.keys(patch).length === 0) {
            const now = Date.now();
            if (now - autoScrollPersistTimeRef.current < 500) return;
            autoScrollPersistTimeRef.current = now;
        }
    const comicScrollPosition = session.type === 'comic' && flowMode === 'scroll'
        ? comicScrollRestoreRef.current?.position || captureComicScrollPosition(scrollRef.current, 'pageIndex' in patch ? patch.pageIndex : pageIndex)
        : null;
    const fileState = {
        updatedAt: Date.now(),
        ...(session.type === 'epub' ? { epubPosition: captureCurrentEpubPosition('pageIndex' in patch ? patch.pageIndex : pageIndex) } : {}),
        ...(comicScrollPosition ? { comicScrollPosition } : {}),
      pageIndex: comicScrollPosition?.pageIndex ?? ('pageIndex' in patch ? patch.pageIndex : pageIndex),
      scrollPercent: 'scrollPercent' in patch ? patch.scrollPercent : scrollPercent,
      pageCount: 'pageCount' in patch ? patch.pageCount : pageCount,
    };
    const viewerPrefs = {
      flowMode: 'flowMode' in patch ? patch.flowMode : selectedFlowMode,
      viewMode: 'viewMode' in patch ? patch.viewMode : viewMode,
      zoom: 'zoom' in patch ? patch.zoom : webtoonZoomRef.current?.sessionId === session.id
          ? webtoonZoomRef.current.requestedZoom : zoom,
      readingDirection: 'readingDirection' in patch ? patch.readingDirection : readingDirection,
      spreadCoverFirst: 'spreadCoverFirst' in patch ? patch.spreadCoverFirst : spreadCoverFirst,
      readerSettings: 'readerSettings' in patch ? patch.readerSettings : readerSettings,
      viewerBackground: 'viewerBackground' in patch ? patch.viewerBackground : viewerBackground,
      slideNavOpen: 'slideNavOpen' in patch ? patch.slideNavOpen : slideNavOpen,
      scrollSettings: 'scrollSettings' in patch ? patch.scrollSettings : scrollSettings,
    };
    saveJson(viewerPrefsKey(session), viewerPrefs);
    if (epubOriginalScrollRestoreRef.current.position || session.preview) return;
    if (readingOpeningPages) {
        const key = storageKey(session, 'state');
        const previous = readJson(key, {}, readingLibraryPathsRef.current);
        saveJson(key, { ...previous, updatedAt: fileState.updatedAt, epubPosition: fileState.epubPosition }, readingLibraryPathsRef.current);
        return;
    }
    saveJson(storageKey(session, 'state'), fileState, readingLibraryPathsRef.current);
    window.viewerAPI?.saveReadingState?.(session.id, {
      format: session.type,
      ...fileState,
      locator: viewerReadingLocator(session, { ...fileState, flowMode }),
      lastReadAt: Date.now(),
    }).catch(error => {
      console.warn('읽기 상태 저장 실패:', error);
    });
  }, [autoScrolling, captureCurrentEpubPosition, flowMode, loading, pageCount, pageCountReadyForNavigation, pageIndex, readerSettings, readingDirection, readingOpeningPages, readiveResumeReady, scrollPercent, scrollSettings, selectedFlowMode, session, slideNavOpen, spreadCoverFirst, viewMode, viewerBackground, zoom]);

  const persistScrollState = useCallback((nextScrollPercent, nextPageIndex) => {
    if (!session || flowMode !== 'scroll' || !readiveResumeReady || epubPositionPendingRef.current || epubOriginalScrollRestoreRef.current.position) return;
        if (session.type === 'comic' && comicScrollRestoreRef.current) return;
        if (autoScrolling) {
            const now = Date.now();
            if (now - autoScrollLocalSaveTimeRef.current < 500) return;
            autoScrollLocalSaveTimeRef.current = now;
        }
    const currentState = readJson(storageKey(session, 'state'), {}, readingLibraryPathsRef.current);
    const comicScrollPosition = session.type === 'comic' ? captureComicScrollPosition(scrollRef.current, nextPageIndex) : null;
    saveJson(storageKey(session, 'state'), {
      ...currentState,
        updatedAt: Date.now(),
        ...(session.type === 'epub' ? { epubPosition: captureCurrentEpubPosition(nextPageIndex) } : {}),
        ...(comicScrollPosition ? { comicScrollPosition } : {}),
      pageIndex: comicScrollPosition?.pageIndex ?? clamp(Number(nextPageIndex) || 0, 0, Math.max(0, pageCount - 1)),
      scrollPercent: clamp(Number(nextScrollPercent) || 0, 0, 100),
      pageCount,
    }, readingLibraryPathsRef.current);
  }, [autoScrolling, captureCurrentEpubPosition, flowMode, pageCount, readiveResumeReady, session]);

  const persistCurrentPosition = useCallback(() => {
    if (!session || session.type === 'audio') return;
    const node = scrollRef.current;
    const maxScrollTop = node ? Math.max(0, node.scrollHeight - node.clientHeight) : 0;
    const currentScrollPercent = flowMode === 'scroll' && maxScrollTop > 0
      ? clamp((node.scrollTop / maxScrollTop) * 100, 0, 100)
      : scrollPercent;
    persistState({
      pageIndex: pageIndexRef.current,
      scrollPercent: currentScrollPercent,
    });
  }, [flowMode, persistState, scrollPercent, session]);
    persistCurrentPositionRef.current = persistCurrentPosition;

  useEffect(() => {
    const handleViewerExit = () => persistCurrentPosition();
    window.addEventListener('beforeunload', handleViewerExit);
    window.addEventListener('pagehide', handleViewerExit);
    return () => {
      window.removeEventListener('beforeunload', handleViewerExit);
      window.removeEventListener('pagehide', handleViewerExit);
    };
  }, [persistCurrentPosition]);

  const restoreSavedScrollPosition = useCallback((targetSession, rawScrollPercent, comicPosition, alignEnd = false) => {
    const targetPercent = clamp(Number(rawScrollPercent) || 0, 0, 100);
    if (!targetSession || (targetSession.type !== 'comic' && targetPercent <= 0)) return;
    const restoreToken = scrollRestoreTokenRef.current + 1;
    scrollRestoreTokenRef.current = restoreToken;
        comicScrollRestoreRef.current?.cancel?.();
        if (targetSession.type === 'comic') {
            const sequence = loadSequenceRef.current;
            const restore = { position: normalizeComicScrollPosition(comicPosition), cancel: null };
            comicScrollRestoreRef.current = restore;
            restore.cancel = restoreComicScrollPosition(scrollRef.current, restore.position, {
                alignEnd,
                isCurrent: () => scrollRestoreTokenRef.current === restoreToken && loadSequenceRef.current === sequence,
                onFinish: () => {
                    if (comicScrollRestoreRef.current !== restore) return;
                    comicScrollRestoreRef.current = null;
                    if (scrollRestoreTokenRef.current === restoreToken && loadSequenceRef.current === sequence) {
                        persistCurrentPositionRef.current?.();
                    }
                },
            });
            return;
        }
    const applyRestore = attempt => {
      if (scrollRestoreTokenRef.current !== restoreToken) return;
      const node = scrollRef.current;
      if (!node) {
        if (attempt < 24) window.requestAnimationFrame(() => applyRestore(attempt + 1));
        return;
      }
      const maxScrollTop = Math.max(0, node.scrollHeight - node.clientHeight);
      if (maxScrollTop <= 0 && attempt < 24) {
        window.requestAnimationFrame(() => applyRestore(attempt + 1));
        return;
      }
      node.scrollTop = (maxScrollTop * targetPercent) / 100;
      if (attempt < 6) {
        window.requestAnimationFrame(() => applyRestore(attempt + 1));
      }
    };
    window.requestAnimationFrame(() => applyRestore(0));
  }, []);

    const restoreCoverEditedScrollPage = useCallback((type, targetPageIndex) => {
        if (type === 'comic') {
            restoreSavedScrollPosition(session, 0, { pageIndex: targetPageIndex, offsetRatio: 0 });
            return;
        }
        const restoreToken = ++scrollRestoreTokenRef.current;
        const attribute = type === 'comic' ? 'data-page-index' : 'data-reader-index';
        const applyRestore = attempt => {
            if (scrollRestoreTokenRef.current !== restoreToken) return;
            const node = scrollRef.current;
            const page = node?.querySelector(`[${attribute}="${Math.max(0, Number(targetPageIndex) || 0)}"]`);
            if (page) node.scrollTop += page.getBoundingClientRect().top - node.getBoundingClientRect().top;
            if (attempt < 24) window.requestAnimationFrame(() => applyRestore(attempt + 1));
        };
        window.requestAnimationFrame(() => applyRestore(0));
    }, [restoreSavedScrollPosition, session]);

    useEffect(() => {
        if (flowMode !== 'scroll') comicScrollRestoreRef.current?.cancel?.();
        return () => comicScrollRestoreRef.current?.cancel?.();
    }, [flowMode, session?.id]);

  const clearDocumentFrame = useCallback(() => {
    documentAbortRef.current?.abort();
    documentAbortRef.current = null;
    pdfLoadingTaskRef.current?.destroy?.();
    pdfLoadingTaskRef.current = null;
    pdfDocumentRef.current?.destroy?.();
    pdfDocumentRef.current = null;
    pdfPendingScrollRef.current = null;
    setPdfDocument(null);
    setPdfPageCount(0);
  }, []);

    const resetScrollZoomOffset = useCallback(() => {
        cancelMotion();
        scrollZoomAnchorCleanupRef.current?.();
        scrollRef.current?.style.removeProperty('--viewer-zoom-translate');
    }, [cancelMotion]);

    useEffect(() => {
        resetScrollZoomOffset();
    }, [flowMode, readerSettings.pageEffect, resetScrollZoomOffset, session?.filePath, session?.id, viewMode]);

  const resetPageModeScroll = useCallback(() => {
        resetScrollZoomOffset();
    const node = scrollRef.current;
    if (!node) return;
    node.scrollTop = 0;
    node.scrollLeft = 0;
  }, [resetScrollZoomOffset]);

  useEffect(() => {
    if (readerSettings.pageEffect !== 'page' || flowMode === 'spread' || selectedFlowMode === 'auto') return;
    setSelectedFlowMode('spread');
    resetPageModeScroll();
    window.requestAnimationFrame(resetPageModeScroll);
  }, [flowMode, readerSettings.pageEffect, resetPageModeScroll, selectedFlowMode]);

  const rememberComicPageImageSize = useCallback((pageName, naturalWidth, naturalHeight) => {
    const width = Math.max(1, Number(naturalWidth) || 0);
    const height = Math.max(1, Number(naturalHeight) || 0);
    if (!pageName || width <= 1 || height <= 1) return;
    if (pageSizes[pageName]?.width === width && pageSizes[pageName]?.height === height) return;
    const autoZoom = webtoonZoomRef.current;
    if (autoZoom?.active && autoZoom.ready && !autoZoom.resizeAnchor
        && width <= autoZoom.referenceWidth) {
        const nextReference = webtoonWidthReference(pages, {
            ...pageSizes,
            [pageName]: { width, height },
        });
        const displayWidth = reference => scaledPageSizeForViewMode({
            viewMode: selectedFlowMode === 'auto' && viewMode === 'fit' ? 'width' : viewMode,
            baseWidth: reference.width,
            baseHeight: reference.height,
            availableWidth: Math.max(120, (Number(readerViewport.width) || 900) - 24),
            availableHeight: Math.max(120, (Number(readerViewport.height) || 700) - 24),
            zoom,
        }).width;
        if (nextReference && displayWidth(nextReference) !== displayWidth({
            width: autoZoom.referenceWidth,
            height: autoZoom.referenceHeight,
        })) autoZoom.resizeAnchor = createScrollZoomAnchor();
    }
    const ratio = width / height;
    setPageRatios(prev => (prev[pageName] === ratio ? prev : {
      ...prev,
      [pageName]: ratio,
    }));
    setPageSizes(prev => {
      const current = prev[pageName];
      if (current?.width === width && current?.height === height) return prev;
      return {
        ...prev,
        [pageName]: { width, height },
      };
    });
  }, [createScrollZoomAnchor, pages, pageSizes, readerViewport.height, readerViewport.width, selectedFlowMode, viewMode, zoom]);

  const clearPageTurnRuntime = useCallback(() => {
    if (pageTurnTimerRef.current) {
      window.clearTimeout(pageTurnTimerRef.current);
      pageTurnTimerRef.current = null;
    }
    pageTurnCompletionRef.current = null;
    pageTurnPendingRef.current = false;
    bookPageTurnTargetRef.current = null;
        bookPageDragActiveRef.current = false;
  }, []);

  const completeTimedPageEffect = useCallback(sequence => {
    const completion = pageTurnCompletionRef.current;
    if (!completion || completion.sequence !== sequence) return;
    pageTurnCompletionRef.current = null;
    pageTurnPendingRef.current = false;
    if (pageTurnTimerRef.current) {
      window.clearTimeout(pageTurnTimerRef.current);
      pageTurnTimerRef.current = null;
    }
    setPageTurn(current => {
      if (!current.active || current.sequence !== sequence) return current;
      return { ...EMPTY_PAGE_TURN, sequence: current.sequence };
    });
    completion.callback?.();
  }, []);

    useLayoutEffect(() => {
        if (!reducedMotion) return;
        const completion = pageTurnCompletionRef.current;
        if (completion) completeTimedPageEffect(completion.sequence);
        else clearPageTurnRuntime();
    }, [clearPageTurnRuntime, completeTimedPageEffect, reducedMotion]);

  const triggerTimedPageEffect = useCallback((format, targetIndex, currentIndex, onComplete, direction) => {
    if (flowMode === 'scroll' || targetIndex === currentIndex) return false;
    if (reducedMotion) return false;
    if (readerSettings.pageEffect === 'page' && flowMode === 'spread') {
      if (pageTurnPendingRef.current) return true;
      clearPageTurnRuntime();
      pageTurnPendingRef.current = true;
      bookPageTurnTargetRef.current = targetIndex;
      const snapshotTimeout = format === 'reader' ? PAGE_CURL_SNAPSHOT_TIMEOUT.reader : PAGE_CURL_SNAPSHOT_TIMEOUT.image;
      pageTurnTimerRef.current = window.setTimeout(() => {
        bookPageTurnTargetRef.current = null;
        pageTurnPendingRef.current = false;
        pageTurnTimerRef.current = null;
      }, PAGE_EFFECT_PREPARE_TIMEOUT + snapshotTimeout + BOOK_PAGE_TURN_DURATION + BOOK_AMBIENT_FADE_CLEANUP_BUFFER);
      setPageTurn(current => current.active ? { ...EMPTY_PAGE_TURN, sequence: current.sequence } : current);
      return false;
    }
    if (pageTurnPendingRef.current) return true;
    clearPageTurnRuntime();
    const effect = readerSettings.pageEffect === 'page' ? 'slide' : readerSettings.pageEffect;
    const duration = PAGE_EFFECT_DURATIONS[effect] || 0;
    const sequence = pageTurnSequenceRef.current + 1;
    pageTurnSequenceRef.current = sequence;
    pageTurnPendingRef.current = true;
    pageTurnCompletionRef.current = { sequence, callback: onComplete };
    setPageTurn(current => ({
      format,
      effect,
      direction: direction || getPageEffectDirection(targetIndex, currentIndex),
      sequence,
      active: true,
      phase: 'preparing',
      fromIndex: currentIndex,
      toIndex: targetIndex,
      progress: 0,
      duration,
    }));
    return true;
  }, [clearPageTurnRuntime, flowMode, readerSettings.pageEffect, reducedMotion]);

  const triggerReaderPageEffect = useCallback((targetIndex, currentIndex = pageIndex, onComplete) => {
    if (!isReaderDocument) return false;
    if (isOriginalEpub && readerSettings.pageEffect === 'none' && !pageTurnPendingRef.current
        && epubPages[targetIndex]?.originalChapter === epubPages[currentIndex]?.originalChapter
        && (flowMode !== 'spread' || epubPages[targetIndex + 1]?.originalChapter === epubPages[currentIndex + 1]?.originalChapter)) {
        return false;
    }
    return triggerTimedPageEffect('reader', targetIndex, currentIndex, onComplete);
  }, [epubPages, flowMode, isOriginalEpub, isReaderDocument, pageIndex, readerSettings.pageEffect, triggerTimedPageEffect]);

  const triggerComicPageEffect = useCallback((targetIndex, currentIndex = pageIndex, onComplete) => {
    if (session?.type !== 'comic') return false;
    if (targetIndex === currentIndex) return false;
    if (typeof loadComicPageRef.current === 'function') {
      loadComicPageRef.current(targetIndex);
      loadComicPageRef.current(targetIndex + 1);
    }
    const pageEffectDirection = getPageEffectDirection(targetIndex, currentIndex);
    const visualEffectDirection = getReadingAdjustedPageEffectDirection(pageEffectDirection, readingDirection);
    return triggerTimedPageEffect('comic', targetIndex, currentIndex, onComplete, visualEffectDirection);
  }, [pageIndex, readingDirection, session?.type, triggerTimedPageEffect]);

  const triggerPdfPageEffect = useCallback((targetIndex, currentIndex = pageIndex, onComplete) => {
    if (session?.type !== 'pdf') return false;
    return triggerTimedPageEffect('pdf', targetIndex, currentIndex, onComplete, getPageEffectDirection(targetIndex, currentIndex));
  }, [pageIndex, session?.type, triggerTimedPageEffect]);

  useEffect(() => {
    if (!pageTurn.active || pageTurn.phase !== 'preparing') return undefined;
    const sequence = pageTurn.sequence;
    const startedAt = window.performance?.now?.() || Date.now();
    let frameId = 0;
    let disposed = false;

    const startAnimation = () => {
      setPageTurn(current => (
        current.active && current.sequence === sequence && current.phase === 'preparing'
          ? { ...current, phase: 'animating', progress: 1 }
          : current
      ));
    };
    const checkTarget = () => {
      if (disposed) return;
      const stage = scrollRef.current?.querySelector?.(`[data-page-transition-sequence="${sequence}"]`);
      const targetLayer = stage?.querySelector?.('[data-page-transition-role="incoming"]');
      const now = window.performance?.now?.() || Date.now();
      if (viewerPageTargetIsPrepared(targetLayer, pageTurn.format) || now - startedAt >= PAGE_EFFECT_PREPARE_TIMEOUT) {
        if (pageTurn.effect === 'none') {
          completeTimedPageEffect(sequence);
          return;
        }
        startAnimation();
        return;
      }
      frameId = window.requestAnimationFrame(checkTarget);
    };

    frameId = window.requestAnimationFrame(checkTarget);
    return () => {
      disposed = true;
      if (frameId) window.cancelAnimationFrame(frameId);
    };
  }, [completeTimedPageEffect, pageTurn.active, pageTurn.effect, pageTurn.format, pageTurn.phase, pageTurn.sequence]);

  useEffect(() => {
    if (!pageTurn.active || pageTurn.phase !== 'animating') return undefined;
    const sequence = pageTurn.sequence;
    pageTurnTimerRef.current = window.setTimeout(
      () => completeTimedPageEffect(sequence),
      pageTurn.duration + PAGE_EFFECT_CLEANUP_BUFFER,
    );
    return () => {
      if (pageTurnTimerRef.current) {
        window.clearTimeout(pageTurnTimerRef.current);
        pageTurnTimerRef.current = null;
      }
    };
  }, [completeTimedPageEffect, pageTurn.active, pageTurn.duration, pageTurn.phase, pageTurn.sequence]);

  const handleTimedPageEffectAnimationEnd = useCallback(event => {
    if (event.target?.dataset?.pageTransitionRole !== 'incoming') return;
    const sequence = Number(event.currentTarget?.dataset?.pageTransitionSequence);
    if (Number.isInteger(sequence)) completeTimedPageEffect(sequence);
  }, [completeTimedPageEffect]);

  const scrollPdfPageIntoView = useCallback(index => {
        resetScrollZoomOffset();
    const targetIndex = Math.max(0, Number(index) || 0);
    window.requestAnimationFrame(() => {
      const pageNode = scrollRef.current?.querySelector?.(`[data-pdf-page-index="${targetIndex}"]`);
      pageNode?.scrollIntoView?.({ block: 'start' });
    });
  }, [resetScrollZoomOffset]);

  const goPdfPage = useCallback((index, options = {}) => {
    const targetIndex = clamp(Number(index) || 0, 0, Math.max(0, pdfPageCount - 1));
    const currentIndex = clamp(pageIndexRef.current, 0, Math.max(0, pdfPageCount - 1));
    const commitPdfPage = () => {
      setPageIndexSynced(targetIndex, options);
      if (flowMode === 'scroll') {
        scrollPdfPageIntoView(targetIndex);
        return;
      }
      resetPageModeScroll();
      window.requestAnimationFrame(resetPageModeScroll);
    };
    const deferred = triggerPdfPageEffect(targetIndex, currentIndex, commitPdfPage);
    if (deferred) return;
    commitPdfPage();
  }, [flowMode, pdfPageCount, resetPageModeScroll, scrollPdfPageIntoView, setPageIndexSynced, triggerPdfPageEffect]);
  const goPageIndex = useCallback((index, options = {}) => {
    comicScrollRestoreRef.current?.cancel?.();
    const targetIndex = clamp(Number(index) || 0, 0, Math.max(0, pageCount - 1));
    if (session?.type === 'pdf') {
      goPdfPage(targetIndex, options);
      return;
    }
    const commitPageIndex = () => {
            resetScrollZoomOffset();
      setPageIndexSynced(targetIndex, options);
      if (session?.type === 'epub' || session?.type === 'text') {
        visibleReaderIndexRef.current = targetIndex;
      }
      const node = scrollRef.current;
      if (!node) return;
      if (flowMode === 'scroll') {
        const selector = session?.type === 'comic'
          ? `[data-page-index="${targetIndex}"]`
          : `[data-reader-index="${targetIndex}"]`;
        const targetNode = node.querySelector?.(selector);
        targetNode?.scrollIntoView?.({ block: 'start' });
        if (session?.type === 'comic') {
            restoreSavedScrollPosition(session, 0, {
                pageIndex: targetIndex,
                offsetRatio: options.alignEnd ? 1 : 0,
            }, options.alignEnd);
        }
        return;
      }
      node.scrollTo?.({ top: 0 });
    };
    const currentIndex = clamp(pageIndexRef.current, 0, Math.max(0, pageCount - 1));
    const deferred = triggerReaderPageEffect(targetIndex, currentIndex, () => {
      commitPageIndex();
      window.requestAnimationFrame(() => scrollRef.current?.scrollTo?.({ top: 0 }));
    }) || triggerComicPageEffect(targetIndex, currentIndex, () => {
      commitPageIndex();
      window.requestAnimationFrame(() => scrollRef.current?.scrollTo?.({ top: 0 }));
    });
    if (deferred) return;
    commitPageIndex();
  }, [flowMode, goPdfPage, pageCount, resetScrollZoomOffset, restoreSavedScrollPosition, session, setPageIndexSynced, triggerComicPageEffect, triggerReaderPageEffect]);

  useEffect(() => {
    clearPageTurnRuntime();
    setPageTurn(current => current.active ? { ...EMPTY_PAGE_TURN, sequence: current.sequence } : current);
  }, [clearPageTurnRuntime, flowMode, readerSettings.pageEffect, readerSettings.epubStyle, readerSettings.epubOriginalTheme, readerSettings.epubOriginalVerticalPadding, readerSettings.epubOriginalHorizontalPadding, readingDirection, readingOpeningPages, session?.type, viewMode]);

    const detectViewerWebtoon = useCallback(async (targetSession, comicPages) => {
        const entry = webtoonDetectionRef.current;
        if (!entry || entry.sessionId !== targetSession.id) return 'paged';
        const decision = await entry.detector.detect(isCancelled => loadViewerWebtoonDecision({
            pages: comicPages,
            bookName: targetSession.fileName || '',
            readingDirection: entry.readingDirection,
            getPageUrl: async page => (await window.viewerAPI.getComicPage(targetSession.id, page.name)).dataUrl,
        }, isCancelled));
        if (webtoonDetectionRef.current === entry) {
            setWebtoonDecision(current => current?.sessionId === targetSession.id && current.decision === decision
                ? current : { sessionId: targetSession.id, decision });
        }
        return decision;
    }, []);

    useEffect(() => () => webtoonDetectionRef.current?.detector.dispose(), []);

    useEffect(() => {
        if (selectedFlowMode !== 'auto' || session?.type !== 'comic' || loading || pages.length === 0) return;
        void detectViewerWebtoon(session, pages);
    }, [detectViewerWebtoon, loading, pages, selectedFlowMode, session]);

    useLayoutEffect(() => {
        const previous = previousFlowPositionRef.current;
        previousFlowPositionRef.current = { sessionId: session?.id, flowMode, pageIndex: selectedPageIndex };
        if (session?.type !== 'comic' || loading || !readiveResumeReady
            || previous?.sessionId !== session.id || previous.flowMode === flowMode) return;
        if (flowMode === 'scroll') restoreCoverEditedScrollPage('comic', previous.pageIndex);
        else resetPageModeScroll();
    }, [flowMode, loading, readiveResumeReady, resetPageModeScroll, restoreCoverEditedScrollPage, selectedPageIndex, session]);

  const loadSession = useCallback(async nextSession => {
    if (!nextSession) return;
    persistCurrentPositionRef.current?.();
    cancelMotion();
    detachedRemoteTtsToken += 1;
    stopDetachedRemoteTtsAudio();
    const loadSequence = loadSequenceRef.current + 1;
    loadSequenceRef.current = loadSequence;
        comicScrollRestoreRef.current?.cancel?.();
        webtoonDetectionRef.current?.detector.dispose();
        webtoonDetectionRef.current = { sessionId: nextSession.id, readingDirection: '', detector: createWebtoonDetectionSession() };
        webtoonZoomRef.current = null;
        textLayoutPositionRef.current = null;
    const isCurrentLoad = () => loadSequenceRef.current === loadSequence;
    await readingLibraryConfigReadyRef.current;
    if (!isCurrentLoad()) return;
    setViewerSessionResolved(true);
    setInitialRenderLoading(true);
    setInitialRenderSequence(current => current + 1);
    setSession(nextSession);
        setWebtoonDecision(null);
        setReadiveResumeReady(false);
        setReadiveResumePending(null);
    setPages([]);
    setPageData({});
    setPageErrors({});
    setPageRatios({});
    setPageSizes({});
    clearDocumentFrame();
    setTextContent('');
    setEpubChapters([]);
    setTtsRequested(false);
    setEpubOriginalLayoutState({ key: '', layouts: {} });
    epubPositionPendingRef.current = null;
    epubStablePositionRef.current = null;
    pendingEpubJumpRef.current = null;
    pendingEpubSearchRef.current = null;
    setEpubToc([]);
    setEpubMetadata({});
    setEpubStylesheet('');
    setMeasuredEpubPagination(null);
    setFontGroups(current => normalizeFontGroups({ ...current, epub: [] }));
    setPdfToc([]);
    setHighlights([]);
    setComicSinglePageNames([]);
    setSelectionMenu(null);
    setBookSearchQuery('');
    setBookSearchResults([]);
    setBookSearchLoading(false);
    setActiveSearch(null);
    setImageLightbox(null);
    setBookmarkEditorOpen(false);
    setBookmarkMenuOpen(false);
    setViewerToast(null);
    lastPageHintRef.current = '';
    setError('');
    setLoading(true);
    setScrollPercent(0);
    clearPageTurnRuntime();
    setPageTurn(EMPTY_PAGE_TURN);
    visibleReaderIndexRef.current = 0;
    loadingPagesRef.current.clear();
    scrollRestoreTokenRef.current += 1;
    scrollRef.current?.scrollTo?.({ top: 0 });

    const localFileState = readReadingPosition(storageKey(nextSession, 'state'),
        key => readJson(key, null, readingLibraryPathsRef.current)) || {};
        let remoteFileState = null;
        try {
            remoteFileState = await window.viewerAPI?.getReadiveReadingState?.(nextSession.id);
        } catch {
            // An unavailable LAN record must not prevent opening the local book.
        }
        if (!isCurrentLoad()) return;
        const savedFileState = mergeReadiveResumeState(localFileState, remoteFileState);
        if (savedFileState !== localFileState && nextSession.type === 'epub') delete savedFileState.epubPosition;
        setReadiveResumePending({ sessionId: nextSession.id, state: savedFileState });
    setEpubOpeningState(nextSession.type === 'epub' ? { sessionId: nextSession.id, state: savedFileState } : null);
    const savedViewerPrefs = readJson(viewerPrefsKey(nextSession), {});
    const savedPrefs = { ...savedFileState, ...savedViewerPrefs };
    const savedPageIndex = Math.max(0, Number(savedFileState.pageIndex) || 0);
    setSelectedFlowMode(normalizeViewerFlowMode(savedPrefs.flowMode));
    setViewMode(savedPrefs.viewMode || 'fit');
    setZoom(clamp(Number(savedPrefs.zoom) || 100, ZOOM_MIN, ZOOM_MAX));
    setReadingDirection(savedPrefs.readingDirection === 'rtl' ? 'rtl' : 'ltr');
    setSpreadCoverFirst(savedPrefs.spreadCoverFirst !== false);
    setSlideNavOpen(savedPrefs.slideNavOpen !== false);
    setScrollSettings(normalizeScrollSettings(savedPrefs.scrollSettings));
    setReaderSettings(normalizeReaderSettings(savedPrefs.readerSettings || {}));
    setViewerBackground(normalizeViewerBackgroundSettings(savedPrefs.viewerBackground || {}));
    setBookmarks(readJson(storageKey(nextSession, 'bookmarks'), []));
    setHighlights(readJson(storageKey(nextSession, 'highlights'), []));
    setComicSinglePageNames(nextSession.type === 'comic' ? readJson(storageKey(nextSession, 'comic-flow'), []) : []);
    setPageIndexSynced(savedPageIndex);

    try {
      if (nextSession.type === 'comic') {
        const result = await window.viewerAPI.listComicPages(nextSession.id);
        if (!isCurrentLoad()) return;
        const listedPages = Array.isArray(result) ? result : (result.pages || []);
        if (webtoonDetectionRef.current?.sessionId === nextSession.id) {
            webtoonDetectionRef.current.readingDirection = Array.isArray(result) ? '' : result.readingDirection;
        }
        setPages(listedPages);
        setReadingDirection((savedPrefs.readingDirection || result.readingDirection) === 'rtl' ? 'rtl' : 'ltr');
        setPageIndexSynced(clamp(savedPageIndex, 0, Math.max(0, listedPages.length - 1)));
        if (savedPrefs.flowMode === 'auto') {
            await detectViewerWebtoon(nextSession, listedPages);
            if (!isCurrentLoad()) return;
        }
      } else if (nextSession.type === 'pdf') {
        const result = await window.viewerAPI.getDocumentData(nextSession.id);
        if (!isCurrentLoad()) return;
        const controller = new AbortController();
        documentAbortRef.current = controller;
        const loadedPdfDocument = await loadViewerPdfDocument(pdfjsLib, result.documentUrl, {
            ...viewerPdfResourceOptions(pdfWorkerUrl, { baseUrl: document.baseURI, development: import.meta.env.DEV }),
            signal: controller.signal,
            onLoadingTask: loadingTask => {
                if (isCurrentLoad()) pdfLoadingTaskRef.current = loadingTask;
            },
        });
        if (isCurrentLoad()) pdfLoadingTaskRef.current = null;
        if (!isCurrentLoad()) {
          loadedPdfDocument.destroy?.();
          return;
        }
        const initialPageIndex = clamp(savedPageIndex, 0, Math.max(0, loadedPdfDocument.numPages - 1));
        pdfDocumentRef.current = loadedPdfDocument;
        pdfPendingScrollRef.current = initialPageIndex;
        setPdfDocument(loadedPdfDocument);
        setPdfPageCount(loadedPdfDocument.numPages);
        setPageIndexSynced(initialPageIndex);
      } else if (nextSession.type === 'epub') {
        const result = await loadViewerEpub(window.viewerAPI, nextSession.id, isCurrentLoad);
        if (!isCurrentLoad()) return;
        const epubFontNames = uniqueFontNames(Array.isArray(result.fonts) ? result.fonts : []);
        setFontGroups(current => normalizeFontGroups({ ...current, epub: epubFontNames }));
        const savedReaderSettings = normalizeReaderSettings(savedPrefs.readerSettings || {});
        const savedFontFamily = String(savedPrefs.readerSettings?.fontFamily || '').trim();
        if (epubFontNames.length > 0 && (!savedFontFamily || savedFontFamily === DEFAULT_READER_SETTINGS.fontFamily)) {
          setReaderSettings(normalizeReaderSettings({
            ...savedReaderSettings,
            fontFamily: epubFontNames[0],
          }));
        }
        setEpubChapters(Array.isArray(result.chapters) ? result.chapters : []);
        setEpubToc(Array.isArray(result.toc) ? result.toc : []);
        setEpubMetadata(result.metadata && typeof result.metadata === 'object' ? result.metadata : {});
        setEpubStylesheet(typeof result.stylesheet === 'string' ? result.stylesheet : '');
      } else if (nextSession.type === 'text') {
        const result = await window.viewerAPI.getText(nextSession.id, { encoding: 'auto' });
        if (!isCurrentLoad()) return;
        setTextContent(result.text || '');
      } else if (nextSession.type !== 'audio') {
        setError(viewerText('viewer.common.unsupported_format', '지원하지 않는 형식입니다.'));
      }

    } catch (loadError) {
      if (isCurrentLoad() && loadError?.name !== 'AbortError') {
        setError(loadError.message || String(loadError));
      }
    } finally {
      if (isCurrentLoad() && nextSession.type !== 'pdf') documentAbortRef.current = null;
      if (isCurrentLoad()) setLoading(false);
    }
  }, [cancelMotion, clearDocumentFrame, clearPageTurnRuntime, detectViewerWebtoon, restoreSavedScrollPosition, setPageIndexSynced]);

    useEffect(() => {
        if (!session || readiveResumePending?.sessionId !== session.id || loading || !pageCountReadyForNavigation) return;
        const savedState = readiveResumePending.state;
        const restoredPageIndex = session.type === 'epub' && savedState.epubPosition
            ? resolveEpubReadingPosition(epubPages, savedState.epubPosition)
            : resolveReadiveResumePage(savedState, { type: session.type, pageCount, textPages, epubPages });
        setPageIndexSynced(restoredPageIndex);
        if (flowMode === 'scroll') {
            if (Number.isInteger(savedState.coverEditPageIndex) && ['comic', 'epub'].includes(session.type)) {
                restoreCoverEditedScrollPage(session.type, restoredPageIndex);
            } else {
                const savedComicPosition = !savedState.readiveLocator && savedState.comicScrollPosition?.pageIndex === restoredPageIndex
                    ? savedState.comicScrollPosition : null;
                restoreSavedScrollPosition(session, savedState.scrollPercent, normalizeComicScrollPosition(savedComicPosition, restoredPageIndex));
            }
        }
        setReadiveResumePending(null);
        setReadiveResumeReady(true);
    }, [epubPages, flowMode, loading, pageCount, pageCountReadyForNavigation, readiveResumePending, restoreCoverEditedScrollPage, restoreSavedScrollPosition, session, setPageIndexSynced, textPages]);

  const loadComicPage = useCallback(async (index, options = {}) => {
    if (!session || session.type !== 'comic' || index < 0 || index >= pages.length) return;
    const page = pages[index];
    if (!options.force && page?.pageUrl) return;
    if (!page || pageData[page.name] || loadingPagesRef.current.has(`${session.id}:${page.name}`)) return;
    const sequence = loadSequenceRef.current;
    const requestKey = `${session.id}:${page.name}`;
    loadingPagesRef.current.add(requestKey);
    try {
      const result = await window.viewerAPI.getComicPage(session.id, page.name);
      if (sequence !== loadSequenceRef.current) return;
      setPageData(prev => limitComicPageData({ ...prev, [page.name]: result.dataUrl }, page.name));
      setPageErrors(prev => {
        if (!prev[page.name]) return prev;
        const next = { ...prev };
        delete next[page.name];
        return next;
      });
    } catch (pageError) {
      if (sequence !== loadSequenceRef.current || pageError?.name === 'AbortError') return;
      setPageErrors(prev => ({
        ...prev,
        [page.name]: pageError.message || String(pageError),
      }));
    } finally {
      loadingPagesRef.current.delete(requestKey);
    }
  }, [pageData, pages, session]);

  loadComicPageRef.current = loadComicPage;

  useEffect(() => {
    const bootstrapSequence = loadSequenceRef.current;
    const currentSessionRequest = window.viewerAPI?.getCurrentSession?.();
    if (currentSessionRequest?.then) {
      currentSessionRequest
        .then(nextSession => {
          if (loadSequenceRef.current !== bootstrapSequence) return undefined;
          if (nextSession) return loadSession(nextSession);
          setViewerSessionResolved(true);
          setInitialRenderLoading(false);
          return undefined;
        })
        .catch(() => {
          if (loadSequenceRef.current !== bootstrapSequence) return;
          setViewerSessionResolved(true);
          setInitialRenderLoading(false);
        });
    } else {
      setViewerSessionResolved(true);
      setInitialRenderLoading(false);
    }
    const unsubscribe = window.viewerAPI?.onLoadSession?.(loadSession);
    window.viewerAPI?.listBundledFonts?.().then(bundled => {
      window.viewerAPI?.listSystemFonts?.().then(system => {
        const bundledNames = (bundled || []).map(font => font.family || font.name || font).filter(Boolean);
        const systemNames = (system || []).map(font => font.family || font.name || font).filter(Boolean);
        setFontGroups(current => normalizeFontGroups({
          ...current,
          bundled: uniqueFontNames([...bundledNames, ...(current.bundled || [])]).slice(0, 120),
          system: uniqueFontNames([...systemNames, ...(current.system || [])]).slice(0, 240),
        }));
      }).catch(() => {});
    }).catch(() => {});
    return () => unsubscribe?.();
  }, [loadSession]);

  useEffect(() => () => {
    loadSequenceRef.current += 1;
    clearPageTurnRuntime();
    clearDocumentFrame();
  }, [clearDocumentFrame, clearPageTurnRuntime]);

  useEffect(() => {
    if (session?.type !== 'pdf' || !pdfDocument || pdfPageCount <= 0) return;
    if (pdfPendingScrollRef.current == null) return;
    const pendingPageIndex = pdfPendingScrollRef.current;
    pdfPendingScrollRef.current = null;
    scrollPdfPageIntoView(pendingPageIndex);
  }, [pdfDocument, pdfPageCount, scrollPdfPageIntoView, session?.type]);

  useEffect(() => {
    if (session?.type !== 'pdf' || !pdfDocument) {
      setPdfToc([]);
      return undefined;
    }
    let canceled = false;
    const loadOutline = async () => {
      try {
        const outline = await pdfDocument.getOutline();
        if (!Array.isArray(outline) || canceled) {
          if (!canceled) setPdfToc([]);
          return;
        }
        const resolveDestinationPage = async dest => {
          try {
            const destination = typeof dest === 'string'
              ? await pdfDocument.getDestination(dest)
              : dest;
            const pageRef = Array.isArray(destination) ? destination[0] : null;
            if (!pageRef) return null;
            const resolvedIndex = await pdfDocument.getPageIndex(pageRef);
            return Number.isFinite(resolvedIndex) ? resolvedIndex : null;
          } catch {
            return null;
          }
        };
        const flattenOutline = async (items, depth = 0) => {
          const flattened = [];
          for (const item of items || []) {
            const pageIndexForItem = await resolveDestinationPage(item.dest);
            flattened.push({
              id: `${depth}-${flattened.length}-${item.title || ''}`,
              title: item.title || viewerText('viewer.common.untitled', '제목 없음'),
              pageIndex: pageIndexForItem,
              depth,
            });
            if (Array.isArray(item.items) && item.items.length > 0) {
              flattened.push(...await flattenOutline(item.items, depth + 1));
            }
          }
          return flattened;
        };
        const flattened = await flattenOutline(outline);
        if (!canceled) setPdfToc(flattened.filter(item => Number.isInteger(item.pageIndex)));
      } catch {
        if (!canceled) setPdfToc([]);
      }
    };
    loadOutline();
    return () => {
      canceled = true;
    };
  }, [pdfDocument, session?.type]);

    useEffect(() => {
        if (session?.type !== 'pdf' || !pdfDocument || selectedFlowMode !== 'auto') return undefined;
        let canceled = false;
        void scanViewerPdfPageRatios(pdfDocument, {
            initialRatios: pdfPageRatios,
            getCurrentIndex: () => pageIndexRef.current,
            isCancelled: () => canceled,
            onRatios: ratios => {
                if (!canceled) setPdfPageRatioState({ document: pdfDocument, ratios });
            },
        });
        return () => { canceled = true; };
    }, [pdfDocument, selectedFlowMode, session?.type]);

  useEffect(() => {
    const updateViewport = () => {
      const node = scrollRef.current;
      if (!node) return;
        const nextWidth = node.clientWidth || 900;
        const nextHeight = node.clientHeight || 700;
        const autoZoom = webtoonZoomRef.current;
        if (autoZoom?.active && !autoZoom.manual && !autoZoom.resizeAnchor
            && (autoZoom.viewportWidth !== nextWidth || autoZoom.viewportHeight !== nextHeight)) {
            autoZoom.resizeAnchor = createScrollZoomAnchor();
        }
        setReaderViewport(current => current.width === nextWidth && current.height === nextHeight
            ? current : { width: nextWidth, height: nextHeight });
    };
    updateViewport();
    const node = scrollRef.current;
    const observer = typeof ResizeObserver !== 'undefined' && node
      ? new ResizeObserver(updateViewport)
      : null;
    observer?.observe(node);
    window.addEventListener('resize', updateViewport);
    return () => {
      observer?.disconnect();
      window.removeEventListener('resize', updateViewport);
    };
  }, [createScrollZoomAnchor, session?.type]);

  useEffect(() => {
    setReaderPageFitScale(READER_PAGE_FIT_SCALE_DEFAULT);
  }, [
    epubChapters,
    flowMode,
    readerSettings.paperSize,
    readerSettings.fontFamily,
    readerSettings.fontScale,
    readerSettings.horizontalPadding,
    readerSettings.letterSpacing,
    readerSettings.lineHeightPercent,
    readerSettings.paragraphSpacing,
    readerSettings.showFooter,
    readerSettings.showHeader,
    readerSettings.textAlign,
    readerSettings.textDirection,
    readerSettings.verticalPadding,
    readerSettings.wrapMode,
    readerViewport.height,
    readerViewport.width,
    session?.id,
    session?.type,
    viewMode,
    zoom,
  ]);

  useEffect(() => {
    if (measuredEpubPagination?.key && measuredEpubPagination.key !== epubMeasurementKey) {
      setMeasuredEpubPagination(null);
    }
  }, [epubMeasurementKey, measuredEpubPagination?.key]);

  useLayoutEffect(() => {
    if (
      session?.type !== 'epub'
      || isOriginalEpub
      || flowMode === 'scroll'
      || epubMeasurementReady
      || epubMeasurementBlocks.length < 1
    ) {
      return undefined;
    }
    let canceled = false;
    let firstFrame = 0;
    let secondFrame = 0;
    const measureActualReaderBlocks = () => {
      if (canceled) return;
      const root = readerMeasureRef.current;
      const body = root?.querySelector?.('.viewer-reader-page-body');
      if (!root || !body) return;
      const bodyRect = body.getBoundingClientRect?.();
      if (!bodyRect || bodyRect.height <= 0) return;
      const headerNode = root.querySelector('[data-reader-measure-header]');
      const headerRect = headerNode?.getBoundingClientRect?.();
      const headerStyle = headerNode ? window.getComputedStyle(headerNode) : null;
      const headerHeight = headerRect
        ? headerRect.height
          + (Number.parseFloat(headerStyle?.marginTop || '0') || 0)
          + (Number.parseFloat(headerStyle?.marginBottom || '0') || 0)
        : 0;
      const pageContentHeight = Math.max(
        readerPageMetrics.lineAdvance * 4,
        bodyRect.height - headerHeight - READER_PAGE_BOTTOM_GUARD,
      );
      const measurements = [...root.querySelectorAll('[data-reader-measure-block-index]')]
        .map(node => {
          const index = Number(node.dataset.readerMeasureBlockIndex);
          const rect = node.getBoundingClientRect?.();
          if (!Number.isInteger(index) || !rect || rect.height <= 0) return null;
          const style = window.getComputedStyle(node);
          const marginTop = Number.parseFloat(style.marginTop || '0') || 0;
          const marginBottom = Number.parseFloat(style.marginBottom || '0') || 0;
          return {
            index,
            firstHeight: rect.height + marginBottom,
            outerHeight: rect.height + marginTop + marginBottom,
          };
        })
        .filter(Boolean)
        .sort((left, right) => left.index - right.index);
      if (measurements.length < 1) return;
      const nextPages = buildMeasuredReaderPages(epubMeasurementBlocks, measurements, { pageContentHeight });
      if (nextPages.length < 1) return;
      setMeasuredEpubPagination(current => {
        if (current?.key === epubMeasurementKey && current.pages?.length === nextPages.length) return current;
        return { key: epubMeasurementKey, pages: nextPages };
      });
    };
    firstFrame = window.requestAnimationFrame(() => {
      secondFrame = window.requestAnimationFrame(measureActualReaderBlocks);
    });
    return () => {
      canceled = true;
      window.cancelAnimationFrame(firstFrame);
      window.cancelAnimationFrame(secondFrame);
    };
  }, [
    epubMeasurementBlocks,
    epubMeasurementKey,
    epubMeasurementReady,
    isOriginalEpub,
    flowMode,
    readerPageMetrics.lineAdvance,
    session?.type,
  ]);

  useLayoutEffect(() => {
    if (isOriginalEpub || session?.type !== 'epub' || flowMode === 'scroll' || epubMeasurementReady || epubPages.length < 1) return undefined;
    let canceled = false;
    let firstFrame = 0;
    let secondFrame = 0;
    const measureRenderedPages = () => {
      if (canceled) return;
      const renderedPages = visibleRenderedEpubPages(scrollRef.current);
      if (renderedPages.length < 1) return;
      const pageUsages = renderedPages.map(pageNode => ({
        pageNode,
        sourceIndex: Number(pageNode.dataset.readerPageIndex),
        usage: readerPageNodeRenderUsage(pageNode, readerSettings.textDirection),
      }));
      const hasOverflow = pageUsages.some(entry => entry.usage.overflow);
      const hasRecoverableUnderfill = !hasOverflow && readerPageFitScale < READER_PAGE_FIT_SCALE_MAX && pageUsages.some(entry => {
        if (!Number.isInteger(entry.sourceIndex)) return false;
        if (entry.usage.fillRatio >= READER_RENDER_UNDERFILL_THRESHOLD) return false;
        const page = epubPages[entry.sourceIndex];
        const nextPage = epubPages[entry.sourceIndex + 1];
        if (!page || !nextPage || page.standaloneImage) return false;
        if (page.chapterIndex != null && nextPage.chapterIndex != null) {
          return page.chapterIndex === nextPage.chapterIndex;
        }
        return Boolean(page.name && nextPage.name && page.name === nextPage.name);
      });
      if (!hasOverflow && !hasRecoverableUnderfill) return;
      setReaderPageFitScale(current => {
        if (hasOverflow) {
          const nextScale = Math.max(READER_PAGE_FIT_SCALE_MIN, Number((current * READER_PAGE_FIT_SCALE_STEP).toFixed(3)));
          return nextScale < current ? nextScale : current;
        }
        const nextScale = Math.min(READER_PAGE_FIT_SCALE_MAX, Number((current * READER_PAGE_FIT_SCALE_RECOVERY_STEP).toFixed(3)));
        return nextScale > current ? nextScale : current;
      });
    };
    firstFrame = window.requestAnimationFrame(() => {
      secondFrame = window.requestAnimationFrame(measureRenderedPages);
    });
    return () => {
      canceled = true;
      window.cancelAnimationFrame(firstFrame);
      window.cancelAnimationFrame(secondFrame);
    };
  }, [
    epubPages,
    epubMeasurementReady,
    isOriginalEpub,
    flowMode,
    readerPageFitScale,
    readerSettings.textDirection,
    session?.type,
  ]);

  useEffect(() => {
    if ((!readingOpeningPages || readiveResumeReady) && pageCountReadyForNavigation && pageIndex >= pageCount) {
      setPageIndexSynced(pageCount - 1);
    }
  }, [pageCount, pageCountReadyForNavigation, pageIndex, readingOpeningPages, readiveResumeReady, setPageIndexSynced]);

    useLayoutEffect(() => {
        if (selectionMenu?.kind !== 'text-selection') return undefined;
        const toolbar = selectionToolbarRef.current;
        if (!toolbar) return undefined;
        const measure = () => setSelectionToolbarSize({ width: toolbar.offsetWidth, height: toolbar.offsetHeight });
        measure();
        const observer = new ResizeObserver(measure);
        observer.observe(toolbar);
        window.addEventListener('resize', measure);
        return () => {
            observer.disconnect();
            window.removeEventListener('resize', measure);
        };
    }, [selectionMenu?.kind]);

  useEffect(() => {
    selectionTtsRunRef.current += 1;
    setSelectionTtsLoading(false);
        setSelectionSubmenu(null);
  }, [selectionMenu]);

  useEffect(() => {
    if (!selectionMenu) return undefined;
    const closeSelectionMenu = event => {
      if (event.target?.closest?.('.viewer-context-menu, .viewer-selection-toolbar, .viewer-lookup-panel')) return;
      setSelectionMenu(null);
    };
    document.addEventListener('pointerdown', closeSelectionMenu);
    return () => document.removeEventListener('pointerdown', closeSelectionMenu);
  }, [selectionMenu]);

    useEffect(() => {
        if (!bookmarkMenuOpen) return undefined;
        const dismiss = event => {
            if (!event.target.closest?.('.viewer-bookmark-menu-wrap')) setBookmarkMenuOpen(false);
        };
        document.addEventListener('pointerdown', dismiss, true);
        window.addEventListener('blur', dismiss);
        return () => {
            document.removeEventListener('pointerdown', dismiss, true);
            window.removeEventListener('blur', dismiss);
        };
    }, [bookmarkMenuOpen]);

  useEffect(() => {
    if (!imageLightbox) return undefined;
    const handleImageLightboxKeyDown = event => {
      if (event.key === 'Escape') setImageLightbox(null);
    };
    document.addEventListener('keydown', handleImageLightboxKeyDown);
    return () => document.removeEventListener('keydown', handleImageLightboxKeyDown);
  }, [imageLightbox]);

  useEffect(() => {
    if (!lookupPanel) return undefined;
    const handleLookupKeyDown = event => {
      if (event.key === 'Escape') setLookupPanel(null);
    };
    document.addEventListener('keydown', handleLookupKeyDown);
    return () => document.removeEventListener('keydown', handleLookupKeyDown);
  }, [lookupPanel]);

  useEffect(() => {
    if (!session || session.type !== 'comic' || pages.length === 0) return;
    loadComicPageRef.current?.(pageIndex);
    loadComicPageRef.current?.(pageIndex + 1);
    if (flowMode === 'scroll') {
      for (let index = pageIndex; index < Math.min(pageIndex + 8, pages.length); index += 1) {
        loadComicPageRef.current?.(index);
      }
    }
  }, [flowMode, pageIndex, pages.length, session]);

  useEffect(() => {
    persistState();
  }, [persistState]);

  const moveAdjacentBook = useCallback(async direction => {
    const hasAdjacentBook = Number(direction) < 0 ? hasPreviousBook : hasNextBook;
    if (!session || !hasAdjacentBook || adjacentLoadingRef.current) return null;
    persistCurrentPositionRef.current?.();
        flushReadingActivity();
    cancelMotion();
    adjacentLoadingRef.current = true;
    setAdjacentLoading(true);
    try {
      const result = await window.viewerAPI.openAdjacent(session.id, direction);
      if (result?.session) await loadSession(result.session);
      return result?.session || null;
    } catch (adjacentError) {
      const message = adjacentError.message || String(adjacentError);
      if (message === 'No adjacent book.') return null;
      setError(message);
      if (session?.type === 'audio') throw adjacentError;
      return null;
    } finally {
      adjacentLoadingRef.current = false;
      setAdjacentLoading(false);
    }
  }, [cancelMotion, flushReadingActivity, hasNextBook, hasPreviousBook, loadSession, session]);

  const openAudioQueueItem = useCallback(async fileName => {
    if (!session || session.type !== 'audio' || adjacentLoadingRef.current) return null;
    adjacentLoadingRef.current = true;
    setAdjacentLoading(true);
    try {
      const result = await window.viewerAPI.openAudioQueueItem(session.id, fileName);
      if (result?.session) await loadSession(result.session);
      return result?.session || null;
    } catch (queueError) {
      setError(queueError.message || String(queueError));
      throw queueError;
    } finally {
      adjacentLoadingRef.current = false;
      setAdjacentLoading(false);
    }
  }, [loadSession, session]);

  const isComicLandscapePage = useCallback(index => {
    const page = pages[index];
    return Boolean(page?.name && (pageRatios[page.name] || 0) > 1);
  }, [pageRatios, pages]);

  const getStepSizeForIndex = useCallback(index => {
    if (flowMode !== 'spread') return 1;
    if (session?.type === 'pdf' && selectedFlowMode === 'auto') {
        return pdfAutoSpreadStepSize(index, pdfPageCount, pdfPageRatios);
    }
    if (session?.type !== 'comic') return 2;
    if (spreadCoverFirst && index === 0) return 1;
    if (isComicSinglePage(index) || isComicSinglePage(index + 1)) return 1;
    const current = pages[index];
    if (!current || isComicLandscapePage(index)) return 1;
    const next = pages[index + 1];
    if (!next || isComicLandscapePage(index + 1)) return 1;
    return 2;
  }, [flowMode, isComicLandscapePage, isComicSinglePage, pages, pdfPageCount, pdfPageRatios, selectedFlowMode, session?.type, spreadCoverFirst]);

  const isForwardBoundaryIndex = useCallback(index => {
    if (pageCount <= 0) return false;
    const targetIndex = clamp(Number(index) || 0, 0, Math.max(0, pageCount - 1));
    if (flowMode !== 'spread') return targetIndex >= pageCount - 1;
    const stepSizeResolver = session?.type === 'comic' || (session?.type === 'pdf' && selectedFlowMode === 'auto')
        ? getStepSizeForIndex : undefined;
    const currentStartIndex = resolveSpreadPageStartIndex(targetIndex, pageCount, stepSizeResolver);
    return adjacentSpreadPageStartIndex(
      currentStartIndex,
      1,
      pageCount,
      stepSizeResolver,
    ) === currentStartIndex;
  }, [flowMode, getStepSizeForIndex, pageCount, selectedFlowMode, session?.type]);

  useEffect(() => {
    if (!session || !hasNextBook || pageCount <= 0 || flowMode === 'scroll') return;
    const hintKey = `${session.id || session.filePath || ''}:${flowMode}:${pageCount}`;
    if (isForwardBoundaryIndex(pageIndex)) {
      if (lastPageHintRef.current !== hintKey) {
        lastPageHintRef.current = hintKey;
        showNextBookHint();
      }
      return;
    }
    if (lastPageHintRef.current === hintKey) lastPageHintRef.current = '';
  }, [flowMode, hasNextBook, isForwardBoundaryIndex, pageCount, pageIndex, session, showNextBookHint]);

  const resolveSpreadNavigationIndex = useCallback(targetPageIndex => {
    const targetIndex = clamp(Number(targetPageIndex) || 0, 0, Math.max(0, pageCount - 1));
    if (flowMode !== 'spread' || pageCount <= 1) return targetIndex;
    return resolveSpreadPageStartIndex(
      targetIndex,
      pageCount,
      session?.type === 'comic' || (session?.type === 'pdf' && selectedFlowMode === 'auto') ? getStepSizeForIndex : undefined,
    );
  }, [flowMode, getStepSizeForIndex, pageCount, selectedFlowMode, session?.type]);

  useLayoutEffect(() => {
    if (!['comic', 'pdf', 'epub', 'text'].includes(session?.type)) return;
    if (!pageCountReadyForNavigation) return;
    if (session.type === 'epub' && !readiveResumeReady) return;
        if (session.type === 'epub' && epubPositionPendingRef.current) return;
        if (session.type === 'text' && !loading && readiveResumeReady) {
            const previous = textLayoutPositionRef.current;
            const continuesPosition = previous?.sessionId === session.id
                && (previous.pages !== textPages
                    || (previous.pageIndex === pageIndex && previous.selectedPageIndex === selectedPageIndex));
            const offset = continuesPosition ? previous.offset : textOffsets[selectedPageIndex] || 0;
            if (continuesPosition && previous.pages !== textPages) {
                const resolvedIndex = textPageIndexAtOffset(textOffsets, offset);
                const targetIndex = flowMode === 'spread' ? Math.floor(resolvedIndex / 2) * 2 : resolvedIndex;
                textLayoutPositionRef.current = { sessionId: session.id, pages: textPages, pageIndex: targetIndex, selectedPageIndex: resolvedIndex, offset };
                if (pageIndex !== targetIndex || selectedPageIndex !== resolvedIndex) {
                    setPageIndexSynced(targetIndex, { selectedPageIndex: resolvedIndex });
                    return;
                }
            } else {
                textLayoutPositionRef.current = { sessionId: session.id, pages: textPages, pageIndex, selectedPageIndex, offset };
            }
        } else {
            textLayoutPositionRef.current = null;
        }
    if (flowMode !== 'spread') {
      const restoredPageIndex = clamp(selectedPageIndex, 0, Math.max(0, pageCount - 1));
      if (pageIndex !== restoredPageIndex) setPageIndexSynced(restoredPageIndex);
      return;
    }
    const retainsSelectedPage = session?.type === 'comic' || (session?.type === 'pdf' && selectedFlowMode === 'auto');
    const normalizationTargetPageIndex = retainsSelectedPage
      ? clamp(selectedPageIndex, 0, Math.max(0, pageCount - 1))
      : pageIndex;
    const normalizedPageIndex = resolveSpreadNavigationIndex(normalizationTargetPageIndex);
    if (normalizedPageIndex !== pageIndex) {
      if (
        retainsSelectedPage
        && pageTurnPendingRef.current
        && bookPageTurnTargetRef.current === pageIndex
      ) {
        bookPageTurnTargetRef.current = normalizedPageIndex;
      }
      setPageIndexSynced(normalizedPageIndex, {
        selectedPageIndex: retainsSelectedPage ? normalizationTargetPageIndex : pageIndex,
      });
    }
  }, [flowMode, loading, pageCount, pageCountReadyForNavigation, pageIndex, readiveResumeReady, resolveSpreadNavigationIndex, selectedFlowMode, selectedPageIndex, session, setPageIndexSynced, textOffsets, textPages]);

  const movePage = useCallback(delta => {
    comicScrollRestoreRef.current?.cancel?.();
        if (bookPageDragActiveRef.current) return;
    const currentIndex = clamp(pageIndexRef.current, 0, Math.max(0, pageCount - 1));
    if (readingOpeningPages) {
        pendingEpubJumpRef.current = null;
        if ((delta < 0 && currentIndex === 0 && openingGroup.start > 0)
            || (delta > 0 && isForwardBoundaryIndex(currentIndex) && openingGroup.start + openingGroup.chapters.length < epubChapters.length)) {
            deferEpubJump('step', delta);
            return;
        }
    }
    if (delta > 0 && pageCount > 0 && flowMode !== 'scroll' && isForwardBoundaryIndex(currentIndex)) {
      moveAdjacentBook(1);
      return;
    }
    if (flowMode === 'scroll') {
      const node = scrollRef.current;
      if (node) {
        const atScrollEnd = node.scrollTop + node.clientHeight >= node.scrollHeight - 2;
        if (delta > 0 && atScrollEnd) {
          moveAdjacentBook(1);
          return;
        }
        scrollByKeyboard(delta);
        if (delta > 0 && hasNextBook) {
          window.requestAnimationFrame(() => {
            if (node.scrollTop + node.clientHeight >= node.scrollHeight - 2) showNextBookHint();
          });
        }
      }
      return;
    }
    if (session?.type === 'pdf') {
      const size = flowMode === 'spread' ? 2 : 1;
      const automaticSpread = selectedFlowMode === 'auto' && flowMode === 'spread';
      const nextIndex = automaticSpread
        ? adjacentSpreadPageStartIndex(currentIndex, delta, pageCount, getStepSizeForIndex)
        : clamp(currentIndex + (delta > 0 ? size : -size), 0, Math.max(0, pageCount - 1));
      if (nextIndex === currentIndex) return;
      goPdfPage(nextIndex, {
        selectedPageIndex: automaticSpread && delta < 0
            ? adjacentSpreadSelectionIndex(currentIndex, delta, pageCount, getStepSizeForIndex)
            : nextIndex,
      });
      return;
    }
    const nextIndex = flowMode === 'spread'
      ? adjacentSpreadPageStartIndex(currentIndex, delta, pageCount, getStepSizeForIndex)
      : clamp(currentIndex + (delta > 0 ? 1 : -1), 0, Math.max(0, pageCount - 1));
    if (nextIndex === currentIndex) return;
    const nextSelectedPageIndex = flowMode === 'spread' && session?.type === 'comic' && delta < 0
      ? adjacentSpreadSelectionIndex(currentIndex, delta, pageCount, getStepSizeForIndex)
      : nextIndex;
    const commitPageIndex = () => {
      setPageIndexSynced(nextIndex, { selectedPageIndex: nextSelectedPageIndex });
      if (session?.type === 'epub' || session?.type === 'text') {
        visibleReaderIndexRef.current = nextIndex;
      }
      resetPageModeScroll();
      window.requestAnimationFrame(resetPageModeScroll);
    };
    const deferred = triggerReaderPageEffect(nextIndex, currentIndex, commitPageIndex)
      || triggerComicPageEffect(nextIndex, currentIndex, commitPageIndex);
    if (deferred) return;
    commitPageIndex();
  }, [deferEpubJump, epubChapters.length, flowMode, getStepSizeForIndex, goPdfPage, hasNextBook, isForwardBoundaryIndex, moveAdjacentBook, openingGroup, pageCount, readingOpeningPages, resetPageModeScroll, scrollByKeyboard, selectedFlowMode, session?.type, setPageIndexSynced, showNextBookHint, triggerComicPageEffect, triggerReaderPageEffect]);

  const handleFlipBookPageIndexChange = useCallback(nextIndex => {
    if (flowMode === 'scroll' || pageCount <= 0) return;
    const normalizedIndex = clamp(Number(nextIndex) || 0, 0, Math.max(0, pageCount - 1));
    if (pageTurnPendingRef.current && bookPageTurnTargetRef.current !== null) {
      if (bookPageTurnTargetRef.current !== normalizedIndex) return;
      if (pageTurnTimerRef.current) {
        window.clearTimeout(pageTurnTimerRef.current);
        pageTurnTimerRef.current = null;
      }
      bookPageTurnTargetRef.current = null;
      pageTurnPendingRef.current = false;
            bookPageDragActiveRef.current = false;
    }
    if (pageIndexRef.current === normalizedIndex) return;
    setPageIndexSynced(normalizedIndex);
    if (session?.type === 'epub' || session?.type === 'text') {
      visibleReaderIndexRef.current = normalizedIndex;
    }
    resetPageModeScroll();
  }, [flowMode, pageCount, resetPageModeScroll, session?.type, setPageIndexSynced]);

    const handleFlipBookDragStart = useCallback(target => {
        if (pageTurnPendingRef.current) return false;
        pageTurnPendingRef.current = true;
        bookPageTurnTargetRef.current = target;
        bookPageDragActiveRef.current = true;
        return true;
    }, []);
    const handleFlipBookDragCancel = useCallback(() => {
        if (bookPageDragActiveRef.current) clearPageTurnRuntime();
    }, [clearPageTurnRuntime]);

  const getFlipBookPageSize = useCallback((slots = 1, minimumWidth = 180) => {
    const normalizedSlots = Math.max(1, Number(slots) || 1);
    const width = Math.max(
      minimumWidth,
      Math.floor(((Number(readerViewport.width) || 900) - (READER_STAGE_PADDING * 2)) / normalizedSlots),
    );
    const height = Math.max(
      260,
      Math.floor((Number(readerViewport.height) || 700) - (READER_STAGE_PADDING * 2)),
    );
    return { width, height };
  }, [readerViewport.height, readerViewport.width]);

  const addBookmark = useCallback(() => {
    if (!session) return;
    const comicScrollPosition = session.type === 'comic' && flowMode === 'scroll'
        ? captureComicScrollPosition(scrollRef.current, pageIndex) : null;
    const bookmarkPageIndex = flowMode === 'scroll' && (session.type === 'epub' || session.type === 'text')
      ? clamp(visibleReaderIndexRef.current, 0, Math.max(0, pageCount - 1))
      : comicScrollPosition?.pageIndex ?? pageIndex;
    const visibleText = session.type === 'comic'
      ? pages[bookmarkPageIndex]?.basename || `Page ${bookmarkPageIndex + 1}`
      : splitSentences(
          session.type === 'epub'
            ? epubPages[bookmarkPageIndex]?.text || ''
            : session.type === 'text'
              ? textPages[bookmarkPageIndex] || ''
              : session.fileName,
        )[0] || session.fileName;
    const bookmark = {
      id: `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
      ...(!readingOpeningPages ? { pageIndex: bookmarkPageIndex } : {}),
      ...(session.type === 'epub' ? { epubPosition: captureCurrentEpubPosition(bookmarkPageIndex) } : {}),
      ...(comicScrollPosition ? { comicScrollPosition } : {}),
      scrollPercent,
      flowMode: selectedFlowMode,
      label: session.type === 'comic' || session.type === 'pdf'
        ? `${bookmarkPageIndex + 1}p - ${visibleText}`
        : visibleText.slice(0, 80),
      createdAt: new Date().toLocaleString(),
    };
    const next = [bookmark, ...bookmarks].slice(0, 30);
    setBookmarks(next);
    saveJson(storageKey(session, 'bookmarks'), next);
  }, [bookmarks, captureCurrentEpubPosition, epubPages, flowMode, pageCount, pageIndex, pages, readingOpeningPages, scrollPercent, selectedFlowMode, session, textPages]);

  const deleteBookmark = id => {
    if (!session) return;
    const next = bookmarks.filter(bookmark => bookmark.id !== id);
    setBookmarks(next);
    saveJson(storageKey(session, 'bookmarks'), next);
  };

  const clearBookmarks = () => {
    if (!session) return;
    setBookmarks([]);
    saveJson(storageKey(session, 'bookmarks'), []);
  };

  const goBookmark = bookmark => {
    if (deferEpubJump('bookmark', bookmark)) return;
    comicScrollRestoreRef.current?.cancel?.();
    cancelMotion();
        resetScrollZoomOffset();
        previousFlowPositionRef.current = null;
    const targetPageIndex = session?.type === 'epub' && bookmark.epubPosition
        ? resolveEpubReadingPosition(epubPages, bookmark.epubPosition)
        : clamp(Number(bookmark.pageIndex) || 0, 0, Math.max(0, pageCount - 1));
    clearPageTurnRuntime();
    setPageTurn(current => current.active ? { ...EMPTY_PAGE_TURN, sequence: current.sequence } : current);
    if (session?.type === 'pdf') {
      goPdfPage(targetPageIndex);
      setBookmarkMenuOpen(false);
      return;
    }
    if (session?.type === 'epub' && bookmark.epubPosition) {
        epubPositionPendingRef.current = { sessionId: session.id, position: bookmark.epubPosition, flowMode: bookmark.flowMode, scrollPercent: bookmark.scrollPercent };
    }
    setSelectedFlowMode(normalizeViewerFlowMode(bookmark.flowMode || selectedFlowMode));
    setPageIndexSynced(targetPageIndex);
    window.requestAnimationFrame(() => {
      const node = scrollRef.current;
      if (node && resolveViewerFlowMode(bookmark.flowMode || selectedFlowMode, readerViewport,
          session?.type === 'comic' && webtoonDecision?.sessionId === session.id && webtoonDecision.decision === 'scroll') === 'scroll') {
        if (Number.isInteger(bookmark.coverEditPageIndex) && ['comic', 'epub'].includes(session?.type)) {
            restoreCoverEditedScrollPage(session.type, targetPageIndex);
        } else if (session?.type === 'comic') {
            const savedComicPosition = bookmark.comicScrollPosition?.pageIndex === targetPageIndex ? bookmark.comicScrollPosition : null;
            restoreSavedScrollPosition(session, bookmark.scrollPercent, normalizeComicScrollPosition(savedComicPosition, targetPageIndex));
        } else node.scrollTop = ((node.scrollHeight - node.clientHeight) * (Number(bookmark.scrollPercent) || 0)) / 100;
      } else {
        node?.scrollTo?.({ top: 0 });
      }
    });
    setBookmarkMenuOpen(false);
  };

  const tocItems = useMemo(() => {
    if (session?.type === 'pdf') return pdfToc;
    if (session?.type === 'epub') {
      const pageIndexByChapterIndex = new Map();
      epubPages.forEach((page, index) => {
        if (Number.isInteger(page.chapterIndex) && !pageIndexByChapterIndex.has(page.chapterIndex)) {
          pageIndexByChapterIndex.set(page.chapterIndex, index);
        }
      });
      const sourceToc = epubToc.length > 0
        ? epubToc
        : epubChapters.map((chapter, index) => ({
          id: `epub-chapter-${index}`,
          title: chapter.title || chapter.name || `Page ${index + 1}`,
          chapterIndex: index,
        }));
      return sourceToc
        .map((item, index) => ({
          id: item.id || `epub-toc-${index}`,
          title: item.title || `Page ${index + 1}`,
          entryName: item.entryName || '',
          anchor: item.anchor || '',
          pageIndex: epubPageIndexByTarget.get(epubTargetKey(item.entryName, item.anchor || ''))
            ?? pageIndexByChapterIndex.get(item.chapterIndex),
          depth: item.depth || 0,
        }))
        .filter(item => readingOpeningPages || Number.isInteger(item.pageIndex));
    }
    if (session?.type === 'text') {
      return textPages
        .map((text, index) => {
          const firstLine = String(text || '').split(/\n+/).map(line => line.trim()).find(Boolean);
          if (!firstLine || firstLine.length > 80) return null;
          return {
            id: `text-toc-${index}`,
            title: firstLine,
            pageIndex: index,
            depth: 0,
          };
        })
        .filter(Boolean)
        .slice(0, 80);
    }
    return [];
  }, [epubChapters, epubPageIndexByTarget, epubPages, epubToc, pdfToc, readingOpeningPages, session?.type, textPages]);

  const activeTocId = useMemo(() => {
    if (tocItems.length === 0) return '';
    const currentPageIndex = clamp(selectedPageIndex, 0, Math.max(0, pageCount - 1));
    const sortedItems = [...tocItems]
      .filter(item => Number.isFinite(Number(item.pageIndex)))
      .sort((a, b) => Number(a.pageIndex) - Number(b.pageIndex));
    let activeItem = sortedItems[0];
    for (const item of sortedItems) {
      if (Number(item.pageIndex) > currentPageIndex) break;
      activeItem = item;
    }
    return activeItem?.id || '';
  }, [pageCount, selectedPageIndex, tocItems]);

  const navigationThumbnailSrc = useMemo(() => {
    if (session?.type === 'comic') {
      const firstPage = pages[0];
      return firstPage ? pageData[firstPage.name] || firstPage.pageUrl || '' : '';
    }
    if (session?.type === 'epub') {
      return firstImageSrcFromReaderBlocks(epubChapters.flatMap(chapter => chapter.blocks || []));
    }
    return '';
  }, [epubChapters, pageData, pages, session?.type]);

  const navigationAuthor = session?.type === 'epub' ? epubMetadata.author || '' : '';

  const performBookSearch = useCallback(async query => {
    const trimmedQuery = String(query || '').trim();
    setBookSearchQuery(trimmedQuery);
    setNavigationTab('search');
    setActiveSearch(null);
    pendingEpubSearchRef.current = readingOpeningPages && trimmedQuery ? trimmedQuery : null;
    if (pendingEpubSearchRef.current) {
        setBookSearchLoading(true);
        return;
    }
    if (!trimmedQuery || !session) {
      setBookSearchResults([]);
      setBookSearchLoading(false);
      return;
    }
    setBookSearchLoading(true);
    try {
      const nextResults = [];
      if (session.type === 'pdf' && pdfDocument) {
        for (let number = 1; number <= pdfPageCount; number += 1) {
          const page = await pdfDocument.getPage(number);
          const textContentForPage = await page.getTextContent();
          const text = textContentForPage.items.map(item => item.str || '').join(' ').replace(/\s+/g, ' ').trim();
          collectExactMatches(text, trimmedQuery).forEach(matchIndex => {
            nextResults.push({
              id: `pdf-search-${number}-${matchIndex}`,
              pageIndex: number - 1,
              text: trimmedQuery,
              snippet: snippetForMatch(text, matchIndex, trimmedQuery.length),
            });
          });
          if (nextResults.length >= 200) break;
        }
      } else if (session.type === 'epub' || session.type === 'text') {
        const readerItems = session.type === 'epub'
          ? epubPages
          : textReaderItems;
        readerItems.forEach((item, index) => {
          const text = plainTextFromReaderItem(item).replace(/\s+/g, ' ').trim();
          collectExactMatches(text, trimmedQuery).forEach(matchIndex => {
            nextResults.push({
              id: `${session.type}-search-${index}-${matchIndex}`,
              pageIndex: index,
              text: trimmedQuery,
              snippet: snippetForMatch(text, matchIndex, trimmedQuery.length),
            });
          });
        });
      }
      setBookSearchResults(nextResults.slice(0, 200));
    } catch {
      setBookSearchResults([]);
    } finally {
      setBookSearchLoading(false);
    }
  }, [epubPages, pdfDocument, pdfPageCount, readingOpeningPages, session, textReaderItems]);

  const goEpubInternalTarget = useCallback(target => {
    if (session?.type !== 'epub' || !target) return;
    const entryName = target.entryName || '';
    const anchor = target.anchor || '';
    const targetKey = epubTargetKey(entryName, anchor);
    const entryKey = epubTargetKey(entryName, '');
    const resolvedPageIndex = epubPageIndexByTarget.get(targetKey) ?? epubPageIndexByTarget.get(entryKey);
    if (!Number.isInteger(resolvedPageIndex) && deferEpubJump('link', target)) return;
    if (!Number.isInteger(resolvedPageIndex)) return;
    if (isOriginalEpub && flowMode === 'scroll') scrollRestoreTokenRef.current += 1;
    goPageIndex(resolveSpreadNavigationIndex(resolvedPageIndex), {
      selectedPageIndex: resolvedPageIndex,
    });
    if (flowMode !== 'scroll' || !anchor) return;
    if (isOriginalEpub) {
        const navigationToken = scrollRestoreTokenRef.current;
        const scrollToAnchor = attempt => {
            if (scrollRestoreTokenRef.current !== navigationToken) return;
            const root = scrollRef.current;
            const frame = root?.querySelector(`[data-reader-index="${resolvedPageIndex}"] .viewer-epub-original-frame`);
            const target = frame?.contentDocument?.getElementById(anchor);
            if (!target || frame.dataset.originalReady !== 'true') {
                if (attempt < 60) window.requestAnimationFrame(() => scrollToAnchor(attempt + 1));
                return;
            }
            const scale = frame.getBoundingClientRect().width / Math.max(1, frame.clientWidth);
            root.scrollTop += frame.getBoundingClientRect().top + target.getBoundingClientRect().top * scale - root.getBoundingClientRect().top;
        };
        window.requestAnimationFrame(() => scrollToAnchor(0));
        return;
    }
    window.requestAnimationFrame(() => {
      window.requestAnimationFrame(() => {
        const escapedAnchor = String(anchor).replace(/\\/g, '\\\\').replace(/"/g, '\\"');
        const anchorNode = scrollRef.current?.querySelector?.(`[data-epub-anchor="${escapedAnchor}"]`);
        anchorNode?.scrollIntoView?.({ block: 'start' });
      });
    });
  }, [deferEpubJump, epubPageIndexByTarget, flowMode, goPageIndex, isOriginalEpub, resolveSpreadNavigationIndex, session?.type]);

  const goNavigationPage = useCallback((targetPageIndex, { alignEnd = false } = {}) => {
    cancelMotion();
    if (session?.type === 'epub' && targetPageIndex && typeof targetPageIndex === 'object' && targetPageIndex.entryName) {
      goEpubInternalTarget(targetPageIndex);
      return;
    }
    const rawPageIndex = targetPageIndex && typeof targetPageIndex === 'object'
      ? targetPageIndex.pageIndex
      : targetPageIndex;
    const resolvedPageIndex = clamp(Number(rawPageIndex) || 0, 0, Math.max(0, pageCount - 1));
    goPageIndex(resolveSpreadNavigationIndex(resolvedPageIndex), {
        selectedPageIndex: resolvedPageIndex,
        alignEnd,
    });
  }, [cancelMotion, goEpubInternalTarget, goPageIndex, pageCount, resolveSpreadNavigationIndex, session?.type]);

    const goBoundaryPage = useCallback(delta => {
        if (deferEpubJump('boundary', delta)) return;
        cancelMotion();
        setAbsolutePageJumpSequence(current => current + 1);
        goNavigationPage(delta < 0 ? 0 : Math.max(0, pageCount - 1), { alignEnd: delta > 0 });
        if (flowMode === 'scroll') {
            window.requestAnimationFrame(() => {
                const node = scrollRef.current;
                node?.scrollTo?.({ top: delta < 0 ? 0 : node.scrollHeight, left: 0 });
            });
        }
    }, [cancelMotion, deferEpubJump, flowMode, goNavigationPage, pageCount]);

  const goSlideNavPage = useCallback(targetPageIndex => {
    cancelMotion();
    const resolvedPageIndex = clamp(Number(targetPageIndex) || 0, 0, Math.max(0, pageCount - 1));
    goPageIndex(resolveSpreadNavigationIndex(resolvedPageIndex));
  }, [cancelMotion, goPageIndex, pageCount, resolveSpreadNavigationIndex]);

  const goSearchResult = useCallback(result => {
    goNavigationPage(result.pageIndex);
    setActiveSearch({ pageIndex: result.pageIndex, text: result.text });
  }, [goNavigationPage]);

    useEffect(() => {
        const key = storageKey(session, 'highlights');
        if (!key) return undefined;
        const refreshHighlights = event => {
            if ((event.storageArea && event.storageArea !== window.localStorage) || (event.key !== null && event.key !== key)) return;
            try {
                const value = window.localStorage.getItem(key);
                const nextHighlights = value === null ? [] : JSON.parse(value);
                if (Array.isArray(nextHighlights)) setHighlights(nextHighlights);
            } catch {
                // Keep the current highlights when external storage is unavailable or invalid.
            }
        };
        window.addEventListener('storage', refreshHighlights);
        return () => window.removeEventListener('storage', refreshHighlights);
    }, [session?.filePath]);

  const saveHighlights = useCallback(nextHighlights => {
    setHighlights(nextHighlights);
    saveJson(storageKey(session, 'highlights'), nextHighlights);
  }, [session]);

  const addHighlightFromSelection = useCallback((color = DEFAULT_HIGHLIGHT_COLOR) => {
    if (!session || !selectionMenu?.text) return;
    const highlight = {
      id: `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
      text: selectionMenu.text,
      ...(!readingOpeningPages ? { pageIndex: selectionMenu.pageIndex } : {}),
      ...(session.type === 'epub' ? { epubPosition: { ...captureEpubReadingPosition(epubPages, selectionMenu.pageIndex), textQuote: selectionMenu.text.replace(/\s+/g, '').slice(0, 100) } } : {}),
      snippet: selectionMenu.snippet || selectionMenu.text,
      color: normalizeHighlightColor(color),
      createdAt: new Date().toLocaleString(),
    };
    saveHighlights([highlight, ...highlights].slice(0, 300));
    setNavigationTab('highlights');
    setNavigationPanelOpen(true);
    setSelectionMenu(null);
    clearNativeSelection();
  }, [clearNativeSelection, epubPages, highlights, readingOpeningPages, saveHighlights, selectionMenu, session]);

  const searchBookFromSelection = useCallback(() => {
    const text = selectionQueryText(selectionMenu?.text);
    if (!text || !supportsNavigationPanel) return;
    setNavigationPanelOpen(true);
    setNavigationTab('search');
    void performBookSearch(text);
    setSelectionMenu(null);
    clearNativeSelection();
    window.requestAnimationFrame(() => {
      navigationSearchInputRef.current?.focus?.();
      navigationSearchInputRef.current?.select?.();
    });
  }, [clearNativeSelection, performBookSearch, selectionMenu?.text, supportsNavigationPanel]);

    const copySelectionText = useCallback(async () => {
        if (!selectionMenu?.text) return;
        try {
            await navigator.clipboard.writeText(selectionMenu.text);
            showViewerToast(viewerText('viewer.context.copy_success', '텍스트를 복사했습니다.'), 'success');
            setSelectionMenu(null);
            clearNativeSelection();
        } catch {
            showViewerToast(viewerText('viewer.context.copy_failed', '텍스트를 복사할 수 없습니다.'), 'error');
        }
    }, [clearNativeSelection, selectionMenu?.text, showViewerToast]);

  const toggleComicSinglePageFromSelection = useCallback(() => {
    if (!session || session.type !== 'comic' || selectionMenu?.kind !== 'comic-flow') return;
    const targetPage = pages[selectionMenu.pageIndex];
    if (!targetPage?.name) return;
    setComicSinglePageNames(current => {
      const currentSet = new Set(current);
      if (currentSet.has(targetPage.name)) currentSet.delete(targetPage.name);
      else currentSet.add(targetPage.name);
      const next = [...currentSet];
      saveJson(storageKey(session, 'comic-flow'), next);
      return next;
    });
    setPageIndexSynced(selectionMenu.pageIndex);
    pageIndexRef.current = selectionMenu.pageIndex;
    resetPageModeScroll();
    window.requestAnimationFrame(resetPageModeScroll);
    setSelectionMenu(null);
  }, [pages, resetPageModeScroll, selectionMenu, session, setPageIndexSynced]);

  const deleteHighlight = useCallback(id => {
    saveHighlights(highlights.filter(highlight => highlight.id !== id));
  }, [highlights, saveHighlights]);

  const goHighlight = useCallback(highlight => {
    if (deferEpubJump('highlight', highlight)) return;
    const targetPageIndex = highlight.epubPosition && session?.type === 'epub' ? resolveEpubReadingPosition(epubPages, highlight.epubPosition) : highlight.pageIndex;
    goNavigationPage(targetPageIndex);
    setActiveSearch({ pageIndex: targetPageIndex, text: highlight.text });
  }, [deferEpubJump, epubPages, session?.type, goNavigationPage]);

  useEffect(() => {
    if (!epubOriginalReady || !readiveResumeReady || epubPositionPendingRef.current) return;
    const jump = pendingEpubJumpRef.current;
    pendingEpubJumpRef.current = null;
    if (jump && jump.sessionId === session?.id) {
        const actions = { step: movePage, boundary: goBoundaryPage, bookmark: goBookmark, highlight: goHighlight, link: goEpubInternalTarget };
        actions[jump.action](jump.value);
    }
    if (pendingEpubSearchRef.current) void performBookSearch(pendingEpubSearchRef.current);
  });

  const openNavigationSearch = useCallback(() => {
    if (!supportsNavigationPanel) return false;
    setNavigationPanelOpen(true);
    setNavigationTab('search');
    window.requestAnimationFrame(() => {
      navigationSearchInputRef.current?.focus?.();
      navigationSearchInputRef.current?.select?.();
    });
    return true;
  }, [supportsNavigationPanel]);

  const openNavigationToc = useCallback(() => {
    if (!supportsNavigationPanel) return false;
    setNavigationPanelOpen(true);
    setNavigationTab('toc');
    return true;
  }, [supportsNavigationPanel]);

  const openImageLightbox = useCallback(image => {
    if (!image?.src) return;
    setImageLightbox({
      src: image.src,
      alt: image.alt || '',
    });
  }, []);

  const openExternalLink = useCallback(async url => {
    const safeUrl = String(url || '').trim();
    if (!/^https?:\/\//i.test(safeUrl)) return;
    try {
      if (typeof window.viewerAPI?.openExternal === 'function') {
        await window.viewerAPI.openExternal(safeUrl);
        return;
      }
      if (window.confirm(viewerText('viewer.link.open_external_confirm', '브라우저에서 외부 링크를 열까요?', { url: safeUrl }))) {
        window.open(safeUrl, '_blank', 'noopener,noreferrer');
      }
    } catch {
      showViewerToast(viewerText('viewer.link.open_external_failed', '외부 링크를 열 수 없습니다.'), 'error');
    }
  }, [showViewerToast]);

  const openLookupWindow = useCallback((url, title) => {
    const safeUrl = String(url || '').trim();
    if (!/^https?:\/\//i.test(safeUrl)) return;
    if (isWebViewerMode()) {
      window.open(
        safeUrl,
        `bookmanager-lookup-${Date.now()}`,
        'popup=yes,width=920,height=680,noopener,noreferrer'
      )?.focus?.();
      return;
    }
    setLookupPanel({
      url: safeUrl,
      title: title || viewerText('viewer.lookup.title', '검색'),
    });
  }, [viewerLanguage]);

    const searchGoogleFromSelection = useCallback(() => {
        const text = selectionQueryText(selectionMenu?.text);
        if (!text) return;
        void openLookupWindow(
            `https://www.google.com/search?q=${encodeURIComponent(text)}`,
            viewerText('viewer.context.search_google', '구글 검색'),
        );
    }, [openLookupWindow, selectionMenu?.text, viewerLanguage]);

  const openSelectionDictionary = useCallback(provider => {
    const text = selectionQueryText(selectionMenu?.text);
    if (!text) return;
    const encodedText = encodeURIComponent(text);
    if (provider === 'wikipedia') {
        const language = ['ko', 'en', 'ja'].includes(viewerLanguage) ? viewerLanguage : 'ko';
        void openLookupWindow(
            `https://${language}.wikipedia.org/w/index.php?search=${encodedText}`,
            viewerText('viewer.context.dictionary_wikipedia', '위키피디아'),
        );
        return;
    }
    const url = provider === 'naver'
      ? `https://dict.naver.com/search.dict?query=${encodedText}`
      : `https://www.google.com/search?q=${encodeURIComponent(`define:${text}`)}`;
    const title = provider === 'naver'
      ? viewerText('viewer.context.dictionary_naver', 'Naver 사전')
      : viewerText('viewer.context.dictionary_google', 'Google 사전');
    void openLookupWindow(url, title);
  }, [openLookupWindow, selectionMenu?.text, viewerLanguage]);

  const openSelectionTranslation = useCallback(provider => {
    const text = selectionQueryText(selectionMenu?.text);
    if (!text) return;
    const targetLanguage = ['ko', 'en', 'ja'].includes(viewerLanguage) ? viewerLanguage : 'ko';
    const encodedText = encodeURIComponent(text);
    const url = provider === 'deepl'
      ? `https://www.deepl.com/translator#auto/${targetLanguage}/${encodedText}`
      : `https://translate.google.com/?sl=auto&tl=${targetLanguage}&text=${encodedText}&op=translate`;
    const title = provider === 'deepl'
      ? viewerText('viewer.context.translate_deepl', 'DeepL 번역')
      : viewerText('viewer.context.translate_google', 'Google 번역');
    void openLookupWindow(url, title);
  }, [openLookupWindow, selectionMenu?.text, viewerLanguage]);

  const speakSelectionText = useCallback(async () => {
    if (selectionTtsLoading) return;
    const text = typeof selectionMenu?.ttsText === 'string' ? selectionMenu.ttsText : normalizeTtsText(selectionMenu?.text, true);
    if (!text) {
      showViewerToast(viewerText('viewer.tts.no_text', '읽을 텍스트가 없습니다.'), 'warning');
      return;
    }
    const sourceSelectionMenu = selectionMenu;
    epubAudioPlayer.pause();
    const runId = selectionTtsRunRef.current + 1;
    selectionTtsRunRef.current = runId;
    setSelectionTtsLoading(true);
    const finishSelectionTtsLoading = () => {
      if (selectionTtsRunRef.current === runId) setSelectionTtsLoading(false);
    };
    try {
      const settings = normalizeTtsSettings(readJson(VIEWER_TTS_SETTINGS_KEY, DEFAULT_TTS_SETTINGS));
        const reportSelectionTtsUsage = model => {
            if (selectionTtsRunRef.current !== runId || session?.preview) return;
            reportViewerTtsUsage({ sessionId: session?.id, engine: settings.engine, model });
        };
        const handleSelectionTtsPlaybackStart = () => {
            if (selectionTtsRunRef.current !== runId) return;
            if (settings.engine === 'system') reportSelectionTtsUsage();
            setSelectionTtsLoading(false);
            setSelectionMenu(current => current === sourceSelectionMenu ? null : current);
            clearNativeSelection();
        };
      if (isRemoteTtsEngine(settings.engine)) {
        window.speechSynthesis?.cancel?.();
        try {
          await speakDetachedRemoteTts(
            text,
            settings,
            showViewerToast,
            viewerLanguage,
            handleSelectionTtsPlaybackStart,
            () => selectionTtsRunRef.current === runId,
            true,
            reportSelectionTtsUsage,
          );
        } finally {
          finishSelectionTtsLoading();
        }
        return;
      }
      const synth = window.speechSynthesis;
      if (!synth || typeof window.SpeechSynthesisUtterance !== 'function') {
        finishSelectionTtsLoading();
        showViewerToast(viewerText('viewer.tts.error', 'TTS 재생 중 오류가 발생했습니다.'), 'error');
        return;
      }
      const voices = synth.getVoices?.() || [];
      const selectedVoice = voices.find(voice => (
        systemVoiceMatchesLanguage(voice, viewerLanguage)
        && (voice.voiceURI === settings.voiceURI || voice.name === settings.voiceURI)
      ));
      const utterance = new window.SpeechSynthesisUtterance(text);
      if (selectedVoice) utterance.voice = selectedVoice;
      utterance.lang = selectedVoice?.lang || viewerLanguage;
      utterance.rate = settings.rate;
      utterance.volume = 1;
      utterance.onstart = handleSelectionTtsPlaybackStart;
      utterance.onend = finishSelectionTtsLoading;
      utterance.onerror = () => {
        finishSelectionTtsLoading();
        showViewerToast(viewerText('viewer.tts.error', 'TTS 재생 중 오류가 발생했습니다.'), 'error');
      };
      synth.cancel?.();
      synth.speak(utterance);
    } catch {
      finishSelectionTtsLoading();
      showViewerToast(viewerText('viewer.tts.error', 'TTS 재생 중 오류가 발생했습니다.'), 'error');
    }
    }, [clearNativeSelection, epubAudioPlayer.pause, selectionMenu, selectionTtsLoading, session?.id, session?.preview, showViewerToast, viewerLanguage]);

  const isViewerInteractiveTarget = useCallback(target => {
    const targetName = target?.tagName?.toLowerCase();
    if (['input', 'select', 'textarea', 'button', 'a'].includes(targetName)) return true;
    if (target?.isContentEditable) return true;
    return Boolean(target?.closest?.(
      '.viewer-toolbar, .viewer-position, .viewer-slide-nav, .viewer-dropdown, .viewer-bookmark-menu, .viewer-modal-backdrop, .viewer-image-lightbox-backdrop, .viewer-settings-panel, .viewer-navigation-panel, .viewer-context-menu, .viewer-selection-toolbar, .viewer-lookup-panel, .viewer-zoom-menu, .viewer-tts-menu, .viewer-scroll-menu, .viewer-scroll-options, .viewer-epub-audio-controls, .viewer-epub-audio-inline, .viewer-epub-inline-media'
    ));
  }, []);

  const isViewerShortcutBlockedTarget = useCallback(target => {
    const targetName = target?.tagName?.toLowerCase();
    if (['input', 'select', 'textarea'].includes(targetName)) return true;
    if (target?.isContentEditable) return true;
    return Boolean(target?.closest?.(
      '[contenteditable="true"], [role="textbox"], .viewer-slide-nav, .viewer-dropdown-menu, .viewer-bookmark-menu, .viewer-modal-backdrop, .viewer-image-lightbox-backdrop, .viewer-settings-panel, .viewer-navigation-panel, .viewer-context-menu, .viewer-selection-toolbar, .viewer-lookup-panel, .viewer-zoom-menu, .viewer-tts-menu, .viewer-scroll-menu, .viewer-scroll-options, .viewer-epub-audio-controls, .viewer-epub-audio-inline, .viewer-epub-inline-media'
    ));
  }, []);

  const showTextSelectionToolbar = useCallback(({ clientX, clientY, target } = {}) => {
    if (!(session?.type === 'epub' || session?.type === 'text' || session?.type === 'pdf')) return false;
    if (isViewerInteractiveTarget(target)) return false;
    const originalFrame = target?.closest?.('.viewer-epub-original-frame');
    const selection = originalFrame?.contentWindow?.getSelection?.() || window.getSelection?.();
    const selectedText = String(selection?.toString?.() || '').replace(/\s+/g, ' ').trim();
    if (!selection || !selectedText || selection.rangeCount < 1) {
      setSelectionMenu(current => current?.kind === 'text-selection' ? null : current);
      return false;
    }
    const anchorElement = elementFromDomNode(selection.anchorNode);
    const focusElement = elementFromDomNode(selection.focusNode);
    const viewerNode = scrollRef.current;
    if (!viewerNode || (!originalFrame && !viewerNode.contains(anchorElement) && !viewerNode.contains(focusElement))) return false;
    const pageNode = originalFrame?.closest('[data-reader-index], [data-reader-page-index]') || closestSelectionPageNode(selection, target);
    const selectedPageIndex = pageIndexFromSelectionNode(pageNode, pageIndex);
    const point = originalFrame ? { x: clientX, y: clientY } : selectionFocusPoint(selection, { x: clientX, y: clientY });
    const position = selectionToolbarPosition(point);
    setSelectionMenu({
      kind: 'text-selection',
        ...position,
      text: selectedText,
      ttsText: selectionEpubTtsText(selection),
      pageIndex: clamp(selectedPageIndex, 0, Math.max(0, pageCount - 1)),
      snippet: selectedText.slice(0, 120),
    });
    return true;
  }, [isViewerInteractiveTarget, pageCount, pageIndex, session?.type]);

  const handleContentContextMenu = useCallback(event => {
    if (suppressContextMenuRef.current) {
      suppressContextMenuRef.current = false;
      event.preventDefault();
      return;
    }
    if (isViewerInteractiveTarget(event.target)) return;
    if (session?.type === 'comic' && flowMode === 'spread') {
      const pageNode = event.target?.closest?.('[data-page-index]');
      const rawPageIndex = pageNode?.getAttribute?.('data-page-index');
      const selectedPageIndex = Number(rawPageIndex);
      const selectedPage = Number.isFinite(selectedPageIndex) ? pages[selectedPageIndex] : null;
      if (!selectedPage) return;
      event.preventDefault();
      setSelectionMenu({
        kind: 'comic-flow',
        x: event.clientX,
        y: event.clientY,
        pageIndex: clamp(selectedPageIndex, 0, Math.max(0, pageCount - 1)),
        pageName: selectedPage.name,
        isSinglePage: isComicSinglePage(selectedPageIndex),
      });
      return;
    }
    if (!(session?.type === 'epub' || session?.type === 'text' || session?.type === 'pdf')) return;
    const selectedText = String(window.getSelection?.()?.toString?.() || '').replace(/\s+/g, ' ').trim();
    if (!selectedText) {
      setSelectionMenu(null);
      return;
    }
    event.preventDefault();
    showTextSelectionToolbar({
      clientX: event.clientX,
      clientY: event.clientY,
      target: event.target,
    });
  }, [flowMode, isComicSinglePage, isViewerInteractiveTarget, pageCount, pages, session?.type, showTextSelectionToolbar]);

  const handleScroll = () => {
    const node = scrollRef.current;
    if (!node) return;
        if (autoScrolling) {
            const now = window.performance.now();
            if (now - autoScrollUpdateTimeRef.current < 100) return;
            autoScrollUpdateTimeRef.current = now;
        }
    const max = Math.max(1, node.scrollHeight - node.clientHeight);
    const percent = clamp((node.scrollTop / max) * 100, 0, 100);
    let nextVisiblePageIndex = pageIndexRef.current;
    setScrollPercent(percent);
    if (session?.type === 'pdf' && pdfPageCount > 0) {
      const pageNodes = [...node.querySelectorAll('[data-pdf-page-index]')];
      const viewportTop = node.getBoundingClientRect().top;
      const probeY = viewportTop + Math.min(220, Math.max(80, node.clientHeight * 0.28));
      const visiblePage = pageNodes.find(pageNode => {
        const rect = pageNode.getBoundingClientRect();
        return rect.top <= probeY && rect.bottom >= probeY;
      }) || pageNodes.find(pageNode => pageNode.getBoundingClientRect().bottom > viewportTop + 48);
      const index = Number(visiblePage?.getAttribute('data-pdf-page-index'));
      if (Number.isFinite(index)) {
        nextVisiblePageIndex = clamp(index, 0, Math.max(0, pdfPageCount - 1));
        setPageIndexSynced(nextVisiblePageIndex);
      }
    } else if (flowMode === 'scroll' && session?.type === 'comic' && pages.length > 0) {
      const imageNodes = [...node.querySelectorAll('[data-page-index]')];
      const firstVisible = imageNodes.find(img => img.getBoundingClientRect().bottom > 48);
      const index = Number(firstVisible?.getAttribute('data-page-index'));
      if (Number.isFinite(index)) {
        nextVisiblePageIndex = index;
        setPageIndexSynced(index);
      }
    } else if (flowMode === 'scroll' && (session?.type === 'epub' || session?.type === 'text')) {
      const readerNodes = [...node.querySelectorAll('[data-reader-index]')];
      const firstVisible = readerNodes.find(section => section.getBoundingClientRect().bottom > 48);
      const index = Number(firstVisible?.getAttribute('data-reader-index'));
      if (Number.isFinite(index)) {
        nextVisiblePageIndex = index;
        visibleReaderIndexRef.current = index;
        setPageIndexSynced(index);
      }
    }
    if (flowMode === 'scroll' && hasNextBook && pageCount > 0) {
      const hintKey = `${session?.id || session?.filePath || ''}:scroll:${pageCount}`;
      const atScrollEnd = node.scrollTop + node.clientHeight >= node.scrollHeight - 2;
      if (atScrollEnd && lastPageHintRef.current !== hintKey) {
        lastPageHintRef.current = hintKey;
        showNextBookHint();
      } else if (!atScrollEnd && lastPageHintRef.current === hintKey) {
        lastPageHintRef.current = '';
      }
    }
    if (flowMode === 'scroll') {
      persistScrollState(percent, nextVisiblePageIndex);
    }
  };
    useEffect(() => {
        if (previousAutoScrollingRef.current && !autoScrolling) handleScroll();
        previousAutoScrollingRef.current = autoScrolling;
    }, [autoScrolling]);

  const handleWheel = useCallback(event => {
    const wheelDelta = Math.abs(event.deltaY) >= Math.abs(event.deltaX) ? event.deltaY : event.deltaX;
    if (!wheelDelta) return;
    const eventButtons = Number(event.buttons) || 0;
    const activeWheelButtons = eventButtons || wheelButtonStateRef.current;
    const zoomByWheelCombination = isShortcutModifierEvent(event) || Boolean(activeWheelButtons & WHEEL_ZOOM_BUTTON_MASK);
    if (zoomByWheelCombination) {
      event.preventDefault();
      event.stopPropagation();
      if (activeWheelButtons & 2) suppressContextMenuRef.current = true;
      adjustZoomAtPoint(wheelDelta < 0 ? zoomStep : -zoomStep, event);
      return;
    }
    if (flowMode === 'scroll') {
        handleScrollWheel(event);
        return;
    }
    event.preventDefault();
    event.stopPropagation();
    resetPageModeScroll();
    if (wheelDelta > 0) movePage(1);
    else if (wheelDelta < 0) movePage(-1);
    window.requestAnimationFrame(resetPageModeScroll);
  }, [adjustZoomAtPoint, flowMode, handleScrollWheel, movePage, resetPageModeScroll, zoomStep]);

    useEffect(() => {
        const node = scrollRef.current;
        if (!node) return;
        node.addEventListener('wheel', handleWheel, { passive: false });
        return () => node.removeEventListener('wheel', handleWheel);
    }, [handleWheel, session?.type]);

  const toggleFullscreen = useCallback(() => {
    const fullscreenRequest = window.viewerAPI?.toggleFullscreen?.();
    fullscreenRequest?.then?.(state => {
      if (typeof state?.fullscreen === 'boolean') {
        setIsFullscreen(state.fullscreen);
      }
    })
      .catch?.(() => {});
  }, []);

  const handleContentDoubleClick = useCallback(event => {
    if (isViewerInteractiveTarget(event.target)) return;
    event.preventDefault();
    toggleFullscreen();
  }, [isViewerInteractiveTarget, toggleFullscreen]);

    const handleContentMiddleClick = useCallback(event => {
        if (event.button !== 1 || isViewerInteractiveTarget(event.target)) return;
        if (event.target?.closest?.('a, button, input, select, textarea, [contenteditable], [role="textbox"]')) return;
        event.preventDefault();
        event.stopPropagation();
        if (event.type === 'auxclick') toggleFullscreen();
    }, [isViewerInteractiveTarget, toggleFullscreen]);

  const getDragPanTarget = useCallback(target => {
    if (!(session?.type === 'comic' || session?.type === 'pdf')) return null;
    if (target?.closest?.('.viewer-pdf-text-layer')) return null;
    return target?.closest?.('.viewer-comic-image, .viewer-comic-tiled-page, .viewer-pdf-canvas-wrap') || null;
  }, [session?.type]);

  const isDragPanTarget = useCallback(target => Boolean(getDragPanTarget(target)), [getDragPanTarget]);

  const endDragPan = useCallback(event => {
    const state = dragPanRef.current;
    if (!state.active) return;
    const node = scrollRef.current;
    state.active = false;
    state.pointerId = null;
    node?.classList.remove('is-drag-panning');
    if (event?.pointerId != null && node?.hasPointerCapture?.(event.pointerId)) {
      node.releasePointerCapture(event.pointerId);
    }
  }, []);

  const handleDragPanPointerDown = useCallback(event => {
    if (event.button !== 0 || !isDragPanTarget(event.target)) return;
    const node = scrollRef.current;
    if (!node) return;
    const panTarget = getDragPanTarget(event.target);
    const { canPanX, canPanY } = dragPanOverflowStateForTarget(node, panTarget);
    if (!canPanX && !canPanY) return;
        const translation = node.style.getPropertyValue('--viewer-zoom-translate').split(/\s+/).map(value => Number.parseFloat(value) || 0);
    dragPanRef.current = {
      active: true,
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      scrollLeft: node.scrollLeft,
      scrollTop: node.scrollTop,
            translateX: translation[0] || 0,
            translateY: translation[1] || 0,
    };
    node.classList.add('is-drag-panning');
    node.setPointerCapture?.(event.pointerId);
    event.preventDefault();
  }, [getDragPanTarget, isDragPanTarget]);

  const handleDragPanPointerMove = useCallback(event => {
    const state = dragPanRef.current;
    if (!state.active || state.pointerId !== event.pointerId) return;
    const node = scrollRef.current;
    if (!node) return;
        const nextScrollLeft = state.scrollLeft - (event.clientX - state.startX);
        const nextScrollTop = state.scrollTop - (event.clientY - state.startY);
        node.scrollLeft = nextScrollLeft;
        node.scrollTop = nextScrollTop;
        if (state.translateX || state.translateY) {
            const translateX = clamp(state.translateX + node.scrollLeft - nextScrollLeft, Math.min(0, state.translateX), Math.max(0, state.translateX));
            const translateY = clamp(state.translateY + node.scrollTop - nextScrollTop, Math.min(0, state.translateY), Math.max(0, state.translateY));
            node.style.setProperty('--viewer-zoom-translate', `${translateX}px ${translateY}px`);
        }
    event.preventDefault();
  }, []);

  const releaseSwipePointerCapture = useCallback(event => {
    if (event?.pointerId == null) return;
    try {
      if (event.currentTarget?.hasPointerCapture?.(event.pointerId)) {
        event.currentTarget.releasePointerCapture(event.pointerId);
      }
    } catch {
      // Pointer capture can already be released by the browser.
    }
  }, []);

  const cancelSwipeGesture = useCallback(event => {
    const state = swipeGestureRef.current;
    if (!state || state.pointerId !== event?.pointerId) return;
    swipeGestureRef.current = null;
    releaseSwipePointerCapture(event);
  }, [releaseSwipePointerCapture]);

    const canStartFlipBookDrag = useCallback(event => {
        if (loading || initialRenderLoading || pageTurnPendingRef.current || isViewerInteractiveTarget(event.target)) return false;
        if (helpOpen || bookmarkEditorOpen || bookmarkMenuOpen || settingsOpen || navigationPanelOpen || selectionMenu || imageLightbox || lookupPanel) return false;
        const panTarget = getDragPanTarget(event.target);
        const { canPanX, canPanY } = dragPanOverflowStateForTarget(scrollRef.current, panTarget);
        return !canPanX && !canPanY;
    }, [bookmarkEditorOpen, bookmarkMenuOpen, getDragPanTarget, helpOpen, imageLightbox, initialRenderLoading, isViewerInteractiveTarget, loading, lookupPanel, navigationPanelOpen, selectionMenu, settingsOpen]);

  const handleSwipePointerDown = useCallback(event => {
    if (!event.isPrimary) return;
    if (event.pointerType !== 'touch' && event.pointerType !== 'pen') return;
    if (swipeGestureRef.current?.active) return;
    if (dragPanRef.current.active || isViewerInteractiveTarget(event.target)) return;
    if (pageCount <= 1 && !hasNextBook) return;
    if (helpOpen || bookmarkEditorOpen || bookmarkMenuOpen || settingsOpen || navigationPanelOpen || selectionMenu || imageLightbox || lookupPanel) return;
    swipeGestureRef.current = {
      active: true,
      source: 'pointer',
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      startedAt: window.performance?.now?.() || Date.now(),
      cancelled: false,
    };
    try {
      event.currentTarget?.setPointerCapture?.(event.pointerId);
    } catch {
      // Some embedded surfaces reject capture; swipe can still finish if pointerup reaches the content.
    }
  }, [bookmarkEditorOpen, bookmarkMenuOpen, hasNextBook, helpOpen, imageLightbox, isViewerInteractiveTarget, lookupPanel, navigationPanelOpen, pageCount, selectionMenu, settingsOpen]);

  const handleSwipePointerMove = useCallback(event => {
    const state = swipeGestureRef.current;
    if (!state?.active || state.source !== 'pointer' || state.pointerId !== event.pointerId) return;
    if (dragPanRef.current.active) {
      state.cancelled = true;
      return;
    }
    const dx = event.clientX - state.startX;
    const dy = event.clientY - state.startY;
    const absX = Math.abs(dx);
    const absY = Math.abs(dy);
    if (absY >= SWIPE_MIN_DISTANCE && absY > absX) {
      state.cancelled = true;
      return;
    }
    if (absX >= 12 && absX > absY * SWIPE_AXIS_LOCK_RATIO) {
      event.preventDefault();
    }
  }, []);

  const handleSwipePointerUp = useCallback(event => {
    const state = swipeGestureRef.current;
    if (!state?.active || state.source !== 'pointer' || state.pointerId !== event.pointerId) return;
    swipeGestureRef.current = null;
    releaseSwipePointerCapture(event);
    const dx = event.clientX - state.startX;
    const dy = event.clientY - state.startY;
    const absX = Math.abs(dx);
    const absY = Math.abs(dy);
    const elapsed = (window.performance?.now?.() || Date.now()) - state.startedAt;
    if (state.cancelled || dragPanRef.current.active) return;
    if (elapsed > SWIPE_MAX_DURATION) return;
    if (absX < SWIPE_MIN_DISTANCE || absX <= absY * SWIPE_AXIS_LOCK_RATIO) return;
    event.preventDefault();
    event.stopPropagation();
    resetPageModeScroll();
    const visualDelta = dx < 0 ? 1 : -1;
    const navigationDelta = readingDirection === 'rtl' ? -visualDelta : visualDelta;
    movePage(navigationDelta);
    window.requestAnimationFrame(resetPageModeScroll);
  }, [movePage, readingDirection, releaseSwipePointerCapture, resetPageModeScroll]);

  const handleTouchSwipeStart = useCallback(event => {
    if (event.touches.length !== 1) return;
    if (swipeGestureRef.current?.active) return;
    if (dragPanRef.current.active || isViewerInteractiveTarget(event.target)) return;
    if (pageCount <= 1 && !hasNextBook) return;
    if (helpOpen || bookmarkEditorOpen || bookmarkMenuOpen || settingsOpen || navigationPanelOpen || selectionMenu || imageLightbox || lookupPanel) return;
    const touch = event.touches[0];
    swipeGestureRef.current = {
      active: true,
      source: 'touch',
      touchId: touch.identifier,
      pointerId: `touch:${touch.identifier}`,
      startX: touch.clientX,
      startY: touch.clientY,
      startedAt: window.performance?.now?.() || Date.now(),
      cancelled: false,
    };
  }, [bookmarkEditorOpen, bookmarkMenuOpen, hasNextBook, helpOpen, imageLightbox, isViewerInteractiveTarget, lookupPanel, navigationPanelOpen, pageCount, selectionMenu, settingsOpen]);

  const handleTouchSwipeMove = useCallback(event => {
    const state = swipeGestureRef.current;
    if (!state?.active || state.source !== 'touch') return;
    if (event.touches.length !== 1 || dragPanRef.current.active) {
      state.cancelled = true;
      return;
    }
    const touch = [...event.touches].find(item => item.identifier === state.touchId);
    if (!touch) {
      state.cancelled = true;
      return;
    }
    const dx = touch.clientX - state.startX;
    const dy = touch.clientY - state.startY;
    const absX = Math.abs(dx);
    const absY = Math.abs(dy);
    if (absY >= SWIPE_MIN_DISTANCE && absY > absX) {
      state.cancelled = true;
      return;
    }
    if (absX >= 12 && absX > absY * SWIPE_AXIS_LOCK_RATIO && event.cancelable) {
      event.preventDefault();
    }
  }, []);

  const handleTouchSwipeEnd = useCallback(event => {
    const state = swipeGestureRef.current;
    if (!state?.active || state.source !== 'touch') return;
    const changedTouches = [...event.changedTouches];
    const touch = changedTouches.find(item => item.identifier === state.touchId) || changedTouches[0];
    if (!touch) return;
    swipeGestureRef.current = null;
    const dx = touch.clientX - state.startX;
    const dy = touch.clientY - state.startY;
    const absX = Math.abs(dx);
    const absY = Math.abs(dy);
    const elapsed = (window.performance?.now?.() || Date.now()) - state.startedAt;
    if (state.cancelled || dragPanRef.current.active) return;
    if (elapsed > SWIPE_MAX_DURATION) return;
    if (absX < SWIPE_MIN_DISTANCE || absX <= absY * SWIPE_AXIS_LOCK_RATIO) return;
    if (event.cancelable) event.preventDefault();
    event.stopPropagation();
    resetPageModeScroll();
    const visualDelta = dx < 0 ? 1 : -1;
    const navigationDelta = readingDirection === 'rtl' ? -visualDelta : visualDelta;
    movePage(navigationDelta);
    window.requestAnimationFrame(resetPageModeScroll);
  }, [movePage, readingDirection, resetPageModeScroll]);

  const handleTouchSwipeCancel = useCallback(() => {
    const state = swipeGestureRef.current;
    if (state?.source !== 'touch') return;
    swipeGestureRef.current = null;
  }, []);

  const handleContentPointerDown = useCallback(event => {
    if (event.pointerType === 'mouse') {
      wheelButtonStateRef.current = Number(event.buttons) || 0;
    }
    textSelectionPointerRef.current = event.button === 0
      ? {
        pointerId: event.pointerId,
        startX: event.clientX,
        startY: event.clientY,
        target: event.target,
      }
      : null;
    handleDragPanPointerDown(event);
    handleSwipePointerDown(event);
  }, [handleDragPanPointerDown, handleSwipePointerDown]);

  const handleContentPointerMove = useCallback(event => {
    if (event.pointerType === 'mouse') {
      wheelButtonStateRef.current = Number(event.buttons) || 0;
    }
    handleDragPanPointerMove(event);
    handleSwipePointerMove(event);
  }, [handleDragPanPointerMove, handleSwipePointerMove]);

  const handleContentPointerUp = useCallback(event => {
    if (event.pointerType === 'mouse') {
      wheelButtonStateRef.current = Number(event.buttons) || 0;
    }
    const selectionPointer = textSelectionPointerRef.current;
    textSelectionPointerRef.current = null;
    handleSwipePointerUp(event);
    endDragPan(event);
    if (!selectionPointer || selectionPointer.pointerId !== event.pointerId) return;
    const movedX = Math.abs(event.clientX - selectionPointer.startX);
    const movedY = Math.abs(event.clientY - selectionPointer.startY);
    if (movedX < 4 && movedY < 4) return;
    const target = event.target || selectionPointer.target;
    const clientX = event.clientX;
    const clientY = event.clientY;
    window.requestAnimationFrame(() => {
      showTextSelectionToolbar({ clientX, clientY, target });
    });
  }, [endDragPan, handleSwipePointerUp, showTextSelectionToolbar]);

  const handleContentPointerCancel = useCallback(event => {
    if (event?.pointerType === 'mouse') {
      wheelButtonStateRef.current = 0;
    }
    textSelectionPointerRef.current = null;
    cancelSwipeGesture(event);
    endDragPan(event);
  }, [cancelSwipeGesture, endDragPan]);

  useEffect(() => {
    if (session?.type === 'audio') return undefined;
    const handler = event => {
        if (event.defaultPrevented || event.isComposing) return;
        if (event.key === 'Escape' && (bookmarkEditorOpen || bookmarkMenuOpen)) {
            event.preventDefault();
            event.stopPropagation();
            setBookmarkEditorOpen(false);
            setBookmarkMenuOpen(false);
            restoreViewerFocus();
            return;
        }
        if (event.key === 'Escape' && selectionMenu) {
            event.preventDefault();
            event.stopPropagation();
            if (selectionSubmenu) setSelectionSubmenu(null);
            else setSelectionMenu(null);
            return;
        }
      if (event.key === 'Escape' && (settingsOpen || navigationPanelOpen || helpOpen)) {
        event.preventDefault();
        event.stopPropagation();
        setSettingsOpen(false);
        setNavigationPanelOpen(false);
        setHelpOpen(false);
        return;
      }
      if (isShortcutModifierEvent(event) && !event.altKey && event.key.toLowerCase() === 'f') {
        if (openNavigationSearch()) {
          event.preventDefault();
          event.stopPropagation();
        }
        return;
      }
      const shortcutsBlockedByOverlay = Boolean(
        helpOpen
        || bookmarkEditorOpen
        || bookmarkMenuOpen
        || settingsOpen
        || navigationPanelOpen
        || selectionMenu
        || imageLightbox
        || lookupPanel
        || document.querySelector('.viewer-tts-menu')
      );
      if (shortcutsBlockedByOverlay || isViewerShortcutBlockedTarget(event.target)) return;
        if (event.key === 'Escape' && autoScrolling) {
            event.preventDefault();
            stopAutoScroll();
            return;
        }
      const arrowKeyPageDelta = viewerArrowKeyPageDelta(event.key, {
        mode: readerSettings.arrowKeyMode,
        readingDirection: session?.type === 'comic' ? readingDirection : 'ltr',
      });
      if (event.key === 'Tab' && !event.ctrlKey && !event.metaKey && !event.altKey) {
        event.preventDefault();
        event.stopPropagation();
        if (!event.repeat) toggleToolbarPinned();
      } else if (event.key === 'F11') {
        event.preventDefault();
        toggleFullscreen();
      } else if (event.key === 'Enter' && !event.repeat) {
        event.preventDefault();
        toggleFullscreen();
      } else if (!event.ctrlKey && !event.metaKey && !event.altKey && event.key.toLowerCase() === 'l') {
        if (openNavigationToc()) {
          event.preventDefault();
          event.stopPropagation();
        }
      } else if (arrowKeyPageDelta !== null) {
        event.preventDefault();
        movePage(arrowKeyPageDelta);
      } else if (event.key === 'ArrowDown' || event.key === 'PageDown') {
        event.preventDefault();
        movePage(1);
      } else if (event.key === 'ArrowUp' || event.key === 'PageUp') {
        event.preventDefault();
        movePage(-1);
      } else if (event.key === ']') {
        event.preventDefault();
        moveAdjacentBook(1);
      } else if (event.key === '[') {
        event.preventDefault();
        moveAdjacentBook(-1);
      } else if ((event.key === '+' || event.key === '=') && (session?.type === 'comic' || session?.type === 'pdf' || session?.type === 'epub' || session?.type === 'text')) {
        event.preventDefault();
        adjustZoom(zoomStep);
      } else if (event.key === '-' && (session?.type === 'comic' || session?.type === 'pdf' || session?.type === 'epub' || session?.type === 'text')) {
        event.preventDefault();
        adjustZoom(-zoomStep);
      } else if (event.key === '0' && (session?.type === 'comic' || session?.type === 'pdf' || session?.type === 'epub' || session?.type === 'text')) {
                resetScrollZoomOffset();
        setViewMode('actual');
        setZoom(100);
      } else if (event.key === '9' && supportsViewControls) {
                resetScrollZoomOffset();
        setViewMode('fit');
      } else if (event.key === '8' && supportsViewControls) {
                resetScrollZoomOffset();
        setViewMode('height');
      } else if (event.key === '7' && supportsViewControls) {
                resetScrollZoomOffset();
        setViewMode('width');
      } else if (event.key.toLowerCase() === 'b') {
        event.preventDefault();
        addBookmark();
      } else if (event.key === 'Home') {
        event.preventDefault();
        event.stopPropagation();
        goBoundaryPage(-1);
      } else if (event.key === 'End') {
        event.preventDefault();
        event.stopPropagation();
        goBoundaryPage(1);
      } else if (event.key === 'Escape') {
        flushReadingActivity();
        window.viewerAPI?.closeWindow?.();
      }
    };
    window.addEventListener('keydown', handler);
    return () => window.removeEventListener('keydown', handler);
  }, [addBookmark, adjustZoom, autoScrolling, bookmarkEditorOpen, bookmarkMenuOpen, flushReadingActivity, goBoundaryPage, helpOpen, imageLightbox, isViewerShortcutBlockedTarget, lookupPanel, moveAdjacentBook, movePage, navigationPanelOpen, openNavigationSearch, openNavigationToc, readerSettings.arrowKeyMode, readingDirection, resetScrollZoomOffset, restoreViewerFocus, selectionMenu, selectionSubmenu, session?.type, settingsOpen, stopAutoScroll, supportsViewControls, toggleFullscreen, toggleToolbarPinned, zoomStep]);

  const getComicSpreadPagesForIndex = useCallback(index => {
    if (pageCount === 0) return [];
    const targetIndex = clamp(Number(index) || 0, 0, Math.max(0, pageCount - 1));
    const current = pages[targetIndex];
    if (!current) return [];
    if (flowMode !== 'spread' || (spreadCoverFirst && targetIndex === 0) || isComicSinglePage(targetIndex) || isComicLandscapePage(targetIndex)) return [current];
    const next = pages[targetIndex + 1];
    if (!next || isComicSinglePage(targetIndex + 1) || isComicLandscapePage(targetIndex + 1)) return [current];
    return readingDirection === 'rtl' ? [next, current] : [current, next];
  }, [flowMode, isComicLandscapePage, isComicSinglePage, pageCount, pages, readingDirection, spreadCoverFirst]);

  const comicSpreadPages = useMemo(() => getComicSpreadPagesForIndex(pageIndex), [getComicSpreadPagesForIndex, pageIndex]);

    const comicViewMode = selectedFlowMode === 'auto' && flowMode === 'scroll' && viewMode === 'fit' ? 'width' : viewMode;
    const isWebtoonScroll = session?.type === 'comic' && flowMode === 'scroll'
        && webtoonDecision?.sessionId === session.id && webtoonDecision.decision === 'scroll';
    const webtoonReference = useMemo(() => isWebtoonScroll ? webtoonWidthReference(pages, pageSizes) : null,
        [isWebtoonScroll, pages, pageSizes]);
    const getWebtoonDisplayWidth = useCallback(renderZoom => {
        if (!webtoonReference) return null;
        return scaledPageSizeForViewMode({
            viewMode: comicViewMode,
            baseWidth: webtoonReference.width,
            baseHeight: webtoonReference.height,
            availableWidth: Math.max(120, (Number(readerViewport.width) || 900) - 24),
            availableHeight: Math.max(120, (Number(readerViewport.height) || 700) - 24),
            zoom: renderZoom,
        }).width;
    }, [comicViewMode, readerViewport.height, readerViewport.width, webtoonReference]);
    useLayoutEffect(() => {
        if (session?.type !== 'comic' || loading) return;
        let state = webtoonZoomRef.current;
        if (state?.sessionId !== session.id) {
            state = {
                sessionId: session.id, requestedZoom: zoom, appliedZoom: zoom, viewMode,
                viewportWidth: readerViewport.width, viewportHeight: readerViewport.height,
                manual: false, active: false, resizeAnchor: null,
            };
            webtoonZoomRef.current = state;
        } else if (state.appliedZoom !== zoom || state.viewMode !== viewMode) {
            state.requestedZoom = zoom;
            state.appliedZoom = zoom;
            state.viewMode = viewMode;
            state.manual = true;
        }
        if (!isWebtoonScroll) {
            if (state.active && !state.manual && zoom !== state.requestedZoom) {
                state.appliedZoom = state.requestedZoom;
                setZoomValue(state.requestedZoom, true);
            }
            state.active = false;
            state.resizeAnchor = null;
            return;
        }
        state.active = true;
        state.ready = !initialRenderLoading && readiveResumeReady;
        const referenceChanged = state.referenceWidth !== webtoonReference?.width
            || state.referenceHeight !== webtoonReference?.height;
        if (state.manual) {
            state.referenceWidth = webtoonReference?.width;
            state.referenceHeight = webtoonReference?.height;
            if (state.resizeAnchor && state.ready) restoreScrollZoomAnchor(state.resizeAnchor);
            state.resizeAnchor = null;
            return;
        }
        if (scrollRef.current?.clientWidth !== readerViewport.width) return;
        state.referenceWidth = webtoonReference?.width;
        state.referenceHeight = webtoonReference?.height;
        state.viewportWidth = readerViewport.width;
        state.viewportHeight = readerViewport.height;
        const resizeAnchor = state.resizeAnchor;
        state.resizeAnchor = null;
        const availableWidth = Math.max(120, (Number(readerViewport.width) || 900) - 24);
        const requestedZoom = referenceChanged ? state.requestedZoom : zoom;
        const displayedWidth = getWebtoonDisplayWidth(requestedZoom)
            ?? (comicViewMode === 'width' ? Math.floor(availableWidth * requestedZoom / 100) : 0);
        const nextZoom = webtoonZoomForWidth(requestedZoom, displayedWidth, ZOOM_MIN);
        if (nextZoom === zoom) {
            if (resizeAnchor && !initialRenderLoading && readiveResumeReady) restoreScrollZoomAnchor(resizeAnchor);
            return;
        }
        state.appliedZoom = nextZoom;
        if (initialRenderLoading || !readiveResumeReady) {
            // Let the initial reading-position restore use the already reduced page sizes.
            zoomValueRef.current = nextZoom;
            setZoom(nextZoom);
        } else setZoomValue(nextZoom, true, resizeAnchor);
    }, [comicViewMode, getWebtoonDisplayWidth, initialRenderLoading, isWebtoonScroll, loading, readerViewport.height,
        readerViewport.width, readiveResumeReady, restoreScrollZoomAnchor, session, setZoomValue, viewMode, webtoonReference, zoom]);
  const imageClassName = `viewer-comic-image view-${comicViewMode}`;
  const getComicImageStyle = (page, pageSlots = 1, renderZoom = zoom) => {
    const size = pageSizes[page?.name];
    if (!size) return undefined;
    const slots = Math.max(1, Number(pageSlots) || 1);
    const availableWidth = Math.max(120, ((Number(readerViewport.width) || 900) - 24) / slots);
    const availableHeight = Math.max(120, (Number(readerViewport.height) || 700) - 24);
    const scaledSize = webtoonPageSize(size, getWebtoonDisplayWidth(renderZoom)) || scaledPageSizeForViewMode({
      viewMode: comicViewMode,
      baseWidth: size.width,
      baseHeight: size.height,
      availableWidth,
      availableHeight,
      zoom: renderZoom,
    });
    return {
      width: `${scaledSize.width}px`,
      height: `${scaledSize.height}px`,
      maxWidth: 'none',
      maxHeight: 'none',
      flex: '0 0 auto',
    };
  };
  const renderComicImage = (page, fallbackIndex = 0, pageSlots = 1, options = {}) => {
    const index = Number.isFinite(page?.index) ? page.index : fallbackIndex;
    const src = pageData[page.name] || page?.pageUrl;
    const pageError = pageErrors[page.name];
    const frameSizeStyle = options.frameStyle || getComicImageStyle(page, pageSlots);
    const frameStyle = frameSizeStyle;
    const fittedImageStyle = options.imageStyle || (frameSizeStyle
      ? {
        width: '100%',
        height: '100%',
        maxWidth: 'none',
        maxHeight: 'none',
        objectFit: options.objectFit || 'cover',
        objectPosition: options.objectPosition,
      }
      : undefined);
    if (pageError) {
      return (
        <div key={page.name} className="viewer-comic-placeholder is-error" data-page-index={options.omitPageIndex ? undefined : index}>
          {viewerText('viewer.common.image_load_failed', '{name} 이미지를 불러오지 못했습니다.', { name: page.basename || page.name })}
        </div>
      );
    }
    const PageFrame = flowMode === 'scroll' && /\.png$/i.test(page.name || '') ? ComicScrollPngPage : ComicPageFrame;
    return (
      <PageFrame
        key={`${session.id}:${page.name}`}
        page={page}
        index={options.omitPageIndex ? undefined : index}
        src={src}
        onMissingSource={() => loadComicPage(index, { force: true })}
        viewMode={comicViewMode}
        imageClassName={imageClassName}
        frameStyle={frameStyle}
        scrollRef={scrollRef}
        imageStyle={fittedImageStyle}
        imageFit={options.objectFit || 'cover'}
        imagePosition={options.objectPosition}
        highQuality={Boolean(options.highQuality && supportsHighQualityComicDownsample(page))}
        qualityScale={options.qualityScale}
        renderAmbientCanvas={options.renderAmbientCanvas !== false && backgroundMode === 'immersive'}
        onImageLoad={event => {
          const { naturalWidth, naturalHeight } = event.currentTarget;
          rememberComicPageImageSize(page.name, naturalWidth, naturalHeight);
        }}
        onImageError={event => {
          const failedSource = event.currentTarget.currentSrc || event.currentTarget.getAttribute('src') || '';
          if (page?.pageUrl && !pageData[page.name] && !failedSource.startsWith('data:')) {
            loadComicPage(index, { force: true });
            return;
          }
          setPageErrors(prev => ({
            ...prev,
            [page.name]: viewerText('viewer.common.image_load_failed', '{name} 이미지를 불러오지 못했습니다.', { name: page.basename || page.name }),
          }));
        }}
      />
    );
  };

  const renderComic = () => {
    if (loading) return <div className="viewer-state">{viewerText('viewer.common.loading', 'Loading...')}</div>;
    if (pageCount === 0) return <div className="viewer-state">{viewerText('viewer.common.no_pages', 'No pages')}</div>;
    if (flowMode === 'scroll') {
      return (
        <ViewerComicScroll
            key={session.id}
            pages={pages}
            scrollRef={scrollRef}
            pageIndex={comicScrollRestoreRef.current?.position.pageIndex ?? pageIndex}
            layoutKey={`${comicViewMode}:${zoom}:${readerViewport.width}:${readerViewport.height}:${getWebtoonDisplayWidth(zoom)}`}
            getPageStyle={page => getComicImageStyle(page, 1)}
            renderPage={(page, index) => renderComicImage(page, index, 1, { omitPageIndex: true })}
        />
      );
    }
    const isBookPageEffect = readerSettings.pageEffect === 'page' && flowMode === 'spread';
    if (isBookPageEffect) {
      const spread = flowMode === 'spread';
      const pageSlots = spread ? 2 : 1;
      const flipBookRenderZoom = 100;
      const pageSize = getFlipBookPageSize(pageSlots, 160);
      const flipBookVisualScale = Math.max(0.02, (Number(zoom) || 100) / 100);
      const comicFlipBookRenderKey = [
        pageSize.width,
        pageSize.height,
        pages.length,
        Object.keys(pageData).length,
        Object.keys(pageErrors).length,
        Object.keys(pageSizes).length,
      ].join('|');
      return (
        <ViewerFlipBook
          bookKey={`comic-${session?.id || session?.filePath || 'comic'}-${viewMode}-${spreadCoverFirst}-${comicSinglePageNames.join('|')}`}
          className={`viewer-comic-stage is-${viewMode}`.trim()}
          pageClassName="is-comic"
          pageFormat="comic"
          pageCount={pageCount}
          currentPageIndex={pageIndex}
          spread={spread}
          readingDirection={readingDirection}
          pageSize={pageSize}
          getStepSizeForIndex={getStepSizeForIndex}
          shouldSplitSinglePage={isComicLandscapePage}
          absoluteNavigationKey={absolutePageJumpSequence}
          visualScale={flipBookVisualScale}
          renderKey={comicFlipBookRenderKey}
          provideNearbyPageState
          initialRenderLoading={initialRenderLoading}
          onPageIndexChange={handleFlipBookPageIndexChange}
          canStartDrag={canStartFlipBookDrag}
          onPageTurnStart={handleFlipBookDragStart}
          onPageTurnCancel={handleFlipBookDragCancel}
          renderAmbientPage={backgroundMode === 'immersive' && !initialRenderLoading ? (sourceIndex, entry) => {
            const page = pages[sourceIndex];
            const src = page ? (pageData[page.name] || page?.pageUrl) : '';
            if (!page || !src) return null;
            const ambientPageSlots = entry?.splitSpread ? 1 : pageSlots;
            return (
              <ComicFlipBookAmbientPage
                src={src}
                frameStyle={{
                  ...getComicImageStyle(page, ambientPageSlots, flipBookRenderZoom),
                  maxWidth: '100%',
                  maxHeight: '100%',
                }}
              />
            );
          } : undefined}
          renderPage={(sourceIndex, entry, renderState) => {
            const page = pages[sourceIndex];
            const frameStyle = entry?.splitSpread
              ? getSplitSpreadFrameStyle(
                getComicImageStyle(page, 1, flipBookRenderZoom),
                entry.side,
              )
              : {
                ...getComicImageStyle(page, pageSlots, flipBookRenderZoom),
                maxWidth: '100%',
                maxHeight: '100%',
              };
            return page ? renderComicImage(page, sourceIndex, pageSlots, {
              highQuality: Boolean(renderState?.shouldRenderHighQuality),
              qualityScale: renderState?.visualScale,
              renderAmbientCanvas: false,
              objectFit: 'contain',
              objectPosition: entry?.splitSpread ? 'center center' : undefined,
              frameStyle,
            }) : null;
          }}
        />
      );
    }
    const displayStartIndex = pageIndex;
    const displayComicPages = comicSpreadPages;
    const hasSpreadPair = flowMode === 'spread' && displayComicPages.length > 1;
    const comicPageEffectActive = pageTurn.active && pageTurn.format === 'comic';
    const comicEffectClassName = comicPageEffectActive
      ? `has-page-effect is-${pageTurn.phase} effect-${pageTurn.effect} effect-${pageTurn.direction}`
      : '';
    const comicStageClassName = `viewer-comic-stage is-${viewMode} ${flowMode === 'spread' ? 'is-spread' : ''} ${hasSpreadPair ? 'has-spread-pair' : ''} ${comicEffectClassName}`.trim();
    const comicTransitionLayers = pageTransitionLayerEntries(pageTurn, 'comic', displayStartIndex).map(layer => {
      const layerPages = getComicSpreadPagesForIndex(layer.index);
      const layerHasSpreadPair = flowMode === 'spread' && layerPages.length > 1;
      const layerPageSlots = layerHasSpreadPair ? 2 : 1;
      const renderedPages = layerPages.map((page, index) => renderComicImage(
        page,
        Number.isFinite(page?.index) ? page.index : layer.index + index,
        layerPageSlots,
        { highQuality: true },
      ));
      return (
        <div
          key={`comic-transition-${layer.index}`}
          className={viewerClassName(
            'viewer-page-transition-layer',
            `is-${layer.role}`,
            layerHasSpreadPair && 'has-spread-pair',
          )}
          data-page-transition-role={layer.role}
          aria-hidden={(layer.role === 'outgoing' && pageTurn.phase === 'animating') || (layer.role === 'incoming' && pageTurn.phase === 'preparing') ? 'true' : undefined}
        >
          {layerHasSpreadPair ? <div className="viewer-spread-pair">{renderedPages}</div> : renderedPages}
        </div>
      );
    });
    return (
      <div
        className={comicStageClassName}
        style={{ '--viewer-page-effect-duration': `${pageTurn.duration || PAGE_EFFECT_DURATIONS.slide}ms` }}
        data-page-transition-sequence={comicPageEffectActive ? pageTurn.sequence : undefined}
        onAnimationEnd={comicPageEffectActive ? handleTimedPageEffectAnimationEnd : undefined}
      >
        {comicTransitionLayers}
      </div>
    );
  };

  const readerStyle = {
    '--viewer-reader-bg': theme.bg,
    '--viewer-reader-fg': theme.fg,
    '--viewer-reader-header-fg': theme.headerFg,
    '--viewer-reader-footer-fg': theme.footerFg,
    '--viewer-reader-font': readerSettings.fontFamily,
    '--viewer-reader-size': `${readerFontSize}px`,
    '--viewer-reader-line-height': lineHeight,
    '--viewer-reader-letter-spacing': `${readerSettings.letterSpacing}px`,
    '--viewer-reader-padding-y': `${readerSettings.verticalPadding}px`,
    '--viewer-reader-padding-x': `${readerSettings.horizontalPadding}px`,
    '--viewer-reader-paragraph-spacing': `${readerSettings.paragraphSpacing}px`,
    '--viewer-reader-mixed-image-max-height': `${readerPageMetrics.mixedImageMaxHeight || 280}px`,
    '--viewer-reader-footer-space': `${readerSettings.showFooter ? READER_FOOTER_SPACE : 0}px`,
    '--viewer-reader-footer-display': readerSettings.showFooter ? 'block' : 'none',
    '--viewer-reader-text-align': readerSettings.textAlign,
    '--viewer-reader-writing-mode': readerSettings.textDirection === 'vertical' ? 'vertical-rl' : 'horizontal-tb',
    '--viewer-reader-text-orientation': readerSettings.textDirection === 'vertical' ? 'mixed' : 'initial',
    '--viewer-reader-word-break': readerSettings.wrapMode === 'char' ? 'break-all' : 'keep-all',
    ...(session?.type === 'epub' && viewMode === 'width' ? { maxWidth: 'none' } : {}),
  };

    const readerPageStyle = {
        width: readerPageMetrics.pageFrameWidth,
        height: readerPageMetrics.pageFrameHeight,
        maxWidth: 'none',
        flex: '0 0 auto',
    };

    const isEpubMediaPageActive = sourceIndex => flowMode === 'scroll' || (sourceIndex >= pageIndex && sourceIndex < pageIndex + (flowMode === 'spread' ? 2 : 1));
    const renderOriginalEpubDocument = (item, mode, sourceIndex = pageIndex) => (
        <div className="viewer-epub-original-scale">
            <EpubOriginalDocument
                chapter={item.originalChapter}
                mode={mode}
                scale={epubOriginalScale}
                appearance={epubOriginalAppearance}
                pageSize={item.originalChapter?.original?.layout === 'pre-paginated'
                    ? { width: readerPageMetrics.pageFrameWidth, height: readerPageMetrics.pageFrameHeight }
                    : epubOriginalPageSize}
                pageOffset={item.originalPageOffset || 0}
                mediaActive={isEpubMediaPageActive(sourceIndex)}
                onAudioRequest={requestEpubAudio}
                audioState={{ trackId: epubAudioPlayer.currentTrack?.id, status: epubAudioPlayer.status }}
                audioLabels={{ play: viewerText('viewer.epub_audio.play', '재생'), pause: viewerText('viewer.epub_audio.pause', '일시정지'), loading: viewerText('viewer.epub_audio.loading', '불러오는 중') }}
                searchQuery={activeSearch?.text || ''}
                highlights={readerHighlights.filter(highlight => highlight.pageIndex === sourceIndex)}
                onSelectionChange={({ text, ttsText, rect }) => {
                    if (!text.trim() || !rect) return;
                    const position = selectionToolbarPosition({ x: rect.left + rect.width / 2, y: rect.top + rect.height });
                    setSelectionMenu({ kind: 'text-selection', ...position, ttsText, text: text.replace(/\s+/g, ' ').trim(), snippet: text.slice(0, 120), pageIndex: sourceIndex });
                }}
                onInternalLink={goEpubInternalTarget}
                onExternalLink={openExternalLink}
                onImagePreview={openImageLightbox}
            />
        </div>
    );

  const renderReaderPageBody = (item, sourceIndex = pageIndex, options = {}) => (
    normalizeReaderBlocks(item).map((block, index) => {
      const measureBlockIndex = Number.isInteger(options.measureBlockIndex) ? options.measureBlockIndex : null;
      const measureProps = {
        ...(measureBlockIndex !== null ? { 'data-reader-measure-block-index': measureBlockIndex } : {}),
        ...(block.ttsEdits?.length ? { 'data-bm-tts-edits': JSON.stringify(block.ttsEdits) } : {}),
      };
      const imagePreviewAllowed = Boolean(session?.type === 'epub' && block.hasImage && !readerBlockPreventsImageExpansion(block));
      const htmlBlockClassName = viewerClassName(
        'viewer-reader-html-block',
        block.hasImage && 'has-block-image',
        block.mediaOnly && 'is-media-only-block',
        imagePreviewAllowed && 'has-previewable-image',
      );
      if (block?.type === 'image' && block.src) {
        const blockAlt = Object.prototype.hasOwnProperty.call(block, 'alt') ? block.alt || '' : item.title || '';
        const previewImage = { src: block.src, alt: blockAlt, onOpen: openImageLightbox };
        return (
          <figure
            key={`${block.src}-${index}`}
            className={viewerClassName('viewer-epub-image', imagePreviewAllowed && 'is-previewable')}
            style={block.style || undefined}
            {...measureProps}
          >
            <img
              {...(block.attributes || {})}
              className={viewerClassName(block.className, imagePreviewAllowed && 'is-previewable')}
              src={block.src}
              alt={blockAlt}
              title={imagePreviewAllowed ? viewerText('viewer.common.image_preview', '이미지 크게 보기') : undefined}
              role={imagePreviewAllowed ? 'button' : undefined}
              tabIndex={imagePreviewAllowed ? 0 : undefined}
              aria-label={imagePreviewAllowed ? viewerText('viewer.common.image_preview', '이미지 크게 보기') : undefined}
              onClick={imagePreviewAllowed ? event => openReaderImagePreview(event, previewImage) : undefined}
              onKeyDown={imagePreviewAllowed ? event => handleReaderImagePreviewKeyDown(event, previewImage) : undefined}
            />
            {block.alt ? <figcaption>{block.alt}</figcaption> : null}
          </figure>
        );
      }
      const text = normalizeReaderDisplayText(block?.text || item.text || item || '');
      if (Array.isArray(block?.nodes) && block.nodes.length > 0) {
        if (block.nodes.length === 1 && block.nodes[0]?.type === 'element') {
          return renderEpubHtmlNode(block.nodes[0], `html-${index}-root`, {
            pageIndex: sourceIndex,
            highlights: readerHighlights,
            activeSearch,
            imagePreviewAllowed,
            onImagePreview: openImageLightbox,
            onInternalLink: goEpubInternalTarget,
            onExternalLink: openExternalLink,
            mediaActive: measureBlockIndex === null && isEpubMediaPageActive(sourceIndex),
            onAudioRequest: requestEpubAudio,
            audioState: { trackId: epubAudioPlayer.currentTrack?.id, status: epubAudioPlayer.status },
          }, htmlBlockClassName, measureProps);
        }
        return (
          <div key={`html-${index}`} className={htmlBlockClassName} {...measureProps}>
            {block.nodes.map((node, nodeIndex) => renderEpubHtmlNode(node, `${index}-${nodeIndex}`, {
              pageIndex: sourceIndex,
              highlights: readerHighlights,
              activeSearch,
              imagePreviewAllowed,
              onImagePreview: openImageLightbox,
              onInternalLink: goEpubInternalTarget,
              onExternalLink: openExternalLink,
              mediaActive: measureBlockIndex === null && isEpubMediaPageActive(sourceIndex),
              onAudioRequest: requestEpubAudio,
              audioState: { trackId: epubAudioPlayer.currentTrack?.id, status: epubAudioPlayer.status },
            }))}
          </div>
        );
      }
      const paragraphs = text.split(/\n{2,}/).map(value => value.trim()).filter(Boolean);
      return (
        <div
          key={`text-${index}`}
          className={viewerClassName('viewer-reader-text-block', block.className)}
          style={block.style || undefined}
          {...measureProps}
        >
          {(paragraphs.length > 0 ? paragraphs : ['']).map((paragraph, paragraphIndex) => (
            <p key={`${index}-${paragraphIndex}`}>
              {renderMarkedText(paragraph, sourceIndex, readerHighlights, activeSearch)}
            </p>
          ))}
        </div>
      );
    })
  );

  const renderReaderMeasurementStage = () => {
    if (isOriginalEpub) {
        if (flowMode === 'scroll' || epubOriginalReady) return null;
        const opening = openingGroup && (!readingOpeningPages || initialRenderLoading);
        const remaining = opening ? openingGroup.chapters : textMeasurementDone ? epubChapters : originalMeasurementGroups.other;
        return (
            <div className="viewer-reader-measure-stage" aria-hidden="true">
                {!opening && !textMeasurementDone && originalMeasurementGroups.text.length > 0 && <EpubTextMeasurementFrame
                    key={epubOriginalLayoutKey}
                    chapters={originalMeasurementGroups.text} pageSize={epubOriginalPageSize}
                    scale={epubOriginalScale} appearance={epubOriginalAppearance} onComplete={recordOriginalTextLayouts}
                />}
                {remaining.filter(chapter => !epubOriginalLayouts[chapter.name]).slice(0, 3).map(chapter => (
                    <EpubOriginalDocument
                        key={`${epubOriginalLayoutKey}:${chapter.name}`}
                        chapter={chapter}
                        mode="measure"
                        pageSize={chapter.original?.layout === 'pre-paginated'
                            ? { width: readerPageMetrics.pageFrameWidth, height: readerPageMetrics.pageFrameHeight }
                            : epubOriginalPageSize}
                        scale={epubOriginalScale}
                        appearance={epubOriginalAppearance}
                        onLayout={layout => recordOriginalLayout(chapter.name, layout)}
                    />
                ))}
            </div>
        );
    }
    if (
      session?.type !== 'epub'
      || isOriginalEpub
      || flowMode === 'scroll'
      || epubMeasurementReady
      || epubMeasurementBlocks.length < 1
    ) {
      return null;
    }
    const measurementStyle = {
      ...readerStyle,
      width: `${readerPageMetrics.pageFrameWidth || 640}px`,
      height: `${readerPageMetrics.pageFrameHeight || 760}px`,
      maxWidth: 'none',
    };
    const headerTitle = epubMeasurementBlocks.find(block => block.readerMeasureMeta?.title)?.readerMeasureMeta?.title || '';
    return (
      <div ref={readerMeasureRef} className="viewer-reader-measure-stage" aria-hidden="true">
        <article className="viewer-text-page viewer-reader-scope is-epub-reader" style={measurementStyle}>
          <div className="viewer-reader-page-body">
            {readerSettings.showHeader && headerTitle ? <h2 data-reader-measure-header="true">{headerTitle}</h2> : null}
            {epubMeasurementBlocks.map((block, index) => (
              <React.Fragment key={`measure-${index}`}>
                {renderReaderPageBody({ blocks: [block] }, 0, { measureBlockIndex: index })}
              </React.Fragment>
            ))}
          </div>
        </article>
      </div>
    );
  };

  const renderReaderPages = items => {
    const readerTypeClassName = session?.type === 'epub' ? 'is-epub-reader' : 'is-text-reader';
    if (isOriginalEpub && flowMode === 'scroll') {
        return (
            <article className="viewer-text-page is-scroll is-original-reader" style={{ width: epubOriginalPageSize.width * epubOriginalScale, maxWidth: 'none', background: epubOriginalAppearance.theme?.bg }}>
                {items.map((item, index) => (
                    <section key={item.name} data-reader-index={index}>
                        {renderOriginalEpubDocument(item, 'scroll', index)}
                    </section>
                ))}
            </article>
        );
    }
    if (flowMode === 'scroll') {
      return (
        <article className={`viewer-text-page viewer-reader-scope is-scroll ${readerTypeClassName}`.trim()} style={readerStyle}>
          {items.map((item, index) => (
            <section key={`${item.title || 'page'}-${index}`} className="viewer-epub-chapter" data-reader-index={index}>
              {renderReaderPageBody(item, index)}
            </section>
          ))}
        </article>
      );
    }
    const reuseOriginalFrames = isOriginalEpub && (readerSettings.pageEffect === 'none' || reducedMotion)
        && (!pageTurn.active || pageTurn.effect === 'none');
    const renderReaderArticle = (item, index, sourceIndex, extraClassName = '') => isOriginalEpub ? (
        <article
            key={reuseOriginalFrames ? `chapter-${item.chapterIndex}-slot-${index}` : `chapter-${item.chapterIndex}-column-${item.originalPageOffset}-${index}-${extraClassName || 'page'}`}
            className={`viewer-text-page is-original-reader ${extraClassName}`.trim()}
            data-reader-page-index={sourceIndex}
            style={{ ...readerPageStyle, overflow: item.originalChapter?.original?.layout === 'pre-paginated' ? 'auto' : 'hidden', background: epubOriginalAppearance.theme?.bg }}
        >
            {renderOriginalEpubDocument(item, 'page', sourceIndex)}
        </article>
    ) : (
      <article
        key={`${sourceIndex}-${index}-${extraClassName || 'page'}`}
        className={`viewer-text-page viewer-reader-scope ${readerTypeClassName} ${item.hasImage ? 'has-reader-image' : ''} ${item.standaloneImage ? 'has-epub-image' : ''} ${extraClassName}`.trim()}
        data-reader-page-index={sourceIndex}
        style={{ ...readerStyle, ...readerPageStyle }}
      >
        <div className="viewer-reader-page-body">
          {readerSettings.showHeader && item.title ? <h2>{item.title}</h2> : null}
          {renderReaderPageBody(item, sourceIndex)}
        </div>
        {readerSettings.showFooter ? <div className="viewer-reader-page-number">{sourceIndex + 1}</div> : null}
      </article>
    );
    const spread = flowMode === 'spread';
    if (readerSettings.pageEffect === 'page' && spread) {
      const pageSize = {
        width: readerPageMetrics.pageFrameWidth,
        height: readerPageMetrics.pageFrameHeight,
      };
      return (
        <ViewerFlipBook
          epubPageSet={isOriginalEpub ? (readingOpeningPages ? 'opening' : 'complete') : undefined}
          epubSessionId={session?.type === 'epub' ? session.id : undefined}
          leafKey={isOriginalEpub ? entry => {
              const item = items[entry.sourceIndex];
              return item ? `${item.chapterIndex}-${item.originalPageOffset}-${entry.side}` : `blank-${entry.side}`;
          } : undefined}
          bookKey={`reader-${session?.id || session?.filePath || session?.type || 'reader'}-${viewMode}-${readerSettings.fontFamily}-${readerSettings.fontScale}-${isOriginalEpub ? `${epubOriginalLayoutKey}:${readerSettings.epubOriginalTheme}` : 'optimized'}`}
          className={`viewer-reader-stage is-${viewMode}`.trim()}
          pageClassName="is-reader"
          pageFormat="reader"
          pageCount={items.length}
          currentPageIndex={pageIndex}
          spread={spread}
          pageSize={pageSize}
          absoluteNavigationKey={absolutePageJumpSequence}
          onPageIndexChange={handleFlipBookPageIndexChange}
          canStartDrag={canStartFlipBookDrag}
          onPageTurnStart={handleFlipBookDragStart}
          onPageTurnCancel={handleFlipBookDragCancel}
          provideNearbyPageState={isOriginalEpub}
          initialRenderLoading={initialRenderLoading}
          renderPage={(sourceIndex, entry) => renderReaderArticle(items[sourceIndex], entry.leafOffset, sourceIndex)}
        />
      );
    }
    const displayStartIndex = pageIndex;
    const getReaderPageEntriesForIndex = startIndex => {
      const basePageIndexes = spread
        ? [startIndex, startIndex + 1]
        : [startIndex];
      return basePageIndexes
        .filter(index => index >= 0 && index < items.length)
        .map((sourceIndex, index) => ({ item: items[sourceIndex], sourceIndex, slotIndex: index }));
    };
    const displayPageEntries = getReaderPageEntriesForIndex(displayStartIndex);
    const hasSpreadPair = spread && displayPageEntries.length > 1;
    const readerPageEffectActive = pageTurn.active && pageTurn.format === 'reader';
    const readerEffectClassName = readerPageEffectActive
      ? `has-page-effect is-${pageTurn.phase} effect-${pageTurn.effect} effect-${pageTurn.direction}`
      : '';
    const readerStageClassName = `viewer-reader-stage is-${viewMode} ${spread ? 'is-spread' : ''} ${hasSpreadPair ? 'has-spread-pair' : ''} ${readerEffectClassName}`.trim();
    const readerTransitionLayers = pageTransitionLayerEntries(pageTurn, 'reader', displayStartIndex).map(layer => {
      const layerEntries = getReaderPageEntriesForIndex(layer.index);
      const layerHasSpreadPair = spread && layerEntries.length > 1;
      const renderedPages = layerEntries.map(entry => renderReaderArticle(entry.item, entry.slotIndex, entry.sourceIndex));
      return (
        <div
          key={reuseOriginalFrames ? `reader-chapters-${layerEntries.map(entry => entry.item.chapterIndex).join('-')}` : `reader-transition-${layer.index}`}
          className={viewerClassName(
            'viewer-page-transition-layer',
            `is-${layer.role}`,
            layerHasSpreadPair && 'has-spread-pair',
          )}
          data-page-transition-role={layer.role}
          aria-hidden={(layer.role === 'outgoing' && pageTurn.phase === 'animating') || (layer.role === 'incoming' && pageTurn.phase === 'preparing') ? 'true' : undefined}
        >
          {layerHasSpreadPair ? <div className="viewer-spread-pair">{renderedPages}</div> : renderedPages}
        </div>
      );
    });
    return (
      <div
        className={readerStageClassName}
        style={{ '--viewer-page-effect-duration': `${pageTurn.duration || PAGE_EFFECT_DURATIONS.slide}ms` }}
        data-page-transition-sequence={readerPageEffectActive ? pageTurn.sequence : undefined}
        onAnimationEnd={readerPageEffectActive ? handleTimedPageEffectAnimationEnd : undefined}
      >
        {readerTransitionLayers}
      </div>
    );
  };

  const renderPdf = () => {
    if (!pdfDocument || pdfPageCount <= 0) {
      return (
        <div className="viewer-state">
          {loading
            ? viewerText('viewer.common.loading', 'Loading...')
            : viewerText('viewer.common.pdf_unavailable', 'PDF unavailable')}
        </div>
      );
    }
    const getPdfPageIndexesForIndex = index => {
      const targetIndex = clamp(Number(index) || 0, 0, Math.max(0, pdfPageCount - 1));
      if (flowMode === 'scroll') return Array.from({ length: pdfPageCount }, (_, pageNumberIndex) => pageNumberIndex);
      if (flowMode === 'spread') return Array.from({ length: Math.min(getStepSizeForIndex(targetIndex), pdfPageCount - targetIndex) }, (_, offset) => targetIndex + offset);
      return [targetIndex].filter(pageNumberIndex => pageNumberIndex >= 0 && pageNumberIndex < pdfPageCount);
    };
    const displayStartIndex = pageIndex;
    const pageIndexes = getPdfPageIndexesForIndex(displayStartIndex);
    const hasSpreadPair = flowMode === 'spread' && pageIndexes.length > 1;
    const pdfPageEffectActive = pageTurn.active && pageTurn.format === 'pdf';
    const pdfEffectClassName = pdfPageEffectActive
      ? `has-page-effect is-${pageTurn.phase} effect-${pageTurn.effect} effect-${pageTurn.direction}`
      : '';
    const pdfStageClassName = `viewer-pdf-stage is-${flowMode} is-${viewMode} ${hasSpreadPair ? 'has-spread-pair' : ''} ${pdfEffectClassName}`.trim();
    const renderPdfPage = (index, slots, keyPrefix = 'page', activeIndex = displayStartIndex, forceActive = false, renderZoom = zoom, renderFrameWidth, onAmbientReady) => (
      <PdfPageCanvas
        key={`${session?.id || 'pdf'}-${keyPrefix}-${index}`}
        pdfDocument={pdfDocument}
        pageNumber={index + 1}
        containerWidth={readerViewport.width}
        containerHeight={readerViewport.height}
        pageSlots={slots}
        pageFrameWidth={renderFrameWidth}
        onAmbientReady={onAmbientReady}
        viewMode={viewMode}
        zoom={renderZoom}
        active={forceActive || (keyPrefix !== 'flipbook' && flowMode !== 'scroll') || index === activeIndex}
        recycle={flowMode === 'scroll'}
      />
    );
    if (readerSettings.pageEffect === 'page' && flowMode === 'spread') {
      const spread = flowMode === 'spread';
      const slots = spread ? 2 : 1;
      const pageSize = getFlipBookPageSize(slots, 180);
      const flipBookVisualScale = Math.max(0.02, (Number(zoom) || 100) / 100);
      const flipBookRenderZoom = 100;
      const pdfFlipBookRenderKey = [
        pageIndex,
        pdfPageCount,
        selectedFlowMode === 'auto' ? Object.keys(pdfPageRatios).length : 0,
        readerViewport.width,
        readerViewport.height,
        viewMode,
      ].join('|');
      return (
        <ViewerFlipBook
          bookKey={`pdf-${session?.id || session?.filePath || 'pdf'}-${viewMode}`}
          className={`viewer-pdf-stage is-${flowMode} is-${viewMode}`.trim()}
          pageClassName="is-pdf"
          pageFormat="pdf"
          pdfAmbient={backgroundMode === 'immersive' && !initialRenderLoading}
          pageCount={pdfPageCount}
          currentPageIndex={pageIndex}
          spread={spread}
          pageSize={pageSize}
          getStepSizeForIndex={getStepSizeForIndex}
          shouldSplitSinglePage={selectedFlowMode === 'auto' ? index => pdfPageRatios[index] > 1 : undefined}
          absoluteNavigationKey={absolutePageJumpSequence}
          visualScale={flipBookVisualScale}
          renderKey={pdfFlipBookRenderKey}
          onPageIndexChange={handleFlipBookPageIndexChange}
          canStartDrag={canStartFlipBookDrag}
          onPageTurnStart={handleFlipBookDragStart}
          onPageTurnCancel={handleFlipBookDragCancel}
          renderPage={(sourceIndex, entry, renderState) => {
            const page = renderPdfPage(
                sourceIndex,
                entry.splitSpread ? 1 : slots,
                'flipbook',
                pageIndex,
                Math.abs(sourceIndex - pageIndex) <= slots + 1,
                flipBookRenderZoom,
                pageSize.width * (entry.splitSpread ? 2 : 1),
                renderState.onAmbientReady,
            );
            return entry.splitSpread ? (
                <div style={getSplitSpreadFrameStyle({
                    width: pageSize.width * 2,
                    height: '100%',
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                }, entry.side)}>{page}</div>
            ) : page;
          }}
        />
      );
    }
    const pdfTransitionLayers = pageTransitionLayerEntries(pageTurn, 'pdf', displayStartIndex).map(layer => {
      const layerPageIndexes = getPdfPageIndexesForIndex(layer.index);
      const layerHasSpreadPair = flowMode === 'spread' && layerPageIndexes.length > 1;
      const layerPageSlots = layerHasSpreadPair ? 2 : 1;
      const renderedPages = layerPageIndexes.map(index => renderPdfPage(
        index,
        layerPageSlots,
        'transition',
        layer.index,
      ));
      return (
        <div
          key={flowMode === 'scroll' ? `pdf-scroll-${session.id}` : `pdf-transition-${layer.index}`}
          className={viewerClassName(
            'viewer-page-transition-layer',
            `is-${layer.role}`,
            layerHasSpreadPair && 'has-spread-pair',
          )}
          data-page-transition-role={layer.role}
          aria-hidden={(layer.role === 'outgoing' && pageTurn.phase === 'animating') || (layer.role === 'incoming' && pageTurn.phase === 'preparing') ? 'true' : undefined}
        >
          {layerHasSpreadPair ? <div className="viewer-spread-pair">{renderedPages}</div> : renderedPages}
        </div>
      );
    });
    return (
      <div
        className={pdfStageClassName}
        style={{ '--viewer-page-effect-duration': `${pageTurn.duration || PAGE_EFFECT_DURATIONS.slide}ms` }}
        data-page-transition-sequence={pdfPageEffectActive ? pageTurn.sequence : undefined}
        onAnimationEnd={pdfPageEffectActive ? handleTimedPageEffectAnimationEnd : undefined}
      >
        {pdfTransitionLayers}
      </div>
    );
  };

  const renderContent = () => {
    if (error) return <div className="viewer-state viewer-error">{error}</div>;
    if (!session) return <div className="viewer-state">{viewerText('viewer.common.no_book', 'No book')}</div>;
    if (loading && (session.type === 'text' || session.type === 'epub')) return <div className="viewer-state">{viewerText('viewer.common.loading', 'Loading...')}</div>;
    if (session.type === 'epub' && (!epubLayoutReady || !readiveResumeReady)) return <div className="viewer-state">{viewerText('viewer.common.loading', 'Loading...')}</div>;
    if (session.type === 'comic') return <>
        {!loading && flowMode !== 'scroll' && <ComicNearbyPages
            key={session.id}
            pages={pages}
            pageIndex={pageIndex}
            onImageSize={rememberComicPageImageSize}
        />}
        {renderComic()}
    </>;
    if (session.type === 'pdf') return renderPdf();
    if (session.type === 'text') return renderReaderPages(textReaderItems);
    if (session.type === 'epub') return renderReaderPages(epubPages);
    return <div className="viewer-state">{viewerText('viewer.common.unsupported', 'Unsupported')}</div>;
  };
  const supportsFlowControls = session?.type === 'comic' || session?.type === 'pdf' || isReaderDocument;
  const supportsZoomControls = session?.type === 'comic' || session?.type === 'pdf' || isReaderDocument;
  const supportsBackgroundSettings = session?.type === 'comic' || session?.type === 'pdf' || session?.type === 'epub' || session?.type === 'text';
  const supportsSettingsButton = supportsBackgroundSettings || isReaderDocument;
  const settingsButtonTitle = supportsBackgroundSettings
    ? viewerText('viewer.settings.viewer', '뷰어 설정')
    : viewerText('viewer.settings.reading', '읽기 설정');
  const translatedSettingsButtonTitle = supportsBackgroundSettings
    ? viewerText('viewer.settings.viewer', settingsButtonTitle)
    : viewerText('viewer.settings.reading', settingsButtonTitle);
  const searchShortcut = viewerShortcutLabel(['Mod', 'F']);
  const tocShortcut = viewerShortcutLabel(['L']);
  const fullscreenShortcut = viewerShortcutLabel(['F11']);
  const fullscreenTitle = `${viewerText('viewer.toolbar.fullscreen', '전체화면 전환')} (${fullscreenShortcut} / Enter)`;
  const wholeBookStart = !readingOpeningPages || openingGroup.start === 0;
  const wholeBookEnd = !readingOpeningPages || openingGroup.start + openingGroup.chapters.length === epubChapters.length;
  const atForwardBoundary = wholeBookEnd && flowMode !== 'scroll' && isForwardBoundaryIndex(pageIndex);
  const previousPageDisabled = flowMode === 'scroll'
    ? pageCount <= 0 || scrollPercent <= 0
    : session?.type === 'pdf'
    ? pageCount <= 0 || pageIndex <= 0
    : flowMode !== 'scroll' && wholeBookStart && pageIndex <= 0;
  const nextPageDisabled = pageCount <= 0 || (atForwardBoundary && !hasNextBook);
  const toolbarPageDirectionOptions = {
    mode: readerSettings.arrowKeyMode,
    readingDirection: session?.type === 'comic' ? readingDirection : 'ltr',
  };
  const toolbarLeftPageDelta = viewerArrowKeyPageDelta('ArrowLeft', toolbarPageDirectionOptions) ?? -1;
  const toolbarRightPageDelta = viewerArrowKeyPageDelta('ArrowRight', toolbarPageDirectionOptions) ?? 1;
  const previousPageButtonState = {
    title: `${viewerText('viewer.toolbar.previous_page', '이전장')} (${toolbarLeftPageDelta < 0 ? '←' : '→'} / ↑ / PageUp)`,
    disabled: previousPageDisabled,
  };
  const nextPageButtonState = {
    title: `${viewerText('viewer.toolbar.next_page', '다음장')} (${toolbarLeftPageDelta > 0 ? '←' : '→'} / ↓ / PageDown)`,
    disabled: nextPageDisabled,
  };
  const toolbarLeftPageButtonState = toolbarLeftPageDelta < 0
    ? previousPageButtonState
    : nextPageButtonState;
  const toolbarRightPageButtonState = toolbarRightPageDelta < 0
    ? previousPageButtonState
    : nextPageButtonState;
  const slideNavAvailable = Boolean(session && pageCount > 0 && (session.type !== 'pdf' || pdfDocument));
  const slideNavDirection = session?.type === 'comic' && readingDirection === 'rtl' ? 'rtl' : 'ltr';
    const firstPageButtonState = {
        title: `${viewerText('viewer.toolbar.first_page', '처음으로')} (Home)`,
        disabled: pageCount <= 0 || previousPageDisabled,
    };
    const lastPageButtonState = {
        title: `${viewerText('viewer.toolbar.last_page', '끝으로')} (End)`,
        disabled: pageCount <= 0 || (flowMode === 'scroll' ? scrollPercent >= 100 : atForwardBoundary),
    };
    const toolbarLeftBoundaryState = toolbarLeftPageDelta < 0 ? firstPageButtonState : lastPageButtonState;
    const toolbarRightBoundaryState = toolbarRightPageDelta < 0 ? firstPageButtonState : lastPageButtonState;
    const slideLeftPageDelta = slideNavDirection === 'rtl' ? 1 : -1;
    const slideRightPageDelta = -slideLeftPageDelta;
    const slideLeftPageState = slideLeftPageDelta < 0 ? previousPageButtonState : nextPageButtonState;
    const slideRightPageState = slideRightPageDelta < 0 ? previousPageButtonState : nextPageButtonState;
    const slideLeftBoundaryState = slideLeftPageDelta < 0 ? firstPageButtonState : lastPageButtonState;
    const slideRightBoundaryState = slideRightPageDelta < 0 ? firstPageButtonState : lastPageButtonState;
  const backgroundMode = supportsBackgroundSettings
    ? viewerBackground.mode
    : 'solid';
  const toolbarVisible = toolbarPinnedOpen || toolbarPeekOpen;
  const toolbarToggleTitle = toolbarPinnedOpen
    ? viewerText('viewer.toolbar.hide_toolbar', '툴바 숨기기 (Tab)')
    : viewerText('viewer.toolbar.show_toolbar', '툴바 표시 (Tab)');
  const appClassName = `viewer-app is-background-${backgroundMode} lang-${viewerLanguage} ${initialRenderLoading ? 'is-initial-render-loading' : ''} ${slideNavAvailable && slideNavOpen ? 'has-slide-nav-open' : ''} ${toolbarPinnedOpen ? 'is-toolbar-pinned' : 'is-toolbar-unpinned'} ${toolbarVisible ? 'is-toolbar-visible' : 'is-toolbar-hidden'} ${toolbarPeekOpen && !toolbarPinnedOpen ? 'is-toolbar-peek' : ''}`.trim();
  const appStyle = {
    '--viewer-background-solid': viewerBackground.color,
    '--viewer-content-bg': viewerBackground.color,
    '--viewer-toolbar-height': `${toolbarHeight}px`,
    '--viewer-slide-height': `${SLIDE_NAV_HEIGHT}px`,
    '--viewer-slide-paper-scale': Math.min(1, Math.max(1, readerViewport.height - SLIDE_NAV_HEIGHT - READER_STAGE_PADDING * 2)
        / Math.max(1, readerPageMetrics.pageFrameHeight)),
  };
  const ambientTurnActive = backgroundMode === 'immersive'
    && pageTurn.active
    && pageTurn.phase === 'animating'
    && pageTurn.effect !== 'none'
    && pageTurn.effect !== 'page';
  const flipBookAmbientActive = backgroundMode === 'immersive'
    && ['comic', 'pdf'].includes(session?.type)
    && flowMode === 'spread'
    && readerSettings.pageEffect === 'page';
  const ambientBackdropStyle = backgroundMode === 'immersive'
    ? {
      backgroundImage: immersiveGradientForPage(flipBookAmbientActive ? 0 : ambientTurnActive ? pageTurn.fromIndex : pageIndex),
      '--viewer-ambient-next-gradient': ambientTurnActive ? immersiveGradientForPage(pageTurn.toIndex) : 'none',
      '--viewer-ambient-turn-progress': ambientTurnActive ? 1 : 0,
      '--viewer-ambient-turn-texture-color': 'rgba(0, 0, 0, 0)',
      '--viewer-ambient-turn-duration': `${ambientTurnActive ? pageTurn.duration || 180 : 80}ms`,
    }
    : undefined;
  const isPageMode = flowMode !== 'scroll';
  const contentClassName = `viewer-content ${isPageMode ? 'is-page-mode' : ''} ${isReaderDocument && isPageMode ? 'is-reader-paged' : ''}`.trim();
  const runToolbarAction = useCallback(action => event => {
    action?.(event);
    restoreViewerFocus();
  }, [restoreViewerFocus]);
  const renderSlideThumbs = () => {
    if (readingOpeningPages) return null;
    if (!slideNavAvailable) return null;
    if (session?.type === 'pdf') {
      const pdfSlideThumbGroups = buildSlideThumbGroups({
        items: Array.from({ length: pdfPageCount }, (_, index) => index),
        spread: flowMode === 'spread',
        getStepSizeForIndex,
      });
      return pdfSlideThumbGroups.map(group => {
        const pageLabel = slideThumbPageLabel(group.pageIndexes);
        const items = group.pageIndexes.map(index => ({
          pageIndex: index,
          pageNumber: index + 1,
        }));
        return (
          <PdfSlideThumb
            key={`${session?.id || 'pdf-thumb'}-${group.groupStartIndex}`}
            pdfDocument={pdfDocument}
            items={items}
            pageLabel={pageLabel}
            ariaPageLabel={pageLabel}
            active={group.pageIndexes.includes(pageIndex)}
            onClick={runToolbarAction(() => goSlideNavPage(group.groupStartIndex))}
          />
        );
      });
    }
    if (session?.type === 'comic') {
      const comicSlideThumbGroups = buildComicSlideThumbGroups({
        pages,
        spread: flowMode === 'spread',
        readingDirection,
        getStepSizeForIndex,
      });
      return comicSlideThumbGroups.map(group => {
        const pageLabel = slideThumbPageLabel(group.pageIndexes);
        const items = group.pageIndexes.map((index, itemIndex) => {
          const page = group.pages[itemIndex];
          const fallbackSrc = pageData[page.name];
          return {
            page,
            pageIndex: index,
            pageNumber: index + 1,
            src: fallbackSrc || comicBackgroundPageUrl(page?.pageUrl),
            hasFallbackSrc: Boolean(fallbackSrc),
            onLoad: event => {
              const { naturalWidth, naturalHeight } = event.currentTarget;
              rememberComicPageImageSize(page.name, naturalWidth, naturalHeight);
            },
            onFallback: () => loadComicPage(index, { force: true }),
          };
        });
        return (
          <ComicSlideThumb
            key={`${session.id || session.filePath || 'comic'}-${group.groupStartIndex}`}
            items={items}
            pageLabel={pageLabel}
            ariaPageLabel={pageLabel}
            active={group.pageIndexes.includes(pageIndex)}
            navigationDirection={slideNavDirection}
            onClick={runToolbarAction(() => goSlideNavPage(group.groupStartIndex))}
          />
        );
      });
    }
    if (session?.type === 'epub' || session?.type === 'text') {
      const readerItems = session.type === 'epub' ? epubPages : textReaderItems;
      const renderGroup = group => {
        const pageLabel = slideThumbPageLabel(group.pageIndexes);
        const items = group.pageIndexes.map((index, itemIndex) => ({
          item: group.items[itemIndex],
          pageIndex: index,
          pageNumber: index + 1,
        }));
        return (
          <ReaderSlideThumb
            key={`${session.id || session.filePath || 'reader'}-${group.groupStartIndex}`}
            items={items}
            pageLabel={pageLabel}
            ariaPageLabel={pageLabel}
            active={group.pageIndexes.includes(pageIndex)}
            centerOnActive={session.type !== 'epub'}
            onClick={runToolbarAction(() => goSlideNavPage(group.groupStartIndex))}
          />
        );
      };
      if (session.type === 'epub') {
          return <EpubSlideThumbWindow items={readerItems} spread={flowMode === 'spread'} pageIndex={pageIndex} renderGroup={renderGroup} />;
      }
      const startIndex = Math.max(0, pageIndex - READER_SLIDE_WINDOW_RADIUS);
      const endIndex = Math.min(readerItems.length, pageIndex + READER_SLIDE_WINDOW_RADIUS + 1);
      const readerSlideThumbGroups = buildSlideThumbGroups({
          items: readerItems,
          spread: flowMode === 'spread',
          getStepSizeForIndex,
      }).filter(group => group.pageIndexes.some(index => index === 0 || index === readerItems.length - 1 || (index >= startIndex && index < endIndex)));
      return readerSlideThumbGroups.map(renderGroup);
    }
    return null;
  };

  if (session?.type === 'audio') {
    return (
      <AudiobookViewer
        session={session}
        readingLibraryPathsRef={readingLibraryPathsRef}
        language={viewerLanguage}
        isFullscreen={isFullscreen}
        adjacentLoading={adjacentLoading}
        onToggleFullscreen={toggleFullscreen}
        onClose={() => window.viewerAPI?.closeWindow?.()}
        onMoveAdjacent={moveAdjacentBook}
        onOpenQueueItem={openAudioQueueItem}
      />
    );
  }

  return (
    <div className={appClassName} style={appStyle} lang={viewerLanguage}>
        <TooltipLayer />
      {backgroundMode === 'immersive' && (
        <div
          className="viewer-ambient-backdrop has-gradient"
          style={ambientBackdropStyle}
          aria-hidden="true"
        />
      )}
      {initialRenderLoading && (
        <div
          className="viewer-initial-render-loading"
          role="status"
          aria-live="polite"
          aria-label={viewerText('viewer.common.loading', 'Loading...')}
        >
          <span className="viewer-initial-render-loading-indicator">
            {reducedMotion
                ? <span>{viewerText('viewer.common.loading', 'Loading...')}</span>
                : <img src={loadingCat} alt="" />}
            {showInitialRenderRefresh && (
                <button
                    type="button"
                    className="viewer-initial-render-refresh"
                    onClick={() => window.location.reload()}
                >
                    {viewerText('action_refresh', '새로고침')}
                </button>
            )}
          </span>
        </div>
      )}
      {!toolbarPinnedOpen && (
        <div
          className="viewer-toolbar-hover-zone"
          aria-hidden="true"
          onPointerEnter={showToolbarPeek}
          onPointerLeave={() => scheduleToolbarPeekClose()}
        />
      )}
      <header
        ref={toolbarRef}
        className="viewer-toolbar"
        onPointerEnter={showToolbarPeek}
        onPointerLeave={() => scheduleToolbarPeekClose()}
      >
        <div className="viewer-tool-cluster viewer-toolbar-toggle-cluster" aria-label={viewerText('viewer.toolbar.visibility_group', '툴바 표시')}>
          <ToolbarButton
            title={toolbarToggleTitle}
            iconSrc={toolbarIcon}
            active={toolbarVisible}
            className="viewer-toolbar-toggle"
            onClick={toggleToolbarPinned}
          />
        </div>
        <div className="viewer-title" data-tooltip={session?.filePath || ''}>
          <span>{session?.fileName || 'BookManagerViewer'}</span>
          <small>{progressText}</small>
        </div>
        <div className="viewer-tool-group">
          <div className="viewer-tool-cluster" aria-label={viewerText('viewer.toolbar.file_navigation', '파일 이동')}>
            <ToolbarButton
              title={viewerText('viewer.toolbar.previous_file', '이전파일 ({shortcut})', { shortcut: '[' })}
              icon="anglesLeft"
              disabled={!hasPreviousBook || adjacentLoading}
              onClick={runToolbarAction(() => moveAdjacentBook(-1))}
            />
            <ToolbarButton
              title={viewerText('viewer.toolbar.next_file', '다음파일 ({shortcut})', { shortcut: ']' })}
              icon="anglesRight"
              disabled={!hasNextBook || adjacentLoading}
              onClick={runToolbarAction(() => moveAdjacentBook(1))}
            />
          </div>
          <div className="viewer-tool-cluster" aria-label={viewerText('viewer.toolbar.page_navigation', '페이지 이동')}>
            <ToolbarButton
                title={toolbarLeftBoundaryState.title}
                icon="backwardStep"
                disabled={toolbarLeftBoundaryState.disabled}
                onClick={runToolbarAction(() => goBoundaryPage(toolbarLeftPageDelta))}
            />
            <ToolbarButton
              title={toolbarLeftPageButtonState.title}
              icon="angleLeft"
              disabled={toolbarLeftPageButtonState.disabled}
              onClick={runToolbarAction(() => movePage(toolbarLeftPageDelta))}
            />
            <ToolbarButton
              title={toolbarRightPageButtonState.title}
              icon="angleRight"
              disabled={toolbarRightPageButtonState.disabled}
              onClick={runToolbarAction(() => movePage(toolbarRightPageDelta))}
            />
            <ToolbarButton
                title={toolbarRightBoundaryState.title}
                icon="forwardStep"
                disabled={toolbarRightBoundaryState.disabled}
                onClick={runToolbarAction(() => goBoundaryPage(toolbarRightPageDelta))}
            />
          </div>
          {supportsViewControls && (
            <div className="viewer-tool-cluster" aria-label={viewerText('viewer.toolbar.fit_group', '화면맞춤')}>
              {VIEW_MODES.map(option => (
                <ToolbarButton
                  key={option.id}
                  title={`${viewerText(option.labelKey, option.label)} (${option.key})`}
                  iconSrc={option.iconSrc}
                  iconRotate={option.rotate || 0}
                  active={viewMode === option.id}
                  onClick={runToolbarAction(() => {
                        resetScrollZoomOffset();
                    setViewMode(option.id);
                    if (option.id === 'actual') setZoom(100);
                  })}
                />
              ))}
            </div>
          )}
          {supportsZoomControls && (
            <div className="viewer-tool-cluster" aria-label={viewerText('viewer.toolbar.zoom_group', '확대/축소')}>
              <ZoomControl
                zoom={zoom}
                step={zoomStep}
                onZoomChange={setZoomValue}
                onReset={() => setZoomValue(100)}
                onWheel={handleZoomWheel}
              />
            </div>
          )}
          {supportsFlowControls && (
            <div className="viewer-tool-cluster" aria-label={viewerText('viewer.toolbar.read_mode_group', '읽기모드')}>
              {FLOW_MODES.map(option => (
                <ToolbarButton
                  key={option.id}
                  title={viewerText(option.labelKey, option.label)}
                  iconSrc={option.iconSrc}
                  active={selectedFlowMode === option.id}
                  className={option.id === 'scroll' && autoScrolling ? 'is-auto-scrolling' : ''}
                  ariaControls={option.id === 'scroll' ? 'viewer-scroll-menu' : undefined}
                  onClick={runToolbarAction(() => {
                      if (selectedFlowMode !== option.id) updateFlowMode(option.id);
                  })}
                />
              ))}
            </div>
          )}
          {isReaderDocument && (
            <div className="viewer-tool-cluster viewer-tts-cluster" aria-label={viewerText('viewer.tts.group', 'TTS')}>
              <ViewerTtsControls
                playbackRef={ttsPlaybackRef}
                key={isOriginalEpub ? 'epub-original' : 'optimized'}
                sessionId={session.id}
                sessionPreview={session.preview === true}
                text={currentTtsText}
                prefetchPages={ttsPrefetchPages}
                previousPages={ttsPreviousPages}
                pageIndex={pageIndex}
                pageCount={pageCount}
                language={viewerLanguage}
                onMovePage={movePage}
                onMoveToPage={goPageIndex}
                onOpenTtsSettings={window.viewerAPI?.openTtsSettings}
                onToast={showViewerToast}
                onPlaybackChange={setEpubTtsActive}
                onReadingPlaybackChange={setReadingTtsPlaying}
                onMenuOpenChange={setTtsMenuOpen}
                onMenuOpen={() => {
                    setTtsRequested(true);
                    cancelMotion();
                }}
              />
            </div>
          )}
          {session?.type === 'comic' && (
            <div className="viewer-tool-cluster" aria-label={viewerText('viewer.toolbar.reading_direction_group', '읽기방향')}>
              <ToolbarButton
                title={readingDirection === 'ltr'
                  ? viewerText('viewer.toolbar.reading_direction_ltr', '읽기방향: 왼쪽에서 오른쪽')
                  : viewerText('viewer.toolbar.reading_direction_rtl', '읽기방향: 오른쪽에서 왼쪽')}
                iconSrc={leftReadIcon}
                active={readingDirection === 'rtl'}
                onClick={runToolbarAction(() => setReadingDirection(current => current === 'rtl' ? 'ltr' : 'rtl'))}
              />
            </div>
          )}
          <div className="viewer-tool-cluster" aria-label={viewerText('viewer.toolbar.slide_nav_group', '슬라이드 탐색 바')}>
            <ToolbarButton
              title={slideNavOpen
                ? viewerText('viewer.toolbar.hide_slide_nav', '슬라이드 탐색 바 숨기기')
                : viewerText('viewer.toolbar.show_slide_nav', '슬라이드 탐색 바 표시')}
              iconSrc={slideNavigationIcon}
              active={slideNavOpen}
              disabled={!slideNavAvailable}
              onClick={runToolbarAction(() => setSlideNavOpen(current => !current))}
            />
          </div>
          {session?.type === 'comic' && (
            <div className="viewer-tool-cluster" aria-label={viewerText('viewer.toolbar.cover_group', 'Cover')}>
              <ToolbarButton title={viewerText('viewer.toolbar.cover_first', '첫 장 단독 표시')} active={spreadCoverFirst} onClick={runToolbarAction(() => setSpreadCoverFirst(current => !current))}>Cover</ToolbarButton>
            </div>
          )}
          {supportsNavigationPanel && (
            <div className="viewer-tool-cluster" aria-label={viewerText('viewer.navigation.title', '목차 및 검색')}>
              <ToolbarButton
                title={`${viewerText('viewer.navigation.title', '목차 및 검색')} (${searchShortcut} / ${tocShortcut})`}
                iconSrc={listSearchIcon}
                active={navigationPanelOpen}
                onClick={() => setNavigationPanelOpen(current => !current)}
              />
            </div>
          )}
          <div className="viewer-tool-cluster" aria-label={viewerText('viewer.toolbar.bookmark_group', '책갈피')}>
            <div className="viewer-bookmark-menu-wrap">
              <ToolbarButton title={`${viewerText('viewer.toolbar.bookmark', '책갈피')} · ${viewerText('viewer.bookmark.add', '책갈피 추가 (B)')}`} icon="bookmark" active={bookmarkMenuOpen} ariaExpanded={bookmarkMenuOpen} onClick={() => setBookmarkMenuOpen(current => !current)} />
                <MenuSurface open={bookmarkMenuOpen} origin="top right" className="viewer-bookmark-menu">
                    {bookmarkMenuOpen && <>
                  <button type="button" onClick={addBookmark}>{viewerText('viewer.bookmark.add', '책갈피 추가 (B)')}</button>
                  <button type="button" onClick={clearBookmarks}>{viewerText('viewer.bookmark.clear_all', '책갈피 모두 삭제')}</button>
                  <button type="button" onClick={() => {
                      setBookmarkMenuOpen(false);
                      setBookmarkEditorOpen(true);
                  }}>{viewerText('viewer.bookmark.edit', '책갈피 편집')}</button>
                  <div className="viewer-bookmark-list">
                    {bookmarks.map(bookmark => (
                      <button key={bookmark.id} type="button" onClick={() => goBookmark(bookmark)}>
                        {bookmark.label}
                      </button>
                    ))}
                  </div>
                    </>}
                </MenuSurface>
            </div>
          </div>
          <div className="viewer-tool-cluster" aria-label={viewerText('viewer.toolbar.fullscreen', '전체화면 전환')}>
            <ToolbarButton
              title={fullscreenTitle}
              iconSrc={fullScreenIcon}
              active={isFullscreen}
              onClick={runToolbarAction(toggleFullscreen)}
            />
          </div>
          <div className="viewer-tool-cluster" aria-label={viewerText('viewer.toolbar.help_group', '사용법')}>
            <ToolbarButton
              title={viewerText('viewer.toolbar.help', '사용법')}
              iconSrc={helpIcon}
              active={helpOpen}
              onClick={() => setHelpOpen(true)}
            />
          </div>
          {supportsSettingsButton && (
            <div className="viewer-tool-cluster" aria-label={viewerText('viewer.toolbar.settings_group', '설정')}>
              <ToolbarButton
                title={translatedSettingsButtonTitle}
                icon="gear"
                active={settingsOpen}
                onClick={() => setSettingsOpen(current => !current)}
              />
            </div>
          )}
        </div>
      </header>
        <ViewerScrollPopover
            open={supportsFlowControls && flowMode === 'scroll' && !ttsMenuOpen}
            settings={scrollSettings}
            onChange={updateScrollSettings}
            autoScrolling={autoScrolling}
            onToggleAutoScroll={handleToggleAutoScroll}
            autoScrollDisabled={ttsMenuOpen}
            disabled={loading || initialRenderLoading || pageCount <= 0 || Boolean(error)}
        />
        {session?.type === 'epub' && epubAudioMapping.tracks.length > 0 && (
            <EpubAudioControls
                player={epubAudioPlayer}
                tracks={epubAudioPlaylist}
                settings={epubAudioSettings}
                onSettingsChange={updateEpubAudioSettings}
                language={viewerLanguage}
                suspended={epubTtsActive || selectionTtsLoading}
                slideNavOpen={slideNavOpen}
            />
        )}
      {session?.type === 'epub' && !isOriginalEpub && epubStylesheet ? (
        <style>{epubStylesheet}</style>
      ) : null}
      <main
        className={contentClassName}
        aria-busy={session?.type === 'epub' && initialRenderLoading && !error ? true : undefined}
        ref={scrollRef}
        tabIndex={-1}
        onScroll={handleScroll}
        onContextMenu={handleContentContextMenu}
        onDoubleClick={handleContentDoubleClick}
        onMouseDown={handleContentMiddleClick}
        onAuxClick={handleContentMiddleClick}
        onPointerDown={handleContentPointerDown}
        onPointerMove={handleContentPointerMove}
        onPointerUp={handleContentPointerUp}
        onPointerCancel={handleContentPointerCancel}
        onLostPointerCapture={handleContentPointerCancel}
        onTouchStart={handleTouchSwipeStart}
        onTouchMove={handleTouchSwipeMove}
        onTouchEnd={handleTouchSwipeEnd}
        onTouchCancel={handleTouchSwipeCancel}
      >
        {renderContent()}
      </main>
        {isPageMode && toolbarPinnedOpen && (
            <ViewerPosition
                key={session?.id || session?.filePath}
                current={selectedPageIndex + 1}
                count={pageCount}
                direction={slideNavDirection}
                label={viewerText('viewer.toolbar.page_navigation', '페이지 이동')}
                disabled={loading || initialRenderLoading || !pageCountReadyForNavigation || readingOpeningPages || !!error}
                onNavigate={goNavigationPage}
                onReturn={restoreViewerFocus}
            />
        )}
      {renderReaderMeasurementStage()}
      <Toast toast={viewerToast} onClose={setViewerToast} viewer />
      {slideNavAvailable && (
        <div className={`viewer-slide-nav ${slideNavOpen ? 'is-open' : 'is-closed'}`}>
          <button
            type="button"
            className="viewer-slide-toggle"
            aria-label={slideNavOpen
              ? viewerText('viewer.navigation.close_page_nav', '페이지 네비게이션 닫기')
              : viewerText('viewer.navigation.open_page_nav', '페이지 네비게이션 열기')}
            data-tooltip={slideNavOpen
              ? viewerText('viewer.navigation.close_page_nav', '페이지 네비게이션 닫기')
              : viewerText('viewer.navigation.open_page_nav', '페이지 네비게이션 열기')}
            aria-expanded={slideNavOpen}
            onClick={runToolbarAction(() => setSlideNavOpen(current => !current))}
          >
            <FaIcon name={slideNavOpen ? 'angleDown' : 'angleUp'} />
          </button>
            <div className="viewer-slide-controls" aria-hidden={!slideNavOpen} inert={slideNavOpen ? undefined : ''}>
                <div className="viewer-slide-buttons" role="group" aria-label={viewerText('viewer.toolbar.page_navigation', '페이지 이동')}>
                    <ToolbarButton
                        title={slideLeftBoundaryState.title}
                        icon="backwardStep"
                        className="viewer-slide-boundary-button"
                        iconSize={12}
                        disabled={slideLeftBoundaryState.disabled}
                        onClick={runToolbarAction(() => goBoundaryPage(slideLeftPageDelta))}
                    />
                    <ToolbarButton
                        title={slideLeftPageState.title}
                        icon="angleLeft"
                        className="viewer-slide-page-button"
                        iconSize={18}
                        disabled={slideLeftPageState.disabled}
                        onClick={runToolbarAction(() => movePage(slideLeftPageDelta))}
                    />
                </div>
                <div
                    className="viewer-slide-strip"
                    dir={slideNavDirection}
                    aria-label={viewerText('viewer.navigation.page_nav', '페이지 네비게이션')}
                    onWheel={handleSlideNavWheel}
                >
                    {!initialRenderLoading && (!['epub', 'comic'].includes(session?.type) || slideNavOpen) && renderSlideThumbs()}
                </div>
                <div className="viewer-slide-buttons" role="group" aria-label={viewerText('viewer.toolbar.page_navigation', '페이지 이동')}>
                    <ToolbarButton
                        title={slideRightPageState.title}
                        icon="angleRight"
                        className="viewer-slide-page-button"
                        iconSize={18}
                        disabled={slideRightPageState.disabled}
                        onClick={runToolbarAction(() => movePage(slideRightPageDelta))}
                    />
                    <ToolbarButton
                        title={slideRightBoundaryState.title}
                        icon="forwardStep"
                        className="viewer-slide-boundary-button"
                        iconSize={12}
                        disabled={slideRightBoundaryState.disabled}
                        onClick={runToolbarAction(() => goBoundaryPage(slideRightPageDelta))}
                    />
                </div>
            </div>
        </div>
      )}
      {supportsNavigationPanel && (
        <MemoizedViewerNavigationPanel
          open={navigationPanelOpen}
          session={session}
          thumbnailSrc={navigationThumbnailSrc}
          author={navigationAuthor}
          searchInputRef={navigationSearchInputRef}
          query={bookSearchQuery}
          onQueryChange={setBookSearchQuery}
          onSearch={performBookSearch}
          activeTab={navigationTab}
          onTabChange={setNavigationTab}
          tocItems={tocItems}
          activeTocId={activeTocId}
          exactPageNumbers={!readingOpeningPages}
          highlights={session?.type === 'epub' ? readerHighlights : highlights}
          searchResults={bookSearchResults}
          searchLoading={bookSearchLoading}
          onClose={runToolbarAction(() => setNavigationPanelOpen(false))}
          onTocClick={goNavigationPage}
          onHighlightClick={goHighlight}
          onHighlightDelete={deleteHighlight}
          onSearchClick={goSearchResult}
        />
      )}
          <MenuSurface
            open={selectionMenu?.kind === 'comic-flow'}
            className="viewer-context-menu"
            style={{ left: selectionMenu?.x, top: selectionMenu?.y }}
            onMouseDown={event => event.stopPropagation()}
          >
            {selectionMenu && selectionMenu.kind === 'comic-flow' && (
            <button type="button" onClick={toggleComicSinglePageFromSelection}>
              {selectionMenu.isSinglePage
                ? viewerText('viewer.context.comic_single_page_clear', '단독장 분리 해제')
                : viewerText('viewer.context.comic_single_page', '이 페이지를 단독장으로 분리')}
            </button>
            )}
          </MenuSurface>
            <MenuSurface
                ref={selectionToolbarRef}
                open={selectionMenu?.kind === 'text-selection'}
                origin={selectionToolbarLayout?.placement === 'below' ? 'top center' : 'bottom center'}
                className={`viewer-selection-toolbar is-${selectionToolbarLayout?.placement || 'above'} has-menus-${selectionToolbarLayout?.submenuPlacement || 'below'}`}
                style={{ left: selectionToolbarLayout?.x, top: selectionToolbarLayout?.y }}
                role="toolbar"
                aria-label={viewerText('viewer.context.selection_toolbar', '선택 텍스트 도구')}
                onPointerDown={event => event.stopPropagation()}
                onMouseDown={event => {
                    event.preventDefault();
                    event.stopPropagation();
                }}
            >
                {selectionMenu && selectionMenu.kind === 'text-selection' && <>
                <div className="viewer-selection-colors" role="group" aria-label={viewerText('viewer.context.add_highlight_short', '하이라이트')}>
                    {HIGHLIGHT_COLORS.map(color => (
                        <button
                            key={color.id}
                            type="button"
                            className="viewer-selection-color"
                            title={viewerText(color.labelKey, color.label)}
                            aria-label={viewerText(color.labelKey, color.label)}
                            onClick={() => addHighlightFromSelection(color.id)}
                        >
                            <span className={`viewer-highlight-swatch is-${color.id}`} aria-hidden="true" />
                        </button>
                    ))}
                    <button
                        type="button"
                        className="viewer-selection-color is-underline"
                        title={viewerText('viewer.context.add_underline', '밑줄 긋기')}
                        aria-label={viewerText('viewer.context.add_underline', '밑줄 긋기')}
                        onClick={() => addHighlightFromSelection('underline')}
                    >
                        <FaIcon name="underline" size={16} />
                    </button>
                    <button
                        type="button"
                        className="viewer-selection-color is-strikethrough"
                        title={viewerText('viewer.context.add_strikethrough', '취소선 긋기')}
                        aria-label={viewerText('viewer.context.add_strikethrough', '취소선 긋기')}
                        onClick={() => addHighlightFromSelection('strikethrough')}
                    >
                        <FaIcon name="strikethrough" size={16} />
                    </button>
                </div>
                <div className="viewer-selection-actions">
                    <button
                        type="button"
                        className={`viewer-selection-tool${selectionTtsLoading ? ' is-loading' : ''}`}
                        title={viewerText('viewer.context.tts_selection', '선택 영역 TTS 읽기')}
                        aria-busy={selectionTtsLoading}
                        disabled={selectionTtsLoading}
                        onClick={speakSelectionText}
                    >
                        <FaIcon
                            name={selectionTtsLoading ? 'spinner' : 'volumeHigh'}
                            className={selectionTtsLoading ? 'viewer-selection-tts-spinner' : ''}
                        />
                        <span>{viewerText('viewer.context.tts_selection_short', 'TTS')}</span>
                    </button>
                    <button type="button" className="viewer-selection-tool" onClick={copySelectionText}>
                        <FaIcon name="copy" />
                        <span>{viewerText('viewer.context.copy', '복사')}</span>
                    </button>
                    <div className={`viewer-selection-menu${selectionSubmenu === 'search' ? ' is-open' : ''}`}>
                        <button
                            type="button"
                            className="viewer-selection-tool"
                            aria-haspopup="menu"
                            aria-expanded={selectionSubmenu === 'search'}
                            onClick={() => setSelectionSubmenu(current => current === 'search' ? null : 'search')}
                        >
                            <span className="viewer-selection-tool-icon"><FaIcon name="search" /><FaIcon name="angleDown" size={8} /></span>
                            <span>{viewerText('viewer.lookup.title', '검색')}</span>
                        </button>
                        <MenuSurface open={selectionSubmenu === 'search'} origin={selectionToolbarLayout?.submenuPlacement === 'above' ? 'bottom right' : 'top right'} className="viewer-selection-menu-list" role="menu" onClick={() => setSelectionSubmenu(null)}>
                            <button type="button" role="menuitem" onClick={searchBookFromSelection}>
                                {viewerText('viewer.context.search_in_book', '이 책에서 검색')}
                            </button>
                            <button type="button" role="menuitem" onClick={searchGoogleFromSelection}>
                                {viewerText('viewer.context.search_google', '구글 검색')}
                            </button>
                        </MenuSurface>
                    </div>
                    <div className={`viewer-selection-menu${selectionSubmenu === 'dictionary' ? ' is-open' : ''}`}>
                        <button
                            type="button"
                            className="viewer-selection-tool"
                            title={viewerText('viewer.context.dictionary_search', '사전 검색')}
                            aria-haspopup="menu"
                            aria-expanded={selectionSubmenu === 'dictionary'}
                            onClick={() => setSelectionSubmenu(current => current === 'dictionary' ? null : 'dictionary')}
                        >
                            <span className="viewer-selection-tool-icon"><FaIcon name="bookOpen" /><FaIcon name="angleDown" size={8} /></span>
                            <span>{viewerText('viewer.context.dictionary_search_short', '사전')}</span>
                        </button>
                        <MenuSurface open={selectionSubmenu === 'dictionary'} origin={selectionToolbarLayout?.submenuPlacement === 'above' ? 'bottom right' : 'top right'} className="viewer-selection-menu-list" role="menu" onClick={() => setSelectionSubmenu(null)}>
                            <button type="button" role="menuitem" onClick={() => openSelectionDictionary('naver')}>
                                {viewerText('viewer.context.dictionary_naver', 'Naver 사전')}
                            </button>
                            <button type="button" role="menuitem" onClick={() => openSelectionDictionary('google')}>
                                {viewerText('viewer.context.dictionary_google', 'Google 사전')}
                            </button>
                            <button type="button" role="menuitem" onClick={() => openSelectionDictionary('wikipedia')}>
                                {viewerText('viewer.context.dictionary_wikipedia', '위키피디아')}
                            </button>
                        </MenuSurface>
                    </div>
                    <div className={`viewer-selection-menu${selectionSubmenu === 'translation' ? ' is-open' : ''}`}>
                        <button
                            type="button"
                            className="viewer-selection-tool"
                            title={viewerText('viewer.context.translate', '번역')}
                            aria-haspopup="menu"
                            aria-expanded={selectionSubmenu === 'translation'}
                            onClick={() => setSelectionSubmenu(current => current === 'translation' ? null : 'translation')}
                        >
                            <span className="viewer-selection-tool-icon"><FaIcon name="language" /><FaIcon name="angleDown" size={8} /></span>
                            <span>{viewerText('viewer.context.translate_short', '번역')}</span>
                        </button>
                        <MenuSurface open={selectionSubmenu === 'translation'} origin={selectionToolbarLayout?.submenuPlacement === 'above' ? 'bottom right' : 'top right'} className="viewer-selection-menu-list" role="menu" onClick={() => setSelectionSubmenu(null)}>
                            <button type="button" role="menuitem" onClick={() => openSelectionTranslation('google')}>
                                {viewerText('viewer.context.translate_google', 'Google 번역')}
                            </button>
                            <button type="button" role="menuitem" onClick={() => openSelectionTranslation('deepl')}>
                                {viewerText('viewer.context.translate_deepl', 'DeepL 번역')}
                            </button>
                        </MenuSurface>
                    </div>
                </div>
                </>}
            </MenuSurface>
      <ViewerLookupPanel lookup={lookupPanel} onClose={() => setLookupPanel(null)} />
      <ImageLightbox image={imageLightbox} onClose={() => setImageLightbox(null)} />
      <ViewerHelpModal open={helpOpen} onClose={() => setHelpOpen(false)} />
      <ReaderSettingsPanel
        open={settingsOpen}
        sessionType={session?.type}
        settings={readerSettings}
        fontGroups={fontGroups}
        backgroundSettings={viewerBackground}
        onBackgroundChange={updateViewerBackground}
        onChange={updateReaderSettings}
        onReset={() => isOriginalEpub
            ? updateReaderSettings({
                paperSize: DEFAULT_READER_PAPER_SIZE,
                epubOriginalTheme: 'original',
                epubOriginalVerticalPadding: DEFAULT_READER_SETTINGS.epubOriginalVerticalPadding,
                epubOriginalHorizontalPadding: DEFAULT_READER_SETTINGS.epubOriginalHorizontalPadding,
            })
            : setReaderSettings(normalizeReaderSettings())}
        onClose={runToolbarAction(() => setSettingsOpen(false))}
        viewMode={supportsViewControls ? viewMode : null}
        flowMode={supportsFlowControls ? selectedFlowMode : null}
        effectiveFlowMode={flowMode}
        spreadCoverFirst={spreadCoverFirst}
        readingDirection={readingDirection}
        slideNavOpen={slideNavOpen}
        slideNavAvailable={slideNavAvailable}
        onViewModeChange={nextViewMode => {
            resetScrollZoomOffset();
            setViewMode(nextViewMode);
            if (nextViewMode === 'actual') setZoom(100);
        }}
        onFlowModeChange={updateFlowMode}
        onSpreadCoverFirstChange={setSpreadCoverFirst}
        onReadingDirectionChange={setReadingDirection}
        onSlideNavChange={setSlideNavOpen}
        scrollSettings={scrollSettings}
        onScrollSettingsChange={updateScrollSettings}
        autoScrolling={autoScrolling}
        onToggleAutoScroll={handleToggleAutoScroll}
        scrollControlsDisabled={loading || initialRenderLoading || pageCount <= 0 || Boolean(error)}
        autoScrollDisabled={ttsMenuOpen}
        epubOriginalAvailable={epubOriginalAvailable}
      />
      {bookmarkEditorOpen && (
        <BookmarkEditor
          bookmarks={bookmarks}
          onClose={() => setBookmarkEditorOpen(false)}
          onDelete={deleteBookmark}
        />
      )}
    </div>
  );
}

export default ViewerApp;
