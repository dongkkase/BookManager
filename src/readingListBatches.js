const REQUEST_LIMIT = 10000;

// Keep the main-process IPC limit intact. A failed membership lookup must never enable a write.
export async function readingListRequest(api, request, active = () => true) {
    const { paths, operation } = request;
    if (!paths || paths.length <= REQUEST_LIMIT || !['membership', 'add', 'remove'].includes(operation)) {
        return api?.readingLists?.(request);
    }
    const result = { success: true, changes: 0, matchedCount: 0, errors: [], totalCount: 0, memberCount: 0 };
    for (let index = 0; index < paths.length; index += REQUEST_LIMIT) {
        if (!active()) return null;
        let batch;
        try {
            batch = await api.readingLists({ ...request, paths: paths.slice(index, index + REQUEST_LIMIT) });
        } catch (error) {
            batch = { success: false, error: error.message };
        }
        if (!batch?.success) {
            if (operation === 'membership' || !index) return batch;
            // Earlier batches have committed. Refresh those changes and report the unprocessed tail.
            result.pendingCount = paths.length - index;
            result.error = batch?.error;
            break;
        }
        for (const field of ['changes', 'matchedCount', 'totalCount', 'memberCount']) result[field] += batch[field] || 0;
        if (batch.errors) result.errors.push(...batch.errors);
    }
    return result;
}

export async function updateReadingSelection(api, paths, action) {
    if (paths.length <= REQUEST_LIMIT) return api.updateReadingProgress(paths, action);
    const result = { states: [], errors: [] };
    for (let index = 0; index < paths.length; index += REQUEST_LIMIT) {
        const batch = paths.slice(index, index + REQUEST_LIMIT);
        try {
            const response = await api.updateReadingProgress(batch, action);
            for (const state of response.states) result.states.push(state);
            for (const error of response.errors) result.errors.push(error);
        } catch (error) {
            for (const filePath of batch) result.errors.push({ filePath, message: error.message });
        }
    }
    return result;
}

export function membershipSummary(result, t) {
    const added = result.changes || 0;
    const existing = Math.max(0, (result.matchedCount || 0) - added);
    const failed = (result.errors?.length || 0) + (result.pendingCount || 0);
    if (result.pendingCount) return t('workspace.partialList', [added, failed]);
    if (!existing && !failed) return '';
    return t('workspace.listChanges', [added, existing, failed]);
}
