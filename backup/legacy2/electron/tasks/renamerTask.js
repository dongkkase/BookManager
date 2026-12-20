import fs from 'fs';
import fsp from 'fs/promises';
import os from 'os';
import path from 'path';
import { spawn } from 'child_process';
import { randomUUID } from 'crypto';
import { missingBinaryMessage } from '../binaryPolicy.js';
import { attachOperationErrors } from '../operationDiagnostics.js';
import { createArchiveFailureClassifier } from '../archiveFailureReason.js';
import {
    listZipEntriesFromFile,
    readZipEntryFromFile,
} from '../core/zipArchive.js';
import { translate } from '../../src/utils/i18n.js';
import { renamerConflicts } from '../../src/renamerPolicy.js';
import { appendFileOperationLog, readOperationFileState } from '../fileOperationLog.js';
import { resolveArchiveResultPaths } from '../archiveResultPaths.js';

const ARCHIVE_EXTS = new Set(['.zip', '.cbz', '.cbr', '.7z', '.rar']);
const JPEG_EXTS = new Set(['.jpg', '.jpeg', '.jfif']);
const IMAGE_EXTS = new Set([...JPEG_EXTS, '.png', '.webp', '.bmp', '.gif']);
const NESTED_ARCHIVE_EXTS = new Set(['.zip', '.cbz', '.cbr', '.7z', '.rar', '.alz', '.egg']);
const RENAMER_ARCHIVE_COMPRESSION_MODES = new Set(['auto', 'fast', 'maximum']);
const BUSY_FS_ERROR_CODES = new Set(['EBUSY', 'EPERM', 'EACCES']);
const BUSY_FS_RETRY_DELAYS_MS = [100, 250, 500, 1000, 1500, 2500, 4000];

function taskText(lang, key, values) {
    return translate(key, lang || 'en', values);
}

function delay(ms) {
    return new Promise(resolve => setTimeout(resolve, ms));
}

function taskCancelledError() {
    const error = new Error(taskText('ko', 'msg_cancelled'));
    error.code = 'TASK_CANCELLED';
    return error;
}

async function retryBusyFsOperation(operation, options = {}) {
    for (let attempt = 0; attempt <= BUSY_FS_RETRY_DELAYS_MS.length; attempt += 1) {
        try {
            return await operation();
        } catch (error) {
            const isBusy = BUSY_FS_ERROR_CODES.has(error?.code);
            if (isBusy && options.shouldCancel?.()) throw taskCancelledError();
            const canRetry = isBusy && attempt < BUSY_FS_RETRY_DELAYS_MS.length;
            if (!canRetry) throw error;
            await delay(BUSY_FS_RETRY_DELAYS_MS[attempt]);
        }
    }
    return undefined;
}

async function renameWithBusyRetry(src, dest, options = {}) {
    return retryBusyFsOperation(() => {
        if (options.shouldCancel?.()) throw taskCancelledError();
        return fsp.rename(src, dest);
    }, options);
}

async function rmWithBusyRetry(targetPath, options = {}) {
    return retryBusyFsOperation(() => fsp.rm(targetPath, options.rmOptions || { force: true }), options);
}

function decimalDigitValue(char) {
    const code = char.codePointAt(0);
    if (code >= 0x30 && code <= 0x39) return code - 0x30;
    if (code >= 0xff10 && code <= 0xff19) return code - 0xff10;
    if (code >= 0x660 && code <= 0x669) return code - 0x660;
    if (code >= 0x6f0 && code <= 0x6f9) return code - 0x6f0;
    if (code >= 0x966 && code <= 0x96f) return code - 0x966;
    if (code >= 0x9e6 && code <= 0x9ef) return code - 0x9e6;
    if (code >= 0xa66 && code <= 0xa6f) return code - 0xa66;
    if (code >= 0xae6 && code <= 0xaef) return code - 0xae6;
    if (code >= 0xb66 && code <= 0xb6f) return code - 0xb66;
    if (code >= 0xbe6 && code <= 0xbef) return code - 0xbe6;
    if (code >= 0xc66 && code <= 0xc6f) return code - 0xc66;
    if (code >= 0xce6 && code <= 0xcef) return code - 0xce6;
    if (code >= 0xd66 && code <= 0xd6f) return code - 0xd66;
    if (code >= 0xe50 && code <= 0xe59) return code - 0xe50;
    if (code >= 0xed0 && code <= 0xed9) return code - 0xed0;
    if (code >= 0xf20 && code <= 0xf29) return code - 0xf20;
    return null;
}

function decimalTokenToAscii(token) {
    let digits = '';
    for (const char of String(token)) {
        const value = decimalDigitValue(char);
        if (value === null) return null;
        digits += String(value);
    }
    return digits;
}

function pythonNaturalKey(value) {
    return String(value || '')
        .replace(/\\/g, '/')
        .split('/')
        .map(part => part
            .split(/(\p{Decimal_Number}+)/u)
            .filter(Boolean)
            .map(token => {
                const asciiDigits = decimalTokenToAscii(token);
                if (asciiDigits !== null) {
                    const normalized = asciiDigits.replace(/^0+/, '') || '0';
                    return normalized.padStart(10, '0');
                }
                return token.toLowerCase();
            }));
}

function comparePythonNaturalKeys(left, right) {
    const leftKey = pythonNaturalKey(left);
    const rightKey = pythonNaturalKey(right);
    const groupCount = Math.max(leftKey.length, rightKey.length);

    for (let groupIndex = 0; groupIndex < groupCount; groupIndex += 1) {
        const leftGroup = leftKey[groupIndex] || [];
        const rightGroup = rightKey[groupIndex] || [];
        const tokenCount = Math.max(leftGroup.length, rightGroup.length);

        for (let tokenIndex = 0; tokenIndex < tokenCount; tokenIndex += 1) {
            const leftToken = leftGroup[tokenIndex];
            const rightToken = rightGroup[tokenIndex];
            if (leftToken === rightToken) continue;
            if (leftToken === undefined) return -1;
            if (rightToken === undefined) return 1;
            return leftToken < rightToken ? -1 : 1;
        }
    }

    return 0;
}

function naturalCompare(a, b) {
    return comparePythonNaturalKeys(a, b);
}

function isArchive(filePath) {
  return ARCHIVE_EXTS.has(path.extname(filePath).toLowerCase());
}

function isImage(entryPath) {
  return IMAGE_EXTS.has(path.extname(entryPath).toLowerCase());
}

function normalizeInnerPath(entryPath) {
  return String(entryPath || '').replace(/\\/g, '/').normalize('NFC');
}

