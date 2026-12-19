import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { resolveMetadataDropPaths } from './dropPolicy.js';
import { metadataQueueAddition } from './metadataQueue.js';
import { beginPathAnalysis } from './statusState.js';

function fixture(tab, options = {}) {
    const filename = { organizer: 'OrganizerTab', renamer: 'RenamerTab', metadata: 'MetadataTab' }[tab];
    const source = readFileSync(new URL(`./tabs/${filename}.jsx`, import.meta.url), 'utf8');
    const analyzeStart = source.indexOf('const analyzePaths =');
    const analyzeEnd = source.indexOf('const handleSelectFiles =', analyzeStart);
    const clearStart = source.indexOf('const handleClear =');
    const clearEnd = source.indexOf('\n  useEffect(', clearStart);
    const actionStart = source.indexOf('const handleAppAction =');
    const actionEnd = source.indexOf("window.addEventListener('bookmanager:action'", actionStart);
    assert.ok(analyzeStart >= 0 && analyzeEnd > analyzeStart && clearEnd > clearStart && actionEnd > actionStart);
    const callbacks = source.slice(analyzeStart, analyzeEnd) + source.slice(clearStart, clearEnd) + source.slice(actionStart, actionEnd);
    const oldItem = { id: 'old', filepath: '/books/old.cbz', metadata: { Title: 'Edited title' } };
    const state = {
        fileList: [oldItem], expandedItems: new Set(['old']), selectedItemId: 'old', selectedItemIds: ['old'],
        selectedArchiveId: 'old', selectedEntryId: 'old-entry', coverPreview: 'old-cover', innerPreview: 'old-preview',
        selectedFileId: 'old', selectedGroup: 'old-group', collapsedGroups: new Set(['old-group']),
        batchMetadataByFileId: { old: {} }, epubImagesByFilePath: { '/books/old.cbz': [] },
        publisherOptions: ['Old publisher'], skippedFiles: ['old-skip'],
    };
    let finish;
    let fail;
    const pending = new Promise((resolve, reject) => { finish = resolve; fail = reject; });
    let settled;
    const done = new Promise(resolve => { settled = resolve; });
    const calls = { analyze: [], selectionsCleared: 0, errors: [] };
    const dependencies = {
        useCallback: callback => callback,
        beginPathAnalysis,
        fileList: state.fileList,
        metadataQueueAddition: (current, incoming) => metadataQueueAddition(current, incoming, options.platform),
        window: { electronAPI: new Proxy({}, { get: () => async paths => { calls.analyze.push(paths); return pending; } }) },
        config: {}, language: 'ko', runtimePlatform: '', renameOptions: {}, renamerBatchOptions: {},
        defaultLanguageISO: 'ko', isWorking: Boolean(options.isWorking), t: key => key,
        hydrateOrganizerItem: item => item,
        assignOrganizerSeriesOutputPaths: items => items,
        groupOrganizerItems: items => items,
        refreshRenamerItem: item => item,
        isTxtMetadataItem: () => false,
        uniqueSelectOptions: items => [...new Set(items)],
        rememberSeriesGroupOptions: () => {},
        showToast: message => calls.errors.push(message),
        clearVolumeSelection: () => { calls.selectionsCleared += 1; },
        previewRequestRef: { current: { cover: 1, inner: 1 } },
        renameRequestRef: { current: false },
        coverLoadRequestsRef: { current: new Map([['old', true]]) },
    };
    for (const setter of new Set(callbacks.match(/\bset[A-Z]\w+/g))) {
        const key = setter[3].toLowerCase() + setter.slice(4);
        dependencies[setter] = update => {
            state[key] = typeof update === 'function' ? update(state[key]) : update;
            if (setter === 'setIsWorking' && update === false) settled();
        };
    }
    const handlers = new Function(...Object.keys(dependencies), `${callbacks}\nreturn { handleAppAction };`)(...Object.values(dependencies));
    return {
        state, calls, oldItem, dependencies,
        action: detail => handlers.handleAppAction({ detail: { action: 'drop-paths', activeTab: tab, paths: ['/books/new.cbz'], ...detail } }),
        finish: async (items = [{ id: 'new', filepath: '/books/new.cbz' }]) => { finish({ items }); await done; },
        cancel: async () => { finish({ cancelled: true }); await done; },
        fail: async () => { fail(new Error('Analysis failed')); await done; },
    };
}

