import React, { useEffect, useRef, useState } from 'react';
import { FaIcon } from '../components/FaIcon';
import { UiIcon } from '../components/UiIcon';
import { ReadiveConnectionPanel } from '../components/ReadiveConnectionPanel';
import { useSharingServers } from '../hooks/useSharingServers';
import { connectionUrl, sharingProtocols } from '../sharingWorkspace';
import '../styles/SharingTab.css';

function SharingLog({ logs, t, active }) {
    const consoleRef = useRef(null);
    const follow = useRef(true);
    useEffect(() => {
        const box = consoleRef.current;
        if (active && follow.current && box) box.scrollTop = box.scrollHeight;
    }, [logs, active]);
    const omitted = (logs[0]?.id ?? 1) - 1;
    return (
        <section className="sharing-log-card" aria-labelledby="sharing-log-title">
            <header>
                <h2 id="sharing-log-title">{t('tab_sharing_log_title')}</h2>
                <small>{logs.length.toLocaleString()}</small>
            </header>
            <div
                ref={consoleRef} className="sharing-log-console" role="log" tabIndex={0}
                aria-label={t('tab_sharing_log_title')}
                onScroll={({ currentTarget: box }) => {
                    follow.current = box.scrollHeight - box.clientHeight - box.scrollTop < 12;
                }}
            >
                {omitted > 0 && <p>{t('workspace.sharingHiddenLogs', [omitted.toLocaleString()])}</p>}
                {!logs.length && <p>{t('tab_sharing_log_ready')}</p>}
                {logs.map(log => (
                    <div className={log.type === 'ERROR' ? 'sharing-log-error' : ''} key={log.id}>
                        <time>{log.time}</time>
                        <span>{log.message}</span>
                    </div>
                ))}
            </div>
        </section>
    );
}

function ServerCard({ protocol, model, t }) {
    const { name, key } = protocol;
    const state = model.status?.[name];
    const running = Boolean(state?.running);
    const busy = model.busy[name];
    const port = model.portInput(protocol);
    const url = connectionUrl(name, model.address, port.value, running ? state.secure : model.https);
    const label = t(running ? 'tab_sharing_turn_off' : 'tab_sharing_turn_on', { protocol: name });
    const statusLabel = model.unavailable ? 'workspace.sharingUnknown'
        : busy || !model.status ? 'tab_sharing_processing' : running ? 'workspace.sharingRunning' : 'workspace.sharingStopped';
    return (
        <section className="sharing-protocol" aria-labelledby={`${key}-title`} aria-busy={Boolean(busy)}>
            <header>
                <div>
                    <h2 id={`${key}-title`}>
                        <UiIcon name={protocol.icon} size={19} />
                        {t(`tab_sharing_${key}_title`)}
                    </h2>
                    <p className="sharing-desc">{t(protocol.description)}</p>
                </div>
                <span className={`sharing-state${running && !model.disabled ? ' is-running' : ''}`} role="status">{t(statusLabel)}</span>
            </header>
            <div className="sharing-url">
                <input id={`${key}-url`} aria-label={name + ' URL'} value={url} readOnly />
                <button type="button" className="sharing-btn-copy" onClick={() => model.copy(url)}
                    disabled={model.disabled || !port.value || model.busy.address}
                    aria-label={name + ' ' + t('tab_sharing_copy')} title={t('tab_sharing_copy')}>
                    <UiIcon name="Copy" />
                </button>
            </div>
            {name === 'WebDAV' && (
                <fieldset className="sharing-credentials-row">
                    <legend>{t('workspace.sharingAccount')}</legend>
                    <label>
                        {t('tab_sharing_webdav_id')}
                        <input id="webdav-id" type="text" autoComplete="off" spellCheck={false}
                            {...model.credential('webdav_username', 'user')} />
                    </label>
                    <label>
                        {t('tab_sharing_webdav_pw')}
                        <span className="sharing-password">
                            <input id="webdav-password" type={model.passwordVisible ? 'text' : 'password'}
                                autoComplete="off" spellCheck={false} {...model.credential('webdav_password', '1234')} />
                            <button type="button" className="sharing-btn-pw-eye"
                                disabled={running || model.disabled || busy}
                                aria-pressed={model.passwordVisible}
                                aria-label={t(model.passwordVisible ? 'secret_hide' : 'secret_show')}
                                onClick={() => model.setPasswordVisible(current => !current)}>
                                <FaIcon name={model.passwordVisible ? 'eye' : 'eyeSlash'} />
                            </button>
                        </span>
                    </label>
                </fieldset>
            )}
            <div className="sharing-row">
                <label htmlFor={`${key}-port`}>{t('tab_sharing_port')}</label>
                <input id={`${key}-port`} type="number" className="sharing-input-num" min="1024" max="65535" {...port} />
                <button type="button" className={`sharing-btn-toggle${running ? ' running' : ''}`}
                    onClick={() => model.toggle(protocol)}
                    disabled={model.disabled || busy || model.busy.address || model.busy.https}>
                    {busy ? t('tab_sharing_processing') : label}
                </button>
            </div>
        </section>
    );
}

