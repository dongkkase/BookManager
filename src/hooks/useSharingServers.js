import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { createSharingWriter, normalizeSharingPort, sharingProtocols } from '../sharingWorkspace';

const logLimit = 5000;

export function useSharingServers({ config, saveConfig, reloadConfig, isActive, t, showToast }) {
    const [status, setStatus] = useState(null);
    const [unavailable, setUnavailable] = useState(false);
    const [drafts, setDrafts] = useState({});
    const [busy, setBusy] = useState({});
    const [logs, setLogs] = useState([]);
    const [passwordVisible, setPasswordVisible] = useState(false);
    const request = useRef(0);
    const sequence = useRef(0);
    const locks = useRef(new Set());
    const write = useMemo(() => createSharingWriter(saveConfig), [saveConfig]);
    const translate = useRef(t);
    translate.current = t;
    const appendLog = useCallback((type, message) => {
        const log = { id: ++sequence.current, time: new Date().toTimeString().slice(0, 8), type, message };
        setLogs(previous => [log, ...previous.slice(0, logLimit - 1)]);
    }, []);

    const apply = useCallback(next => {
        request.current++;
        setStatus(next);
        setUnavailable(false);
        if (next.WebDAV?.running) setPasswordVisible(false);
    }, []);
    const refresh = useCallback(async () => {
        const current = ++request.current;
        try {
            const next = await window.electronAPI.getServerStatus();
            if (current !== request.current) return;
            if (!next) throw new Error(translate.current('workspace.sharingUnavailable'));
            apply(next);
        } catch (error) {
            if (current !== request.current) return;
            setUnavailable(true);
            appendLog('ERROR', translate.current('tab_sharing_status_failed', { msg: error.message }));
        }
    }, [appendLog, apply]);

    useEffect(() => {
        const disconnect = window.electronAPI?.onServerLog?.(log => {
            if (log?.status) apply(log.status);
            if (log?.message) appendLog(log.type, (log.protocol ? log.protocol + ': ' : '') + log.message);
        });
        return () => {
            request.current++;
            disconnect?.();
        };
    }, [appendLog, apply]);

    useEffect(() => {
        if (isActive) refresh();
        else setPasswordVisible(false);
    }, [isActive, refresh]);

    const lock = name => {
        if (locks.current.has(name)) return false;
        locks.current.add(name);
        setBusy(previous => ({ ...previous, [name]: true }));
        return true;
    };
    const unlock = name => {
        locks.current.delete(name);
        setBusy(previous => ({ ...previous, [name]: false }));
    };
    const read = (key, fallback) => drafts[key] ?? config?.[key] ?? fallback;
    const address = status?.localIp || config?.sharing_server_address || '127.0.0.1';
    const running = sharingProtocols.find(({ name }) => status?.[name]?.running);
    const https = running ? Boolean(status[running.name].secure) : Boolean(read('sharing_https_enabled', false));
    const disabled = unavailable || !status;
    const reportSave = error => appendLog('ERROR', t('config_save_failed', { msg: error.message }));

    const changeAddress = async nextAddress => {
        if (!lock('address')) return;
        try {
            const result = await window.electronAPI.setServerAddress(nextAddress);
            if (result.status) apply(result.status);
            // The main process already persisted the validated address.
            await reloadConfig?.();
        } catch (error) {
            reportSave(error);
            await refresh();
        } finally {
            unlock('address');
        }
    };
    const changeHttps = async enabled => {
        if (running || !lock('https')) return;
        try {
            await write({ sharing_https_enabled: enabled });
        } catch (error) {
            reportSave(error);
        } finally {
            unlock('https');
        }
    };

    const edit = (key, value, valid = true) => {
        setDrafts(previous => ({ ...previous, [key]: value }));
        if (valid) write({ [key]: value }).catch(reportSave);
    };
    const commit = async values => {
        try {
            await write(values);
            setDrafts(current => {
                const next = { ...current };
                for (const key of Object.keys(values)) {
                    if (current[key] === drafts[key]) delete next[key];
                }
                return next;
            });
            return true;
        } catch (error) {
            reportSave(error);
            return false;
        }
    };

    const credential = (key, fallback) => ({
        value: read(key, fallback),
        onChange: event => edit(key, event.target.value, Boolean(event.target.value.trim()) && event.target.value === event.target.value.trim()),
        onBlur: event => commit({ [key]: event.target.value.trim() || fallback }),
        disabled: disabled || status?.WebDAV?.running || busy.WebDAV,
    });

    const portInput = protocol => {
        const key = protocol.key + '_port';
        const server = status?.[protocol.name];
        return {
            value: server?.running ? server.port : read(key, protocol.port),
            onChange: event => {
                const raw = event.target.value;
                const number = Number(raw);
                const valid = Number.isInteger(number) && number >= 1024 && number <= 65535;
                edit(key, valid ? number : raw, valid);
            },
            onBlur: event => commit({ [key]: normalizeSharingPort(event.target.value, protocol.port) }),
            disabled: disabled || server?.running || busy[protocol.name],
        };
    };

    const toggle = async protocol => {
        const { name, key } = protocol;
        if (disabled || busy.address || busy.https || !lock(name)) return;
        request.current++;
        try {
            const server = status[name];
            if (server?.running) {
                await window.electronAPI.stopServer(name);
                setStatus(current => ({ ...current, [name]: { running: false } }));
                return;
            }
            const port = normalizeSharingPort(read(key + '_port', protocol.port), protocol.port);
            const changed = { [key + '_port']: port };
            const options = { port, address, https };
            if (name === 'WebDAV') {
                setPasswordVisible(false);
                options.username = changed.webdav_username = String(read('webdav_username', '')).trim() || 'user';
                options.password = changed.webdav_password = String(read('webdav_password', '')).trim() || '1234';
            }
            if (Object.keys(changed).some(field => drafts[field] !== undefined) && !await commit(changed)) return;
            const result = await window.electronAPI.startServer(name, options);
            setStatus(current => ({
                ...current,
                localIp: result.localIp || current.localIp,
                [name]: { ...result, running: Boolean(result.running), secure: https, port: result.port || port },
            }));
        } catch (error) {
            appendLog('ERROR', t(`tab_sharing_${key}_action_failed`, { msg: error.message }));
            await refresh();
        } finally {
            unlock(name);
        }
    };

    const copy = async url => {
        try {
            await navigator.clipboard.writeText(url);
            appendLog('INFO', t('tab_sharing_url_copied_detail', { url }));
            showToast?.({ key: 'tab_sharing_url_copied' });
        } catch (error) {
            appendLog('ERROR', t('tab_sharing_url_copy_failed', { msg: error.message }));
        }
    };

    return {
        status, unavailable, refresh, disabled, busy, logs, address, https, running: Boolean(running),
        changeAddress, changeHttps, credential, portInput, toggle, copy, passwordVisible, setPasswordVisible,
    };
}
