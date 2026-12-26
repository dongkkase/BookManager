// Exercise the GPUI handler and compare the resulting shared settings to legacy2.
import assert from 'node:assert/strict';
import { readFileSync, writeFileSync } from 'node:fs';
import { basename, dirname, join } from 'node:path';
import { APP_ACCENTS, workspaceAppearance } from '../backup/legacy2/src/appAppearance.js';

export async function checkAppearance({ source, step }) {
    assert.ok(basename(dirname(source)).startsWith('bm-interop-') && basename(source) === 'catalog');
    const file = join(source, 'config.json');
    const read = () => JSON.parse(readFileSync(file, 'utf8'));
    const before = read();
    const run = async name => {
        const { appearance } = await step('appearance-' + name);
        assert.equal(appearance.error, false, name);
        assert.deepEqual(appearance.settings, workspaceAppearance(read()), name);
        const { app_accent } = appearance.settings;
        const [accent] = APP_ACCENTS[app_accent][appearance.dark ? 'dark' : 'light'];
        assert.equal(appearance.accent, parseInt(accent.slice(1), 16), name);
        return appearance;
    };
    const first = await run('open');
    assert.equal(first.previews, 35);
    assert.equal(first.settings.app_accent, 'amber');
    assert.equal(first.settings.app_pattern_density, 0);
    assert.equal(first.painted, false);
    assert.ok(first.world);
    writeFileSync(file, JSON.stringify({ ...before, app_surface_opacity: 87 }));
    const burst = await run('burst');
    assert.equal(burst.settings.app_accent, 'violet');
    assert.equal(burst.settings.app_surface_opacity, 87);
    assert.ok(burst.open);
    await run('midnight');
    await run('motif');
    assert.ok((await run('reset-pattern')).painted);
    assert.equal((await run('drag')).settings.app_pattern_scale, 185);
    assert.equal((await run('glow-drag')).settings.app_top_glow, 150);
    await run('system');
    await run('basic');
    assert.equal((await run('prism')).settings.app_background, 'prism');
    assert.deepEqual((await run('reset')).settings, workspaceAppearance());
    assert.equal((await run('outside')).open, false);
    const unrelated = value => Object.fromEntries(Object.entries(value).filter(([key]) => !(key in workspaceAppearance())));
    assert.deepEqual(unrelated(read()), unrelated(before));
    console.log('화면 꾸미기 · 기존 색·배경과 농도 0, 연속 변경과 다른 창의 불투명도 보존, 초기화를 확인했습니다.');
}
