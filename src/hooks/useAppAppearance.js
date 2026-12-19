import { useCallback, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { APP_ACCENTS, appAppearance, createAppearanceWriter } from '../appAppearance';
import { fontVarsForConfig } from '../fontPolicy';

const windowFonts = fontVarsForConfig();

export function useAppAppearance(config, saveConfig, showToast, language) {
    const [draft, setDraft] = useState(null);
    const { app_color_mode: mode, app_accent: accent } = draft || appAppearance(config);
    const fonts = useMemo(() => fontVarsForConfig(config), [config?.font_family, config?.font_scale]);
    const currentDraft = useRef(null);
    const write = useMemo(() => createAppearanceWriter(saveConfig, error => {
        currentDraft.current = null;
        setDraft(null);
        if (error) showToast({ key: 'config_save_failed', values: { msg: error.message || String(error) } });
    }), [saveConfig, showToast]);

    const change = useCallback(patch => {
        const next = appAppearance({ ...(currentDraft.current || appAppearance(config)), ...patch });
        currentDraft.current = next;
        setDraft(next);
        write(next);
    }, [config, write]);

    useAppearanceRoot({ app_color_mode: mode, app_accent: accent }, language, fonts);

    return { mode, accent, change };
}

export function useAppearanceRoot(config, language, fonts = windowFonts) {
    const { app_color_mode: mode, app_accent: accent } = appAppearance(config);
    useLayoutEffect(() => {
        const root = document.documentElement;
        const [ink, tint] = APP_ACCENTS[accent][mode];
        const properties = { ...fonts, '--ui-accent': ink, '--ui-tint': tint };
        const originalLang = root.lang;
        root.lang = language;
        root.dataset.appMode = mode;
        root.dataset.appAccent = accent;
        for (const [name, value] of Object.entries(properties)) root.style.setProperty(name, value);
        return () => {
            root.lang = originalLang;
            delete root.dataset.appMode;
            delete root.dataset.appAccent;
            for (const name of Object.keys(properties)) root.style.removeProperty(name);
        };
    }, [mode, accent, fonts, language]);
}
