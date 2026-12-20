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

    function locale(tag, zone) {
        const [base, ...parts] = String(tag).toLowerCase().split(/[-_]/);
        if (base === 'zh') {
            if (parts.includes('hant')) return 'zh-Hant';
            if (parts.includes('hans')) return 'zh-Hans';
            if (parts.some(part => ['tw', 'hk', 'mo'].includes(part))) return 'zh-Hant';
            if (parts.length === 0 && zones['zh-Hant'].includes(zone)) return 'zh-Hant';
            return 'zh-Hans';
        }
        if (base === 'pt') return 'pt-BR';
        return ['en', 'ko', 'ja', 'fr', 'de', 'es', 'it'].includes(base) ? base : null;
    }

    function automatic(languages, zone) {
        const preferred = languages.map(tag => locale(tag, zone)).find(Boolean);
        if (preferred && preferred !== 'en') return preferred;
        return Object.keys(zones).find(key => zones[key].includes(zone)) || 'en';
    }

    function platform(browser) {
        const os = [browser.userAgentData?.platform, browser.platform, browser.userAgent].join(' ');
        if (browser.userAgentData?.mobile || /Android|iPhone|iPad|iPod|Mobile|Windows Phone|CrOS/i.test(os)) return null;
        if (/Mac/i.test(os) && browser.maxTouchPoints > 1) return null;
        if (/Windows|Win32|Win64/i.test(os)) return 'windows';
        if (/Macintosh|MacIntel|Mac OS|macOS|MacPPC/i.test(os)) return 'mac';
        return null;
    }

    return { locale, automatic, platform };
})();
