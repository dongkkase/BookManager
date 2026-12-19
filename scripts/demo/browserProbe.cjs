const assert = require('node:assert/strict');
const { join, basename } = require('node:path');
const { app, BrowserWindow } = require('electron');

const origin = process.env.BOOKMANAGER_DEMO_CHECK;
const run = process.cwd();
const profile = join(run, 'profile');
assert.match(origin || '', /^http:\/\/127\.0\.0\.1:\d+$/);
assert.match(basename(run), /^bookmanager-demo-/);
assert.equal(process.env.HOME, join(run, 'home'));
assert.equal(app.commandLine.getSwitchValue('user-data-dir'), profile);
app.setPath('userData', profile);
app.setPath('sessionData', profile);
app.setPath('appData', process.env.APPDATA);
app.setPath('temp', join(run, 'tmp'));
app.dock?.hide();

async function check() {
    await app.whenReady();
    const win = new BrowserWindow({
        show: false, width: 1440, height: 960,
        webPreferences: { sandbox: true, contextIsolation: true, nodeIntegration: false, backgroundThrottling: false },
    });
    const { webContents: browser } = win;
    const traffic = new Set();
    const errors = [];
    browser.session.setPermissionRequestHandler((_, name, done) => { errors.push(name); done(false); });
    browser.session.on('will-download', event => { event.preventDefault(); errors.push('download'); });
    browser.setWindowOpenHandler(() => { errors.push('popup'); return { action: 'deny' }; });
    browser.session.webRequest.onBeforeRequest((details, done) => {
        const { url, method } = details;
        const ok = url.startsWith('blob:') || url.startsWith('data:') || url === 'about:blank' ||
            (method === 'GET' && url.startsWith(origin + '/'));
        if (!ok) errors.push('unexpected ' + method + ' ' + url.slice(0, 100));
        if (url.startsWith(origin)) traffic.add(url);
        done({ cancel: !ok });
    });
    browser.session.webRequest.onCompleted(({ statusCode, url }) => {
        if (statusCode >= 400) errors.push([statusCode, url.slice(0, 90)]);
    });
    browser.on('console-message', (_, level, message) => {
        if (level >= 3) errors.push(message.slice(0, 250));
    });
    const execute = (fn, ...args) => browser.executeJavaScript('(' + fn + ')(...' + JSON.stringify(args) + ')');
    await win.loadURL(origin + '/');
    const initial = async () => execute(async () => {
        const delay = () => new Promise(resolve => setTimeout(resolve, 80));
        const frame = document.querySelector('#bookmanager');
        const end = Date.now() + 20000;
        while (Date.now() < end) {
            const list = frame.contentDocument?.querySelectorAll('.reading-dashboard-stat strong') || [];
            const text = frame.contentDocument?.querySelector('.reading-dashboard')?.innerText || '';
            if (!document.querySelector('#guide').disabled && text.includes('시간 수집가') && text.includes('별의 항해자') &&
                text.includes('64%') && list[0]?.innerText === '128,640') return [...list].map(node => node.innerText);
            await delay();
        }
        throw new Error('Initial dashboard timed out');
    });
    const counts = ['128,640', '186', '4', '164'];
    assert.deepEqual(await initial(), counts);
    const result = await execute(async () => {
        const main = document.querySelector('#bookmanager').contentWindow;
        const ui = main.document;
        const api = main.electronAPI;
        const find = query => ui.querySelector(query);
        const wait = async (fn, label) => {
            const deadline = Date.now() + 12000;
            while (!fn()) {
                if (Date.now() > deadline) throw new Error('Timed out ' + label);
                await new Promise(resolve => setTimeout(resolve, 60));
            }
        };
        const verify = (condition, label) => { if (!condition) throw new Error(label); };
        const topKey = 'bookmanager.dashboard.dailyRecommendation';
        verify(!window.require && !main.require && !main.process && !main.speechSynthesis, 'Browser isolation');
        verify(!localStorage.length && !sessionStorage.length && main.localStorage.getItem(topKey), 'Frame storage isolation');
        localStorage.setItem(topKey, 'preserved');
        sessionStorage.setItem('marker', 'preserved');
        await wait(() => find('.dashboard-weekly-summary') && find('.dashboard-synced-activity'), 'reading dashboard');
        verify(find('.dashboard-weekly-summary strong').textContent === '6시간 20분'
            && find('.dashboard-weekly-change').title.includes('+12%'), 'weekly comparison');
        verify(find('.dashboard-time-total strong').textContent === '13시간 33분'
            && find('.dashboard-synced-activity b').textContent === '14분', 'reading journal totals');
        find('.dashboard-weekly-chart button').click();
        await wait(() => find('.dashboard-calendar-days [aria-pressed="true"]')?.dataset.date === '2026-12-11', 'weekly drill-down');
        const firstFinished = find('.dashboard-finished-book').title;
        find('.dashboard-finished .reading-dashboard-link').click();
        await wait(() => find('[data-file-index="0"]') && ui.body.textContent.includes('4438개'), 'completed books list');
        verify(ui.querySelectorAll('[data-file-index]').length < 300, 'virtual completed books list');
        verify(find('[data-file-index="0"]').dataset.filePath.includes(firstFinished), 'completed shelf order');
        find('.folder-goto-path-icon').click();
        await wait(() => find('.dashboard-weekly-summary'), 'return to dashboard');
        const first = (await api.listRecentReading(1))[0];
        verify(first.readingState.pageIndex === 204, 'Resume page');
        document.querySelector('#guide').click();
        document.querySelector('[data-scene="reader"]').click();
        const reader = () => document.querySelector('#reader')?.contentDocument;
        await wait(() => reader()?.querySelector('.viewer-app:not(.is-initial-render-loading) .viewer-content'), 'EPUB reader');
        verify(!reader().defaultView.speechSynthesis && !reader().querySelector('.viewer-error'), 'Read without speech');
        document.querySelector('#library').click();
        await wait(() => !reader() && !document.querySelector('#guide').disabled, 'Return to library');
        find('.ui-palette > button').click();
        for (const name of ['mint', 'rose']) {
            const query = '[data-swatch="' + name + '"]';
            await wait(() => find(query), 'palette');
            find(query).click();
            await wait(() => find(query)?.getAttribute('aria-checked') === 'true', name);
        }
        find('.ui-palette > button').click();
        document.querySelector('#guide').click();
        document.querySelector('[data-scene="books"]').click();
        const row = index => find('[data-file-index="' + index + '"]');
        const path = index => row(index)?.dataset.filePath;
        await wait(() => path(0) === first.path && path(4), 'initial files');
        const original = [path(0), path(1)];
        const mac = navigator.platform.startsWith('Mac');
        const toggle = index => row(index).dispatchEvent(new main.MouseEvent('click', {
            bubbles: true, metaKey: mac, ctrlKey: !mac,
        }));
        const press = (key, options = {}) => ui.body.dispatchEvent(new main.KeyboardEvent('keydown', {
            key, code: 'Key' + key.toUpperCase(), bubbles: true, cancelable: true, ...options,
        }));
        row(0).click();
        await wait(() => row(0).classList.contains('selected'), 'first selection');
        toggle(1);
        await wait(() => row(1).classList.contains('selected') && row(0).classList.contains('selected'), 'multiple selection');
        const mounted = ui.querySelectorAll('.thumbnail-grid [data-file-index]').length;
        verify(mounted > 4 && mounted < 100, 'Virtual grid');
        toggle(4);
        const selection = () => [...ui.querySelectorAll('.thumbnail-grid [data-file-index].selected')]
            .map(node => node.dataset.fileIndex).join(',');
        await wait(() => selection() === '0,1,4', 'three selected files');
        for (const [key, selector, count] of [
            ['F1', '.org-root-row', 1],
            ['F2', '[data-renamer-archive-id]', 1],
            ['F3', '.meta-tree-file', 3],
        ]) {
            press(key, { code: key });
            const rows = () => ui.querySelectorAll('.app-tab-panel:not([hidden]) ' + selector);
            await wait(() => rows().length === count && !find('dialog.workspace-lock[open]'), key + ' targets');
            verify([...rows()].some(node => node.textContent.includes('도시의 밤')), key + ' archive');
            find('[data-tab="folder"]').click();
            await wait(() => find('.app-tab-panel:not([hidden]) .thumbnail-grid') && selection() === '0,1,4', key + ' return');
        }
        toggle(4);
        await wait(() => selection() === '0,1', 'keep original rename targets');
        press('R', { shiftKey: true });
        const sequence = '.multi-rename-options-sequence input[type=checkbox]';
        await wait(() => find(sequence), 'Shift+R');
        find(sequence).click();
        const check = '.multi-rename-footer button:not(.multi-rename-cancel)';
        await wait(() => find(check) && !find(check).disabled, 'rename preview');
        find(check).click();
        await wait(() => !find(sequence) && path(0)?.includes('001_') && path(1)?.includes('002_'), 'virtual rename');
        verify((await api.listRecentReading(1))[0].path === path(0), 'renamed references');
        press('z', { metaKey: mac, ctrlKey: !mac });
        await wait(() => path(0) === original[0] && path(1) === original[1], 'rename undo');
        await wait(() => find('.browse-jump input[max="128640"]'), 'all books');
        find('.browse-jump button:last-child').click();
        await wait(() => row(128639)?.getClientRects().length, 'last book');
        const last = row(128639).getBoundingClientRect();
        const grid = find('.thumbnail-grid').getBoundingClientRect();
        verify(last.bottom <= grid.bottom + 1 && last.top >= grid.top - 1, 'last cover visibility');
        verify(ui.querySelectorAll('.thumbnail-grid [data-file-index]').length < 100, 'bounded grid after jump');
        const destination = '/서재/에세이/가상 이동/' + first.name;
        const moved = await api.executeLibraryMove([{ src: first.path, dest: destination }]);
        verify(moved.successCount === 1 && (await api.listRecentReading(1))[0].path === destination, 'moved references');
        const overview = await api.readingLists({ operation: 'overview' });
        const shelf = await api.readingLists({ operation: 'list', id: overview.collections[0].id });
        verify(shelf.files.length === 7 && shelf.files.some(file => file.path === destination), 'collection after move');
        await api.deleteFiles([destination]);
        verify(!await api.exists(destination), 'memory only delete');
        const library = find('[data-folder-sidebar-path="/서재/소설"]');
        library.dispatchEvent(new main.MouseEvent('contextmenu', {
            bubbles: true, cancelable: true, clientX: 115, clientY: 320, button: 2,
        }));
        const sync = () => [...ui.querySelectorAll('.folder-context-menu button')]
            .find(button => button.textContent.includes('인덱스 색인 갱신'));
        await wait(sync, 'library commands');
        const menu = find('.folder-library-menu');
        const optimize = [...menu.querySelectorAll('button')].find(button => button.textContent.includes('메타데이터 최적화'));
        verify(sync().querySelector('svg.ui-icon') && optimize?.querySelector('svg.ui-icon'), 'library action icons');
        verify(menu.offsetWidth >= 246 && menu.querySelectorAll('[role="separator"]').length >= 3
            && menu.querySelector('.folder-library-menu-title').textContent === '소설', 'library menu layout');
        verify(main.getComputedStyle(menu).boxShadow.includes('0px 16px 60px')
            && main.getComputedStyle(menu.querySelector('[role="separator"]')).backgroundColor !== main.getComputedStyle(menu).backgroundColor,
            'library menu shadow and dividers');
        verify(library.querySelectorAll('.library-scan-count svg.ui-icon[width="11"]').length === 2
            && find('[data-folder-sidebar-path="/서재/만화"] .library-scan-time')?.textContent === '12.16', 'library count icons and date');
        sync().click();
        await wait(() => find('dialog.sample-message[open] button:last-child'), 'index confirmation');
        find('dialog.sample-message button:last-child').click();
        const lock = 'dialog.workspace-lock[open]';
        await wait(() => find(lock + ' .app-library-indexing-image'), 'collection phase');
        await wait(() => find(lock + ' .app-library-scan-card img')?.naturalWidth > 0, 'index cover');
        verify(document.querySelector('#guide').disabled && document.querySelector('#reset').disabled, 'busy shell');
        verify(find('[data-tab="metadata"]').disabled, 'busy workspace');
        find(lock + ' button').click();
        await wait(() => !find(lock) && !document.querySelector('#reset').disabled && !find('[data-tab="metadata"]').disabled, 'cancel and release');
        return { mounted, original: first.path, scenes: document.querySelectorAll('[data-scene]').length };
    });
    assert.equal(result.scenes, 21);
    const loaded = new Promise(resolve => browser.once('did-finish-load', resolve));
    await execute(() => { document.querySelector('#reset').click(); document.querySelector('#restart').click(); });
    await loaded;
    assert.deepEqual(await initial(), counts);
    assert.equal(await execute(async expected => {
        const api = document.querySelector('#bookmanager').contentWindow.electronAPI;
        return localStorage.getItem('bookmanager.dashboard.dailyRecommendation') === 'preserved' &&
            sessionStorage.getItem('marker') === 'preserved' && (await api.getConfig()).app_accent === 'blue' &&
            (await api.listRecentReading(1))[0].path === expected;
    }, result.original), true);
    assert.deepEqual(errors, []);
    console.log('통과 · 대시보드, EPUB 뷰어, 테마, F1~F3, Shift+R, 실행 취소, 마지막 권, 이동, 컬렉션, 삭제, 색인과 취소, 초기화와 저장소 격리');
    console.log('표시 항목', result.mounted, '· 로컬 요청 종류', traffic.size, '· 오류 수', errors.length);
}

check().then(() => app.exit(0), error => {
    console.error(error);
    app.exit(1);
});
