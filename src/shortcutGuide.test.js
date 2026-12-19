import assert from 'node:assert/strict';
import test from 'node:test';
import { shortcuts } from './features/fileTools/epubEditor/shortcuts.js';
import { matchShortcuts, shortcutSections } from './shortcutGuide.js';

test('EPUB 제작기 명령을 하나씩 표시하고 실제 단축키를 운영체제별로 검색한다', () => {
    for (const language of ['ko', 'en', 'ja']) {
        for (const mac of [true, false]) {
            const sections = shortcutSections(key => key, key => key, language, mac);
            const epub = sections.filter(section => section.icon === 'NotebookPen').flatMap(section => section.rows);
            assert.deepEqual(epub.map(row => row.text).sort(), Object.keys(shortcuts).sort());
            assert.equal(matchShortcuts(sections, 'editor', mac ? 'cmd + k' : 'Control + K')[0].rows[0].text, 'link');
            assert.equal(matchShortcuts(sections, 'editor', mac ? 'Ctrl+K' : '⌘+K').length, 0);
            assert.equal(matchShortcuts(sections, 'library', 'F5').length, 1);
            assert.deepEqual(matchShortcuts(sections, '', 'absent-key-name'), []);
            for (const section of sections) {
                assert.equal(new Set(section.rows.map(row => row.key)).size, section.rows.length);
            }
        }
    }
});

test('메타데이터 편집과 검색에서 X·C 안내가 서로 다르다', () => {
    const sections = shortcutSections(key => key, key => key, 'ko', true);
    const row = (id, key) => sections.find(section => section.id === id).rows.find(item => item.key === key);
    assert.match(row('metadata', 'X').text, /현재 책/);
    assert.match(row('metadata', 'C').text, /같은 그룹/);
    assert.match(row('results', 'X').text, /표지/);
    assert.match(row('results', 'C').text, /후보/);
});
