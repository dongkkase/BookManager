import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { createServer } from 'vite';

test('metadata search settings filter results, persist tag toggles, and isolate modal input', async t => {
    if (process.env.BOOKMANAGER_RENDERER_TESTS !== '1') {
        t.skip('Set BOOKMANAGER_RENDERER_TESTS=1 to run the isolated Electron renderer.');
        return;
    }
    const projectRoot = fileURLToPath(new URL('..', import.meta.url));
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'metadata-settings-render-')));
    let server;
    try {
        await fs.writeFile(path.join(directory, 'fixture.jsx'), `
import React from 'react';
import { createRoot } from 'react-dom/client';
import { SelectMenuLayer } from ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/components/SelectMenuLayer.jsx')}`)};
import { MetadataTab, MetadataSearchDialog } from ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/tabs/MetadataTab.jsx')}`)};
import { TooltipLayer } from ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/components/TooltipLayer.jsx')}`)};
import { normalizeMetadataSearchSettings } from ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/metadataSearchSettings.js')}`)};
import { fontVarsForConfig } from ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/fontPolicy.js')}`)};
import { translate } from ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/utils/i18n.js')}`)};
import ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/styles/global.css')}`)};
import ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/styles/FolderTab.css')}`)};
const check = (condition, message) => { if (!condition) throw new Error(message); };
const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
async function until(predicate, message) {
    const deadline = performance.now() + 5000;
    while (performance.now() < deadline) { if (predicate()) return; await frame(); }
    throw new Error(message);
}
const title = '추방당한 전생 중기사는 게임 지식으로 무쌍한다';
const longSummary = '다음 책을 선택하기 전에 줄거리를 아래로 스크롤합니다. '.repeat(50);
const results = [
    { id: 1, title, author: '서지윤', rating: '9.6', ridiDetailResolved: true, metadata: {
        Title: title, Tags: '로맨스, 광고', Genre: '판타지', Publisher: '새벽문고', PubDate: '2026-04-18',
        Count: '7', AgeRating: '전체 이용가', ISBN: '9788901023456', LanguageISO: 'ko', Summary: longSummary,
        Web: 'https://example.invalid/source',
    } },
    { id: 2, title: '[특별 세트]' + title + '(총 14권)', metadata: { Tags: '로맨스, 광고' }, ridiDetailResolved: true },
    { id: 3, title: '전생에 마술사단장이던 나, 당신을 사랑할 일 없다고 말한 남편이', metadata: { Tags: '연재, 로맨스', Summary: longSummary }, ridiDetailResolved: true },
];
const coverSizes = [[48, 106], [80, 80], [110, 62]];
const covers = new Map(results.map(({ id }, index) => {
    const [width, height] = coverSizes[index];
    return ['https://example.invalid/' + id, 'data:image/svg+xml,' +
        encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="' + width + '" height="' + height
            + '"><rect width="100%" height="100%" fill="#00000' + id + '" /></svg>')];
}));
function checkCover(image, index, verticalAlign = 'center') {
    const [width, height] = coverSizes[index];
    const box = image.getBoundingClientRect();
    const slot = image.closest('.meta-cover-slot').getBoundingClientRect();
    const scale = Math.min(slot.width / width, slot.height / height);
    check(Math.abs(box.width - width * scale) <= 1 && Math.abs(box.height - height * scale) <= 1,
        image.className + ' does not fit the full cover without bars or cropping');
    const top = slot.top + (verticalAlign === 'top' ? 0 : (slot.height - box.height) / 2);
    check(Math.abs(box.top - top) <= 1 && Math.abs(box.left - slot.left - (slot.width - box.width) / 2) <= 1,
        image.className + ' should be horizontally centered and vertically aligned to ' + verticalAlign);
}
results.forEach((result, index) => { result.coverUrl = [...covers.keys()][index]; });
let requests = 0;
let settings = normalizeMetadataSearchSettings();
let type = 'comic';
let language = 'ko';
let failSave = false;
let saves = 0;
let searches = 0;
let clears = 0;
let selections = 0;
let closes = 0;
let state = { results, requestId: 1, apiSource: '리디북스', query: title, page: 1, hasNext: true };
const apiSources = [{ value: '리디북스', labelKey: 'api_ridi' }];
const opened = [];
window.electronAPI = {
    openExternal: url => opened.push(url),
    clearApiCache: async () => { clears++; return { success: true }; },
    fetchImageDataUrl: async url => { requests++; await frame(); return covers.get(url); },
};
document.documentElement.dataset.motion = 'reduced';
const root = createRoot(document.getElementById('root'));
function render() {
    root.render(<><SelectMenuLayer /><MetadataSearchDialog state={state} apiSources={apiSources} searchSettings={settings}
        sourceFilePath="/A/01.cbz"
        searchSettingType={type} minWidth={720} minHeight={560} t={(key, values) => translate(key, language, values)}
        onClose={() => { closes++; }} onSelect={() => { selections++; }}
        onUseCover={() => { selections++; }}
        onSearch={() => { searches++; state = { ...state, requestId: state.requestId + 1 }; render(); }}
        onSaveSearchSettings={async next => {
            if (failSave) { failSave = false; throw new Error('disk full'); }
            saves++; settings = normalizeMetadataSearchSettings(next); render();
        }} /><TooltipLayer /></>);
}
const modal = () => document.querySelector('dialog[open]');
const list = () => [...document.querySelectorAll('.meta-api-result')];
const chip = text => [...document.querySelectorAll('.meta-api-preview-tags button')].find(node => node.textContent === text);
const input = field => modal().querySelector('[data-search-setting="' + field + '"] input');
async function openSettings() {
    document.querySelector('.meta-api-settings-btn').click();
    await until(modal, 'Settings did not open');
    const bounds = modal().getBoundingClientRect();
    check(Math.abs(bounds.left + bounds.width / 2 - innerWidth / 2) < 2, 'Settings dialog is not centered');
}
async function enter(field, text) {
    const node = input(field);
    node.focus();
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(node, text);
    node.dispatchEvent(new Event('input', { bubbles: true }));
    await frame();
    node.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', bubbles: true }));
    await frame();
}
async function chooseType(next) {
    const node = modal().querySelector('select');
    node.value = next;
    node.dispatchEvent(new Event('change', { bubbles: true }));
    await frame();
}
async function apply() {
    modal().querySelector('footer .primary').click();
    await frame();
}
window.metadataSettingsTests = (async () => {
    const q = selector => document.querySelector(selector);
    const series = (nr, group = 'A', ext = 'cbz') => {
        const name = group + ' ' + nr + '권.' + ext;
        const filepath = '/' + group + '/' + name;
        const metadata = { Title: name, Series: group, Volume: nr, Count: 0 };
        return { id: filepath, filepath, name, group, checked: nr === 1, metadata, originalMetadata: { ...metadata },
            bookType: ext === 'epub' ? 'book' : 'comic' };
    };
    const rows = [series(1), series(2), series(3, 'A', 'epub'), ...Array.from({ length: 1200 }, (_, i) => series(i + 1, 'B'))];
    rows[0].coverDataUrl = covers.get(results[2].coverUrl);
    const writes = [];
    Object.assign(window.electronAPI, {
        analyzeMetadata: async () => ({ items: rows }),
        saveMetadata: async items => {
            writes.push(items);
            return { stats: { successPaths: [items[0].filepath], success: [items[0].name], error: items.slice(1).map(f => f.name), skip: [] } };
        },
    });
    root.render(<div style={{ height: '95vh' }}><MetadataTab config={{}} saveConfig={async () => {}}
        t={(key, values) => translate(key, 'ko', values)} showToast={() => {}} /><TooltipLayer /></div>);
    await until(() => q('.meta-empty-drop'), 'Metadata tab missing');
    await frame();
    window.dispatchEvent(new CustomEvent('bookmanager:action', { detail: { activeTab: 'metadata', action: 'load-paths', paths: ['/A'] } }));
    const row = n => document.querySelectorAll('.meta-tree-file')[n];
    const field = (id, selector = '.meta-col-my input') => q('[data-meta-field="' + id + '"] ' + selector);
    await until(() => row(1) && field('Count'), 'Metadata queue did not load');
    // Measure layout independently of the dialog's entrance transform.
    const height = selector => q(selector).offsetHeight;
    check(height('.meta-search-field select') === 32 && height('.meta-search-field:nth-child(2)') === 34
        && height('.meta-search-btn') === 34, 'Metadata query controls differ from the design');
    check(height('.meta-top-action-buttons button') === 34 && height('.meta-btn-save') === 34
        && height('.meta-form-row .meta-input') === 36 && height('.meta-copy-btn') === 26, 'Editor controls differ from the design');
    const actionsWithHelp = document.querySelectorAll('.meta-top-action-buttons button, .meta-bottom-left button');
    const tips = ['reset_series', 'load_latest', 'copy_orig', 'apply_all', 'apply_series',
        'auto_match', 'auto_title', 'auto_vol', 'auto_chap', 'auto_pages'];
    check(actionsWithHelp.length === tips.length, 'Metadata action missing');
    for (const [index, button] of actionsWithHelp.entries()) {
        const key = 't3_tt_' + tips[index];
        const explanation = translate(key, 'ko');
        const target = button.querySelector('kbd, svg') || button;
        target.dispatchEvent(new PointerEvent('pointerover', { bubbles: true, pointerType: 'mouse' }));
        await until(() => q('[role=tooltip]')?.id === button.getAttribute('aria-describedby'), 'Missing tooltip for ' + key);
        const tip = q('[role=tooltip]');
        check(!button.title && explanation !== key && tip.textContent.startsWith(explanation), 'Wrong explanation for ' + key);
        if (index === 0 || index >= 4) {
            check(tip.textContent.includes(translate('workspace.metaSeriesHint', 'ko')), 'Missing series scope for ' + key);
        }
        target.dispatchEvent(new PointerEvent('pointerout', { bubbles: true, pointerType: 'mouse' }));
        await until(() => !q('[role=tooltip]') && !button.hasAttribute('aria-describedby'), 'Tooltip stuck on ' + key);
    }
    check(!writes.length && !searches && !modal(), 'Hover triggered a metadata action');
    row(2).click();
    await until(() => row(2).classList.contains('selected'), 'EPUB was not focused');
    const seriesNumber = q('.meta-bottom-left button:last-child');
    check(seriesNumber.textContent === translate('t3_auto_series_number', 'ko')
        && seriesNumber.dataset.tooltip.startsWith(translate('t3_tt_auto_series_number', 'ko')),
        'Series numbering retained the comic volume tooltip');
    row(0).click();
    await until(() => row(0).classList.contains('selected') && field('Count'), 'Comic was not restored');
    for (const [id, heading, note] of [['SeriesGroup', '시리즈 그룹', '(세계관 묶기 등)'], ['GTIN', '상품 식별번호', '(GTIN / ISBN)']]) {
        const label = field(id, '.meta-col-label');
        const style = getComputedStyle(label);
        check(label.innerText === heading + '\\n' + note && style.textAlign === 'right'
            && Math.abs(label.offsetHeight - 2 * parseFloat(style.lineHeight)) <= 1, id + ' must have two right-aligned lines');
    }
    for (const stepper of document.querySelectorAll('.meta-form-row .meta-stepper')) {
        const box = stepper.parentElement.querySelector('input').getBoundingClientRect();
        const [minus, plus] = [...stepper.children].map(button => button.getBoundingClientRect());
        check(minus.left > box.left + box.width / 2 && minus.right <= plus.left && plus.right <= box.right,
            'Both stepper buttons must fit on the right side of the field');
    }
    check(getComputedStyle(q('.meta-section-tabs button.active')).backgroundImage === 'none', 'Tab still has a gradient');
    check(document.querySelectorAll('.meta-tree-file').length < 50, 'Large tree mounted all files');
    check(field('Count').value === '0', 'Numeric zero lost');
    field('Count', '.meta-copy-btn:last-child').click();
    await frame();
    check(field('Count', '.meta-col-res input').value === '0', 'Copy to batch lost zero');
    field('Count', '.meta-col-res .meta-stepper button:last-child').click();
    await frame();
    field('Count', '.meta-col-res .meta-stepper button:first-child').click();
    await frame();
    check(field('Count', '.meta-col-res input').value === '0', 'Batch decrement did not restore zero');
    field('Count', '.meta-col-res .meta-stepper button:last-child').click();
    await frame();
    field('Count', '.meta-copy-btn:first-child').click();
    await frame();
    check(field('Count').value === '1', 'Copy to original failed');
    row(1).querySelector('input').click();
    await frame();
    check(row(0).classList.contains('selected'), 'Checking a file moved the editor');
    row(1).querySelector('input').click();
    await frame();
    const tree = q('.meta-tree-container');
    const move = key => tree.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }));
    const queuePosition = () => [tree.getBoundingClientRect().top, tree.clientHeight,
        tree.scrollTop, height('.meta-preview-img-box')].join('|');
    const initialPosition = queuePosition();
    await until(() => q('img.meta-cover-image')?.naturalWidth, 'Queue cover missing');
    checkCover(q('img.meta-cover-image'), 2);
    move('ArrowUp');
    await until(() => q('.meta-tree-dir.selected'), 'Folder was not focused');
    check(q('.meta-preview-img-box [data-artwork="folder"]') && queuePosition() === initialPosition,
        'Folder focus removed the preview or shifted the queue');
    const summary = q('.meta-summary');
    check(summary.querySelector('strong').textContent === 'A' && summary.textContent.includes('3개 파일')
        && summary.textContent.includes('1개 체크'), 'Folder preview does not describe the focused group');
    move('ArrowLeft');
    await until(() => q('.meta-tree-dir.selected [aria-expanded="false"]'), 'Folder did not collapse');
    check(queuePosition() === initialPosition, 'Collapsing the folder shifted the queue');
    move('ArrowRight');
    await until(() => q('.meta-tree-dir.selected [aria-expanded="true"]'), 'Folder did not expand');
    move('ArrowDown');
    await until(() => row(0).classList.contains('selected') && field('Count'), 'File was not focused again');
    check(queuePosition() === initialPosition && summary.querySelector('strong').textContent === rows[0].name,
        'File focus shifted the queue or did not restore the file preview');
    check(field('Count').value === '1' && field('Count', '.meta-col-res input').value === '1', 'Preview change lost a draft');
    row(3).click();
    await until(() => row(3).classList.contains('selected'), 'First file in the large group was not focused');
    const beforeLargeGroup = queuePosition();
    move('ArrowUp');
    await until(() => q('.meta-tree-dir.selected'), 'Large group was not focused');
    check(queuePosition() === beforeLargeGroup, 'Focusing a visible folder scrolled its entire subtree into view');
    row(0).click();
    await until(() => row(0).classList.contains('selected'), 'First file did not regain focus');
    q('.meta-settings-trigger').click();
    await until(modal, 'Editor did not open search settings');
    const key = (key, modifiers = {}) => window.dispatchEvent(new KeyboardEvent('keydown', {
        key, code: 'Key' + key.toUpperCase(), bubbles: true, cancelable: true, ...modifiers,
    }));
    key('s', { [navigator.platform.startsWith('Mac') ? 'metaKey' : 'ctrlKey']: true });
    key('c');
    await frame();
    check(!writes.length && !row(1).querySelector('.meta-file-state i'), 'Settings allowed a background command');
    modal().querySelector('.meta-settings-cancel').click();
    await until(() => !modal(), 'Editor modal did not close');
    key('c');
    await until(() => row(1).querySelector('.meta-file-state i'), 'C skipped an unchecked comic');
    check(!row(2).querySelector('.meta-file-state i') && !row(3).querySelector('.meta-file-state i'), 'C crossed type or group');
    check(!writes.length, 'Applying a series must not write');
    row(1).click();
    await frame();
    check(field('Count').value === '1' && field('Count', '.meta-col-res input').value === '', 'File-specific drafts crossed');
    const save = async all => {
        key('s', { [navigator.platform.startsWith('Mac') ? 'metaKey' : 'ctrlKey']: true, shiftKey: all });
        await until(() => q('.result-log-close'), 'Save result not displayed');
        q('.result-log-close').click();
        await until(() => !q('.result-log-close'), 'Result did not close');
    };
    await save(false);
    check(writes[0].length === 1 && writes[0][0].id === rows[1].id && writes[0][0].checked, 'Active save wrote wrong file');
    check(!row(1).querySelector('.meta-file-state i'), 'Successful save still marked dirty');
    row(3).click(); await frame();
    field('Count', '.meta-col-my .meta-stepper button:last-child').click(); await frame();
    await save(true);
    check(writes[1].map(item => item.id).join('|') === [rows[0].id, rows[3].id].join('|'), 'Save all ignored checks');
    check(row(3).querySelector('.meta-file-state i') && !row(0).querySelector('.meta-file-state i'), 'Partial save discarded work');
    tree.scrollTop = tree.scrollHeight;
    await until(() => q('[aria-posinset="1200"]'), 'End of queue not reachable');
    q('[aria-posinset="1200"]').click();
    await frame();
    tree.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true }));
    await until(() => q('[aria-posinset="1199"].selected'), 'Arrow at end of queue failed');
    const header = q('.meta-tree-toggle-all');
    const setAll = targetChecked => window.dispatchEvent(new CustomEvent('bookmanager:action', {
        detail: { activeTab: 'metadata', action: 'toggle-all', targetChecked },
    }));
    check(header.getAttribute('aria-pressed') === 'mixed', 'Expected a partial queue');
    setAll(true);
    await frame();
    check(header.getAttribute('aria-pressed') === 'true', 'Check all missed offscreen files');
    q('.meta-tree-file.selected input').click();
    setAll(false);
    await frame();
    check(header.getAttribute('aria-pressed') === 'false' && q('.meta-bottom-right .meta-btn-save:last-child').disabled,
        'Uncheck all reversed after an individual check changed');
    setAll(false);
    await frame();
    check(header.getAttribute('aria-pressed') === 'false', 'Repeated uncheck unexpectedly rechecked the queue');
    header.click();
    await frame();
    check(header.getAttribute('aria-pressed') === 'true', 'Queue header no longer checks all');
    setAll();
    await frame();
    check(header.getAttribute('aria-pressed') === 'false' && writes.length === 2,
        'Legacy toggle did not clear the queue or unexpectedly saved files');
    const formats = ['epub', 'txt', 'm4b', 'mp3'];
    const samples = [...covers.values()];
    const formatRows = formats.map((ext, index) => ({
        ...series(index + 1, 'Formats', ext),
        bookType: index < 2 ? 'book' : 'audio',
        coverDataUrl: samples[index],
    }));
    const longName = '긴 내부 이미지 이름'.repeat(30) + '.jpg';
    let exportedImage;
    Object.assign(window.electronAPI, {
        analyzeMetadata: async () => ({ items: formatRows }),
        exportMetadataCover: async ({ coverDataUrl }) => {
            exportedImage = coverDataUrl;
            return { cancelled: true };
        },
        listMetadataEpubImages: async () => ({ images: [{ name: 'Images/2.jpg', label: longName }] }),
        loadMetadataEpubImage: async () => samples[1],
        loadMetadataCover: async path => formatRows.find(item => item.filepath === path)?.coverDataUrl,
        selectFile: async () => '/' + longName,
        loadMetadataImageFile: async () => samples[0],
    });
    root.render(<div style={{ height: '95vh' }}><SelectMenuLayer /><TooltipLayer /><MetadataTab key="formats" config={{}} saveConfig={async () => {}}
        t={(key, values) => translate(key, 'ko', values)} showToast={() => {}} /></div>);
    await until(() => q('.meta-empty-drop'), 'Format fixture missing');
    await frame();
    window.dispatchEvent(new CustomEvent('bookmanager:action', { detail: { activeTab: 'metadata', action: 'load-paths', paths: ['/Formats'] } }));
    await until(() => row(3) && q('.meta-epub-cover-select:enabled'), 'Format queue did not load');
    const thumb = '.meta-epub-cover-thumb-box';
    async function checkEditorCover(index) {
        await until(() => index == null ? q(thumb + ' svg') : q(thumb + ' img')?.naturalWidth === coverSizes[index][0],
            'Missing editor thumbnail for ' + index);
        await frame();
        if (index != null) checkCover(q(thumb + ' img'), index);
        const scroll = q('.meta-form-scroll');
        const slot = q(thumb).getBoundingClientRect();
        const titleInput = field('Title');
        check(slot.width > 0 && slot.height > 0 && slot.height <= 108 && slot.bottom < titleInput.getBoundingClientRect().top,
            'Thumbnail displaced the title field');
        check(scroll.scrollWidth <= scroll.clientWidth + 1 && titleInput.offsetHeight === 36, 'Metadata fields overflowed');
        const buttons = [...document.querySelectorAll('.meta-epub-cover-buttons button')];
        check(buttons.length >= 2 && buttons.every(button => button.offsetHeight === 34 && button.scrollWidth <= button.clientWidth + 1),
            'Cover buttons were clipped or misaligned');
        return buttons;
    }
    const epubButtons = await checkEditorCover(0);
    const entrySelect = q('.meta-epub-cover-select');
    check(entrySelect.offsetHeight === epubButtons[0].offsetHeight, 'EPUB select and buttons are misaligned');
    entrySelect.click();
    await until(() => q('.select-popup:popover-open'), 'EPUB image menu missing');
    check(q('.select-popup').offsetWidth <= 520, 'A single filename expanded the image menu across the window');
    q('.select-popup [role=option]:last-child').click();
    await checkEditorCover(1);
    check(q('.meta-epub-cover-status').title === longName, 'Full internal filename was lost');
    epubButtons[1].click();
    await checkEditorCover(0);
    row(1).click();
    const txtButtons = await checkEditorCover(1);
    txtButtons[1].click();
    await checkEditorCover(null);
    txtButtons[2].click();
    await checkEditorCover(1);
    row(2).click();
    const audioButtons = await checkEditorCover(2);
    async function checkAudioTip(button, label, explanation) {
        check(button.textContent === label && !button.title, 'Unexpected audiobook action label or native tooltip');
        const bounds = button.getBoundingClientRect();
        const target = document.elementFromPoint(bounds.left + bounds.width / 2, bounds.top + bounds.height / 2);
        check(button.contains(target), label + ' cannot receive hover');
        target.dispatchEvent(new PointerEvent('pointerover', { bubbles: true, pointerType: 'mouse' }));
        await until(() => q('[role=tooltip]')?.id === button.getAttribute('aria-describedby'), label + ' tooltip missing');
        check(q('[role=tooltip]').textContent.includes(explanation), label + ' explanation is unclear');
        target.dispatchEvent(new PointerEvent('pointerout', { bubbles: true, pointerType: 'mouse' }));
        await until(() => !q('[role=tooltip]'), label + ' tooltip stuck');
    }
    await checkAudioTip(audioButtons[0], '이미지 내보내기', '별도 이미지 파일');
    await checkAudioTip(audioButtons[1], '이미지 찾기', '오른쪽 아래 ‘저장’');
    check(!exportedImage && q('.meta-bottom-right button').textContent.startsWith('저장'), 'Hover triggered an export or changed Save');
    audioButtons[0].click();
    check(exportedImage === samples[2], 'Export did not use the displayed cover');
    audioButtons[1].click();
    await checkEditorCover(0);
    audioButtons[2].click();
    await checkEditorCover(2);
    row(3).click();
    const emptyButtons = await checkEditorCover(null);
    check(emptyButtons[0].disabled && !emptyButtons[1].disabled && emptyButtons[2].disabled, 'Incorrect actions for audio without a cover');
    await checkAudioTip(emptyButtons[0], '이미지 내보내기', '표지가 없어');
    check(writes.length === 2, 'Cover preview unexpectedly wrote metadata');

    render();
    await until(() => list().length === 3, 'Initial results missing');
    const checkControl = (selector, expected) => {
        const controls = document.querySelectorAll(selector);
        check(controls.length, 'Missing control: ' + selector);
        const label = getComputedStyle(q('.meta-run-search'));
        const center = node => {
            const rect = node.getBoundingClientRect();
            return rect.top + rect.height / 2;
        };
        for (const control of controls) {
            const style = getComputedStyle(control);
            check(control.offsetHeight === expected && style.paddingTop === style.paddingBottom,
                selector + ' has uneven padding or wrong height: ' + control.offsetHeight);
            check(style.alignItems === 'center' && style.fontSize === label.fontSize && style.lineHeight === label.lineHeight,
                selector + ' does not use the search button label metrics');
            for (const child of control.querySelectorAll('svg, kbd')) {
                check(Math.abs(center(child) - center(control)) < 0.6, selector + ' icon or shortcut is off center');
            }
        }
    };
    check(height('.meta-api-source select') === 32 && height('.meta-ai-title-input') === 34, 'Search input heights changed');
    const actions = ['.meta-run-search', '.meta-ai-title-btn', '.meta-api-translate-btn', '.meta-api-action-controls button'];
    for (const selector of actions) {
        checkControl(selector, 34);
    }
    checkControl('.meta-api-page-controls button', 30);
    checkControl('.meta-api-preview-tags button', 28);
    checkControl('.meta-api-origin > :first-child', 24);
    check(height('.meta-results-heading b') === height('.meta-result-source > span'), 'Source and count badges differ in height');
    const page = q('.meta-api-page-controls');
    check([...page.querySelectorAll('button')].map(button => button.textContent).join('|') === '이전|다음'
        && page.querySelector('strong').textContent === '1 페이지'
        && page.querySelector('.meta-api-page-status').textContent.trim() === '1 페이지'
        && q('.meta-results-heading b').textContent === '3건', 'Count or paging labels misplaced');
    const sourceField = q('.meta-api-source select');
    sourceField.click();
    await until(() => q('.select-popup:popover-open'), 'Search source menu did not open');
    sourceField.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    await frame();
    check(!q('.select-popup'), 'Escape left the source menu open');
    check(closes === 0, 'Escape on the source menu also closed the search dialog');
    check(document.activeElement === sourceField, 'Search source lost focus to ' + document.activeElement.className);
    const loaded = index => q('.meta-api-large-cover')?.naturalWidth > 0
        && q('.meta-api-large-cover').src === covers.get(results[index].coverUrl);
    await until(() => loaded(0), 'Preview cover did not load');
    const preview = q('.meta-api-preview');
    check(q('.meta-api-preview h2').textContent === title && q('.meta-api-byline dd').textContent === results[0].author,
        'Book title and author are missing from the heading');
    const highlights = q('.meta-api-highlights').textContent;
    check(['9.6', '전체권수7', '전체 이용가'].every(value => highlights.includes(value)), 'Missing rating, volumes or age rating');
    check([...preview.querySelectorAll('.meta-api-facts dd')].map(node => node.textContent).join('|')
        === '새벽문고|2026-04-18|판타지|9788901023456', 'Publication details are incomplete');
    check(q('.meta-api-origin small').textContent === '한국어' && q('.meta-api-summary-card p').textContent === longSummary,
        'Missing language or truncated summary');
    q('.meta-api-link').click();
    check(opened.length === 1 && opened[0] === results[0].metadata.Web, 'Source did not open the selected book');
    preview.scrollTop = 80;
    await frame();
    check(preview.scrollTop > 0, 'Long summary is unreachable');
    list()[0].click();
    await frame();
    check(preview.scrollTop > 0, 'Reselecting the same book reset the scroll position');
    const zoomButton = q('.meta-api-cover-trigger');
    const poster = () => q('.detail-cover-preview-dialog[open]');
    const beforeZoom = { scroll: preview.scrollTop, requests };
    check(zoomButton?.getAttribute('aria-label') === '표지 확대' && zoomButton.getAttribute('aria-haspopup') === 'dialog',
        'Missing accessible cover preview control');
    zoomButton.focus({ preventScroll: true });
    zoomButton.click();
    await until(() => poster()?.querySelector('.detail-cover-preview-image')?.naturalWidth, 'No large search cover');
    await until(() => poster()?.dataset.phase === 'open', 'Cover preview did not finish opening');
    const posterImage = poster().querySelector('.detail-cover-preview-image');
    check(posterImage.src === covers.get(results[0].coverUrl)
        && posterImage.offsetHeight > q('.meta-api-large-cover').offsetHeight
        && poster().querySelector('.detail-cover-preview-caption strong').textContent === title
        && poster().querySelector('.detail-cover-preview-author').textContent === results[0].author,
        'Wrong image, title or author in cover preview');
    check(poster().contains(document.activeElement), 'Preview did not take focus');
    for (const command of ['s', 'c', 'x', 'ArrowDown', 'Escape']) key(command);
    await frame();
    check(!closes && !searches && !selections && loaded(0), 'Cover preview leaked background commands');
    poster().dispatchEvent(new Event('cancel', { cancelable: true }));
    await until(() => !poster(), 'Cover preview did not close');
    check(document.activeElement === zoomButton && preview.scrollTop === beforeZoom.scroll && requests === beforeZoom.requests,
        'Cover preview lost focus, scrolled or fetched the cover again');
    let flashes = 0;
    const observer = new MutationObserver(() => { if (q('.meta-api-large-no-cover')) flashes++; });
    observer.observe(q('.meta-api-preview'), { subtree: true, childList: true });
    for (const index of [2, 1, 0, 0]) {
        list()[index].click();
        await until(() => loaded(index), 'Stale preview for result ' + index);
        await frame();
        check(preview.scrollTop === 0 && preview.scrollWidth <= preview.clientWidth, 'New result opened scrolled or overflowed');
        if (index === 1) {
            check(!q('.meta-api-link, .meta-api-facts, .meta-api-byline, .meta-api-highlights')
                && q('.meta-api-summary-card p').textContent === translate('info_no_summary', language),
                'Sparse result retained fields from the previous book');
        }
        const detailCover = q('.meta-api-large-cover');
        checkCover(detailCover, index, 'top');
        checkCover(list()[index].querySelector('.meta-api-thumb'), index);
        const hitBox = q('.meta-api-cover-trigger').getBoundingClientRect();
        const imageBox = detailCover.getBoundingClientRect();
        check(Math.abs(hitBox.width - imageBox.width) <= 1 && Math.abs(hitBox.height - imageBox.height) <= 1,
            'Cover trigger extends into empty space');
        if (index === 2) {
            for (const width of [480, 320]) {
                preview.style.width = width + 'px';
                await frame();
                checkCover(detailCover, index, 'top');
                const box = detailCover.getBoundingClientRect();
                const gap = parseFloat(getComputedStyle(q('.meta-api-preview-main')).rowGap);
                const expectedTop = width === 480 ? box.top : box.bottom + gap;
                check(Math.abs(q('.meta-api-book-heading').getBoundingClientRect().top - expectedTop) <= 1,
                    'Landscape cover is detached from its heading at ' + width + 'px');
            }
            preview.style.removeProperty('width');
        }
    }
    observer.disconnect();
    check(!flashes && requests === results.length, 'Cover flashed or was fetched twice: ' + [flashes, requests]);
    const pendingUrl = 'https://example.invalid/pending';
    let finishCover;
    covers.set(pendingUrl, new Promise(resolve => { finishCover = resolve; }));
    state = { ...state, results: [...results, { id: 4, title: '표지 없음', coverUrl: pendingUrl, ridiDetailResolved: true }] };
    render();
    await until(() => list().length === 4, 'Missing slow search result');
    list()[3].click();
    await until(() => q('.meta-api-cover-trigger')?.disabled, 'Previous cover is still interactive during loading');
    q('.meta-api-cover-trigger').click();
    finishCover('');
    await until(() => q('.meta-api-large-no-cover'), 'Missing fallback for unavailable cover');
    check(!poster() && !q('.meta-api-cover-trigger'), 'Opened stale cover or made fallback interactive');
    list()[0].click();
    state = { ...state, results };
    render();
    await until(() => loaded(0) && !q('.meta-api-cover-trigger').disabled, 'Real cover no longer opens after a failed request');
    const searchBounds = () => ['.meta-search-close', '.meta-ai-title-input', '.meta-run-search', '.meta-ai-title-btn',
        '.meta-api-dialog-body', '.meta-api-results-panel', '.meta-api-preview', '.meta-api-dialog-footer',
        '.meta-api-translate-btn', '.meta-api-preview h2', '.meta-api-large-cover', '.meta-api-byline', '.meta-api-facts',
        '.meta-search-tag-pick', '.meta-api-summary-card'].map(selector => {
        const box = q(selector).getBoundingClientRect();
        return [box.x, box.y, box.width, box.height].join(',');
    }).join('|');
    await Promise.all(q('.meta-api-dialog').getAnimations().map(animation => animation.finished));
    const beforeAi = searchBounds();
    const cover = q('.meta-api-large-cover');
    const quota = 'Gemini API 사용량 한도에 도달했습니다. 잠시 후 다시 시도하거나 API 결제·할당량을 확인해주세요.';
    for (const message of [quota, 'API_ERROR_' + 'a'.repeat(1200)]) {
        let finish;
        window.electronAPI.identifyMetadataCoverTitles = () => new Promise(resolve => { finish = resolve; });
        q('.meta-ai-title-btn').click();
        await until(() => q('.meta-ai-title-btn').disabled, 'AI lookup did not start');
        const pending = searchBounds();
        finish({ success: false, error: message });
        await until(() => q('.meta-api-header-error')?.textContent.includes(message), 'AI failure missing');
        check(searchBounds() === beforeAi, 'AI error displaced search controls or results');
        check(pending === beforeAi, 'AI loading displaced the search input');
        const notice = q('.meta-api-header-error');
        const messageBox = notice.querySelector('span');
        check(notice.getAttribute('role') === 'alert' && messageBox.scrollWidth <= messageBox.clientWidth
            && notice.scrollWidth <= notice.clientWidth
            && q('.meta-api-dialog').scrollWidth <= q('.meta-api-dialog').clientWidth, 'AI error overflowed its header');
        if (message !== quota) {
            messageBox.focus();
            messageBox.scrollTop = messageBox.scrollHeight;
            check(messageBox.scrollTop > 0, 'End of a long error cannot be reached');
            const down = new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true, cancelable: true });
            messageBox.dispatchEvent(down);
            check(!down.defaultPrevented, 'Scrolling an error moved the selected result');
        }
        check(q('.meta-api-large-cover') === cover && loaded(0) && list().length === 3 && !searches, 'AI failure reset the results');
    }
    window.electronAPI.identifyMetadataCoverTitles = async () => ({ success: true, candidates: [{ query: title, title }] });
    q('.meta-ai-title-btn').click();
    await until(() => q('.meta-ai-title-option'), 'Retry did not return title candidates');
    check(!q('.meta-api-header-error') && searchBounds() === beforeAi, 'Successful AI retry left an error or shifted the dialog');
    q('.meta-ai-title-input').dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    await until(() => !q('.meta-ai-title-option'), 'Escape did not close AI title candidates');
    check(!closes, 'Closing AI candidates also closed metadata search');
    const translateButton = q('.meta-api-translate-btn');
    const beforeTranslation = searchBounds();
    for (const message of [quota, 'Translation error ' + 'a'.repeat(1200)]) {
        let finish;
        window.electronAPI.translateMetadata = () => new Promise(resolve => { finish = resolve; });
        translateButton.click();
        await until(() => translateButton.disabled, 'Translation did not start');
        const pending = searchBounds();
        finish({ success: false, error: message });
        await until(() => !translateButton.disabled, 'Failed translation did not settle');
        check(searchBounds() === beforeTranslation, 'Translation error moved the cover or details');
        check(pending === beforeTranslation, 'Translation changed the button bounds while loading');
        check(q('.meta-api-dialog-heading [role="alert"]')?.textContent.includes(message)
            && !q('.meta-api-preview').textContent.includes(message), 'Translation error is not confined to the header');
        check(q('.meta-api-large-cover') === cover && loaded(0) && !searches, 'Translation failure replaced the preview');
    }
    list()[1].click();
    await until(() => loaded(1) && !q('.meta-api-header-error'), 'Translation error leaked to another result');
    list()[0].click();
    await until(() => loaded(0), 'Original search result was not restored');
    window.electronAPI.translateMetadata = async result => ({ success: true, result: { ...result, title: '번역된 제목' } });
    translateButton.click();
    await until(() => q('.meta-api-preview h2').textContent === '번역된 제목', 'Translation retry failed');
    check(!q('.meta-api-header-error'), 'Successful translation retained an error');
    translateButton.click();
    await until(() => q('.meta-api-preview h2').textContent === title, 'Original title was not restored');
    await openSettings();
    check(modal().contains(document.activeElement), 'Focus escaped the native settings dialog');
    const typeField = modal().querySelector('select');
    check(height('dialog select') === 32 && height('.meta-settings-cancel') === 34, 'Settings controls differ from the design');
    const dropdownKey = key => typeField.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
    typeField.focus();
    dropdownKey(' ');
    await until(() => modal().querySelector('.select-popup:popover-open'), 'Style menu not available inside modal');
    dropdownKey('ArrowDown'); await frame();
    dropdownKey('Enter'); await frame();
    check(typeField.value === 'epub' && !q('.select-popup'), 'Keyboard option not applied');
    typeField.click(); await frame();
    dropdownKey('Escape'); await frame();
    check(!q('.select-popup') && modal() && document.activeElement === typeField, 'Escape closed parent or lost focus');
    typeField.click(); await frame();
    q('.select-popup [role=option]').click(); await frame();
    check(typeField.value === 'comic' && !q('.select-popup'), 'Pointer option not applied');
    const clear = modal().querySelector('.meta-search-settings-cache button');
    clear.dispatchEvent(new PointerEvent('pointerover', { bubbles: true, pointerType: 'mouse' }));
    await until(() => modal().querySelector('[role=tooltip]'), 'Cache explanation tooltip missing');
    check(!clears && modal().querySelector('[role=tooltip]').textContent === clear.dataset.tooltip, 'Hover changed cache');
    clear.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
    await enter('excludedTitleTerms', '취소할 문구');
    checkControl('dialog footer button', 34);
    checkControl('dialog .meta-tag-chip', 24);
    check(height('dialog .meta-tag-input') === 39, 'A single exclusion chip made the settings input taller');
    const scaled = fontVarsForConfig({ font_scale: 125 });
    const rootStyle = document.documentElement.style;
    for (const [name, value] of Object.entries(scaled)) rootStyle.setProperty(name, value);
    await frame();
    await Promise.all(document.getAnimations().filter(a => a instanceof CSSTransition).map(a => a.finished));
    for (const selector of [...actions, '.meta-api-page-controls button', 'dialog footer button']) checkControl(selector, 36);
    checkControl('.meta-api-preview-tags button', 30);
    checkControl('dialog .meta-tag-chip', 24);
    check(height('dialog .meta-tag-input') === 39, 'A single enlarged tag shifted the other search rules');
    for (const name of Object.keys(scaled)) rootStyle.removeProperty(name);
    modal().querySelector('.meta-settings-cancel').click();
    await until(() => !modal(), 'Cancel did not close settings');
    check(saves === 0 && list().length === 3, 'Cancel persisted the draft');
    await openSettings();
    await enter('excludedTitleTerms', '특별 세트');
    await enter('excludedResultTags', '연재');
    await enter('excludedTags', '광고');
    input('excludedTags').dispatchEvent(new KeyboardEvent('keydown', { key: 'c', code: 'KeyC', bubbles: true }));
    input('excludedTags').dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }));
    check(selections === 0 && searches === 0, 'Parent shortcuts handled settings input');
    await chooseType('epub');
    check(!modal().querySelector('.meta-tag-chip'), 'EPUB inherited comic settings');
    await enter('excludedTags', 'EPUB 전용');
    await chooseType('comic');
    check(modal().textContent.includes('특별 세트'), 'Type switching lost draft values');
    failSave = true;
    await apply();
    check(modal() && modal().querySelector('[role="alert"]').textContent.includes('disk full'), 'Save failure did not retain the draft with an error');
    check(saves === 0 && list().length === 3, 'Failed save changed active filters');
    await apply();
    await until(() => !modal() && list().length === 1, 'Saved filters did not update the current results');
    check(settings.epub.excludedTags[0] === 'EPUB 전용', 'Saving lost another type');
    check(settings.txt.excludedTags.length === 0, 'TXT inherited EPUB tags');
    check(q('.meta-results-heading b').textContent === '1건', 'Visible result count is wrong');
    check(chip('광고').classList.contains('excluded') && Number(getComputedStyle(chip('광고')).opacity) < 0.5, 'Excluded tag was not dimmed');
    chip('광고').dispatchEvent(new PointerEvent('pointerover', { bubbles: true, pointerType: 'mouse' }));
    await until(() => document.querySelector('[role="tooltip"]'), 'Tag tooltip missing');
    check(document.querySelector('[role="tooltip"]').textContent.includes('포함'), 'Excluded tag tooltip did not offer inclusion');
    chip('광고').dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
    chip('광고').click();
    await until(() => !chip('광고').classList.contains('excluded'), 'Click failed to include the tag');
    check(chip('광고').getAttribute('data-tooltip').includes('제외'), 'Included tag tooltip did not offer exclusion');
    failSave = true;
    chip('광고').click();
    await until(() => document.querySelector('.meta-api-header-error[role="alert"]'), 'Tag save error missing');
    check(!chip('광고').classList.contains('excluded'), 'Failed tag save changed inclusion');
    chip('광고').click();
    await until(() => chip('광고').classList.contains('excluded'), 'Click failed to exclude the tag');
    await openSettings();
    const stored = JSON.stringify(settings);
    modal().querySelector('.meta-search-settings-cache button').click();
    await until(() => clears === 1 && searches === 1, 'Cache clear did not repeat the search');
    check(JSON.stringify(settings) === stored && list().length === 1, 'Cache clear changed settings or bypassed filters');
    modal().querySelector('[data-search-setting="excludedTitleTerms"] .meta-tag-chip button').click();
    await frame();
    await apply();
    await until(() => !modal() && list().length === 2, 'Removing a rule did not restore cached results');
    list()[1].click();
    await frame();
    chip('광고').click();
    await until(() => !chip('광고').classList.contains('excluded'), 'Second result tag toggle failed');
    check(list()[1].classList.contains('active'), 'A tag-only setting change reset the selected result');
    type = 'txt'; render();
    await until(() => list().length === 3, 'TXT used comic result filters');
    type = 'comic'; render();
    await until(() => list().length === 2, 'Comic settings did not restore');
    await openSettings();
    await enter('excludedTitleTerms', '전생');
    await apply();
    await until(() => !modal() && list().length === 0, 'All matching results were not excluded');
    check(q('.meta-results-heading b').textContent === '0건', 'Empty count is wrong');
    check(!document.querySelector('.meta-api-page-controls button:last-child').disabled, 'Filtering an entire page blocked the next page');
    check(document.querySelector('.meta-api-action-controls .primary').disabled, 'Empty results can still be applied');
    check(closes === 0, 'Nested dialog closed its parent');
    type = 'txt'; render();
    await until(() => list().length === 3, 'Type restore failed');
    for (const value of ['en', 'ja', 'ko']) {
        language = value; render(); await frame();
        check(q('.meta-results-heading b').textContent === ({ en: '3 items', ja: '3件', ko: '3건' })[language],
            'Missing result count unit for ' + language);
        await openSettings();
        check(!modal().textContent.includes('metadata_search_settings.') && !modal().textContent.includes('btn_apply'), 'Missing settings translations');
        check(modal().scrollWidth <= modal().clientWidth + 1, 'Settings overflow horizontally');
        modal().querySelector('.meta-settings-cancel').click();
        await until(() => !modal(), 'Translated settings failed to close');
    }
    await openSettings();
    return { saves, searches, clears, queueLength: rows.length, savedCounts: writes.map(batch => batch.length), typeIsolation: true, failureRecovery: true, tooltips: true };
})();
`);
        await fs.writeFile(path.join(directory, 'index.html'), '<!doctype html><div id="root"></div><script type="module" src="/fixture.jsx"></script>');
        server = await createServer({
            configFile: false, root: directory, cacheDir: path.join(directory, '.vite'), logLevel: 'error',
            resolve: { alias: { react: path.join(projectRoot, 'node_modules/react'), 'react-dom': path.join(projectRoot, 'node_modules/react-dom') } },
            server: { host: '127.0.0.1', port: 0, fs: { allow: [directory, projectRoot] } },
        });
        await server.listen();
        await fs.writeFile(path.join(directory, 'main.cjs'), `
