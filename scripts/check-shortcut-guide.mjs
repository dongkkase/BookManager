import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { shortcutSections } from '../backup/legacy2/src/shortcutGuide.js';
import { getCurrentLanguage, setLanguage, translate } from '../backup/legacy2/src/utils/i18n.js';

export async function checkShortcutGuide() {
    // Resolve the archived editor's extensionless Vite import without changing the reference.
    const locale = new URL('../backup/legacy2/src/utils/i18n.js', import.meta.url);
    const labels = new URL('../backup/legacy2/src/features/fileTools/epubEditor/labels.js', import.meta.url);
    const source = readFileSync(labels, 'utf8').replace('../../../utils/i18n', locale.href);
    const { editorText } = await import('data:text/javascript;base64,' + Buffer.from(source).toString('base64'));
    const table = readFileSync(new URL('../assets/shortcuts.tsv', import.meta.url), 'utf8').trimEnd()
        .split(/\r?\n/).map(line => line.split('\t'));
    const original = getCurrentLanguage();
    try {
        for (const [column, language] of ['ko', 'en', 'ja'].entries()) {
            setLanguage(language);
            for (const mac of [false, true]) {
                const reference = shortcutSections(key => translate(key, language), editorText, language, mac);
                const rows = reference.flatMap(({ id, icon, title, rows }) =>
                    [['@' + id, icon, title], ...rows.map(({ key, text }) => [key, text])]);
                const native = table.map(([pc, apple, ...texts]) =>
                    pc.startsWith('@') ? [pc, apple, texts[column]] : [mac ? apple : pc, texts[column]]);
                assert.deepEqual(native, rows, language + (mac ? ' macOS' : ' Windows'));
            }
        }
    } finally {
        setLanguage(original);
    }
}
