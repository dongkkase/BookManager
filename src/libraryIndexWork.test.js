import assert from 'node:assert/strict';
import test from 'node:test';
import { emitStatusState } from './statusState.js';
import { currentLibraryWork, stopLibraryWork, updateFolderIndex } from './libraryIndexWork.js';
import { acceptsWorkUpdate, canCancelWork, matchesLibraryRequest, workProgress } from './appLockState.js';

test('인덱스 시작·중단 중 재진입을 막고 완료 이후 이전 요청의 응답을 무시한다', async () => {
    let finish;
    let starts = 0;
    let stops = 0;
    const api = {
        updateFolderIndex: () => {
            starts += 1;
            return new Promise(resolve => { finish = resolve; });
        },
        stopTask: task => {
            assert.equal(task, 'folder:updateIndex');
            stops += 1;
        },
    };
    for (const metadataOnly of [false, true]) {
        const operation = updateFolderIndex(api, ['/sample'], { metadataOnly });
        const session = currentLibraryWork();
        assert.equal(session.libraryPhase, metadataOnly ? 'metadata' : 'indexing');
        assert.equal(matchesLibraryRequest(session.requestId, session), true);
        assert.equal(matchesLibraryRequest(session.requestId + 1, session), false);
        await Promise.all([stopLibraryWork(api), stopLibraryWork(api)]);
        assert.equal(currentLibraryWork().phase, 'cancelling');
        assert.equal((await updateFolderIndex(api, [], {})).cancelled, true);
        finish({ cancelled: true });
        await operation;
        assert.equal(currentLibraryWork(), null);
        assert.equal(matchesLibraryRequest(null, session), false);
    }
    assert.equal(starts, 2);
    assert.equal(stops, 2);
});

test('실패 후 요청 잠금이 남지 않는다', async () => {
    const api = { updateFolderIndex: async () => { throw new Error('read failure'); } };
    await assert.rejects(updateFolderIndex(api, [], {}), /read failure/);
    assert.equal(currentLibraryWork(), null);
});

test('권한이 있는 작업만 중단할 수 있으며 먼저 도착한 종료 상태를 뒤늦은 진행률로 덮지 않는다', () => {
    assert.equal(canCancelWork('metadata', { phase: 'executing' }), false);
    assert.equal(canCancelWork('organizer', { phase: 'analyzing' }), false);
    assert.equal(canCancelWork('organizer', { phase: 'executing' }), true);
    assert.equal(canCancelWork('renamer', { phase: 'analyzing', canCancel: true }), true);
    assert.equal(canCancelWork('tools', { phase: 'executing', canCancel: false }), false);
    assert.equal(canCancelWork('folder', { phase: 'executing', task: 'folder:libraryMove' }), false);
    assert.equal(canCancelWork('tools', { phase: 'cancelling', canCancel: true }), false);
    assert.equal(acceptsWorkUpdate({ phase: 'cancelling' }, { phase: 'executing' }), false);
    assert.equal(acceptsWorkUpdate({ sequence: 10 }, { sequence: 9 }), false);
    assert.equal(acceptsWorkUpdate({ requestId: 3 }, { requestId: 1, phase: 'idle' }), false);
    assert.equal(acceptsWorkUpdate({ requestId: 1 }, { requestId: 3, phase: 'executing' }), true);
    assert.equal(acceptsWorkUpdate({ requestId: 3, phase: 'idle' }, { requestId: 3, phase: 'executing' }), false);
    assert.equal(workProgress({ total: 0 }), null);
    assert.equal(workProgress({ indeterminate: true, progress: 14 }), null);
    assert.equal(workProgress({ total: 23, progress: 0 }), 0);
    assert.equal(workProgress({ progress: 102 }), 100);
});

test('같은 처리 단계 안에서도 수집 중단과 다음 요청은 프레임을 기다리지 않고 알린다', () => {
    const events = [];
    const frames = [];
    const savedWindow = globalThis.window;
    const savedEvent = globalThis.CustomEvent;
    globalThis.window = {
        dispatchEvent(event) { events.push(event.detail); },
        requestAnimationFrame(callback) { return frames.push(callback); },
    };
    globalThis.CustomEvent = class CustomEvent {
        constructor(type, options) {
            this.type = type;
            this.detail = options.detail;
        }
    };
    try {
        const work = { task: 'folder:updateIndex', libraryPhase: 'metadata', phase: 'executing', requestId: 1 };
        const send = patch => emitStatusState('folder', { ...work, ...patch });
        send({});
        send({ progress: 12 });
        send({ phase: 'cancelling' });
        send({ phase: 'idle' });
        send({ requestId: 2 });
        send({ requestId: 2, progress: 8 });
        send({ requestId: 2, progress: 21 });
        assert.deepEqual(events.map(item => item.phase), ['executing', 'cancelling', 'idle', 'executing']);
        assert.equal(frames.length, 1);
        frames[0]();
        assert.deepEqual(events.map(item => item.progress), [0, 0, 0, 0, 21]);
    } finally {
        if (savedWindow === undefined) delete globalThis.window;
        else globalThis.window = savedWindow;
        if (savedEvent === undefined) delete globalThis.CustomEvent;
        else globalThis.CustomEvent = savedEvent;
    }
});

test('중단 요청 실패 시 같은 인덱스의 잠금을 유지하고 다시 요청할 수 있다', async () => {
    let finish;
    let stops = 0;
    const api = {
        updateFolderIndex: () => new Promise(resolve => { finish = resolve; }),
        stopTask: async () => {
            stops += 1;
            if (stops === 1) return { success: false };
            if (stops === 2) throw new Error('offline');
            return { success: true };
        },
    };
    const run = updateFolderIndex(api, ['/sample'], { metadataOnly: true });
    try {
        const session = currentLibraryWork();
        await assert.rejects(stopLibraryWork(api), /task_cancel_not_found/);
        assert.equal(session.phase, 'executing');
        await assert.rejects(stopLibraryWork(api), /offline/);
        assert.equal(currentLibraryWork(), session);
        assert.equal(session.phase, 'executing');
        await Promise.all([stopLibraryWork(api), stopLibraryWork(api)]);
        assert.equal(stops, 3);
        assert.equal(session.phase, 'cancelling');
    } finally {
        finish({ cancelled: true });
        await run;
    }
    assert.equal(currentLibraryWork(), null);
});

test('이전 중단 응답은 다음 인덱스의 진행 상태를 바꾸지 않는다', async () => {
    let finish;
    let confirm;
    const api = {
        updateFolderIndex: () => new Promise(resolve => { finish = resolve; }),
        stopTask: () => new Promise(resolve => { confirm = resolve; }),
    };
    const first = updateFolderIndex(api, ['/first'], {});
    const pending = stopLibraryWork(api);
    finish({ success: true });
    await first;
    const second = updateFolderIndex(api, ['/second'], {});
    try {
        confirm({ success: false });
        await pending;
        assert.equal(currentLibraryWork().phase, 'executing');
    } finally {
        finish({ success: true });
        await second;
    }
});
