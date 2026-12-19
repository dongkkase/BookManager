import assert from 'node:assert/strict';
import test from 'node:test';
import {
    createViewerStatusReader,
    createCachedViewerStatusMapper,
    isViewerStatusStorageKey,
    readViewerFileStatus,
    viewerReadingProgressText,
    viewerBookmarkStatusText,
    viewerReadingStatusText,
} from './viewerStatusState.js';

class MemoryStorage {
    constructor(entries = {}) {
        this.entries = new Map(Object.entries(entries));
    }

    get length() {
        return this.entries.size;
    }

    key(index) {
        return Array.from(this.entries.keys())[index] || null;
    }

    getItem(key) {
        return this.entries.has(key) ? this.entries.get(key) : null;
    }
}

test('뷰어 상태 저장 키를 식별한다', () => {
    assert.equal(isViewerStatusStorageKey('bookmanager-viewer-state:C:/a.cbz'), true);
    assert.equal(isViewerStatusStorageKey('bookmanager-viewer-external-state:C:/a.cbz'), true);
    assert.equal(isViewerStatusStorageKey('bookmanager-viewer-bookmarks:C:/a.cbz'), true);
    assert.equal(isViewerStatusStorageKey('bookmanager-viewer-prefs:comic'), false);
});

test('외부 뷰어의 읽기 위치와 책갈피를 단일 조회와 일괄 조회에 동일하게 반영한다', () => {
    const file = { path: '/Downloads/book.epub' };
    const storage = new MemoryStorage({
        [`bookmanager-viewer-external-state:${file.path}`]: JSON.stringify({ pageIndex: 39, pageCount: 100 }),
        [`bookmanager-viewer-bookmarks:${file.path}`]: JSON.stringify([{ id: 'bookmark' }]),
    });
    const single = readViewerFileStatus(file, storage);
    assert.deepEqual(createViewerStatusReader(storage)(file), single);
    assert.equal(single.hasReadingProgress, true);
    assert.equal(single.percent, 40);
    assert.equal(single.bookmarkCount, 1);
    assert.equal(viewerReadingProgressText(single), '40% · 40 / 100p');
});

test('일반·외부 읽기 위치가 함께 있으면 최신 값을 사용하고 같은 시각에는 일반 위치를 우선한다', () => {
    const file = { path: '/Downloads/book.pdf' };
    const standardKey = `bookmanager-viewer-state:${file.path}`;
    const externalKey = `bookmanager-viewer-external-state:${file.path}`;
    for (const [standardTime, externalTime, expectedPage] of [
        [1000, 2000, 39],
        [2000, 1000, 19],
        [1000, 1000, 19],
        [undefined, undefined, 19],
        ['2026-10-26T10:00:00Z', Date.parse('2026-10-26T11:00:00Z'), 39],
    ]) {
        const entries = [
            [standardKey, JSON.stringify({ pageIndex: 19, pageCount: 100, updatedAt: standardTime })],
            [externalKey, JSON.stringify({ pageIndex: 39, pageCount: 100, updatedAt: externalTime })],
        ];
        for (const ordered of [entries, [...entries].reverse()]) {
            const storage = new MemoryStorage(Object.fromEntries(ordered));
            const single = readViewerFileStatus(file, storage);
            assert.deepEqual(createViewerStatusReader(storage)(file), single);
            assert.equal(single.pageIndex, expectedPage);
        }
    }
});

test('외부 읽기 위치도 기존 DB 최신값과 동일 위치 선택 정책을 따른다', () => {
    const path = '/Downloads/book.epub';
    const local = { pageIndex: 8, pageCount: 100, scrollPercent: 8, updatedAt: 2000 };
    const storage = new MemoryStorage({ [`bookmanager-viewer-external-state:${path}`]: JSON.stringify(local) });
    for (const [readingState, expectedPage, expectedText] of [
        [{ pageIndex: 29, pageCount: 100, updatedAt: 1000 }, 8, '9% · 9 / 100p'],
        [{ pageIndex: 29, pageCount: 100, updatedAt: 3000 }, 29, '30% · 30 / 100p'],
        [{ ...local, updatedAt: 3000, status: 'reading', locator: { kind: 'normalized', normalizedPosition: 0.08 } }, 8, '9% · 9 / 100p'],
    ]) {
        const file = { path, readingState };
        const single = readViewerFileStatus(file, storage);
        assert.deepEqual(createViewerStatusReader(storage)(file), single);
        assert.equal(single.pageIndex, expectedPage);
        assert.equal(viewerReadingProgressText(single), expectedText);
    }
});

