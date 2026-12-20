const escapes = { n: '\n', r: '\r', t: '\t', '\\': '\\' };

// Text searches pass strings. Rich text searches pass ranges so captures retain their marks.
export function regexReplacementParts(template, captures, named, before, after) {
    const parts = [];
    let start = 0;
    for (const token of template.matchAll(/\\([nrt\\])|\$(\$|&|\x60|'|\d{1,2}|<[^>]+>)/gu)) {
        if (start < token.index) parts.push(template.slice(start, token.index));
        start = token.index + token[0].length;
        const [, escape, key] = token;
        if (escape) parts.push(escapes[escape]);
        else if (key === '$') parts.push('$');
        else if (key === '&') parts.push(captures[0]);
        else if (key === '\x60') parts.push(before());
        else if (key === "'") parts.push(after());
        else if (key.startsWith('<')) {
            const name = key.slice(1, -1);
            if (!named) parts.push(token[0]);
            else if (Object.hasOwn(named, name) && named[name] != null) parts.push(named[name]);
        } else {
            const index = Number(key);
            const first = Number(key[0]);
            if (index > 0 && index < captures.length) parts.push(captures[index] ?? '');
            else if (key.length === 2 && first > 0 && first < captures.length) parts.push(captures[first] ?? '', key[1]);
            else parts.push(token[0]);
        }
    }
    if (start < template.length) parts.push(template.slice(start));
    return parts;
}
