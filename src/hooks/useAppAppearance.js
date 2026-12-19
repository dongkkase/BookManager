import { useCallback, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react';
import { APP_ACCENTS, APP_SLIDERS, appAppearance, createAppearanceWriter, workspaceAppearance } from '../appAppearance';
import { fontVarsForConfig } from '../fontPolicy';

const windowFonts = fontVarsForConfig();
const systemScheme = globalThis.matchMedia?.('(prefers-color-scheme: dark)');

function watchScheme(notify) {
    systemScheme?.addEventListener('change', notify);
    return () => systemScheme?.removeEventListener('change', notify);
}

const skipScheme = () => () => {};
const isDark = () => !!systemScheme?.matches;

export function useAppAppearance(config, saveConfig, showToast, language) {
    const [draft, setDraft] = useState(null);
    const settings = draft || workspaceAppearance(config);
    const fonts = useMemo(() => fontVarsForConfig(config), [config?.font_family, config?.font_scale]);
    const currentDraft = useRef(null);
    const deferred = useRef(null);
    const write = useMemo(() => createAppearanceWriter(saveConfig, error => {
        if (deferred.current !== null) return;
        currentDraft.current = null;
        setDraft(null);
        if (error) showToast({ key: 'config_save_failed', values: { msg: error.message || String(error) } });
    }), [saveConfig, showToast]);

    const flush = useCallback(() => {
        if (deferred.current === null) return;
        clearTimeout(deferred.current);
        deferred.current = null;
        write(currentDraft.current);
    }, [write]);

    useLayoutEffect(() => {
        window.addEventListener('pagehide', flush);
        return () => {
            window.removeEventListener('pagehide', flush);
            flush();
        };
    }, [flush]);

    const change = useCallback((patch, preview = false) => {
        const next = workspaceAppearance({ ...(currentDraft.current || workspaceAppearance(config)), ...patch });
        currentDraft.current = next;
        setDraft(next);
        clearTimeout(deferred.current);
        // Preview every step, save once on release or when input pauses.
        deferred.current = preview ? setTimeout(flush, 300) : null;
        if (!preview) write(next);
    }, [config, flush, write]);

    const mode = useAppearanceRoot(settings, language, fonts);
    const { app_style, app_background, app_radius, app_top_glow, app_surface_opacity, app_surface_brightness } = settings;
    useLayoutEffect(() => {
        const root = document.documentElement;
        root.dataset.appStyle = app_style;
        root.dataset.appBackground = app_background;
        root.dataset.appRadius = app_radius;
    }, [app_style, app_background, app_radius]);

    // Keep the backdrop mounted during a drag. Removing it on each step invalidates every pane.
    useLayoutEffect(() => {
        const root = document.documentElement;
        root.toggleAttribute('data-app-backdrop', app_background !== 'plain' || app_top_glow > 0
            || app_surface_opacity !== APP_SLIDERS.app_surface_opacity.initial);
        root.toggleAttribute('data-app-shaded', app_surface_brightness !== APP_SLIDERS.app_surface_brightness.initial);
        root.style.setProperty('--app-top-glow', app_top_glow + '%');
        root.style.setProperty('--app-surface-opacity', app_surface_opacity + '%');
        root.style.setProperty('--app-brightness', app_surface_brightness + '%');
    }, [app_background, app_top_glow, app_surface_opacity, app_surface_brightness]);

    useLayoutEffect(() => () => {
        const root = document.documentElement;
        delete root.dataset.appStyle;
        delete root.dataset.appBackground;
        delete root.dataset.appRadius;
        root.removeAttribute('data-app-backdrop');
        root.removeAttribute('data-app-shaded');
        root.style.removeProperty('--app-top-glow');
        root.style.removeProperty('--app-surface-opacity');
        root.style.removeProperty('--app-brightness');
    }, []);

    return { mode, settings, change, flush };
}

export function useAppearanceRoot(config, language, fonts = windowFonts) {
    const { app_color_mode: preference, app_accent: accent } = appAppearance(config);
    const dark = useSyncExternalStore(preference === 'system' ? watchScheme : skipScheme, isDark);
    const mode = preference === 'system' ? (dark ? 'dark' : 'light') : preference;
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
    return mode;
}
