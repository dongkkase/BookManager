import assert from 'node:assert/strict';
import { copyFileSync, mkdirSync, readFileSync, renameSync, statSync, writeFileSync } from 'node:fs';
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

async function checkMoveHistory({ step, key, folder, library, epub }) {
    const source = join(folder, 'working', 'move-source');
    const incoming = join(source, 'Incoming');
    mkdirSync(incoming, { recursive: true });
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
