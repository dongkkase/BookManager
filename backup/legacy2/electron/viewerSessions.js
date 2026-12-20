import { collectEpubTtsEdits, epubTtsAnnotation } from './epubTts.js';
import fs from 'fs';
import fsp from 'fs/promises';
import path from 'path';
import { spawn } from 'child_process';
import { Worker } from 'node:worker_threads';
import { decodeHTMLStrict } from 'entities';
import {
    listZipEntriesFromFile,
    readZipEntryFromFile,
} from './core/zipArchive.js';
import {
    AUDIO_EXTENSIONS,
    inferAudioMimeType,
    readAudioMetadata,
} from './audioMetadata.js';
import { missingBinaryMessage } from './binaryPolicy.js';
import { comicRequestAbortedError, viewerComicPageCache, viewerComicQueue } from './viewerComicQueue.js';
import { parseComicInfoXml } from './comicInfoXml.js';
import { parseMediaUrl } from './epubEditor/authoring.js';
import {
    epubOriginalCssParts,
    rewriteEpubOriginalCssUrls,
    wrapEpubOriginalCssImport,
} from './epubOriginal.js';
import {
    EPUB_AUDIO_CACHE_BYTES,
    MAX_EPUB_AUDIO_BYTES,
    epubAudioMime,
    isEpubAudioEntry,
    parseEpubMediaOverlay,
    prepareEpubInlineAudio,
} from './epubAudio.js';

