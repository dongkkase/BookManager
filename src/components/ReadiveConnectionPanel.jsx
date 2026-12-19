import React, { useCallback, useEffect, useRef, useState } from 'react';
import { UiIcon } from './UiIcon';
import { ToolbarSelect } from './folder/ToolbarDropdown';
import { normalizeLibraryKey } from '../folderLibraryStatus';
import { formatReadiveBytes } from '../readiveTransferPolicy';
import { networkAddressOptions } from '../sharingWorkspace';
import { isMotionReduced, subscribeMotionPreference } from '../motionPolicy';
import '../styles/ReadiveTransfer.css';

export function useReadiveStatus(isActive = true) {
    const [status, setStatus] = useState({ running: false, devices: [], jobs: [], interfaces: [] });
    const [error, setError] = useState(false);
    const [statusLoaded, setStatusLoaded] = useState(false);
    const version = useRef(0);
    const refresh = useCallback(async () => {
        const current = ++version.current;
        try {
            const result = await window.electronAPI?.getReadiveStatus?.();
            if (!result) throw new Error('readive-unavailable');
            if (current === version.current) {
                setStatus(result);
                setError(false);
            }
            return result;
        } catch (error) {
            if (current === version.current) setError(true);
            throw error;
        } finally {
            if (current === version.current) setStatusLoaded(true);
        }
    }, []);
    useEffect(() => {
        if (!isActive) {
            setStatusLoaded(false);
            return;
        }
        let active = true;
        let timer;
        const poll = async () => {
            await refresh().catch(() => {});
            if (active) timer = window.setTimeout(poll, 2000);
        };
        poll();
        return () => {
            active = false;
            version.current++;
            window.clearTimeout(timer);
        };
    }, [isActive, refresh]);
    return { status, refresh, statusError: error, statusLoaded };
}

export function ReadiveJobs({ jobs = [], devices = [], t, onCancel, busy = false, showDestination = false, showTitle = true }) {
    if (!jobs.length) return null;
    return (
        <div className="readive-jobs">
            {showTitle && <h3>{t('readive.jobs')}</h3>}
            {jobs.map(job => {
                const total = job.summary?.files ?? job.fileCount ?? 0;
                const received = job.receivedEntryIds?.length ?? job.completedFileIds?.length ?? 0;
                const terminal = ['completed', 'cancelled', 'failed'].includes(job.status);
                return (
                    <div className="readive-job" data-status={job.status} key={job.id}>
                        <div>
                            <strong>{devices.find(device => device.id === job.deviceId)?.name || t('readive.device')}</strong>
                            <span> · {t(job.status === 'failed' ? 'readive.job_failed' : `readive.status_${job.status}`)}</span>
                            <div className="readive-job-origin">
                                {t(job.origin === 'mobile-browse' ? 'readive.mobile_requested' : 'workspace.readivePush')}
                                {showDestination && job.destination?.name && <> · {job.destination.name}</>}
                            </div>
                            {job.title && <div className="readive-job-title" title={job.title}>{job.title}</div>}
                            <div>{t('readive.progress', { received, total })} · {formatReadiveBytes(job.summary?.bytes ?? job.totalBytes)}</div>
                            {Boolean(job.failedEntryIds?.length) && <div role="alert">{t('readive.failed_count', { count: job.failedEntryIds.length })}</div>}
                        </div>
                        {!terminal && <button type="button" disabled={busy} onClick={() => onCancel(job.id)}>{t('btn_cancel')}</button>}
                        <progress value={received} max={Math.max(1, total)} aria-label={t('readive.progress', { received, total })} />
                    </div>
                );
            })}
        </div>
    );
}

