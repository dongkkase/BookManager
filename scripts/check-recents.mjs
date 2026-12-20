// Run only against the two-book legacy2 catalog created by check-interop.
import assert from 'node:assert/strict';
import { readFileSync, writeFileSync } from 'node:fs';
import { basename, dirname, join } from 'node:path';
import { addSearchHistory } from '../backup/legacy2/src/folderSearchHistory.js';
import { addGotoPathHistory } from '../backup/legacy2/src/folderPathHistory.js';

export async function checkRecents({ source, folder, step }) {
    assert.ok(basename(dirname(source)).startsWith('bm-interop-') && basename(source) === 'catalog');
    const file = join(source, 'config.json');
    const read = () => JSON.parse(readFileSync(file, 'utf8'));
    const save = patch => writeFileSync(file, JSON.stringify({ ...read(), ...patch }));
    const initial = read();
    await step('organize-recents-burst');
    const expected = ['  나무  ', '도서', '다시', '나무'].reduce(addSearchHistory, []);
    assert.deepEqual(read().folder_search_history, expected);
    await step('organize-address');
    assert.deepEqual(read().folder_goto_history, [folder]);
    save({ folder_search_history: addSearchHistory(expected, '외부') });
    await step('organize-recents-remove');
    assert.deepEqual(read().folder_search_history, ['외부', '나무', '도서']);
    const other = join(folder, 'books');
    save({
        folder_goto_history: addGotoPathHistory([folder], other, process.platform),
        folder_search_history: addSearchHistory(read().folder_search_history, '보존'),
    });
    await step('organize-recents-clear');
    assert.deepEqual(read().folder_search_history, ['보존']);
    assert.deepEqual(read().folder_goto_history, [other]);
    save({
        folder_goto_history: [folder],
        folder_search_history: addSearchHistory(read().folder_search_history, '갱신'),
    });
    await step('organize-sync');
    await step('organize-recents-loaded');
    await step('organize-recents-empty');
    assert.deepEqual(read(), { ...initial, folder_goto_history: [], folder_search_history: [] });
    console.log('최근 기록 · 빠른 연속 검색, 외부 추가와 삭제, 이동 경로, 양쪽 갱신을 확인했습니다.');
}
