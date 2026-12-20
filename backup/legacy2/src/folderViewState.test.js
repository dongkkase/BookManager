import assert from 'node:assert/strict';
import test from 'node:test';
import {
    buildVirtualGridLayout,
    buildVirtualTableRows,
    groupFolderFiles,
    createFolderGroupingCache,
    normalizeViewMode,
    normalizeViewScales,
    shouldVirtualizeFolderItems,
    sortFolderFiles,
    visibleVirtualRows,
} from './folderViewState.js';

test('표지와 읽기 상태만 바뀌면 기존 정렬을 유지하면서 새 항목 객체를 표시한다', () => {
    const group = createFolderGroupingCache();
    const files = [
        { path: '/10.cbz', name: '10.cbz', series: 'B' },
        { path: '/2.cbz', name: '2.cbz', series: 'A' },
        { path: '/1.cbz', name: '1.cbz', series: 'A' },
    ];
    const initial = group(files, 'series');
    assert.equal(group([...files], 'series'), initial);
    const updated = files.map((file, index) => index === 1 ? { ...file, cover: 'new.jpg', viewerStatus: { percent: 20 } } : file);
    const result = group(updated, 'series');
    assert.deepEqual(result, groupFolderFiles(updated, 'series'));
    assert.equal(result[0].files[1], updated[1]);
    assert.equal(result[1].files[0], files[0]);
    assert.equal(initial[0].files[1].cover, undefined);
});

test('정렬·그룹 필드와 범위가 바뀌면 캐시된 순서를 다시 계산한다', () => {
    const group = createFolderGroupingCache();
    const files = [
        { path: '/dir', name: '폴더', isDirectory: true },
        { path: '/10.cbz', name: '10.cbz', size: 10, author: 'A', series: 'B' },
        { path: '/2.cbz', name: '2.cbz', size: 20, writer: 'A', series: 'A' },
    ];
    for (const [rows, key, sort, order, options] of [
        [files, 'author_series', 'size', 'asc', {}],
        [files.map(file => file.size === 10 ? { ...file, size: 30 } : file), 'author_series', 'size', 'asc', {}],
        [files.map(file => file.writer ? { ...file, writer: 'B' } : file), 'author_series', 'size', 'asc', {}],
        [files, 'author_series', 'size', 'desc', {}],
        [files, 'series', 'name', 'asc', { fallbackGroupName: '없음' }],
        [[...files].reverse(), 'none', 'name', 'asc', {}],
        [files.slice(1), 'none', 'name', 'asc', {}],
    ]) {
        assert.deepEqual(group(rows, key, sort, order, options), groupFolderFiles(rows, key, sort, order, options));
    }
});

test('혼합 목록은 폴더를 먼저 표시하고 정렬 값이 없으면 폴더 이름을 자연정렬한다', () => {
    const files = [
        { name: '3.cbz', size: 30 },
        { name: '폴더 10', isDirectory: true },
        { name: '1.cbz', size: 10 },
        { name: '폴더 2', isDirectory: true },
        { name: '2.cbz', size: 20 },
    ];

    assert.deepEqual(sortFolderFiles(files, 'size', 'asc').map(file => file.name), [
        '폴더 2', '폴더 10', '1.cbz', '2.cbz', '3.cbz',
    ]);
    assert.deepEqual(sortFolderFiles(files, 'size', 'desc').map(file => file.name), [
        '폴더 10', '폴더 2', '3.cbz', '2.cbz', '1.cbz',
    ]);
    assert.equal(files[0].name, '3.cbz');
});

for (const key of ['created', 'modified', 'size']) {
    for (const order of ['asc', 'desc']) {
        test(`폴더와 파일은 각각 ${key} ${order} 기준으로 정렬한다`, () => {
            const rows = [3, 1, 2].map((value, index) => ({
                name: `Folder ${index + 1}`,
                path: `/folder-${index}`,
                isDirectory: true,
                [key]: key === 'size' ? value * 1024 : `2026-12-01T00:0${value}:00.000Z`,
            }));
            const files = rows.map(row => ({ ...row, isDirectory: false, name: `${row.name}.cbz` }));
            const expected = order === 'asc' ? [rows[1], rows[2], rows[0]] : [rows[0], rows[2], rows[1]];
            assert.deepEqual(sortFolderFiles([...files, ...rows], key, order), [
                ...expected,
                ...expected.map(row => files.find(file => file.path === row.path)),
            ]);
            assert.deepEqual(groupFolderFiles(rows, 'series', key, order)[0].files, expected);
        });
    }

    test(`폴더 ${key}가 갱신되면 캐시된 순서를 다시 계산한다`, () => {
        const group = createFolderGroupingCache();
        const values = key === 'size' ? [10, 20, 30] : [1, 2, 3].map(day => `2026-12-0${day}T00:00:00.000Z`);
        const rows = [
            { path: '/a', name: 'A', isDirectory: true, [key]: values[0] },
            { path: '/b', name: 'B', isDirectory: true, [key]: values[1] },
        ];
        group(rows, 'none', key);
        const updated = [{ ...rows[0], [key]: values[2] }, rows[1]];
        assert.deepEqual(group(updated, 'none', key)[0].files.map(row => row.name), ['B', 'A']);
        const coverUpdated = updated.map(row => ({ ...row, cover: 'new.jpg' }));
        assert.deepEqual(group(coverUpdated, 'none', key)[0].files, [coverUpdated[1], coverUpdated[0]]);
    });
}

