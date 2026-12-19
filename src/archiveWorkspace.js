import { createToolbarState } from './toolbarState.js';
import { defaultOutputPath, sanitizeOrganizerName, targetExtension } from './organizerPolicy.js';

export function archiveQueueState(items, groupCount) {
    const state = createToolbarState(items);
    let sizeMb = 0;
    let outputCount = 0;
    let marked = 0;
    for (const file of items) {
        if (!file.checked) continue;
        sizeMb += Number(file.size_mb ?? file.sizeMb) || 0;
        if (file.volumes) outputCount += file.volumes.length;
        else for (const entry of file.entries || []) {
            if (entry.deleteChecked) marked++;
            else outputCount++;
        }
    }
    return { ...state, groupCount, sizeMb, outputCount, marked };
}

// The writer chooses the outer archive extension even for a folder or a nested archive.
export function organizerOutput(file, volume, format) {
    const path = String(file.filepath || '');
    const cleaned = path.normalize('NFC').replace(/[\s"'“”‘’\u200b-\u200f\u202a-\u202e\u2060\ufeff]+$/giu, '');
    const source = cleaned.match(/(\.[^.\\/]+)$/)?.[1].trim().toLowerCase();
    const extension = (!format || format === 'none') && source ? source : targetExtension(volume, format);
    const name = (sanitizeOrganizerName(volume.new_name) || 'Untitled') + extension;
    const directory = file.out_path || defaultOutputPath(path);
    const separator = directory.includes('\\') && !directory.includes('/') ? '\\' : '/';
    const displayPath = directory.replace(/[\\/]+$/, '') + separator + name;
    return { name, extension, displayPath };
}

function reservationKey(path, platform) {
    const windows = /^win/i.test(platform);
    const normalized = (windows ? path.replace(/\\/g, '/') : path).normalize('NFC');
    const parts = [];
    for (const part of normalized.split('/')) {
        if (!part || part === '.') continue;
        if (part === '..' && parts.length && parts.at(-1) !== '..') parts.pop();
        else parts.push(part);
    }
    const joined = (normalized.startsWith('/') ? '/' : '') + parts.join('/');
    return windows || /^(mac|darwin)/i.test(platform) ? joined.toLowerCase() : joined;
}

export function organizerOutputPlan(groups, format, platform, deleteOriginal = true) {
    const outputs = new Map();
    const conflicts = new Set();
    for (const group of groups) {
        for (const [index, { item, volume }] of group.volumes.entries()) {
            if (!item.checked) continue;
            const { displayPath } = organizerOutput(item, volume, format);
            const key = reservationKey(displayPath, platform);
            const entry = { groupId: group.id, index, volume, displayPath,
                replacesSource: deleteOriginal && key === reservationKey(item.filepath, platform) };
            const first = outputs.get(key);
            if (first) {
                conflicts.add(first);
                conflicts.add(entry);
            } else outputs.set(key, entry);
        }
    }
    return { conflicts, outputs };
}

// These are warnings only. The native writer checks reservations and allocates suffixes at commit time.
export async function checkOrganizerOutputs(plan, exists, active) {
    const conflicts = new Set(plan.conflicts);
    const outputs = plan.outputs.values();
    async function check() {
        while (active()) {
            const { done, value } = outputs.next();
            if (done) return;
            if (value.replacesSource || conflicts.has(value)) continue;
            if (await exists(value.displayPath)) conflicts.add(value);
        }
    }
    await Promise.all(Array.from({ length: Math.min(plan.outputs.size, 6) }, check));
    return active() ? conflicts : null;
}

export function formatQueueCount(t, language, unit, count) {
    const singular = { numFiles: 'oneFile', renCount: language === 'en' ? 'oneFile' : 'renCount', checkedItems: 'oneChecked', numPages: 'onePage' };
    const key = count === 1 ? singular[unit] || unit : unit;
    return t('workspace.' + key, [count.toLocaleString(language)]);
}

export function formatQueueSize(sizeMb = 0) {
    return sizeMb >= 1024 ? (sizeMb / 1024).toFixed(1) + ' GB' : sizeMb.toFixed(1) + ' MB';
}
