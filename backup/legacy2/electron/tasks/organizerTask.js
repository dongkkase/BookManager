import fs from 'fs';
import fsp from 'fs/promises';
import os from 'os';
import path from 'path';
import { spawn } from 'child_process';
import { cleanDisplayTitle, extractCoreTitle, formatLeafName, isGarbageFolderName, resolveTitles } from '../parsers/parser.js';
import { missingBinaryMessage } from '../binaryPolicy.js';
import { attachOperationErrors } from '../operationDiagnostics.js';
import { createArchiveFailureClassifier } from '../archiveFailureReason.js';
import { createOrganizerRenameBatches } from '../organizerRenamePolicy.js';
import { listZipEntries, listZipEntriesFromFile, readZipEntry, readZipEntryFromFile } from '../core/zipArchive.js';
import { translate } from '../../src/utils/i18n.js';
import { appendFileOperationLog, readOperationFileState } from '../fileOperationLog.js';
import { resolveArchiveResultPaths } from '../archiveResultPaths.js';

const ARCHIVE_EXTS = new Set(['.zip', '.cbz', '.cbr', '.7z', '.rar']);
const NESTED_ARCHIVE_EXTS = new Set(['.zip', '.cbz', '.cbr', '.7z', '.rar', '.cb7', '.alz', '.egg']);
const IMAGE_EXTS = new Set(['.jpg', '.jpeg', '.jpe', '.jfif', '.png', '.webp', '.bmp', '.gif', '.tif', '.tiff', '.avif', '.heic', '.heif']);

function taskText(lang, key, values) {
  return translate(key, lang || 'ko', values);
}

function naturalCompare(a, b) {
  return String(a).localeCompare(String(b), undefined, { numeric: true, sensitivity: 'base' });
}

function isArchive(filePath) {
  return ARCHIVE_EXTS.has(normalizedExt(filePath));
}

function isImage(entryPath) {
  return IMAGE_EXTS.has(normalizedExt(entryPath));
}

function isNestedArchive(entryPath) {
  return NESTED_ARCHIVE_EXTS.has(normalizedExt(entryPath));
}

