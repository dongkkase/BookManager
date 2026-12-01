import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { createServer } from 'vite';

test('tag cleanup requires selection and preview, invalidates changed plans and locks execution', async t => {
    if (process.env.BOOKMANAGER_RENDERER_TESTS !== '1') return t.skip('Set BOOKMANAGER_RENDERER_TESTS=1 to run the isolated Electron renderer.');
    const root = fileURLToPath(new URL('..', import.meta.url));
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'comic-tag-render-')));
    let server;
    try {
        await fs.writeFile(path.join(directory, 'fixture.jsx'), `
import React, { useState } from 'react';
import { createRoot } from 'react-dom/client';
import Tool from ${JSON.stringify(`/@fs/${path.join(root, 'src/features/fileTools/comicTagCleanup/ComicTagCleanupTool.jsx')}`)};
import ${JSON.stringify(`/@fs/${path.join(root, 'src/styles/global.css')}`)};
import ${JSON.stringify(`/@fs/${path.join(root, 'src/styles/App.css')}`)};
const requests = []; const savedEvents = []; const opened = []; const dialogs = []; let beforeLeave; let progress; let recoveryPending = true; let toolbar;
window.addEventListener('bookmanager:toolbar-state', event => { toolbar = event.detail; });
window.addEventListener('bookmanager:metadata-saved', event => savedEvents.push(event.detail));
const tags = [{ id: 'genre-ad', field: 'Genre', value: '광고', count: 2400 }, { id: 'tag-ad', field: 'Tags', value: '광고', count: 1250 },
    ...Array.from({ length: 55 }, (_, index) => ({ id: 'tag-'+index, field: 'Tags', value: index === 54 ? '아주긴태그'.repeat(40) : '태그 '+index, count: 100-index }))];
window.electronAPI = {
    selectFiles: async (title, filters) => { dialogs.push({ title, filters }); return window.pickedFiles || []; },
    selectFolder: async () => window.pickedFolder || null,
    stat: async value => ({ isFile: /\\.[a-z]+$/i.test(value), isDirectory: !/\\.[a-z]+$/i.test(value) }),
    showInFolder: value => opened.push(value),
    onComicTagCleanupProgress: callback => { progress = callback; return () => {}; },
    comicTagCleanup: async request => {
        requests.push(request);
        if (request.action === 'scan') {
            const result = { tags, scanned: 30000, fileCount: 29000, missingXml: 999, issueCount: 1, issues: [{ path: '/도서/손상.cbz', code: 'EPUB_INVALID' }] };
            if (window.holdNextScan) {
                window.holdNextScan = false;
                return new Promise(resolve => { window.releaseScan = () => resolve(result); });
            }
            return result;
        }
        if (request.action === 'preview') return { id: 'preview-1', count: 2400, backup: request.backup !== false,
            backupBytes: request.backup === false ? 0 : 500*1024**3, growthBytes: 2400*64*1024, temporaryBytes: 64*1024,
            samples: [{ path: '/도서/만화/아주 긴 이름의 만화책 첫 번째 권.cbz', before: { Genre: '액션, 광고', Tags: '모험' }, after: { Genre: '액션', Tags: '모험' } }] };
        if (request.action === 'apply') {
            progress?.({ operationId: request.operationId, total: 2400, completed: 20, currentItem: '/도서/만화/21.cbz', stage: 'verifyOutput' });
            return new Promise(resolve => { window.finishApply = resolve; });
        }
        if (request.action === 'recovery') return { recoveryCount: recoveryPending ? 1 : 0, recoveryRecords: recoveryPending ? [{
            id: 'recovery-1', path: '/도서/만화/book.cbz', backupDirectory: '/도서/만화/bak/tag-cleanup-test', journalPath: '/profile/recovery/record.jsonl' }] : [] };
        if (request.action === 'resolveRecovery') { recoveryPending = false; return { resolved: true, path: '/도서/만화/book.cbz', state: 'saved' }; }
        return { cancelled: true };
    },
};
const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
const check = (value, message) => { if (!value) throw new Error(message); };
async function until(predicate, message) { for(let i=0;i<300;i++) { if(predicate()) return; await frame(); } throw new Error(message); }
const button = text => [...document.querySelectorAll('button')].find(node => node.textContent.trim() === text || node.getAttribute('aria-label') === text);
const chips = () => [...document.querySelectorAll('.comic-tag-chip')];
const command = action => window.dispatchEvent(new CustomEvent('bookmanager:action', { detail: { activeTab: 'tools', action } }));
const dropPaths = (paths, ratio = .8, type = 'drop', external = false) => {
    const tool = document.querySelector('.comic-tag-tool');
    const bounds = tool.getBoundingClientRect();
    const event = new Event(type, { bubbles: true, cancelable: true });
    Object.defineProperty(event, 'clientY', { value: bounds.top + bounds.height * ratio });
    Object.defineProperty(event, 'dataTransfer', { value: external
        ? { types: ['Files'], files: paths.map(path => ({ path })) }
        : { types: ['application/x-bookmanager-paths'], getData: () => JSON.stringify(paths) } });
    tool.dispatchEvent(event);
};
function Harness() {
    const [openRequest, setOpenRequest] = useState(null);
    const [libraries, setLibraries] = useState();
    window.enableLibraries = () => setLibraries(['/도서/만화', '/외장하드/만화']);
    window.deliverPaths = (paths, mode = 'append') => setOpenRequest(current => ({ paths, mode, token: (current?.token || 0) + 1 }));
    return <Tool config={{ language: 'ko', libraries }} openRequest={openRequest} onBack={() => {}} registerBeforeLeave={callback => { beforeLeave = callback; return () => {}; }} />;
}
createRoot(document.getElementById('root')).render(<Harness />);
window.testResult = (async () => {
    await until(() => button('장르·태그 검사') && toolbar, 'Tool did not mount');
    check(requests.length === 0, 'Mount must not inspect or modify files');
    check(toolbar.fileActionsEnabled && !toolbar.fileActionsBusy && !toolbar.hasItems, 'Common file toolbar must be available on the empty screen');
    check(document.querySelector('.comic-tag-empty img') && !document.querySelector('.comic-tag-roots input'), 'Start with the metadata-style file drop screen, without selecting libraries');
    command('add-file'); await frame(); await frame();
    check(!requests.length && !toolbar.hasItems, 'Cancelling file selection must keep the empty list');
    window.pickedFiles = ['/도서/선택.cbz', '/도서/선택.cbz'];
    command('add-file');
    await until(() => chips().length, 'Common Add file command did not inspect files');
    check(dialogs.at(-1).filters[0].extensions.join(',') === 'cbz', 'File picker must filter to CBZ');
    check(toolbar.totalCount === 1 && toolbar.checkedCount === 1, 'Added files must be deduplicated and checked');
    check(requests.filter(r => r.action === 'scan').at(-1).paths.join(',') === '/도서/선택.cbz', 'Adding files must inspect only explicit paths');
    window.pickedFolder = '/도서/새 폴더';
    document.querySelector('.comic-tag-add-actions button').click();
    await until(() => toolbar.totalCount === 2 && chips().length, 'Sidebar Add folder did not append a folder');
    document.querySelector('.comic-tag-scope-paths input').click(); await frame();
    check(toolbar.checkedCount === 1 && !chips().length, 'Target checks must invalidate the old scan');
    button('장르·태그 검사').click(); await until(() => chips().length, 'Checked-target scan failed');
    check(requests.filter(r => r.action === 'scan').at(-1).paths.join(',') === '/도서/새 폴더', 'Unchecked files must be excluded from inspection');
    command('toggle-all'); await frame();
    check(toolbar.checkedCount === 2, 'Common select all must include all targets');
    document.querySelector('.comic-tag-toggle-all').click(); await frame();
    check(toolbar.checkedCount === 0 && button('장르·태그 검사').disabled, 'Sidebar toggle must clear all target checks');
    command('toggle-all'); await frame();
    document.querySelector('.comic-tag-scope-paths input').click(); await frame();
    command('remove-selected'); await frame();
    check(toolbar.totalCount === 1 && toolbar.checkedCount === 0, 'Common remove selected must retain unchecked paths');
    dropPaths(['/도서/드롭.cbz'], .8, 'dragover'); await frame();
    check(document.querySelector('.app-file-drop-zone.is-append.is-active'), 'Lower drop zone must use the common append overlay');
    dropPaths(['/도서/드롭.cbz']);
    await until(() => toolbar.totalCount === 2 && chips().length, 'Internal path drop failed');
    check(toolbar.checkedCount === 1, 'Appending must preserve existing unchecked targets');
    dropPaths(['/도서/교체.cbz'], .1, 'dragover'); await frame();
    check(document.querySelector('.app-file-drop-zone.is-replace.is-active'), 'Upper drop zone must show replace');
    dropPaths(['/도서/교체.cbz'], .1, 'drop', true);
    await until(() => toolbar.totalCount === 1 && chips().length && requests.filter(r => r.action === 'scan').at(-1).paths[0] === '/도서/교체.cbz', 'External replace drop failed');
    dropPaths(['/도서/제외.epub'], .1); await frame(); await frame();
    check(toolbar.totalCount === 1 && chips().length && document.querySelector('.comic-tag-notice'), 'Unsupported-only replacement must preserve the existing list and explain the rejection');
    command('clear-all'); await frame();
    check(!toolbar.hasItems && !chips().length && button('장르·태그 검사').disabled, 'Common clear all must return to an empty path scope');
    window.enableLibraries(); await frame();
    button('검사할 라이브러리').click(); await frame();
    check([...document.querySelectorAll('.comic-tag-roots input')].every(input => !input.checked), 'Library checkboxes must start unchecked');
    document.querySelector('.comic-tag-roots input').click(); await frame();
    button('장르·태그 검사').click();
    await until(() => chips().length, 'Scan failed');
    const backupOption = () => document.querySelector('.comic-tag-backup-option input[type="checkbox"]');
    check(backupOption().checked, 'Original backup must be enabled by default');
    check(chips().length === tags.length && !document.querySelector('.comic-tag-chip[aria-pressed="true"]'), 'All hashtags must be visible and initially unselected');
    check(!document.querySelector('.comic-tag-selection table, .comic-tag-selection .comic-tag-pagination'), 'Hashtag selection must not use a table or pagination');
    check(chips().every((chip, index) => chip.querySelector('.comic-tag-chip-name').textContent === tags[index].value), 'Chips must show the original value without a decorative hash prefix');
    check(chips()[0].querySelector('.comic-tag-chip-count').textContent === '2,400', 'Hashtags must retain file counts');
    const shortName = chips()[0].querySelector('.comic-tag-chip-name');
    check(shortName.getBoundingClientRect().height <= parseFloat(getComputedStyle(shortName).lineHeight) + 1, 'Short hashtag names must stay on one line');
    check(button('변경 내용 미리보기').disabled, 'Empty selection must not be previewable');
    check(!button('백업 후 최적화 실행'), 'Execution must require preview');
    chips()[0].click(); await frame();
    check(chips()[0].getAttribute('aria-pressed') === 'true', 'Selected chips need an accessible pressed state');
    const typeFilter = document.querySelector('.comic-tag-filters select');
    typeFilter.value = 'Tags'; typeFilter.dispatchEvent(new Event('change', { bubbles: true })); await frame();
    check(chips().length === 56 && chips()[0].getAttribute('aria-pressed') === 'false', 'Matching tag and genre names must remain separate');
    typeFilter.value = ''; typeFilter.dispatchEvent(new Event('change', { bubbles: true })); await frame();
    const search = document.querySelector('.comic-tag-selection input[type="search"]');
    const searchFor = async value => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(search, value);
        search.dispatchEvent(new Event('input', { bubbles: true })); await frame();
    };
    await searchFor('광고');
    check(chips().length === 2 && chips()[0].getAttribute('aria-pressed') === 'true', 'Search must preserve selection');
    await searchFor('일치하지않는검색어');
    check(!chips().length && document.querySelector('.comic-tag-selection').textContent.includes('표시할 항목이 없습니다.'), 'Empty search state missing');
    await searchFor('');
    check(chips().length === tags.length && chips()[0].getAttribute('aria-pressed') === 'true', 'Clearing filters must restore every hashtag and its selection');
    button('변경 내용 미리보기').click();
    await until(() => button('백업 후 최적화 실행'), 'Preview missing');
    check(document.activeElement === document.querySelector('.comic-tag-preview'), 'Preview must move focus to the changes even with many tag chips');
    check(requests.find(r => r.action === 'preview').selectedIds.join(',') === 'genre-ad', 'Field selection leaked to matching tag name');
    check(document.querySelector('.comic-tag-preview').textContent.includes('500.0 GiB'), 'Backup space missing');
    check(document.querySelector('.comic-tag-preview').textContent.includes('bak/tag-cleanup-*'), 'Enabled backup explanation missing');
    check(requests.find(r => r.action === 'preview').backup === true, 'Preview must receive the default backup choice');
    backupOption().click(); await frame();
    check(!document.querySelector('.comic-tag-preview'), 'Changing backup choice must invalidate the old preview');
    check(document.querySelector('.comic-tag-backup-warning').textContent.includes('저장 완료 후 원본 복원 기능은 제공하지 않습니다'), 'Disabling backup must explain that the original cannot be restored');
    button('변경 내용 미리보기').click();
    await until(() => button('백업 없이 최적화 실행'), 'Preview without backup missing');
    check(requests.filter(r => r.action === 'preview').at(-1).backup === false, 'Preview must receive the disabled backup choice');
    check(document.querySelector('.comic-tag-preview').textContent.includes('백업 용량 없음')
        && document.querySelector('.comic-tag-preview').textContent.includes('64.0 KiB')
        && !document.querySelector('.comic-tag-preview').textContent.includes('500.0 GiB'), 'Space estimate must exclude backup but retain preparation space');
    check(document.querySelector('.comic-tag-preview').textContent.includes('150.0 MiB')
        && document.querySelector('.comic-tag-preview').textContent.includes('이전 XML 데이터는 내부에 남고'), 'Append growth and retained XML must be explained');
    backupOption().click(); await frame();
    check(!document.querySelector('.comic-tag-preview'), 'Re-enabling backup must invalidate the old preview');
    check(!document.querySelector('.comic-tag-backup-warning'), 'Re-enabling backup must clear the no-backup warning');
    button('변경 내용 미리보기').click(); await until(() => button('백업 후 최적화 실행'), 'Restored backup preview missing');
    chips()[1].click(); await frame();
    check(!button('백업 후 최적화 실행'), 'Changing selection must invalidate preview');
    button('변경 내용 미리보기').click(); await until(() => button('백업 후 최적화 실행'), 'Second preview missing');
    window.captureReady = true;
    await new Promise(resolve => { window.continueTest = resolve; });
    button('백업 후 최적화 실행').click(); await until(() => window.finishApply, 'Apply did not start');
    check(beforeLeave() === false, 'Tool exit must be blocked while writing');
    check(button('장르·태그 검사').disabled && chips()[0].disabled, 'Editing must be blocked while writing');
    check(backupOption().disabled, 'Backup choice must be locked while writing');
    const dialogsBeforeApply = dialogs.length;
    command('add-file'); command('clear-all'); dropPaths(['/도서/저장중.cbz']); await frame();
    check(toolbar.fileActionsBusy && dialogs.length === dialogsBeforeApply && chips().length, 'File commands and drops must be blocked while saving');
    check(requests.filter(r => r.action === 'apply').length === 1, 'Only explicit apply may write');
    button('작업 중단').click(); await frame();
    check(requests.some(r => r.action === 'cancel') && button('작업 중단').disabled, 'Cancellation must be forwarded and locked');
    window.finishApply({ results: [{ status: 'saved', path: '/도서/만화/book.cbz', backupPath: '/도서/만화/bak/tag-cleanup-test/book.cbz' },
        { status: 'error', path: '/도서/만화/uncertain.cbz', code: 'ECONNRESET', stage: 'append', replacementAttempted: true, recoveryRequired: true },
        { status: 'error', path: '/도서/만화/verification.cbz', code: 'SOURCE_CHANGED', stage: 'verifyOutput', committed: true, replacementAttempted: true, recoveryRequired: true }], remaining: 2397, stopped: true });
    await until(() => document.querySelector('.comic-tag-results'), 'Results missing');
    check(beforeLeave() === true, 'Tool exit must unlock after completion');
    check(!button('백업 후 최적화 실행') && !chips().length, 'Consumed preview must not be reused');
    check(savedEvents.length === 1 && savedEvents[0].paths[0] === '/도서/만화/book.cbz', 'Saved files must invalidate library display');
    check(document.querySelector('.comic-tag-results').textContent.includes('/bak/tag-cleanup-test/'), 'Backup location missing');
    check(document.querySelector('.comic-tag-results').textContent.includes('저장 결과를 확정할 수 없거나 중단된 작업'), 'Uncertain replacement must require recovery');
    check(document.querySelector('.comic-tag-results').textContent.includes('중단 단계: 메타데이터 추가 저장'), 'Errors must identify the failed save stage');
    check(document.querySelector('.comic-tag-results').textContent.includes('저장 후 파일 상태를 확인하지 못했습니다.') && !document.querySelector('.comic-tag-results').textContent.includes('저장하지 않았습니다.'), 'Post-write verification errors must not claim that no save was attempted');
    check(savedEvents[0].paths.includes('/도서/만화/uncertain.cbz'), 'Possibly changed files must invalidate library display');
    check(savedEvents[0].comicTagCleanup.paths.join(',') === '/도서/만화/book.cbz' && savedEvents[0].comicTagCleanup.tagIds.join(',') === 'genre-ad,tag-ad', 'Only confirmed saves must remove selected tags from loaded metadata');
    button('장르·태그 검사').click(); await until(() => chips().length, 'Second scan failed');
    chips()[0].click(); await frame();
    button('변경 내용 미리보기').click(); await until(() => button('백업 후 최적화 실행'), 'Recovery preview missing');
    button('중단된 작업 확인').click(); await until(() => button('상태 확인·복구 후 재검사 허용'), 'Recovery panel missing');
    check(requests.filter(r => r.action === 'apply').length === 1, 'Recovery listing must not apply changes');
    button('복구 기록 위치 열기').click(); await frame();
    check(opened[0] === '/profile/recovery/record.jsonl', 'Recovery record location missing');
    button('상태 확인·복구 후 재검사 허용').click();
    await until(() => document.body.textContent.includes('확인이 필요한 작업이 없습니다.'), 'Recovery list did not refresh');
    check(!button('백업 후 최적화 실행') && !chips().length, 'Recovery must invalidate old previews');
    check(requests.find(r => r.action === 'resolveRecovery').recoveryId === 'recovery-1', 'Recovery must send only the selected record ID');
    check(savedEvents.length === 2, 'Recovery must invalidate library display');
    check(requests.filter(r => r.action === 'apply').length === 1, 'Recovery must not reapply cleanup');
    const scanCount = () => requests.filter(r => r.action === 'scan').length;
    const beforeAddition = scanCount();
    window.deliverPaths(['/도서/만화/선택.cbz']);
    await until(() => scanCount() > beforeAddition && chips().length, 'Context file did not start inspection');
    check(requests.filter(r => r.action === 'scan').at(-1).paths.join(',') === '/도서/만화/선택.cbz', 'Context file must not expand to whole libraries');
    check(!requests.filter(r => r.action === 'scan').at(-1).roots, 'Context scope must use explicit paths');
    chips()[0].click(); await frame();
    button('변경 내용 미리보기').click(); await until(() => button('백업 후 최적화 실행'), 'Context preview missing');
    const beforeQueue = scanCount();
    window.holdNextScan = true;
    window.deliverPaths(['/도서/만화/새 폴더', '/도서/만화/선택.cbz']);
    await until(() => window.releaseScan, 'Additional scan did not start');
    check(!button('백업 후 최적화 실행'), 'Adding paths must invalidate an existing preview');
    window.deliverPaths(['/도서/만화/대기.cbz']); await frame(); await frame();
    check(scanCount() === beforeQueue + 1, 'Busy scanner must queue context additions');
    window.releaseScan();
    await until(() => scanCount() === beforeQueue + 2 && chips().length, 'Queued paths were not processed');
    check(requests.filter(r => r.action === 'scan').at(-1).paths.length === 3, 'Append must retain and deduplicate paths');
    check(!document.querySelector('.comic-tag-chip[aria-pressed="true"]'), 'New scan must not retain destructive selections');
    const manyPaths = Array.from({ length: 1000 }, (_, index) => '/Volumes/Books/만화 라이브러리/작가별 분류/검사할 폴더 ' + String(index).padStart(4, '0'));
    const beforeMany = scanCount();
    window.deliverPaths(manyPaths, 'replace');
    await until(() => scanCount() > beforeMany && chips().length, 'Large target list did not scan');
    const viewport = document.querySelector('.comic-tag-target-viewport');
    check(viewport.getBoundingClientRect().height <= document.querySelector('.comic-tag-scope').clientHeight && viewport.scrollHeight > viewport.clientHeight, 'Many targets must stay inside the scrolling sidebar');
    check(document.querySelectorAll('.comic-tag-scope-paths li').length === 50, 'Large target lists must bound their rendered row count');
    button('목록 접기').click(); await frame();
    check(document.querySelector('#comic-tag-target-list').hidden && !button('장르·태그 검사').disabled, 'Collapsed targets must keep inspection available');
    button('목록 펼치기').click(); await frame();
    window.targetCaptureReady = true;
    await new Promise(resolve => { window.continueTargetTest = resolve; });
    const scopeSearch = document.querySelector('.comic-tag-scope input[type="search"]');
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(scopeSearch, '검사할 폴더 0999');
    scopeSearch.dispatchEvent(new Event('input', { bubbles: true })); await frame();
    const matched = document.querySelectorAll('.comic-tag-scope-paths li');
    check(matched.length === 1 && matched[0].textContent.includes('검사할 폴더 0999'), 'Target search must include paths outside the current page');
    check(requests.filter(r => r.action === 'scan').at(-1).paths.length === 1000 && scanCount() === beforeMany + 1, 'Search and collapse must not change the inspection scope or trigger a scan');
    chips()[0].click(); await frame();
    button('변경 내용 미리보기').click(); await until(() => button('백업 후 최적화 실행'), 'Large-list preview missing');
    matched[0].querySelector('button').click(); await frame();
    check(!button('백업 후 최적화 실행') && !chips().length && button('추가한 폴더·파일 999개'), 'Removing a filtered target must invalidate the old preview and remove only that target');
    button('추가 목록 비우기').click(); await frame();
    check(!chips().length && button('장르·태그 검사').disabled, 'Clearing paths must not fall back to whole libraries');
    button('검사할 라이브러리').click(); await frame();
    check(!button('장르·태그 검사').disabled, 'Library scope must remain available explicitly');
    check(requests.filter(r => r.action === 'apply').length === 1, 'Context additions must never apply changes automatically');
    button('장르·태그 검사').click(); await until(() => chips().length, 'Final scan failed');
    chips()[0].click(); backupOption().click(); await frame();
    button('변경 내용 미리보기').click(); await until(() => button('백업 없이 최적화 실행'), 'Final preview without backup missing');
    window.finishApply = null;
    button('백업 없이 최적화 실행').click(); await until(() => window.finishApply, 'Apply without backup did not start');
    check(backupOption().disabled, 'Disabled backup must remain locked while writing');
    window.finishApply({ results: [{ status: 'saved', path: '/도서/만화/book.cbz', backup: false }], remaining: 1, cancelled: true });
    await until(() => document.querySelector('.comic-tag-results'), 'Results without backup missing');
    check(document.querySelector('.comic-tag-results').textContent.includes('원본 백업 없음')
        && !document.querySelector('.comic-tag-results').textContent.includes('/bak/'), 'Results without backup must not show a nonexistent backup');
    check(document.body.textContent.includes('완료된 저장은 유지되며 남은 파일은 수정하지 않았습니다.'), 'Cancellation must distinguish saved and unmodified files');
    return { passed: true };
})().catch(error => { window.testFailure = error.message; throw error; });
`);
        await fs.writeFile(path.join(directory, 'index.html'), '<html><body style="margin:0"><div id="root" style="height:100vh"></div><script type="module" src="/fixture.jsx"></script></body></html>');
        server = await createServer({ configFile: false, root: directory, cacheDir: path.join(directory, '.vite'), logLevel: 'error',
            resolve: { alias: { react: path.join(root, 'node_modules/react'), 'react-dom': path.join(root, 'node_modules/react-dom') } },
            server: { host: '127.0.0.1', port: 0, strictPort: true, fs: { allow: [directory, root] } },
        });
        await server.listen();
        await fs.writeFile(path.join(directory, 'main.cjs'), `
const { app, BrowserWindow } = require('electron');
const fs = require('node:fs/promises');
app.setPath('userData', ${JSON.stringify(path.join(directory, 'profile'))});
app.whenReady().then(async () => {
    const window = new BrowserWindow({ show: false, width: 1200, height: 1000, webPreferences: { backgroundThrottling: false } });
    await window.loadURL(${JSON.stringify(`http://127.0.0.1:${server.httpServer.address().port}/`)});
    for (let i=0;i<500;i++) {
        const state = await window.webContents.executeJavaScript('({ failure: window.testFailure, ready: window.captureReady })');
        if (state.failure) throw new Error(state.failure);
        if (state.ready) break;
        await new Promise(resolve => setTimeout(resolve, 20));
    }
    if (!await window.webContents.executeJavaScript('Boolean(window.captureReady)')) throw new Error('Renderer timeout');
    if (${Boolean(process.env.BOOKMANAGER_TAG_CLEANUP_SCREENSHOT)}) {
        await window.webContents.executeJavaScript('document.querySelector(".comic-tag-selection").scrollIntoView({block:"start"})');
        await new Promise(resolve => setTimeout(resolve, 100));
        await fs.writeFile('/tmp/bookmanager-tag-cleanup-hashtags.png', (await window.webContents.capturePage()).toPNG());
        window.setSize(760,900);
        await new Promise(resolve => setTimeout(resolve, 100));
        await fs.writeFile('/tmp/bookmanager-tag-cleanup-hashtags-narrow.png', (await window.webContents.capturePage()).toPNG());
        const overflow = await window.webContents.executeJavaScript('document.querySelector(".comic-tag-scroll").scrollWidth > document.querySelector(".comic-tag-scroll").clientWidth');
        if (overflow) throw new Error('Narrow layout overflows');
    }
    await window.webContents.executeJavaScript('window.continueTest()');
    for (let i=0;i<500;i++) {
        const state = await window.webContents.executeJavaScript('({ failure: window.testFailure, ready: window.targetCaptureReady })');
        if (state.failure) throw new Error(state.failure);
        if (state.ready) break;
        await new Promise(resolve => setTimeout(resolve, 20));
    }
    if (!await window.webContents.executeJavaScript('Boolean(window.targetCaptureReady)')) throw new Error('Target list timeout');
    if (${Boolean(process.env.BOOKMANAGER_TAG_CLEANUP_SCREENSHOT)}) {
        window.setSize(1200,1000);
        await window.webContents.executeJavaScript('document.querySelector(".comic-tag-scroll").scrollTop = 0');
        await new Promise(resolve => setTimeout(resolve, 100));
        await fs.writeFile('/tmp/bookmanager-tag-cleanup-targets.png', (await window.webContents.capturePage()).toPNG());
        window.setSize(620,900);
        await new Promise(resolve => setTimeout(resolve, 100));
        await fs.writeFile('/tmp/bookmanager-tag-cleanup-targets-narrow.png', (await window.webContents.capturePage()).toPNG());
        const overflow = await window.webContents.executeJavaScript('document.querySelector(".comic-tag-scroll").scrollWidth > document.querySelector(".comic-tag-scroll").clientWidth');
        if (overflow) throw new Error('Narrow target layout overflows');
    }
    const result = await window.webContents.executeJavaScript('window.continueTargetTest(); window.testResult');
    console.log('TAG_UI_RESULT='+JSON.stringify(result)); app.exit(0);
}).catch(error => { console.error(error); app.exit(1); });
`);
        const require = createRequire(import.meta.url);
        const env = { ...process.env };
        delete env.ELECTRON_RUN_AS_NODE;
        const output = await new Promise((resolve, reject) => {
            const child = spawn(require('electron'), [path.join(directory, 'main.cjs')], { env, stdio: ['ignore', 'pipe', 'pipe'] });
            let output = '';
            child.stdout.on('data', data => { output += data; });
            child.stderr.on('data', data => { output += data; });
            const timeout = setTimeout(() => { child.kill(); reject(new Error(output || 'Renderer timeout')); }, 45000);
            child.once('error', error => { clearTimeout(timeout); reject(error); });
            child.once('close', code => { clearTimeout(timeout); resolve({ code, output }); });
        });
        assert.equal(output.code, 0, output.output);
        assert.match(output.output, /TAG_UI_RESULT=\{"passed":true\}/);
    } finally {
        await server?.close();
        await fs.rm(directory, { recursive: true, force: true });
    }
});
