import assert from 'node:assert/strict';
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, renameSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

export async function checkFolderRefresh({ step, folder, db, library, epub }) {
    const here = join(folder, 'refresh-test');
    const retained = join(here, 'f5-keep.txt');
    const renamed = join(here, 'f5-leave.txt');
    const hidden = join(here, '.away');
    const child = join(here, 'nested');
    const deep = join(child, 'f5-deep.txt');
    const key = name => step('organize-keys-' + name);
    const saved = path => db.prepare('SELECT size FROM files WHERE path=?').get(library.normalizeFilePath(path))?.size;
    const listed = path => db.prepare('SELECT size FROM dup_target_index WHERE full_path=?').get(library.normalizeFilePath(path))?.size;
    mkdirSync(here, { mode: 0o700 });
    for (const path of [retained, renamed]) {
        writeFileSync(path, 'sample');
        const { size, mtimeMs } = statSync(path);
        await library.upsertFileInfo({ path, size, mtime: mtimeMs, title: path === retained ? 'f5-keep' : 'f5-leave' });
    }
    await key('all');
    const catalog = await step('organize-rescan');
    // These entries only exist on disk. Browsing must not register them.
    const live = join(here, 'f5-live.txt');
    const preview = join(here, 'preview');
    writeFileSync(live, 'live');
    mkdirSync(preview);
    writeFileSync(join(preview, '.hidden'), '123');
    writeFileSync(join(preview, 'other.bin'), '45');
    const initial = await key('refresh-folder');
    assert.equal(initial.count, 4);
    assert.ok(initial.controls.inFolder);
    assert.deepEqual(initial.folderTotals, [1, 5, 21]);
    assert.equal(initial.stats[0], catalog.stats[0]);
    assert.equal(saved(live), undefined);
    assert.equal(listed(live), undefined);
    assert.equal((await key('refresh-search')).count, 3);
    assert.equal((await key('refresh-folder')).count, 4);
    assert.equal((await key('ctrl-a')).controls.selection, 4);
    renameSync(live, join(here, '.gone'));
    renameSync(preview, join(here, '.old-preview'));

    mkdirSync(child);
    writeFileSync(deep, 'new');
    renameSync(renamed, hidden);
    writeFileSync(join(here, 'extra.txt'), 'else');
    writeFileSync(retained, 'updated-contents');
    for (const command of ['bar-rescan', 'f5']) {
        const direct = await key(command);
        assert.ok(direct.controls.inFolder);
        assert.equal(direct.count, 3);
        assert.equal(direct.controls.selection, 1);
        assert.equal(saved(retained), statSync(retained).size);
        assert.equal(listed(retained), statSync(retained).size);
        assert.equal(saved(renamed), 6);
        assert.equal(listed(renamed), undefined);
        assert.equal(saved(deep), undefined);
    }

    const search = await key('refresh-search');
    assert.equal(search.count, 1);
    assert.equal((await key('ctrl-a')).controls.selection, 1);
    renameSync(hidden, renamed);
    const sub = await key('f5');
    assert.ok(sub.controls.inFolder && sub.controls.localQuery);
    assert.equal(sub.count, 3);
    assert.equal(sub.controls.selection, 1);
    assert.equal(listed(renamed), 6);
    assert.equal(saved(deep), 3);
    await key('refresh-folder');
    const openTreeRename = async () => {
        assert.equal((await key('bar-tree-selected-context')).controls.menu, 'folder-context');
        const { rename } = (await key('bar-context-name')).controls;
        assert.equal(rename.returnToTree, true);
        assert.equal(rename.value, 'refresh-test');
        assert.equal(rename.selected, true);
    };
    const treeFocus = async () => {
        const { sidebar, menu } = (await key('bar-leave')).controls;
        assert.equal(menu, 'none');
        assert.ok(Number.isInteger(sidebar.treeIndex));
        assert.equal(sidebar.treeIndex, sidebar.treeSelected);
    };
    await openTreeRename();
    await key('escape');
    await treeFocus();
    await openTreeRename();
    await step('organize-enter');
    await treeFocus();
    await openTreeRename();
    assert.deepEqual((await step('organize-files-folder-name')).rename, [1, 1, 0]);
    await step('organize-enter');
    await treeFocus();
    const moved = join(folder, 'refresh-test.02', 'nested', 'f5-deep.txt');
    assert.equal(saved(moved), 3);
    assert.equal(saved(deep), undefined);
    await step('organize-key-undo');
    await treeFocus();
    assert.equal(saved(deep), 3);
    assert.equal(saved(moved), undefined);
    await key('refresh-folder');
    await key('context-folder');
    const request = await key('bar-context-move');
    assert.deepEqual(request.moves, [1, 0, 0]);
    const arrived = await step('organize-files-move-apply');
    assert.equal(arrived.folderName, 'nested');
    assert.equal(arrived.controls.selection, 0);
    assert.equal(saved(join(folder, 'nested', 'f5-deep.txt')), 3);
    assert.equal((await key('bar-nav-back')).folderName, 'refresh-test');
    await step('organize-key-undo');
    assert.equal(saved(deep), 3);

    // A displayed folder gains covers without opening it or writing the index.
    await key('refresh-folder');
    const cards = async () => new Map((await key('visible-cards')).folderCards);
    const fresh = join(here, '00-incoming');
    const first = join(fresh, '01.epub');
    await cards();
    mkdirSync(fresh);
    await cards();
    assert.equal((await cards()).get('00-incoming'), 0);
    // A copy may create the entry before a valid cover can be read.
    writeFileSync(first, '');
    assert.equal((await cards()).get('00-incoming'), 0);
    // Let the real two-second timer run. Reading the count must not ask
    // the folder or the thumbnail cache to refresh.
    await key('watch-cards');
    writeFileSync(first, readFileSync(epub));
    let count;
    for (let attempt = 0; attempt < 3; attempt++) {
        await new Promise(resolve => setTimeout(resolve, 2200));
        count = new Map((await key('read-cards')).folderCards).get('00-incoming');
        if (count === 1) break;
    }
    assert.equal(count, 1);
    mkdirSync(join(fresh, 'part'));
    for (const name of ['02.epub', '03.epub']) copyFileSync(epub, join(fresh, 'part', name));
    assert.equal((await cards()).get('00-incoming'), 3);
    const third = join(fresh, 'part', '03.epub');
    renameSync(third, third + '.disabled');
    assert.equal((await cards()).get('00-incoming'), 2);
    renameSync(third + '.disabled', third);
    assert.equal((await cards()).get('00-incoming'), 3);
    assert.equal(saved(first), undefined);
    assert.equal(listed(first), undefined);
    await key('context-folder');
    assert.deepEqual((await key('bar-context-move')).moves, [1, 0, 0]);
    assert.equal((await step('organize-files-move-apply')).folderName, '00-incoming');
    const destination = join(folder, '00-incoming', '01.epub');
    assert.equal(saved(destination), statSync(epub).size);
    assert.equal(listed(destination), statSync(epub).size);
    await step('organize-key-undo');
    assert.equal(saved(first), statSync(epub).size);
    assert.equal(saved(destination), undefined);
    await key('dashboard');
    await checkMoveHistory({ step, key, folder, library, epub });
    console.log('폴더 갱신 · 등록 전 목록·집계·검색, 경로 옆 새로고침과 F5, 선택 복원, 사라진 책의 복귀와 하위 경로 범위를 확인했습니다.');
}

