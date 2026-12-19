const DEFAULT_SCANNING_HEARTBEAT_TIMEOUT_MS = 120000;

function resolveRuntimePlatform() {
    if (typeof navigator !== 'undefined' && typeof navigator.platform === 'string' && navigator.platform) {
        return navigator.platform;
    }
    if (typeof process !== 'undefined' && typeof process.platform === 'string') return process.platform;
    return '';
}

function isMacPlatform(platform) {
    const normalizedPlatform = String(platform || '').toLowerCase();
    return normalizedPlatform === 'darwin' || normalizedPlatform.startsWith('mac');
}

export function normalizeLibraryKey(folderPath = '', platform = resolveRuntimePlatform()) {
    const path = String(folderPath);
    return (isMacPlatform(platform) ? path.normalize('NFC') : path)
        .replace(/\\/g, '/')
        .replace(/\/+$/, '')
        .toLowerCase();
}

export function formatLibraryRelativeTime(t, isoValue = '', nowMs = Date.now(), includeYear = false) {
    const timestamp = Date.parse(isoValue);
    if (!Number.isFinite(timestamp)) return t('folder_library_never_scanned');
    const seconds = Math.max(0, Math.floor((nowMs - timestamp) / 1000));
    if (seconds < 60) return t('folder_library_time_now');
    const minutes = Math.floor(seconds / 60);
    if (minutes < 60) return t('folder_library_time_minutes', [minutes]);
    const hours = Math.floor(minutes / 60);
    if (hours < 24) return t('folder_library_time_hours', [hours]);
    const date = new Date(timestamp);
    const month = String(date.getMonth() + 1).padStart(2, '0');
    const day = String(date.getDate()).padStart(2, '0');
    return includeYear ? `${date.getFullYear()}-${month}-${day}` : `${month}.${day}`;
}

export function isLibraryScanning(state, options = {}) {
    if (state?.status !== 'scanning') return false;
    const checkedAt = Date.parse(state.lastCheckedAt || state.last_checked_at || '');
    if (!Number.isFinite(checkedAt)) return false;
    const nowMs = Number.isFinite(options.nowMs) ? options.nowMs : Date.now();
    const timeoutMs = Number.isFinite(options.heartbeatTimeoutMs)
        ? options.heartbeatTimeoutMs
        : DEFAULT_SCANNING_HEARTBEAT_TIMEOUT_MS;
    return nowMs - checkedAt <= timeoutMs;
}

export function resolveLibraryStatus(state, options = {}) {
    if (!state) return 'pending';
    if (isLibraryScanning(state, options)) return 'scanning';
    if (state.status === 'scanning' || state.status === 'cancelled') return 'cancelled';
    if (state.status === 'error') return 'error';
    if (state.needsScan) return 'needs-scan';
    return 'ready';
}

export function libraryStatusClass(state, options = {}) {
    return resolveLibraryStatus(state, options);
}

export function libraryScanStatusText(t, state, options = {}) {
    const status = resolveLibraryStatus(state, options);
    if (status === 'pending') return t('folder_library_never_scanned');
    if (status === 'scanning') return t('folder_library_scanning');
    if (status === 'cancelled') return t('folder_library_scan_cancelled');
    if (status === 'error') return t('folder_library_scan_failed');
    return formatLibraryRelativeTime(t, state.lastScannedAt, options.nowMs, options.includeYear);
}

export function libraryStatusText(t, state, options = {}) {
    const folderCount = Number(options.folderCount ?? state?.folderCount ?? 0) || 0;
    const count = state?.indexedCount || state?.fileCount || 0;
    const statusText = libraryScanStatusText(t, state, options);
    return t('folder_library_scan_meta', [folderCount, count, statusText]);
}

export function shouldShowLibrarySyncButton(state, options = {}) {
    return ['pending', 'cancelled', 'error', 'needs-scan'].includes(resolveLibraryStatus(state, options));
}
