export const TAG_FIELDS = ['Genre', 'Tags'];
const tagCollator = new Intl.Collator('ko', { numeric: true });

export function splitTags(value = '') {
    return String(value).split(/[,\r\n]+/).map(value => value.trim()).filter(Boolean);
}

export function tagKey(field, value) {
    return JSON.stringify([field, value.normalize('NFC')]);
}

export function tagChanges(fields, selected) {
    const changes = {};
    for (const field of TAG_FIELDS) {
        const values = splitTags(fields[field]);
        const remaining = values.filter(value => !selected.has(tagKey(field, value)));
        if (remaining.length !== values.length) changes[field] = remaining.join(', ');
    }
    return changes;
}

export function summarizeTags(files) {
    const tags = new Map();
    for (const file of files) {
        for (const field of TAG_FIELDS) {
            const seen = new Set();
            for (const value of splitTags(file.fields[field])) {
                const id = tagKey(field, value);
                if (seen.has(id)) continue;
                seen.add(id);
                if (!tags.has(id)) tags.set(id, { id, field, value, count: 0 });
                tags.get(id).count += 1;
            }
        }
    }
    return [...tags.values()].sort((a, b) => tagCollator.compare(a.value, b.value));
}

export function planCleanup(files, selectedIds, options = {}) {
    const backup = options.backup !== false;
    const selected = new Set(selectedIds);
    const targets = [];
    for (const file of files) {
        const changes = tagChanges(file.fields, selected);
        if (Object.keys(changes).length) {
            let xmlBytes = file.xmlLayout?.size ?? 2 * 1024 * 1024;
            for (const [field, value] of Object.entries(changes)) {
                const layout = file.xmlLayout?.fields[field];
                if (layout) xmlBytes += (value ? layout.empty + Buffer.byteLength(value.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')) : 0) - layout.before;
            }
            targets.push({ ...file, changes, appendBytes: (file.appendOverheadBytes || 0) + xmlBytes });
        }
    }
    return {
        targets,
        count: targets.length,
        backup,
        backupBytes: backup ? targets.reduce((sum, file) => sum + file.stat.size, 0) : 0,
        growthBytes: targets.reduce((sum, file) => sum + file.appendBytes, 0),
        temporaryBytes: targets.reduce((max, file) => Math.max(max, file.appendBytes), 0),
        samples: targets.slice(0, 20).map(file => ({ path: file.path, before: file.fields, after: { ...file.fields, ...file.changes } })),
    };
}
