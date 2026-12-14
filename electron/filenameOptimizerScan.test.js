import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileIdentity, scanFilenames } from './filenameOptimizer/scan.js';

async function fixture(t, names) {
    const root = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'filename-scan-')));
    t.after(() => fs.rm(root, { recursive: true, force: true }));
    for (const name of names) {
        const filePath = path.join(root, name);
        await fs.mkdir(path.dirname(filePath), { recursive: true });
        await fs.writeFile(filePath, 'untouched');
    }
    return root;
}

test('파일과 상위·하위 폴더를 함께 지정해도 한 번만 검사하고 변경 후보의 실제 경로와 상태를 보존한다', async t => {
    const name = 'ㄴㅏ ㅎㅗㄴㅈㅏ ㅅㅏㄴㄷㅏ.ZIP';
    const root = await fixture(t, ['normal.txt', 'ㅋㅋ.txt', 'ㅎㅏㄴㄱㅡㄹ', 'nested/' + name]);
    const directory = path.join(root, 'nested');
    const source = path.join(directory, name);
    const identity = fileIdentity(await fs.lstat(source));
    const read = t.mock.method(fs, 'readFile');
    const open = t.mock.method(fs, 'open');
    for (const paths of [[source, root, root, directory], [root, directory, source]]) {
        const events = [];
        const result = await scanFilenames(paths, {}, { onProgress: event => events.push(event) });
        assert.equal(result.cancelled, false);
        assert.deepEqual(result.errors, []);
        assert.equal(result.scanned, 4);
        assert.equal(events.at(-1).scanned, 4);
        assert.equal(result.rows.length, 2);
        assert.deepEqual(result.rows.find(row => row.path === source), {
            path: source, name, directory, directoryRealPath: await fs.realpath(directory),
            newName: '나 혼자 산다.ZIP', reason: 'jamo', review: false,
            identity, occupied: false, conflict: false,
        });
    }
    assert.equal(read.mock.callCount(), 0);
    assert.equal(open.mock.callCount(), 0);
    await fs.appendFile(source, ' changed');
    assert.notEqual(fileIdentity(await fs.lstat(source)), identity);
});

test('재귀, 숨김, 백업, 확장자, 자모 조합 설정을 폴더 및 직접 선택한 파일에 적용한다', async t => {
    const names = [
        'ㄴㅏ.TxT', 'ㄴㅏ.epub', 'nested/ㄴㅏ.txt', '.hidden/ㄴㅏ.txt', '.ㄴㅏ.txt',
        'BAK/ㄴㅏ.txt', 'ㄴㅏ.bak', 'ㄴㅏ.bak.txt', 'ㄴㅏ.bak.20261215-060100-1.txt',
    ];
    const root = await fixture(t, names);
    const paths = names.map(name => path.join(root, name));
    for (const inputs of [[root], paths]) {
        const result = await scanFilenames(inputs, { extensions: ['.TXT'] });
        assert.equal(result.scanned, 2);
        assert.ok(result.rows.every(row => row.review && !row.conflict));
        assert.deepEqual(result.rows.map(row => row.path).sort(), [paths[0], paths[2]].sort());
        const all = await scanFilenames(inputs, { includeBackup: true, includeHidden: true });
        assert.equal(all.rows.length, names.length);
    }
    const selected = await scanFilenames([root], { extensions: ['.txt'], recursive: false });
    assert.deepEqual(selected.rows.map(row => row.path), [paths[0]]);
    assert.deepEqual((await scanFilenames([root], { jamo: false })).rows, []);
});

test('같은 폴더의 동일 변경명은 양쪽 모두 충돌로 표시하고 기존 파일·폴더와 후보 간 충돌을 구분한다', async t => {
    const first = 'ㄴㅏ ㅎㅗㄴㅈㅏ ㅅㅏㄴㄷㅏ.txt';
    const second = '나 ㅎㅗㄴㅈㅏ ㅅㅏㄴㄷㅏ.TXT';
    const root = await fixture(t, [first, second, 'other/' + first, 'ㄴㅏ.txt', '나.txt', 'ㅎㅏㄴㄱㅡㄹ.txt']);
    await fs.mkdir(path.join(root, '한글.txt'));
    const { rows, errors } = await scanFilenames([root]);
    assert.deepEqual(errors, []);
    assert.equal(rows.length, 5);
    for (const row of rows) {
        assert.equal(row.conflict, row.directory === root);
        assert.equal(row.occupied, ['나.txt', '한글.txt'].includes(row.newName));
    }
    const single = await scanFilenames([path.join(root, 'ㄴㅏ.txt')]);
    assert.equal(single.rows[0].occupied, true);
});

