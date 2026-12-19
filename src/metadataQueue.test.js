import test from 'node:test';
import assert from 'node:assert/strict';
import { normalizeMetadataFilePath } from './audiobookCoverPolicy.js';
import { metadataDraftChanged, metadataQueueAddition, savedMetadataTargets, retainMetadataDrafts } from './metadataQueue.js';

test('작업 목록은 전체 경로를 비교하고 운영체제에서 구별하는 파일은 따로 유지한다', () => {
    const first = { id: 'first', filepath: '/A/도서.cbz' };
    const alias = { id: 'alias', filepath: first.filepath.normalize('NFD') };
    const other = { id: 'other', filepath: '/B/도서.cbz' };
    const incoming = [alias, first, other, other];
    assert.deepEqual(metadataQueueAddition([first], incoming, 'darwin'), { additions: [other], firstId: first.id });
    assert.deepEqual(metadataQueueAddition([first], incoming, 'Linux'), { additions: [alias, other], firstId: alias.id });
    const win = { id: 'win', filepath: 'C:\\A\\도서.cbz' };
    const winAlias = { id: 'win-alias', filepath: 'c:/a/도서.CBZ' };
    assert.deepEqual(metadataQueueAddition([], [win, winAlias], 'Win32'), { additions: [win], firstId: win.id });
});

test('편집 상태는 파일에 반영될 필드와 대기 중인 표지만 비교한다', () => {
    const first = { originalMetadata: {}, savedMetadata: { LanguageISO: 'ko', Count: 0 } };
    const row = { ...first, metadata: { Count: '0', LanguageISO: 'ko', Tags: '' }, checked: false, coverDataUrl: 'loaded' };
    assert.equal(metadataDraftChanged(row), false);
    assert.equal(metadataDraftChanged({ ...row, metadata: { LanguageISO: 'ko' } }), true);
    assert.equal(metadataDraftChanged({ ...row, metadata: { ...row.metadata, Writer: 'J' } }), true);
    for (const key of ['txtCoverChange', 'epubCoverChange', 'audioCoverChange']) {
        assert.equal(metadataDraftChanged({ ...row, [key]: { type: 'reset' } }), true);
    }
});

test('부분 성공과 중단 시 경로가 일치한 행만 저장 완료 처리한다', () => {
    const items = [{ filepath: 'C:/도서/별.epub'.normalize('NFD') }, { filepath: 'C:/미확인/별.epub' }];
    const committed = stats => savedMetadataTargets(items, stats, normalizeMetadataFilePath);
    assert.deepEqual(committed({ success: ['별.epub'], successPaths: ['c:\\도서\\별.epub'], error: ['별.epub'] }), items.slice(0, 1));
    assert.deepEqual(committed({ success: ['별.epub'], skip: ['별.epub'] }), []);
    assert.deepEqual(committed({ success: ['별.epub', '별.epub'] }), items);
    const drafts = { one: { Title: 'Keep' }, two: { Title: 'Drop' } };
    assert.deepEqual(retainMetadataDrafts(drafts, ['two']), { one: drafts.one });
    assert.equal(drafts.two.Title, 'Drop');
});
