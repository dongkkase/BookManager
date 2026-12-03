import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'fs';
import fsp from 'fs/promises';
import os from 'os';
import path from 'path';
import { spawnSync } from 'child_process';

import { listZipEntriesFromFile, readZipEntry, replaceZipEntry } from './core/zipArchive.js';
import { analyzeOrganizerInputs, executeOrganizer } from './tasks/organizerTask.js';
import { getOperationErrors } from './operationDiagnostics.js';
import { assignOrganizerSeriesOutputPaths, changeOrganizerUnit, organizerExtractedTitleName, organizerFolderName } from '../src/organizerPolicy.js';
import { FILE_OPERATION_LOG_NAME } from './fileOperationLog.js';

test('구조 정리 로그는 분할 출력 폴더에 실제 구조와 합산 압축 수치를 기록한다', async t => {
    const sevenZExe = find7z();
    if (!sevenZExe) return t.skip('7z executable is not available');
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-log-'));
    try {
        const source = path.join(root, 'Collected.zip');
        await makeZipBuffer(root, 'Collected.zip', [
            ['Volume1/page1.jpg', Buffer.from('first page'.repeat(100))],
            ['Volume2/page2.jpg', Buffer.from('second page'.repeat(100))],
        ]);
        const { items } = await analyzeOrganizerInputs([source], { sevenZExe, lang: 'ko' });
        assert.equal(items[0].volumes.length, 2);
        const outputDir = path.join(root, 'output');
        items[0].out_path = outputDir;
        const result = await executeOrganizer(items, {
            sevenZExe, file_processing_log_enabled: true, file_processing_log_detailed: true, lang: 'ko', deleteOriginal: false,
        });
        assert.deepEqual(result.stats.error, []);
        assert.equal(result.createdFiles.length, 2);
        const log = fs.readFileSync(path.join(outputDir, FILE_OPERATION_LOG_NAME), 'utf8');
        assert.match(log, /작업: 압축 파일 구조 정리/);
        assert.match(log, /Collected\.zip \/ Volume1\/page1\.jpg/);
        assert.match(log, /Collected\.zip \/ Volume2\/page2\.jpg/);
        assert.match(log, /파일 크기 \(변경 전 → 후, 출력 합계\)/);
        assert.match(log, /압축률 \(변경 전 → 후\): \d+\.\d+% → \d+\.\d+%/);
        for (const outputPath of result.createdFiles) assert.ok(log.includes(outputPath));
        assert.equal(fs.existsSync(path.join(root, FILE_OPERATION_LOG_NAME)), false);
        assert.equal(fs.readdirSync(outputDir).filter(name => name.endsWith('.bmlog')).length, 1);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

function find7z() {
    for (const candidate of [
        path.resolve('bin/win/7za.exe'),
        '/usr/local/bin/7z',
        '/opt/homebrew/bin/7z',
        '7z',
        '7za',
    ]) {
        const result = spawnSync(candidate, ['i'], { stdio: 'ignore' });
        if (!result.error) return candidate;
    }
    return '';
}

function findBundled7z() {
    const platformDir = process.platform === 'darwin'
        ? 'mac'
        : process.platform === 'win32'
            ? 'win'
            : process.platform;
    const executable = process.platform === 'win32' ? '7za.exe' : '7za';
    const candidate = path.resolve('node_modules/7zip-bin', platformDir, process.arch, executable);
    const result = spawnSync(candidate, ['i'], { stdio: 'ignore' });
    return result.error ? '' : candidate;
}

function shellQuote(value) {
    return `'${String(value).replace(/'/g, "'\\''")}'`;
}

async function makeZipBuffer(root, filename, entries) {
    const filePath = path.join(root, filename);
    fs.writeFileSync(filePath, Buffer.alloc(0));
    for (const [entryName, content] of entries) {
        await replaceZipEntry(filePath, entryName, content);
    }
    return fs.readFileSync(filePath);
}

async function makeMixedSeriesSources(root) {
    const directory = path.join(root, '마린블루스 & 마조앤새디');
    fs.mkdirSync(directory);
    const suffix = '_waifu2x_scale_x0_7_waifu2x_noise2_scale_x0_7';
    const samples = [
        {
            filename: '[정미조] 마린블루스 1-7 완결.zip',
            seriesTitle: '마린블루스',
            entries: ['시즌1-1', '시즌1-2', '시즌2-1', '시즌2,5-1'].map(season => [
                `마린블루스 ${season}${suffix}/001.jpg`,
                Buffer.from(`original-marine-${season}`),
            ]),
        },
        {
            filename: '[정마조] 마조와 새디.zip',
            seriesTitle: '마조와 새디',
            entries: [
                ['마조 시즌1/001.jpg', Buffer.from('original-majo-season-1')],
                ['마조 시즌2/001.jpg', Buffer.from('original-majo-season-2')],
            ],
        },
    ];
    for (const sample of samples) {
        sample.filepath = path.join(directory, sample.filename);
        sample.original = await makeZipBuffer(directory, sample.filename, sample.entries);
    }
    return { directory, samples };
}

test('Organizer는 혼합 폴더에서 원본 시리즈와 보정 suffix가 붙은 시즌 권차를 각각 보존한다', async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-mixed-series-analyze-'));
    try {
        const { samples } = await makeMixedSeriesSources(root);
        const analyzed = await analyzeOrganizerInputs(samples.map(sample => sample.filepath), {
            sevenZExe: '',
            lang: 'ko',
        });

        assert.deepEqual(analyzed.skippedFiles, []);
        assert.equal(analyzed.items.length, samples.length);
        for (const sample of samples) {
            const item = analyzed.items.find(candidate => candidate.filepath === sample.filepath);
            assert.equal(item.series_title, sample.seriesTitle, sample.filename);
        }
        const marine = analyzed.items.find(item => item.series_title === '마린블루스');
        const names = marine.volumes.map(volume => volume.new_name);
        assert.deepEqual(names.slice().sort(), [
            '마린블루스 시즌1 01권',
            '마린블루스 시즌1 02권',
            '마린블루스 시즌2 01권',
            '마린블루스 시즌2,5 01권',
        ].sort());
        assert.equal(new Set(names).size, names.length);
        assert.equal(names.some(name => /waifu2x|noise2|scale/i.test(name)), false);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer 시리즈 식별은 권차를 제거하고 제목 숫자와 부·시즌을 보존한다', async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-series-title-'));
    try {
        const cases = [
            ['작품01.zip', '작품'],
            ['작품02.zip', '작품'],
            ['작품 03.zip', '작품'],
            ['작품 Vol. 4.zip', '작품'],
            ['0.5인분의 연인 01권.cbz', '0.5인분의 연인'],
            ['0.5인분의 연인 02권.cbz', '0.5인분의 연인'],
            ['사이코 메트러 2부 01권.cbz', '사이코 메트러 2부'],
            ['시리즈 시즌 2 01권.zip', '시리즈 시즌 2'],
            ['86 에이티식스 01권.zip', '86 에이티식스'],
            ['X1999.zip', 'X1999'],
            ['SeriesX2.zip', 'SeriesX2'],
        ];
        const sources = [];
        for (const [filename] of cases) {
            await makeZipBuffer(root, filename, [['001.jpg', Buffer.from(filename)]]);
            sources.push(path.join(root, filename));
        }
        const numericDirectory = path.join(root, '숫자권 시리즈');
        fs.mkdirSync(numericDirectory);
        await makeZipBuffer(numericDirectory, '01.cbz', [['001.jpg', Buffer.from('numeric-page')]]);
        sources.push(path.join(numericDirectory, '01.cbz'));

        const analyzed = await analyzeOrganizerInputs(sources, { sevenZExe: '', lang: 'ko' });

        assert.deepEqual(analyzed.skippedFiles, []);
        assert.equal(analyzed.items.length, sources.length);
        for (const [filename, expected] of [...cases, ['01.cbz', '숫자권 시리즈']]) {
            const item = analyzed.items.find(candidate => candidate.name === filename);
            assert.equal(item.series_title, expected, filename);
        }
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 혼합 폴더의 시리즈를 별도 폴더에 저장하고 원본과 페이지 내용을 보존한다', async t => {
    const sevenZExe = find7z();
    if (!sevenZExe) {
        t.skip('7z executable is not available');
        return;
    }

    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-mixed-series-execute-'));
    try {
        const { directory, samples } = await makeMixedSeriesSources(root);
        const analyzed = await analyzeOrganizerInputs(samples.map(sample => sample.filepath), {
            sevenZExe: '',
            lang: 'ko',
        });
        assert.deepEqual(analyzed.skippedFiles, []);
        const items = assignOrganizerSeriesOutputPaths(analyzed.items, process.platform);
        const expectedOutputs = new Map();
        for (const item of items) {
            const sample = samples.find(candidate => candidate.filepath === item.filepath);
            const expectedDirectory = path.join(directory, sample.seriesTitle);
            assert.equal(item.out_path, expectedDirectory);
            for (const volume of item.volumes) {
                const expectedPage = sample.entries.find(([name]) => name === `${volume.original_path}/001.jpg`);
                assert.ok(expectedPage, volume.original_path);
                expectedOutputs.set(path.join(expectedDirectory, `${volume.new_name}.cbz`), expectedPage[1]);
            }
        }

        const result = await executeOrganizer(items, {
            sevenZExe,
            target_format: 'cbz',
            deleteOriginal: false,
            flatten_folders: false,
            webp_conversion: false,
            shouldCancel: () => false,
            lang: 'ko',
        });

        assert.equal(result.cancelled, false);
        assert.deepEqual(result.stats.error, []);
        assert.deepEqual(result.createdFiles.slice().sort(), [...expectedOutputs.keys()].sort());
        assert.equal(new Set(result.createdFiles.map(filePath => path.dirname(filePath))).size, 2);
        for (const sample of samples) assert.deepEqual(fs.readFileSync(sample.filepath), sample.original);
        for (const [filePath, expectedPage] of expectedOutputs) {
            const entries = await listZipEntriesFromFile(filePath);
            assert.deepEqual(entries.map(entry => entry.name), ['001.jpg']);
            assert.deepEqual(readZipEntry(fs.readFileSync(filePath), entries[0]), expectedPage, filePath);
        }
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 ZIP 구조 분석을 외부 7z 없이 수행한다', async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-native-'));
    try {
        const source = path.join(root, 'HERO - 아카기의 유지를 잇는 남자 1-13 .zip\u200b');
        fs.writeFileSync(source, Buffer.alloc(0));
        await replaceZipEntry(source, 'HERO 01/001.jpg', Buffer.from('page-1'));
        await replaceZipEntry(source, 'HERO 02/001.jfif', Buffer.from('page-2'));

        const analyzed = await analyzeOrganizerInputs([source], {
            sevenZExe: '',
            lang: 'ko',
        });

        assert.equal(analyzed.skippedFiles.length, 0, analyzed.skippedFiles.join('\n'));
        assert.equal(analyzed.items.length, 1);
        assert.equal(analyzed.items[0].volumes.length, 2);
        assert.equal(analyzed.items[0].page_count, 2);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 압축 파일명과 같은 최상위 래퍼 폴더를 권 그룹으로 오인하지 않는다', async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-wrapper-folder-'));
    try {
        const archiveName = '그린월드 Z 번역본 1-112화 [완결] 720px.zip';
        const source = path.join(root, archiveName);
        fs.writeFileSync(source, Buffer.alloc(0));
        await replaceZipEntry(source, `${archiveName}/GREEN WORLDZ 1화/001.jpg`, Buffer.from('page-1'));
        await replaceZipEntry(source, `${archiveName}/GREEN WORLDZ 2화/001.jpg`, Buffer.from('page-2'));
        await replaceZipEntry(source, `${archiveName}/GREEN WORLDZ 3화/001.jpg`, Buffer.from('page-3'));

        const analyzed = await analyzeOrganizerInputs([source], {
            sevenZExe: '',
            lang: 'ko',
        });

        assert.equal(analyzed.skippedFiles.length, 0, analyzed.skippedFiles.join('\n'));
        assert.equal(analyzed.items.length, 1);
        assert.equal(analyzed.items[0].volumes.length, 3);
        assert.deepEqual(
            analyzed.items[0].volumes.map(volume => volume.original_path),
            ['GREEN WORLDZ 1화', 'GREEN WORLDZ 2화', 'GREEN WORLDZ 3화'],
        );
        assert.equal(analyzed.items[0].volumes.every(volume => volume.type === 'folder'), true);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 압축 파일명 래퍼 폴더 아래 권/화 폴더를 각각 별도 CBZ로 만든다', async t => {
    const sevenZExe = find7z();
    if (!sevenZExe) {
        t.skip('7z executable is not available');
        return;
    }

    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-wrapper-execute-'));
    try {
        const archiveName = '그린월드 Z 번역본 1-112화 [완결] 720px.zip';
        const source = path.join(root, archiveName);
        fs.writeFileSync(source, Buffer.alloc(0));
        await replaceZipEntry(source, `${archiveName}/GREEN WORLDZ 1화/001.jpg`, Buffer.from('page-1'));
        await replaceZipEntry(source, `${archiveName}/GREEN WORLDZ 2화/001.jpg`, Buffer.from('page-2'));
        await replaceZipEntry(source, `${archiveName}/GREEN WORLDZ 3화/001.jpg`, Buffer.from('page-3'));

        const analyzed = await analyzeOrganizerInputs([source], {
            sevenZExe: '',
            lang: 'ko',
        });
        analyzed.items[0].out_path = path.join(root, 'output');

        const result = await executeOrganizer(analyzed.items, {
            sevenZExe,
            target_format: 'cbz',
            deleteOriginal: false,
            flatten_folders: false,
            webp_conversion: false,
            shouldCancel: () => false,
            lang: 'ko',
        });

        assert.equal(result.cancelled, false);
        assert.deepEqual(result.stats.error, []);
        assert.equal(result.createdFiles.length, 3);
        assert.equal(result.createdFiles.every(filePath => filePath.endsWith('.cbz') && fs.existsSync(filePath)), true);
        for (const filePath of result.createdFiles) {
            const entries = await listZipEntriesFromFile(filePath);
            assert.equal(entries.filter(entry => entry.name.endsWith('.jpg')).length, 1);
        }
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 번들 7z로 한글과 별표가 포함된 ZIP 파일명을 처리한다', async t => {
    if (process.platform !== 'darwin') {
        t.skip('macOS bundled 7z regression test');
        return;
    }

    const sevenZExe = findBundled7z();
    if (!sevenZExe) {
        t.skip('bundled 7z executable is not available');
        return;
    }

    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-unicode-path-'));
    try {
        const source = path.join(root, '이세계*착각*헌터_1-100화 (토끼버전).zip');
        fs.writeFileSync(source, Buffer.alloc(0));
        await replaceZipEntry(source, '이세계 착각 헌터 01/001.jpg', Buffer.from('page-1'));
        await replaceZipEntry(source, '이세계 착각 헌터 02/001.jpg', Buffer.from('page-2'));

        const analyzed = await analyzeOrganizerInputs([source], {
            sevenZExe: '',
            lang: 'ko',
        });
        analyzed.items[0].out_path = path.join(root, 'output');

        const result = await executeOrganizer(analyzed.items, {
            sevenZExe,
            target_format: 'cbz',
            deleteOriginal: false,
            flatten_folders: false,
            webp_conversion: false,
            shouldCancel: () => false,
            lang: 'ko',
        });

        assert.equal(result.cancelled, false);
        assert.deepEqual(result.stats.error, []);
        assert.equal(result.createdFiles.length, 2);
        assert.equal(result.createdFiles.every(filePath => fs.existsSync(filePath)), true);
        assert.equal(fs.existsSync(source), true);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 압축 파일명과 같은 내부 ZIP 래퍼를 펼쳐 권/화 ZIP을 각각 분석한다', async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-wrapper-zip-analyze-'));
    try {
        const archiveName = '그린월드 Z 번역본 1-112화 [완결] 720px.zip';
        const leaf1 = await makeZipBuffer(root, 'leaf-1.zip', [['001.jpg', Buffer.from('page-1')]]);
        const leaf2 = await makeZipBuffer(root, 'leaf-2.zip', [['001.jpg', Buffer.from('page-2')]]);
        const leaf3 = await makeZipBuffer(root, 'leaf-3.zip', [['001.jpg', Buffer.from('page-3')]]);
        const wrapper = await makeZipBuffer(root, 'wrapper.zip', [
            ['GREEN WORLDZ 1화.zip', leaf1],
            ['GREEN WORLDZ 2화.zip', leaf2],
            ['GREEN WORLDZ 3화.zip', leaf3],
        ]);

        const source = path.join(root, archiveName);
        fs.writeFileSync(source, Buffer.alloc(0));
        await replaceZipEntry(source, archiveName, wrapper);

        const analyzed = await analyzeOrganizerInputs([source], {
            sevenZExe: '',
            lang: 'ko',
        });

        assert.equal(analyzed.skippedFiles.length, 0, analyzed.skippedFiles.join('\n'));
        assert.equal(analyzed.items.length, 1);
        assert.equal(analyzed.items[0].volumes.length, 3);
        assert.equal(analyzed.items[0].page_count, 3);
        assert.deepEqual(
            analyzed.items[0].volumes.map(volume => volume.original_path),
            ['GREEN WORLDZ 1화', 'GREEN WORLDZ 2화', 'GREEN WORLDZ 3화'],
        );
        assert.deepEqual(
            analyzed.items[0].volumes.map(volume => volume.new_name),
            ['GREEN WORLDZ 01화', 'GREEN WORLDZ 02화', 'GREEN WORLDZ 03화'],
        );
        assert.equal(analyzed.items[0].volumes.every(volume => volume.type === 'archive'), true);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 압축 파일명과 같은 내부 ZIP 래퍼의 권/화 ZIP을 각각 별도 CBZ로 만든다', async t => {
    const sevenZExe = find7z();
    if (!sevenZExe) {
        t.skip('7z executable is not available');
        return;
    }

    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-wrapper-zip-execute-'));
    try {
        const archiveName = '그린월드 Z 번역본 1-112화 [완결] 720px.zip';
        const leaf1 = await makeZipBuffer(root, 'leaf-1.zip', [['001.jpg', Buffer.from('page-1')]]);
        const leaf2 = await makeZipBuffer(root, 'leaf-2.zip', [['001.jpg', Buffer.from('page-2')]]);
        const leaf3 = await makeZipBuffer(root, 'leaf-3.zip', [['001.jpg', Buffer.from('page-3')]]);
        const wrapper = await makeZipBuffer(root, 'wrapper.zip', [
            ['GREEN WORLDZ 1화.zip', leaf1],
            ['GREEN WORLDZ 2화.zip', leaf2],
            ['GREEN WORLDZ 3화.zip', leaf3],
        ]);

        const source = path.join(root, archiveName);
        fs.writeFileSync(source, Buffer.alloc(0));
        await replaceZipEntry(source, archiveName, wrapper);

        const analyzed = await analyzeOrganizerInputs([source], {
            sevenZExe: '',
            lang: 'ko',
        });
        analyzed.items[0].out_path = path.join(root, 'output');

        const result = await executeOrganizer(analyzed.items, {
            sevenZExe,
            target_format: 'cbz',
            deleteOriginal: false,
            flatten_folders: false,
            webp_conversion: false,
            shouldCancel: () => false,
            lang: 'ko',
        });

        assert.equal(result.cancelled, false);
        assert.deepEqual(result.stats.error, []);
        assert.equal(result.createdFiles.length, 3);
        assert.equal(result.createdFiles.every(filePath => filePath.endsWith('.cbz') && fs.existsSync(filePath)), true);
        for (const filePath of result.createdFiles) {
            const entries = await listZipEntriesFromFile(filePath);
            assert.equal(entries.filter(entry => entry.name.endsWith('.jpg')).length, 1);
        }
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 잘못된 내부 ZIP의 원본을 보존하고 다음 정상 파일 작업을 계속한다', async t => {
    const sevenZExe = findBundled7z() || find7z();
    if (!sevenZExe) return t.skip('7z executable is not available');
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-invalid-nested-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    const source = path.join(root, 'broken.zip');
    const original = await makeZipBuffer(root, 'broken.zip', [['chapters/invalid.zip', Buffer.from('not an archive')]]);
    const validSource = path.join(root, 'valid.zip');
    await makeZipBuffer(root, 'valid.zip', [['001.jpg', Buffer.from('valid page')]]);
    const output = path.join(root, 'output');
    const result = await executeOrganizer([
        {
            filepath: source, name: 'broken.zip', out_path: output,
            volumes: [{ type: 'archive', inner_path: 'chapters/invalid.zip', new_name: 'Broken' }],
        },
        {
            filepath: validSource, name: 'valid.zip', out_path: output,
            volumes: [{ new_name: 'Valid' }],
        },
    ], { sevenZExe, deleteOriginal: true, flatten_folders: true, lang: 'en' });

    assert.equal(result.stats.error.length, 1);
    assert.match(result.stats.error[0], /invalid\.zip/);
    assert.match(result.stats.error[0], /original file is preserved/);
    assert.equal(result.stats.success.length, 1);
    assert.equal(result.createdFiles.length, 1);
    assert.deepEqual(fs.readFileSync(source), original);
    assert.equal(fs.existsSync(validSource), false);
    assert.deepEqual(fs.readdirSync(output), ['Valid.zip']);
    const [error] = getOperationErrors(result);
    assert.equal(error.telemetryStage, 'extract-nested');
    assert.equal(error.telemetryReason, 'invalid-archive');
    assert.equal(error.exitCode, 2);
    assert.equal(result.cancelled, false);
});

test('Organizer는 단일 Root_Files 압축 파일의 권 이름과 쉼표를 원본 파일명에서 보존한다', async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-root-files-title-'));
    try {
        const source = path.join(root, '「어서 와, 아빠」 01권.cbz');
        fs.writeFileSync(source, Buffer.alloc(0));
        await replaceZipEntry(source, 'v0000.jpg', Buffer.from('page-1'));
        await replaceZipEntry(source, '0001.jpg', Buffer.from('page-2'));

        const analyzed = await analyzeOrganizerInputs([source], {
            sevenZExe: '',
            lang: 'ko',
        });

        assert.equal(analyzed.skippedFiles.length, 0, analyzed.skippedFiles.join('\n'));
        assert.equal(analyzed.items.length, 1);
        assert.equal(analyzed.items[0].clean_title, '「어서 와, 아빠」');
        assert.equal(analyzed.items[0].volumes.length, 1);
        assert.equal(analyzed.items[0].volumes[0].original_path, 'Root_Files');
        assert.equal(analyzed.items[0].volumes[0].new_name, '「어서 와, 아빠」 01권');
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 출력 폴더의 임시 아카이브를 복사 fallback으로 이동한다', async t => {
    const sevenZExe = find7z();
    if (!sevenZExe) {
        t.skip('7z executable is not available');
        return;
    }

    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-exdev-'));
    try {
        const source = path.join(root, 'Cross Device 01.zip');
        fs.writeFileSync(source, Buffer.alloc(0));
        await replaceZipEntry(source, 'Cross Device 01/001.jpg', Buffer.from('page-1'));
        await replaceZipEntry(source, 'Cross Device 02/001.jpg', Buffer.from('page-2'));

        const analyzed = await analyzeOrganizerInputs([source], {
            sevenZExe: '',
            lang: 'ko',
        });
        analyzed.items[0].out_path = path.join(root, 'network-share');

        let exdevFallbackUsed = false;
        let outputLocalTempUsed = false;
        const renameFile = async (src, dest) => {
            if (path.basename(src).includes('.bookmanager-done-')) {
                outputLocalTempUsed = path.dirname(src) === path.dirname(dest);
                exdevFallbackUsed = true;
                const error = new Error('cross-device link not permitted');
                error.code = 'EXDEV';
                throw error;
            }
            await fsp.rename(src, dest);
        };

        const result = await executeOrganizer(analyzed.items, {
            sevenZExe,
            target_format: 'cbz',
            deleteOriginal: false,
            shouldCancel: () => false,
            renameFile,
            lang: 'ko',
        });

        assert.equal(exdevFallbackUsed, true);
        assert.equal(outputLocalTempUsed, true);
        assert.equal(result.cancelled, false);
        assert.deepEqual(result.stats.error, []);
        assert.equal(result.createdFiles.length, 2);
        assert.equal(fs.existsSync(source), true);
        for (const filePath of result.createdFiles) {
            assert.equal(fs.existsSync(filePath), true);
            const entries = await listZipEntriesFromFile(filePath);
            assert.equal(entries.some(entry => entry.name === '001.jpg'), true);
        }
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 단일 폴더 ZIP 정리를 압축 해제 없이 7z rn으로 처리한다', async t => {
    if (process.platform === 'win32') {
        t.skip('shell wrapper is not available on Windows');
        return;
    }

    const sevenZExe = find7z();
    if (!sevenZExe) {
        t.skip('7z executable is not available');
        return;
    }

    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-rn-fast-'));
    try {
        const source = path.join(root, 'Fast Source.zip');
        fs.writeFileSync(source, Buffer.alloc(0));
        await replaceZipEntry(source, 'Fast Source 01/001.jpg', Buffer.from('page-1'));

        const analyzed = await analyzeOrganizerInputs([source], {
            sevenZExe: '',
            lang: 'ko',
        });
        assert.equal(analyzed.items.length, 1, analyzed.skippedFiles.join('\n'));
        assert.equal(analyzed.items[0].volumes.length, 1);
        assert.equal(analyzed.items[0].volumes[0].type, 'folder');
        analyzed.items[0].out_path = path.join(root, 'output');
        analyzed.items[0].volumes[0].new_name = 'Fast Output';

        const logPath = path.join(root, 'commands.log');
        const wrapperPath = path.join(root, 'organizer-rn-only-7z.sh');
        fs.writeFileSync(
            wrapperPath,
            [
                '#!/bin/sh',
                `printf '%s\\n' "$1" >> ${shellQuote(logPath)}`,
                'if [ "$1" != "rn" ]; then exit 91; fi',
                `exec ${shellQuote(sevenZExe)} "$@"`,
                '',
            ].join('\n'),
        );
        fs.chmodSync(wrapperPath, 0o755);

        const result = await executeOrganizer(analyzed.items, {
            sevenZExe: wrapperPath,
            target_format: 'cbz',
            deleteOriginal: false,
            flatten_folders: false,
            webp_conversion: false,
            shouldCancel: () => false,
            lang: 'ko',
        });

        assert.equal(result.cancelled, false);
        assert.deepEqual(result.stats.error, []);
        assert.equal(fs.readFileSync(logPath, 'utf8').trim(), 'rn');
        assert.equal(result.createdFiles.length, 1);
        assert.equal(path.basename(result.createdFiles[0]), 'Fast Output.cbz');
        assert.equal(fs.existsSync(source), true);

        const outputEntries = await listZipEntriesFromFile(result.createdFiles[0]);
        assert.deepEqual(outputEntries.map(entry => entry.name), ['001.jpg']);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 320개 단일 폴더 ZIP을 세 번의 rn으로 정리하고 내용과 원본 백업을 보존한다', async t => {
    if (process.platform === 'win32') {
        t.skip('shell wrapper is not available on Windows');
        return;
    }
    const sevenZExe = findBundled7z();
    if (!sevenZExe) {
        t.skip('bundled 7z executable is not available');
        return;
    }

    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-rn-batches-'));
    try {
        const expectedPages = new Map(Array.from({ length: 320 }, (_, index) => [
            `${String(index + 1).padStart(4, '0')}.jpg`,
            Buffer.from(`original-page-${index + 1}`),
        ]));
        const source = path.join(root, 'Batch Source.zip');
        const original = await makeZipBuffer(root, path.basename(source), [...expectedPages].map(
            ([name, content]) => [`Pages 01/${name}`, content],
        ));
        const analyzed = await analyzeOrganizerInputs([source], { sevenZExe: '', lang: 'ko' });
        assert.equal(analyzed.items.length, 1, analyzed.skippedFiles.join('\n'));
        assert.equal(analyzed.items[0].volumes.length, 1);
        assert.equal(analyzed.items[0].volumes[0].type, 'folder');
        const outputDir = path.join(root, 'output');
        analyzed.items[0].out_path = outputDir;
        analyzed.items[0].volumes[0].new_name = 'Batch Output';

        const logPath = path.join(root, 'rename-pairs.log');
        const wrapperPath = path.join(root, 'organizer-batched-7z.sh');
        fs.writeFileSync(wrapperPath, [
            '#!/bin/sh',
            'if [ "$1" != "rn" ]; then exit 91; fi',
            `printf '%s\\n' "$((($# - 2) / 2))" >> ${shellQuote(logPath)}`,
            `exec ${shellQuote(sevenZExe)} "$@"`,
            '',
        ].join('\n'));
        fs.chmodSync(wrapperPath, 0o755);

        const result = await executeOrganizer(analyzed.items, {
            sevenZExe: wrapperPath,
            target_format: 'cbz',
            deleteOriginal: true,
            backup_on: true,
            flatten_folders: false,
            webp_conversion: false,
            shouldCancel: () => false,
            lang: 'ko',
        });

        assert.equal(result.cancelled, false);
        assert.deepEqual(result.stats.error, []);
        assert.deepEqual(fs.readFileSync(logPath, 'utf8').trim().split('\n').map(Number), [128, 128, 64]);
        assert.deepEqual(result.createdFiles, [path.join(outputDir, 'Batch Output.cbz')]);
        assert.equal(fs.existsSync(source), false);
        assert.deepEqual(fs.readFileSync(path.join(root, 'bak', path.basename(source))), original);
        assert.deepEqual(fs.readdirSync(outputDir), ['Batch Output.cbz']);
        const outputEntries = await listZipEntriesFromFile(result.createdFiles[0]);
        assert.deepEqual(outputEntries.map(entry => entry.name).sort(), [...expectedPages.keys()].sort());
        const outputArchive = fs.readFileSync(result.createdFiles[0]);
        for (const entry of outputEntries) {
            assert.deepEqual(readZipEntry(outputArchive, entry), expectedPages.get(entry.name), entry.name);
        }
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 긴 Unicode 내부경로를 명령행 예산에 따라 나누고 내용을 보존한다', async t => {
    if (process.platform === 'win32') {
        t.skip('shell wrapper is not available on Windows');
        return;
    }
    const sevenZExe = findBundled7z();
    if (!sevenZExe) {
        t.skip('bundled 7z executable is not available');
        return;
    }

    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-rn-long-'));
    try {
        const folderName = `${'긴시리즈'.repeat(40)} 01`;
        const expectedPages = new Map(Array.from({ length: 32 }, (_, index) => [
            `${'페이지'.repeat(20)} ${String(index + 1).padStart(4, '0')}.jpg`,
            Buffer.from(`long-path-page-${index + 1}`),
        ]));
        const source = path.join(root, 'Long Source.zip');
        const original = await makeZipBuffer(root, path.basename(source), [...expectedPages].map(
            ([name, content]) => [`${folderName}/${name}`, content],
        ));
        const analyzed = await analyzeOrganizerInputs([source], { sevenZExe: '', lang: 'ko' });
        assert.equal(analyzed.items.length, 1, analyzed.skippedFiles.join('\n'));
        assert.equal(analyzed.items[0].volumes.length, 1);
        assert.equal(analyzed.items[0].volumes[0].type, 'folder');
        analyzed.items[0].out_path = path.join(root, 'output');
        analyzed.items[0].volumes[0].new_name = 'Long Output';

        const logPath = path.join(root, 'rename-pairs.log');
        const wrapperPath = path.join(root, 'organizer-long-path-7z.sh');
        fs.writeFileSync(wrapperPath, [
            '#!/bin/sh',
            'if [ "$1" != "rn" ]; then exit 91; fi',
            `printf '%s\\n' "$((($# - 2) / 2))" >> ${shellQuote(logPath)}`,
            `exec ${shellQuote(sevenZExe)} "$@"`,
            '',
        ].join('\n'));
        fs.chmodSync(wrapperPath, 0o755);

        const result = await executeOrganizer(analyzed.items, {
            sevenZExe: wrapperPath,
            target_format: 'cbz',
            deleteOriginal: false,
            flatten_folders: false,
            webp_conversion: false,
            shouldCancel: () => false,
            lang: 'ko',
        });

        assert.equal(result.cancelled, false);
        assert.deepEqual(result.stats.error, []);
        const batchSizes = fs.readFileSync(logPath, 'utf8').trim().split('\n').map(Number);
        assert.ok(batchSizes.length > 1);
        assert.ok(batchSizes.every(size => size > 0 && size < 32));
        assert.equal(batchSizes.reduce((sum, size) => sum + size, 0), 32);
        assert.equal(result.createdFiles.length, 1);
        assert.deepEqual(fs.readFileSync(source), original);
        const outputEntries = await listZipEntriesFromFile(result.createdFiles[0]);
        assert.deepEqual(outputEntries.map(entry => entry.name).sort(), [...expectedPages.keys()].sort());
        const outputArchive = fs.readFileSync(result.createdFiles[0]);
        for (const entry of outputEntries) {
            assert.deepEqual(readZipEntry(outputArchive, entry), expectedPages.get(entry.name), entry.name);
        }
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 마지막 rn 완료 직후 취소되면 원본을 유지하고 출력을 확정하지 않는다', async t => {
    if (process.platform === 'win32') {
        t.skip('shell wrapper is not available on Windows');
        return;
    }
    const sevenZExe = findBundled7z();
    if (!sevenZExe) {
        t.skip('bundled 7z executable is not available');
        return;
    }

    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-rn-cancel-'));
    try {
        const source = path.join(root, 'Cancel Source.zip');
        const original = await makeZipBuffer(root, path.basename(source), [
            ['Pages 01/001.jpg', Buffer.from('original-page')],
        ]);
        const analyzed = await analyzeOrganizerInputs([source], { sevenZExe: '', lang: 'ko' });
        assert.equal(analyzed.items.length, 1, analyzed.skippedFiles.join('\n'));
        assert.equal(analyzed.items[0].volumes.length, 1);
        const outputDir = path.join(root, 'output');
        analyzed.items[0].out_path = outputDir;
        analyzed.items[0].volumes[0].new_name = 'Cancelled Output';

        const completedPath = path.join(root, 'rename-completed');
        const logPath = path.join(root, 'commands.log');
        const wrapperPath = path.join(root, 'organizer-cancel-after-7z.sh');
        fs.writeFileSync(wrapperPath, [
            '#!/bin/sh',
            'if [ "$1" != "rn" ]; then exit 91; fi',
            `printf '%s\\n' "$1" >> ${shellQuote(logPath)}`,
            `${shellQuote(sevenZExe)} "$@"`,
            'organizer_exit_code=$?',
            'if [ "$organizer_exit_code" -ne 0 ]; then exit "$organizer_exit_code"; fi',
            `printf 'completed\\n' > ${shellQuote(completedPath)}`,
            '',
        ].join('\n'));
        fs.chmodSync(wrapperPath, 0o755);

        const result = await executeOrganizer(analyzed.items, {
            sevenZExe: wrapperPath,
            target_format: 'cbz',
            deleteOriginal: true,
            backup_on: true,
            flatten_folders: false,
            webp_conversion: false,
            shouldCancel: () => fs.existsSync(completedPath),
            lang: 'ko',
        });

        assert.equal(fs.existsSync(completedPath), true);
        assert.equal(fs.readFileSync(logPath, 'utf8').trim(), 'rn');
        assert.equal(result.cancelled, true);
        assert.deepEqual(result.stats.error, []);
        assert.deepEqual(result.stats.success, []);
        assert.deepEqual(result.createdFiles, []);
        assert.deepEqual(fs.readFileSync(source), original);
        assert.deepEqual(fs.readdirSync(outputDir), []);
        assert.equal(fs.existsSync(path.join(root, 'bak')), false);
        assert.equal(fs.readdirSync(root).some(name => name.includes('.bookmanager')), false);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 내용 변경이 없는 단일 압축파일을 복사하지 않고 이름만 변경한다', async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-outer-rename-'));
    try {
        const source = path.join(root, 'Original 01.zip');
        fs.writeFileSync(source, Buffer.alloc(0));
        await replaceZipEntry(source, '001.jpg', Buffer.from('page-1'));
        const original = fs.readFileSync(source);

        const analyzed = await analyzeOrganizerInputs([source], {
            sevenZExe: '',
            lang: 'ko',
        });
        analyzed.items[0].volumes[0].new_name = 'Renamed 01';

        let copyCount = 0;
        const result = await executeOrganizer(analyzed.items, {
            sevenZExe: 'unused-7z',
            target_format: 'zip',
            deleteOriginal: true,
            flatten_folders: false,
            webp_conversion: false,
            shouldCancel: () => false,
            copyFile: async (...args) => {
                copyCount += 1;
                return fsp.copyFile(...args);
            },
            lang: 'ko',
        });

        const output = path.join(root, 'Renamed 01.zip');
        assert.equal(copyCount, 0);
        assert.deepEqual(result.stats.error, []);
        assert.deepEqual(result.createdFiles, [output]);
        assert.equal(fs.existsSync(source), false);
        assert.deepEqual(fs.readFileSync(output), original);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer 병렬 실행은 같은 출력 이름을 충돌 없이 선점한다', async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-parallel-'));
    try {
        const sources = [];
        for (const name of ['Input A.zip', 'Input B.zip']) {
            const source = path.join(root, name);
            fs.writeFileSync(source, Buffer.alloc(0));
            await replaceZipEntry(source, '001.jpg', Buffer.from(name));
            sources.push(source);
        }

        const analyzed = await analyzeOrganizerInputs(sources, {
            sevenZExe: '',
            lang: 'ko',
        });
        const outputDir = path.join(root, 'output');
        for (const item of analyzed.items) {
            item.out_path = outputDir;
            item.volumes[0].new_name = 'Shared Name';
        }

        let activeCopies = 0;
        let maxActiveCopies = 0;
        const result = await executeOrganizer(analyzed.items, {
            sevenZExe: 'unused-7z',
            target_format: 'cbz',
            deleteOriginal: false,
            max_threads: 2,
            shouldCancel: () => false,
            copyFile: async (...args) => {
                activeCopies += 1;
                maxActiveCopies = Math.max(maxActiveCopies, activeCopies);
                try {
                    await new Promise(resolve => setTimeout(resolve, 25));
                    return await fsp.copyFile(...args);
                } finally {
                    activeCopies -= 1;
                }
            },
            lang: 'ko',
        });

        assert.equal(maxActiveCopies, 2);
        assert.deepEqual(result.stats.error, []);
        assert.deepEqual(
            result.createdFiles.map(filePath => path.basename(filePath)).sort(),
            ['Shared Name.cbz', 'Shared Name_1.cbz'],
        );
        assert.equal(result.createdFiles.every(filePath => fs.existsSync(filePath)), true);
        assert.equal(sources.every(source => fs.existsSync(source)), true);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 ZIP 안의 내부 ZIP 묶음을 권별 항목으로 분석한다', async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-nested-zips-'));
    try {
        const source = path.join(root, '황천의 츠가이 1~10.zip');
        fs.writeFileSync(source, Buffer.alloc(0));
        for (let index = 1; index <= 10; index += 1) {
            await replaceZipEntry(
                source,
                `황천의 츠가이 ${String(index).padStart(2, '0')}.zip`,
                Buffer.from(`nested-${index}`),
            );
        }

        const analyzed = await analyzeOrganizerInputs([source], {
            sevenZExe: '',
            lang: 'ko',
        });

        assert.equal(analyzed.skippedFiles.length, 0, analyzed.skippedFiles.join('\n'));
        assert.equal(analyzed.items.length, 1);
        assert.equal(analyzed.items[0].volumes.length, 10);
        assert.equal(analyzed.items[0].volumes.every(volume => volume.type === 'archive'), true);
        assert.equal(analyzed.items[0].volumes[0].inner_path.endsWith('.zip'), true);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 내부 ZIP의 실제 이미지 수를 2뎁스 페이지 수로 표시한다', async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-nested-page-count-'));
    try {
        const inner = path.join(root, 'Series 01.zip');
        fs.writeFileSync(inner, Buffer.alloc(0));
        await replaceZipEntry(inner, '001.jpg', Buffer.from('page-1'));
        await replaceZipEntry(inner, 'sub/002.png', Buffer.from('page-2'));
        await replaceZipEntry(inner, 'readme.txt', Buffer.from('not-image'));

        const source = path.join(root, 'Series Pack.zip');
        fs.writeFileSync(source, Buffer.alloc(0));
        await replaceZipEntry(source, 'Series 01.zip', fs.readFileSync(inner));

        const analyzed = await analyzeOrganizerInputs([source], {
            sevenZExe: '',
            lang: 'ko',
        });

        assert.equal(analyzed.skippedFiles.length, 0, analyzed.skippedFiles.join('\n'));
        assert.equal(analyzed.items.length, 1);
        assert.equal(analyzed.items[0].volumes.length, 1);
        assert.equal(analyzed.items[0].volumes[0].image_count, 2);
        assert.equal(analyzed.items[0].page_count, 2);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 macOS 압축 메타데이터 엔트리를 구조 분석에서 제외한다', async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-macosx-'));
    try {
        const inner = path.join(root, '사이코 메트러 2부 01권.cbz');
        fs.writeFileSync(inner, Buffer.alloc(0));
        await replaceZipEntry(inner, '001.jpg', Buffer.from('page-1'));

        const source = path.join(root, '사이코 메트러 2부 01권.zip');
        fs.writeFileSync(source, Buffer.alloc(0));
        await replaceZipEntry(source, '__MACOSX/._사이코 메트러 2부 01권.cbz', fs.readFileSync(inner));
        await replaceZipEntry(source, '사이코 메트러 2부 01권.cbz', fs.readFileSync(inner));

        const analyzed = await analyzeOrganizerInputs([source], {
            sevenZExe: '',
            lang: 'ko',
        });

        assert.equal(analyzed.skippedFiles.length, 0, analyzed.skippedFiles.join('\n'));
        assert.equal(analyzed.items.length, 1);
        assert.equal(analyzed.items[0].volumes.length, 1);
        assert.equal(analyzed.items[0].volumes[0].original_path, '사이코 메트러 2부 01권');
        assert.equal(analyzed.items[0].volumes[0].new_name, '사이코 메트러 2부 01권');
        assert.equal(analyzed.items[0].page_count, 1);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 제목의 부대, 부, 장 숫자를 권수로 오인하지 않는다', async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-title-parts-'));
    try {
        const cases = [
            {
                filename: '에녹 제2부대의 배고픈 원정 밥.zip',
                innerName: '에녹 제2부대의 배고픈 원정 밥.cbz',
                cleanTitle: '에녹 제2부대의 배고픈 원정 밥',
                newName: '에녹 제2부대의 배고픈 원정 밥',
            },
            {
                filename: '사이코 메트러 2부 01권.zip',
                innerName: '사이코 메트러 2부 01권.cbz',
                cleanTitle: '사이코 메트러 2부',
                newName: '사이코 메트러 2부 01권',
            },
            {
                filename: 'Re 제로부터 시작하는 이세계 생활 제5장.zip',
                innerName: 'Re 제로부터 시작하는 이세계 생활 제5장.cbz',
                cleanTitle: 'Re 제로부터 시작하는 이세계 생활 제5장',
                newName: 'Re 제로부터 시작하는 이세계 생활 제5장',
            },
            {
                filename: '북두의 권 세기말 드라마 촬영전.zip',
                innerName: '북두의 권 세기말 드라마 촬영전.cbz',
                cleanTitle: '북두의 권 세기말 드라마 촬영전',
                newName: '북두의 권 세기말 드라마 촬영전',
            },
        ];

        for (const item of cases) {
            const inner = path.join(root, item.innerName);
            fs.writeFileSync(inner, Buffer.alloc(0));
            await replaceZipEntry(inner, '001.jpg', Buffer.from('page-1'));

            const source = path.join(root, item.filename);
            fs.writeFileSync(source, Buffer.alloc(0));
            await replaceZipEntry(source, item.innerName, fs.readFileSync(inner));

            const analyzed = await analyzeOrganizerInputs([source], {
                sevenZExe: '',
                lang: 'ko',
            });

            assert.equal(analyzed.skippedFiles.length, 0, analyzed.skippedFiles.join('\n'));
            assert.equal(analyzed.items.length, 1);
            assert.equal(analyzed.items[0].clean_title, item.cleanTitle);
            assert.equal(analyzed.items[0].core_title, item.cleanTitle);
            assert.equal(analyzed.items[0].volumes.length, 1);
            assert.equal(analyzed.items[0].volumes[0].new_name, item.newName);
        }
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 NFD 제목의 비율과 실제 권수를 폴더명과 추출 제목에 보존한다', async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-title-ratio-'));
    const title = '남녀비 1：5 세계에서도 평범하게 살 수 있을 줄 알았어？';
    try {
        const directory = path.join(root, title.normalize('NFD'));
        fs.mkdirSync(directory);
        for (const [suffix, expectedSuffix] of [['', ''], [' 1권', ' 01권'], [' 02권', ' 02권'], [' 1~3권', ' 01~03권']]) {
            const filename = `${title}${suffix}.cbz`.normalize('NFD');
            const source = path.join(directory, filename);
            fs.writeFileSync(source, Buffer.alloc(0));
            await replaceZipEntry(source, '001.jpg', Buffer.from('page-1'));
            const analyzed = await analyzeOrganizerInputs([source], { sevenZExe: '', lang: 'ko' });
            assert.deepEqual(analyzed.skippedFiles, []);
            assert.equal(analyzed.items.length, 1);
            const [item] = analyzed.items;
            assert.equal(item.clean_title, title);
            assert.equal(item.core_title, title);
            assert.equal(item.series_title, title);
            assert.equal(item.volumes.length, 1);
            const [volume] = item.volumes;
            assert.equal(volume.new_name, `${title}${expectedSuffix}`);
            assert.equal(organizerExtractedTitleName(volume), `${title}${expectedSuffix}`);
            assert.equal(organizerFolderName(item, volume).normalize('NFC'), `${title}${expectedSuffix}`);
            assert.equal(changeOrganizerUnit(volume.new_name, 'volume', 'ko'), `${title}${expectedSuffix}`);
        }

        const nestedSource = path.join(directory, `${title} 1~4권.zip`.normalize('NFD'));
        fs.writeFileSync(nestedSource, Buffer.alloc(0));
        for (const suffix of ['', ' 04권']) {
            await replaceZipEntry(nestedSource, `${title}${suffix}/001.jpg`.normalize('NFD'), Buffer.from('page-1'));
        }
        const analyzed = await analyzeOrganizerInputs([nestedSource], { sevenZExe: '', lang: 'ko' });
        assert.deepEqual(analyzed.skippedFiles, []);
        assert.equal(analyzed.items.length, 1);
        const [item] = analyzed.items;
        assert.deepEqual(item.volumes.map(volume => volume.new_name).sort(), [title, `${title} 04권`].sort());
        for (const volume of item.volumes) {
            assert.equal(organizerExtractedTitleName(volume), volume.new_name);
            assert.equal(organizerFolderName(item, volume).normalize('NFC'), volume.new_name);
        }
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 압축 파일명의 복사본/완료 표기를 책 제목에서 제외한다', async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-copy-marker-'));
    try {
        const source = path.join(root, '[황성] 혈로행 1-2부 完 (UP) (1080px) - 복사본.zip');
        fs.writeFileSync(source, Buffer.alloc(0));
        await replaceZipEntry(source, '혈로행 1부 01-23권 完/혈로행 1부 01권/001.jpg', Buffer.from('page-1'));
        await replaceZipEntry(source, '혈로행 2부 01-14권 完/혈로행 2부 01권/001.jpg', Buffer.from('page-2'));

        const analyzed = await analyzeOrganizerInputs([source], {
            sevenZExe: '',
            lang: 'ko',
        });

        assert.equal(analyzed.skippedFiles.length, 0, analyzed.skippedFiles.join('\n'));
        assert.equal(analyzed.items.length, 1);
        assert.equal(analyzed.items[0].clean_title, '혈로행');
        assert.equal(analyzed.items[0].core_title, '혈로행');
        assert.deepEqual(
            analyzed.items[0].volumes.map(volume => volume.original_path),
            ['혈로행 1부 01-23권 完/혈로행 1부 01권', '혈로행 2부 01-14권 完/혈로행 2부 01권'],
        );
        assert.deepEqual(
            analyzed.items[0].volumes.map(volume => volume.new_name),
            ['혈로행 1부 01권', '혈로행 2부 01권'],
        );
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 이미지 보정 suffix 숫자 대신 앞쪽 권수를 사용한다', async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-image-suffix-'));
    try {
        const source = path.join(root, '프랑켄 프랑 번역본.zip');
        fs.writeFileSync(source, Buffer.alloc(0));
        const cases = [
            ['프랑켄프랑 01_waifu2x_noise2.cbz', '프랑켄 프랑 번역본 01권'],
            ['프랑켄프랑 05_waifu2x_noise2_scale_x0_8.cbz', '프랑켄 프랑 번역본 05권'],
            ['프랑켄프랑 08_waifu2x_noise2_scale_x1_4.cbz', '프랑켄 프랑 번역본 08권'],
        ];

        for (const [innerName] of cases) {
            const inner = path.join(root, innerName);
            fs.writeFileSync(inner, Buffer.alloc(0));
            await replaceZipEntry(inner, '001.jpg', Buffer.from('page-1'));
            await replaceZipEntry(source, innerName, fs.readFileSync(inner));
        }

        const analyzed = await analyzeOrganizerInputs([source], {
            sevenZExe: '',
            lang: 'ko',
        });

        assert.equal(analyzed.skippedFiles.length, 0, analyzed.skippedFiles.join('\n'));
        assert.equal(analyzed.items.length, 1);
        assert.equal(analyzed.items[0].clean_title, '프랑켄 프랑 번역본');
        assert.deepEqual(
            analyzed.items[0].volumes.map(volume => volume.new_name),
            cases.map(([, expectedName]) => expectedName),
        );
        assert.deepEqual(
            analyzed.items[0].volumes.map(volume => volume.extracted_name),
            cases.map(([, expectedName]) => expectedName),
        );
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer는 CP949 이름의 내부 ZIP으로만 구성된 실제 첨부 ZIP을 분석한다', async t => {
    const fixture = path.resolve('test/황천의 츠가이 1~10.zip'.normalize('NFD'));
    if (!fs.existsSync(fixture)) {
        t.skip('local fixture is not available');
        return;
    }

    const analyzed = await analyzeOrganizerInputs([fixture], {
        sevenZExe: '',
        lang: 'ko',
    });

    assert.equal(analyzed.skippedFiles.length, 0, analyzed.skippedFiles.join('\n'));
    assert.equal(analyzed.items.length, 1);
    assert.equal(analyzed.items[0].clean_title, '황천의 츠가이');
    assert.equal(analyzed.items[0].core_title, '황천의 츠가이');
    assert.equal(analyzed.items[0].volumes.length, 10);
    assert.equal(analyzed.items[0].volumes[0].inner_path, '황천의 츠가이 01.zip');
    assert.equal(analyzed.items[0].volumes[9].new_name, '황천의 츠가이 10권');
});

