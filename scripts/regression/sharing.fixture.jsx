import React from 'react';
import { createRoot } from 'react-dom/client';
import { translate } from '../../src/utils/i18n';
import { useConfig } from '../../src/hooks/useConfig';
import SharingTab from '../../src/tabs/SharingTab';
import '../../src/styles/global.css';
import '../../src/styles/AppAppearance.css';
import { check, click, fill, find, until, wait } from './rendererActions';

window.runTest = async () => {
    const root = createRoot(find('#root'));
    const config = { webdav_username: 'demo', webdav_password: 'example', web_port: 8082, untouched: 7 };
    const addresses = [{ address: '192.0.2.10' }, { address: '192.0.2.20' }];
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
        getReadiveStatus: async () => ({
            running: false, devices: [], jobs: [], libraries: [], interfaces: addresses,
        }),
    };
    function App(props) {
        const { config, saveConfig, reloadConfig } = useConfig();
        if (!config) return null;
        return <SharingTab {...props} config={config} t={(key, values) => translate(key, 'ko', values)}
            saveConfig={saveConfig} reloadConfig={reloadConfig} />;
    }
    const render = (isActive, attentionRequest) => root.render(<App isActive={isActive} attentionRequest={attentionRequest} />);
    const button = key => `.sharing-protocol:has(#${key}-port) .sharing-btn-toggle`;
    const tls = () => find('#sharing-https-enabled');
    const pw = () => find('#webdav-password');
    render(true);
    await until(() => pending, 'initial status');
    check(find(button('opds')).disabled, 'unknown state');
    publish({ status: structuredClone(status), protocol: 'OPDS', message: 'started' });
    pending({ ...status, OPDS: { running: false } });
    await until(() => find('#opds-url').value === 'https://192.0.2.10:8443/opds', 'late response');
    check(tls().disabled && find('#opds-port').disabled && !find('#web-port').disabled, 'protocol locks');
    await click('.sharing-protocol .sharing-btn-copy');
    check(copied === find('#opds-url').value, 'copy URL');
    await fill('#sharing-server-address', addresses[1].address);
    check(find('#opds-url').value.includes('192.0.2.20'), 'validated address');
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
    check(!tls().checked, 'failed HTTPS save');
    rejectSave = false;
    const count = statusCount;
    render(false);
    await wait();
    render(true, {});
    await until(() => find('.sharing-workspace.is-direct') && statusCount > count, 'request connection');
    check(!find('.readive-qr-card') && subscriptions === 1 && config.untouched === 7, 'independent connection state');
    await click('.sharing-switch');
    check(find('.sharing-services') && find('.sharing-log-console').textContent.includes('started'), 'return');
    root.unmount();
    check(subscriptions === 0, 'unsubscribe');
};
