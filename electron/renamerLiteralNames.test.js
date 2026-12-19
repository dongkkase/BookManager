import assert from 'node:assert/strict';
import fs from 'node:fs';
import fsp from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import test from 'node:test';
import sevenZip from '7zip-bin';
import { listZipEntriesFromFile, readZipEntryFromFile, replaceZipEntry } from './core/zipArchive.js';
import { getOperationErrors } from './operationDiagnostics.js';
import { executeRenamer } from './tasks/renamerTask.js';

const sevenZExe = sevenZip.path7za;
const toolAvailable = !spawnSync(sevenZExe, ['i'], { stdio: 'ignore' }).error;
const requires7z = { skip: toolAvailable ? false : 'Bundled 7-Zip is not executable' };

async function fixture(t, names, extension = '.zip') {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-renamer-literal-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    const filepath = path.join(root, `Source${extension}`);
    fs.writeFileSync(filepath, Buffer.alloc(0));
    const contents = new Map();
    for (const [index, name] of names.entries()) {
        const data = Buffer.from(`page ${index}: ${name}`);
        contents.set(name, data);
        await replaceZipEntry(filepath, name, data);
    }
    const original = fs.readFileSync(filepath);
    return {
        root, filepath, contents, original,
        run: (entries, overrides = {}) => executeRenamer([{ filepath, name: path.basename(filepath), entries }], {
            sevenZExe, deleteOriginal: true, lang: 'en', ...overrides,
        }),
        assertClean() {
            assert.deepEqual(fs.readdirSync(root), [path.basename(filepath)]);
        },
    };
}

async function assertRenamed(f, result, expected) {
    assert.equal(result.cancelled, false);
    assert.equal(result.stats.success.length, 1, result.stats.error.join('\n'));
    assert.deepEqual(result.stats.error, []);
    assert.deepEqual(getOperationErrors(result), []);
    assert.deepEqual(result.outputFiles, [f.filepath]);
    const entries = await listZipEntriesFromFile(f.filepath);
    assert.deepEqual(entries.filter(entry => !entry.isDirectory).map(entry => entry.name).sort(), [...expected.keys()].sort());
    for (const [name, originalName] of expected) {
        const entry = entries.find(value => value.name === name);
        assert.deepEqual(await readZipEntryFromFile(f.filepath, entry), f.contents.get(originalName));
    }
    f.assertClean();
}

for (const extension of ['.zip', '.cbz']) {
    test(`direct ${extension} renaming treats switch and wildcard names literally`, requires7z, async t => {
        const names = ['-cover.jpg', 'page*.jpg', 'page?.jpg', 'page1.jpg'];
        const f = await fixture(t, names, extension);
        const entries = names.slice(0, 3).map((originalPath, index) => ({ originalPath, newName: `renamed-${index}.jpg` }));
        const result = await f.run(entries);
        const expected = new Map(entries.map(entry => [entry.newName, entry.originalPath]));
        expected.set('page1.jpg', 'page1.jpg');
        await assertRenamed(f, result, expected);
    });
}

test('direct rename lists preserve at signs, Unicode, spaces and quotes across batches', requires7z, async t => {
    const names = ['@표지 한글.jpg', ' leading and trailing.jpg ', '"quoted".jpg', '-switch.jpg', 'page?.jpg'];
    while (names.length < 22) names.push(`@page-${names.length}.jpg`);
    const f = await fixture(t, names);
    const entries = names.map((originalPath, index) => ({ originalPath, newName: `@새 이름 ${index}.jpg` }));
    const result = await f.run(entries);
    await assertRenamed(f, result, new Map(entries.map(entry => [entry.newName, entry.originalPath])));
});

for (const [label, extension, prefix, destination] of [
    ['chain', '.zip', '', index => index + 1],
    ['cycle with literal at signs', '.cbz', '@', index => (index + 1) % 22],
    ['swap across batches', '.zip', '', index => index === 0 ? 21 : index === 21 ? 0 : `new-${index}`],
]) {
    test(`direct rename preserves every payload in a 22-entry ${label}`, requires7z, async t => {
        const names = Array.from({ length: 22 }, (_, index) => `${prefix}${index}.jpg`);
        const f = await fixture(t, [...names, 'ComicInfo.xml'], extension);
        const entries = names.map((originalPath, index) => ({ originalPath, newName: `${prefix}${destination(index)}.jpg` }));
        const result = await f.run(entries);
        const expected = new Map(entries.map(entry => [entry.newName, entry.originalPath]));
        expected.set('ComicInfo.xml', 'ComicInfo.xml');
        await assertRenamed(f, result, expected);
    });
}

test('staged renames preserve case-only changes and mixed-case swaps', requires7z, async t => {
    for (const entries of [
        [{ originalPath: 'Cover.JPG', newName: 'cover.JPG' }],
        [
            { originalPath: 'page-A.jpg', newName: 'PAGE-b.jpg' },
            { originalPath: 'PAGE-b.jpg', newName: 'page-A.jpg' },
        ],
    ]) {
        const f = await fixture(t, entries.map(entry => entry.originalPath));
        const result = await f.run(entries);
        await assertRenamed(f, result, new Map(entries.map(entry => [entry.newName, entry.originalPath])));
    }
});

