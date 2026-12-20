export function mergeComicTagValues(current = '', additions = '') {
    const values = `${current},${additions}`.split(/[,\r\n]+/u);
    const seen = new Set();
    return values.flatMap(value => {
        const text = value.trim().normalize('NFC');
        const key = text.normalize('NFKC').toLowerCase();
        if (!key || seen.has(key)) return [];
        seen.add(key);
        return [text];
    }).join(', ');
}
