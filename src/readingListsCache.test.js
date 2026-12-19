import assert from 'node:assert/strict';
import fs from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';
import { transformSync } from 'esbuild';
import { readingListRequest } from './readingListBatches.js';
import { prepareAuthorCatalog } from './authorCatalog.js';

const compiled = transformSync(fs.readFileSync(new URL('./hooks/useReadingLists.js', import.meta.url), 'utf8'), { format: 'cjs', target: 'es2022' }).code;
const tick = () => new Promise(resolve => setImmediate(resolve));
const copy = value => JSON.parse(JSON.stringify(value));

async function fixture(initial = {}) {
    const slots = [];
    const listeners = new Map();
    const subscriptions = [];
    const calls = [];
    const pending = [];
    const timers = new Map();
    let cursor = 0;
    let dirty = false;
    let effects = [];
    let hold = Boolean(initial.hold);
    let catalogFailure = Boolean(initial.catalogFailure);
    let revision = 1;
    let timerId = 0;
    let props = { listId: 'recent-added', libraries: ['/books'], localFiles: null, ...initial };
    const same = (left, right) => left && right && left.length === right.length && left.every((value, index) => Object.is(value, right[index]));
    const react = {
        useState(initialValue) {
            const index = cursor++;
            slots[index] ??= { value: typeof initialValue === 'function' ? initialValue() : initialValue };
            return [slots[index].value, update => {
                const next = typeof update === 'function' ? update(slots[index].value) : update;
                if (!Object.is(slots[index].value, next)) dirty = true;
                slots[index].value = next;
            }];
        },
        useRef(initialValue) { return slots[cursor++] ??= { current: initialValue }; },
        useCallback(callback, dependencies) {
            const index = cursor++;
            if (!slots[index] || !same(slots[index].dependencies, dependencies)) slots[index] = { value: callback, dependencies };
            return slots[index].value;
        },
        useEffect(effect, dependencies) {
            const index = cursor++;
            if (!slots[index] || !same(slots[index].dependencies, dependencies)) {
                const previous = slots[index];
                const current = { dependencies };
                slots[index] = current;
                effects.push(() => { previous?.cleanup?.(); current.cleanup = effect(); });
            }
        },
    };
    const listen = name => callback => {
        subscriptions.push(name);
        listeners.set(name, callback);
        return () => listeners.delete(name);
    };
    const module = { exports: {} };
    const context = vm.createContext({
        module, exports: module.exports,
        window: {
            electronAPI: {
                readingLists(request) {
                    calls.push(copy(request));
                    if (request.id === 'library-catalog' && catalogFailure) return Promise.resolve({ success: false, error: 'unavailable' });
                    const files = request.id?.startsWith('recent-') || request.id === 'library-catalog'
                        ? [...new Set(props.libraries)].map(root => ({ path: `${root}/${request.id}.epub`, title: `Revision ${revision}` }))
                        : [{ path: '/outside/saved.epub', title: `Revision ${revision}` }];
                    let result = { success: true, files };
                    if (request.operation === 'overview') {
                        result = { success: true, collections: [], wishlistCount: 1, recentAddedCount: props.libraries.length, recentUpdatedCount: props.libraries.length };
                    } else if (request.id === 'library-catalog') {
                        const catalogVersion = String(revision);
                        result = request.catalogVersion === catalogVersion
                            ? { success: true, catalogVersion, unchanged: true } : { ...result, catalogVersion };
                    }
                    return hold && ['overview', 'list'].includes(request.operation)
                        ? new Promise(resolve => pending.push({ request, release: () => resolve(result) }))
                        : Promise.resolve(result);
                },
                onReadingListsChanged: listen('lists'),
                onScanComplete: listen('scan'),
            },
            addEventListener: (name, callback) => { listeners.set(name, callback); },
            removeEventListener: name => listeners.delete(name),
            setInterval: callback => { timers.set(++timerId, callback); return timerId; },
            clearInterval: id => timers.delete(id),
        },
        require(name) {
            if (name === 'react') return react;
            if (name === '../readingListBatches.js') return { readingListRequest };
            if (name === '../authorCatalog.js') return { prepareAuthorCatalog };
            assert.equal(name, './useFolderScan.js');
            return { mergeFolderFileCacheUpdate: (entry, update) => ({ ...entry, ...update }) };
        },
    });
    vm.runInContext(compiled, context);
    const t = key => key;
    let result;
    const render = () => {
        cursor = 0;
        dirty = false;
        result = module.exports.useReadingLists(props.listId, t, props.localFiles, props.libraries);
        const nextEffects = effects;
        effects = [];
        nextEffects.forEach(effect => effect());
        return result;
    };
    const settle = async () => {
        for (let pass = 0; pass < 20; pass += 1) {
            render();
            await tick();
            if (!dirty) return result;
        }
        assert.fail('Reading list hook did not settle');
    };
    await settle();
    return {
        calls, subscriptions, pending, timers, settle,
        result: () => result,
        update(update) { props = { ...props, ...update }; return render(); },
        hold(value) { hold = value; },
        failCatalog(value) { catalogFailure = value; },
        revision(value) { revision = value; },
        emit(name) { listeners.get(name)?.(); },
        close() { slots.forEach(slot => slot.cleanup?.()); },
    };
}

