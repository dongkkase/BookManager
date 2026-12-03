import fsp from 'node:fs/promises';
import path from 'node:path';

export async function resolveArchiveResultPaths(paths = [], options = {}) {
    const readDirectory = options.readDirectory || fsp.readdir;
    const directories = new Map();
    const resolvedPaths = [];

    for (const filePath of paths || []) {
        if (typeof filePath !== 'string' || !filePath || options.shouldCancel?.()) {
            resolvedPaths.push(filePath);
            continue;
        }
        const directory = path.dirname(filePath);
        if (!directories.has(directory)) {
            try {
                const names = new Set(await readDirectory(directory));
                const normalizedNames = new Map();
                for (const name of names) {
                    const key = name.normalize('NFC');
                    normalizedNames.set(key, normalizedNames.has(key) ? null : name);
                }
                directories.set(directory, { names, normalizedNames });
            } catch {
                directories.set(directory, null);
            }
        }

        const entries = directories.get(directory);
        const filename = path.basename(filePath);
        // Keep exact names when distinct files share a Unicode normalization form.
        const actualName = entries?.names.has(filename)
            ? filename
            : entries?.normalizedNames.get(filename.normalize('NFC'));
        resolvedPaths.push(actualName && actualName !== filename
            ? path.join(directory, actualName)
            : filePath);
    }

    return resolvedPaths;
}
