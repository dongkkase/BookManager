import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import test from 'node:test';
import { allowedCoverEditorWebNavigation, coverEditorWebBounds, coverEditorWebScrollbarStyles, coverEditorWebSearchUrl, registerCoverEditorWebSearchIpc } from './coverEditorWebSearch.js';

test('검색어를 인코딩하고 이미지 검색 페이지로 연결하며 잘못된 요청은 거부한다', () => {
    for (const engine of ['google', 'bing', 'naver']) {
        const url = new URL(coverEditorWebSearchUrl({ engine, query: '  책 & title #1  ', language: 'ja' }));
        assert.equal(url.searchParams.get(engine === 'naver' ? 'query' : 'q'), '책 & title #1');
        assert.equal(allowedCoverEditorWebNavigation(url.href, engine), true);
        if (engine === 'google') {
            assert.equal(url.searchParams.get('udm'), '2');
            assert.equal(url.searchParams.get('hl'), 'ja');
        }
    }
    for (const request of [{ engine: '__proto__', query: 'book' }, { query: '' }, { query: 'a'.repeat(301) }, { query: 'a\nb' }]) {
        assert.throws(() => coverEditorWebSearchUrl(request));
    }
    for (const url of ['file:///tmp/a', 'javascript:alert(1)', 'http://www.google.com/', 'https://www.google.com.evil.test/', 'https://user@www.google.com/']) {
        assert.equal(allowedCoverEditorWebNavigation(url, 'google'), false);
    }
    assert.equal(allowedCoverEditorWebNavigation('https://www.recaptcha.net/recaptcha/api2/anchor', 'google', false), true);
    assert.equal(allowedCoverEditorWebNavigation('https://www.recaptcha.net/', 'google'), false);
    assert.deepEqual(coverEditorWebBounds({ x: 100, y: 50, width: 400, height: 300 }, [600, 400], 1.5), { x: 150, y: 75, width: 450, height: 325 });
    assert.equal(coverEditorWebBounds({ x: 0, y: 0, width: Infinity, height: 200 }, [600, 400]), null);
    assert.equal(coverEditorWebBounds({ x: 700, y: 0, width: 100, height: 200 }, [600, 400]), null);
});

function fixture() {
    const state = { handlers: {}, views: [], sent: [], attached: new Set() };
    const session = new EventEmitter();
    session.setPermissionRequestHandler = handler => { state.permission = handler; };
    session.setPermissionCheckHandler = handler => { state.checkPermission = handler; };
    const sender = new EventEmitter();
    sender.mainFrame = {};
    sender.isDestroyed = () => false;
    sender.getZoomFactor = () => 1;
    sender.send = (_channel, value) => state.sent.push(value);
    const window = new EventEmitter();
    Object.assign(window, { webContents: sender, isDestroyed: () => false, getContentSize: () => [1000, 700],
        addBrowserView: view => state.attached.add(view), removeBrowserView: view => state.attached.delete(view) });
    class View {
        constructor(options) {
            this.options = options;
            const contents = new EventEmitter();
            Object.assign(contents, { session, isDestroyed: () => this.closed, close: () => { this.closed = true; },
                setWindowOpenHandler: handler => { this.open = handler; }, loadURL: async url => { this.url = url; },
                getURL: () => this.url, insertCSS: async (css, options) => { state.styles = { css, options }; },
                executeJavaScriptInIsolatedWorld: async (world, scripts) => { state.recovery = { world, scripts }; },
                canGoBack: () => false, copyImageAt: (x, y) => { state.copied = [x, y]; } });
            this.webContents = contents;
            state.views.push(this);
        }
        setBackgroundColor() {}
        setBounds(bounds) { this.bounds = bounds; }
    }
    registerCoverEditorWebSearchIpc({ ipcMain: { handle: (name, handler) => { state.handlers[name] = handler; } },
        electron: { BrowserView: View, Menu: { buildFromTemplate: items => ({ popup: () => { state.menu = items; } }) },
            clipboard: { writeText: value => { state.clipboard = value; } } }, getMainWindow: () => window });
    state.event = { sender, senderFrame: sender.mainFrame };
    state.call = (request, event = state.event) => state.handlers['coverEditor:webSearch'](event, request);
    state.window = window;
    state.session = session;
    state.search = { id: 'test', action: 'search', engine: 'google', query: 'book', visible: true,
        bounds: { x: 400, y: 200, width: 400, height: 300 } };
    return state;
}