function safeName(name) {
  return String(name || '')
    .replace(/[\\/:*?"<>|]/g, '_')
    .replace(/^[._\-\s]+/, '')
    .trim() || 'Page';
}

function trailingPageNumber(entryPath = '') {
    const normalizedPath = normalizeInnerPath(entryPath);
    const directory = path.posix.dirname(normalizedPath);
    const baseName = path.posix.basename(normalizedPath, path.posix.extname(normalizedPath));
    const match = baseName.match(/(\p{Decimal_Number}+)\s*$/u);
    if (!match) return null;
    const asciiDigits = decimalTokenToAscii(match[1]);
    if (asciiDigits === null) return null;
    return {
        groupKey: `${directory === '.' ? '' : directory}/${baseName.slice(0, match.index)}`,
        page: Number.parseInt(asciiDigits, 10),
    };
}

export function missingPageNumbersForEntries(entries = []) {
    const groups = new Map();
    for (const entry of entries) {
        const parsed = trailingPageNumber(entry.name || entry.originalPath || entry.oldName || '');
        if (!parsed || !Number.isFinite(parsed.page)) continue;
        if (!groups.has(parsed.groupKey)) groups.set(parsed.groupKey, new Set());
        groups.get(parsed.groupKey).add(parsed.page);
    }

    const missing = new Set();
    for (const pages of groups.values()) {
        if (pages.size < 2) continue;
        const sorted = [...pages].sort((a, b) => a - b);
        for (let page = sorted[0]; page <= sorted.at(-1); page += 1) {
            if (!pages.has(page)) missing.add(page);
        }
    }

    return [...missing].sort((a, b) => a - b);
}

function imageQuality(options = {}) {
    const value = Number(options.img_quality ?? options.jpg_quality ?? 100);
    if (!Number.isFinite(value)) return 100;
    return Math.max(1, Math.min(100, Math.round(value)));
}

function isRemovableJpegMetadataMarker(marker) {
    return marker === 0xfe || (marker >= 0xe1 && marker <= 0xef && marker !== 0xee);
}

export function hasJpegRemovableMetadata(buffer) {
    if (!Buffer.isBuffer(buffer) || buffer.length < 4) return false;
    if (buffer[0] !== 0xff || buffer[1] !== 0xd8) return false;

    let offset = 2;
    while (offset + 4 <= buffer.length) {
        while (offset < buffer.length && buffer[offset] === 0xff) offset += 1;
        if (offset >= buffer.length) return false;

        const marker = buffer[offset];
        offset += 1;

        if (marker === 0xda || marker === 0xd9) return false;
        if (marker === 0x01 || (marker >= 0xd0 && marker <= 0xd7)) continue;
        if (offset + 2 > buffer.length) return false;

        const segmentLength = buffer.readUInt16BE(offset);
        if (segmentLength < 2) return false;
        const segmentEnd = offset + segmentLength;

        if (isRemovableJpegMetadataMarker(marker)) {
            return true;
        }
        if (segmentEnd > buffer.length) return false;
        offset = segmentEnd;
    }

    return false;
}

export function stripJpegRemovableMetadata(buffer) {
    if (!Buffer.isBuffer(buffer) || buffer.length < 4) return { buffer, removed: false };
    if (buffer[0] !== 0xff || buffer[1] !== 0xd8) return { buffer, removed: false };

    const parts = [buffer.subarray(0, 2)];
    let offset = 2;
    let removed = false;

    while (offset < buffer.length) {
        const markerStart = offset;
        while (offset < buffer.length && buffer[offset] === 0xff) offset += 1;
        if (offset >= buffer.length) {
            parts.push(buffer.subarray(markerStart));
            break;
        }

        const marker = buffer[offset];
        offset += 1;

        if (marker === 0xda || marker === 0xd9) {
            parts.push(buffer.subarray(markerStart));
            return {
                buffer: removed ? Buffer.concat(parts) : buffer,
                removed,
            };
        }

        if (marker === 0x01 || (marker >= 0xd0 && marker <= 0xd7)) {
            parts.push(buffer.subarray(markerStart, offset));
            continue;
        }

        if (offset + 2 > buffer.length) {
            parts.push(buffer.subarray(markerStart));
            break;
        }

        const segmentLength = buffer.readUInt16BE(offset);
        if (segmentLength < 2) {
            parts.push(buffer.subarray(markerStart));
            break;
        }

        const segmentEnd = offset + segmentLength;
        if (segmentEnd > buffer.length) {
            parts.push(buffer.subarray(markerStart));
            break;
        }

        if (isRemovableJpegMetadataMarker(marker)) {
            removed = true;
        } else {
            parts.push(buffer.subarray(markerStart, segmentEnd));
        }
        offset = segmentEnd;
    }

    return {
        buffer: removed ? Buffer.concat(parts) : buffer,
        removed,
    };
}

export function hasPngRemovableMetadata(buffer) {
    if (!Buffer.isBuffer(buffer) || buffer.length < 16) return false;
    if (!buffer.subarray(0, 8).equals(Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]))) {
        return false;
    }

    const metadataChunks = new Set(['eXIf', 'iCCP', 'iTXt', 'tEXt', 'zTXt']);
    let offset = 8;
    while (offset + 12 <= buffer.length) {
        const chunkLength = buffer.readUInt32BE(offset);
        const chunkType = buffer.toString('ascii', offset + 4, offset + 8);
        if (metadataChunks.has(chunkType)) return true;

        const nextOffset = offset + 12 + chunkLength;
        if (nextOffset <= offset || nextOffset > buffer.length) return false;
        offset = nextOffset;
    }

    return false;
}

export function hasWebpRemovableMetadata(buffer) {
    if (!Buffer.isBuffer(buffer) || buffer.length < 20) return false;
    if (buffer.toString('ascii', 0, 4) !== 'RIFF' || buffer.toString('ascii', 8, 12) !== 'WEBP') {
        return false;
    }

    const metadataChunks = new Set(['EXIF', 'ICCP', 'XMP ']);
    let offset = 12;
    while (offset + 8 <= buffer.length) {
        const chunkType = buffer.toString('ascii', offset, offset + 4);
        const chunkSize = buffer.readUInt32LE(offset + 4);
        if (metadataChunks.has(chunkType)) return true;

        const paddedSize = chunkSize + (chunkSize % 2);
        const nextOffset = offset + 8 + paddedSize;
        if (nextOffset <= offset || nextOffset > buffer.length) return false;
        offset = nextOffset;
    }

    return false;
}

export function stripWebpRemovableMetadata(buffer) {
    if (!Buffer.isBuffer(buffer) || buffer.length < 20) return { buffer, removed: false };
    if (buffer.toString('ascii', 0, 4) !== 'RIFF' || buffer.toString('ascii', 8, 12) !== 'WEBP') {
        return { buffer, removed: false };
    }

    const metadataChunks = new Set(['EXIF', 'ICCP', 'XMP ']);
    const removedChunkTypes = new Set();
    const chunks = [];
    let offset = 12;
    let removed = false;

    while (offset + 8 <= buffer.length) {
        const chunkStart = offset;
        const chunkType = buffer.toString('ascii', offset, offset + 4);
        const chunkSize = buffer.readUInt32LE(offset + 4);
        const dataStart = offset + 8;
        const dataEnd = dataStart + chunkSize;
        if (dataEnd > buffer.length) {
            chunks.push({
                type: '',
                buffer: buffer.subarray(chunkStart),
            });
            break;
        }

        const chunkEnd = dataEnd + (chunkSize % 2);
        if (metadataChunks.has(chunkType)) {
            removed = true;
            removedChunkTypes.add(chunkType);
        } else {
            chunks.push({
                type: chunkType,
                buffer: buffer.subarray(chunkStart, chunkEnd),
            });
        }
        offset = chunkEnd;
    }

    if (!removed) return { buffer, removed: false };

    const parts = chunks.map(chunkInfo => {
        if (chunkInfo.type !== 'VP8X' || chunkInfo.buffer.length < 18) return chunkInfo.buffer;

        const chunk = Buffer.from(chunkInfo.buffer);
        if (removedChunkTypes.has('ICCP')) chunk[8] &= ~0x20;
        if (removedChunkTypes.has('EXIF')) chunk[8] &= ~0x08;
        if (removedChunkTypes.has('XMP ')) chunk[8] &= ~0x04;
        return chunk;
    });
    const body = Buffer.concat(parts);
    const header = Buffer.from(buffer.subarray(0, 12));
    header.writeUInt32LE(4 + body.length, 4);
    return {
        buffer: Buffer.concat([header, body]),
        removed: true,
    };
}

async function readImageMetadataProbe(filePath, maxBytes = 512 * 1024) {
    const handle = await fsp.open(filePath, 'r');
    try {
        const stat = await handle.stat();
        const buffer = Buffer.alloc(Math.min(stat.size, maxBytes));
        const { bytesRead } = await handle.read(buffer, 0, buffer.length, 0);
        return bytesRead === buffer.length ? buffer : buffer.subarray(0, bytesRead);
    } finally {
        await handle.close();
    }
}

async function hasRemovableImageMetadata(filePath, extension) {
    try {
        const buffer = await readImageMetadataProbe(filePath);
        if (JPEG_EXTS.has(extension)) return hasJpegRemovableMetadata(buffer);
        if (extension === '.png') return hasPngRemovableMetadata(buffer);
        if (extension === '.webp') return hasWebpRemovableMetadata(buffer);
    } catch {
        return true;
    }
    return false;
}

function jpegLogMetadataState(buffer) {
    if (buffer.length < 4 || buffer[0] !== 0xff || buffer[1] !== 0xd8) return null;
    let offset = 2;
    while (offset < buffer.length) {
        if (buffer[offset] !== 0xff) return null;
        while (buffer[offset] === 0xff) offset += 1;
        if (offset >= buffer.length) return null;
        const marker = buffer[offset++];
        if (marker === 0xda || marker === 0xd9) return false;
        if (marker === 0x01 || (marker >= 0xd0 && marker <= 0xd7)) continue;
        if (offset + 2 > buffer.length) return null;
        const length = buffer.readUInt16BE(offset);
        if (length < 2 || offset + length > buffer.length) return null;
        if (isRemovableJpegMetadataMarker(marker)) return true;
        offset += length;
    }
    return null;
}

