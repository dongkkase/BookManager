import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { createServer } from 'vite';

test('읽기 목록에서 파일·폴더 등록과 열기, 컬렉션 관리 및 목록 제거가 연결된다', async t => {
    if (process.env.BOOKMANAGER_RENDERER_TESTS !== '1') {
        t.skip('Set BOOKMANAGER_RENDERER_TESTS=1 to run the isolated Electron renderer.');
        return;
    }
    const projectRoot = fileURLToPath(new URL('..', import.meta.url));
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'reading-lists-render-')));
    let server;
    try {
        await fs.writeFile(path.join(directory, 'fixture.jsx'), `
import React from 'react';
import { createRoot } from 'react-dom/client';
import { resolveToastMessage } from ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/toastPolicy.js')}`)};
import { FolderTab } from ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/tabs/FolderTab.jsx')}`)};
import { AppSupportActions } from ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/components/AppSupportActions.jsx')}`)};
import { applyMotionPreference } from ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/motionPolicy.js')}`)};
import { translate } from ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/utils/i18n.js')}`)};
import ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/styles/App.css')}`)};
import ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/styles/global.css')}`)};
import ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/styles/AppAppearance.css')}`)};
document.documentElement.dataset.appMode = 'light';
const t = (key, values) => translate(key, 'ko', values);
const check = (condition, message) => { if (!condition) throw new Error(message); };
const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
async function until(predicate, message) {
    const deadline = performance.now() + 8000;
    while (performance.now() < deadline) {
        if (predicate()) return;
        await frame();
    }
    throw new Error(message);
}
const daysAgo = days => new Date(Date.now() - days * 86400000).toISOString();
const book = { path: '/fixture/book.epub', full_path: '/fixture/book.epub', name: 'book.epub', title: 'Test book', ext: '.epub', size: 200, exists: true, readingListAddedAt: daysAgo(2) };
const folder = { path: '/fixture/series', full_path: '/fixture/series', name: 'series', title: 'series', isDirectory: true, is_folder: true, size: 0, exists: true, readingListAddedAt: '2026-01-02' };
const secondFolder = { ...folder, path: '/fixture/other', full_path: '/fixture/other', name: 'other', title: 'other' };
const childBook = { ...book, path: '/fixture/series/child.epub', full_path: '/fixture/series/child.epub', name: 'child.epub' };
const entries = new Map([book, folder, childBook].map(entry => [entry.path, entry]));
const books = new Map([['want-to-read', []]]);
const collections = [];
const requests = [];
const scannedPaths = [];
const viewerPaths = [];
const revealedPaths = [];
const notices = [];
const collectNotice = notice => notices.push(typeof notice === 'string' ? notice : resolveToastMessage(notice, t));
const coverSource = 'data:image/svg+xml,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"><rect width="1" height="1" fill="#4386ad"/></svg>');
book.cover = coverSource + '#book';
const previewRequests = [];
const pendingPreviews = [];
let folderCover = coverSource;
let holdPreviews = false;
let holdWishlist = false;
let releaseWishlist;
const recentFiles = [
    { ...book, lastReadAt: daysAgo(20), readingState: { status: 'reading', scrollPercent: 25 } },
    { ...childBook, title: 'A child', readingListAddedAt: daysAgo(0.5), lastReadAt: daysAgo(2), readingState: { status: 'completed' } },
    { ...book, path: '/fixture/other.pdf', full_path: '/fixture/other.pdf', name: 'other.pdf', title: 'Z other', ext: '.pdf', readingListAddedAt: daysAgo(10), lastReadAt: daysAgo(0.5) },
];
let holdRecentUpdates = false;
let releaseRecent;
let holdRecentAdded = false;
let releaseRecentAdded;
let heldMembershipPath = '';
const pendingMembership = [];
const readingListListeners = new Set();
const changed = () => { for (const callback of [...readingListListeners]) callback(); };
const externalLinks = [];
window.electronAPI = {
    openExternal: async url => { externalLinks.push(url); },
    getRoots: async () => [], getSpecialPaths: async () => ({}),
    getReadingStates: async paths => recentFiles.filter(file => paths.includes(file.path) && file.readingState).map(file => ({ ...file.readingState, filePath: file.path })),
    listRecentReading: async () => recentFiles, getLibraryScanStates: async () => ({}),
    stat: async filePath => ({ isDirectory: filePath === '/fixture' || filePath === folder.path, isFile: entries.has(filePath) && filePath !== folder.path }),
    readDir: async filePath => (filePath === '/fixture' ? [folder, book] : [childBook]).map(entry => ({ ...entry, isFile: !entry.isDirectory })),
    scanFolder: async filePath => { scannedPaths.push(filePath); return filePath === folder.path ? [childBook] : [folder, book]; },
    openInternalViewer: async filePath => { viewerPaths.push(filePath); return { success: true }; },
    showInFolder: async filePath => { revealedPaths.push(filePath); return { success: true }; },
    getFilePreview: async filePath => {
        previewRequests.push(filePath);
        if (filePath !== folder.path && filePath !== secondFolder.path) return { success: false };
        const entry = filePath === folder.path ? folder : secondFolder;
        const cover = entry === folder ? folderCover : coverSource + '#other';
        const result = { success: true, file: {
            ...entry, mtime: 1730000000000, cover, cover_file_path: cover ? filePath + '/child.epub' : '',
            cover_file_mtime: cover ? 1729000000000 : 0, cover_file_size: cover ? childBook.size : 0,
            folder_covers: cover ? [{ cover: cover + '#layer' }] : [],
        } };
        if (holdPreviews) return await new Promise(resolve => pendingPreviews.push(() => resolve(result)));
        return result;
    },
    onReadingListsChanged: callback => {
        readingListListeners.add(callback);
        return () => readingListListeners.delete(callback);
    },
    readingLists: async request => {
        requests.push(request);
        const { operation, id } = request;
        if (operation === 'overview') return { success: true, collections: collections.map(c => ({ ...c, count: books.get(c.id).length })), wishlistCount: books.get('want-to-read').length, recentAddedCount: recentFiles.length, recentUpdatedCount: recentFiles.length };
        if (operation === 'membership') {
            const paths = [...new Set(request.paths)];
            const members = new Set((books.get(id) || []).map(entry => entry.path));
            const result = { success: true, totalCount: paths.length, memberCount: paths.filter(filePath => members.has(filePath)).length };
            if (paths.includes(heldMembershipPath)) return await new Promise(resolve => pendingMembership.push(() => resolve(result)));
            return result;
        }
        if (operation === 'preview') {
            const members = books.get(id) || [];
            const cover = members.find(entry => !entry.isDirectory && entry.cover)?.cover || (members.some(entry => entry.isDirectory) ? folderCover : '');
            return { success: true, file: { isDirectory: true, is_folder: true, cover } };
        }
        if (operation === 'list') {
            if (id === 'want-to-read' && holdWishlist) await new Promise(resolve => { releaseWishlist = resolve; });
            if (id === 'recent-added' && holdRecentAdded) return await new Promise(resolve => { releaseRecentAdded = () => resolve({ success: true, files: recentFiles }); });
            if (id === 'recent-updated' && holdRecentUpdates) return await new Promise(resolve => { releaseRecent = () => resolve({ success: true, files: [{ ...book, name: 'stale.epub' }] }); });
            return { success: true, files: id === 'recent-added' ? recentFiles : id === 'recent-updated' ? recentFiles.map((file, index) => ({ ...file, readingListAddedAt: daysAgo(index + 0.5) })) : [...(books.get(id) || [])] };
        }
        if (operation === 'create') {
            collections.push({ id: 'collection-1', name: request.name }); books.set('collection-1', []);
            return { success: true, id: 'collection-1' };
        }
        if (operation === 'rename') collections.find(c => c.id === id).name = request.name;
        if (operation === 'delete') { collections.splice(collections.findIndex(c => c.id === id), 1); books.delete(id); }
        if (operation === 'add') books.set(id, [...new Map([...books.get(id), ...request.paths.map(filePath => entries.get(filePath))].map(entry => [entry.path, entry])).values()]);
        if (operation === 'remove') books.set(id, books.get(id).filter(entry => !request.paths.includes(entry.path)));
        return { success: true, changes: 1, matchedCount: 1, errors: [] };
    },
};
const root = createRoot(document.getElementById('root'));
root.render(<>
    <div style={{ position: 'fixed', top: 0, right: 0, zIndex: 500 }}><AppSupportActions t={t} showToast={collectNotice} /></div>
    <FolderTab config={{ libraries: [], folder_view_mode: 'table', folder_detail_panel_position: 'right' }} t={t} saveConfig={async () => {}} showToast={collectNotice} />
</>);
const button = (text, scope = document) => [...scope.querySelectorAll('button')].find(item => !item.closest('[inert]')
    && (item.textContent.trim() === text || item.querySelector('.recent-reading-list-main')?.textContent.trim() === text));