test('주 창 요청만 허용하고 검색 페이지를 격리하며 숨김·재표시·이미지 선택·종료를 처리한다', () => {
    const state = fixture();
    assert.ok(state.call(state.search, { ...state.event, senderFrame: {} }).error);
    assert.ok(state.call({ ...state.search, engine: 'invalid' }).error);
    assert.equal(state.views.length, 0);
    assert.deepEqual(state.call(state.search), { success: true });
    const view = state.views[0];
    assert.equal(view.options.webPreferences.preload, undefined);
    assert.equal(view.options.webPreferences.nodeIntegration, false);
    assert.equal(view.options.webPreferences.sandbox, true);
    assert.equal(view.options.webPreferences.webSecurity, true);
    assert.equal(state.checkPermission(), false);
    state.permission(null, 'camera', allowed => assert.equal(allowed, false));
    assert.equal(state.attached.has(view), true);
    view.webContents.emit('dom-ready');
    assert.equal(state.styles.options.cssOrigin, 'user');
    assert.match(state.styles.css, /::-webkit-scrollbar/);
    let prevented = false;
    state.session.emit('will-download', { preventDefault: () => { prevented = true; } });
    assert.equal(prevented, true);
    prevented = false;
    view.webContents.emit('will-navigate', { preventDefault: () => { prevented = true; } }, 'file:///etc/passwd');
    assert.equal(prevented, true);
    assert.deepEqual(view.open({ url: 'https://evil.test/' }), { action: 'deny' });
    assert.match(view.url, /google.com/);
    view.webContents.emit('context-menu', {}, { mediaType: 'image', srcURL: 'https://images.example/cover.png', x: 20, y: 30 });
    assert.equal(state.menu[0].label, '표지로 선택');
    state.menu[0].click();
    assert.equal(state.sent.at(-1).imageUrl, 'https://images.example/cover.png');
    state.menu[1].click();
    assert.deepEqual(state.copied, [20, 30]);
    state.call({ id: 'test', action: 'update', visible: false });
    assert.equal(state.attached.size, 0);
    const count = state.sent.length;
    state.menu[0].click();
    assert.equal(state.sent.length, count, 'A hidden view must not deliver a late menu selection');
    state.call({ ...state.search, action: 'update' });
    assert.equal(state.attached.has(view), true);
    state.call({ id: 'old-owner', action: 'close' });
    assert.equal(view.closed, undefined);
    state.call({ id: 'test', action: 'close' });
    assert.equal(view.closed, true);
    assert.equal(state.attached.size, 0);
    assert.equal(state.session.listenerCount('will-download'), 0);
    assert.equal(state.event.sender.listenerCount('did-start-navigation'), 0);
});

test('저자 사진은 표지 검색 세션을 공유하고 우클릭 선택은 현재 프로필 화면에만 전달한다', () => {
    const state = fixture();
    state.call(state.search);
    const cover = state.views[0];
    const request = { ...state.search, id: 'author', purpose: 'author-photo', query: '한강' };
    state.call(request);
    const photo = state.views[1];
    assert.equal(cover.closed, true);
    assert.equal(photo.options.webPreferences.partition, cover.options.webPreferences.partition);
    assert.equal(new URL(photo.url).searchParams.get('q'), '한강');
    state.call({ ...request, query: '한강 작가' });
    assert.equal(state.views.length, 2);
    assert.equal(new URL(photo.url).searchParams.get('q'), '한강 작가');
    photo.webContents.emit('context-menu', {}, { mediaType: 'image', srcURL: 'https://images.example/portrait.jpg' });
    assert.equal(state.menu[0].label, '프로필 사진으로 선택');
    state.menu[0].click();
    assert.equal(state.sent.at(-1).id, 'author');
    assert.equal(state.sent.at(-1).imageUrl, 'https://images.example/portrait.jpg');
    state.call({ id: 'author', action: 'close' });
    const count = state.sent.length;
    state.menu[0].click();
    assert.equal(state.sent.length, count);
    assert.equal(photo.closed, true);
});

test('스크롤 보정은 Google 검색 페이지와 복구 대상으로 표시한 요소에만 적용한다', () => {
    for (const url of ['https://www.google.com/search?q=book&udm=2', 'https://www.google.co.kr/imgres?imgurl=cover']) {
        const css = coverEditorWebScrollbarStyles(url, 'google');
        assert.ok(css);
        assert.match(css, /\[data-bookmanager-scroll-recovery\][^}]+overflow-y: auto/s);
        assert.doesNotMatch(css, /(?:html|body)\s*\{/);
    }
    for (const url of ['https://www.google.com/sorry/index', 'https://consent.google.com/m', 'https://accounts.google.com/', 'https://www.google.com.evil.test/search']) {
        assert.equal(coverEditorWebScrollbarStyles(url, 'google'), '');
    }
    assert.equal(coverEditorWebScrollbarStyles('https://www.bing.com/images/search?q=book', 'bing'), '');
});

test('선택 대상·검색엔진 교체와 renderer 탐색은 이전 뷰를 닫고 로드 실패는 빈 화면 대신 오류 상태를 보낸다', () => {
    const state = fixture();
    state.call(state.search);
    const first = state.views[0];
    state.call({ ...state.search, engine: 'bing' });
    assert.equal(first.closed, true);
    const second = state.views[1];
    second.webContents.emit('did-fail-load', {}, -105, 'DNS failure', second.url, true);
    assert.equal(state.attached.size, 0);
    assert.equal(state.sent.at(-1).status, 'error');
    state.call({ ...state.search, action: 'update' });
    assert.equal(state.attached.size, 0);
    state.call({ ...state.search, id: 'new', engine: 'naver' });
    assert.equal(second.closed, true);
    const third = state.views[2];
    state.event.sender.emit('did-start-navigation', {}, 'file:///index.html', false, true);
    assert.equal(third.closed, true);
    assert.equal(state.attached.size, 0);
});
