export const TAG_FIELDS = ['Genre', 'Tags'];
export const NUMBER_FIELDS = ['Volume', 'Number', 'Count'];
export const EDIT_FIELDS = [...TAG_FIELDS, ...NUMBER_FIELDS];
const utf8 = new TextEncoder();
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
    const selected = new Set(selectedIds);
    return planTagEdits(files.map(file => ({ ...file, changes: tagChanges(file.fields, selected) })), options);
}

export function planTagEdits(files, options = {}) {
    const backup = options.backup !== false;
    const targets = files.filter(file => Object.keys(file.changes).length).map(file => {
        let xmlBytes = file.xmlLayout?.size ?? 2 * 1024 * 1024;
        for (const [field, value] of Object.entries(file.changes)) {
            const layout = file.xmlLayout?.fields[field];
            const escapedBytes = utf8.encode(value.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')).byteLength;
            if (layout) xmlBytes += (value ? layout.empty + escapedBytes : 0) - layout.before;
            else if (value && file.xmlLayout) xmlBytes += field.length * 2 + 5 + escapedBytes;
        }
        xmlBytes += file.xmlLayout?.rootExpansion || 0;
        return { ...file, appendBytes: (file.appendOverheadBytes || 0) + xmlBytes };
    });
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