for (const tab of ['organizer', 'renamer', 'metadata']) {
    test(`${tab}: 위쪽 드롭은 전체 비우기를 실행하고 새 목록을 추가한다`, async () => {
        const value = fixture(tab);
        value.action({ dropMode: 'replace' });
        assert.deepEqual(value.state.fileList, tab === 'metadata' ? [value.oldItem] : []);
        assert.deepEqual(value.calls.analyze, [['/books/new.cbz']]);
        if (tab === 'organizer') {
            assert.equal(value.state.expandedItems.size, 0);
            assert.deepEqual(value.state.selectedItemIds, []);
            assert.equal(value.calls.selectionsCleared, 1);
        } else if (tab === 'renamer') {
            assert.equal(value.state.selectedArchiveId, null);
            assert.equal(value.state.coverPreview, '');
            assert.equal(value.state.innerPreview, '');
            assert.equal(value.dependencies.previewRequestRef.current.cover, 2);
        } else {
            await value.finish();
            assert.equal(value.state.selectedFileId, 'new');
            assert.deepEqual(value.state.batchMetadataByFileId, {});
            assert.deepEqual(value.state.epubImagesByFilePath, {});
            assert.equal(value.state.collapsedGroups.size, 0);
            assert.equal(value.dependencies.coverLoadRequestsRef.current.size, 0);
        }
        if (tab !== 'metadata') await value.finish();
        assert.deepEqual(value.state.fileList.map(item => item.filepath), ['/books/new.cbz']);
        assert.deepEqual(value.calls.errors, []);
    });

    test(`${tab}: 아래쪽 드롭과 기존 목록 전달은 이전 파일과 편집 내용을 유지한다`, async () => {
        for (const detail of [{ dropMode: 'append' }, {}, { action: 'load-paths', dropMode: 'replace' }]) {
            const value = fixture(tab);
            value.action(detail);
            assert.equal(value.state.fileList[0], value.oldItem);
            await value.finish();
            assert.deepEqual(value.state.fileList.map(item => item.filepath), ['/books/old.cbz', '/books/new.cbz']);
            assert.equal(value.state.fileList[0].metadata.Title, 'Edited title');
            assert.deepEqual(value.calls.errors, []);
        }
    });

    test(`${tab}: 작업 중이거나 빈 경로·다른 탭 요청이면 기존 목록을 비우지 않는다`, () => {
        for (const detail of [{ paths: [] }, { paths: undefined }, { activeTab: 'other' }]) {
            const value = fixture(tab);
            value.action({ dropMode: 'replace', ...detail });
            assert.deepEqual(value.state.fileList, [value.oldItem]);
            assert.deepEqual(value.calls.analyze, []);
        }
        const busy = fixture(tab, { isWorking: true });
        busy.action({ dropMode: 'replace' });
        assert.deepEqual(busy.state.fileList, [busy.oldItem]);
        assert.deepEqual(busy.calls.analyze, []);
    });

    test(`${tab}: 분석을 시작한 프레임에 다시 놓아도 목록 교체와 중복 실행을 막는다`, async () => {
        const value = fixture(tab);
        value.action({ dropMode: 'append' });
        value.action({ dropMode: 'replace' });
        assert.deepEqual(value.state.fileList, [value.oldItem]);
        assert.deepEqual(value.calls.analyze, [['/books/new.cbz']]);
        await value.finish();
        assert.deepEqual(value.state.fileList.map(item => item.filepath), ['/books/old.cbz', '/books/new.cbz']);
    });

    test(`${tab}: 교체 분석 결과가 비거나 실패해도 이전 목록을 되살리지 않는다`, async () => {
        for (const fail of [false, true]) {
            const value = fixture(tab);
            value.action({ dropMode: 'replace' });
            if (fail) await value.fail();
            else await value.finish([]);
            assert.deepEqual(value.state.fileList, []);
            assert.equal(value.state.isWorking, false);
            assert.equal(value.calls.errors.length, fail ? 1 : 0);
        }
    });
}

