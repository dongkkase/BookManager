import path from 'node:path';
import { comparablePath } from './safety.js';

export function containsPath(root, candidate, platform = process.platform) {
    const paths = platform === 'win32' ? path.win32 : path.posix;
    if (typeof root !== 'string' || typeof candidate !== 'string' || !paths.isAbsolute(root) || !paths.isAbsolute(candidate)) return false;
    const relative = paths.relative(comparablePath(root, platform), comparablePath(candidate, platform));
    return !relative || (!paths.isAbsolute(relative) && relative !== '..' && !relative.startsWith(`..${paths.sep}`));
}

export function validateScanPaths(paths, platform = process.platform) {
    const pathsApi = platform === 'win32' ? path.win32 : path.posix;
    if (!Array.isArray(paths) || !paths.length || paths.length > 100000) {
        throw Object.assign(new Error('TAG_INVALID_SCOPE'), { code: 'TAG_INVALID_SCOPE' });
    }
    for (const candidate of paths) {
        if (typeof candidate !== 'string' || candidate.includes('\0') || !pathsApi.isAbsolute(candidate)) {
            throw Object.assign(new Error('TAG_INVALID_SCOPE'), { code: 'TAG_INVALID_SCOPE' });
        }
    }
    return [...new Set(paths)];
}

export function librariesForPaths(paths, libraries) {
    if (!Array.isArray(paths) || !paths.length || paths.length > 100000
        || paths.some(candidate => !libraries.some(root => containsPath(root, candidate)))) {
        throw Object.assign(new Error('TAG_INVALID_SCOPE'), { code: 'TAG_INVALID_SCOPE' });
    }
    return libraries.filter(root => paths.some(candidate => containsPath(root, candidate)));
}
