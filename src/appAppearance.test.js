import assert from 'node:assert/strict';
import test from 'node:test';
import { APP_ACCENTS, appAppearance, createAppearanceWriter, nextAccent } from './appAppearance.js';
import { SUPPORTED_LANGUAGES, translate } from './utils/i18n.js';

test('이전 설정과 잘못된 강조색은 다른 설정을 건드리지 않고 최종안 기본값을 쓴다', () => {
    const original = { viewer_theme: 'night', language: 'en', app_accent: 'constructor' };
    assert.deepEqual(appAppearance(original), { app_color_mode: 'light', app_accent: 'blue' });
    assert.deepEqual(appAppearance(null), appAppearance(original));
    assert.deepEqual(appAppearance({ app_color_mode: 'dark', app_accent: ['rose'] }), {
        app_color_mode: 'dark', app_accent: 'blue',
    });
    assert.equal(original.viewer_theme, 'night');
});

test('강조색 키 탐색은 순환하며 한국어·영어·일본어 좌표가 일치한다', () => {
    assert.equal(nextAccent('blue', 'Home'), 'violet');
    assert.equal(nextAccent('blue', 'End'), 'amber');
    for (const color of Object.keys(APP_ACCENTS)) {
        assert.equal(nextAccent(nextAccent(color, 'ArrowLeft'), 'ArrowDown'), color);
        assert.equal(nextAccent(nextAccent(color, 'ArrowRight'), 'ArrowUp'), color);
        assert.equal(nextAccent(color, 'Tab'), null);
        for (const lang of SUPPORTED_LANGUAGES) {
            assert.notEqual(translate('workspace.' + color, lang), 'workspace.' + color);
        }
    }
});

test('연속 선택 시 직렬 저장하고 이전 실패가 새 선택을 덮지 않는다', async () => {
    const saved = [];
    const errors = [];
    let reject;
    const write = createAppearanceWriter(choice => {
        saved.push(choice);
        if (saved.length === 1) return new Promise((_, fail) => { reject = fail; });
    }, error => errors.push(error));
    const first = write({ app_accent: 'mint' });
    await write({ app_accent: 'amber' });
    await write({ app_accent: 'violet', app_color_mode: 'dark' });
    assert.equal(saved.length, 1);
    reject(new Error('busy'));
    await first;
    assert.deepEqual(errors, [undefined]);
    assert.deepEqual(saved.map(config => config.app_accent), ['mint', 'violet']);
    assert.equal(saved[1].app_color_mode, 'dark');
});

test('마지막 저장이 실패하면 한 번만 보고하고 다음 선택을 다시 받는다', async () => {
    const errors = [];
    const write = createAppearanceWriter(choice => {
        if (choice.app_accent === 'blue') throw new Error('read-only');
    }, error => errors.push(error?.message));
    await write({ app_accent: 'blue' });
    await write({ app_accent: 'mint' });
    assert.deepEqual(errors, ['read-only', undefined]);
});

test('다섯 색의 두 모드에서 선택된 텍스트의 명도 대비는 4.5 이상이다', () => {
    const luminance = hex => hex.slice(1).match(/../g).map(part => parseInt(part, 16) / 255)
        .map(v => v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)
        .reduce((sum, value, i) => sum + value * [0.2126, 0.7152, 0.0722][i], 0);
    for (const tones of Object.values(APP_ACCENTS)) {
        for (const [accent, tint] of Object.values(tones)) {
            const [a, b] = [accent, tint].map(luminance).sort((x, y) => x - y);
            assert.ok((b + 0.05) / (a + 0.05) >= 4.5, accent);
        }
    }
});
