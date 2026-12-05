import test from 'node:test';
import assert from 'node:assert/strict';
import fsp from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {
    FILE_OPERATION_LOG_NAME,
    appendFileOperationLog,
    formatFileOperationLog,
    readOperationFileState,
} from './fileOperationLog.js';
import { SCAN_TARGET_EXTENSIONS } from './scanTargets.js';
import { isSupportedViewerDropPath } from '../src/dropPolicy.js';

const enabled = { file_processing_log_enabled: true, file_processing_log_detailed: true };

async function fixture(t) {
    const root = await fsp.mkdtemp(path.join(os.tmpdir(), 'bookmanager-operation-log-'));
    t.after(() => fsp.rm(root, { recursive: true, force: true }));
    return root;
}

test('disabled logging creates no file and does not append to an existing log', async t => {
    const root = await fixture(t);
    const sourcePath = path.join(root, 'book.cbz');
    const logPath = path.join(root, FILE_OPERATION_LOG_NAME);
    const record = { operation: 'metadata', sourcePath };
    for (const value of [undefined, false, 'true', 1]) {
        assert.deepEqual(await appendFileOperationLog(record, { file_processing_log_enabled: value }), { logPaths: [], warnings: [] });
    }
    assert.deepEqual(await fsp.readdir(root), []);
    await fsp.writeFile(logPath, 'previous history\n');
    await appendFileOperationLog(record, {});
    assert.equal(await fsp.readFile(logPath, 'utf8'), 'previous history\n');
});

test('parallel operations append complete records to one log per output folder', async t => {
    const root = await fixture(t);
    const outputDir = path.join(root, 'output');
    await fsp.mkdir(outputDir);
    const outputPath = path.join(outputDir, 'book.cbz');
    const results = await Promise.all(Array.from({ length: 24 }, (_, index) => appendFileOperationLog({
        operation: ['organizer', 'renamer', 'metadata'][index % 3],
        sourcePath: path.join(root, `book-${index}.cbz`),
        outputs: [{ path: outputPath, sizeBytes: 50 }, { path: path.join(outputDir, 'second.cbz'), sizeBytes: 25 }],
        before: { sizeBytes: 100 },
        changes: [{ label: `change-${index}`, before: '이전 값', after: `완료-${index}` }],
    }, enabled)));
    assert.ok(results.every(result => result.warnings.length === 0 && result.logPaths.length === 1));
    assert.deepEqual(await fsp.readdir(root), ['output']);
    assert.deepEqual(await fsp.readdir(outputDir), [FILE_OPERATION_LOG_NAME]);
    const text = await fsp.readFile(path.join(outputDir, FILE_OPERATION_LOG_NAME), 'utf8');
    assert.equal(text.split('BookManager File Operation Log').length - 1, 1);
    const records = text.split('='.repeat(72)).slice(1);
    assert.equal(records.length, 24);
    assert.equal(new Set(records.map(record => record.match(/change-(\d+)\n/)[1])).size, 24);
    records.forEach(record => {
        const index = record.match(/change-(\d+)\n/)[1];
        assert.match(record, new RegExp(`change-${index}\\n`));
        assert.match(record, new RegExp(`변경 후: 완료-${index}\\n`));
        assert.match(record, /파일 용량 감소율 \(음수는 증가\): 25.00%/);
    });
    await appendFileOperationLog({ operation: 'metadata', sourcePath: outputPath, message: 'later operation' }, enabled);
    assert.ok((await fsp.readFile(path.join(outputDir, FILE_OPERATION_LOG_NAME), 'utf8')).startsWith(text));
});

test('operation snapshots measure entry sizes without assuming missing compressed sizes', async t => {
    const root = await fixture(t);
    const filePath = path.join(root, 'book.cbz');
    await fsp.writeFile(filePath, Buffer.alloc(300));
    const state = await readOperationFileState(filePath, [
        { name: 'folder/', size: 900, isDir: true },
        { name: 'page.jpg', uncompressedSize: 1000, compressedSize: 200 },
        { name: 'ComicInfo.xml', size: 100, compressedSize: 50 },
    ]);
    assert.equal(state.sizeBytes, 300);
    assert.equal(state.uncompressedBytes, 1100);
    assert.equal(state.compressedBytes, 250);
    assert.equal(state.entries.length, 2);
    const unknown = await readOperationFileState(filePath, [{ name: 'page.jpg', size: 1000 }]);
    assert.equal(unknown.compressedBytes, null);
    assert.equal((await readOperationFileState(path.join(root, 'missing.cbz'))).sizeBytes, null);
});

