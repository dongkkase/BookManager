export async function openEverythingSearch(query, { shell }) {
    if (typeof query !== 'string' || !query.trim()) throw new TypeError('Search text required');
    await shell.openExternal(`es:${encodeURIComponent(query.trim())}`);
    return true;
}
