import { parentPort, workerData } from 'node:worker_threads';
import { scanComicTags, inspectComicTags, runCleanup } from './core.js';
import { listRecoveryRecords, resolveRecoveryRecord } from './safety.js';

let cancelled = false;
let database;
parentPort.on('message', message => { if (message?.type === 'cancel') cancelled = true; });
let lastProgress = 0;
const options = {
    recoveryDirectory: workerData.recoveryDirectory,
    libraries: workerData.libraries,
    backup: workerData.backup,
    shouldCancel: () => cancelled,
    onProgress: progress => {
        if (Date.now() - lastProgress < 100 && !progress.stage) return;
        lastProgress = Date.now();
        parentPort.postMessage({ type: 'progress', progress });
    },
    updateMetadata: async result => {
        if (!workerData.dbPath) return;
        if (!database) {
            const { LibraryDB } = await import('../database/library_db.js');
            database = new LibraryDB({ dbPath: workerData.dbPath });
        }
        await database.commitComicTagCleanup(result.path, { genre: result.fields.Genre, tags: result.fields.Tags,
            size: result.stat.size, mtime: result.stat.mtimeMs / 1000 });
    },
};

try {
    options.recoveryRecords = await listRecoveryRecords(workerData.recoveryDirectory, { cleanupFinished: true });
    let result;
    if (workerData.action === 'resolveRecovery') {
        result = await resolveRecoveryRecord(workerData.recoveryDirectory, workerData.recoveryId, options);
        if (result.path) {
            try {
                const current = await inspectComicTags(result.path);
                if (!current) throw new Error('ComicInfo.xml not found after recovery verification');
                await options.updateMetadata(current);
            } catch { result.warning = 'TAG_INDEX_FAILED'; }
        }
    }
    else if (workerData.action === 'recovery') result = { recoveryRecords: options.recoveryRecords.slice(0, 100), recoveryCount: options.recoveryRecords.length };
    else if (workerData.action === 'scan') result = await scanComicTags(workerData.roots, options);
    else result = await runCleanup(workerData.targets, options);
    parentPort.postMessage({ type: 'result', result });
} catch (error) {
    parentPort.postMessage({ type: 'error', error: { code: error.code || 'TAG_FAILED', error: error.message } });
} finally {
    await database?.close();
    parentPort.close();
}