test('링크를 따라가지 않고 끊어진 링크가 변경명을 차지하면 충돌로 표시한다', { skip: process.platform === 'win32' }, async t => {
    const root = await fixture(t, ['ㄴㅏ.txt', 'other/ㅎㅏㄴㄱㅡㄹ.txt']);
    const link = path.join(root, 'ㅂㅐ.txt');
    await fs.symlink(path.join(root, 'ㄴㅏ.txt'), link);
    await fs.symlink(root, path.join(root, 'loop'));
    await fs.symlink(path.join(root, 'missing'), path.join(root, '나.txt'));
    const { rows, scanned, errors } = await scanFilenames([root, link, path.join(root, 'loop')]);
    assert.deepEqual(errors, []);
    assert.equal(scanned, 2);
    assert.equal(rows.find(row => row.newName === '나.txt').occupied, true);
    const linked = await scanFilenames([path.join(root, 'loop', 'ㄴㅏ.txt')]);
    assert.equal(linked.scanned, 0);
    const nested = path.join(root, 'loop', 'other');
    assert.equal((await scanFilenames([nested, path.join(nested, 'ㅎㅏㄴㄱㅡㄹ.txt')])).scanned, 0);
});

test('같은 파일의 하드 링크는 각각의 실제 이름을 검사한다', async t => {
    const root = await fixture(t, ['ㄴㅏ.txt']);
    const source = path.join(root, 'ㄴㅏ.txt');
    const other = path.join(root, 'ㅎㅏㄴㄱㅡㄹ.txt');
    await fs.link(source, other);
    const { rows, scanned } = await scanFilenames([source, other, root]);
    assert.equal(scanned, 2);
    assert.deepEqual(rows.map(row => row.newName), ['나.txt', '한글.txt']);
    assert.ok(rows.every(row => !row.conflict));
});

test('정규형에 따라 동일 경로를 가리키는 파일 시스템은 건너뛰고 구분하는 경우에만 NFC 변경을 제안한다', async t => {
    const name = '한글.txt';
    const root = await fixture(t, [name.normalize('NFD')]);
    const source = path.join(root, name.normalize('NFD'));
    const target = path.join(root, name);
    const lstat = fs.lstat;
    let same = true;
    t.mock.method(fs, 'lstat', async filePath => {
        if (filePath !== target) return lstat(filePath);
        if (same) return lstat(source);
        throw Object.assign(new Error(), { code: 'ENOENT' });
    });
    const alias = await scanFilenames([source]);
    assert.deepEqual(alias, { rows: [], errors: [], scanned: 1, cancelled: false });
    same = false;
    const { rows } = await scanFilenames([source]);
    assert.equal(rows[0].reason, 'nfc');
    assert.equal(rows[0].path, source);
    assert.equal(rows[0].newName, name);
    assert.deepEqual((await scanFilenames([source], { nfc: false })).rows, []);
});

test('삭제되거나 읽을 수 없는 항목만 오류로 남기고 다음 파일 검사를 계속한다', async t => {
    const root = await fixture(t, ['ㄴㅏ.txt', 'ㅎㅏㄴㄱㅡㄹ.txt', 'denied/ㄴㅏ.txt']);
    const missing = path.join(root, 'missing');
    const deleted = path.join(root, 'ㄴㅏ.txt');
    const denied = path.join(root, 'denied');
    const { lstat, opendir } = fs;
    t.mock.method(fs, 'lstat', async filePath => {
        if (filePath === deleted) throw Object.assign(new Error(), { code: 'ENOENT' });
        return lstat(filePath);
    });
    t.mock.method(fs, 'opendir', async directory => {
        if (directory === denied) throw Object.assign(new Error(), { code: 'EACCES' });
        return opendir(directory);
    });
    const { rows, errors } = await scanFilenames([missing, root]);
    assert.deepEqual(rows.map(row => row.newName), ['한글.txt']);
    assert.deepEqual(errors, [
        { path: missing, code: 'ENOENT' },
        { path: deleted, code: 'ENOENT' },
        { path: denied, code: 'EACCES' },
    ]);
});

test('대량 검사 중 이벤트 루프에 제어를 돌려주고 취소 시 부분 후보를 폐기한다', async t => {
    const root = await fixture(t, ['ㄴㅏ.txt']);
    const controller = new AbortController();
    const { signal } = controller;
    let closed = false;
    t.mock.method(fs, 'opendir', async () => (async function* () {
        try {
            yield { name: 'ㄴㅏ.txt', isSymbolicLink: () => false, isDirectory: () => false, isFile: () => true };
            setImmediate(() => controller.abort());
            for (let index = 0; index < 1000; index += 1) {
                yield { name: index + '.txt', isSymbolicLink: () => false, isDirectory: () => false, isFile: () => true };
            }
        } finally {
            closed = true;
        }
    })());
    const result = await scanFilenames([root], {}, { signal });
    assert.ok(closed && result.cancelled);
    assert.ok(result.scanned > 0 && result.scanned < 1000);
    assert.deepEqual(result.rows, []);
    assert.deepEqual(result.errors, []);
    assert.deepEqual(await scanFilenames([root], {}, { signal }), { rows: [], scanned: 0, errors: [], cancelled: true });
});
