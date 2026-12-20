import { BOOK_COUNT, bookFolderPaths, bookPath, createBookGenerator } from './catalog.js';
import { journalForMonth, readingState, sampleConfig, seedReadingStorage } from './session.js';

export const ROOT = '/서재';
export const ALL = '/전체 도서';
const ZERO_DAY = Date.parse('2026-12-17T16:00:00');
const comicTags = { 4: '도시, 미스터리, 연재 중', 8: '우주, 연재 중', 13: '일상, 청춘, 완결', 16: '연재 중, 미스터리' };
const parent = path => path.slice(0, path.lastIndexOf('/'));
const readingKeys = ['highlights', 'bookmarks', 'state'].map(name => 'bookmanager-viewer-' + name + ':');
const pad = number => String(number).padStart(2, '0');
const dateText = day => day.replaceAll('.', '-') + 'T09:00:00';
const childOf = (path, parent) => path.startsWith(parent + '/');
const normalize = path => String(path || '').normalize('NFC').replace(/\/+$/, '');
const folderNode = (path, count) => ({
    path, full_path: path, name: path.split('/').at(-1), title: path.split('/').at(-1),
    folder_path: path.slice(0, path.lastIndexOf('/')), isDirectory: true, is_folder: true, size: 0,
    file_count: count, cover: '', thumb_path: '', ext: '', exists: true,
});

