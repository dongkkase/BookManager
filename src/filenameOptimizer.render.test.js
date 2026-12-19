import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import fs from 'node:fs/promises';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { createServer } from 'vite';

test('파일명 최적화는 폴더별 미리보기와 직접 수정을 제공하고 선택한 항목만 실행·복원한다', async t => {
    if (process.env.BOOKMANAGER_RENDERER_TESTS !== '1' || (process.platform === 'linux' && !process.env.DISPLAY)) {
        return t.skip('Set BOOKMANAGER_RENDERER_TESTS=1 with a display to run the isolated Electron renderer.');
    }
    const root = fileURLToPath(new URL('..', import.meta.url));
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'filename-optimizer-render-')));
    const source = file => JSON.stringify('/@fs/' + path.join(root, 'src', file).replaceAll('\\', '/'));
    let server;
    try {
        await fs.writeFile(path.join(directory, 'fixture.jsx'), `
import React from 'react';
import { createRoot } from 'react-dom/client';
import Tool from ${source('features/fileTools/filenameOptimizer/FilenameOptimizerTool.jsx')};
import { translate } from ${source('utils/i18n.js')};
import ${source('styles/global.css')};
import ${source('styles/App.css')};

const t = (key, values) => translate(key, 'ko', values);
const requests = [];
const undos = [];
const changed = [];
const rootPath = '/books';
const candidate = (directory, name, newName, occupied = false) => ({
    path: directory + '/' + name, directory, name, newName, reason: 'jamo', review: false, occupied, conflict: occupied,
});
const main = candidate('/books/A', 'ㄴㅏ ㅎㅗㄴㅈㅏ ㅅㅏㄴㄷㅏ.txt', '나 혼자 산다.txt');
const conflict = candidate('/books/A', 'ㄱㅏ.txt', '가.txt', true);
const other = candidate('/books/B', 'ㅅㅗㅅㅓㄹ.bin', '소설.bin');
const review = { ...candidate('/books/B', 'ㅇㅏㄱㄱㅣ.zip', '악기.zip'), review: true };
const files = [main, conflict, other, review];
const replacement = '나 혼자 산다 01.txt';
let applied = false;
let finishApply;
let holdScan = false;
let cancelScan;
let beforeLeave;
let toolbar;
let status;
window.addEventListener('bookmanager:toolbar-state', event => { toolbar = event.detail; });
window.addEventListener('bookmanager:status-state', event => { status = event.detail; });
window.addEventListener('bookmanager:metadata-saved', event => changed.push(event.detail.paths));
window.electronAPI = {
    selectFolder: async () => rootPath,
    stat: async () => ({ isDirectory: true, isFile: false }),
    showMessage: async () => 'yes',
    onFilenameOptimizerProgress: () => () => {},
    filenameOptimizer: async request => {
        requests.push(structuredClone(request));
        if (request.action === 'scan') {
            if (holdScan) return new Promise(resolve => { cancelScan = () => resolve({ cancelled: true }); });
            const rows = files.filter(file => !applied || file !== main);
            return { scanId: request.operationId, rows: structuredClone(rows), scanned: 20, errors: [], cancelled: false };
        }
        if (request.action === 'cancel') cancelScan();
        if (request.action === 'check') {
            return request.newName === conflict.newName ? { code: 'EEXIST' }
                : { target: files.find(file => file.path === request.path).directory + '/' + request.newName };
        }
        if (request.action === 'apply') {
            await new Promise(resolve => { finishApply = resolve; });
            applied = true;
            return { moves: [{ src: main.path, dest: main.directory + '/' + replacement }], errors: [], cancelled: false, undoId: 'undo-1' };
        }
        return {};
    },
    undoRename: async id => {
        undos.push(id);
        applied = false;
        return { success: true, moves: [{ src: main.directory + '/' + replacement, dest: main.path }], errors: [] };
    },
};
const check = (value, message) => { if (!value) throw new Error(message); };
const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
async function until(predicate, message) {
    for (let i = 0; i < 300; i++) {
        if (predicate()) return;
        await frame();
    }
    throw new Error(message + ' ' + document.body.textContent + ' ' + JSON.stringify(requests));
}
const command = action => window.dispatchEvent(new CustomEvent('bookmanager:action', { detail: { activeTab: 'tools', action } }));
const rows = () => [...document.querySelectorAll('tbody tr[data-file-path]')];
const row = file => rows().find(node => node.dataset.filePath === file.path);
const checkbox = file => row(file).querySelector('input[type="checkbox"]');
const groups = () => [...document.querySelectorAll('.cover-editor-group-select')];
const save = () => document.querySelector('.cover-editor-save');
const undo = () => document.querySelector('.filename-undo');
const editor = () => row(main).querySelector('input:not([type="checkbox"])');
const edit = async (newName, useEnter = false) => {
    row(main).querySelector('.filename-edit').click();
    await until(editor, 'Missing filename input');
    const input = editor();
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, newName);
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await frame();
    if (useEnter) {
        input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, isComposing: true }));
        await frame();
        check(editor() === input, 'Enter should not commit during Korean text composition');
        input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    } else {
        input.dispatchEvent(new FocusEvent('focusout', { bubbles: true }));
    }
    await until(() => !editor() && requests.some(r => r.action === 'check' && r.path === main.path && r.newName === newName),
        'The edited name was not validated');
};
const root = createRoot(document.getElementById('root'));
root.render(<Tool config={{ language: 'ko' }} t={t} onBack={() => {}} showToast={() => {}}
    registerBeforeLeave={callback => { beforeLeave = callback; return () => {}; }} />);
window.runTest = async () => {
    await until(() => beforeLeave && toolbar?.fileActionsEnabled, 'Common toolbar did not activate');
    check(!requests.length && !rows().length, 'Mount must not start a scan or rename files');
    command('add-folder');
    await until(() => rows().length === files.length && !toolbar.fileActionsBusy, 'Missing candidates');
    const scan = requests.find(r => r.action === 'scan');
    check(scan?.paths.length === 1 && scan.paths[0] === rootPath && scan.options.recursive && !scan.options.extensions.length,
        'The default scan must include all extensions and subfolders');
    check(groups().length === 2, 'Expected separate groups for both directories');
    check(row(main).textContent.includes(main.name) && row(main).textContent.includes(main.newName), 'Both names must be visible');
    check(checkbox(conflict).disabled && !checkbox(conflict).checked, 'Existing target should stay out of the batch');
    check(!checkbox(review).disabled && !checkbox(review).checked, 'Review items must require explicit selection');
    check(checkbox(main).checked && checkbox(other).checked, 'Valid suggestions must start checked');
    checkbox(other).click();
    await frame();
    groups()[0].click();
    await until(() => !row(main) && row(other), 'Collapsing the first group changed the wrong rows');
    groups()[0].click();
    await until(() => row(main), 'Group did not reopen');
    check(!checkbox(other).checked, 'Group toggles reset the selection');
    await edit(conflict.newName);
    await until(() => checkbox(main).disabled && save().disabled, 'Edited target conflict must block renaming');
    await edit(replacement, true);
    await until(() => row(main).textContent.includes(replacement) && !checkbox(main).disabled, 'Edited name is not visible');
    if (!checkbox(main).checked) checkbox(main).click();
    await until(() => !save().disabled, 'Valid change did not enable execution');
    check(!requests.some(r => r.action === 'apply'), 'Preview or editing triggered a write');
    save().click();
    await until(() => finishApply && toolbar.fileActionsBusy, 'Execution did not lock the toolbar');
    const apply = requests.find(r => r.action === 'apply');
    check(apply.scanId === scan.operationId && apply.items.length === 1, 'A conflict or unchecked row entered the rename batch');
    check(apply.items[0].path === main.path && apply.items[0].newName === replacement, 'Wrong source or edited name sent');
    check(!await beforeLeave(), 'Leaving the tool during rename should be blocked');
    finishApply();
    await until(() => document.querySelector('.result-log-close'), 'The shared result dialog did not open');
    check(document.querySelector('.result-log-content').textContent.includes(replacement), 'Result log must identify the new filename');
    document.querySelector('.result-log-close').click();
    await until(() => undo() && !undo().disabled, 'Undo was unavailable after a successful batch');
    undo().click();
    await until(() => undos.length && row(main) && !toolbar.fileActionsBusy, 'Undo did not restore the original list');
    check(undos.length === 1 && undos[0] === 'undo-1', 'Undo must target only this tool run');
    check(changed.length === 2 && changed.every(paths => paths.includes(main.path) && paths.includes(main.directory + '/' + replacement)),
        'Folder and reading list refreshes must receive both paths after applying and undoing');
    check(requests.filter(r => r.action === 'apply').length === 1, 'Unexpected additional writes');
    holdScan = true;
    command('add-folder');
    await until(() => cancelScan && status?.phase === 'analyzing' && status.canCancel, 'The scan cannot be cancelled');
    command('cancel-current');
    await until(() => status?.phase === 'idle' && !toolbar.fileActionsBusy, 'The cancelled scan left the tool locked');
    check(rows().length === files.length && requests.at(-1).action === 'cancel', 'Cancelling should retain the previous list');
    command('clear-all');
    await until(() => !rows().length && !toolbar.hasItems, 'Clearing the list failed');
    root.unmount();
    return true;
};
`);
        await fs.writeFile(path.join(directory, 'index.html'), '<!doctype html><html><body style="margin:0"><div id="root" style="height:100vh"></div><script type="module" src="/fixture.jsx"></script></body></html>');
        server = await createServer({
            root: directory, configFile: false, cacheDir: path.join(directory, '.vite'), logLevel: 'error',
            resolve: { alias: { react: path.join(root, 'node_modules/react'), 'react-dom': path.join(root, 'node_modules/react-dom') } },
            server: { host: '127.0.0.1', port: 5327, strictPort: false, fs: { allow: [root, directory] } },
        });
        await server.listen();
        const main = path.join(directory, 'main.cjs');
        await fs.writeFile(main, `
const { app, BrowserWindow } = require('electron');
app.setPath('userData', ${JSON.stringify(path.join(directory, 'profile'))});
app.disableHardwareAcceleration();
app.whenReady().then(async () => {
    const win = new BrowserWindow({ show: false, width: 1160, height: 740, webPreferences: { backgroundThrottling: false } });
    win.webContents.on('console-message', (_, level, message) => { if (level >= 2) console.error(message); });
    await win.loadURL('http://127.0.0.1:${server.httpServer.address().port}/');
    const passed = await win.webContents.executeJavaScript('window.runTest()');
    if (passed) console.log('FILENAME_OPTIMIZER_PASSED');
    app.exit(passed ? 0 : 1);
}).catch(error => { console.error(error); app.exit(1); });
`);
        const env = { ...process.env };
        delete env.ELECTRON_RUN_AS_NODE;
        const electron = createRequire(import.meta.url)('electron');
        const { stdout } = await promisify(execFile)(electron, [main], { env, timeout: 45000 });
        assert.match(stdout, /FILENAME_OPTIMIZER_PASSED/);
    } finally {
        await server?.close();
        await fs.rm(directory, { recursive: true, force: true });
    }
});
