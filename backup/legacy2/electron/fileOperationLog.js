import fs from 'node:fs';
import fsp from 'node:fs/promises';
import path from 'node:path';

export const FILE_OPERATION_LOG_NAME = 'BookManager.operations.bmlog';

const pendingWrites = new Map();

function validSize(value) {
    return typeof value === 'number' && Number.isFinite(value) && value >= 0;
}

function sumSizes(values) {
    return values.length > 0 && values.every(validSize)
        ? values.reduce((sum, value) => sum + value, 0)
        : null;
}

export async function readOperationFileState(filePath, entries) {
    const state = { path: filePath, sizeBytes: null };
    try {
        const stat = await fsp.stat(filePath);
        if (stat.isFile()) state.sizeBytes = stat.size;
    } catch {
        // A missing measurement must not prevent the file operation.
    }
    if (Array.isArray(entries)) {
        state.entries = entries.filter(entry => !entry.isDirectory && !entry.isDir).map(entry => ({
            ...entry,
            name: String(entry.name ?? entry.path ?? entry.originalPath ?? ''),
            size: entry.size ?? entry.uncompressedSize ?? null,
            uncompressedSize: entry.uncompressedSize ?? entry.size ?? null,
            compressedSize: entry.compressedSize ?? null,
        }));
        state.uncompressedBytes = sumSizes(state.entries.map(entry => entry.uncompressedSize));
        state.compressedBytes = sumSizes(state.entries.map(entry => entry.compressedSize));
    }
    return state;
}

function cleanText(value) {
    return String(value).replace(/\r\n?/g, '\n').replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f]/g, char => {
        return `\\u${char.charCodeAt(0).toString(16).padStart(4, '0')}`;
    });
}

function valueText(value, en) {
    if (value === null || value === undefined || value === '') return en ? '(empty)' : '(없음)';
    if (Array.isArray(value)) return value.length ? value.map(item => `- ${valueText(item, en)}`).join('\n') : (en ? '(empty)' : '(없음)');
    if (typeof value === 'object') return cleanText(JSON.stringify(value, null, 4));
    return cleanText(value);
}

function field(lines, label, value, en, indent = '') {
    const text = valueText(value, en);
    const safeLabel = cleanText(label).replace(/\n/g, '\\n');
    if (text.includes('\n')) {
        lines.push(`${indent}${safeLabel}:`);
        lines.push(...text.split('\n').map(line => `${indent}    ${line}`));
    } else {
        lines.push(`${indent}${safeLabel}: ${text}`);
    }
}

function bytesText(value, en) {
    if (!validSize(value)) return en ? 'unavailable' : '확인 불가';
    const exact = `${value.toLocaleString('en-US')} B`;
    if (value < 1024) return exact;
    const units = ['KiB', 'MiB', 'GiB', 'TiB'];
    const exponent = Math.min(Math.floor(Math.log(value) / Math.log(1024)), units.length);
    return `${(value / (1024 ** exponent)).toFixed(2)} ${units[exponent - 1]} (${exact})`;
}

function compressionText(state, en) {
    if (!validSize(state?.compressedBytes) || !validSize(state?.uncompressedBytes) || state.uncompressedBytes === 0) {
        return en ? 'unavailable' : '확인 불가';
    }
    return `${(state.compressedBytes / state.uncompressedBytes * 100).toFixed(2)}%`;
}

function imageQualityText(value, en) {
    return Number.isFinite(value) && value >= 1 && value <= 100
        ? `${value}%`
        : (en ? 'unavailable' : '확인 불가');
}

function exifRemovalText(result = {}, en) {
    const removed = Number.isInteger(result.removedCount) && result.removedCount >= 0 ? result.removedCount : null;
    const remaining = Number.isInteger(result.remainingCount) && result.remainingCount >= 0 ? result.remainingCount : null;
    switch (result.status) {
        case 'disabled':
            return en ? 'Disabled' : '사용 안 함';
        case 'removed':
            return removed === null ? (en ? 'Completed' : '완료')
                : (en ? `Completed (${removed} images)` : `완료 (${removed}개 이미지)`);
        case 'none':
            return en ? 'No removable metadata' : '제거할 정보 없음';
        case 'partial':
            if (removed === 0) {
                return en ? `Not removed (${remaining ?? '?'} remaining)` : `제거 안 됨 (${remaining ?? '?'}개 남음)`;
            }
            return en
                ? `Partially removed (${removed ?? '?'} removed, ${remaining ?? '?'} remaining)`
                : `일부 제거 (${removed ?? '?'}개 완료, ${remaining ?? '?'}개 남음)`;
        case 'not-applied':
            return en ? 'Not applied' : '미적용';
        default:
            return en ? 'Unverified' : '확인 불가';
    }
}

