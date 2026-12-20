import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import fsp from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';

import { listZipEntriesFromFile, readZipEntry, replaceZipEntry } from './core/zipArchive.js';
import { analyzeOrganizerInputs, executeOrganizer } from './tasks/organizerTask.js';

const platformDirectory = process.platform === 'darwin' ? 'mac' : process.platform === 'win32' ? 'win' : process.platform;
const bundled7z = path.resolve('node_modules/7zip-bin', platformDirectory, process.arch,
    process.platform === 'win32' ? '7za.exe' : '7za');
const sevenZExe = spawnSync(bundled7z, ['i'], { stdio: 'ignore' }).error ? '' : bundled7z;

async function fixture(t, { name = 'Book.cbz', entries = [['Pages/001.jpg', 'original page']] } = {}) {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-output-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    const source = path.join(root, name);
    fs.writeFileSync(source, Buffer.alloc(0));
    for (const [entryName, content] of entries) {
        await replaceZipEntry(source, entryName, Buffer.from(content));
    }
    const original = fs.readFileSync(source);
    const analyzed = await analyzeOrganizerInputs([source], { sevenZExe: '', lang: 'ko' });
    assert.deepEqual(analyzed.skippedFiles, []);
    assert.equal(analyzed.items.length, 1);
    const item = analyzed.items[0];
    item.volumes[0].new_name = path.basename(name, '.cbz');
    return { root, source, original, item };
}

async function assertPage(filePath, expectedName = '001.jpg', expectedContent = 'original page') {
    const entries = (await listZipEntriesFromFile(filePath)).filter(entry => !entry.isDir && !entry.isDirectory);
    assert.deepEqual(entries.map(entry => entry.name), [expectedName]);
    assert.deepEqual(readZipEntry(fs.readFileSync(filePath), entries[0]), Buffer.from(expectedContent));
}

function options(overrides = {}) {
    return { sevenZExe, target_format: 'cbz', lang: 'ko', ...overrides };
}

for (const flattenFolders of [false, true]) {
    const mode = flattenFolders ? '재압축은' : '직접 정리는';
    for (const backupOn of [false, true]) {
        test(`Organizer ${mode} 원본명 유지와 백업 ${backupOn ? '사용' : '미사용'}을 함께 처리한다`, async t => {
            if (!sevenZExe) return t.skip('bundled 7z executable is not available');
            const { root, source, original, item } = await fixture(t);
            const result = await executeOrganizer([item], options({
                flatten_folders: flattenFolders,
                backup_on: backupOn,
            }));

            assert.deepEqual(result.stats.error, []);
            assert.deepEqual(result.createdFiles, [source]);
            assert.equal(result.cancelled, false);
            await assertPage(source);
            assert.deepEqual(fs.readdirSync(root).sort(), backupOn ? ['Book.cbz', 'bak'] : ['Book.cbz']);
            if (backupOn) assert.deepEqual(fs.readFileSync(path.join(root, 'bak', 'Book.cbz')), original);
        });
    }

    test(`Organizer ${mode} 원본 보존 시 별도 번호를 붙여 저장한다`, async t => {
        if (!sevenZExe) return t.skip('bundled 7z executable is not available');
        const { root, source, original, item } = await fixture(t);
        const result = await executeOrganizer([item], options({
            flatten_folders: flattenFolders,
            deleteOriginal: false,
        }));

        const output = path.join(root, 'Book_1.cbz');
        assert.deepEqual(result.stats.error, []);
        assert.deepEqual(result.createdFiles, [output]);
        assert.deepEqual(fs.readFileSync(source), original);
        await assertPage(output);
    });

    test(`Organizer ${mode} 다른 기존 파일과 이름이 겹치면 기존 파일을 보존한다`, async t => {
        if (!sevenZExe) return t.skip('bundled 7z executable is not available');
        const { root, source, item } = await fixture(t);
        const existing = path.join(root, 'Occupied.cbz');
        const existingBytes = Buffer.from('unrelated existing archive');
        fs.writeFileSync(existing, existingBytes);
        item.volumes[0].new_name = 'Occupied';
        const result = await executeOrganizer([item], options({ flatten_folders: flattenFolders }));

        const output = path.join(root, 'Occupied_1.cbz');
        assert.deepEqual(result.stats.error, []);
        assert.deepEqual(result.createdFiles, [output]);
        assert.deepEqual(fs.readFileSync(existing), existingBytes);
        assert.equal(fs.existsSync(source), false);
        await assertPage(output);
    });
}