test('metadata: 교체 분석 중 작업 중단은 이전 선택과 편집 내용을 보존하고 작업 잠금을 해제한다', async () => {
    const value = fixture('metadata');
    value.action({ dropMode: 'replace' });
    await value.cancel();
    assert.equal(value.state.isWorking, false);
    assert.equal(value.state.taskPhase, 'idle');
    assert.equal(value.state.selectedFileId, 'old');
    assert.deepEqual(value.state.fileList, [value.oldItem]);
    assert.deepEqual(value.state.batchMetadataByFileId, { old: {} });
    assert.equal(value.dependencies.coverLoadRequestsRef.current.size, 1);
    assert.equal(value.state.statusMessage, 'msg_cancelled');
});

test('metadata: 다시 추가한 경로는 원본 초안, 체크와 이전 검색값을 유지한다', async () => {
    const value = fixture('metadata');
    value.oldItem.checked = false;
    value.state.batchMetadataByFileId.old = { Title: 'Pending' };
    value.action({ dropMode: 'append' });
    await value.finish([{ id: 'old', filepath: '/books/old.cbz', metadata: { Title: 'File' }, checked: true }]);
    assert.deepEqual(value.state.fileList, [value.oldItem]);
    assert.equal(value.state.fileList[0].checked, false);
    assert.equal(value.state.fileList[0].metadata.Title, 'Edited title');
    assert.deepEqual(value.state.batchMetadataByFileId.old, { Title: 'Pending' });
});

test('metadata: 개별 추가한 1권을 폴더 전체로 다시 받으면 기존 1권을 선택하고 나머지 권만 추가한다', async () => {
    const group = '마린블루스';
    const folder = '/books/' + group;
    const files = ['1 01', '1 02', '1 03', '2 01', '2 02', '2.5 01', '2.5 02']
        .map(number => folder + '/마린블루스 시즌' + number + '권.cbz');
    const value = fixture('metadata', { platform: 'MacIntel' });
    const [first] = resolveMetadataDropPaths({ files: [files[0]] }, 'no');
    Object.assign(value.oldItem, { filepath: first, checked: false, group, coverDataUrl: 'existing-cover' });
    value.state.batchMetadataByFileId.old = { Title: '일괄 초안' };
    const paths = resolveMetadataDropPaths({ files: [files[1]] }, 'yes');
    value.action({ dropMode: 'append', paths });
    assert.deepEqual(value.calls.analyze, [[folder]]);
    await value.finish(files.map(file => {
        const filepath = file.normalize('NFD');
        return { filepath, id: filepath, group: group.normalize('NFD'), checked: true, metadata: { Title: '분석 결과' } };
    }));
    assert.deepEqual(value.state.fileList.map(item => item.filepath.normalize('NFC')), files);
    assert.equal(value.state.fileList[0], value.oldItem);
    assert.equal(value.state.selectedFileId, value.oldItem.id);
    assert.equal(value.state.fileList[0].metadata.Title, 'Edited title');
    assert.equal(value.state.fileList[0].coverDataUrl, 'existing-cover');
    assert.equal(value.state.fileList.filter(item => item.checked).length, 6);
    assert.equal(value.state.batchMetadataByFileId[value.state.selectedFileId].Title, '일괄 초안');
    assert.deepEqual([...new Set(value.state.fileList.map(item => item.group))], [group]);
});