function compactText(value, en, maxLength = 100) {
    const text = valueText(value, en).replace(/\n/g, '\\n');
    return text.length > maxLength ? `${text.slice(0, maxLength)}…` : text;
}

function compactBytes(value) {
    if (value < 1024) return `${value.toLocaleString('en-US')} B`;
    const units = ['KiB', 'MiB', 'GiB', 'TiB'];
    const exponent = Math.min(Math.floor(Math.log(value) / Math.log(1024)), units.length);
    return `${(value / (1024 ** exponent)).toFixed(2)} ${units[exponent - 1]}`;
}

function formatCompactOperationLog(record, en, names, statuses) {
    const outputs = record.outputs || [];
    const before = record.before || {};
    const status = record.status || 'success';
    const lines = ['', `[${compactText(record.timestamp || new Date().toISOString(), en)}] ${names[record.operation] || compactText(record.operation, en)} · ${compactText(path.basename(record.sourcePath || ''), en)} · ${statuses[status] || compactText(status, en)}`];
    const changedOutputs = outputs.filter(output => output.path !== record.sourcePath);
    if (changedOutputs.length) {
        const names = outputs.slice(0, 3).map(output => compactText(path.basename(output.path), en)).join(', ');
        lines.push(`- ${en ? 'Output' : '결과 파일'}: ${names}${outputs.length > 3 ? (en ? ` … (${outputs.length} files)` : ` … (총 ${outputs.length}개)`) : ''}`);
    }
    let changedEntrySizes = 0;
    for (const change of record.changes || []) {
        if (change.kind === 'entry-size') {
            if (change.before !== change.after) changedEntrySizes += 1;
            continue;
        }
        if (record.operation !== 'metadata' && Array.isArray(change.before) && Array.isArray(change.after)) {
            const previous = new Map();
            for (const name of change.before) previous.set(name, (previous.get(name) || 0) + 1);
            let added = 0;
            for (const name of change.after) {
                if (previous.get(name)) previous.set(name, previous.get(name) - 1);
                else added += 1;
            }
            const removed = [...previous.values()].reduce((sum, count) => sum + count, 0);
            if (removed || added) {
                const label = record.operation === 'organizer'
                    ? (en ? 'Archive structure changed' : '압축 파일 구성 변경')
                    : (en ? 'Internal paths changed' : '내부 파일 경로 변경');
                lines.push(en
                    ? `- ${label}: ${removed} previous → ${added} new`
                    : `- ${label}: 이전 ${removed}개 → 이후 ${added}개`);
            }
            continue;
        }
        const label = compactText(change.label || (en ? 'Change' : '변경'), en);
        if (change.kind === 'cover') {
            lines.push(`- ${label}: ${en ? 'changed' : '변경'}`);
        } else if (JSON.stringify(change.before) !== JSON.stringify(change.after)) {
            const previous = valueText(change.before, en);
            const next = valueText(change.after, en);
            const hasLongValue = previous.length > 100 || next.length > 100 || /\n/.test(previous + next);
            lines.push(hasLongValue
                ? `- ${label}: ${en ? 'content changed' : '내용 변경'}`
                : `- ${label}: ${compactText(change.before, en)} → ${compactText(change.after, en)}`);
        }
    }
    if (changedEntrySizes) {
        lines.push(en ? `- Internal file size changes: ${changedEntrySizes}` : `- 내부 파일 크기 변경: ${changedEntrySizes}개`);
    }
    const afterSize = sumSizes(outputs.map(output => output.sizeBytes));
    if (validSize(before.sizeBytes) && validSize(afterSize) && before.sizeBytes !== afterSize) {
        const reduction = before.sizeBytes > 0 ? (before.sizeBytes - afterSize) / before.sizeBytes * 100 : null;
        const delta = reduction === null ? '' : en
            ? ` (${Math.abs(reduction).toFixed(2)}% ${reduction >= 0 ? 'smaller' : 'larger'})`
            : ` (${Math.abs(reduction).toFixed(2)}% ${reduction >= 0 ? '감소' : '증가'})`;
        lines.push(`- ${en ? 'Size' : '용량'}: ${compactBytes(before.sizeBytes)} → ${compactBytes(afterSize)}${delta}`);
    }
    const after = {
        compressedBytes: sumSizes(outputs.map(output => output.compressedBytes)),
        uncompressedBytes: sumSizes(outputs.map(output => output.uncompressedBytes)),
    };
    const oldRatio = compressionText(before, en);
    const newRatio = compressionText(after, en);
    if (record.operation === 'renamer' || (oldRatio.endsWith('%') && newRatio.endsWith('%') && oldRatio !== newRatio)) {
        lines.push(`- ${en ? 'Compression ratio' : '압축률'}: ${oldRatio} → ${newRatio}`);
    }
    if (record.operation === 'renamer') {
        lines.push(`- ${en ? 'Image compression quality setting' : '이미지 압축 품질 설정'}: ${imageQualityText(record.imageQuality, en)}`);
        lines.push(`- ${en ? 'EXIF removal' : 'EXIF 제거'}: ${exifRemovalText(record.exifRemoval, en)}`);
    }
    if (status !== 'success' && record.message) {
        lines.push(`- ${en ? 'Reason' : '사유'}: ${compactText(record.message, en, 240)}`);
    }
    for (const warning of new Set(record.warnings || [])) {
        lines.push(`- ${en ? 'Notice' : '안내'}: ${compactText(warning, en, 160)}`);
    }
    return `${lines.join('\n')}\n`;
}

