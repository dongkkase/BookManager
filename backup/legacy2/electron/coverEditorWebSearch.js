import { installCoverEditorWebScrollRecovery } from './coverEditorWebScroll.js';

const ENGINES = {
    google: ['https://www.google.com/search', 'q', { udm: '2' }],
    bing: ['https://www.bing.com/images/search', 'q', {}],
    naver: ['https://search.naver.com/search.naver', 'query', { where: 'image' }],
};

export function coverEditorWebSearchUrl({ engine = 'google', query, language = 'ko' } = {}) {
    if (!Object.hasOwn(ENGINES, engine) || typeof query !== 'string' || !query.trim()
        || query.length > 300 || /[\u0000-\u001f\u007f]/.test(query)) throw new Error('Invalid image search.');
    const [base, key, parameters] = ENGINES[engine];
    const url = new URL(base);
    url.searchParams.set(key, query.normalize('NFC').trim());
    for (const [name, value] of Object.entries(parameters)) url.searchParams.set(name, value);
    if (engine === 'google') url.searchParams.set('hl', ['ko', 'en', 'ja'].includes(language) ? language : 'ko');
    return url.href;
}

export function allowedCoverEditorWebNavigation(value, engine, mainFrame = true) {
    try {
        const url = new URL(value);
        if (url.protocol !== 'https:' || url.username || url.password || url.port) return false;
        if (!mainFrame && ['www.google.com', 'www.recaptcha.net', 'challenges.cloudflare.com'].includes(url.hostname)) return true;
        return engine === 'google' ? /(^|\.)google\.(com|co\.kr)$/.test(url.hostname)
            : engine === 'bing' ? /(^|\.)bing\.com$/.test(url.hostname)
                : engine === 'naver' && /(^|\.)naver\.com$/.test(url.hostname);
    } catch { return false; }
}

export function coverEditorWebBounds(bounds, [width, height], zoom = 1) {
    if (!bounds || !['x', 'y', 'width', 'height'].every(key => Number.isFinite(bounds[key]))) return null;
    const x = Math.max(0, Math.round(bounds.x * zoom));
    const y = Math.max(0, Math.round(bounds.y * zoom));
    const right = Math.min(width, Math.round((bounds.x + bounds.width) * zoom));
    const bottom = Math.min(height, Math.round((bounds.y + bounds.height) * zoom));
    return right > x && bottom > y ? { x, y, width: right - x, height: bottom - y } : null;
}

const MENU_LABELS = {
    ko: ['표지로 선택', '이미지 복사', '이미지 주소 복사', '뒤로', '새로 고침'],
    en: ['Use as cover', 'Copy image', 'Copy image address', 'Back', 'Reload'],
    ja: ['表紙に選択', '画像をコピー', '画像のアドレスをコピー', '戻る', '再読み込み'],
};
const AUTHOR_PHOTO_LABELS = { ko: '프로필 사진으로 선택', en: 'Use as profile photo', ja: 'プロフィール写真に選択' };

const GOOGLE_SEARCH_SCROLLBARS = `
    [data-bookmanager-scroll-recovery] {
        overflow-y: auto !important;
        overscroll-behavior-y: contain !important;
    }
    [data-bookmanager-scroll-recovery="bounded"] {
        max-height: calc(100vh - var(--bookmanager-scroll-top)) !important;
        box-sizing: border-box !important;
    }
    * {
        scrollbar-width: auto !important;
        scrollbar-color: #8b929a #202124 !important;
    }
    *::-webkit-scrollbar {
        display: block !important;
        width: 12px !important;
        height: 12px !important;
    }
    *::-webkit-scrollbar-track {
        background: #202124 !important;
    }
    *::-webkit-scrollbar-thumb {
        background: #8b929a !important;
        border: 2px solid #202124 !important;
        border-radius: 6px !important;
    }
`;

export function coverEditorWebScrollbarStyles(url, engine) {
    if (engine !== 'google' || !allowedCoverEditorWebNavigation(url, engine)) return '';
    return ['/search', '/imgres'].includes(new URL(url).pathname) ? GOOGLE_SEARCH_SCROLLBARS : '';
}

