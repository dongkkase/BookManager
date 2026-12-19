import React, { useEffect, useRef, useState } from 'react';
import { FaIcon } from '../components/FaIcon';
import { UiIcon } from '../components/UiIcon';
import { ReadiveConnectionPanel } from '../components/ReadiveConnectionPanel';
import { ReadiveTransferDialog } from '../components/ReadiveTransferDialog';
import { ToolbarSelect } from '../components/folder/ToolbarDropdown';
import { useSharingServers } from '../hooks/useSharingServers';
import { connectionUrl, networkAddressOptions, sharingProtocols } from '../sharingWorkspace';
import '../styles/SharingTab.css';

function SharingLog({ logs, t, active }) {
    const consoleRef = useRef(null);
    const follow = useRef(true);
    useEffect(() => {
        const box = consoleRef.current;
        if (active && follow.current && box) box.scrollTop = 0;
    }, [logs, active]);
    const omitted = (logs.at(-1)?.id ?? 1) - 1;
    return (
        <section className="sharing-log-card" aria-labelledby="sharing-log-title">
            <header>
                <h2 id="sharing-log-title">{t('tab_sharing_log_title')}</h2>
                <small className="sharing-state is-running">{t('workspace.sharingLogCount', [logs.length.toLocaleString()])}</small>
            </header>
            <div
                ref={consoleRef} className="sharing-log-console" role="log" tabIndex={0}
                aria-label={t('tab_sharing_log_title')}
                onScroll={({ currentTarget: box }) => {
                    follow.current = box.scrollTop < 12;
                }}
            >
                {!logs.length && <p>{t('tab_sharing_log_ready')}</p>}
                {logs.map(log => (
                    <div className={log.type === 'ERROR' ? 'sharing-log-error' : ''} key={log.id}>
                        <time>{log.time}</time>
                        <span>{log.message}</span>
                    </div>
                ))}
                {omitted > 0 && <p>{t('workspace.sharingHiddenLogs', [omitted.toLocaleString()])}</p>}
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
                <label htmlFor={`${key}-port`}>{t('workspace.sharingPort')}</label>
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

function SharingNetwork({ model, t, isActive }) {
    const { address, status, disabled, busy, https } = model;
    const addresses = status?.addresses || [];
    const addressLabel = t('tab_sharing_server_address');
    const locked = disabled || Object.values(busy).some(Boolean);
    const [showHelp, setShowHelp] = useState(false);
    return (
        <section className="sharing-network" aria-labelledby="sharing-network-title">
            <div className="sharing-network-heading">
                <h2 id="sharing-network-title">{t('workspace.sharingNetwork')}</h2>
                <button type="button" className="sharing-network-help" onClick={() => setShowHelp(value => !value)}
                    aria-expanded={showHelp} aria-controls="sharing-network-notes"
                    aria-label={t('workspace.sharingHelp')} data-tooltip={t('workspace.sharingHelp')}>
                    <UiIcon name="Info" size={16} />
                </button>
            </div>
            <div className="sharing-address">
                <label htmlFor="sharing-server-address">{addressLabel}</label>
                <ToolbarSelect
                    id="sharing-server-address" className="sharing-input-select"
                    label={addressLabel} menuTitle={addressLabel} align="end" chevron
                    options={networkAddressOptions(addresses, address)} value={address}
                    disabled={!isActive || locked}
                    onChange={next => {
                        if (next !== address) model.changeAddress(next);
                    }}
                />
            </div>
            <label className="sharing-option-row" htmlFor="sharing-https-enabled">
                <span>
                    <span id="sharing-https-label">{t('tab_sharing_https_enabled')}</span>
                    <small id="sharing-https-help" className="sharing-desc">{t('workspace.sharingHttpsHint')}</small>
                </span>
                <button id="sharing-https-enabled" type="button" role="switch" className="settings-provider-switch"
                    aria-checked={https} aria-labelledby="sharing-https-label" aria-describedby="sharing-https-help"
                    onClick={() => model.changeHttps(!https)} disabled={locked || Boolean(model.running)}>
                    <span aria-hidden="true" />
                </button>
            </label>
            <div id="sharing-network-notes" hidden={!showHelp}>
                <p>{t('workspace.sharingAddressInfo')}</p>
                <p>{t('tab_sharing_https_desc')}</p>
                <p>{t('tab_sharing_port_desc')}</p>
            </div>
        </section>
    );
}

function SharingTab({ config, saveConfig, reloadConfig, t, showToast, attentionRequest = null, isActive = true }) {
    const model = useSharingServers({ config, saveConfig, reloadConfig, isActive, t, showToast });
    const [direct, setDirect] = useState(Boolean(attentionRequest));
    const lastRequest = useRef(attentionRequest);
    const [transferPaths, setTransferPaths] = useState(null);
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

    const chooseTransferFiles = async () => {
        try {
            const paths = await window.electronAPI.selectFiles(t('readive.send'), []);
            if (Array.isArray(paths) && paths.length) setTransferPaths(paths);
        } catch {
            showToast?.(t('readive.action_failed'));
        }
    };

    return (
        <div ref={surface} className="sharing-tab">
            <div className={`sharing-workspace${direct ? ' is-direct' : ''}`}>
                <header className="sharing-header">
                    <div>
                        <h1>{t(direct ? 'readive.title' : 'tab_sharing')}</h1>
                        <p className="sharing-desc">{t(direct ? 'workspace.readiveIntro' : 'workspace.sharingIntro')}</p>
                    </div>
                    <button type="button" className="sharing-switch" onClick={() => setDirect(current => !current)}>
                        <UiIcon name={direct ? 'Server' : 'Smartphone'} size={16} />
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
                            variant="sharing" attentionRequest={attentionRequest} isActive={isActive && direct}
                            onTransfer={chooseTransferFiles} />
                    </div>
                    {!direct && (
                        <div className="sharing-services">
                            {sharingProtocols.map(protocol => (
                                <ServerCard key={protocol.key} protocol={protocol} model={model} t={t} />
                            ))}
                        </div>
                    )}
                    <aside>
                        {!direct && <SharingNetwork model={model} t={t} isActive={isActive} />}
                        <SharingLog logs={model.logs} t={t} active={isActive} />
                    </aside>
                </div>
            </div>
            {transferPaths && (
                <ReadiveTransferDialog paths={transferPaths} t={t} onClose={() => setTransferPaths(null)}
                    onOpenSharing={() => setTransferPaths(null)} />
            )}
        </div>
    );
}

export { SharingTab };
export default SharingTab;