function ReadiveLibraries({ libraries, t }) {
    const [counts, setCounts] = useState(new Map());
    // Status polling replaces the arrays. Only query the index when the library paths change.
    const pathsKey = JSON.stringify(libraries.map(library => library.path).filter(Boolean));
    useEffect(() => {
        let current = true;
        const paths = JSON.parse(pathsKey);
        if (!paths.length || !window.electronAPI?.getLibraryScanStates) return;
        const load = async () => {
            try {
                const states = await window.electronAPI.getLibraryScanStates(paths);
                if (!current || !Array.isArray(states)) return;
                const next = new Map();
                for (const state of states) {
                    const count = state.indexedCount ?? state.fileCount;
                    if (Number.isInteger(count) && count >= 0) {
                        next.set(normalizeLibraryKey(state.libraryPath || state.library_path), count);
                    }
                }
                setCounts(next);
            } catch {
                if (current) setCounts(new Map());
            }
        };
        void load();
        return () => { current = false; };
    }, [pathsKey]);

    return (
        <section className="readive-libraries">
            <h3>{t('readive.shared_libraries')}</h3>
            {libraries.length ? (
                <ul>
                    {libraries.map(library => {
                        const count = counts.get(normalizeLibraryKey(library.path));
                        return (
                            <li key={library.id} title={library.path}>
                                <UiIcon name="Folder" size={16} />
                                <span>{library.name}</span>
                                {count != null && <small>{t('workspace.readiveBookCount', [count.toLocaleString()])}</small>}
                            </li>
                        );
                    })}
                </ul>
            ) : <p className="sharing-desc">{t('readive.no_libraries')}</p>}
        </section>
    );
}

