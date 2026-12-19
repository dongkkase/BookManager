import assert from 'node:assert/strict';
import test from 'node:test';
import { createFolderGridLayout } from './folderGridLayout.js';
import { createFolderCharacterIndexBuilder } from './folderCharacterIndex.js';
import { browseFilter, browseFilterChoices, foldFileGroups, pathAtPosition, toggleBrowseFormat } from './folderBrowseState.js';

test('목록의 형식과 읽기 상태를 조합하며 미독에 폴더를 포함하지 않는다', () => {
    const folder = { isDirectory: true, name: '소설' };
    const unread = { name: '밤.epub' };
    const reading = { name: '낮.cbz', viewerStatus: { hasReadingProgress: true } };
    const completed = { name: '달.epub', viewerStatus: { isCompleted: true, hasReadingProgress: true } };
    const files = [folder, unread, reading, completed];
    const first = toggleBrowseFormat({ status: 'reading' }, 'EPUB');
    const both = toggleBrowseFormat(first, 'CBZ');
    assert.deepEqual(browseFilter(files, first), []);
    assert.deepEqual(browseFilter(files, both), [reading]);
    assert.deepEqual(browseFilter(files, { status: 'unread' }), [unread]);
    assert.deepEqual(browseFilter(files, { ...both, status: 'completed' }), [completed]);
    assert.deepEqual(toggleBrowseFormat(both, 'CBZ'), first);
    assert.equal(browseFilter(files, { formats: [], status: '' }), files);
});

const options = {
    columnCount: 3, columnWidth: 100, rowHeight: 190, padding: 16,
    verticalGap: 14, horizontalGap: 12, viewportHeight: 720,
};
const series = count => Array.from({ length: count }, (_, i) => ({ path: '/' + i }));
test('12만 권의 시작·중간·끝에서 화면 주변만 만들고 최종 행까지 도달한다', () => {
    for (const count of [0, 1, 299, 300, 301, 128640]) {
        const files = series(count);
        for (const columnCount of [1, 3, 9]) {
            const grid = createFolderGridLayout([{ files }], { ...options, columnCount, rowHeight: 440 });
            assert.ok(grid.height <= 8_000_000);
            if (!count) { assert.equal(grid.visible(0).length, 0); continue; }
            for (const i of [0, Math.floor(count / 2), count - 1, 0]) {
                const where = grid.revealBounds(i);
                const rows = grid.visible(Math.round(where.top));
                assert.ok(rows.length < 90);
                assert.equal(rows.find(row => row.fileIndex === i)?.file, files[i]);
                assert.equal(new Set(rows.map(row => row.key)).size, rows.length);
            }
            const row = grid.visible(grid.height - options.viewportHeight).at(-1);
            assert.equal(row.file, files.at(-1));
            assert.ok(row.top + row.height <= Math.max(grid.height, options.viewportHeight));
            assert.ok(row.top >= Math.max(0, grid.height - options.viewportHeight));
        }
    }
});
test('접힌 그룹과 표지 간격을 제외하고 표시 순서대로 드래그·번호 이동 대상을 찾는다', () => {
    const files = series(9);
    const groups = foldFileGroups([
        { name: '소설', files: files.slice(0, 4) },
        { name: '만화', files: files.slice(4, 7) },
        { name: '교양', files: files.slice(7) },
    ], new Set(['만화']));
    const layout = createFolderGridLayout(groups, options);
    const hits = [];
    layout.intersect({ left: 16, right: 106, top: 51, bottom: 800 }, path => hits.push(path));
    assert.deepEqual(hits, ['/0', '/3', '/7']);
    assert.equal(layout.boundsAt(4).file.path, '/7');
    assert.equal(pathAtPosition(groups.flatMap(group => group.files), 6), '/8');
    for (const value of [-5, 0, 10, 1.5, '']) assert.equal(pathAtPosition(files, value), '');
    layout.intersect({ left: 117, right: 126, top: 0, bottom: 800 }, () => assert.fail('gap selected'));
});
test('목록과 레일은 같은 문자 판정을 사용하고 형식·초성은 교집합으로 좁힌다', () => {
    const files = ['꽃.cbz', '까치.epub', '가을.pdf', 'A.txt', 'アニメ.epub', '1.zip', '%'].map(name => ({ name, path: '/' + name }));
    files[1].name = files[1].name.normalize('NFD');
    const index = createFolderCharacterIndexBuilder('ko');
    const choices = browseFilterChoices(files, index);
    assert.deepEqual(choices.initials, index(files));
    assert.deepEqual(choices.formats[0], ['EPUB', 2]);
    for (const entry of choices.initials) {
        assert.equal(browseFilter(files, { initial: entry.label }, index.labelFor).length, entry.count);
    }
    assert.deepEqual(browseFilter(files, { initial: index.labelFor(files[1]), formats: ['EPUB'] }, index.labelFor), [files[1]]);
    assert.equal(browseFilter(files, {}, index.labelFor), files);
});

test('형식 수 집계는 같은 확장자를 합치고 확장자가 없는 파일은 이름으로 판정한다', () => {
    const files = [
        { ext: '.CBZ' }, { ext: 'cbz' }, { ext: '.CBZ' },
        { name: '첫권.cbz' }, { name: '둘째.epub', ext: '' }, { name: '셋째.TXT', ext: '' },
        { name: '자료.cbz', ext: '.CBZ', isDirectory: true }, { name: '숨김' },
    ];
    assert.deepEqual(browseFilterChoices(files, () => []).formats, [['CBZ', 4], ['EPUB', 1], ['TXT', 1]]);
});
