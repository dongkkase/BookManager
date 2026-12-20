// GitHub Pages has no region headers. Keep detection on the device.
const homePreferences = (() => {
    const zones = {
        ko: ['Asia/Seoul', 'Asia/Pyongyang'],
        ja: ['Asia/Tokyo'],
        'zh-Hant': ['Asia/Taipei', 'Asia/Hong_Kong', 'Asia/Macau', 'Asia/Macao'],
        'zh-Hans': ['Asia/Shanghai', 'Asia/Chongqing', 'Asia/Urumqi'],
        fr: ['Europe/Paris', 'Europe/Monaco'],
        de: ['Europe/Berlin', 'Europe/Busingen', 'Europe/Vienna', 'Europe/Vaduz'],
        it: ['Europe/Rome', 'Europe/Vatican', 'Europe/San_Marino'],
        es: [
            'Europe/Madrid', 'Atlantic/Canary', 'Africa/Ceuta', 'America/Mexico_City',
            'America/Bogota', 'America/Santiago', 'America/Lima', 'America/Caracas',
            'America/Buenos_Aires', 'America/Argentina/Buenos_Aires', 'America/Montevideo',
            'America/La_Paz', 'America/Guatemala', 'America/Costa_Rica', 'America/Panama'
        ],
        'pt-BR': [
            'America/Sao_Paulo', 'America/Recife', 'America/Bahia', 'America/Manaus',
            'America/Fortaleza', 'America/Belem', 'America/Cuiaba', 'Europe/Lisbon', 'Atlantic/Azores'
        ]
    };

    function locale(tag, zone, extra = {}) {
        const [base, ...parts] = String(tag).toLowerCase().split(/[-_]/);
        if (base === 'zh') {
            if (parts.includes('hant')) return 'zh-Hant';
            if (parts.includes('hans')) return 'zh-Hans';
            if (parts.some(part => ['tw', 'hk', 'mo'].includes(part))) return 'zh-Hant';
            if (parts.length === 0 && zones['zh-Hant'].includes(zone)) return 'zh-Hant';
            return 'zh-Hans';
        }
        if (base === 'pt') return 'pt-BR';
        return ['en', 'ko', 'ja', 'fr', 'de', 'es', 'it', ...Object.keys(extra)].includes(base) ? base : null;
    }

    function automatic(languages, zone, extra = {}) {
        const regions = { ...zones, ...extra };
        const preferred = languages.map(tag => locale(tag, zone, extra)).find(Boolean);
        if (preferred && preferred !== 'en') return preferred;
        return Object.keys(regions).find(key => regions[key].includes(zone)) || 'en';
    }

    function platform(browser) {
        const os = [browser.userAgentData?.platform, browser.platform, browser.userAgent].join(' ');
        if (browser.userAgentData?.mobile || /Android|iPhone|iPad|iPod|Mobile|Windows Phone|CrOS/i.test(os)) return null;
        if (/Mac/i.test(os) && browser.maxTouchPoints > 1) return null;
        if (/Windows|Win32|Win64/i.test(os)) return 'windows';
        if (/Macintosh|MacIntel|Mac OS|macOS|MacPPC/i.test(os)) return 'mac';
        return null;
    }

    function bindLanguage(render, extra = {}) {
        const normalize = tag => locale(tag, undefined, extra);
        const key = 'bookmanager.site.language';
        const select = document.getElementById('language');
        const names = new Map([...select.options].map(option => [option.value, option.textContent]));
        const auto = automatic(
            navigator.languages?.length ? navigator.languages : [navigator.language],
            Intl.DateTimeFormat().resolvedOptions().timeZone,
            extra
        );

        function localizedURL(href, choice) {
            const url = new URL(href);
            if (choice === 'auto') url.searchParams.delete('lang');
            else url.searchParams.set('lang', choice);
            return url;
        }

        function apply(choice) {
            const lang = choice === 'auto' ? auto : choice;
            document.documentElement.lang = lang;
            select.value = choice;
            document.getElementById('selected-language').textContent = names.get(lang);
            render(lang, choice);
            select.options[0].textContent += ' (' + names.get(auto) + ')';
            for (const link of document.querySelectorAll('a[data-language-link]')) {
                link.href = localizedURL(link.href, choice).href;
                link.hreflang = lang;
            }
            document.dispatchEvent(new Event('sitelanguagechange'));
        }

        function savedLanguage() {
            try {
                return normalize(localStorage.getItem(key));
            } catch {
                return null;
            }
        }

        let saved = savedLanguage();
        function change(choice, updateURL = true) {
            if (location.protocol !== 'file:') {
                const state = { ...history.state, savedSiteLanguage: saved };
                const url = updateURL ? localizedURL(location.href, choice) : location.href;
                history.replaceState(state, '', url);
            }
            apply(choice);
        }

        // A fresh shared link takes priority. Back/forward should honor a newer choice.
        const previous = history.state?.savedSiteLanguage;
        const changed = previous !== undefined && previous !== saved;
        const requested = normalize(new URL(location.href).searchParams.get('lang'));
        change((!changed && requested) || saved || 'auto', changed);
        select.addEventListener('change', () => {
            const choice = select.value;
            try {
                if (choice === 'auto') localStorage.removeItem(key);
                else localStorage.setItem(key, choice);
                saved = normalize(choice);
            } catch {
                // The explicit choice travels with links even in private browsing.
            }
            change(choice);
        });

        // Respect a shared URL until the user changes the site language in another tab.
        function syncSavedLanguage() {
            const next = savedLanguage();
            if (next === saved) return;
            saved = next;
            change(saved || 'auto');
        }
        window.addEventListener('hashchange', () => {
            if (location.protocol !== 'file:' && history.state?.savedSiteLanguage === undefined) {
                history.replaceState({ ...history.state, savedSiteLanguage: saved }, '', location.href);
            }
        });
        window.addEventListener('storage', event => {
            if (event.key === key || event.key === null) syncSavedLanguage();
        });
        window.addEventListener('pageshow', event => {
            if (event.persisted) syncSavedLanguage();
        });
    }

    return { locale, automatic, platform, bindLanguage };
})();
