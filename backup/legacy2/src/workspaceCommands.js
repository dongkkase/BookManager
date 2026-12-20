import { TABS, normalizeDroppedPaths } from './appShell.js';
import { isSupportedDroppedFilePath } from './dropPolicy.js';
import { CATALOG_TOOLS } from './fileTools.js';
import { hasPrimaryModifier, isShortcutKey, shouldHandleGlobalShortcut } from './interactionPolicy.js';

export const TAB_ICONS = {
    folder: 'Folders', organizer: 'FileArchive', renamer: 'FilePenLine', metadata: 'Tags',
    tools: 'Wrench', sharing: 'Server', releases: 'History',
};

export const JOB_TABS = ['organizer', 'renamer', 'metadata'];

export const SHELF_LINKS = [
    ['dashboard', 'reading_lists.dashboard', 'LayoutDashboard'],
    ['favorites', 'folder.sidebar.favorites', 'FolderHeart'],
    ['recent-reading', 'folder.sidebar.recent_reading', 'Clock3'],
    ['recent-added', 'reading_lists.recent_added', 'History'],
    ['recent-updated', 'reading_lists.recent_updated', 'RefreshCw'],
    ['wishlist', 'reading_lists.wishlist', 'Bookmark'],
    ['collections', 'reading_lists.collections', 'Layers'],
    ['authors', 'reading_lists.authors', 'Users'],
    ['annotations', 'reading_lists.annotations', 'TextQuote'],
];

const SETTINGS = [
    ['basic', 'general'], ['folder', 'folder'], ['processing', 'processing'], ['viewer', 'viewer'],
    ['api', 'api'], ['ttsApi', 'tts'], ['privacy', 'privacy'], ['licenses', 'licenses'],
];

export function workspaceCommands(t) {
    return [
        ...TABS.map(tab => ({
            type: 'tab', target: tab.id, icon: TAB_ICONS[tab.id], label: t(tab.labelKey), group: t('workspace.navigation'),
        })),
        ...SHELF_LINKS.map(([target, key, icon]) => ({
            type: 'shelf', target, icon, label: t(key), group: t('tab_folders'),
        })),
        ...CATALOG_TOOLS.map(tool => ({
            type: 'tool', target: tool.target.toolId, group: t('tools.tab'),
            icon: tool.id === 'epub-editor' ? 'NotebookPen' : 'Wrench',
            label: tool.id === 'epub-editor' ? t('workspace.epub') : t(tool.labelKey),
            keywords: t(tool.labelKey),
        })),
        ...SETTINGS.map(([target, name]) => ({
            type: 'setting', target, icon: 'Settings', label: t('settings.' + name + '.title'), group: t('settings_btn'),
        })),
        { type: 'help', target: 'keyboard', icon: 'Keyboard', label: t('workspace.keyboard'), group: t('workspace.help') },
        { type: 'help', target: 'manual', icon: 'BookOpen', label: t('btn_manual'), group: t('workspace.help') },
        { type: 'help', target: 'discord', icon: 'CircleHelp', label: t('btn_issue'), group: 'Discord' },
    ];
}

function normalized(text) {
    return String(text).normalize('NFKC').toLowerCase().replace(/\s+/g, '');
}

export function matchWorkspaceCommands(commands, text) {
    const query = normalized(text);
    if (!query) return commands;
    return commands.filter(({ label, keywords, group }) =>
        normalized([group, label, keywords].join(' ')).includes(query));
}

export function isMenuShortcut(event, platform, blocked) {
    return !blocked && shouldHandleGlobalShortcut(event)
        && !event.shiftKey && !event.altKey && hasPrimaryModifier(event, platform)
        && isShortcutKey(event, 'k')
        && !event.target?.closest?.('[role="textbox"], [contenteditable], .cm-editor, .epub-editor-tool, .ui-palette');
}

export function taskDropSnapshot(entries) {
    const archives = [];
    const metadata = [];
    const all = [];
    for (const entry of entries) {
        const path = entry?.full_path || entry?.path;
        if (!path || entry.collectionId) continue;
        all.push(path);
        if (entry.isDirectory || isSupportedDroppedFilePath(path)) archives.push(path);
        if (entry.isDirectory || isSupportedDroppedFilePath(path, { includeDocuments: true })) metadata.push(path);
    }
    const shared = normalizeDroppedPaths(archives);
    return {
        count: normalizeDroppedPaths(all).length,
        organizer: shared,
        renamer: shared,
        metadata: normalizeDroppedPaths(metadata),
    };
}
