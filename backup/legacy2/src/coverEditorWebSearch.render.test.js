import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { createServer } from 'vite';

test('표지 도구의 검색어·반분 레이아웃과 실제 내장 페이지의 크기·탭·모달·선택·정리를 검증한다', async t => {
    if (process.env.BOOKMANAGER_RENDERER_TESTS !== '1' || process.platform === 'linux' && !process.env.DISPLAY) {
        t.skip('Set BOOKMANAGER_RENDERER_TESTS=1 with a display to run Electron.');
        return;
    }
    const projectRoot = fileURLToPath(new URL('..', import.meta.url));
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'cover-web-render-')));
    let server;
    try {
        const source = relative => JSON.stringify('/@fs/' + path.join(projectRoot, relative));
        await fs.writeFile(path.join(directory, 'fixture.jsx'), `
import React from 'react';
import { createRoot } from 'react-dom/client';
import { CoverEditorDialog } from ${source('src/components/folder/CoverEditorDialog.jsx')};
import { SelectMenuLayer } from ${source('src/components/SelectMenuLayer.jsx')};
import { AuthorProfileEditorDialog } from ${source('src/components/folder/AuthorProfileEditorDialog.jsx')};
import { translate } from ${source('src/utils/i18n.js')};
import { applyMotionPreference } from ${source('src/motionPolicy.js')};
import ${source('src/styles/global.css')};
import ${source('src/styles/App.css')};
applyMotionPreference('reduced');
const canvas = Object.assign(document.createElement('canvas'), { width: 200, height: 300 });
const context = canvas.getContext('2d');
context.fillStyle = '#527a9d'; context.fillRect(0, 0, 200, 300);
const image = canvas.toDataURL();
window.imported = [];
window.electronAPI = { ...window.searchAPI,
    inspectCoverEditor: async filePath => ({ filePath, name: filePath.split('/').at(-1), version: 'v1', kind: 'comic',
        storage: 'file', canAdd: true, canRenumber: true, pageCount: 120, size: 1048576, coverDataUrl: image }),
    previewCoverEditorImportedImage: async request => {
        window.imported.push(request);
        return { imagePath: '/temporary/cover.png', imageVersion: 'v1', dataUrl: image, width: 200, height: 300, size: 1000 };
    },
    releaseCoverEditorImages: async () => {},
    importAuthorPhoto: async ({ dataUrl, photo }) => ({ success: true, dataUrl, photo: { source: 'local', ...photo, id: 'a'.repeat(64) } }),
};
window.openPhotoSearch = () => {
    window.root = createRoot(document.getElementById('root'));
    window.root.render(<AuthorProfileEditorDialog author={{ key: 'author', name: '테스트 작가' }} initialTab="photo"
        t={(key, values) => translate(key, 'ko', values)} onClose={() => window.root.unmount()}
        onSavePhoto={async photo => { window.savedPhoto = photo; window.root.unmount(); return true; }} />);
};
window.setQuery = value => {
    const input = document.querySelector('.cover-editor-web-toolbar input');
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, value);
    input.dispatchEvent(new Event('input', { bubbles: true }));
};
window.selectEngine = value => {
    const select = document.querySelector('.cover-editor-web-toolbar select');
    select.value = value; select.dispatchEvent(new Event('change', { bubbles: true }));
};
window.root = createRoot(document.getElementById('root'));
window.root.render(<>
    <SelectMenuLayer />
    <CoverEditorDialog embedded
        files={['/books/은하 여행/은하 여행 01권.cbz', '/books/다른 책/다른 책 02권.cbz'].map(full_path => ({ full_path, name: full_path.split('/').at(-1), checked: true }))}
        t={(key, values) => translate(key, 'ko', values)} onClose={() => {}} onToggleAll={() => {}} onToggleFile={() => {}} />
</>);
`);
        await fs.writeFile(path.join(directory, 'index.html'), '<style>html,body,#root{width:100%;height:100%;margin:0}#root{box-sizing:border-box;padding:12px}</style><div id="root"></div><script type="module" src="/fixture.jsx"></script>');
        await fs.writeFile(path.join(directory, 'preload.cjs'), `
const { contextBridge, ipcRenderer } = require('electron');
contextBridge.exposeInMainWorld('searchAPI', {
    coverEditorWebSearch: request => ipcRenderer.invoke('coverEditor:webSearch', request),
    onCoverEditorWebSearchState: callback => {
        const listener = (_event, value) => callback(value);
        ipcRenderer.on('coverEditor:webSearchState', listener);
        return () => ipcRenderer.removeListener('coverEditor:webSearchState', listener);
    },
});
`);
        server = await createServer({ configFile: false, root: directory, cacheDir: path.join(directory, '.vite'), logLevel: 'error',
            resolve: { alias: { react: path.join(projectRoot, 'node_modules/react'), 'react-dom': path.join(projectRoot, 'node_modules/react-dom') } },
            server: { host: '127.0.0.1', port: 0, strictPort: true, fs: { allow: [directory, projectRoot] } } });
        await server.listen();
        await fs.writeFile(path.join(directory, 'main.cjs'), `
const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const electron = require('electron');
const { app, BrowserWindow, ipcMain, session } = electron;
app.setPath('userData', ${JSON.stringify(path.join(directory, 'profile'))});
app.disableHardwareAcceleration();
app.commandLine.appendSwitch('disable-backgrounding-occluded-windows');
app.commandLine.appendSwitch('disable-features', 'CalculateNativeWinOcclusion,MacWebContentsOcclusion');
app.on('window-all-closed', () => {});
const pause = () => new Promise(resolve => setTimeout(resolve, 25));
async function until(predicate, message) {
    for (let count = 0; count < 320; count += 1) { if (await predicate()) return; await pause(); }
    throw new Error(message);
}
app.whenReady().then(async () => {
    const { registerCoverEditorWebSearchIpc } = await import(${JSON.stringify(new URL('../electron/coverEditorWebSearch.js', import.meta.url).href)});
    let menu;
    const service = registerCoverEditorWebSearchIpc({ ipcMain, electron: { ...electron,
        Menu: { buildFromTemplate: items => ({ popup: () => { menu = items; } }) } }, getMainWindow: () => window });
    const searchSession = session.fromPartition('persist:cover-editor-web-search');
    let searches = 0;
    searchSession.protocol.handle('https', request => {
        const url = new URL(request.url);
        if (url.searchParams.has('q') || url.searchParams.has('query')) searches += 1;
        const html = '<!doctype html><html><head><style>body{background:#f4f5f7;color:#222;font:16px sans-serif;padding:20px;min-height:2500px}img{width:120px;height:180px;object-fit:cover;background:#527a9d}html.preview-open,html.preview-open body{overflow:hidden}html.preview-open *::-webkit-scrollbar{display:none!important;width:0!important}</style></head><body><h2>' + url.hostname + '</h2><p>Local image search fixture</p><img id="result-image" style="position:absolute;top:340px;left:30px" onclick="openPreview()" src="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVQIHWP4z8DwHwAFgAI/ScLbtAAAAABJRU5ErkJggg=="><div id="image-preview" role="dialog" hidden style="position:fixed;inset:0;overflow-y:auto;background:#202124;color:white"><div style="min-height:2400px;padding:20px"><button onclick="closePreview()">Close image preview</button><h2>Selected image</h2><p>Scrollable related images</p></div></div><script>function openPreview(){document.documentElement.classList.add("preview-open");const preview=document.getElementById("image-preview");preview.hidden=window.previewMode==="root";preview.style.overflowY=["locked","max-height"].includes(window.previewMode)?"hidden":"auto";preview.style.bottom=window.previewMode==="oversized"||window.previewMode==="max-height"?"auto":"0px";preview.style.maxHeight=window.previewMode==="max-height"?"180px":"none"}document.addEventListener("wheel",event=>{if(window.previewMode==="blocked-wheel"&&document.documentElement.classList.contains("preview-open"))event.preventDefault()},{passive:false});function closePreview(){document.getElementById("image-preview").hidden=true;document.documentElement.classList.remove("preview-open")}</script></body></html>';
        return new Response(html, { headers: { 'content-type': 'text/html; charset=utf-8', 'x-frame-options': 'DENY', 'content-security-policy': "frame-ancestors 'none'" } });
    });
    const window = new BrowserWindow({ width: 1200, height: 900, useContentSize: true, show: true,
        webPreferences: { preload: ${JSON.stringify(path.join(directory, 'preload.cjs'))}, backgroundThrottling: false } });
    const run = script => window.webContents.executeJavaScript(script);
    const local = "document.querySelector('[id$=\\"-source-local\\"]')";
    const metadata = "document.querySelector('[id$=\\"-source-metadata\\"]')";
    const input = "document.querySelector('.cover-editor-web-toolbar input')";
    const submit = "document.querySelector('.cover-editor-web-toolbar button[type=submit]')";
    const view = () => window.getBrowserViews()[0];
    const selectFile = path => run('document.querySelector(' + JSON.stringify('[data-cover-file="' + path + '"]') + ').dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }))');
    await window.loadURL(${JSON.stringify('http://127.0.0.1:' + server.httpServer.address().port)});
    await until(() => run(input + "?.value === '은하 여행' && !" + input + '?.disabled'), 'Initial title was not populated');
    assert.equal(view(), undefined, 'Do not send a query before search is requested');
    await selectFile('/books/은하 여행/은하 여행 01권.cbz');
    await until(() => view() && !view().webContents.isLoading(), 'Selecting the initial file must search immediately');
    assert.equal(new URL(view().webContents.getURL()).searchParams.get('q'), '은하 여행');
    const beforeTyping = searches;
    await run("window.setQuery('직접 입력 & title')");
    await new Promise(resolve => setTimeout(resolve, 100));
    assert.equal(searches, beforeTyping, 'Typing alone must not search');
    await run(metadata + '.click()');
    assert.equal(await run("document.querySelector('input[id$=\\"-query\\"]').value"), '직접 입력 & title');
    await run(local + '.click()');
    await run(submit + '.click()');
    await until(() => view() && !view().webContents.isLoading()
        && new URL(view().webContents.getURL()).searchParams.get('q') === '직접 입력 & title', 'Search view did not load');
    let currentView = view();
    assert.equal(new URL(currentView.webContents.getURL()).searchParams.get('q'), '직접 입력 & title');
    assert.equal(await currentView.webContents.executeJavaScript('typeof require + ":" + typeof window.electronAPI'), 'undefined:undefined');
    const checkLayout = async () => {
        const layout = await run("(() => { const box = selector => { const r = document.querySelector(selector).getBoundingClientRect(); return { x:r.x,y:r.y,width:r.width,height:r.height }; }; return { left:box('.cover-editor-local-picker'), right:box('.cover-editor-web-search'), surface:box('.cover-editor-web-surface') }; })()");
        assert.ok(Math.abs(layout.left.width - layout.right.width) < 2, 'Local picker and search must have equal widths');
        await until(() => {
            if (!view()) return false;
            const bounds = view().getBounds();
            const zoom = window.webContents.getZoomFactor();
            return Math.abs(bounds.x - layout.surface.x * zoom) <= 2 && Math.abs(bounds.width - layout.surface.width * zoom) <= 2
                && bounds.y >= layout.surface.y * zoom - 2 && bounds.y + bounds.height <= (layout.surface.y + layout.surface.height) * zoom + 2
                && bounds.height >= 80 && bounds.y + bounds.height <= window.getContentSize()[1];
        }, 'Native search bounds do not match the panel');
        const fit = await run("(() => { const toolbar=document.querySelector('.cover-editor-web-toolbar'); return toolbar.scrollWidth <= toolbar.clientWidth; })()");
        assert.equal(fit, true, 'Search controls must fit in one row');
    };
    await checkLayout();
    const outerScroll = () => run("JSON.stringify([document.scrollingElement.scrollTop,document.querySelector('.cover-editor-source-panel').scrollTop])");
    const beforeScroll = await outerScroll();
    // The native view can still be waiting for its first composited frame after reattachment.
    assert.equal((await currentView.webContents.capturePage()).isEmpty(), false);
    currentView.webContents.focus();
    currentView.webContents.sendInputEvent({ type: 'mouseMove', x: 50, y: 80 });
    currentView.webContents.sendInputEvent({ type: 'mouseWheel', x: 50, y: 80, deltaX: 0, deltaY: -240, canScroll: true });
    await until(() => currentView.webContents.executeJavaScript('window.scrollY > 0'), 'Wheel must scroll down inside BrowserView');
    assert.equal(await outerScroll(), beforeScroll, 'BrowserView scrolling must not move the cover editor');
    const scrolled = await currentView.webContents.executeJavaScript('window.scrollY');
    currentView.webContents.sendInputEvent({ type: 'mouseWheel', x: 50, y: 80, deltaX: 0, deltaY: 240, canScroll: true });
    await until(() => currentView.webContents.executeJavaScript('window.scrollY < ' + scrolled), 'Wheel must scroll up inside BrowserView');
    await new Promise(resolve => setTimeout(resolve, 350));
    await currentView.webContents.executeJavaScript('window.scrollTo(0, 300); new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
    currentView.webContents.sendInputEvent({ type: 'mouseMove', x: 70, y: 90 });
    currentView.webContents.sendInputEvent({ type: 'mouseDown', x: 70, y: 90, button: 'left', clickCount: 1 });
    currentView.webContents.sendInputEvent({ type: 'mouseUp', x: 70, y: 90, button: 'left', clickCount: 1 });
    const previewScroll = () => currentView.webContents.executeJavaScript('document.getElementById("image-preview").scrollTop');
    await until(() => currentView.webContents.executeJavaScript('(() => { const preview = document.getElementById("image-preview"); return preview.offsetWidth - preview.clientWidth >= 10; })()'),
        'Image preview must retain a visible scrollbar even when the page hides it');
    assert.equal(await currentView.webContents.executeJavaScript('getComputedStyle(document.documentElement).overflowY'), 'hidden', 'Keep the result list locked behind the preview');
    await currentView.webContents.executeJavaScript('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
    currentView.webContents.sendInputEvent({ type: 'mouseWheel', x: 50, y: 80, deltaX: 0, deltaY: -240, canScroll: true });
    await until(async () => await previewScroll() > 0, 'Wheel must scroll down inside the image preview');
    assert.equal(await currentView.webContents.executeJavaScript('window.scrollY'), 300, 'Preview scrolling must preserve the result list position');
    const thumb = await currentView.webContents.executeJavaScript('(() => { const p=document.getElementById("image-preview"), r=p.getBoundingClientRect(), height=p.clientHeight*p.clientHeight/p.scrollHeight; return { x:Math.round(r.right-6), y:Math.round(r.top+p.scrollTop/(p.scrollHeight-p.clientHeight)*(p.clientHeight-height)+height/2), delta:Math.round(p.clientHeight/3), before:p.scrollTop }; })()');
    currentView.webContents.sendInputEvent({ type: 'mouseMove', x: thumb.x, y: thumb.y });
    currentView.webContents.sendInputEvent({ type: 'mouseDown', x: thumb.x, y: thumb.y, button: 'left', clickCount: 1 });
    currentView.webContents.sendInputEvent({ type: 'mouseMove', x: thumb.x, y: thumb.y + thumb.delta, modifiers: ['leftButtonDown'] });
    currentView.webContents.sendInputEvent({ type: 'mouseUp', x: thumb.x, y: thumb.y + thumb.delta, button: 'left', clickCount: 1 });
    await until(async () => await previewScroll() > thumb.before, 'The visible image preview scrollbar must be draggable');
    const previewScrolled = await previewScroll();
    currentView.webContents.sendInputEvent({ type: 'mouseMove', x: 50, y: 80 });
    await new Promise(resolve => setTimeout(resolve, 350));
    currentView.webContents.sendInputEvent({ type: 'mouseWheel', x: 50, y: 80, deltaX: 0, deltaY: 240, canScroll: true });
    await until(async () => await previewScroll() < previewScrolled, 'Wheel must scroll up inside the image preview');
    await currentView.webContents.executeJavaScript('document.querySelector("#image-preview button").click()');
    assert.equal(await currentView.webContents.executeJavaScript('window.scrollY'), 300, 'Closing the image preview must restore the result list position');
    assert.equal(await outerScroll(), beforeScroll, 'Opening and scrolling the image preview must not move the editor');
    for (const mode of ['locked', 'blocked-wheel', 'max-height', 'oversized', 'root']) {
        await new Promise(resolve => setTimeout(resolve, 350));
        await currentView.webContents.executeJavaScript('window.previewMode=' + JSON.stringify(mode) + '; document.getElementById("image-preview").scrollTop=0; window.scrollTo(0,300);');
        currentView.webContents.sendInputEvent({ type: 'mouseMove', x: 70, y: 90 });
        currentView.webContents.sendInputEvent({ type: 'mouseDown', x: 70, y: 90, button: 'left', clickCount: 1 });
        currentView.webContents.sendInputEvent({ type: 'mouseUp', x: 70, y: 90, button: 'left', clickCount: 1 });
        await currentView.webContents.executeJavaScript('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
        const readScroll = () => currentView.webContents.executeJavaScript(mode === 'root' ? 'window.scrollY' : 'document.getElementById("image-preview").scrollTop');
        const before = await readScroll();
        currentView.webContents.sendInputEvent({ type: 'mouseWheel', x: 50, y: 80, deltaX: 0, deltaY: -240, canScroll: true });
        await until(async () => await readScroll() > before, 'Locked image scrolling must recover: ' + mode);
        const scrollArea = mode === 'root' ? 'document.documentElement' : 'document.getElementById("image-preview")';
        assert.equal(await currentView.webContents.executeJavaScript('getComputedStyle(' + scrollArea + ', "::-webkit-scrollbar").display'), 'block');
        if (mode !== 'root') assert.equal(await currentView.webContents.executeJavaScript('window.scrollY'), 300, 'Recovery must not scroll behind the preview');
        if (mode === 'max-height') assert.equal(await currentView.webContents.executeJavaScript('document.getElementById("image-preview").clientHeight'), 180, 'Recovery must retain an existing preview height limit');
        if (mode === 'oversized') assert.equal(await currentView.webContents.executeJavaScript('document.getElementById("image-preview").clientHeight <= innerHeight'), true, 'An oversized fixed preview must fit inside BrowserView');
        await new Promise(resolve => setTimeout(resolve, 350));
        const after = await readScroll();
        currentView.webContents.sendInputEvent({ type: 'mouseWheel', x: 50, y: 80, deltaX: 0, deltaY: 240, canScroll: true });
        await until(async () => await readScroll() < after, 'Recovered area must also scroll upward: ' + mode);
        await currentView.webContents.executeJavaScript('closePreview(); window.previewMode=""');
    }
    await currentView.webContents.executeJavaScript('window.scrollTo(0,300); document.getElementById("result-image").click(); new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
    assert.equal(await currentView.webContents.executeJavaScript('getComputedStyle(document.documentElement).overflowY'), 'hidden', 'Opening a normal preview must restore its background lock after root recovery');
    await currentView.webContents.executeJavaScript('closePreview()');
    assert.equal(await outerScroll(), beforeScroll, 'Scroll recovery must remain inside BrowserView');
    await run(metadata + '.click()');
    await until(() => !view(), 'Changing source must hide the native view');
    await run(local + '.click()');
    await until(() => view() === currentView, 'Returning must preserve search results');
    await run("document.querySelector('.cover-editor-help-button').click()");
    await until(() => !view(), 'Help must not be covered by a native page');
    await run("document.querySelector('.cover-editor-help-dialog button').click()");
    await until(() => view() === currentView, 'Closing help must restore the page');
    const engineSelect = "document.querySelector('.cover-editor-web-toolbar select')";
    await run(engineSelect + ".dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true, cancelable: true }))");
    await until(() => run("!!document.querySelector('.select-popup:popover-open')"), 'Search engine menu did not open');
    await until(() => !view(), 'The native search page must not cover the engine menu');
    await run(engineSelect + ".dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))");
    await until(() => view() === currentView, 'Cancelling the menu must restore the same native search page');
    await run("document.getElementById('root').hidden = true");
    await until(() => !view(), 'Hidden app tab must hide the native page');
    await run("document.getElementById('root').hidden = false");
    await until(() => view() === currentView, 'App tab must restore the native page');
    for (const [width, height] of [[900, 700], [700, 700], [1200, 900]]) {
        window.setContentSize(width, height);
        await new Promise(resolve => setTimeout(resolve, 150));
        await run("document.querySelector('.cover-editor-web-surface').scrollIntoView({ block: 'nearest' })");
        await new Promise(resolve => setTimeout(resolve, 150));
        await checkLayout();
    }
    window.webContents.setZoomFactor(1.25);
    await new Promise(resolve => setTimeout(resolve, 150));
    await checkLayout();
    window.webContents.setZoomFactor(1);
    await new Promise(resolve => setTimeout(resolve, 150));
    currentView.webContents.emit('context-menu', {}, { mediaType: 'image', srcURL: 'https://images.example/cover.png', x: 20, y: 30 });
    menu[0].click();
    await until(() => run('window.imported.length === 1'), 'Selected web image did not enter the image import flow');
    assert.equal(await run('window.imported[0].url'), 'https://images.example/cover.png');
    for (const engine of ['bing', 'naver']) {
        const oldContents = currentView.webContents;
        await run('window.selectEngine(' + JSON.stringify(engine) + ')');
        await until(() => oldContents.isDestroyed(), 'Changing engine must dispose the old page');
        await run(submit + '.click()');
        await until(() => view() && !view().webContents.isLoading(), 'Alternative search page did not load');
        currentView = view();
        assert.ok(new URL(currentView.webContents.getURL()).hostname.includes(engine));
    }
    if (${JSON.stringify(process.env.BOOKMANAGER_RENDERER_SCREENSHOTS || '')}) {
        await fs.mkdir(${JSON.stringify(process.env.BOOKMANAGER_RENDERER_SCREENSHOTS || directory)}, { recursive: true });
        await fs.writeFile(${JSON.stringify(path.join(process.env.BOOKMANAGER_RENDERER_SCREENSHOTS || directory, 'cover-web-search.png'))}, (await window.webContents.capturePage()).toPNG());
    }
    const oldContents = currentView.webContents;
    await run("document.querySelector('[data-cover-group=\\"/books/다른 책\\"] .cover-editor-group-select').click()");
    await until(() => run(input + ".value === '다른 책'"), 'Group title must replace the shared search query');
    await until(() => oldContents.isDestroyed(), 'Changing target must dispose the old search results');
    await until(() => view() && !view().webContents.isLoading(), 'Selecting a group must search without pressing Search');
    assert.equal(new URL(view().webContents.getURL()).searchParams.get('query'), '다른 책');
    assert.equal(new URL(view().webContents.getURL()).hostname, 'search.naver.com', 'Group selection must retain the search engine');
    const beforeReselect = searches;
    await run("window.setQuery('변경한 검색어')");
    await run("document.querySelector('[data-cover-group=\\"/books/다른 책\\"] .cover-editor-group-select').click()");
    await until(() => searches > beforeReselect && view() && !view().webContents.isLoading(), 'Reselecting a group must search again');
    assert.equal(await run(input + '.value'), '다른 책');
    await selectFile('/books/은하 여행/은하 여행 01권.cbz');
    await until(() => view() && !view().webContents.isLoading()
        && new URL(view().webContents.getURL()).searchParams.get('query') === '은하 여행', 'Selecting another file must search immediately');
    const lastContents = view().webContents;
    await run('window.root.unmount()');
    await until(() => lastContents.isDestroyed(), 'Leaving the tool must dispose the page');
    window.setContentSize(1200, 880);
    await run('window.openPhotoSearch()');
    const photoForm = "document.querySelector('.author-editor-search')";
    await until(() => run(photoForm + "?.querySelector('select').value === 'google'"), 'Author search did not default to Google');
    assert.equal(view(), undefined);
    await run(photoForm + '.requestSubmit()');
    await until(() => view() && !view().webContents.isLoading(), 'The author search did not attach to its dialog');
    const authorView = view();
    const authorPage = authorView.webContents;
    assert.equal(authorView.webContents.session, searchSession);
    const photoUrl = new URL(authorView.webContents.getURL());
    assert.equal(photoUrl.searchParams.get('q'), '테스트 작가');
    assert.equal(photoUrl.searchParams.get('udm'), '2');
    assert.equal(BrowserWindow.getAllWindows().length, 1);
    const photoBounds = await run("document.querySelector('.cover-editor-web-surface').getBoundingClientRect().toJSON()");
    const actual = authorView.getBounds();
    for (const key of ['x', 'y', 'width', 'height']) assert.ok(Math.abs(actual[key] - photoBounds[key]) <= 1);
    assert.ok(await run("document.querySelector('.author-editor-preview').getBoundingClientRect().right <= " + (actual.x + 1)));
    const previousSearches = searches;
    await run(photoForm + '.requestSubmit()');
    await until(() => searches > previousSearches && !authorView.webContents.isLoading(), 'Repeat search did not reuse the existing Google page');
    assert.equal(view(), authorView);
    authorView.webContents.emit('context-menu', {}, { mediaType: 'image', srcURL: 'https://images.example/author.png', x: 30, y: 20 });
    assert.equal(menu[0].label, '프로필 사진으로 선택');
    menu[0].click();
    await until(() => run("!!document.querySelector('.author-editor-photo-stage img')"), 'The chosen image did not appear in the profile preview');
    assert.equal(await run('window.savedPhoto'), undefined);
    await run("document.querySelector('.author-editor-edit').click()");
    await until(() => !view() && !authorPage.isDestroyed(), 'Editing should temporarily hide the Google page');
    await until(() => run("!!document.querySelector('.ee-image-edit-dialog[open] .ee-image-edit-footer .ee-primary:not(:disabled)')"), 'Image editor did not load the chosen photo');
    await run("document.querySelector('.ee-image-edit-footer .ee-primary').click()");
    await until(() => view() === authorView, 'Closing the image editor must restore the search');
    await run("document.querySelector('.author-editor-footer .primary').click()");
    await until(() => authorPage.isDestroyed(), 'Saving the profile photo must close the page');
    assert.equal(await run('window.savedPhoto.sourceUrl'), 'https://images.example/author.png');
    assert.equal(await run('window.savedPhoto.source'), 'google');
    service.dispose();
    window.destroy();
    console.log('COVER_WEB_SEARCH_OK');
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
            const timeout = setTimeout(() => { child.kill('SIGKILL'); reject(new Error('Web search renderer timed out: ' + result)); }, 45000);
            child.once('error', error => { clearTimeout(timeout); reject(error); });
            child.once('close', code => { clearTimeout(timeout); resolve({ code, result }); });
        });
        assert.equal(output.code, 0, output.result);
        assert.match(output.result, /COVER_WEB_SEARCH_OK/);
    } finally {
        await server?.close();
        await fs.rm(directory, { recursive: true, force: true });
    }
});