test('읽는 중과 완료 상태를 계산한다', () => {
    const storage = new MemoryStorage({
        'bookmanager-viewer-state:C:/first.cbz': JSON.stringify({ pageIndex: 0, scrollPercent: 0 }),
        'bookmanager-viewer-state:C:/book.cbz': JSON.stringify({ pageIndex: 12, scrollPercent: 0 }),
        'bookmanager-viewer-state:C:/done.cbz': JSON.stringify({ pageIndex: 99, pageCount: 100 }),
    });
    const first = readViewerFileStatus({ path: 'C:/first.cbz', page_count: 100 }, storage);
    const reading = readViewerFileStatus({ path: 'C:/book.cbz', page_count: 100 }, storage);
    const completed = readViewerFileStatus({ path: 'C:/done.cbz' }, storage);

    assert.equal(first.hasReadingProgress, true);
    assert.equal(first.isCompleted, false);
    assert.equal(reading.hasReadingProgress, true);
    assert.equal(reading.isCompleted, false);
    assert.equal(viewerReadingProgressText(reading), '13% · 13 / 100p');
    assert.equal(completed.isCompleted, true);
    assert.equal(viewerReadingStatusText(reading, key => ({ viewer_status_reading: '읽는 중' })[key]), '읽는 중');
});

test('상태 리더는 저장소를 한 번 스캔해 책갈피 수를 읽는다', () => {
    const storage = new MemoryStorage({
        'bookmanager-viewer-state:C:/book.pdf': JSON.stringify({ pageIndex: 1 }),
        'bookmanager-viewer-bookmarks:C:/book.pdf': JSON.stringify([{ id: 1 }, { id: 2 }]),
    });
    const reader = createViewerStatusReader(storage);
    const status = reader({ full_path: 'C:/book.pdf', page_count: 10 });

    assert.equal(status.hasBookmarks, true);
    assert.equal(status.bookmarkCount, 2);
    assert.equal(viewerBookmarkStatusText(status, (key, values) => `${values[0]}개`), '2개');
});

test('목록 상태 매퍼는 같은 파일과 읽기 상태를 재사용하고 DB 상태 변경·삭제를 즉시 반영한다', () => {
    const embeddedState = { status: 'reading', pageIndex: 19, pageCount: 100 };
    const file = Object.freeze({ path: '/books/a.cbz', readingState: embeddedState });
    const reader = createViewerStatusReader(new MemoryStorage());
    let reads = 0;
    const mapFile = createCachedViewerStatusMapper(value => { reads += 1; return reader(value); });
    const first = mapFile(file);
    assert.equal(first.viewerStatus.percent, 20);
    assert.equal(mapFile(file), first);
    assert.equal(reads, 1);
    const completedState = { ...embeddedState, status: 'completed' };
    const completed = mapFile(file, completedState);
    assert.equal(completed.viewerStatus.percent, 100);
    assert.equal(mapFile(file, completedState), completed);
    const cleared = mapFile(file, null);
    assert.equal(cleared.viewerStatus.hasReadingProgress, false);
    assert.equal(cleared.readingState, null);
    assert.equal(mapFile(file, null), cleared);
    assert.equal(reads, 3);
    assert.equal(mapFile(file).viewerStatus.percent, 20);
    assert.equal(file.readingState, embeddedState);
});

test('메타데이터·표지·평점이 갱신된 파일 객체는 이전 결과를 재사용하지 않는다', () => {
    const mapFile = createCachedViewerStatusMapper(createViewerStatusReader(new MemoryStorage()));
    const state = { status: 'reading', pageIndex: 9 };
    const file = Object.freeze({ path: '/books/a.cbz', page_count: 100, rating: '3', cover: 'old.jpg' });
    const before = mapFile(file, state);
    const updated = Object.freeze({ ...file, page_count: 200, rating: '7', cover: 'new.jpg' });
    const after = mapFile(updated, state);
    assert.notEqual(after, before);
    assert.equal(after.viewerStatus.pageCount, 200);
    assert.equal(after.viewerStatus.percent, 5);
    assert.equal(after.rating, '7');
    assert.equal(after.cover, 'new.jpg');
    assert.equal(before.viewerStatus.percent, 10);
    assert.equal(mapFile(updated, state), after);
});