const click = async (text, scope = document) => {
    await until(() => button(text, scope), 'Missing button: ' + text);
    button(text, scope).click(); await frame();
};
const setInput = (element, value) => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(element, value);
    element.dispatchEvent(new Event('input', { bubbles: true }));
};
const navigateByPathEnter = async value => {
    const input = document.querySelector('.goto-path-input');
    input.focus();
    setInput(input, value);
    await frame();
    let submits = 0;
    const countSubmit = () => { submits += 1; };
    input.form.addEventListener('submit', countSubmit);
    try {
        await new Promise(resolve => {
            window.continuePathEnter = resolve;
            console.log('READING_PATH_ENTER');
        });
        await frame();
        check(submits === 1, 'Path Enter must submit exactly once, received: ' + submits);
    } finally {
        input.form?.removeEventListener('submit', countSubmit);
        window.continuePathEnter = null;
    }
};
const recentControl = label => document.querySelector('.recent-list-toolbar button[aria-haspopup="menu"][aria-label="' + label + '"]');
const recentMenu = label => document.querySelector('.folder-toolbar-menu[role="menu"][aria-label="' + label + '"]');
async function openRecentMenu(label) {
    const control = recentControl(label);
    check(control, 'Missing toolbar control: ' + label);
    control.click();
    await until(() => control.getAttribute('aria-expanded') === 'true' && recentMenu(label)?.querySelector('[role="menuitemradio"]'), 'Toolbar menu did not open: ' + label);
    check(recentMenu(label).querySelector('[aria-checked="true"]')?.dataset.value === control.dataset.value, 'Toolbar menu must mark its selected value: ' + label);
    return recentMenu(label);
}
const selectOption = async (label, value) => {
    const menu = await openRecentMenu(label);
    const choice = [...menu.querySelectorAll('[role="menuitemradio"]')].find(item => item.dataset.value === String(value));
    check(choice, 'Missing toolbar choice: ' + label + '=' + value);
    choice.click();
    await until(() => recentControl(label)?.dataset.value === String(value) && recentControl(label)?.getAttribute('aria-expanded') === 'false', 'Toolbar choice did not apply and close: ' + label);
    await frame();
};
function checkRecentToolbar(kind) {
    const toolbars = [...document.querySelectorAll('.recent-list-toolbar')];
    check(toolbars.length === 1, 'Recent list controls must be rendered once: ' + kind);
    const toolbar = toolbars[0];
    check(toolbar.parentElement.classList.contains('right-toolbar-left') && toolbar.classList.contains('is-inline'), 'Recent list filters must use the existing top toolbar: ' + kind);
    check(toolbar.querySelectorAll('button[aria-haspopup="menu"]').length === 5 && toolbar.querySelector('.recent-list-result-count'), 'Moving recent list controls must preserve all filters and the result count');
    return toolbar;
}
async function resizeReadingWindow(width) {
    await new Promise(resolve => {
        window.readingViewportWidth = width;
        window.continueReadingResize = resolve;
        console.log('READING_RESIZE');
    });
    for (let index = 0; index < 3; index += 1) await frame();
}
const rowPaths = () => [...document.querySelectorAll('tr[data-file-path]')].map(row => row.dataset.filePath);
const badge = label => [...document.querySelectorAll('.sidebar-section-reading li')].find(item => item.querySelector('.recent-reading-list-main')?.textContent.trim() === label)?.querySelector('.recent-reading-count')?.textContent;
const rowFor = filePath => [...document.querySelectorAll('tr[data-file-path]')].find(row => row.dataset.filePath === filePath);
const selectedRows = () => [...document.querySelectorAll('tr[data-file-path][aria-selected="true"]')].map(row => row.dataset.filePath);
const shortcut = async (keyCode, modifiers = []) => {
    await new Promise(resolve => {
        window.shortcutInput = { keyCode, modifiers };
        window.continueShortcut = resolve;
        console.log('READING_SHORTCUT');
    });
    await frame();
};
async function verifySupportShortcuts(preference) {
    applyMotionPreference(preference);
    await frame();
    const primary = [/Mac|iPhone|iPad|iPod/i.test(navigator.platform) ? 'meta' : 'control'];
    await click('최근 추가됨');
    await until(() => rowPaths().length === 3, 'Shortcut fixture books did not load');
    document.activeElement?.blur();
    await shortcut('L', primary);
    await until(() => document.activeElement === document.querySelector('.goto-path-input'), preference + ': support buttons blocked Mod+L');
    document.activeElement.blur();
    await shortcut('A', primary);
    check(selectedRows().length === 3, preference + ': support buttons blocked select all');
    const firstPath = rowPaths()[0];
    const secondPath = rowPaths()[1];
    rowFor(firstPath).click();
    await frame();
    await shortcut('Down');
    check(JSON.stringify(selectedRows()) === JSON.stringify([secondPath]), preference + ': support buttons blocked arrow navigation');
    const refreshes = () => requests.filter(request => request.operation === 'list' && request.id === 'recent-added').length;
    const beforeRefresh = refreshes();
    await shortcut('F5');
    await until(() => refreshes() > beforeRefresh, preference + ': support buttons blocked refresh');
    rowFor(firstPath).click();
    await frame();
    const star = document.querySelector('.app-support-star');
    star.focus();
    const linkCount = externalLinks.length;
    star.click();
    await frame();
    check(externalLinks.length === linkCount + 1 && !document.querySelector('.app-support-actions [role="dialog"]'), preference + ': star must open one link without a dialog');
    await shortcut('L', primary);
    await until(() => document.activeElement === document.querySelector('.goto-path-input'), preference + ': Mod+L failed after GitHub click');
    document.activeElement.blur();
    await shortcut('A', primary);
    check(selectedRows().length === 3, preference + ': GitHub click blocked select all');
    rowFor(firstPath).click();
    await frame();
    await shortcut('Down');
    check(JSON.stringify(selectedRows()) === JSON.stringify([secondPath]), preference + ': GitHub click blocked arrow navigation');
    const afterLinkRefresh = refreshes();
    await shortcut('F5');
    await until(() => refreshes() > afterLinkRefresh, preference + ': GitHub click blocked refresh');
    return preference;
}
const collectionPath = 'collection://collection-1';
const collectionCoverImage = () => [...document.querySelectorAll('.view-container [data-file-path]')].find(item => item.dataset.filePath === collectionPath)?.querySelector('img');
const loadedCollectionCover = expected => collectionCoverImage()?.complete && collectionCoverImage().naturalWidth > 0 && collectionCoverImage().getAttribute('src') === expected;
const navigateBack = () => document.querySelector('button[aria-label="' + t('folder.goto.back') + '"]').click();
const folderCoverImage = () => [...document.querySelectorAll('.view-container [data-file-path]')].find(item => item.dataset.filePath === folder.path)?.querySelector('img:not(.folder-cover-layer img)');
const loadedFolderCover = () => folderCoverImage()?.complete && folderCoverImage().naturalWidth > 0
    && folderCoverImage().getAttribute('src') === folderCover;
