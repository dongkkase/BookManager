import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { createServer } from 'vite';

test('addition editor supports examples, direct input, deduplication, numbering preview and save locking', async t => {
    if (process.env.BOOKMANAGER_RENDERER_TESTS !== '1') return t.skip('Set BOOKMANAGER_RENDERER_TESTS=1 to run Electron.');
    const root = fileURLToPath(new URL('..', import.meta.url));
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'comic-tag-add-render-')));
    let server;
    try {
        await fs.writeFile(path.join(directory, 'fixture.jsx'), `
import React from 'react';
import { createRoot } from 'react-dom/client';
import Tool from ${JSON.stringify(`/@fs/${path.join(root, 'src/features/fileTools/comicTagCleanup/ComicTagCleanupTool.jsx')}`)};
import ${JSON.stringify(`/@fs/${path.join(root, 'src/styles/global.css')}`)};
import ${JSON.stringify(`/@fs/${path.join(root, 'src/styles/App.css')}`)};
const requests = []; const savedEvents = []; let beforeLeave;
window.addEventListener('bookmanager:metadata-saved', event => savedEvents.push(event.detail));
window.electronAPI = {
    onComicTagCleanupProgress: () => () => {},
    comicTagCleanup: async request => {
        requests.push(request);
        if (request.action === 'scan') return { scanned: 2, fileCount: 2, missingXml: 0, issueCount: 0, tags: [
            { id: 'genre', field: 'Genre', value: 'Fantasy', count: 2 }, { id: 'tag', field: 'Tags', value: '완결', count: 1 }] };
        if (request.action === 'preview') return { id: 'preview', count: 2, backup: true, backupBytes: 2000, growthBytes: 500, temporaryBytes: 300,
            samples: [{ path: '/books/작품 03권.cbz', before: { Genre: 'Fantasy', Tags: '', Volume: '99', Count: '99' },
                after: { Genre: 'Fantasy, SF', Tags: request.additions.Tags, Volume: '3', Count: '3' } }] };
        if (request.action === 'apply') return new Promise(resolve => { window.finishApply = resolve; });
        return {};
    },
};
const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
const check = (value, message) => { if (!value) throw new Error(message); };
async function until(predicate, message) { for(let i=0;i<300;i++) { if(predicate()) return; await frame(); } throw new Error(message); }
const button = text => [...document.querySelectorAll('button')].find(node => node.textContent.trim() === text || node.getAttribute('aria-label') === text);
createRoot(document.getElementById('root')).render(<Tool mode="add" config={{ language: 'ko' }} onBack={() => {}}
    openRequest={{ paths: ['/books/작품'], mode: 'append' }} registerBeforeLeave={callback => { beforeLeave = callback; return () => {}; }} />);
window.testResult = (async () => {
    await until(() => document.querySelector('.comic-tag-add-editor'), 'Addition editor missing');
    check(document.querySelector('h1').textContent === '장르/태그 일괄 추가', 'Wrong heading');
    check(requests.find(request => request.action === 'scan').mode === 'add', 'Missing addition scan mode');
    const autoNumber = [...document.querySelectorAll('label')].find(node => node.textContent === '권/화/전체 권수 자동 수정').querySelector('input');
    check(!autoNumber.checked, 'Numbering should be opt-in');
    button('완결').click(); await frame(); button('완결').click(); await frame();
    check([...document.querySelectorAll('.meta-tag-chip-text')].filter(node => node.textContent === '완결').length === 1, 'Example duplicated');
    const input = document.querySelector('input[aria-label="추가할 장르"]');
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, 'Fantasy, fantasy, SF');
    input.dispatchEvent(new Event('input', { bubbles: true })); await frame();
    input.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, key: 'Enter' })); await frame();
    check(input.closest('.meta-tag-input').querySelectorAll('.meta-tag-chip').length === 2, 'Direct input was not deduplicated');
    autoNumber.click(); await frame();
    button('변경 내용 미리보기').click(); await until(() => button('백업 후 일괄 추가'), 'Preview missing');
    const preview = requests.find(request => request.action === 'preview');
    check(preview.autoNumber === true && preview.additions.Genre === 'Fantasy, SF' && preview.additions.Tags === '완결', 'Wrong preview settings');
    check(document.querySelector('.comic-tag-preview').textContent.includes('전체 권수'), 'Number changes missing from preview');
    button('웹툰').click(); await frame(); check(!button('백업 후 일괄 추가'), 'Changed settings retained stale preview');
    button('변경 내용 미리보기').click(); await until(() => button('백업 후 일괄 추가'), 'Updated preview missing');
    window.captureReady = true;
    await new Promise(resolve => { window.continueTest = resolve; });
    button('백업 후 일괄 추가').click(); await until(() => window.finishApply, 'Save did not start');
    check(beforeLeave() === false && document.querySelector('input[aria-label="추가할 태그"]').disabled, 'Save did not lock editing');
    window.finishApply({ results: [{ path: '/books/작품 03권.cbz', status: 'saved', before: { Tags: '' }, changes: { Tags: '완결, 웹툰' } }], remaining: 0 });
    await until(() => document.querySelector('.comic-tag-results'), 'Results missing');
    check(savedEvents[0].comicTagAddition.length === 1 && beforeLeave() === true, 'Saved result did not refresh metadata/unlock');
    return { passed: true };
})().catch(error => { window.testFailure = error.stack; throw error; });
`);
        await fs.writeFile(path.join(directory, 'index.html'), '<html><body style="margin:0"><div id="root" style="height:100vh"></div><script type="module" src="/fixture.jsx"></script></body></html>');
        server = await createServer({ configFile: false, root: directory, cacheDir: path.join(directory, '.vite'), logLevel: 'error',
            resolve: { alias: { react: path.join(root, 'node_modules/react'), 'react-dom': path.join(root, 'node_modules/react-dom') } },
            server: { host: '127.0.0.1', port: 0, strictPort: true, fs: { allow: [directory, root] } } });
        await server.listen();
        await fs.writeFile(path.join(directory, 'main.cjs'), `
const { app, BrowserWindow } = require('electron');
const fs = require('node:fs/promises');
app.setPath('userData', ${JSON.stringify(path.join(directory, 'profile'))});
app.whenReady().then(async () => {
    const window = new BrowserWindow({ show: false, width: 1280, height: 1050, webPreferences: { backgroundThrottling: false } });
    await window.loadURL(${JSON.stringify(`http://127.0.0.1:${server.httpServer.address().port}/`)});
    for(let i=0;i<500;i++) {
        const state = await window.webContents.executeJavaScript('({ ready: window.captureReady, failure: window.testFailure })');
        if(state.failure) throw new Error(state.failure);
        if(state.ready) break;
        await new Promise(resolve => setTimeout(resolve, 20));
    }
    if (!await window.webContents.executeJavaScript('Boolean(window.captureReady)')) throw new Error('Renderer timeout');
    await window.webContents.executeJavaScript('document.querySelector(".comic-tag-add-editor").scrollIntoView({ behavior: "instant", block: "start" }); new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
    await fs.writeFile('/tmp/bookmanager-tag-add-wide.png', (await window.webContents.capturePage()).toPNG());
    window.setSize(620,900); await new Promise(resolve => setTimeout(resolve, 100));
    await window.webContents.executeJavaScript('document.querySelector(".comic-tag-add-editor").scrollIntoView({ behavior: "instant", block: "start" }); new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
    await fs.writeFile('/tmp/bookmanager-tag-add-narrow.png', (await window.webContents.capturePage()).toPNG());
    if(await window.webContents.executeJavaScript('document.querySelector(".comic-tag-scroll").scrollWidth > document.querySelector(".comic-tag-scroll").clientWidth')) throw new Error('Narrow layout overflow');
    const result = await window.webContents.executeJavaScript('window.continueTest(); window.testResult');
    console.log('TAG_ADDITION_UI='+JSON.stringify(result)); app.exit(0);
}).catch(error => { console.error(error); app.exit(1); });
`);
        const env = { ...process.env };
        delete env.ELECTRON_RUN_AS_NODE;
        const output = await new Promise((resolve, reject) => {
            const child = spawn(createRequire(import.meta.url)('electron'), [path.join(directory, 'main.cjs')], { env, stdio: ['ignore', 'pipe', 'pipe'] });
            let output = '';
            child.stdout.on('data', data => { output += data; });
            child.stderr.on('data', data => { output += data; });
            const timeout = setTimeout(() => { child.kill(); reject(new Error(output || 'Renderer timeout')); }, 45000);
            child.once('error', error => { clearTimeout(timeout); reject(error); });
            child.once('close', code => { clearTimeout(timeout); resolve({ code, output }); });
        });
        assert.equal(output.code, 0, output.output);
        assert.match(output.output, /TAG_ADDITION_UI=\{"passed":true\}/);
    } finally {
        await server?.close();
        await fs.rm(directory, { recursive: true, force: true });
    }
});
