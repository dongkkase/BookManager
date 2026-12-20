import { app, BrowserWindow, dialog, ipcMain, session } from 'electron';
import fs from 'node:fs';
import path from 'node:path';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { setTimeout as delay } from 'node:timers/promises';
import { resolveAppDataDir, resolveLibraryDbPath } from './electron/dataPaths.js';

const start = performance.now();
const run = process.env.BOOKMANAGER_CHECK;
const base = path.dirname(fileURLToPath(import.meta.url));
const home = path.join(run, 'home');
const profile = path.join(run, 'profile');
const output = path.join(run, 'results');
const data = resolveAppDataDir(base);
const empty = process.argv.includes('--check-empty');
const second = process.argv.includes('--check-second');
const report = { passed: false, events: [], keys: [], dialogs: [], external: 0 };
const now = () => Math.round(performance.now() - start);
const note = name => report.events.push([name, now()]);

// 이 파일은 임시 앱에 복사해서만 사용한다. 실제 사용자 프로필로 부팅하는 경로는 허용하지 않는다.
assert.equal(base, path.join(run, 'app'));
assert.equal(process.env.HOME, home);
assert.equal(app.commandLine.getSwitchValue('user-data-dir'), profile);
assert(data.startsWith(run + path.sep));
assert(fs.existsSync(path.join(data, 'config.json')));
for (const [name, directory] of Object.entries({
    home, userData: profile, sessionData: profile, temp: path.join(run, 'tmp'), appData: path.join(home, 'AppData'),
    desktop: path.join(home, 'Desktop'), downloads: path.join(home, 'Downloads'), documents: path.join(home, 'Documents'),
})) {
    fs.mkdirSync(directory, { recursive: true });
    app.setPath(name, directory);
}
app.setAppLogsPath(path.join(run, 'logs'));
app.commandLine.appendSwitch('host-resolver-rules', 'MAP * ~NOTFOUND');

function save() {
    if (second) return;
    fs.writeFileSync(path.join(output, 'summary.json'), JSON.stringify(report, null, 4));
}

function fail(error) {
    console.error(error?.stack || error);
    report.failedAt = now();
    save();
    app.exit(1);
}

const realHandle = ipcMain.handle.bind(ipcMain);
ipcMain.handle = (channel, fn) => {
    if (channel === 'releases:list') return realHandle(channel, async () => []);
    if (channel === 'fs:getSpecialPaths') return realHandle(channel, () => ({ home, desktop: home, documents: home, downloads: home }));
    if (channel === 'fs:getRoots') return realHandle(channel, () => [home]);
    return realHandle(channel, fn);
};
app.whenReady().then(() => {
    session.defaultSession.webRequest.onBeforeRequest({ urls: ['http://*/*', 'https://*/*'] }, (_, callback) => {
        report.external++;
        callback({ cancel: true });
    });
});
let confirmExit = false;
dialog.showErrorBox = (name, message) => fail(new Error(name + ' ' + message));
dialog.showMessageBox = async (...args) => {
    const options = args.at(-1);
    if (options.type === 'question') {
        report.dialogs.push({ defaultId: options.defaultId, cancelId: options.cancelId });
        return { response: confirmExit ? 0 : 1 };
    }
    throw new Error('Unexpected dialog: ' + options.type);
};
app.on('browser-window-created', (_, win) => {
    const content = win.webContents;
    content.on('did-finish-load', () => note('load:' + path.basename(content.getURL().split('?')[0])));
    content.on('render-process-gone', (_, detail) => fail(new Error(detail.reason)));
    win.once('ready-to-show', () => note('ready:' + win.id));
    win.once('show', () => note('show:' + win.id));
    win.once('closed', () => note('closed:' + win.id));
});
let forwarded = 0;
app.on('second-instance', () => { forwarded++; });
const windows = () => BrowserWindow.getAllWindows().filter(win => !win.isDestroyed());
const mainWindow = () => windows().find(win => win.webContents.getURL().split('?')[0].endsWith('/index.html') && !win.webContents.getURL().includes('viewer=1') && !win.webContents.getURL().includes('startupSplash'));
const readerWindows = () => windows().filter(win => win.webContents.getURL().includes('viewer=1'));
const evaluate = (win, js) => win.webContents.executeJavaScript(js);
async function until(fn, message, timeout = 10000) {
    const deadline = performance.now() + timeout;
    do {
        const value = await fn();
        if (value) return value;
        await delay(45);
    } while (performance.now() < deadline);
    throw new Error('Timeout: ' + message + ' (' + JSON.stringify(report.events) + ')');
}
async function waitForBook(win) {
    await until(() => evaluate(win, `!!window.viewerAPI && !document.querySelector('.viewer-initial-render-loading') && Array.from(document.querySelectorAll('main .viewer-text-page')).some(page => {
        const box = page.getBoundingClientRect();
        return box.width > 0 && box.height > 0 && box.left < innerWidth && box.right > 0
            && box.top < innerHeight && box.bottom > 0
            && page.innerText.includes('별의 항해자') && page.innerText.includes('미리보기 전용 본문입니다.');
    })`), 'visible text of the forwarded book');
    await evaluate(win, 'document.fonts.ready.then(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve(true)))))');
}
async function capture(win, file) {
    const contents = await win.webContents.capturePage();
    assert(!contents.isEmpty());
    fs.writeFileSync(path.join(output, file + '.png'), contents.toPNG());
}
const countSubscriptions = () => Object.fromEntries(ipcMain.eventNames()
    .filter(channel => typeof channel === 'string' && !channel.startsWith('internal'))
    .sort().map(channel => [channel, ipcMain.listenerCount(channel)]));

