import fs from 'fs';
import path from 'path';
import crypto from 'crypto';
import { execFile } from 'child_process';
import { promisify } from 'util';
import { LibraryDB } from '../database/library_db.js';
import { shouldSkipScanDirectoryEntry } from '../scanExclusions.js';
import { readDirectoryTotals } from '../folderDirectorySize.js';
import { SCAN_TARGET_EXTENSIONS } from '../scanTargets.js';
import {
  listZipEntriesFromFile,
  readZipEntryFromFile,
} from '../core/zipArchive.js';
import { translate } from '../../src/utils/i18n.js';
import { normalizeMetadataFormat } from '../metadataFormat.js';
import { COMICINFO_CACHE_VERSION } from '../comicInfoXml.js';
import { readComicMetadata } from '../comicMetadataXml.js';
import { resolveBookType } from '../../src/metadata/metadataTypes.js';
import { isBrokenPipeError } from '../utils/consolePipeGuard.js';
import { isAudioPath, readAudioMetadata } from '../audioMetadata.js';
import { isTextMetadataPath, resolveTextMetadata } from '../textMetadataStore.js';
import {
  analyzePdfDocument,
  pdfMetadataToArchiveMetadata,
} from '../pdfMetadata.js';

const DEFAULT_TARGET_EXTS = SCAN_TARGET_EXTENSIONS;
const IMAGE_EXTS = ['.jpg', '.jpeg', '.png', '.webp', '.bmp', '.gif'];
const MAX_INLINE_COVER_BYTES = 12 * 1024 * 1024;
const PDF_THUMBNAIL_CACHE_PREFIX = 'pdf-first-page-v2-';
const QUICK_FILE_BATCH_SIZE = 500;
const QUICK_FILE_BATCH_INTERVAL_MS = 250;
const QUICK_SCAN_IO_CONCURRENCY = 4;
const DUPLICATE_COMPARE_BATCH_SIZE = 2048;
const FOLDER_PREVIEW_MAX_DEPTH = 3;
const KO_NUMERIC_COLLATOR = new Intl.Collator('ko', { numeric: true });
const execFileAsync = promisify(execFile);
let folderScanStdoutBroken = false;
let folderUtilsPromise = null;

function safeFolderScanLog(message) {
  if (folderScanStdoutBroken) return;
  try {
    console.log(message);
  } catch (error) {
    if (!isBrokenPipeError(error)) throw error;
    folderScanStdoutBroken = true;
  }
}

function taskText(lang, key, values) {
  return translate(key, lang || 'ko', values);
}

function createTaskCancelledError(lang) {
  const error = new Error(taskText(lang, 'msg_cancelled'));
  error.code = 'TASK_CANCELLED';
  return error;
}

function throwIfTaskCancelled(options) {
  if (typeof options?.shouldCancel === 'function' && options.shouldCancel()) {
    throw createTaskCancelledError(options.lang);
  }
}

async function getFolderUtils() {
  if (!folderUtilsPromise) {
    const folderUtilsUrl = new URL('../../src/utils/folderUtils.js', import.meta.url);
    folderUtilsPromise = import(folderUtilsUrl);
  }
  return folderUtilsPromise;
}

async function extractFilenameMetadata(name) {
  try {
    const { extractCoreTitle, extractVolNumbers } = await getFolderUtils();
    const normalizedName = String(name || '').normalize('NFC');
    const stem = path.parse(normalizedName).name;
    const series = extractCoreTitle(stem);
    const vols = extractVolNumbers(stem, series);
    const volume = vols.length > 0 ? (vols.length === 1 ? String(vols[0]) : `${vols[0]}~${vols[vols.length - 1]}`) : '';
    return { series, volume, sorted_volume: vols[0] || null, nums: vols };
  } catch (err) {
    console.warn('Failed to extract filename metadata:', err);
    return { series: path.parse(name).name, volume: '', sorted_volume: null, nums: [] };
  }
}

function decodeXmlEntities(value = '') {
  return value
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&amp;/g, '&')
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'");
}

function normalizeXmlText(value = '') {
  return decodeXmlEntities(String(value || ''))
    .replace(/<br\s*\/?>/gi, '\n')
    .replace(/<\/p\s*>/gi, '\n')
    .replace(/<[^>]+>/g, ' ')
    .replace(/[ \t\f\v]+/g, ' ')
    .replace(/\s*\n\s*/g, '\n')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
}

function normalizeMetadataText(value = '') {
  return String(value ?? '').replace(/\s+/g, ' ').trim();
}

