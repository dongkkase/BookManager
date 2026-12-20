import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { registerFilenameOptimizerIpc } from './filenameOptimizer/ipc.js';
import { undoRename } from './fsOperations.js';

function webContents() {
    return Object.assign(new EventEmitter(), {
        isDestroyed: () => false,
        send(channel, event) { this.emit(channel, event); },
    });
}

async function fixture(t, names, overrides = {}) {
    const root = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'filename-ipc-')));
    t.after(() => fs.rm(root, { recursive: true, force: true }));
    const sources = names.map(name => path.join(root, name));
    for (const [index, source] of sources.entries()) await fs.writeFile(source, 'book-' + index);

    let handle;
    let sequence = 0;
    const sender = webContents();
    const state = { history: [], syncs: [] };
    const controller = registerFilenameOptimizerIpc({
        ipcMain: {
            handle(channel, handler) {
                assert.equal(channel, 'tools:filenameOptimizer');
                handle = handler;
            },
        },
        loadHistory: () => state.history,
        saveHistory(history) { state.history = history; },
        syncPathChanges(moves) { state.syncs.push(moves); },
        ...overrides,
    });
    t.after(() => controller.dispose());
    const invoke = (action, payload = {}, owner = sender) => handle({ sender: owner }, {
        action, operationId: action + '-' + ++sequence, ...payload,
    });
    async function scan(owner = sender) {
        const result = await invoke('scan', { paths: sources }, owner);
        assert.deepEqual(result.errors, []);
        assert.equal(result.rows.length, sources.length);
        const items = result.rows.map(({ path, newName }) => ({ path, newName }));
        return { ...result, items };
    }
    return { root, sources, sender, state, invoke, scan };
}

test('검사 후 직접 수정한 이름을 확인·적용하고 한 번의 실행 취소로 묶음 전체를 복구한다', async t => {
    const { root, sources, state, sender, invoke, scan } = await fixture(t, ['ㅎㅏㄴㄱㅡㄹ.txt', 'ㄴㅏ.txt']);
    const progress = [];
    sender.on('tools:filenameOptimizer:progress', event => progress.push(event));
    const { scanId, rows, items } = await scan();
    assert.equal(progress.at(-1).operationId, scanId);
    assert.ok(rows.every(row => !('identity' in row) && !('directoryRealPath' in row)));
    const edited = { ...items[1], newName: '나 (수정).txt' };
    const target = path.join(root, edited.newName);
    assert.equal((await invoke('check', { scanId, ...edited })).target, target);
    assert.equal(await fs.readFile(sources[1], 'utf8'), 'book-1');
    const result = await invoke('apply', { operationId: 'edit', scanId, items: [items[0], edited] });
    const moves = [
        { src: sources[0], dest: path.join(root, '한글.txt'), recursive: false },
        { src: sources[1], dest: target, recursive: false },
    ];
    assert.equal(progress.at(-1).operationId, 'edit');
    assert.deepEqual(result.errors, []);
    assert.deepEqual(result.moves, moves);
    assert.deepEqual(state.syncs, [moves]);
    assert.equal(state.history.length, 1);
    assert.ok(result.undoId);
    assert.equal(state.history[0].optimizerId, result.undoId);
    assert.deepEqual(state.history[0].mapping, { [moves[0].dest]: sources[0], [target]: sources[1] });
    assert.equal(await fs.readFile(target, 'utf8'), 'book-1');
    const undone = undoRename(state.history);
    assert.equal(undone.successCount, 2);
    assert.deepEqual(undone.history, []);
    assert.equal(await fs.readFile(sources[0], 'utf8'), 'book-0');
    assert.equal(await fs.readFile(sources[1], 'utf8'), 'book-1');
    assert.equal((await invoke('apply', { scanId, items })).code, 'INVALID');
});

test('검사 소유자와 검사 ID를 확인하고 해제·화면 이동·창 종료 때 세션을 폐기한다', async t => {
    const { sources, sender, state, invoke, scan } = await fixture(t, ['ㅎㅏㄴㄱㅡㄹ.txt']);
    const other = webContents();
    const { scanId, items } = await scan();
    const check = { scanId, ...items[0] };
    assert.equal((await invoke('check', check, other)).code, 'RESCAN');
    assert.equal((await invoke('apply', { scanId, items }, other)).code, 'RESCAN');
    assert.equal((await invoke('check', { ...check, scanId: 'stale' })).code, 'RESCAN');
    await invoke('release', { scanId }, other);
    assert.ok((await invoke('check', check)).target);
    await invoke('release', { scanId });
    assert.equal((await invoke('apply', { scanId, items })).code, 'RESCAN');
    for (const event of ['did-navigate', 'destroyed']) {
        const next = await scan();
        sender.emit(event);
        assert.equal((await invoke('apply', { scanId: next.scanId, items })).code, 'RESCAN');
    }
    assert.deepEqual(state.history, []);
    assert.equal(await fs.readFile(sources[0], 'utf8'), 'book-0');
});

