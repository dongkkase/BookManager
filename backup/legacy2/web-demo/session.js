export function memoryStorage() {
    const items = new Map();
    let names;
    return {
        get length() { return items.size; },
        key(index) { return (names ??= [...items.keys()])[index] ?? null; },
        getItem(key) { return items.get(String(key)) ?? null; },
        setItem(key, value) {
            if (!items.has(String(key))) names = undefined;
            items.set(String(key), String(value));
        },
        removeItem(key) { if (items.delete(String(key))) names = undefined; },
        clear() { names = undefined; items.clear(); },
    };
}

export function createEvents() {
    const listeners = new Map();
    return {
        subscribe(name, fn) {
            if (!listeners.has(name)) listeners.set(name, new Set());
            const group = listeners.get(name);
            group.add(fn);
            return () => group.delete(fn);
        },
        emit(name, ...args) {
            for (const listener of [...(listeners.get(name) || [])]) listener(...args);
        },
        clear() { listeners.clear(); },
    };
}

export function sampleConfig(seed, paths, platform) {
    const entries = seed.libraryOrder.map(({ name, group }) => ({ path: '/서재/' + name, alias: '', group }));
    const libraries = entries.map(entry => entry.path);
    return {
        lang: 'ko', language: 'ko', app_color_mode: 'light', app_accent: 'blue', motion_preference: 'system',
        libraries, library_entries: entries, dup_check_folders: [...libraries], last_tab_id: 'folder',
        folder_sort_key: 'modified', folder_sort_order: 'desc',
        folder_last_source: 'dashboard', folder_last_path: libraries[0], folder_view_mode: 'thumbnail',
        folder_favorites: seed.favorites.map(name => ({ path: paths.get(name), alias: '' })),
        folder_search_history: [...seed.recentSearches],
        folder_goto_history: seed.recentPaths.map(name => paths.get(name) || '/서재/' + name),
        telemetry_error_reports: false, telemetry_usage_stats: false,
        use_internal_viewer: true, platform,
    };
}

export function seedReadingStorage(storage, seed, files) {
    const paths = seed.suggestions.map(id => files[id].path);
    storage.setItem('bookmanager.dashboard.dailyRecommendation', JSON.stringify({
        version: 1, day: seed.referenceDate, seed: 20261217, path: paths[0], paths, previousPath: '',
    }));
    for (const [id, highlights] of Object.entries(seed.annotations)) {
        const key = 'bookmanager-viewer-highlights:' + files[id].path;
        storage.setItem(key, JSON.stringify(highlights.map((mark, i) => {
            const markerColor = ({ 노랑: 'yellow', 파랑: 'blue', 초록: 'green', 분홍: 'pink' })[mark.color] || 'yellow';
            return {
                id: `sample-${id}-${i}`, text: mark.text, pageIndex: mark.page - 1, note: mark.note || '',
                color: ({ 밑줄: 'underline', 취소선: 'strikethrough' })[mark.type] || markerColor,
                markerColor,
                createdAt: Date.parse(mark.date.replaceAll('.', '-') + 'T11:45:00') - i,
            };
        })));
    }
    for (const file of files) {
        if (!file.marks) continue;
        storage.setItem('bookmanager-viewer-bookmarks:' + file.path, JSON.stringify(
            Array.from({ length: file.marks }, (_, i) => ({
                id: `bookmark-${file.id}-${i}`, pageIndex: Math.max(0, file.readingState.pageIndex - 17 * i),
                createdAt: file.readingState.updatedAt,
            })),
        ));
    }
}

export function readingState(file, percent, lastReadAt, updatedAt = lastReadAt) {
    const isAudio = file.book_type === 'audio';
    const durationSeconds = isAudio ? file.duration_seconds : 0;
    return {
        filePath: file.path, format: isAudio ? 'audio' : file.ext.slice(1),
        status: percent === 100 ? 'completed' : percent > 0 ? 'reading' : 'unread',
        pageIndex: Math.max(0, Math.round(file.page_count * percent / 100) - 1),
        pageCount: file.page_count, scrollPercent: percent, durationSeconds,
        positionSeconds: Math.round(durationSeconds * percent / 100),
        lastReadAt, updatedAt,
    };
}

export function journalForMonth(month, store) {
    const [year, number] = month.split('-').map(Number);
    const offset = (year - 2026) * 12 + number - 12;
    const reading = store.seed.reading;
    const minutes = [28, 0, 66, 85, 0, 91, 80, 0, 83, 0, 34, 56, 27, 70, 46, 85, 62];
    const days = Array.from({ length: new Date(year, number, 0).getDate() }, (_, i) => {
        const day = i + 1;
        const total = offset === 0 ? minutes[i] || 0 : offset < -11 || offset > 0 || (i + number) % 4 === 0
            ? 0 : 16 + (i * 29 + number * 7) % 83;
        const remote = day % 3 ? Math.round(total * .22) : 0;
        const local = total - remote;
        const second = local > 30 ? Math.round(local * .34) : 0;
        const books = [local - second, second].flatMap((value, part) => {
            const file = store.byId(reading[(day + 3 + part) % reading.length]);
            return value && file ? [{ path: file.path, seconds: value * 60, completed: false }] : [];
        });
        return {
            date: `${month}-${String(day).padStart(2, '0')}`, seconds: total * 60, books,
            bookCount: books.length, hasActivity: total > 0, hasSyncedActivity: remote > 0,
            syncedBookCount: Number(remote > 0), syncedSeconds: remote * 60, completedCount: 0,
        };
    });
    const active = days.filter(day => day.hasActivity);
    const completedBooks = offset ? Math.floor(active.length / 3) : 6;
    const completed = store.catalog().filter(file => file.readingState?.status === 'completed');
    for (let i = 0; i < completedBooks; i++) active[Math.floor(i * active.length / completedBooks)].completedCount = 1;
    return {
        recentDays: minutes.map((value, index) => ({
            date: `2026-12-${String(index + 1).padStart(2, '0')}`, seconds: value * 60,
        })).slice(-14),
        month, days, sync: { source: 'readive', syncedDevices: 1, lastSyncedAt: '2026-12-17T04:00:00.000Z' },
        trackingStartedAt: '2026-01-01', goal: store.goals.get(month) || { books: 0, minutes: 0 },
        totals: { seconds: days.reduce((sum, day) => sum + day.seconds, 0), readingDays: active.length, completedBooks },
        completedFiles: completed.slice(0, 12).map(store.preview), completedCount: completed.length,
    };
}