export function ReadiveConnectionPanel({ t, config, saveConfig, variant = 'default', attentionRequest = null, isActive = true, onTransfer }) {
    const sharing = variant === 'sharing';
    const { status, refresh, statusError, statusLoaded } = useReadiveStatus(isActive);
    const [address, setAddress] = useState(null);
    const [manual, setManual] = useState(false);
    const [port, setPort] = useState(null);
    const panelRef = useRef(null);
    const [busy, setBusy] = useState(false);
    const busyRef = useRef(false);
    const [error, setError] = useState('');
    const [revokeId, setRevokeId] = useState('');
    const [attentionVisible, setAttentionVisible] = useState(false);
    const consumedAttentionRef = useRef(null);
    const attentionCancelRef = useRef(null);
    const interfaces = (status.interfaces || []).filter(item => item.address);
    const preferred = interfaces.find(item => item.address === (address ?? config?.readive_address));
    const selectedAddress = status.running ? status.address || ''
        : manual ? address : preferred?.address || interfaces[0]?.address || '';
    const selectedPort = status.running ? status.port : port ?? config?.readive_port ?? 19421;
    const availableAddress = interfaces.some(item => item.address === selectedAddress);
    const addressLabel = t('workspace.readiveIp');
    const addressOptions = networkAddressOptions(interfaces, status.running ? selectedAddress : null);
    addressOptions.push({ value: '', label: t(interfaces.length ? 'readive.manual_address' : 'readive.no_interface') });
    const portNumber = Number(selectedPort);
    const validPort = /^\d+$/.test(selectedPort) && portNumber >= 1024 && portNumber <= 65535;
    const fieldsDisabled = busy || status.running || !statusLoaded || statusError;
    const pairing = statusLoaded && status.running && !statusError ? status.pairing : null;
    const known = statusLoaded && !statusError;
    const libraries = known ? status.libraries?.filter(library => library.shared !== false) ?? [] : [];

    useEffect(() => {
        if (!isActive || !status.devices?.some(device => device.id === revokeId)) setRevokeId('');
    }, [isActive, status.devices, revokeId]);

    const stopAttention = useCallback(() => {
        attentionCancelRef.current?.();
        attentionCancelRef.current = null;
        setAttentionVisible(false);
    }, []);

    useEffect(() => {
        stopAttention();
        if (!sharing || !isActive || !attentionRequest || !statusLoaded || statusError) return;
        if (consumedAttentionRef.current === attentionRequest) return;
        consumedAttentionRef.current = attentionRequest;
        if (status.running || busy) return;

        let frame;
        let timer;
        let attentionShown = false;
        const unsubscribeMotion = subscribeMotionPreference(() => {
            if (attentionShown && isMotionReduced()) {
                panelRef.current?.scrollIntoView({ block: 'nearest', behavior: 'instant' });
            }
        });
        frame = window.requestAnimationFrame(() => {
            frame = window.requestAnimationFrame(() => {
                attentionShown = true;
                setAttentionVisible(true);
                panelRef.current?.scrollIntoView({
                    block: 'nearest',
                    behavior: isMotionReduced() ? 'instant' : 'smooth',
                });
                timer = window.setTimeout(() => {
                    attentionShown = false;
                    setAttentionVisible(false);
                }, 3600);
            });
        });
        const cancel = () => {
            unsubscribeMotion();
            window.cancelAnimationFrame(frame);
            window.clearTimeout(timer);
        };
        attentionCancelRef.current = cancel;
        return () => {
            cancel();
            if (attentionCancelRef.current === cancel) attentionCancelRef.current = null;
        };
    }, [attentionRequest, sharing, isActive, statusLoaded, statusError, status.running, busy, stopAttention]);

    const run = async operation => {
        if (busyRef.current) return;
        stopAttention();
        busyRef.current = true;
        setBusy(true);
        setError('');
        try {
            await operation();
        } catch {
            setError(t('readive.action_failed'));
        } finally {
            try {
                await refresh();
            } catch {
                setError(t('readive.action_failed'));
            }
            busyRef.current = false;
            setBusy(false);
        }
    };

    const toggleConnection = async () => {
        if (status.running) {
            await window.electronAPI.stopReadiveServer();
            return;
        }
        await window.electronAPI.startReadiveServer({ address: selectedAddress, port: portNumber });
        if (config?.readive_address === selectedAddress && config?.readive_port === portNumber) return;
        try {
            await saveConfig?.({ readive_address: selectedAddress, readive_port: portNumber });
        } catch (error) {
            setError(t('config_save_failed', { msg: error.message }));
        }
    };

    return (
        <section ref={panelRef} className={sharing ? `sharing-groupbox readive-sharing-panel${attentionVisible ? ' is-connection-attention' : ''}` : 'readive-panel'} aria-labelledby="readive-connection-title">
            <div className="readive-connection-layout">
                <section className="readive-connection-details">
                    <header className="sharing-groupbox-title">
                        <h2 id="readive-connection-title">{t(sharing ? 'readive.pair_title' : 'readive.title')}</h2>
                        <button
                            type="button"
                            className={sharing ? `sharing-btn-toggle${status.running ? ' running' : ''}` : undefined}
                            disabled={busy || !statusLoaded || (!status.running && (statusError || !availableAddress || !validPort))}
                            onClick={() => run(toggleConnection)}
                        >
                            {t(busy ? 'tab_sharing_processing' : status.running ? 'readive.stop' : 'readive.start')}
                        </button>
                    </header>
                    <div className="readive-pairing">
                        {pairing?.qrDataUrl ? (
                            <div className="readive-qr-card">
                                <img className="readive-pairing-qr" src={pairing.qrDataUrl} alt={t('readive.qr_alt')} />
                            </div>
                        ) : sharing && <div className="readive-qr-idle"><UiIcon name="QrCode" size={64} /></div>}
                        <div className="readive-pairing-content">
                            {known && <p className="sharing-desc">{t(status.running ? 'readive.pair_instructions' : 'readive.pair_enable_hint')}</p>}
                            <p className="sharing-desc">{t('readive.pair_once')}</p>
                        </div>
                    </div>
                    <div className="readive-connection-toolbar">
                        <div className="readive-network-field">
                            <label htmlFor="readive-interface">{addressLabel}</label>
                            <ToolbarSelect
                                id="readive-interface" className="sharing-input-select"
                                label={addressLabel} menuTitle={addressLabel} align="end" chevron
                                options={addressOptions} value={availableAddress || status.running ? selectedAddress : ''}
                                disabled={!isActive || fieldsDisabled || !interfaces.length}
                                onChange={next => {
                                    setManual(next === '');
                                    setAddress(next);
                                }}
                            />
                        </div>
                        <label className="readive-network-field" htmlFor="readive-ip" hidden={!manual || status.running}>
                            {t('readive.manual_address')}
                            <input id="readive-ip" type="text" spellCheck={false} value={selectedAddress} disabled={fieldsDisabled}
                                onChange={event => setAddress(event.target.value.trim())} />
                        </label>
                        {known && !status.running && !availableAddress && (
                            <p className="readive-error">{t(interfaces.length ? 'readive.invalid_address' : 'readive.no_interface')}</p>
                        )}
                        <label className="readive-network-field" htmlFor="readive-port">
                            <span>
                                {t('workspace.sharingPort')}
                                {status.running && <small>{t('workspace.readivePortHint')}</small>}
                            </span>
                            <input id="readive-port" type="number" min={1024} max={65535} value={selectedPort}
                                disabled={fieldsDisabled} onChange={event => setPort(event.target.value)} />
                        </label>
                        {!status.running && !validPort && <p className="readive-error">{t('sharing_invalid_port')}</p>}
                    </div>
                    {known && status.running && <details className="readive-network-settings">
                        <summary><UiIcon name="ShieldCheck" />{t('readive.network_settings')}</summary>
                        <div className="readive-network-content">
                            <p className="sharing-desc">
                                {t('readive.manual_instructions', { address: status.address, port: status.port })}
                            </p>
                        </div>
                    </details>}
                    {(error || statusError) && <p className="readive-error" role="alert">{error || t('readive.status_failed')}</p>}
                </section>
                <div className="readive-device-column">
                    <section className="readive-devices">
                        <h3>{t('readive.devices')}</h3>
                        {known && !status.devices?.length && <p className="sharing-desc">{t('readive.no_devices')}</p>}
                        {known && status.devices?.map(device => (
                            <div className="readive-device" key={device.id}>
                                <div className="readive-device-name">
                                    <UiIcon name={/ipad|tablet|태블릿/i.test(device.name) ? 'Tablet' : 'Smartphone'} />
                                    <span>{device.name}</span>
                                    {Number.isFinite(Date.parse(device.lastSeenAt)) && (
                                        <small>{t('workspace.readiveLastSeen', [new Date(device.lastSeenAt).toLocaleString()])}</small>
                                    )}
                                </div>
                                {revokeId === device.id ? (
                                    <div className="readive-device-confirm">
                                        <p>{t('readive.revoke_confirm')} {t('workspace.readiveDevicesWarning')}</p>
                                        <button type="button" onClick={() => setRevokeId('')}>{t('btn_cancel')}</button>
                                        <button type="button" className="readive-revoke" disabled={busy} onClick={() => run(async () => {
                                            await window.electronAPI.revokeReadiveDevice({ deviceId: device.id });
                                            setRevokeId('');
                                        })}>{t('readive.revoke')}</button>
                                    </div>
                                ) : <>
                                    <span className="sharing-state is-running">{t('workspace.readiveRegistered')}</span>
                                    <button type="button" className="readive-device-unlink" aria-label={`${device.name} ${t('readive.unlink')}`}
                                        disabled={busy} onClick={() => setRevokeId(device.id)}>{t('readive.revoke')}</button>
                                </>}
                            </div>
                        ))}
                        {sharing && onTransfer && (
                            <button type="button" className="readive-send" onClick={onTransfer}
                                disabled={!known || busy || !status.running || !status.devices?.length}>
                                <UiIcon name="Send" />{t('readive.send')}
                            </button>
                        )}
                        {sharing && known && (
                            <details className="readive-transfer-history" open={Boolean(status.jobs?.length)}>
                                <summary><UiIcon name="History" size={15} />{t('readive.jobs')}</summary>
                                {status.jobs?.length ? (
                                    <ReadiveJobs jobs={status.jobs} devices={status.devices} t={t} busy={busy} showDestination showTitle={false}
                                        onCancel={jobId => run(() => window.electronAPI.cancelReadiveTransfer({ jobId }))} />
                                ) : <p className="sharing-desc">{t('workspace.readiveNoJobs')}</p>}
                            </details>
                        )}
                    </section>
                    {sharing && known && <ReadiveLibraries libraries={libraries} t={t} />}
                </div>
            </div>
        </section>
    );
}
