export const sharingProtocols = [
    { name: 'OPDS', key: 'opds', port: 8080, icon: 'BookOpen', description: 'reading_lists.shared_hint' },
    { name: 'Web', key: 'web', port: 8082, icon: 'Monitor', description: 'tab_sharing_web_desc' },
    { name: 'WebDAV', key: 'webdav', port: 8081, icon: 'Server', description: 'tab_sharing_webdav_desc' },
];

export function normalizeSharingPort(value, fallback) {
    const port = Number(value);
    return Number.isInteger(port) ? Math.max(1024, Math.min(65535, port)) : fallback;
}

// Preserve immediate saves while serializing overlapping edits and merging intermediate keystrokes.
export function createSharingWriter(save) {
    let scheduled = null;
    let tail = Promise.resolve();
    return changes => {
        if (!scheduled) {
            const batch = { values: {} };
            const submit = () => {
                if (scheduled === batch) scheduled = null;
                return save(batch.values);
            };
            batch.done = tail.then(submit, submit);
            tail = batch.done;
            scheduled = batch;
        }
        Object.assign(scheduled.values, changes);
        return scheduled.done;
    };
}

export function connectionUrl(protocol, address, port, secure) {
    return (secure ? 'https://' : 'http://') + address + ':' + port + (protocol === 'OPDS' ? '/opds' : '/');
}
