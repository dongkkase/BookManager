export const APP_NAME = 'BookManager';
export const DISCORD_URL = 'https://discord.gg/DRVUbPewaV';
export const READIVE_URL = 'https://dongkkase.github.io/BookManager/readive/';
export const GITHUB_URL = 'https://github.com/dongkkase/BookManager';
export const SPONSOR_URL = 'https://buymeacoffee.com/dongkkase';
export const READIVE_APP_STORE_URL = 'https://apps.apple.com/app/apple-store/id6796676237?pt=822806&ct=bookmanager_app&mt=8';
export const READIVE_GOOGLE_PLAY_URL = 'https://play.google.com/store/apps/details?id=com.devmore.readive&referrer=utm_source%3Dbookmanager%26utm_medium%3Dreferral%26utm_campaign%3Dbookmanager_app';
export const ISSUE_URL = 'https://github.com/dongkkase/BookManager/issues';
export const MANUAL_URL = 'https://github.com/dongkkase/BookManager/wiki';
export const RELEASES_URL = 'https://github.com/dongkkase/BookManager/releases';
export const BOOKMANAGER_PATHS_MIME = 'application/x-bookmanager-paths';

export const TABS = Object.freeze([
    { id: 'folder', labelKey: 'tab_folders' },
    { id: 'organizer', labelKey: 'tab1' },
    { id: 'renamer', labelKey: 'tab2' },
    { id: 'metadata', labelKey: 'tab3' },
    { id: 'tools', labelKey: 'tools.tab' },
    { id: 'sharing', labelKey: 'tab_sharing' },
    { id: 'releases', labelKey: 'tab_releases' },
]);

const LEGACY_TAB_IDS = Object.freeze([
    'folder',
    'organizer',
    'renamer',
    'metadata',
    'sharing',
    'releases',
]);

const FILE_TOOLBAR_TABS = new Set(['organizer', 'renamer', 'metadata']);

export function isFileToolbarEnabled(tabId, isWorking = false, toolbarState = {}) {
    return !isWorking
        && !toolbarState.fileActionsBusy
        && (FILE_TOOLBAR_TABS.has(tabId) || toolbarState.fileActionsEnabled === true);
}

function hasDragType(dataTransfer, type) {
    const types = dataTransfer?.types;
    return Boolean(types && (types.contains?.(type) || Array.from(types).includes(type)));
}

export function isExternalFileDrag(dataTransfer) {
    return hasDragType(dataTransfer, 'Files') && !hasDragType(dataTransfer, BOOKMANAGER_PATHS_MIME);
}

export function isFilePathDrag(dataTransfer) {
    return hasDragType(dataTransfer, BOOKMANAGER_PATHS_MIME) || hasDragType(dataTransfer, 'Files');
}

// 폴더는 외부에서 가져온 파일만 열고, 서재 안에서 시작한 드래그는 작업 대상에서만 받는다.
function acceptsDropSource(tabId, dataTransfer) {
    return tabId !== 'folder' || !dataTransfer || isExternalFileDrag(dataTransfer);
}

export function canAcceptGlobalDrop(tabId, isWorking = false, dataTransfer) {
    return !isWorking && !['tools', 'sharing', 'releases'].includes(tabId) && acceptsDropSource(tabId, dataTransfer);
}

export function droppedPathsFromDataTransfer(dataTransfer, normalize = normalizeDroppedPaths) {
    const paths = Array.from(dataTransfer?.files || []).map(file => file?.path);
    try {
        const internalValue = dataTransfer?.getData?.(BOOKMANAGER_PATHS_MIME);
        if (internalValue) {
            const internalPaths = JSON.parse(internalValue);
            if (Array.isArray(internalPaths)) paths.push(...internalPaths);
        }
    } catch {
        // 잘못된 내부 드래그 데이터는 외부 파일 목록만 사용합니다.
    }
    return normalize(paths);
}

export function canAcceptTabDrop(tabId, isWorking = false, dataTransfer) {
    return !isWorking && ['folder', 'organizer', 'renamer', 'metadata', 'tools'].includes(tabId)
        && acceptsDropSource(tabId, dataTransfer);
}

export function preserveFilenamePaths(paths = []) {
    return normalizeDroppedPaths(paths, true);
}

export function normalizeDroppedPaths(paths = [], preserveUnicode = false) {
    const seen = new Set();
    const normalized = [];

    for (const filePath of paths) {
        const value = String(filePath || '').replace(/\0/g, '');
        if (!value) continue;
        const isWindowsPath = /^[a-zA-Z]:[\\/]/.test(value) || /^[\\/]{2}[^\\/]/.test(value);
        const normalizedPath = isWindowsPath
            ? (preserveUnicode ? value : value.normalize('NFC')).replace(/\//g, '\\')
            : value;
        const comparisonPath = preserveUnicode ? normalizedPath : normalizedPath.normalize('NFC');
        const comparisonKey = isWindowsPath
            ? comparisonPath.replace(/\\/g, '/').toLocaleLowerCase()
            : comparisonPath;
        if (seen.has(comparisonKey)) continue;
        seen.add(comparisonKey);
        normalized.push(normalizedPath);
    }

    return normalized;
}

export function resolveTabId(savedTab, fallbackIndex) {
    if (typeof savedTab === 'string' && TABS.some(tab => tab.id === savedTab)) return savedTab;
    const index = typeof savedTab === 'number' || (typeof savedTab === 'string' && savedTab.trim())
        ? Number(savedTab)
        : NaN;
    if (Number.isInteger(index) && LEGACY_TAB_IDS[index]) return LEGACY_TAB_IDS[index];
    if (fallbackIndex !== undefined) return resolveTabId(fallbackIndex);
    return TABS[0].id;
}

export function formatAppTitle(version) {
    return APP_NAME;
}
