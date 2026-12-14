import test from 'node:test';
import assert from 'node:assert/strict';
import { changeRows, checkRows, defaultOptions, editRow, groupRows, previewRows, scanOptions } from './features/fileTools/filenameOptimizer/state.js';

function candidate(directory, name, newName, props = {}) {
    return { directory, name, newName, path: directory + '/' + name, ...props };
}

test('기본값은 모든 확장자를 검사하며 빈 사용자 지정 목록은 전체 검사로 확장되지 않는다', () => {
    assert.deepEqual(scanOptions(defaultOptions), {
        nfc: true, jamo: true, recursive: true, includeHidden: false, includeBackup: false, extensions: [],
    });
    const custom = value => scanOptions({ ...defaultOptions, scope: 'custom', custom: value });
    assert.equal(custom(''), null);
    assert.equal(custom('*'), null);
    assert.equal(custom('zip, ../path'), null);
    assert.deepEqual(custom('.zip, txt; *.cbz').extensions, ['.zip', '.txt', '.cbz']);
    const books = scanOptions({ ...defaultOptions, scope: 'books' }).extensions;
    assert.ok(books.includes('.cbz') && books.includes('.m4b') && !books.includes('.exe'));
});

test('같은 폴더의 중복 제안은 양쪽을 막고 다른 폴더, 확인 필요, 직접 수정은 따로 처리한다', () => {
    const rows = previewRows([
        candidate('/A', 'ㅎㅏㄴㄱㅡㄹ.TXT', '한글.TXT'),
        candidate('/A', '한ㄱㅡㄹ.txt', '한글.txt'),
        candidate('/B', 'ㅎㅏㄴㄱㅡㄹ.txt', '한글.txt'),
        candidate('/B', 'ㄴㅏ.txt', '나.txt', { review: true }),
    ]);
    assert.deepEqual(rows.map(row => row.checked), [false, false, true, false]);
    assert.deepEqual(rows.map(row => row.conflict), [true, true, false, false]);
    assert.equal(groupRows(rows).length, 2);
    const edited = editRow(rows[0], '한글2.TXT');
    assert.equal(edited.code, 'checking');
    const changed = checkRows([edited, ...rows.slice(1)]);
    assert.equal(changed[0], edited);
    assert.equal(changed[1].conflict, false);
    assert.equal(editRow(rows[0], '../한글.TXT').code, 'INVALID');
    assert.equal(editRow(rows[0], '소설.exe').code, 'INVALID');
    assert.equal(editRow(rows[0], rows[0].name).code, 'UNCHANGED');
});

test('추가 검사 후 직접 고친 이름과 선택 해제 상태를 유지하고 제외한 행을 추적한다', () => {
    const files = [
        candidate('/A', 'ㅎㅏㄴㄱㅡㄹ.txt', '한글.txt'),
        candidate('/A', 'ㅎㅏㄴㄱㅡㄹ2.txt', '한글2.txt'),
        candidate('/B', 'ㅎㅏㄴㄱㅡㄹ.txt', '한글.txt'),
    ];
    const list = changeRows({ rows: previewRows(files) }, rows => rows.slice(0, 2));
    assert.deepEqual([...list.excluded], [files[2].path]);
    const previous = [{ ...list.rows[0], newName: '직접 수정.txt' }, { ...list.rows[1], checked: false }];
    const added = candidate('/C', 'ㅎㅏㄴㄱㅡㄹ.txt', '한글.txt');
    const next = previewRows([...files, added].filter(row => !list.excluded.has(row.path)), previous);
    assert.equal(next[0].newName, '직접 수정.txt');
    assert.deepEqual(next.map(row => row.checked), [true, false, true]);
});
