import React from 'react';
import { createRoot } from 'react-dom/client';
import { ResultLogDialog } from '../../src/components/ResultLogDialog';
import { MultiRenameDialog } from '../../src/components/MultiRenameDialog';
import { FileDropHoverOverlay } from '../../src/components/FileDropHoverOverlay';
import { TabBar } from '../../src/components/TabBar';
import { BOOKMANAGER_PATHS_MIME, TABS, droppedPathsFromDataTransfer } from '../../src/appShell';
import { WorkspaceLock } from '../../src/components/WorkspaceLock';
import { translate } from '../../src/utils/i18n';
import { fill } from './rendererActions';
import '../../src/styles/global.css';
import '../../src/styles/App.css';
import '../../src/styles/AppAppearance.css';
import '../../src/styles/Workspace.css';

const t = (key, args) => translate(key, 'ko', args);
const $ = selector => document.querySelector(selector);
const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
const check = (condition, message) => { if (!condition) throw new Error(message); };

async function until(predicate, message) {
    const start = performance.now();
    while (!predicate()) {
        check(performance.now() - start < 4000, message);
        await frame();
    }
}

async function checkTabDrag(root) {
    const changes = [];
    const drops = [];
    const render = disabled => root.render(<TabBar t={t} tabs={TABS} activeTab="folder" disabled={disabled}
        onTabChange={id => changes.push(id)} onTabDrop={(id, data) => drops.push([id, droppedPathsFromDataTransfer(data)])} />);
    render(false);
    await until(() => $('[data-tab=organizer]'), 'navigation');
    const originalSetTimeout = window.setTimeout;
    const originalClearTimeout = window.clearTimeout;
    const dataTransfer = new DataTransfer();
    dataTransfer.setData(BOOKMANAGER_PATHS_MIME, JSON.stringify(['/서재/1.cbz', '/서재/1.cbz']));
    const drag = (id, name = 'dragover') => $('[data-tab=' + id + ']').dispatchEvent(new DragEvent(name, {
        bubbles: true, cancelable: true, dataTransfer,
    }));
    // Advance only the tab hover clock. The render loop and focus handlers still use browser time.
    const scheduled = new Map();
    let clock = 0;
    let nextId = -1;
    const advance = ms => {
        clock += ms;
        for (const [id, timer] of scheduled) {
            if (clock < timer.until) continue;
            scheduled.delete(id);
            timer.callback();
        }
    };
    window.setTimeout = (callback, ms, ...args) => {
        if (ms !== 350) return originalSetTimeout(callback, ms, ...args);
        const id = nextId--;
        scheduled.set(id, { callback, until: clock + ms });
        return id;
    };
    window.clearTimeout = id => { if (!scheduled.delete(id)) originalClearTimeout(id); };
    try {
        drag('folder');
        advance(350);
        drag('folder', 'drop');
        check(!changes.length && !drops.length && !scheduled.size, 'Dropping back on the folder tab must cancel the drag');
        drag('organizer');
        advance(349);
        drag('organizer', 'dragleave');
        advance(2);
        check(!changes.length && !scheduled.size, 'early exit');
        drag('organizer');
        advance(349);
        drag('metadata');
        advance(349);
        check(!changes.length, 'hover target change');
        drag('metadata');
        advance(1);
        drag('metadata');
        advance(350);
        check(changes.join() === 'metadata', 'hover activated more than once');
        drag('metadata', 'drop');
        check(drops.length === 1 && drops[0][0] === 'metadata' && drops[0][1].join() === '/서재/1.cbz', 'duplicate drop');
        drag('renamer');
        advance(349);
        render(true);
        await until(() => $('[data-tab=renamer]:disabled') && !scheduled.size, 'lock during hover');
        advance(350);
        drag('renamer', 'drop');
        check(changes.length === 1 && drops.length === 1, 'locked drag');
    } finally {
        window.setTimeout = originalSetTimeout;
        window.clearTimeout = originalClearTimeout;
    }
}

