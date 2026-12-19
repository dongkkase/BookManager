import React from 'react';
import { createRoot } from 'react-dom/client';
import { translate } from '../../src/utils/i18n';
import { useConfig } from '../../src/hooks/useConfig';
import SharingTab from '../../src/tabs/SharingTab';
import '../../src/styles/global.css';
import '../../src/styles/App.css';
import '../../src/styles/AppAppearance.css';
import { check, click, fill, find, press, until, wait } from './rendererActions';

window.runTest = async () => {
    const root = createRoot(find('#root'));
    const config = { webdav_username: 'demo', webdav_password: 'example', web_port: 8082, untouched: 7 };
    const addresses = [{ address: '192.0.2.10' }, { address: '192.0.2.20' }];
    const connection = {
        running: false, devices: [{ id: 'sample', name: 'Tablet' }], jobs: [], interfaces: addresses,
        libraries: [{ id: 'library', path: '/demo/books', name: 'Books' }],
    };
    config.readive_address = '192.0.2.51';
    let countQueries = 0;
    const status = {
        localIp: addresses[0].address, addresses, OPDS: { running: true, secure: true, port: 8443 },
        Web: { running: false }, WebDAV: { running: false },
    };
    let publish;
    let pending;
    let rejectStatus;
    let rejectStop;
    let rejectSave;
    let statusCount = 0;
    let subscriptions = 0;
    const starts = [];
    const stops = [];
    let copied;
    Object.defineProperty(navigator, 'clipboard', { value: { writeText: text => { copied = text; } } });
    window.electronAPI = {
        getConfig: async () => ({ ...config }),
        saveConfig: async changes => {
            if (rejectSave) throw new Error('simulated');
            Object.assign(config, changes);
            return { ...config };
        },
        getServerStatus: async () => {
            statusCount++;
            if (statusCount === 1) return new Promise(resolve => { pending = resolve; });
            if (rejectStatus) throw new Error('offline');
            return structuredClone(status);
        },
        setServerAddress: async address => {
            config.sharing_server_address = status.localIp = address;
            return { address, status: structuredClone(status) };
        },
        onServerLog: callback => {
            subscriptions++;
            publish = callback;
            return () => { subscriptions--; };
        },
        startServer: async (name, options) => {
            starts.push([name, options]);
            await wait();
            status[name] = { port: options.port, secure: options.https, running: true };
            return { running: true, port: options.port };
        },
        stopServer: async name => {
            if (rejectStop) throw new Error('busy');
            stops.push(name);
            status[name] = { running: false };
            return { running: false };
        },
        getReadiveStatus: async () => structuredClone(connection),
        getLibraryScanStates: async paths => {
            countQueries++;
            return paths.map(libraryPath => ({ libraryPath, indexedCount: 35091 }));
        },
        startReadiveServer: async ({ address, port }) => {
            Object.assign(connection, { running: true, address, port, pairing: {
                qrDataUrl: 'data:image/svg+xml,' + encodeURIComponent('<svg width="128" height="128" xmlns="http://www.w3.org/2000/svg"><rect width="128" height="128"/></svg>'),
            } });
        },
        stopReadiveServer: async () => { connection.running = false; },
    };
    function App(props) {
        const { config, saveConfig, reloadConfig } = useConfig();
        if (!config) return null;
        return <SharingTab {...props} config={config} t={(key, values) => translate(key, 'ko', values)}
            saveConfig={saveConfig} reloadConfig={reloadConfig} />;
    }
    const render = (isActive, attentionRequest) => root.render(<App isActive={isActive} attentionRequest={attentionRequest} />);
    const button = key => `.sharing-protocol:has(#${key}-port) .sharing-btn-toggle`;
    const openAddressMenu = async selector => {
        const trigger = find(selector);
        await click(selector);
        const menu = document.getElementById(trigger.getAttribute('aria-controls'));
        const radius = getComputedStyle(document.documentElement).getPropertyValue('--dropdown-radius').trim();
        check(menu?.matches('.folder-list-menu[role="menu"]') && radius === '10px'
            && getComputedStyle(menu).borderRadius === radius, 'common list menu');
        const selected = menu.querySelector('[role="menuitemradio"][aria-checked="true"]');
        check(selected?.dataset.value === trigger.dataset.value && selected.querySelector('.ui-icon'), 'selected address');
        check(document.activeElement === selected, 'selected address focus');
        return menu;
    };
    const tls = () => find('#sharing-https-enabled');
    const pw = () => find('#webdav-password');
    render(true);
    await until(() => pending, 'initial status');
    check(find(button('opds')).disabled, 'unknown state');
    publish({ status: structuredClone(status), protocol: 'OPDS', message: 'started' });
    pending({ ...status, OPDS: { running: false } });
    await until(() => find('#opds-url').value === 'https://192.0.2.10:8443/opds', 'late response');
    check(tls().disabled && find('#opds-port').disabled && !find('#web-port').disabled, 'protocol locks');
    check(tls().role === 'switch' && tls().getAttribute('aria-checked') === 'true', 'running HTTPS switch');
    check(tls().offsetWidth === 40 && tls().offsetHeight === 24 && tls().firstElementChild.offsetWidth === 16, 'shared switch style');
    await click('.sharing-network-help');
    check(!find('#sharing-network-notes').hidden, 'network help');
    await click('.sharing-network-help');
    check(find('#sharing-network-notes').hidden, 'close network help');
    await click('.sharing-protocol .sharing-btn-copy');
    check(copied === find('#opds-url').value, 'copy URL');
    await openAddressMenu('#sharing-server-address');
    press(document.activeElement, 'ArrowDown');
    check(document.activeElement.dataset.value === addresses[1].address, 'next server address');
    press(document.activeElement, 'Escape');
    await until(() => document.activeElement === find('#sharing-server-address'), 'return to address control');
    check(!config.sharing_server_address, 'escape keeps server address');
    await openAddressMenu('#sharing-server-address');
    press(document.activeElement, 'Enter');
    await wait();
    check(!config.sharing_server_address, 'selecting the current address does not write settings');
    await openAddressMenu('#sharing-server-address');
    press(document.activeElement, 'End');
    press(document.activeElement, 'Enter');
    await until(() => config.sharing_server_address === addresses[1].address
        && find('#opds-url').value.includes(addresses[1].address)
        && find('#sharing-server-address').dataset.value === addresses[1].address, 'validated keyboard address change');
    rejectStop = true;
    await click(button('opds'));
    check(find('#opds-port').disabled, 'stop failure keeps running server');
    rejectStatus = true;
    await click(button('opds'));
    check(find('.sharing-server-error') && find(button('web')).disabled, 'unavailable status');
    rejectStop = rejectStatus = false;
    await click('.sharing-server-error button');
    await click(button('opds'));
    check(!tls().disabled && stops.length === 1, 'unlock after last stop');
    await fill('#web-port', '99999');
    check(find('#web-port').value === '99999', 'draft port');
    find('#web-port').dispatchEvent(new FocusEvent('focusout', { bubbles: true }));
    await until(() => find('#web-port').value === '65535' && config.web_port === 65535, 'port limits');
    await fill('#webdav-password', 'first');
    await fill('#webdav-password', 'second');
    await click('.sharing-btn-pw-eye');
    check(pw().type === 'text', 'reveal');
    const start = find(button('webdav'));
    start.click();
    start.click();
    await until(() => pw().disabled && starts.length === 1, 'start once');
    check(pw().type === 'password' && starts[0][1].password === 'second', 'mask and start with latest credential');
    check(!find('.sharing-log-console').textContent.includes('second'), 'no password log');
    await until(() => !start.disabled, 'started');
    await click(button('webdav'));
    rejectSave = true;
    await click('#sharing-https-enabled');
    check(tls().getAttribute('aria-checked') === 'false', 'failed HTTPS save');
    rejectSave = false;
    await click('#sharing-https-label');
    await until(() => config.sharing_https_enabled && tls().getAttribute('aria-checked') === 'true', 'HTTPS enabled');
    await click('#sharing-https-enabled');
    await until(() => !config.sharing_https_enabled && tls().getAttribute('aria-checked') === 'false', 'HTTPS disabled');
    const count = statusCount;
    const addressMenu = await openAddressMenu('#sharing-server-address');
    render(false);
    await until(() => !addressMenu.isConnected, 'leaving sharing closes the address menu');
    render(true, {});
    await until(() => find('.sharing-workspace.is-direct') && statusCount > count, 'request connection');
    await until(() => find('.readive-libraries li small')?.textContent === '35,091권', 'indexed library count');
    check(!find('.readive-qr-card') && subscriptions === 1 && config.untouched === 7, 'independent connection state');
    check(find('#readive-interface').dataset.value === addresses[0].address && !find('#readive-ip').offsetWidth, 'default to detected address');
    check(config.readive_address === '192.0.2.51', 'address fallback does not write config');
    const menu = await openAddressMenu('#readive-interface');
    menu.querySelector('[data-value=""]').click();
    await until(() => find('#readive-ip').offsetWidth, 'show manual address');
    check(find('#readive-ip').offsetWidth && find('.readive-sharing-panel .sharing-btn-toggle').disabled, 'manual address mode');
    const manual = await openAddressMenu('#readive-interface');
    manual.querySelector(`[data-value="${addresses[1].address}"]`).click();
    await until(() => !find('#readive-ip').offsetWidth, 'select detected address');
    await click('.readive-sharing-panel .sharing-btn-toggle');
    await until(() => find('.readive-pairing-qr') && !find('.readive-send').disabled, 'registered device and QR');
    check(find('#readive-port').disabled && find('#readive-interface').disabled, 'running interface lock');
    check(config.readive_address === addresses[1].address && countQueries === 1, 'only selected address saved, no index polling');
    await click('.readive-network-settings summary');
    check(find('.readive-network-content').textContent.includes(addresses[1].address), 'manual pairing instructions');
    await click('.readive-sharing-panel .sharing-btn-toggle');
    await until(() => !find('.readive-pairing-qr') && find('.readive-send').disabled, 'stopped connection');
    publish({ protocol: 'Web', message: 'earlier' });
    publish({ protocol: 'OPDS', type: 'ERROR', message: 'newest' });
    await until(() => find('.sharing-log-console > div')?.textContent.includes('newest'), 'latest log first');
    check(find('.sharing-log-console > div').classList.contains('sharing-log-error'), 'error log');
    await click('.sharing-switch');
    check(find('.sharing-services') && find('.sharing-log-console').textContent.includes('started'), 'return');
    root.unmount();
    check(subscriptions === 0, 'unsubscribe');
};
