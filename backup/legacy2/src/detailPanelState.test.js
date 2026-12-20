import assert from 'node:assert/strict';
import test from 'node:test';
import {
    duplicateDetailRows,
    splitMetadataValues,
    visibleDetailTags,
} from './detailPanelState.js';

test('태그 값을 분리하고 중복을 제거한다', () => {
    assert.deepEqual(splitMetadataValues('Action, Drama', 'Drama;Fantasy'), ['Action', 'Drama', 'Fantasy']);
});

test('제거한 태그는 현재 상세 패널에서 숨긴다', () => {
    assert.deepEqual(visibleDetailTags({ tags: 'A,B', genre: 'C' }, ['B']), ['A', 'C']);
});

test('중복 파일 상세 행을 안전한 형식으로 변환한다', () => {
    assert.deepEqual(duplicateDetailRows({
        duplicate_matches: [{ path: '/Books/a.cbz', ratio: 98.2, name: 'a.cbz' }],
    }), [{ path: '/Books/a.cbz', ratio: 98.2, name: 'a.cbz' }]);
});

test('중복 후보별 경로와 실제 바이트 값은 유지하고 알 수 없는 크기는 보이지 않는다', () => {
    const rows = duplicateDetailRows({ duplicate_matches: [
        { name: '1.zip', path: '/원본/1.zip', size: 0 },
        { name: '1.zip', path: '/수정/1.zip', size: 53201840 },
        { name: '1.zip', path: '/이전/1.zip', size: null },
    ] });
    assert.deepEqual(rows.map(file => [file.path, file.size]), [
        ['/원본/1.zip', 0], ['/수정/1.zip', 53201840], ['/이전/1.zip', undefined],
    ]);
});
