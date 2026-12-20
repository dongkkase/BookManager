import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { createServer } from 'vite';

test('폴더 표의 날짜·용량 정렬과 단계별 스캔 이후 용량 유지가 동작한다', async t => {
    if (process.env.BOOKMANAGER_RENDERER_TESTS !== '1' || (process.platform === 'linux' && !process.env.DISPLAY)) {
        t.skip('Set BOOKMANAGER_RENDERER_TESTS=1 with a display to run Electron.');
        return;
    }
    const projectRoot = fileURLToPath(new URL('..', import.meta.url));
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'folder-sorting-render-')));
    let server;
    try {
        const source = relative => JSON.stringify('/@fs/' + path.join(projectRoot, relative));
        await fs.writeFile(path.join(directory, 'fixture.jsx'), `
import React, { useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import FileTableView from ${source('src/components/folder/FileTableView.jsx')};
import { useFolderScan } from ${source('src/hooks/useFolderScan.js')};
import { FOLDER_COLUMNS } from ${source('src/folderColumnLayout.js')};
const t = key => key;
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
const options = { includeDirectories: true, includeSubfolders: false, fastInitial: true };
const rows = [
    { name: '111', created: '2026-12-01T00:02:00Z', modified: '2026-12-01T00:01:00Z', size: 2048 },
    { name: '222', created: '2026-12-01T00:00:00Z', modified: '2026-12-01T00:02:00Z', size: 0 },
    { name: '333', created: '2026-12-01T00:01:00Z', modified: '2026-12-01T00:00:00Z', size: null },
].map(row => ({ ...row, path: '/fixture/' + row.name, isDirectory: true, mtime: 1 }));
const book = { name: 'Book.cbz', path: '/fixture/Book.cbz', isDirectory: false, size: 1024 };
let includeBook = true;
const calls = [];
let readyListener;
let releaseSizes;
window.electronAPI = {
    readDir: async () => [...rows, ...(includeBook ? [{ ...book, isFile: true }] : [])],
    onFolderFileReady: listener => { readyListener = listener; return () => {}; },
    scanFolder: async (folderPath, request) => {
        calls.push(request);
        if (!request.calculateDirectorySizes) {
            for (const row of rows) readyListener?.({ folderPath, requestId: request.requestId, cacheKey: request.resultCacheKey, file: { ...row, size: null } });
            return [...rows.map(({ size, ...row }) => row), ...(includeBook ? [book] : [])];
        }
        await new Promise(resolve => { releaseSizes = resolve; });
        return [...rows, ...(includeBook ? [book] : [])];
    },
};
function App() {
    const scan = useFolderScan(t);
    const [sort, setSort] = useState({ key: 'name', order: 'asc' });
    useEffect(() => { scan.scanFolder('/fixture', options); }, []);
    window.applyMetadata = () => scan.updateCachedFiles('/fixture', options, rows.map(({ size, ...row }) => ({ ...row, cover: '' })));
    return <FileTableView files={scan.getCachedFiles('/fixture', options)} t={t}
        sortKey={sort.key} sortOrder={sort.order}
        onSort={key => setSort(previous => ({ key, order: previous.key === key && previous.order === 'asc' ? 'desc' : 'asc' }))}
        columnLayout={FOLDER_COLUMNS.map(column => ({ ...column, visible: ['name', 'created', 'modified', 'size'].includes(column.key) }))} />;
}
const root = createRoot(document.getElementById('root'));
root.render(<App />);
const names = () => [...document.querySelectorAll('tr[data-file-path]')].map(row => row.dataset.filePath.split('/').at(-1));
async function sortBy(key, expected) {
    document.querySelector('th[data-column-key="' + key + '"]').click();
    await until(() => names().join(',') === [...expected, ...(includeBook ? ['Book.cbz'] : [])].join(','), key + ': incorrect order: ' + names());
}
window.runSortingTests = async () => {
    await until(() => names().length === 4 && releaseSizes, 'Initial rows did not load');
    await until(() => document.querySelector('tr[data-file-path="/fixture/111"]').textContent.includes('2026'), 'Date metadata did not stream before size calculation finished');
    await sortBy('modified', ['333', '111', '222']);
    await sortBy('modified', ['222', '111', '333']);
    await sortBy('created', ['222', '333', '111']);
    await sortBy('created', ['111', '333', '222']);
    releaseSizes();
    await until(() => document.body.textContent.includes('2.0 KB'), 'Calculated folder sizes did not render');
    await sortBy('size', ['222', '111', '333']);
    await sortBy('size', ['111', '222', '333']);
    window.applyMetadata();
    await delay(250);
    const folderRows = rows.map(row => document.querySelector('tr[data-file-path="' + row.path + '"]'));
    check(folderRows[0].textContent.includes('2.0 KB'), 'Metadata refresh erased the calculated size');
    check(folderRows[1].textContent.includes('0 B'), 'Empty folder size is missing');
    check(folderRows[2].textContent.includes('-'), 'Unknown size must be distinguishable from zero');
    check(names().join(',') === '111,222,333,Book.cbz', 'Metadata refresh changed size sorting');
    check(calls.length === 2 && calls[0].calculateDirectorySizes === false && calls[1].calculateDirectorySizes === true, 'Folder sizes must be calculated once in the background metadata scan');
    includeBook = false;
    releaseSizes = null;
    calls.length = 0;
    root.render(<App key="folders-only" />);
    await until(() => names().length === 3 && releaseSizes, 'Folders without listed books did not start background size calculation');
    releaseSizes();
    await until(() => document.body.textContent.includes('2.0 KB'), 'Folder-only sizes did not render');
    await sortBy('size', ['222', '111', '333']);
    check(calls.length === 2, 'Folder-only listing must complete both scan stages');
    root.unmount();
    return { dateSortDirections: 4, sizeSortDirections: 2, scans: calls.length, foldersOnly: true };
};
`);
        await fs.writeFile(path.join(directory, 'index.html'), '<div id="root"></div><script type="module" src="/fixture.jsx"></script>');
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
    const window = new BrowserWindow({ show: false, width: 1280, height: 900, webPreferences: { backgroundThrottling: false } });
    window.webContents.on('console-message', (_event, level, message) => { if (level >= 2) console.error(message); });
    await window.loadURL(${JSON.stringify(fixtureUrl)});
    console.log('SORTING_RESULT=' + JSON.stringify(await window.webContents.executeJavaScript('window.runSortingTests()')));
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
            const timeout = setTimeout(() => { child.kill(); reject(new Error('Folder sorting renderer timed out: ' + result)); }, 30000);
            child.once('error', error => { clearTimeout(timeout); reject(error); });
            child.once('close', code => { clearTimeout(timeout); resolve({ code, result }); });
        });
        assert.equal(output.code, 0, output.result);
        const result = output.result.match(/SORTING_RESULT=(.+)/)?.[1];
        assert.ok(result, output.result);
        assert.deepEqual(JSON.parse(result), { dateSortDirections: 4, sizeSortDirections: 2, scans: 2, foldersOnly: true });
    } finally {
        await server?.close();
        await fs.rm(directory, { recursive: true, force: true });
    }
});