test('recent list revisits display cached books immediately while refreshing without refetching the overview', async () => {
    const app = await fixture();
    try {
        assert.equal(app.result().files[0].title, 'Revision 1');
        app.update({ listId: 'recent-updated' });
        await app.settle();
        app.revision(2);
        app.hold(true);
        const visible = app.update({ listId: 'recent-added' });
        assert.equal(visible.files[0].path, '/books/recent-added.epub');
        assert.equal(visible.files[0].title, 'Revision 1');
        await app.settle();
        assert.equal(app.result().loading, true);
        assert.equal(app.result().files.length, 1);
        assert.equal(app.calls.filter(call => call.operation === 'overview').length, 1);
        assert.deepEqual(app.subscriptions, ['lists', 'scan']);
        app.pending.shift().release();
        await app.settle();
        assert.equal(app.result().files[0].title, 'Revision 2');
        assert.equal(app.result().loading, false);
    } finally { app.close(); }
});

test('wishlist and collection revisits keep cached books and covers visible during slow file checks', async () => {
    const app = await fixture({ listId: 'want-to-read' });
    try {
        app.result().updateFilePreview({ ...app.result().files[0], cover: 'saved-cover' });
        await app.settle();
        const wishlist = app.result().files;
        app.update({ listId: 'collection-a' });
        await app.settle();
        const collection = app.result().files;
        app.revision(2);
        app.hold(true);
        assert.equal(app.update({ listId: 'want-to-read' }).files, wishlist);
        assert.equal(app.result().files[0].cover, 'saved-cover');
        await app.settle();
        assert.equal(app.result().loading, true);
        app.pending.shift().release();
        await app.settle();
        assert.equal(app.result().files[0].title, 'Revision 2');
        assert.equal(app.update({ listId: 'collection-a' }).files, collection);
        assert.equal(app.calls.filter(call => call.operation === 'overview').length, 1);
    } finally { app.close(); }
});

for (const event of ['lists', 'scan', 'focus', 'bookmanager:metadata-saved', 'timer']) {
    test(`${event} invalidates inactive manual lists without hiding the active snapshot`, async () => {
        const app = await fixture({ listId: 'want-to-read' });
        try {
            app.update({ listId: 'collection-a' });
            await app.settle();
            const collection = app.result().files;
            app.hold(true);
            if (event === 'timer') [...app.timers.values()][0]();
            else app.emit(event);
            await app.settle();
            assert.equal(app.result().files, collection);
            assert.equal(app.update({ listId: 'want-to-read' }).files.length, 0);
            while (app.pending.length) app.pending.shift().release();
            await app.settle();
            assert.equal(app.result().files.length, 1);
        } finally { app.close(); }
    });
}