async function observeImageMetadata(filePath, shouldCancel) {
    const extension = path.extname(filePath).toLowerCase();
    let handle;
    try {
        if (shouldCancel?.()) return null;
        if (JPEG_EXTS.has(extension)) return jpegLogMetadataState(await readImageMetadataProbe(filePath));
        if (!['.png', '.webp'].includes(extension)) return null;
        handle = await fsp.open(filePath, 'r');
        const { size } = await handle.stat();
        const header = Buffer.alloc(12);
        if ((await handle.read(header, 0, 12, 0)).bytesRead !== 12) return null;
        const png = extension === '.png';
        if (png ? !header.subarray(0, 8).equals(Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]))
            : header.toString('ascii', 0, 4) !== 'RIFF' || header.toString('ascii', 8, 12) !== 'WEBP') return null;
        const end = png ? size : header.readUInt32LE(4) + 8;
        if (end > size || end < 12) return null;
        const metadataChunks = png ? ['eXIf', 'iCCP', 'iTXt', 'tEXt', 'zTXt'] : ['EXIF', 'ICCP', 'XMP '];
        let offset = png ? 8 : 12;
        for (let count = 0; count < 100000 && offset + 8 <= end; count += 1) {
            if (shouldCancel?.()) return null;
            if ((await handle.read(header, 0, 8, offset)).bytesRead !== 8) return null;
            const length = png ? header.readUInt32BE(0) : header.readUInt32LE(4);
            const type = header.toString('ascii', png ? 4 : 0, png ? 8 : 4);
            const next = offset + (png ? length + 12 : length + 8 + length % 2);
            if (next > end) return null;
            if (metadataChunks.includes(type)) return true;
            if (png && type === 'IEND') return false;
            offset = next;
        }
        return !png && offset === end ? false : null;
    } catch {
        return null;
    } finally {
        await handle?.close().catch(() => {});
    }
}

async function collectExifLogState(rootDir, shouldCancel) {
    const snapshot = { files: new Map(), unknownCount: 0 };
    async function walk(directory) {
        try {
            for (const entry of await fsp.readdir(directory, { withFileTypes: true })) {
                if (shouldCancel?.()) {
                    snapshot.unknownCount += 1;
                    return;
                }
                const filePath = path.join(directory, entry.name);
                if (entry.isDirectory()) await walk(filePath);
                else if (entry.isFile() && isImage(entry.name)) {
                    snapshot.files.set(filePath, await observeImageMetadata(filePath, shouldCancel));
                }
            }
        } catch {
            snapshot.unknownCount += 1;
        }
    }
    await walk(rootDir);
    return snapshot;
}

async function measureExifRemoval(before, moves, shouldCancel) {
    const paths = new Map(moves.map(move => [move.oldAbs, move.targetAbs]));
    let removedCount = 0;
    let remainingCount = 0;
    let unknownCount = before.unknownCount;
    for (const [filePath, hadMetadata] of before.files) {
        if (shouldCancel?.()) {
            unknownCount += 1;
            break;
        }
        const hasMetadata = await observeImageMetadata(paths.get(filePath) || filePath, shouldCancel);
        if (hasMetadata === true) remainingCount += 1;
        if (hadMetadata === true && hasMetadata === false) removedCount += 1;
        if (hadMetadata === null || hasMetadata === null) unknownCount += 1;
    }
    return {
        requested: true,
        status: unknownCount ? 'unverified' : remainingCount ? 'partial' : removedCount ? 'removed' : 'none',
        removedCount,
        remainingCount,
    };
}

async function stripJpegMetadataFile(filePath) {
    const source = await fsp.readFile(filePath);
    const result = stripJpegRemovableMetadata(source);
    if (!result.removed) return false;
    await fsp.writeFile(filePath, result.buffer);
    return true;
}

async function stripWebpMetadataFile(filePath) {
    const source = await fsp.readFile(filePath);
    const result = stripWebpRemovableMetadata(source);
    if (!result.removed) return false;
    await fsp.writeFile(filePath, result.buffer);
    return true;
}

async function expandInputPaths(paths, options = {}) {
  const archives = [];

  async function walk(currentPath) {
    if (options.shouldCancel?.()) return;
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
    if (currentPath.split(path.sep).includes('bak')) return;

    const entries = await fsp.readdir(currentPath, { withFileTypes: true });
    for (const entry of entries) {
      if (options.shouldCancel?.()) return;
      await walk(path.join(currentPath, entry.name));
    }
  }

  for (const inputPath of paths || []) {
    if (options.shouldCancel?.()) break;
    if (inputPath) await walk(inputPath);
  }

  return [...new Set(archives)].sort(naturalCompare);
}

