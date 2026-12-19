function parseVersion(value) {
    const match = String(value || '').trim().match(/(\d+)\.(\d+)(?:\.(\d+))?/);
    return match ? [Number(match[1]), Number(match[2]), Number(match[3] || 0)] : null;
}

export function compareVersions(left, right) {
    const leftParts = parseVersion(left);
    const rightParts = parseVersion(right);
    if (!leftParts || !rightParts) return 0;

    for (let index = 0; index < 3; index += 1) {
        if (leftParts[index] !== rightParts[index]) {
            return leftParts[index] > rightParts[index] ? 1 : -1;
        }
    }
    return 0;
}

export function shouldOpenUpdatePage(response) {
    return response === 'yes';
}

export function resolveUpdateInfo(currentVersion, releasesResult) {
    const releases = Array.isArray(releasesResult)
        ? releasesResult
        : Array.isArray(releasesResult?.releases) ? releasesResult.releases : [];
    const candidates = releases
        .filter(release => release && !release.draft && !release.prerelease)
        .map(release => ({
            version: parseVersion(release.tag || release.name)?.join('.'),
            url: release.url || '',
            assets: Array.isArray(release.assets)
                ? release.assets.map(asset => ({
                    name: asset?.name || '',
                    downloadUrl: asset?.downloadUrl || '',
                    size: asset?.size || 0,
                }))
                : [],
        }))
        .filter(release => release.version);
    candidates.sort((left, right) => compareVersions(right.version, left.version));
    const latest = candidates[0];

    if (!latest || compareVersions(latest.version, currentVersion) <= 0) {
        return { available: false, latestVersion: '', url: '', assets: [] };
    }
    return {
        available: true,
        latestVersion: latest.version,
        url: latest.url,
        assets: latest.assets,
    };
}

const updateErrorKeys = {
    NOT_PACKAGED: 'msg_update_not_packaged',
    UNSUPPORTED_PLATFORM: 'msg_update_unsupported',
    ASSET_NOT_FOUND: 'msg_update_asset_missing',
    DOWNLOAD_URL_BLOCKED: 'msg_update_asset_missing',
    TARGET_NOT_FOUND: 'msg_update_target_missing',
    TARGET_NOT_WRITABLE: 'msg_update_target_not_writable',
    EXTRACTED_APP_NOT_FOUND: 'msg_update_extract_missing',
};

export function updateErrorMessage(result, t) {
    return Object.hasOwn(updateErrorKeys, result?.code)
        ? t(updateErrorKeys[result.code])
        : t('msg_update_failed', [result?.message || result?.code || t('msg_failed')]);
}
