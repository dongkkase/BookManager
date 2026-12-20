import assert from 'node:assert/strict';
import test from 'node:test';
import {
    mergeFilesPreservingCover,
    mergeFolderFileCacheUpdate,
    mergeFolderFileCacheUpdates,
    mergeFolderFilePreservingCover,
    mergeFolderScanResults,
    appendUniqueFolderFiles,
} from './hooks/useFolderScan.js';

const directory = {
    path: '/books/Series',
    name: 'Series',
    title: 'Series',
    isDirectory: true,
    is_folder: true,
    size: 0,
    mtime: 2000,
    cover: 'file:///cache/first.jpg',
    thumb_path: '/cache/first.jpg',
    cover_file_path: '/books/Series/1.cbz',
    cover_file_mtime: 1000,
    cover_file_size: 300,
};

test('동일한 메타데이터 배치는 전체 목록과 항목 참조를 유지한다', () => {
    const file = { path: '/books/1.cbz', title: 'Book', compare_nums: [1], full_meta: { author: 'Author' }, cover: 'cached', thumb_path: 'cached' };
    const files = [directory, file];
    const updates = new Map([
        [directory.path, { ...directory }],
        [file.path, { ...file, compare_nums: [1], full_meta: { author: 'Author' } }],
    ]);
    assert.equal(mergeFolderFileCacheUpdates(files, updates), files);
    assert.equal(mergeFolderFileCacheUpdates(files, updates, { preserveCover: true }), files);
    assert.equal(mergeFolderFileCacheUpdates(files, new Map([['/other.cbz', { path: '/other.cbz' }]])), files);
});

test('메타데이터 배치는 바뀐 항목만 교체하고 오래된 결과와 중복검사 값은 유지한다', () => {
    const first = { path: '/books/1.cbz', title: 'First', mtime: 2000, cover: 'cached', thumb_path: 'cached', dup_count: 2 };
    const second = { path: '/books/2.cbz', title: 'Second', mtime: 2000, cover: 'second', thumb_path: 'second' };
    const files = [directory, first, second];
    const updates = new Map([
        [first.path, { ...first, title: 'Updated', cover: '', thumb_path: '', dup_count: 0 }],
        [second.path, { ...second, title: 'Stale', mtime: 1000 }],
    ]);
    const result = mergeFolderFileCacheUpdates(files, updates, { preserveCover: true });
    assert.notEqual(result, files);
    assert.equal(result[0], directory);
    assert.deepEqual(result[1], { ...first, title: 'Updated' });
    assert.equal(result[2], second);
    assert.equal(files[1], first);
    assert.equal(mergeFolderFileCacheUpdates(result, updates, { preserveCover: true }), result);
});

test('일반 폴더 스캔은 먼저 조회된 표지와 원본 파일 정보를 함께 유지한다', () => {
    const merged = mergeFolderFilePreservingCover(directory, {
        path: directory.path,
        isDirectory: true,
        is_folder: true,
        mtime: 2000,
        cover: '',
        thumb_path: '',
        cache_source: 'directory',
    });

    assert.deepEqual(merged, { ...directory, cache_source: 'directory' });
    assert.equal(merged.title, 'Series');
    assert.equal(merged.size, 0);
});

test('스캔 완료와 반복 배치는 같은 경로만 합치고 다른 위치의 같은 이름은 유지한다', () => {
    const scannedDirectory = { path: directory.path, name: directory.name, isDirectory: true, mtime: directory.mtime, cover: '', thumb_path: '' };
    const anotherDirectory = { ...scannedDirectory, path: '/other/Series' };
    const file = { path: '/books/Book.cbz', isDirectory: false };
    const incoming = [scannedDirectory, scannedDirectory, anotherDirectory, file, file];

    for (const force of [false, true]) {
        const result = mergeFolderScanResults(incoming, [directory], { force });
        assert.deepEqual(result.map(row => row.path), [directory.path, anotherDirectory.path, file.path]);
        assert.equal(result[0].cover, force ? '' : directory.cover);
        assert.equal(result[2], file);
    }
    const current = [directory, directory];
    assert.deepEqual(appendUniqueFolderFiles(current, incoming), [directory, anotherDirectory, file]);
    assert.deepEqual(appendUniqueFolderFiles(current, []), [directory]);
});

