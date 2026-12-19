// Swatches retain their hue in the picker. Text and selection colors are tuned for each mode.
export const ACCENT_SWATCHES = Object.freeze({
    snow: '#ffffff',
    tangerine: '#ff8449',
    orange: '#ff9e3e',
    amber: '#ffb634',
    honey: '#ffc442',
    gold: '#edcf33',
    lemon: '#dcda26',
    lime: '#b9d31d',
    leaf: '#91cb45',
    grass: '#69be53',
    green: '#36bc68',
    jade: '#28c17b',
    emerald: '#15ba8b',
    mint: '#28c59c',
    lagoon: '#20b6aa',
    teal: '#1ea7a1',
    graphite: '#92979e',
    salmon: '#ffa387',
    peach: '#ffb986',
    apricot: '#ffc996',
    wheat: '#f5d59b',
    butter: '#f6e292',
    vanilla: '#efe596',
    pear: '#d3e88b',
    matcha: '#b4d887',
    pistachio: '#a1d697',
    sage: '#8fc68d',
    clover: '#80d698',
    seafoam: '#88dfb4',
    aqua: '#75daba',
    celadon: '#75c8b5',
    opal: '#79d5cc',
    turquoise: '#00c6cd',
    cyan: '#00bfea',
    sky: '#29adfc',
    azure: '#4393ff',
    blue: '#407afa',
    indigo: '#5763eb',
    iris: '#7c74ff',
    violet: '#925bfb',
    orchid: '#b458f0',
    purple: '#cf5aef',
    magenta: '#e948cc',
    fuchsia: '#f556ac',
    rose: '#f3488e',
    raspberry: '#f9436b',
    poppy: '#fa5356',
    coral: '#ff6d5d',
    ice: '#83dce3',
    frost: '#80d1ed',
    glacier: '#82c3fa',
    denim: '#87b5f7',
    periwinkle: '#95adff',
    mist: '#a2a7ef',
    lavender: '#b1a2fe',
    lilac: '#c3a5fa',
    wisteria: '#d6a4f4',
    mauve: '#e4a9e7',
    blossom: '#f1a5d9',
    pink: '#f89fc6',
    petal: '#f9a4b2',
    blush: '#f59a9f',
    melon: '#fcaaa1',
    flamingo: '#ffad95',
});

const originalAccents = {
    violet: { light: ['#5742d4', '#ebe9ff'], dark: ['#b4a6ff', '#363058'] },
    mint: { light: ['#00755f', '#d8f3e9'], dark: ['#66e2bf', '#183e38'] },
    blue: { light: ['#175ac5', '#e4efff'], dark: ['#8fbaff', '#1c385f'] },
    rose: { light: ['#b22e61', '#ffe6f0'], dark: ['#ff9bc3', '#52273d'] },
    amber: { light: ['#954b07', '#fff0d7'], dark: ['#ffc16d', '#503719'] },
};

function mix(channels, target, weight) {
    return '#' + channels.map((channel, i) => Math.round(channel + (target[i] - channel) * weight)
        .toString(16).padStart(2, '0')).join('');
}

function channels(hex) {
    return hex.slice(1).match(/../g).map(value => parseInt(value, 16));
}

function luminance(hex) {
    return channels(hex).map(value => value / 255)
        .map(value => value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4)
        .reduce((sum, value, i) => sum + value * [0.2126, 0.7152, 0.0722][i], 0);
}

export function swatchInk(hex) {
    return luminance(hex) > 0.179 ? '#000000' : '#ffffff';
}

function accentTones(swatch) {
    const rgb = channels(swatch);
    const white = [255, 255, 255];
    let light = swatch;
    let dark = swatch;
    // Keep the text legible on both the tinted selection and the solid button.
    for (let i = 1; luminance(light) > 0.125; i++) light = mix(rgb, [0, 0, 0], i / 50);
    for (let i = 1; luminance(dark) < 0.45; i++) dark = mix(rgb, white, i / 50);
    const paper = mix(channels(light), white, 0.87);
    const shade = mix(channels(dark), [16, 24, 31], 0.83);
    return { light: [light, paper], dark: [dark, shade] };
}

export const APP_ACCENTS = Object.freeze(Object.fromEntries(Object.entries(ACCENT_SWATCHES)
    .map(([key, swatch]) => [key, originalAccents[key] || accentTones(swatch)])));

export const APP_MODES = ['light', 'dark', 'system'];
export const APP_STYLES = ['standard', 'classic'];
export const BASIC_PATTERNS = [
    'dots', 'cross', 'grid', 'blueprint',
    'linen', 'ruled', 'rings', 'weave', 'confetti',
];
export const BASIC_BACKGROUNDS = [
    'plain', ...BASIC_PATTERNS,
    'halo', 'horizon', 'spotlight', 'clouds', 'dusk',
    'meadow', 'ocean', 'aurora', 'prism', 'sunset',
];