for (const action of ['cancel', 'fail']) {
    test(`a ${action} during the final rename phase preserves the source and cleans staged files`, requires7z, async t => {
        const names = Array.from({ length: 22 }, (_, index) => `@${index}.jpg`);
        const f = await fixture(t, names);
        const writeFile = fsp.writeFile;
        let listCount = 0;
        let cancelled = false;
        t.mock.method(fsp, 'writeFile', async (filename, ...args) => {
            await writeFile(filename, ...args);
            if (!String(filename).endsWith('.rename-list.txt') || ++listCount !== 3) return;
            if (action === 'cancel') cancelled = true;
            else await writeFile(String(filename).slice(0, -'.rename-list.txt'.length), 'invalid staged archive');
        });
        const result = await f.run(names.map((originalPath, index) => ({ originalPath, newName: `@${index + 1}.jpg` })), {
            shouldCancel: () => cancelled,
        });
        assert.equal(listCount, 3);
        assert.equal(result.cancelled, action === 'cancel');
        assert.deepEqual(result.outputFiles, []);
        assert.equal(result.stats.success.length, 0);
        if (action === 'cancel') {
            assert.deepEqual(getOperationErrors(result), []);
            assert.deepEqual(result.stats.error, []);
        } else {
            assert.equal(getOperationErrors(result)[0].code, 'PROCESS_FAILED');
            assert.equal(getOperationErrors(result)[0].telemetryStage, 'direct-rename');
        }
        assert.deepEqual(fs.readFileSync(f.filepath), f.original);
        f.assertClean();
    });
}

test('staged renames reject duplicate final names instead of publishing a colliding archive', requires7z, async t => {
    const f = await fixture(t, ['0.jpg', '1.jpg', '2.jpg']);
    const result = await f.run([
        { originalPath: '0.jpg', newName: '1.jpg' },
        { originalPath: '1.jpg', newName: '2.jpg' },
    ]);
    assert.equal(result.stats.success.length, 0);
    assert.deepEqual(result.outputFiles, []);
    assert.equal(getOperationErrors(result)[0].code, 'ARCHIVE_RENAME_MISMATCH');
    assert.deepEqual(fs.readFileSync(f.filepath), f.original);
    f.assertClean();
});

test('at-sign paths with line breaks use extraction without splitting rename list entries', {
    skip: !toolAvailable || process.platform === 'win32' ? 'Requires 7-Zip and filesystem support for line breaks' : false,
}, async t => {
    const f = await fixture(t, ['@page\nbreak.jpg', 'normal.jpg']);
    const result = await f.run([
        { originalPath: '@page\nbreak.jpg', newName: 'renamed.jpg' },
        { originalPath: 'normal.jpg', newName: 'normal.jpg' },
    ]);
    await assertRenamed(f, result, new Map([['renamed.jpg', '@page\nbreak.jpg'], ['normal.jpg', 'normal.jpg']]));
});

test('failed direct renames remove list files and preserve the source bytes', requires7z, async t => {
    const f = await fixture(t, ['@page.jpg']);
    const invalidArchive = Buffer.from('invalid archive for process failure');
    fs.writeFileSync(f.filepath, invalidArchive);
    const result = await f.run([{ originalPath: '@page.jpg', newName: 'renamed.jpg' }]);
    assert.equal(result.stats.success.length, 0);
    assert.equal(result.stats.error.length, 1);
    assert.deepEqual(result.outputFiles, []);
    assert.equal(getOperationErrors(result)[0].code, 'PROCESS_FAILED');
    assert.equal(getOperationErrors(result)[0].telemetryStage, 'direct-rename');
    assert.deepEqual(fs.readFileSync(f.filepath), invalidArchive);
    f.assertClean();
});

test('cancellation after writing a rename list preserves the source and removes temporary files', requires7z, async t => {
    const f = await fixture(t, ['@page.jpg']);
    const writeFile = fsp.writeFile;
    let cancelled = false;
    t.mock.method(fsp, 'writeFile', async (filename, ...args) => {
        await writeFile(filename, ...args);
        if (String(filename).endsWith('.rename-list.txt')) cancelled = true;
    });
    const result = await f.run([{ originalPath: '@page.jpg', newName: 'renamed.jpg' }], {
        shouldCancel: () => cancelled,
    });
    assert.equal(cancelled, true);
    assert.equal(result.cancelled, true);
    assert.deepEqual(result.stats.error, []);
    assert.deepEqual(getOperationErrors(result), []);
    assert.deepEqual(result.outputFiles, []);
    assert.deepEqual(fs.readFileSync(f.filepath), f.original);
    f.assertClean();
});

test('flattened, sanitized and normalized name collisions fail without changing the original', requires7z, async t => {
    const f = await fixture(t, ['a/1.jpg', 'b/2.jpg']);
    for (const [left, right] of [['표지.jpg', '표지.jpg'.normalize('NFD')], ['권:01.jpg', '권?01.jpg']]) {
        const result = await f.run([
            { originalPath: 'a/1.jpg', newName: left },
            { originalPath: 'b/2.jpg', newName: right },
        ], { flattenFolders: true });
        assert.deepEqual(result.outputFiles, []);
        assert.equal(getOperationErrors(result)[0].code, 'ARCHIVE_DUPLICATE_ENTRY');
        assert.deepEqual(fs.readFileSync(f.filepath), f.original);
        f.assertClean();
    }
    const result = await f.run([
        { originalPath: 'a/1.jpg', newName: 'page.jpg' },
        { originalPath: 'b/2.jpg', newName: 'page.jpg' },
    ], { flattenFolders: false });
    await assertRenamed(f, result, new Map([['a/page.jpg', 'a/1.jpg'], ['b/page.jpg', 'b/2.jpg']]));
});
