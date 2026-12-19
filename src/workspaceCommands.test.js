import assert from 'node:assert/strict';
import test from 'node:test';
import { TABS, resolveTabId } from './appShell.js';
import { FILE_TOOLS } from './fileTools.js';
import { SUPPORTED_LANGUAGES, translate } from './utils/i18n.js';
import { isMenuShortcut, matchWorkspaceCommands, taskDropSnapshot, workspaceCommands } from './workspaceCommands.js';

test('전체 메뉴는 활성 도구와 기존 7개 작업 탭을 각 언어로만 나열한다', () => {
    for (const language of SUPPORTED_LANGUAGES) {
        const commands = workspaceCommands(key => translate(key, language));
        assert.deepEqual(commands.filter(c => c.type === 'tab').map(c => c.target), TABS.map(t => t.id));
        assert.deepEqual(commands.filter(c => c.type === 'tool').map(c => c.target),
            FILE_TOOLS.filter(tool => tool.status === 'available' && tool.target.type === 'tool').map(tool => tool.id));
        for (const { label } of commands) {
            assert.equal(typeof label, 'string');
            assert.doesNotMatch(label, /^(?:settings|reading_lists|workspace|folder|tools)\.|^[a-z]+_[a-z_]+$/);
        }
        assert.equal(commands.filter(c => c.target === 'epub-editor').length, 1);
        assert.equal(matchWorkspaceCommands(commands, '   ').length, commands.length);
        assert.deepEqual(matchWorkspaceCommands(commands, '1246unlisted'), []);
    }
    assert.equal(resolveTabId(null, 4), 'sharing');
    assert.equal(resolveTabId(null, 5), 'releases');
});

test('검색은 한글 분해형, 영문 대소문자와 공백을 정규화한다', () => {
    const commands = workspaceCommands(key => translate(key, 'ko'));
    assert.deepEqual(matchWorkspaceCommands(commands, 'ePuB제 작'.normalize('NFD')).map(c => c.target), ['epub-editor']);
    assert.deepEqual(matchWorkspaceCommands(commands, '평탄화').map(c => c.target), ['organizer']);
});

test('전체 메뉴는 편집기·입력·기존 메뉴·조합·잠금·반복 키를 선점하지 않는다', () => {
    const e = { key: 'ㅏ', code: 'KeyK', metaKey: true, target: { tagName: 'BODY' } };
    assert.equal(isMenuShortcut(e, 'MacIntel', false), true);
    assert.equal(isMenuShortcut(e, 'MacIntel', true), false);
    assert.equal(isMenuShortcut({ ...e, metaKey: false, ctrlKey: true }, 'Win32', false), true);
    for (const patch of [
        { keyCode: 229 }, { repeat: true }, { defaultPrevented: true }, { isComposing: true }, { altKey: true },
        { shiftKey: true }, { target: { tagName: 'textarea' } }, { target: { isContentEditable: true } },
        { target: { closest: selector => selector.includes('.epub-editor-tool') } },
    ]) assert.equal(isMenuShortcut({ ...e, ...patch }, 'MacIntel', false), false);
});

test('하단 작업 카드는 선택한 항목을 고정하고 폴더와 지원 형식을 작업별로 한 번만 넘긴다', () => {
    const entries = [
        { full_path: '/test/sub', isDirectory: true }, { path: '/test/1.CBZ' },
        { path: '/test/2.epub' }, { path: '/test/3.m4b' }, { path: '/test/1.CBZ' },
        { collectionId: 'virtual', path: '/test/4.zip' }, { path: '/test/5.unknown' }, {},
    ];
    const snapshot = taskDropSnapshot(entries);
    entries[0].full_path = 'changed';
    assert.equal(snapshot.count, 5);
    assert.deepEqual(snapshot.organizer, ['/test/sub', '/test/1.CBZ']);
    assert.deepEqual(snapshot.renamer, snapshot.organizer);
    assert.deepEqual(snapshot.metadata, [...snapshot.organizer, '/test/2.epub', '/test/3.m4b']);
    assert.deepEqual(taskDropSnapshot([{ path: '/test/5.unknown' }]),
        { count: 1, organizer: [], renamer: [], metadata: [] });
});
