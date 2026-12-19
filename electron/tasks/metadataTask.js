import fs from 'fs';
import fsp from 'fs/promises';
import os from 'os';
import path from 'path';
import { createHash, randomUUID } from 'crypto';
import { spawn } from 'child_process';
import { missingBinaryMessage } from '../binaryPolicy.js';
import { attachOperationErrors } from '../operationDiagnostics.js';
import { appendFileOperationLog, readOperationFileState } from '../fileOperationLog.js';
import { runMetadataProcess as runProcess } from '../metadataProcess.js';
import {
    COMICINFO_CACHE_VERSION,
    parseComicInfoXml,
    createComicInfoXml as serializeComicInfoXml,
    updateComicInfoRating,
} from '../comicInfoXml.js';
import { readComicMetadata } from '../comicMetadataXml.js';
import {
  listZipEntries,
  listZipEntriesFromFile,
  readZipEntry,
  readZipEntryFromFile,
  replaceZipEntry,
  replaceZipEntryAppendOnly,
    replaceZipEntries,
} from '../core/zipArchive.js';
import { translate } from '../../src/utils/i18n.js';
import { BOOK_EXTENSIONS, resolveBookType } from '../../src/metadata/metadataTypes.js';
import {
  AUDIO_EXTENSIONS,
  isAudioPath,
  readAudioMetadata,
} from '../audioMetadata.js';
import {
  isAudioMetadataWriteSupported,
  writeAudioMetadataFile,
} from '../audioMetadataWriter.js';
import {
  detectImageMimeType,
  supportedImageMimeTypeForPath,
} from '../imageMagic.js';
import {
    latestMetadataPathKey,
  latestMetadataTitleKey,
  normalizeLatestMetadataTitle,
} from '../metadataLatestPolicy.js';
import {
  analyzePdfDocument,
  extractPdfCoverImage,
  writePdfMetadata,
} from '../pdfMetadata.js';
import {
    getTextContentHash,
    isTextMetadataPath,
    resolveTextMetadata,
    saveTextMetadata,
} from '../textMetadataStore.js';

const ARCHIVE_EXTS = new Set(['.zip', '.cbz', '.cbr', '.7z', '.rar']);
const DOCUMENT_EXTS = new Set([...BOOK_EXTENSIONS, ...AUDIO_EXTENSIONS]);
const METADATA_EXTS = new Set([...ARCHIVE_EXTS, ...DOCUMENT_EXTS]);
const IMAGE_EXTS = new Set(['.jpg', '.jpeg', '.png', '.webp', '.bmp', '.gif']);
const MAX_METADATA_COVER_BYTES = 16 * 1024 * 1024;
const AUDIO_COVER_OVERRIDE_PREFIX = 'audio-cover-override-';
const EPUB_EXT = '.epub';
const PDF_EXT = '.pdf';
const EPUB_PACKAGE_MIME = 'application/oebps-package+xml';

function taskText(lang, key, values) {
  return translate(key, lang || 'ko', values);
}

function naturalCompare(a, b) {
  return String(a).localeCompare(String(b), undefined, { numeric: true, sensitivity: 'base' });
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

function isMetadataFile(filePath) {
  return METADATA_EXTS.has(path.extname(filePath).toLowerCase());
}

function isDocument(filePath) {
  return DOCUMENT_EXTS.has(path.extname(filePath).toLowerCase());
}

function isEpub(filePath) {
  return path.extname(filePath).toLowerCase() === EPUB_EXT;
}

function isPdf(filePath) {
  return path.extname(filePath).toLowerCase() === PDF_EXT;
}

function isImage(filePath) {
  return IMAGE_EXTS.has(path.extname(filePath).toLowerCase());
}

function imageExtension(filePath = '', fallback = '.jpg') {
  const ext = path.extname(filePath).toLowerCase();
  return IMAGE_EXTS.has(ext) ? ext : fallback;
}

function isZipArchive(filePath) {
  const ext = path.extname(filePath).toLowerCase();
  return ext === '.zip' || ext === '.cbz';
}

async function expandInputPaths(paths, shouldCancel) {
    const archives = new Map();

  async function walk(currentPath) {
    let stat;
    try {
      stat = await fsp.stat(currentPath);
    } catch {
      return;
    }

    if (stat.isFile() && isMetadataFile(currentPath)) {
        const key = latestMetadataPathKey(currentPath);
        if (!archives.has(key)) archives.set(key, currentPath);
      return;
    }

    if (!stat.isDirectory()) return;
    if (currentPath.split(path.sep).includes('bak')) return;
    const entries = await fsp.readdir(currentPath, { withFileTypes: true });
    for (const entry of entries) {
        if (shouldCancel?.()) return;
      await walk(path.join(currentPath, entry.name));
    }
  }

  for (const inputPath of paths || []) {
    if (shouldCancel?.()) return [];
    if (inputPath) await walk(inputPath);
  }
  if (shouldCancel?.()) return [];
    return [...archives.values()].sort(naturalCompare);
}

async function listWith7z(filePath, sevenZExe) {
  if (!sevenZExe) throw new Error(missingBinaryMessage('7z'));
  const { stdout } = await runProcess(sevenZExe, ['l', '-slt', filePath]);
  const entries = [];
  let current = null;

  for (const line of stdout.split(/\r?\n/)) {
    const idx = line.indexOf(' = ');
    if (idx < 0) continue;
    const key = line.slice(0, idx);
    const value = line.slice(idx + 3);
    if (key === 'Path') {
      if (current?.name) entries.push(current);
      current = { name: value.normalize('NFC'), isDir: false, size: 0 };
    } else if (current && key === 'Attributes') {
      current.isDir = value.includes('D');
    } else if (current && key === 'Size') {
      current.size = Number(value) || 0;
    }
  }
  if (current?.name) entries.push(current);
  const archivePath = path.resolve(filePath).replace(/\\/g, '/').normalize('NFC').toLowerCase();
  const archiveName = path.basename(filePath).normalize('NFC').toLowerCase();
  return entries.filter(entry => {
    const entryName = String(entry.name).replace(/\\/g, '/').normalize('NFC').toLowerCase();
    return entryName !== archivePath && entryName !== archiveName;
  });
}

async function extractArchiveFile(filePath, innerPath, sevenZExe, options = {}) {
  if (isZipArchive(filePath)) {
    const entry = (await listZipEntriesFromFile(filePath)).find(item => item.name === innerPath);
    if (!entry) throw new Error(`${innerPath} not found`);
    const extracted = await readZipEntryFromFile(filePath, entry, options);
    if (!extracted) throw new Error(`${innerPath} extraction failed`);
    return extracted;
  }
    const result = await runProcess(sevenZExe, ['e', '-so', '-spd', '-ssc', '--', filePath, innerPath], { ...options, binary: true });
  return result.buffer;
}

async function listArchiveEntries(filePath, sevenZExe) {
  if (isZipArchive(filePath)) {
    return (await listZipEntriesFromFile(filePath)).map(entry => ({
      name: entry.name,
      isDir: entry.isDirectory,
      size: entry.uncompressedSize,
    }));
  }
  return listWith7z(filePath, sevenZExe);
}

function decodeXml(text) {
  return String(text || '')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&amp;/g, '&');
}