export function formatFileOperationLog(record, options = {}) {
    const en = (options.lang || options.language) === 'en';
    const names = en
        ? { organizer: 'Archive organization', renamer: 'Internal file renaming', metadata: 'Metadata management' }
        : { organizer: '압축 파일 구조 정리', renamer: '내부 파일명 변경', metadata: '메타데이터 관리' };
    const statuses = en
        ? { success: 'Completed', skipped: 'Skipped', error: 'Failed', cancelled: 'Cancelled' }
        : { success: '완료', skipped: '건너뜀', error: '실패', cancelled: '취소' };
    if (options.file_processing_log_detailed !== true) {
        return formatCompactOperationLog(record, en, names, statuses);
    }
    const outputs = record.outputs || [];
    const before = record.before || {};
    const afterSize = sumSizes(outputs.map(output => output.sizeBytes));
    const after = {
        compressedBytes: sumSizes(outputs.map(output => output.compressedBytes)),
        uncompressedBytes: sumSizes(outputs.map(output => output.uncompressedBytes)),
    };
    const lines = ['', '='.repeat(72)];
    field(lines, en ? 'Time (UTC)' : '작업 시각 (UTC)', record.timestamp || new Date().toISOString(), en);
    field(lines, en ? 'Operation' : '작업', names[record.operation] || record.operation, en);
    field(lines, en ? 'Result' : '결과', statuses[record.status || 'success'] || record.status, en);
    field(lines, en ? 'Source file' : '원본 파일', record.sourcePath, en);
    if (outputs.length) {
        field(lines, en ? 'Output files' : '결과 파일', outputs.map(output => output.path), en);
        field(lines, en ? 'File size (before → after, output total)' : '파일 크기 (변경 전 → 후, 출력 합계)',
            `${bytesText(before.sizeBytes, en)} → ${bytesText(afterSize, en)}`, en);
        if (validSize(before.sizeBytes) && before.sizeBytes > 0 && validSize(afterSize)) {
            const percent = (before.sizeBytes - afterSize) / before.sizeBytes * 100;
            field(lines, en ? 'File size reduction (negative = increase)' : '파일 용량 감소율 (음수는 증가)', `${percent.toFixed(2)}%`, en);
        }
        if (record.operation === 'renamer' || before.entries || outputs.some(output => output.entries)) {
            field(lines, en ? 'Compression ratio (before → after)' : '압축률 (변경 전 → 후)',
                `${compressionText(before, en)} → ${compressionText(after, en)}`, en);
            lines.push(en
                ? '    Compression ratio = compressed entry bytes / uncompressed entry bytes × 100; lower means smaller. ZIP headers and obsolete appended data are excluded.'
                : '    압축률 = 내부 파일의 압축 크기 / 압축 전 크기 × 100. 낮을수록 작으며 ZIP 헤더와 이전 추가 저장 데이터는 제외합니다.');
            if (outputs.length > 1) {
                for (const output of outputs) {
                    field(lines, output.path, `${bytesText(output.sizeBytes, en)}; ${en ? 'compression ratio' : '압축률'} ${compressionText(output, en)}`, en, '    ');
                }
            }
        }
    }
    if (record.operation === 'renamer') {
        if (outputs.length === 0) {
            field(lines, en ? 'Compression ratio (before → after)' : '압축률 (변경 전 → 후)',
                `${compressionText(before, en)} → ${compressionText(after, en)}`, en);
        }
        field(lines, en ? 'Image compression quality setting' : '이미지 압축 품질 설정', imageQualityText(record.imageQuality, en), en);
        field(lines, en ? 'EXIF removal' : 'EXIF 제거', exifRemovalText(record.exifRemoval, en), en);
    }
    if (record.message) field(lines, en ? 'Message' : '안내', record.message, en);
    if (record.changes?.length) {
        lines.push('', en ? 'Changes' : '변경 내역');
        for (const change of record.changes) {
            lines.push(`- ${cleanText(change.label || (en ? 'Change' : '변경')).replace(/\n/g, '\\n')}`);
            field(lines, en ? 'Before' : '변경 전', change.before, en, '    ');
            field(lines, en ? 'After' : '변경 후', change.after, en, '    ');
        }
    }
    if (record.details?.length) {
        lines.push('', en ? 'Details' : '작업 상세');
        for (const detail of record.details) {
            lines.push(...cleanText(detail).split('\n').map((line, index) => `${index ? '    ' : '- '}${line}`));
        }
    }
    return `${lines.join('\n')}\n`;
}