test('favorite folders retain only artwork until their current preview arrives', async () => {
    const folder = { path: '/books/series', isDirectory: true, name: 'Old', cover: '' };
    const app = await fixture({ listId: 'favorites', localFiles: [folder] });
    try {
        const preview = { ...folder, cover: 'front', folder_covers: [{ cover: 'back' }], mtime: 1 };
        const previousUpdate = app.result().updateFilePreview;
        previousUpdate(preview);
        await app.settle();
        app.update({ localFiles: [{ ...folder, name: 'New', mtime: 2 }] });
        await app.settle();
        previousUpdate({ ...preview, cover: 'obsolete' });
        await app.settle();
        const [retained] = app.result().files;
        assert.equal(retained.name, 'New');
        assert.equal(retained.mtime, 2);
        assert.equal(retained.cover, 'front');
        assert.deepEqual(retained.folder_covers, preview.folder_covers);
        assert.equal(retained.folderPreviewPending, true);
        app.result().updateFilePreview({ ...retained, cover: '', folder_covers: [], cover_file_path: '' });
        await app.settle();
        assert.equal(app.result().files[0].cover, '');
        assert.equal(app.result().files[0].folderPreviewPending, false);
        for (const change of [{ exists: false }, { isDirectory: false }, { cover: 'new' }, { path: '/other' }]) {
            app.update({ localFiles: [preview] });
            await app.settle();
            app.update({ localFiles: [{ ...folder, ...change }] });
            await app.settle();
            assert.equal(app.result().files[0].cover, change.cover || '');
        }
    } finally { app.close(); }
});

test('manual list snapshots are bounded and hidden immediately when the library scope changes', async () => {
    const app = await fixture({ listId: 'collection-0' });
    try {
        for (let index = 1; index < 9; index += 1) {
            app.update({ listId: `collection-${index}` });
            await app.settle();
        }
        app.hold(true);
        assert.equal(app.update({ listId: 'collection-1' }).files.length, 1);
        assert.equal(app.update({ listId: 'collection-0' }).files.length, 0);
        assert.equal(app.update({ listId: 'collection-8' }).files.length, 1);
        assert.equal(app.update({ libraries: ['/other'] }).files.length, 0);
        app.pending.shift().release();
        await app.settle();
        assert.equal(app.result().files.length, 0, 'An earlier scope response must stay hidden');
        while (app.pending.length) app.pending.shift().release();
        await app.settle();
        assert.equal(app.result().files.length, 1);
    } finally { app.close(); }
});

test('library changes immediately hide cached books and counts and discard previous scope responses', async () => {
    const app = await fixture({ libraries: ['/A', '/B'] });
    try {
        const count = app.calls.length;
        app.update({ libraries: ['/B', '/A', '/A'] });
        await app.settle();
        assert.equal(app.calls.length, count);
        app.hold(true);
        void app.result().refresh();
        const changed = app.update({ libraries: ['/B'] });
        assert.equal(changed.files.length, 0);
        assert.equal(changed.recentAddedCount, 0);
        assert.equal(changed.recentUpdatedCount, 0);
        app.pending.shift().release();
        await app.settle();
        assert.equal(app.result().files.length, 0);
        while (app.pending.length) app.pending.shift().release();
        await app.settle();
        assert.deepEqual(copy(app.result().files).map(file => file.path), ['/B/recent-added.epub']);
        const empty = app.update({ libraries: [] });
        assert.equal(empty.files.length, 0);
        while (app.pending.length) app.pending.shift().release();
        await app.settle();
        assert.equal(app.result().files.length, 0);
    } finally { app.close(); }
});

for (const event of ['lists', 'scan', 'focus', 'bookmanager:metadata-saved', 'timer']) {
    test(`${event} refreshes the selected list and invalidates inactive recent snapshots`, async () => {
        const app = await fixture();
        try {
            app.update({ listId: 'recent-updated' });
            await app.settle();
            app.hold(true);
            if (event === 'timer') [...app.timers.values()][0]();
            else app.emit(event);
            await app.settle();
            assert.equal(app.pending.filter(item => item.request.operation === 'list' && item.request.id !== 'library-catalog').length, 1);
            assert.equal(app.pending.find(item => item.request.operation === 'list').request.id, 'recent-updated');
            assert.equal(app.pending.filter(item => item.request.id === 'library-catalog').length, event === 'timer' ? 0 : 1);
            assert.equal(app.result().files[0].path, '/books/recent-updated.epub');
            const changed = app.update({ listId: 'recent-added' });
            assert.equal(changed.files.length, 0, 'Inactive cached data must not survive an invalidation');
            app.pending.find(item => item.request.id === 'recent-updated').release();
            await app.settle();
            assert.equal(app.result().files.length, 0, 'A late response must not restore invalidated cache');
            app.pending.find(item => item.request.id === 'recent-added').release();
            await app.settle();
            assert.equal(app.result().files[0].path, '/books/recent-added.epub');
        } finally { app.close(); }
    });
}

