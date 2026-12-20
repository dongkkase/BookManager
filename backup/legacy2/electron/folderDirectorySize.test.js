import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { readDirectorySize, readDirectoryTotals } from './folderDirectorySize.js';
import { inspectFolderFile, scanFolder } from './tasks/folderScanTask.js';
import { mergeFolderFilePreservingCover } from '../src/hooks/useFolderScan.js';
import { summarizeFolderContents } from '../src/folderSelectionState.js';
import { sortFolderFiles } from '../src/folderViewState.js';

function fixture(t) {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-directory-size-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    fs.mkdirSync(path.join(root, 'Folder 2'));
    fs.mkdirSync(path.join(root, 'Folder 1', 'Nested'), { recursive: true });
    fs.mkdirSync(path.join(root, 'Folder 1', '.hidden'));
    fs.writeFileSync(path.join(root, 'Root.cbz'), 'root');
    fs.writeFileSync(path.join(root, 'Folder 1', 'Book.cbz'), 'book');
    fs.writeFileSync(path.join(root, 'Folder 1', 'Notes.bin'), 'notes');
    fs.writeFileSync(path.join(root, 'Folder 1', 'Nested', 'Deep.cbz'), 'deep');
    fs.writeFileSync(path.join(root, 'Folder 1', '.hidden', 'Data'), 'hidden');
    return root;
}

test('폴더 용량은 숨김 폴더와 미지원 확장자도 합산하고 심볼릭 링크를 따라가지 않는다', async t => {
    const root = fixture(t);
    fs.symlinkSync(root, path.join(root, 'Folder 1', 'Cycle'), 'junction');
    assert.equal(await readDirectorySize(path.join(root, 'Folder 1')), 19);
    assert.equal(await readDirectorySize(path.join(root, 'Folder 2')), 0);
});

for (const quickListOnly of [false, true]) {
    for (const includeSubfolders of [false, true]) {
        test(`폴더 합산은 파일 표시 범위를 유지하고 크기순 정렬에 반영된다 (quick=${quickListOnly}, recursive=${includeSubfolders})`, async t => {
            const root = fixture(t);
            const events = [];
            const options = { quickListOnly, includeSubfolders, includeDirectories: true, skipArchiveExtraction: true };
            const before = await scanFolder(root, options);
            const rows = await scanFolder(root, {
                ...options, calculateDirectorySizes: true, reportFileReady: true, resultCacheKey: 'size-fixture',
            }, { sender: { isDestroyed: () => false, send: (channel, data) => events.push({ channel, data }) } });
            assert.deepEqual(rows.map(row => row.path), before.map(row => row.path));
            const directories = rows.filter(row => row.isDirectory);
            assert.deepEqual(directories.map(row => [row.name, row.size]), [['Folder 1', 19], ['Folder 2', 0]]);
            assert.deepEqual(directories.map(row => row.recursiveFileCount), [4, 0]);
            assert.deepEqual(summarizeFolderContents(rows), { folderCount: 2, fileCount: 5, totalBytes: 23, pending: false });
            assert.deepEqual(sortFolderFiles(rows, 'size').slice(0, 2).map(row => row.name), ['Folder 2', 'Folder 1']);
            assert.deepEqual(sortFolderFiles(rows, 'size', 'desc').slice(0, 2).map(row => row.name), ['Folder 1', 'Folder 2']);
            const ready = events.filter(event => event.channel === 'folder:fileReady');
            assert.deepEqual(ready.slice(-2).map(event => event.data.file), directories);
            assert.ok(ready.every(event => event.data.cacheKey === 'size-fixture'));
            assert.deepEqual(events.find(event => event.channel === 'scan-complete').data.files, rows);

            const metadata = await scanFolder(root, { ...options, calculateDirectorySizes: false });
            const metadataDirectory = metadata.find(row => row.path === directories[0].path);
            assert.equal(Object.hasOwn(metadataDirectory, 'size'), false);
            const merged = mergeFolderFilePreservingCover(directories[0], metadataDirectory);
            assert.equal(merged.size, 19);
            assert.equal(merged.recursiveFileCount, 4);
            const preview = await inspectFolderFile(path.join(root, 'Folder 2'));
            assert.equal(Object.hasOwn(preview, 'size'), false);
            assert.equal(mergeFolderFilePreservingCover(directories[1], preview).size, 0);

            fs.writeFileSync(path.join(root, 'Folder 1', 'Nested', 'Deep.cbz'), 'changed content');
            const refreshed = await scanFolder(root, { ...options, calculateDirectorySizes: true });
            assert.equal(refreshed.find(row => row.name === 'Folder 1').size, 30);
        });
    }
}

for (const failure of ['readdir', 'lstat']) {
    test(`폴더 합산 중 ${failure} 실패는 부분 용량 대신 알 수 없는 값으로 반환한다`, async t => {
        const root = fixture(t);
        const original = fs.promises[failure];
        const blocked = path.join(root, 'Folder 1', failure === 'readdir' ? 'Nested' : 'Notes.bin');
        t.mock.method(fs.promises, failure, async (...args) => {
            if (args[0] === blocked) throw Object.assign(new Error('Access denied'), { code: 'EACCES' });
            return original(...args);
        });
        assert.deepEqual(await readDirectoryTotals(path.join(root, 'Folder 1')), { size: null, fileCount: null });
        assert.equal(await readDirectorySize(path.join(root, 'Folder 2')), 0);
    });
}

test('용량 합산의 파일 조회 동시성을 제한하고 취소 시 진행 중인 조회를 정리한다', async t => {
    const root = fixture(t);
    const directory = path.join(root, 'Folder 2');
    for (let index = 0; index < 20; index += 1) fs.writeFileSync(path.join(directory, `${index}.bin`), 'data');
    const original = fs.promises.lstat;
    let active = 0;
    let peak = 0;
    let cancelled = false;
    let requestsAfterCancel = 0;
    t.mock.method(fs.promises, 'lstat', async filePath => {
        if (cancelled) requestsAfterCancel += 1;
        active += 1;
        peak = Math.max(peak, active);
        try {
            await new Promise(resolve => setTimeout(resolve, 2));
            if (filePath.endsWith('.bin')) cancelled = true;
            return await original(filePath);
        } finally {
            active -= 1;
        }
    });
    await assert.rejects(readDirectorySize(directory, { shouldCancel: () => cancelled }), { code: 'TASK_CANCELLED' });
    assert.equal(active, 0);
    assert.ok(peak > 1 && peak <= 4);
    assert.equal(requestsAfterCancel, 0);
});

test('스캔은 용량 계산을 취소하면 완료 이벤트와 후속 폴더 갱신을 보내지 않는다', async t => {
    const root = fixture(t);
    const original = fs.promises.lstat;
    let cancelled = false;
    const events = [];
    t.mock.method(fs.promises, 'lstat', async (...args) => {
        const stats = await original(...args);
        cancelled = true;
        return stats;
    });
    await assert.rejects(scanFolder(root, {
        includeDirectories: true, includeSubfolders: false, quickListOnly: true,
        calculateDirectorySizes: true, reportFileReady: true, shouldCancel: () => cancelled,
    }, { sender: { isDestroyed: () => false, send: channel => events.push(channel) } }), { code: 'TASK_CANCELLED' });
    assert.deepEqual(events, []);
});
