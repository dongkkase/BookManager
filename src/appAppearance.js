export const APP_ACCENTS = Object.freeze({
    violet: { light: ['#5742d4', '#ebe9ff'], dark: ['#b4a6ff', '#363058'] },
    mint: { light: ['#00755f', '#d8f3e9'], dark: ['#66e2bf', '#183e38'] },
    blue: { light: ['#175ac5', '#e4efff'], dark: ['#8fbaff', '#1c385f'] },
    rose: { light: ['#b22e61', '#ffe6f0'], dark: ['#ff9bc3', '#52273d'] },
    amber: { light: ['#954b07', '#fff0d7'], dark: ['#ffc16d', '#503719'] },
});

export function appAppearance(config) {
    const accent = config?.app_accent;
    return {
        app_color_mode: config?.app_color_mode === 'dark' ? 'dark' : 'light',
        app_accent: typeof accent === 'string' && Object.hasOwn(APP_ACCENTS, accent) ? accent : 'blue',
    };
}

export function nextAccent(current, key) {
    const accents = Object.keys(APP_ACCENTS);
    const index = accents.indexOf(current);
    switch (key) {
        case 'Home': return accents[0];
        case 'End': return accents.at(-1);
        case 'ArrowUp':
        case 'ArrowLeft': return accents[(index + accents.length - 1) % accents.length];
        case 'ArrowDown':
        case 'ArrowRight': return accents[(index + 1) % accents.length];
        default: return null;
    }
}

// Keep only the newest pending choice while a preferences write is in flight.
export function createAppearanceWriter(save, onSettled) {
    let writing = false;
    let pending;
    return async choice => {
        pending = appAppearance(choice);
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