export async function createLibrary({ seed, art, storage, events, platform, progress = () => {}, pause = () => {} }) {
    const generator = createBookGenerator(seed);
    const folders = bookFolderPaths(seed.folders);
    const config = sampleConfig(seed, folders, platform);
    const entries = new Map();
    const roots = new Map();
    const collections = new Map();
    const wanted = new Set();
    const files = new Array(BOOK_COUNT);
    const index = new Map();
    const recentIds = new Map(seed.recent.map((id, i) => [id, i]));
    const goals = new Map([['2026-12', { books: seed.journal.goals['0'][0], minutes: seed.journal.goals['0'][1] * 60 }]]);
    let version = 1;
    let nextList = 1;
    let snapshot = null;

    function addFolder(path, count) {
        roots.set(path, folderNode(path, count));
        index.set(path, new Set());
    }
    addFolder(ROOT, BOOK_COUNT);
    addFolder(ALL, BOOK_COUNT);
    for (const folder of seed.folders) {
        addFolder(ROOT + '/' + folder.name, folder.count);
        for (const child of folder.children) addFolder(folders.get(child.name), child.count);
    }
    const dates = new Map();
    for (let id = 0; id < BOOK_COUNT; id++) {
        const book = generator(id);
        const path = bookPath(book, folders);
        const name = path.slice(path.lastIndexOf('/') + 1);
        const dir = folders.get(book.folder);
        const root = dir.slice(0, dir.lastIndexOf('/'));
        const { format, title, author } = book;
        const type = format === 'CBZ' ? 'comic' : format === 'M4B' ? 'audio' : 'book';
        const volume = title.match(/ (\d+)권$/);
        if (!dates.has(book.modified)) dates.set(book.modified, Date.parse(dateText(book.modified)));
        const time = dates.get(book.modified) - id % 90 * 1000;
        const file = {
            id, title, author, name, writer: author, path, full_path: path, folder_path: dir,
            format, ext: '.' + format.toLowerCase(), size: Math.round(book.mb * 1048576),
            series: volume ? title.slice(0, -volume[0].length) : title, volume: volume?.[1] || '',
            genre: book.genre, publisher: book.publisher, tags: comicTags[id] || book.genre, page_count: book.pages, pages: book.pages,
            rating: book.rating, marks: book.marks, has_metadata: !book.incomplete,
            book_type: type, bookType: type, isDirectory: false, isFile: true, exists: true,
            duration_seconds: type === 'audio' ? 19890 : 0,
            cover: id < 24 || id === seed.audio.id ? art.samples[book.cover] : '',
            mtime: time / 1000, modified: book.modified, created: time, readingListAddedAt: time,
            summary: seed.summaries[id] || '', readingState: null,
        };
        if (book.percent) {
            const ago = recentIds.get(id) ?? (50 + id % 900);
            file.readingState = readingState(file, book.percent, new Date(ZERO_DAY - ago * 3600000).toISOString());
        }
        if (book.want) wanted.add(path);
        entries.set(path, file);
        files[id] = file;
        index.get(dir).add(id);
        index.get(root).add(id);
        if (id % 4096 === 4095) {
            progress(id + 1, BOOK_COUNT);
            await pause();
        }
    }
    progress(BOOK_COUNT, BOOK_COUNT);
    for (const row of seed.collections) {
        const id = row.key.split('://')[1];
        collections.set(id, {
            id, name: row.name, kind: 'collection', created_at: dateText(row.date),
            members: new Set([...row.files.map(n => files[n].path), ...row.folders.map(name => folders.get(name))]),
        });
    }
    seedReadingStorage(storage, seed, files);
    const recent = new Set(seed.recent.map(id => files[id].path));
    const byId = id => files[id];
    const find = path => entries.get(normalize(path)) || roots.get(normalize(path));
    const catalog = () => snapshot ??= files.filter(Boolean);
    const getBooks = path => {
        if (path === ALL || path === ROOT) return catalog();
        return Array.from(index.get(path) || [], byId);
    };
    const children = path => [...roots.values()].filter(row => row.folder_path === path);
    const covers = rows => {
        const tiles = [];
        for (const row of rows) {
            if (tiles.length >= 3) break;
            const file = row?.isDirectory ? getBooks(row.path)[0] : row;
            if (!file || tiles.some(tile => tile.cover_file_path === file.path)) continue;
            tiles.push({ cover: art.cover(file), cover_file_path: file.path, cover_file_size: file.size, cover_file_mtime: file.mtime });
        }
        const [front, ...folder_covers] = tiles;
        return { ...front, folder_covers };
    };
    const preview = file => {
        if (!file) return null;
        if (!file.isDirectory) return { ...file, cover: art.cover(file) };
        const books = getBooks(file.path);
        const size = books.reduce((bytes, book) => bytes + book.size, 0);
        return { ...file, size, recursiveFileCount: books.length, ...covers(books) };
    };
    const scan = (path, recursive, includeDirectories = false) => {
        const dir = normalize(path);
        const books = getBooks(dir);
        if (dir === ALL || (recursive && !includeDirectories)) return books;
        const sub = children(dir);
        if (!sub.length) return books;
        const files = recursive ? books : books.filter(file => file.folder_path === dir);
        return [...sub.map(preview), ...files];
    };
    const members = id => id === 'want-to-read' ? wanted : collections.get(id)?.members;
    const changed = () => {
        version++;
        snapshot = null;
        events.emit('onReadingListsChanged', {});
    };
    const recentChanged = path => events.emit('onRecentReadingChanged', path ? { filePath: path } : {});
    function changeIndex(dir, id, action) {
        while (dir && dir !== ROOT) {
            const ids = index.get(dir);
            if (ids) {
                ids[action](id);
                roots.get(dir).file_count = ids.size;
            }
            dir = parent(dir);
        }
    }
    function moveReferences(from, to) {
        for (const list of [wanted, recent, ...[...collections.values()].map(list => list.members)]) {
            if (!list.has(from)) continue;
            if (!to) list.delete(from);
            else if (list !== recent) {
                list.delete(from);
                list.add(to);
            } else {
                // Rename the key without changing the first item of Continue Reading.
                const values = [...list];
                list.clear();
                for (const value of values) list.add(value === from ? to : value);
            }
        }
        for (const prefix of readingKeys) {
            const value = storage.getItem(prefix + from);
            if (value === null) continue;
            if (to) storage.setItem(prefix + to, value);
            storage.removeItem(prefix + from);
        }
    }
    function relocate(row, destination) {
        const source = row.path;
        if (!childOf(source, ROOT) || !childOf(destination, ROOT) || find(destination) ||
            childOf(destination, source) || config.libraries.includes(source) ||
            destination.slice(1).split('/').some(part => !part || part === '.' || part === '..' || part.includes('\\'))) return false;
        const parents = [];
        for (let dir = parent(destination); dir !== ROOT; dir = parent(dir)) {
            if (entries.has(dir)) return false;
            if (roots.has(dir)) break;
            parents.push(dir);
        }
        if (parent(destination) === ROOT) return false;
        for (const dir of parents.reverse()) addFolder(dir, 0);
        if (!row.isDirectory) return Boolean(store.update(source, { path: destination }));
        const directoryPaths = [...roots.keys()].filter(name => name === source || childOf(name, source));
        for (const name of directoryPaths) {
            const target = destination + name.slice(source.length);
            addFolder(target, 0);
            moveReferences(name, target);
        }
        for (const book of getBooks(source)) {
            store.update(book.path, { path: destination + book.path.slice(source.length) });
        }
        for (const name of directoryPaths) {
            roots.delete(name);
            index.delete(name);
        }
        return true;
    }
    const store = {
        seed, storage, art, events, config, byId, find, roots, folders, catalog, getBooks, children, scan,
        goals, collections, members, wanted, recent, preview, changed, recentChanged, entries, relocate,
        update(path, patch) {
            const previous = find(path);
            if (!previous || previous.isDirectory) return null;
            const next = { ...previous, ...patch };
            if (next.path !== previous.path) {
                if (find(next.path)) return null;
                next.folder_path = parent(next.path);
                if (!roots.has(next.folder_path)) return null;
                if (next.folder_path !== previous.folder_path) {
                    changeIndex(previous.folder_path, next.id, 'delete');
                    changeIndex(next.folder_path, next.id, 'add');
                }
                next.full_path = next.path;
                next.name = next.path.split('/').at(-1);
                if (next.readingState) next.readingState = { ...next.readingState, filePath: next.path };
                entries.delete(previous.path);
                moveReferences(previous.path, next.path);
            }
            files[previous.id] = next;
            entries.set(next.path, next);
            snapshot = null;
            return next;
        },
        remove(paths, notify = true) {
            const successes = [];
            for (const path of paths) {
                const row = find(path);
                if (!row || !childOf(row.path, ROOT) || config.libraries.includes(row.path)) continue;
                const removed = row.isDirectory ? getBooks(row.path) : [row];
                for (const file of removed) {
                    files[file.id] = null;
                    entries.delete(file.path);
                    changeIndex(file.folder_path, file.id, 'delete');
                    moveReferences(file.path);
                }
                if (row.isDirectory) {
                    for (const key of roots.keys()) {
                        if (key !== row.path && !childOf(key, row.path)) continue;
                        for (const list of collections.values()) list.members.delete(key);
                        roots.delete(key);
                        index.delete(key);
                    }
                }
                successes.push(row.path);
            }
            if (successes.length) {
                snapshot = null;
                for (const path of [ROOT, ALL]) roots.get(path).file_count = entries.size;
                if (notify) {
                    changed();
                    recentChanged();
                }
            }
            return successes;
        },
        list({ operation, id, name, paths, month, goal, catalogVersion }) {
            const set = members(id);
            if (operation === 'overview') {
                return {
                    collections: [...collections.values()].map(({ members: items, ...row }) => ({
                        ...row, count: items.size, folderCount: [...items].filter(path => roots.has(path)).length,
                    })),
                    wishlistCount: wanted.size, recentAddedCount: files.slice(0, 186).filter(Boolean).length,
                    recentUpdatedCount: files.slice(0, 144).filter(file => file && file.id % 2 === 0).length,
                };
            }
            if (operation === 'dashboard') return journalForMonth(month, store);
            if (operation === 'dashboard-goal') {
                goals.set(month, { ...goal });
                return { month, goal };
            }
            if (operation === 'list') {
                if (id === 'library-catalog') {
                    return String(version) === catalogVersion ? { unchanged: true, catalogVersion }
                        : { files: catalog(), catalogVersion: String(version) };
                }
                if (id === 'completed') return { files: catalog().filter(file => file.readingState?.status === 'completed')
                    .map(file => ({ ...file, readingListAddedAt: file.readingState.updatedAt || ZERO_DAY })) };
                if (id === 'recent-added') return { files: files.slice(0, 186).filter(Boolean).map(preview) };
                if (id === 'recent-updated') return { files: files.slice(0, 144).filter(file => file && file.id % 2 === 0).map(preview) };
                if (set) return { files: [...set].map(find).filter(Boolean).map(file => ({
                    ...file, readingListAddedAt: file.readingListAddedAt || ZERO_DAY,
                })) };
            }
            if (operation === 'preview' && set) return { file: { isDirectory: true, is_folder: true, ...covers([...set].map(find)) } };
            if (operation === 'membership' && set) {
                const unique = [...new Set(paths)];
                return { totalCount: unique.length, memberCount: unique.filter(path => set.has(path)).length };
            }
            if (operation === 'create' || (operation === 'rename' && collections.has(id))) {
                const title = String(name || '').trim();
                if (!title) return { success: false, error: 'invalid_name' };
                if ([...collections.values()].some(row => row.name.toLowerCase() === title.toLowerCase() && row.id !== id)) {
                    return { success: false, error: 'duplicate_name' };
                }
                const key = operation === 'create' ? 'visit-' + pad(nextList++) : id;
                collections.set(key, {
                    id: key, name: title, kind: 'collection', members: members(key) || new Set(),
                    created_at: collections.get(key)?.created_at || new Date().toISOString(),
                });
                events.emit('onReadingListsChanged', {});
                return { id: key, name: title };
            }
            if (operation === 'delete' && collections.delete(id)) {
                events.emit('onReadingListsChanged', {});
                return { changes: 1 };
            }
            if (set && ['add', 'remove'].includes(operation)) {
                const size = set.size;
                const matched = paths.map(find).filter(Boolean);
                for (const file of matched) {
                    if (operation === 'add') set.add(file.path);
                    else set.delete(file.path);
                }
                events.emit('onReadingListsChanged', {});
                return { changes: Math.abs(set.size - size), matchedCount: matched.length, errors: [] };
            }
            return { success: false, error: 'list_not_found' };
        },
    };
    return store;
}