async function checkWorkspace(main, runMain) {
    const query = selector => 'document.querySelector(' + JSON.stringify(selector) + ')';
    const visible = selector => until(() => runMain('!!' + query(selector) + '?.getClientRects().length'), selector);
    const checkFocus = async selector => {
        await visible(selector);
        const state = await until(() => runMain(`(() => {
            const target = ${query(selector)};
            if (!target || target !== document.activeElement) return false;
            return { activeWindow: document.hasFocus(), cssFocus: target.matches(':focus') };
        })()`), 'focus ' + selector);
        // A background BrowserWindow keeps the DOM focus target without matching :focus.
        if (state.activeWindow) assert(state.cssFocus);
        workspace.focus[selector] = state;
    };
    const click = async selector => {
        await visible(selector);
        await runMain(query(selector) + '.click()');
    };
    const workspace = { visited: [], palette: [], focus: {}, restored: false, sameSession: false };
    report.workspace = workspace;
    assert.equal(await runMain('document.documentElement.dataset.appMode'), 'light');
    assert.equal(await runMain('document.documentElement.dataset.appAccent'), 'blue');
    await click('.workspace-menu-button');
    await checkFocus('.ui-command input');
    await runMain("document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, key: 'Escape', cancelable: true }))");
    await until(() => runMain("!document.querySelector('.ui-command')"), 'command closed');
    if (!empty) {
        await visible('.reading-dashboard-latest-book .dashboard-no-art-title');
        const tabs = { organizer: '.organizer-tab', renamer: '.renamer-tab', metadata: '.metadata-tab',
            sharing: '.sharing-tab', releases: '.release-tab', tools: '.file-tools-tab', folder: '.reading-dashboard' };
        for (const [id, selector] of Object.entries(tabs)) {
            await click('[data-tab="' + id + '"]');
            await visible('.app-tab-panel:not([hidden]) ' + selector);
            workspace.visited.push(id);
        }
        await click('[data-tab="tools"]');
        await click('.file-tool-item[data-tool-id="epub-editor"]');
        await visible('.epub-editor-tool');
        await visible('.tab-item[data-tab="tools"][aria-current="page"]');
        await runMain("window.testEditor = document.querySelector('.epub-editor-tool'); true");
        await click('[data-tab="folder"]');
        await visible('.reading-dashboard');
        await click('[data-tab="tools"]');
        await visible('.epub-editor-tool');
        assert(await runMain("window.testEditor === document.querySelector('.epub-editor-tool')"));
        await click('[data-tab="folder"]');
        await visible('.reading-dashboard');
        await click('.workspace-menu-button');
        await visible('.ui-command-results [role="option"]');
        await runMain(`[...document.querySelectorAll('.ui-command-results [role="option"]')]
            .find(button => button.querySelector('span')?.textContent === 'EPUB 제작').click()`);
        await visible('.epub-editor-tool');
        await visible('.tab-item[data-tab="tools"][aria-current="page"]');
        assert(await runMain("window.testEditor === document.querySelector('.epub-editor-tool')"));
        workspace.sameSession = true;
        await click('[data-tab="folder"]');
        await visible('.reading-dashboard');
        await runMain('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve(true))))');
    }
    await click('.ui-palette > button');
    for (const color of ['rose', 'mint']) {
        await click('[data-swatch="' + color + '"]');
        await visible('[data-swatch="' + color + '"][aria-checked="true"]');
        workspace.palette.push(color);
    }
    await click('[data-background-group="world"]');
    await click('[data-choice="kr-dancheong"]');
    await visible('[name="app_pattern_scale"]');
    await runMain(`(() => {
        const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
        for (const [key, value] of [['app_pattern_scale', 120], ['app_pattern_density', 21]]) {
            const input = document.querySelector('[name="' + key + '"]');
            set.call(input, value);
            input.dispatchEvent(new Event('input', { bubbles: true }));
        }
    })()`);
    await runMain("document.querySelector('.ui-palette-menu').dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, key: 'Escape', cancelable: true }))");
    await checkFocus('.ui-palette > button');
    await click('.ui-palette + button');
    await until(async () => {
        const config = await runMain('window.electronAPI.getConfig()');
        return config.app_accent === 'mint' && config.app_color_mode === 'dark' && config.last_tab_id === 'folder'
            && config.app_background === 'kr-dancheong' && config.app_pattern_scale === 120 && config.app_pattern_density === 21;
    }, 'saved appearance');
    await new Promise(resolve => {
        main.webContents.once('did-finish-load', resolve);
        main.reload();
    });
    await visible('[data-app-mode="dark"][data-app-accent="mint"][data-app-background="kr-dancheong"] .reading-dashboard');
    assert(await runMain("getComputedStyle(document.querySelector('.app-container')).backgroundSize.endsWith('228px 228px')"));
    assert.equal(await runMain("document.documentElement.style.getPropertyValue('--app-pattern-density')"), '21%');
    if (!empty) await visible('.reading-dashboard-latest-book .dashboard-no-art-title');
    workspace.restored = true;
    main.hide();
    await until(() => !main.isVisible(), 'hidden main window');
    app.emit('activate');
    await until(() => main.isVisible() && main === mainWindow(), 'activate restores the same main window');
    workspace.activated = true;
    await delay(180);
    await capture(main, 'restored');
}

