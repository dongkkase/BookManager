export const IDLE_STATUS = Object.freeze({
    message: '',
    progress: 0,
    phase: 'idle',
    canRun: false,
});

const STATUS_EVENT_NAME = 'bookmanager:status-state';
const pendingStatusByTab = new Map();
let pendingStatusFrame = 0;
let statusSequence = 0;
const lastPhaseByTab = new Map();

export function normalizeStatusState(tabId, state = {}) {
    return {
        tabId,
        ...IDLE_STATUS,
        ...state,
        progress: Math.max(0, Math.min(100, Number(state.progress) || 0)),
    };
}

function dispatchStatusState(detail) {
    window.dispatchEvent(new CustomEvent(STATUS_EVENT_NAME, { detail }));
}

function flushPendingStatusStates() {
    pendingStatusFrame = 0;
    const pending = [...pendingStatusByTab.values()];
    pendingStatusByTab.clear();
    for (const detail of pending) dispatchStatusState(detail);
}

export function emitStatusState(tabId, state) {
    const detail = normalizeStatusState(tabId, state);
    if (typeof window === 'undefined') return;
    detail.sequence = ++statusSequence;
    // Coalesce progress only. A stop or a new request can share the same library phase.
    const phase = [detail.phase, detail.task, detail.requestId, detail.libraryPhase].join('|');
    const transition = lastPhaseByTab.get(tabId) !== phase;
    lastPhaseByTab.set(tabId, phase);
    if (transition || typeof window.requestAnimationFrame !== 'function') {
        pendingStatusByTab.delete(tabId);
        dispatchStatusState(detail);
        return;
    }
    pendingStatusByTab.set(tabId, detail);
    if (pendingStatusFrame) return;
    pendingStatusFrame = window.requestAnimationFrame(flushPendingStatusStates);
}

export function isTaskActive(phase) {
    return ['analyzing', 'executing', 'cancelling'].includes(phase);
}

// A queued first drop can reach more than one tab before React commits isWorking.
let activeAnalysis = null;

export function beginPathAnalysis(tabId, message) {
    if (activeAnalysis) return null;
    const finish = () => {
        if (activeAnalysis !== finish) return;
        activeAnalysis = null;
        emitStatusState(tabId, { phase: 'idle' });
    };
    activeAnalysis = finish;
    emitStatusState(tabId, { phase: 'analyzing', message, canCancel: tabId === 'renamer' || tabId === 'metadata' });
    return finish;
}