test('빠른 목록의 알 수 없는 수정 시각은 폴더 표지의 유효성 정보를 지우지 않는다', () => {
    const merged = mergeFolderFilePreservingCover(directory, {
        path: directory.path,
        isDirectory: true,
        mtime: 0,
        cover: '',
        thumb_path: '',
    });

    assert.equal(merged.mtime, 2000);
    assert.equal(merged.cover, directory.cover);
    assert.equal(merged.cover_file_path, directory.cover_file_path);
});

test('폴더 내용이 바뀌면 이전 표지와 원본 파일 정보를 해제한다', () => {
    const merged = mergeFolderFilePreservingCover(directory, {
        path: directory.path,
        isDirectory: true,
        mtime: 3000,
        cover: '',
        thumb_path: '',
    });

    assert.equal(merged.mtime, 3000);
    assert.equal(merged.cover, '');
    assert.equal(merged.thumb_path, '');
    assert.equal(merged.cover_file_path, '');
    assert.equal(merged.cover_file_mtime, 0);
    assert.equal(merged.cover_file_size, 0);
});

test('새 폴더 표지는 새 원본 파일 정보만 사용한다', () => {
    const merged = mergeFolderFilePreservingCover(directory, {
        path: directory.path,
        isDirectory: true,
        mtime: 3000,
        cover: 'file:///cache/second.jpg',
        thumb_path: '/cache/second.jpg',
        cover_file_path: '/books/Series/2.cbz',
        cover_file_mtime: 2500,
        cover_file_size: 500,
    });

    assert.equal(merged.cover, 'file:///cache/second.jpg');
    assert.equal(merged.thumb_path, '/cache/second.jpg');
    assert.equal(merged.cover_file_path, '/books/Series/2.cbz');
    assert.equal(merged.cover_file_mtime, 2500);
    assert.equal(merged.cover_file_size, 500);
    assert.equal(merged.isDirectory, true);
    assert.equal(merged.name, 'Series');
});

test('표지가 없다는 폴더 조회 결과는 이전 표지를 다시 사용하지 않는다', () => {
    const merged = mergeFolderFilePreservingCover(directory, {
        path: directory.path,
        isDirectory: true,
        mtime: 2000,
        cover: '',
        thumb_path: '',
        cover_file_path: '',
        cover_file_mtime: 0,
        cover_file_size: 0,
    });

    assert.equal(merged.cover, '');
    assert.equal(merged.thumb_path, '');
    assert.equal(merged.cover_file_path, '');
    assert.equal(merged.cover_file_mtime, 0);
    assert.equal(merged.cover_file_size, 0);
});

test('이전 수정 시각의 폴더 조회 결과는 최신 표지를 덮지 않는다', () => {
    assert.equal(mergeFolderFilePreservingCover(directory, {
        ...directory,
        mtime: 1000,
        cover: '',
        thumb_path: '',
        cover_file_path: '',
    }), directory);
});

test('같은 경로의 폴더가 파일로 바뀌면 폴더 정보와 표지를 전달하지 않는다', () => {
    const replacement = { path: directory.path, is_folder: false, mtime: 1000, cover: '' };
    assert.equal(mergeFolderFilePreservingCover(directory, replacement), replacement);
});

test('일반 파일의 메타데이터 갱신은 기존 표지 유지 동작을 보존한다', () => {
    const current = { path: '/books/1.cbz', mtime: 1000, cover: 'first', thumb_path: '/cache/first.jpg' };
    assert.deepEqual(mergeFolderFilePreservingCover(current, {
        path: current.path,
        mtime: 2000,
        cover: '',
        thumb_path: '',
        title: 'New title',
    }), { ...current, mtime: 2000, title: 'New title' });
});

test('표지 조회의 캐시 갱신은 뒤늦게 도착한 오래된 폴더 결과를 무시한다', () => {
    assert.equal(mergeFolderFileCacheUpdate(directory, {
        ...directory,
        mtime: 1000,
        cover: 'file:///cache/old.jpg',
        thumb_path: '/cache/old.jpg',
        cover_file_path: '/books/Series/old.cbz',
    }), directory);
    assert.equal(mergeFolderFileCacheUpdate(directory, undefined), directory);
});

test('표지 조회의 캐시 갱신은 최신 폴더 표지가 없으면 기존 표지를 해제한다', () => {
    const updated = {
        ...directory,
        mtime: 3000,
        cover: '',
        thumb_path: '',
        cover_file_path: '',
        cover_file_mtime: 0,
        cover_file_size: 0,
    };
    assert.deepEqual(mergeFolderFileCacheUpdate(directory, updated), updated);
});