const { app, BrowserWindow } = require('electron');
app.setPath('userData', ${JSON.stringify(path.join(directory, 'profile'))});
app.whenReady().then(async () => {
    const window = new BrowserWindow({ show: false, width: 1200, height: 850, webPreferences: { backgroundThrottling: false } });
    await window.loadURL('http://127.0.0.1:${server.httpServer.address().port}/');
    const report = await window.webContents.executeJavaScript('window.metadataSettingsTests');
    if (process.env.BOOKMANAGER_METADATA_SCREENSHOT) require('node:fs').writeFileSync(process.env.BOOKMANAGER_METADATA_SCREENSHOT, (await window.webContents.capturePage()).toPNG());
    window.setContentSize(760, 600);
    const smallLayout = await window.webContents.executeJavaScript('new Promise(resolve => requestAnimationFrame(() => { const dialog = document.querySelector("dialog[open]"); const bounds = dialog.getBoundingClientRect(); resolve(bounds.left >= 0 && bounds.right <= innerWidth && bounds.top >= 0 && bounds.bottom <= innerHeight && dialog.scrollWidth <= dialog.clientWidth + 1); }))');
    if (!smallLayout) throw new Error('Settings dialog overflowed a small window');
    window.webContents.sendInputEvent({ type: 'keyDown', keyCode: 'Escape' });
    window.webContents.sendInputEvent({ type: 'keyUp', keyCode: 'Escape' });
    const closed = await window.webContents.executeJavaScript('new Promise(resolve => requestAnimationFrame(() => resolve(!document.querySelector("dialog[open]") && !!document.querySelector(".meta-api-dialog"))))');
    if (!closed) throw new Error('Escape did not close only the nested settings dialog');
    console.log('METADATA_SETTINGS_RESULT=' + JSON.stringify(report));
    app.exit(0);
}).catch(error => { console.error(error); app.exit(1); });
`);
        const env = { ...process.env };
        delete env.ELECTRON_RUN_AS_NODE;
        const require = createRequire(import.meta.url);
        const output = await new Promise((resolve, reject) => {
            const child = spawn(require('electron'), [path.join(directory, 'main.cjs')], { env, stdio: ['ignore', 'pipe', 'pipe'] });
            let result = '';
            child.stdout.on('data', data => { result += data; });
            child.stderr.on('data', data => { result += data; });
            const timeout = setTimeout(() => { child.kill(); reject(new Error('Metadata settings renderer timed out: ' + result)); }, 60000);
            child.once('error', error => { clearTimeout(timeout); reject(error); });
            child.once('close', code => { clearTimeout(timeout); resolve({ code, result }); });
        });
        assert.equal(output.code, 0, output.result);
        const report = JSON.parse(output.result.match(/METADATA_SETTINGS_RESULT=(.+)/)[1]);
        assert.ok(report.saves >= 5);
        assert.equal(report.clears, 1);
        t.diagnostic(JSON.stringify(report));
    } finally {
        await server?.close();
        await fs.rm(directory, { recursive: true, force: true });
    }
});
