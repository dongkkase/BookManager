import React, { useState } from 'react';
import { createRoot } from 'react-dom/client';
import { workspaceAppearance } from '../../src/appAppearance';
import { AppearanceControls } from '../../src/components/AppearanceControls';
import { useAppAppearance } from '../../src/hooks/useAppAppearance';
import { translate } from '../../src/utils/i18n';
import { check, click, fill, find, press, until, wait } from './rendererActions';
import '../../src/styles/global.css';
import '../../src/styles/App.css';
import '../../src/styles/AppAppearance.css';
import '../../src/styles/Workspace.css';
import '../../src/styles/WorkspaceSurfaces.css';

window.runTest = async () => {
    const root = createRoot(find('#root'));
    const html = document.documentElement;
    const anchor = '.ui-palette > button';
    const menu = '.ui-palette-menu';
    const select = name => click('[data-choice="' + name + '"]');
    const saves = [];
    const errors = [];
    let stored = { language: 'ko', app_color_mode: 'dark', app_accent: 'mint', viewer_theme: 'night' };
    let fail = false;
    let apply;
    const save = async patch => {
        saves.push(patch);
        if (fail) throw new Error('read-only');
        stored = { ...stored, ...patch };
        apply(stored);
    };
    const toast = error => errors.push(error);
    function Workspace() {
        const [config, setConfig] = useState(stored);
        apply = setConfig;
        const appearance = useAppAppearance(config, save, toast, config.language);
        return <div className="app-container">
            <header className="workspace-header" style={{ justifyContent: 'end' }}>
                <AppearanceControls appearance={appearance} t={key => translate(key, config.language)} />
            </header>
            <div className="app-content"><div className="folder-left-panel" /></div>
        </div>;
    }

    root.render(<Workspace />);
    await until(() => html.dataset.appAccent === 'mint', 'initial accent');
    check(html.dataset.appMode === 'dark' && !html.hasAttribute('data-app-backdrop'), 'existing theme');
    check(!saves.length, 'no writes on startup');
    await click(anchor);
    const buttons = document.querySelectorAll('[data-swatch]');
    check(buttons.length === 64 && document.activeElement.dataset.swatch === 'mint', 'active color focused');
    check(document.querySelectorAll('.ui-choice-row [tabindex="0"]').length === 5, 'one tab stop per group');
    for (const button of buttons) {
        const { x, y, width, height } = button.getBoundingClientRect();
        check(button.contains(document.elementFromPoint(x + width / 2, y + height / 2)), 'uncovered ' + button.dataset.swatch);
    }
    press(document.activeElement, 'ArrowDown');
    await until(() => html.dataset.appAccent === buttons[29].dataset.swatch, 'second row');
    const accent = html.dataset.appAccent;
    await select('system');
    const effective = matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
    check(stored.app_color_mode === 'system' && html.dataset.appMode === effective, 'system preference');
    await select('classic');
    await select('grid');
    await select('square');
    check(html.dataset.appStyle === 'classic' && html.dataset.appRadius === 'square', 'style and radius');
    const canvas = getComputedStyle(find('.app-container'));
    check(canvas.backgroundSize.split(',').slice(-2).every(size => size.trim() === '22px 22px'), 'both grid axes');
    const previews = [...document.querySelectorAll('.ui-choices-background span')];
    const patterns = previews.map(span => getComputedStyle(span).backgroundImage);
    check(previews.length === 20 && new Set(patterns).size === 20, 'distinct background previews');
    check(patterns[0] === 'none' && patterns.slice(1).every(pattern => pattern !== 'none'), 'valid CSS gradients');

    const start = saves.length;
    const slider = 'input[name="app_surface_opacity"]';
    for (const value of [85, 86, 87]) await fill(slider, value);
    check(html.style.getPropertyValue('--app-surface-opacity') === '87%' && saves.length === start, 'live preview');
    press(find(slider), 'ArrowLeft');
    find(slider).dispatchEvent(new KeyboardEvent('keyup', { key: 'ArrowLeft', bubbles: true }));
    await until(() => saves.length === start + 1, 'coalesced slider write');
    check(stored.app_surface_opacity === 87 && stored.app_accent === accent, 'slider keys do not change accent');
    await fill('[name="app_top_glow"]', 120);
    press(document.activeElement, 'Escape');
    await until(() => !find(menu) && stored.app_top_glow === 120, 'flush on close');
    check(document.activeElement === find(anchor), 'return to palette');
    check(saves.every(patch => !('viewer_theme' in patch || 'language' in patch)), 'isolated patch');

    const previousAnchor = find(anchor);
    root.render(<Workspace key="reopen" />);
    await until(() => find(anchor) !== previousAnchor && html.dataset.appBackground === 'grid', 'restore after remount');
    await click(anchor);
    check(find(slider)?.value === '87' && find('[name="app_top_glow"]')?.value === '120', 'persist controls');
    fail = true;
    await select('sunset');
    await until(() => errors.length === 1 && html.dataset.appBackground === 'grid', 'failed save rollback');
    fail = false;
    await click('.ui-palette-header button');
    check(JSON.stringify(workspaceAppearance(stored)) === JSON.stringify(workspaceAppearance()), 'reset appearance');
    check(!html.hasAttribute('data-app-backdrop') && stored.viewer_theme === 'night', 'restore flat background only');
    find('.app-content').dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
    await until(() => !find(menu), 'outside click');
    await click('.ui-palette + button');
    check(html.dataset.appMode === 'dark' && stored.app_color_mode === 'dark', 'quick toggle');
    root.unmount();
    await wait();
    check(!html.dataset.appMode && !html.dataset.appStyle && !html.style.getPropertyValue('--app-top-glow'), 'cleanup');
};