async function directUnsupportedInputs(paths) {
  const skipped = [];
  for (const inputPath of paths || []) {
    try {
      const stat = await fsp.stat(inputPath);
      if (stat.isFile() && !isArchive(inputPath)) skipped.push(`${path.basename(inputPath)} (unsupported format)`);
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

function missingToolError(tool, message) {
    const error = new Error(message);
    error.code = 'TOOL_MISSING';
    return withProcessDetails(error, tool);
}

function runProcess(command, args, options = {}) {
  return new Promise((resolve, reject) => {
    if (options.shouldCancel?.()) {
      reject(taskCancelledError());
      return;
    }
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
    let cancelledByRequest = false;
    const cancelTimer = typeof options.shouldCancel === 'function'
      ? setInterval(() => {
        if (!options.shouldCancel()) return;
        cancelledByRequest = true;
        child.kill();
      }, 100)
      : null;
    const clearCancelTimer = () => {
      if (cancelTimer) clearInterval(cancelTimer);
    };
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
    child.on('error', error => {
      clearCancelTimer();
      reject(cancelledByRequest || options.shouldCancel?.() ? taskCancelledError() : withProcessDetails(error, options.telemetryTool));
    });
    child.on('close', (code, signal) => {
      clearCancelTimer();
      if (cancelledByRequest || options.shouldCancel?.()) {
        reject(taskCancelledError());
        return;
      }
      if (code === 0 || code === 1) resolve({ code, stdout, stderr });
      else {
        const error = new Error(stderr || stdout || `${command} exited with ${code}`);
        error.code = 'PROCESS_FAILED';
        if (failureClassifier) error.telemetryReason = failureClassifier.finish();
        reject(withProcessDetails(error, options.telemetryTool, code, signal));
      }
    });
  });
}

function runQuietProcess(command, args, options = {}) {
    const captureOutput = options.telemetryTool === '7z';
    const processArgs = [...args];
    if (captureOutput) {
        const literalIndex = processArgs.indexOf('--');
        processArgs.splice(literalIndex < 0 ? processArgs.length : literalIndex, 0, '-sccUTF-8');
    }
    return runProcess(command, processArgs, { ...options, captureOutput, maxOutputLength: 16 * 1024 });
}

async function isUsableConvertedFile(filePath, expectedExtension = '') {
  try {
    const stat = await fsp.stat(filePath);
    if (stat.size <= 0) return false;
    if (String(expectedExtension || '').toLowerCase() !== '.webp') return true;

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

async function listWith7z(filePath, sevenZExe, options = {}) {
  if (!sevenZExe) return [];
  const { stdout } = await runProcess(sevenZExe, ['l', '-slt', filePath], {
    telemetryTool: '7z',
    shouldCancel: options.shouldCancel,
  });
  const entries = [];
  let current = null;

  for (const line of stdout.split(/\r?\n/)) {
    const idx = line.indexOf(' = ');
    if (idx < 0) continue;
    const key = line.slice(0, idx);
    const value = line.slice(idx + 3);
    if (key === 'Path') {
      if (current?.name) entries.push(current);
      current = { name: normalizeInnerPath(value), isDir: false, size: 0, encrypted: false };
    } else if (current && key === 'Attributes') {
      current.isDir = value.includes('D');
    } else if (current && key === 'Size') {
      current.size = Number(value) || 0;
    } else if (current && key === 'Packed Size' && value.trim() !== '') {
        current.compressedSize = Number(value);
    } else if (current && key === 'Encrypted') {
      current.encrypted = value === '+';
    }
  }
  if (current?.name) entries.push(current);
  const archivePath = normalizeInnerPath(path.resolve(filePath)).toLowerCase();
  const archiveName = path.basename(filePath).normalize('NFC').toLowerCase();
  return entries.filter(entry => {
    const entryName = normalizeInnerPath(entry.name).toLowerCase();
    return entryName !== archivePath && entryName !== archiveName;
  });
}

function imageMime(entryPath) {
  const extension = path.extname(entryPath).toLowerCase();
  if (extension === '.png') return 'image/png';
  if (extension === '.webp') return 'image/webp';
  if (extension === '.gif') return 'image/gif';
  if (extension === '.bmp') return 'image/bmp';
  return 'image/jpeg';
}

async function previewDataUrl(buffer, entryPath, options = {}) {
  let outputBuffer = buffer;
  let mime = imageMime(entryPath);
  if (typeof options.transformBuffer === 'function') {
    const transformed = await options.transformBuffer(buffer, entryPath);
    if (Buffer.isBuffer(transformed)) {
      outputBuffer = transformed;
    } else if (Buffer.isBuffer(transformed?.buffer)) {
      outputBuffer = transformed.buffer;
      if (transformed.mime) mime = transformed.mime;
    }
  }
  return `data:${mime};base64,${outputBuffer.toString('base64')}`;
}

export async function extractRenamerImage(filePath, entryPath, sevenZExe, options = {}) {
  const ext = path.extname(filePath).toLowerCase();
  if (ext === '.zip' || ext === '.cbz') {
    try {
      const normalizedEntryPath = normalizeInnerPath(entryPath);
      const entry = (await listZipEntriesFromFile(filePath))
        .find(item => normalizeInnerPath(item.name) === normalizedEntryPath);
      if (!entry) return { success: false, message: `${entryPath} not found` };
      const buffer = await readZipEntryFromFile(filePath, entry);
      if (!buffer || buffer.length === 0) {
        return { success: false, message: `${entryPath} extraction failed` };
      }
      return {
        success: true,
        dataUrl: await previewDataUrl(buffer, entryPath, options),
      };
    } catch (error) {
      if (!sevenZExe) return { success: false, message: error.message };
    }
  }

  if (!sevenZExe) return { success: false, message: missingBinaryMessage('7z') };
  return new Promise(resolve => {
    const child = spawn(sevenZExe, ['x', '-so', filePath, entryPath], {
      windowsHide: true,
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    const chunks = [];
    let errorText = '';
    child.stdout.on('data', chunk => chunks.push(Buffer.from(chunk)));
    child.stderr.on('data', chunk => { errorText += chunk.toString(); });
    child.on('error', error => resolve({ success: false, message: error.message }));
    child.on('close', async code => {
      const buffer = Buffer.concat(chunks);
      if (code !== 0 || buffer.length === 0) {
        resolve({ success: false, message: errorText || 'Image extraction failed.' });
        return;
      }
      try {
        resolve({
          success: true,
          dataUrl: await previewDataUrl(buffer, entryPath, options),
        });
      } catch (error) {
        resolve({ success: false, message: error.message });
      }
    });
  });
}

async function listArchiveEntries(filePath, sevenZExe, options = {}) {
  const ext = path.extname(filePath).toLowerCase();
  if (ext === '.zip' || ext === '.cbz') {
    try {
      const nativeEntries = await listZipEntriesFromFile(filePath);
      if (nativeEntries.length > 0) {
        return nativeEntries.map(entry => ({
          name: normalizeInnerPath(entry.name),
          isDir: Boolean(entry.isDirectory),
          size: entry.uncompressedSize || entry.compressedSize || 0,
          encrypted: Boolean(entry.flags & 0x1),
        }));
      }
    } catch (error) {
      if (!sevenZExe) throw error;
    }
  }
  return listWith7z(filePath, sevenZExe, options);
}

function padFor(totalCount) {
  if (totalCount < 100) return 2;
  if (totalCount < 1000) return 3;
  return 4;
}

export function generateRenamedEntryName(entry, index, totalCount, options = {}) {
  const basename = path.posix.basename(normalizeInnerPath(entry.oldName || entry.originalPath || entry.name || ''));
  const ext = options.webpConversion || options.webp_conversion
    ? '.webp'
    : path.extname(basename) || '.jpg';
  if (options.keepName) return basename;

  const startNum = Number.isFinite(Number(options.startNum)) ? Number(options.startNum) : 0;
  const n = startNum + index;
  const pad = padFor(totalCount);
  const padded = String(n).padStart(pad, '0');
  const patternIndex = Number(options.patternIndex || 0);
  const archiveStem = safeName(options.archiveStem || '');
  const customText = safeName(options.customText || 'Custom');

  if (patternIndex === 1) return index === 0 ? `Cover${ext}` : `Page_${padded}${ext}`;
  if (patternIndex === 2) return `${archiveStem}_${padded}${ext}`;
  if (patternIndex === 3) return index === 0 ? `${archiveStem}_Cover${ext}` : `${archiveStem}_Page_${padded}${ext}`;
  if (patternIndex === 4) return `${customText}_${padded}${ext}`;
  return `${padded}${ext}`;
}

function buildEntries(filePath, archiveEntries, options = {}) {
    const archiveStem = path.basename(filePath, path.extname(filePath));
    const images = archiveEntries
        .filter(entry => !entry.isDir && isImage(entry.name))
        .sort((a, b) => naturalCompare(a.name, b.name));
    const coverIndex = images.findIndex(entry => path.posix.basename(entry.name).toLowerCase().startsWith('cover'));
    if (coverIndex > 0) {
        const [cover] = images.splice(coverIndex, 1);
        images.unshift(cover);
    }

    return images.map((entry, index) => {
        const oldName = normalizeInnerPath(entry.name);
        return {
            id: `${filePath}:${oldName}:${index}`,
            originalPath: oldName,
            oldName: path.posix.basename(oldName),
            newName: generateRenamedEntryName(
                { oldName },
                index,
                images.length,
                { ...options, archiveStem }
            ),
            size_kb: (Number(entry.size) || 0) / 1024,
            ext: path.extname(oldName).toLowerCase(),
        };
    });
}

export function refreshRenamerEntries(item, options = {}) {
  const archiveStem = path.basename(item.filepath || item.name || '', path.extname(item.filepath || item.name || ''));
  const sourceEntries = item.entries || [];
  const activeCount = sourceEntries.filter(entry => !entryDeleteChecked(entry)).length;
  let activeIndex = 0;
  const entries = sourceEntries.map((entry) => {
    if (entryDeleteChecked(entry)) {
      return { ...entry, newName: '' };
    }

    const nextEntry = {
      ...entry,
      newName: generateRenamedEntryName(entry, activeIndex, activeCount, { ...options, archiveStem }),
    };
    activeIndex += 1;
    return nextEntry;
  });
  return { ...item, entries, count: activeCount };
}

function maxAnalysisWorkers(options = {}, totalCount = 1) {
  const configured = Number(options.max_analysis_threads ?? options.maxAnalysisThreads);
  const fallback = Math.max(1, Math.min(4, (os.cpus()?.length || 2) - 1));
  const workerCount = Number.isFinite(configured) && configured > 0
    ? Math.floor(configured)
    : fallback;
  return Math.min(Math.max(1, totalCount), workerCount);
}

async function mapWithConcurrency(items, workerCount, mapper, options = {}) {
  const results = new Array(items.length);
  let cursor = 0;

  async function worker() {
    while (cursor < items.length) {
      if (options.shouldCancel?.()) return;
      const index = cursor;
      cursor += 1;
      results[index] = await mapper(items[index], index);
    }
  }

  await Promise.all(Array.from({ length: workerCount }, worker));
  return results;
}

export async function analyzeRenamerInputs(paths, options = {}, onProgress) {
  const resolvedPaths = await resolveArchiveResultPaths(paths, { shouldCancel: options.shouldCancel });
  const archives = await expandInputPaths(resolvedPaths, options);
  const skippedFiles = await directUnsupportedInputs(resolvedPaths);
  let completed = 0;
  if (options.shouldCancel?.()) return { items: [], skippedFiles, cancelled: true };

  const results = await mapWithConcurrency(archives, maxAnalysisWorkers(options, archives.length), async (filePath, index) => {
    if (options.shouldCancel?.()) return { cancelled: true };
    const name = path.basename(filePath);
    onProgress?.({
      progress: Math.round((index / Math.max(archives.length, 1)) * 100),
      message: taskText(options.lang, 'task_analyzing', { index: index + 1, total: archives.length, name }),
    });

    try {
      const stat = await fsp.stat(filePath);
      if (options.shouldCancel?.()) return { cancelled: true };
      const archiveEntries = await listArchiveEntries(filePath, options.sevenZExe, options);
      if (options.shouldCancel?.()) return { cancelled: true };
      if (archiveEntries.some(entry => entry.encrypted)) {
        return { skipped: taskText(options.lang, 'task_skip_encrypted_archive', { name }) };
      }
      if (archiveEntries.some(entry => !entry.isDir && NESTED_ARCHIVE_EXTS.has(path.extname(entry.name).toLowerCase()))) {
        return { skipped: taskText(options.lang, 'task_skip_nested_archive', { name }) };
      }
      const entries = buildEntries(filePath, archiveEntries, options);
      if (entries.length === 0) {
        return { skipped: taskText(options.lang, 'task_skip_no_supported_images', { name }) };
      }

      return { item: {
        id: filePath,
        filepath: filePath,
        name,
        checked: true,
        capOpt: false,
        exifOpt: false,
        count: entries.length,
        missingPages: missingPageNumbersForEntries(entries).join(', '),
        sizeMb: stat.size / (1024 * 1024),
        entries,
      } };
    } catch (error) {
      return { skipped: `${name} (${error.message})` };
    } finally {
      completed += 1;
      onProgress?.({
        progress: Math.round((completed / Math.max(archives.length, 1)) * 100),
        message: taskText(options.lang, 'task_analyzing', { index: completed, total: archives.length, name }),
      });
    }
  }, options);

  const items = [];
  let cancelled = Boolean(options.shouldCancel?.());
  for (const result of results) {
    if (result?.cancelled) cancelled = true;
    if (result?.item) items.push(result.item);
    if (result?.skipped) skippedFiles.push(result.skipped);
  }

  if (!cancelled) onProgress?.({ progress: 100, message: taskText(options.lang, 'task_analysis_done') });
  return { items: cancelled ? [] : items, skippedFiles, cancelled };
}

async function uniquePath(basePath) {
  if (!fs.existsSync(basePath)) return basePath;
  const dir = path.dirname(basePath);
  const ext = path.extname(basePath);
  const stem = path.basename(basePath, ext);
  let counter = 1;
  while (true) {
    const candidate = path.join(dir, `${stem}_${counter}${ext}`);
    if (!fs.existsSync(candidate)) return candidate;
    counter += 1;
  }
}

async function renamerOutputPath(sourcePath, targetExt, options) {
    const sourceExt = path.extname(sourcePath);
    if (options.deleteOriginal !== false && sourceExt.toLowerCase() === targetExt) return sourcePath;
    const outputName = `${path.basename(sourcePath, sourceExt)}${targetExt}`;
    return uniquePath(path.join(path.dirname(sourcePath), outputName));
}

async function writeRenamerOutput(tempArchive, finalPath, sourcePath, options) {
    // Replace only after preparation finishes; a failed rename leaves the original in place.
    await renameWithBusyRetry(tempArchive, finalPath, options);
    if (options.deleteOriginal !== false && sourcePath !== finalPath) {
        try {
            // Once published, finish source cleanup even if cancellation was requested.
            await rmWithBusyRetry(sourcePath);
        } catch (error) {
            return withErrorStage(error, 'remove-source');
        }
    }
    return null;
}

function renamerErrorMessage(error, options) {
    if (error?.telemetryStage === 'write-output' && BUSY_FS_ERROR_CODES.has(error?.code)) {
        return taskText(options.lang, 'task_renamer_output_busy');
    }
    return error.message;
}

function tempArchivePathNearSource(sourcePath, prefix, finalPath) {
  const ext = path.extname(finalPath) || path.extname(sourcePath) || '.zip';
  return path.join(
    path.dirname(sourcePath),
    `.bookmanager_${prefix}_${Date.now()}_${Math.random().toString(16).slice(2)}${ext}`,
  );
}

function targetExtFor(filePath, targetFormat) {
  if (!targetFormat || targetFormat === 'none') return path.extname(filePath).toLowerCase();
  return `.${String(targetFormat).replace(/^\./, '').toLowerCase()}`;
}

function targetInnerPath(entry, options = {}) {
  const originalPath = normalizeInnerPath(entry.originalPath);
  const dirPart = options.flattenFolders ? '' : path.posix.dirname(originalPath);
  const filename = safeName(entry.newName);
  return dirPart && dirPart !== '.'
    ? normalizeInnerPath(path.posix.join(dirPart, filename))
    : filename;
}

function entryDeleteChecked(entry) {
  return Boolean(entry?.deleteChecked || entry?.delete_checked || entry?.delete);
}

function archiveEntryPath(rootDir, innerPath) {
  const root = path.resolve(rootDir);
  const target = path.resolve(root, ...normalizeInnerPath(innerPath).split('/').filter(Boolean));
  const relative = path.relative(root, target);
  if (!relative || relative === '..' || relative.startsWith(`..${path.sep}`) || path.isAbsolute(relative)) return '';
  return target;
}

function replacePathExtension(filePath, extension) {
  return path.join(
    path.dirname(filePath),
    `${path.basename(filePath, path.extname(filePath))}${extension}`,
  );
}

function maxWorkers(options = {}, totalCount = 1) {
  const configured = Math.max(1, Math.floor(Number(options.max_threads) || 1));
  return Math.min(Math.max(1, totalCount), configured);
}

function sizePreservingOptimizationEnabled(item, options = {}) {
  return Boolean(item?.capOpt)
    || Boolean(item?.exifOpt)
    || Boolean(options.webp_conversion || options.webpConversion);
}

export function shouldSkipLargerOptimizedArchive(item, options, hasActualStructuralChange, packResult = {}) {
  return sizePreservingOptimizationEnabled(item, options)
    && !Boolean(item?.exifOpt)
    && !hasActualStructuralChange
    && Number(packResult.outputSize) > Number(packResult.sourceSize);
}

function renamerArchiveCompressionMode(options = {}) {
  const mode = String(options.renamer_archive_compression || options.archive_compression || 'auto');
  return RENAMER_ARCHIVE_COMPRESSION_MODES.has(mode) ? mode : 'auto';
}

function archiveCompressionArgs(level = 0) {
  return [`-mx=${level}`, '-mmt=on'];
}

async function packArchive(sevenZExe, archiveType, outputPath, cwd, level = 0, options = {}) {
  await fsp.rm(outputPath, { force: true }).catch(() => {});
  await runQuietProcess(sevenZExe, ['a', archiveType, outputPath, '*', ...archiveCompressionArgs(level)], {
    cwd,
    telemetryTool: '7z',
    shouldCancel: options.shouldCancel,
  });
  return (await fsp.stat(outputPath)).size;
}

async function packArchiveWithSizeFallback(sevenZExe, archiveType, outputPath, cwd, sourcePath, mode = 'auto', shouldPreserveSize = false, options = {}) {
  const sourceSize = (await fsp.stat(sourcePath)).size;
  if (mode === 'maximum') {
    const outputSize = await packArchive(sevenZExe, archiveType, outputPath, cwd, 9, options);
    return { outputSize, sourceSize };
  }

  let outputSize = await packArchive(sevenZExe, archiveType, outputPath, cwd, 0, options);
  if (mode === 'fast' || !shouldPreserveSize || outputSize <= sourceSize) return { outputSize, sourceSize };

  const compressedPath = `${outputPath}.mx9.tmp`;
  try {
    const compressedSize = await packArchive(sevenZExe, archiveType, compressedPath, cwd, 9, options);
    if (compressedSize < outputSize) {
      await fsp.rm(outputPath, { force: true });
      await fsp.rename(compressedPath, outputPath);
      outputSize = compressedSize;
    }
  } catch {
    // 고압축 재시도는 선택 사항입니다. 실패하면 빠른 저장 모드 결과를 유지합니다.
  } finally {
    await fsp.rm(compressedPath, { force: true }).catch(() => {});
  }
  return { outputSize, sourceSize };
}

async function removeEmptyDirs(rootDir) {
  const entries = await fsp.readdir(rootDir, { withFileTypes: true });
  for (const entry of entries) {
    if (entry.isDirectory()) {
      await removeEmptyDirs(path.join(rootDir, entry.name));
    }
  }

  if (rootDir.endsWith(`${path.sep}.bookmanager_rename_tmp`)) return;
  if (rootDir === path.parse(rootDir).root) return;
  const remaining = await fsp.readdir(rootDir);
  if (remaining.length === 0) await fsp.rmdir(rootDir);
}

async function optimizeExtractedImages(rootDir, item, options) {
  const optimize = Boolean(item.capOpt);
  const stripExif = Boolean(item.exifOpt);
  const quality = imageQuality(options);
  if (!optimize && !stripExif) return;

  const imageFiles = [];

  async function collect(currentDir) {
    const entries = await fsp.readdir(currentDir, { withFileTypes: true });
    for (const entry of entries) {
      if (options.shouldCancel?.()) return;
      const fullPath = path.join(currentDir, entry.name);
      if (entry.isDirectory()) {
        await collect(fullPath);
      } else if (entry.isFile() && isImage(entry.name) && !entry.name.endsWith('.opt.tmp')) {
        imageFiles.push(fullPath);
      }
    }
  }

  await collect(rootDir);
  if (imageFiles.length === 0 || options.shouldCancel?.()) return;

  async function replaceWhenUseful(sourcePath, tempPath, allowEqualSize = false) {
    if (!await isUsableConvertedFile(tempPath, path.extname(sourcePath).toLowerCase())) {
      await fsp.rm(tempPath, { force: true }).catch(() => {});
      return false;
    }
    const [sourceStat, tempStat] = await Promise.all([fsp.stat(sourcePath), fsp.stat(tempPath)]);
    if (tempStat.size < sourceStat.size || (allowEqualSize && tempStat.size === sourceStat.size)) {
      await fsp.rm(sourcePath, { force: true });
      await fsp.rename(tempPath, sourcePath);
      return true;
    } else {
      await fsp.rm(tempPath, { force: true });
      return false;
    }
  }

  async function processImage(fullPath) {
      if (options.shouldCancel?.()) return;
      const extension = path.extname(fullPath).toLowerCase();
      const hasRemovableMetadata = stripExif
        ? await hasRemovableImageMetadata(fullPath, extension)
        : false;
      if (!optimize && !hasRemovableMetadata) return;

      const tempPath = `${fullPath}.opt.tmp`;
      try {
        if (JPEG_EXTS.has(extension)) {
          const metadataRemoved = hasRemovableMetadata
            ? await stripJpegMetadataFile(fullPath).catch(() => false)
            : false;
          const metadataStillNeedsStrip = hasRemovableMetadata && !metadataRemoved;
          if (!optimize && !metadataStillNeedsStrip) return;

          if (optimize && quality < 100 && options.djpegExe && options.cjpegExe) {
            const ppmPath = `${fullPath}.ppm.tmp`;
            try {
              await runProcess(options.djpegExe, ['-outfile', ppmPath, fullPath], {
                shouldCancel: options.shouldCancel,
              });
              await runProcess(options.cjpegExe, ['-quality', String(quality), '-optimize', '-outfile', tempPath, ppmPath], {
                shouldCancel: options.shouldCancel,
              });
              const replaced = await replaceWhenUseful(fullPath, tempPath);
              if (!replaced && metadataStillNeedsStrip && options.jpegtranExe) {
                const stripTempPath = `${fullPath}.strip.tmp`;
                try {
                  await runProcess(options.jpegtranExe, ['-copy', 'none', '-outfile', stripTempPath, fullPath], {
                    shouldCancel: options.shouldCancel,
                  });
                  await replaceWhenUseful(fullPath, stripTempPath, true);
                } finally {
                  await fsp.rm(stripTempPath, { force: true }).catch(() => {});
                }
              }
            } finally {
              await fsp.rm(ppmPath, { force: true }).catch(() => {});
            }
          } else if (options.jpegtranExe) {
            const args = ['-optimize', '-copy', metadataStillNeedsStrip ? 'none' : 'all', '-outfile', tempPath, fullPath];
            await runProcess(options.jpegtranExe, args, {
              shouldCancel: options.shouldCancel,
            });
            await replaceWhenUseful(fullPath, tempPath, metadataStillNeedsStrip);
          }
        } else if (extension === '.png' && options.pngquantExe) {
          const pngQuality = Math.max(40, quality);
          const args = ['--force', '--quality', `${pngQuality}-${pngQuality}`, '--output', tempPath];
          if (hasRemovableMetadata) args.push('--strip');
          args.push(fullPath);
          await runProcess(options.pngquantExe, args, {
            shouldCancel: options.shouldCancel,
          });
          await replaceWhenUseful(fullPath, tempPath, hasRemovableMetadata);
        } else if (extension === '.webp') {
          if (hasRemovableMetadata) {
            const metadataRemoved = await stripWebpMetadataFile(fullPath).catch(() => false);
            if (metadataRemoved) return;
          }
        }
      } catch {
        await fsp.rm(tempPath, { force: true }).catch(() => {});
      }
  }

  let cursor = 0;
  async function worker() {
    while (cursor < imageFiles.length) {
      if (options.shouldCancel?.()) return;
      const index = cursor;
      cursor += 1;
      await processImage(imageFiles[index]);
    }
  }

  await Promise.all(Array.from({ length: maxWorkers(options, imageFiles.length) }, worker));
}

async function renameArchiveEntryBatch(sevenZExe, tempArchive, pairs, options = {}) {
    const args = pairs.flatMap(pair => [pair.oldPath, pair.newPath]);
    const listPath = args.some(name => name.startsWith('@')) ? `${tempArchive}.rename-list.txt` : '';
    try {
        if (listPath) {
            await fsp.writeFile(listPath, args.map(name => `"${name}"`).join('\n') + '\n', {
                encoding: 'utf8',
                mode: 0o600,
            });
        }
        await runQuietProcess(sevenZExe, [
            'rn', tempArchive, '-spd',
            ...(listPath ? ['-scsUTF-8', '--', `@${listPath}`] : ['--', ...args]),
        ], {
            telemetryTool: '7z',
            shouldCancel: options.shouldCancel,
        });
    } finally {
        if (listPath) await rmWithBusyRetry(listPath).catch(() => {});
    }
}

function archiveRenameMismatchError() {
    const error = new Error('Renamed archive entries do not match the requested changes.');
    error.code = 'ARCHIVE_RENAME_MISMATCH';
    return error;
}

function archiveEntryIdentity(entry, name = entry.name) {
    return JSON.stringify([name, entry.crc, entry.compressedSize, entry.uncompressedSize, entry.method, entry.isDirectory]);
}

async function stagedArchiveRenamePlan(tempArchive, pairs, options) {
    const entries = await listZipEntriesFromFile(tempArchive, options);
    const moves = new Map(pairs.map(pair => [pair.oldPath, pair.newPath]));
    const sourceNames = new Set(entries.map(entry => entry.name));
    const expectedNames = entries.map(entry => moves.get(entry.name) ?? entry.name);
    if (moves.size !== pairs.length || pairs.some(pair => !sourceNames.has(pair.oldPath))
        || new Set(expectedNames).size !== expectedNames.length) {
        throw archiveRenameMismatchError();
    }

    const reservedRoots = new Set([...sourceNames, ...expectedNames]
        .map(name => normalizeInnerPath(name).split('/')[0].toLowerCase()));
    let namespace;
    do {
        namespace = `.bookmanager-rename-${randomUUID()}`;
    } while (reservedRoots.has(namespace.toLowerCase()));
    const temporaryPairs = pairs.map((pair, index) => ({
        oldPath: pair.oldPath,
        newPath: `${namespace}/${index}`,
    }));
    return {
        stages: [
            temporaryPairs,
            pairs.map((pair, index) => ({ oldPath: temporaryPairs[index].newPath, newPath: pair.newPath })),
        ],
        expected: entries.map(entry => archiveEntryIdentity(entry, moves.get(entry.name) ?? entry.name)).sort(),
    };
}

async function renameArchiveEntriesDirectly(sourcePath, pairs, targetExt, options = {}) {
  const sevenZExe = options.sevenZExe;
  const filename = path.basename(sourcePath);
    const finalPath = await renamerOutputPath(sourcePath, targetExt, options);
  let tempArchive = tempArchivePathNearSource(sourcePath, 'RenameOnly', finalPath);
  let stage = 'direct-copy';

  try {
    await fsp.copyFile(sourcePath, tempArchive);
    stage = 'direct-rename';
        const originalNames = new Set(pairs.map(pair => pair.oldPath.toLowerCase()));
        // Later batches must not match entries already renamed by an earlier batch.
        const needsStaging = pairs.some(pair => originalNames.has(pair.newPath.toLowerCase()));
        const plan = needsStaging ? await stagedArchiveRenamePlan(tempArchive, pairs, options) : { stages: [pairs] };
        for (const renamePairs of plan.stages) {
            for (let index = 0; index < renamePairs.length; index += 20) {
                if (options.shouldCancel?.()) return { cancelled: true, message: filename };
                await renameArchiveEntryBatch(sevenZExe, tempArchive, renamePairs.slice(index, index + 20), options);
            }
        }
        if (plan.expected) {
            const actual = (await listZipEntriesFromFile(tempArchive, options)).map(entry => archiveEntryIdentity(entry)).sort();
            if (actual.length !== plan.expected.length || actual.some((entry, index) => entry !== plan.expected[index])) {
                throw archiveRenameMismatchError();
            }
        }
        if (options.shouldCancel?.()) return { cancelled: true, message: filename };

    if (options.backup_on) {
      stage = 'backup';
      const backupDir = path.join(path.dirname(sourcePath), 'bak');
      await fsp.mkdir(backupDir, { recursive: true });
      await fsp.copyFile(sourcePath, await uniquePath(path.join(backupDir, filename)));
    }

    stage = 'write-output';
    const cleanupError = await writeRenamerOutput(tempArchive, finalPath, sourcePath, options);
    tempArchive = '';

    return { success: true, message: filename, outputPath: finalPath, cleanupError };
  } catch (error) {
    throw withErrorStage(error, stage);
  } finally {
    if (tempArchive) await rmWithBusyRetry(tempArchive, options).catch(() => {});
  }
}

function duplicateEntryError(options) {
    const error = new Error(taskText(options.lang, 'workspace.duplicateEntry'));
    error.code = 'ARCHIVE_DUPLICATE_ENTRY';
    return withErrorStage(error, 'rename-entries');
}

async function processRenamerItem(item, options) {
  const sevenZExe = options.sevenZExe;
  if (!sevenZExe) throw withErrorStage(missingToolError('7z', missingBinaryMessage('7z')), 'prepare');

  const sourcePath = item.filepath;
  const filename = path.basename(sourcePath);
  const sourceExt = path.extname(sourcePath).toLowerCase();
  const targetExt = targetExtFor(sourcePath, options.target_format);
  const plannedEntries = (item.entries || [])
    .map(entry => ({
      originalPath: normalizeInnerPath(entry.originalPath),
      oldPath: normalizeInnerPath(entry.originalPath),
      newPath: targetInnerPath(entry, options),
      deleteChecked: entryDeleteChecked(entry),
    }));
  const hasEntryDeletes = plannedEntries.some(entry => entry.deleteChecked);
  const plannedMoves = plannedEntries.filter(entry => !entry.deleteChecked);
  if (plannedEntries.length > 0 && plannedMoves.length === 0) {
    const error = new Error(taskText(options.lang, 'task_error_no_remaining_entries'));
    error.code = 'ARCHIVE_NO_ENTRIES';
    throw withErrorStage(error, 'prepare');
  }
    if (renamerConflicts(item.entries || [], options.flattenFolders, process.platform).size) {
        throw duplicateEntryError(options);
    }
  const renamePairs = plannedMoves
    .filter(pair => pair.oldPath !== pair.newPath);
    const renamePaths = renamePairs.flatMap(pair => [pair.oldPath, pair.newPath]);
    // List files cannot represent line breaks within archive entry names.
    const hasUnsupportedRenameListName = renamePaths.some(name => name.startsWith('@'))
        && renamePaths.some(name => /[\r\n]/.test(name));
  const canRenameDirectly = ['.zip', '.cbz'].includes(sourceExt)
    && targetExt === sourceExt
    && !item.capOpt
    && !item.exifOpt
    && !hasEntryDeletes
    && !options.flattenFolders
    && !hasUnsupportedRenameListName
    && !(options.webp_conversion || options.webpConversion);

  if (renamePairs.length === 0 && canRenameDirectly) {
    return { success: true, message: filename, outputPath: sourcePath };
  }

  if (renamePairs.length > 0 && canRenameDirectly) {
    return renameArchiveEntriesDirectly(sourcePath, renamePairs, targetExt, options);
  }

  const tempBase = path.join(os.tmpdir(), `BookManager_Renamer_${Date.now()}_${Math.random().toString(16).slice(2)}`);
  const holdingDir = path.join(tempBase, '.bookmanager_rename_tmp');
  const archiveType = targetExt === '.7z' ? '-t7z' : '-tzip';
  let tempArchive = '';
  let stage = 'prepare';
  let operationError;

  try {
    await fsp.mkdir(holdingDir, { recursive: true });
    if (options.shouldCancel?.()) return { cancelled: true, message: filename };
    stage = 'extract';
    await runQuietProcess(sevenZExe, ['x', sourcePath, `-o${tempBase}`, '-y'], {
      telemetryTool: '7z',
      shouldCancel: options.shouldCancel,
    });

    stage = 'delete-entries';
    for (const entry of plannedEntries) {
      if (!entry.deleteChecked || !entry.originalPath) continue;
      const deleteAbs = archiveEntryPath(tempBase, entry.originalPath);
      if (!deleteAbs) continue;
      await fsp.rm(deleteAbs, { force: true }).catch(() => {});
    }

    const exifBefore = options.file_processing_log_enabled === true && item.exifOpt
        ? await collectExifLogState(tempBase, options.shouldCancel)
        : null;
    if (exifBefore && options.shouldCancel?.()) return { cancelled: true, message: filename };

    stage = 'rename-entries';
    const moves = [];
    for (let index = 0; index < plannedMoves.length; index += 1) {
      const entry = plannedMoves[index];
      const oldAbs = archiveEntryPath(tempBase, entry.originalPath);
      const nextInnerPath = entry.newPath;
      const targetAbs = archiveEntryPath(tempBase, nextInnerPath);

      if (!oldAbs || !targetAbs || !fs.existsSync(oldAbs)) continue;
      await fsp.mkdir(path.dirname(targetAbs), { recursive: true });
      moves.push({
        originalPath: entry.originalPath,
        oldAbs,
        targetAbs,
        tempAbs: path.join(holdingDir, `${String(index).padStart(5, '0')}_${safeName(path.basename(oldAbs))}`),
      });
    }

    for (const move of moves) {
      stage = 'rename-entries';
      const sourceExtension = path.extname(move.oldAbs).toLowerCase();
      if ((options.webp_conversion || options.webpConversion) && sourceExtension !== '.webp') {
        stage = 'convert-images';
        if (!options.cwebpExe) throw missingToolError('cwebp', 'cwebp executable not found.');
        const convertedTempAbs = `${move.tempAbs}.webp.tmp`;
        let useConverted = false;
        try {
          await runQuietProcess(options.cwebpExe, [
            move.oldAbs,
            '-o',
            convertedTempAbs,
            '-q',
            String(imageQuality(options)),
            ...(item.exifOpt ? ['-metadata', 'none'] : []),
          ], {
            telemetryTool: 'cwebp',
            shouldCancel: options.shouldCancel,
          });
          const [sourceStat, convertedStat] = await Promise.all([
            fsp.stat(move.oldAbs),
            fsp.stat(convertedTempAbs),
          ]);
          useConverted = convertedStat.size < sourceStat.size
            && await isUsableConvertedFile(convertedTempAbs, '.webp');
        } catch (error) {
          if (error?.code === 'TASK_CANCELLED') throw error;
          useConverted = false;
        }
        if (useConverted) {
          await fsp.rm(move.oldAbs, { force: true });
          move.tempAbs = convertedTempAbs;
        } else {
          await fsp.rm(convertedTempAbs, { force: true }).catch(() => {});
          stage = 'rename-entries';
          move.targetAbs = replacePathExtension(move.targetAbs, sourceExtension);
          await fsp.mkdir(path.dirname(move.targetAbs), { recursive: true });
          await fsp.rename(move.oldAbs, move.tempAbs);
        }
      } else {
        await fsp.rename(move.oldAbs, move.tempAbs);
      }
    }
    stage = 'rename-entries';
    for (const move of moves) {
      if (options.shouldCancel?.()) return { cancelled: true, message: filename };
        // A conversion fallback may have changed the extension after the initial check.
        if (fs.existsSync(move.targetAbs)) throw duplicateEntryError(options);
      await fsp.rename(move.tempAbs, move.targetAbs);
    }

    stage = 'cleanup';
    await fsp.rm(holdingDir, { recursive: true, force: true });
    await removeEmptyDirs(tempBase).catch(() => {});
    const hasActualStructuralChange = targetExt !== sourceExt
      || hasEntryDeletes
      || Boolean(options.flattenFolders)
      || moves.some(move => normalizeInnerPath(path.relative(tempBase, move.targetAbs)) !== move.originalPath);

    stage = 'prepare';
    const finalPath = await renamerOutputPath(sourcePath, targetExt, options);
    tempArchive = tempArchivePathNearSource(sourcePath, 'Renamed', finalPath);

    stage = 'optimize-images';
    await optimizeExtractedImages(tempBase, item, options);
    if (options.shouldCancel?.()) return { cancelled: true, message: filename };
    const exifRemoval = exifBefore ? await measureExifRemoval(exifBefore, moves, options.shouldCancel) : undefined;
    if (exifBefore && options.shouldCancel?.()) return { cancelled: true, message: filename };
    stage = 'pack';
    const packResult = await packArchiveWithSizeFallback(
      sevenZExe,
      archiveType,
      tempArchive,
      tempBase,
      sourcePath,
      renamerArchiveCompressionMode(options),
      sizePreservingOptimizationEnabled(item, options),
      options,
    );
    if (options.shouldCancel?.()) return { cancelled: true, message: filename };
    if (shouldSkipLargerOptimizedArchive(item, options, hasActualStructuralChange, packResult)) {
      return {
        skipped: true,
        message: taskText(options.lang, 'task_skip_optimized_larger', {
          name: filename,
          source: packResult.sourceSize,
          output: packResult.outputSize,
        }),
        outputPath: sourcePath,
      };
    }

    if (options.backup_on) {
      stage = 'backup';
      const backupDir = path.join(path.dirname(sourcePath), 'bak');
      await fsp.mkdir(backupDir, { recursive: true });
      await fsp.copyFile(sourcePath, await uniquePath(path.join(backupDir, filename)));
    }

    stage = 'write-output';
    const cleanupError = await writeRenamerOutput(tempArchive, finalPath, sourcePath, options);
    tempArchive = '';
    operationError = cleanupError;

    return { success: true, message: filename, outputPath: finalPath, cleanupError, exifRemoval };
  } catch (error) {
    operationError = withErrorStage(error, stage);
    throw operationError;
  } finally {
    if (tempArchive) await rmWithBusyRetry(tempArchive, options).catch(() => {});
    try {
      await fsp.rm(tempBase, { recursive: true, force: true });
    } catch (error) {
      if (!operationError) throw withErrorStage(error, 'cleanup');
    }
  }
}

async function renamerLogState(filePath, options) {
    let entries;
    try {
        entries = ['.zip', '.cbz'].includes(path.extname(filePath).toLowerCase())
            ? await listZipEntriesFromFile(filePath)
            : await listWith7z(filePath, options.sevenZExe);
    } catch {
        // Logging must not prevent an archive operation when inspection fails.
    }
    return readOperationFileState(filePath, entries);
}

async function logRenamerResult(item, before, result, options, error) {
    if (options.file_processing_log_enabled !== true) return [];
    const english = options.lang === 'en';
    const output = await renamerLogState(result?.outputPath || item.filepath, options);
    const changes = [];
    if (before?.entries && output.entries) {
        changes.push({
            label: english ? 'Archive entries' : '압축 내부 파일',
            before: before.entries.filter(entry => !entry.isDirectory && !entry.isDir).map(entry => entry.name),
            after: output.entries.filter(entry => !entry.isDirectory && !entry.isDir).map(entry => entry.name),
        });
        const beforeSizes = new Map(before.entries.map(entry => [entry.name, entry.uncompressedSize ?? entry.size]));
        for (const entry of output.entries) {
            const oldSize = beforeSizes.get(entry.name);
            const newSize = entry.uncompressedSize ?? entry.size;
            if (Number.isFinite(oldSize) && Number.isFinite(newSize) && oldSize !== newSize) {
                changes.push({
                    kind: 'entry-size',
                    label: `${entry.name} (${english ? 'uncompressed bytes' : '압축 전 바이트'})`,
                    before: oldSize,
                    after: newSize,
                });
            }
        }
    }
    const compressionMode = renamerArchiveCompressionMode(options);
    const compressionLabel = english
        ? { auto: 'Automatic', fast: 'Fast', maximum: 'Maximum' }[compressionMode]
        : { auto: '자동', fast: '빠름', maximum: '최대 압축' }[compressionMode];
    const details = [
        english ? `Recompression setting: ${compressionLabel}` : `재압축 강도 설정: ${compressionLabel}`,
    ];
    if (item.capOpt) details.push(english ? 'Image optimization requested' : '이미지 용량 최적화 설정: 켜짐');
    if (options.webp_conversion || options.webpConversion) {
        details.push(english ? 'WebP conversion requested; actual output names are listed above' : 'WebP 변환 설정: 켜짐 (실제 변환 결과는 내부 파일 목록 참조)');
    }
    const { warnings } = await appendFileOperationLog({
        operation: 'renamer',
        sourcePath: item.filepath,
        before,
        outputs: [output],
        changes,
        details,
        imageQuality: imageQuality(options),
        exifRemoval: !item.exifOpt ? { requested: false, status: 'disabled' }
            : result?.exifRemoval || { requested: true, status: result?.success || error ? 'unverified' : 'not-applied' },
        status: result?.cancelled || error?.code === 'TASK_CANCELLED' ? 'cancelled'
            : error || result?.cleanupError ? 'error'
                : result?.skipped ? 'skipped' : 'success',
        message: error?.message || result?.cleanupError?.message || result?.message,
    }, options);
    return warnings;
}

export async function executeRenamer(items, options = {}, onProgress) {
  const targets = (items || []).filter(item => item.checked !== false);
  const stats = { success: [], skip: [], error: [] };
  const outputFiles = [];
  const pathMap = {};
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
      message: taskText(options.lang, 'task_renamer_renaming', { index: index + 1, total: targets.length, name: item.name }),
    });

    const before = options.file_processing_log_enabled === true
        ? await renamerLogState(item.filepath, options)
        : null;
    try {
      const result = await processRenamerItem(item, options);
      stats.error.push(...await logRenamerResult(item, before, result, options));
      if (result.cancelled) {
        stats.skip.push(`${item.name || path.basename(item.filepath)} (Cancelled)`);
        cancelled = true;
        break;
      }
      if (result.skipped) {
        stats.skip.push(result.message);
        pathMap[item.filepath] = result.outputPath || item.filepath;
        continue;
      }
        if (result.cleanupError) {
            errors.push(result.cleanupError);
            stats.error.push(`${result.message} - ${taskText(options.lang, 'task_renamer_source_retained', {
                path: result.outputPath,
                reason: result.cleanupError.message,
            })}`);
        } else {
            stats.success.push(result.message);
        }
      outputFiles.push(result.outputPath);
      pathMap[item.filepath] = result.outputPath;
    } catch (error) {
      stats.error.push(...await logRenamerResult(item, before, null, options, error));
      if (error?.code === 'TASK_CANCELLED') {
        stats.skip.push(`${item.name || path.basename(item.filepath)} (Cancelled)`);
        cancelled = true;
        break;
      }
      errors.push(withErrorStage(error, 'prepare'));
        stats.error.push(`${item.name || item.filepath} - ${renamerErrorMessage(error, options)}`);
    }
    if (options.shouldCancel?.()) {
      cancelled = true;
      break;
    }
  }

  if (!cancelled) onProgress?.({ progress: 100, message: taskText(options.lang, 'task_done') });
  return attachOperationErrors({
    stats,
    outputFiles,
    cancelled,
    pathMap,
  }, errors);
}