for (const [label, sourceName, outputName] of [
    ['한글 정규화', '한글 책 01권.cbz'.normalize('NFD'), '한글 책 01권.cbz'],
    ['대소문자', 'Book.cbz', 'book.cbz'],
]) {
    for (const flattenFolders of [false, true]) {
        test(`Organizer는 같은 실제 파일의 ${label} 차이로 ${flattenFolders ? '재압축' : '직접 정리'} 출력에 번호를 붙이지 않는다`, async t => {
            if (!sevenZExe) return t.skip('bundled 7z executable is not available');
            const { root, source, item } = await fixture(t, { name: sourceName });
            const alias = path.join(root, outputName);
            if (!fs.existsSync(alias) || fs.statSync(alias).ino !== fs.statSync(source).ino) {
                return t.skip('filesystem treats these paths as different files');
            }
            item.volumes[0].new_name = path.basename(outputName, '.cbz');
            const result = await executeOrganizer([item], options({ flatten_folders: flattenFolders }));

            assert.deepEqual(result.stats.error, []);
            assert.equal(result.createdFiles.length, 1);
            assert.equal(path.basename(result.createdFiles[0]).includes('_1'), false);
            assert.equal(fs.readdirSync(root).length, 1);
            await assertPage(result.createdFiles[0]);
        });
    }

    test(`Organizer는 ${label}만 다른 별개 파일을 덮어쓰지 않는다`, async t => {
        const { root, source, item } = await fixture(t, { name: sourceName, entries: [['001.jpg', 'original page']] });
        const existing = path.join(root, outputName);
        if (fs.existsSync(existing)) return t.skip('filesystem aliases these paths to the same file');
        const existingBytes = Buffer.from('distinct existing archive');
        fs.writeFileSync(existing, existingBytes, { flag: 'wx' });
        item.volumes[0].new_name = path.basename(outputName, '.cbz');
        const result = await executeOrganizer([item], options({ sevenZExe: 'unused-7z' }));

        assert.deepEqual(result.stats.error, []);
        assert.deepEqual(fs.readFileSync(existing), existingBytes);
        assert.equal(result.createdFiles.length, 1);
        assert.equal(path.basename(result.createdFiles[0]), `${path.basename(outputName, '.cbz')}_1.cbz`);
        assert.equal(fs.existsSync(source), false);
        await assertPage(result.createdFiles[0]);
    });
}

test('Organizer는 재압축 결과를 원본 위치에 저장하다 실패하면 원본을 복구한다', async t => {
    if (!sevenZExe) return t.skip('bundled 7z executable is not available');
    const { root, source, original, item } = await fixture(t);
    let writes = 0;
    const result = await executeOrganizer([item], options({
        flatten_folders: true,
        renameFile: async () => {
            writes += 1;
            throw Object.assign(new Error('output write failed'), { code: 'EIO' });
        },
    }));

    assert.ok(writes > 0);
    assert.equal(result.stats.error.length, 1);
    assert.deepEqual(result.createdFiles, []);
    assert.deepEqual(fs.readFileSync(source), original);
    assert.deepEqual(fs.readdirSync(root), ['Book.cbz']);
});

test('Organizer는 재압축 후 백업 폴더 생성이 실패하면 원본 교체를 진행하지 않는다', async t => {
    if (!sevenZExe) return t.skip('bundled 7z executable is not available');
    const { root, source, original, item } = await fixture(t);
    const backupPath = path.join(root, 'bak');
    const existingBytes = Buffer.from('existing file blocks backup directory');
    fs.writeFileSync(backupPath, existingBytes);
    const result = await executeOrganizer([item], options({ flatten_folders: true, backup_on: true }));

    assert.equal(result.stats.error.length, 1);
    assert.deepEqual(result.createdFiles, []);
    assert.deepEqual(fs.readFileSync(source), original);
    assert.deepEqual(fs.readFileSync(backupPath), existingBytes);
    assert.deepEqual(fs.readdirSync(root).sort(), ['Book.cbz', 'bak']);
});