function normalizedExt(filePath) {
  const name = path.basename(String(filePath || ''))
    .normalize('NFC')
    .replace(/[\s"'“”‘’\u200b-\u200f\u202a-\u202e\u2060\ufeff]+$/giu, '')
    .toLowerCase();
  const match = name.match(/(\.[^.\\/]+)$/);
  return match ? match[1].trim() : '';
}

function isWebpConvertible(entryPath) {
  return ['.jpg', '.jpeg', '.png', '.bmp'].includes(path.extname(entryPath).toLowerCase());
}

function isMacArchiveMetadataPath(entryPath) {
  const parts = String(entryPath || '')
    .replace(/\\/g, '/')
    .normalize('NFC')
    .split('/')
    .filter(Boolean);
  return parts.some(part => part === '__MACOSX' || part.startsWith('._'));
}

function isMacArchiveMetadataName(name) {
  const normalized = String(name || '').normalize('NFC');
  return normalized === '__MACOSX' || normalized.startsWith('._');
}

function safeName(name) {
  return String(name || '')
    .replace(/[\\/:*?"<>|]/g, '_')
    .replace(/^[._\-\s]+/, '')
    .trim() || 'Untitled';
}

async function expandInputPaths(paths) {
  const archives = [];

  async function walk(currentPath) {
    let stat;
    try {
      stat = await fsp.stat(currentPath);
    } catch {
      return;
    }

    if (stat.isFile() && isArchive(currentPath)) {
      archives.push(currentPath);
      return;
    }

    if (!stat.isDirectory()) return;
    const parts = currentPath.split(path.sep);
    if (parts.includes('bak')) return;

    const entries = await fsp.readdir(currentPath, { withFileTypes: true });
    for (const entry of entries) {
      await walk(path.join(currentPath, entry.name));
    }
  }

  for (const inputPath of paths || []) {
    await walk(inputPath);
  }

  return [...new Set(archives)].sort(naturalCompare);
}

async function directUnsupportedInputs(paths) {
  const skipped = [];
  for (const inputPath of paths || []) {
    try {
      const stat = await fsp.stat(inputPath);
      if (stat.isFile() && !isArchive(inputPath)) {
        skipped.push(`${path.basename(inputPath)} (unsupported extension: ${normalizedExt(inputPath) || 'none'})`);
      }
    } catch {
      skipped.push(`${path.basename(inputPath)} (not found)`);
    }
  }
  return skipped;
}

function withErrorStage(error, stage) {
    const original = error instanceof Error ? error : new Error(String(error));
    if (!original.telemetryStage) original.telemetryStage = stage;
    return original;
}

function withProcessDetails(error, tool, exitCode, signal) {
    if (tool === '7z' || tool === 'cwebp') error.telemetryTool = tool;
    if (Number.isInteger(exitCode)) error.exitCode = exitCode;
    if (signal) error.signal = signal;
    return error;
}

function runProcess(command, args, options = {}) {
    return new Promise((resolve, reject) => {
        const captureOutput = options.captureOutput !== false;
        const maxOutputLength = options.maxOutputLength ?? Infinity;
        const failureClassifier = options.telemetryTool === '7z' ? createArchiveFailureClassifier() : null;
        const child = spawn(command, args, {
            cwd: options.cwd,
            windowsHide: true,
            stdio: ['ignore', captureOutput ? 'pipe' : 'ignore', captureOutput ? 'pipe' : 'ignore'],
        });
        let stdout = '';
        let stderr = '';
        if (captureOutput) {
            child.stdout.setEncoding('utf8');
            child.stderr.setEncoding('utf8');
            child.stdout.on('data', data => {
                failureClassifier?.write('stdout', data);
                stdout = (stdout + data).slice(-maxOutputLength);
            });
            child.stderr.on('data', data => {
                failureClassifier?.write('stderr', data);
                stderr = (stderr + data).slice(-maxOutputLength);
            });
        }
        child.on('error', error => reject(withProcessDetails(error, options.telemetryTool)));
        child.on('close', (code, signal) => {
            if (code === 0 || code === 1) resolve({ code, stdout, stderr });
            else {
                const error = new Error(stderr || stdout || `${command} exited with ${code}`);
                error.code = 'PROCESS_FAILED';
                if (options.telemetryTool === '7z') {
                    error.telemetryReason = failureClassifier.finish();
                }
                reject(withProcessDetails(error, options.telemetryTool, code, signal));
            }
        });
    });
}

function runQuietProcess(command, args, options = {}) {
    const processArgs = options.telemetryTool === '7z' ? [...args, '-sccUTF-8'] : args;
    return runProcess(command, processArgs, {
        ...options,
        captureOutput: options.telemetryTool === '7z',
        maxOutputLength: 16 * 1024,
    });
}

function needsSevenZipArchiveAlias(filePath) {
  if (process.platform !== 'darwin') return false;
  return !/^[\x20-\x7e]+$/.test(String(filePath || '')) || /[*?]/.test(String(filePath || ''));
}

async function withSevenZipArchivePath(filePath, operation) {
  if (!needsSevenZipArchiveAlias(filePath)) return operation(filePath);

  const tempDir = await fsp.mkdtemp(path.join(os.tmpdir(), 'BookManager_7z_'));
  const ext = normalizedExt(filePath) || '.archive';
  const aliasPath = path.join(tempDir, `archive${ext}`);
  let operationError;
  try {
    try {
      await fsp.link(filePath, aliasPath);
    } catch {
      await fsp.copyFile(filePath, aliasPath);
    }
    return await operation(aliasPath);
  } catch (error) {
    operationError = error;
    throw error;
  } finally {
    try {
      await fsp.rm(tempDir, { recursive: true, force: true });
    } catch (error) {
      if (!operationError) throw withErrorStage(error, 'cleanup');
    }
  }
}

async function isUsableConvertedWebp(filePath) {
  try {
    const stat = await fsp.stat(filePath);
    if (stat.size <= 0) return false;
    const handle = await fsp.open(filePath, 'r');
    try {
      const header = Buffer.alloc(12);
      const { bytesRead } = await handle.read(header, 0, header.length, 0);
      return bytesRead >= 12
        && header.toString('ascii', 0, 4) === 'RIFF'
        && header.toString('ascii', 8, 12) === 'WEBP';
    } finally {
      await handle.close();
    }
  } catch {
    return false;
  }
}

async function listWith7z(filePath, sevenZExe) {
  if (!sevenZExe) return [];
  const { stdout } = await withSevenZipArchivePath(
    filePath,
    archivePath => runProcess(sevenZExe, ['l', '-slt', archivePath], { telemetryTool: '7z' }),
  );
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
    } else if (current && key === 'Packed Size' && value.trim() !== '') {
        current.compressedSize = Number(value);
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

function withoutMacMetadata(entries = []) {
  return entries.filter(entry => !isMacArchiveMetadataPath(entry.name));
}

function zipEntriesToArchiveEntries(entries = []) {
  return entries.map(entry => ({
    name: entry.name,
    isDir: entry.isDirectory,
    size: entry.uncompressedSize || entry.compressedSize,
    zipEntry: entry,
  }));
}

async function listArchiveEntries(filePath, sevenZExe) {
  const ext = normalizedExt(filePath);
  if (ext === '.zip' || ext === '.cbz') {
    try {
      return withoutMacMetadata(zipEntriesToArchiveEntries(await listZipEntriesFromFile(filePath)));
    } catch {
      return withoutMacMetadata(await listWith7z(filePath, sevenZExe));
    }
  }
  return withoutMacMetadata(await listWith7z(filePath, sevenZExe));
}

function comparableArchiveName(value = '') {
  return String(value || '')
    .replace(/\\/g, '/')
    .split('/')
    .filter(Boolean)
    .pop()
    ?.normalize('NFC')
    .replace(/[\s"'“”‘’\u200b-\u200f\u202a-\u202e\u2060\ufeff]+$/giu, '')
    .toLowerCase() || '';
}

function stripKnownArchiveExtension(value = '') {
  return String(value || '').replace(/\.(zip|cbz|cbr|7z|rar|cb7|alz|egg)$/i, '');
}

function isSameArchiveWrapperName(entryPath = '', sourcePath = '') {
  const entryName = comparableArchiveName(entryPath);
  const archiveName = comparableArchiveName(sourcePath);
  if (!entryName || !archiveName) return false;
  return entryName === archiveName
    || stripKnownArchiveExtension(entryName) === stripKnownArchiveExtension(archiveName);
}

function sharedArchiveWrapperPrefix(targetEntries = [], sourcePath = '') {
  if (!sourcePath || targetEntries.length === 0) return '';
  const firstParts = targetEntries
    .map(entry => String(entry.name || '').replace(/\\/g, '/').split('/').filter(Boolean))
    .filter(parts => parts.length > 1);
  if (firstParts.length !== targetEntries.length) return '';

  const top = firstParts[0][0];
  if (!top || firstParts.some(parts => parts[0] !== top)) return '';

  const topName = comparableArchiveName(top);
  const archiveName = comparableArchiveName(sourcePath);
  if (!topName || !archiveName) return '';
  if (topName === archiveName) return top;
  if (stripKnownArchiveExtension(topName) === stripKnownArchiveExtension(archiveName)) return top;
  return '';
}

function stripWrapperPrefix(entryPath = '', wrapperPrefix = '') {
  const normalized = String(entryPath || '').replace(/\\/g, '/');
  if (!wrapperPrefix) return normalized;
  const parts = normalized.split('/').filter(Boolean);
  if (parts[0] !== wrapperPrefix) return normalized;
  return parts.slice(1).join('/');
}

function getLeafGroups(entries, sourcePath = '') {
  const targetEntries = entries
    .filter(entry => !entry.isDir && (isImage(entry.name) || isNestedArchive(entry.name)))
    .sort((a, b) => naturalCompare(a.name, b.name));

  if (targetEntries.length === 0) return [];

  const wrapperPrefix = sharedArchiveWrapperPrefix(targetEntries, sourcePath);
  const groups = new Map();
  for (const entry of targetEntries) {
    const originalNormalized = entry.name.replace(/\\/g, '/');
    const normalized = stripWrapperPrefix(originalNormalized, wrapperPrefix);
    const parts = normalized.split('/').filter(Boolean);
    const nestedArchive = isNestedArchive(normalized);
    let key = 'Root_Files';

    if (nestedArchive) {
      key = normalized.replace(/\.[^.\\/]+$/, '') || path.basename(normalized, path.extname(normalized));
    } else if (parts.length > 1) {
      const top = parts[0];
      const topLower = top.toLowerCase();
      const isPartFolder = /(\d+\s*부(?![가-힣])|제\s*\d+\s*부(?![가-힣])|시즌|season|part)/i.test(topLower);
      key = isPartFolder && parts.length > 2 ? `${top}/${parts[1]}` : top;
    }
    if (!groups.has(key)) {
      groups.set(key, {
        name: key,
        images: [],
        type: nestedArchive ? 'archive' : key === 'Root_Files' ? 'archive' : 'folder',
        inner_path: nestedArchive ? normalized : '',
        source_inner_path: nestedArchive ? originalNormalized : '',
        source_entry: nestedArchive ? entry.zipEntry || null : null,
      });
    }
    const group = groups.get(key);
    group.images.push(normalized);
    if (nestedArchive) {
      group.type = 'archive';
      group.inner_path = normalized;
      group.source_inner_path = originalNormalized;
      group.source_entry = entry.zipEntry || group.source_entry || null;
    }
  }

  return [...groups.values()].sort((a, b) => naturalCompare(a.name, b.name));
}

async function expandSingleNestedArchiveWrapper(sourcePath, groups = []) {
  if (groups.length !== 1) return groups;
  const wrapperGroup = groups[0];
  const sourceExt = normalizedExt(sourcePath);
  const wrapperExt = normalizedExt(wrapperGroup.inner_path);
  if (!['.zip', '.cbz'].includes(sourceExt) || !['.zip', '.cbz'].includes(wrapperExt)) return groups;
  if (!wrapperGroup.source_entry || !isSameArchiveWrapperName(wrapperGroup.inner_path, sourcePath)) return groups;

  const wrapperBuffer = await readZipEntryFromFile(sourcePath, wrapperGroup.source_entry);
  if (!wrapperBuffer) return groups;

  const wrapperEntries = withoutMacMetadata(zipEntriesToArchiveEntries(listZipEntries(wrapperBuffer)));
  const nestedGroups = getLeafGroups(wrapperEntries, wrapperGroup.inner_path);
  if (nestedGroups.length <= 1) return groups;

  return nestedGroups.map(group => ({
    ...group,
    wrapper_inner_path: wrapperGroup.source_inner_path || wrapperGroup.inner_path,
    wrapper_source_entry: wrapperGroup.source_entry,
  }));
}

function countImageEntries(entries = []) {
  return entries.filter(entry => !entry.isDir && !entry.isDirectory && isImage(entry.name)).length;
}

async function countNestedZipImagesFromSourceZip(sourcePath, group) {
  const sourceExt = normalizedExt(sourcePath);
  const nestedExt = normalizedExt(group.inner_path);
  if (!['.zip', '.cbz'].includes(sourceExt) || !['.zip', '.cbz'].includes(nestedExt)) return null;
  if (!group.source_entry) return null;
  const buffer = await readZipEntryFromFile(sourcePath, group.source_entry);
  if (!buffer) return null;
  return countImageEntries(listZipEntries(buffer));
}

async function wrapperArchiveBuffer(sourcePath, group, cache) {
  if (!group.wrapper_source_entry) return null;
  const key = group.wrapper_inner_path
    || group.wrapper_source_entry.localHeaderOffset
    || group.wrapper_source_entry.name
    || 'wrapper';
  if (!cache.has(key)) {
    cache.set(key, readZipEntryFromFile(sourcePath, group.wrapper_source_entry).catch(() => null));
  }
  return cache.get(key);
}

async function countNestedZipImagesFromWrapper(sourcePath, group, cache) {
  if (!group.wrapper_source_entry || !group.source_entry) return null;
  const nestedExt = normalizedExt(group.inner_path);
  if (!['.zip', '.cbz'].includes(nestedExt)) return null;
  const wrapperBuffer = await wrapperArchiveBuffer(sourcePath, group, cache);
  if (!wrapperBuffer) return null;
  const nestedBuffer = readZipEntry(wrapperBuffer, group.source_entry);
  if (!nestedBuffer) return null;
  return countImageEntries(listZipEntries(nestedBuffer));
}

async function findExtractedArchive(rootDir, innerPath) {
  const normalizedTarget = normalizeInnerArchivePath(innerPath);
  const directPath = path.join(rootDir, ...normalizedTarget.split('/').filter(Boolean));
  if (fs.existsSync(directPath)) return directPath;
  const targetName = path.basename(normalizedTarget);
  let found = '';
  async function walk(currentDir) {
    if (found) return;
    const entries = await fsp.readdir(currentDir, { withFileTypes: true });
    for (const entry of entries) {
      if (isMacArchiveMetadataName(entry.name)) continue;
      const fullPath = path.join(currentDir, entry.name);
      if (entry.isDirectory()) {
        await walk(fullPath);
      } else if (entry.isFile() && entry.name === targetName) {
        found = fullPath;
        return;
      }
    }
  }
  await walk(rootDir);
  return found;
}

async function countNestedArchiveImagesWith7z(sourcePath, group, sevenZExe) {
  if (!sevenZExe || !group.inner_path) return null;
  if (group.wrapper_source_entry) return null;
  const tempDir = await fsp.mkdtemp(path.join(os.tmpdir(), 'BookManager_NestedCount_'));
  try {
    await withSevenZipArchivePath(
      sourcePath,
      archivePath => runQuietProcess(sevenZExe, ['x', archivePath, group.source_inner_path || group.inner_path, `-o${tempDir}`, '-y'], { telemetryTool: '7z' }),
    );
    const nestedPath = await findExtractedArchive(tempDir, group.inner_path);
    if (!nestedPath) return null;
    const entries = await listArchiveEntries(nestedPath, sevenZExe);
    return countImageEntries(entries);
  } catch {
    return null;
  } finally {
    await fsp.rm(tempDir, { recursive: true, force: true });
  }
}

async function resolveGroupImageCount(sourcePath, group, sevenZExe) {
  if (!group.inner_path) return countImageEntries(group.images.map(name => ({ name, isDir: false })));
  const directCount = await countNestedZipImagesFromSourceZip(sourcePath, group);
  if (Number.isFinite(directCount)) return directCount;
  const extractedCount = await countNestedArchiveImagesWith7z(sourcePath, group, sevenZExe);
  if (Number.isFinite(extractedCount)) return extractedCount;
  return group.images.length;
}

function maxAnalysisWorkers(options = {}, totalCount = 1) {
  const configured = Number(options.max_analysis_threads ?? options.maxAnalysisThreads);
  const fallback = Math.max(1, Math.min(4, (os.cpus()?.length || 2) - 1));
  const workerCount = Number.isFinite(configured) && configured > 0
    ? Math.floor(configured)
    : fallback;
  return Math.min(Math.max(1, totalCount), workerCount);
}

async function mapWithConcurrency(items, workerCount, mapper) {
  const results = new Array(items.length);
  let cursor = 0;

  async function worker() {
    while (cursor < items.length) {
      const index = cursor;
      cursor += 1;
      results[index] = await mapper(items[index], index);
    }
  }

  await Promise.all(Array.from({ length: workerCount }, worker));
  return results;
}

async function resolveGroupImageCounts(sourcePath, groups, sevenZExe, options = {}) {
  if (options.fastAnalyze || options.skipNestedImageCounts) {
    return groups.map(group => ({
      ...group,
      image_count: group.inner_path
        ? Math.max(1, group.images.length)
        : countImageEntries(group.images.map(name => ({ name, isDir: false }))),
    }));
  }

  const wrapperCache = new Map();
  return mapWithConcurrency(
    groups,
    Math.min(2, Math.max(1, groups.length)),
    async group => {
      const wrapperCount = await countNestedZipImagesFromWrapper(sourcePath, group, wrapperCache);
      return {
        ...group,
        image_count: Number.isFinite(wrapperCount)
          ? wrapperCount
          : await resolveGroupImageCount(sourcePath, group, sevenZExe),
      };
    },
  );
}

function describeNoImageEntries(entries = []) {
  const extensions = [...new Set(entries
    .filter(entry => !entry.isDir)
    .map(entry => path.extname(entry.name).toLowerCase())
    .filter(Boolean))]
    .sort(naturalCompare);
  const extensionText = extensions.length > 0 ? extensions.join(', ') : 'none';
  return `no supported images: entries=${entries.length}, extensions=${extensionText}`;
}

function applyLangFormat(name, lang, forceUnit = '') {
  const match = String(name).match(/^(.*?)\s*(?:v|c)?([\d.\-~]+)\s*(권|화|巻|話|vol\.?|ch\.?|volume|chapter)?(?:\s*(외전|번외|side\s*story|spin[\s-]*off|special|특별편|한정판|limited(?:\s+edition)?))?\s*$/i);
  if (!match) return String(name).trim();

  let base = match[1].trim();
  const num = match[2].trim();
  const detectedUnit = (match[3] || '').trim();
  const tail = (match[4] || '').trim();
  const isChapter = forceUnit === '화' || /^(화|話|c|ch\.?|chapter)$/i.test(detectedUnit);
  if (tail) base = `${base} ${tail}`.trim();

  if (lang === 'en') {
    const unit = isChapter ? 'c' : 'v';
    return base ? `${base} ${unit}${num}` : `${unit}${num}`;
  }
  if (lang === 'ja') {
    const unit = isChapter ? '話' : '巻';
    return base ? `${base} ${num}${unit}` : `${num}${unit}`;
  }
  const unit = isChapter ? '화' : '권';
  return base ? `${base} ${num}${unit}` : `${num}${unit}`;
}

function organizerSeriesTitle(filename, fallbackTitle) {
    const stem = path.basename(filename, path.extname(filename));
    let title = extractCoreTitle(stem);
    if (!/(?:시즌|season|part)\s*\d+(?:[.,]\d+)?$/i.test(title)) {
        title = title
            .replace(/\s+(?:(?:v|vol\.?|volume|c|ch\.?|chapter)\s*)?\d+(?:\.\d+)?\s*$/i, '')
            .replace(/(?<=\p{L})0\d+(?:\.\d+)?$/u, '')
            .trim();
    }
    return title && /\p{L}/u.test(title) && !isGarbageFolderName(stem)
        ? title : extractCoreTitle(fallbackTitle);
}

export async function analyzeOrganizerInputs(paths, options = {}, onProgress) {
  const lang = options.lang || 'ko';
  const archives = await expandInputPaths(paths);
  const skippedFiles = await directUnsupportedInputs(paths);
  let completed = 0;

  const analyzed = await mapWithConcurrency(archives, maxAnalysisWorkers(options, archives.length), async (filePath, index) => {
    const filename = path.basename(filePath);
    onProgress?.({
      progress: Math.round((index / Math.max(archives.length, 1)) * 100),
      message: taskText(lang, 'task_organizer_analyzing', { index: index + 1, total: archives.length, name: filename }),
    });

    try {
      const entries = await listArchiveEntries(filePath, options.sevenZExe);
      const leafGroups = await expandSingleNestedArchiveWrapper(filePath, getLeafGroups(entries, filePath));
      const groups = await resolveGroupImageCounts(filePath, leafGroups, options.sevenZExe, options);
      if (groups.length === 0) {
        return { skipped: `${filename} (${describeNoImageEntries(entries)})` };
      }

      const stat = await fsp.stat(filePath);
      const firstImageName = groups[0]?.images?.[0] ? path.basename(groups[0].images[0], path.extname(groups[0].images[0])) : '';
      const [displayTitle, coreTitle] = resolveTitles(filePath, firstImageName);
      const volumes = groups.map((group, groupIndex) => {
        const leafBaseName = path.basename(group.name.replace(/\\/g, '/'));
        const isSingleRootFiles = groups.length === 1 && group.name === 'Root_Files';
        const leafNameForTitle = isSingleRootFiles
          ? filename
          : leafBaseName;
        const rawName = formatLeafName(
          coreTitle,
          leafNameForTitle,
          isSingleRootFiles ? 0 : groupIndex,
          isSingleRootFiles ? 1 : groups.length,
          lang,
        );
        const extractedName = applyLangFormat(rawName, lang);
        return {
          id: `${filePath}:${groupIndex}`,
          original_path: group.name,
          original_basename: leafBaseName,
          extracted_name: extractedName,
          new_name: extractedName,
          type: group.type || (group.name === 'Root_Files' ? 'archive' : 'folder'),
          inner_path: group.inner_path || '',
          source_ext: group.inner_path ? normalizedExt(group.inner_path) : normalizedExt(filePath),
          image_count: group.image_count,
          spinoff_folder: /외전|번외|side\s*story|spin[\s-]*off/i.test(group.name),
        };
      });

      return { item: {
        id: filePath,
        filepath: filePath,
        name: filename,
        checked: true,
        out_path: path.dirname(filePath),
        clean_title: cleanDisplayTitle(displayTitle),
        core_title: extractCoreTitle(coreTitle),
        series_title: organizerSeriesTitle(filename, coreTitle),
        size_mb: stat.size / (1024 * 1024),
        page_count: groups.reduce((sum, group) => sum + group.image_count, 0),
        volumes,
      } };
    } catch (error) {
      return { skipped: `${filename} (${error.message})` };
    } finally {
      completed += 1;
      onProgress?.({
        progress: Math.round((completed / Math.max(archives.length, 1)) * 100),
        message: taskText(lang, 'task_organizer_analyzing', { index: completed, total: archives.length, name: filename }),
      });
    }
  });

  const results = [];
  for (const result of analyzed) {
    if (result?.item) results.push(result.item);
    if (result?.skipped) skippedFiles.push(result.skipped);
  }

  onProgress?.({ progress: 100, message: taskText(lang, 'task_analysis_done') });
  return { items: results, skippedFiles };
}

function targetExtFor(filePath, targetFormat) {
  if (!targetFormat || targetFormat === 'none') return normalizedExt(filePath) || path.extname(filePath).toLowerCase();
  return `.${String(targetFormat).replace(/^\./, '').toLowerCase()}`;
}

function isSameArchiveFormat(sourceExt, targetExt) {
  const zipFamily = new Set(['.zip', '.cbz', '.cbr']);
  if (zipFamily.has(sourceExt) && zipFamily.has(targetExt)) return true;
  return sourceExt === targetExt;
}

function normalizeInnerArchivePath(entryPath) {
  return String(entryPath || '').replace(/\\/g, '/').normalize('NFC');
}

function stripFirstPathComponent(entryPath) {
  const parts = normalizeInnerArchivePath(entryPath).split('/').filter(Boolean);
  return parts.length > 1 ? parts.slice(1).join('/') : '';
}

function reservationKey(filePath) {
  const resolved = path.resolve(filePath).normalize('NFC');
  return process.platform === 'win32' || process.platform === 'darwin'
    ? resolved.toLowerCase()
    : resolved;
}

function reservePath(filePath, reservedPaths) {
  if (!reservedPaths) return;
  reservedPaths.add(reservationKey(filePath));
}

function releasePath(filePath, reservedPaths) {
  if (!reservedPaths) return;
  reservedPaths.delete(reservationKey(filePath));
}

function releasePaths(filePaths, reservedPaths) {
  for (const filePath of filePaths || []) {
    releasePath(filePath, reservedPaths);
  }
}

function pathIsReserved(filePath, reservedPaths) {
  return Boolean(reservedPaths?.has(reservationKey(filePath)));
}

async function uniquePath(basePath, reservedPaths) {
  if (!fs.existsSync(basePath) && !pathIsReserved(basePath, reservedPaths)) {
    reservePath(basePath, reservedPaths);
    return basePath;
  }
  const dir = path.dirname(basePath);
  const ext = path.extname(basePath);
  const stem = path.basename(basePath, ext);
  let counter = 1;
  while (true) {
    const candidate = path.join(dir, `${stem}_${counter}${ext}`);
    if (!fs.existsSync(candidate) && !pathIsReserved(candidate, reservedPaths)) {
      reservePath(candidate, reservedPaths);
      return candidate;
    }
    counter += 1;
  }
}

function isOrganizerSourcePath(targetPath, sourcePath) {
    if (path.resolve(targetPath) === path.resolve(sourcePath)) return true;
    if (reservationKey(targetPath) !== reservationKey(sourcePath)) return false;
    try {
        const targetStat = fs.statSync(targetPath, { bigint: true });
        const sourceStat = fs.statSync(sourcePath, { bigint: true });
        return sourceStat.ino !== 0n
            && targetStat.dev === sourceStat.dev
            && targetStat.ino === sourceStat.ino;
    } catch {
        return false;
    }
}

async function uniqueOrganizerTargetPath(basePath, sourcePath, allowSourcePath = false, reservedPaths) {
  if (!fs.existsSync(basePath) && !pathIsReserved(basePath, reservedPaths)) {
    reservePath(basePath, reservedPaths);
    return basePath;
  }
  if (
    allowSourcePath
    && isOrganizerSourcePath(basePath, sourcePath)
    && !pathIsReserved(basePath, reservedPaths)
  ) {
    reservePath(sourcePath, reservedPaths);
    return sourcePath;
  }

  const dir = path.dirname(basePath);
  const ext = path.extname(basePath);
  const stem = path.basename(basePath, ext);
  let counter = 1;
  while (true) {
    const candidate = path.join(dir, `${stem}_${counter}${ext}`);
    if (!fs.existsSync(candidate) && !pathIsReserved(candidate, reservedPaths)) {
      reservePath(candidate, reservedPaths);
      return candidate;
    }
    counter += 1;
  }
}

async function outputLocalTempArchivePath(finalPath, label = 'output') {
  const outDir = path.dirname(finalPath);
  await fsp.mkdir(outDir, { recursive: true });
  return uniquePath(path.join(
    outDir,
    `.bookmanager-${label}-${process.pid}-${Date.now()}-${Math.random().toString(16).slice(2)}.partial`,
  ));
}

async function getActualRoot(dir) {
  let current = dir;
  while (true) {
    const entries = await fsp.readdir(current, { withFileTypes: true });
    const dirs = entries.filter(entry => entry.isDirectory());
    const images = entries.filter(entry => entry.isFile() && isImage(entry.name));
    if (dirs.length === 1 && images.length === 0) {
      current = path.join(current, dirs[0].name);
    } else {
      return current;
    }
  }
}

async function getImageLeaves(actualRoot) {
  const rootImages = [];
  const leaves = new Set();

  async function walk(currentDir) {
    const entries = await fsp.readdir(currentDir, { withFileTypes: true });
    for (const entry of entries) {
      const fullPath = path.join(currentDir, entry.name);
      if (entry.isDirectory()) {
        await walk(fullPath);
      } else if (entry.isFile() && isImage(entry.name)) {
        const rel = path.relative(actualRoot, currentDir);
        if (!rel) {
          rootImages.push(fullPath);
        } else {
          const parts = rel.split(path.sep).filter(Boolean);
          const top = parts[0];
          const isPartFolder = /(\d+\s*부(?![가-힣])|제\s*\d+\s*부(?![가-힣])|시즌|season|part)/i.test(top);
          leaves.add(path.join(actualRoot, isPartFolder && parts.length > 1 ? path.join(top, parts[1]) : top));
        }
      }
    }
  }

  await walk(actualRoot);
  if (rootImages.length > 0 && leaves.size === 0) leaves.add(actualRoot);
  return [...leaves].sort(naturalCompare);
}

async function convertImagesToWebp(rootDir, cwebpExe, quality = 85) {
  if (!cwebpExe) return 0;
  let converted = 0;
  async function walk(currentDir) {
    const entries = await fsp.readdir(currentDir, { withFileTypes: true });
    for (const entry of entries) {
      const fullPath = path.join(currentDir, entry.name);
      if (entry.isDirectory()) {
        await walk(fullPath);
      } else if (entry.isFile() && isWebpConvertible(entry.name)) {
        const webpPath = path.join(currentDir, `${path.basename(entry.name, path.extname(entry.name))}.webp`);
        const tempPath = await uniquePath(path.join(currentDir, `${path.basename(entry.name, path.extname(entry.name))}.tmp.webp`));
        try {
          await runQuietProcess(cwebpExe, [fullPath, '-o', tempPath, '-q', String(Math.max(1, Math.min(100, Number(quality) || 85)))], { telemetryTool: 'cwebp' });
          if (!await isUsableConvertedWebp(tempPath)) {
            await fsp.rm(tempPath, { force: true }).catch(() => {});
            continue;
          }
          if (fs.existsSync(webpPath)) await fsp.rm(webpPath, { force: true });
          await fsp.rename(tempPath, webpPath);
          await fsp.rm(fullPath, { force: true });
          converted += 1;
        } catch {
          await fsp.rm(tempPath, { force: true }).catch(() => {});
        }
      }
    }
  }
  await walk(rootDir);
  return converted;
}

async function collectNestedArchives(rootDir) {
  const nested = [];
  async function collect(currentDir) {
    const entries = await fsp.readdir(currentDir, { withFileTypes: true });
    entries.sort((a, b) => naturalCompare(a.name, b.name));
    for (const entry of entries) {
      if (isMacArchiveMetadataName(entry.name)) continue;
      const fullPath = path.join(currentDir, entry.name);
      if (entry.isDirectory()) await collect(fullPath);
      else if (entry.isFile() && isArchive(fullPath)) nested.push(fullPath);
    }
  }
  await collect(rootDir);
  return nested;
}

async function extractNestedArchives(rootDir, sevenZExe, shouldCancel, lang) {
  const queue = await collectNestedArchives(rootDir);
  const queued = new Set(queue.map(reservationKey));

  for (let index = 0; index < queue.length; index += 1) {
    if (shouldCancel?.()) throw new Error('ORGANIZER_CANCELLED');
    const archivePath = queue[index];
    if (!fs.existsSync(archivePath)) continue;
    const destination = archivePath.slice(0, -path.extname(archivePath).length);
    await fsp.mkdir(destination, { recursive: true });
    try {
        await withSevenZipArchivePath(
            archivePath,
            safeArchivePath => runQuietProcess(sevenZExe, ['x', safeArchivePath, `-o${destination}`, '-y'], { telemetryTool: '7z' }),
        );
    } catch (error) {
        error.message = taskText(lang, 'task_nested_archive_extract_failed', {
            name: path.relative(rootDir, archivePath),
            error: error.message,
        });
        throw error;
    }
    await fsp.rm(archivePath, { force: true });

    const discovered = await collectNestedArchives(destination);
    for (const nestedPath of discovered) {
      const key = reservationKey(nestedPath);
      if (queued.has(key)) continue;
      queued.add(key);
      queue.push(nestedPath);
    }
  }
}

async function createFlatStaging(leaf, tempBase, options = {}) {
  const staging = path.join(tempBase, `flat_${Math.random().toString(16).slice(2)}`);
  const linkFile = options.linkFile || fsp.link;
  const copyFile = options.flatCopyFile || fsp.copyFile;
  await fsp.mkdir(staging, { recursive: true });
  async function walk(currentDir) {
    const entries = await fsp.readdir(currentDir, { withFileTypes: true });
    entries.sort((a, b) => naturalCompare(a.name, b.name));
    for (const entry of entries) {
      if (isMacArchiveMetadataName(entry.name)) continue;
      const fullPath = path.join(currentDir, entry.name);
      if (entry.isDirectory()) {
        if (path.resolve(fullPath) === path.resolve(staging)) continue;
        await walk(fullPath);
      } else if (entry.isFile() && isImage(entry.name)) {
        const target = await uniquePath(path.join(staging, entry.name));
        try {
          await linkFile(fullPath, target);
        } catch {
          await copyFile(fullPath, target);
        }
      }
    }
  }
  await walk(leaf);
  return staging;
}

async function movePreparedFile(sourcePath, finalPath, options = {}) {
  const renameFile = options.renameFile || fsp.rename;
  const copyFile = options.copyFile || fsp.copyFile;
  try {
    await renameFile(sourcePath, finalPath);
    return;
  } catch (error) {
    if (error?.code !== 'EXDEV') throw error;
  }

  try {
    await copyFile(sourcePath, finalPath);
  } catch (copyError) {
    await fsp.rm(finalPath, { force: true }).catch(() => {});
    throw copyError;
  }
  await fsp.rm(sourcePath, { force: true }).catch(() => {});
}

async function replaceSourceWithPreparedArchive(sourcePath, preparedArchive, finalPath, options = {}) {
  const holdingPath = await uniquePath(`${sourcePath}.bookmanager.tmp`);
  await fsp.rename(sourcePath, holdingPath);
  try {
    if (fs.existsSync(finalPath)) await fsp.rm(finalPath, { force: true });
    await movePreparedFile(preparedArchive, finalPath, options);
    await fsp.rm(holdingPath, { force: true });
  } catch (error) {
    await fsp.rm(finalPath, { force: true }).catch(() => {});
    if (fs.existsSync(holdingPath)) await fsp.rename(holdingPath, sourcePath);
    throw error;
  }
}

async function writePreparedArchive(sourcePath, preparedArchive, finalPath, options = {}) {
  const filename = path.basename(sourcePath);

  if (options.backup_on) {
    const backupDir = path.join(path.dirname(sourcePath), 'bak');
    await fsp.mkdir(backupDir, { recursive: true });
    await fsp.copyFile(sourcePath, await uniquePath(path.join(backupDir, filename)));
  }

  if (options.deleteOriginal === false) {
    await movePreparedFile(preparedArchive, finalPath, options);
    return;
  }

  if (path.resolve(sourcePath) === path.resolve(finalPath)) {
    await replaceSourceWithPreparedArchive(sourcePath, preparedArchive, finalPath, options);
    return;
  }

  await replaceSourceWithPreparedArchive(sourcePath, preparedArchive, finalPath, options);
}

async function renameOrganizerArchiveDirectly(sourcePath, renamePairs, finalPath, entries, options = {}) {
  const sevenZExe = options.sevenZExe;
  const filename = path.basename(sourcePath);
  let tempArchive = await outputLocalTempArchivePath(finalPath, 'rename');

  try {
    await fsp.copyFile(sourcePath, tempArchive);
    for (const batch of createOrganizerRenameBatches(renamePairs, sevenZExe, tempArchive, entries)) {
      if (options.shouldCancel?.()) return { cancelled: true, message: filename, created: [] };
      const args = [];
      for (const pair of batch) {
        args.push(pair.oldPath, pair.newPath);
      }
      await runQuietProcess(sevenZExe, ['rn', tempArchive, ...args], { telemetryTool: '7z' });
    }

    if (options.shouldCancel?.()) return { cancelled: true, message: filename, created: [] };
    await writePreparedArchive(sourcePath, tempArchive, finalPath, options);
    tempArchive = '';
    return { success: true, message: filename, created: [finalPath] };
  } finally {
    if (tempArchive) await fsp.rm(tempArchive, { force: true }).catch(() => {});
  }
}

async function copyOrganizerArchiveDirectly(sourcePath, finalPath, options = {}) {
  const filename = path.basename(sourcePath);
  const renameFile = options.renameFile || fsp.rename;
  const copyFile = options.copyFile || fsp.copyFile;

  if (options.backup_on) {
    const backupDir = path.join(path.dirname(sourcePath), 'bak');
    await fsp.mkdir(backupDir, { recursive: true });
    await copyFile(sourcePath, await uniquePath(path.join(backupDir, filename)));
  }

  if (options.shouldCancel?.()) return { cancelled: true, message: filename, created: [] };

  if (options.deleteOriginal !== false) {
    if (path.resolve(sourcePath) === path.resolve(finalPath)) {
      return { success: true, message: filename, created: [finalPath] };
    }
    try {
      await renameFile(sourcePath, finalPath);
      return { success: true, message: filename, created: [finalPath] };
    } catch (error) {
      if (error?.code !== 'EXDEV') throw error;
    }
  }

  let tempArchive = await outputLocalTempArchivePath(finalPath, 'copy');
  try {
    await copyFile(sourcePath, tempArchive);
    if (options.shouldCancel?.()) return { cancelled: true, message: filename, created: [] };
    await movePreparedFile(tempArchive, finalPath, options);
    tempArchive = '';
    if (options.deleteOriginal !== false) {
      try {
        await fsp.rm(sourcePath, { force: true });
      } catch (error) {
        await fsp.rm(finalPath, { force: true }).catch(() => {});
        throw error;
      }
    }
    return { success: true, message: filename, created: [finalPath] };
  } finally {
    if (tempArchive) await fsp.rm(tempArchive, { force: true }).catch(() => {});
  }
}

function canUseOrganizerDirectPath(item, sourceExt, targetExt, options = {}) {
  const volumes = item.volumes || [];
  return volumes.length === 1
    && isSameArchiveFormat(sourceExt, targetExt)
    && !(options.flatten_folders || options.flattenFolders)
    && !(options.webp_conversion || options.webpConversion);
}

async function tryProcessOrganizerItemDirectly(item, sourceExt, targetExt, options = {}) {
  if (!canUseOrganizerDirectPath(item, sourceExt, targetExt, options)) return null;

  const sourcePath = item.filepath;
  const volume = (item.volumes || [])[0];
  const outDir = item.out_path || path.dirname(sourcePath);
  const volumeName = safeName(volume?.new_name || item.clean_title || path.basename(sourcePath, path.extname(sourcePath)));
  await fsp.mkdir(outDir, { recursive: true });
  const finalPath = await uniqueOrganizerTargetPath(
    path.join(outDir, `${volumeName}${targetExt}`),
    sourcePath,
    options.deleteOriginal !== false,
    options.reservedOutputPaths,
  );

  if (options.shouldCancel?.()) {
    releasePath(finalPath, options.reservedOutputPaths);
    return { cancelled: true, message: path.basename(sourcePath), created: [] };
  }

  try {
    if (volume?.type !== 'folder') {
      if (volume?.inner_path) {
        releasePath(finalPath, options.reservedOutputPaths);
        return null;
      }
      const result = await copyOrganizerArchiveDirectly(sourcePath, finalPath, options);
      if (result.cancelled) releasePath(finalPath, options.reservedOutputPaths);
      return result;
    }

    const entries = await listArchiveEntries(sourcePath, options.sevenZExe);
    const originalPath = normalizeInnerArchivePath(volume.original_path || '');
    if (!originalPath) {
      const result = await copyOrganizerArchiveDirectly(sourcePath, finalPath, options);
      if (result.cancelled) releasePath(finalPath, options.reservedOutputPaths);
      return result;
    }

    const prefix = originalPath.endsWith('/') ? originalPath : `${originalPath}/`;
    const renamePairs = entries
      .filter(entry => !entry.isDir)
      .map(entry => {
        const oldPath = normalizeInnerArchivePath(entry.name);
        if (!oldPath.startsWith(prefix)) return null;
        const newPath = stripFirstPathComponent(oldPath);
        if (!newPath || oldPath === newPath) return null;
        return { oldPath, newPath };
      })
      .filter(Boolean);

    if (renamePairs.length === 0) {
      releasePath(finalPath, options.reservedOutputPaths);
      return null;
    }
    return await renameOrganizerArchiveDirectly(sourcePath, renamePairs, finalPath, entries, options);
  } catch (error) {
    releasePath(finalPath, options.reservedOutputPaths);
    throw error;
  }
}

async function processOrganizerItem(item, options) {
  const sevenZExe = options.sevenZExe;
  if (!sevenZExe) {
    const error = new Error(missingBinaryMessage('7z'));
    error.code = 'TOOL_MISSING';
    throw withErrorStage(withProcessDetails(error, '7z'), 'prepare');
  }

  const sourcePath = item.filepath;
  const filename = path.basename(sourcePath);
  const sourceExt = normalizedExt(sourcePath) || path.extname(sourcePath).toLowerCase();
  const targetExt = targetExtFor(sourcePath, options.target_format);
  const directResult = await tryProcessOrganizerItemDirectly(item, sourceExt, targetExt, options).catch(() => null);
  if (directResult) return directResult;

  const tempBase = path.join(os.tmpdir(), `BookManager_Organizer_${Date.now()}_${Math.random().toString(16).slice(2)}`);
  const created = [];
  const tempArchives = [];
  const reservedTargets = [];
  let sourceReplacement;
  let stage = 'prepare';
  let operationError;

  try {
    await fsp.mkdir(tempBase, { recursive: true });
    if (options.shouldCancel?.()) return { cancelled: true, message: filename, created: [] };
    stage = 'extract';
    await withSevenZipArchivePath(
      sourcePath,
      archivePath => runQuietProcess(sevenZExe, ['x', archivePath, `-o${tempBase}`, '-y'], { telemetryTool: '7z' }),
    );
    stage = 'extract-nested';
    await extractNestedArchives(tempBase, sevenZExe, options.shouldCancel, options.lang);
    stage = 'inspect';
    const actualRoot = await getActualRoot(tempBase);
    const leaves = await getImageLeaves(actualRoot);
    if (leaves.length === 0) {
      const error = new Error(taskText(options.lang, 'task_no_images_or_extract_failed'));
      error.code = 'ARCHIVE_NO_IMAGES';
      throw error;
    }

    const volumes = item.volumes || [];
    const archiveType = targetExt === '.7z' ? '-t7z' : '-tzip';

    for (let index = 0; index < leaves.length; index += 1) {
      if (options.shouldCancel?.()) {
        for (const createdPath of created) await fsp.rm(createdPath, { force: true }).catch(() => {});
        releasePaths(reservedTargets, options.reservedOutputPaths);
        return { cancelled: true, message: filename, created: [] };
      }
      const leaf = leaves[index];
      const volumeName = safeName(volumes[index]?.new_name || `${item.clean_title || path.basename(sourcePath, path.extname(sourcePath))} ${String(index + 1).padStart(2, '0')}권`);
      const outDir = item.out_path || path.dirname(sourcePath);
      stage = 'write-output';
      await fsp.mkdir(outDir, { recursive: true });
      const targetPath = await uniqueOrganizerTargetPath(
        path.join(outDir, `${volumeName}${targetExt}`),
        sourcePath,
        options.deleteOriginal !== false,
        options.reservedOutputPaths,
      );
      reservedTargets.push(targetPath);
      const tempArchive = await outputLocalTempArchivePath(targetPath, 'done');
      tempArchives.push(tempArchive);

      if (options.webp_conversion || options.webpConversion) {
        stage = 'convert-images';
        await convertImagesToWebp(leaf, options.cwebpExe, options.img_quality ?? options.jpg_quality ?? 85);
      }
      stage = 'flatten';
      const packRoot = options.flatten_folders || options.flattenFolders
        ? await createFlatStaging(leaf, tempBase, options)
        : leaf;
      if (options.shouldCancel?.()) {
        for (const createdPath of created) await fsp.rm(createdPath, { force: true }).catch(() => {});
        releasePaths(reservedTargets, options.reservedOutputPaths);
        return { cancelled: true, message: filename, created: [] };
      }
      stage = 'pack';
      await runQuietProcess(sevenZExe, ['a', archiveType, tempArchive, '*', '-mx=0', '-mmt=on'], { cwd: packRoot, telemetryTool: '7z' });
      stage = 'write-output';
      if (path.resolve(targetPath) === path.resolve(sourcePath)) {
        sourceReplacement = { tempArchive, index };
        continue;
      }
      await movePreparedFile(tempArchive, targetPath, options);
      created.push(targetPath);
    }

    if (options.shouldCancel?.()) {
      for (const createdPath of created) await fsp.rm(createdPath, { force: true }).catch(() => {});
      releasePaths(reservedTargets, options.reservedOutputPaths);
      return { cancelled: true, message: filename, created: [] };
    }

    if (options.backup_on) {
      stage = 'backup';
      const backupDir = path.join(path.dirname(sourcePath), 'bak');
      await fsp.mkdir(backupDir, { recursive: true });
      await fsp.copyFile(sourcePath, await uniquePath(path.join(backupDir, filename)));
    }

    if (options.deleteOriginal !== false) {
      if (sourceReplacement) {
        stage = 'write-output';
        await replaceSourceWithPreparedArchive(sourcePath, sourceReplacement.tempArchive, sourcePath, options);
        created.splice(sourceReplacement.index, 0, sourcePath);
      } else {
        stage = 'remove-source';
        await fsp.unlink(sourcePath);
      }
    }

    return { success: true, message: filename, created };
  } catch (error) {
    operationError = withErrorStage(error, stage);
    for (const createdPath of created) {
      await fsp.rm(createdPath, { force: true }).catch(() => {});
    }
    releasePaths(reservedTargets, options.reservedOutputPaths);
    throw operationError;
  } finally {
    for (const tempArchive of tempArchives) {
      await fsp.rm(tempArchive, { force: true }).catch(() => {});
    }
    try {
      await fsp.rm(tempBase, { recursive: true, force: true });
    } catch (error) {
      if (!operationError) throw withErrorStage(error, 'cleanup');
    }
  }
}

function maxExecutionWorkers(options = {}, totalCount = 1) {
  const configured = Math.max(1, Math.floor(Number(options.max_threads ?? options.maxThreads) || 1));
  return Math.min(Math.max(1, totalCount), configured, 2);
}

async function organizerLogState(filePath, options) {
    let entries;
    try {
        entries = ['.zip', '.cbz'].includes(normalizedExt(filePath))
            ? await listZipEntriesFromFile(filePath)
            : await listWith7z(filePath, options.sevenZExe);
    } catch {
        // Logging must not prevent an archive operation when inspection fails.
    }
    return readOperationFileState(filePath, entries);
}

async function logOrganizerResult(item, before, result, options, error) {
    if (options.file_processing_log_enabled !== true) return [];
    const english = options.lang === 'en';
    const outputPaths = result?.created?.length ? result.created : [item.filepath];
    const outputs = await Promise.all(outputPaths.map(filePath => organizerLogState(filePath, options)));
    const changes = [];
    const beforeNames = before?.entries?.filter(entry => !entry.isDirectory && !entry.isDir).map(entry => entry.name);
    const afterNames = outputs.every(output => Array.isArray(output.entries))
        ? outputs.flatMap(output => output.entries
            .filter(entry => !entry.isDirectory && !entry.isDir)
            .map(entry => `${path.basename(output.path)} / ${entry.name}`))
        : undefined;
    if (beforeNames && afterNames) {
        changes.push({
            label: english ? 'Archive structure' : '압축 파일 구조',
            before: beforeNames.map(name => `${path.basename(item.filepath)} / ${name}`),
            after: afterNames,
        });
    }
    const { warnings } = await appendFileOperationLog({
        operation: 'organizer',
        sourcePath: item.filepath,
        before,
        outputs,
        changes,
        status: result?.cancelled || error?.message === 'ORGANIZER_CANCELLED' ? 'cancelled' : error ? 'error' : 'success',
        message: error?.message || result?.message,
        details: result?.success ? [
            english ? `Output archives: ${outputs.length}` : `저장한 압축 파일: ${outputs.length}개`,
            english
                ? `Original backup requested: ${options.backup_on ? 'yes' : 'no'}`
                : `원본 백업 설정: ${options.backup_on ? '켜짐' : '꺼짐'}`,
        ] : [],
    }, options);
    return warnings;
}

export async function executeOrganizer(items, options = {}, onProgress) {
  const targets = (items || []).filter(item => item.checked !== false);
  const stats = { success: [], skip: [], error: [] };
  const createdFiles = [];
  const errors = [];
  let cancelled = false;
  let completed = 0;
  const externalShouldCancel = options.shouldCancel;
  const workerOptions = {
    ...options,
    reservedOutputPaths: new Set(),
    shouldCancel: () => cancelled || externalShouldCancel?.(),
  };

  const results = await mapWithConcurrency(
    targets,
    maxExecutionWorkers(options, targets.length),
    async (item, index) => {
      if (workerOptions.shouldCancel()) {
        cancelled = true;
        return { index, item, notStarted: true };
      }
      onProgress?.({
        progress: Math.round((completed / Math.max(targets.length, 1)) * 100),
        message: taskText(options.lang, 'task_processing_item', { index: index + 1, total: targets.length, name: item.name }),
      });

      const before = options.file_processing_log_enabled === true
          ? await organizerLogState(item.filepath, options)
          : null;
      try {
        const result = await processOrganizerItem(item, workerOptions);
        result.created = await resolveArchiveResultPaths(result.created);
        const logWarnings = await logOrganizerResult(item, before, result, options);
        if (result.cancelled) {
          cancelled = true;
          return { index, item, cancelled: true, logWarnings };
        }
        return { index, item, result, logWarnings };
      } catch (error) {
        const wasCancelled = error?.message === 'ORGANIZER_CANCELLED' || workerOptions.shouldCancel();
        const logWarnings = await logOrganizerResult(item, before, { cancelled: wasCancelled }, options, error);
        if (wasCancelled) {
          cancelled = true;
          return { index, item, cancelled: true, logWarnings };
        }
        return { index, item, error, logWarnings };
      } finally {
        completed += 1;
        onProgress?.({
          progress: Math.round((completed / Math.max(targets.length, 1)) * 100),
          message: taskText(options.lang, 'task_processing_item', { index: index + 1, total: targets.length, name: item.name }),
        });
      }
    },
  );

  for (const outcome of results) {
    if (!outcome || outcome.notStarted) continue;
    const item = outcome.item;
    stats.error.push(...(outcome.logWarnings || []));
    if (outcome.cancelled) {
      stats.skip.push(`${item.name || path.basename(item.filepath)} (Cancelled)`);
      continue;
    }
    if (outcome.error) {
      errors.push(outcome.error);
        const error = outcome.error;
        const message = error.code === 'PROCESS_FAILED' && error.telemetryTool === '7z'
            && error.telemetryStage === 'extract' && error.telemetryReason === 'corrupt-data'
            ? taskText(options.lang, 'task_organizer_corrupt_archive', { error: error.message })
            : error.message;
        stats.error.push(`${item.name || item.filepath} - ${message}`);
      continue;
    }
    stats.success.push(outcome.result.message);
    createdFiles.push(...outcome.result.created);
  }

  if (!cancelled) onProgress?.({ progress: 100, message: taskText(options.lang, 'task_done') });
  return attachOperationErrors({ stats, createdFiles, cancelled }, errors);
}