test('검사 범위 밖 경로와 확장자 변경, 중복 원본, 후보 간 충돌은 쓰기 전에 거부한다', async t => {
    const { root, sources, state, invoke, scan } = await fixture(t, ['ㄱㅗㅏㅈㅏ.txt', 'ㄱㅘㅈㅏ.txt']);
    const { scanId, items, rows } = await scan();
    assert.ok(rows.every(row => row.conflict));
    assert.equal((await invoke('apply', { scanId, items })).code, 'EEXIST');
    const apply = next => invoke('apply', { scanId, items: [items[0], next] });
    assert.equal((await apply({ ...items[1], newName: '과자.txt'.normalize('NFD') })).code, 'EEXIST');
    assert.equal((await apply({ ...items[0], newName: '다른.txt' })).code, 'INVALID');
    for (const change of [{ path: path.join(root, 'other.txt') }, { newName: '../outside.txt' }, { newName: 'a.exe' }]) {
        const next = { ...items[1], ...change };
        assert.equal((await invoke('check', { scanId, ...next })).code, 'INVALID');
        assert.equal((await apply(next)).code, 'INVALID');
    }
    assert.deepEqual(state.syncs, []);
    assert.deepEqual(state.history, []);
    assert.equal(await fs.readFile(sources[0], 'utf8'), 'book-0');
    assert.equal(await fs.readFile(sources[1], 'utf8'), 'book-1');
});

test('검사한 뒤 대상이 생기거나 원본이 바뀌면 기존 파일을 보존한다', async t => {
    const { root, sources, state, invoke, scan } = await fixture(t, ['ㄴㅏ.txt', 'ㅎㅏㄴㄱㅡㄹ.txt']);
    const { scanId, items } = await scan();
    const occupied = path.join(root, items[0].newName);
    await fs.writeFile(occupied, 'existing');
    await fs.appendFile(sources[1], ' changed');
    assert.equal((await invoke('check', { scanId, ...items[0] })).code, 'EEXIST');
    const result = await invoke('apply', { scanId, items });
    assert.deepEqual(result.moves, []);
    assert.deepEqual(result.errors.map(error => error.code), ['EEXIST', 'RESCAN']);
    assert.equal(await fs.readFile(occupied, 'utf8'), 'existing');
    assert.equal(await fs.readFile(sources[0], 'utf8'), 'book-0');
    assert.equal(await fs.readFile(sources[1], 'utf8'), 'book-1 changed');
    assert.deepEqual(state.history, []);
});

test('끊어진 대상 링크와 검사 후 심볼릭 링크로 교체된 원본을 건드리지 않는다', {
    skip: process.platform === 'win32',
}, async t => {
    const { root, sources, state, invoke, scan } = await fixture(t, ['ㄴㅏ.txt', 'ㅎㅏㄴㄱㅡㄹ.txt']);
    const { scanId, items } = await scan();
    const occupied = path.join(root, items[0].newName);
    const missing = path.join(root, 'missing');
    const original = path.join(root, 'original.txt');
    await fs.symlink(missing, occupied);
    await fs.rename(sources[1], original);
    await fs.symlink(original, sources[1]);
    const result = await invoke('apply', { scanId, items });
    assert.deepEqual(result.errors.map(error => error.code), ['EEXIST', 'RESCAN']);
    assert.equal(await fs.readlink(occupied), missing);
    assert.equal(await fs.readlink(sources[1]), original);
    assert.equal(await fs.readFile(original, 'utf8'), 'book-1');
    assert.deepEqual(state.history, []);
});

test('다른 창에서 동시에 실행한 변경은 거부하고 작업 완료 후 잠금을 해제한다', async t => {
    const { state, invoke, scan } = await fixture(t, ['ㄴㅏ.txt', 'ㅎㅏㄴㄱㅡㄹ.txt']);
    const other = webContents();
    const first = await scan();
    const second = await scan(other);
    const firstRequest = { scanId: first.scanId, items: first.items.slice(0, 1) };
    const secondRequest = { scanId: second.scanId, items: second.items.slice(1) };
    const pending = invoke('apply', firstRequest);
    assert.equal((await invoke('apply', secondRequest, other)).code, 'BUSY');
    assert.equal((await pending).moves.length, 1);
    assert.equal((await invoke('apply', secondRequest, other)).moves.length, 1);
    assert.equal(state.history.length, 2);
});