async function check() {
    const main = await until(() => mainWindow()?.isVisible() && mainWindow(), 'main window');
    const runMain = js => evaluate(main, js);
    await until(() => runMain("!!document.querySelector('.reading-dashboard')"), 'dashboard');
    report.readyMs = now();
    report.app = app.getName();
    report.profile = path.relative(run, app.getPath('userData'));
    assert.equal(app.getName(), 'BookManager');
    assert.equal(app.getPath('userData'), profile);
    assert.equal(await runMain('window.electronAPI.getAppDataPath()'), data);
    assert.equal(await runMain('!!window.electronAPI && !window.viewerAPI && !window.require && !window.process'), true);
    assert.equal(await runMain("document.documentElement.dataset.motion"), 'reduced');
    assert.deepEqual(await runMain("[...document.querySelectorAll('.tab-bar-container .tab-item')].map(button => button.dataset.tab)"),
        ['folder', 'organizer', 'renamer', 'metadata', 'tools', 'sharing', 'releases']);
    const config = await runMain('window.electronAPI.getConfig()');
    assert.equal(config.libraries.length, empty ? 0 : 1);
    assert.equal(config.telemetry_error_reports, false);
    assert.equal(config.telemetry_usage_stats, false);
    assert.equal(config.hardware_acceleration, false);
    if (!empty) {
        assert(fs.existsSync(resolveLibraryDbPath(base)));
        await until(() => runMain("document.querySelector('.reading-dashboard')?.innerText.includes('별의 항해자')"), 'books');
    }
    report.data = path.relative(run, data);
    report.bounds = main.getBounds();
    report.subscriptions = countSubscriptions();
    await delay(220);
    report.rendererKiB = app.getAppMetrics().find(metric => metric.pid === main.webContents.getOSProcessId())?.memory.workingSetSize;
    await capture(main, 'dashboard');
    if (process.argv.includes('--check-current')) await checkWorkspace(main, runMain);
    const target = path.join(run, '서재', '별의 항해자.txt');
    const child = spawn(process.execPath, [
        '--user-data-dir=' + profile, '--disable-background-networking', base, '--check-second', path.basename(target),
    ], { cwd: path.dirname(target), env: process.env, stdio: 'inherit' });
    const childExit = new Promise((resolve, reject) => {
        child.once('error', reject);
        child.once('exit', code => resolve(code));
    });
    assert.equal(await childExit, 0);
    await until(() => forwarded === 1, 'second instance');
    const viewer = await until(() => readerWindows()[0], 'viewer');
    await waitForBook(viewer);
    report.viewerText = true;
    assert.equal(await evaluate(viewer, '!window.electronAPI && !window.require && !window.process'), true);
    assert.equal(readerWindows().length, 1);
    assert.equal(main, mainWindow());
    const progress = win => evaluate(win, "document.querySelector('.viewer-title small')?.textContent");
    const file = win => evaluate(win, "document.querySelector('.viewer-title')?.dataset.tooltip");
    assert.equal((await file(viewer)).normalize('NFC'), target.normalize('NFC'));
    if (!empty) {
        await evaluate(viewer, "document.querySelector('.viewer-title + .viewer-tool-group .viewer-tool-cluster:nth-child(2) button:nth-child(3)').click()");
        await until(async () => parseInt(await progress(viewer), 10) > 1, 'next page');
        report.progress = await progress(viewer);
        await until(() => evaluate(viewer, "!document.querySelector('.viewer-toast')"), 'reading controls');
    }
    await capture(viewer, 'viewer');
    if (report.workspace && !empty) {
        report.workspace.viewerTheme = await evaluate(viewer, `({
            mode: document.documentElement.dataset.appMode, accent: document.documentElement.dataset.appAccent,
        })`);
        assert.deepEqual(report.workspace.viewerTheme, { mode: 'dark', accent: 'mint' });
        assert.equal(await evaluate(viewer, "document.documentElement.hasAttribute('data-app-background')"), false);
        assert.equal(await evaluate(viewer, 'window.viewerAPI.openTtsSettings().then(result => result.success)'), true);
        await until(() => runMain("!!document.querySelector('#settings-tab-ttsApi[aria-selected=true]')"), 'TTS settings');
        await runMain("document.querySelector('.settings-modal-content .modal-close').click()");
        await until(() => runMain("!document.querySelector('.settings-modal-content')"), 'dismiss TTS settings');
        assert.equal(viewer, readerWindows()[0]);
        report.workspace.viewerSettings = true;
    }
    viewer.close();
    await until(() => !readerWindows().length, 'viewer close');
    if (!empty) {
        report.readerPositions = await runMain(`Object.keys(localStorage)
            .filter(key => key.startsWith('bookmanager-viewer-state:') && key.normalize('NFC').endsWith('별의 항해자.txt'))
            .map(key => ({ form: key === key.normalize('NFC') ? 'NFC' : 'NFD', index: JSON.parse(localStorage.getItem(key)).pageIndex }))`);
        await until(() => runMain("!!document.querySelector('.reading-dashboard-continue-book')?.getClientRects().length"), 'continue reading');
        if (report.workspace) {
            const [page, percent] = report.progress.split(' · ');
            await until(async () => {
                report.dashboardPosition = await runMain("document.querySelector('.dashboard-journey-position')?.innerText");
                return report.dashboardPosition?.includes(page + 'p') && report.dashboardPosition.includes(percent);
            }, 'dashboard reading position');
            await capture(main, 'reading-progress');
        }
        await runMain("document.querySelector('.reading-dashboard-continue-book').click()");
        const continued = await until(() => readerWindows()[0], 'continue viewer');
        await waitForBook(continued);
        assert.equal((await file(continued)).normalize('NFC'), target.normalize('NFC'));
        report.restoredProgress = await progress(continued);
        if (report.restoredProgress !== report.progress) {
            await delay(400);
            report.restoredProgress = await progress(continued);
        }
        report.resumeMatches = report.restoredProgress === report.progress;
        // 보관본은 복원 결과를 측정하는 기준이다. 개편본은 같은 위치가 복원되어야 한다.
        if (report.workspace) assert.equal(report.restoredProgress, report.progress, 'resume page');
        assert.equal(readerWindows().length, 1);
        report.dashboardReopenedBook = true;
        continued.close();
        await until(() => !readerWindows().length, 'continue viewer close');
        if (report.workspace) {
            await runMain("document.querySelector('.dashboard-journey-details').click()");
            const detail = '#folder-detail-panel';
            await until(() => runMain(`document.querySelector('${detail}')?.innerText.normalize('NFC').includes('별의 항해자.txt')`), 'selected book details');
            const [page, percent] = report.progress.split(' · ');
            await until(async () => {
                report.detailPosition = await runMain(`document.querySelector('${detail} .viewer-cover-progress')?.getAttribute('aria-valuetext')`);
                return report.detailPosition?.includes(page + 'p') && report.detailPosition.includes(percent);
            }, 'recent reading detail position');
            await capture(main, 'reading-detail');
            await runMain(`document.querySelector('${detail} .detail-open-button').click()`);
            const fromDetail = await until(() => readerWindows()[0], 'open selected book');
            await waitForBook(fromDetail);
            assert.equal((await file(fromDetail)).normalize('NFC'), target.normalize('NFC'));
            report.detailViewerPosition = await progress(fromDetail);
            assert.equal(report.detailViewerPosition, report.progress);
            fromDetail.close();
            await until(() => !readerWindows().length, 'detail viewer close');
        }
    }
    assert.equal(main.isDestroyed(), false);
    assert.deepEqual(countSubscriptions(), report.subscriptions);
    await runMain(`window.checkHistory = new Promise(resolve => {
        const steps = [];
        const off = window.electronAPI.onHistoryNavigation(direction => steps.push(direction));
        setTimeout(() => { off(); resolve(steps); }, 400);
    }); true`);
    main.emit('app-command', {}, 'browser-backward');
    main.emit('swipe', {}, 'right');
    report.keys = await runMain('window.checkHistory');
    assert.deepEqual(report.keys, [-1, 1]);
    await runMain("window.electronAPI.setRuntimeState({isWorking:true,activeTab:'folder',language:'ko'})");
    await delay(70);
    main.close();
    await until(() => report.dialogs.length > 0, 'decline close');
    assert(!main.isDestroyed());
    assert.deepEqual(report.dialogs[0], { defaultId: 1, cancelId: 1 });
    confirmExit = true;
    app.once('will-quit', () => {
        report.passed = main.isDestroyed() && report.dialogs.length === 2 && report.external === 0;
        report.endMs = now();
        save();
    });
    app.quit();
}

if (!second) {
    setTimeout(() => fail(new Error('Session timed out')), 45000).unref();
    check().catch(fail);
}
await import('./electron/bootstrap.js');