async function appendLog(logPath, text) {
    const previous = pendingWrites.get(logPath) || Promise.resolve();
    const current = previous.catch(() => {}).then(async () => {
        const existing = await fsp.lstat(logPath).catch(error => {
            if (error.code === 'ENOENT') return null;
            throw error;
        });
        if (existing && (!existing.isFile() || existing.nlink !== 1)) {
            throw new Error('The log path is not a regular, unlinked file.');
        }
        const handle = await fsp.open(logPath, fs.constants.O_WRONLY | fs.constants.O_APPEND
            | fs.constants.O_CREAT | (fs.constants.O_NOFOLLOW || 0), 0o600);
        try {
            const stat = await handle.stat();
            if (!stat.isFile() || stat.nlink !== 1) throw new Error('The log path is not a regular, unlinked file.');
            const header = stat.size === 0
                ? 'BookManager File Operation Log / 파일 작업 기록\nUTF-8 text / UTF-8 텍스트\n'
                : '';
            await handle.writeFile(header + text, 'utf8');
        } finally {
            await handle.close();
        }
    });
    pendingWrites.set(logPath, current);
    try {
        await current;
    } finally {
        if (pendingWrites.get(logPath) === current) pendingWrites.delete(logPath);
    }
}

export async function appendFileOperationLog(record, options = {}) {
    const result = { logPaths: [], warnings: [] };
    if (options.file_processing_log_enabled !== true) return result;
    const en = (options.lang || options.language) === 'en';
    try {
        const destinations = record.outputs?.length ? record.outputs.map(output => output.path) : [record.sourcePath];
        const folders = [...new Set(destinations.map(filePath => path.resolve(path.dirname(filePath))))];
        const text = formatFileOperationLog(record, options);
        const written = new Set();
        for (const folder of folders) {
            let logPath = path.join(folder, FILE_OPERATION_LOG_NAME);
            try {
                logPath = path.join(await fsp.realpath(folder), FILE_OPERATION_LOG_NAME);
                if (written.has(logPath)) continue;
                await appendLog(logPath, text);
                written.add(logPath);
                result.logPaths.push(logPath);
            } catch (error) {
                result.warnings.push(`${en ? 'Log save failed' : '로그 저장 실패'}: ${logPath} (${error.message})`);
            }
        }
    } catch (error) {
        result.warnings.push(`${en ? 'Log save failed' : '로그 저장 실패'}: ${error.message}`);
    }
    return result;
}
