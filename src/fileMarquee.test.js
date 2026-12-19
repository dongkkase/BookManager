import assert from 'node:assert/strict';
import test from 'node:test';
import { collectMarqueePaths, edgeScrollSpeed, intersectTableRows, listGesture } from './fileMarquee.js';
import { createFolderGridLayout } from './folderGridLayout.js';

test('파일 이동·누적 영역·컬렉션·일반 클릭은 누르는 시점에 구분한다', () => {
    const row = { path: '/book', draggable: true, button: 0 };
    assert.equal(listGesture(row), 'area');
    for (const target of [{ ...row, onHandle: true }, { ...row, selected: true }]) {
        assert.equal(listGesture(target), 'file');
        for (const key of ['ctrlKey', 'metaKey', 'shiftKey']) assert.equal(listGesture({ ...target, [key]: true }), 'area');
        assert.equal(listGesture({ ...target, draggable: false }), 'area');
        assert.equal(listGesture({ ...target, onControl: true }), 'ignore');
        assert.equal(listGesture({ ...target, button: 2 }), 'ignore');
    }
});

test('스크롤은 가장자리에 가까울수록 가속하고 영역 밖에서도 속도를 제한한다', () => {
    assert.equal(edgeScrollSpeed(120, 60, 500), 0);
    assert.ok(edgeScrollSpeed(60, 60, 500) < edgeScrollSpeed(90, 60, 500));
    assert.ok(edgeScrollSpeed(500, 60, 500) > edgeScrollSpeed(470, 60, 500));
    assert.equal(edgeScrollSpeed(500, 60, 500), edgeScrollSpeed(3000, 60, 500));
    assert.equal(edgeScrollSpeed(200, 50, 50), 0);
});

test('역방향 표 선택은 상단 고정 헤더와 그룹을 제외하고 기존 선택과 합친다', () => {
    const rows = ['A', 'B', '', 'C', 'D'].map(path => path ? { type: 'file', file: { path } } : { type: 'group' });
    const hit = (rect, accept) => intersectTableRows(rows, 48, 30, 200, rect, accept);
    const result = collectMarqueePaths(hit, { x: 250, y: 212 }, { x: 30, y: 94 }, ['D', 'C']);
    assert.deepEqual(result, { paths: ['D', 'C', 'B'], activePath: 'B' });
    assert.deepEqual(collectMarqueePaths(hit, { x: 235, y: 52 }, { x: 210, y: 216 }, null).paths, []);
});

test('가상 스크롤을 지나 드래그한 범위는 렌더링 유무와 관계없이 확정된다', () => {
    const files = Array.from({ length: 128640 }, (_, i) => ({ path: String(i) }));
    const layout = createFolderGridLayout([{ files }], { columnCount: 3, columnWidth: 110, rowHeight: 280,
        horizontalGap: 16, verticalGap: 20, padding: 12, viewportHeight: 600 });
    const start = { x: 4, y: 10 };
    const end = { x: 136, y: layout.logicalHeight - 50 };
    assert.equal(collectMarqueePaths(layout.intersect, start, end, null).paths.length, 42880);
    const reversed = collectMarqueePaths(layout.intersect, end, start, ['1']);
    assert.equal(reversed.paths.length, 42881);
    assert.equal(reversed.activePath, '0');
    assert.deepEqual(collectMarqueePaths(layout.intersect, start, { x: 130, y: 300 }, ['0']).paths, ['0', '3']);
});