async function checkDiskContext({ step, key, folder, library, epub, source }) {
    const file = join(source, 'Direct 01.epub');
    const renamed = join(source, '바꾼 이름.epub');
    const child = join(source, 'refresh-test');
    const bucket = join(folder, '..', 'rust', 'mock-trash');
    const db = library.getConnection();
    const stored = path => db.prepare('SELECT rating FROM files WHERE path=?').get(library.normalizeFilePath(path));
    mkdirSync(child);
    const nested = join(child, 'nested');
    mkdirSync(nested);
    writeFileSync(join(nested, 'deep.txt'), 'nested sample');
    writeFileSync(join(child, 'keep.txt'), 'sample');
    copyFileSync(epub, file);
    await key('move-source');
    const context = await key('context-epub');
    const actions = context.controls.sidebar.actions;
    for (const id of [1, 14, 101001, 101002, 101003, 101004, 101005, 101006]) {
        assert.ok(actions.includes('option-' + id));
    }
    assert.equal((await key('bar-context-location')).controls.requested, true);
    await step('appearance-english');
    const large = (await key('context-epub')).controls.context;
    assert.ok(large.parent[1] >= 7 && large.parent[1] + large.parent[3] <= large.height - 7);
    if (large.extent > 0) {
        assert.ok(Math.abs((await key('drag-context-scroll')).controls.scroll - large.extent) <= 1);
    }
    assert.equal((await key('bar-context-location')).controls.requested, true);
    await step('appearance-korean');
    await key('context-epub');
    assert.equal((await key('bar-context-rating')).controls.menu, 'rating');
    await key('escape');
    assert.equal(stored(file), undefined);

    const state = path => db.prepare('SELECT status FROM reading_states WHERE file_path=?')
        .get(library.normalizeFilePath(path))?.status;
    const readStates = () => [file, join(child, 'keep.txt'), join(nested, 'deep.txt')].map(state);
    for (const [type, read, cleared] of [
        ['epub', ['completed', undefined, undefined], ['unread', undefined, undefined]],
        ['folder', ['unread', 'completed', 'completed'], ['unread', 'unread', 'unread']],
    ]) {
        await key('context-' + type);
        await key('bar-context-read');
        assert.deepEqual(readStates(), read);
        await key('context-' + type);
        await key('bar-context-reset');
        assert.deepEqual(readStates(), cleared);
    }
    assert.equal(stored(file), undefined);
    assert.equal(stored(join(nested, 'deep.txt')), undefined);

    await key('context-epub');
    assert.deepEqual((await key('bar-context-name')).rename, [1, 0, 0]);
    await step('organize-files-set');
    await step('organize-enter');
    assert.ok(!existsSync(file) && existsSync(renamed));
    assert.equal(state(renamed), 'unread');
    assert.equal(state(file), undefined);
    assert.equal((await key('bar-leave')).controls.selection, 1);
    await key('context-epub');
    assert.equal((await key('bar-context-undo')).controls.selection, 1);
    assert.ok(existsSync(file) && !existsSync(renamed));
    assert.deepEqual((await step('organize-key-delete')).deletion, [1, 0, 0, 0]);
    await key('escape');
    assert.ok(existsSync(file));

    await key('context-folder');
    assert.deepEqual((await key('bar-context-name')).rename, [1, 0, 0]);
    await step('organize-files-folder-name');
    await step('organize-enter');
    assert.ok(existsSync(child + '.02'));
    assert.equal(state(join(child + '.02', 'nested', 'deep.txt')), 'unread');
    await step('organize-key-undo');
    assert.ok(existsSync(child));
    assert.deepEqual(readStates(), ['unread', 'unread', 'unread']);
    await key('context-epub');
    await key('bar-context-series');
    await step('organize-files-move-apply');
    assert.ok(existsSync(join(source, 'Direct', 'Direct 01.epub')));
    await step('organize-key-undo');
    assert.ok(!existsSync(join(source, 'Direct')));
    await key('context-epub');
    assert.deepEqual((await key('bar-context-move')).moves, [1, 0, 0]);
    const arrived = await step('organize-files-move-apply');
    const destination = join(folder, 'move-source');
    assert.equal(arrived.folderPath, destination);
    assert.ok(stored(join(destination, 'Direct 01.epub')));
    assert.equal((await key('bar-nav-back')).folderPath, source);
    await step('organize-key-undo');
    assert.ok(existsSync(file));

    await key('context-epub');
    await key('bar-context-refresh');
    assert.ok(stored(file));
    await key('context-epub');
    assert.equal((await key('bar-context-rating')).controls.ratingScore, 0);
    const beforeRating = readFileSync(file);
    for (let i = 0; i < 6; i++) await key('right');
    await step('organize-enter');
    assert.equal(Number(stored(file).rating), 7);
    await key('context-epub');
    assert.equal((await key('bar-context-rating')).controls.ratingScore, 7);
    await key('escape');
    // Leave just the intended child folder under the test cursor.
    const backup = join(folder, '..', 'disk-rating-backup');
    renameSync(join(source, 'bak'), backup);
    const originals = readdirSync(backup);
    assert.equal(originals.length, 1);
    assert.deepEqual(readFileSync(join(backup, originals[0])), beforeRating);
    await key('move-source');
    for (const [kind, path, name, left] of [['epub', file, 'Direct 01.epub', 1], ['folder', child, 'refresh-test', 0]]) {
        await key('context-' + kind);
        assert.deepEqual((await key('bar-context-trash')).deletion, [1, 0, 0, 0]);
        assert.ok(existsSync(path));
        assert.equal((await key('tab')).controls.control, 'delete-apply');
        await step('organize-enter');
        const remaining = await key('bar-leave');
        assert.equal(remaining.count, left);
        assert.equal(remaining.controls.selection, left);
        assert.ok(!existsSync(path) && existsSync(join(bucket, name)));
    }
    assert.equal(readFileSync(join(bucket, 'refresh-test', 'keep.txt'), 'utf8'), 'sample');
    await key('dashboard');
}

