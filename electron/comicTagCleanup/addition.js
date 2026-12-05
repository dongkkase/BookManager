import path from 'node:path';
import { mergeComicTagValues } from '../../src/metadata/comicTagValues.js';
import { planTagEdits, TAG_FIELDS } from './model.js';

const invalid = () => Object.assign(new Error('TAG_INVALID_PLAN'), { code: 'TAG_INVALID_PLAN' });

export function validateTagAdditions(additions, autoNumber = false) {
    if (!additions || typeof additions !== 'object' || Array.isArray(additions)
        || Object.keys(additions).some(field => !TAG_FIELDS.includes(field)) || typeof autoNumber !== 'boolean') throw invalid();
    const normalized = {};
    for (const field of TAG_FIELDS) {
        const value = additions[field] ?? '';
        if (typeof value !== 'string' || value.length > 20000
            || /[\u0000-\u0008\u000b\u000c\u000e-\u001f\uFFFE\uFFFF\uD800-\uDFFF]/u.test(value)) throw invalid();
        normalized[field] = mergeComicTagValues('', value);
        if (normalized[field].split(', ').length > 200) throw invalid();
    }
    if (!autoNumber && !Object.values(normalized).some(Boolean)) throw invalid();
    return normalized;
}

export function inferTagToolNumbers(filePath) {
    const stem = filePath.split(/[\\/]/u).pop().replace(/\.[^.]+$/u, '').normalize('NFC')
        .replace(/\s*(?:[\[(（【]\s*)?(?:완결|完結|완|complete(?:d)?)\s*[\])）】]?\s*$/iu, '').trim();
    if (/\d\s*(?:권|화)?\s*[~～–-]\s*\d/u.test(stem)) return null;
    const volume = /(?:^|[\s_\-(\[])(?:vol(?:ume)?\.?|v\.?)\s*(\d+)(?![\d.])/iu.exec(stem)
        || /(?<![\d.])(?:제\s*)?(\d+)\s*(?:권|巻)/u.exec(stem);
    const chapter = /(?:^|[\s_\-(\[])(?:ch(?:apter)?\.?|c\.?)\s*(\d+(?:\.\d+)?)(?!\d)/iu.exec(stem)
        || /(?<![\d.])(?:제\s*)?(\d+(?:\.\d+)?)\s*(?:화|話)/u.exec(stem);
    const plain = !volume && !chapter ? /(?:^|[\s_-])(\d+)\s*[\])）】]?$/u.exec(stem) : null;
    if (!volume && !chapter && !plain) return null;
    const matches = [volume, chapter, plain].filter(Boolean);
    const first = Math.min(...matches.map(match => match.index));
    const series = stem.slice(0, first).replace(/[\s_\-([（【]+$/u, '').trim();
    const fields = {};
    if (volume || plain) fields.Volume = String(Number((volume || plain)[1]));
    if (chapter) fields.Number = String(Number(chapter[1]));
    if (Object.values(fields).some(value => !Number.isFinite(Number(value)) || Number(value) < 0 || Number(value) > 2147483647)) return null;
    return { series, fields, kind: volume || plain ? 'Volume' : 'Number', number: Number((volume || plain || chapter)[1]) };
}

export function planTagAddition(files, additions, options = {}) {
    const values = validateTagAdditions(additions, options.autoNumber ?? false);
    const groups = new Map();
    const entries = files.map(file => {
        const inferred = options.autoNumber ? inferTagToolNumbers(file.path) : null;
        const paths = path.win32.isAbsolute(file.path) ? path.win32 : path;
        const parent = paths.dirname(file.path);
        const series = String(inferred?.series || file.fields.Series || '').trim().normalize('NFKC').toLowerCase();
        const key = series ? `series:${series}` : inferred ? `folder:${parent}` : `file:${file.path}`;
        if (!groups.has(key)) groups.set(key, []);
        const entry = { file, inferred };
        groups.get(key).push(entry);
        return entry;
    });
    const numberChanges = new Map();
    let numberSkipped = 0;
    if (options.autoNumber) {
        for (const group of groups.values()) {
            const kinds = new Set(group.map(entry => entry.inferred?.kind));
            const known = group.every(entry => entry.inferred) && kinds.size === 1;
            const count = known ? group.reduce((max, entry) => Math.max(max, entry.inferred.number), 0) : 0;
            for (const { file, inferred } of group) {
                if (!inferred) { numberSkipped += 1; continue; }
                const changes = { ...inferred.fields };
                if (known && Number.isInteger(count) && count > 0) changes.Count = String(count);
                else numberSkipped += 1;
                numberChanges.set(file.path, changes);
            }
        }
    }
    const targets = entries.map(({ file }) => {
        const changes = { ...numberChanges.get(file.path) };
        for (const field of TAG_FIELDS) {
            if (values[field]) changes[field] = mergeComicTagValues(file.fields[field], values[field]);
        }
        for (const field of Object.keys(changes)) if (changes[field] === file.fields[field]) delete changes[field];
        return { ...file, mode: 'add', changes };
    });
    return { ...planTagEdits(targets, options), numberSkipped };
}