const COMIC_EXTENSIONS = new Set(['.zip', '.cbz', '.rar', '.cbr', '.7z', '.cb7']);
const IMAGE_EXTENSIONS = new Set(['.jpg', '.jpeg', '.png', '.webp', '.bmp', '.gif', '.svg']);
const FONT_EXTENSIONS = new Set(['.ttf', '.otf', '.woff', '.woff2']);
const PDF_EXTENSIONS = new Set(['.pdf']);
const EPUB_EXTENSIONS = new Set(['.epub']);
const TEXT_EXTENSIONS = new Set(['.txt', '.text', '.log', '.md']);
const SUPPORTED_VIEWER_EXTENSIONS = new Set([
    ...COMIC_EXTENSIONS,
    ...PDF_EXTENSIONS,
    ...EPUB_EXTENSIONS,
    ...TEXT_EXTENSIONS,
    ...AUDIO_EXTENSIONS,
]);
const MAX_EPUB_CHAPTER_BYTES = 8 * 1024 * 1024;
const MAX_EPUB_SPINE_DOCUMENTS = 10000;
const MAX_EPUB_LONG_SPINE_BYTES = 256 * 1024 * 1024;
const MAX_EPUB_STYLESHEET_BYTES = 1024 * 1024;
const MAX_AUDIO_ARTWORK_BYTES = 16 * 1024 * 1024;
const MAX_VIEWER_SESSIONS = 16;
const MAX_CACHED_COMIC_ARCHIVE_ENTRIES = 10000;
// This limits one extracted image, separately from the queue and retained-page cache.
const MAX_COMIC_PAGE_BYTES = 500 * 1024 * 1024;
const MAX_CANCELLED_COMIC_REQUEST_IDS = 1024;
let nextComicManagerId = 1;
const EPUB_CSS_PROPERTY_TO_REACT_STYLE = new Map([
    ['color', 'color'],
    ['background-color', 'backgroundColor'],
    ['box-sizing', 'boxSizing'],
    ['clear', 'clear'],
    ['display', 'display'],
    ['float', 'float'],
    ['font', 'font'],
    ['font-family', 'fontFamily'],
    ['font-size', 'fontSize'],
    ['font-style', 'fontStyle'],
    ['font-variant', 'fontVariant'],
    ['font-weight', 'fontWeight'],
    ['height', 'height'],
    ['letter-spacing', 'letterSpacing'],
    ['line-height', 'lineHeight'],
    ['margin', 'margin'],
    ['margin-bottom', 'marginBottom'],
    ['margin-left', 'marginLeft'],
    ['margin-right', 'marginRight'],
    ['margin-top', 'marginTop'],
    ['padding', 'padding'],
    ['padding-bottom', 'paddingBottom'],
    ['padding-left', 'paddingLeft'],
    ['padding-right', 'paddingRight'],
    ['padding-top', 'paddingTop'],
    ['max-height', 'maxHeight'],
    ['max-width', 'maxWidth'],
    ['min-height', 'minHeight'],
    ['min-width', 'minWidth'],
    ['object-fit', 'objectFit'],
    ['overflow', 'overflow'],
    ['text-align', 'textAlign'],
    ['text-align-last', 'textAlignLast'],
    ['text-decoration', 'textDecoration'],
    ['text-indent', 'textIndent'],
    ['vertical-align', 'verticalAlign'],
    ['white-space', 'whiteSpace'],
    ['width', 'width'],
]);
const EPUB_VIEWER_CONTROLLED_CSS_PROPERTIES = new Set([
    'background',
    'background-color',
    'color',
    'direction',
    'letter-spacing',
    'line-height',
    'text-orientation',
    'white-space',
    'word-break',
    'overflow-wrap',
    'writing-mode',
]);
const EPUB_CSS_UNSAFE_VALUE_PATTERN = /url\s*\(|expression\s*\(|javascript\s*:|@import|-moz-binding|behavior\s*:/i;
const EPUB_CSS_LENGTH_PATTERN = /^-?(?:\d+|\d*\.\d+)(?:px|em|rem|%|pt|pc|cm|mm|in|vh|vw|vmin|vmax)?$/i;
const EPUB_CSS_SELECTOR_UNSAFE_PATTERN = /[{};]|\b(?:script|iframe|object|embed|link|meta)\b/i;
const EPUB_CSS_FONT_SIZE_KEYWORDS = new Set([
    'xx-small', 'x-small', 'small', 'medium', 'large', 'x-large', 'xx-large', 'xxx-large',
    'smaller', 'larger',
]);
const EPUB_ALLOWED_HTML_TAGS = new Set([
    'a', 'abbr', 'article', 'b', 'blockquote', 'br', 'caption', 'cite', 'code', 'dd', 'div',
    'dl', 'dt', 'em', 'figcaption', 'figure', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'hr',
    'i', 'img', 'li', 'ol', 'p', 'pre', 'q', 'rp', 'rt', 'ruby', 's', 'section', 'small',
    'span', 'strong', 'sub', 'sup', 'table', 'tbody', 'td', 'tfoot', 'th', 'thead', 'tr',
    'u', 'ul',
]);
const EPUB_BLOCK_HTML_TAGS = new Set([
    'article', 'blockquote', 'dd', 'div', 'dl', 'dt', 'figcaption', 'figure', 'h1', 'h2',
    'h3', 'h4', 'h5', 'h6', 'hr', 'li', 'ol', 'p', 'pre', 'section', 'table', 'ul',
]);
const EPUB_CONTAINER_HTML_TAGS = new Set(['article', 'div', 'section']);
const EPUB_VOID_HTML_TAGS = new Set(['br', 'hr', 'img']);

function normalizeInnerPath(entryPath = '') {
    return String(entryPath || '').replace(/\\/g, '/').replace(/^\/+/, '').normalize('NFC');
}

function naturalCompare(left, right) {
    return String(left || '').localeCompare(String(right || ''), 'ko', {
        numeric: true,
        sensitivity: 'base',
    });
}

function compareComicPageNames(left, right) {
    const leftName = normalizeInnerPath(left);
    const rightName = normalizeInnerPath(right);
    const leftHasFirstPagePrefix = path.posix.basename(leftName).startsWith('!');
    const rightHasFirstPagePrefix = path.posix.basename(rightName).startsWith('!');

    if (leftHasFirstPagePrefix !== rightHasFirstPagePrefix) {
        return leftHasFirstPagePrefix ? -1 : 1;
    }
    return naturalCompare(leftName, rightName);
}

function isImageEntry(entryPath = '') {
    return IMAGE_EXTENSIONS.has(path.extname(entryPath).toLowerCase());
}

function isMacArchiveMetadataPath(entryPath = '') {
    const parts = normalizeInnerPath(entryPath)
        .split('/')
        .filter(Boolean);
    return parts.some(part => part === '__MACOSX' || part.startsWith('._'));
}

function isFontEntry(entryPath = '') {
    return FONT_EXTENSIONS.has(path.extname(entryPath).toLowerCase());
}

function imageMime(entryPath = '') {
    const extension = path.extname(entryPath).toLowerCase();
    if (extension === '.png') return 'image/png';
    if (extension === '.webp') return 'image/webp';
    if (extension === '.gif') return 'image/gif';
    if (extension === '.bmp') return 'image/bmp';
    if (extension === '.svg') return 'image/svg+xml';
    return 'image/jpeg';
}

function validImageDimensions(width, height) {
    const parsedWidth = Math.round(Number(width) || 0);
    const parsedHeight = Math.round(Number(height) || 0);
    if (parsedWidth < 1 || parsedHeight < 1 || parsedWidth > 100000 || parsedHeight > 100000) return null;
    return { width: parsedWidth, height: parsedHeight };
}

function readUInt24LE(buffer, offset) {
    if (!Buffer.isBuffer(buffer) || offset + 3 > buffer.length) return 0;
    return buffer[offset] + (buffer[offset + 1] << 8) + (buffer[offset + 2] << 16);
}

function imageDimensionsFromSvg(buffer) {
    const source = buffer.toString('utf8', 0, Math.min(buffer.length, 4096));
    const tag = source.match(/<svg\b[^>]*>/i)?.[0] || '';
    const width = tag.match(/\bwidth\s*=\s*(["'])([\d.]+)(?:px)?\1/i)?.[2];
    const height = tag.match(/\bheight\s*=\s*(["'])([\d.]+)(?:px)?\1/i)?.[2];
    const directDimensions = validImageDimensions(width, height);
    if (directDimensions) return directDimensions;
    const viewBox = tag.match(/\bviewBox\s*=\s*(["'])([-\d.\s]+)\1/i)?.[2]
        ?.trim()
        .split(/\s+/)
        .map(Number);
    if (viewBox?.length === 4) return validImageDimensions(viewBox[2], viewBox[3]);
    return null;
}

function imageDimensionsFromBuffer(buffer, entryName = '') {
    if (!Buffer.isBuffer(buffer) || buffer.length < 10) return null;
    const extension = path.extname(entryName).toLowerCase();
    if (extension === '.png' && buffer.length >= 24 && buffer.toString('ascii', 1, 4) === 'PNG') {
        return validImageDimensions(buffer.readUInt32BE(16), buffer.readUInt32BE(20));
    }
    if ((extension === '.gif' || buffer.toString('ascii', 0, 3) === 'GIF') && buffer.length >= 10) {
        return validImageDimensions(buffer.readUInt16LE(6), buffer.readUInt16LE(8));
    }
    if (extension === '.bmp' && buffer.length >= 26 && buffer.toString('ascii', 0, 2) === 'BM') {
        return validImageDimensions(buffer.readInt32LE(18), Math.abs(buffer.readInt32LE(22)));
    }
    if ((extension === '.jpg' || extension === '.jpeg' || (buffer[0] === 0xff && buffer[1] === 0xd8)) && buffer.length >= 4) {
        let offset = 2;
        while (offset + 9 < buffer.length) {
            if (buffer[offset] !== 0xff) {
                offset += 1;
                continue;
            }
            const marker = buffer[offset + 1];
            const segmentLength = buffer.readUInt16BE(offset + 2);
            if (segmentLength < 2) break;
            if (
                (marker >= 0xc0 && marker <= 0xc3)
                || (marker >= 0xc5 && marker <= 0xc7)
                || (marker >= 0xc9 && marker <= 0xcb)
                || (marker >= 0xcd && marker <= 0xcf)
            ) {
                return validImageDimensions(buffer.readUInt16BE(offset + 7), buffer.readUInt16BE(offset + 5));
            }
            offset += 2 + segmentLength;
        }
    }
    if (extension === '.webp' && buffer.length >= 30 && buffer.toString('ascii', 0, 4) === 'RIFF' && buffer.toString('ascii', 8, 12) === 'WEBP') {
        const chunkType = buffer.toString('ascii', 12, 16);
        if (chunkType === 'VP8X' && buffer.length >= 30) {
            return validImageDimensions(readUInt24LE(buffer, 24) + 1, readUInt24LE(buffer, 27) + 1);
        }
        if (chunkType === 'VP8L' && buffer.length >= 25 && buffer[20] === 0x2f) {
            const bits = buffer.readUInt32LE(21);
            return validImageDimensions((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1);
        }
        if (chunkType === 'VP8 ' && buffer.length >= 30) {
            return validImageDimensions(buffer.readUInt16LE(26) & 0x3fff, buffer.readUInt16LE(28) & 0x3fff);
        }
    }
    if (extension === '.svg') return imageDimensionsFromSvg(buffer);
    return null;
}

function fontMime(entryPath = '') {
    const extension = path.extname(entryPath).toLowerCase();
    if (extension === '.otf') return 'font/otf';
    if (extension === '.woff') return 'font/woff';
    if (extension === '.woff2') return 'font/woff2';
    return 'font/ttf';
}

function fontFormat(entryPath = '') {
    const extension = path.extname(entryPath).toLowerCase();
    if (extension === '.otf') return 'opentype';
    if (extension === '.woff') return 'woff';
    if (extension === '.woff2') return 'woff2';
    return 'truetype';
}

function documentMime(filePath = '') {
    const extension = path.extname(filePath).toLowerCase();
    if (extension === '.pdf') return 'application/pdf';
    if (extension === '.epub') return 'application/epub+zip';
    if (AUDIO_EXTENSIONS.has(extension)) return inferAudioMimeType(filePath) || 'audio/*';
    return 'application/octet-stream';
}

function documentProtocolUrl(session) {
    return `bookmanager-document://session/${encodeURIComponent(session.id)}/${encodeURIComponent(session.fileName)}`;
}

function epubAssetProtocolUrl(session, entryName) {
    const assetPath = normalizeInnerPath(entryName)
        .split('/')
        .map(part => encodeURIComponent(part))
        .join('/');
    return `bookmanager-document://session/${encodeURIComponent(session.id)}/asset/${assetPath}`;
}

function comicPageProtocolUrl(session, entryName) {
    return `bookmanager-comic://session/${encodeURIComponent(session.id)}/${encodeURIComponent(entryName)}`;
}

function viewerTypeForPath(filePath = '') {
    const extension = path.extname(filePath).toLowerCase();
    if (COMIC_EXTENSIONS.has(extension)) return 'comic';
    if (PDF_EXTENSIONS.has(extension)) return 'pdf';
    if (EPUB_EXTENSIONS.has(extension)) return 'epub';
    if (TEXT_EXTENSIONS.has(extension)) return 'text';
    if (AUDIO_EXTENSIONS.has(extension)) return 'audio';
    return 'unsupported';
}

function bufferToDataUrl(buffer, mime) {
    return `data:${mime};base64,${buffer.toString('base64')}`;
}

function stripEpubHtmlComments(html = '') {
    return String(html || '').replace(/<!--[\s\S]*?-->/g, '');
}

function sanitizeEpubIdentifier(value = '') {
    return String(value || '').trim().replace(/\s+/g, ' ').slice(0, 160);
}

function sanitizeEpubAttributeText(value = '', maxLength = 240) {
    return String(value || '')
        .replace(/[\u0000-\u001f\u007f<>]/g, '')
        .replace(/\s+/g, ' ')
        .trim()
        .slice(0, maxLength);
}

function sanitizePositiveIntegerAttribute(value = '', min = 1, max = 100) {
    const number = Number.parseInt(String(value || '').trim(), 10);
    return Number.isFinite(number) ? Math.max(min, Math.min(max, number)) : undefined;
}

function sanitizeEpubTableAlign(value = '') {
    const normalized = String(value || '').trim().toLowerCase();
    return /^(?:left|right|center|justify|char)$/.test(normalized) ? normalized : '';
}

function sanitizeEpubTableVerticalAlign(value = '') {
    const normalized = String(value || '').trim().toLowerCase();
    return /^(?:baseline|top|middle|bottom)$/.test(normalized) ? normalized : '';
}

function sanitizeEpubFontFamilyName(value = '') {
    const family = String(value || '')
        .replace(/^["']|["']$/g, '')
        .replace(/[<>;{}]/g, '')
        .replace(/\s+/g, ' ')
        .trim();
    return family && family.length <= 120 ? family : '';
}

function fontFamilyFromEpubFilename(entryName = '') {
    return sanitizeEpubFontFamilyName(path.posix.basename(String(entryName || ''), path.extname(String(entryName || '')))
        .replace(/[-_]+/g, ' ')
        .replace(/\b(?:regular|bold|italic|oblique|medium|light|thin|black|semibold|extrabold|variablefont)\b/gi, '')
        .replace(/\s+/g, ' ')
        .trim());
}

function cssString(value = '') {
    return String(value || '').replace(/\\/g, '\\\\').replace(/'/g, "\\'");
}

function decodeEpubUri(value = '') {
    const normalized = String(value || '').trim();
    try {
        return decodeURI(normalized);
    } catch {
        return normalized;
    }
}

function sanitizeEpubExternalHref(value = '') {
    try {
        const url = new URL(String(value || '').trim());
        return (url.protocol === 'http:' || url.protocol === 'https:') ? url.toString() : '';
    } catch {
        return '';
    }
}

function parseEpubInternalHref(baseEntryName = '', href = '') {
    const decodedHref = decodeEpubUri(href);
    if (!decodedHref || /^(?:https?|mailto|tel|javascript|data|file):/i.test(decodedHref)) return null;
    const [pathPartWithQuery = '', fragmentPart = ''] = decodedHref.split('#');
    const pathPart = pathPartWithQuery.split('?')[0];
    const entryName = pathPart
        ? resolveEpubHref(baseEntryName, pathPart)
        : normalizeInnerPath(baseEntryName);
    if (!entryName) return null;
    return {
        entryName,
        anchor: sanitizeEpubIdentifier(fragmentPart),
    };
}

function stripHtmlToText(html = '') {
    const text = stripEpubHtmlComments(html)
        .replace(/<script[\s\S]*?<\/script>/gi, '')
        .replace(/<style[\s\S]*?<\/style>/gi, '')
        .replace(/<br\b[^>]*\/?>/gi, '\n')
        .replace(/<\/(p|div|section|article|h[1-6]|li|br)>/gi, '\n')
        .replace(/<[^>]+>/g, '');
    return decodeEpubEntities(text)
        .replace(/\n{3,}/g, '\n\n')
        .trim();
}

function decodeEpubEntities(value = '') {
    return decodeHTMLStrict(String(value || ''));
}

function htmlFragmentText(value = '') {
    return stripHtmlToText(value).replace(/\s+/g, ' ').trim();
}

function tagAttributes(tag = '') {
    const attrs = {};
    String(tag || '').replace(/([\w:-]+)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+))/g, (_match, name, doubleQuoted, singleQuoted, unquoted) => {
        attrs[String(name || '').toLowerCase()] = decodeEpubEntities(doubleQuoted ?? singleQuoted ?? unquoted ?? '');
        return _match;
    });
    return attrs;
}

function sanitizeEpubClassName(value = '') {
    const classNames = String(value || '')
        .split(/\s+/)
        .map(name => name.trim())
        .filter(name => /^[\p{L}\p{N}_:-][\p{L}\p{N}_:.-]{0,127}$/u.test(name));
    return Array.from(new Set(classNames)).slice(0, 32).join(' ');
}

function imageHrefCandidatesFromAttrs(attrs = {}) {
    const candidates = [
        attrs.src,
        attrs.href,
        attrs['xlink:href'],
        attrs['data-src'],
        attrs['data-original'],
        attrs['data-href'],
        attrs['data-lazy-src'],
    ];
    const srcset = String(attrs.srcset || attrs['data-srcset'] || '').trim();
    if (srcset) {
        for (const part of srcset.split(',')) {
            const href = part.trim().split(/\s+/)[0];
            if (href) candidates.push(href);
        }
    }
    return candidates
        .map(value => String(value || '').trim())
        .flatMap(value => {
            const decoded = decodeEpubUri(value);
            return decoded && decoded !== value ? [value, decoded] : [value];
        })
        .filter(Boolean);
}

function findImageEntryForHref(entryName = '', attrs = {}, entries = []) {
    const candidates = imageHrefCandidatesFromAttrs(attrs);
    for (const href of candidates) {
        const resolvedEntryName = resolveEpubHref(entryName, href);
        const imageEntry = findArchiveEntry(entries, resolvedEntryName);
        if (imageEntry && isImageEntry(imageEntry.name)) return imageEntry;
    }
    for (const href of candidates) {
        const basename = path.posix.basename(String(href || '').split('#')[0].split('?')[0]);
        if (!basename) continue;
        const normalizedBasename = basename.toLowerCase();
        const imageEntry = entries.find(entry => (
            !entry.isDir
            && isImageEntry(entry.name)
            && path.posix.basename(normalizeInnerPath(entry.name)).toLowerCase() === normalizedBasename
        ));
        if (imageEntry) return imageEntry;
    }
    return null;
}

function safeEpubHtmlAttributes(tagName = '', attrs = {}) {
    const props = {};
    const tts = epubTtsAnnotation(attrs);
    if (tts) {
        props['data-bm-tts'] = tts.mode;
        props['data-bm-tts-id'] = tts.id;
        if (tts.mode === 'replace') props['data-bm-tts-text'] = tts.text;
    }
    const normalizedTagName = String(tagName || '').toLowerCase();
    if (normalizedTagName === 'td' || normalizedTagName === 'th') {
        const colSpan = sanitizePositiveIntegerAttribute(attrs.colspan, 1, 100);
        const rowSpan = sanitizePositiveIntegerAttribute(attrs.rowspan, 1, 100);
        if (colSpan && colSpan > 1) props.colSpan = colSpan;
        if (rowSpan && rowSpan > 1) props.rowSpan = rowSpan;
        const headers = sanitizeEpubAttributeText(attrs.headers || '', 240);
        const scope = sanitizeEpubAttributeText(attrs.scope || '', 32).toLowerCase();
        const align = sanitizeEpubTableAlign(attrs.align || '');
        const valign = sanitizeEpubTableVerticalAlign(attrs.valign || '');
        if (headers) props.headers = headers;
        if (/^(?:row|col|rowgroup|colgroup)$/.test(scope)) props.scope = scope;
        if (align) props.align = align;
        if (valign) props.valign = valign;
    }
    if (normalizedTagName === 'table') {
        const summary = sanitizeEpubAttributeText(attrs.summary || '', 500);
        if (summary) props.summary = summary;
    }
    return Object.keys(props).length > 0 ? props : undefined;
}

function removeHiddenDisplayForEpubImages(nodes = []) {
    let containsImage = false;
    for (const node of nodes) {
        if (!node || node.type !== 'element') continue;
        const childContainsImage = removeHiddenDisplayForEpubImages(node.children || []);
        const isImageNode = node.tagName === 'img';
        if (isImageNode || childContainsImage) {
            containsImage = true;
            if (node.style?.display === 'none') {
                const nextStyle = { ...node.style };
                delete nextStyle.display;
                node.style = Object.keys(nextStyle).length > 0 ? nextStyle : undefined;
                node.hiddenText = epubStyleHidesText(node.style) || undefined;
            }
        }
    }
    return containsImage;
}

function sanitizeEpubSizeAttribute(value = '') {
    const normalized = String(value || '').trim();
    if (!normalized) return '';
    if (/^\d+(?:\.\d+)?$/.test(normalized)) return `${normalized}px`;
    return sanitizeCssLengthValue(normalized, { allowAuto: true });
}

function epubStyleWithSizeAttributes(tagName = '', attrs = {}, style = undefined) {
    const normalizedTagName = String(tagName || '').toLowerCase();
    if (!['img', 'table', 'td', 'th'].includes(normalizedTagName)) return style;
    const width = sanitizeEpubSizeAttribute(attrs.width || '');
    const height = sanitizeEpubSizeAttribute(attrs.height || '');
    if (!width && !height) return style;
    const nextStyle = { ...(style || {}) };
    if (width && !nextStyle.width) nextStyle.width = width;
    if (height && !nextStyle.height) nextStyle.height = height;
    return nextStyle;
}

function normalizeCssValue(value = '') {
    return String(value || '').replace(/\s*!important\s*$/i, '').replace(/\s+/g, ' ').trim();
}

function sanitizeCssLengthValue(value = '', options = {}) {
    const normalized = normalizeCssValue(value);
    if (options.allowAuto && /^auto$/i.test(normalized)) return 'auto';
    if (EPUB_CSS_LENGTH_PATTERN.test(normalized)) return normalized;
    return '';
}

function sanitizeCssBoxValue(value = '', options = {}) {
    const values = normalizeCssValue(value).split(/\s+/).filter(Boolean);
    if (values.length < 1 || values.length > 4) return '';
    const safeValues = values.map(part => sanitizeCssLengthValue(part, options));
    if (safeValues.some(part => !part)) return '';
    return safeValues.join(' ');
}

function sanitizeCssColorValue(value = '') {
    const normalized = normalizeCssValue(value);
    if (/^#[0-9a-f]{3,8}$/i.test(normalized)) return normalized;
    if (/^(?:rgb|hsl)a?\(\s*[-\d.]+%?(?:\s*,\s*[-\d.]+%?){2,3}\s*\)$/i.test(normalized)) {
        return normalized;
    }
    if (/^[a-z][a-z-]*$/i.test(normalized)) return normalized.toLowerCase();
    return '';
}

function sanitizeCssFontSizeValue(value = '') {
    const normalized = normalizeCssValue(value).toLowerCase();
    if (!normalized) return '';
    if (EPUB_CSS_FONT_SIZE_KEYWORDS.has(normalized)) return normalized;
    return sanitizeCssLengthValue(normalized);
}

function sanitizeCssFontValue(value = '') {
    const normalized = normalizeCssValue(value);
    if (!normalized || EPUB_CSS_UNSAFE_VALUE_PATTERN.test(normalized)) return '';
    if (/[<>{};]/u.test(normalized) || normalized.length > 220) return '';
    const hasSizeToken = normalized.split(/\s+/).some(token => {
        const sizeToken = token.split('/')[0].toLowerCase();
        return Boolean(sanitizeCssFontSizeValue(sizeToken));
    });
    return hasSizeToken ? normalized : '';
}

function sanitizeEpubCssValue(property = '', value = '') {
    const normalized = normalizeCssValue(value);
    if (!normalized || EPUB_CSS_UNSAFE_VALUE_PATTERN.test(normalized)) return '';
    switch (property) {
        case 'color':
        case 'background-color':
            return sanitizeCssColorValue(normalized);
        case 'font':
            return sanitizeCssFontValue(normalized);
        case 'font-family':
            return /^[^<>{};]{1,160}$/u.test(normalized) ? normalized : '';
        case 'font-size':
            return sanitizeCssFontSizeValue(normalized);
        case 'letter-spacing':
        case 'width':
        case 'max-width':
        case 'min-width':
        case 'height':
        case 'max-height':
        case 'min-height':
        case 'text-indent':
            return sanitizeCssLengthValue(normalized);
        case 'box-sizing':
            return /^(?:border-box|content-box)$/i.test(normalized) ? normalized.toLowerCase() : '';
        case 'clear':
            return /^(?:none|left|right|both|inline-start|inline-end)$/i.test(normalized) ? normalized.toLowerCase() : '';
        case 'display':
            return /^(?:none|block|inline|inline-block|flex|inline-flex|table|table-row|table-cell|list-item)$/i.test(normalized)
                ? normalized.toLowerCase()
                : '';
        case 'float':
            return /^(?:none|left|right|inline-start|inline-end)$/i.test(normalized) ? normalized.toLowerCase() : '';
        case 'line-height':
            if (/^normal$/i.test(normalized)) return 'normal';
            if (/^(?:\d+|\d*\.\d+)$/.test(normalized)) return normalized;
            return sanitizeCssLengthValue(normalized);
        case 'margin':
            return sanitizeCssBoxValue(normalized, { allowAuto: true });
        case 'margin-top':
        case 'margin-right':
        case 'margin-bottom':
        case 'margin-left':
            return sanitizeCssLengthValue(normalized, { allowAuto: true });
        case 'padding':
            return sanitizeCssBoxValue(normalized);
        case 'padding-top':
        case 'padding-right':
        case 'padding-bottom':
        case 'padding-left':
            return sanitizeCssLengthValue(normalized);
        case 'object-fit':
            return /^(?:fill|contain|cover|none|scale-down)$/i.test(normalized) ? normalized.toLowerCase() : '';
        case 'overflow':
            return /^(?:visible|hidden|clip|scroll|auto)$/i.test(normalized) ? normalized.toLowerCase() : '';
        case 'font-style':
            return /^(?:normal|italic|oblique)$/i.test(normalized) ? normalized.toLowerCase() : '';
        case 'font-variant':
            return /^(?:normal|small-caps)$/i.test(normalized) ? normalized.toLowerCase() : '';
        case 'font-weight':
            return /^(?:normal|bold|bolder|lighter|[1-9]00)$/i.test(normalized) ? normalized.toLowerCase() : '';
        case 'text-align':
        case 'text-align-last':
            return /^(?:left|right|center|justify|start|end)$/i.test(normalized) ? normalized.toLowerCase() : '';
        case 'text-decoration':
            return /^(?:none|underline|overline|line-through)(?:\s+(?:underline|overline|line-through))*$/i.test(normalized)
                ? normalized.toLowerCase()
                : '';
        case 'vertical-align':
            if (/^(?:baseline|sub|super|text-top|text-bottom|top|bottom|middle)$/i.test(normalized)) {
                return normalized.toLowerCase();
            }
            return sanitizeCssLengthValue(normalized);
        case 'white-space':
            return /^(?:normal|pre|pre-wrap|pre-line|nowrap|break-spaces)$/i.test(normalized)
                ? normalized.toLowerCase()
                : '';
        default:
            return '';
    }
}

function sanitizeEpubCssDeclarationBlock(cssText = '') {
    const style = {};
    for (const rawDeclaration of String(cssText || '').split(';')) {
        const separatorIndex = rawDeclaration.indexOf(':');
        if (separatorIndex <= 0) continue;
        const property = rawDeclaration.slice(0, separatorIndex).trim().toLowerCase();
        if (EPUB_VIEWER_CONTROLLED_CSS_PROPERTIES.has(property)) continue;
        const reactStyleName = EPUB_CSS_PROPERTY_TO_REACT_STYLE.get(property);
        if (!reactStyleName) continue;
        const safeValue = sanitizeEpubCssValue(property, rawDeclaration.slice(separatorIndex + 1));
        if (safeValue) style[reactStyleName] = safeValue;
    }
    return style;
}

function cssPropertyNameFromReactStyle(styleName = '') {
    if (styleName.startsWith('--')) return styleName;
    return styleName.replace(/[A-Z]/g, match => `-${match.toLowerCase()}`);
}

function stripEpubCssAtRuleStatements(cssText = '') {
    return String(cssText || '').replace(/@(?:charset|import|namespace)\b[^;{}]*;/gi, '');
}

function extractEpubCssImports(cssText = '') {
    const imports = [];
    const css = String(cssText || '').replace(
        /@import\s+(?:url\(\s*)?(?:"([^"]+)"|'([^']+)'|([^"')\s;]+))\s*\)?[^;{}]*;/gi,
        (_match, doubleQuoted, singleQuoted, bare) => {
            const href = String(doubleQuoted || singleQuoted || bare || '').trim();
            if (href) imports.push(href);
            return '';
        },
    );
    return { css, imports };
}

function cssDeclarationMap(cssText = '') {
    const declarations = new Map();
    for (const rawDeclaration of String(cssText || '').split(';')) {
        const separatorIndex = rawDeclaration.indexOf(':');
        if (separatorIndex <= 0) continue;
        const property = rawDeclaration.slice(0, separatorIndex).trim().toLowerCase();
        const value = rawDeclaration.slice(separatorIndex + 1).trim();
        if (property && value) declarations.set(property, value);
    }
    return declarations;
}

function sanitizeEpubFontWeight(value = '') {
    const normalized = String(value || '').trim().toLowerCase();
    return /^(?:normal|bold|bolder|lighter|[1-9]00)$/.test(normalized) ? normalized : 'normal';
}

function sanitizeEpubFontStyle(value = '') {
    const normalized = String(value || '').trim().toLowerCase();
    return /^(?:normal|italic|oblique)$/.test(normalized) ? normalized : 'normal';
}

function epubFontSrcUrls(value = '') {
    const urls = [];
    const source = String(value || '');
    for (const match of source.matchAll(/url\(\s*(?:"([^"]+)"|'([^']+)'|([^"')]+))\s*\)/gi)) {
        const href = String(match[1] || match[2] || match[3] || '').trim();
        if (href) urls.push(href);
    }
    return urls;
}

function extractEpubFontFacesFromCss(cssText = '', baseEntryName = '', entries = [], session) {
    const faces = [];
    const source = String(cssText || '').replace(/\/\*[\s\S]*?\*\//g, '');
    for (const match of source.matchAll(/@font-face\s*\{([^{}]*)\}/gi)) {
        const declarations = cssDeclarationMap(match[1]);
        const srcUrls = epubFontSrcUrls(declarations.get('src') || '');
        if (srcUrls.length < 1) continue;
        const family = sanitizeEpubFontFamilyName(String(declarations.get('font-family') || '').split(',')[0]);
        for (const href of srcUrls) {
            const entryName = resolveEpubHref(baseEntryName, href);
            const fontEntry = findArchiveEntry(entries, entryName);
            if (!fontEntry || !isFontEntry(fontEntry.name)) continue;
            faces.push({
                family: family || fontFamilyFromEpubFilename(fontEntry.name),
                entryName: fontEntry.name,
                src: epubAssetProtocolUrl(session, fontEntry.name),
                format: fontFormat(fontEntry.name),
                weight: sanitizeEpubFontWeight(declarations.get('font-weight') || ''),
                style: sanitizeEpubFontStyle(declarations.get('font-style') || ''),
            });
        }
    }
    return faces.filter(face => face.family && face.entryName);
}

function addUniqueEpubFontFaces(target = new Map(), faces = []) {
    for (const face of faces) {
        const key = `${normalizeInnerPath(face.entryName).toLowerCase()}|${face.family}|${face.weight}|${face.style}`;
        if (!target.has(key)) target.set(key, face);
    }
}

async function readEpubFontFacesFromStylesheets(session, filePath = '', entries = [], readOptions = {}) {
    const fontFaceMap = new Map();
    const stylesheetEntries = entries
        .filter(entry => !entry.isDir && /\.css$/i.test(entry.name))
        .slice(0, 200);
    for (const entry of stylesheetEntries) {
        try {
            const cssBuffer = await extractArchiveEntry(filePath, entry.name, '', {
                ...readOptions,
                maxBytes: MAX_EPUB_STYLESHEET_BYTES,
            });
            addUniqueEpubFontFaces(
                fontFaceMap,
                extractEpubFontFacesFromCss(cssBuffer.toString('utf8'), entry.name, entries, session),
            );
        } catch (error) {
            if (error?.name === 'AbortError') throw error;
            // 읽을 수 없는 스타일시트는 EPUB 본문 표시를 막지 않습니다.
        }
    }
    for (const entry of entries.filter(item => !item.isDir && isFontEntry(item.name)).slice(0, 200)) {
        const normalizedFontEntryName = normalizeInnerPath(entry.name).toLowerCase();
        const alreadyDeclared = Array.from(fontFaceMap.values()).some(face => (
            normalizeInnerPath(face.entryName).toLowerCase() === normalizedFontEntryName
        ));
        if (alreadyDeclared) continue;
        addUniqueEpubFontFaces(fontFaceMap, [{
            family: fontFamilyFromEpubFilename(entry.name),
            entryName: entry.name,
            src: epubAssetProtocolUrl(session, entry.name),
            format: fontFormat(entry.name),
            weight: 'normal',
            style: 'normal',
        }]);
    }
    return Array.from(fontFaceMap.values()).slice(0, 80);
}

function epubFontFaceStylesheet(fontFaces = []) {
    return fontFaces
        .filter(face => face.family && face.src)
        .map(face => [
            '@font-face {',
            `  font-family: '${cssString(face.family)}';`,
            `  src: url('${cssString(face.src)}') format('${cssString(face.format || 'truetype')}');`,
            `  font-weight: ${sanitizeEpubFontWeight(face.weight || '')};`,
            `  font-style: ${sanitizeEpubFontStyle(face.style || '')};`,
            '  font-display: swap;',
            '}',
        ].join('\n'))
        .join('\n');
}

function sanitizeEpubCssDeclarationBlockForStylesheet(cssText = '') {
    const declarations = [];
    for (const rawDeclaration of String(cssText || '').split(';')) {
        const separatorIndex = rawDeclaration.indexOf(':');
        if (separatorIndex <= 0) continue;
        const property = rawDeclaration.slice(0, separatorIndex).trim().toLowerCase();
        const rawValue = rawDeclaration.slice(separatorIndex + 1);
        if (EPUB_VIEWER_CONTROLLED_CSS_PROPERTIES.has(property)) continue;
        const reactStyleName = EPUB_CSS_PROPERTY_TO_REACT_STYLE.get(property);
        if (!reactStyleName) continue;
        const safeValue = sanitizeEpubCssValue(property, rawValue);
        if (safeValue) declarations.push(`${cssPropertyNameFromReactStyle(reactStyleName)}: ${safeValue}`);
    }
    return declarations;
}

function sanitizeEpubCssSelectorForViewer(selector = '') {
    let normalized = String(selector || '')
        .replace(/\/\*[\s\S]*?\*\//g, '')
        .replace(/[\r\n\t]+/g, ' ')
        .replace(/\s+/g, ' ')
        .trim();
    if (!normalized || normalized.startsWith('@') || EPUB_CSS_SELECTOR_UNSAFE_PATTERN.test(normalized)) return '';
    normalized = normalized
        .replace(/\b(?:html|body)(?=[\s.#:[>+~,]|$)/gi, '')
        .replace(/^\s*[>+~]\s*/, '')
        .replace(/\s+/g, ' ')
        .trim();
    if (!normalized || normalized === ',' || normalized === '>') return '';
    return `.viewer-reader-scope ${normalized}`;
}

function sanitizeEpubCssForViewer(cssText = '') {
    const rules = [];
    const source = stripEpubCssAtRuleStatements(cssText)
        .replace(/<\/style/gi, '<\\/style')
        .replace(/\/\*[\s\S]*?\*\//g, '');
    const rulePattern = /([^{}]+)\{([^{}]*)\}/g;
    for (const match of source.matchAll(rulePattern)) {
        const selectorText = String(match[1] || '').trim();
        if (!selectorText || selectorText.startsWith('@')) continue;
        const selectors = selectorText.split(',')
            .map(sanitizeEpubCssSelectorForViewer)
            .filter(Boolean);
        if (selectors.length < 1) continue;
        const declarations = sanitizeEpubCssDeclarationBlockForStylesheet(match[2]);
        if (declarations.length < 1) continue;
        rules.push(`${selectors.join(', ')} { ${declarations.join('; ')}; }`);
    }
    return rules.join('\n');
}

function parseEpubCssRules(cssText = '') {
    const rules = [];
    const source = stripEpubCssAtRuleStatements(cssText).replace(/\/\*[\s\S]*?\*\//g, '');
    const rulePattern = /([^{}]+)\{([^{}]*)\}/g;
    for (const match of source.matchAll(rulePattern)) {
        const selectorText = String(match[1] || '').trim();
        if (!selectorText || selectorText.startsWith('@')) continue;
        const style = sanitizeEpubCssDeclarationBlock(match[2]);
        if (Object.keys(style).length === 0) continue;
        const selectors = selectorText.split(',')
            .map(selector => selector.trim())
            .filter(selector => selector && !selector.startsWith('@'));
        if (selectors.length > 0) rules.push({ selectors, style });
    }
    return rules;
}

function epubSelectorTarget(selector = '') {
    const selectorParts = String(selector || '').trim().split(/\s+|>|\+|~/).filter(Boolean);
    let selectorPart = selectorParts[selectorParts.length - 1] || '';
    selectorPart = selectorPart
        .replace(/::?[\w-]+(?:\([^)]*\))?/g, '')
        .replace(/#[^\s.#:>+~]+/g, '');
    const tagMatch = selectorPart.match(/^([\p{L}_][\p{L}\p{N}\p{M}_-]*)/iu);
    return {
        selectorPart,
        tagName: tagMatch?.[1]?.toLowerCase() || '',
        classNames: Array.from(selectorPart.matchAll(/\.([^\s.#:>+~]+)/g)).map(match => match[1]),
    };
}

function selectorMatchesEpubElement(selector = '', tagName = '', className = '') {
    const normalizedTagName = String(tagName || '').toLowerCase();
    const classNames = new Set(String(className || '').split(/\s+/).filter(Boolean));
    const target = epubSelectorTarget(selector);
    if (!target.selectorPart || target.selectorPart === '*') return target.selectorPart === '*';
    if (target.tagName && target.tagName !== normalizedTagName) return false;
    if (!target.tagName && target.classNames.length === 0) return false;
    return target.classNames.every(name => classNames.has(name));
}

function indexEpubCssRules(cssRules = []) {
    const byTagName = new Map();
    const byClassName = new Map();
    const fallbackIndexes = new Set();
    const addIndex = (target, key, index) => {
        if (!target.has(key)) target.set(key, new Set());
        target.get(key).add(index);
    };
    cssRules.forEach((rule, index) => {
        for (const selector of rule.selectors || []) {
            const target = epubSelectorTarget(selector);
            if (target.classNames.length > 0) {
                addIndex(byClassName, target.classNames[0], index);
            } else if (target.tagName) {
                addIndex(byTagName, target.tagName, index);
            } else {
                fallbackIndexes.add(index);
            }
        }
    });
    return { cssRules, byTagName, byClassName, fallbackIndexes };
}

function epubCssRulesForElement(ruleIndex, tagName = '', className = '') {
    if (!ruleIndex) return [];
    const indexes = new Set(ruleIndex.fallbackIndexes);
    const normalizedTagName = String(tagName || '').toLowerCase();
    for (const index of ruleIndex.byTagName.get(normalizedTagName) || []) indexes.add(index);
    for (const name of String(className || '').split(/\s+/).filter(Boolean)) {
        for (const index of ruleIndex.byClassName.get(name) || []) indexes.add(index);
    }
    return Array.from(indexes)
        .sort((left, right) => left - right)
        .map(index => ruleIndex.cssRules[index]);
}

// A hidden caption inside one kind of figure must not suppress every caption in the book.
// Keep unsupported selectors in the original stylesheet instead of applying them globally.
function matchesHiddenTextScope(selector, tagName, attrs, ancestors) {
    const parts = selector.trim().replace(/\s*>\s*/g, ' > ').split(/\s+/);
    const matches = (part, name, attributes) => {
        let allowed = true;
        const simple = part.replace(/\[([\w:-]+)(?:=(?:"([^"]*)"|'([^']*)'|([\w-]+)))?\]/g,
            (_, key, double, single, plain) => {
                const expected = double ?? single ?? plain;
                const attribute = key.toLowerCase();
                if (!Object.hasOwn(attributes, attribute) || (expected !== undefined && attributes[attribute] !== expected)) allowed = false;
                return '';
            });
        if (!allowed || /[\[\]:+~]/.test(simple)) return false;
        const id = simple.match(/#([^.#]+)/)?.[1];
        if (id && attributes.id !== id) return false;
        return !simple || (id && simple === '#' + id) || selectorMatchesEpubElement(simple, name, attributes.class);
    };
    if (!matches(parts.pop(), tagName, attrs)) return false;
    let index = ancestors.length - 1;
    while (parts.length) {
        const direct = parts.at(-1) === '>';
        if (direct) parts.pop();
        const parent = parts.pop();
        if (!parent) return false;
        while (index >= 0 && !matches(parent, ancestors[index].tagName, ancestors[index].attrs)) {
            if (direct) return false;
            index -= 1;
        }
        if (index < 0) return false;
        index -= 1;
    }
    return true;
}

function epubStyleForElement(tagName = '', attrs = {}, cssRules = [], ruleIndex = null, ancestors = []) {
    const style = {};
    const className = sanitizeEpubClassName(attrs.class || '');
    const candidateRules = ruleIndex ? epubCssRulesForElement(ruleIndex, tagName, className) : cssRules;
    for (const rule of candidateRules) {
        const hidesText = epubStyleHidesText(rule.style);
        if (rule.selectors.some(selector => hidesText
            ? matchesHiddenTextScope(selector, tagName, attrs, ancestors)
            : selectorMatchesEpubElement(selector, tagName, className))) {
            Object.assign(style, rule.style);
        }
    }
    Object.assign(style, sanitizeEpubCssDeclarationBlock(attrs.style || ''));
    return Object.keys(style).length > 0 ? style : undefined;
}

function normalizeEpubTagName(tagName = '') {
    const normalized = String(tagName || '')
        .toLowerCase()
        .replace(/^[\p{L}_][\p{L}\p{N}\p{M}_.-]*:/u, '');
    return normalized === 'image' ? 'img' : normalized;
}

function epubBodyHtmlFromDocument(html = '') {
    const source = stripEpubHtmlComments(html)
        .replace(/<script[\s\S]*?<\/script>/gi, '')
        .replace(/<style[\s\S]*?<\/style>/gi, '')
        .replace(/<head[\s\S]*?<\/head>/gi, '')
        .replace(/<link\b[^>]*>/gi, '')
        .replace(/<meta\b[^>]*>/gi, '');
    const bodyMatch = source.match(/<body\b[^>]*>([\s\S]*?)<\/body>/i);
    return bodyMatch?.[1] || source;
}

function normalizeEpubTextNode(value, previous) {
    const decoded = decodeEpubEntities(value);
    if (/\u00a0/.test(decoded) && !decoded.replace(/[\s\u00a0]+/g, '')) return '\u00a0';
    const text = decoded.replace(/\u00a0/g, ' ').replace(/\s+/g, ' ');
    if (text.trim()) return text;
    // Indentation between structural elements is not a child or a narration cue.
    return previous && !EPUB_BLOCK_HTML_TAGS.has(previous.tagName) && !/[\r\n]/.test(value) ? ' ' : '';
}

function textFromEpubNodes(nodes = [], preserveEdges = false) {
    const text = nodes.map(node => {
        if (!node) return '';
        if (node.type === 'text') return node.text || '';
        if (node.hiddenText) return '';
        if (node.tagName === 'br') return '\n';
        if (node.tagName === 'img') return '';
        return textFromEpubNodes(node.children || [], true);
    }).join('').replace(/[ \t\r\f\v]+/g, ' ').replace(/\n{3,}/g, '\n\n');
    if (/\u00a0/.test(text) && !text.replace(/[\s\u00a0]+/g, '')) return '\u00a0';
    return preserveEdges ? text : text.trim();
}

function epubNodesContainImage(nodes = []) {
    return nodes.some(node => {
        if (!node) return false;
        if (node.tagName === 'img') return true;
        return epubNodesContainImage(node.children || []);
    });
}

function epubNodesContainVideo(nodes = []) {
    return nodes.some(node => node?.mediaUrl || epubNodesContainVideo(node?.children || []));
}

function epubStyleHidesText(style = {}) {
    if (String(style?.display || '').trim().toLowerCase() === 'none') return true;
    const fontSize = String(style?.fontSize || '').trim().toLowerCase();
    return /^(?:0+(?:\.0*)?|\.0+)(?:px|em|rem|%|pt|pc|cm|mm|in|vh|vw|vmin|vmax)?$/i.test(fontSize);
}

function epubAnchorsFromNodes(nodes = []) {
    const anchors = [];
    const collect = node => {
        if (!node) return;
        if (node.id) anchors.push(node.id);
        (node.children || []).forEach(collect);
    };
    nodes.forEach(collect);
    return Array.from(new Set(anchors));
}

function epubAudioTrackIdsFromNodes(nodes = []) {
    const ids = [];
    for (const node of nodes) {
        if (node?.audioTrackId) ids.push(node.audioTrackId);
        if (node?.audioRangeTrackId) ids.push(node.audioRangeTrackId);
        ids.push(...epubAudioTrackIdsFromNodes(node?.children || []));
    }
    return Array.from(new Set(ids));
}

function parseSafeEpubHtmlNodes(fragment = '', entryName = '', session, entries = [], cssRules = [], imageEntryNames = [], imageDimensionByEntryName = new Map()) {
    const root = { tagName: 'root', children: [] };
    const stack = [root];
    const cssRuleIndex = indexEpubCssRules(cssRules);
    const ancestors = [];
    const tokenPattern = /<\/?[\p{L}_:][\p{L}\p{N}\p{M}_.:-]*(?:\s+[^<>]*)?\s*\/?>|[^<]+/gu;

    for (const match of stripEpubHtmlComments(fragment).matchAll(tokenPattern)) {
        const token = match[0];
        const currentParent = stack[stack.length - 1];
        if (!token.startsWith('<')) {
            const text = normalizeEpubTextNode(token, currentParent.children.at(-1));
            if (text) currentParent.children.push({ type: 'text', text });
            continue;
        }

        const tagMatch = token.match(/^<\s*(\/)?\s*([\p{L}_:][\p{L}\p{N}\p{M}_.:-]*)/iu);
        if (!tagMatch) continue;
        const isClosingTag = Boolean(tagMatch[1]);
        const sourceTagName = normalizeEpubTagName(tagMatch[2]);
        if (isClosingTag) {
            for (let index = stack.length - 1; index > 0; index -= 1) {
                if ((stack[index].sourceTagName || stack[index].tagName) === sourceTagName) {
                    stack.length = index;
                    ancestors.length = index - 1;
                    break;
                }
            }
            continue;
        }
        if (['iframe', 'object', 'embed'].includes(sourceTagName)) {
            const attrs = tagAttributes(token);
            const source = attrs.src || attrs.data || '';
            const media = parseMediaUrl(source.startsWith('//') ? `https:${source}` : source);
            if (media) currentParent.children.push({
                type: 'element',
                tagName: 'div',
                id: sanitizeEpubIdentifier(attrs.id || '') || undefined,
                mediaUrl: media.url,
                mediaTitle: attrs.title || media.provider,
                children: [{ type: 'text', text: attrs.title || media.provider }],
            });
            continue;
        }
        const isAllowedTag = EPUB_ALLOWED_HTML_TAGS.has(sourceTagName);
        const isUnicodeCustomTag = !isAllowedTag && /[^\u0000-\u007f]/u.test(sourceTagName);
        if (!isAllowedTag && !isUnicodeCustomTag) continue;
        const tagName = isAllowedTag ? sourceTagName : 'span';

        const attrs = tagAttributes(token);
        const style = epubStyleWithSizeAttributes(
            tagName,
            attrs,
            epubStyleForElement(sourceTagName, attrs, cssRules, cssRuleIndex, ancestors),
        );
        const className = sanitizeEpubClassName(attrs.class || '');
        const anchorId = sanitizeEpubIdentifier(attrs.id || attrs.name || '');
        const safeAttributes = safeEpubHtmlAttributes(tagName, attrs);
        if (tagName === 'img') {
            const imageEntry = findImageEntryForHref(entryName, attrs, entries);
            if (!imageEntry || !isImageEntry(imageEntry.name)) continue;
            imageEntryNames.push(imageEntry.name);
            const imageDimensions = imageDimensionByEntryName.get(normalizeInnerPath(imageEntry.name).toLowerCase());
            currentParent.children.push({
                type: 'element',
                tagName,
                src: epubAssetProtocolUrl(session, imageEntry.name),
                alt: Object.prototype.hasOwnProperty.call(attrs, 'alt') ? attrs.alt : path.posix.basename(imageEntry.name),
                name: imageEntry.name,
                naturalWidth: imageDimensions?.width || undefined,
                naturalHeight: imageDimensions?.height || undefined,
                style,
                className,
                id: anchorId || undefined,
                attributes: safeAttributes,
                children: [],
            });
            continue;
        }

        const target = tagName === 'a'
            ? parseEpubInternalHref(entryName, attrs.href || attrs['xlink:href'] || '')
            : null;
        const externalHref = tagName === 'a' && !target
            ? sanitizeEpubExternalHref(attrs.href || attrs['xlink:href'] || '')
            : '';
        const node = {
            type: 'element',
            tagName,
            sourceTagName: isUnicodeCustomTag ? sourceTagName : undefined,
            style,
            hiddenText: epubStyleHidesText(style) || undefined,
            className,
            id: anchorId || undefined,
            audioTrackId: attrs['data-bookmanager-audio-track'] || undefined,
            ...(attrs['data-bookmanager-audio-range-track'] ? { audioRangeId: attrs['data-bookmanager-audio-range'], audioRangeTrackId: attrs['data-bookmanager-audio-range-track'] } : {}),
            ...(attrs['data-bookmanager-audio-controls'] === 'false' ? { audioControls: false } : {}),
            href: tagName === 'a' ? (attrs.href || attrs['xlink:href'] || '') : undefined,
            targetEntryName: target?.entryName || undefined,
            targetAnchor: target?.anchor || undefined,
            externalHref: externalHref || undefined,
            ...(tagName === 'figure' && attrs['data-media-url'] ? { mediaUrl: parseMediaUrl(attrs['data-media-url'])?.url, mediaTitle: attrs['data-title'] } : {}),
            attributes: safeAttributes,
            children: [],
        };
        currentParent.children.push(node);
        if (!EPUB_VOID_HTML_TAGS.has(tagName) && !/\/\s*>$/.test(token)) {
            stack.push(node);
            ancestors.push({ tagName: sourceTagName, attrs });
        }
    }

    const prepareMedia = nodes => {
        for (const node of nodes) {
            if (node.tagName === 'figure' && node.audioControls === false) {
                const audioMarkers = children => children.flatMap(child => child.audioTrackId ? [child] : audioMarkers(child.children || []));
                node.children = audioMarkers(node.children || []);
                node.tagName = 'span';
                node.className = undefined;
                node.style = { display: 'contents' };
                node.hiddenText = undefined;
            }
            if (node.tagName === 'figure' && (node.mediaUrl || node.className?.split(/\s+/).includes('external-media'))) {
                const findMedia = children => {
                    for (const child of children) {
                        const media = parseMediaUrl(child.externalHref) || findMedia(child.children || []);
                        if (media) return media;
                    }
                    return null;
                };
                const media = parseMediaUrl(node.mediaUrl) || findMedia(node.children);
                if (media) {
                    node.mediaUrl = media.url;
                    node.mediaTitle = node.mediaTitle || textFromEpubNodes(node.children.filter(child => child.tagName === 'figcaption')) || media.provider;
                    node.children = [{ type: 'text', text: node.mediaTitle }];
                }
            }
            prepareMedia(node.children || []);
        }
    };
    prepareMedia(root.children);
    return root.children;
}

function epubNodeHasBlockChildren(node = {}) {
    return (node.children || []).some(child => (
        child?.type === 'element'
        && EPUB_BLOCK_HTML_TAGS.has(child.tagName)
    ));
}

function epubBlocksFromNodes(nodes = []) {
    const blocks = [];
    let inlineNodes = [];

    const flushInlineNodes = () => {
        const text = textFromEpubNodes(inlineNodes);
        const audioTracks = epubAudioTrackIdsFromNodes(inlineNodes);
        if (text || epubNodesContainImage(inlineNodes) || epubNodesContainVideo(inlineNodes) || audioTracks.length > 0) {
            blocks.push({
                type: 'html',
                text,
                nodes: inlineNodes,
                hasImage: epubNodesContainImage(inlineNodes),
                ...(epubNodesContainVideo(inlineNodes) ? { hasVideo: true } : {}),
                anchors: epubAnchorsFromNodes(inlineNodes),
                ...(audioTracks.length > 0 ? { hasAudio: true, audioTracks } : {}),
            });
        }
        inlineNodes = [];
    };

    for (const node of nodes) {
        if (node?.tagName === 'img') {
            flushInlineNodes();
            blocks.push({
                type: 'image',
                src: node.src,
                alt: node.alt,
                name: node.name,
                naturalWidth: node.naturalWidth,
                naturalHeight: node.naturalHeight,
                style: node.style,
                className: node.className,
                attributes: node.attributes,
                anchors: epubAnchorsFromNodes([node]),
            });
            continue;
        }
        if (node?.type === 'element' && EPUB_BLOCK_HTML_TAGS.has(node.tagName)) {
            flushInlineNodes();
            if (EPUB_CONTAINER_HTML_TAGS.has(node.tagName) && epubNodeHasBlockChildren(node)) {
                const childBlocks = epubBlocksFromNodes(node.children);
                if (node.id && childBlocks.length > 0) childBlocks[0].anchors = Array.from(new Set([node.id, ...(childBlocks[0].anchors || [])]));
                blocks.push(...childBlocks);
                continue;
            }
            const text = textFromEpubNodes([node]);
            const hasImage = epubNodesContainImage([node]);
            const hasVideo = epubNodesContainVideo([node]);
            const audioTracks = epubAudioTrackIdsFromNodes([node]);
            if (text || hasImage || hasVideo || audioTracks.length > 0 || node.tagName === 'hr') {
                blocks.push({
                    type: 'html',
                    text,
                    tagName: node.tagName,
                    style: node.style,
                    className: node.className,
                    nodes: [node],
                    hasImage,
                    ...(hasVideo ? { hasVideo: true } : {}),
                    anchors: epubAnchorsFromNodes([node]),
                    ...(audioTracks.length > 0 ? { hasAudio: true, audioTracks } : {}),
                });
            }
            continue;
        }
        inlineNodes.push(node);
    }

    flushInlineNodes();
    const hiddenAudioOnly = nodes => nodes.every(node => node.audioTrackId
        ? node.audioControls === false
        : node.type === 'element' && !['img', 'br', 'hr'].includes(node.tagName) && hiddenAudioOnly(node.children || []));
    for (let index = blocks.length - 1; index >= 0; index -= 1) {
        const block = blocks[index];
        if (!block.hasAudio || block.text || block.hasImage || block.hasVideo || !hiddenAudioOnly(block.nodes || [])) continue;
        const next = blocks[index + 1];
        const previous = blocks[index - 1];
        const target = next?.nodes?.length ? next : previous?.nodes?.length ? previous : null;
        if (!target) continue;
        const prepend = target === next;
        const edge = prepend ? target.nodes[0] : target.nodes.at(-1);
        const parent = edge?.type === 'element' && !edge.audioTrackId && !['img', 'br', 'hr'].includes(edge.tagName) ? edge : null;
        const nodes = parent ? parent.children : target.nodes;
        if (prepend) nodes.unshift(...block.nodes);
        else nodes.push(...block.nodes);
        target.hasAudio = true;
        target.audioTracks = Array.from(new Set([...(target.audioTracks || []), ...block.audioTracks]));
        target.anchors = Array.from(new Set([...(target.anchors || []), ...(block.anchors || [])]));
        blocks.splice(index, 1);
    }
    return blocks;
}

function extractEpubInlineCss(html = '') {
    return Array.from(String(html || '').matchAll(/<style\b[^>]*>([\s\S]*?)<\/style>/gi))
        .map(match => String(match[1] || '').replace(/^<!\[CDATA\[/, '').replace(/\]\]>$/, ''))
        .join('\n');
}

function epubStylesheetEntryNamesFromHtml(html = '', entryName = '') {
    const stylesheetEntryNames = [];
    for (const match of String(html || '').matchAll(/<link\b[^>]*>/gi)) {
        const attrs = tagAttributes(match[0]);
        const relValues = String(attrs.rel || '').toLowerCase().split(/\s+/);
        if (!relValues.includes('stylesheet') || !attrs.href) continue;
        const resolvedEntryName = resolveEpubHref(entryName, attrs.href);
        if (resolvedEntryName) stylesheetEntryNames.push(resolvedEntryName);
    }
    return stylesheetEntryNames;
}

async function readExpandedEpubStylesheet(stylesheetEntryName = '', filePath = '', entries = [], stylesheetCache = new Map(), importStack = new Set(), readOptions = {}) {
    throwIfViewerOperationAborted(readOptions.signal);
    const stylesheetEntry = findArchiveEntry(entries, stylesheetEntryName);
    if (!stylesheetEntry || stylesheetEntry.isDir) return '';
    const normalizedKey = normalizeInnerPath(stylesheetEntry.name).toLowerCase();
    const cacheKey = `expanded:${normalizedKey}`;
    if (stylesheetCache.has(cacheKey)) return stylesheetCache.get(cacheKey);
    if (importStack.has(normalizedKey) || importStack.size >= 12) return '';

    importStack.add(normalizedKey);
    try {
        let rawCss = '';
        try {
            const cssBuffer = await extractArchiveEntry(filePath, stylesheetEntry.name, '', {
                ...readOptions,
                maxBytes: MAX_EPUB_STYLESHEET_BYTES,
            });
            rawCss = cssBuffer.toString('utf8');
            stylesheetCache.set(`raw:${normalizedKey}`, rawCss);
        } catch (error) {
            if (error?.name === 'AbortError') throw error;
            stylesheetCache.set(cacheKey, '');
            return '';
        }

        const { css, imports } = extractEpubCssImports(rawCss);
        const importedCssParts = [];
        for (const href of imports.slice(0, 32)) {
            const importedEntryName = resolveEpubHref(stylesheetEntry.name, href);
            if (!importedEntryName) continue;
            const importedCss = await readExpandedEpubStylesheet(importedEntryName, filePath, entries, stylesheetCache, importStack, readOptions);
            if (importedCss) importedCssParts.push(importedCss);
        }
        const expandedCss = [...importedCssParts, css].filter(Boolean).join('\n');
        stylesheetCache.set(cacheKey, expandedCss);
        return expandedCss;
    } finally {
        importStack.delete(normalizedKey);
    }
}

async function readEpubCssRulesForHtml(html = '', entryName = '', filePath = '', entries = [], stylesheetCache = new Map(), readOptions = {}) {
    const cssParts = [];
    for (const stylesheetEntryName of epubStylesheetEntryNamesFromHtml(html, entryName)) {
        const cssText = await readExpandedEpubStylesheet(stylesheetEntryName, filePath, entries, stylesheetCache, new Set(), readOptions);
        if (cssText) cssParts.push(cssText);
    }
    const inlineCss = extractEpubInlineCss(html);
    if (inlineCss) cssParts.push(inlineCss);
    const cssText = cssParts.join('\n');
    return {
        rules: parseEpubCssRules(cssText),
        stylesheet: sanitizeEpubCssForViewer(cssText),
    };
}

async function readOriginalEpubStylesheet(entryName, session, entries, stylesheetCache, readOptions, importStack = new Set()) {
    throwIfViewerOperationAborted(readOptions.signal);
    const entry = findArchiveEntry(entries, entryName);
    if (!entry || entry.isDir) return '';
    const normalizedName = normalizeInnerPath(entry.name).toLowerCase();
    const cacheKey = `original:${normalizedName}`;
    if (importStack.has(normalizedName) || importStack.size >= 12) return '';
    if (stylesheetCache.has(cacheKey)) return stylesheetCache.get(cacheKey);
    importStack.add(normalizedName);
    try {
        const rawCacheKey = `raw:${normalizedName}`;
        let rawCss = stylesheetCache.get(rawCacheKey);
        if (typeof rawCss !== 'string') {
            const buffer = await extractArchiveEntry(session.filePath, entry.name, '', {
                ...readOptions,
                maxBytes: MAX_EPUB_STYLESHEET_BYTES,
            });
            rawCss = buffer.toString('utf8');
            stylesheetCache.set(rawCacheKey, rawCss);
        }
        const cssParts = [];
        let importCount = 0;
        for (const part of epubOriginalCssParts(rawCss)) {
            if (typeof part.css === 'string') {
                cssParts.push(rewriteEpubOriginalCssUrls(part.css, href => {
                    if (/^[\w+.-]+:|^\/\//.test(href)) return '';
                    const asset = findArchiveEntry(entries, resolveEpubHref(entry.name, href));
                    if (!asset || asset.isDir || (!isImageEntry(asset.name) && !isFontEntry(asset.name))) return '';
                    const fragment = String(href).includes('#') ? String(href).slice(String(href).indexOf('#')) : '';
                    return `${epubAssetProtocolUrl(session, asset.name)}${fragment}`;
                }));
            } else if (part.href && importCount++ < 32 && !/^[\w+.-]+:|^\/\//.test(part.href)) {
                const importedName = resolveEpubHref(entry.name, part.href);
                const importedCss = await readOriginalEpubStylesheet(importedName, session, entries, stylesheetCache, readOptions, importStack);
                if (importedCss) cssParts.push(wrapEpubOriginalCssImport(importedCss, part.condition));
            }
        }
        const stylesheet = cssParts.join('\n');
        stylesheetCache.set(cacheKey, stylesheet);
        return stylesheet;
    } catch (error) {
        if (error?.name === 'AbortError') throw error;
        stylesheetCache.set(cacheKey, '');
        return '';
    } finally {
        importStack.delete(normalizedName);
    }
}

async function readOriginalEpubCssForHtml(html, entryName, session, entries, stylesheetCache, readOptions) {
    const stylesheets = [];
    for (const tag of xmlStartTags(stripEpubHtmlComments(html), 'link')) {
        const attrs = tagAttributes(tag);
        if (!String(attrs.rel || '').toLowerCase().split(/\s+/).includes('stylesheet') || !attrs.href) continue;
        if (/^[\w+.-]+:|^\/\//.test(attrs.href)) continue;
        const stylesheet = await readOriginalEpubStylesheet(resolveEpubHref(entryName, attrs.href), session, entries, stylesheetCache, readOptions);
        if (stylesheet) stylesheets.push(attrs.media ? `@media ${attrs.media} {\n${stylesheet}\n}` : stylesheet);
    }
    return stylesheets.join('\n');
}

function epubOriginalLayout(opfXml = '', spineProperties = '') {
    const properties = String(spineProperties).split(/\s+/);
    if (properties.includes('rendition:layout-pre-paginated')) return 'pre-paginated';
    if (properties.includes('rendition:layout-reflowable')) return 'reflowable';
    for (const match of String(opfXml).matchAll(/<(?:\w+:)?meta\b([^>]*)>([^<]*)<\/(?:\w+:)?meta>/gi)) {
        const attrs = tagAttributes(match[1]);
        if (attrs.property === 'rendition:layout') return htmlFragmentText(match[2]) === 'pre-paginated' ? 'pre-paginated' : 'reflowable';
    }
    const legacy = xmlStartTags(opfXml, 'meta').map(tagAttributes)
        .some(attrs => attrs.name === 'fixed-layout' && /^(?:true|yes)$/i.test(attrs.content || ''));
    return legacy ? 'pre-paginated' : 'reflowable';
}

function epubOriginalViewport(html = '', opfXml = '') {
    const viewport = xmlStartTags(stripEpubHtmlComments(html), 'meta').map(tagAttributes)
        .find(attrs => String(attrs.name || '').toLowerCase() === 'viewport')?.content || '';
    let width = Number(viewport.match(/(?:^|[,;\s])width\s*=\s*([\d.]+)/i)?.[1]);
    let height = Number(viewport.match(/(?:^|[,;\s])height\s*=\s*([\d.]+)/i)?.[1]);
    if (!width || !height) {
        const resolution = xmlStartTags(opfXml, 'meta').map(tagAttributes)
            .find(attrs => attrs.name === 'original-resolution')?.content || '';
        const match = resolution.match(/^(\d+)\s*[x×]\s*(\d+)$/i);
        width = Number(match?.[1]);
        height = Number(match?.[2]);
    }
    return width > 0 && height > 0 && width <= 50000 && height <= 50000 ? { width, height } : null;
}

function resolveEpubAudioSource(entryName, href, entries, session) {
    if (!href || /^[\w+.-]+:|^\/\//.test(String(href).trim())) return null;
    const asset = findArchiveEntry(entries, resolveEpubHref(entryName, href));
    if (!asset || asset.isDir || !isEpubAudioEntry(asset.name)) return null;
    return { src: epubAssetProtocolUrl(session, asset.name), type: epubAudioMime(asset.name), name: asset.name };
}

async function readEpubMediaOverlayTracks(manifest, entries, session, readOptions) {
    const byChapter = new Map();
    const overlayIds = new Set(Array.from(manifest.values()).map(item => item['media-overlay']).filter(Boolean));
    for (const overlayId of overlayIds) {
        throwIfViewerOperationAborted(readOptions.signal);
        const overlayItem = manifest.get(overlayId);
        const entry = overlayItem?.entryName ? findArchiveEntry(entries, overlayItem.entryName) : null;
        if (!entry || entry.isDir) continue;
        try {
            const buffer = await extractArchiveEntry(session.filePath, entry.name, '', { ...readOptions, maxBytes: 4 * 1024 * 1024 });
            const tracks = parseEpubMediaOverlay(buffer.toString('utf8'), entry.name,
                (base, href) => resolveEpubAudioSource(base, href, entries, session),
                (base, href) => parseEpubInternalHref(base, href));
            for (const track of tracks) {
                const key = normalizeInnerPath(track.entryName).toLowerCase();
                const { entryName: _entryName, ...chapterTrack } = track;
                if (!byChapter.has(key)) byChapter.set(key, []);
                byChapter.get(key).push(chapterTrack);
            }
        } catch (error) {
            if (error?.name === 'AbortError') throw error;
        }
    }
    return byChapter;
}

function xmlStartTags(xml = '', tagName = '') {
    const matches = [];
    const pattern = new RegExp(`<(?:\\w+:)?${tagName}\\b[^>]*>`, 'gi');
    for (const match of String(xml || '').matchAll(pattern)) {
        matches.push(match[0]);
    }
    return matches;
}

function resolveEpubHref(baseEntryName = '', href = '') {
    const trimmedHref = String(href || '').trim();
    if (!trimmedHref || /^[a-z]+:/i.test(trimmedHref)) return '';
    const cleanHref = decodeEpubUri(trimmedHref).split('#')[0].split('?')[0];
    if (!cleanHref) return '';
    if (cleanHref.startsWith('/')) return normalizeInnerPath(cleanHref);
    const baseDir = path.posix.dirname(normalizeInnerPath(baseEntryName));
    return normalizeInnerPath(path.posix.normalize(path.posix.join(baseDir, cleanHref)));
}

function findArchiveEntry(entries = [], entryName = '') {
    const normalizedEntryName = normalizeInnerPath(entryName).toLowerCase();
    return entries.find(entry => normalizeInnerPath(entry.name).toLowerCase() === normalizedEntryName) || null;
}

function parseHtmlTitle(html = '') {
    const value = String(html || '');
    const titleMatch = value.match(/<title\b[^>]*>([\s\S]*?)<\/title>/i)
        || value.match(/<h1\b[^>]*>([\s\S]*?)<\/h1>/i)
        || value.match(/<h2\b[^>]*>([\s\S]*?)<\/h2>/i);
    return htmlFragmentText(titleMatch?.[1] || '');
}

function parseEpubMetadata(opfXml = '') {
    const source = String(opfXml || '');
    const titleMatch = source.match(/<(?:\w+:)?title\b[^>]*>([\s\S]*?)<\/(?:\w+:)?title>/i);
    const creators = Array.from(source.matchAll(/<(?:\w+:)?creator\b[^>]*>([\s\S]*?)<\/(?:\w+:)?creator>/gi))
        .map(match => htmlFragmentText(match[1]))
        .filter(Boolean);
    return {
        title: htmlFragmentText(titleMatch?.[1] || ''),
        author: creators.join(', '),
    };
}

function parseEpubManifest(opfXml = '', opfPath = '') {
    const manifest = new Map();
    for (const tag of xmlStartTags(opfXml, 'item')) {
        const attrs = tagAttributes(tag);
        if (!attrs.id || !attrs.href) continue;
        manifest.set(attrs.id, {
            ...attrs,
            entryName: resolveEpubHref(opfPath, attrs.href),
        });
    }
    return manifest;
}

function parseEpubSpine(opfXml = '') {
    return xmlStartTags(opfXml, 'itemref')
        .map(tag => tagAttributes(tag).idref)
        .filter(Boolean);
}

function parseEpubNavEntries(html = '', navEntryName = '') {
    const entries = [];
    const seen = new Set();
    const linkPattern = /<a\b[^>]*href\s*=\s*(["'])([\s\S]*?)\1[^>]*>([\s\S]*?)<\/a>/gi;
    for (const match of String(html || '').matchAll(linkPattern)) {
        const target = parseEpubInternalHref(navEntryName, decodeEpubEntities(match[2]));
        const entryName = target?.entryName || '';
        const title = htmlFragmentText(match[3]);
        const key = `${entryName.toLowerCase()}#${target?.anchor || ''}`;
        if (entryName && title && !seen.has(key)) {
            seen.add(key);
            entries.push({ entryName, anchor: target?.anchor || '', title });
        }
    }
    return entries;
}

function parseEpubNavTitles(html = '', navEntryName = '') {
    const titles = new Map();
    for (const entry of parseEpubNavEntries(html, navEntryName)) {
        const key = entry.entryName.toLowerCase();
        if (!titles.has(key)) titles.set(key, entry.title);
    }
    return titles;
}

function parseEpubNcxEntries(xml = '', ncxEntryName = '') {
    const entries = [];
    const seen = new Set();
    // Each NCX label and target precedes any child navPoints.
    const navPointPattern = /<(?:\w+:)?navPoint\b[^>]*>([\s\S]*?)(?=<\/?(?:\w+:)?navPoint\b|$)/gi;
    for (const navPointMatch of String(xml || '').matchAll(navPointPattern)) {
        const navPoint = navPointMatch[1];
        const contentMatch = navPoint.match(/<(?:\w+:)?content\b[^>]*src\s*=\s*(["'])([\s\S]*?)\1/i);
        const titleMatch = navPoint.match(/<(?:\w+:)?text\b[^>]*>([\s\S]*?)<\/(?:\w+:)?text>/i);
        const target = parseEpubInternalHref(ncxEntryName, decodeEpubEntities(contentMatch?.[2] || ''));
        const entryName = target?.entryName || '';
        const title = htmlFragmentText(titleMatch?.[1] || '');
        const key = `${entryName.toLowerCase()}#${target?.anchor || ''}`;
        if (entryName && title && !seen.has(key)) {
            seen.add(key);
            entries.push({ entryName, anchor: target?.anchor || '', title });
        }
    }
    return entries;
}

function parseEpubNcxTitles(xml = '', ncxEntryName = '') {
    const titles = new Map();
    for (const entry of parseEpubNcxEntries(xml, ncxEntryName)) {
        const key = entry.entryName.toLowerCase();
        if (!titles.has(key)) titles.set(key, entry.title);
    }
    return titles;
}

function findEpubCoverManifestItem(manifest) {
    const manifestItems = Array.from(manifest.values());
    const coverMetaItem = manifestItems.find(item => String(item.properties || '').split(/\s+/).includes('cover-image'));
    return coverMetaItem
        || manifestItems.find(item => /^cover(?:[-_]?image)?$/i.test(item.id || '') && isImageEntry(item.entryName))
        || manifestItems.find(item => /(^|[/_-])cover[^/]*\.(jpe?g|png|webp|gif|bmp)$/i.test(item.entryName || ''))
        || null;
}

function findEpubCoverMetaId(opfXml = '') {
    const coverMeta = xmlStartTags(opfXml, 'meta')
        .map(tag => tagAttributes(tag))
        .find(attrs => String(attrs.name || '').toLowerCase() === 'cover' && attrs.content);
    return coverMeta?.content || '';
}

function epubImageBlockFromEntry(session, imageEntry, dimensions, alt = '') {
    return {
        type: 'image',
        src: epubAssetProtocolUrl(session, imageEntry.name),
        alt: alt || path.posix.basename(imageEntry.name),
        name: imageEntry.name,
        naturalWidth: dimensions?.width || undefined,
        naturalHeight: dimensions?.height || undefined,
    };
}

function epubTextLooksLikeImageFilename(text = '') {
    const normalized = String(text || '').replace(/\s+/g, ' ').trim();
    return /^[^\s<>:"|?*]+\.(?:jpe?g|png|webp|gif|bmp|svg)$/i.test(path.posix.basename(normalized));
}

function findEpubImageEntryForFilenameText(text = '', entries = []) {
    if (!epubTextLooksLikeImageFilename(text)) return null;
    const basename = path.posix.basename(String(text || '').trim()).toLowerCase();
    return entries.find(entry => (
        !entry.isDir
        && isImageEntry(entry.name)
        && path.posix.basename(normalizeInnerPath(entry.name)).toLowerCase() === basename
    )) || null;
}

function repairEpubFilenameOnlyCoverPage(results = [], coverEntry, entries = [], session, imageDimensionByEntryName = new Map()) {
    if (!Array.isArray(results) || results.length < 1) return;
    const firstChapter = results.find(chapter => !chapter.originalOnly);
    if (!firstChapter || firstChapter.blocks?.some(block => block.type === 'image' || block.hasImage)) return;
    const text = String(firstChapter.text || '').replace(/\s+/g, ' ').trim();
    const filenameEntry = findEpubImageEntryForFilenameText(text, entries);
    const normalizedCoverName = coverEntry ? normalizeInnerPath(coverEntry.name).toLowerCase() : '';
    const normalizedFilenameName = filenameEntry ? normalizeInnerPath(filenameEntry.name).toLowerCase() : '';
    const imageEntry = normalizedCoverName && normalizedCoverName === normalizedFilenameName
        ? coverEntry
        : filenameEntry;
    if (!imageEntry) return;
    const title = String(firstChapter.title || '').trim();
    const isLikelyCoverPage = results.filter(chapter => !chapter.originalOnly).length === 1
        || /^(?:표지|cover|front cover|cover.xhtml|cover.html|cover.htm)$/i.test(title)
        || /(?:^|\/)cover\.(?:xhtml|html|htm)$/i.test(firstChapter.name || '');
    if (!isLikelyCoverPage) return;
    const dimensions = imageDimensionByEntryName.get(normalizeInnerPath(imageEntry.name).toLowerCase());
    firstChapter.text = '';
    firstChapter.blocks = [epubImageBlockFromEntry(session, imageEntry, dimensions)];
}

function epubReaderBlocksFromHtml(html = '', entryName = '', session, entries = [], cssRules = [], imageDimensionByEntryName = new Map()) {
    const imageEntryNames = [];
    const bodyHtml = epubBodyHtmlFromDocument(html);
    const nodes = parseSafeEpubHtmlNodes(bodyHtml, entryName, session, entries, cssRules, imageEntryNames, imageDimensionByEntryName);
    removeHiddenDisplayForEpubImages(nodes);
    const blocks = epubBlocksFromNodes(nodes);
    const fallbackText = blocks.length > 0 ? '' : stripHtmlToText(bodyHtml);
    return {
        blocks: blocks.length > 0 ? blocks : (fallbackText ? [{ type: 'text', text: fallbackText }] : []),
        imageEntryNames,
    };
}

function parseComicReadingDirection(xml = '') {
    const mangaMatch = String(xml || '').match(/<Manga>\s*([^<]+)\s*<\/Manga>/i);
    const readingDirectionMatch = String(xml || '').match(/<ReadingDirection>\s*([^<]+)\s*<\/ReadingDirection>/i);
    const raw = `${mangaMatch?.[1] || ''} ${readingDirectionMatch?.[1] || ''}`.toLowerCase();
    if (raw.includes('righttoleft') || raw.includes('right-to-left') || raw.includes('rtl')) return 'rtl';
    return 'ltr';
}

function parseComicViewerMetadata(xml = '') {
    const readingDirection = parseComicReadingDirection(xml);
    try {
        const metadata = parseComicInfoXml(xml);
        return {
            readingDirection: metadata.Manga?.toLowerCase() === 'webtoon' ? 'webtoon' : readingDirection,
            format: metadata.Format || '',
        };
    } catch {
        return { readingDirection, format: '' };
    }
}

function decodeWithEncoding(buffer, encodingName, options = {}) {
    return new TextDecoder(encodingName, options).decode(buffer);
}

const AUTO_ENCODING_SAMPLE_BYTES = 512 * 1024;

function scoreDecodedText(text = '') {
    const value = String(text || '');
    let replacementCount = 0;
    let controlCount = 0;
    let hangulCount = 0;
    let visibleCount = 0;
    for (let index = 0; index < value.length; index += 1) {
        const code = value.charCodeAt(index);
        if (code === 0xfffd) replacementCount += 1;
        if ((code <= 0x08) || code === 0x0b || code === 0x0c || (code >= 0x0e && code <= 0x1f)) {
            controlCount += 1;
        }
        if (code >= 0xac00 && code <= 0xd7a3) hangulCount += 1;
        if (!(
            code === 0x20
            || (code >= 0x09 && code <= 0x0d)
            || code === 0x00a0
            || code === 0x2028
            || code === 0x2029
            || code === 0xfeff
        )) visibleCount += 1;
    }
    visibleCount = Math.max(1, visibleCount);
    return (replacementCount * 120) + (controlCount * 80) - ((hangulCount / visibleCount) * 30);
}

export function decodeTextBuffer(buffer, encoding = 'auto') {
    const selected = String(encoding || 'auto').toLowerCase();
    if (buffer.length >= 3 && buffer[0] === 0xef && buffer[1] === 0xbb && buffer[2] === 0xbf) {
        return buffer.subarray(3).toString('utf8');
    }
    if (buffer.length >= 2 && buffer[0] === 0xff && buffer[1] === 0xfe) {
        return buffer.subarray(2).toString('utf16le');
    }
    const encodings = selected === 'auto'
        ? ['utf-8', 'euc-kr', 'windows-949', 'shift_jis']
        : [selected];
    if (selected !== 'auto') {
        return selected === 'utf-8'
            ? decodeWithEncoding(buffer, selected, { fatal: true })
            : decodeWithEncoding(buffer, selected);
    }

    const sample = buffer.length > AUTO_ENCODING_SAMPLE_BYTES
        ? buffer.subarray(0, AUTO_ENCODING_SAMPLE_BYTES)
        : buffer;
    let best = null;
    for (const encodingName of encodings) {
        try {
            const decoded = decodeWithEncoding(sample, encodingName);
            const score = scoreDecodedText(decoded);
            if (!best || score < best.score) {
                best = { encodingName, score };
            }
        } catch {
            // 지원하지 않는 인코딩은 다음 후보를 시도합니다.
        }
    }
    if (!best) return buffer.toString('utf8');
    try {
        return decodeWithEncoding(buffer, best.encodingName);
    } catch {
        return buffer.toString('utf8');
    }
}

function throwIfViewerOperationAborted(signal) {
    if (!signal?.aborted) return;
    const error = new Error('Operation cancelled.');
    error.name = 'AbortError';
    throw error;
}

function run7z(sevenZExe, args, options = {}) {
    return new Promise((resolve, reject) => {
        throwIfViewerOperationAborted(options.signal);
        if (!sevenZExe) {
            reject(new Error(missingBinaryMessage('7z')));
            return;
        }
        const child = spawn(sevenZExe, args, {
            windowsHide: true,
            stdio: ['ignore', 'pipe', 'pipe'],
        });
        const stdoutChunks = [];
        const stderrChunks = [];
        let stdoutLength = 0;
        let stderrLength = 0;
        let failure = null;
        let killTimer = null;
        const stop = error => {
            if (failure) return;
            failure = error;
            stdoutChunks.length = 0;
            stderrChunks.length = 0;
            child.kill();
            killTimer = setTimeout(() => child.kill('SIGKILL'), 500);
            killTimer.unref?.();
        };
        const abort = () => stop(comicRequestAbortedError());
        options.signal?.addEventListener('abort', abort, { once: true });
        child.stdout.on('data', chunk => {
            if (failure) return;
            stdoutLength += chunk.length;
            if (options.maxBuffer && stdoutLength > options.maxBuffer) {
                stop(new Error('Extracted data is too large.'));
                return;
            }
            stdoutChunks.push(chunk);
        });
        child.stderr.on('data', chunk => {
            if (failure || stderrLength >= 64 * 1024) return;
            const remaining = Math.min(chunk.length, 64 * 1024 - stderrLength);
            stderrChunks.push(chunk.subarray(0, remaining));
            stderrLength += remaining;
        });
        child.on('error', error => { failure ||= error; });
        child.on('close', code => {
            options.signal?.removeEventListener('abort', abort);
            if (killTimer) clearTimeout(killTimer);
            if (failure) {
                reject(failure);
                return;
            }
            const stderr = Buffer.concat(stderrChunks).toString('utf8').trim();
            if (code !== 0) {
                reject(new Error(stderr || `7z exited with code ${code}`));
                return;
            }
            resolve(Buffer.concat(stdoutChunks, stdoutLength));
        });
    });
}

async function listWith7z(filePath, sevenZExe, options = {}) {
    const stdout = (await run7z(sevenZExe, ['l', '-slt', '-ba', '-sccUTF-8', '--', filePath], {
        maxBuffer: 20 * 1024 * 1024,
        signal: options.signal,
    })).toString('utf8');
    const entries = [];
    let current = null;
    for (const line of stdout.split(/\r?\n/)) {
        const index = line.indexOf(' = ');
        if (index < 0) continue;
        const key = line.slice(0, index);
        const value = line.slice(index + 3);
        if (key === 'Path') {
            if (current?.name) entries.push(current);
            current = { name: value.replace(/\\/g, '/'), isDir: false, size: 0, encrypted: false };
        } else if (current && key === 'Folder') {
            current.isDir = current.isDir || value === '+';
        } else if (current && key === 'Attributes') {
            current.isDir = current.isDir || value.includes('D');
        } else if (current && key === 'Size') {
            current.size = Number(value) || 0;
        } else if (current && key === 'Encrypted') {
            current.encrypted = value === '+';
        }
    }
    if (current?.name) entries.push(current);
    return entries;
}

async function listArchiveEntries(filePath, sevenZExe, options = {}) {
    const extension = path.extname(filePath).toLowerCase();
    if (extension === '.zip' || extension === '.cbz' || extension === '.epub') {
        try {
            const entries = await listZipEntriesFromFile(filePath, options);
            if (entries.length > 0) {
                return entries.map(entry => ({
                    name: normalizeInnerPath(entry.name),
                    isDir: Boolean(entry.isDirectory),
                    size: entry.uncompressedSize || entry.compressedSize || 0,
                    encrypted: Boolean(entry.flags & 0x1),
                    zipEntry: entry,
                }));
            }
        } catch (error) {
            if (error?.name === 'AbortError') throw error;
            if (!sevenZExe) throw new Error('ZIP entries could not be read.');
        }
    }
    return listWith7z(filePath, sevenZExe, options);
}

async function archiveFileSignature(filePath) {
    try {
        const stat = await fsp.stat(filePath);
        return {
            device: Number(stat.dev) || 0,
            inode: Number(stat.ino) || 0,
            size: Number(stat.size) || 0,
            modifiedAt: Number(stat.mtimeMs) || 0,
            changedAt: Number(stat.ctimeMs) || 0,
        };
    } catch {
        return null;
    }
}

function archiveFileSignaturesMatch(left, right) {
    return Boolean(
        left
        && right
        && left.device === right.device
        && left.inode === right.inode
        && left.size === right.size
        && left.modifiedAt === right.modifiedAt
        && left.changedAt === right.changedAt
    );
}

function cacheableZipEntry(entry) {
    const zipEntry = entry?.zipEntry;
    if (!zipEntry || (zipEntry.method !== 0 && zipEntry.method !== 8)) return null;
    return {
        name: normalizeInnerPath(zipEntry.name),
        method: Number(zipEntry.method) || 0,
        compressedSize: Number(zipEntry.compressedSize) || 0,
        uncompressedSize: Number(zipEntry.uncompressedSize) || 0,
        localHeaderOffset: Number(zipEntry.localHeaderOffset) || 0,
    };
}

function createComicArchiveEntryCache(entries, signature) {
    if (!signature || entries.length > MAX_CACHED_COMIC_ARCHIVE_ENTRIES) return null;
    const zipEntries = new Map();
    for (const entry of entries) {
        const zipEntry = cacheableZipEntry(entry);
        if (!zipEntry || zipEntries.has(zipEntry.name)) continue;
        zipEntries.set(zipEntry.name, zipEntry);
    }
    return zipEntries.size > 0 ? { signature, zipEntries } : null;
}

async function extractArchiveEntry(filePath, entryName, sevenZExe, options = {}) {
    throwIfViewerOperationAborted(options.signal);
    const extension = path.extname(filePath).toLowerCase();
    const normalizedEntryName = normalizeInnerPath(entryName);
    if (extension === '.zip' || extension === '.cbz' || extension === '.epub') {
        let nativeZipError = null;
        try {
            const candidateEntry = options.zipEntry || options.zipEntries?.get(normalizedEntryName);
            let cachedEntry = normalizeInnerPath(candidateEntry?.name) === normalizedEntryName
                ? candidateEntry
                : null;
            if (cachedEntry && options.archiveSignature
                && !archiveFileSignaturesMatch(options.archiveSignature, await archiveFileSignature(filePath))) {
                cachedEntry = null;
            }
            throwIfViewerOperationAborted(options.signal);
            if (cachedEntry) {
                const cachedBuffer = await readZipEntryFromFile(filePath, cachedEntry, {
                    signal: options.signal,
                    asyncInflate: options.asyncInflate,
                    maxBytes: options.maxBytes,
                    maxCompressedBytes: options.maxCompressedBytes,
                });
                throwIfViewerOperationAborted(options.signal);
                if (cachedBuffer && (!options.archiveSignature
                    || archiveFileSignaturesMatch(options.archiveSignature, await archiveFileSignature(filePath)))) {
                    return cachedBuffer;
                }
            }

            const entries = await listZipEntriesFromFile(filePath, { signal: options.signal });
            throwIfViewerOperationAborted(options.signal);
            const entry = entries.find(item => normalizeInnerPath(item.name) === normalizedEntryName);
            if (!entry) throw new Error(`${entryName} not found`);
            const buffer = await readZipEntryFromFile(filePath, entry, {
                signal: options.signal,
                asyncInflate: options.asyncInflate,
                maxBytes: options.maxBytes,
                maxCompressedBytes: options.maxCompressedBytes,
            });
            throwIfViewerOperationAborted(options.signal);
            if (buffer) return buffer;
            throw new Error(`${entryName} extraction failed`);
        } catch (error) {
            if (error?.name === 'AbortError') throw error;
            nativeZipError = error;
        }
        if (!sevenZExe) throw nativeZipError;
    }
    return run7z(sevenZExe, ['x', '-so', '-spd', '-ssc', '-sccUTF-8', `-i!${entryName}`, '--', filePath], {
        maxBuffer: options.maxBytes || MAX_COMIC_PAGE_BYTES,
        signal: options.signal,
    });
}

async function readEpubImageDimensionMap(filePath = '', entries = [], readOptions = {}) {
    const imageDimensionByEntryName = new Map();
    const imageEntries = entries
        .filter(entry => !entry.isDir && !entry.encrypted && isImageEntry(entry.name) && (!entry.size || entry.size <= 8 * 1024 * 1024))
        .slice(0, 600);
    for (const entry of imageEntries) {
        try {
            const buffer = await extractArchiveEntry(filePath, entry.name, '', {
                ...readOptions,
                maxBytes: 8 * 1024 * 1024,
            });
            const dimensions = imageDimensionsFromBuffer(buffer, entry.name);
            if (dimensions) imageDimensionByEntryName.set(normalizeInnerPath(entry.name).toLowerCase(), dimensions);
        } catch (error) {
            if (error?.name === 'AbortError') throw error;
            // Image dimensions are an optimization for reader pagination.
        }
    }
    return imageDimensionByEntryName;
}

function sameViewerPath(left = '', right = '') {
    const normalizedLeft = path.resolve(left).normalize('NFC');
    const normalizedRight = path.resolve(right).normalize('NFC');
    return process.platform === 'win32'
        ? normalizedLeft.toLowerCase() === normalizedRight.toLowerCase()
        : normalizedLeft === normalizedRight;
}

function listSiblingViewerFiles(filePath = '') {
    try {
        const folderPath = path.dirname(filePath);
        const audioOnly = AUDIO_EXTENSIONS.has(path.extname(filePath).toLowerCase());
        return fs.readdirSync(folderPath, { withFileTypes: true })
            .filter(entry => entry.isFile())
            .map(entry => path.join(folderPath, entry.name))
            .filter(entryPath => {
                const extension = path.extname(entryPath).toLowerCase();
                if (audioOnly) return AUDIO_EXTENSIONS.has(extension);
                return SUPPORTED_VIEWER_EXTENSIONS.has(extension) && !AUDIO_EXTENSIONS.has(extension);
            })
            .sort((left, right) => path.basename(left).localeCompare(path.basename(right), 'ko', {
                numeric: true,
                sensitivity: 'base',
            }));
    } catch {
        return [];
    }
}

function adjacentBookState(filePath = '') {
    const entries = listSiblingViewerFiles(filePath);
    const currentIndex = entries.findIndex(entryPath => sameViewerPath(entryPath, filePath));
    return {
        hasPrevious: currentIndex > 0,
        hasNext: currentIndex >= 0 && currentIndex < entries.length - 1,
    };
}

function serializeAudioMetadata(metadata = {}) {
    const artworkBuffer = metadata.artwork?.buffer
        || metadata.artworkBuffer
        || metadata.imageBuffer;
    const artworkMimeType = metadata.artwork?.mimeType
        || metadata.artworkMimeType
        || 'image/jpeg';
    const {
        artwork: _artwork,
        artworkBuffer: _artworkBuffer,
        imageBuffer: _imageBuffer,
        ...serializableMetadata
    } = metadata;
    return {
        ...serializableMetadata,
        artworkDataUrl: artworkBuffer
            ? bufferToDataUrl(Buffer.from(artworkBuffer), artworkMimeType)
            : '',
    };
}

function audioMetadataWithLibraryOverride(metadata = {}, record = {}) {
    if (Number(record?.metadata_override) !== 1) return metadata;
    const writer = String(record.writer || '').trim();
    const genre = String(record.genre || '').trim();
    const yearMatch = String(record.publish_date || '').match(/\d{4}/);
    const numericValue = value => {
        if (value === '' || value === null || value === undefined) return null;
        const number = Number(value);
        return Number.isFinite(number) ? number : null;
    };
    return {
        ...metadata,
        title: record.title || '',
        series: record.series || '',
        artist: writer,
        artists: writer ? [writer] : [],
        writer,
        album: record.album || '',
        albumArtist: record.album_artist || '',
        composer: record.composer || '',
        genre,
        genres: genre ? [genre] : [],
        tags: record.tags || '',
        publisher: record.publisher || '',
        description: record.summary || '',
        year: yearMatch ? Number(yearMatch[0]) : null,
        trackNumber: numericValue(record.track_number),
        trackTotal: numericValue(record.track_total),
        discNumber: numericValue(record.disc_number),
        discTotal: numericValue(record.disc_total),
        durationSeconds: numericValue(record.duration_seconds),
        bitrateBitsPerSecond: numericValue(record.bitrate),
        sampleRateHz: numericValue(record.sample_rate),
        codec: record.codec || '',
        container: record.container || '',
        channels: numericValue(record.channels),
        mimeType: record.mime_type || metadata.mimeType || '',
        has_metadata: true,
    };
}

async function audioArtworkWithLibraryOverride(metadata = {}, record = {}) {
    const overridePath = String(record?.cover_override_path || '').trim();
    if (!overridePath || !isImageEntry(overridePath)) return metadata;
    try {
        const stat = await fsp.stat(overridePath);
        if (!stat.isFile() || stat.size <= 0 || stat.size > MAX_AUDIO_ARTWORK_BYTES) return metadata;
        const buffer = await fsp.readFile(overridePath);
        const mimeType = imageMime(overridePath);
        return {
            ...metadata,
            artwork: { buffer, mimeType },
            artworkBuffer: buffer,
            artworkMimeType: mimeType,
            imageBuffer: buffer,
            imageName: path.basename(overridePath),
        };
    } catch {
        return metadata;
    }
}

export class ViewerSessionManager {
    constructor(options = {}) {
        this.getSevenZPath = options.getSevenZPath || (async () => '');
        this.getAudioLibraryRecord = options.getAudioLibraryRecord || (async () => null);
        this.sessions = new Map();
        this.comicArchiveEntryCaches = new Map();
        this.comicRequestGroups = new Map();
        this.comicManagerId = nextComicManagerId++;
        this.nextComicRequestGroup = 1;
        this.epubAudioAssetCache = new Map();
        this.currentSessionId = '';
        this.currentSessionIdsByKind = new Map();
        this.nextSessionSeq = 1;
    }

    pruneSessions() {
        const protectedSessionIds = new Set([
            this.currentSessionId,
            ...this.currentSessionIdsByKind.values(),
        ].filter(Boolean));
        while (this.sessions.size > MAX_VIEWER_SESSIONS) {
            let oldestInactiveSessionId = '';
            for (const sessionId of this.sessions.keys()) {
                if (protectedSessionIds.has(sessionId)) continue;
                oldestInactiveSessionId = sessionId;
                break;
            }
            if (!oldestInactiveSessionId) return;
            this.cancelComicSession(oldestInactiveSessionId);
            this.comicRequestGroups.delete(oldestInactiveSessionId);
            this.sessions.delete(oldestInactiveSessionId);
            this.comicArchiveEntryCaches.delete(oldestInactiveSessionId);
            for (const [key, cached] of this.epubAudioAssetCache) {
                if (cached.sessionId === oldestInactiveSessionId) this.epubAudioAssetCache.delete(key);
            }
        }
    }

    create(filePath, options = {}) {
        const normalizedPath = path.resolve(filePath || '');
        if (options.skipExistenceCheck !== true) fs.statSync(normalizedPath);
        const type = viewerTypeForPath(normalizedPath);
        if (type === 'unsupported') {
            throw new Error('Unsupported viewer format.');
        }
        const session = {
            id: `${Date.now().toString(36)}-${this.nextSessionSeq.toString(36)}`,
            filePath: normalizedPath,
            fileName: path.basename(normalizedPath),
            extension: path.extname(normalizedPath).toLowerCase(),
            type,
            adjacent: options.skipAdjacent === true
                ? { hasPrevious: false, hasNext: false }
                : adjacentBookState(normalizedPath),
            createdAt: new Date().toISOString(),
        };
        this.nextSessionSeq += 1;
        this.sessions.set(session.id, session);
        this.activateComicSession(session.id);
        this.currentSessionId = session.id;
        this.currentSessionIdsByKind.set(type === 'audio' ? 'audio' : 'reader', session.id);
        this.pruneSessions();
        return session;
    }

    createAdjacent(sessionId, direction = 1) {
        const session = this.get(sessionId);
        const entries = listSiblingViewerFiles(session.filePath);
        const currentIndex = entries.findIndex(filePath => sameViewerPath(filePath, session.filePath));
        if (currentIndex < 0) throw new Error('Current book was not found in its folder.');
        const nextIndex = currentIndex + (Number(direction) < 0 ? -1 : 1);
        if (nextIndex < 0 || nextIndex >= entries.length) {
            throw new Error('No adjacent book.');
        }
        return this.create(entries[nextIndex]);
    }

    createAudioQueueItem(sessionId, fileName) {
        const session = this.get(sessionId);
        if (session.type !== 'audio') throw new Error('This file is not an audiobook.');
        const entries = listSiblingViewerFiles(session.filePath);
        const requestedName = String(fileName || '');
        const nextPath = entries.find(entryPath => path.basename(entryPath) === requestedName);
        if (!nextPath) {
            throw new Error('Audiobook queue item was not found.');
        }
        return this.create(nextPath);
    }

    listAudioQueue(sessionId) {
        const session = this.get(sessionId);
        if (session.type !== 'audio') throw new Error('This file is not an audiobook.');
        const entries = listSiblingViewerFiles(session.filePath);
        const currentIndex = entries.findIndex(filePath => sameViewerPath(filePath, session.filePath));
        return {
            currentIndex,
            items: entries.map((filePath, index) => ({
                index,
                fileName: path.basename(filePath),
                title: path.basename(filePath, path.extname(filePath)),
                extension: path.extname(filePath).toLowerCase(),
                current: index === currentIndex,
            })),
        };
    }

    current(kind = '') {
        const sessionId = kind
            ? this.currentSessionIdsByKind.get(kind)
            : this.currentSessionId;
        return this.sessions.get(sessionId) || null;
    }

    get(sessionId = '') {
        const session = this.sessions.get(sessionId || this.currentSessionId);
        if (!session) throw new Error('Viewer session not found.');
        return session;
    }

    activateComicSession(sessionId) {
        if (this.sessions.get(sessionId)?.type !== 'comic') return;
        const current = this.comicRequestGroups.get(sessionId);
        if (current && !current.cancelled) return;
        this.comicRequestGroups.set(sessionId, {
            key: `${this.comicManagerId}:${sessionId}:${this.nextComicRequestGroup++}`,
            cancelled: false,
            consumers: new Map(),
            cancelledRequestIds: new Set(),
        });
    }

    cancelComicPageRequest(sessionId, requestId) {
        const group = this.comicRequestGroups.get(sessionId);
        if (!group || group.cancelled || typeof requestId !== 'string' || !requestId || requestId.length > 200) return false;
        group.cancelledRequestIds.add(requestId);
        while (group.cancelledRequestIds.size > MAX_CANCELLED_COMIC_REQUEST_IDS) {
            group.cancelledRequestIds.delete(group.cancelledRequestIds.values().next().value);
        }
        group.consumers.get(requestId)?.controller.abort();
        group.consumers.delete(requestId);
        return true;
    }

    cancelComicSession(sessionId) {
        const group = this.comicRequestGroups.get(sessionId);
        if (!group) return;
        group.cancelled = true;
        for (const consumer of group.consumers.values()) consumer.controller.abort();
        group.consumers.clear();
        group.cancelledRequestIds.clear();
        viewerComicQueue.cancelGroup(group);
        viewerComicPageCache.clearGroup(group);
        this.comicArchiveEntryCaches.delete(sessionId);
    }

    runComicRequest(session, key, work, options = {}) {
        const group = this.comicRequestGroups.get(session.id);
        if (!group || group.cancelled) return Promise.reject(comicRequestAbortedError());
        const resource = process.platform === 'win32' ? session.filePath.toLowerCase() : session.filePath;
        return viewerComicQueue.run(`${group.key}:${key}`, group, work, { signal: options.signal, priority: options.priority, resource });
    }

    async listComicPages(sessionId, options = {}) {
        const session = this.get(sessionId);
        if (session.type !== 'comic') throw new Error('This file is not a comic archive.');
        return this.runComicRequest(session, 'list', signal => this.readComicPages(session, signal), options);
    }

    async readComicPages(session, signal) {
        const sevenZExe = await this.getSevenZPath();
        throwIfViewerOperationAborted(signal);
        const signatureBefore = await archiveFileSignature(session.filePath);
        const entries = await listArchiveEntries(session.filePath, sevenZExe, { signal });
        throwIfViewerOperationAborted(signal);
        const signatureAfter = await archiveFileSignature(session.filePath);
        throwIfViewerOperationAborted(signal);
        const stableSignature = archiveFileSignaturesMatch(signatureBefore, signatureAfter)
            ? signatureAfter
            : null;
        const visibleEntries = entries.filter(entry => !isMacArchiveMetadataPath(entry.name));
        const comicInfoEntry = visibleEntries.find(entry => !entry.isDir && path.posix.basename(entry.name).toLowerCase() === 'comicinfo.xml');
        const images = visibleEntries
            .filter(entry => !entry.isDir && !entry.encrypted && isImageEntry(entry.name))
            .sort((left, right) => compareComicPageNames(left.name, right.name));
        const cachedEntries = comicInfoEntry ? [comicInfoEntry, ...images] : images;
        const archiveEntryCache = createComicArchiveEntryCache(cachedEntries, stableSignature);
        if (archiveEntryCache && this.sessions.has(session.id)) {
            this.comicArchiveEntryCaches.set(session.id, archiveEntryCache);
        } else {
            this.comicArchiveEntryCaches.delete(session.id);
        }
        let readingDirection = 'ltr';
        let format = '';
        if (comicInfoEntry) {
            try {
                const buffer = await extractArchiveEntry(session.filePath, comicInfoEntry.name, sevenZExe, {
                    signal,
                    maxBytes: 2 * 1024 * 1024,
                    zipEntry: stableSignature ? cacheableZipEntry(comicInfoEntry) : null,
                });
                const metadata = parseComicViewerMetadata(buffer.toString('utf8'));
                readingDirection = metadata.readingDirection;
                format = metadata.format;
            } catch (error) {
                if (error?.name === 'AbortError') throw error;
                readingDirection = 'ltr';
            }
        }
        return {
            readingDirection,
            format,
            pages: images.map((entry, index) => ({
                index,
                name: entry.name,
                basename: path.posix.basename(entry.name),
                size: Number(entry.size) || 0,
                mime: imageMime(entry.name),
                pageUrl: comicPageProtocolUrl(session, entry.name),
            })),
        };
    }

    async getComicPage(sessionId, entryName, options = {}) {
        const pageData = await this.getComicPageData(sessionId, entryName, options);
        return {
            name: entryName,
            dataUrl: bufferToDataUrl(pageData.buffer, pageData.mime),
        };
    }

    async getComicPageData(sessionId, entryName, options = {}) {
        const session = this.get(sessionId);
        if (session.type !== 'comic') throw new Error('This file is not a comic archive.');
        return this.runComicRequest(session, `page:${entryName}`, signal => this.readComicPageData(session, entryName, signal), options);
    }

    async readComicPageData(session, entryName, signal) {
        const signatureBefore = await archiveFileSignature(session.filePath);
        throwIfViewerOperationAborted(signal);
        const group = this.comicRequestGroups.get(session.id);
        const cacheKey = `${group.key}:page:${entryName}`;
        const cachedPage = viewerComicPageCache.get(cacheKey, signatureBefore ? JSON.stringify(signatureBefore) : '');
        if (cachedPage) return cachedPage;
        const sevenZExe = await this.getSevenZPath();
        throwIfViewerOperationAborted(signal);
        const archiveEntryCache = this.comicArchiveEntryCaches.get(session.id);
        let zipEntry = null;
        if (archiveEntryCache) {
            if (archiveFileSignaturesMatch(archiveEntryCache.signature, signatureBefore)) {
                zipEntry = archiveEntryCache.zipEntries.get(normalizeInnerPath(entryName)) || null;
            } else {
                this.comicArchiveEntryCaches.delete(session.id);
            }
        }
        let buffer = await extractArchiveEntry(session.filePath, entryName, sevenZExe, {
            signal,
            maxBytes: MAX_COMIC_PAGE_BYTES,
            zipEntry,
        });
        let signatureAfter = await archiveFileSignature(session.filePath);
        if (zipEntry) {
            if (!archiveFileSignaturesMatch(archiveEntryCache.signature, signatureAfter)) {
                this.comicArchiveEntryCaches.delete(session.id);
                buffer = await extractArchiveEntry(session.filePath, entryName, sevenZExe, {
                    signal,
                    maxBytes: MAX_COMIC_PAGE_BYTES,
                });
                signatureAfter = await archiveFileSignature(session.filePath);
            }
        }
        throwIfViewerOperationAborted(signal);
        const page = {
            name: entryName,
            mime: imageMime(entryName),
            buffer,
        };
        if (!group.cancelled && archiveFileSignaturesMatch(signatureBefore, signatureAfter)) {
            viewerComicPageCache.set(cacheKey, group, JSON.stringify(signatureAfter), page);
        }
        return page;
    }

    async getDocumentData(sessionId) {
        const session = this.get(sessionId);
        if (session.type !== 'pdf' && session.type !== 'epub' && session.type !== 'audio') {
            throw new Error('This file is not a document.');
        }
        const mime = documentMime(session.filePath);
        return {
            mime,
            documentUrl: documentProtocolUrl(session),
        };
    }

    async getAudioData(sessionId) {
        const session = this.get(sessionId);
        if (session.type !== 'audio') throw new Error('This file is not an audiobook.');
        let metadata = {};
        try {
            metadata = await readAudioMetadata(session.filePath, { includeCover: true });
        } catch {
            metadata = {};
        }
        try {
            const libraryRecord = await this.getAudioLibraryRecord(session.filePath);
            metadata = audioMetadataWithLibraryOverride(metadata, libraryRecord);
            metadata = await audioArtworkWithLibraryOverride(metadata, libraryRecord);
        } catch {
            // The embedded metadata remains usable when the library cache is unavailable.
        }
        return {
            mime: documentMime(session.filePath),
            documentUrl: documentProtocolUrl(session),
            metadata: serializeAudioMetadata(metadata),
        };
    }

    resolveDocumentRequest(requestUrl = '') {
        let url = null;
        try {
            url = new URL(requestUrl);
        } catch {
            return null;
        }
        if (url.protocol !== 'bookmanager-document:' || url.hostname !== 'session') return null;
        const pathParts = url.pathname.split('/').filter(Boolean);
        if (pathParts[1] === 'asset') return null;
        const sessionId = decodeURIComponent(pathParts[0] || '');
        const session = this.sessions.get(sessionId);
        if (!session || (session.type !== 'pdf' && session.type !== 'epub' && session.type !== 'audio')) return null;
        return {
            filePath: session.filePath,
            mime: documentMime(session.filePath),
        };
    }

    async getDocumentAssetFromRequest(requestUrl = '') {
        let url = null;
        try {
            url = new URL(requestUrl);
        } catch {
            return null;
        }
        if (url.protocol !== 'bookmanager-document:' || url.hostname !== 'session') return null;
        const pathParts = url.pathname.split('/').filter(Boolean);
        if (pathParts[1] !== 'asset') return null;
        const sessionId = decodeURIComponent(pathParts[0] || '');
        const entryName = decodeURIComponent(pathParts.slice(2).join('/') || '');
        const session = this.sessions.get(sessionId);
        const assetIsFont = isFontEntry(entryName);
        const assetIsAudio = isEpubAudioEntry(entryName);
        if (!session || session.type !== 'epub' || !entryName || (!isImageEntry(entryName) && !assetIsFont && !assetIsAudio)) return null;
        const cacheKey = `${sessionId}:${normalizeInnerPath(entryName)}`;
        const signature = assetIsAudio ? await archiveFileSignature(session.filePath) : null;
        const cached = assetIsAudio ? this.epubAudioAssetCache.get(cacheKey) : null;
        if (cached && archiveFileSignaturesMatch(cached.signature, signature)) {
            this.epubAudioAssetCache.delete(cacheKey);
            this.epubAudioAssetCache.set(cacheKey, cached);
            return cached.asset;
        }
        if (cached) this.epubAudioAssetCache.delete(cacheKey);
        const buffer = await extractArchiveEntry(session.filePath, entryName, '', {
            maxBytes: assetIsAudio ? MAX_EPUB_AUDIO_BYTES : assetIsFont ? 64 * 1024 * 1024 : 32 * 1024 * 1024,
            asyncInflate: !assetIsAudio,
        });
        const asset = {
            name: entryName,
            mime: assetIsAudio ? epubAudioMime(entryName) : assetIsFont ? fontMime(entryName) : imageMime(entryName),
            buffer,
        };
        if (assetIsAudio && buffer.length <= EPUB_AUDIO_CACHE_BYTES && this.sessions.has(sessionId)) {
            let cachedBytes = Array.from(this.epubAudioAssetCache.values()).reduce((sum, value) => sum + value.asset.buffer.length, 0);
            for (const [key, value] of this.epubAudioAssetCache) {
                if (cachedBytes + buffer.length <= EPUB_AUDIO_CACHE_BYTES) break;
                cachedBytes -= value.asset.buffer.length;
                this.epubAudioAssetCache.delete(key);
            }
            this.epubAudioAssetCache.set(cacheKey, { sessionId, signature, asset });
        }
        return asset;
    }

    async getComicPageDataFromRequest(requestUrl = '', options = {}) {
        let url = null;
        try {
            url = new URL(requestUrl);
        } catch {
            return null;
        }
        if (url.protocol !== 'bookmanager-comic:' || url.hostname !== 'session') return null;
        const pathParts = url.pathname.split('/').filter(Boolean);
        const sessionId = decodeURIComponent(pathParts[0] || '');
        const entryName = decodeURIComponent(pathParts[1] || '');
        if (!sessionId || !entryName) return null;
        const priority = url.searchParams.get('priority') === 'background' ? 1 : 0;
        const requestId = url.searchParams.get('requestId');
        if (!requestId) return this.getComicPageData(sessionId, entryName, { ...options, priority });
        if (requestId.length > 200) throw new Error('Invalid comic page request ID.');
        const group = this.comicRequestGroups.get(sessionId);
        if (!group || group.cancelled || group.cancelledRequestIds.has(requestId)) throw comicRequestAbortedError();
        let consumer = group.consumers.get(requestId);
        if (!consumer) {
            consumer = { controller: new AbortController(), count: 0 };
            group.consumers.set(requestId, consumer);
        }
        consumer.count += 1;
        const abort = () => consumer.controller.abort();
        options.signal?.addEventListener('abort', abort, { once: true });
        if (options.signal?.aborted) abort();
        try {
            return await this.getComicPageData(sessionId, entryName, { priority, signal: consumer.controller.signal });
        } finally {
            options.signal?.removeEventListener('abort', abort);
            consumer.count -= 1;
            if (consumer.count === 0 && group.consumers.get(requestId) === consumer) group.consumers.delete(requestId);
        }
    }

    async getText(sessionId, options = {}) {
        const session = this.get(sessionId);
        if (session.type !== 'text') throw new Error('This file is not a text document.');
        const buffer = await fsp.readFile(session.filePath);
        return {
            encoding: options.encoding || 'auto',
            text: decodeTextBuffer(buffer, options.encoding || 'auto'),
        };
    }

    async getEpubText(sessionId, options = {}) {
        const session = this.get(sessionId);
        if (session.type !== 'epub') throw new Error('This file is not an EPUB document.');
        throwIfViewerOperationAborted(options.signal);
        if (options.packed) {
            return new Promise((resolve, reject) => {
                const worker = new Worker(new URL('./viewerEpubWorker.js', import.meta.url), {
                    workerData: { id: session.id, filePath: session.filePath }, execArgv: [],
                });
                const abort = () => {
                    void worker.terminate();
                    reject(comicRequestAbortedError());
                };
                options.signal?.addEventListener('abort', abort, { once: true });
                worker.once('message', resolve);
                worker.once('error', reject);
                worker.once('exit', code => {
                    options.signal?.removeEventListener('abort', abort);
                    reject(new Error(`EPUB worker exited before returning a document (${code}).`));
                });
            });
        }
        return ViewerSessionManager.readEpubSession(session, options);
    }

    static async readEpubSession(session, options = {}) {
        const signatureBefore = await archiveFileSignature(session.filePath);
        const entries = await listArchiveEntries(session.filePath, '');
        const signatureAfter = await archiveFileSignature(session.filePath);
        const readOptions = {
            signal: options.signal,
            archiveSignature: archiveFileSignaturesMatch(signatureBefore, signatureAfter) ? signatureAfter : null,
            zipEntries: archiveFileSignaturesMatch(signatureBefore, signatureAfter)
                ? new Map(entries.filter(entry => entry.zipEntry).map(entry => [normalizeInnerPath(entry.name), entry.zipEntry]))
                : null,
        };
        throwIfViewerOperationAborted(options.signal);
        const containerEntry = findArchiveEntry(entries, 'META-INF/container.xml');
        let opfPath = '';
        let opfXml = '';
        if (containerEntry) {
            const containerBuffer = await extractArchiveEntry(session.filePath, containerEntry.name, '', {
                ...readOptions,
                maxBytes: 1024 * 1024,
                maxCompressedBytes: 1024 * 1024,
            });
            if (!containerBuffer) throw new Error('EPUB container is too large.');
            opfPath = decodeEpubEntities(
                containerBuffer.toString('utf8').match(/full-path\s*=\s*(["'])([\s\S]*?)\1/i)?.[2] || '',
            );
        }
        const opfEntry = findArchiveEntry(entries, opfPath)
            || entries.find(entry => !entry.isDir && /\.opf$/i.test(entry.name));
        if (opfEntry) {
            opfPath = opfEntry.name;
            const opfBuffer = await extractArchiveEntry(session.filePath, opfEntry.name, '', {
                ...readOptions,
                maxBytes: 4 * 1024 * 1024,
                maxCompressedBytes: 4 * 1024 * 1024,
            });
            if (!opfBuffer) throw new Error('EPUB package document is too large.');
            opfXml = opfBuffer.toString('utf8');
        }
        const metadata = parseEpubMetadata(opfXml);
        const manifest = parseEpubManifest(opfXml, opfPath);
        const spineEntryNames = parseEpubSpine(opfXml)
            .map(idref => manifest.get(idref)?.entryName)
            .filter(Boolean);
        const chapterEntryNames = spineEntryNames.length > 0
            ? spineEntryNames
            : entries
                .filter(entry => !entry.isDir && /\.(xhtml|html|htm)$/i.test(entry.name))
                .filter(entry => !/(^|\/)(nav|toc)\.(xhtml|html|htm)$/i.test(entry.name))
                .sort((left, right) => naturalCompare(left.name, right.name))
                .map(entry => entry.name);
        if (options.textOnly !== true && chapterEntryNames.length > MAX_EPUB_SPINE_DOCUMENTS) {
            throw new Error('EPUB exceeds the viewer limit of 10,000 chapter documents.');
        }
        const entriesByName = new Map(entries.map(entry => [entry.name, entry]));
        const chapterEntries = chapterEntryNames
            .map(name => entriesByName.get(name) || findArchiveEntry(entries, name))
            .filter(Boolean);
        if (options.textOnly === true) {
            const textEntries = chapterEntries.filter(entry => /\.(xhtml|html|htm)$/i.test(entry.name));
            const warnings = [];
            if (textEntries.length > 200) {
                warnings.push(`EPUB text extraction was limited to 200 of ${textEntries.length} chapters.`);
            }
            const chapters = [];
            for (const entry of textEntries.slice(0, 200)) {
                throwIfViewerOperationAborted(options.signal);
                if (entry.encrypted) {
                    return {
                        metadata,
                        chapters: [],
                        encrypted: true,
                        truncated: false,
                        warnings: ['EPUB spine content is encrypted.'],
                    };
                }
                if (
                    Number(entry.size) > MAX_EPUB_CHAPTER_BYTES
                    || Number(entry.zipEntry?.compressedSize || 0) > MAX_EPUB_CHAPTER_BYTES
                ) {
                    warnings.push(`Skipped oversized EPUB chapter: ${entry.name}`);
                    continue;
                }
                const buffer = entry.zipEntry
                    ? await readZipEntryFromFile(session.filePath, entry.zipEntry, {
                        maxBytes: MAX_EPUB_CHAPTER_BYTES,
                        maxCompressedBytes: MAX_EPUB_CHAPTER_BYTES,
                    })
                    : await extractArchiveEntry(session.filePath, entry.name, '', {
                        maxBytes: MAX_EPUB_CHAPTER_BYTES,
                    });
                if (!buffer) {
                    throw new Error(`EPUB chapter could not be read safely: ${entry.name}`);
                }
                const html = buffer.toString('utf8');
                const text = stripHtmlToText(epubBodyHtmlFromDocument(html));
                if (!text) continue;
                const chapter = {
                    name: entry.name,
                    text,
                };
                if (typeof options.onChapterText === 'function') {
                    await options.onChapterText(chapter);
                } else {
                    chapters.push(chapter);
                }
                if (options.shouldStop?.()) break;
            }
            throwIfViewerOperationAborted(options.signal);
            return {
                metadata,
                chapters,
                encrypted: false,
                truncated: warnings.length > 0,
                warnings,
            };
        }
        // Short books retain the previous per-chapter allowance.
        const isLongEpub = chapterEntries.length > 200;
        if (isLongEpub && chapterEntries.reduce((total, entry) => total + entry.zipEntry.uncompressedSize, 0) > MAX_EPUB_LONG_SPINE_BYTES) {
            throw new Error('EPUB chapter data exceeds the viewer limit of 256 MiB.');
        }
        const manifestItems = Array.from(manifest.values());
        const navItem = manifestItems.find(item => String(item.properties || '').split(/\s+/).includes('nav'))
            || manifestItems.find(item => /(^|\/)(nav|toc)\.(xhtml|html|htm)$/i.test(item.entryName || ''));
        const ncxItem = manifestItems.find(item => /application\/x-dtbncx\+xml/i.test(item['media-type'] || ''))
            || manifestItems.find(item => /\.ncx$/i.test(item.entryName || ''));
        const tocTitleByEntryName = new Map();
        const tocEntries = [];
        const appendTocEntries = entriesToAppend => {
            const seen = new Set(tocEntries.map(entry => `${normalizeInnerPath(entry.entryName).toLowerCase()}#${entry.anchor || ''}`));
            for (const entry of entriesToAppend) {
                const key = `${normalizeInnerPath(entry.entryName).toLowerCase()}#${entry.anchor || ''}`;
                if (!key || seen.has(key)) continue;
                seen.add(key);
                tocEntries.push(entry);
            }
        };
        if (navItem?.entryName) {
            const navEntry = findArchiveEntry(entries, navItem.entryName);
            if (navEntry) {
                const navBuffer = await extractArchiveEntry(session.filePath, navEntry.name, '', {
                    ...readOptions,
                    maxBytes: 2 * 1024 * 1024,
                });
                appendTocEntries(parseEpubNavEntries(navBuffer.toString('utf8'), navEntry.name));
                for (const [entryName, title] of parseEpubNavTitles(navBuffer.toString('utf8'), navEntry.name)) {
                    tocTitleByEntryName.set(entryName, title);
                }
            }
        }
        if (ncxItem?.entryName) {
            const ncxEntry = findArchiveEntry(entries, ncxItem.entryName);
            if (ncxEntry) {
                const ncxBuffer = await extractArchiveEntry(session.filePath, ncxEntry.name, '', {
                    ...readOptions,
                    maxBytes: 2 * 1024 * 1024,
                });
                appendTocEntries(parseEpubNcxEntries(ncxBuffer.toString('utf8'), ncxEntry.name));
                for (const [entryName, title] of parseEpubNcxTitles(ncxBuffer.toString('utf8'), ncxEntry.name)) {
                    if (!tocTitleByEntryName.has(entryName)) tocTitleByEntryName.set(entryName, title);
                }
            }
        }
        const results = [];
        const referencedImageNames = new Set();
        const stylesheetCache = new Map();
        const stylesheetTexts = new Set();
        const fontFaceMap = new Map();
        const originalResourceUrls = Object.fromEntries(entries
            .filter(entry => !entry.isDir && (isImageEntry(entry.name) || isFontEntry(entry.name) || isEpubAudioEntry(entry.name)))
            .map(entry => [normalizeInnerPath(entry.name), epubAssetProtocolUrl(session, entry.name)]));
        const mediaOverlayTracks = await readEpubMediaOverlayTracks(manifest, entries, session, readOptions);
        const spinePropertiesByEntryName = new Map(xmlStartTags(opfXml, 'itemref')
            .map(tagAttributes)
            .map(attrs => [normalizeInnerPath(manifest.get(attrs.idref)?.entryName || '').toLowerCase(), attrs.properties || '']));
        const imageDimensionByEntryName = await readEpubImageDimensionMap(session.filePath, entries, readOptions);
        addUniqueEpubFontFaces(fontFaceMap, await readEpubFontFacesFromStylesheets(session, session.filePath, entries, readOptions));
        for (const entry of chapterEntries) {
            const buffer = await extractArchiveEntry(session.filePath, entry.name, '', {
                ...readOptions,
                maxBytes: MAX_EPUB_CHAPTER_BYTES,
                maxCompressedBytes: isLongEpub ? MAX_EPUB_CHAPTER_BYTES + 1024 * 1024 : undefined,
            });
            if (isLongEpub && buffer.length !== entry.zipEntry.uncompressedSize) {
                throw new Error(`EPUB chapter size differs from the ZIP directory: ${entry.name}`);
            }
            const inlineAudio = prepareEpubInlineAudio(buffer.toString('utf8'), entry.name,
                (base, href) => resolveEpubAudioSource(base, href, entries, session));
            const html = inlineAudio.html;
            const audioTracks = [...inlineAudio.tracks, ...(mediaOverlayTracks.get(normalizeInnerPath(entry.name).toLowerCase()) || [])];
            addUniqueEpubFontFaces(
                fontFaceMap,
                extractEpubFontFacesFromCss(extractEpubInlineCss(html), entry.name, entries, session),
            );
            const css = await readEpubCssRulesForHtml(html, entry.name, session.filePath, entries, stylesheetCache, readOptions);
            if (css.stylesheet) stylesheetTexts.add(css.stylesheet);
            const { blocks, imageEntryNames } = epubReaderBlocksFromHtml(inlineAudio.optimizedHtml, entry.name, session, entries, css.rules, imageDimensionByEntryName);
            for (const block of blocks) {
                const edits = collectEpubTtsEdits(block.nodes);
                if (edits.length) block.ttsEdits = edits;
            }
            for (const track of audioTracks) {
                const anchors = track.triggerAnchors?.length ? track.triggerAnchors : track.anchor ? [track.anchor] : [];
                const targetBlocks = anchors.length > 0
                    ? blocks.filter(item => anchors.some(anchor => item.anchors?.includes(anchor)))
                    : blocks.slice(0, 1);
                for (const block of targetBlocks) {
                    block.hasAudio = true;
                    block.audioTracks = Array.from(new Set([...(block.audioTracks || []), track.id]));
                    if (track.kind === 'overlay' && block.text) track.text = block.text;
                }
            }
            if (blocks.length < 1 && audioTracks.length > 0) {
                blocks.push({ type: 'html', text: '', nodes: [], hasAudio: true, audioTracks: audioTracks.map(track => track.id), anchors: audioTracks.map(track => track.anchor).filter(Boolean) });
            }
            for (const imageEntryName of imageEntryNames) {
                referencedImageNames.add(normalizeInnerPath(imageEntryName).toLowerCase());
            }
            const text = blocks
                .filter(block => block.type === 'text' || block.type === 'html')
                .map(block => block.text)
                .join('\n\n')
                .trim();
            const originalOnly = !text && !blocks.some(block => block.type === 'image' || block.hasImage || block.hasAudio);
            const tocTitle = tocTitleByEntryName.get(normalizeInnerPath(entry.name).toLowerCase());
            results.push({
                name: entry.name,
                title: tocTitle || parseHtmlTitle(html) || path.posix.basename(entry.name),
                text,
                blocks,
                ...(audioTracks.length > 0 ? { audioTracks } : {}),
                ...(originalOnly ? { originalOnly: true } : {}),
                original: {
                    html,
                    stylesheet: await readOriginalEpubCssForHtml(html, entry.name, session, entries, stylesheetCache, readOptions),
                    resourceUrls: originalResourceUrls,
                    layout: epubOriginalLayout(opfXml, spinePropertiesByEntryName.get(normalizeInnerPath(entry.name).toLowerCase())),
                    viewport: epubOriginalViewport(html, opfXml),
                },
            });
        }
        const coverMetaId = findEpubCoverMetaId(opfXml);
        const coverItem = (coverMetaId && manifest.get(coverMetaId)) || findEpubCoverManifestItem(manifest);
        const coverEntry = coverItem?.entryName ? findArchiveEntry(entries, coverItem.entryName) : null;
        repairEpubFilenameOnlyCoverPage(results, coverEntry, entries, session, imageDimensionByEntryName);
        const normalizedCoverEntryName = coverEntry ? normalizeInnerPath(coverEntry.name).toLowerCase() : '';
        const coverAlreadyInResults = normalizedCoverEntryName && results.some(chapter => (
            (chapter.blocks || []).some(block => normalizeInnerPath(block.name || '').toLowerCase() === normalizedCoverEntryName)
        ));
        if (coverEntry && isImageEntry(coverEntry.name) && !coverAlreadyInResults && !referencedImageNames.has(normalizedCoverEntryName)) {
            const coverDimensions = imageDimensionByEntryName.get(normalizeInnerPath(coverEntry.name).toLowerCase());
            results.unshift({
                name: coverEntry.name,
                title: '표지',
                text: '',
                blocks: [epubImageBlockFromEntry(session, coverEntry, coverDimensions)],
                original: {
                    html: `<html><head></head><body style="margin:0"><img src="${epubAssetProtocolUrl(session, coverEntry.name)}" style="display:block;width:100%;height:100%;object-fit:contain" /></body></html>`,
                    stylesheet: '',
                    resourceUrls: originalResourceUrls,
                    layout: 'pre-paginated',
                    viewport: coverDimensions?.width > 0 && coverDimensions?.height > 0 ? coverDimensions : null,
                },
            });
        }
        const normalizedChapters = results.map((chapter, index) => ({
            ...chapter,
            chapterIndex: index,
        }));
        const chapterIndexByEntryName = new Map(normalizedChapters
            .map((chapter, index) => [normalizeInnerPath(chapter.name).toLowerCase(), index]));
        const toc = tocEntries
            .map((entry, index) => ({
                id: `epub-toc-${index}`,
                title: entry.title,
                entryName: entry.entryName,
                anchor: entry.anchor || '',
                chapterIndex: chapterIndexByEntryName.get(normalizeInnerPath(entry.entryName).toLowerCase()),
            }))
            .filter(entry => Number.isInteger(entry.chapterIndex));
        const fonts = Array.from(fontFaceMap.values());
        const fontStylesheet = epubFontFaceStylesheet(fonts);
        throwIfViewerOperationAborted(options.signal);
        return {
            metadata,
            fonts,
            stylesheet: [fontStylesheet, ...Array.from(stylesheetTexts)].filter(Boolean).join('\n'),
            toc: toc.length > 0
                ? toc
                : normalizedChapters.map((chapter, index) => ({
                    id: `epub-chapter-${index}`,
                    title: chapter.title || chapter.name || `Page ${index + 1}`,
                    entryName: chapter.name,
                    anchor: '',
                    chapterIndex: index,
                })),
            chapters: normalizedChapters,
        };
    }
}