test('successful mutations invalidate inactive recent lists and refresh the active manual list', async () => {
    const app = await fixture();
    try {
        app.update({ listId: 'want-to-read' });
        await app.settle();
        app.revision(2);
        await app.result().mutate({ operation: 'remove', id: 'want-to-read', paths: ['/outside/book.epub'] });
        await app.settle();
        assert.equal(app.result().files[0].title, 'Revision 2');
        app.hold(true);
        assert.equal(app.update({ listId: 'recent-added' }).files.length, 0);
    } finally { app.close(); }
});

test('local favorites keep their preview updates without causing repeated overview requests', async () => {
    const favorite = { path: '/outside/favorite.epub', title: 'Favorite' };
    const app = await fixture({ listId: 'favorites', localFiles: [favorite] });
    try {
        assert.equal(app.calls.filter(call => call.operation === 'list' && call.id !== 'library-catalog').length, 0);
        assert.equal(app.calls.filter(call => call.id === 'library-catalog').length, 1);
        app.result().updateFilePreview({ ...favorite, title: 'Extracted title', cover: 'cached-cover' });
        await app.settle();
        assert.equal(app.result().files[0].title, 'Favorite');
        assert.equal(app.result().files[0].cover, 'cached-cover');
        app.update({ localFiles: [favorite, { path: '/other.epub' }] });
        await app.settle();
        assert.equal(app.result().files.length, 2);
        assert.equal(app.calls.filter(call => call.operation === 'overview').length, 1);
    } finally { app.close(); }
});

test('a delayed preview from an earlier list snapshot cannot replace its refreshed cover', async () => {
    const app = await fixture({ listId: 'want-to-read' });
    try {
        const previousPreview = app.result().updateFilePreview;
        await app.result().refresh();
        await app.settle();
        const currentFile = app.result().files[0];
        app.result().updateFilePreview({ ...currentFile, cover: 'current-cover' });
        previousPreview({ ...currentFile, cover: 'outdated-cover' });
        await app.settle();
        assert.equal(app.result().files[0].cover, 'current-cover');
    } finally { app.close(); }
});

test('catalog revisits reuse the same snapshot without repeating IPC after another list is opened', async () => {
    const app = await fixture({ listId: 'library-catalog' });
    try {
        const files = app.result().files;
        app.update({ listId: 'want-to-read' });
        await app.settle();
        app.hold(true);
        assert.equal(app.update({ listId: 'library-catalog' }).files, files);
        await app.settle();
        assert.equal(app.result().files, files);
        assert.equal(app.result().loading, false);
        assert.equal(app.calls.filter(call => call.id === 'library-catalog').length, 1);
        app.revision(2);
        void app.result().refresh();
        await app.settle();
        assert.equal(app.result().files, files, 'Explicit refresh keeps the visible snapshot until its response arrives');
        assert.equal(app.pending.length, 1);
        app.pending.shift().release();
        await app.settle();
        assert.equal(app.result().files[0].title, 'Revision 2');
    } finally { app.close(); }
});

for (const event of ['lists', 'scan', 'focus', 'bookmanager:metadata-saved']) {
    test(`${event} refreshes the shared catalog while keeping its previous snapshot visible`, async () => {
        const app = await fixture({ listId: 'library-catalog' });
        try {
            app.revision(2);
            const first = app.result().files;
            app.hold(true);
            app.emit(event);
            await app.settle();
            assert.equal(app.result().files, first);
            while (app.pending.length) app.pending.shift().release();
            await app.settle();
            assert.equal(app.result().files[0].title, 'Revision 2');
            app.hold(false);
            app.update({ listId: 'want-to-read' });
            await app.settle();
            const previousCatalog = app.result().catalogFiles;
            app.hold(true);
            app.revision(3);
            app.emit(event);
            await app.settle();
            assert.equal(app.result().catalogFiles, previousCatalog);
            assert.equal(app.update({ listId: 'library-catalog' }).files, previousCatalog);
            await app.settle();
            assert.equal(app.pending.filter(item => item.request.id === 'library-catalog').length, 1);
            while (app.pending.length) app.pending.shift().release();
            await app.settle();
            assert.equal(app.result().files[0].title, 'Revision 3');
            assert.equal(app.result().catalogFiles, app.result().files);
        } finally { app.close(); }
    });
}

