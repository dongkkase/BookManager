import { NAME_INBOX } from './batchTools.js';
import { ALL } from './library.js';
import { createLibraryApi } from './libraryApi.js';
import { messageBox } from './isolation.js';
import version from 'virtual:demo-version';

export function connect(store, host, { operations = {}, openViewer, examples = {} } = {}) {
    const { config, events } = store;
    let active = 'folder';
    let busy = false;
    const seen = new Set();
    // A 350ms tab hover is also navigation. Only a deliberate menu visit should load examples.
    let dragging = false;
    window.addEventListener('dragstart', event => {
        if (event.target?.closest?.('[data-file-path]')) dragging = true;
    }, true);
    const clearDrag = () => { dragging = false; };
    for (const event of ['drop', 'dragend']) window.addEventListener(event, clearDrag, true);
    // Hiding the folder panel blurs its focused list, without ending the native drag.
    window.addEventListener('blur', clearDrag);
    const command = (name, detail) => window.dispatchEvent(new CustomEvent('bookmanager:' + name, { detail }));
    const paths = ids => ids.map(id => store.byId(id)?.path).filter(Boolean);
    function loadExample(tab) {
        if (seen.has(tab) || !examples[tab]) return;
        seen.add(tab);
        command('action', { activeTab: tab, action: 'load-paths', paths: examples[tab], source: 'folder', mode: 'append' });
    }
    window.addEventListener('bookmanager:action', event => {
        if (event.detail?.paths?.length) seen.add(event.detail.activeTab);
    }, true);
    window.addEventListener('bookmanager:tool-artwork', ({ detail }) => {
        if (!(detail?.entries instanceof Map) || !Array.isArray(detail.paths)) return;
        for (const path of detail.paths.slice(0, 50)) {
            const file = store.find(path);
            if (file?.isFile) detail.entries.set(path, { size: file.size, cover: store.art.cover(file) });
        }
    });
    const ready = new Set(['folder']);
    const trigger = () => {
        if (busy || dragging || !ready.has(active) || !examples[active]) return;
        const target = active;
        setTimeout(() => {
            if (!busy && !dragging && target === active) loadExample(target);
        }, 140);
    };
    window.addEventListener('bookmanager:tab-ready', event => {
        ready.add(event.detail?.tabId);
        trigger();
    });
    const unsupported = () => {
        const message = '웹 데모에서 지원하지 않는 작업입니다. 실제 파일과 서비스에는 연결하지 않습니다.';
        host.notify(message);
        return { success: false, cancelled: true, error: message, message };
    };
    const library = createLibraryApi(store);
    const { undoNames, ...adapters } = operations;
    const api = {
        platform: config.platform,
        getConfig: () => structuredClone(config),
        saveConfig: patch => {
            for (const [key, value] of Object.entries(patch || {})) {
                if (/(api[_-]?key|token|secret|password|credential|telemetry|^__)/i.test(key)) continue;
                config[key] = structuredClone(value);
            }
            events.emit('onConfigChanged', structuredClone(config));
            return structuredClone(config);
        },
        getAppVersion: () => version.appVersion,
        getSystemInfo: () => ({ platform: config.platform, cpuCores: 4 }),
        getCPUCores: () => 4,
        listBundledFonts: () => [],
        listSystemFonts: () => [],
        listSounds: () => [],
        getAppDataPath: () => '/가상 데이터',
        getAudioMiniPlayerState: () => null,
        getSupertonicModelStatus: () => ({ installed: false, available: false, status: 'missing' }),
        getFileAssociationStatus: () => ({ supported: false, associations: [] }),
        getTelemetryStatus: () => ({ enabled: false, available: false }),
        installSupertonicModel: unsupported,
        clearDupCache: unsupported,
        clearApiCache: unsupported,
        exportMetadataCover: unsupported,
        openWithViewer: unsupported,
        setRuntimeState: state => {
            busy = !!state.isWorking;
            active = state.activeTab || active;
            host.busy(busy);
            trigger();
        },
        playSound: () => false,
        selectFolder: () => config.libraries[1],
        selectArchives: () => examples[active] || paths([4, 8, 13]),
        saveFile: () => undefined,
        openInternalViewer: path => openViewer ? openViewer(path) : unsupported(),
        showMessage: messageBox,
        chooseLibrarySyncMode: options => messageBox({
            ...options, defaultChoice: 'smart', choices: [['cancel', '취소'], ['force', '전체 재스캔'], ['smart', '스마트 갱신']],
        }),
        openInExplorer: unsupported,
        showInFolder: unsupported,
        openExternal: unsupported,
        installUpdate: unsupported,
        relaunchApp: unsupported,
        ...library,
        ...adapters,
        undoRename: id => typeof id === 'string' && id.startsWith('names-') ? undoNames(id) : library.undoRename(id),
    };
    const methods = {};
    for (const [key, fn] of Object.entries(api)) {
        methods[key] = typeof fn === 'function' ? async (...args) => fn(...args) : fn;
    }
    for (const name of ['OpenSettings', 'HistoryNavigation', 'SupertonicModelProgress', 'SupertonicModelStatus',
        'FilenameOptimizerProgress', 'ComicTagCleanupProgress', 'EpubOptimizerProgress', 'EpubEditorProgress', 'EpubEditorFlush',
        'ReadingListsChanged', 'RatingsChanged', 'RecentReadingChanged', 'AudioMiniPlayerState', 'CoverEditorWebSearchState',
        'TaskProgress', 'ContentIndexProgress', 'TaskComplete', 'TaskError', 'ServerLog', 'Log', 'ScanProgress', 'FolderFileReady',
        'FolderQuickFiles', 'ScanComplete', 'ScanError']) {
        methods['on' + name] = fn => events.subscribe('on' + name, fn);
    }
    Object.defineProperty(window, 'electronAPI', { value: Object.freeze(methods) });
    return scene => {
        const modal = [...document.querySelectorAll('dialog[open], [aria-modal="true"]')].some(node =>
            node.getClientRects().length && getComputedStyle(node).visibility !== 'hidden');
        if (busy || modal) {
            host.notify('열린 창을 닫거나 진행 중인 작업을 끝낸 뒤 이동해 주세요.');
            return;
        }
        const reading = { reader: 0, text: 2, comic: 4, pdf: 6, audio: store.seed.audio.id };
        if (Object.hasOwn(reading, scene)) {
            const path = paths([reading[scene]])[0];
            if (!path) return host.notify('예시 책을 삭제했습니다. 초기화하면 다시 열 수 있습니다.');
            return methods.openInternalViewer(path);
        }
        if (scene === 'settings') return command('open-settings', { tab: 'basic' });
        if (scene === 'sharing') host.notify('예시 주소와 QR은 실제 기기로 연결되지 않습니다.');
        if (['dashboard', 'collection', 'books'].includes(scene)) {
            const open = () => command('action', scene === 'books'
                ? { action: 'drop-paths', activeTab: 'folder', paths: [ALL] }
                : { action: 'open-shelf', activeTab: 'folder', shelf: scene === 'collection' ? 'collections' : 'dashboard' });
            if (active === 'folder') open();
            else {
                const change = event => {
                    if (event.detail?.activeTab === 'folder') requestAnimationFrame(open);
                };
                window.addEventListener('bookmanager:active-tab-changed', change, { once: true });
                command('navigate', { tabId: 'folder' });
                setTimeout(() => window.removeEventListener('bookmanager:active-tab-changed', change), 1500);
            }
            return;
        }
        const toolPaths = {
            'cover-editor': examples['cover-editor'], 'text-cleaner': paths([2]), 'epub-editor': [],
            'filename-optimizer': [NAME_INBOX], 'comic-tag-cleanup': paths([4, 8, 13, 16]),
            'comic-tag-add': paths([4, 8, 13, 16]), 'epub-optimizer': paths([0, 1, 3, 7]),
        };
        if (Object.hasOwn(toolPaths, scene)) {
            const targets = toolPaths[scene];
            if (scene === 'epub-editor') document.querySelector('[data-tool-shortcut="epub-editor"]')?.click();
            else command('navigate', { tabId: 'tools', toolId: scene, paths: targets, source: 'folder' });
            return;
        }
        command('navigate', { tabId: scene });
        trigger();
    };
}