test('일반 파일의 직접 캐시 갱신은 수정 시각과 빈 표지를 그대로 반영한다', () => {
    const current = { path: '/books/1.cbz', mtime: 2000, cover: 'first', thumb_path: '/cache/first.jpg' };
    const updated = { path: current.path, mtime: 1000, cover: '', thumb_path: '', title: 'Updated title' };
    assert.deepEqual(mergeFolderFileCacheUpdate(current, updated), updated);
});

test('일반 재스캔 완료는 폴더 표지를 유지하며 파일 데이터와 목록을 새 결과로 교체한다', () => {
    const currentFile = { path: '/books/1.cbz', mtime: 1000, cover: 'first', title: 'Old title' };
    const scannedFile = { path: currentFile.path, mtime: 2000, cover: '', title: 'New title' };
    const scannedDirectory = {
        path: directory.path,
        isDirectory: true,
        mtime: directory.mtime,
        cover: '',
        thumb_path: '',
    };
    const deletedDirectory = { ...directory, path: '/books/Deleted' };
    const result = mergeFolderScanResults(
        [scannedFile, scannedDirectory],
        [directory, deletedDirectory, currentFile],
        { force: false },
    );

    assert.equal(result.length, 2);
    assert.equal(result[0], scannedFile);
    assert.deepEqual(result[1], directory);
});

test('강제 재스캔 완료는 폴더의 이전 표지를 다시 사용하지 않는다', () => {
    const incoming = [{
        path: directory.path,
        isDirectory: true,
        mtime: directory.mtime,
        cover: '',
        thumb_path: '',
    }];
    const result = mergeFolderScanResults(incoming, [directory], { force: true });

    assert.equal(result, incoming);
    assert.equal(result[0].cover, '');
    assert.equal(result[0].cover_file_path, undefined);
});

test('일반 재스캔에서도 수정된 폴더의 이전 표지는 해제한다', () => {
    const result = mergeFolderScanResults([{
        path: directory.path,
        isDirectory: true,
        mtime: 3000,
        cover: '',
        thumb_path: '',
    }], [directory]);

    assert.equal(result[0].mtime, 3000);
    assert.equal(result[0].cover, '');
    assert.equal(result[0].cover_file_path, '');
    assert.equal(result[0].cover_file_mtime, 0);
    assert.equal(result[0].cover_file_size, 0);
});

test('뒤쪽 폴더 표지는 일반 스캔에서 유지하고 폴더 변경과 새 미리보기에서 갱신한다', () => {
    const cached = { ...directory, folder_covers: [{ cover: 'second.jpg', cover_file_path: '/books/Series/2.cbz' }] };
    const scanned = { path: directory.path, isDirectory: true, mtime: directory.mtime, cover: '', thumb_path: '' };
    assert.deepEqual(mergeFolderFilePreservingCover(cached, scanned).folder_covers, cached.folder_covers);
    assert.deepEqual(mergeFolderFilePreservingCover(cached, { ...scanned, mtime: 3000 }).folder_covers, []);
    assert.deepEqual(mergeFolderFilePreservingCover(cached, { ...scanned, cover_file_path: '', folder_covers: [] }).folder_covers, []);
});

test('두 번째 스캔이 순서와 값을 보존하면 목록도 유지하고 변경한 행만 교체한다', () => {
    const files = Array.from({ length: 5000 }, (_, i) => Object.freeze({
        path: '/folder/' + i, title: '책 ' + i, cover: 'first', thumb_path: '', mtime: 123,
    }));
    Object.freeze(files);
    const incoming = files.map(({ path, title, mtime }) => ({ path, title, mtime, cover: '' }));
    assert.equal(mergeFilesPreservingCover(incoming, files), files);
    incoming[3].title = '새 제목';
    incoming[9].mtime = 120;
    incoming[9].title = '이전 제목';
    incoming[10].writer = undefined;
    const changed = mergeFilesPreservingCover(incoming, files);
    assert.notEqual(changed, files);
    assert.equal(changed[4], files[4]);
    assert.equal(changed[9], files[9]);
    assert.equal(changed[3].title, '새 제목');
    assert.equal(changed[3].cover, 'first');
    assert.equal(Object.hasOwn(changed[10], 'writer'), true);
    const newFile = { path: '/new' };
    const moved = mergeFilesPreservingCover([incoming[3], incoming[3], newFile, incoming[1]], files);
    assert.deepEqual(moved, [changed[3], newFile, files[1]]);
    assert.equal(moved[2], files[1]);
    assert.equal(files[3].title, '책 3');
});
