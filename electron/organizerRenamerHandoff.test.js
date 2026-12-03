import assert from 'node:assert/strict';
import fs from 'node:fs';
import fsp from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { replaceZipEntry } from './core/zipArchive.js';
import { analyzeOrganizerInputs, executeOrganizer } from './tasks/organizerTask.js';
import { analyzeRenamerInputs } from './tasks/renamerTask.js';
import { normalizeDroppedPaths } from '../src/appShell.js';
import { filterExistingResultPaths } from '../src/resultLog.js';

test('구조 정리에서 이름을 바꾼 결과는 NAS의 실제 한글 경로로 내부 파일명 작업에 전달한다', async t => {
    if (process.platform === 'win32') return t.skip('POSIX NAS path fixture');
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-handoff-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    const directory = path.join(root, '한글 폴더'.normalize('NFD'));
    fs.mkdirSync(directory);
    const title = '연결 검사';
    const sources = [];
    const expectedPaths = [];
    for (let index = 1; index <= 4; index += 1) {
        const sourceName = `${title} ${String(index).padStart(2, '0')}권.cbz`.normalize('NFD');
        const source = path.join(directory, sourceName);
        fs.writeFileSync(source, Buffer.alloc(0));
        await replaceZipEntry(source, '001.jpg', Buffer.from(`page-${index}`));
        sources.push(source);
        expectedPaths.push(path.join(directory, `${title} ${String(index).padStart(3, '0')}권.cbz`.normalize('NFD')));
    }
    const analyzed = await analyzeOrganizerInputs(sources, { sevenZExe: '', lang: 'ko' });
    assert.deepEqual(analyzed.skippedFiles, []);
    assert.equal(analyzed.items.length, 4);
    for (let index = 0; index < analyzed.items.length; index += 1) {
        analyzed.items[index].volumes[0].new_name = `${title} ${String(index + 1).padStart(3, '0')}권`;
    }

    const result = await executeOrganizer(analyzed.items, {
        sevenZExe: 'unused-7z',
        max_threads: 2,
        lang: 'ko',
        renameFile: async (from, to) => fsp.rename(from, path.join(path.dirname(to), path.basename(to).normalize('NFD'))),
    });
    assert.deepEqual(result.stats.error, []);
    assert.equal(result.stats.success.length, 4);
    assert.deepEqual(result.createdFiles, expectedPaths);
    assert.equal(sources.some(source => fs.existsSync(source)), false);

    const exactPaths = new Set(fs.readdirSync(directory).map(name => path.join(directory, name)));
    const originalStat = fsp.stat.bind(fsp);
    t.mock.method(fsp, 'stat', async (filePath, ...args) => {
        if (path.dirname(String(filePath)) === directory && !exactPaths.has(String(filePath))) {
            throw Object.assign(new Error('NAS requires the stored filename'), { code: 'ENOENT' });
        }
        return originalStat(filePath, ...args);
    });
    const existingPaths = await filterExistingResultPaths(result.createdFiles, async filePath => {
        try {
            return (await fsp.stat(filePath)).isFile();
        } catch {
            return false;
        }
    });
    const handoffPaths = normalizeDroppedPaths(existingPaths);
    assert.deepEqual(handoffPaths, expectedPaths);
    const renamed = await analyzeRenamerInputs(handoffPaths, { sevenZExe: '', lang: 'ko' });
    assert.deepEqual(renamed.skippedFiles, []);
    assert.deepEqual(renamed.items.map(item => item.filepath), expectedPaths);
    assert.equal(renamed.items.every(item => item.entries.length === 1), true);

    const stalePaths = expectedPaths.map(filePath => path.join(path.dirname(filePath), path.basename(filePath).normalize('NFC')));
    const recovered = await analyzeRenamerInputs(stalePaths, { sevenZExe: '', lang: 'ko' });
    assert.deepEqual(recovered.skippedFiles, []);
    assert.deepEqual(recovered.items.map(item => item.filepath), expectedPaths);
});
