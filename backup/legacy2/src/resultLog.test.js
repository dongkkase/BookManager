import assert from 'node:assert/strict';
import test from 'node:test';
import {
    canContinueResult,
    filterExistingResultPaths,
    filterResultLog,
    formatResultLog,
    normalizeResultStats,
    resultLogEntries,
    resultLogLines,
    resultLogText,
    resultLogWindow,
} from './resultLog.js';

test('로그는 오류, 성공, 건너뜀 순서로 구성한다', () => {
    const log = formatResultLog({
        success: ['success.cbz'],
        skip: ['skip.cbz'],
        error: ['error.cbz'],
    });

    assert.ok(log.indexOf('[ERRORS]') < log.indexOf('[SUCCESS]'));
    assert.ok(log.indexOf('[SUCCESS]') < log.indexOf('[SKIPPED]'));
});

test('비어 있는 로그 구역은 표시하지 않는다', () => {
    assert.equal(formatResultLog({ success: ['book.cbz'] }), '[SUCCESS]\nbook.cbz');
    assert.deepEqual(normalizeResultStats(), { error: [], success: [], skip: [] });
});

test('구조화된 로그는 경로 검색을 지원하고 여러 줄의 원문과 상태 순서를 보존한다', () => {
    const stats = normalizeResultStats({ error: ['손상.zip\n확인 실패'], success: ['새벽.cbz'], skip: ['제외.pdf'] });
    const entries = resultLogEntries(stats, { stats: { successPaths: ['/서재/봄/새벽.cbz'] } });
    assert.deepEqual(entries.map(entry => entry.type), ['error', 'success', 'skip']);
    assert.equal(resultLogText(entries), formatResultLog(stats));
    assert.equal(resultLogText(filterResultLog(entries, '봄'.normalize('NFD'))), '[SUCCESS]\n새벽.cbz');
    assert.equal(resultLogText(filterResultLog(entries, '확인')), '[ERRORS]\n손상.zip\n확인 실패');
});

test('압축 작업 경로는 이름이 유일할 때만 연결하고 중복 경로를 결과 순서로 추정하지 않는다', () => {
    const stats = normalizeResultStats({ success: ['같은.zip', '고유.zip'] });
    const result = {
        sourcePaths: ['/a/고유.zip', '/a/같은.zip', '/b/같은.zip'.normalize('NFD')],
        pathMap: { '/a/고유.zip': '/b/완료.cbz' },
    };
    assert.deepEqual(resultLogEntries(stats, result).map(entry => entry.path), ['', '/b/완료.cbz']);
});

test('비취소 작업에 결과 파일이 있을 때만 계속할 수 있다', () => {
    assert.equal(canContinueResult({ cancelled: false }, ['/books/a.cbz']), true);
    assert.equal(canContinueResult({ cancelled: true }, ['/books/a.cbz']), false);
    assert.equal(canContinueResult({ cancelled: false }, []), false);
});

test('실제로 존재하는 결과 경로만 계속 대상으로 유지한다', async () => {
    const existing = await filterExistingResultPaths(
        ['/books/a.cbz', '/books/missing.cbz'],
        async filePath => filePath.endsWith('a.cbz'),
    );

    assert.deepEqual(existing, ['/books/a.cbz']);
});

test('10만 건의 결과에서 첫 행과 마지막 행을 포함하며 화면 밖 행은 렌더 범위에서 제외한다', () => {
    const stats = normalizeResultStats({
        error: ['실패\n원인'],
        success: Array.from({ length: 100000 }, (_, i) => '성공-' + i),
        skip: ['Excluded.CBZ'],
    });
    const lines = resultLogLines(stats);
    assert.equal(lines.length, 100008);
    assert.deepEqual(resultLogLines(stats, '이유'), []);
    assert.deepEqual(resultLogLines(stats, '원인'.normalize('NFD')), ['[ERRORS]', '실패', '원인']);
    assert.deepEqual(resultLogLines(stats, '  excluded  '), ['[SKIPPED]', 'Excluded.CBZ']);
    assert.deepEqual(resultLogWindow(2, 500, 420, 24), { start: 0, end: 2 });
    assert.deepEqual(resultLogWindow(lines.length, 0, 420, 24), { start: 0, end: 30 });
    const last = resultLogWindow(lines.length, lines.length * 24 - 420, 420, 24);
    assert.equal(last.end, lines.length);
    assert.equal(last.end - last.start, 30);
    assert.equal(lines.slice(last.start, last.end).at(-1), 'Excluded.CBZ');
});

test('빈 경로와 중복 파일은 건너뛰고 확인 순서와 무관하게 원래 순서를 지킨다', async () => {
    const paths = Array.from({ length: 125 }, (_, i) => '경로 ' + i);
    let concurrent = 0;
    let peak = 0;
    const seen = [];
    const verified = await filterExistingResultPaths([...paths, null, ' ', ...paths], async path => {
        seen.push(path);
        peak = Math.max(peak, ++concurrent);
        if (path !== paths[1]) await new Promise(resolve => setImmediate(resolve));
        concurrent--;
        return path !== paths[11];
    });
    assert.deepEqual(verified, paths.filter(p => p !== paths[11]));
    assert.equal(seen.length, paths.length);
    assert.ok(peak > 1 && peak <= 8);
    assert.equal(canContinueResult({}, ['', null, ' ']), false);
});

test('결과 창을 닫으면 남은 확인을 취소하고 조회에 실패한 출력만 제외한다', async () => {
    const paths = Array.from({ length: 1000 }, (_, index) => '출력 ' + index);
    let requests = 0;
    const results = await filterExistingResultPaths(paths, async path => {
        requests++;
        if (path === paths[1]) throw new Error('경로 조회 실패');
        return true;
    }, () => requests < 9);
    assert.equal(requests, 9);
    assert.deepEqual(results, paths.slice(0, 9).filter(path => path !== paths[1]));
});