test('DB에 읽기 기록이 없는 파일은 조회 완료 후에도 기존 표시 객체와 로컬 진행률을 유지한다', () => {
    const file = Object.freeze({ path: '/books/a.cbz', page_count: 100 });
    const storage = new MemoryStorage({
        'bookmanager-viewer-state:/books/a.cbz': JSON.stringify({ pageIndex: 49 }),
    });
    const reader = createViewerStatusReader(storage);
    let reads = 0;
    const mapFile = createCachedViewerStatusMapper(value => { reads += 1; return reader(value); });
    const pending = mapFile(file);
    const absent = mapFile(file, null);
    assert.equal(absent, pending);
    assert.equal(absent.viewerStatus.percent, 50);
    assert.equal(reads, 1);

    const databaseState = { status: 'completed', pageCount: 100, updatedAt: '2026-10-19T00:00:00Z' };
    const completed = mapFile(file, databaseState);
    assert.equal(completed.viewerStatus.percent, 100);
    const cleared = mapFile(file, null);
    assert.equal(cleared.viewerStatus.percent, 50);
    assert.equal(mapFile(file, null), cleared);
    assert.equal(reads, 3);
});

test('로컬 저장소가 갱신되면 새 매퍼가 진행도와 책갈피를 다시 읽는다', () => {
    const file = { path: '/books/a.cbz', page_count: 100 };
    const storage = new MemoryStorage();
    const before = createCachedViewerStatusMapper(createViewerStatusReader(storage))(file);
    storage.entries.set('bookmanager-viewer-state:/books/a.cbz', JSON.stringify({ pageIndex: 49 }));
    storage.entries.set('bookmanager-viewer-bookmarks:/books/a.cbz', JSON.stringify([{ id: 1 }]));
    const after = createCachedViewerStatusMapper(createViewerStatusReader(storage))(file);
    assert.equal(before.viewerStatus.hasReadingProgress, false);
    assert.equal(after.viewerStatus.percent, 50);
    assert.equal(after.viewerStatus.bookmarkCount, 1);
});

test('오디오북 진행률과 초 단위 북마크 상태를 계산한다', () => {
    const storage = new MemoryStorage({
        'bookmanager-viewer-state:C:/audio.m4b': JSON.stringify({
            positionSeconds: 3723,
            durationSeconds: 7200,
        }),
        'bookmanager-viewer-bookmarks:C:/audio.m4b': JSON.stringify([
            { id: 1, timeSeconds: 60, label: '1:00' },
        ]),
    });
    const status = readViewerFileStatus({ path: 'C:/audio.m4b', book_type: 'audio' }, storage);

    assert.equal(status.isAudio, true);
    assert.equal(status.percent, 52);
    assert.equal(status.isCompleted, false);
    assert.equal(status.bookmarkCount, 1);
    assert.equal(viewerReadingProgressText(status), '52% · 1:02:03 / 2:00:00');

    const completed = readViewerFileStatus({ path: 'C:/done.mp3' }, new MemoryStorage({
        'bookmanager-viewer-state:C:/done.mp3': JSON.stringify({
            positionSeconds: 99.5,
            durationSeconds: 100,
        }),
    }));
    assert.equal(completed.isCompleted, true);
});

test('동기화된 TXT 진행률은 로컬 저장값 없이 표시하고 다른 기기의 페이지 수로 완료 처리하지 않는다', () => {
    const file = {
        path: '/books/synced.txt', page_count: 1,
        readingState: {
            format: 'text', pageIndex: 0, pageCount: 197, scrollPercent: 4.06091371,
            positionSeconds: 0, durationSeconds: 0, status: 'reading',
            locator: { kind: 'normalized', normalizedPosition: 0.0406091371 },
            updatedAt: '2026-09-09T00:00:00.000Z',
        },
    };
    for (const status of [readViewerFileStatus(file, new MemoryStorage()), createViewerStatusReader(new MemoryStorage())(file)]) {
        assert.equal(status.hasReadingProgress, true);
        assert.equal(status.isAudio, false);
        assert.equal(status.isCompleted, false);
        assert.equal(status.percent, 4);
        assert.equal(viewerReadingProgressText(status), '4%');
    }
});

test('DB와 로컬 중 최신 진행률을 선택하며 로컬 책갈피를 보존한다', () => {
    const file = {
        path: '/books/book.pdf',
        readingState: {
            pageIndex: 24, pageCount: 100, positionSeconds: 0, durationSeconds: 0,
            locator: { kind: 'page', pageIndex: 24, pageCount: 100 }, status: 'reading',
            updatedAt: '2026-09-09T00:00:00.000Z',
        },
    };
    for (const localTime of [undefined, Date.parse('2026-09-08T00:00:00.000Z'), Date.parse('2026-09-10T00:00:00.000Z')]) {
        const storage = new MemoryStorage({
            'bookmanager-viewer-state:/books/book.pdf': JSON.stringify({ pageIndex: 49, pageCount: 100, updatedAt: localTime }),
            'bookmanager-viewer-bookmarks:/books/book.pdf': JSON.stringify([{ id: 'local' }]),
        });
        for (const status of [readViewerFileStatus(file, storage), createViewerStatusReader(storage)(file)]) {
            assert.equal(status.percent, localTime > Date.parse(file.readingState.updatedAt) ? 50 : 25);
            assert.equal(status.isAudio, false);
            assert.equal(status.bookmarkCount, 1);
        }
    }
});

