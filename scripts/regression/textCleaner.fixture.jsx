import React from 'react';
import { createRoot } from 'react-dom/client';
import { undo } from '@codemirror/commands';
import { EditorView } from '@codemirror/view';
import { translate } from '../../src/utils/i18n';
import { TEXT_CLEANER_RECENT_KEY } from '../../src/textCleanerRecentFiles';
import { TooltipLayer } from '../../src/components/TooltipLayer';
import Tool from '../../src/tabs/TextCleanerTool';
import '../../src/styles/global.css';
import '../../src/styles/AppAppearance.css';
import '../../src/styles/ToolsTab.css';
import { check, click, fill, find, press, until, wait } from './rendererActions';

function checkFocusSpace(control, body) {
    const field = control.getBoundingClientRect();
    const bounds = body.getBoundingClientRect();
    check(field.left >= bounds.left + 4 && field.right <= bounds.left + body.clientWidth - 4
        && field.top >= bounds.top + 4 && field.bottom <= bounds.top + body.clientHeight - 4,
        'focus outline clipped at ' + control.className);
}

async function checkSearchHints(scope, includeReplace) {
    const names = ['match_case', 'whole_word', 'use_regex'];
    if (includeReplace) names.push('preserve_case');
    const buttons = document.querySelectorAll(scope + '.text-cleaner-search-toggle');
    check(buttons.length === names.length, 'search options in ' + scope);
    for (const [index, button] of buttons.entries()) {
        const key = 'tools.text_cleaner.' + names[index];
        const pressed = button.getAttribute('aria-pressed');
        button.dispatchEvent(new PointerEvent('pointerover', { bubbles: true, pointerType: 'mouse' }));
        const tip = await until(() => find('[role=tooltip]'), key);
        check(tip.textContent === translate(key + '_hint', 'ko') && !button.title
            && tip.id === button.getAttribute('aria-describedby') && tip.closest('dialog') === button.closest('dialog'),
            'search tip content and container for ' + key);
        button.dispatchEvent(new PointerEvent('pointerout', { bubbles: true, pointerType: 'mouse' }));
        await until(() => !find('[role=tooltip]') && !button.hasAttribute('aria-describedby'), 'dismiss ' + key);
        check(button.getAttribute('aria-pressed') === pressed, 'hover changed ' + key);
    }
}

async function checkCharacterDialog(index) {
    const trigger = `.text-cleaner-insert-toolbar button:nth-of-type(${index})`;
    const filter = '.text-cleaner-character-filters ';
    const grid = '.text-cleaner-character-grid';
    find(trigger).focus();
    await click(trigger);
    const first = await until(() => find(grid + ' button'), 'character grid');
    const body = find('.text-cleaner-insert-dialog .ee-dialog-body');
    const input = find(filter + 'input');
    const select = find(filter + 'select');
    check(document.activeElement === input, 'initial character search focus');
    checkFocusSpace(input, body);
    select.focus();
    checkFocusSpace(select, body);
    const height = find(grid).clientHeight;
    check(find(grid).scrollWidth === find(grid).clientWidth, 'character grid scrolls only vertically');
    first.focus();
    press(first, 'End');
    check(document.activeElement === find(grid + ' button:last-child'), 'last character');
    press(document.activeElement, 'Home');
    check(document.activeElement === first, 'first character');
    await fill(filter + 'input', 'no-matching-character-123456789');
    check(!find(grid + ' button') && find(grid + ' [role=status]') && find(grid).clientHeight === height, 'empty character grid');
    await click('.text-cleaner-insert-dialog footer button');
    check(!find('dialog[open]') && document.activeElement === find(trigger), 'character dialog focus return');
}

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
        <>
            <Tool t={(key, values) => translate(key, language, values)}
                openRequest={{ path, token }} registerBeforeLeave={register} />
            <TooltipLayer />
        </>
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
    await checkCharacterDialog(1);
    await checkCharacterDialog(2);
    await checkSearchHints(first, false);
    await checkSearchHints(second, true);
    await click(first + '.is-regex');
    await fill(first + 'input[type=search]', '숲\\s+속');
    await until(() => find(first + '.text-cleaner-search-count').textContent === '0/2', 'original regex');
    await click(first + '.is-regex');
    await fill(first + 'input[type=search]', '걸었다');
    find('.text-cleaner-show-find').focus();
    await click('.text-cleaner-show-find');
    await fill(dialog + 'input[type=search]', '숲');
    await fill(dialog + 'input[type=text]', '수풀');
    await until(() => find(dialog + 'mark')?.textContent === '숲', 'search');
    await checkSearchHints(dialog, true);
    check(find(dialog + 'strong').textContent.includes('2건'), 'search result count');
    for (const row of document.querySelectorAll(dialog + '.text-cleaner-search')) {
        checkFocusSpace(row, find(dialog + '.text-cleaner-find-body'));
    }
    const query = find(dialog + 'input[type=search]');
    const toggle = dialog + 'button[aria-expanded]';
    await click(toggle);
    check(!find(dialog + 'input[type=text]') && !find(dialog + 'footer .is-primary'), 'collapsed replacement actions');
    await click(toggle);
    check(find(dialog + 'input[type=text]').value === '수풀', 'replacement kept');
    press(query, 'Enter', { isComposing: true });
    await wait();
    check(find(dialog + '.text-cleaner-search-count').textContent === '0/2', 'IME Enter');
    press(query, 'Enter', { shiftKey: true });
    await until(() => find(dialog + '.text-cleaner-search-count').textContent === '2/2', 'reverse');
    await click(dialog + '.text-cleaner-find-heading button');
    check(find(dialog + '.text-cleaner-search-count').textContent === '1/2' && document.activeElement === query, 'find and refocus');
    press(query, 'Enter');
    await until(() => find(dialog + '.text-cleaner-search-count').textContent === '2/2', 'next match');
    await click(dialog + 'footer button:nth-child(2)');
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
    await click('.text-cleaner-show-find');
    await until(() => find(dialog + 'footer .is-primary:enabled'), 'dialog replacement available');
    await click(dialog + 'footer .is-primary');
    await until(() => result().value === before.replaceAll('숲', '수풀'), 'replace all from dialog');
    await until(() => find(dialog + 'section p') && find(dialog + 'footer .is-primary:disabled'), 'no more matches');
    const searchTop = find(dialog + 'input[type=search]').getBoundingClientRect().top;
    await click(dialog + '.is-regex');
    await fill(dialog + 'input[type=search]', '(');
    const error = await until(() => find(dialog + '[role=alert]'), 'invalid expression');
    const invalid = find(dialog + 'input[aria-invalid=true]');
    check(invalid.getAttribute('aria-describedby') === error.id && invalid.getBoundingClientRect().top === searchTop
        && find(dialog + 'footer .is-primary').disabled, 'search error stays beside label');
    await click(dialog + 'footer button:first-child');
    check(undo(view) && result().value === before, 'undo dialog replace all');
    await fill(second + 'input[type=search]', '(?<where>숲)\\s+(속)');
    await fill(second + 'input[type=text]', '$2\\n$<where>');
    await until(() => find(second + '.text-cleaner-search-count').textContent.endsWith('/2'), 'result regex');
    await click('.text-cleaner-show-find');
    await until(() => find(dialog + 'footer .is-primary:enabled'), 'regex dialog');
    await click(dialog + 'footer .is-primary');
    await until(() => result().value === before.replaceAll('숲 속', '속\n숲'), 'regex named groups and line breaks');
    await click(dialog + 'footer button:first-child');
    check(undo(view) && result().value === before && source().value === text, 'undo regex without touching source');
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
