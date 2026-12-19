import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { createServer } from 'vite';

test('폴더 스캔 안내는 한 곳에만 표시하고 하위 폴더 포함과 파일만보기는 목록을 반복 갱신하지 않는다', async t => {
    if (process.env.BOOKMANAGER_RENDERER_TESTS !== '1' || (process.platform === 'linux' && !process.env.DISPLAY)) {
        t.skip('Set BOOKMANAGER_RENDERER_TESTS=1 with a display to run the isolated Electron renderer.');
        return;
    }
    const projectRoot = fileURLToPath(new URL('..', import.meta.url));
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'folder-files-only-')));
    let server;
    try {
        await fs.writeFile(path.join(directory, 'fixture.jsx'), `
import React, { Profiler } from 'react';
import { createRoot } from 'react-dom/client';
import { FolderTab } from ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/tabs/FolderTab.jsx')}`)};
import { applyMotionPreference } from ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/motionPolicy.js')}`)};
import { translate } from ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/utils/i18n.js')}`)};
import ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/styles/App.css')}`)};
import ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/styles/global.css')}`)};
import ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/styles/Workspace.css')}`)};
import ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/styles/AppAppearance.css')}`)};
const t = (key, values) => translate(key, 'ko', values);
const check = (condition, message) => { if (!condition) throw new Error(message); };
const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
const delay = duration => new Promise(resolve => setTimeout(resolve, duration));
async function until(predicate, message) {
    const deadline = performance.now() + 8000;
    while (performance.now() < deadline) {
        if (predicate()) return;
        await frame();
    }
    throw new Error(message);
}
const cover = 'data:image/svg+xml,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="120" height="180"><rect width="120" height="180" fill="#36536c"/></svg>');
let folders;
let books;
let byPath;
function configureScenario(scenario) {
    folders = Array.from({ length: scenario === 'shrink' ? 1500 : 100 }, (_, index) => ({
        path: '/fixture/folder-' + index, full_path: '/fixture/folder-' + index,
        name: 'Folder ' + String(index).padStart(3, '0'), isDirectory: true, size: 0, mtime: 1, exists: true,
        ...(scenario === 'size-sort' && index % 4 === 0 ? {
            cover, folder_covers: [{ cover: cover.replace('36536c', '639ba0') }, { cover: cover.replace('36536c', 'ca8041') }],
        } : {}),
    }));
    books = folders.slice(0, scenario === 'shrink' ? 200 : 100).flatMap((folder, index) =>
        Array.from({ length: scenario === 'shrink' ? 2 : 48 }, (_, part) => ({
            path: folder.path + '/book-' + part + '.epub', full_path: folder.path + '/book-' + part + '.epub',
            name: 'Book ' + String(index).padStart(3, '0') + '-' + part + '.epub',
            folder_path: folder.path, ext: '.epub', isDirectory: false, size: 1024, mtime: 1, exists: true, cache_source: 'quick',
        })));
    byPath = new Map([...folders, ...books].map(file => [file.path, file]));
    for (const folder of folders) folder.recursiveFileCount = 0;
    for (const book of books) {
        const parent = byPath.get(book.folder_path);
        parent.recursiveFileCount++;
        parent.size += book.size;
    }
}
let scans = 0;
let previews = 0;
let commits = 0;
let mutations = 0;
window.electronAPI = {
    getRoots: async () => [], getSpecialPaths: async () => ({}), getLibraryScanStates: async () => ({}),
    getReadingStates: async () => [], listRecentReading: async () => [],
    stat: async filePath => ({ isDirectory: !filePath.endsWith('.epub'), isFile: filePath.endsWith('.epub'), mtime: 1 }),
    readDir: async filePath => filePath === '/fixture' ? folders : [],
    scanFolder: async (_folderPath, options) => {
        scans += 1;
        await delay(20);
        return options.includeSubfolders ? [...folders, ...books] : folders;
    },
    getFilePreview: async filePath => {
        previews += 1;
        await delay(5);
        const file = byPath.get(filePath);
        return file ? { success: true, file: { ...file, cover, title: file.name, author: 'Author', has_metadata: true, cache_source: 'database' } } : { success: false };
    },
    readingLists: async () => ({ success: true, collections: [], wishlistCount: 0, recentAddedCount: 0, recentUpdatedCount: 0 }),
};
applyMotionPreference('reduced');
const root = createRoot(document.getElementById('root'));
const view = () => document.querySelector('.view-container');
const items = () => [...(view()?.querySelectorAll('[data-file-path]') || [])];
const folderItems = () => items().filter(item => !item.dataset.filePath.endsWith('.epub'));
const button = key => [...document.querySelectorAll('button')].find(item => item.getAttribute('aria-label') === t(key));
async function openFilter() {
    const trigger = document.querySelector('.folder-filter-control button');
    if (trigger.getAttribute('aria-expanded') !== 'true') trigger.click();
    await until(() => button('folder.toolbar.files_only') && trigger.getAttribute('aria-expanded') === 'true', 'Missing folder filter options');
}
const scroller = () => view()?.querySelector('.file-table-container, .tile-grid, .thumbnail-grid');
const idle = () => view()?.getAttribute('aria-busy') === 'false';
const snapshot = () => ({ scans, previews, commits, mutations });
let mountKey = 0;
function checkFolderLayers(mode) {
    const card = view().querySelector('.folder-item-cover-card:has(.is-back)');
    check(card, mode + ': missing folder cover stack');
    for (const [layer, degrees, scale] of [['middle', 1, 0.98], ['back', 2, 0.96]]) {
        const css = getComputedStyle(card.querySelector('.folder-cover-layer.is-' + layer));
        const matrix = new DOMMatrixReadOnly(css.transform);
        check(Math.abs(Math.atan2(matrix.b, matrix.a) * 180 / Math.PI - degrees) < 0.01, mode + ': incorrect rotation for ' + layer);
        check(Math.abs(Math.hypot(matrix.a, matrix.b) - scale) < 0.001, mode + ': incorrect scale for ' + layer);
        check(css.opacity === (layer === 'back' ? '0.75' : '1') && css.filter === (layer === 'back' ? 'blur(0.5px)' : 'none'), mode + ': incorrect depth for ' + layer);
    }
    const front = card.querySelector(':scope > :is(.thumb-image, .tile-image, .table-cover-image)');
    check(front.offsetTop === 0 && front.offsetLeft === 0 && front.offsetWidth < card.offsetWidth, mode + ': incorrect front cover offset');
}
async function verify(mode, scenario) {
    document.documentElement.dataset.appMode = mode === 'tile' ? 'light' : 'dark';
    configureScenario(scenario);
    root.render(<Profiler id="folder" onRender={() => { commits += 1; }}><FolderTab key={++mountKey}
        config={{ libraries: [], folder_sort_key: 'size', folder_last_path: '/fixture', folder_view_mode: mode, folder_item_scales: { table: 75, tile: 50, thumbnail: 50 } }}
        t={t} saveConfig={async () => {}} showToast={() => {}} /></Profiler>);
    await frame();
    await until(() => folderItems().length > 0 && idle(), mode + ': initial folder list did not load');
    const status = () => document.querySelector('.right-bottom-bar .status-info').textContent;
    const fileTotals = scenario === 'shrink' ? '파일 400개 · 400.0 KB' : '파일 4,800개 · 4.7 MB';
    const folderTotals = (scenario === 'shrink' ? '폴더 1,500개' : '폴더 100개') + ' · ' + fileTotals;
    await until(() => status() === folderTotals, mode + ': folder totals missing before expanding children');
    if (scenario === 'size-sort') {
        await until(() => view().querySelector('.folder-item-cover-card .is-back > img')?.naturalWidth, mode + ': nested covers did not load');
        checkFolderLayers(mode);
    }
    await openFilter();
    check(button('folder_inc_sub_on').getAttribute('aria-checked') === 'false', mode + ': recursive filtering must start off');
    button('folder.toolbar.files_only').click();
    await until(() => !folderItems().length && status() === fileTotals, mode + ': hidden folders lost their file totals');
    button('folder.toolbar.files_only').click();
    await until(() => folderItems().length && status() === folderTotals, mode + ': totals missing after restoring folder rows');
    button('folder_inc_sub_on').click();
    await until(() => button('folder_inc_sub_on')?.getAttribute('aria-checked') === 'true' && idle(), mode + ': recursive list did not load');
    document.querySelector('.folder-filter-view').click();
    await delay(1000);
    check(status() === folderTotals, mode + ': expanding subfolders changed totals: ' + status());
    scroller().scrollTop = scenario === 'shrink' ? scroller().scrollHeight : 3000;
    await frame();
    await frame();
    const initialScroll = scroller().scrollTop;
    check(initialScroll > 0, mode + ': fixture must be scrolled before filtering');
    await openFilter();
    button('folder.toolbar.files_only').click();
    const scrollSamples = [];
    for (let index = 0; index < 20; index += 1) {
        await frame();
        scrollSamples.push({ top: scroller()?.scrollTop, height: scroller()?.scrollHeight, count: items().length });
    }

    check(scrollSamples.filter(sample => sample.count === 0).length <= 1, mode + ': filtering leaves repeated empty virtual windows: ' + JSON.stringify(scrollSamples));
    await until(() => button('folder.toolbar.files_only')?.getAttribute('aria-checked') === 'true' && items().length > 0 && folderItems().length === 0, mode + ': folders were not hidden');
    check(status() === fileTotals, mode + ': file-only totals incorrect: ' + status());
    const observer = new MutationObserver(records => { mutations += records.length; });
    observer.observe(view(), { childList: true, subtree: true, attributes: true, characterData: true });
    await delay(1200);
    const before = snapshot();
    const stableScroll = scroller().scrollTop;
    const stablePaths = JSON.stringify(items().map(item => item.dataset.filePath));
    await delay(1200);
    const after = snapshot();
    observer.disconnect();
    check(scroller().scrollTop === stableScroll, mode + ': scroll position keeps moving');
    check(JSON.stringify(items().map(item => item.dataset.filePath)) === stablePaths, mode + ': visible files keep changing');
    check(after.scans === before.scans, mode + ': scans keep restarting');
    check(after.previews === before.previews, mode + ': previews keep restarting');
    check(after.commits - before.commits <= 2, mode + ': list keeps rendering: ' + JSON.stringify({ before, after }));
    check(after.mutations === before.mutations, mode + ': settled list keeps mutating');
    const scanCount = scans;
    button('folder.toolbar.files_only').click();
    await until(() => folderItems().length > 0, mode + ': folders were not restored');
    check(scans === scanCount, mode + ': files-only toggle unexpectedly rescanned');
    return { mode, scenario, scans: after.scans - before.scans, previews: after.previews - before.previews, commits: after.commits - before.commits, mutations: after.mutations - before.mutations };
}
async function verifyScanFeedback() {
    let releaseInitial, releaseRecursive, quickFiles, progress;
    const stopped = [];
    const batch = folders.slice(0, 3);
    const api = window.electronAPI;
    api.readDir = () => new Promise(resolve => { releaseInitial = resolve; });
    api.getFilePreview = async () => ({ success: false });
    api.stopTask = async task => stopped.push(task);
    api.onFolderQuickFiles = callback => { quickFiles = callback; };
    api.onScanProgress = callback => { progress = callback; };
    api.scanFolder = async (folderPath, options) => {
        if (options.reportQuickFiles) {
            const request = { folderPath, requestId: options.requestId, cacheKey: options.resultCacheKey };
            progress({ ...request, progress: 38, message: '폴더 38개 확인 중' });
            quickFiles({ ...request, files: batch });
            await new Promise(resolve => { releaseRecursive = resolve; });
        }
        return batch;
    };
    const feedback = () => document.querySelector('.folder-scan-feedback');
    const singleCaption = message => {
        const text = document.querySelector('.folder-right-panel').innerText;
        check(text.split(message).length === 2 && !text.includes(t('msg_loading_list')), 'Duplicated loading caption');
        check(!idle() && !view().querySelector('.recent-reading-state, .browse-empty'), 'Another state is beneath the scan');
    };
    document.documentElement.dataset.appMode = 'light';
    applyMotionPreference('full');
    root.render(<FolderTab key={++mountKey} config={{ libraries: [], folder_last_path: '/fixture', folder_view_mode: 'thumbnail' }}
        t={t} saveConfig={async () => {}} showToast={() => {}} />);
    await until(() => releaseInitial && view()?.querySelector('.folder-scan-feedback.is-empty img')?.naturalWidth, 'Missing scan artwork');
    singleCaption(t('folder.status.scanning'));
    const track = feedback().querySelector('[role="progressbar"]');
    const fill = track.querySelector('span');
    const checkStopPosition = () => {
        const bar = feedback().querySelector('[role="progressbar"]').getBoundingClientRect();
        const stop = feedback().querySelector('button').getBoundingClientRect();
        check(bar.width > 0 && stop.top > bar.bottom, 'Stop button must sit below the scan meter');
        check(Math.abs(stop.left + stop.width / 2 - bar.left - bar.width / 2) < 1, 'Stop button must be centered under the meter');
    };
    checkStopPosition();
    const slide = fill.getAnimations().find(animation => animation.animationName === 'workspace-pending');
    check(slide && slide.effect.getTiming().iterations === Infinity, 'Indeterminate scan needs a repeating meter');
    const { duration } = slide.effect.getTiming();
    const bounds = track.getBoundingClientRect();
    for (const cycle of [0, 1]) {
        slide.currentTime = cycle * duration;
        check(fill.getBoundingClientRect().right <= bounds.left + 1, 'Scan meter must enter from the left every cycle');
        slide.currentTime = (cycle + 0.999) * duration;
        check(fill.getBoundingClientRect().left >= bounds.right - 1, 'Scan meter must exit on the right before repeating');
    }
    const cat = feedback().querySelector('img').src;
    applyMotionPreference('reduced');
    await until(() => feedback().querySelector('img').src !== cat, 'Reduced motion left a GIF running');
    check(!fill.getAnimations().length, 'Reduced motion left the scan meter moving');
    progress({ folderPath: '/fixture', progress: 38 });
    await until(() => track.getAttribute('aria-valuenow') === '38', 'Missing percentage before the first batch');
    checkStopPosition();
    check(Math.abs(fill.getBoundingClientRect().left - track.getBoundingClientRect().left) < 1
        && Math.abs(fill.getBoundingClientRect().width - track.getBoundingClientRect().width * 0.38) < 1,
        'Known scan progress must fill the track to the reported percentage');
    feedback().querySelector('button').click();
    await until(() => idle() && !feedback() && stopped.includes('folder:scan'), 'Cancel did not end the scan');
    releaseInitial(batch);
    await frame();
    check(!items().length && view().innerText.includes(t('folder_library_scan_cancelled')), 'Cancelled scan was treated as an empty or completed folder');

    api.readDir = async () => batch;
    view().querySelector('.browse-empty button').click();
    await until(() => idle() && folderItems().length > 0, 'Retry did not restore the folder');
    await openFilter();
    button('folder_inc_sub_on').click();
    await until(() => releaseRecursive && folderItems().length && document.querySelector('.status-info .folder-scan-feedback.is-compact'), 'First batch did not move feedback below the list');
    singleCaption('폴더 38개 확인 중');
    const meter = feedback().querySelector('[role="progressbar"]');
    checkStopPosition();
    check(meter.getAttribute('aria-valuenow') === '38', 'Scan progress was lost');
    check(meter.getBoundingClientRect().left > feedback().querySelector('.folder-scan-caption').getBoundingClientRect().right, 'Progress overlaps the caption');
    releaseRecursive();
    await until(() => idle() && !feedback() && folderItems().length, 'Progress did not clear after completion');
}
window.runFolderFilesOnlyTests = async () => {
    const results = [];
    for (const scenario of ['shrink', 'size-sort']) {
        for (const mode of ['table', 'tile', 'thumbnail']) results.push(await verify(mode, scenario));
    }
    await verifyScanFeedback();
    root.unmount();
    return results;
};
`);
        await fs.writeFile(path.join(directory, 'index.html'), '<!doctype html><html><head><meta charset="utf-8"><style>html,body,#root{margin:0;width:100%;height:100%;overflow:hidden}</style></head><body><div id="root"></div><script type="module" src="/fixture.jsx"></script></body></html>');
        server = await createServer({
            configFile: false, root: directory, cacheDir: path.join(directory, '.vite'), logLevel: 'error',
            resolve: { alias: { react: path.join(projectRoot, 'node_modules/react'), 'react-dom': path.join(projectRoot, 'node_modules/react-dom') } },
            server: { host: '127.0.0.1', port: 5174, strictPort: false, fs: { allow: [directory, projectRoot] } },
        });
        await server.listen();
        const fixtureUrl = `http://127.0.0.1:${server.httpServer.address().port}/`;
        await fs.writeFile(path.join(directory, 'main.cjs'), `
const { app, BrowserWindow } = require('electron');
app.setPath('userData', ${JSON.stringify(path.join(directory, 'profile'))});
app.disableHardwareAcceleration();
app.whenReady().then(async () => {
    const window = new BrowserWindow({ show: false, width: 1280, height: 900, useContentSize: true, webPreferences: { backgroundThrottling: false } });
    window.webContents.on('console-message', (_event, level, message) => {
        if (level >= 2) console.error(message);
    });
    await window.loadURL(${JSON.stringify(fixtureUrl)});
    const result = await window.webContents.executeJavaScript('window.runFolderFilesOnlyTests()');
    console.log('FOLDER_FILES_ONLY_RESULT=' + JSON.stringify(result));
    app.exit(0);
}).catch(error => { console.error(error); app.exit(1); });
`);
        const env = { ...process.env };
        delete env.ELECTRON_RUN_AS_NODE;
        const output = await new Promise((resolve, reject) => {
            const child = spawn(createRequire(import.meta.url)('electron'), [path.join(directory, 'main.cjs')], { env, stdio: ['ignore', 'pipe', 'pipe'] });
            let result = '';
            child.stdout.on('data', data => { result += data; });
            child.stderr.on('data', data => { result += data; });
            const timeout = setTimeout(() => { child.kill(); reject(new Error('Folder files-only renderer timed out: ' + result)); }, 60000);
            child.once('error', error => { clearTimeout(timeout); reject(error); });
            child.once('close', code => { clearTimeout(timeout); resolve({ code, result }); });
        });
        assert.equal(output.code, 0, output.result);
        const payload = output.result.match(/FOLDER_FILES_ONLY_RESULT=(.+)/)?.[1];
        assert.ok(payload, output.result);
        const results = JSON.parse(payload);
        assert.deepEqual(results.map(result => result.mode), ['table', 'tile', 'thumbnail', 'table', 'tile', 'thumbnail']);
        for (const result of results) t.diagnostic(JSON.stringify(result));
    } finally {
        await server?.close();
        await fs.rm(directory, { recursive: true, force: true, maxRetries: 4, retryDelay: 120 });
    }
});