async function checkDropAndRename(root) {
    for (const mode of ['replace', 'append']) {
        root.render(<FileDropHoverOverlay dropMode={mode} t={t} />);
        await until(() => $('.app-file-drop-zone.is-' + mode + '.is-active'), 'active drop zone');
        const overlay = $('.app-file-drop-hover');
        const top = $('.app-file-drop-zone.is-replace').getBoundingClientRect();
        const bottom = $('.app-file-drop-zone.is-append').getBoundingClientRect();
        check(Math.abs(top.height / overlay.clientHeight - .3) < .001 && top.bottom === bottom.top, 'wrong drop boundary');
        check(getComputedStyle(overlay).pointerEvents === 'none' && overlay.querySelectorAll('.app-file-drop-target').length === 1,
            'drag overlay must pass through and label only the active target');
        check(overlay.querySelector('[role=status]').textContent.includes(t('drag_drop_' + mode)), 'wrong drop announcement');
    }
    const files = Array.from({ length: 360 }, (_, i) => ({ path: '/서재/별빛 ' + (i + 1) + '.cbz' }));
    let applied;
    const render = organizer => root.render(<MultiRenameDialog key={String(organizer)} files={files} organizer={organizer}
        t={t} undoShortcut="Ctrl+Z" exists={async () => false} onClose={() => root.render(null)}
        onExecute={async rows => { applied = rows; return { successCount: rows.length }; }} />);
    const ready = () => $('.multi-rename-results[aria-busy="false"] [data-preview-row]');
    render(false);
    await until(ready, 'folder preview');
    const preview = $('.multi-rename-preview');
    check($('.multi-rename-rules').getBoundingClientRect().right < preview.getBoundingClientRect().left, 'two-column rename');
    check(document.activeElement === $('.multi-rename-patterns input[data-initial-focus]'), 'new format focus');
    check($('.multi-rename-footer .is-primary').disabled && preview.querySelectorAll('[data-preview-row]').length < 50,
        'opening must not change names or mount all items');
    $('.multi-rename-presets button').click();
    await until(() => $('.rename-new-name-changed')?.textContent === '01_별빛 1.cbz', 'prefix preset');
    $('.multi-rename-presets button:nth-child(2)').click();
    await until(() => $('.rename-new-name-changed')?.textContent === '1 별빛.cbz', 'swap preset');
    const regex = '.multi-rename-options-primary label:nth-child(2) input';
    const oldPattern = '.multi-rename-patterns label:first-child input';
    const newPattern = '.multi-rename-patterns input[data-initial-focus]';
    $(regex).click();
    await until(() => ready() && $(oldPattern).value === '^(.*?) (.*?)$' && $(newPattern).value === '\\2 \\1'
        && $('.rename-new-name-changed')?.textContent === '1 별빛.cbz', 'swap regex');
    $(regex).click();
    await until(() => ready() && $(oldPattern).value === '%1 %2' && $(newPattern).value === '%2 %1', 'round trip');
    $(regex).click();
    await fill(oldPattern, '[');
    await until(() => $('.multi-rename-rules [role=alert]') && !ready() && $('.multi-rename-footer .is-primary').disabled, 'invalid regex');
    await fill(oldPattern, '^별빛 (\\d+)\\.(zip|cbz)$');
    await fill(newPattern, '빛 \\1권.\\2');
    await until(() => ready() && $('.rename-new-name-changed')?.textContent === '빛 1권.cbz', 'grouped extension');
    check(!$('.multi-rename-rules [role=alert]') && !applied, 'regex must only update the preview');
    $('.multi-rename-presets button:last-child').click();
    await until(() => ready() && $('.rename-status-unchanged'), 'reset preset');
    check($('.multi-rename-footer .is-primary').disabled && !applied, 'presets only update the plan');
    render(true);
    await until(() => ready() && !$('.multi-rename-presets'), 'archive preview');
    $('.multi-rename-options-sequence input').click();
    await until(() => $('.rename-new-name-changed')?.textContent === '001_별빛 1.cbz', 'existing sequence defaults');
    $('.multi-rename-preview').scrollTop = $('.multi-rename-preview').scrollHeight;
    await until(() => $('.multi-rename-preview').innerText.includes('360_별빛 360.cbz'), 'virtual preview last file');
    $('.multi-rename-footer .is-primary').click();
    await until(() => !$('.multi-rename-launch-dialog'), 'preview accepted');
    check(applied.length === files.length && applied.at(-1).newName === '360_별빛 360.cbz', 'full rename plan');
}

