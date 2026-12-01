import fs from 'node:fs/promises';
import path from 'node:path';
import { sameStat } from '../epubOptimizer/archive.js';

export async function resolveSafePath(filePath, stat) {
    const resolved = path.isAbsolute(filePath) ? filePath : path.resolve(filePath);
    const original = stat || await fs.lstat(resolved);
    const unsafe = () => Object.assign(new Error('TAG_UNSAFE_PATH'), { code: 'TAG_UNSAFE_PATH', path: filePath });
    if (original.isSymbolicLink()) throw unsafe();
    const canonical = await fs.realpath(resolved);
    if (canonical !== resolved) {
        // Case and Unicode spelling can differ on the same filesystem. Check links and identity, not spelling.
        for (let current = resolved;;) {
            const currentStat = current === resolved ? original : await fs.lstat(current);
            if (currentStat.isSymbolicLink()) throw unsafe();
            const parent = path.dirname(current);
            if (parent === current) break;
            current = parent;
        }
        if (!sameStat(original, await fs.lstat(canonical))) {
            throw Object.assign(new Error('SOURCE_CHANGED'), { code: 'SOURCE_CHANGED', path: filePath });
        }
    }
    return canonical;
}
