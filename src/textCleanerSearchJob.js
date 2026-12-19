import { runSearchWorker } from './utils/runSearchWorker.js';

export function runTextCleanerSearchJob(request, options = {}) {
    return runSearchWorker(request, {
        createWorker: () => new Worker(new URL('./workers/textCleanerSearchWorker.js', import.meta.url), { type: 'module' }),
        ...options,
    });
}