test('Organizer는 다중 leaf를 개별 아카이브로 만들고 백업한다', async t => {
    const sevenZExe = find7z();
    if (!sevenZExe) {
        t.skip('7z executable is not available');
        return;
    }

    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-'));
    try {
        const input = path.join(root, 'input');
        fs.mkdirSync(path.join(input, 'Series 1권'), { recursive: true });
        fs.mkdirSync(path.join(input, 'Series 2권'), { recursive: true });
        fs.writeFileSync(path.join(input, 'Series 1권', '001.png'), Buffer.from('page-1'));
        fs.writeFileSync(path.join(input, 'Series 2권', '001.png'), Buffer.from('page-2'));
        const source = path.join(root, 'Series.zip');
        const packed = spawnSync(sevenZExe, ['a', '-tzip', source, '*'], {
            cwd: input,
            stdio: 'ignore',
        });
        assert.equal(packed.status, 0);

        const analyzed = await analyzeOrganizerInputs([source], { sevenZExe, lang: 'ko' });
        assert.equal(analyzed.items.length, 1);
        assert.equal(analyzed.items[0].volumes.length, 2);

        const output = path.join(root, 'output');
        analyzed.items[0].out_path = output;
        const result = await executeOrganizer(analyzed.items, {
            sevenZExe,
            target_format: 'cbz',
            backup_on: true,
            shouldCancel: () => false,
            lang: 'ko',
        });

        assert.equal(result.cancelled, false);
        assert.equal(result.stats.success.length, 1);
        assert.equal(result.createdFiles.length, 2);
        assert.equal(result.createdFiles.every(filePath => filePath.endsWith('.cbz') && fs.existsSync(filePath)), true);
        assert.equal(fs.existsSync(source), false);
        assert.equal(fs.existsSync(path.join(root, 'bak', 'Series.zip')), true);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer 평탄화는 이미지 파일명을 유지한다', async t => {
    const sevenZExe = find7z();
    if (!sevenZExe) {
        t.skip('7z executable is not available');
        return;
    }

    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-flat-names-'));
    try {
        const input = path.join(root, 'input');
        fs.mkdirSync(path.join(input, 'Pages'), { recursive: true });
        fs.writeFileSync(path.join(input, 'Pages', 'Cover Image.JPG'), Buffer.from('cover'));
        fs.writeFileSync(path.join(input, 'Pages', 'page_01.png'), Buffer.from('page'));
        const source = path.join(root, 'Book.zip');
        const packed = spawnSync(sevenZExe, ['a', '-tzip', source, '*'], {
            cwd: input,
            stdio: 'ignore',
        });
        assert.equal(packed.status, 0);

        const analyzed = await analyzeOrganizerInputs([source], { sevenZExe, lang: 'ko' });
        const output = path.join(root, 'output');
        analyzed.items[0].out_path = output;
        let fallbackCopies = 0;
        const result = await executeOrganizer(analyzed.items, {
            sevenZExe,
            target_format: 'cbz',
            flatten_folders: true,
            deleteOriginal: false,
            shouldCancel: () => false,
            linkFile: async () => {
                const error = new Error('hard links are unavailable');
                error.code = 'EPERM';
                throw error;
            },
            flatCopyFile: async (...args) => {
                fallbackCopies += 1;
                return fsp.copyFile(...args);
            },
            lang: 'ko',
        });

        assert.equal(result.stats.error.length, 0, result.stats.error.join('\n'));
        assert.equal(fallbackCopies, 2);
        const entries = await listZipEntriesFromFile(result.createdFiles[0]);
        assert.deepEqual(
            entries.filter(entry => !entry.isDir).map(entry => entry.name).sort(),
            ['Cover Image.JPG', 'page_01.png'],
        );
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer 평탄화는 루트 이미지를 임시 폴더에서 다시 복사하지 않는다', async t => {
    const sevenZExe = find7z();
    if (!sevenZExe) {
        t.skip('7z executable is not available');
        return;
    }

    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-flat-root-images-'));
    try {
        const input = path.join(root, 'input');
        fs.mkdirSync(input, { recursive: true });
        fs.writeFileSync(path.join(input, '001.jpg'), Buffer.from('page-1'));
        fs.writeFileSync(path.join(input, '002.jpg'), Buffer.from('page-2'));
        const source = path.join(root, 'Root Images.zip');
        const packed = spawnSync(sevenZExe, ['a', '-tzip', source, '*'], {
            cwd: input,
            stdio: 'ignore',
        });
        assert.equal(packed.status, 0);

        const analyzed = await analyzeOrganizerInputs([source], { sevenZExe, lang: 'ko' });
        analyzed.items[0].out_path = path.join(root, 'output');
        let linkedImages = 0;
        const result = await executeOrganizer(analyzed.items, {
            sevenZExe,
            target_format: 'cbz',
            flatten_folders: true,
            deleteOriginal: false,
            shouldCancel: () => false,
            linkFile: async (...args) => {
                linkedImages += 1;
                return fsp.link(...args);
            },
            lang: 'ko',
        });

        assert.equal(result.stats.error.length, 0, result.stats.error.join('\n'));
        assert.equal(linkedImages, 2);
        const entries = await listZipEntriesFromFile(result.createdFiles[0]);
        assert.deepEqual(
            entries.filter(entry => !entry.isDir).map(entry => entry.name).sort(),
            ['001.jpg', '002.jpg'],
        );
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('Organizer 취소는 원본을 보존하고 결과를 만들지 않는다', async t => {
    const sevenZExe = find7z();
    if (!sevenZExe) {
        t.skip('7z executable is not available');
        return;
    }

    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-organizer-cancel-'));
    try {
        const input = path.join(root, 'input');
        fs.mkdirSync(input, { recursive: true });
        fs.writeFileSync(path.join(input, '001.png'), Buffer.from('page'));
        const source = path.join(root, 'Cancel.zip');
        spawnSync(sevenZExe, ['a', '-tzip', source, '*'], { cwd: input, stdio: 'ignore' });
        const original = fs.readFileSync(source);
        const analyzed = await analyzeOrganizerInputs([source], { sevenZExe, lang: 'ko' });

        const result = await executeOrganizer(analyzed.items, {
            sevenZExe,
            shouldCancel: () => true,
            lang: 'ko',
        });

        assert.equal(result.cancelled, true);
        assert.deepEqual(result.createdFiles, []);
        assert.equal(fs.existsSync(source), true);
        assert.deepEqual(fs.readFileSync(source), original);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});