test('DB 동기화에 실패하면 파일과 저장한 실행 취소 이력을 함께 복구한다', async t => {
    const { sources, state, invoke, scan } = await fixture(t, ['ㄴㅏ.txt', 'ㅎㅏㄴㄱㅡㄹ.txt'], {
        async syncPathChanges() { throw new Error('database unavailable'); },
    });
    const previous = [{ timestamp: 1, mapping: { b: 'a' } }];
    state.history = previous;
    const { scanId, items } = await scan();
    const result = await invoke('apply', { scanId, items });
    assert.deepEqual(result.moves, []);
    assert.equal(result.rescan, true);
    assert.deepEqual(result.errors.map(error => error.code), ['ROLLED_BACK', 'ROLLED_BACK']);
    assert.deepEqual(state.history, previous);
    assert.equal(await fs.readFile(sources[0], 'utf8'), 'book-0');
    assert.equal(await fs.readFile(sources[1], 'utf8'), 'book-1');
});

test('이력 저장 실패 시 동기화를 실행하지 않고 파일명을 복구한다', async t => {
    const { sources, state, invoke, scan } = await fixture(t, ['ㅎㅏㄴㄱㅡㄹ.txt'], {
        saveHistory() { throw new Error('history unavailable'); },
    });
    const { scanId, items } = await scan();
    const result = await invoke('apply', { scanId, items });
    assert.deepEqual(result.moves, []);
    assert.equal(result.errors[0].code, 'ROLLED_BACK');
    assert.deepEqual(state.syncs, []);
    assert.equal(await fs.readFile(sources[0], 'utf8'), 'book-0');
});

test('원래 경로에 다른 파일이 생기면 복구 과정에서도 덮어쓰지 않고 해당 파일만 별도 안내한다', async t => {
    const { root, sources, invoke, scan } = await fixture(t, ['ㄴㅏ.txt', 'ㅎㅏㄴㄱㅡㄹ.txt'], {
        async syncPathChanges(moves) {
            await fs.writeFile(moves[0].src, 'new file', { flag: 'wx' });
            throw new Error('database unavailable');
        },
    });
    const { scanId, items } = await scan();
    const result = await invoke('apply', { scanId, items });
    assert.equal(result.rescan, true);
    assert.deepEqual(result.errors.map(error => error.code), ['CHECK_DISK', 'ROLLED_BACK']);
    assert.equal(await fs.readFile(sources[0], 'utf8'), 'new file');
    assert.equal(await fs.readFile(path.join(root, items[0].newName), 'utf8'), 'book-0');
    assert.equal(await fs.readFile(sources[1], 'utf8'), 'book-1');
});

test('변경 중 취소하면 진행 중이던 파일까지만 동기화하고 실행 취소 기록을 남긴다', async t => {
    const { sources, state, sender, invoke, scan } = await fixture(t, ['ㄴㅏ.txt', 'ㅎㅏㄴㄱㅡㄹ.txt']);
    const { scanId, items } = await scan();
    sender.once('tools:filenameOptimizer:progress', ({ operationId }) => invoke('cancel', { operationId }));
    const result = await invoke('apply', { scanId, items });
    assert.equal(result.cancelled, true);
    assert.deepEqual(result.errors, []);
    assert.equal(result.moves.length, 1);
    assert.equal(result.moves[0].src, sources[0]);
    assert.deepEqual(state.syncs, [result.moves]);
    assert.deepEqual(state.history[0].mapping, { [result.moves[0].dest]: sources[0] });
    assert.equal(await fs.readFile(sources[1], 'utf8'), 'book-1');
    assert.equal(undoRename(state.history).successCount, 1);
    assert.equal(await fs.readFile(sources[0], 'utf8'), 'book-0');
});

test('최적화 후 파일이 교체되었을 때 실행 취소는 새 파일을 그대로 두고 나머지만 복원한다', async t => {
    const { root, state, invoke, scan } = await fixture(t, ['ㄴㅏ.txt', 'ㅎㅏㄴㄱㅡㄹ.txt']);
    const { scanId, items } = await scan();
    const { moves } = await invoke('apply', { scanId, items });
    await fs.rename(moves[0].dest, path.join(root, 'original.txt'));
    await fs.writeFile(moves[0].dest, 'new content');
    const undo = undoRename(state.history);
    assert.equal(undo.successCount, 1);
    assert.equal(undo.errors.length, 1);
    assert.equal(await fs.readFile(moves[0].dest, 'utf8'), 'new content');
    assert.equal(await fs.readFile(moves[1].src, 'utf8'), 'book-1');
    assert.deepEqual(undo.history.at(-1).mapping, { [moves[0].dest]: moves[0].src });
});