window.runWorkspaceTest = async length => {
    const root = createRoot($('#root'));
    const success = Array.from({ length }, (_, index) => '도서 ' + index + '.cbz');
    const result = { stats: { success, error: ['제외 사유\n오류 항목'], skip: ['마지막 항목'] } };
    const expected = ['[ERRORS]', '제외 사유', '오류 항목', '', '[SUCCESS]', ...success, '', '[SKIPPED]', '마지막 항목'].join('\n');
    const copies = [];
    let continued = 0;
    let cancelled = 0;
    Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async value => copies.push(value) } });
    const render = (data, paths) => root.render(<ResultLogDialog t={t} result={data} outputPaths={paths}
        continueLabelKey="btn_continue_tab2" onContinue={() => continued++} onClose={() => root.render(null)} />);
    const trigger = $('#trigger');
    trigger.focus();
    const opened = performance.now();
    render(result, ['도서 0.cbz']);
    await until(() => $('.result-log-overlay:modal') && $('.result-log-close') === document.activeElement, 'initial dialog focus');
    const shown = performance.now();
    const log = $('.virtual-log');
    check(log.clientHeight > 100 && log.scrollHeight > length * 20, 'result viewport height');
    const count = log.querySelectorAll('[role=listitem]').length;
    check(count > 0 && count < 65, 'empty or unbounded virtual list');
    check($('.result-log-badge').dataset.status === 'error' && $('.result-log-item small').textContent === '오류 항목',
        'error must retain its detail');
    check($('.result-log-summary').dataset.status === 'error', 'mixed results should flag errors');
    log.scrollTop = log.scrollHeight;
    await until(() => log.innerText.includes('마지막 항목'), 'last row');
    check(log.querySelector('[role=listitem]:last-child').getBoundingClientRect().bottom <= log.getBoundingClientRect().bottom + 1, 'last row clipped');
    const atEnd = performance.now();
    log.focus();
    log.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, code: 'KeyA', metaKey: true }));
    const transfer = new DataTransfer();
    log.dispatchEvent(new ClipboardEvent('copy', { clipboardData: transfer, bubbles: true, cancelable: true }));
    check(transfer.getData('text/plain') === expected, 'keyboard copy skipped offscreen rows');
    const copied = performance.now();
    $('.result-log-view').click();
    await until(() => $('.virtual-log[data-plain]')?.innerText.startsWith('[ERRORS]'), 'original log header');
    const plain = $('.virtual-log[data-plain]');
    plain.scrollTop = plain.scrollHeight;
    await until(() => plain.innerText.includes('마지막 항목'), 'last original line');
    $('.result-log-view').click();
    await until(() => $('.result-log-item'), 'return to list');
    log.focus();
    log.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, code: 'KeyF', ctrlKey: true }));
    const search = $('input[type=search]');
    check(document.activeElement === search, 'find shortcut');
    const input = value => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(search, value);
        search.dispatchEvent(new Event('input', { bubbles: true }));
    };
    input('원문없음');
    await until(() => $('.result-empty'), 'no results');
    input(String(length - 1) + '.CBZ');
    await until(() => $('.result-log-item b')?.textContent === success[length - 1], 'structured search offscreen');
    check($('.result-log-badge').dataset.status === 'success', 'matching status');
    const filtered = $('.virtual-log');
    filtered.focus();
    filtered.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, code: 'KeyA', ctrlKey: true }));
    filtered.dispatchEvent(new ClipboardEvent('copy', { clipboardData: transfer, bubbles: true, cancelable: true }));
    check(transfer.getData('text/plain') === '[SUCCESS]\n' + success[length - 1], 'keyboard copy must follow search');
    $('.result-log-view').click();
    await until(() => $('textarea')?.value === '[SUCCESS]\n' + success[length - 1], 'search offscreen');
    const matched = performance.now();
    $('.result-log-copy').click();
    check(copies.length === 1 && copies[0] === expected, 'copy entire unfiltered result');
    $('.result-log-continue').click();
    $('.result-log-continue').click();
    check(continued === 1, 'duplicate navigation');
    render({ ...result, cancelled: true }, ['도서 0.cbz']);
    await until(() => !$('.result-log-continue') && $('.result-log-summary[data-status="cancelled"]'), 'cancelled result may continue');
    render({ stats: {} }, []);
    await until(() => $('.result-empty') && $('.result-log-summary[data-status="empty"]'), 'empty result');
    check(!$('.result-log-continue'), 'empty result may continue');
    document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, isComposing: true }));
    await frame();
    check($('.result-log-overlay:modal'), 'IME dismissed dialog');
    document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    await until(() => document.activeElement === trigger, 'result focus restoration');
    const lock = (status, onCancel = () => cancelled++, tab = 'organizer') => root.render(<WorkspaceLock tab={tab} t={t} status={status}
        onCancel={onCancel}><span>작업 중</span></WorkspaceLock>);
    const checkStopLayout = () => {
        const track = $('.workspace-meter').getBoundingClientRect();
        const stop = $('.workspace-progress button').getBoundingClientRect();
        check(track.width > 0 && stop.top > track.bottom && Math.abs(track.left + track.width / 2
            - stop.left - stop.width / 2) < 1, 'Stop must be centered below the progress bar');
        return track.width;
    };
    lock({ phase: 'analyzing' });
    await until(() => $('.workspace-lock:modal'), 'native lock');
    check(!$('.workspace-lock button') && !$('.workspace-meter').hasAttribute('aria-valuenow'), 'indeterminate analysis');
    trigger.focus();
    check(document.activeElement !== trigger, 'background interaction');
    lock({ phase: 'analyzing', canCancel: true }, undefined, 'renamer');
    await until(() => $('.workspace-progress button'), 'cancellable analysis');
    const trackWidth = checkStopLayout();
    lock({ phase: 'executing', progress: 50, total: 20 });
    await until(() => $('.workspace-lock button') && $('.workspace-meter').getAttribute('aria-valuenow') === '50', 'execution');
    check(checkStopLayout() === trackWidth, 'Progress labels must not shrink the meter');
    $('.workspace-lock button').click();
    $('.workspace-lock button').click();
    await frame();
    check(cancelled === 1 && $('.workspace-lock button').disabled, 'single cancellation');
    let attempts = 0;
    lock({ phase: 'executing', requestId: 2, progress: 70 }, async () => {
        attempts += 1;
        if (attempts === 1) throw new Error('offline');
    });
    await until(() => !$('.workspace-lock button').disabled, 'new operation');
    $('.workspace-lock button').click();
    await until(() => $('.workspace-lock:modal [role=alert]') && !$('.workspace-lock button').disabled, 'stop retry');
    $('.workspace-lock button').click();
    await until(() => !$('.workspace-lock [role=alert]') && $('.workspace-lock button').disabled, 'stop accepted');
    check(attempts === 2 && $('.workspace-lock:modal'), 'stop failure must not unlock the app');
    root.render(null);
    await until(() => document.activeElement === trigger, 'lock focus restoration');
    await checkTabDrag(root);
    if (length === 10000) await checkDropAndRename(root);
    root.unmount();
    check(!$('.result-log-overlay') && !$('.virtual-log') && !$('#root').children.length, 'retained dialog');
    return {
        length, count, copied: expected.length, openMs: Math.round(shown - opened), endMs: Math.round(atEnd - shown),
        copyMs: Math.round(copied - atEnd), searchesMs: Math.round(matched - copied),
    };
};
