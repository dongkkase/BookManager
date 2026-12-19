export const TOAST_DUPLICATE_WINDOW_MS = 1000;

export function createToastDescriptor(input, duration = 2500) {
    if (input && typeof input === 'object' && input.key) {
        return {
            key: String(input.key),
            ...(input.tone ? { tone: input.tone } : {}),
            values: input.values,
            suffix: String(input.suffix || ''),
            duration,
        };
    }
    return {
        message: String(input || ''),
        duration,
    };
}

export function resolveToastTone(toast) {
    if (['info', 'success', 'warning', 'error'].includes(toast?.tone)) return toast.tone;
    const key = toast?.key || '';
    if (/(?:^|[._])(?:failed|fail|error|invalid_image|too_many_pixels|too_large|unsupported_format|unavailable)$/.test(key)) return 'error';
    if (/(?:^|[._])(?:missing|unsupported|required|empty|missing_alert|drop_one|no_data|no_files|no_books|first_file_only|dup)$/.test(key)) return 'warning';
    if (/(?:^|[._])(?:success|done|cleared|copied|complete|replaced|grouped|marked|reset|added|removed)$/.test(key)
        || ['setting_update_index_msg', 't3_msg_applied_series_all', 't3_msg_applied_series_tag'].includes(key)) return 'success';
    return 'info';
}

export function resolveToastMessage(toast, translate) {
    if (!toast) return '';
    if (toast.key) return `${translate(toast.key, toast.values)}${toast.suffix || ''}`;
    return String(toast.message || '');
}

export function toastIdentity(toast) {
    if (!toast) return '';
    if (toast.key) {
        return JSON.stringify([toast.key, toast.values ?? null, toast.suffix || '']);
    }
    return String(toast.message || '');
}

export function shouldShowToast(previousToast, identity, now = Date.now()) {
    if (!previousToast) return true;
    if (previousToast.identity !== identity && previousToast.message !== identity) return true;
    return now - previousToast.shownAt >= TOAST_DUPLICATE_WINDOW_MS;
}
