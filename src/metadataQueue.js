// A checked row belongs to Save All. It need not be the active row or a batch target.
export function metadataDraftChanged(item) {
    if (item.txtCoverChange || item.epubCoverChange || item.audioCoverChange) return true;
    const current = item.metadata || {};
    const baseline = item.savedMetadata || item.originalMetadata || {};
    if (current === baseline) return false;
    for (const key of new Set([...Object.keys(current), ...Object.keys(baseline)])) {
        if (String(current[key] ?? '') !== String(baseline[key] ?? '')) return true;
    }
    return false;
}

export function savedMetadataTargets(targets, stats = {}, normalizePath) {
    const paths = stats.successPaths || [];
    if (!paths.length) {
        return stats.success?.length === targets.length && !stats.error?.length && !stats.skip?.length
            ? targets : [];
    }
    const saved = new Set(paths.map(path => normalizePath(path)));
    return targets.filter(item => saved.has(normalizePath(item.filepath || item.path)));
}

export function retainMetadataDrafts(values, removedIds) {
    if (!removedIds.some(id => Object.hasOwn(values, id))) return values;
    const next = { ...values };
    for (const id of removedIds) delete next[id];
    return next;
}