for (const sourceFirst of [true, false]) {
    const position = sourceFirst ? '첫 번째' : '마지막';
    async function splitFixture(t) {
        const result = await fixture(t, {
            entries: [['VolumeA/001.jpg', 'first page'], ['VolumeB/001.jpg', 'second page']],
        });
        assert.equal(result.item.volumes.length, 2);
        result.item.volumes[0].new_name = sourceFirst ? 'Book' : 'Other';
        result.item.volumes[1].new_name = sourceFirst ? 'Other' : 'Book';
        return result;
    }

    test(`Organizer는 ${position} 분할 출력이 원본명이어도 모든 결과와 백업을 보존한다`, async t => {
        if (!sevenZExe) return t.skip('bundled 7z executable is not available');
        const { root, source, original, item } = await splitFixture(t);
        const result = await executeOrganizer([item], options({ backup_on: true }));
        const other = path.join(root, 'Other.cbz');

        assert.deepEqual(result.stats.error, []);
        assert.deepEqual(result.createdFiles, sourceFirst ? [source, other] : [other, source]);
        await assertPage(source, '001.jpg', sourceFirst ? 'first page' : 'second page');
        await assertPage(other, '001.jpg', sourceFirst ? 'second page' : 'first page');
        assert.deepEqual(fs.readFileSync(path.join(root, 'bak', 'Book.cbz')), original);
    });

    test(`Organizer는 ${position} 분할 출력이 원본명일 때 저장 실패 시 원본을 복구한다`, async t => {
        if (!sevenZExe) return t.skip('bundled 7z executable is not available');
        const { root, source, original, item } = await splitFixture(t);
        let failedOutput = false;
        const result = await executeOrganizer([item], options({
            renameFile: async (from, to) => {
                if (path.basename(to) === (sourceFirst ? 'Other.cbz' : 'Book.cbz')) {
                    failedOutput = true;
                    throw Object.assign(new Error('output write failed'), { code: 'EIO' });
                }
                return fsp.rename(from, to);
            },
        }));

        assert.equal(failedOutput, true);
        assert.equal(result.stats.error.length, 1);
        assert.deepEqual(result.createdFiles, []);
        assert.deepEqual(fs.readFileSync(source), original);
        assert.deepEqual(fs.readdirSync(root), ['Book.cbz']);
    });

    test(`Organizer는 ${position} 분할 출력이 원본명일 때 다른 출력 저장 후 취소해도 원본을 보존한다`, async t => {
        if (!sevenZExe) return t.skip('bundled 7z executable is not available');
        const { root, source, original, item } = await splitFixture(t);
        let cancel = false;
        const result = await executeOrganizer([item], options({
            shouldCancel: () => cancel,
            renameFile: async (from, to) => {
                await fsp.rename(from, to);
                if (path.basename(to) === 'Other.cbz') cancel = true;
            },
        }));

        assert.equal(cancel, true);
        assert.equal(result.cancelled, true);
        assert.deepEqual(result.stats.error, []);
        assert.deepEqual(result.createdFiles, []);
        assert.deepEqual(fs.readFileSync(source), original);
        assert.deepEqual(fs.readdirSync(root), ['Book.cbz']);
    });
}

test('Organizer는 재압축 완료 직후 취소되면 같은 이름의 원본을 보존한다', async t => {
    if (process.platform === 'win32') return t.skip('shell wrapper is not available on Windows');
    if (!sevenZExe) return t.skip('bundled 7z executable is not available');
    const { root, source, original, item } = await fixture(t);
    const marker = path.join(root, 'packed');
    const wrapper = path.join(root, 'cancel-after-pack.sh');
    const quote = value => `'${String(value).replace(/'/g, "'\\''")}'`;
    fs.writeFileSync(wrapper, [
        '#!/bin/sh',
        `${quote(sevenZExe)} "$@"`,
        'organizer_exit_code=$?',
        'if [ "$organizer_exit_code" -ne 0 ]; then exit "$organizer_exit_code"; fi',
        `if [ "$1" = "a" ]; then touch ${quote(marker)}; fi`,
        '',
    ].join('\n'));
    fs.chmodSync(wrapper, 0o755);
    const result = await executeOrganizer([item], options({
        sevenZExe: wrapper,
        flatten_folders: true,
        shouldCancel: () => fs.existsSync(marker),
    }));

    assert.equal(fs.existsSync(marker), true);
    assert.equal(result.cancelled, true);
    assert.deepEqual(result.stats.error, []);
    assert.deepEqual(result.createdFiles, []);
    assert.deepEqual(fs.readFileSync(source), original);
    assert.deepEqual(fs.readdirSync(root).sort(), ['Book.cbz', 'cancel-after-pack.sh', 'packed']);
});
