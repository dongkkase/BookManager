import React from 'react';
import { createRoot } from 'react-dom/client';
import { undo } from '@codemirror/commands';
import { EditorView } from '@codemirror/view';
import { translate } from '../../src/utils/i18n';
import { TEXT_CLEANER_RECENT_KEY } from '../../src/textCleanerRecentFiles';
import Tool from '../../src/tabs/TextCleanerTool';
import '../../src/styles/global.css';
import '../../src/styles/AppAppearance.css';
import '../../src/styles/ToolsTab.css';
import { check, click, fill, find, press, until, wait } from './rendererActions';

window.runTest = async () => {
    const root = createRoot(find('#root'));
    const text = '숲   속에 있었다.\n\n한참을 걸었다.\n\n두 번째 숲 속이다.';
    const loads = new Map();
    const saves = [];
    let confirmClose = false;
    let beforeLeave;
    let finishSave;
    const register = callback => { beforeLeave = callback; };
    window.confirm = () => confirmClose;
    window.electronAPI = {
        loadTextCleanerFile: path => new Promise(resolve => loads.set(path, resolve)),
        saveTextCleanerFile: data => new Promise(resolve => { saves.push(data); finishSave = resolve; }),
    };
    const open = (path, token, language = 'ko') => root.render(
        <Tool t={(key, values) => translate(key, language, values)}
            openRequest={{ path, token }} registerBeforeLeave={register} />
    );
    const resolve = (filePath, body) => loads.get(filePath)({
        ok: true, filePath, encoding: 'utf-8', byteLength: body.length, text: body, snapshot: { size: body.length },
    });
    const save = '.text-cleaner-toolbar .text-cleaner-primary';
    const first = '.text-cleaner-editor-pane:first-child ';
    const second = '.text-cleaner-editor-pane:last-child ';
    const dialog = '.text-cleaner-find-dialog ';
    const source = () => find(first + '.cm-scroller');
    const result = () => find(second + '.cm-scroller');
    open('/A.txt', 1);
    await until(() => loads.has('/A.txt'), 'open A');
    open('/B.txt', 2);
    await until(() => loads.has('/B.txt'), 'open B');
    resolve('/B.txt', text);
    await until(() => find(save + ':enabled'), 'worker');
    resolve('/A.txt', 'late');
    await wait();
    check(source().value === text && result().value === text.replace('   ', ' '), 'out-of-order open');
    const recent = localStorage.getItem(TEXT_CLEANER_RECENT_KEY);
    check(recent.includes('/B.txt') && !recent.includes('/A.txt') && !recent.includes('숲'), 'recent paths');
    const before = result().value;
    await fill(first + 'input[type=search]', '걸었다');
    find('.text-cleaner-show-find').focus();
    await click('.text-cleaner-show-find');
    await fill(dialog + 'input[type=search]', '숲');
    await fill(dialog + 'input[type=text]', '수풀');
    await until(() => find(dialog + 'mark')?.textContent === '숲', 'search');
    const query = find(dialog + 'input[type=search]');
    press(query, 'Enter', { isComposing: true });
    await wait();
    check(find(dialog + '.text-cleaner-search-count').textContent === '0/2', 'IME Enter');
    press(query, 'Enter', { shiftKey: true });
    await until(() => find(dialog + '.text-cleaner-search-count').textContent === '2/2', 'reverse');
    await click(dialog + '.text-cleaner-search-replace button:nth-last-child(2)');
    await until(() => result().value === before.replace('두 번째 숲', '두 번째 수풀'), 'second only');
    press(query, 'Escape');
    await until(() => !find('dialog[open]'), 'dismiss find dialog');
    check(document.activeElement === find('.text-cleaner-show-find'), 'focus return');
    check(find(first + 'input[type=search]').value === '걸었다' && find(second + 'input[type=search]').value === '숲',
        'independent searches');
    const view = EditorView.findFromDOM(result());
    check(undo(view) && result().value === before, 'single undo');
    await until(() => find(second + '.text-cleaner-search-count').textContent.endsWith('/2'), 'matches after undo');
    await click(second + '.text-cleaner-search-replace button:last-child');
    await until(() => result().value === before.replaceAll('숲', '수풀'), 'replace all');
    check(undo(view) && result().value === before && source().value === text, 'undo all');
    result().setSelectionRange(0, 1);
    await click('.text-cleaner-insert-toolbar button:nth-of-type(3)');
    check(result().value.length === before.length + 2 && undo(view) && result().value === before, 'paired wrap');
    view.contentDOM.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }));
    result().insertContent('끝글자');
    view.contentDOM.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true, data: '자' }));
    await wait(20);
    const entered = result().value;
    check(entered.includes('끝글자') && !beforeLeave(), 'discard cancelled');
    await click(save);
    check(saves.length === 1 && saves[0].text === entered && saves[0].backup && !beforeLeave(), 'flush before save');
    finishSave({ ok: false, error: 'save conflict' });
    await until(() => find(save + ':enabled') && find('[role=alert]'), 'save failure');
    open('/B.txt', 2, 'en');
    await wait(260);
    check(result().value === entered && !beforeLeave(), 'language change kept edits');
    const rule = '.text-cleaner-options input';
    const checked = find(rule).checked;
    await click(rule);
    check(checked === find(rule).checked && result().value === entered, 'reanalyze cancelled');
    await click('.text-cleaner-backup-option input');
    await click(save);
    check(!saves[1].backup && saves[1].text === entered, 'save without backup');
    finishSave({ ok: true, encoding: 'utf-8-bom', byteLength: 99, snapshot: { size: 99 } });
    await until(() => beforeLeave() && find(save).disabled, 'saved');
    open('/large.txt', 3);
    await until(() => loads.has('/large.txt'), 'open large');
    resolve('/large.txt', '   하루의     시작입니다.\n\n'.repeat(12000));
    await until(() => find(save + ':enabled'), 'large analysis', 10000);
    check(source().lineCount > 20000 && document.querySelectorAll('.cm-line').length < 500, 'virtual rendering');
    confirmClose = true;
    open('/missing.txt', 4);
    await until(() => loads.has('/missing.txt'), 'open missing');
    loads.get('/missing.txt')({ ok: false, error: 'missing' });
    await until(() => find('[role=alert]'), 'missing file');
    confirmClose = false;
    check(!source() && beforeLeave() && !localStorage.getItem(TEXT_CLEANER_RECENT_KEY).includes('/missing.txt'),
        'no phantom edit');
    root.unmount();
};
