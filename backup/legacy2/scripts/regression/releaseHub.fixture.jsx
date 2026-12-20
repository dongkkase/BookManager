import React from 'react';
import { createRoot } from 'react-dom/client';
import { setLanguage, translate } from '../../src/utils/i18n';
import { useReleaseUpdates } from '../../src/hooks/useReleaseUpdates';
import { canLeaveForGuide, useGuideGuard } from '../../src/hooks/useGuideGuard';
import { ReleaseTab } from '../../src/tabs/ReleaseTab';
import { UpdateDialog } from '../../src/components/UpdateDialog';
import { resolveUpdateInfo } from '../../src/updatePolicy';
import { check, click, fill, find, until, wait } from './rendererActions';
import '../../src/styles/global.css';
import '../../src/styles/AppAppearance.css';
import '../../src/styles/Workspace.css';

window.runTest = async () => {
    const root = createRoot(find('#root'));
    document.documentElement.dataset.appMode = 'dark';
    setLanguage('ko');
    const t = (key, params) => translate(key, 'ko', params);
    const base = Date.now();
    let now = base;
    let calls = 0;
    let dirty = true;
    let complete;
    let choice;
    let response;
    const focus = () => window.dispatchEvent(new Event('focus'));
    const progress = () => find('.release-actions button').disabled;
    const request = () => new Promise(resolve => { calls++; complete = resolve; });
    window.electronAPI = { getReleases: request };
    Date.now = () => now;
    let model;
    function Panel() {
        model = useReleaseUpdates();
        const info = resolveUpdateInfo('3.9', model.result);
        useGuideGuard(() => dirty);
        return <ReleaseTab t={t} isActive releases={model.releases} appVersion="3.9"
            updateInfo={info} loading={model.loading} loadError={model.error}
            refreshing={model.refreshing} onRefresh={model.refreshNow} unread={model.unread}
            onChoose={item => { if (canLeaveForGuide()) choice = item; }}
            onViewed={model.markViewed} />;
    }
    root.render(<React.StrictMode><Panel /></React.StrictMode>);
    await until(() => complete, 'Initial release query');
    check(calls === 1, 'Repeated lookup on mount');
    complete({ error: 'unavailable' });
    await until(() => find('.release-placeholder'), 'Offline state');
    now += 299999;
    focus();
    check(calls === 1, 'Early refresh');
    now++;
    focus();
    focus();
    model.refreshNow();
    await until(progress, 'Focus refresh');
    check(calls === 2, 'Duplicate request');
    complete([]);
    await until(() => find('.release-placeholder p')?.innerText === t('workspace.releaseEmpty'), 'Empty results');
    await click('.release-placeholder button');
    const releases = Array.from({ length: 10 }, (_, i) => ({
        id: String(i + 1), publishedAt: new Date(now - i * 86400000).toISOString(),
        tag: 'v3.' + (20 - i) + '.0', body: '## 메타데이터 관리\n' + '- 항목\n  - 설명\n'.repeat(16),
    }));
    complete({ releases });
    await until(() => find('.release-destination') && !progress(), 'Loaded releases');
    await click('.release-version-link:last-child');
    await until(() => find('.release-version-link:last-child[aria-current]'), 'Active version');
    await wait(850);
    const currentVersion = getComputedStyle(find('.release-version-link[aria-current]'));
    const textColor = getComputedStyle(find('.release-tab')).color;
    check(currentVersion.color === textColor && currentVersion.borderLeftWidth === '0px', 'neutral version selection');
    check(getComputedStyle(find('.release-card-title')).color === textColor, 'neutral version title');
    check(getComputedStyle(find('.release-actions > span')).color === textColor, 'neutral available version');
    const scroller = find('.release-scroll-area');
    const offset = scroller.scrollTop;
    check(offset > 0, 'Article did not scroll');
    await click('.release-hub-nav button:nth-child(2)');
    check(document.querySelectorAll('.guide-results dl div').length >= 150, 'Missing shortcuts');
    await click('.guide-platform button:nth-child(2)');
    await fill('.guide-search input', 'Ctrl + K');
    await until(() => document.querySelectorAll('.guide-results dl div').length === 2, 'Editor and main keyboard contexts');
    await click('.release-hub-nav button:nth-child(3)');
    await click('.guide-actions button');
    check(!choice, 'Help ignored unsaved draft');
    dirty = false;
    await click('.guide-actions button');
    check(choice.type === 'setting' && choice.target === 'folder', 'Help destination');
    await click('.guide-actions button:last-child');
    check(Math.abs(scroller.scrollTop - offset) < 2, 'Help lost the reading offset');
    await click('.release-actions button');
    complete({ releases: [null] });
    await until(() => find('.release-error') && !progress(), 'Refresh failure');
    check(document.querySelectorAll('.release-card').length === 10, 'Lost last successful response');
    await click('.release-destination');
    check(choice.target === 'metadata' && choice.fromGuide && !choice.paths, 'Unsafe destination');
    const info = resolveUpdateInfo('3.9', releases);
    const prompt = (phase, error) => root.render(<UpdateDialog t={t}
        request={{ phase, version: '3.9', info, defaultChoice: 'no', error }}
        onAnswer={value => { response = value; }} />);
    const escape = () => window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', cancelable: true }));
    prompt('confirm');
    await until(() => document.activeElement.matches('.update-window .btn-secondary'), 'Default decline');
    check(getComputedStyle(find('.update-version b')).color === textColor, 'neutral version in dialog');
    escape();
    check(response === 'no', 'Escape accepted update');
    response = '';
    prompt('preparing');
    await until(() => find('.update-window progress'), 'Preparing indicator');
    escape();
    check(!response && !find('.update-window progress').hasAttribute('value'), 'Fictitious progress or false cancel');
    prompt('confirm', { code: 'NOT_PACKAGED' });
    await until(() => find('.update-window [role="alert"]')?.innerText === t('msg_update_not_packaged'), 'Update failure');
    await click('.update-window .btn-primary');
    check(response === 'yes', 'Explicit confirmation');
    prompt('waiting');
    await wait();
    check(!find('.update-window .btn-primary'), 'Duplicate install possible');
    root.unmount();
    now += 900000;
    focus();
    check(calls === 4, 'Refresh listener remained after close');
};