async function verifyThumbnailReturn() {
    applyMotionPreference('full');
    books.set('want-to-read', [folder, secondFolder, book]);
    changed();
    await until(() => document.querySelectorAll('.thumbnail-item .folder-cover-layer img').length === 2,
        'Wishlist did not load both folder stacks');
    const sidebar = document.querySelector('.sidebar-container');
    await click('저자', sidebar);
    await until(() => !document.querySelector('#folder-detail-panel'), 'Authors did not close the details panel');
    holdWishlist = true;
    holdPreviews = true;
    await click('읽고 싶은 책', sidebar);
    await until(() => releaseWishlist && document.querySelector('.thumbnail-item'), 'Cached wishlist did not appear');
    const items = [...document.querySelectorAll('.thumbnail-item')];
    const images = [...document.querySelectorAll('.thumbnail-item img')];
    const sources = images.map(image => image.src);
    const geometry = () => items.map(item => {
        const { x, y, width, height } = item.getBoundingClientRect();
        return [x, y, width, height].join(',');
    }).join('|');
    const layouts = new Set([geometry()]);
    check(items.length === 3 && images.length === 5 && items.every(item => item.offsetWidth > 0),
        'Missing cached folders or book');
    holdWishlist = false;
    releaseWishlist();
    await until(() => {
        layouts.add(geometry());
        return pendingPreviews.length === 2;
    }, 'Returning to the wishlist must recheck its covers');
    holdPreviews = false;
    pendingPreviews.splice(0).forEach(resolve => resolve());
    const start = performance.now();
    while (performance.now() - start < 350) {
        await frame();
        layouts.add(geometry());
        check(images.every((image, index) => image.isConnected && image.src === sources[index]),
            'A cached stack or book cover was replaced while rechecking the wishlist');
    }
    check(layouts.size === 1, 'Unstable wishlist thumbnails: ' + [...layouts]);
    books.set('want-to-read', [folder]);
    changed();
    await until(() => document.querySelectorAll('.thumbnail-item').length === 1, 'Wishlist did not refresh');
    applyMotionPreference('reduced');
}
async function openContext(filePath = book.path) {
    const row = rowFor(filePath);
    check(row, 'Missing context row: ' + filePath);
    row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, clientX: 450, clientY: 200 }));
    await frame();
    if (!button('읽고 싶은 책 추가')) await click('추가');
}
async function closeContext() {
    window.dispatchEvent(new MouseEvent('click'));
    await frame();
}
async function wishlistButtons(addEnabled, removeEnabled, message) {
    await until(() => button('읽고 싶은 책 추가')?.disabled === !addEnabled
        && button('읽고 싶은 책 삭제')?.disabled === !removeEnabled, message);
}
async function expectWishlistState(filePath, addEnabled, removeEnabled) {
    await openContext(filePath);
    await wishlistButtons(addEnabled, removeEnabled, 'Incorrect wishlist actions for ' + filePath);
    await closeContext();
}
async function contextAction(label, filePath = book.path) {
    await openContext(filePath);
    await until(() => button(label) && !button(label).disabled, 'Context action did not become enabled: ' + label);
    await click(label);
}
async function resetRecentList(dateLabel, defaultDays, firstPath) {
    const search = document.querySelector('.folder-search-control input');
    setInput(search, 'no-match-before-reset');
    search.form.requestSubmit();
    await frame();
    check(rowPaths().length === 0, 'Search did not filter the recent list');
    await click('초기화', document.querySelector('.recent-list-toolbar'));
    check(document.querySelector('.folder-search-control input').value === '', 'Reset retained the submitted search query');
    check(rowPaths().length === 3 && rowPaths()[0] === firstPath, 'Reset did not restore the default results and sorting');
    const values = [...document.querySelectorAll('.recent-list-toolbar button[aria-haspopup="menu"]')].map(control => control.dataset.value);
    check(JSON.stringify(values) === JSON.stringify([defaultDays, '', '', dateLabel === '읽은 날짜' ? 'lastReadAt' : 'readingListAddedAt', 'desc']), 'Reset did not restore all filter controls');
    const noticeCount = notices.length;
    await click('초기화', document.querySelector('.recent-list-toolbar'));
    check(notices.length === noticeCount + 1 && notices.at(-1) === t('reading_lists.filters_reset'), 'Reset did not acknowledge an already default list');
    setInput(document.querySelector('.folder-search-control input'), 'unsubmitted draft');
    await frame();
    await click('초기화', document.querySelector('.recent-list-toolbar'));
    check(document.querySelector('.folder-search-control input').value === '' && rowPaths().length === 3, 'Reset retained an unsubmitted search draft');
}
window.readingListTests = (async () => {
    books.set('want-to-read', [folder]);
    await until(() => document.querySelector('.sidebar-container'), 'Folder sidebar did not mount');
    await until(() => document.querySelector('.reading-dashboard') && readingListListeners.size === 2, 'Dashboard and reading lists must subscribe independently');
    const supportShortcuts = [];
    for (const preference of ['full', 'reduced']) supportShortcuts.push(await verifySupportShortcuts(preference));
    await click('읽고 싶은 책', document.querySelector('.sidebar-container'));
    await until(loadedFolderCover, 'Wishlist folder cover did not load without a selected folder');
    check(readingListListeners.size === 1, 'Leaving the dashboard must remove only its own reading-list subscription');
    check(!document.querySelector('.recent-list-toolbar'), 'Leaving recent lists must remove their toolbar controls');
    for (const label of ['menu_thumbnail', 'menu_tile', 'menu_detail']) {
        [...document.querySelectorAll('.view-icon-btn')].find(item => item.getAttribute('aria-label') === t(label)).click();
        await frame();
        await until(loadedFolderCover, 'Wishlist cover missing in view: ' + label);
        if (label === 'menu_thumbnail') await verifyThumbnailReturn();
    }
    const coverRequests = () => previewRequests.filter(filePath => filePath === folder.path).length;
    const beforeRefresh = coverRequests();
    changed();
    await until(() => coverRequests() > beforeRefresh && loadedFolderCover(), 'Wishlist refresh did not reload folder cover');
    folderCover = '';
    const beforeEmpty = coverRequests();
    changed();
    await until(() => {
        const placeholder = rowFor(folder.path)?.querySelector('.folder-cover-placeholder .cover-placeholder-image');
        return coverRequests() > beforeEmpty && placeholder?.dataset.artwork === 'folder'
            && placeholder.getBoundingClientRect().width > 0 && placeholder.getBBox().height > 0;
    }, 'Folder without a cover did not display its placeholder image');
    folderCover = coverSource + '#old';
    holdPreviews = true;
    changed();
    await until(() => pendingPreviews.length === 1, 'Delayed folder preview was not requested');
    folderCover = coverSource;
    holdPreviews = false;
    changed();
    await until(loadedFolderCover, 'New folder preview was blocked by the old request');
    pendingPreviews.shift()();
    for (let index = 0; index < 5; index += 1) await frame();
    check(folderCoverImage().getAttribute('src') === coverSource, 'Stale preview replaced the current wishlist cover');
    books.set('want-to-read', []);
    changed();
    await until(() => !rowFor(folder.path), 'Preview restored a removed wishlist entry');
    await click('최근 추가됨');
    await until(() => rowPaths().length === 3, 'Recently added books did not load');
    checkRecentToolbar('recent-added');
    const recentNavigationOverviewCount = requests.filter(request => request.operation === 'overview').length;
    check(badge('최근 추가됨') === '3' && badge('최근 업데이트 됨') === '3' && badge('최근 읽음') === '3', 'Recent menu badges missing');
    check(document.querySelector('.reading-list-note').textContent.includes('1,000'), 'Recent activity limit hint missing');
    check(rowPaths()[0] === childBook.path, 'Default added date sorting failed');
    const dateControl = recentControl('추가 날짜');
    rowFor(childBook.path).click();
    await frame();
    check(selectedRows().includes(childBook.path), 'Toolbar keyboard regression needs a selected file');
    const openedBeforeMenu = viewerPaths.length + revealedPaths.length;
    dateControl.focus();
    await shortcut('Enter');
    await until(() => dateControl.getAttribute('aria-expanded') === 'true' && recentMenu('추가 날짜')?.contains(document.activeElement), 'Enter on the toolbar trigger must open its menu');
    check(viewerPaths.length + revealedPaths.length === openedBeforeMenu, 'Enter on a toolbar trigger must not open or reveal the selected file');
    await shortcut('Escape');
    check(dateControl.getAttribute('aria-expanded') === 'false' && document.activeElement === dateControl, 'Escape must return from the keyboard-opened menu to its trigger');
    dateControl.focus();
    await shortcut('Down');
    await until(() => dateControl.getAttribute('aria-expanded') === 'true' && recentMenu('추가 날짜')?.contains(document.activeElement), 'Keyboard must open the date menu and focus its selected item');
    check(document.activeElement.dataset.value === '14' && document.activeElement.getAttribute('aria-checked') === 'true', 'Keyboard menu opening must focus the checked option');
    await shortcut('Down');
    check(document.activeElement.dataset.value === '7', 'ArrowDown must move to the next date option');
    await shortcut('Enter');
    await until(() => dateControl.dataset.value === '7' && dateControl.getAttribute('aria-expanded') === 'false', 'Enter must apply the focused date option');
    check(document.activeElement === dateControl && rowPaths().length === 2, 'Menu selection must return focus and update results');
    check(viewerPaths.length + revealedPaths.length === openedBeforeMenu, 'Enter on a toolbar menu option must not reach the selected file shortcut');
    await openRecentMenu('추가 날짜');
    await shortcut('Escape');
    check(dateControl.getAttribute('aria-expanded') === 'false' && document.activeElement === dateControl, 'Escape must close the menu and restore trigger focus');
    await openRecentMenu('추가 날짜');
    document.querySelector('.reading-list-note').dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
    await until(() => dateControl.getAttribute('aria-expanded') === 'false', 'Clicking outside must close the toolbar menu');
    await selectOption('추가 날짜', '14');
    await selectOption('추가 날짜', '7');
    check(rowPaths().length === 2 && badge('최근 추가됨') === '3', 'Date filter changed total badge');
    await selectOption('읽기 상태', 'completed');
    check(rowPaths().length === 1 && rowFor(childBook.path), 'Reading status filter failed');
    await selectOption('파일 형식', '.pdf');
    check(rowPaths().length === 0, 'Combined filters did not show empty result');
    await resetRecentList('추가 날짜', '14', childBook.path);
    await selectOption('정렬 기준', 'name');
    check(rowPaths()[0] === book.path, 'Name sorting failed');
    await selectOption('정렬 방향', 'desc');
    check(rowPaths()[0] === '/fixture/other.pdf', 'Descending sorting failed');
    await selectOption('추가 날짜', '7');
    await openRecentMenu('추가 날짜');
    await click('최근 업데이트 됨');
    check(!recentMenu('추가 날짜') && !document.querySelector('.recent-list-toolbar button[aria-expanded="true"]'), 'Changing recent-list screens must remove the previous open menu');
    await until(() => rowPaths().length === 3 && recentControl('업데이트 날짜'), 'Updated list did not load');
    checkRecentToolbar('recent-updated');
    const pathInput = document.querySelector('.goto-path-input');
    const pathTitle = document.querySelector('.folder-goto-path-control .browse-path');
    check(pathInput.value === '' && pathTitle.textContent === '최근 업데이트 됨', 'Expected a list title without a folder path');
    const titleOnly = () => pathTitle.offsetWidth > 0 && getComputedStyle(pathInput).opacity === '0';
    check(titleOnly(), 'Path placeholder overlaps the recent list title');
    pathInput.focus();
    await frame();
    check(!pathTitle.offsetWidth && getComputedStyle(pathInput).opacity === '1'
        && pathInput.matches(':placeholder-shown') && document.querySelector('.folder-goto-path-history'),
        'Focusing the path must reveal its hint and history without the list title');
    pathInput.blur();
    check(titleOnly(), 'Blurring the path must restore the list title immediately');
    check(recentControl('업데이트 날짜').dataset.value === '14', 'Added filters leaked into updated list');
    await selectOption('업데이트 날짜', '1');
    check(rowPaths().length === 1 && rowFor(book.path), 'Update date filter used the wrong date');
    await resetRecentList('업데이트 날짜', '14', book.path);
    holdRecentAdded = true;
    await click('최근 추가됨');
    await until(() => releaseRecentAdded, 'Recent added background refresh did not start');
    check(rowPaths().length === 2 && !document.querySelector('.view-container .recent-reading-state[role="status"]'), 'Recent added revisit hid its cached books while refreshing');
    check(requests.filter(request => request.operation === 'overview').length === recentNavigationOverviewCount, 'Recent navigation unnecessarily reloaded sidebar counts');
    holdRecentAdded = false;
    releaseRecentAdded();
    await until(() => rowPaths().length === 2 && recentControl('추가 날짜')?.dataset.value === '7', 'Added filters were not retained');
    check(recentControl('정렬 방향').dataset.value === 'desc', 'Added sorting was not retained');
    checkRecentToolbar('recent-added');
    await click('최근 읽음', document.querySelector('.sidebar-section-reading'));
    await until(() => recentControl('읽은 날짜'), 'Read list filters missing');
    checkRecentToolbar('recent-reading');
    check(rowPaths().length === 3 && recentControl('읽은 날짜').dataset.value === '0', 'Read list lost its all-time default');
    await selectOption('정렬 기준', 'progress');
    check(rowPaths()[0] === childBook.path, 'Reading progress sorting failed');
    await selectOption('읽은 날짜', '7');
    check(rowPaths().length === 2 && !rowFor(book.path), 'Read date filter failed');
    await resetRecentList('읽은 날짜', '0', '/fixture/other.pdf');
    if (${Boolean(process.env.BOOKMANAGER_READING_SCREENSHOT)}) await new Promise(resolve => { window.continueReadingTest = resolve; console.log('CAPTURE_READING_READ'); });
    await resizeReadingWindow(800);
    const narrowReadToolbar = checkRecentToolbar('recent-reading');
    const readTopToolbar = narrowReadToolbar.closest('.right-toolbar');
    const clearReadButton = readTopToolbar.querySelector('.recent-reading-clear-button');
    const readSearch = readTopToolbar.querySelector('.folder-search-control input');
    check(clearReadButton && !clearReadButton.disabled && readSearch, 'Recently read must retain its clear-history and search controls');
    check(readTopToolbar.scrollWidth <= readTopToolbar.clientWidth + 1, 'Narrow recently read toolbar must not overflow horizontally');
    const readTopBounds = readTopToolbar.getBoundingClientRect();
    check([...narrowReadToolbar.querySelectorAll('button'), clearReadButton, readSearch].every(control => {
        const bounds = control.getBoundingClientRect();
        return bounds.left >= readTopBounds.left && bounds.right <= readTopBounds.right + 1;
    }), 'Recently read filters, search and clear-history controls must remain inside the narrow toolbar');
    if (${Boolean(process.env.BOOKMANAGER_READING_SCREENSHOT)}) await new Promise(resolve => { window.continueReadingTest = resolve; console.log('CAPTURE_READING_READ_NARROW'); });
    await resizeReadingWindow(1100);
    await click('최근 추가됨');
    await until(() => recentControl('추가 날짜'), 'Added toolbar missing');
    await click('초기화', document.querySelector('.recent-list-toolbar'));
    const nameHeader = [...document.querySelectorAll('th')].find(header => header.textContent.includes(t('col_name')));
    nameHeader.click(); await frame();
    check(rowPaths()[0] === book.path && recentControl('정렬 기준').dataset.value === 'name', 'Table header sorting is not connected');
    check(document.querySelector('.recent-list-result-count').textContent === '3 / 3개 표시', 'Filtered result count missing');
    const toolbar = checkRecentToolbar('recent-added');
    check(toolbar.scrollWidth <= toolbar.clientWidth, 'Recent toolbar overflowed');
    if (${Boolean(process.env.BOOKMANAGER_READING_SCREENSHOT)}) await new Promise(resolve => { window.continueReadingTest = resolve; console.log('CAPTURE_READING_RECENT'); });
    await resizeReadingWindow(800);
    const narrowToolbar = checkRecentToolbar('recent-added');
    const topToolbar = narrowToolbar.closest('.right-toolbar');
    check(topToolbar.scrollWidth <= topToolbar.clientWidth + 1, 'Narrow recent activity toolbar must not overflow horizontally');
    const topBounds = topToolbar.getBoundingClientRect();
    check([...narrowToolbar.querySelectorAll('button')].every(control => {
        const bounds = control.getBoundingClientRect();
        return bounds.left >= topBounds.left && bounds.right <= topBounds.right + 1;
    }), 'Recent activity controls must remain inside the narrow top toolbar');
    if (${Boolean(process.env.BOOKMANAGER_READING_SCREENSHOT)}) await new Promise(resolve => { window.continueReadingTest = resolve; console.log('CAPTURE_READING_RECENT_NARROW'); });
    const narrowMenu = await openRecentMenu('정렬 기준');
    const narrowMenuBounds = narrowMenu.getBoundingClientRect();
    check(narrowMenuBounds.left >= 0 && narrowMenuBounds.right <= innerWidth && narrowMenuBounds.top >= 0 && narrowMenuBounds.bottom <= innerHeight, 'Narrow toolbar menu must stay inside the window');
    if (${Boolean(process.env.BOOKMANAGER_READING_SCREENSHOT)}) {
        await until(() => !narrowMenu.getAnimations().some(animation => animation.playState === 'running')
            && Number(getComputedStyle(narrowMenu).opacity) === 1, 'Toolbar menu must finish opening before capture');
        await new Promise(resolve => { window.continueReadingTest = resolve; console.log('CAPTURE_READING_RECENT_MENU'); });
    }
    await shortcut('Escape');
    await resizeReadingWindow(1100);
    await expectWishlistState(book.path, true, false);
    await contextAction('읽고 싶은 책 추가');
    await until(() => books.get('want-to-read').length === 1, 'Wishlist mutation was not called');
    await expectWishlistState(book.path, false, true);
    await click('읽고 싶은 책', document.querySelector('.sidebar-container'));
    await until(() => document.querySelector('tr[data-file-path]'), 'Wishlist book missing');
    await contextAction('컬렉션에 추가');
    await until(() => document.querySelector('dialog[open]'), 'Collection picker did not open');
    let dialog = document.querySelector('dialog[open]');
    setInput(dialog.querySelector('input[placeholder]'), 'Weekend');
    await frame();
    await click('컬렉션 등록', dialog);
    await until(() => collections.length === 1 && dialog.querySelector('input[type=radio]')?.checked, 'New collection was not selected');
    await click('추가', dialog);
    await until(() => !document.querySelector('dialog[open]'), 'Picker did not close');
    check(books.get('collection-1').length === 1, 'Book was not added to collection');
    await navigateByPathEnter('/fixture');
    await until(() => rowFor(folder.path), 'Folder browser did not load for collection registration');
    const normalHeaders = [...document.querySelectorAll('.view-container th')].map(cell => cell.textContent).join('|');
    for (const [labelKey, optionKey, defaultKey] of [['folder_grouped', 'col_ext', 'menu_none'], ['folder_sorted', 'col_size', 'col_name']]) {
        const trigger = [...document.querySelectorAll('.right-toolbar-left [aria-haspopup="menu"]')]
            .find(control => control.getAttribute('aria-label') === t(labelKey).replace('▼', '').trim());
        check(trigger?.getAttribute('aria-haspopup') === 'menu', 'Common folder toolbar trigger is missing: ' + labelKey);
        trigger.click();
        await until(() => trigger.getAttribute('aria-expanded') === 'true' && document.querySelector('.folder-toolbar-menu[role="menu"]'), 'Common folder menu did not open');
        const choice = key => [...document.querySelectorAll('.folder-toolbar-menu .dropdown-item')].find(item => item.textContent.trim() === t(key));
        const checked = key => choice(key)?.matches('[aria-checked="true"]:has(svg.ui-icon)');
        check(checked(defaultKey), 'Common folder menu lost its checked default');
        choice(optionKey).click();
        await until(() => trigger.getAttribute('aria-expanded') === 'false', 'Common folder selection did not close the menu');
        if (labelKey === 'folder_sorted') check(trigger.textContent.trim() === t(optionKey), 'Current sort field is not visible');
        trigger.click();
        await until(() => checked(optionKey) && !checked(defaultKey), 'Common folder selection did not update its check mark');
        choice(defaultKey).click();
        await until(() => trigger.getAttribute('aria-expanded') === 'false', 'Restoring the common folder default did not close its menu');
    }
    await contextAction('컬렉션에 추가', folder.path);
    await until(() => document.querySelector('dialog[open]'), 'Folder collection picker missing');
    dialog = document.querySelector('dialog[open]');
    dialog.querySelector('input[type=radio]').click(); await frame();
    await click('추가', dialog);
    await until(() => !document.querySelector('dialog[open]'), 'Folder collection picker did not close');
    check(books.get('collection-1').some(entry => entry.path === folder.path), 'Collection flattened a registered folder');
    await click('컬렉션', document.querySelector('.sidebar-container'));
    await until(() => rowFor(collectionPath) && loadedCollectionCover(book.cover), 'Virtual collection row or file cover missing');
    check([...document.querySelectorAll('.view-container th')].map(cell => cell.textContent).join('|') === normalHeaders, 'Collection does not use the existing table columns');
    check(rowFor(collectionPath).querySelector('.folder-item-name')?.textContent.includes('Weekend'), 'Collection is not rendered as a named folder');
    check(document.querySelector('.goto-path-input').value === '컬렉션' && document.querySelector('.goto-path-input').readOnly, 'Collection location is not virtual');
    for (const label of ['menu_thumbnail', 'menu_tile', 'menu_detail']) {
        [...document.querySelectorAll('.view-icon-btn')].find(item => item.getAttribute('aria-label') === t(label)).click();
        await frame();
        await until(() => loadedCollectionCover(book.cover), 'Collection cover missing in view: ' + label);
        if (label === 'menu_thumbnail' && ${JSON.stringify(Boolean(process.env.BOOKMANAGER_READING_SCREENSHOT))}) {
            await new Promise(resolve => { window.continueReadingTest = resolve; console.log('CAPTURE_READING_COLLECTION'); });
        }
    }
    rowFor(collectionPath).click(); await frame();
    check(!document.querySelector('#folder-detail-panel'), 'Virtual collection fetched physical folder details');
    document.activeElement?.blur();
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await until(() => rowFor(folder.path) && rowFor(book.path), 'Collection did not open with Enter or preserve its members');
    check(document.querySelector('.goto-path-input').value === '컬렉션 / Weekend', 'Collection breadcrumb missing');
    rowFor(folder.path).dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    await until(() => rowFor(childBook.path), 'Registered collection folder did not open');
    navigateBack();
    await until(() => rowFor(folder.path) && rowFor(book.path), 'Back did not return from registered folder to collection');
    await until(() => rowFor(folder.path)?.getAttribute('aria-selected') === 'true', 'Back lost the active collection folder');
    navigateBack();
    await until(() => rowFor(collectionPath), 'Back did not return to collection overview');
    await until(() => rowFor(collectionPath)?.getAttribute('aria-selected') === 'true', 'Back lost the active collection');
    rowFor(collectionPath).dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    await until(() => rowFor(book.path), 'Collection did not open with double click');
    document.querySelector('button[aria-label="' + t('folder.goto.up') + '"]').click();
    await until(() => rowFor(collectionPath), 'Up did not return to collection overview');
    rowFor(collectionPath).dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, clientX: 450, clientY: 200 }));
    await frame();
    check(!button('추가', document.querySelector('.folder-context-menu')), 'Virtual collection exposes physical file actions');
    await click(t('reading_lists.open'), document.querySelector('.folder-context-menu'));
    await until(() => rowFor(book.path), 'Collection context open failed');
    await click('컬렉션 관리');
    await until(() => document.querySelector('dialog[open]'), 'Manage dialog missing');
    dialog = document.querySelector('dialog[open]');
    dialog.querySelector('button[aria-label="이름 변경: Weekend"]').click(); await frame();
    setInput(dialog.querySelector('input[placeholder]'), 'Renamed'); await frame();
    await click('저장', dialog);
    await until(() => collections[0].name === 'Renamed' && document.querySelector('.goto-path-input').value === '컬렉션 / Renamed', 'Renamed title did not update');
    if (${JSON.stringify(Boolean(process.env.BOOKMANAGER_READING_SCREENSHOT))}) {
        await new Promise(resolve => {
            window.continueReadingTest = resolve;
            console.log('CAPTURE_READING_MODAL');
        });
    }
    await click('닫기', dialog);
    await contextAction('컬렉션에서 제외');
    await until(() => !rowFor(book.path) && rowFor(folder.path), 'Removing collection file also removed folder');
    navigateBack();
    await until(() => rowFor(collectionPath) && loadedCollectionCover(folderCover), 'Collection cover did not refresh after member removal');
    rowFor(collectionPath).click(); await frame();
    document.activeElement?.blur();
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Delete', bubbles: true }));
    await until(() => document.querySelector('dialog[open] .reading-collection-confirm'), 'Collection Delete did not open collection confirmation');
    dialog = document.querySelector('dialog[open]');
    await click('삭제', dialog);
    await until(() => collections.length === 0, 'Collection was not deleted');
    await click('닫기', dialog);
    await click('읽고 싶은 책', document.querySelector('.sidebar-container'));
    await until(() => document.querySelector('tr[data-file-path]'), 'Deleting collection removed wishlist');
    await contextAction('읽고 싶은 책 삭제');
    await until(() => !document.querySelector('tr[data-file-path]'), 'Wishlist did not refresh after removal');
    holdRecentUpdates = true;
    await click('최근 업데이트 됨');
    await until(() => releaseRecent, 'Recent request missing');
    await click('읽고 싶은 책', document.querySelector('.sidebar-container'));
    releaseRecent();
    for (let index = 0; index < 5; index += 1) await frame();
    check(!document.querySelector('tr[data-file-path]'), 'Stale recent response replaced wishlist');
    check(!requests.some(request => request.operation === 'list' && request.id === 'collections'), 'Collections view incorrectly fetched a book list');
    await navigateByPathEnter('/fixture');
    await until(() => rowFor(folder.path) && rowFor(book.path), 'Folder browser did not load');
    await expectWishlistState(book.path, true, false);
    await contextAction('읽고 싶은 책 추가', folder.path);
    await until(() => books.get('want-to-read').some(entry => entry.path === folder.path), 'Folder path was not added');
    await expectWishlistState(folder.path, false, true);
    rowFor(folder.path).click(); await frame();
    rowFor(book.path).dispatchEvent(new MouseEvent('click', { bubbles: true, ...(/Mac|iPhone|iPad|iPod/i.test(navigator.platform) ? { metaKey: true } : { ctrlKey: true }) })); await frame();
    await openContext(book.path);
    await wishlistButtons(true, true, 'Mixed wishlist selection should allow both add and remove');
    const mixedMembership = requests.filter(request => request.operation === 'membership').at(-1);
    check(mixedMembership.paths.length === 2 && mixedMembership.paths.includes(folder.path) && mixedMembership.paths.includes(book.path), 'Mixed membership did not query the selected file and folder');
    await closeContext();
    rowFor(book.path).click(); await frame();
    await contextAction('읽고 싶은 책 추가');
    await click('읽고 싶은 책', document.querySelector('.sidebar-container'));
    await until(() => rowFor(folder.path) && rowFor(book.path), 'Wishlist did not show files and folders together');
    check(rowFor(folder.path).querySelector('.folder-item-name'), 'Wishlist folder is displayed as a file');
    check(notices.includes('파일·폴더 1개를 추가했습니다.'), 'Wishlist notice still counts books');
    rowFor(folder.path).dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    await until(() => scannedPaths.includes(folder.path) && rowFor(childBook.path), 'Wishlist folder did not open in folder browser');
    check(!viewerPaths.includes(folder.path), 'Folder was opened as a book');
    await contextAction('읽고 싶은 책 추가', childBook.path);
    await click('읽고 싶은 책', document.querySelector('.sidebar-container'));
    await until(() => rowFor(folder.path) && rowFor(childBook.path), 'Separate child file missing from wishlist');
    await contextAction('읽고 싶은 책 삭제', folder.path);
    await until(() => !rowFor(folder.path), 'Wishlist folder was not removed');
    check(rowFor(childBook.path) && rowFor(book.path), 'Removing folder removed separately saved files');
    rowFor(book.path).dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    await until(() => viewerPaths.includes(book.path), 'Wishlist file did not open in viewer');
    check(!previewRequests.some(filePath => filePath.startsWith('collection://')), 'Virtual collection was sent to filesystem preview');
    await navigateByPathEnter('/fixture');
    await until(() => rowFor(folder.path) && rowFor(book.path), 'Folder browser did not return for membership checks');
    await expectWishlistState(folder.path, true, false);
    const folderMembership = requests.filter(request => request.operation === 'membership').at(-1);
    check(folderMembership.paths.length === 1 && folderMembership.paths[0] === folder.path && books.get('want-to-read').some(entry => entry.path === childBook.path), 'Folder membership should query the folder itself despite its registered child');
    heldMembershipPath = book.path;
    await openContext(book.path);
    await until(() => pendingMembership.length > 0, 'Delayed membership request was not made');
    await wishlistButtons(false, false, 'Wishlist actions should stay disabled while membership loads');
    heldMembershipPath = '';
    await openContext(folder.path);
    await wishlistButtons(true, false, 'New folder menu should load its own membership');
    pendingMembership.splice(0).forEach(release => release());
    for (let index = 0; index < 5; index += 1) await frame();
    check(!button('읽고 싶은 책 추가').disabled && button('읽고 싶은 책 삭제').disabled, 'Stale registered-file membership replaced the new unregistered-folder menu');
    await closeContext();
    const report = { mutations: requests.filter(request => !['list', 'overview', 'preview', 'membership', 'dashboard'].includes(request.operation)).map(request => request.operation), recentCacheVisible: true, staleResponseIgnored: true, folderOpened: true, fileOpened: true, folderCoversLoaded: true, virtualCollections: true, wishlistMembershipStates: true, staleMembershipIgnored: true, supportShortcuts };
    root.unmount();
    return report;
})();
`);
        await fs.writeFile(path.join(directory, 'index.html'), '<style>html,body,#root{margin:0;width:100%;height:100%;overflow:hidden}</style><div id="root"></div><script type="module" src="/fixture.jsx"></script>');
        server = await createServer({
            configFile: false, root: directory, cacheDir: path.join(directory, '.vite'), logLevel: 'error',
            resolve: { alias: { react: path.join(projectRoot, 'node_modules/react'), 'react-dom': path.join(projectRoot, 'node_modules/react-dom') } },
            server: { host: '127.0.0.1', port: 0, strictPort: true, fs: { allow: [directory, projectRoot] } },
        });
        await server.listen();
        const fixtureUrl = `http://127.0.0.1:${server.httpServer.address().port}/`;
        await fs.writeFile(path.join(directory, 'main.cjs'), `
const { app, BrowserWindow } = require('electron');
app.setPath('userData', ${JSON.stringify(path.join(directory, 'profile'))});
app.whenReady().then(async () => {
    const window = new BrowserWindow({ show: false, width: 1100, height: 800, webPreferences: { backgroundThrottling: false } });
    window.webContents.on('console-message', async (_event, level, message) => {
        if (level >= 2) console.error(message);
        if (message === 'READING_PATH_ENTER') {
            window.webContents.focus();
            window.webContents.sendInputEvent({ type: 'keyDown', keyCode: 'Enter' });
            window.webContents.sendInputEvent({ type: 'char', keyCode: 'Enter' });
            window.webContents.sendInputEvent({ type: 'keyUp', keyCode: 'Enter' });
            await window.webContents.executeJavaScript('window.continuePathEnter()');
        }
        if (message === 'READING_SHORTCUT') {
            const input = await window.webContents.executeJavaScript('window.shortcutInput');
            window.webContents.focus();
            window.webContents.sendInputEvent({ type: 'keyDown', ...input });
            if (!input.modifiers?.length && ['Enter', 'Space', ' '].includes(input.keyCode)) {
                window.webContents.sendInputEvent({ type: 'char', ...input, keyCode: input.keyCode === 'Space' ? ' ' : input.keyCode });
            }
            window.webContents.sendInputEvent({ type: 'keyUp', ...input });
            await window.webContents.executeJavaScript('window.continueShortcut()');
        }
        if (message === 'READING_RESIZE') {
            const width = await window.webContents.executeJavaScript('window.readingViewportWidth');
            window.setSize(width, 800);
            await window.webContents.executeJavaScript('window.continueReadingResize()');
        }
        if (['CAPTURE_READING_MODAL', 'CAPTURE_READING_COLLECTION', 'CAPTURE_READING_RECENT', 'CAPTURE_READING_RECENT_NARROW', 'CAPTURE_READING_READ', 'CAPTURE_READING_READ_NARROW', 'CAPTURE_READING_RECENT_MENU'].includes(message)) {
            const screenshot = await window.webContents.capturePage();
            const filename = ${JSON.stringify(process.env.BOOKMANAGER_READING_SCREENSHOT || '/tmp/bookmanager-reading-lists.png')};
            require('node:fs').writeFileSync(message === 'CAPTURE_READING_RECENT_MENU' ? filename.replace('.png', '-recent-menu.png') : message === 'CAPTURE_READING_READ_NARROW' ? filename.replace('.png', '-read-narrow.png') : message === 'CAPTURE_READING_READ' ? filename.replace('.png', '-read.png') : message === 'CAPTURE_READING_RECENT_NARROW' ? filename.replace('.png', '-recent-narrow.png') : message === 'CAPTURE_READING_RECENT' ? filename.replace('.png', '-recent.png') : message === 'CAPTURE_READING_COLLECTION' ? filename.replace('.png', '-collections.png') : filename, screenshot.toPNG());
            await window.webContents.executeJavaScript('window.continueReadingTest()');
        }
    });
    await window.loadURL(${JSON.stringify(fixtureUrl)});
    const result = await window.webContents.executeJavaScript('window.readingListTests');
    console.log('READING_LIST_RESULT=' + JSON.stringify(result));
    app.exit(0);
}).catch(error => { console.error(error); app.exit(1); });
`);
        const require = createRequire(import.meta.url);
        const env = { ...process.env };
        delete env.ELECTRON_RUN_AS_NODE;
        const output = await new Promise((resolve, reject) => {
            const child = spawn(require('electron'), [path.join(directory, 'main.cjs')], { env, stdio: ['ignore', 'pipe', 'pipe'] });
            let result = '';
            child.stdout.on('data', data => { result += data; });
            child.stderr.on('data', data => { result += data; });
            const timeout = setTimeout(() => { child.kill(); reject(new Error('Reading list renderer timed out: ' + result)); }, 60000);
            child.once('error', error => { clearTimeout(timeout); reject(error); });
            child.once('close', code => { clearTimeout(timeout); resolve({ code, result }); });
        });
        assert.equal(output.code, 0, output.result);
        const report = JSON.parse(output.result.match(/READING_LIST_RESULT=(.+)/)[1]);
        assert.deepEqual(report.mutations, ['add', 'create', 'add', 'add', 'rename', 'remove', 'delete', 'remove', 'add', 'add', 'add', 'remove']);
        assert.equal(report.staleResponseIgnored, true);
        assert.equal(report.recentCacheVisible, true);
        assert.equal(report.folderOpened, true);
        assert.equal(report.fileOpened, true);
        assert.equal(report.folderCoversLoaded, true);
        assert.equal(report.virtualCollections, true);
        assert.equal(report.wishlistMembershipStates, true);
        assert.equal(report.staleMembershipIgnored, true);
        assert.deepEqual(report.supportShortcuts, ['full', 'reduced']);
        t.diagnostic(JSON.stringify(report));
    } finally {
        await server?.close();
        await fs.rm(directory, { recursive: true, force: true });
    }
});