function encodeXml(text) {
  return String(text ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&apos;');
}

function escapeRegExp(value = '') {
  return String(value).replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function normalizeArchivePath(value = '') {
  return path.posix.normalize(String(value || '').replace(/\\/g, '/').replace(/^\/+/, ''));
}

function decodeUriPath(value = '') {
  try {
    return decodeURIComponent(value);
  } catch {
    return value;
  }
}

function normalizeXmlText(value = '') {
  return decodeXml(String(value || ''))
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

function parseXmlAttributes(tag = '') {
  const attrs = {};
  const attrPattern = /([\w:-]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/g;
  for (const match of tag.matchAll(attrPattern)) {
    attrs[match[1].toLowerCase()] = decodeXml(match[2] ?? match[3] ?? '');
  }
  return attrs;
}

function xmlNamePattern(tagName = '', options = {}) {
  const escaped = escapeRegExp(tagName);
  if (options.allowPrefix && !String(tagName).includes(':')) {
    return `(?:[\\w.-]+:)?${escaped}`;
  }
  return escaped;
}

function xmlElementPrefix(tagName = '') {
  const match = String(tagName || '').match(/^([\w.-]+):/);
  return match ? `${match[1]}:` : '';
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

function xmlElementMatches(xml = '', tagName = '', options = {}) {
  const namePattern = xmlNamePattern(tagName, options);
  const pattern = new RegExp(`<(${namePattern})\\b([^>]*?)(?<!\\/)>([\\s\\S]*?)<\\/\\1>`, 'gi');
  return [...String(xml || '').matchAll(pattern)].map(match => ({
    tag: match[0],
    tagName: match[1],
    openTag: `<${match[1]}${match[2]}>`,
    closeTag: `</${match[1]}>`,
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

function findArchiveEntry(entries = [], entryPath = '') {
  const normalized = normalizeArchivePath(entryPath).toLowerCase();
  return entries.find(entry => normalizeArchivePath(entry.name).toLowerCase() === normalized) || null;
}

function resolveEpubHref(opfPath = '', href = '') {
  const cleanHref = decodeUriPath(decodeXml(String(href || '').split('#')[0]));
  if (!cleanHref) return '';
  return normalizeArchivePath(path.posix.join(path.posix.dirname(normalizeArchivePath(opfPath)), cleanHref));
}

function xmlElements(xml = '', tagName = '') {
  return xmlElementMatches(xml, tagName, { global: true });
}

const EPUB_METADATA_CHILD_TAGS = [
  'dc:identifier',
  'identifier',
  'dc:title',
  'title',
  'dc:language',
  'language',
  'dc:creator',
  'creator',
  'dc:contributor',
  'contributor',
  'dc:publisher',
  'publisher',
  'dc:description',
  'description',
  'dc:subject',
  'subject',
  'dc:date',
  'date',
];

function malformedXmlElementValue(xml = '', tagName = '') {
  const escaped = escapeRegExp(tagName);
  const boundary = [
    ...EPUB_METADATA_CHILD_TAGS.map(escapeRegExp),
    `${xmlNamePattern('meta', { allowPrefix: true })}\\b`,
    `\\/${xmlNamePattern('metadata', { allowPrefix: true })}\\b`,
  ].join('|');
  const pattern = new RegExp(`<${escaped}\\b[^>]*>([\\s\\S]*?)(?=\\s*<(?:${boundary}))`, 'i');
  const match = String(xml || '').match(pattern);
  return match ? normalizeXmlText(match[1]) : '';
}

function firstXmlValue(xml = '', tagNames = []) {
  for (const tagName of tagNames) {
    const value = xmlElements(xml, tagName)[0]?.value || '';
    if (value) return value;
    const fallbackValue = malformedXmlElementValue(xml, tagName);
    if (fallbackValue) return fallbackValue;
  }
  return '';
}

function allXmlValues(xml = '', tagNames = []) {
  return tagNames.flatMap(tagName => xmlElements(xml, tagName).map(element => element.value)).filter(Boolean);
}

function metadataInnerXml(opfXml = '') {
  return xmlElementMatches(opfXml, 'metadata', { allowPrefix: true })[0]?.rawValue || '';
}

function packageAttributes(opfXml = '') {
  const tag = xmlStartTags(opfXml, 'package', { allowPrefix: true })[0]?.tag || '';
  return parseXmlAttributes(tag);
}

function splitMetadataList(value = '') {
  return String(value || '')
    .split(/[;,]/)
    .map(part => normalizeMetadataText(part))
    .filter(Boolean);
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

function epubMetaElements(metadataXml = '') {
  const paired = xmlElementMatches(metadataXml, 'meta', { allowPrefix: true, global: true }).map(element => ({
    ...element,
    key: String(element.attrs.name || element.attrs.property || '').toLowerCase(),
    value: normalizeMetadataText(element.attrs.content || element.value || ''),
  }));
  const selfClosing = xmlSelfClosingElements(metadataXml, 'meta', { allowPrefix: true }).map(element => {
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

function normalizeLanguageIso(value = '') {
  const normalized = String(value || '').trim();
  if (!normalized) return 'ko';
  const lower = normalized.toLowerCase();
  if (lower.startsWith('ko')) return 'ko';
  if (lower.startsWith('ja')) return 'ja';
  if (lower.startsWith('en')) return 'en';
  if (lower.startsWith('zh-cn')) return 'zh-CN';
  if (lower.startsWith('zh-tw')) return 'zh-TW';
  if (lower.startsWith('zh')) return 'zh';
  return normalized;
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

function buildEpubDate(metadata = {}) {
  const year = String(metadata.Year || '').trim();
  if (!/^\d{1,4}$/.test(year)) return '';
  const parts = [year.padStart(4, '0')];
  const month = String(metadata.Month || '').trim();
  if (/^\d{1,2}$/.test(month)) {
    const numericMonth = Number(month);
    if (numericMonth >= 1 && numericMonth <= 12) parts.push(String(numericMonth).padStart(2, '0'));
  }
  const day = String(metadata.Day || '').trim();
  if (parts.length > 1 && /^\d{1,2}$/.test(day)) {
    const numericDay = Number(day);
    if (numericDay >= 1 && numericDay <= 31) parts.push(String(numericDay).padStart(2, '0'));
  }
  return parts.join('-');
}

function normalizeIsbn(value = '') {
  return String(value || '').replace(/^urn:isbn:/i, '').replace(/^isbn:/i, '').trim();
}

function looksLikeIsbn(value = '') {
  const normalized = normalizeIsbn(value).replace(/[-\s]/g, '');
  return /^(?:\d{9}[\dXx]|\d{13})$/.test(normalized);
}

function identifierForMetadata(metadata = {}, existingIdentifier = '') {
  const isbn = normalizeMetadataText(metadata.ISBN);
  if (isbn) return isbn;
  const existing = normalizeMetadataText(existingIdentifier);
  return existing || `urn:uuid:${randomUUID()}`;
}

function epubIdentifierMetadata(metadataXml = '', uniqueIdentifierId = '') {
  const identifiers = [
    ...xmlElements(metadataXml, 'dc:identifier'),
    ...xmlElements(metadataXml, 'identifier'),
  ];
  const preferred = identifiers.find(element => element.attrs.id === uniqueIdentifierId)
    || identifiers[0]
    || null;
  const isbnElement = identifiers.find(element => {
    const scheme = String(element.attrs['opf:scheme'] || element.attrs.scheme || '').toLowerCase();
    return scheme === 'isbn' || looksLikeIsbn(element.value);
  }) || preferred;
  return {
    identifier: preferred?.value || '',
    isbn: isbnElement ? normalizeIsbn(isbnElement.value) : '',
    preferredId: preferred?.attrs.id || uniqueIdentifierId || identifiers.find(element => element.attrs.id)?.attrs.id || 'bookmanager-id',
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
  for (const element of xmlElementMatches(metadataXml, 'meta', { allowPrefix: true, global: true })) {
    const property = String(element.attrs.property || '').toLowerCase();
    const refines = String(element.attrs.refines || '').replace(/^#/, '');
    if (property === 'role' && refines && element.value) {
      roles.set(refines, element.value);
    }
  }
  return roles;
}

function epubSeriesMetadata(metadataXml = '') {
  const metaElements = xmlElementMatches(metadataXml, 'meta', { allowPrefix: true, global: true });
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

function parseEpubMetadata(opfXml = '') {
  const metadataXml = metadataInnerXml(opfXml);
  if (!metadataXml) return {};

  const packageAttrs = packageAttributes(opfXml);
  const identifier = epubIdentifierMetadata(metadataXml, packageAttrs['unique-identifier'] || '');
  const roleMap = epubRoleMap(metadataXml);
  const creatorElements = [
    ...xmlElements(metadataXml, 'dc:creator'),
    ...xmlElements(metadataXml, 'creator'),
  ];
  const contributorElements = [
    ...xmlElements(metadataXml, 'dc:contributor'),
    ...xmlElements(metadataXml, 'contributor'),
  ];
  const writers = creatorElements
    .filter(element => !['trl', 'translator'].includes(elementRole(element, roleMap)))
    .map(element => element.value);
  const translators = [...creatorElements, ...contributorElements]
    .filter(element => ['trl', 'translator'].includes(elementRole(element, roleMap)))
    .map(element => element.value);
  const subjects = uniqueValues(allXmlValues(metadataXml, ['dc:subject', 'subject']));
  const publishDate = parseEpubDate(firstXmlValue(metadataXml, ['dc:date', 'date']));
  const seriesMetadata = epubSeriesMetadata(metadataXml);
  const fallbackSeries = epubMetaValue(metadataXml, ['calibre:series', 'series']);
  const fallbackSeriesNumber = epubMetaValue(metadataXml, ['calibre:series_index', 'series_index', 'series-index', 'group-position']);
  const metadata = {
    Series: seriesMetadata.Series || fallbackSeries,
    Volume: normalizeEpubSeriesNumber(seriesMetadata.Volume || fallbackSeriesNumber),
    Title: firstXmlValue(metadataXml, ['dc:title', 'title']),
    Writer: uniqueValues(writers).join(', '),
    Translator: uniqueValues(translators).join(', '),
    Publisher: firstXmlValue(metadataXml, ['dc:publisher', 'publisher']),
    Summary: firstXmlValue(metadataXml, ['dc:description', 'description']),
    Genre: subjects[0] || '',
    Tags: subjects.slice(1).join(', '),
    ISBN: identifier.isbn,
    LanguageISO: firstXmlValue(metadataXml, ['dc:language', 'language']),
    CommunityRating: epubMetaValue(metadataXml, ['schema:ratingValue', 'calibre:rating', 'rating', 'communityrating', 'community-rating']),
    ComicZipModifiedDate: epubMetaValue(metadataXml, ['dcterms:modified']),
    Format: 'Novel',
    Manga: '',
    ...publishDate,
  };
  return Object.fromEntries(
    Object.entries(metadata).filter(([, value]) => String(value || '').trim() !== ''),
  );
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
    if (coverEntry && isImage(coverEntry.name) && !coverEntry.isDirectory) return coverEntry;
  }

  return entries
    .filter(entry => isImage(entry.name) && !entry.isDirectory)
    .sort((a, b) => {
      const aCover = /(^|[/_-])cover[^/]*\./i.test(a.name) ? 0 : 1;
      const bCover = /(^|[/_-])cover[^/]*\./i.test(b.name) ? 0 : 1;
      return aCover - bCover || naturalCompare(a.name, b.name);
    })[0] || null;
}

function imageMimeType(innerPath = '') {
  const ext = path.extname(innerPath).toLowerCase();
  if (ext === '.png') return 'image/png';
  if (ext === '.webp') return 'image/webp';
  if (ext === '.gif') return 'image/gif';
  if (ext === '.bmp') return 'image/bmp';
  return 'image/jpeg';
}

function isEpubCoverCompatibleMediaType(mediaType = '') {
  const cleanType = String(mediaType || '').split(';')[0].trim().toLowerCase();
  return cleanType === 'image/jpeg' || cleanType === 'image/png';
}

function findCompatibleEpubCoverAlternate(entries = [], coverEntry = null) {
  const coverName = normalizeArchivePath(coverEntry?.name || '');
  if (!coverName) return null;

  const coverDir = path.posix.dirname(coverName).toLowerCase();
  const coverStem = path.posix.basename(coverName, path.posix.extname(coverName)).toLowerCase();
  return entries.find(entry => {
    if (!entry || entry.isDirectory || !isImage(entry.name)) return false;
    if (!isEpubCoverCompatibleMediaType(imageMimeType(entry.name))) return false;
    const entryName = normalizeArchivePath(entry.name);
    return path.posix.dirname(entryName).toLowerCase() === coverDir
      && path.posix.basename(entryName, path.posix.extname(entryName)).toLowerCase() === coverStem;
  }) || null;
}

async function resolveEpubCompatibleCoverAsset(epubPackage = {}, opfXml = '', options = {}) {
  const coverEntry = findEpubCoverEntry(epubPackage.entries, epubPackage.opfPath, opfXml);
  if (!coverEntry) return null;

  const mediaType = imageMimeType(coverEntry.name);
  if (isEpubCoverCompatibleMediaType(mediaType)) return null;

  if (typeof options.normalizeEpubCoverImage === 'function') {
    const sourceBuffer = await readZipEntryFromFile(epubPackage.filePath, coverEntry, { maxBytes: 16 * 1024 * 1024 });
    const normalized = sourceBuffer
      ? await options.normalizeEpubCoverImage(sourceBuffer, coverEntry.name, mediaType)
      : null;
    if (normalized?.buffer && isEpubCoverCompatibleMediaType(normalized.mediaType)) {
      const sourceName = `cover${normalized.extension || imageExtensionFromMimeType(normalized.mediaType)}`;
      return {
        entryName: defaultEpubCoverEntryName(epubPackage, sourceName),
        mediaType: normalized.mediaType,
        buffer: normalized.buffer,
      };
    }
  }

  const alternate = findCompatibleEpubCoverAlternate(epubPackage.entries, coverEntry);
  return alternate
    ? {
        entryName: alternate.name,
        mediaType: imageMimeType(alternate.name),
        buffer: null,
      }
    : null;
}

function epubHrefFromEntry(opfPath = '', entryName = '') {
  const opfDir = path.posix.dirname(normalizeArchivePath(opfPath));
  const relative = path.posix.relative(opfDir, normalizeArchivePath(entryName));
  return relative || path.posix.basename(entryName);
}

function manifestItemMatchesEntry(item = {}, opfPath = '', entryName = '') {
  if (!item.href) return false;
  return normalizeArchivePath(resolveEpubHref(opfPath, item.href)).toLowerCase()
    === normalizeArchivePath(entryName).toLowerCase();
}

function existingManifestIds(opfXml = '') {
  return new Set(xmlStartTags(opfXml, 'item', { allowPrefix: true })
    .map(element => attrByLocalName(element.attrs, 'id'))
    .filter(Boolean));
}

function uniqueManifestId(opfXml = '', preferred = 'bookmanager-cover') {
  const ids = existingManifestIds(opfXml);
  if (!ids.has(preferred)) return preferred;
  for (let index = 2; index < 1000; index += 1) {
    const candidate = `${preferred}-${index}`;
    if (!ids.has(candidate)) return candidate;
  }
  return `${preferred}-${Date.now()}`;
}

function removeCoverImageProperty(tag = '') {
  return String(tag || '').replace(/\sproperties\s*=\s*(?:"([^"]*)"|'([^']*)')/i, (match, doubleValue, singleValue) => {
    const quote = doubleValue !== undefined ? '"' : "'";
    const value = doubleValue ?? singleValue ?? '';
    const nextTokens = String(value).split(/\s+/).filter(token => token && token !== 'cover-image');
    return nextTokens.length ? ` properties=${quote}${nextTokens.join(' ')}${quote}` : '';
  });
}

function tagAttributeValue(tag = '', attrName = '') {
  return attrByLocalName(parseXmlAttributes(tag), attrName);
}

function upsertTagAttribute(tag = '', attrName = '', value = '') {
  const escapedName = escapeRegExp(attrName);
  const attrPattern = new RegExp(`\\s${escapedName}\\s*=\\s*(?:"[^"]*"|'[^']*')`, 'i');
  if (attrPattern.test(tag)) {
    return tag.replace(attrPattern, ` ${attrName}="${encodeXml(value)}"`);
  }
  return tag.replace(/\s*\/?>$/, match => ` ${attrName}="${encodeXml(value)}"${match.trimStart()}`);
}

function addCoverImageProperty(tag = '') {
  const current = tagAttributeValue(tag, 'properties');
  const tokens = new Set(String(current || '').split(/\s+/).filter(Boolean));
  tokens.add('cover-image');
  return upsertTagAttribute(tag, 'properties', [...tokens].join(' '));
}

function updateMatchingManifestItem(opfXml = '', opfPath = '', entryName = '', targetId = '', mediaType = '') {
  const itemName = xmlNamePattern('item', { allowPrefix: true });
  let updated = false;
  const nextXml = String(opfXml || '').replace(new RegExp(`<(${itemName})\\b[^>]*\\/?>`, 'gi'), tag => {
    let nextTag = removeCoverImageProperty(tag);
    const attrs = parseXmlAttributes(tag);
    if (manifestItemMatchesEntry(attrs, opfPath, entryName)) {
      nextTag = upsertTagAttribute(nextTag, 'id', targetId);
      nextTag = upsertTagAttribute(nextTag, 'media-type', mediaType);
      nextTag = addCoverImageProperty(nextTag);
      updated = true;
    }
    return nextTag;
  });
  return { opfXml: nextXml, updated };
}

function removeManagedCoverMeta(opfXml = '') {
  const metaName = xmlNamePattern('meta', { allowPrefix: true });
  return String(opfXml || '')
    .replace(new RegExp(`\\s*<${metaName}\\b(?=[^>]*\\bname\\s*=\\s*(?:"cover"|'cover'))[^>]*\\/\\s*>\\s*`, 'gi'), '\n')
    .replace(new RegExp(`\\s*<(${metaName})\\b(?=[^>]*\\bname\\s*=\\s*(?:"cover"|'cover'))[^>]*>[\\s\\S]*?<\\/\\1>\\s*`, 'gi'), '\n');
}

function insertCoverMeta(opfXml = '', coverId = '') {
  const metadataMatch = xmlElementMatches(opfXml, 'metadata', { allowPrefix: true })[0] || null;
  const prefix = xmlElementPrefix(metadataMatch?.tagName || '');
  const metaLine = `        <${prefix}meta name="cover" content="${encodeXml(coverId)}" />`;
  if (!metadataMatch) return opfXml;
  return opfXml.replace(metadataMatch.closeTag, `${metaLine}\n    ${metadataMatch.closeTag}`);
}

function insertManifestItem(opfXml = '', opfPath = '', entryName = '', targetId = '', mediaType = '') {
  const manifestMatch = xmlElementMatches(opfXml, 'manifest', { allowPrefix: true })[0] || null;
  const packagePrefix = xmlElementPrefix(xmlStartTags(opfXml, 'package', { allowPrefix: true })[0]?.tagName || '');
  const manifestPrefix = xmlElementPrefix(manifestMatch?.tagName || '') || packagePrefix;
  const href = epubHrefFromEntry(opfPath, entryName);
  const itemLine = `        <${manifestPrefix}item id="${encodeXml(targetId)}" href="${encodeXml(href)}" media-type="${encodeXml(mediaType)}" properties="cover-image" />`;
  if (manifestMatch) {
    return opfXml.replace(manifestMatch.closeTag, `${itemLine}\n    ${manifestMatch.closeTag}`);
  }
  const manifestName = xmlNamePattern('manifest', { allowPrefix: true });
  const selfClosingManifestPattern = new RegExp(`<(${manifestName})\\b([^>]*)\\/\\s*>`, 'i');
  if (selfClosingManifestPattern.test(opfXml)) {
    return opfXml.replace(selfClosingManifestPattern, `<$1$2>\n${itemLine}\n    </$1>`);
  }
  const packageName = xmlNamePattern('package', { allowPrefix: true });
  return opfXml.replace(new RegExp(`</(${packageName})>`, 'i'), `    <${manifestPrefix}manifest>\n${itemLine}\n    </${manifestPrefix}manifest>\n</$1>`);
}

function updateEpubCoverReferences(opfXml = '', opfPath = '', entryName = '', mediaType = '') {
  const manifestItems = xmlStartTags(opfXml, 'item', { allowPrefix: true }).map(element => element.attrs);
  const existingItem = manifestItems.find(item => manifestItemMatchesEntry(item, opfPath, entryName));
  const targetId = attrByLocalName(existingItem, 'id') || uniqueManifestId(opfXml, 'cover-image');
  const updatedManifest = updateMatchingManifestItem(opfXml, opfPath, entryName, targetId, mediaType);
  const withManifestItem = updatedManifest.updated
    ? updatedManifest.opfXml
    : insertManifestItem(updatedManifest.opfXml, opfPath, entryName, targetId, mediaType);
  return insertCoverMeta(removeManagedCoverMeta(withManifestItem), targetId);
}

function isEpubHtmlEntry(entryName = '') {
  return /\.(?:xhtml|html|htm)$/i.test(normalizeArchivePath(entryName));
}

function manifestEntryName(item = {}, opfPath = '') {
  return item.href ? resolveEpubHref(opfPath, item.href) : '';
}

function isCoverPageManifestItem(item = {}, opfPath = '') {
  const id = attrByLocalName(item, 'id');
  const entryName = manifestEntryName(item, opfPath);
  return isEpubHtmlEntry(entryName) && (
    /(?:^|[-_])cover(?:[-_]|$)/i.test(id)
    || /(?:^|\/)(?:cover|frontcover|front-cover|bookmanager-cover)(?:[-_]?page)?\.(?:xhtml|html|htm)$/i.test(entryName)
  );
}

function findEpubCoverPageEntryName(opfXml = '', opfPath = '') {
  const manifestItems = xmlStartTags(opfXml, 'item', { allowPrefix: true }).map(element => element.attrs);
  const manifestById = new Map(manifestItems
    .map(item => [attrByLocalName(item, 'id'), item])
    .filter(([id]) => id));
  const guideCover = xmlStartTags(opfXml, 'reference', { allowPrefix: true })
    .map(element => element.attrs)
    .find(attrs => String(attrByLocalName(attrs, 'type') || '').toLowerCase() === 'cover' && attrs.href);
  const guideEntryName = guideCover ? resolveEpubHref(opfPath, guideCover.href) : '';
  if (isEpubHtmlEntry(guideEntryName)) return guideEntryName;

  const coverPageItem = manifestItems.find(item => isCoverPageManifestItem(item, opfPath));
  if (coverPageItem) return manifestEntryName(coverPageItem, opfPath);

  const spineIdrefs = xmlStartTags(opfXml, 'itemref', { allowPrefix: true })
    .map(element => attrByLocalName(element.attrs, 'idref'))
    .filter(Boolean);
  for (const idref of spineIdrefs) {
    const item = manifestById.get(idref);
    if (item && isCoverPageManifestItem(item, opfPath)) return manifestEntryName(item, opfPath);
  }

  return '';
}

function defaultEpubCoverPageEntryName(epubPackage = {}, opfXml = '') {
  const existingPage = findEpubCoverPageEntryName(opfXml || epubPackage.opfXml, epubPackage.opfPath);
  if (existingPage) return existingPage;

  const opfDir = path.posix.dirname(normalizeArchivePath(epubPackage.opfPath));
  const preferred = normalizeArchivePath(path.posix.join(opfDir, 'bookmanager-cover.xhtml'));
  if (!findArchiveEntry(epubPackage.entries, preferred)) return preferred;

  for (let index = 2; index < 1000; index += 1) {
    const candidate = normalizeArchivePath(path.posix.join(opfDir, `bookmanager-cover-${index}.xhtml`));
    if (!findArchiveEntry(epubPackage.entries, candidate)) return candidate;
  }

  return normalizeArchivePath(path.posix.join(opfDir, `bookmanager-cover-${Date.now()}.xhtml`));
}

function insertCoverPageManifestItem(opfXml = '', opfPath = '', entryName = '', targetId = '') {
  const manifestMatch = xmlElementMatches(opfXml, 'manifest', { allowPrefix: true })[0] || null;
  const packagePrefix = xmlElementPrefix(xmlStartTags(opfXml, 'package', { allowPrefix: true })[0]?.tagName || '');
  const manifestPrefix = xmlElementPrefix(manifestMatch?.tagName || '') || packagePrefix;
  const href = epubHrefFromEntry(opfPath, entryName);
  const itemLine = `        <${manifestPrefix}item id="${encodeXml(targetId)}" href="${encodeXml(href)}" media-type="application/xhtml+xml" />`;
  if (manifestMatch) {
    return opfXml.replace(manifestMatch.closeTag, `${itemLine}\n    ${manifestMatch.closeTag}`);
  }
  const manifestName = xmlNamePattern('manifest', { allowPrefix: true });
  const selfClosingManifestPattern = new RegExp(`<(${manifestName})\\b([^>]*)\\/\\s*>`, 'i');
  if (selfClosingManifestPattern.test(opfXml)) {
    return opfXml.replace(selfClosingManifestPattern, `<$1$2>\n${itemLine}\n    </$1>`);
  }
  const packageName = xmlNamePattern('package', { allowPrefix: true });
  return opfXml.replace(new RegExp(`</(${packageName})>`, 'i'), `    <${manifestPrefix}manifest>\n${itemLine}\n    </${manifestPrefix}manifest>\n</$1>`);
}

function upsertCoverPageManifestItem(opfXml = '', opfPath = '', entryName = '', targetId = '') {
  const itemName = xmlNamePattern('item', { allowPrefix: true });
  let updated = false;
  const nextXml = String(opfXml || '').replace(new RegExp(`<(${itemName})\\b[^>]*\\/?>`, 'gi'), tag => {
    const attrs = parseXmlAttributes(tag);
    if (!manifestItemMatchesEntry(attrs, opfPath, entryName)) return tag;
    updated = true;
    let nextTag = upsertTagAttribute(tag, 'id', targetId);
    nextTag = upsertTagAttribute(nextTag, 'media-type', 'application/xhtml+xml');
    return nextTag;
  });
  return updated ? nextXml : insertCoverPageManifestItem(nextXml, opfPath, entryName, targetId);
}

function removeSpineItemRef(opfXml = '', idref = '') {
  const itemRefName = xmlNamePattern('itemref', { allowPrefix: true });
  const escapedIdref = escapeRegExp(idref);
  return String(opfXml || '')
    .replace(new RegExp(`\\s*<${itemRefName}\\b(?=[^>]*\\bidref\\s*=\\s*(?:"${escapedIdref}"|'${escapedIdref}'))[^>]*\\/\\s*>\\s*`, 'gi'), '\n')
    .replace(new RegExp(`\\s*<(${itemRefName})\\b(?=[^>]*\\bidref\\s*=\\s*(?:"${escapedIdref}"|'${escapedIdref}'))[^>]*>[\\s\\S]*?<\\/\\1>\\s*`, 'gi'), '\n');
}

function ensureCoverPageSpineItem(opfXml = '', coverPageId = '') {
  const withoutExisting = removeSpineItemRef(opfXml, coverPageId);
  const spineMatch = xmlElementMatches(withoutExisting, 'spine', { allowPrefix: true })[0] || null;
  const packagePrefix = xmlElementPrefix(xmlStartTags(withoutExisting, 'package', { allowPrefix: true })[0]?.tagName || '');
  const spinePrefix = xmlElementPrefix(spineMatch?.tagName || '') || packagePrefix;
  const itemRefLine = `        <${spinePrefix}itemref idref="${encodeXml(coverPageId)}" linear="yes" />`;

  if (spineMatch) {
    return withoutExisting.replace(spineMatch.openTag, `${spineMatch.openTag}\n${itemRefLine}`);
  }

  const spineName = xmlNamePattern('spine', { allowPrefix: true });
  const selfClosingSpinePattern = new RegExp(`<(${spineName})\\b([^>]*)\\/\\s*>`, 'i');
  if (selfClosingSpinePattern.test(withoutExisting)) {
    return withoutExisting.replace(selfClosingSpinePattern, `<$1$2>\n${itemRefLine}\n    </$1>`);
  }

  const manifestMatch = xmlElementMatches(withoutExisting, 'manifest', { allowPrefix: true })[0] || null;
  if (manifestMatch) {
    return withoutExisting.replace(manifestMatch.closeTag, `${manifestMatch.closeTag}\n    <${spinePrefix}spine>\n${itemRefLine}\n    </${spinePrefix}spine>`);
  }

  const packageName = xmlNamePattern('package', { allowPrefix: true });
  return withoutExisting.replace(new RegExp(`</(${packageName})>`, 'i'), `    <${spinePrefix}spine>\n${itemRefLine}\n    </${spinePrefix}spine>\n</$1>`);
}

function removeGuideCoverReferences(opfXml = '') {
  const referenceName = xmlNamePattern('reference', { allowPrefix: true });
  return String(opfXml || '')
    .replace(new RegExp(`\\s*<${referenceName}\\b(?=[^>]*\\btype\\s*=\\s*(?:"cover"|'cover'))[^>]*\\/\\s*>\\s*`, 'gi'), '\n')
    .replace(new RegExp(`\\s*<(${referenceName})\\b(?=[^>]*\\btype\\s*=\\s*(?:"cover"|'cover'))[^>]*>[\\s\\S]*?<\\/\\1>\\s*`, 'gi'), '\n');
}

function ensureCoverPageGuideReference(opfXml = '', opfPath = '', coverPageEntryName = '') {
  const withoutExisting = removeGuideCoverReferences(opfXml);
  const guideMatch = xmlElementMatches(withoutExisting, 'guide', { allowPrefix: true })[0] || null;
  const packagePrefix = xmlElementPrefix(xmlStartTags(withoutExisting, 'package', { allowPrefix: true })[0]?.tagName || '');
  const guidePrefix = xmlElementPrefix(guideMatch?.tagName || '') || packagePrefix;
  const href = epubHrefFromEntry(opfPath, coverPageEntryName);
  const referenceLine = `        <${guidePrefix}reference type="cover" title="Cover" href="${encodeXml(href)}" />`;

  if (guideMatch) {
    return withoutExisting.replace(guideMatch.openTag, `${guideMatch.openTag}\n${referenceLine}`);
  }

  const guideName = xmlNamePattern('guide', { allowPrefix: true });
  const selfClosingGuidePattern = new RegExp(`<(${guideName})\\b([^>]*)\\/\\s*>`, 'i');
  if (selfClosingGuidePattern.test(withoutExisting)) {
    return withoutExisting.replace(selfClosingGuidePattern, `<$1$2>\n${referenceLine}\n    </$1>`);
  }

  const spineMatch = xmlElementMatches(withoutExisting, 'spine', { allowPrefix: true })[0] || null;
  if (spineMatch) {
    return withoutExisting.replace(spineMatch.closeTag, `${spineMatch.closeTag}\n    <${guidePrefix}guide>\n${referenceLine}\n    </${guidePrefix}guide>`);
  }

  const packageName = xmlNamePattern('package', { allowPrefix: true });
  return withoutExisting.replace(new RegExp(`</(${packageName})>`, 'i'), `    <${guidePrefix}guide>\n${referenceLine}\n    </${guidePrefix}guide>\n</$1>`);
}

function updateEpubCoverPageReferences(opfXml = '', opfPath = '', coverPageEntryName = '') {
  const manifestItems = xmlStartTags(opfXml, 'item', { allowPrefix: true }).map(element => element.attrs);
  const existingItem = manifestItems.find(item => manifestItemMatchesEntry(item, opfPath, coverPageEntryName));
  const coverPageId = attrByLocalName(existingItem, 'id') || uniqueManifestId(opfXml, 'bookmanager-cover-page');
  let nextXml = upsertCoverPageManifestItem(opfXml, opfPath, coverPageEntryName, coverPageId);
  nextXml = ensureCoverPageSpineItem(nextXml, coverPageId);
  nextXml = ensureCoverPageGuideReference(nextXml, opfPath, coverPageEntryName);
  return { opfXml: nextXml, coverPageId };
}

function buildEpubCoverPageXml(coverPageEntryName = '', coverImageEntryName = '', options = {}) {
  const href = path.posix.relative(
    path.posix.dirname(normalizeArchivePath(coverPageEntryName)),
    normalizeArchivePath(coverImageEntryName),
  ) || path.posix.basename(coverImageEntryName);
    const imageHref = options.encodeHref ? href.split('/').map(encodeURIComponent).join('/') : href;
  return [
    '<?xml version="1.0" encoding="utf-8"?>',
    '<!DOCTYPE html>',
    '<html xmlns="http://www.w3.org/1999/xhtml">',
    '<head>',
    '    <title>Cover</title>',
    ...(options.inlineStyles ? [] : [
        '    <style type="text/css">',
        '        html, body { margin: 0; padding: 0; }',
        '        body { text-align: center; }',
        '        img { max-width: 100%; height: auto; }',
        '    </style>',
    ]),
    '</head>',
    options.inlineStyles ? '<body style="margin: 0; padding: 0; text-align: center;">' : '<body>',
    `    <img src="${encodeXml(imageHref)}" alt="Cover"${options.inlineStyles ? ' style="max-width: 100%; height: auto;"' : ''} />`,
    '</body>',
    '</html>',
    '',
  ].join('\n');
}

function defaultEpubCoverEntryName(epubPackage, sourceName = '') {
  const ext = path.extname(sourceName).toLowerCase() || '.jpg';
  const coverEntry = findEpubCoverEntry(epubPackage.entries, epubPackage.opfPath, epubPackage.opfXml);
  if (coverEntry && path.extname(coverEntry.name).toLowerCase() === ext) return coverEntry.name;
  const opfDir = path.posix.dirname(normalizeArchivePath(epubPackage.opfPath));
  const conventionalName = normalizeArchivePath(path.posix.join(opfDir, 'images', `cover${ext}`));
  if (!findArchiveEntry(epubPackage.entries, conventionalName)) return conventionalName;
  return normalizeArchivePath(path.posix.join(opfDir, 'images', `bookmanager-cover${ext}`));
}

async function readEpubPackage(filePath) {
  const entries = await listZipEntriesFromFile(filePath);
  if (!entries.length) return null;

  const containerEntry = findArchiveEntry(entries, 'META-INF/container.xml');
  let opfPath = '';
  if (containerEntry) {
    const containerBuffer = await readZipEntryFromFile(filePath, containerEntry, { maxBytes: 1024 * 1024 });
    const containerXml = containerBuffer ? containerBuffer.toString('utf8') : '';
    const rootfiles = [...String(containerXml || '').matchAll(/<rootfile\b[^>]*>/gi)]
      .map(match => parseXmlAttributes(match[0]))
      .filter(attrs => attrs['full-path']);
    const rootfile = rootfiles.find(attrs => String(attrs['media-type'] || '').toLowerCase() === EPUB_PACKAGE_MIME)
      || rootfiles[0];
    opfPath = normalizeArchivePath(rootfile?.['full-path'] || '');
  }

  const opfEntry = (opfPath ? findArchiveEntry(entries, opfPath) : null)
    || entries.find(entry => !entry.isDirectory && path.extname(entry.name).toLowerCase() === '.opf')
    || null;
  if (!opfEntry) return null;

  const opfBuffer = await readZipEntryFromFile(filePath, opfEntry, { maxBytes: 8 * 1024 * 1024 });
  if (!opfBuffer) return null;
  return {
    filePath,
    entries,
    opfEntry,
    opfPath: opfEntry.name,
    opfXml: opfBuffer.toString('utf8'),
  };
}

async function analyzeEpubFile(filePath, options = {}) {
  const epubPackage = await readEpubPackage(filePath);
  if (!epubPackage) return { metadata: {}, coverDataUrl: '', hasMetadata: false };

  const metadata = parseEpubMetadata(epubPackage.opfXml);
  let coverDataUrl = '';
  if (options.includeCover !== false) {
    const coverEntry = findEpubCoverEntry(epubPackage.entries, epubPackage.opfPath, epubPackage.opfXml);
    const coverBuffer = coverEntry
      ? await readZipEntryFromFile(epubPackage.filePath, coverEntry, { maxBytes: 16 * 1024 * 1024 })
      : null;
    if (coverBuffer) coverDataUrl = imageDataUrl(coverBuffer, coverEntry.name);
  }
  return {
    metadata,
    coverDataUrl,
    hasMetadata: Boolean(metadataInnerXml(epubPackage.opfXml)),
  };
}

export async function listMetadataEpubImages(filePath) {
  const epubPackage = await readEpubPackage(filePath);
  if (!epubPackage) return { images: [], coverEntryName: '' };
  const coverEntry = findEpubCoverEntry(epubPackage.entries, epubPackage.opfPath, epubPackage.opfXml);
  const images = epubPackage.entries
    .filter(entry => !entry.isDirectory && isImage(entry.name))
    .sort((a, b) => naturalCompare(a.name, b.name))
    .map(entry => ({
      name: entry.name,
      label: path.posix.basename(entry.name),
      size: entry.uncompressedSize || entry.size || 0,
      isCover: coverEntry?.name === entry.name,
    }));
  return {
    images,
    coverEntryName: coverEntry?.name || '',
  };
}

export async function loadMetadataEpubImage(filePath, entryName) {
  const epubPackage = await readEpubPackage(filePath);
  if (!epubPackage || !entryName) return '';
  const entry = findArchiveEntry(epubPackage.entries, entryName);
  if (!entry || entry.isDirectory || !isImage(entry.name)) return '';
  const buffer = await readZipEntryFromFile(filePath, entry, { maxBytes: MAX_METADATA_COVER_BYTES });
  return buffer ? imageDataUrl(buffer, entry.name) : '';
}

export async function loadMetadataImageFile(filePath) {
  const asset = await loadImageAssetFromFile(filePath);
  return asset ? imageDataUrl(asset.buffer, asset.imageName, asset.mimeType) : '';
}

async function loadImageAssetFromFile(filePath, source = 'file') {
  if (!filePath || !isImage(filePath)) return null;
  try {
    const stat = await fsp.stat(filePath);
    if (!stat.isFile() || stat.size <= 0 || stat.size > MAX_METADATA_COVER_BYTES) return null;
    const buffer = await fsp.readFile(filePath);
    const mimeType = detectImageMimeType(buffer);
    if (!mimeType || mimeType !== supportedImageMimeTypeForPath(filePath)) return null;
    return {
      buffer,
      imageName: path.basename(filePath),
      mimeType,
      source,
    };
  } catch {
    return null;
  }
}

async function isUsableImageFile(filePath = '') {
  return Boolean(await loadImageAssetFromFile(filePath, 'validation'));
}

async function loadAudioCoverOverrideAsset(filePath, options = {}) {
  let record = options.libraryRecord || null;
  let libraryDb = null;
  let shouldClose = false;
  if (!record && (options.libraryDb || options.dbPath)) {
    ({ libraryDb, shouldClose } = await createLibraryDbHandle(options));
    try {
      record = await libraryDb?.getFileInfo(filePath).catch(() => null);
    } finally {
      if (shouldClose) await libraryDb?.close();
    }
  }
  const overridePath = String(record?.cover_override_path || '').trim();
  return overridePath ? loadImageAssetFromFile(overridePath, 'override') : null;
}

export async function loadMetadataCoverAsset(filePath, options = {}) {
  if (!filePath) return null;
    if (isTextMetadataPath(filePath)) {
        const { libraryDb, shouldClose } = await createLibraryDbHandle(options);
        try {
            const stored = await resolveTextMetadata(filePath, { libraryDb });
            return stored?.coverPath ? await loadImageAssetFromFile(stored.coverPath, 'database') : null;
        } finally {
            if (shouldClose) await libraryDb.close();
        }
    }
  if (isAudioPath(filePath)) {
    if (options.ignoreAudioCoverOverride !== true) {
      const overrideAsset = await loadAudioCoverOverrideAsset(filePath, options);
      if (overrideAsset) return overrideAsset;
    }
    const audio = await readAudioMetadata(filePath, { includeCover: true });
    if (!audio.artwork?.buffer) return null;
    return {
      buffer: Buffer.from(audio.artwork.buffer),
      imageName: audio.imageName || `cover${imageExtensionFromMimeType(audio.artwork.mimeType) || '.jpg'}`,
      mimeType: audio.artwork.mimeType || 'image/jpeg',
      source: 'embedded',
    };
  }
  if (isDocument(filePath) && !isEpub(filePath) && !isPdf(filePath)) return null;
  const sevenZExe = options.sevenZExe;
  if (isEpub(filePath)) {
    const epubPackage = await readEpubPackage(filePath);
    if (!epubPackage) return null;
    const coverEntry = findEpubCoverEntry(epubPackage.entries, epubPackage.opfPath, epubPackage.opfXml);
    if (!coverEntry) return null;
    const coverBuffer = await readZipEntryFromFile(epubPackage.filePath, coverEntry, { maxBytes: MAX_METADATA_COVER_BYTES });
    return coverBuffer ? {
      buffer: coverBuffer,
      imageName: coverEntry.name,
      mimeType: imageMimeType(coverEntry.name),
      source: 'embedded',
    } : null;
  }
  if (isPdf(filePath)) {
    const overrideAsset = await loadAudioCoverOverrideAsset(filePath, options);
    if (overrideAsset) return overrideAsset;
    const cover = await extractPdfCoverImage(filePath).catch(() => null);
    return cover?.buffer ? {
      buffer: cover.buffer,
      imageName: cover.imageName,
      mimeType: imageMimeType(cover.imageName),
      source: 'embedded',
    } : null;
  }

  const entries = await listArchiveEntries(filePath, sevenZExe);
  const imageEntry = entries
    .filter(entry => !entry.isDir && isImage(entry.name))
    .sort((a, b) => compareComicPageNames(a.name, b.name))[0];
  if (!imageEntry) return null;
  try {
    const buffer = await extractArchiveFile(filePath, imageEntry.name, sevenZExe, { maxBytes: MAX_METADATA_COVER_BYTES });
    return buffer ? {
      buffer,
      imageName: imageEntry.name,
      mimeType: imageMimeType(imageEntry.name),
      source: 'embedded',
    } : null;
  } catch {
    return null;
  }
}

export async function loadMetadataCover(filePath, options = {}) {
  const asset = await loadMetadataCoverAsset(filePath, options);
  return asset ? imageDataUrl(asset.buffer, asset.imageName, asset.mimeType) : '';
}

export function parseComicInfo(xmlText) {
    return parseComicInfoXml(xmlText);
}

export function createComicInfoXml(metadata = {}, existingXml = '') {
    return serializeComicInfoXml(metadata, existingXml);
}

function imageDataUrl(buffer, innerPath, explicitMimeType = '') {
  const mime = explicitMimeType || imageMimeType(innerPath);
  return `data:${mime};base64,${buffer.toString('base64')}`;
}

function inferMetadataFromFilename(filePath, pageCount, options = {}) {
  const filename = path.basename(filePath, path.extname(filePath));
  const volumeMatch = filename.match(/(?:v|vol\.?|volume|\s)(\d+(?:\.\d+)?)(?:권)?/i);
  const title = filename.replace(/\.(zip|cbz|cbr|rar|7z)$/i, '').trim();
  const bookType = options.bookType || resolveBookType({ path: filePath });
  const languageISO = normalizeLanguageIso(options.languageISO || options.defaultLanguageISO || options.lang || 'ko');
  if (bookType === 'audio') {
    return {
      Title: title,
      Series: '',
      Writer: '',
      Format: 'Audiobook',
      LanguageISO: languageISO,
    };
  }
  if (bookType === 'book' || bookType === 'pdf') {
    return {
      Series: title.replace(/\s*(?:v|vol\.?|volume)?\s*\d+(?:\.\d+)?권?\s*$/i, '').trim() || title,
      Title: title,
      Volume: normalizeEpubSeriesNumber(volumeMatch?.[1] || ''),
      PageCount: pageCount ? String(pageCount) : '',
      Manga: '',
      Format: bookType === 'pdf' ? 'PDF' : 'Novel',
      LanguageISO: languageISO,
    };
  }
  return {
    Series: title.replace(/\s*(?:v|vol\.?|volume)?\s*\d+(?:\.\d+)?권?\s*$/i, '').trim() || title,
    Title: title,
    Volume: volumeMatch?.[1] || '',
    PageCount: pageCount ? String(pageCount) : '',
    Manga: '',
    Format: 'Manga',
    LanguageISO: 'ko',
  };
}

function metadataPublishDate(metadata = {}) {
  return [
    metadata.Year,
    metadata.Month ? String(metadata.Month).padStart(2, '0') : '',
    metadata.Day ? String(metadata.Day).padStart(2, '0') : '',
  ].filter(Boolean).join('-');
}

function metadataFromAudioAnalysis(audio = {}) {
  if (!audio) return {};
  const metadata = {
    CommunityRating: audio.rating || '',
    Title: audio.title || '',
    Series: audio.series || audio.grouping || audio.album || '',
    Writer: audio.artist || '',
    Album: audio.album || '',
    AlbumArtist: audio.albumArtist || '',
    Composer: audio.composer || '',
    Publisher: audio.publisher || '',
    Summary: audio.description || '',
    Genre: audio.genre || '',
    Tags: Array.isArray(audio.genres) ? audio.genres.join(', ') : audio.tags || '',
    Year: audio.year ?? '',
    TrackNumber: audio.trackNumber ?? '',
    TrackTotal: audio.trackTotal ?? '',
    DiscNumber: audio.discNumber ?? '',
    DiscTotal: audio.discTotal ?? '',
    DurationSeconds: audio.durationSeconds ?? '',
    Bitrate: audio.bitrateBitsPerSecond ?? '',
    SampleRate: audio.sampleRateHz ?? '',
    Codec: audio.codec || '',
    Container: audio.container || '',
    Channels: audio.channels ?? '',
    MimeType: audio.mimeType || '',
    Format: 'Audiobook',
  };
  return Object.fromEntries(
    Object.entries(metadata).filter(([, value]) => value !== '' && value !== null && value !== undefined),
  );
}

function metadataFromLibraryRecord(record = {}, options = {}) {
  if (!record) return {};
  const [publishYear = '', publishMonth = '', publishDay = ''] = String(record.publish_date || '').split('-');
  const metadata = {
    Title: record.title || '',
    Series: record.series || '',
    SeriesGroup: record.series_group || '',
    Volume: record.volume || '',
    Number: record.number || '',
    Writer: record.writer || record.creators || '',
    Penciller: record.penciller || '',
    Inker: record.inker || '',
    Colorist: record.colorist || '',
    Letterer: record.letterer || '',
    CoverArtist: record.cover_artist || '',
    Editor: record.editor || '',
    Publisher: record.publisher || '',
    Imprint: record.imprint || '',
    Genre: record.genre || '',
    Tags: record.tags || '',
    Summary: record.summary || '',
    Notes: record.notes || '',
    Rights: record.notes || '',
    Web: record.web || '',
    ISBN: record.isbn || '',
    ...(record.book_type === 'comic' ? { GTIN: record.isbn || '' } : {}),
    Characters: record.characters || '',
    Teams: record.teams || '',
    Locations: record.locations || '',
    StoryArc: record.story_arc || '',
    PageCount: record.page_count || '',
    Count: record.volume_count || '',
    LanguageISO: record.language || '',
    Format: record.format || '',
    Manga: record.manga || '',
    AgeRating: record.age_rating || '',
    CommunityRating: record.rating || '',
    Creator: record.creators || '',
    Producer: record.creators || '',
    Year: publishYear,
    Month: publishMonth,
    Day: publishDay,
    Album: record.album || '',
    AlbumArtist: record.album_artist || '',
    Composer: record.composer || '',
    DurationSeconds: record.duration_seconds ?? '',
    Bitrate: record.bitrate ?? '',
    SampleRate: record.sample_rate ?? '',
    Codec: record.codec || '',
    Container: record.container || '',
    Channels: record.channels ?? '',
    TrackNumber: record.track_number ?? '',
    TrackTotal: record.track_total ?? '',
    DiscNumber: record.disc_number ?? '',
    DiscTotal: record.disc_total ?? '',
    MimeType: record.mime_type || '',
  };
  if (options.preserveEmpty === true) return metadata;
  return Object.fromEntries(
    Object.entries(metadata).filter(([, value]) => String(value || '').trim() !== ''),
  );
}

function metadataToLibraryRecord(item = {}) {
  const metadata = item.metadata || {};
  const filePath = item.filepath || item.path || '';
  const bookType = resolveBookType({ path: filePath });
  return {
    path: filePath,
    ext: path.extname(filePath).toLowerCase(),
    title: metadata.Title || '',
    series: metadata.Series || '',
    series_group: metadata.SeriesGroup || '',
    volume: bookType === 'audio' ? metadata.DiscNumber || '' : metadata.Volume || '',
    number: bookType === 'audio' ? metadata.TrackNumber || '' : metadata.Number || '',
    writer: metadata.Writer || '',
    creators: [metadata.Creator, metadata.Producer, metadata.Writer, metadata.Editor].filter(Boolean).join(', '),
    penciller: metadata.Penciller || '',
    inker: metadata.Inker || '',
    colorist: metadata.Colorist || '',
    letterer: metadata.Letterer || '',
    cover_artist: metadata.CoverArtist || '',
    editor: metadata.Editor || '',
    publisher: metadata.Publisher || '',
    imprint: metadata.Imprint || '',
    genre: metadata.Genre || '',
    volume_count: bookType === 'audio' ? metadata.DiscTotal || '' : metadata.Count || '',
    page_count: metadata.PageCount || '',
    format: metadata.Format || '',
    manga: metadata.Manga || '',
    language: metadata.LanguageISO || '',
    rating: metadata.CommunityRating || '',
    age_rating: metadata.AgeRating || '',
    publish_date: metadataPublishDate(metadata),
    summary: metadata.Summary || '',
    characters: metadata.Characters || '',
    teams: metadata.Teams || '',
    locations: metadata.Locations || '',
    story_arc: metadata.StoryArc || '',
    tags: metadata.Tags || '',
    notes: metadata.Rights || metadata.Notes || '',
    web: metadata.Web || '',
    isbn: (bookType === 'comic' ? metadata.GTIN : metadata.ISBN) || '',
    book_type: bookType,
    album: metadata.Album || metadata.Series || '',
    album_artist: metadata.AlbumArtist || '',
    composer: metadata.Composer || '',
    duration_seconds: metadata.DurationSeconds ?? '',
    bitrate: metadata.Bitrate ?? '',
    sample_rate: metadata.SampleRate ?? '',
    codec: metadata.Codec || '',
    container: metadata.Container || '',
    channels: metadata.Channels ?? '',
    track_number: metadata.TrackNumber ?? '',
    track_total: metadata.TrackTotal ?? '',
    disc_number: metadata.DiscNumber ?? '',
    disc_total: metadata.DiscTotal ?? '',
    mime_type: metadata.MimeType || '',
    ...(bookType === 'audio' ? { has_metadata: 1, metadata_override: 1 } : {}),
  };
}

function withErrorStage(error, stage) {
    const original = error instanceof Error ? error : new Error(String(error));
    if (!original.telemetryStage) original.telemetryStage = stage;
    return original;
}

async function closeMetadataDatabase(libraryDb, shouldClose, operationError) {
    if (!shouldClose) return;
    try {
        await libraryDb?.close();
    } catch (error) {
        if (!operationError) throw withErrorStage(error, 'cleanup');
    }
}

async function createLibraryDbHandle(options = {}) {
  if (options.libraryDb) return { libraryDb: options.libraryDb, shouldClose: false };
  if (!options.dbPath) return { libraryDb: null, shouldClose: false };
  const { LibraryDB } = await import('../database/library_db.js');
  return { libraryDb: new LibraryDB({ dbPath: options.dbPath }), shouldClose: true };
}

function isManagedAudioCoverPath(filePath = '', thumbnailDir = '') {
  if (!filePath || !thumbnailDir) return false;
  const resolvedDir = path.resolve(thumbnailDir);
  const resolvedPath = path.resolve(filePath);
  const relativePath = path.relative(resolvedDir, resolvedPath);
  return Boolean(
    relativePath
    && !relativePath.startsWith('..')
    && !path.isAbsolute(relativePath)
    && path.basename(resolvedPath).startsWith(AUDIO_COVER_OVERRIDE_PREFIX),
  );
}

async function removeManagedAudioCover(filePath = '', thumbnailDir = '') {
  if (!isManagedAudioCoverPath(filePath, thumbnailDir)) return;
  await fsp.rm(path.resolve(filePath), { force: true }).catch(() => {});
}

async function discardPreviousAudioThumbnail(filePath = '', thumbnailDir = '', refreshedPath = '') {
  if (!filePath || !thumbnailDir) return;
  const resolvedDirectory = path.resolve(thumbnailDir);
  const resolvedThumbnail = path.resolve(filePath);
  const resolvedRefreshed = refreshedPath ? path.resolve(refreshedPath) : '';
  const relativePath = path.relative(resolvedDirectory, resolvedThumbnail);
  if (
    !relativePath
    || relativePath.startsWith('..')
    || path.isAbsolute(relativePath)
    || resolvedThumbnail === resolvedRefreshed
  ) return;
  await fsp.rm(resolvedThumbnail, { force: true }).catch(() => {});
}

async function resolveEmbeddedAudioCoverChange(item, existing = {}, options = {}) {
  const coverChange = item.audioCoverChange || null;
  const changeType = String(coverChange?.type || '').trim().toLowerCase();
  if (!changeType) return null;

  const previousPath = String(existing?.cover_override_path || '').trim();
  const previousThumbnailPath = String(existing?.thumb_path || '').trim();
  if (changeType === 'reset') {
    return {
      changeType,
      previousPath,
      previousThumbnailPath,
      cover: null,
    };
  }
  if (changeType !== 'file') {
    throw new Error(`Unsupported audiobook cover change: ${changeType}`);
  }

  const sourcePath = String(coverChange.filePath || coverChange.path || '').trim();
  const sourceAsset = await loadImageAssetFromFile(sourcePath, 'replacement');
  if (!sourceAsset) throw new Error('The selected audiobook cover is not a supported image file.');

  let buffer = sourceAsset.buffer;
  let mimeType = sourceAsset.mimeType;
  if (!['image/jpeg', 'image/png'].includes(mimeType)) {
    if (typeof options.normalizeEpubCoverImage !== 'function') {
      throw new Error('Audiobook covers must be JPEG or PNG images.');
    }
    const normalized = await options.normalizeEpubCoverImage(buffer, sourcePath, mimeType);
    buffer = normalized?.buffer ? Buffer.from(normalized.buffer) : null;
    mimeType = String(normalized?.mimeType || normalized?.mediaType || '').trim().toLowerCase();
  }

  const detectedMimeType = buffer ? detectImageMimeType(buffer) : '';
  if (!buffer?.length || !['image/jpeg', 'image/png'].includes(mimeType) || detectedMimeType !== mimeType) {
    throw new Error('The selected audiobook cover could not be converted to JPEG or PNG.');
  }

  return {
    changeType,
    previousPath,
    previousThumbnailPath,
    cover: {
      buffer,
      mimeType,
      description: path.basename(sourcePath),
    },
  };
}

async function persistWrittenAudioMetadata(item, filePath, audio, existing, coverChange, libraryDb) {
  if (!libraryDb) return;
  const stat = await fsp.stat(filePath);
  const actualItem = {
    ...item,
    filepath: filePath,
    path: filePath,
    metadata: metadataFromAudioAnalysis(audio),
  };
  await libraryDb.upsertFileInfo({
    ...(existing || {}),
    ...metadataToLibraryRecord(actualItem),
    ...(coverChange ? {
      cover_override_path: '',
      thumb_path: '',
    } : {}),
    has_metadata: audio.has_metadata === true ? 1 : 0,
    metadata_override: 0,
    mtime: stat.mtimeMs / 1000,
    size: stat.size,
  });
}

async function restoreAudioSourceAfterFailure(filePath, sourceHoldingPath, error) {
  try {
    await fsp.rm(filePath, { force: true });
    await fsp.rename(sourceHoldingPath, filePath);
  } catch (rollbackError) {
    const combined = new Error(`${error.message}; audio rollback failed: ${rollbackError.message}`);
    combined.cause = error;
    throw combined;
  }
  throw error;
}

async function createAudioRollbackFile(filePath, sourceHoldingPath) {
  await fsp.rm(sourceHoldingPath, { force: true }).catch(() => {});
  try {
    await fsp.link(filePath, sourceHoldingPath);
  } catch {
    await copyAudioFileForEditing(filePath, sourceHoldingPath);
  }
}

async function copyAudioFileForEditing(sourcePath, destinationPath) {
  if (process.platform !== 'darwin') {
    await fsp.copyFile(sourcePath, destinationPath);
    return;
  }

  await new Promise((resolve, reject) => {
    const child = spawn('/bin/cp', ['-p', sourcePath, destinationPath], {
      windowsHide: true,
      stdio: ['ignore', 'ignore', 'pipe'],
    });
    let stderr = '';
    child.stderr.on('data', data => {
      stderr += data.toString();
    });
    child.on('error', reject);
    child.on('close', code => {
      if (code === 0) resolve();
      else reject(new Error(stderr.trim() || `/bin/cp exited with ${code}`));
    });
  });
}

function existingAudioSourcePath(requestedPath, existing = {}) {
  const storedPath = String(existing?.path || existing?.filepath || '').trim();
  if (!storedPath || !fs.existsSync(storedPath)) return requestedPath;
  const requestedResolved = path.resolve(requestedPath);
  const storedResolved = path.resolve(storedPath);
  const samePath = process.platform === 'darwin'
    ? requestedResolved.normalize('NFC') === storedResolved.normalize('NFC')
    : requestedResolved === storedResolved;
  return samePath ? storedPath : requestedPath;
}

async function writeAudioMetadataItem(item, requestedPath, token, options = {}) {
  if (!isAudioMetadataWriteSupported(requestedPath)) {
    throw new Error(taskText(options.lang, 'metadata_audio_write_unsupported'));
  }

  const { libraryDb, shouldClose } = await createLibraryDbHandle(options);
  let existing = null;
  let filePath = requestedPath;
  let tempPath = '';
  let sourceHoldingPath = '';
  let stage = 'prepare';
  let operationError;
  try {
    existing = await libraryDb?.getFileInfo(requestedPath).catch(() => null);
    filePath = existingAudioSourcePath(requestedPath, existing);
    const extension = path.extname(filePath);
    tempPath = path.join(
      path.dirname(filePath),
      `.${path.basename(filePath, extension)}.bookmanager_metadata_${token}${extension}`,
    );
    sourceHoldingPath = `${filePath}.bookmanager.metadata.${token}.old`;
    stage = 'write-metadata';
    const coverChange = await resolveEmbeddedAudioCoverChange(item, existing, options);
    stage = 'direct-copy';
    await copyAudioFileForEditing(filePath, tempPath);
    stage = 'write-metadata';
    const writeResult = await writeAudioMetadataFile(tempPath, item.metadata || {}, {
      cover: coverChange?.cover || null,
    });
    if (options.shouldCancel?.()) return { cancelled: true };

    if (options.backup_on) {
      stage = 'backup';
      await createMetadataBackup(filePath, path.extname(filePath), token);
    }

    stage = 'write-output';
    await createAudioRollbackFile(filePath, sourceHoldingPath);
    try {
      await fsp.rename(tempPath, filePath);
      stage = 'write-database';
      await persistWrittenAudioMetadata(
        item,
        filePath,
        writeResult.metadata,
        existing,
        coverChange,
        libraryDb,
      );
    } catch (error) {
      await restoreAudioSourceAfterFailure(filePath, sourceHoldingPath, withErrorStage(error, stage));
    }

    await fsp.rm(sourceHoldingPath, { force: true }).catch(error => {
      console.warn(`[Metadata] Previous audio source cleanup failed: ${sourceHoldingPath}`, error.message);
    });
    if (coverChange?.previousPath) {
      await removeManagedAudioCover(coverChange.previousPath, options.thumbnailDir);
    }
    const refreshedPreview = await refreshChangedAudioCoverThumbnail(item, filePath, options);
    if (refreshedPreview && coverChange?.previousThumbnailPath) {
      await discardPreviousAudioThumbnail(
        coverChange.previousThumbnailPath,
        options.thumbnailDir,
        refreshedPreview.thumb_path || refreshedPreview.thumbnail || '',
      );
    }
    return { cancelled: false };
  } catch (error) {
    operationError = withErrorStage(error, stage);
    throw operationError;
  } finally {
    if (tempPath) await fsp.rm(tempPath, { force: true }).catch(() => {});
    if (sourceHoldingPath && fs.existsSync(sourceHoldingPath)) {
      if (!fs.existsSync(filePath)) {
        await fsp.rename(sourceHoldingPath, filePath).catch(() => {});
      } else {
        await fsp.rm(sourceHoldingPath, { force: true }).catch(() => {});
      }
    }
    await closeMetadataDatabase(libraryDb, shouldClose, operationError);
  }
}

async function persistDocumentMetadata(item, options = {}) {
  const { libraryDb, shouldClose } = await createLibraryDbHandle(options);
  if (!libraryDb) throw new Error(taskText(options.lang, 'metadata_document_write_unsupported'));
  let operationError;
  try {
    const filePath = item.filepath || item.path || '';
    const stat = await fsp.stat(filePath);
    const existing = await libraryDb.getFileInfo(filePath).catch(() => null);
    const invalidateThumbnail = isEpub(filePath) && Boolean(item.epubCoverChange);
    const isComic = resolveBookType({ path: filePath }) === 'comic';
    const storedItem = isComic
        ? { ...item, metadata: (await readExistingComicMetadata(filePath, options.sevenZExe))?.metadata || {} }
        : item;
    await libraryDb.upsertFileInfo({
      ...(existing || {}),
      ...metadataToLibraryRecord(storedItem),
      ...(isComic ? { comicinfo_version: COMICINFO_CACHE_VERSION, has_metadata: 1 } : {}),
      ...(invalidateThumbnail ? { thumb_path: '' } : {}),
      mtime: stat.mtimeMs / 1000,
      size: stat.size,
    });
    return { coverChanged: false };
  } catch (error) {
    operationError = withErrorStage(error, 'write-database');
    throw operationError;
  } finally {
    await closeMetadataDatabase(libraryDb, shouldClose, operationError);
  }
}

async function persistDocumentMetadataIfPossible(item, options = {}) {
  if (!options.libraryDb && !options.dbPath) return false;
  await persistDocumentMetadata(item, options);
  return true;
}

async function refreshChangedEpubCoverThumbnail(item, filePath, options = {}) {
  if (!isEpub(filePath) || !item.epubCoverChange || typeof options.refreshFilePreview !== 'function') return;
  try {
    await options.refreshFilePreview(filePath);
  } catch (error) {
    console.warn(`[Metadata] EPUB cover thumbnail refresh failed: ${filePath}`, error.message);
  }
}

async function refreshChangedAudioCoverThumbnail(item, filePath, options = {}) {
  if (!isAudioPath(filePath) || !item.audioCoverChange || typeof options.refreshFilePreview !== 'function') return null;
  try {
    return await options.refreshFilePreview(filePath);
  } catch (error) {
    console.warn(`[Metadata] Audiobook cover thumbnail refresh failed: ${filePath}`, error.message);
    return null;
  }
}

async function collectPublisherOptions(libraryDb) {
  if (!libraryDb || typeof libraryDb.getDistinctPublishers !== 'function') return [];
  const rows = await libraryDb.getDistinctPublishers(1000).catch(() => []);
  const publishers = rows.map(row => typeof row === 'string' ? row : row?.publisher);
  return uniqueValues(publishers);
}

async function collectSeriesGroupOptions(libraryDb) {
  if (!libraryDb || typeof libraryDb.getDistinctSeriesGroups !== 'function') return [];
  const rows = await libraryDb.getDistinctSeriesGroups(1000).catch(() => []);
  const seriesGroups = rows.map(row => typeof row === 'string' ? row : row?.series_group);
  return uniqueValues(seriesGroups);
}

function metadataTitleMatches(record = {}, criteria = {}) {
  return latestMetadataTitleKey(record.title ?? record.Title) === criteria.titleKey;
}

function actualMetadataTitleMatches(metadata = {}, criteria = {}) {
  const actualTitleKey = latestMetadataTitleKey(metadata.Title);
  return !actualTitleKey || actualTitleKey === criteria.titleKey;
}

function numericMetadataValue(value) {
  const text = normalizeMetadataText(value).normalize('NFKC');
  if (!/^[+-]?(?:\d+(?:\.\d+)?|\.\d+)$/.test(text)) return null;
  const number = Number(text);
  if (Number.isFinite(number)) return number;
  return null;
}

function compareOptionalMetadataNumber(left, right) {
  if (left === null && right !== null) return 1;
  if (left !== null && right === null) return -1;
  if (left === right) return 0;
  return (right || 0) - (left || 0);
}

function rankedLatestMetadataCandidates(records = [], criteria = {}) {
  const expectedBookType = String(criteria.bookType || '').trim().toLowerCase();
    const excludePathKey = latestMetadataPathKey(criteria.excludePath || criteria.filePath || '');
  const candidates = [];
  const seenPaths = new Set();

  for (const record of records || []) {
    const candidatePath = record?.path || record?.filepath || record?.file_path || '';
    const pathKey = latestMetadataPathKey(candidatePath);
    if (!pathKey || pathKey === excludePathKey) continue;
    if (seenPaths.has(pathKey)) continue;
    seenPaths.add(pathKey);

    if (!metadataTitleMatches(record, criteria)) continue;
    if (expectedBookType && resolveBookType(record) !== expectedBookType) continue;
    candidates.push({
      record,
      candidatePath,
      volumePosition: numericMetadataValue(record.volume ?? record.Volume),
      numberPosition: numericMetadataValue(record.number ?? record.Number),
      mtime: Number(record.mtime) || 0,
    });
  }

  return candidates.sort((left, right) => {
    const volumeOrder = compareOptionalMetadataNumber(left.volumePosition, right.volumePosition);
    if (volumeOrder !== 0) return volumeOrder;
    const numberOrder = compareOptionalMetadataNumber(left.numberPosition, right.numberPosition);
    if (numberOrder !== 0) return numberOrder;
    if (right.mtime !== left.mtime) return right.mtime - left.mtime;
    return naturalCompare(left.candidatePath, right.candidatePath);
  });
}

export async function analyzeMetadataInputs(paths, options = {}, onProgress) {
  const sevenZExe = options.sevenZExe;
  const defaultLanguageISO = normalizeLanguageIso(options.languageISO || options.defaultLanguageISO || options.lang || 'ko');
  const includeCovers = options.includeCovers !== false;

  const { shouldCancel } = options;
  const cancelled = { cancelled: true, items: [], skippedFiles: [], publisherOptions: [], seriesGroupOptions: [] };
  const archives = await expandInputPaths(paths, shouldCancel);
  if (shouldCancel?.()) return cancelled;
  const items = [];
  const skippedFiles = [];
  const { libraryDb, shouldClose } = await createLibraryDbHandle(options);
  const publisherOptions = options.includeLibraryOptions === false
    ? []
    : await collectPublisherOptions(libraryDb);
  const seriesGroupOptions = options.includeLibraryOptions === false
    ? []
    : await collectSeriesGroupOptions(libraryDb);

  try {
    for (let index = 0; index < archives.length; index += 1) {
        if (shouldCancel?.()) return cancelled;
      const filePath = archives[index];
      const filename = path.basename(filePath);
      onProgress?.({
        progress: Math.round((index / Math.max(archives.length, 1)) * 100),
        message: taskText(options.lang, 'task_metadata_analyzing', { index: index + 1, total: archives.length, name: filename }),
      });

      try {
        const bookType = resolveBookType({ path: filePath });
        const isText = isTextMetadataPath(filePath);
        const textMetadata = isText ? await resolveTextMetadata(filePath, { libraryDb }) : null;
        const textContentHash = isText ? textMetadata?.contentHash || await getTextContentHash(filePath) : '';
        const epubAnalysis = isEpub(filePath) ? await analyzeEpubFile(filePath, { includeCover: includeCovers }) : null;
        const pdfAnalysis = isPdf(filePath) ? await analyzePdfDocument(filePath, { includeCover: includeCovers }) : null;
        const audioAnalysis = isAudioPath(filePath)
          ? await readAudioMetadata(filePath, { includeCover: includeCovers })
          : null;
        const entries = isDocument(filePath) ? [] : await listArchiveEntries(filePath, sevenZExe);
        const imageEntries = entries
          .filter(entry => !entry.isDir && isImage(entry.name))
          .sort((a, b) => compareComicPageNames(a.name, b.name));
        const comicMetadata = await readComicMetadata(entries, entry => extractArchiveFile(
            filePath, entry.name, sevenZExe, { maxBytes: 8 * 1024 * 1024 },
        ));
        const pageCount = pdfAnalysis?.pageCount || imageEntries.length;
        let metadata = options.includeInferredMetadata === false
          ? {}
          : inferMetadataFromFilename(filePath, pageCount, { bookType, languageISO: defaultLanguageISO });
        const textInferredMetadata = isText ? { ...metadata } : undefined;
        let cachedMetadataRecord = null;

        if (audioAnalysis) {
          metadata = { ...metadata, ...metadataFromAudioAnalysis(audioAnalysis) };
        }

        if (!isText && libraryDb && options.includeCachedMetadata !== false) {
          cachedMetadataRecord = await libraryDb.getFileInfo(filePath).catch(() => null);
          if (!(bookType === 'comic' && comicMetadata)
              && (bookType !== 'audio' || Number(cachedMetadataRecord?.metadata_override) === 1)) {
            metadata = {
              ...metadata,
              ...metadataFromLibraryRecord(cachedMetadataRecord, { preserveEmpty: bookType === 'audio' }),
            };
          }
        }
        if (textMetadata) {
            cachedMetadataRecord = textMetadata.record;
            metadata = {
                ...metadata,
                ...metadataFromLibraryRecord(textMetadata.record, { preserveEmpty: true }),
                ...textMetadata.metadata,
            };
        }
        const audioCoverOverride = bookType === 'audio'
          && await isUsableImageFile(cachedMetadataRecord?.cover_override_path || '');

        if (epubAnalysis?.metadata) {
          metadata = { ...metadata, ...epubAnalysis.metadata };
        }

        if (pdfAnalysis?.metadata) {
          metadata = { ...metadata, ...pdfAnalysis.metadata };
        }

        if (comicMetadata) {
          metadata = { ...metadata, ...comicMetadata.metadata };
        }

        let coverDataUrl = epubAnalysis?.coverDataUrl || '';
        if (includeCovers && textMetadata?.coverPath) {
            coverDataUrl = await loadMetadataImageFile(textMetadata.coverPath);
        }
        if (!coverDataUrl && pdfAnalysis?.cover?.buffer) {
          coverDataUrl = imageDataUrl(pdfAnalysis.cover.buffer, pdfAnalysis.cover.imageName);
        }
        if (!coverDataUrl && includeCovers && audioAnalysis) {
          const overrideAsset = await loadAudioCoverOverrideAsset(filePath, {
            libraryRecord: cachedMetadataRecord,
          });
          if (overrideAsset) {
            coverDataUrl = imageDataUrl(
              overrideAsset.buffer,
              overrideAsset.imageName,
              overrideAsset.mimeType,
            );
          }
        }
        if (!coverDataUrl && audioAnalysis?.artwork?.buffer) {
          coverDataUrl = `data:${audioAnalysis.artwork.mimeType || 'image/jpeg'};base64,${audioAnalysis.artwork.buffer.toString('base64')}`;
        }
        if (includeCovers && imageEntries[0]) {
          try {
            const coverBuffer = await extractArchiveFile(filePath, imageEntries[0].name, sevenZExe, { maxBytes: 16 * 1024 * 1024 });
            coverDataUrl = coverBuffer ? imageDataUrl(coverBuffer, imageEntries[0].name) : '';
          } catch {
            coverDataUrl = '';
          }
        }

        const stat = await fsp.stat(filePath);
        const writeSupport = metadataWriteSupport(filePath, options.lang);
        items.push({
          id: filePath,
          filepath: filePath,
          name: filename,
          group: path.basename(path.dirname(filePath)),
          checked: true,
          bookType,
          hasComicInfo: comicMetadata?.format === 'comicinfo',
          hasComicMetadata: Boolean(comicMetadata),
          comicMetadataFormat: comicMetadata?.format || '',
          comicMetadataEntryName: comicMetadata?.entryName || '',
          hasEpubMetadata: Boolean(epubAnalysis?.hasMetadata),
          hasPdfMetadata: Boolean(pdfAnalysis?.hasMetadata),
          hasAudioMetadata: Boolean(audioAnalysis?.has_metadata),
          pageCount,
          durationSeconds: audioAnalysis?.durationSeconds ?? null,
          sizeMb: stat.size / (1024 * 1024),
          coverDataUrl,
          coverOverridePath: cachedMetadataRecord?.cover_override_path || '',
          audioCoverOverride,
          ...(isText ? {
              metadataStorage: 'database',
              hasTextMetadata: Boolean(textMetadata),
              textInferredMetadata,
              textContentHash,
              textCoverPath: textMetadata?.coverPath || '',
          } : {}),
          metadataWriteSupported: writeSupport.supported,
          metadataWriteMessage: writeSupport.message,
          metadata,
          originalMetadata: { ...metadata },
        });
      } catch (error) {
        skippedFiles.push(`${filename} (${error.message})`);
      }
    }
  } finally {
    if (shouldClose) await libraryDb.close();
  }

  if (shouldCancel?.()) return cancelled;
  onProgress?.({ progress: 100, message: taskText(options.lang, 'task_analysis_done') });
  return { items, skippedFiles, publisherOptions, seriesGroupOptions };
}

export async function loadLatestSeriesMetadata(criteria = {}, options = {}) {
  const normalizedTitle = normalizeLatestMetadataTitle(criteria.title);
  const normalizedCriteria = {
    title: normalizedTitle,
    titleKey: latestMetadataTitleKey(normalizedTitle),
    bookType: String(criteria.bookType || '').trim().toLowerCase(),
    excludePath: criteria.excludePath || criteria.currentPath || criteria.filePath || '',
  };
  if (!normalizedCriteria.titleKey) return null;

  const { libraryDb, shouldClose } = await createLibraryDbHandle(options);
  if (!libraryDb || typeof libraryDb.getMetadataTitleCandidates !== 'function') return null;

  try {
    const records = await libraryDb.getMetadataTitleCandidates({
      title: normalizedCriteria.title,
      limit: criteria.limit,
    });
    const candidates = rankedLatestMetadataCandidates(records, normalizedCriteria);
    for (const candidate of candidates) {
      const candidateBookType = resolveBookType(candidate.record);
      const analysis = await analyzeMetadataInputs([candidate.candidatePath], {
        ...options,
        libraryDb,
        includeCovers: false,
        includeCachedMetadata: candidateBookType === 'audio',
        includeInferredMetadata: false,
        includeLibraryOptions: false,
      });
      const item = analysis.items?.[0];
      const itemBookType = item ? resolveBookType(item) : '';
      const requiresEmbeddedMetadata = itemBookType === 'comic'
        || itemBookType === 'pdf'
        || path.extname(item?.filepath || '').toLowerCase() === EPUB_EXT;
      const hasEmbeddedMetadata = Boolean(
        item?.hasComicMetadata || item?.hasComicInfo || item?.hasEpubMetadata || item?.hasPdfMetadata,
      );
      if (
        !item
        || (requiresEmbeddedMetadata && !hasEmbeddedMetadata)
        || !actualMetadataTitleMatches(item.metadata, normalizedCriteria)
      ) {
        continue;
      }
      if (normalizedCriteria.bookType && itemBookType !== normalizedCriteria.bookType) continue;
      return {
        sourcePath: item.filepath || candidate.candidatePath,
        sourceName: item.name || path.basename(candidate.candidatePath),
        metadata: item.metadata || {},
      };
    }
    return null;
  } finally {
    if (shouldClose) await libraryDb.close();
  }
}

export function metadataWriteSupport(filePath, lang = 'ko') {
  const ext = path.extname(filePath).toLowerCase();
    if (isTextMetadataPath(filePath)) {
        return { supported: true, message: '', storage: 'database' };
    }
  if (isAudioPath(filePath)) {
    return isAudioMetadataWriteSupported(filePath)
      ? { supported: true, message: '' }
      : {
        supported: false,
        message: taskText(lang, 'metadata_audio_write_unsupported'),
      };
  }
  if (ext === EPUB_EXT || ext === PDF_EXT) {
    return { supported: true, message: '' };
  }
  if (DOCUMENT_EXTS.has(ext)) {
    return {
      supported: false,
      message: taskText(lang, 'metadata_document_write_unsupported'),
    };
  }
  if (ext === '.rar' || ext === '.cbr') {
    return {
      supported: false,
      message: taskText(lang, 'metadata_rar_write_unsupported'),
    };
  }
  return { supported: true, message: '' };
}

function xmlAttributeString(attrs = {}) {
  return Object.entries(attrs)
    .filter(([, value]) => value !== undefined && value !== null && String(value).trim() !== '')
    .map(([key, value]) => ` ${key}="${encodeXml(value)}"`)
    .join('');
}

function epubMetadataElement(tagName, value, attrs = {}) {
  return `        <${tagName}${xmlAttributeString(attrs)}>${encodeXml(value)}</${tagName}>`;
}

function removeXmlElementsByName(xml = '', tagNames = []) {
  let nextXml = String(xml || '');
  for (const tagName of tagNames) {
    const escaped = escapeRegExp(tagName);
    nextXml = nextXml.replace(new RegExp(`\\s*<(${escaped})\\b[^>]*>[\\s\\S]*?<\\/\\1>\\s*`, 'gi'), '\n');
    const boundary = [
      ...EPUB_METADATA_CHILD_TAGS.map(escapeRegExp),
      `${xmlNamePattern('meta', { allowPrefix: true })}\\b`,
      `\\/${xmlNamePattern('metadata', { allowPrefix: true })}\\b`,
    ].join('|');
    nextXml = nextXml.replace(new RegExp(`\\s*<${escaped}\\b[^>]*>[\\s\\S]*?(?=\\s*<(?:${boundary}))`, 'gi'), '\n');
  }
  return nextXml;
}

function removeMetaByAttribute(xml = '', attrName = '', attrValues = []) {
  let nextXml = String(xml || '');
  const metaName = xmlNamePattern('meta', { allowPrefix: true });
  const escapedAttrName = escapeRegExp(attrName);
  for (const attrValue of attrValues) {
    const escapedValue = escapeRegExp(attrValue);
    nextXml = nextXml
      .replace(new RegExp(`\\s*<(${metaName})\\b(?=[^>]*\\b${escapedAttrName}\\s*=\\s*(?:"${escapedValue}"|'${escapedValue}'))[^>]*?(?<!\\/)>[\\s\\S]*?<\\/\\1>\\s*`, 'gi'), '\n')
      .replace(new RegExp(`\\s*<${metaName}\\b(?=[^>]*\\b${escapedAttrName}\\s*=\\s*(?:"${escapedValue}"|'${escapedValue}'))[^>]*\\/\\s*>\\s*`, 'gi'), '\n');
  }
  return nextXml;
}

function removeMetaProperties(xml = '', propertyNames = []) {
  return removeMetaByAttribute(xml, 'property', propertyNames);
}

function removeMetaNames(xml = '', names = []) {
  return removeMetaByAttribute(xml, 'name', names);
}

function removeManagedEpubMetadata(metadataXml = '') {
  const withoutManagedElements = removeXmlElementsByName(metadataXml, [
    'dc:identifier',
    'identifier',
    'dc:title',
    'title',
    'dc:language',
    'language',
    'dc:creator',
    'creator',
    'dc:contributor',
    'contributor',
    'dc:publisher',
    'publisher',
    'dc:description',
    'description',
    'dc:subject',
    'subject',
    'dc:date',
    'date',
  ]);
  const withoutManagedProperties = removeMetaProperties(withoutManagedElements, [
    'dcterms:modified',
    'belongs-to-collection',
    'collection-type',
    'group-position',
    'role',
    'schema:ratingValue',
    'calibre:rating',
    'rating',
    'communityrating',
    'community-rating',
  ]);
  return removeMetaNames(withoutManagedProperties, [
    'schema:ratingValue',
    'calibre:rating',
    'rating',
    'communityrating',
    'community-rating',
  ]);
}

function formatPreservedMetadata(metadataXml = '') {
  const trimmed = String(metadataXml || '').trim();
  if (!trimmed) return '';
  return trimmed
    .split(/\r?\n/)
    .map(line => line.trim() ? `        ${line.trim()}` : '')
    .join('\n');
}

function buildManagedEpubMetadata(metadata = {}, existing = {}, options = {}) {
  const title = normalizeMetadataText(metadata.Title || metadata.Series || 'Untitled');
  const language = normalizeMetadataText(metadata.LanguageISO || 'ko');
  const identifierId = normalizeMetadataText(existing.preferredId || 'bookmanager-id');
  const identifierValue = identifierForMetadata(metadata, existing.identifier || '');
  const modified = new Date().toISOString().replace(/\.\d{3}Z$/, 'Z');
  const opfPrefix = options.opfPrefix || '';
  const opfMetaTag = `${opfPrefix}meta`;
  const writers = uniqueValues(splitMetadataList(metadata.Writer));
  const translators = uniqueValues(splitMetadataList(metadata.Translator));
  const subjects = uniqueValues([
    ...splitMetadataList(metadata.Genre),
    ...splitMetadataList(metadata.Tags),
  ]);
  const lines = [
    epubMetadataElement('dc:identifier', identifierValue, { id: identifierId }),
    epubMetadataElement('dc:title', title),
    epubMetadataElement('dc:language', language),
    epubMetadataElement(opfMetaTag, modified, { property: 'dcterms:modified' }),
  ];

  for (const writer of writers) {
    lines.push(epubMetadataElement('dc:creator', writer));
  }

  translators.forEach((translator, index) => {
    const contributorId = `bookmanager-translator-${index + 1}`;
    lines.push(epubMetadataElement('dc:contributor', translator, { id: contributorId }));
    lines.push(epubMetadataElement(opfMetaTag, 'trl', {
      refines: `#${contributorId}`,
      property: 'role',
      scheme: 'marc:relators',
    }));
  });

  const publisher = normalizeMetadataText(metadata.Publisher || '');
  if (publisher) lines.push(epubMetadataElement('dc:publisher', publisher));

  const summary = normalizeMetadataText(metadata.Summary || '');
  if (summary) lines.push(epubMetadataElement('dc:description', summary));

  for (const subject of subjects) {
    lines.push(epubMetadataElement('dc:subject', subject));
  }

  const publishDate = buildEpubDate(metadata);
  if (publishDate) lines.push(epubMetadataElement('dc:date', publishDate));

  const rating = normalizeMetadataText(metadata.CommunityRating || '');
  if (rating) {
    lines.push(epubMetadataElement(opfMetaTag, rating, { property: 'schema:ratingValue' }));
  }

  const series = normalizeMetadataText(metadata.Series || '');
  if (series) {
    const seriesId = 'bookmanager-series';
    lines.push(epubMetadataElement(opfMetaTag, series, {
      property: 'belongs-to-collection',
      id: seriesId,
    }));
    lines.push(epubMetadataElement(opfMetaTag, 'series', {
      refines: `#${seriesId}`,
      property: 'collection-type',
    }));

    const volume = normalizeEpubSeriesNumber(metadata.Volume || '');
    if (volume) {
      lines.push(epubMetadataElement(opfMetaTag, volume, {
        refines: `#${seriesId}`,
        property: 'group-position',
      }));
    }
  }

  return lines.join('\n');
}

function upsertXmlAttribute(tag = '', attrName = '', value = '') {
  const escapedName = escapeRegExp(attrName);
  const attrPattern = new RegExp(`\\s${escapedName}\\s*=\\s*(?:"[^"]*"|'[^']*')`, 'i');
  if (attrPattern.test(tag)) {
    return tag.replace(attrPattern, ` ${attrName}="${encodeXml(value)}"`);
  }
  return tag.replace(/>$/, ` ${attrName}="${encodeXml(value)}">`);
}

function ensurePackageAttributes(opfXml = '', uniqueIdentifierId = '') {
  const packageName = xmlNamePattern('package', { allowPrefix: true });
  return String(opfXml || '').replace(new RegExp(`<${packageName}\\b[^>]*>`, 'i'), tag => {
    let nextTag = upsertXmlAttribute(tag, 'unique-identifier', uniqueIdentifierId);
    if (!/\sxmlns:dc\s*=/.test(nextTag)) {
      nextTag = upsertXmlAttribute(nextTag, 'xmlns:dc', 'http://purl.org/dc/elements/1.1/');
    }
    return nextTag;
  });
}

function updateEpubPackageXml(opfXml = '', metadata = {}) {
  const metadataMatch = xmlElementMatches(opfXml, 'metadata', { allowPrefix: true })[0] || null;
  const existingMetadataXml = metadataMatch?.rawValue || '';
  const existingIdentifier = epubIdentifierMetadata(
    existingMetadataXml,
    packageAttributes(opfXml)['unique-identifier'] || '',
  );
  const uniqueIdentifierId = existingIdentifier.preferredId || 'bookmanager-id';
  const packageTagName = xmlStartTags(opfXml, 'package', { allowPrefix: true })[0]?.tagName || 'package';
  const opfPrefix = xmlElementPrefix(metadataMatch?.tagName || packageTagName);
  const managed = buildManagedEpubMetadata(metadata, existingIdentifier, { opfPrefix });
  const preserved = formatPreservedMetadata(removeManagedEpubMetadata(existingMetadataXml));
  const metadataOpenTag = metadataMatch?.openTag || `<${opfPrefix}metadata>`;
  const metadataCloseTag = metadataMatch?.closeTag || `</${opfPrefix}metadata>`;
  const metadataBody = [managed, preserved].filter(Boolean).join('\n');
  const metadataSection = `${metadataOpenTag}\n${metadataBody}\n    ${metadataCloseTag}`;
  const updatedPackageXml = ensurePackageAttributes(opfXml, uniqueIdentifierId);

  if (metadataMatch) {
    const metadataName = xmlNamePattern('metadata', { allowPrefix: true });
    return updatedPackageXml.replace(new RegExp(`<(${metadataName})\\b[^>]*>[\\s\\S]*?<\\/\\1>`, 'i'), metadataSection);
  }
  const packageName = xmlNamePattern('package', { allowPrefix: true });
  return updatedPackageXml.replace(new RegExp(`<${packageName}\\b[^>]*>`, 'i'), match => `${match}\n${metadataSection}`);
}

function imageExtensionFromMimeType(mimeType = '') {
  const cleanType = String(mimeType || '').split(';')[0].trim().toLowerCase();
  if (cleanType === 'image/png') return '.png';
  if (cleanType === 'image/webp') return '.webp';
  if (cleanType === 'image/gif') return '.gif';
  if (cleanType === 'image/bmp') return '.bmp';
  return '.jpg';
}

async function resolveEpubCoverChange(epubPackage, coverChange = {}, options = {}) {
  const type = coverChange?.type || coverChange?.source || '';
  if (!type) return null;

  if (type === 'entry') {
    const entry = findArchiveEntry(epubPackage.entries, coverChange.entryName || coverChange.name || '');
    if (!entry || entry.isDirectory || !isImage(entry.name)) return null;
    let mediaType = imageMimeType(entry.name);
    if (typeof options.normalizeEpubCoverImage === 'function' && !['image/jpeg', 'image/png'].includes(mediaType)) {
      const sourceBuffer = await readZipEntryFromFile(epubPackage.filePath, entry, { maxBytes: 16 * 1024 * 1024 });
      const normalized = sourceBuffer
        ? await options.normalizeEpubCoverImage(sourceBuffer, entry.name, mediaType)
        : null;
      if (normalized?.buffer && normalized?.mediaType) {
        mediaType = normalized.mediaType;
        const sourceName = `cover${normalized.extension || imageExtensionFromMimeType(mediaType)}`;
        return {
          entryName: defaultEpubCoverEntryName(epubPackage, sourceName),
          mediaType,
          buffer: normalized.buffer,
        };
      }
    }
    return {
      entryName: entry.name,
      mediaType,
      buffer: null,
    };
  }

  if (type === 'file') {
    const filePath = coverChange.filePath || coverChange.path || '';
    if (!filePath || !isImage(filePath)) return null;
    const stat = await fsp.stat(filePath);
    if (!stat.isFile() || stat.size > 16 * 1024 * 1024) return null;
    let buffer = await fsp.readFile(filePath);
    let mediaType = imageMimeType(filePath);
    let sourceName = filePath;
    if (typeof options.normalizeEpubCoverImage === 'function' && !['image/jpeg', 'image/png'].includes(mediaType)) {
      const normalized = await options.normalizeEpubCoverImage(buffer, filePath, mediaType);
      if (normalized?.buffer && normalized?.mediaType) {
        buffer = normalized.buffer;
        mediaType = normalized.mediaType;
        sourceName = `cover${normalized.extension || imageExtensionFromMimeType(mediaType)}`;
      }
    }
    const entryName = defaultEpubCoverEntryName(epubPackage, sourceName);
    return {
      entryName,
      mediaType,
      buffer,
    };
  }

  return null;
}

function comicInfoArchiveEntries(entries) {
    return entries.filter(entry => !entry.isDir && !entry.isDirectory
        && path.posix.basename(entry.name.replace(/\\/g, '/')).toLowerCase() === 'comicinfo.xml');
}

async function readExistingComicMetadata(filePath, sevenZExe, archiveEntries) {
    if (!isZipArchive(filePath) && !sevenZExe) {
        const error = new Error(missingBinaryMessage('7z'));
        error.code = 'TOOL_MISSING';
        error.telemetryTool = '7z';
        throw error;
    }
    const entries = archiveEntries || await listArchiveEntries(filePath, sevenZExe);
    return readComicMetadata(entries, entry => extractArchiveFile(
        filePath, entry.name, sevenZExe, { maxBytes: 8 * 1024 * 1024 },
    ));
}

async function hasComicInfoMetadataChanges(filePath, metadata, sevenZExe) {
    const existing = await readExistingComicMetadata(filePath, sevenZExe);
    return existing?.format !== 'comicinfo' || createComicInfoXml(metadata, existing.comicInfoXml) !== existing.xml;
}

async function createMetadataBackup(filePath, extension, token) {
  const backupDir = path.join(path.dirname(filePath), 'bak');
  await fsp.mkdir(backupDir, { recursive: true });
  let backupPath = path.join(backupDir, path.basename(filePath));
  if (fs.existsSync(backupPath)) {
    backupPath = path.join(
      backupDir,
      `${path.basename(filePath, extension)}_${token}${extension}`,
    );
  }
  await fsp.copyFile(filePath, backupPath);
}

async function injectEpubMetadata(filePath, metadata, lang = 'ko', coverChange = null, options = {}) {
  const epubPackage = await readEpubPackage(filePath);
  if (!epubPackage) throw new Error(taskText(lang, 'metadata_epub_package_not_found'));
  let opfXml = updateEpubPackageXml(epubPackage.opfXml, metadata);
  const requestedCoverChange = Boolean(coverChange?.type || coverChange?.source);
  const changedCoverAsset = await resolveEpubCoverChange(epubPackage, coverChange, options);
  if (requestedCoverChange && !changedCoverAsset) {
    throw new Error(taskText(lang, 'metadata_epub_cover_not_found'));
  }
  const coverAsset = changedCoverAsset || await resolveEpubCompatibleCoverAsset(epubPackage, opfXml, options);
    const replacements = [];
  if (coverAsset) {
    if (coverAsset.buffer) {
        replacements.push({ name: coverAsset.entryName, content: coverAsset.buffer });
    }
    opfXml = updateEpubCoverReferences(opfXml, epubPackage.opfPath, coverAsset.entryName, coverAsset.mediaType);
    const coverPageEntryName = defaultEpubCoverPageEntryName(epubPackage, opfXml);
    const coverPage = updateEpubCoverPageReferences(opfXml, epubPackage.opfPath, coverPageEntryName);
    opfXml = coverPage.opfXml;
        replacements.push({ name: coverPageEntryName, content: buildEpubCoverPageXml(coverPageEntryName, coverAsset.entryName) });
  }
    replacements.push({ name: epubPackage.opfPath, content: opfXml });
    await replaceZipEntries(filePath, replacements, { shouldCancel: options.shouldCancel });
  return true;
}

function safeEpubCoverEntryPath(value) {
    const name = String(value || '');
    const decoded = decodeUriPath(name);
    return Boolean(name) && !/[\\\u0000-\u001f]/.test(decoded)
        && !decoded.startsWith('/') && !/^[a-z][a-z\d+.-]*:/i.test(decoded)
        && !decoded.split('/').some(part => part === '..' || part === '.');
}

function safeEpubCoverHref(opfPath, href) {
    const decoded = decodeUriPath(String(href || '').split('#')[0]);
    if (!decoded || /[\\\u0000-\u001f]/.test(decoded) || decoded.startsWith('/')
        || /^[a-z][a-z\d+.-]*:/i.test(decoded)) return false;
    return safeEpubCoverEntryPath(path.posix.join(path.posix.dirname(opfPath), decoded));
}

async function assertEpubCoverEditable(filePath, entries) {
    const names = new Set();
    for (const entry of entries) {
        if (!safeEpubCoverEntryPath(entry.name)) throw new Error('EPUB에 안전하지 않은 내부 경로가 있습니다.');
        const key = normalizeArchivePath(decodeUriPath(entry.name)).toLowerCase();
        if (names.has(key)) throw new Error('EPUB에 구분할 수 없는 중복 내부 경로가 있습니다.');
        names.add(key);
        if (entry.flags & 1) throw new Error('암호화된 EPUB 표지는 편집할 수 없습니다.');
    }
    if (findArchiveEntry(entries, 'META-INF/signatures.xml')) {
        throw new Error('전자 서명이 포함된 EPUB 표지는 편집할 수 없습니다.');
    }
    const containerEntry = findArchiveEntry(entries, 'META-INF/container.xml');
    if (containerEntry) {
        const container = await readZipEntryFromFile(filePath, containerEntry, { maxBytes: 1024 * 1024 });
        for (const element of xmlStartTags(container?.toString('utf8'), 'rootfile', { allowPrefix: true })) {
            if (!safeEpubCoverEntryPath(element.attrs['full-path'])) {
                throw new Error('EPUB 패키지 경로가 안전하지 않습니다.');
            }
        }
    }
    const encryptionEntry = findArchiveEntry(entries, 'META-INF/encryption.xml');
    if (!encryptionEntry) return;
    const buffer = await readZipEntryFromFile(filePath, encryptionEntry, { maxBytes: 1024 * 1024 });
    const xml = buffer?.toString('utf8') || '';
    const encrypted = xmlElementMatches(xml, 'EncryptedData', { allowPrefix: true });
    const allowedAlgorithms = new Set(['http://www.idpf.org/2008/embedding', 'http://ns.adobe.com/pdf/enc#RC']);
    if (encrypted.length === 0 || encrypted.length !== xmlStartTags(xml, 'EncryptedData', { allowPrefix: true }).length) {
        throw new Error('EPUB 암호화 정보를 확인할 수 없습니다.');
    }
    for (const element of encrypted) {
        const algorithms = xmlStartTags(element.rawValue, 'EncryptionMethod', { allowPrefix: true });
        const resources = xmlStartTags(element.rawValue, 'CipherReference', { allowPrefix: true });
        const resource = resources[0]?.attrs.uri || '';
        if (algorithms.length !== 1 || !allowedAlgorithms.has(algorithms[0].attrs.algorithm)
            || resources.length !== 1 || !safeEpubCoverEntryPath(resource)
            || !/\.(?:otf|ttf|ttc|woff2?)$/i.test(resource)
            || !findArchiveEntry(entries, decodeUriPath(resource))) {
            throw new Error('DRM으로 보호된 EPUB 표지는 편집할 수 없습니다.');
        }
    }
}

function uniqueEpubCoverEntryName(epubPackage, preferred) {
    const usedNames = new Set([
        ...epubPackage.entries.map(entry => normalizeArchivePath(entry.name).toLowerCase()),
        ...xmlStartTags(epubPackage.opfXml, 'item', { allowPrefix: true })
            .map(item => resolveEpubHref(epubPackage.opfPath, item.attrs.href).toLowerCase()),
    ]);
    const extension = path.posix.extname(preferred);
    const stem = preferred.slice(0, -extension.length);
    let candidate = preferred;
    for (let index = 2; usedNames.has(candidate.toLowerCase()); index += 1) {
        candidate = `${stem}-${index}${extension}`;
    }
    return candidate;
}

async function captureEpubReadingStructure(filePath, entries, opfXml) {
    const contentBytes = entries.reduce((total, entry) => total + Number(entry.uncompressedSize || 0), 0);
    if (contentBytes > 64 * 1024 * 1024
        || xmlStartTags(opfXml, 'itemref', { allowPrefix: true }).length >= 200
        || entries.filter(entry => isEpubHtmlEntry(entry.name)).length >= 200) return null;
    try {
        const { ViewerSessionManager } = await import('../viewerSessions.js');
        const manager = new ViewerSessionManager();
        const session = manager.create(filePath, { skipAdjacent: true });
        return { manager, session, before: await manager.getEpubText(session.id) };
    } catch {
        return null;
    }
}

async function epubCoverReadingPageOffset(snapshot) {
    if (!snapshot) return null;
    try {
        const { before, manager, session } = snapshot;
        const after = await manager.getEpubText(session.id);
        if (before.stylesheet !== after.stylesheet || JSON.stringify(before.fonts) !== JSON.stringify(after.fonts)) return null;
        const imageOnly = chapter => !String(chapter?.text || '').trim()
            && chapter?.blocks?.length === 1 && chapter.blocks[0].type === 'image' && Boolean(chapter.blocks[0].src);
        const chapters = result => (result.chapters || []).map(chapter => ({
            name: chapter.name,
            title: imageOnly(chapter) ? '' : chapter.title,
            text: chapter.text,
            blocks: chapter.blocks,
        }));
        const previous = chapters(before);
        const current = chapters(after);
        if (previous.length === 0 || !imageOnly(current[0])) return null;
        if (JSON.stringify(current.slice(1)) === JSON.stringify(previous)) return 1;
        if (imageOnly(previous[0]) && JSON.stringify(current.slice(1)) === JSON.stringify(previous.slice(1))) return 0;
        return null;
    } catch {
        return null;
    }
}

export async function writeEpubCoverOnly(filePath, imagePath, options = {}) {
    const mode = options.mode || 'replace';
    if (!['replace', 'add'].includes(mode)) throw new Error('지원하지 않는 EPUB 표지 변경 방식입니다.');
    if (!isEpub(filePath)) throw new Error('EPUB 파일만 표지를 편집할 수 있습니다.');
    const entries = await listZipEntriesFromFile(filePath);
    await assertEpubCoverEditable(filePath, entries);
    const epubPackage = await readEpubPackage(filePath);
    if (!epubPackage) throw new Error(taskText(options.lang, 'metadata_epub_package_not_found'));
    const opf = epubPackage.opfXml;
    if (xmlElementMatches(opf, 'package', { allowPrefix: true }).length !== 1
        || xmlElementMatches(opf, 'metadata', { allowPrefix: true }).length !== 1
        || xmlStartTags(opf, 'Signature', { allowPrefix: true }).length > 0) {
        throw new Error('EPUB 패키지 또는 서명 정보를 확인할 수 없습니다.');
    }
    for (const element of [
        ...xmlStartTags(opf, 'item', { allowPrefix: true }),
        ...xmlStartTags(opf, 'reference', { allowPrefix: true }),
    ]) {
        const href = element.attrs.href;
        if (href && !safeEpubCoverHref(epubPackage.opfPath, href)) {
            throw new Error('EPUB에 편집할 수 없는 외부 또는 안전하지 않은 참조가 있습니다.');
        }
    }
    const asset = await loadImageAssetFromFile(imagePath);
    if (!asset || !['image/jpeg', 'image/png'].includes(asset.mimeType)) {
        throw new Error('EPUB 표지에는 16MB 이하의 유효한 JPEG 또는 PNG 이미지가 필요합니다.');
    }
    const extension = asset.mimeType === 'image/png' ? '.png' : '.jpg';
    const oldCover = findEpubCoverEntry(entries, epubPackage.opfPath, opf);
    const declaredCoverIds = new Set(xmlStartTags(opf, 'meta', { allowPrefix: true })
        .filter(item => String(item.attrs.name || '').toLowerCase() === 'cover').map(item => item.attrs.content));
    const declaredCover = oldCover && xmlStartTags(opf, 'item', { allowPrefix: true }).some(item => (
        manifestItemMatchesEntry(item.attrs, epubPackage.opfPath, oldCover.name)
        && (declaredCoverIds.has(item.attrs.id) || String(item.attrs.properties || '').split(/\s+/).includes('cover-image'))
    ));
    const reuseCover = mode === 'replace' && declaredCover && imageMimeType(oldCover.name) === asset.mimeType;
    const directory = path.posix.dirname(epubPackage.opfPath);
    const coverEntry = reuseCover ? oldCover.name : uniqueEpubCoverEntryName(epubPackage,
        path.posix.join(directory, 'images', `bookmanager-cover${extension}`));
    const oldPage = mode === 'replace' ? findEpubCoverPageEntryName(opf, epubPackage.opfPath) : '';
    const coverPageEntry = oldPage || uniqueEpubCoverEntryName(epubPackage,
        path.posix.join(directory, 'bookmanager-cover.xhtml'));
    let opfXml = updateEpubCoverReferences(opf, epubPackage.opfPath, coverEntry, asset.mimeType);
    const page = updateEpubCoverPageReferences(opfXml, epubPackage.opfPath, coverPageEntry);
    const encodedCoverHref = fromPath => epubHrefFromEntry(fromPath, coverPageEntry)
        .split('/').map(encodeURIComponent).join('/');
    opfXml = page.opfXml.replace(/<(?:[\w.-]+:)?reference\b[^>]*>/gi, tag => (
        String(tagAttributeValue(tag, 'type')).toLowerCase() === 'cover'
            ? upsertTagAttribute(tag, 'href', encodedCoverHref(epubPackage.opfPath)) : tag
    ));
    const replacements = [
        { name: coverEntry, content: asset.buffer },
        { name: coverPageEntry, content: buildEpubCoverPageXml(coverPageEntry, coverEntry, { encodeHref: true, inlineStyles: true }) },
        { name: epubPackage.opfPath, content: opfXml },
    ];
    for (const item of xmlStartTags(opf, 'item', { allowPrefix: true })) {
        if (!String(item.attrs.properties || '').split(/\s+/).includes('nav')) continue;
        const navEntry = findArchiveEntry(entries, resolveEpubHref(epubPackage.opfPath, item.attrs.href));
        if (!navEntry || navEntry.name === coverPageEntry) continue;
        const navBuffer = await readZipEntryFromFile(filePath, navEntry, { maxBytes: 8 * 1024 * 1024 });
        if (!navBuffer) throw new Error('EPUB 탐색 문서를 확인할 수 없습니다.');
        const navXml = navBuffer.toString('utf8');
        const nextNav = navXml.replace(/<(?:[\w.-]+:)?a\b[^>]*>/gi, tag => {
            const attrs = parseXmlAttributes(tag);
            if (!String(attrByLocalName(attrs, 'type')).split(/\s+/).includes('cover')) return tag;
            return upsertTagAttribute(tag, 'href', encodedCoverHref(navEntry.name));
        });
        if (nextNav !== navXml) replacements.push({ name: navEntry.name, content: nextNav });
    }
    const readingSnapshot = await captureEpubReadingStructure(filePath, entries, opf);
    await replaceZipEntries(filePath, replacements, { shouldCancel: options.shouldCancel });
    const readingPageOffset = await epubCoverReadingPageOffset(readingSnapshot);
    return { coverEntry, coverPageEntry, readingPageOffset };
}

async function injectPdfMetadata(filePath, metadata) {
  await writePdfMetadata(filePath, metadata);
  return true;
}

async function injectComicInfoFastZip(filePath, metadata, options = {}) {
  const support = metadataWriteSupport(filePath, options.lang);
  if (!support.supported) throw new Error(support.message);
  const existing = await readExistingComicMetadata(filePath);
  await replaceZipEntryAppendOnly(filePath, 'ComicInfo.xml', createComicInfoXml(metadata, existing?.comicInfoXml || ''), {
    removeMatchingBasename: true,
    beforeWrite: options.beforeWrite,
    shouldCancel: options.shouldCancel,
  });
  return true;
}

async function replaceRatingZipEntry(filePath, entryName, xml) {
    try {
        await replaceZipEntryAppendOnly(filePath, entryName, xml);
    } catch (error) {
        if (error.code !== 'ZIP_APPEND_UNSUPPORTED') throw error;
        await replaceZipEntries(filePath, [{ name: entryName, content: xml }]);
    }
}

// Update only the rating so custom XML fields, page annotations and EPUB manifests survive.
export async function writeArchiveRating(filePath, rating, { sevenZExe } = {}) {
    if (!Number.isInteger(rating) || rating < 1 || rating > 10) throw new Error('Invalid rating.');
    if (isEpub(filePath)) {
        const epub = await readEpubPackage(filePath);
        if (!epub) throw new Error('EPUB package was not found.');
        const metadata = xmlElementMatches(epub.opfXml, 'metadata', { allowPrefix: true })[0];
        if (!metadata) throw new Error('EPUB metadata was not found.');
        let inner = metadata.rawValue;
        const keys = new Set(['schema:ratingvalue', 'calibre:rating', 'rating', 'communityrating', 'community-rating']);
        const elements = [...xmlElementMatches(inner, 'meta', { allowPrefix: true, global: true }),
            ...xmlSelfClosingElements(inner, 'meta', { allowPrefix: true })];
        for (const element of elements) {
            if (!keys.has(String(element.attrs.property || element.attrs.name || '').toLowerCase())) continue;
            inner = inner.replace(element.tag, '');
        }
        const prefix = metadata.tagName.includes(':') ? metadata.tagName.split(':')[0] + ':' : '';
        inner += `\n<${prefix}meta name="calibre:rating" content="${rating}"/>\n`;
        const xml = epub.opfXml.replace(metadata.tag, `${metadata.openTag}${inner}${metadata.closeTag}`);
        if (String(parseEpubMetadata(xml).CommunityRating) !== String(rating)) throw new Error('EPUB rating verification failed.');
        await replaceRatingZipEntry(filePath, epub.opfPath, xml);
        return;
    }
    const extension = path.extname(filePath).toLowerCase();
    if (!['.zip', '.cbz', '.7z', '.cb7'].includes(extension)) throw new Error('Archive rating writing is not supported.');
    const existing = await readExistingComicMetadata(filePath, sevenZExe);
    const entryName = existing?.format === 'comicinfo' ? existing.entryName : 'ComicInfo.xml';
    const existingXml = existing?.comicInfoXml || '<?xml version="1.0" encoding="utf-8"?>\n<ComicInfo></ComicInfo>';
    const xml = updateComicInfoRating(existingXml, rating);
    if (isZipArchive(filePath)) {
        await replaceRatingZipEntry(filePath, entryName, xml);
        return;
    }
    if (!sevenZExe) throw new Error(missingBinaryMessage('7z'));
    const normalizedEntry = entryName.replace(/\\/g, '/');
    if (normalizedEntry.startsWith('/') || normalizedEntry.split('/').some(part => part === '..' || part.includes(':'))) {
        throw new Error('Invalid metadata entry path.');
    }
    const tempDir = await fsp.mkdtemp(path.join(os.tmpdir(), 'BookManager_Rating_'));
    try {
        const xmlPath = path.join(tempDir, normalizedEntry);
        await fsp.mkdir(path.dirname(xmlPath), { recursive: true });
        await fsp.writeFile(xmlPath, xml, 'utf8');
        await runProcess(sevenZExe, ['a', '-t7z', filePath, normalizedEntry, '-y'], { cwd: tempDir });
    } finally {
        await fsp.rm(tempDir, { recursive: true, force: true });
    }
}

async function injectComicInfo(filePath, metadata, sevenZExe, lang = 'ko') {
  const support = metadataWriteSupport(filePath, lang);
  if (!support.supported) throw new Error(support.message);

  if (isZipArchive(filePath)) {
    const existing = await readExistingComicMetadata(filePath);
    await replaceZipEntry(filePath, 'ComicInfo.xml', createComicInfoXml(metadata, existing?.comicInfoXml || ''), {
      removeMatchingBasename: true,
    });
    return true;
  }

  if (!sevenZExe) {
    const error = new Error(missingBinaryMessage('7z'));
    error.code = 'TOOL_MISSING';
    error.telemetryTool = '7z';
    throw error;
  }

  const tempDir = await fsp.mkdtemp(path.join(os.tmpdir(), 'BookManager_Metadata_'));
  let operationError;
  try {
    const entries = await listArchiveEntries(filePath, sevenZExe);
    const existing = await readExistingComicMetadata(filePath, sevenZExe, entries);
    const xmlPath = path.join(tempDir, 'ComicInfo.xml');
    await fsp.writeFile(xmlPath, createComicInfoXml(metadata, existing?.comicInfoXml || ''), 'utf8');
    const existingNames = comicInfoArchiveEntries(entries).map(entry => entry.name);
    if (existingNames.length) {
      await runProcess(sevenZExe, ['d', '-y', '-spd', '-ssc', '--', filePath, ...existingNames], { telemetryTool: '7z' });
    }
    await runProcess(sevenZExe, ['a', filePath, 'ComicInfo.xml', '-mx=0', '-mmt=on'], { cwd: tempDir, telemetryTool: '7z' });
    return true;
  } catch (error) {
    operationError = withErrorStage(error, 'write-metadata');
    throw operationError;
  } finally {
    try {
      await fsp.rm(tempDir, { recursive: true, force: true });
    } catch (error) {
      if (!operationError) throw withErrorStage(error, 'cleanup');
    }
  }
}

function recordMetadataSaveSuccess(stats, item, filePath) {
  stats.success.push(item.name || path.basename(filePath));
  stats.successPaths.push(path.resolve(filePath).replace(/\\/g, '/').normalize('NFC'));
}

async function readMetadataLogState(filePath, item, options) {
    const snapshot = { file: await readOperationFileState(filePath), metadata: null, cover: null, details: [] };
    try {
        if (isEpub(filePath)) {
            const epub = await readEpubPackage(filePath);
            if (!epub) throw new Error('EPUB package could not be read.');
            snapshot.file = await readOperationFileState(filePath, epub.entries);
            snapshot.metadata = parseEpubMetadata(epub.opfXml);
            const cover = findEpubCoverEntry(epub.entries, epub.opfPath, epub.opfXml);
            snapshot.cover = cover ? { name: cover.name, fingerprint: `${cover.crc}:${cover.uncompressedSize}` } : { name: '', fingerprint: '' };
        } else if (isPdf(filePath)) {
            snapshot.metadata = (await analyzePdfDocument(filePath, { includeCover: false })).metadata || {};
        } else if (isAudioPath(filePath)) {
            const audio = await readAudioMetadata(filePath, { includeCover: Boolean(item.audioCoverChange) });
            snapshot.metadata = metadataFromAudioAnalysis(audio);
            if (item.audioCoverChange) {
                const cover = audio?.artwork;
                snapshot.cover = {
                    name: cover?.buffer ? `${cover.mimeType || 'image'} (${cover.buffer.length} bytes)` : '',
                    fingerprint: cover?.buffer ? createHash('sha256').update(cover.buffer).digest('hex') : '',
                };
            }
        } else if (isDocument(filePath)) {
            const { libraryDb, shouldClose } = await createLibraryDbHandle(options);
            try {
                if (!libraryDb) throw new Error('Metadata database is unavailable.');
                if (isTextMetadataPath(filePath)) {
                    const stored = await libraryDb.getTextMetadata(await getTextContentHash(filePath));
                    const legacy = stored ? null : await libraryDb.getFileInfo(filePath);
                    snapshot.metadata = stored?.metadata || metadataFromLibraryRecord(legacy);
                    const coverPath = stored?.coverPath || legacy?.cover_override_path || '';
                    snapshot.cover = { name: coverPath, fingerprint: coverPath };
                } else {
                    snapshot.metadata = metadataFromLibraryRecord(await libraryDb.getFileInfo(filePath));
                }
            } finally {
                await closeMetadataDatabase(libraryDb, shouldClose);
            }
        } else {
            const entries = isZipArchive(filePath)
                ? await listZipEntriesFromFile(filePath)
                : await listArchiveEntries(filePath, options.sevenZExe);
            snapshot.file = await readOperationFileState(filePath, entries);
            const stored = await readExistingComicMetadata(filePath, options.sevenZExe, entries);
            snapshot.metadata = stored?.metadata || {};
            snapshot.format = stored?.format || '';
        }
    } catch (error) {
        snapshot.details.push(options.lang === 'en'
            ? `Could not read stored metadata: ${error.message}`
            : `저장된 메타데이터를 읽지 못함: ${error.message}`);
    }
    return snapshot;
}

function metadataLogChanges(before, after, options) {
    const changes = [];
    const aliases = {
        SeriesGroup: 'sgroup', Volume: 'vol', Number: 'num', PageCount: 'page', Summary: 'sum',
        Penciller: 'pen', Colorist: 'color', Letterer: 'letter', CoverArtist: 'cover', Publisher: 'pub',
        Imprint: 'imp', Tags: 'tags_lbl', Characters: 'char', AgeRating: 'age', CommunityRating: 'rating',
        LanguageISO: 'iso', Manga: 'dir', BlackAndWhite: 'bw',
    };
    if (before.metadata && after.metadata) {
        for (const field of new Set([...Object.keys(before.metadata), ...Object.keys(after.metadata)])) {
            const previous = before.metadata[field] ?? '';
            const next = after.metadata[field] ?? '';
            const comparable = value => typeof value === 'object' ? JSON.stringify(value) : String(value);
            if (comparable(previous) === comparable(next)) continue;
            const key = `t3_f_${aliases[field] || field.toLowerCase()}`;
            const translated = taskText(options.lang, key);
            changes.push({ label: translated === key ? field : translated.replace(/\s+/g, ' '), before: previous, after: next });
        }
    }
    if (before.format !== undefined && after.format !== undefined && before.format !== after.format) {
        changes.push({ label: options.lang === 'en' ? 'Metadata format' : '메타데이터 형식', before: before.format, after: after.format });
    }
    if (before.cover && after.cover && before.cover.fingerprint !== after.cover.fingerprint) {
        changes.push({ kind: 'cover', label: options.lang === 'en' ? 'Cover image' : '표지 이미지', before: before.cover.name, after: after.cover.name });
    }
    return changes;
}

export async function saveMetadataItems(items, options = {}, onProgress) {
  const sevenZExe = options.sevenZExe;

  const targets = (items || []).filter(item => item.checked !== false);
  const stats = { success: [], successPaths: [], skip: [], error: [] };
    const textMetadataUpdates = [];
  const errors = [];
  let cancelled = false;

  for (let index = 0; index < targets.length; index += 1) {
    if (options.shouldCancel?.()) {
      cancelled = true;
      break;
    }
    const item = targets[index];
    onProgress?.({
      progress: Math.round((index / Math.max(targets.length, 1)) * 100),
      message: taskText(options.lang, 'task_metadata_saving', { index: index + 1, total: targets.length, name: item.name }),
    });

    const filePath = item.filepath || item.path || '';
    const extension = path.extname(filePath);
    const token = `${process.pid}_${Date.now()}_${Math.random().toString(16).slice(2)}`;
    const tempArchive = path.join(
      path.dirname(filePath),
      `.${path.basename(filePath, extension)}.bookmanager_metadata_${token}${extension}`,
    );
    const sourceHoldingPath = `${filePath}.bookmanager.metadata.${token}.old`;
    const logBefore = options.file_processing_log_enabled === true
        ? await readMetadataLogState(filePath, item, options)
        : null;
    const successCountBefore = stats.success.length;
    const errorCountBefore = stats.error.length;
    const skipCountBefore = stats.skip.length;
    let stage = 'prepare';
    try {
        if (isTextMetadataPath(filePath)) {
            stage = 'write-database';
            const { libraryDb, shouldClose } = await createLibraryDbHandle(options);
            let operationError;
            try {
                stage = 'write-metadata';
                const saved = await saveTextMetadata(filePath, {
                    libraryDb,
                    metadata: item.metadata || {},
                    record: metadataToLibraryRecord(item),
                    coverChange: item.txtCoverChange,
                    thumbnailDir: options.thumbnailDir,
                    textCoverEncoder: options.textCoverEncoder,
                    expectedContentHash: item.textContentHash,
                });
                textMetadataUpdates.push({
                    filepath: filePath,
                    textContentHash: saved.contentHash,
                    textCoverPath: saved.coverPath,
                    coverOverridePath: saved.coverPath,
                });
                recordMetadataSaveSuccess(stats, item, filePath);
                continue;
            } catch (error) {
                operationError = withErrorStage(error, stage);
                throw operationError;
            } finally {
                await closeMetadataDatabase(libraryDb, shouldClose, operationError);
            }
        }
      if (isAudioPath(filePath)) {
        const support = metadataWriteSupport(filePath, options.lang);
        if (!support.supported) {
          stats.skip.push(`${item.name || filePath} - ${support.message}`);
          continue;
        }
        stage = 'write-database';
        const result = await writeAudioMetadataItem(
          item,
          filePath,
          token,
          options,
        );
        if (result.cancelled) {
          cancelled = true;
          break;
        }
        recordMetadataSaveSuccess(stats, item, filePath);
        continue;
      }

      if (isDocument(filePath) && !isEpub(filePath) && !isPdf(filePath)) {
        stage = 'write-database';
        await persistDocumentMetadata(item, options);
        await refreshChangedAudioCoverThumbnail(item, filePath, options);
        recordMetadataSaveSuccess(stats, item, filePath);
        continue;
      }

      const support = metadataWriteSupport(filePath, options.lang);
      if (!support.supported) {
        stats.skip.push(`${item.name || filePath} - ${support.message}`);
        continue;
      }

      stage = 'inspect';
      if (!isEpub(filePath) && !isPdf(filePath) && !(await hasComicInfoMetadataChanges(filePath, item.metadata || {}, sevenZExe))) {
        recordMetadataSaveSuccess(stats, item, filePath);
        continue;
      }

      if (isZipArchive(filePath)) {
        let backupCreated = false;
        try {
          stage = 'write-metadata';
          await injectComicInfoFastZip(filePath, item.metadata || {}, {
            lang: options.lang,
            shouldCancel: options.shouldCancel,
            beforeWrite: async () => {
              if (options.backup_on && !backupCreated) {
                stage = 'backup';
                await createMetadataBackup(filePath, extension, token);
                backupCreated = true;
                stage = 'write-metadata';
              }
            },
          });
          await persistDocumentMetadataIfPossible(item, options).catch(() => {});
          recordMetadataSaveSuccess(stats, item, filePath);
          continue;
        } catch (error) {
          if (error.code !== 'ZIP_APPEND_UNSUPPORTED') throw error;
        }
      }

      stage = 'direct-copy';
      await fsp.copyFile(filePath, tempArchive);
      stage = 'write-metadata';
      if (isEpub(filePath)) {
        await injectEpubMetadata(tempArchive, item.metadata || {}, options.lang, item.epubCoverChange || null, options);
      } else if (isPdf(filePath)) {
        await injectPdfMetadata(tempArchive, item.metadata || {}, options.lang);
      } else {
        await injectComicInfo(tempArchive, item.metadata || {}, sevenZExe, options.lang);
      }
      if (options.shouldCancel?.()) {
        cancelled = true;
        break;
      }

      if (options.backup_on) {
        stage = 'backup';
        await createMetadataBackup(filePath, extension, token);
      }

      stage = 'write-output';
      await fsp.rm(sourceHoldingPath, { force: true }).catch(() => {});
      await fsp.rename(filePath, sourceHoldingPath);
      try {
        await fsp.rename(tempArchive, filePath);
      } catch (error) {
        await fsp.rm(filePath, { force: true }).catch(() => {});
        if (fs.existsSync(sourceHoldingPath)) {
          await fsp.rename(sourceHoldingPath, filePath);
        }
        throw error;
      }
      await fsp.rm(sourceHoldingPath, { force: true }).catch(error => {
        console.warn(`[Metadata] Previous source cleanup failed: ${sourceHoldingPath}`, error.message);
      });
      await persistDocumentMetadataIfPossible(item, options).catch(() => {});
      await refreshChangedEpubCoverThumbnail(item, filePath, options);
      recordMetadataSaveSuccess(stats, item, filePath);
    } catch (error) {
        if (error.code === 'TASK_CANCELLED') cancelled = true;
        else {
            errors.push(withErrorStage(error, stage));
            const message = error.code === 'EBUSY' && error.syscall === 'open'
                ? taskText(options.lang, 'task_metadata_file_busy')
                : error.message;
            stats.error.push(`${item.name || filePath} - ${message}`);
        }
    } finally {
      await fsp.rm(tempArchive, { force: true }).catch(() => {});
      if (fs.existsSync(sourceHoldingPath) && !fs.existsSync(filePath)) {
        await fsp.rename(sourceHoldingPath, filePath).catch(() => {});
      }
        if (logBefore) {
            const logAfter = await readMetadataLogState(filePath, item, options);
            const status = stats.success.length > successCountBefore ? 'success'
                : stats.error.length > errorCountBefore ? 'error'
                    : cancelled ? 'cancelled' : 'skipped';
            const changes = metadataLogChanges(logBefore, logAfter, options);
            const details = [...logBefore.details, ...logAfter.details];
            if (isTextMetadataPath(filePath)) {
                details.push(options.lang === 'en' ? 'Metadata storage: BookManager database. Text content is unchanged.' : '메타데이터 저장 위치: 북매니저 데이터베이스. 텍스트 본문은 변경하지 않음.');
            }
            if (logBefore.cover && logAfter.cover
                && logBefore.cover.fingerprint !== logAfter.cover.fingerprint
                && logBefore.cover.name === logAfter.cover.name) {
                details.push(options.lang === 'en' ? 'Cover image content changed.' : '표지 이미지 내용 변경.');
            }
            if (status === 'success' && changes.length === 0 && details.length === 0) {
                details.push(options.lang === 'en' ? 'No metadata value changes.' : '메타데이터 값 변경 없음.');
            }
            const result = await appendFileOperationLog({
                operation: 'metadata',
                sourcePath: filePath,
                before: logBefore.file,
                outputs: [logAfter.file],
                changes,
                details,
                warnings: [...logBefore.details, ...logAfter.details],
                status,
                message: stats.error.length > errorCountBefore ? stats.error.at(-1)
                    : stats.skip.length > skipCountBefore ? stats.skip.at(-1) : undefined,
            }, options);
            stats.error.push(...result.warnings);
        }
    }
    if (cancelled || options.shouldCancel?.()) {
      cancelled = true;
      break;
    }
  }

  if (!cancelled) {
    onProgress?.({ progress: 100, message: taskText(options.lang, 'task_done') });
  }
  return attachOperationErrors({ stats, cancelled, textMetadataUpdates }, errors);
}
