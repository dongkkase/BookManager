import fs from 'node:fs/promises';
import path from 'node:path';

const STAT_CONCURRENCY = 4;

export async function readDirectoryTotals(folderPath, { shouldCancel } = {}) {
    const checkCancelled = () => {
        if (shouldCancel?.()) {
            throw Object.assign(new Error('Folder size calculation cancelled.'), { code: 'TASK_CANCELLED' });
        }
    };
    const pending = [folderPath];
    let size = 0;
    let fileCount = 0;
    let complete = true;
    while (pending.length > 0) {
        checkCancelled();
        const current = pending.pop();
        const stats = await fs.lstat(current).catch(() => null);
        checkCancelled();
        if (!stats?.isDirectory()) {
            complete = false;
            continue;
        }
        const entries = await fs.readdir(current, { withFileTypes: true }).catch(() => null);
        checkCancelled();
        if (!entries) {
            complete = false;
            continue;
        }
        const files = [];
        const seenNames = new Set();
        for (const entry of entries) {
            if (seenNames.has(entry.name)) continue;
            seenNames.add(entry.name);
            const entryPath = path.join(current, entry.name);
            if (entry.isDirectory()) pending.push(entryPath);
            else if (entry.isFile()) files.push(entryPath);
        }
        for (let index = 0; index < files.length; index += STAT_CONCURRENCY) {
            checkCancelled();
            const batch = await Promise.all(files.slice(index, index + STAT_CONCURRENCY)
                .map(filePath => fs.lstat(filePath).catch(() => null)));
            checkCancelled();
            for (const file of batch) {
                if (file?.isFile()) {
                    size += file.size;
                    fileCount += 1;
                } else complete = false;
            }
        }
    }
    return complete ? { size, fileCount } : { size: null, fileCount: null };
}

export async function readDirectorySize(folderPath, options) {
    return (await readDirectoryTotals(folderPath, options)).size;
}
