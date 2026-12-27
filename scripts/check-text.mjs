// Extract fixtures exclusively from the frozen project's own unit tests.
// Test inputs are passed through its loader's newline normalization.
import assert from 'node:assert/strict';
import { readFileSync, writeFileSync } from 'node:fs';
import { SPECIAL_CHARACTERS, EMOJI_CHARACTERS, ALL_EMOJI_CHARACTERS, SKIN_TONES, characterDisplay, characterValue } from '../backup/legacy2/src/features/fileTools/epubEditor/characters.js';
import { IME_SYMBOL_GROUPS } from '../backup/legacy2/src/features/fileTools/epubEditor/imeSymbols.js';
import { compileFunction } from 'node:vm';
import * as policy from '../backup/legacy2/src/textCleanerPolicy.js';
import * as quotes from '../backup/legacy2/src/textCleanerQuotes.js';
import { normalizeTextCleanerOptions } from '../backup/legacy2/src/textCleanerSettings.js';

// The native binary uses only this static, tab-delimited data. Keep the original
// order within IME groups, including symbols present in multiple categories.
const fields = values => {
    assert(!values.some(v => /[\t\r\n]/.test(v)));
    return values.join('\t');
};
const lines = [
    ...SPECIAL_CHARACTERS.map(item => ['S', item]),
    ...ALL_EMOJI_CHARACTERS.map(item => ['E', item]),
].map(([type, item]) => fields([
    type, item.value, characterDisplay(item), item.name, (item.categories ?? [item.category]).join(','),
    [item.category, item.keywords ?? '', ...(item.variants ?? []), 'U+' + item.value.codePointAt(0).toString(16).toUpperCase()].join(' ').trim(),
]));
for (const group of IME_SYMBOL_GROUPS) lines.push(fields(['I', group.key, ...group.characters.map(([value]) => value)]));
// The EPUB picker displays one icon per family. Keep the exact legacy mapping
// for multi-person sequences and variants which also change the base glyph.
let base = 0;
for (const item of EMOJI_CHARACTERS) {
    if (item.variants.length) {
        const indices = SKIN_TONES.slice(1).map(tone => 1 + item.variants.indexOf(characterValue(item, tone)));
        lines.push(fields(['T', base, item.variants.length, ...indices]));
    }
    base += 1 + item.variants.length;
}
assert.equal(base, ALL_EMOJI_CHARACTERS.length);
const chars = new URL('../src/manuscript/characters.tsv', import.meta.url);
const license = new URL('../assets/UNICODE-LICENSE.txt', import.meta.url);
const unicode = readFileSync(new URL('../backup/legacy2/src/features/fileTools/epubEditor/emojiData.js', import.meta.url), 'utf8')
    .split('/*')[1].split('*/')[0].trim() + '\n';
const data = lines.join('\n') + '\n';
if (process.argv.includes('--catalog')) {
    writeFileSync(chars, data);
    writeFileSync(license, unicode);
    process.exit(0);
}
assert.equal(readFileSync(chars, 'utf8'), data);
assert.equal(readFileSync(license, 'utf8'), unicode);

const normalize = text => String(text ?? '').replace(/\r\n?/g, '\n');
const corpus = new Map();
const capture = (input, options) => {
    const source = normalize(input);
    const settings = normalizeTextCleanerOptions(options);
    if (options?.paragraphIndentSize !== undefined) {
        const n = Number(options.paragraphIndentSize);
        settings.paragraphIndentSize = Number.isFinite(n) ? Math.max(1, Math.min(8, Math.floor(n))) : 2;
    }
    const key = JSON.stringify([source, settings]);
    if (corpus.has(key)) return;
    const result = policy.cleanText(source, settings);
    const review = quotes.inspectTextQuotes(result.text);
    corpus.set(key, {
        source, settings, text: result.text, count: result.changeCount, protected: result.protectedLineCount,
        changes: result.changes.map(c => [c.type,c.line,c.sourceStart,c.sourceEnd,c.resultStart,c.resultEnd,c.before,c.after]),
        total: review.total, issues: review.issues.map(q => [q.type,q.line,q.start,q.end,q.expected,q.actual]),
    });
};
const bindings = {
    assert, ...policy, ...quotes,
    test: (_name, run) => run(),
    cleanText(source, options) {
        capture(source, options);
        return policy.cleanText(source, options);
    },
    inspectTextQuotes(source) {
        capture(source, { trimLeadingWhitespace: false, collapseRepeatedSpaces: false, joinBrokenLines: false });
        return quotes.inspectTextQuotes(source);
    },
};
for (const name of ['textCleanerPolicy.test.js', 'textCleanerQuotes.test.js']) {
    const data = readFileSync(new URL('../backup/legacy2/src/' + name, import.meta.url), 'utf8');
    const pure = data.split("test('직접 수정 후 워커 재검사")[0].replace(/^import .+;$/gm, '');
    compileFunction(pure, Object.keys(bindings))(...Object.values(bindings));
}
for (const sample of corpus.values()) process.stdout.write(JSON.stringify(sample) + '\n');
