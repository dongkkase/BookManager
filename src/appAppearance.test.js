import assert from 'node:assert/strict';
import test from 'node:test';
import {
    ACCENT_SWATCHES, APP_ACCENTS, APP_BACKGROUNDS, APP_MODES, APP_RADII, APP_SLIDERS, APP_STYLES,
    appAppearance, createAppearanceWriter, nextChoice, swatchInk, workspaceAppearance,
} from './appAppearance.js';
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

test('화면 꾸미기의 설정값은 정해진 종류와 수치 범위를 벗어나지 않으며 뷰어에 분리해 전달한다', () => {
    const defaults = {
        app_color_mode: 'light', app_accent: 'blue', app_style: 'standard', app_background: 'plain',
        app_radius: 'default', app_top_glow: 0, app_surface_opacity: 92, app_surface_brightness: 50,
    };
    assert.deepEqual(workspaceAppearance(), defaults);
    assert.deepEqual(workspaceAppearance({
        app_style: ['classic'], app_radius: 'constructor', app_background: 'url(test)',
        app_top_glow: NaN, app_surface_opacity: null, app_surface_brightness: '90',
    }), defaults);
    const config = {
        app_color_mode: 'system', app_accent: 'sky', app_style: 'classic', app_background: 'aurora',
        app_radius: 'round', app_top_glow: 213, app_surface_opacity: 72, app_surface_brightness: 43,
    };
    assert.deepEqual(workspaceAppearance({ ...config, language: 'ja', viewer_theme: 'night' }), {
        ...config, app_top_glow: 200, app_surface_opacity: 80, app_surface_brightness: 45,
    });
    assert.deepEqual(appAppearance(config), { app_color_mode: 'system', app_accent: 'sky' });
});

test('팔레트의 화살표는 색상 16열과 배경 5열의 같은 열을 따라 순환한다', () => {
    const colors = Object.keys(APP_ACCENTS);
    assert.equal(colors.length, 64);
    assert.equal(APP_BACKGROUNDS.length, 20);
    for (const [options, columns] of [[colors, 16], [APP_BACKGROUNDS, 5], [APP_MODES, 1], [APP_STYLES, 1], [APP_RADII, 1]]) {
        for (const [index, value] of options.entries()) {
            const move = key => nextChoice(options, value, key, columns);
            assert.equal(move('Home'), options[0]);
            assert.equal(move('End'), options.at(-1));
            assert.equal(move('ArrowLeft'), options.at(index - 1));
            assert.equal(move('ArrowRight'), options[(index + 1) % options.length]);
            assert.equal(move('ArrowUp'), options.at(index - columns));
            assert.equal(move('ArrowDown'), options[(index + columns) % options.length]);
            assert.equal(move('Tab'), null);
        }
    }
});

test('화면 꾸미기 설정과 각 선택지의 한국어·영어·일본어 이름이 있다', () => {
    const labels = [
        'appearance', 'theme', 'accent', 'style', 'background', 'radius', 'resetAppearance', 'resetHint',
        ...Object.keys(APP_ACCENTS), ...APP_BACKGROUNDS, ...APP_MODES, ...APP_STYLES, ...APP_RADII,
        ...Object.values(APP_SLIDERS).map(option => option.label),
    ];
    for (const lang of SUPPORTED_LANGUAGES) {
        for (const name of labels) {
            const key = 'workspace.' + name;
            assert.notEqual(translate(key, lang), key, lang + ' ' + key);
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
    await write({ app_accent: 'violet', app_color_mode: 'dark', app_background: 'ocean', app_top_glow: 120, language: 'en' });
    assert.equal(saved.length, 1);
    reject(new Error('busy'));
    await first;
    assert.deepEqual(errors, [undefined]);
    assert.deepEqual(saved.map(config => config.app_accent), ['mint', 'violet']);
    assert.equal(saved[1].app_color_mode, 'dark');
    assert.equal(saved[1].app_background, 'ocean');
    assert.equal(saved[1].app_top_glow, 120);
    assert.equal('language' in saved[1], false);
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

test('모든 강조색의 선택 글자·버튼·견본 체크 표시 명도 대비는 4.5 이상이다', () => {
    const luminance = hex => hex.slice(1).match(/../g).map(part => parseInt(part, 16) / 255)
        .map(v => v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)
        .reduce((sum, value, i) => sum + value * [0.2126, 0.7152, 0.0722][i], 0);
    const check = (a, b) => {
        const [dim, bright] = [a, b].map(luminance).sort((x, y) => x - y);
        assert.ok((bright + 0.05) / (dim + 0.05) >= 4.5, a + ' / ' + b);
    };
    for (const [name, { light, dark }] of Object.entries(APP_ACCENTS)) {
        check(...light);
        check(...dark);
        check(light[0], '#ffffff');
        check(dark[0], '#0f1b24');
        check(ACCENT_SWATCHES[name], swatchInk(ACCENT_SWATCHES[name]));
    }
});
