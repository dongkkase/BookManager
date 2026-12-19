import { isTaskActive } from './statusState.js';

const LIBRARY_SCAN_TASKS = new Set(['folder:updateIndex']);

export function resolveEffectiveWorkingTab(workingTab, statusStates = {}, activeTab = '') {
    if (workingTab) return workingTab;
    if (activeTab && isTaskActive(statusStates[activeTab]?.phase)) return activeTab;
    return Object.entries(statusStates)
        .find(([, state]) => isTaskActive(state?.phase))?.[0] || null;
}

export function shouldUseLibraryScanSlide(effectiveWorkingTab, status = {}) {
    return effectiveWorkingTab === 'folder'
        && isTaskActive(status?.phase)
        && (
            status?.display === 'library-slide'
            || LIBRARY_SCAN_TASKS.has(status?.task)
        );
}

export function isLibraryIndexingPhase(status = {}) {
    return status?.libraryPhase === 'indexing'
        && status?.libraryTaskMode !== 'metadata';
}

export function shouldCollectLibraryScanSlideItem(tabId, status = {}) {
    return tabId === 'folder'
        && shouldUseLibraryScanSlide('folder', status)
        && !isLibraryIndexingPhase(status)
        && status?.slideItemReady === true
        && Boolean(status?.currentItem || status?.currentItemName);
}

export function canCancelWork(tab, status = {}) {
    if (status.phase !== 'executing' && status.phase !== 'analyzing') return false;
    if (status.canCancel !== undefined) return status.canCancel === true;
    if (status.phase !== 'executing') return false;
    return tab === 'organizer' || tab === 'renamer' || tab === 'folder' && (
        !status.task || ['folder:updateIndex', 'folder:missingVolumes', 'folder:scan'].includes(status.task)
    );
}

export function workProgress(status = {}) {
    if (status.indeterminate || status.total === 0) return null;
    const progress = Number(status.progress);
    if (!Number.isFinite(progress) || (progress <= 0 && !status.total)) return null;
    return Math.min(100, Math.max(0, Math.round(progress)));
}

export function matchesLibraryRequest(expectedId, data) {
    return Boolean(expectedId) && (data?.requestId == null || data.requestId === expectedId);
}

export function acceptsWorkUpdate(previous, next) {
    if (!previous) return true;
    if (Number.isFinite(previous.sequence) && Number.isFinite(next.sequence)
        && next.sequence <= previous.sequence) return false;
    if (next.requestId && previous.requestId && next.requestId !== previous.requestId) {
        return next.requestId > previous.requestId && isTaskActive(next.phase);
    }
    if (previous.phase === 'idle' && previous.requestId && next.requestId === previous.requestId && isTaskActive(next.phase)) return false;
    if (previous.phase === 'cancelling' && ['executing', 'analyzing'].includes(next.phase)) return false;
    return true;
}