test('폴더 날짜는 시간대와 숫자 보조 값을 반영하고 알 수 없는 값은 마지막에 둔다', () => {
    for (const [key, fallback] of [['created', 'ctime'], ['modified', 'mtime']]) {
        const rows = [
            { name: 'Folder 10', isDirectory: true, [key]: '2026-12-01T09:00:00+09:00' },
            { name: 'Folder 2', isDirectory: true, [fallback]: Date.parse('2026-12-01T00:00:00Z') },
            { name: 'Early', isDirectory: true, [key]: '2026-11-30T23:59:00Z' },
            { name: 'Unknown', isDirectory: true, [key]: '', [fallback]: 0 },
        ];
        assert.deepEqual(sortFolderFiles(rows, key).map(row => row.name), ['Early', 'Folder 2', 'Folder 10', 'Unknown']);
        assert.deepEqual(sortFolderFiles(rows, key, 'desc').map(row => row.name), ['Folder 10', 'Folder 2', 'Early', 'Unknown']);
        const group = createFolderGroupingCache();
        group(rows, 'none', key);
        const updated = rows.map(row => row.name === 'Folder 2' ? { ...row, [fallback]: Date.parse('2026-12-02T00:00:00Z') } : row);
        assert.deepEqual(group(updated, 'none', key)[0].files.map(row => row.name), ['Early', 'Folder 10', 'Folder 2', 'Unknown']);
    }
});

test('폴더 용량의 빈 값과 0을 구분하고 이름 변경 시 동일 값의 순서를 갱신한다', () => {
    const rows = [
        { path: '/unknown', name: 'Unknown', isDirectory: true, size: null },
        { path: '/empty', name: 'Empty', isDirectory: true, size: 0 },
        { path: '/full', name: 'Full', isDirectory: true, size: 10 },
    ];
    assert.deepEqual(sortFolderFiles(rows, 'size').map(row => row.name), ['Empty', 'Full', 'Unknown']);
    assert.deepEqual(sortFolderFiles(rows, 'size', 'desc').map(row => row.name), ['Full', 'Empty', 'Unknown']);
    const group = createFolderGroupingCache();
    const tied = rows.slice(1).map(row => ({ ...row, size: 0 }));
    group(tied, 'none', 'size');
    assert.deepEqual(group([{ ...tied[0], name: 'Renamed' }, tied[1]], 'none', 'size')[0].files.map(row => row.name), ['Full', 'Renamed']);
    assert.deepEqual(sortFolderFiles(rows, 'author').map(row => row.name), ['Empty', 'Full', 'Unknown']);
});

test('파일 그룹 앞에 폴더를 헤더 없이 표시하고 모든 보기의 항목 순서를 유지한다', () => {
    const groups = groupFolderFiles([
        { name: '폴더 10', path: '/폴더 10', isDirectory: true, series: 'B' },
        { name: '2.cbz', path: '/2.cbz', series: 'A' },
        { name: '폴더 2', path: '/폴더 2', isDirectory: true },
        { name: '1.cbz', path: '/1.cbz' },
    ], 'series', 'name', 'asc', { fallbackGroupName: '분류 없음' });

    assert.deepEqual(groups.map(group => group.name), ['', '분류 없음', 'A']);
    assert.deepEqual(groups[0].files.map(file => file.name), ['폴더 2', '폴더 10']);
    assert.deepEqual(groups[1].files.map(file => file.name), ['1.cbz']);
    const tableRows = buildVirtualTableRows(groups);
    const gridRows = buildVirtualGridLayout(groups, { columnCount: 2 }).rows;
    for (const rows of [tableRows, gridRows]) {
        assert.deepEqual(rows.map(row => row.type), ['file', 'file', 'group', 'file', 'group', 'file']);
        assert.deepEqual(rows.filter(row => row.type === 'file').map(row => [row.file.name, row.fileIndex]), [
            ['폴더 2', 0], ['폴더 10', 1], ['1.cbz', 2], ['2.cbz', 3],
        ]);
    }
});

test('폴더만 있는 목록은 파일 그룹을 만들지 않고 그룹 해제 시에도 폴더 순서를 유지한다', () => {
    const directories = [
        { name: '폴더 10', isDirectory: true },
        { name: '폴더 2', isDirectory: true },
    ];
    const expected = [{ name: '', files: [directories[1], directories[0]] }];

    assert.deepEqual(groupFolderFiles(directories, 'author_series'), expected);
    assert.deepEqual(groupFolderFiles(directories, 'none'), expected);
});