function escapeRegExp(value = '') {
  return String(value).replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function normalizeArchivePath(value = '') {
  return path.posix.normalize(String(value || '').replace(/\\/g, '/').replace(/^\/+/, ''));
}

function compareComicPageNames(left, right) {
    const leftName = String(left || '').replace(/\\/g, '/').replace(/^\/+/, '').normalize('NFC');
    const rightName = String(right || '').replace(/\\/g, '/').replace(/^\/+/, '').normalize('NFC');
    const leftHasFirstPagePrefix = path.posix.basename(leftName).startsWith('!');
    const rightHasFirstPagePrefix = path.posix.basename(rightName).startsWith('!');

    if (leftHasFirstPagePrefix !== rightHasFirstPagePrefix) {
        return leftHasFirstPagePrefix ? -1 : 1;
    }
    return leftName.localeCompare(rightName, 'ko', { numeric: true, sensitivity: 'base' });
}

function decodeUriPath(value = '') {
  try {
    return decodeURIComponent(value);
  } catch {
    return value;
  }
}

function parseXmlAttributes(tag = '') {
  const attrs = {};
  const attrPattern = /([\w:-]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/g;
  for (const match of tag.matchAll(attrPattern)) {
    attrs[match[1].toLowerCase()] = decodeXmlEntities(match[2] ?? match[3] ?? '');
  }
  return attrs;
}

function xmlNamePattern(tagName = '', options = {}) {
  if (options.allowNamespaceAlias) {
    const localName = String(tagName || '').split(':').pop();
    return `(?:[\\w.-]+:)?${escapeRegExp(localName)}`;
  }
  const escaped = escapeRegExp(tagName);
  if (options.allowPrefix && !String(tagName).includes(':')) {
    return `(?:[\\w.-]+:)?${escaped}`;
  }
  return escaped;
}

function xmlElementMatches(xml = '', tagName = '', options = {}) {
  const namePattern = xmlNamePattern(tagName, options);
  const pattern = new RegExp(`<(${namePattern})\\b([^>]*?)(?<!\\/)>([\\s\\S]*?)<\\/\\1>`, 'gi');
  return [...String(xml || '').matchAll(pattern)].map(match => ({
    tag: match[0],
    tagName: match[1],
    attrs: parseXmlAttributes(`<${match[1]}${match[2]}>`),
    rawValue: match[3],
    value: normalizeXmlText(match[3]),
  }));
}

function xmlSelfClosingElements(xml = '', tagName = '', options = {}) {
  const namePattern = xmlNamePattern(tagName, options);
  const pattern = new RegExp(`<(${namePattern})\\b([^>]*)\\/\\s*>`, 'gi');
  return [...String(xml || '').matchAll(pattern)].map(match => ({
    tag: match[0],
    tagName: match[1],
    attrs: parseXmlAttributes(match[0]),
    rawValue: '',
    value: '',
  }));
}

function xmlStartTags(xml = '', tagName = '', options = {}) {
  const namePattern = xmlNamePattern(tagName, options);
  const pattern = new RegExp(`<(${namePattern})\\b[^>]*\\/?>`, 'gi');
  return [...String(xml || '').matchAll(pattern)].map(match => ({
    tag: match[0],
    tagName: match[1],
    attrs: parseXmlAttributes(match[0]),
  }));
}

function xmlElements(xml = '', tagName = '') {
  return xmlElementMatches(xml, tagName, {
    allowPrefix: true,
    allowNamespaceAlias: true,
  });
}

function attrByLocalName(attrs = {}, localName = '') {
  const normalizedLocalName = String(localName || '').toLowerCase();
  for (const [key, value] of Object.entries(attrs || {})) {
    const normalizedKey = String(key || '').toLowerCase();
    if (normalizedKey === normalizedLocalName || normalizedKey.endsWith(`:${normalizedLocalName}`)) {
      return value;
    }
  }
  return '';
}

function firstXmlValue(xml = '', tagNames = []) {
  for (const tagName of tagNames) {
    const value = xmlElements(xml, tagName)[0]?.value || '';
    if (value) return value;
  }
  return '';
}

function allXmlValues(xml = '', tagNames = []) {
  return tagNames.flatMap(tagName => xmlElements(xml, tagName).map(element => element.value)).filter(Boolean);
}

function uniqueValues(values = []) {
  const seen = new Set();
  const result = [];
  for (const value of values) {
    const normalized = normalizeMetadataText(value);
    const key = normalized.toLowerCase();
    if (!normalized || seen.has(key)) continue;
    seen.add(key);
    result.push(normalized);
  }
  return result;
}

function findArchiveEntry(entries = [], entryPath = '') {
  const normalized = normalizeArchivePath(entryPath).toLowerCase();
  return entries.find(entry => normalizeArchivePath(entry.name).toLowerCase() === normalized) || null;
}

function resolveEpubHref(opfPath = '', href = '') {
  const cleanHref = decodeUriPath(decodeXmlEntities(String(href || '').split('#')[0]));
  if (!cleanHref) return '';
  return normalizeArchivePath(path.posix.join(path.posix.dirname(normalizeArchivePath(opfPath)), cleanHref));
}

function findEpubCoverEntry(entries = [], opfPath = '', opfXml = '') {
  const manifestItems = xmlStartTags(opfXml, 'item', { allowPrefix: true }).map(element => element.attrs);
  const coverMeta = xmlStartTags(opfXml, 'meta', { allowPrefix: true })
    .map(element => element.attrs)
    .find(attrs => String(attrs.name || '').toLowerCase() === 'cover' && attrs.content);
  const coverId = coverMeta?.content || '';
  const coverItem = manifestItems.find(item => coverId && item.id === coverId)
    || manifestItems.find(item => String(item.properties || '').split(/\s+/).includes('cover-image'))
    || manifestItems.find(item => /^cover(?:[-_]?image)?$/i.test(item.id || ''))
    || manifestItems.find(item => /(^|[/_-])cover[^/]*\.(jpe?g|png|webp|gif|bmp)$/i.test(item.href || ''));

  if (coverItem?.href) {
    const coverPath = resolveEpubHref(opfPath, coverItem.href);
    const coverEntry = findArchiveEntry(entries, coverPath);
    if (coverEntry && IMAGE_EXTS.includes(path.extname(coverEntry.name).toLowerCase())) return coverEntry;
  }

  return entries
    .filter(entry => IMAGE_EXTS.includes(path.extname(entry.name).toLowerCase()) && !entry.isDirectory)
    .sort((a, b) => {
      const aCover = /(^|[/_-])cover[^/]*\./i.test(a.name) ? 0 : 1;
      const bCover = /(^|[/_-])cover[^/]*\./i.test(b.name) ? 0 : 1;
      return aCover - bCover || a.name.localeCompare(b.name, 'ko', { numeric: true });
    })[0] || null;
}

function readXmlTag(xml, tag) {
  const match = xml.match(new RegExp(`<${tag}[^>]*>([\\s\\S]*?)<\\/${tag}>`, 'i'));
  return match ? normalizeXmlText(match[1]) : '';
}

function metadataInnerXml(opfXml = '') {
  return xmlElementMatches(opfXml, 'metadata', { allowPrefix: true })[0]?.rawValue || '';
}

function packageAttributes(opfXml = '') {
  const tag = xmlStartTags(opfXml, 'package', { allowPrefix: true })[0]?.tag || '';
  return parseXmlAttributes(tag);
}

function epubMetaElements(metadataXml = '') {
  const paired = xmlElementMatches(metadataXml, 'meta', { allowPrefix: true, allowNamespaceAlias: true }).map(element => ({
    ...element,
    key: String(element.attrs.name || element.attrs.property || '').toLowerCase(),
    value: normalizeMetadataText(element.attrs.content || element.value || ''),
  }));
  const selfClosing = xmlSelfClosingElements(metadataXml, 'meta', { allowPrefix: true, allowNamespaceAlias: true }).map(element => {
    const attrs = element.attrs;
    return {
      tag: element.tag,
      tagName: element.tagName,
      attrs,
      rawValue: '',
      key: String(attrs.name || attrs.property || '').toLowerCase(),
      value: normalizeMetadataText(attrs.content || ''),
    };
  });
  return [...paired, ...selfClosing];
}

function epubMetaValue(metadataXml = '', keys = []) {
  const normalizedKeys = new Set(keys.map(key => String(key || '').toLowerCase()));
  return epubMetaElements(metadataXml).find(element => normalizedKeys.has(element.key))?.value || '';
}

function normalizeEpubSeriesNumber(value = '') {
  const text = normalizeMetadataText(value);
  if (!text) return '';
  const match = text.match(/^([+-]?)(?:(\d+)(?:\.(\d+))?|\.(\d+))$/);
  if (!match) return text;
  const sign = match[1] === '-' ? '-' : '';
  const integer = String(Number.parseInt(match[2] || '0', 10));
  const decimal = String(match[3] || match[4] || '').replace(/0+$/, '');
  return `${sign}${integer}${decimal ? `.${decimal}` : ''}`;
}

function parseEpubDate(value = '') {
  const match = String(value || '').match(/^(\d{4})(?:-(\d{1,2})(?:-(\d{1,2}))?)?/);
  if (!match) return {};
  return {
    Year: match[1] || '',
    Month: match[2] || '',
    Day: match[3] || '',
  };
}

function buildEpubPublishDate(metadata = {}) {
  const year = String(metadata.Year || '').trim();
  if (!year) return '';
  const parts = [year.padStart(4, '0')];
  const month = String(metadata.Month || '').trim();
  if (month) parts.push(month.padStart(2, '0'));
  const day = String(metadata.Day || '').trim();
  if (day) parts.push(day.padStart(2, '0'));
  return parts.join('-');
}

function normalizeIsbn(value = '') {
  return String(value || '').replace(/^urn:isbn:/i, '').replace(/^isbn:/i, '').trim();
}

function looksLikeIsbn(value = '') {
  const normalized = normalizeIsbn(value).replace(/[-\s]/g, '');
  return /^(?:\d{9}[\dXx]|\d{13})$/.test(normalized);
}

function epubIdentifierMetadata(metadataXml = '', uniqueIdentifierId = '') {
  const identifiers = xmlElements(metadataXml, 'identifier');
  const preferred = identifiers.find(element => element.attrs.id === uniqueIdentifierId)
    || identifiers[0]
    || null;
  const isbnElement = identifiers.find(element => {
    const scheme = String(attrByLocalName(element.attrs, 'scheme') || '').toLowerCase();
    return scheme === 'isbn' || looksLikeIsbn(element.value);
  }) || preferred;
  return {
    identifier: preferred?.value || '',
    isbn: isbnElement ? normalizeIsbn(isbnElement.value) : '',
  };
}

function elementRole(element = {}, roleMap = new Map()) {
  const id = element.attrs?.id || '';
  return normalizeMetadataText(
    attrByLocalName(element.attrs, 'role')
      || (id ? roleMap.get(id) : '')
      || '',
  ).toLowerCase();
}

function epubRoleMap(metadataXml = '') {
  const roles = new Map();
  for (const element of xmlElementMatches(metadataXml, 'meta', { allowPrefix: true, allowNamespaceAlias: true })) {
    const property = String(element.attrs.property || '').toLowerCase();
    const refines = String(element.attrs.refines || '').replace(/^#/, '');
    if (property === 'role' && refines && element.value) {
      roles.set(refines, element.value);
    }
  }
  return roles;
}

function epubSeriesMetadata(metadataXml = '') {
  const metaElements = xmlElementMatches(metadataXml, 'meta', { allowPrefix: true, allowNamespaceAlias: true });
  const collections = metaElements
    .filter(element => String(element.attrs.property || '').toLowerCase() === 'belongs-to-collection');
  const refinements = metaElements
    .filter(element => element.attrs.refines)
    .map(element => ({
      id: String(element.attrs.refines || '').replace(/^#/, ''),
      property: String(element.attrs.property || '').toLowerCase(),
      value: element.value,
    }));

  const collection = collections.find(element => {
    const id = element.attrs.id || '';
    return refinements.some(refinement => refinement.id === id && refinement.property === 'collection-type' && refinement.value === 'series');
  }) || collections[0];
  if (!collection) return {};

  const id = collection.attrs.id || '';
  const groupPosition = refinements.find(refinement => refinement.id === id && refinement.property === 'group-position')?.value || '';
  return {
    Series: collection.value || '',
    Volume: normalizeEpubSeriesNumber(groupPosition),
  };
}

function parseEpubOpfMetadata(opfXml = '') {
  const metadataXml = metadataInnerXml(opfXml);
  if (!metadataXml) return {};

  const packageAttrs = packageAttributes(opfXml);
  const identifier = epubIdentifierMetadata(metadataXml, packageAttrs['unique-identifier'] || '');
  const roleMap = epubRoleMap(metadataXml);
  const creatorElements = xmlElements(metadataXml, 'creator');
  const writers = creatorElements
    .filter(element => !['trl', 'translator'].includes(elementRole(element, roleMap)))
    .map(element => element.value);
  const subjects = uniqueValues(allXmlValues(metadataXml, ['subject']));
  const publishDate = parseEpubDate(firstXmlValue(metadataXml, ['date']));
  const seriesMetadata = epubSeriesMetadata(metadataXml);
  const fallbackSeries = epubMetaValue(metadataXml, ['calibre:series', 'series']);
  const fallbackSeriesNumber = epubMetaValue(metadataXml, ['calibre:series_index', 'series_index', 'series-index', 'group-position']);

  const metadata = {
    Series: seriesMetadata.Series || fallbackSeries,
    Volume: normalizeEpubSeriesNumber(seriesMetadata.Volume || fallbackSeriesNumber),
    Title: firstXmlValue(metadataXml, ['title']),
    Writer: uniqueValues(writers).join(', '),
    Publisher: firstXmlValue(metadataXml, ['publisher']),
    Summary: firstXmlValue(metadataXml, ['description']),
    Genre: subjects[0] || '',
    Tags: subjects.slice(1).join(', '),
    ISBN: identifier.isbn,
    LanguageISO: firstXmlValue(metadataXml, ['language']),
    CommunityRating: epubMetaValue(metadataXml, ['schema:ratingValue', 'calibre:rating', 'rating', 'communityrating', 'community-rating']),
    Format: 'Novel',
    ...publishDate,
  };
  return Object.fromEntries(
    Object.entries(metadata).filter(([, value]) => String(value || '').trim() !== ''),
  );
}

function parseComicInfo(metadata) {
    if (!metadata) return {};
    const value = field => String(metadata[field] ?? '');
    return {
        title: value('Title'),
        series: value('Series'),
        volume: value('Volume'),
        chapter: value('Number'),
        writer: value('Writer'),
        penciller: value('Penciller'),
        inker: value('Inker'),
        colorist: value('Colorist'),
        letterer: value('Letterer'),
        cover_artist: value('CoverArtist'),
        editor: value('Editor'),
        publisher: value('Publisher'),
        imprint: value('Imprint'),
        genre: value('Genre'),
        page_count: value('PageCount'),
        total_volume: value('Count'),
        format: value('Format'),
        description: value('Summary'),
        series_group: value('SeriesGroup'),
        tags: value('Tags'),
        characters: value('Characters'),
        teams: value('Teams'),
        locations: value('Locations'),
        story_arc: value('StoryArc'),
        notes: value('Notes'),
        link: value('Web'),
        isbn: value('GTIN'),
        language: value('LanguageISO'),
        manga: value('Manga'),
        age_rating: value('AgeRating'),
        rating: value('CommunityRating'),
        date: ['Year', 'Month', 'Day'].map(value).filter(Boolean).join('-'),
    };
}

function getImageResolution(buffer, filename) {
  const ext = path.extname(filename).toLowerCase();
  try {
    if (ext === '.png' && buffer.length >= 24 && buffer.toString('ascii', 1, 4) === 'PNG') {
      return `${buffer.readUInt32BE(16)}x${buffer.readUInt32BE(20)}`;
    }
    if ((ext === '.jpg' || ext === '.jpeg') && buffer[0] === 0xff && buffer[1] === 0xd8) {
      let offset = 2;
      while (offset + 9 < buffer.length) {
        if (buffer[offset] !== 0xff) break;
        const marker = buffer[offset + 1];
        const length = buffer.readUInt16BE(offset + 2);
        if (marker >= 0xc0 && marker <= 0xc3) {
          return `${buffer.readUInt16BE(offset + 7)}x${buffer.readUInt16BE(offset + 5)}`;
        }
        offset += 2 + length;
      }
    }
    if (ext === '.webp' && buffer.length >= 30 && buffer.toString('ascii', 0, 4) === 'RIFF') {
      const chunk = buffer.toString('ascii', 12, 16);
      if (chunk === 'VP8X') {
        const width = 1 + buffer.readUIntLE(24, 3);
        const height = 1 + buffer.readUIntLE(27, 3);
        return `${width}x${height}`;
      }
    }
  } catch {
    return '';
  }
  return '';
}

async function saveThumbnail(imageBuffer, imageName, filePath, mtime, thumbnailDir, thumbnailEncoder, imageTransform = null) {
  if (!imageBuffer || !thumbnailDir) return '';
  const cachePrefix = path.extname(filePath).toLowerCase() === '.pdf' ? PDF_THUMBNAIL_CACHE_PREFIX : '';
  const encoded = typeof thumbnailEncoder === 'function'
    ? await thumbnailEncoder(imageBuffer, { imageName, filePath, mtime, thumbnailDir, imageTransform })
    : null;
  const outputBuffer = encoded?.buffer || imageBuffer;
  const hash = crypto.createHash('md5')
    .update(`${path.normalize(filePath)}_${mtime}`)
    .digest('hex');
  const extension = encoded?.extension || (IMAGE_EXTS.includes(path.extname(imageName).toLowerCase())
    ? path.extname(imageName).toLowerCase()
    : '.jpg');
  const thumbnailPath = path.join(thumbnailDir, `${cachePrefix}${hash}${extension}`);
  await fs.promises.mkdir(thumbnailDir, { recursive: true });
  await fs.promises.writeFile(thumbnailPath, outputBuffer);
  return thumbnailPath;
}

async function extractWith7Zip(filePath, sevenZExe, options = {}) {
  if (!sevenZExe) return {};
  const { stdout } = await execFileAsync(sevenZExe, ['l', '-slt', filePath], {
    encoding: 'utf8',
    maxBuffer: 20 * 1024 * 1024,
    windowsHide: true,
  });
    const entries = String(stdout || '')
        .split(/\r?\n\s*\r?\n/)
        .map(block => ({
            name: block.match(/^Path = (.+)$/m)?.[1].trim() || '',
            isDirectory: /^Folder = \+/m.test(block) || /^Attributes = .*D/m.test(block),
        }))
        .filter(entry => entry.name);
  const imageName = entries
    .filter(entry => !entry.isDirectory && IMAGE_EXTS.includes(path.extname(entry.name).toLowerCase()))
    .map(entry => entry.name)
    .sort(compareComicPageNames)[0];
  const result = { comicinfo_version: COMICINFO_CACHE_VERSION };

    const comicMetadata = await readComicMetadata(entries, async entry => {
        const extracted = await execFileAsync(sevenZExe, ['e', '-so', '-spd', '-ssc', '--', filePath, entry.name], {
            encoding: 'buffer',
            maxBuffer: MAX_INLINE_COVER_BYTES,
            windowsHide: true,
        });
        return extracted.stdout;
    });
    if (comicMetadata) {
        result.has_metadata = true;
        Object.assign(result, parseComicInfo(comicMetadata.metadata));
    }
  if (!options.skipCoverExtraction && imageName) {
    const extracted = await execFileAsync(sevenZExe, ['e', '-so', filePath, imageName], {
      encoding: 'buffer',
      maxBuffer: MAX_INLINE_COVER_BYTES,
      windowsHide: true,
    });
    result.imageBuffer = extracted.stdout;
    result.imageName = imageName;
    result.resolution = getImageResolution(extracted.stdout, imageName);
  }
  return result;
}

async function extractEpubMetadata(filePath, options = {}) {
  const entries = await listZipEntriesFromFile(filePath);
  const containerEntry = findArchiveEntry(entries, 'META-INF/container.xml');
  const result = {};
  let opfPath = '';
  let opfXml = '';

  if (containerEntry) {
    const containerBuffer = await readZipEntryFromFile(filePath, containerEntry, {
      maxBytes: MAX_INLINE_COVER_BYTES,
      maxCompressedBytes: MAX_INLINE_COVER_BYTES,
    });
    const containerXml = containerBuffer ? containerBuffer.toString('utf8') : '';
    const rootfileTag = String(containerXml || '').match(/<rootfile\b[^>]*>/i)?.[0] || '';
    const rootfileAttrs = parseXmlAttributes(rootfileTag);
    opfPath = normalizeArchivePath(rootfileAttrs['full-path'] || '');
  }

  const opfEntry = opfPath ? findArchiveEntry(entries, opfPath) : null;
  if (opfEntry) {
    const opfBuffer = await readZipEntryFromFile(filePath, opfEntry, {
      maxBytes: MAX_INLINE_COVER_BYTES,
      maxCompressedBytes: MAX_INLINE_COVER_BYTES,
    });
    opfXml = opfBuffer ? opfBuffer.toString('utf8') : '';
    const metadata = parseEpubOpfMetadata(opfXml);
    result.has_metadata = true;
    result.book_type = 'book';
    result.title = metadata.Title || readXmlTag(opfXml, 'dc:title') || readXmlTag(opfXml, 'title');
    result.series = metadata.Series || '';
    result.volume = metadata.Volume || '';
    result.writer = metadata.Writer || readXmlTag(opfXml, 'dc:creator') || readXmlTag(opfXml, 'creator');
    result.publisher = metadata.Publisher || readXmlTag(opfXml, 'dc:publisher') || readXmlTag(opfXml, 'publisher');
    result.language = metadata.LanguageISO || readXmlTag(opfXml, 'dc:language') || readXmlTag(opfXml, 'language');
    result.description = metadata.Summary || readXmlTag(opfXml, 'dc:description') || readXmlTag(opfXml, 'description');
    result.genre = metadata.Genre || '';
    result.tags = metadata.Tags || '';
    result.isbn = metadata.ISBN || '';
    result.rating = metadata.CommunityRating || '';
    result.date = buildEpubPublishDate(metadata);
    result.format = metadata.Format || 'Novel';
  }

  const coverEntry = options.skipCoverExtraction ? null : findEpubCoverEntry(entries, opfPath, opfXml);
  if (coverEntry) {
    const imageBuffer = await readZipEntryFromFile(filePath, coverEntry, {
      maxBytes: MAX_INLINE_COVER_BYTES,
      maxCompressedBytes: MAX_INLINE_COVER_BYTES,
    });
    if (imageBuffer) {
      result.imageBuffer = imageBuffer;
      result.imageName = coverEntry.name;
      result.resolution = getImageResolution(imageBuffer, coverEntry.name);
    }
  }

  return result;
}

async function extractArchiveMetadata(filePath, ext, options = {}) {
  try {
    let result = {};
    if (ext === '.zip' || ext === '.cbz') {
      const entries = await listZipEntriesFromFile(filePath);
        const comicMetadata = await readComicMetadata(entries, entry => readZipEntryFromFile(filePath, entry, {
            maxBytes: MAX_INLINE_COVER_BYTES,
            maxCompressedBytes: MAX_INLINE_COVER_BYTES,
        }));
        if (comicMetadata) {
            result.has_metadata = true;
            Object.assign(result, parseComicInfo(comicMetadata.metadata));
        }
      result.comicinfo_version = COMICINFO_CACHE_VERSION;
      if (!options.skipCoverExtraction) {
        const imageEntry = entries
          .filter(entry => IMAGE_EXTS.includes(path.extname(entry.name).toLowerCase()) && !entry.isDirectory)
          .sort((a, b) => compareComicPageNames(a.name, b.name))[0];
        if (imageEntry) {
          const imageBuffer = await readZipEntryFromFile(filePath, imageEntry, {
            maxBytes: MAX_INLINE_COVER_BYTES,
            maxCompressedBytes: MAX_INLINE_COVER_BYTES,
          });
          if (imageBuffer) {
            result.imageBuffer = imageBuffer;
            result.imageName = imageEntry.name;
            result.resolution = getImageResolution(imageBuffer, imageEntry.name);
          }
        }
      }
    } else if (['.rar', '.cbr', '.7z', '.cb7'].includes(ext)) {
      result = await extractWith7Zip(filePath, options.sevenZExe, options);
    } else if (ext === '.epub') {
      result = await extractEpubMetadata(filePath, options);
    } else if (ext === '.pdf') {
      const pdfAnalysis = await analyzePdfDocument(filePath, { includeCover: options.skipCoverExtraction !== true });
      result = {
        ...pdfMetadataToArchiveMetadata(pdfAnalysis.metadata || {}),
        has_metadata: pdfAnalysis.hasMetadata,
        page_count: pdfAnalysis.pageCount ? String(pdfAnalysis.pageCount) : '',
      };
      if (pdfAnalysis.cover?.buffer) {
        result.imageBuffer = pdfAnalysis.cover.buffer;
        result.imageName = pdfAnalysis.cover.imageName;
        result.imageTransform = pdfAnalysis.cover.imageTransform || null;
        result.resolution = `${pdfAnalysis.cover.width}x${pdfAnalysis.cover.height}`;
      }
    } else if (isAudioPath(filePath)) {
      result = await readAudioMetadata(filePath, {
        includeCover: options.skipCoverExtraction !== true,
      });
    }

    if (result.imageBuffer) {
      result.thumb_path = await saveThumbnail(
        result.imageBuffer,
        result.imageName,
        filePath,
        options.mtime,
        options.thumbnailDir,
        options.thumbnailEncoder,
        result.imageTransform,
      );
    }
    delete result.imageBuffer;
    delete result.imageName;
    delete result.imageTransform;
    delete result.artwork;
    delete result.artworkBuffer;
    delete result.artworkMimeType;
    result.thumbnail_refresh_completed = options.skipCoverExtraction !== true;
    return result;
  } catch (error) {
    console.warn(`Failed to extract archive metadata: ${filePath}`, error.message);
    return {};
  }
}

function cachedAudioNumber(value) {
  if (value === '' || value === null || value === undefined) return null;
  const numberValue = Number(value);
  return Number.isFinite(numberValue) ? numberValue : null;
}

function audioIndexForCache(value) {
  if (value === '' || value === null || value === undefined) return '';
  return String(value);
}

function metadataFromCache(cached = {}) {
  const inferredHasMetadata = [
    cached.title,
    cached.series,
    cached.series_group,
    cached.volume,
    cached.number,
    cached.writer,
    cached.publisher,
    cached.summary,
    cached.album,
    cached.album_artist,
    cached.composer,
    cached.thumb_path,
  ].some(Boolean);
  const hasMetadata = cached.has_metadata === null || cached.has_metadata === undefined || cached.has_metadata === ''
    ? inferredHasMetadata
    : Boolean(Number(cached.has_metadata));
  return {
    title: cached.title || '',
    series: cached.series || '',
    volume: cached.volume || '',
    chapter: cached.number || '',
    writer: cached.writer || '',
    penciller: cached.penciller || '',
    inker: cached.inker || '',
    colorist: cached.colorist || '',
    letterer: cached.letterer || '',
    cover_artist: cached.cover_artist || '',
    editor: cached.editor || '',
    publisher: cached.publisher || '',
    imprint: cached.imprint || '',
    genre: cached.genre || '',
    page_count: cached.page_count || '',
    total_volume: cached.volume_count || '',
    description: cached.summary || '',
    series_group: cached.series_group || '',
    tags: cached.tags || '',
    characters: cached.characters || '',
    teams: cached.teams || '',
    locations: cached.locations || '',
    story_arc: cached.story_arc || '',
    notes: cached.notes || '',
    link: cached.web || '',
    language: cached.language || '',
    manga: cached.manga || '',
    age_rating: cached.age_rating || '',
    rating: cached.rating || '',
    comicinfo_version: cached.comicinfo_version,
    date: cached.publish_date || '',
    format: normalizeMetadataFormat(cached.format),
    isbn: cached.isbn || '',
    book_type: resolveBookType({ path: cached.path, ext: cached.ext, book_type: cached.book_type }),
    resolution: cached.resolution || '',
    producer: cached.creators || '',
    creator: '',
    trapped: '',
    creation_date: '',
    modified_date: '',
    metadata_date: '',
    pdf_version: '',
    has_metadata: hasMetadata,
    thumb_path: cached.thumb_path || '',
    cover_override_path: cached.cover_override_path || '',
    album: cached.album || '',
    albumArtist: cached.album_artist || '',
    album_artist: cached.album_artist || '',
    composer: cached.composer || '',
    durationSeconds: cachedAudioNumber(cached.duration_seconds),
    duration_seconds: cachedAudioNumber(cached.duration_seconds),
    bitrateBitsPerSecond: cachedAudioNumber(cached.bitrate),
    bitrate: cachedAudioNumber(cached.bitrate),
    sampleRateHz: cachedAudioNumber(cached.sample_rate),
    sample_rate: cachedAudioNumber(cached.sample_rate),
    codec: cached.codec || '',
    container: cached.container || '',
    channels: cachedAudioNumber(cached.channels),
    trackNumber: cachedAudioNumber(cached.track_number),
    track_number: cachedAudioNumber(cached.track_number),
    trackTotal: cachedAudioNumber(cached.track_total),
    track_total: cachedAudioNumber(cached.track_total),
    discNumber: cachedAudioNumber(cached.disc_number),
    disc_number: cachedAudioNumber(cached.disc_number),
    discTotal: cachedAudioNumber(cached.disc_total),
    disc_total: cachedAudioNumber(cached.disc_total),
    mimeType: cached.mime_type || '',
    mime_type: cached.mime_type || '',
  };
}

function audioMetadataOverridesFromCache(cached = {}) {
  const metadata = metadataFromCache(cached);
  delete metadata.thumb_path;
  delete metadata.cover_override_path;
  delete metadata.resolution;
  delete metadata.has_metadata;
  return metadata;
}

function thumbnailUrlForPath(thumbnailPath) {
  if (!thumbnailPath || !fs.existsSync(thumbnailPath)) return '';
  let version = '';
  try {
    version = `?v=${Math.round(fs.statSync(thumbnailPath).mtimeMs)}`;
  } catch {
    version = '';
  }
    const cacheHost = path.basename(path.dirname(thumbnailPath)) === 'text-thumbnails' ? 'text-cover' : 'cache';
    return `bookmanager-thumbnail://${cacheHost}/${encodeURIComponent(path.basename(thumbnailPath))}${version}`;
}

function isValidCache(cached, stats) {
  return Boolean(
    cached
    && Math.abs(Number(cached.mtime) - stats.mtimeMs / 1000) < 2
    && Number(cached.size) === stats.size,
  );
}

function isSameFileSnapshot(previousStats, currentStats) {
    if (!previousStats || !currentStats) return false;
    for (const key of ['size', 'mtimeMs', 'ctimeMs']) {
        const previousValue = Number(previousStats[key]);
        const currentValue = Number(currentStats[key]);
        if (!Number.isFinite(previousValue) || !Number.isFinite(currentValue) || previousValue !== currentValue) {
            return false;
        }
    }
    for (const key of ['dev', 'ino']) {
        const previousValue = Number(previousStats[key]);
        const currentValue = Number(currentStats[key]);
        if (
            Number.isFinite(previousValue)
            && previousValue > 0
            && Number.isFinite(currentValue)
            && currentValue > 0
            && previousValue !== currentValue
        ) {
            return false;
        }
    }
    return true;
}

async function discardGeneratedThumbnail(thumbnailPath, thumbnailDir) {
    if (!thumbnailPath || !thumbnailDir) return;
    const resolvedDirectory = path.resolve(thumbnailDir);
    const resolvedThumbnail = path.resolve(thumbnailPath);
    const relativePath = path.relative(resolvedDirectory, resolvedThumbnail);
    if (!relativePath || relativePath.startsWith('..') || path.isAbsolute(relativePath)) return;
    await fs.promises.rm(resolvedThumbnail, { force: true }).catch(() => {});
}

function hasCurrentCachedThumbnail(cached, ext) {
  if (!cached?.thumb_path || !fs.existsSync(cached.thumb_path) || fs.statSync(cached.thumb_path).size <= 0) {
    return false;
  }
  if (ext !== '.pdf') return true;
    if (cached.thumb_path === validAudioCoverOverridePath(cached)) return true;
  return path.basename(cached.thumb_path).startsWith(PDF_THUMBNAIL_CACHE_PREFIX);
}

function validAudioCoverOverridePath(cached = {}) {
  const overridePath = String(cached?.cover_override_path || '').trim();
  if (!overridePath || !IMAGE_EXTS.includes(path.extname(overridePath).toLowerCase())) return '';
  try {
    const stat = fs.statSync(overridePath);
    return stat.isFile() && stat.size > 0 ? overridePath : '';
  } catch {
    return '';
  }
}

function createQuickFileData(fullPath, stats) {
  const name = path.basename(fullPath);
  const folderPath = path.dirname(fullPath);
  const ext = path.extname(name).toLowerCase();
  const title = path.parse(name).name;
  const bookType = resolveBookType({ path: fullPath, ext });

  return {
    name,
    path: fullPath,
    folder_path: folderPath,
    full_path: fullPath,
    ext,
    book_type: bookType,
    bookType,
    format: '',
    size: stats.size,
    mtime: stats.mtimeMs,
    ctime: stats.ctimeMs,
    created: new Date(stats.birthtimeMs).toISOString(),
    modified: new Date(stats.mtimeMs).toISOString(),
    is_folder: false,
    series: '',
    title,
    volume: '',
    sorted_volume: null,
    compare_nums: [],
    chapter: '',
    author: '',
    writer: '',
    penciller: '',
    inker: '',
    colorist: '',
    letterer: '',
    cover_artist: '',
    editor: '',
    producer: '',
    publisher: '',
    imprint: '',
    genre: '',
    total_volume: '',
    page_count: '',
    description: '',
    series_group: '',
    tags: '',
    characters: '',
    teams: '',
    locations: '',
    story_arc: '',
    notes: '',
    link: '',
    isbn: '',
    language: '',
    manga: '',
    age_rating: '',
    rating: '',
    date: '',
    album: '',
    albumArtist: '',
    album_artist: '',
    composer: '',
    durationSeconds: null,
    duration_seconds: null,
    bitrateBitsPerSecond: null,
    bitrate: null,
    sampleRateHz: null,
    sample_rate: null,
    codec: '',
    container: '',
    channels: null,
    trackNumber: null,
    track_number: null,
    trackTotal: null,
    track_total: null,
    discNumber: null,
    disc_number: null,
    discTotal: null,
    disc_total: null,
    mimeType: '',
    mime_type: '',
    has_metadata: false,
    resolution: '',
    thumb_path: '',
    cover_override_path: '',
    coverOverridePath: '',
    cover: '',
    cache_source: 'quick',
    duplicate_matches: [],
    dup_count: 0,
    max_ratio: 0,
  };
}

function createDirectoryData(fullPath, stats) {
    const name = path.basename(fullPath);
    return {
        name,
        path: fullPath,
        folder_path: path.dirname(fullPath),
        full_path: fullPath,
        title: name,
        isDirectory: true,
        is_folder: true,
        ext: '',
        size: null,
        mtime: stats?.mtimeMs || 0,
        ctime: stats?.ctimeMs || 0,
        created: stats ? new Date(stats.birthtimeMs).toISOString() : '',
        modified: stats ? new Date(stats.mtimeMs).toISOString() : '',
        cover: '',
        thumb_path: '',
        has_metadata: false,
        duplicate_matches: [],
        dup_count: 0,
        max_ratio: 0,
        cache_source: 'directory',
    };
}

function sortEntriesForPriority(entries = []) {
    const seenNames = new Set();
    return [...entries].filter(entry => {
        if (seenNames.has(entry.name)) return false;
        seenNames.add(entry.name);
        return true;
    }).sort((left, right) => {
        if (left.isFile() !== right.isFile()) return left.isFile() ? -1 : 1;
        if (left.isDirectory() !== right.isDirectory()) return left.isDirectory() ? -1 : 1;
        return KO_NUMERIC_COLLATOR.compare(left.name, right.name);
    });
}

function normalizeForCompare(text = '') {
  const synonyms = {
    '블랙': '검은', black: '검은', '화이트': '흰', white: '흰',
    '레드': '빨간', red: '빨간', '블루': '파란', blue: '파란',
    '그린': '녹색', green: '녹색', love: '사랑', hell: '지옥',
    hero: '영웅', heroes: '영웅', king: '왕', god: '신',
    dark: '어둠', '다크': '어둠', new: '새로운', super: '슈퍼',
    dragon: '드래곤', hunter: '헌터', master: '마스터',
    legend: '전설', world: '세계', sword: '검',
  };
  const stopwords = ['만화책', '만화', '코믹스', 'e북', 'ebook', '완결', '합본', '웹툰', '단행본', '시리즈', '총집편', '풀컬러', 'in', 'the', 'of', 'a', 'an', '미완'];
  let value = String(text || '').normalize('NFC').toLowerCase();
  for (const word of stopwords) {
    const escaped = word.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    if (/^[a-z]+$/.test(word)) {
      value = value.replace(new RegExp(`\\b${escaped}\\b`, 'gi'), '');
    } else {
      value = value.replace(new RegExp(`(?<![가-힣a-z])${escaped}(?![가-힣a-z])`, 'gi'), '');
    }
  }
  for (const [from, to] of Object.entries(synonyms)) value = value.replace(new RegExp(`\\b${from}\\b`, 'gi'), to);
  return value.replace(/[^\p{L}\p{M}\p{N}]/gu, '');
}

function normalizeFilenameForCompare(name = '') {
  const normalizedName = String(name || '').normalize('NFC');
  return normalizeForCompare(path.parse(normalizedName).name);
}

function filenameNumberTokens(name = '') {
  const stem = path.parse(String(name || '').normalize('NFC')).name;
  return (stem.match(/\d+(?:\.\d+)?/g) || []).map(value => {
    const number = Number(value);
    return Number.isFinite(number) ? String(number) : value;
  });
}

function duplicateCandidateNumberKey(name = '') {
  return JSON.stringify(filenameNumberTokens(name));
}

function sameFilenameNumbers(aName = '', bName = '') {
  const aNums = filenameNumberTokens(aName);
  const bNums = filenameNumberTokens(bName);
  if (aNums.length !== bNums.length) return false;
  return aNums.every((value, index) => value === bNums[index]);
}

function duplicatePathKey(filePath) {
    const resolved = path.resolve(filePath);
    if (process.platform === 'win32') return resolved.toLowerCase();
    return process.platform === 'darwin' ? resolved.normalize('NFC') : resolved;
}

function bigrams(text) {
  if (!text) return new Set();
  const values = new Set();
  for (let i = 0; i < text.length - 1; i += 1) values.add(text.slice(i, i + 2));
  return values;
}

function longestSequenceMatch(a, b, aStart, aEnd, bStart, bEnd) {
  let previous = new Array(bEnd - bStart + 1).fill(0);
  let best = { a: aStart, b: bStart, size: 0 };
  for (let aIndex = aStart; aIndex < aEnd; aIndex += 1) {
    const current = new Array(bEnd - bStart + 1).fill(0);
    for (let bIndex = bStart; bIndex < bEnd; bIndex += 1) {
      if (a[aIndex] !== b[bIndex]) continue;
      const relative = bIndex - bStart;
      current[relative + 1] = previous[relative] + 1;
      if (current[relative + 1] > best.size) {
        best = {
          a: aIndex - current[relative + 1] + 1,
          b: bIndex - current[relative + 1] + 1,
          size: current[relative + 1],
        };
      }
    }
    previous = current;
  }
  return best;
}

function* sequenceMatcherBlocks(a, b) {
  function* blocks(aStart, aEnd, bStart, bEnd) {
    const match = longestSequenceMatch(a, b, aStart, aEnd, bStart, bEnd);
    if (match.size === 0) return;
    yield* blocks(aStart, match.a, bStart, match.b);
    yield match;
    yield* blocks(match.a + match.size, aEnd, match.b + match.size, bEnd);
  }

  yield* blocks(0, a.length, 0, b.length);
}

function sequenceMatcherRatio(a, b) {
  if (!a && !b) return 1;
  if (!a || !b) return 0;
  const matches = [...sequenceMatcherBlocks(a, b)].reduce((total, block) => total + block.size, 0);
  return (2 * matches) / (a.length + b.length);
}

function similarity(a, b) {
  if (!a || !b) return 0;
  const aBigrams = bigrams(a);
  const bBigrams = bigrams(b);
  if (aBigrams.size > 0 && bBigrams.size > 0 && [...aBigrams].every(value => !bBigrams.has(value))) {
    return 0;
  }

  const standardRatio = sequenceMatcherRatio(a, b);
  const matchLength = [...sequenceMatcherBlocks(a, b)].reduce((total, block) => total + block.size, 0);
  const minLength = Math.min(a.length, b.length);
  const containedRatio = minLength > 0 ? matchLength / minLength : 0;
  let score = (standardRatio + containedRatio) / 2;

  if (containedRatio >= 0.9) {
    score = Math.max(score, 0.75);
    if (minLength <= 3 && standardRatio < 0.4) {
      score *= 0.8;
    }
  }

  return score;
}

async function buildDupCache(dupFolders, targetExts, event, lang = 'ko', options = {}) {
    const cache = [];
    const scannedDirectories = new Set();
    const candidatePaths = new Set();
    const targetExtSet = new Set([...targetExts].map(extension => extension.toLowerCase()));

    async function scanDir(currentPath) {
        throwIfTaskCancelled(options);
        const directoryKey = duplicatePathKey(currentPath);
        if (scannedDirectories.has(directoryKey)) return;
        scannedDirectories.add(directoryKey);
        let entries;
        try {
            entries = await fs.promises.readdir(currentPath, { withFileTypes: true });
        } catch {
            return;
        }

        for (const entry of entries) {
            throwIfTaskCancelled(options);
            if (shouldSkipScanDirectoryEntry(entry)) continue;
            const fullPath = path.join(currentPath, entry.name);
            if (entry.isDirectory()) {
                await scanDir(fullPath);
            } else if (entry.isFile() && targetExtSet.has(path.extname(entry.name).toLowerCase())) {
                const pathKey = duplicatePathKey(fullPath);
                if (candidatePaths.has(pathKey)) continue;
                candidatePaths.add(pathKey);
                const name = entry.name.normalize('NFC');
                cache.push({
                    name,
                    path: currentPath,
                    full_path: fullPath,
                    pathKey,
                    compareTitle: normalizeFilenameForCompare(name),
                });
            }
        }
    }

    // 파일명만 탐색해 인덱스 갱신 이후 추가·삭제된 파일도 반영합니다.
    for (const folder of dupFolders || []) {
        throwIfTaskCancelled(options);
        if (folder) await scanDir(path.resolve(folder));
    }

    if (event && cache.length) {
        event.sender.send('scan-progress', {
            requestId: options.requestId,
            progress: 85,
            message: taskText(lang, 'task_dup_index_done', { count: cache.length }),
        });
    }

    return cache;
}

async function attachDuplicateMatches(files, dupCache, options = {}) {
    const candidatesByNumberKey = new Map();
    const candidateStats = new Map();
    for (const candidate of dupCache) {
        const key = duplicateCandidateNumberKey(candidate.name);
        if (!candidatesByNumberKey.has(key)) candidatesByNumberKey.set(key, []);
        candidatesByNumberKey.get(key).push(candidate);
    }

    const results = [];
    let comparisonCount = 0;
    for (const file of files) {
        throwIfTaskCancelled(options);
        const filePath = file.full_path || file.path || '';
        const name = file.name || path.basename(filePath);
        const compareTitle = normalizeFilenameForCompare(name);
        const matches = [];
        const normalizedFilePath = filePath ? duplicatePathKey(filePath) : '';
        const candidates = !file.isDirectory && compareTitle.length >= 2
            ? candidatesByNumberKey.get(duplicateCandidateNumberKey(name)) || []
            : [];
        for (const candidate of candidates) {
            comparisonCount += 1;
            if (comparisonCount % DUPLICATE_COMPARE_BATCH_SIZE === 0) {
                await new Promise(resolve => setImmediate(resolve));
            }
            throwIfTaskCancelled(options);
            if (candidate.pathKey === normalizedFilePath) continue;
            if (candidate.compareTitle.length < 2) continue;
            if (!sameFilenameNumbers(name, candidate.name)) continue;

            const ratio = similarity(compareTitle, candidate.compareTitle);
            if (ratio < 0.7) continue;
            if (!candidateStats.has(candidate.full_path)) {
                // 매칭된 후보만 확인해 전체 라이브러리의 stat 호출을 피합니다.
                candidateStats.set(candidate.full_path, await fs.promises.stat(candidate.full_path).catch(() => null));
            }
            throwIfTaskCancelled(options);
            const stats = candidateStats.get(candidate.full_path);
            if (!stats?.isFile()) continue;
            matches.push({
                path: candidate.full_path,
                folder: candidate.path,
                name: candidate.name,
                size: stats.size,
                ratio: Math.round(ratio * 1000) / 10,
            });
        }

        matches.sort((a, b) => b.ratio - a.ratio);
        results.push({
            ...file,
            duplicate_matches: matches,
            dup_count: matches.length,
            max_ratio: matches[0]?.ratio || 0,
        });
    }
    return results;
}

export async function checkDuplicateFiles(files = [], options = {}, event) {
    const {
        dupFolders = [],
        targetExts = DEFAULT_TARGET_EXTS,
        lang = 'ko',
    } = options;
    throwIfTaskCancelled(options);
    if (files.length === 0) return [];
    const dupCache = await buildDupCache(dupFolders, targetExts, event, lang, options);
    return attachDuplicateMatches(files, dupCache, options);
}

async function safeGetCachedFileInfo(libraryDb, fullPath) {
  if (!libraryDb || libraryDb.__bookManagerUnavailable) return null;
  try {
    return await libraryDb.getFileInfo(fullPath);
  } catch (error) {
    libraryDb.__bookManagerUnavailable = true;
    console.warn(`[FolderScan] Library DB unavailable; continuing without cache: ${error.message}`);
    return null;
  }
}

async function safeUpsertFileInfo(libraryDb, info, options) {
  if (!libraryDb || libraryDb.__bookManagerUnavailable) return;
  try {
    return await libraryDb.upsertFileInfo(info, { ...options, activitySource: 'scan' });
  } catch (error) {
    libraryDb.__bookManagerUnavailable = true;
    console.warn(`[FolderScan] Library DB update failed; continuing without cache: ${error.message}`);
  }
}

async function syncFileActivity(libraryDb, fullPath, stats) {
    if (!libraryDb?.syncReadingFileActivity || libraryDb.__bookManagerUnavailable) return;
    try {
        await libraryDb.syncReadingFileActivity([{
            path: fullPath,
            birthtimeMs: stats.birthtimeMs,
            mtimeMs: stats.mtimeMs,
        }]);
    } catch (error) {
        libraryDb.__bookManagerUnavailable = true;
        console.warn(`[FolderScan] File activity update failed; continuing without cache: ${error.message}`);
    }
}

async function createFileData(fullPath, stats, options = {}, sourceChangeRetryCount = 0) {
  const name = path.basename(fullPath);
  const folderPath = path.dirname(fullPath);
  const ext = path.extname(name).toLowerCase();
  const bookType = resolveBookType({ path: fullPath, ext });
  const filenameMeta = await extractFilenameMetadata(name);
    if (options.skipLibraryCache !== true) await syncFileActivity(options.libraryDb, fullPath, stats);
    const isTextFile = isTextMetadataPath(fullPath);
    const textMetadata = isTextFile && options.libraryDb && !options.libraryDb.__bookManagerUnavailable
        ? await resolveTextMetadata(fullPath, { libraryDb: options.libraryDb })
        : null;
    if (isTextFile && !textMetadata && options.skipLibraryCache !== true) {
        await safeUpsertFileInfo(options.libraryDb, {
            path: fullPath,
            mtime: stats.mtimeMs / 1000,
            size: stats.size,
            ext,
            title: path.parse(name).name,
            series: filenameMeta.series || '',
            volume: filenameMeta.volume || '',
            book_type: bookType,
            has_metadata: 0,
            metadata_override: 0,
        });
    }
    const cached = isTextFile
        ? textMetadata?.record || null
        : options.skipLibraryCache === true
            ? null
            : await safeGetCachedFileInfo(options.libraryDb, fullPath);
    throwIfTaskCancelled(options);
  const cacheValid = options.force !== true && isValidCache(cached, stats);
  let audioCoverOverridePath = bookType === 'audio' || ext === '.pdf'
    ? validAudioCoverOverridePath(cached)
    : '';
  const hasMissingAudioCoverOverride = bookType === 'audio'
    && Boolean(cached?.cover_override_path)
    && !audioCoverOverridePath;
  const cachedThumbnailExists = hasCurrentCachedThumbnail(cached, ext);
  const shouldRefreshEpubMetadata = cacheValid
    && ext === '.epub'
    && normalizeMetadataFormat(cached?.format) !== 'Novel';
  const shouldRefreshComicMetadata = cacheValid
    && ['.zip', '.cbz', '.rar', '.cbr', '.7z', '.cb7'].includes(ext)
    && (Number(cached?.comicinfo_version) !== COMICINFO_CACHE_VERSION || [
      cached?.penciller,
      cached?.inker,
      cached?.colorist,
      cached?.letterer,
      cached?.cover_artist,
      cached?.editor,
    ].some(value => value === null || value === undefined));
  const shouldRefreshAudioMetadata = cacheValid
    && bookType === 'audio'
    && (
      [cached?.duration_seconds, cached?.mime_type]
        .some(value => value === null || value === undefined)
      || [cached?.has_metadata, cached?.metadata_override]
        .some(value => value === '' || value === null || value === undefined)
      || hasMissingAudioCoverOverride
    );
    let archiveMeta = textMetadata || cacheValid ? metadataFromCache(cached) : {};
  if (audioCoverOverridePath) {
    archiveMeta.thumb_path = audioCoverOverridePath;
    archiveMeta.cover_override_path = audioCoverOverridePath;
  }
    const shouldExtractArchive = !isTextFile && options.skipArchiveExtraction !== true;
  const shouldRefreshMissingThumbnail = options.skipCoverExtraction !== true && !cachedThumbnailExists;

  if (shouldExtractArchive && (
    !cacheValid
    || shouldRefreshMissingThumbnail
    || shouldRefreshEpubMetadata
    || shouldRefreshComicMetadata
    || shouldRefreshAudioMetadata
  )) {
    const extracted = await extractArchiveMetadata(fullPath, ext, {
      sevenZExe: options.sevenZExe,
      thumbnailDir: options.thumbnailDir,
      mtime: stats.mtimeMs,
      size: stats.size,
      thumbnailEncoder: options.thumbnailEncoder,
      skipCoverExtraction: options.skipCoverExtraction === true,
    });
    const thumbnailRefreshCompleted = extracted.thumbnail_refresh_completed === true;
    delete extracted.thumbnail_refresh_completed;
    let latestStats;
    try {
      latestStats = await fs.promises.stat(fullPath);
    } catch (error) {
      await discardGeneratedThumbnail(extracted.thumb_path, options.thumbnailDir);
      throw error;
    }
    if (!isSameFileSnapshot(stats, latestStats)) {
      await discardGeneratedThumbnail(extracted.thumb_path, options.thumbnailDir);
      if (sourceChangeRetryCount < 1) {
        return createFileData(fullPath, latestStats, options, sourceChangeRetryCount + 1);
      }
      console.warn(`[FolderScan] File changed repeatedly during metadata extraction: ${fullPath}`);
      return createFileData(fullPath, latestStats, {
        ...options,
        skipArchiveExtraction: true,
        skipLibraryCache: true,
      }, sourceChangeRetryCount + 1);
    }
    const preserveAudioMetadataOverrides = bookType === 'audio'
      && Number(cached?.metadata_override) === 1;
    archiveMeta = {
      ...(cacheValid ? archiveMeta : {}),
      ...extracted,
      ...(preserveAudioMetadataOverrides ? audioMetadataOverridesFromCache(cached) : {}),
    };
    if (audioCoverOverridePath) {
      if (extracted.thumb_path && extracted.thumb_path !== audioCoverOverridePath) {
        await discardGeneratedThumbnail(extracted.thumb_path, options.thumbnailDir);
      }
      archiveMeta.thumb_path = audioCoverOverridePath;
      archiveMeta.cover_override_path = audioCoverOverridePath;
    } else if (bookType === 'audio' || ext === '.pdf') {
      archiveMeta.cover_override_path = '';
    }
    if (preserveAudioMetadataOverrides) archiveMeta.has_metadata = true;
    if (options.libraryDb && options.skipLibraryCache !== true) {
      let thumbnailPathForCache = audioCoverOverridePath || (thumbnailRefreshCompleted
        ? extracted.thumb_path || ''
        : archiveMeta.thumb_path || cached?.thumb_path || '');
      if (!thumbnailPathForCache && !thumbnailRefreshCompleted && options.skipCoverExtraction === true) {
        const latestCached = await safeGetCachedFileInfo(options.libraryDb, fullPath);
        const latestThumbnailPath = latestCached?.thumb_path || '';
        thumbnailPathForCache = latestThumbnailPath && fs.existsSync(latestThumbnailPath)
          ? latestThumbnailPath
          : '';
      }
      if (thumbnailRefreshCompleted && cached?.thumb_path && cached.thumb_path !== thumbnailPathForCache) {
        await discardGeneratedThumbnail(cached.thumb_path, options.thumbnailDir);
      }
      archiveMeta.thumb_path = thumbnailPathForCache;
      const saved = await safeUpsertFileInfo(options.libraryDb, {
        path: fullPath,
        mtime: stats.mtimeMs / 1000,
        size: stats.size,
        ext,
        resolution: archiveMeta.resolution || '',
        title: archiveMeta.title || path.parse(name).name,
        series: archiveMeta.series || filenameMeta.series || '',
        series_group: archiveMeta.series_group || '',
        volume: archiveMeta.volume || filenameMeta.volume || '',
        number: archiveMeta.chapter || '',
        writer: archiveMeta.writer || '',
        creators: archiveMeta.producer || '',
        penciller: archiveMeta.penciller || '',
        inker: archiveMeta.inker || '',
        colorist: archiveMeta.colorist || '',
        letterer: archiveMeta.letterer || '',
        cover_artist: archiveMeta.cover_artist || '',
        editor: archiveMeta.editor || '',
        publisher: archiveMeta.publisher || '',
        imprint: archiveMeta.imprint || '',
        genre: archiveMeta.genre || '',
        volume_count: archiveMeta.total_volume || '',
        page_count: archiveMeta.page_count || '',
        format: normalizeMetadataFormat(archiveMeta.format),
        manga: archiveMeta.manga || '',
        language: archiveMeta.language || '',
        rating: archiveMeta.rating || '',
        comicinfo_version: archiveMeta.comicinfo_version || '',
        age_rating: archiveMeta.age_rating || '',
        publish_date: archiveMeta.date || '',
        summary: archiveMeta.description || '',
        characters: archiveMeta.characters || '',
        teams: archiveMeta.teams || '',
        locations: archiveMeta.locations || '',
        story_arc: archiveMeta.story_arc || '',
        tags: archiveMeta.tags || '',
        notes: archiveMeta.notes || '',
        web: archiveMeta.link || '',
        isbn: archiveMeta.isbn || '',
        book_type: archiveMeta.book_type || bookType,
        thumb_path: thumbnailPathForCache,
        cover_override_path: audioCoverOverridePath,
        has_metadata: preserveAudioMetadataOverrides || archiveMeta.has_metadata === true ? 1 : 0,
        metadata_override: preserveAudioMetadataOverrides ? 1 : 0,
        album: archiveMeta.album || '',
        album_artist: archiveMeta.albumArtist || archiveMeta.album_artist || '',
        composer: archiveMeta.composer || '',
        duration_seconds: archiveMeta.durationSeconds ?? archiveMeta.duration_seconds ?? '',
        bitrate: archiveMeta.bitrateBitsPerSecond ?? archiveMeta.bitrate ?? '',
        sample_rate: archiveMeta.sampleRateHz ?? archiveMeta.sample_rate ?? '',
        codec: archiveMeta.codec || '',
        container: archiveMeta.container || '',
        channels: archiveMeta.channels ?? '',
        track_number: audioIndexForCache(archiveMeta.trackNumber ?? archiveMeta.track_number),
        track_total: audioIndexForCache(archiveMeta.trackTotal ?? archiveMeta.track_total),
        disc_number: audioIndexForCache(archiveMeta.discNumber ?? archiveMeta.disc_number),
        disc_total: audioIndexForCache(archiveMeta.discTotal ?? archiveMeta.disc_total),
        mime_type: archiveMeta.mimeType || archiveMeta.mime_type || '',
      }, bookType === 'audio' || ext === '.pdf'
        ? { expectedCoverOverridePath: String(cached?.cover_override_path || '') }
        : undefined);
        if (saved && Object.hasOwn(saved, 'cover_override_path')) {
            audioCoverOverridePath = saved.cover_override_path;
            archiveMeta.cover_override_path = saved.cover_override_path;
            archiveMeta.thumb_path = saved.thumb_path;
        }
    }
  }

    // A local rating survives forced scans, including text metadata resolved by content hash.
    const currentRatingRecord = await safeGetCachedFileInfo(options.libraryDb, fullPath);
    if (Number(currentRatingRecord?.rating_override) >= 1 && Number(currentRatingRecord.rating_override) <= 10) {
        archiveMeta.rating = currentRatingRecord.rating_override;
    }

    const series = textMetadata ? archiveMeta.series : archiveMeta.series || filenameMeta.series || '';
    const volume = textMetadata ? archiveMeta.volume : archiveMeta.volume || filenameMeta.volume || '';
  const thumbnailPath = archiveMeta.thumb_path && fs.existsSync(archiveMeta.thumb_path)
    ? archiveMeta.thumb_path
    : '';

  return {
    name,
    path: fullPath,
    folder_path: folderPath,
    full_path: fullPath,
    ext,
    book_type: archiveMeta.book_type || bookType,
    bookType: archiveMeta.book_type || bookType,
    format: normalizeMetadataFormat(archiveMeta.format),
    size: stats.size,
    mtime: stats.mtimeMs,
    ctime: stats.ctimeMs,
    created: new Date(stats.birthtimeMs).toISOString(),
    modified: new Date(stats.mtimeMs).toISOString(),
    is_folder: false,
    series,
    title: textMetadata ? archiveMeta.title : archiveMeta.title || path.parse(name).name,
    volume,
    sorted_volume: filenameMeta.sorted_volume,
    compare_nums: filenameMeta.nums || [],
    chapter: archiveMeta.chapter || '',
    author: archiveMeta.writer || archiveMeta.penciller || '',
    writer: archiveMeta.writer || '',
    penciller: archiveMeta.penciller || '',
    inker: archiveMeta.inker || '',
    colorist: archiveMeta.colorist || '',
    letterer: archiveMeta.letterer || '',
    cover_artist: archiveMeta.cover_artist || '',
    editor: archiveMeta.editor || '',
    producer: archiveMeta.producer || [
      archiveMeta.writer,
      archiveMeta.penciller,
      archiveMeta.inker,
      archiveMeta.colorist,
      archiveMeta.letterer,
      archiveMeta.cover_artist,
      archiveMeta.editor,
    ].filter(Boolean).join(', '),
    creator: archiveMeta.creator || '',
    publisher: archiveMeta.publisher || '',
    imprint: archiveMeta.imprint || '',
    genre: archiveMeta.genre || '',
    total_volume: archiveMeta.total_volume || '',
    page_count: archiveMeta.page_count || '',
    description: archiveMeta.description || '',
    series_group: archiveMeta.series_group || '',
    tags: archiveMeta.tags || '',
    characters: archiveMeta.characters || '',
    teams: archiveMeta.teams || '',
    locations: archiveMeta.locations || '',
    story_arc: archiveMeta.story_arc || '',
    notes: archiveMeta.notes || '',
    link: archiveMeta.link || '',
    isbn: archiveMeta.isbn || '',
    language: archiveMeta.language || '',
    manga: archiveMeta.manga || '',
    age_rating: archiveMeta.age_rating || '',
    rating: archiveMeta.rating || '',
    date: archiveMeta.date || '',
    album: archiveMeta.album || '',
    albumArtist: archiveMeta.albumArtist || archiveMeta.album_artist || '',
    album_artist: archiveMeta.albumArtist || archiveMeta.album_artist || '',
    composer: archiveMeta.composer || '',
    durationSeconds: archiveMeta.durationSeconds ?? archiveMeta.duration_seconds ?? null,
    duration_seconds: archiveMeta.durationSeconds ?? archiveMeta.duration_seconds ?? null,
    bitrateBitsPerSecond: archiveMeta.bitrateBitsPerSecond ?? archiveMeta.bitrate ?? null,
    bitrate: archiveMeta.bitrateBitsPerSecond ?? archiveMeta.bitrate ?? null,
    sampleRateHz: archiveMeta.sampleRateHz ?? archiveMeta.sample_rate ?? null,
    sample_rate: archiveMeta.sampleRateHz ?? archiveMeta.sample_rate ?? null,
    codec: archiveMeta.codec || '',
    container: archiveMeta.container || '',
    channels: archiveMeta.channels ?? null,
    trackNumber: archiveMeta.trackNumber ?? archiveMeta.track_number ?? null,
    track_number: archiveMeta.trackNumber ?? archiveMeta.track_number ?? null,
    trackTotal: archiveMeta.trackTotal ?? archiveMeta.track_total ?? null,
    track_total: archiveMeta.trackTotal ?? archiveMeta.track_total ?? null,
    discNumber: archiveMeta.discNumber ?? archiveMeta.disc_number ?? null,
    disc_number: archiveMeta.discNumber ?? archiveMeta.disc_number ?? null,
    discTotal: archiveMeta.discTotal ?? archiveMeta.disc_total ?? null,
    disc_total: archiveMeta.discTotal ?? archiveMeta.disc_total ?? null,
    mimeType: archiveMeta.mimeType || archiveMeta.mime_type || '',
    mime_type: archiveMeta.mimeType || archiveMeta.mime_type || '',
    trapped: archiveMeta.trapped || '',
    creation_date: archiveMeta.creation_date || '',
    modified_date: archiveMeta.modified_date || '',
    metadata_date: archiveMeta.metadata_date || '',
    pdf_version: archiveMeta.pdf_version || '',
    has_metadata: archiveMeta.has_metadata === true,
    resolution: archiveMeta.resolution || '',
    thumb_path: thumbnailPath,
    cover_override_path: textMetadata?.coverPath || audioCoverOverridePath,
    coverOverridePath: textMetadata?.coverPath || audioCoverOverridePath,
    cover: thumbnailUrlForPath(thumbnailPath),
    cache_source: textMetadata || (cacheValid && cachedThumbnailExists) ? 'library' : 'archive',
    duplicate_matches: [],
    dup_count: 0,
    max_ratio: 0,
  };
}

async function createDirectoryPreview(fullPath, stats, options = {}) {
    const directory = {
        ...createDirectoryData(fullPath, stats),
        cover_file_path: '',
        cover_file_mtime: 0,
        cover_file_size: 0,
        folder_covers: [],
    };
    delete directory.size;
    const pendingDirectories = [{ path: fullPath, depth: 0 }];
    const covers = [];
    const result = () => covers.length > 0
        ? { ...directory, ...covers[0], folder_covers: covers.slice(1) }
        : fallback;
    let libraryDb = options.libraryDb || null;
    let fallback = directory;
    try {
        for (let index = 0; index < pendingDirectories.length; index += 1) {
            throwIfTaskCancelled(options);
            const current = pendingDirectories[index];
            pendingDirectories[index] = null;
            const currentStats = await fs.promises.lstat(current.path).catch(() => null);
            if (!currentStats?.isDirectory()) continue;
            const entries = await fs.promises.readdir(current.path, { withFileTypes: true }).catch(() => []);
            throwIfTaskCancelled(options);
            const candidateFiles = [];
            const childDirectories = [];
            for (const entry of entries) {
                if (shouldSkipScanDirectoryEntry(entry)) continue;
                if (entry.isFile() && DEFAULT_TARGET_EXTS.includes(path.extname(entry.name).toLowerCase())) {
                    candidateFiles.push(entry);
                } else if (entry.isDirectory() && current.depth < FOLDER_PREVIEW_MAX_DEPTH) {
                    childDirectories.push(entry);
                }
            }
            throwIfTaskCancelled(options);
            candidateFiles.sort((left, right) => KO_NUMERIC_COLLATOR.compare(left.name, right.name));
            for (const candidate of candidateFiles) {
                throwIfTaskCancelled(options);
                const filePath = path.join(current.path, candidate.name);
                const fileStats = await fs.promises.lstat(filePath).catch(() => null);
                throwIfTaskCancelled(options);
                if (fileStats?.isFile()) {
                    if (!libraryDb && options.dbPath) libraryDb = new LibraryDB({ dbPath: options.dbPath });
                    try {
                        const file = await createFileData(filePath, fileStats, { ...options, libraryDb });
                        throwIfTaskCancelled(options);
                        const preview = {
                            cover: file.cover || '',
                            thumb_path: file.thumb_path || '',
                            cover_file_path: filePath,
                            cover_file_mtime: file.mtime,
                            cover_file_size: file.size,
                        };
                        if (file.cover) {
                            covers.push(preview);
                            if (covers.length === 3) return result();
                        }
                        if (fallback === directory) fallback = { ...directory, ...preview };
                    } catch (error) {
                        if (error.code === 'TASK_CANCELLED') throw error;
                    }
                }
            }
            childDirectories.sort((left, right) => KO_NUMERIC_COLLATOR.compare(left.name, right.name));
            for (const child of childDirectories) {
                pendingDirectories.push({ path: path.join(current.path, child.name), depth: current.depth + 1 });
            }
        }
        return result();
    } finally {
        if (!options.libraryDb) await libraryDb?.close();
    }
}

export async function inspectFolderFile(fullPath, options = {}) {
  const stats = await fs.promises.stat(fullPath);
    if (stats.isDirectory()) return createDirectoryPreview(fullPath, stats, options);
  if (!stats.isFile()) {
    return {
      name: path.basename(fullPath),
      path: fullPath,
      full_path: fullPath,
      is_folder: stats.isDirectory(),
      size: stats.size,
      resolution: '',
      cover: '',
    };
  }
  const libraryDb = options.libraryDb || (options.dbPath ? new LibraryDB({ dbPath: options.dbPath }) : null);
  try {
    return await createFileData(fullPath, stats, {
      ...options,
      libraryDb,
    });
  } finally {
    if (!options.libraryDb) await libraryDb?.close();
  }
}

export async function scanFolder(folderPath, options = {}, event) {
  const {
    includeSubfolders = true,
    enableDupCheck = false,
    dupFolders = [],
    targetExts = DEFAULT_TARGET_EXTS,
    dbPath,
    thumbnailDir,
    sevenZExe,
    force = false,
    skipArchiveExtraction = false,
    skipCoverExtraction = false,
    skipLibraryCache = false,
    quickListOnly = false,
    suppressEvents = false,
    thumbnailEncoder,
    lang = 'ko',
  } = options;
    const includeDirectories = options.includeDirectories === true;
  const normalizedExts = targetExts.map(ext => ext.toLowerCase());
  const normalizedExtSet = new Set(normalizedExts);
  const results = [];
  let scannedCount = 0;
  let matchedCount = 0;
    const shouldUseLibraryDb = !quickListOnly && (skipLibraryCache !== true || enableDupCheck || normalizedExtSet.has('.txt'));
  const libraryDb = options.libraryDb || (shouldUseLibraryDb && dbPath ? new LibraryDB({ dbPath }) : null);
  const quickFileBatch = [];
  const quickFileCacheKey = typeof options.resultCacheKey === 'string' ? options.resultCacheKey : '';
  let lastTaskProgressAt = 0;
  let lastTaskLogAt = 0;
  let lastQuickFileBatchAt = 0;

    async function scanQuickList(rootPath) {
        const pendingDirectories = [rootPath];
        const directoryReads = new Map();
        let nextReadIndex = 0;

        function prefetchDirectories() {
            while (directoryReads.size < QUICK_SCAN_IO_CONCURRENCY && nextReadIndex < pendingDirectories.length) {
                throwIfTaskCancelled(options);
                const directoryPath = pendingDirectories[nextReadIndex];
                directoryReads.set(nextReadIndex, fs.promises.readdir(directoryPath, { withFileTypes: true }).then(
                    entries => ({ entries }),
                    error => ({ error }),
                ));
                nextReadIndex += 1;
            }
        }

        try {
            for (let directoryIndex = 0; directoryIndex < pendingDirectories.length; directoryIndex += 1) {
                throwIfTaskCancelled(options);
                prefetchDirectories();
                const currentPath = pendingDirectories[directoryIndex];
                const snapshot = await directoryReads.get(directoryIndex);
                directoryReads.delete(directoryIndex);
                throwIfTaskCancelled(options);
                prefetchDirectories();
                if (snapshot.error) {
                    console.error(`Failed to read directory: ${currentPath}`, snapshot.error);
                    emitQuickFileBatch();
                    continue;
                }

                const entries = sortEntriesForPriority(snapshot.entries).filter(entry => !shouldSkipScanDirectoryEntry(entry));
                const directories = entries.filter(entry => entry.isDirectory()).map(entry => path.join(currentPath, entry.name));
                if (includeSubfolders) {
                    for (const directory of directories) pendingDirectories.push(directory);
                    prefetchDirectories();
                }
                const statEntries = entries.filter(entry => entry.isDirectory()
                    ? includeDirectories && currentPath === rootPath
                    : entry.isFile() && normalizedExtSet.has(path.extname(entry.name).toLowerCase()));
                const entryStats = new Map();
                let nextStatIndex = 0;
                function prefetchEntryStats() {
                    while (entryStats.size < QUICK_SCAN_IO_CONCURRENCY && nextStatIndex < statEntries.length) {
                        throwIfTaskCancelled(options);
                        const entryPath = path.join(currentPath, statEntries[nextStatIndex++].name);
                        entryStats.set(entryPath, fs.promises.stat(entryPath).catch(() => null));
                    }
                }

                try {
                    prefetchEntryStats();
                    const now = Date.now();
                    if (now - lastTaskProgressAt > 150) {
                        lastTaskProgressAt = now;
                        emitTaskProgress({
                            progress: 0,
                            message: taskText(lang, 'task_scan_searching', { count: matchedCount }),
                            currentFile: currentPath,
                            currentFileName: path.basename(currentPath),
                        });
                    }

                    for (const entry of entries) {
                        throwIfTaskCancelled(options);
                        const fullPath = path.join(currentPath, entry.name);
                        if (entry.isDirectory()) {
                            if (includeDirectories && currentPath === rootPath) {
                                const stats = await entryStats.get(fullPath);
                                entryStats.delete(fullPath);
                                throwIfTaskCancelled(options);
                                prefetchEntryStats();
                                const directory = createDirectoryData(fullPath, stats);
                                if (options.calculateDirectorySizes === false) delete directory.size;
                                results.push(directory);
                                if (options.reportQuickFiles && quickFileCacheKey) {
                                    quickFileBatch.push(directory);
                                    emitQuickFileBatch();
                                }
                            }
                        } else if (entry.isFile()) {
                            scannedCount += 1;
                            const ext = path.extname(entry.name).toLowerCase();
                            if (normalizedExtSet.has(ext)) {
                                const stats = await entryStats.get(fullPath);
                                entryStats.delete(fullPath);
                                throwIfTaskCancelled(options);
                                prefetchEntryStats();
                                if (!stats?.isFile()) continue;
                                const file = createQuickFileData(fullPath, stats);
                                results.push(file);
                                matchedCount += 1;
                                if (options.reportQuickFiles && quickFileCacheKey) {
                                    quickFileBatch.push(file);
                                    emitQuickFileBatch();
                                }
                            }
                        }
                    }
                    emitQuickFileBatch();
                } finally {
                    await Promise.all(entryStats.values());
                }
            }
        } finally {
            await Promise.all(directoryReads.values());
        }
    }

  function emitQuickFileBatch(force = false) {
    if (!event || !options.reportQuickFiles || event.sender.isDestroyed()) return;
    if (quickFileBatch.length === 0) return;
    if (!quickFileCacheKey) return;

    const now = Date.now();
    const shouldFlush = force
      || lastQuickFileBatchAt === 0
      || quickFileBatch.length >= QUICK_FILE_BATCH_SIZE
      || now - lastQuickFileBatchAt >= QUICK_FILE_BATCH_INTERVAL_MS;
    if (!shouldFlush) return;

    const files = quickFileBatch.splice(0);
    lastQuickFileBatchAt = now;
    event.sender.send('folder:quickFiles', {
      folderPath,
      cacheKey: quickFileCacheKey,
      requestId: options.requestId,
      files,
      matchedCount,
      message: taskText(lang, 'task_scan_searching', { count: matchedCount }),
    });
  }

  function emitTaskProgress(payload) {
    if (!event || !options.reportTaskProgress || event.sender.isDestroyed()) return;
    event.sender.send('task:progress', {
      task: 'folder:scan',
      folderPath,
      requestId: options.requestId,
      ...payload,
    });
    const now = Date.now();
    if (payload.progress >= 100 || now - lastTaskLogAt > 2000) {
      lastTaskLogAt = now;
      safeFolderScanLog(`[FolderScan] ${Math.round(payload.progress || 0)}% matched=${matchedCount} scanned=${scannedCount} current=${payload.currentFile || folderPath}`);
    }
  }

  function emitFileReady(file) {
    if (!event || !options.reportFileReady || event.sender.isDestroyed() || !file?.path) return;
    const cacheKey = quickFileCacheKey || JSON.stringify({
      folderPath,
      includeSubfolders,
      enableDupCheck,
      dupFolders: (dupFolders || []).filter(Boolean).sort(),
      skipArchiveExtraction,
        ...(includeDirectories ? { includeDirectories: true } : {}),
    });
    event.sender.send('folder:fileReady', {
      folderPath,
      cacheKey,
      requestId: options.requestId,
      file,
    });
    if (file.cover) {
      safeFolderScanLog(`[FolderScan] thumbnail ready ${file.path}`);
    }
  }

  async function scanDir(currentPath) {
    let entries;
    try {
      entries = await fs.promises.readdir(currentPath, { withFileTypes: true });
    } catch (error) {
      console.error(`Failed to read directory: ${currentPath}`, error);
      return;
    }

    for (const entry of sortEntriesForPriority(entries)) {
      throwIfTaskCancelled(options);
      if (shouldSkipScanDirectoryEntry(entry)) continue;
      const fullPath = path.join(currentPath, entry.name);

      if (entry.isDirectory()) {
        if (includeDirectories && currentPath === folderPath) {
            const stats = await fs.promises.stat(fullPath).catch(() => null);
            throwIfTaskCancelled(options);
            const directory = createDirectoryData(fullPath, stats);
            if (options.calculateDirectorySizes === false) delete directory.size;
            results.push(directory);
            emitFileReady(directory);
        }
        if (includeSubfolders) await scanDir(fullPath);
      } else if (entry.isFile()) {
        scannedCount += 1;
        const ext = path.extname(entry.name).toLowerCase();
        if (normalizedExtSet.has(ext)) {
          try {
            throwIfTaskCancelled(options);
            const now = Date.now();
            if (now - lastTaskProgressAt > 150) {
              lastTaskProgressAt = now;
              emitTaskProgress({
                progress: Math.min(80, Math.floor((matchedCount / Math.max(scannedCount, 1)) * 80)),
                message: taskText(lang, 'task_scan_searching', { count: matchedCount }),
                currentFile: fullPath,
                currentFileName: entry.name,
              });
            }
            const stats = await fs.promises.stat(fullPath);
            const fileData = await createFileData(fullPath, stats, {
              libraryDb,
              thumbnailDir,
              sevenZExe,
              force,
              skipArchiveExtraction,
              skipCoverExtraction,
              skipLibraryCache,
              thumbnailEncoder,
            });
            throwIfTaskCancelled(options);
            results.push(fileData);
            matchedCount += 1;
            emitFileReady(fileData);
          } catch (statError) {
            if (statError?.code === 'TASK_CANCELLED') throw statError;
            console.error(`Failed to process file: ${fullPath}`, statError);
          }
        }

        if (event && !suppressEvents && scannedCount % 50 === 0) {
          event.sender.send('scan-progress', {
            folderPath,
            requestId: options.requestId,
            progress: Math.min(80, Math.floor((matchedCount / Math.max(scannedCount, 1)) * 80)),
            message: taskText(lang, 'task_scan_searching', { count: matchedCount }),
          });
        }
      }
    }
  }

  let files = results;
  try {
    if (quickListOnly) {
      await scanQuickList(folderPath);
      emitQuickFileBatch(true);
    } else {
      await scanDir(folderPath);
    }

    if (includeDirectories && options.calculateDirectorySizes === true) {
        for (let index = 0; index < results.length; index += 1) {
            const directory = results[index];
            if (!directory.isDirectory) continue;
            throwIfTaskCancelled(options);
            const { size, fileCount } = await readDirectoryTotals(directory.path, options);
            results[index] = { ...directory, size, recursiveFileCount: fileCount };
            emitFileReady(results[index]);
        }
    }

    if (!quickListOnly && enableDupCheck && dupFolders.length > 0) {
      throwIfTaskCancelled(options);
      emitTaskProgress({
        progress: 85,
        message: taskText(lang, 'task_dup_prepare'),
        currentFile: '',
        currentFileName: '',
      });
        files = await checkDuplicateFiles(results, {
            ...options,
            targetExts: normalizedExts,
            libraryDb,
        }, event);
    }

    emitTaskProgress({
      progress: 100,
      message: taskText(lang, 'task_scan_done', { count: matchedCount }),
      currentFile: '',
      currentFileName: '',
    });

    if (event && !suppressEvents) {
      const cacheKey = JSON.stringify({
        folderPath,
        includeSubfolders,
        enableDupCheck,
        dupFolders: (dupFolders || []).filter(Boolean).sort(),
        skipArchiveExtraction,
        ...(includeDirectories ? { includeDirectories: true } : {}),
      });
      event.sender.send('scan-complete', {
        files,
        folderPath,
        cacheKey,
        requestId: options.requestId,
      });
    }

    return files;
  } finally {
    if (!options.libraryDb) await libraryDb?.close();
  }
}