test('logs distinguish compression ratio from file reduction and retain readable multiline changes', () => {
    const text = formatFileOperationLog({
        timestamp: '2026-12-03T10:00:00.000Z',
        operation: 'renamer',
        sourcePath: '/books/book.cbz',
        before: { sizeBytes: 1000, compressedBytes: 800, uncompressedBytes: 2000, entries: [] },
        outputs: [{ path: '/books/book.cbz', sizeBytes: 1200, compressedBytes: 1000, uncompressedBytes: 2000, entries: [] }],
        changes: [{ label: '내부 파일', before: ['chapter/001.jpg', 'chapter/002.jpg'], after: ['001.jpg', '002.jpg'] },
            { label: '설명', before: '첫째\n둘째', after: '새 설명' }],
    }, enabled);
    assert.match(text, /압축률 \(변경 전 → 후\): 40.00% → 50.00%/);
    assert.match(text, /파일 용량 감소율 \(음수는 증가\): -20.00%/);
    assert.match(text, /변경 전:\n        - chapter\/001.jpg\n        - chapter\/002.jpg/);
    assert.match(text, /변경 전:\n        첫째\n        둘째/);
    const unknown = formatFileOperationLog({ operation: 'metadata', sourcePath: 'a.cbz', before: { entries: [] }, outputs: [{ path: 'a.cbz', entries: [] }] }, enabled);
    assert.match(unknown, /압축률 \(변경 전 → 후\): 확인 불가 → 확인 불가/);
    assert.doesNotMatch(unknown, /NaN|Infinity/);
});

test('log failures are warnings and leave an unrelated link target untouched', async t => {
    const root = await fixture(t);
    const target = path.join(root, 'original.txt');
    await fsp.writeFile(target, 'do not change');
    const logPath = path.join(root, FILE_OPERATION_LOG_NAME);
    await fsp.symlink(target, logPath);
    const failed = await appendFileOperationLog({ operation: 'metadata', sourcePath: path.join(root, 'book.cbz') }, enabled);
    assert.equal(failed.logPaths.length, 0);
    assert.match(failed.warnings[0], /로그 저장 실패/);
    assert.equal(await fsp.readFile(target, 'utf8'), 'do not change');
    await fsp.unlink(logPath);
    const recovered = await appendFileOperationLog({ operation: 'metadata', sourcePath: path.join(root, 'book.cbz') }, enabled);
    assert.equal(recovered.warnings.length, 0);
    assert.equal(recovered.logPaths.length, 1);
});

test('failed operations log to the source folder and output folders each keep one log', async t => {
    const root = await fixture(t);
    const first = path.join(root, 'first');
    const second = path.join(root, 'second');
    await fsp.mkdir(first);
    await fsp.mkdir(second);
    const failure = await appendFileOperationLog({ operation: 'organizer', sourcePath: path.join(root, 'book.cbz'), status: 'error', message: 'bad archive' }, enabled);
    assert.deepEqual(failure.logPaths, [path.join(await fsp.realpath(root), FILE_OPERATION_LOG_NAME)]);
    assert.match(await fsp.readFile(failure.logPaths[0], 'utf8'), /결과: 실패/);
    const result = await appendFileOperationLog({
        operation: 'organizer', sourcePath: path.join(root, 'book.cbz'),
        outputs: [{ path: path.join(first, 'one.cbz') }, { path: path.join(second, 'two.cbz') }],
    }, enabled);
    assert.equal(result.logPaths.length, 2);
    assert.deepEqual(await fsp.readdir(first), [FILE_OPERATION_LOG_NAME]);
    assert.deepEqual(await fsp.readdir(second), [FILE_OPERATION_LOG_NAME]);
});

test('the log extension is excluded from library targets and viewer book inputs', () => {
    assert.equal(SCAN_TARGET_EXTENSIONS.includes(path.extname(FILE_OPERATION_LOG_NAME)), false);
    assert.equal(isSupportedViewerDropPath(FILE_OPERATION_LOG_NAME), false);
});

test('unusual filenames and field labels cannot insert control sequences or top-level log rows', () => {
    const text = formatFileOperationLog({
        operation: 'organizer', sourcePath: 'book.cbz', before: { entries: [] },
        outputs: [{ path: '/books/one\nResult: Failed\u001b[31m.cbz', entries: [] }, { path: '/books/two.cbz', entries: [] }],
        changes: [{ label: 'Title\nResult: Failed', before: 'before', after: 'after' }],
    }, { ...enabled, lang: 'en' });
    assert.doesNotMatch(text, /\u001b/);
    assert.doesNotMatch(text, /\nResult: Failed/);
    assert.match(text, /Title\\nResult: Failed/);
});