test('DB의 명시적 미독과 완료 상태를 유지하며 오디오만 시간 진행률을 표시한다', () => {
    const reader = createViewerStatusReader(new MemoryStorage());
    const completed = reader({ path: '/books/done.epub', readingState: { status: 'completed', locator: { kind: 'normalized', normalizedPosition: 0.4 } } });
    assert.equal(completed.isCompleted, true);
    assert.equal(viewerReadingProgressText(completed), '100%');
    const unread = reader({ path: '/books/new.pdf', readingState: { status: 'unread', pageIndex: 0, pageCount: 1 } });
    assert.equal(unread.hasReadingProgress, false);
    assert.equal(unread.isCompleted, false);
    const audio = reader({ path: '/books/audio.m4b', readingState: { status: 'reading', format: 'audio', positionSeconds: 30, durationSeconds: 120, locator: { kind: 'audio-time' } } });
    assert.equal(viewerReadingProgressText(audio), '25% · 0:30 / 2:00');
});

test('PC가 저장한 동일한 위치의 DB 응답은 기존 TXT/EPUB 페이지 표시를 바꾸지 않는다', () => {
    for (const extension of ['txt', 'epub']) {
        const path = `/books/local.${extension}`;
        const local = { pageIndex: 8, pageCount: 197, scrollPercent: 4.06091371, updatedAt: Date.parse('2026-09-09T00:00:00.000Z') };
        const storage = new MemoryStorage({ [`bookmanager-viewer-state:${path}`]: JSON.stringify(local) });
        const before = readViewerFileStatus({ path }, storage);
        const file = { path, readingState: { ...local, status: 'reading', locator: { kind: 'normalized', normalizedPosition: local.scrollPercent / 100 }, updatedAt: '2026-09-09T00:00:00.100Z' } };
        assert.equal(viewerReadingProgressText(readViewerFileStatus(file, storage)), viewerReadingProgressText(before));
        assert.equal(viewerReadingProgressText(createViewerStatusReader(storage)(file)), viewerReadingProgressText(before));
        file.readingState.status = 'completed';
        assert.equal(readViewerFileStatus(file, storage).isCompleted, true);
        file.readingState.status = 'unread';
        assert.equal(readViewerFileStatus(file, storage).hasReadingProgress, false);
    }
});

test('한글 파일 연결과 카탈로그의 조합이 다를 때 대시보드와 목록이 같은 최신 위치를 쓴다', () => {
    const path = '/서재/별의 항해자.txt';
    for (const prefix of ['bookmanager-viewer-state:', 'bookmanager-viewer-external-state:']) {
        for (const order of [['NFC', 'NFD'], ['NFD', 'NFC']]) {
            const storage = new MemoryStorage(Object.fromEntries(order.map(form => [
                prefix + path.normalize(form),
                JSON.stringify(form === 'NFC' ? { pageIndex: 1, updatedAt: 2000 } : { pageIndex: 0, updatedAt: 1000 }),
            ])));
            const file = { path: path.normalize('NFD'), page_count: 18 };
            const single = readViewerFileStatus(file, storage, 'MacIntel');
            assert.equal(single.pageIndex, 1);
            assert.equal(single.percent, 11);
            assert.deepEqual(createViewerStatusReader(storage, 'MacIntel')(file), single);
            assert.equal(createViewerStatusReader(storage, 'Win32')(file).pageIndex, 0);
            assert.equal(readViewerFileStatus(file, storage, 'Linux').pageIndex, 0);
        }
    }
});

test('이어서 읽기와 목록은 TXT·EPUB의 마지막 실제 페이지 수로 진행률을 계산한다', () => {
    for (const ext of ['txt', 'epub', 'pdf', 'cbz']) {
        const path = '/서재/별의 항해자.' + ext;
        const file = { path, pages: 100 };
        const storage = new MemoryStorage({
            ['bookmanager-viewer-state:' + path]: JSON.stringify({ pageIndex: 1, pageCount: 18 }),
        });
        const expected = ext === 'txt' || ext === 'epub' ? '11% · 2 / 18p' : '2% · 2 / 100p';
        for (const status of [readViewerFileStatus(file, storage), createViewerStatusReader(storage)(file)]) {
            assert.equal(viewerReadingProgressText(status), expected);
            assert.equal(status.isCompleted, false);
        }
        assert.equal(readViewerFileStatus(file, new MemoryStorage()).pageCount, 100);
    }
});