async function checkMoveHistory({ step, key, folder, library, epub }) {
    const source = join(folder, 'working', 'move-source');
    const incoming = join(source, 'Incoming');
    mkdirSync(source, { recursive: true });
    await checkDiskContext({step, key, folder, library, epub, source});
    mkdirSync(incoming);
    copyFileSync(epub, join(incoming, 'part.epub'));
    const check = async name => {
        const destination = join(folder, name);
        const moved = await step('organize-files-move-apply');
        assert.equal(moved.folderPath, destination);
        assert.equal(moved.canGoBack, true);
        assert.equal((await key('bar-nav-back')).folderPath, source);
        assert.equal((await key('bar-nav-forward')).folderPath, destination);
        assert.equal((await key('bar-nav-back')).folderPath, source);
        await step('organize-key-undo');
        await key('dashboard');
    };
    // The disk-only parent has no catalog ID after a fresh snapshot.
    await key('move-source');
    await key('context-folder');
    await key('bar-context-move');
    await check('Incoming');

    // Moving an individual registered book must also retain its parent.
    for (const name of ['move-one.epub', 'kept.txt']) {
        const path = join(source, name);
        if (name.endsWith('.epub')) copyFileSync(epub, path);
        else writeFileSync(path, 'stay');
        const {size, mtimeMs} = statSync(path);
        await library.upsertFileInfo({path, size, mtime: mtimeMs, title: name});
    }
    await key('all');
    await step('organize-rescan');
    await key('move-source');
    await step('organize-files-move-book');
    await check('move-source');
}