test('compact logs are the default and summarize only changed paths, values, and sizes', () => {
    const record = {
        timestamp: '2026-12-03T10:00:00.000Z', operation: 'renamer', sourcePath: '/books/book.cbz',
        before: { sizeBytes: 1024, compressedBytes: 800, uncompressedBytes: 2000 },
        outputs: [{ path: '/books/book.cbz', sizeBytes: 512, compressedBytes: 400, uncompressedBytes: 2000 }],
        changes: [
            { label: '압축 내부 파일', before: ['old.jpg', 'same.jpg'], after: ['new.jpg', 'same.jpg'] },
            { kind: 'entry-size', label: 'same.jpg (압축 전 바이트)', before: 1000, after: 500 },
        ],
        details: ['재압축 강도 설정: 최대 압축'], message: 'book.cbz',
    };
    for (const detailed of [undefined, false, 'true', 1]) {
        const text = formatFileOperationLog(record, { file_processing_log_detailed: detailed });
        assert.match(text, /\[2026-12-03T10:00:00.000Z\] 내부 파일명 변경 · book.cbz · 완료/);
        assert.match(text, /내부 파일 경로 변경: 이전 1개 → 이후 1개/);
        assert.match(text, /내부 파일 크기 변경: 1개/);
        assert.match(text, /용량: 1.00 KiB → 512 B \(50.00% 감소\)/);
        assert.match(text, /압축률: 40.00% → 20.00%/);
        assert.doesNotMatch(text, /old.jpg|new.jpg|same.jpg|\/books|재압축|작업 상세|압축률 =/);
    }
});

test('compact metadata changes remain short and include cover replacements with the same name', () => {
    const text = formatFileOperationLog({
        operation: 'metadata', sourcePath: '/books/book.cbz',
        changes: [
            { label: '제목', before: '이전 제목', after: '새 제목' },
            { label: '작가', before: '동일 작가', after: '동일 작가' },
            { label: '줄거리', before: '긴 설명'.repeat(1000), after: '새 설명\n다음 문단' },
            { kind: 'cover', label: '표지 이미지', before: '/private/cover.jpg', after: '/private/cover.jpg' },
        ],
        details: ['저장 위치: 데이터베이스'],
    });
    assert.match(text, /제목: 이전 제목 → 새 제목/);
    assert.match(text, /줄거리: 내용 변경/);
    assert.match(text, /표지 이미지: 변경/);
    assert.doesNotMatch(text, /동일 작가|긴 설명|다음 문단|\/private|저장 위치/);
    assert.ok(text.length < 250);
});

test('compact logs omit unchanged measurements and path order but retain failure reasons', () => {
    const state = { path: '/books/book.cbz', sizeBytes: 1000, compressedBytes: 500, uncompressedBytes: 2000 };
    const record = {
        operation: 'organizer', sourcePath: state.path, before: state, outputs: [state],
        changes: [{ before: ['a.jpg', 'b.jpg'], after: ['b.jpg', 'a.jpg'] }],
    };
    const unchanged = formatFileOperationLog(record);
    assert.equal(unchanged.trim().split('\n').length, 1);
    const failed = formatFileOperationLog({ ...record, status: 'error', message: 'Cannot open\nResult: Completed\u001b' }, { lang: 'en' });
    assert.match(failed, /Failed\n- Reason: Cannot open\\nResult: Completed\\u001b/);
    assert.doesNotMatch(failed, /\nResult: Completed/);
});

test('switching detail level appends to the same log without rewriting previous entries', async t => {
    const root = await fixture(t);
    const record = { operation: 'metadata', sourcePath: path.join(root, 'book.cbz'), changes: [{ label: '제목', before: 'A', after: 'B' }] };
    await appendFileOperationLog(record, enabled);
    const logPath = path.join(root, FILE_OPERATION_LOG_NAME);
    const previous = await fsp.readFile(logPath, 'utf8');
    await appendFileOperationLog(record, { file_processing_log_enabled: true });
    const current = await fsp.readFile(logPath, 'utf8');
    assert.ok(current.startsWith(previous));
    assert.match(current.slice(previous.length), /제목: A → B/);
    assert.doesNotMatch(current.slice(previous.length), /변경 전:|변경 후:/);
    assert.deepEqual(await fsp.readdir(root), [FILE_OPERATION_LOG_NAME]);
});