export function registerCoverEditorWebSearchIpc({ ipcMain, electron, getMainWindow, getLanguage = () => 'ko' }) {
    const { BrowserView, Menu, clipboard } = electron;
    let current = null;
    const detach = state => {
        if (state.attached && !state.window.isDestroyed()) state.window.removeBrowserView(state.view);
        state.attached = false;
    };
    const dispose = state => {
        if (!state || state.disposed) return;
        state.disposed = true;
        detach(state);
        state.sender.removeListener('destroyed', state.close);
        state.sender.removeListener('render-process-gone', state.close);
        state.sender.removeListener('did-start-navigation', state.navigate);
        state.window.removeListener('closed', state.close);
        state.view.webContents.session.removeListener('will-download', state.preventDownload);
        if (!state.view.webContents.isDestroyed()) state.view.webContents.close();
        if (current === state) current = null;
    };
    const publish = (state, extra = {}) => {
        if (!state.disposed && !state.sender.isDestroyed()) {
            state.sender.send('coverEditor:webSearchState', { id: state.id, status: state.status, ...extra });
        }
    };
    const place = state => {
        const bounds = coverEditorWebBounds(state.bounds, state.window.getContentSize(), state.sender.getZoomFactor());
        if (!bounds || !state.visible || state.status === 'error') { detach(state); return; }
        state.view.setBounds(bounds);
        if (!state.attached) {
            state.window.addBrowserView(state.view);
            state.attached = true;
        }
    };
    const create = (window, id, engine, purpose) => {
        dispose(current);
        const view = new BrowserView({ webPreferences: {
            partition: 'persist:cover-editor-web-search', nodeIntegration: false, contextIsolation: true,
            sandbox: true, webSecurity: true, webviewTag: false, navigateOnDragDrop: false, spellcheck: false,
        } });
        view.setBackgroundColor('#232323');
        const contents = view.webContents;
        const state = { id, window, sender: window.webContents, view, engine, purpose, status: 'loading', visible: false, attached: false };
        current = state;
        state.close = () => dispose(state);
        state.navigate = (_event, _url, inPlace, mainFrame) => { if (mainFrame && !inPlace) dispose(state); };
        state.sender.once('destroyed', state.close);
        state.sender.once('render-process-gone', state.close);
        state.sender.on('did-start-navigation', state.navigate);
        window.once('closed', state.close);
        contents.session.setPermissionRequestHandler((_contents, _permission, callback) => callback(false));
        contents.session.setPermissionCheckHandler(() => false);
        state.preventDownload = event => event.preventDefault();
        contents.session.on('will-download', state.preventDownload);
        contents.on('will-attach-webview', event => event.preventDefault());
        contents.setWindowOpenHandler(({ url }) => {
            if (allowedCoverEditorWebNavigation(url, state.engine)) void contents.loadURL(url).catch(() => {});
            return { action: 'deny' };
        });
        for (const name of ['will-navigate', 'will-redirect', 'will-frame-navigate']) {
            contents.on(name, (event, url, _inPlace, mainFrame) => {
                if (!allowedCoverEditorWebNavigation(event.url || url, state.engine, event.isMainFrame ?? mainFrame ?? true)) event.preventDefault();
            });
        }
        contents.on('dom-ready', () => {
            if (state.disposed) return;
            const css = coverEditorWebScrollbarStyles(contents.getURL(), state.engine);
            if (css) void contents.insertCSS(css, { cssOrigin: 'user' }).then(() => {
                if (!state.disposed && !contents.isDestroyed()) {
                    return contents.executeJavaScriptInIsolatedWorld(1001, [{ code: `(${installCoverEditorWebScrollRecovery.toString()})()` }]);
                }
            }).catch(() => {});
        });
        contents.on('did-start-loading', () => {
            if (state.disposed) return;
            state.status = 'loading';
            publish(state);
        });
        contents.on('did-finish-load', () => {
            if (state.disposed) return;
            state.status = 'ready';
            place(state);
            publish(state);
        });
        const fail = () => {
            if (state.disposed) return;
            state.status = 'error';
            detach(state);
            publish(state);
        };
        contents.on('did-fail-load', (_event, code, _description, _url, mainFrame) => { if (mainFrame && code !== -3) fail(); });
        contents.on('render-process-gone', fail);
        contents.on('context-menu', (_event, params) => {
            if (state.disposed || !state.attached) return;
            const language = getLanguage();
            const labels = MENU_LABELS[language] || MENU_LABELS.ko;
            const selectLabel = state.purpose === 'author-photo' ? AUTHOR_PHOTO_LABELS[language] || AUTHOR_PHOTO_LABELS.ko : labels[0];
            const image = params.mediaType === 'image' && /^(https?:|data:image\/)/i.test(params.srcURL);
            const act = callback => () => { if (!state.disposed && state.attached) callback(); };
            const items = image ? [
                { label: selectLabel, click: act(() => publish(state, { imageUrl: params.srcURL })) },
                { label: labels[1], click: act(() => contents.copyImageAt(params.x, params.y)) },
                { label: labels[2], click: act(() => clipboard.writeText(params.srcURL)) },
                { type: 'separator' },
            ] : [];
            if (params.isEditable) items.push({ role: 'cut' }, { role: 'copy' }, { role: 'paste' }, { type: 'separator' });
            items.push({ label: labels[3], enabled: contents.canGoBack(), click: act(() => contents.goBack()) },
                { label: labels[4], click: act(() => contents.reload()) });
            Menu.buildFromTemplate(items).popup({ window });
        });
        return state;
    };
    ipcMain.handle('coverEditor:webSearch', (event, request = {}) => {
        try {
            const window = getMainWindow?.();
            if (!window || window.isDestroyed() || event.sender !== window.webContents || event.sender.isDestroyed()
                || !event.senderFrame || event.senderFrame !== event.sender.mainFrame) throw new Error('Untrusted image search sender.');
            if (typeof request.id !== 'string' || !request.id || request.id.length > 128) throw new Error('Invalid image search owner.');
            if (request.action === 'close') {
                if (current?.id === request.id) dispose(current);
                return { success: true };
            }
            if (request.action === 'update') {
                if (current?.id === request.id) {
                    current.bounds = request.bounds;
                    current.visible = request.visible === true;
                    place(current);
                }
                return { success: true };
            }
            if (request.action !== 'search') throw new Error('Invalid image search action.');
            const url = coverEditorWebSearchUrl({ ...request, language: getLanguage() });
            const purpose = request.purpose === 'author-photo' ? 'author-photo' : 'cover';
            const state = current?.id === request.id && current.engine === request.engine && current.purpose === purpose && !current.view.webContents.isDestroyed()
                ? current : create(window, request.id, request.engine, purpose);
            state.bounds = request.bounds;
            state.visible = request.visible === true;
            state.status = 'loading';
            place(state);
            publish(state);
            void state.view.webContents.loadURL(url).catch(error => {
                if (!state.disposed && error?.code !== 'ERR_ABORTED' && error?.errno !== -3) {
                    state.status = 'error';
                    detach(state);
                    publish(state);
                }
            });
            return { success: true };
        } catch (error) { return { error: error.message }; }
    });
    return { dispose: () => dispose(current) };
}
