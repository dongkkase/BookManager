import assert from 'node:assert/strict';
import test from 'node:test';
import { checkAllButtonState, createToolbarState } from './toolbarState.js';

test('빈 목록의 초기 집계와 항목 유무를 구분한다', () => {
    assert.deepEqual(createToolbarState([]), {
        totalCount: 0,
        checkedCount: 0,
        hasItems: false,
        allChecked: true,
    });
});

test('전체 체크 버튼은 현재 체크 상태를 표시하고 버튼 문구와 같은 동작을 요청한다', () => {
    for (const [values, pressed, icon, labelKey, targetChecked] of [
        [[], false, 'Square', 'workspace.checkAll', true],
        [[false, false], false, 'Square', 'workspace.checkAll', true],
        [[true, false], 'mixed', 'SquareMinus', 'workspace.checkAll', true],
        [[true, true], true, 'SquareCheck', 'workspace.uncheckAll', false],
    ]) {
        const state = createToolbarState(values.map(checked => ({ checked })));
        assert.deepEqual(checkAllButtonState(state), { pressed, icon, labelKey, targetChecked });
    }
});

test('체크된 항목 수와 전체 선택 상태를 계산한다', () => {
    assert.deepEqual(
        createToolbarState([{ checked: true }, { checked: false }, { checked: true }]),
        {
            totalCount: 3,
            checkedCount: 2,
            hasItems: true,
            allChecked: false,
        },
    );
});

test('메타데이터의 undefined 체크 상태를 선택 상태로 처리할 수 있다', () => {
    const state = createToolbarState(
        [{}, { checked: true }, { checked: false }],
        item => item.checked !== false,
    );
    assert.equal(state.checkedCount, 2);
    assert.equal(state.allChecked, false);
});
