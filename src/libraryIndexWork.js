import { emitStatusState } from './statusState.js';
import { translate } from './utils/i18n.js';

let active = null;
let requestSequence = 0;

export function currentLibraryWork() {
    return active;
}

// A file received before completion can still be waiting for the folder cache's batched update.
export function isCurrentLibraryFile(requestId, queued = false) {
    return Boolean(requestId) && requestId === (queued ? requestSequence : active?.requestId);
}

// Settings, library registration and the folder menu share the same IPC service.
export async function updateFolderIndex(api, folders, options) {
    if (active) return { cancelled: true };
    const requestId = ++requestSequence;
    const metadata = options.metadataOnly === true;
    active = {
        requestId, task: 'folder:updateIndex', display: 'library-slide',
        libraryTaskMode: metadata ? 'metadata' : 'index',
        libraryPhase: metadata ? 'metadata' : 'indexing',
        phase: 'executing',
    };
    emitStatusState('folder', {
        ...active,
        message: translate(metadata ? 'folder_optimizing' : 'dup_scan_start', options.language, [0, 0]),
    });
    try {
        return await api.updateFolderIndex(folders, { ...options, requestId });
    } finally {
        active = null;
        emitStatusState('folder', { requestId, phase: 'idle' });
    }
}

export async function stopLibraryWork(api) {
    const work = active;
    if (!work || work.stopPending || work.phase === 'cancelling') return;
    work.stopPending = true;
    try {
        const response = await api.stopTask('folder:updateIndex');
        if (active !== work) return;
        if (response?.success === false) throw new Error('task_cancel_not_found');
        work.phase = 'cancelling';
    } finally {
        work.stopPending = false;
    }
}