function SharingNetwork({ model, t }) {
    const { address, status, disabled, busy, https } = model;
    const addresses = status?.addresses || [];
    const locked = disabled || Object.values(busy).some(Boolean);
    return (
        <section className="sharing-network" aria-labelledby="sharing-network-title">
            <h2 id="sharing-network-title">{t('workspace.sharingNetwork')}</h2>
            <label className="sharing-address" htmlFor="sharing-server-address">
                {t('tab_sharing_server_address')}
                <select
                    id="sharing-server-address" className="sharing-input-select"
                    value={address} onChange={event => model.changeAddress(event.target.value)} disabled={locked}
                >
                    {!addresses.some(item => item.address === address) && <option value={address}>{address}</option>}
                    {addresses.map(item => (
                        <option key={item.address} value={item.address}>
                            {item.name && item.name !== item.address ? item.name + ' · ' : ''}{item.address}
                        </option>
                    ))}
                </select>
            </label>
            <p className="sharing-desc">{t('workspace.sharingAddressInfo')}</p>
            <label className="sharing-option-row" htmlFor="sharing-https-enabled">
                <input id="sharing-https-enabled" type="checkbox" checked={https}
                    onChange={event => model.changeHttps(event.target.checked)}
                    disabled={locked || model.running} />
                <span>{t('tab_sharing_https_enabled')}</span>
            </label>
            <p className="sharing-desc">{t('tab_sharing_https_desc')}</p>
            <p className="sharing-port-note"><UiIcon name="Info" />{t('tab_sharing_port_desc')}</p>
        </section>
    );
}

function SharingTab({ config, saveConfig, reloadConfig, t, showToast, attentionRequest = null, isActive = true }) {
    const model = useSharingServers({ config, saveConfig, reloadConfig, isActive, t, showToast });
    const [direct, setDirect] = useState(Boolean(attentionRequest));
    const lastRequest = useRef(attentionRequest);
    const surface = useRef(null);
    useEffect(() => {
        if (attentionRequest && isActive && attentionRequest !== lastRequest.current) {
            lastRequest.current = attentionRequest;
            setDirect(true);
        }
    }, [isActive, attentionRequest]);
    useEffect(() => {
        if (surface.current) surface.current.scrollTop = 0;
        model.setPasswordVisible(false);
    }, [direct, model.setPasswordVisible]);

    return (
        <div ref={surface} className="sharing-tab">
            <div className={`sharing-workspace${direct ? ' is-direct' : ''}`}>
                <header className="sharing-header">
                    <div>
                        <h1>{t(direct ? 'readive.title' : 'tab_sharing')}</h1>
                        <p className="sharing-desc">{t(direct ? 'readive.description' : 'workspace.sharingIntro')}</p>
                    </div>
                    <button type="button" className="sharing-switch" onClick={() => setDirect(current => !current)}>
                        {direct ? <UiIcon name="Server" /> : <FaIcon name="link" />}
                        {t(direct ? 'tab_sharing' : 'readive.title')}
                    </button>
                </header>
                {!direct && model.unavailable && (
                    <div className="sharing-server-error" role="alert">
                        <UiIcon name="AlertTriangle" />
                        {t('workspace.sharingUnavailable')}
                        <button type="button" onClick={model.refresh}>{t('workspace.sharingRetry')}</button>
                    </div>
                )}
                <div className="sharing-content">
                    <div hidden={!direct} className="sharing-direct">
                        <ReadiveConnectionPanel t={t} config={config} saveConfig={saveConfig}
                            variant="sharing" attentionRequest={attentionRequest} isActive={isActive && direct} />
                    </div>
                    {!direct && (
                        <div className="sharing-services">
                            {sharingProtocols.map(protocol => (
                                <ServerCard key={protocol.key} protocol={protocol} model={model} t={t} />
                            ))}
                        </div>
                    )}
                    <aside>
                        {!direct && <SharingNetwork model={model} t={t} />}
                        <SharingLog logs={model.logs} t={t} active={isActive} />
                    </aside>
                </div>
            </div>
        </div>
    );
}

export { SharingTab };
export default SharingTab;