// Preserve the preview's repeat width and unrounded viewBox aspect ratio.
const patternTiles = {
    'kr-dancheong': { width: 190, ratio: 1 },
    'kr-jogakbo': { width: 254, ratio: 224 / 256 },
    'kr-kkotsal': { width: 140, ratio: 83.138 / 144 },
    'us-ohio-star': { width: 214, ratio: 1 },
    'us-fraktur': { width: 270, ratio: 202 / 284 },
    'us-deco': { width: 133, ratio: 192 / 124 },
    'jp-seigaiha': { width: 88, ratio: 56 / 104 },
    'jp-asanoha': { width: 118, ratio: 83.138 / 144 },
    'jp-ume': { width: 294, ratio: 240 / 320 },
    'cn-cloud': { width: 245, ratio: 184 / 264 },
    'cn-leiwen': { width: 114, ratio: 1 },
    'cn-peony': { width: 260, ratio: 216 / 296 },
    'fr-jouy': { width: 364, ratio: 340 / 400 },
    'fr-lys': { width: 130, ratio: 160 / 148 },
    'fr-nouveau': { width: 182, ratio: 276 / 196 },
};
export const WORLD_PATTERNS = Object.keys(patternTiles);
export const APP_BACKGROUNDS = [...BASIC_BACKGROUNDS, ...WORLD_PATTERNS];

export function patternImage(id, mode) {
    const url = new URL(`./images/patterns/${mode}/${id}.svg`, import.meta.url);
    return `url("${url.href}")`;
}

export function patternSize(id, scale) {
    const tile = patternTiles[id];
    const width = Math.round(tile.width * scale / 100);
    return width + 'px ' + Math.round(width * tile.ratio) + 'px';
}

export const patternDensity = mode => mode === 'dark' ? 18 : 13;

export const APP_RADII = ['square', 'default', 'round', 'pill'];
export const PATTERN_SLIDERS = {
    app_pattern_scale: { label: 'patternScale', min: 55, max: 200, step: 5, initial: 100 },
    // null follows the effective theme. Zero is an explicit, fully faded background.
    app_pattern_density: { label: 'patternDensity', min: 0, max: 35, step: 1, initial: null },
};
export const APP_SLIDERS = {
    app_top_glow: { label: 'glow', min: 0, max: 200, step: 10, initial: 0 },
    app_surface_opacity: { label: 'opacity', min: 80, max: 100, step: 1, initial: 92 },
    app_surface_brightness: { label: 'brightness', min: 0, max: 100, step: 5, initial: 50 },
};
const allSliders = Object.entries({ ...APP_SLIDERS, ...PATTERN_SLIDERS });

function choice(value, options) {
    return options.includes(value) ? value : options[0];
}

// Only these two preferences cross the viewer IPC boundary.
export function appAppearance(config) {
    const accent = config?.app_accent;
    return {
        app_color_mode: choice(config?.app_color_mode, APP_MODES),
        app_accent: typeof accent === 'string' && Object.hasOwn(APP_ACCENTS, accent) ? accent : 'blue',
    };
}

export function workspaceAppearance(config) {
    const appearance = {
        ...appAppearance(config),
        app_style: choice(config?.app_style, APP_STYLES),
        app_background: choice(config?.app_background, APP_BACKGROUNDS),
        app_radius: APP_RADII.includes(config?.app_radius) ? config.app_radius : 'default',
    };
    for (const [key, { initial, min, max, step }] of allSliders) {
        const value = config?.[key];
        appearance[key] = Number.isFinite(value)
            ? Math.min(max, Math.max(min, Math.round(value / step) * step))
            : initial;
    }
    return appearance;
}

export function nextChoice(options, current, key, columns = 1) {
    const index = options.indexOf(current);
    const count = options.length;
    switch (key) {
        case 'Home': return options[0];
        case 'End': return options.at(-1);
        case 'ArrowUp': return options[(index + count - columns) % count];
        case 'ArrowLeft': return options[(index + count - 1) % count];
        case 'ArrowDown': return options[(index + columns) % count];
        case 'ArrowRight': return options[(index + 1) % count];
        default: return null;
    }
}

// Keep only the newest pending choice while a preferences write is in flight.
export function createAppearanceWriter(save, onSettled) {
    let writing = false;
    let pending;
    return async choice => {
        pending = workspaceAppearance(choice);
        if (writing) return;
        writing = true;
        try {
            while (pending) {
                const value = pending;
                pending = null;
                let failure;
                try {
                    await save(value);
                } catch (error) {
                    failure = error;
                }
                if (!pending) onSettled(failure);
            }
        } finally {
            writing = false;
        }
    };
}