test('returning to an unchanged library retains the same catalog and derived view data', async () => {
    const app = await fixture({ listId: 'library-catalog' });
    try {
        const initial = app.result();
        app.emit('focus');
        await app.settle();
        assert.equal(app.result().files, initial.files);
        assert.equal(app.result().previewRevision, initial.previewRevision);
        assert.equal(app.result().error, '');
        assert.deepEqual(app.calls.filter(request => request.id === 'library-catalog').map(request => request.catalogVersion), [undefined, '1']);
    } finally { app.close(); }
});

test('library scope changes hide catalog data immediately and reject earlier scope responses', async () => {
    const app = await fixture({ listId: 'library-catalog', libraries: ['/A', '/B'] });
    try {
        app.hold(true);
        void app.result().refresh();
        assert.equal(app.update({ libraries: ['/B'] }).files.length, 0);
        assert.equal(app.result().catalogFiles.length, 0);
        app.pending.shift().release();
        await app.settle();
        assert.equal(app.result().files.length, 0);
        while (app.pending.length) app.pending.shift().release();
        await app.settle();
        assert.deepEqual(copy(app.result().files).map(file => file.path), ['/B/library-catalog.epub']);
        assert.equal(app.update({ libraries: [] }).files.length, 0);
        assert.equal(app.result().catalogFiles.length, 0);
    } finally { app.close(); }
});

test('the shared catalog is loaded before visiting its view and remains cached across other lists and overview timers', async () => {
    const app = await fixture({ listId: '' });
    try {
        const files = app.result().catalogFiles;
        assert.equal(files[0].path, '/books/library-catalog.epub');
        assert.equal(app.result().files.length, 0);
        assert.equal(app.result().loading, false);
        app.update({ listId: 'want-to-read' });
        await app.settle();
        [...app.timers.values()][0]();
        await app.settle();
        assert.equal(app.result().catalogFiles, files);
        assert.equal(app.update({ listId: 'library-catalog' }).files, files);
        await app.settle();
        assert.equal(app.calls.filter(call => call.id === 'library-catalog').length, 1);
    } finally { app.close(); }
});

test('entering a catalog during its background load shares the request and leaving does not discard its result', async () => {
    const app = await fixture({ listId: '', hold: true });
    try {
        assert.equal(app.result().loading, false);
        assert.equal(app.result().catalogFiles.length, 0);
        app.update({ listId: 'library-catalog' });
        await app.settle();
        assert.equal(app.result().loading, true);
        assert.equal(app.pending.filter(item => item.request.id === 'library-catalog').length, 1);
        app.update({ listId: 'want-to-read' });
        await app.settle();
        while (app.pending.length) app.pending.shift().release();
        await app.settle();
        assert.equal(app.result().files[0].path, '/outside/saved.epub');
        const files = app.result().catalogFiles;
        assert.equal(files[0].path, '/books/library-catalog.epub');
        assert.equal(app.update({ listId: 'library-catalog' }).files, files);
        await app.settle();
        assert.equal(app.calls.filter(call => call.id === 'library-catalog').length, 1);
        assert.equal(app.result().loading, false);
    } finally { app.close(); }
});

for (const event of ['focus', 'bookmanager:metadata-saved']) {
    test(`an older catalog request cannot overwrite a newer snapshot after ${event}`, async () => {
        const app = await fixture({ listId: '' });
        try {
            app.hold(true);
            app.revision(2);
            app.emit('scan');
            await app.settle();
            const outdated = app.pending.find(item => item.request.id === 'library-catalog');
            app.revision(3);
            app.emit(event);
            await app.settle();
            app.pending.filter(item => item.request.id === 'library-catalog').at(-1).release();
            await app.settle();
            assert.equal(app.result().catalogFiles[0].title, 'Revision 3');
            outdated.release();
            await app.settle();
            assert.equal(app.result().catalogFiles[0].title, 'Revision 3');
        } finally { app.close(); }
    });
}

test('a background catalog failure leaves other views usable and the catalog view can retry it', async () => {
    const app = await fixture({ listId: 'want-to-read', catalogFailure: true });
    try {
        assert.equal(app.result().files[0].path, '/outside/saved.epub');
        assert.equal(app.result().error, '');
        assert.equal(app.result().loading, false);
        app.update({ listId: 'library-catalog' });
        await app.settle();
        assert.equal(app.result().error, 'reading_lists.load_failed');
        app.failCatalog(false);
        await app.result().refresh();
        await app.settle();
        assert.equal(app.result().error, '');
        assert.equal(app.result().files[0].path, '/books/library-catalog.epub');
    } finally { app.close(); }
});