test('모든 보기 모드는 동일한 정렬과 그룹 순서를 사용한다', () => {
    const groups = groupFolderFiles([
        { name: '10.cbz', series: 'B' },
        { name: '2.cbz', series: 'A' },
        { name: '1.cbz', series: 'A' },
    ], 'series', 'name', 'asc');
    assert.deepEqual(groups.map(group => group.name), ['A', 'B']);
    assert.deepEqual(groups[0].files.map(file => file.name), ['1.cbz', '2.cbz']);
});

test('작가와 시리즈를 조합해 그룹화한다', () => {
    const groups = groupFolderFiles([
        { name: '1.cbz', author: '작가 A', series: '시리즈 1' },
        { name: '2.cbz', writer: '작가 A', series: '시리즈 1' },
        { name: '3.cbz', creators: ['작가 B'], series: '시리즈 1' },
        { name: '4.cbz', series: '시리즈 2' },
    ], 'author_series', 'name', 'asc', { fallbackGroupName: '분류 없음' });

    assert.deepEqual(groups.map(group => group.name), [
        '분류 없음 / 시리즈 2',
        '작가 A / 시리즈 1',
        '작가 B / 시리즈 1',
    ]);
    assert.deepEqual(groups[1].files.map(file => file.name), ['1.cbz', '2.cbz']);
});

test('보기 모드와 보기별 크기를 안전한 값으로 복원한다', () => {
    assert.equal(normalizeViewMode(), 'thumbnail');
    assert.equal(normalizeViewMode('invalid'), 'thumbnail');
    for (const mode of ['table', 'tile', 'thumbnail']) {
        assert.equal(normalizeViewMode(mode), mode);
    }
    assert.deepEqual(normalizeViewScales(), { table: 75, tile: 75, thumbnail: 75 });
    assert.deepEqual(normalizeViewScales({ thumbnail: 50 }), { table: 75, tile: 75, thumbnail: 50 });
    assert.deepEqual(normalizeViewScales({ table: 5, tile: 120, thumbnail: 70 }), {
        table: 10,
        tile: 120,
        thumbnail: 70,
    });
    assert.deepEqual(normalizeViewScales({ table: 5, tile: 170, thumbnail: 170 }), {
        table: 10,
        tile: 150,
        thumbnail: 150,
    });
});

test('대량 그룹 목록은 그룹 헤더를 포함해 가상화 행으로 변환한다', () => {
    const groupA = Array.from({ length: 1001 }, (_, index) => ({ path: `/a/${index}.cbz` }));
    const groups = [
        { name: 'A', files: groupA },
        { name: 'B', files: [{ path: '/b/1.cbz' }] },
    ];

    assert.equal(shouldVirtualizeFolderItems(groups), true);

    const tableRows = buildVirtualTableRows(groups);
    assert.equal(tableRows[0].type, 'group');
    assert.equal(tableRows[1].type, 'file');
    assert.equal(tableRows[1].fileIndex, 0);
    assert.equal(tableRows[1002].type, 'group');
});

test('가상 그리드 레이아웃은 그룹 헤더와 파일 좌표를 유지한다', () => {
    const layout = buildVirtualGridLayout([{
        name: 'A',
        files: [
            { path: '/a/1.cbz' },
            { path: '/a/2.cbz' },
            { path: '/a/3.cbz' },
        ],
    }], {
        columnCount: 2,
        rowHeight: 100,
        columnWidth: 50,
        horizontalGap: 10,
        padding: 5,
        headerHeight: 20,
        itemWidth: 50,
    });

    assert.equal(layout.rows[0].type, 'group');
    assert.deepEqual(
        layout.rows.slice(1).map(row => [row.file.path, row.left, row.top]),
        [
            ['/a/1.cbz', 5, 25],
            ['/a/2.cbz', 65, 25],
            ['/a/3.cbz', 5, 125],
        ],
    );
    assert.deepEqual(
        visibleVirtualRows(layout.rows, 0, 30, 0).map(row => row.type),
        ['group', 'file', 'file'],
    );
});

test('가상 그리드 표시 행은 화면 밖 행을 건너뛰고 같은 행의 셀을 유지한다', () => {
    const layout = buildVirtualGridLayout([{
        name: '',
        files: Array.from({ length: 12 }, (_, index) => ({ path: `/a/${index}.cbz` })),
    }], {
        columnCount: 3,
        rowHeight: 100,
        columnWidth: 50,
        horizontalGap: 10,
        padding: 0,
        itemWidth: 50,
    });

    assert.deepEqual(
        visibleVirtualRows(layout.rows, 150, 80, 0).map(row => row.file.path),
        [
            '/a/3.cbz',
            '/a/4.cbz',
            '/a/5.cbz',
            '/a/6.cbz',
            '/a/7.cbz',
            '/a/8.cbz',
        ],
    );
});