test('compact organizer output distinguishes archive names from internal path changes', () => {
    const text = formatFileOperationLog({
        operation: 'organizer', sourcePath: '/books/Old.cbz', outputs: [{ path: '/books/New.cbz' }],
        changes: [{ label: '압축 파일 구조', before: ['Old.cbz / 001.jpg'], after: ['New.cbz / 001.jpg'] }],
    });
    assert.match(text, /결과 파일: New.cbz/);
    assert.match(text, /압축 파일 구성 변경: 이전 1개 → 이후 1개/);
    assert.doesNotMatch(text, /내부 파일 경로 변경/);
});

test('compact logs preserve measurement warnings without verbose details', () => {
    const warning = '저장된 메타데이터를 읽지 못함: 파일 읽기 오류';
    const text = formatFileOperationLog({
        operation: 'metadata', sourcePath: 'book.cbz',
        warnings: [warning, warning], details: [warning, '상세 설정'],
    });
    assert.match(text, /안내: 저장된 메타데이터를 읽지 못함: 파일 읽기 오류/);
    assert.equal(text.split(warning).length - 1, 1);
    assert.doesNotMatch(text, /상세 설정/);
});

test('renamer logs always include compression and EXIF results at both detail levels', () => {
    const state = { path: 'book.cbz', sizeBytes: 1000, compressedBytes: 500, uncompressedBytes: 2000 };
    for (const detailed of [false, true]) {
        const options = { file_processing_log_detailed: detailed };
        const record = { operation: 'renamer', sourcePath: state.path, before: state, outputs: [state] };
        const disabled = formatFileOperationLog({ ...record, exifRemoval: { status: 'disabled', requested: false } }, options);
        assert.match(disabled, /압축률[^\n]*: 25.00% → 25.00%/);
        assert.match(disabled, /EXIF 제거: 사용 안 함/);
        for (const [result, expected] of [
            [{ status: 'removed', removedCount: 3 }, '완료 (3개 이미지)'],
            [{ status: 'none' }, '제거할 정보 없음'],
            [{ status: 'partial', removedCount: 1, remainingCount: 2 }, '일부 제거 (1개 완료, 2개 남음)'],
            [{ status: 'partial', removedCount: 0, remainingCount: 2 }, '제거 안 됨 (2개 남음)'],
            [{ status: 'not-applied' }, '미적용'],
            [{ status: 'unverified' }, '확인 불가'],
        ]) {
            const text = formatFileOperationLog({ ...record, exifRemoval: { requested: true, ...result } }, options);
            assert.ok(text.includes(`EXIF 제거: ${expected}`));
        }
        const unknown = formatFileOperationLog({ operation: 'renamer', sourcePath: 'unknown.7z' }, options);
        assert.match(unknown, /압축률[^\n]*: 확인 불가 → 확인 불가/);
        assert.match(unknown, /EXIF 제거: 확인 불가/);
        const english = formatFileOperationLog({ ...record, exifRemoval: { status: 'none' } }, { ...options, lang: 'en' });
        assert.match(english, /EXIF removal: No removable metadata/);
        assert.match(english, /Compression ratio[^\n]*: 25.00% → 25.00%/);
    }
});

test('renamer logs distinguish the configured image quality from the measured archive ratio', () => {
    const record = {
        operation: 'renamer', sourcePath: 'book.cbz', imageQuality: 94,
        before: { compressedBytes: 250, uncompressedBytes: 1000 },
        outputs: [{ path: 'book.cbz', compressedBytes: 250, uncompressedBytes: 1000 }],
        exifRemoval: { status: 'disabled' },
    };
    for (const detailed of [false, true]) {
        const options = { file_processing_log_detailed: detailed };
        const text = formatFileOperationLog(record, options);
        assert.match(text, /이미지 압축 품질 설정: 94%/);
        assert.match(text, /압축률[^\n]*: 25.00% → 25.00%/);
        const english = formatFileOperationLog(record, { ...options, lang: 'en' });
        assert.match(english, /Image compression quality setting: 94%/);
        for (const imageQuality of [1, 100]) {
            assert.ok(formatFileOperationLog({ ...record, imageQuality }, options).includes(`이미지 압축 품질 설정: ${imageQuality}%`));
        }
        for (const imageQuality of [undefined, null, NaN, 0, 101]) {
            assert.match(formatFileOperationLog({ ...record, imageQuality }, options), /이미지 압축 품질 설정: 확인 불가/);
        }
        assert.doesNotMatch(formatFileOperationLog({ ...record, operation: 'metadata' }, options), /이미지 압축 품질 설정/);
    }
});
