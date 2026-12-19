export const DEFAULT_MAIN_SIDEBAR_RATIO = 0.2;
export const DEFAULT_DETAIL_HEIGHT = 184;
export const DEFAULT_DETAIL_WIDTH = 355;
export const MIN_SIDEBAR_WIDTH = 220;
export const MAX_SIDEBAR_WIDTH = 520;
export const MIN_CONTENT_WIDTH = 520;
export const MIN_DETAIL_HEIGHT = 112;
export const MAX_DETAIL_HEIGHT = 420;
export const MIN_FILE_LIST_HEIGHT = 64;
export const MIN_DETAIL_WIDTH = 300;
export const MAX_DETAIL_WIDTH = 640;
export const MIN_FILE_LIST_WIDTH = 260;
export const DETAIL_PANEL_RESIZER_WIDTH = 1;

function finiteNumber(value) {
    if (value === null || value === undefined || value === '') return null;
    const number = Number(value);
    return Number.isFinite(number) ? number : null;
}

export function clampSidebarWidth(width, containerWidth) {
    const availableWidth = Math.max(
        MIN_SIDEBAR_WIDTH,
        Math.min(
            MAX_SIDEBAR_WIDTH,
            (finiteNumber(containerWidth) || 1200) - MIN_CONTENT_WIDTH,
        ),
    );
    return Math.min(
        availableWidth,
        Math.max(MIN_SIDEBAR_WIDTH, Math.round(finiteNumber(width) || MIN_SIDEBAR_WIDTH)),
    );
}

export function resolveSidebarWidth(savedWidth, containerWidth) {
    const width = finiteNumber(savedWidth)
        ?? (finiteNumber(containerWidth) || 1200) * DEFAULT_MAIN_SIDEBAR_RATIO;
    return clampSidebarWidth(width, containerWidth);
}

// The measured area excludes the toolbar, filter strips and list status bar.
export function clampDetailHeight(height, contentHeight) {
    const availableHeight = Math.max(
        MIN_DETAIL_HEIGHT,
        (finiteNumber(contentHeight) || 700) - MIN_FILE_LIST_HEIGHT - DETAIL_PANEL_RESIZER_WIDTH,
    );
    return Math.min(
        MAX_DETAIL_HEIGHT,
        availableHeight,
        Math.max(MIN_DETAIL_HEIGHT, Math.round(finiteNumber(height) || MIN_DETAIL_HEIGHT)),
    );
}

// The toolbar can wrap at larger font sizes. Measure the space below it, including the splitter.
export function fitAutoDetailHeight(height, contentHeight, firstRowBottom) {
    if (!(contentHeight > 0 && firstRowBottom > 0)) return height;
    const available = Math.floor(contentHeight - DETAIL_PANEL_RESIZER_WIDTH - firstRowBottom);
    return Math.min(height, Math.max(MIN_DETAIL_HEIGHT, available));
}

export function resolveDetailHeight(savedHeight, contentHeight) {
    const height = finiteNumber(savedHeight);
    const autoHeight = Math.min(DEFAULT_DETAIL_HEIGHT, (finiteNumber(contentHeight) || 700) * 0.35);
    return clampDetailHeight(height > 0 ? height : autoHeight, contentHeight);
}

export function normalizeDetailPanelPosition(value) {
    return value === 'right' ? 'right' : 'bottom';
}

export function clampDetailWidth(width, containerWidth) {
    const availableWidth = Math.max(
        0,
        (finiteNumber(containerWidth) ?? 900) - MIN_FILE_LIST_WIDTH - DETAIL_PANEL_RESIZER_WIDTH,
    );
    return Math.min(
        MAX_DETAIL_WIDTH,
        availableWidth,
        Math.max(MIN_DETAIL_WIDTH, Math.round(finiteNumber(width) ?? MIN_DETAIL_WIDTH)),
    );
}

export function resolveDetailWidth(savedWidth, containerWidth) {
    const width = finiteNumber(savedWidth);
    const autoWidth = Math.min(DEFAULT_DETAIL_WIDTH, (finiteNumber(containerWidth) ?? 900) * 0.4);
    return clampDetailWidth(width > 0 ? width : autoWidth, containerWidth);
}
