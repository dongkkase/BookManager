(() => {
    const byId = id => document.getElementById(id);
    const all = selector => [...document.querySelectorAll(selector)];
    const root = document.documentElement;
    const language = byId('language');
    const languageNames = new Map([...language.options].map(item => [item.value, item.textContent]));
    const preferenceKey = 'bookmanager.site.language';
    const url = new URL(location.href);
    const auto = homePreferences.automatic(
        navigator.languages?.length ? navigator.languages : [navigator.language],
        Intl.DateTimeFormat().resolvedOptions().timeZone
    );
    const copy = all('[data-copy]');
    const labels = all('[data-label]');
    const english = { downloadFor: byId('download-label').dataset.format };
    for (const el of copy) english[el.dataset.copy] = el.textContent;
    for (const el of labels) english[el.dataset.label] = el.getAttribute('aria-label');

    const platform = homePreferences.platform(navigator);
    const download = byId('download');
    const choose = byId('choose-os');
    const systems = byId('systems');
    const views = all('[data-view]');
    const screen = byId('screen');
    const zoom = byId('zoom');
    const motion = window.homeMotion;
    let view = views[0];
    let previousScreen;

    function updateScreen(path, changing) {
        if (screen.getAttribute('src') === path) return;
        if (changing && motion?.enabled() && screen.complete && screen.naturalWidth) {
            previousScreen?.remove();
            previousScreen = screen.cloneNode();
            previousScreen.removeAttribute('id');
            previousScreen.removeAttribute('loading');
            previousScreen.className = 'previous';
            previousScreen.alt = '';
            screen.after(previousScreen);
        }
        screen.src = path;
        zoom.href = screen.src;
    }

    screen.addEventListener('load', async () => {
        const old = previousScreen;
        if (!old) return;
        await motion.animate(old, { opacity: [1, 0] }, { duration: .28 });
        old.remove();
        if (previousScreen === old) previousScreen = null;
    });
    screen.addEventListener('error', () => {
        previousScreen?.remove();
        previousScreen = null;
    });

    function showView(button) {
        const changing = view !== button;
        const name = button.dataset.view;
        const lang = ['ko', 'ja'].includes(root.lang) ? root.lang : 'en';
        if (changing && motion?.enabled()) {
            const from = view.getBoundingClientRect();
            const to = button.getBoundingClientRect();
            button.style.setProperty('--from-tab', `translate(${from.left - to.left}px, ${from.top - to.top}px) scaleX(${from.width / to.width})`);
        }
        view = button;
        for (const item of views) item.setAttribute('aria-pressed', String(item === button));
        for (const info of all('figcaption p')) {
            info.hidden = info.dataset.copy !== name + 'Info';
            if (changing && !info.hidden) {
                motion?.animate(info, { opacity: [0, 1], transform: ['translateY(6px)', 'translateY(0px)'] }, { duration: .28 });
            }
        }
        screen.alt = 'BookManager · ' + button.textContent;
        updateScreen('home/screens/' + lang + '-' + name + '.webp', changing);
    }

    function translate(choice) {
        const lang = choice === 'auto' ? auto : choice;
        const messages = homeTranslations[lang] || english;
        root.lang = lang;
        language.value = choice;
        byId('selected-language').textContent = languageNames.get(lang);
        for (const el of copy) el.textContent = messages[el.dataset.copy];
        language.options[0].textContent += ' (' + languageNames.get(auto) + ')';
        for (const el of labels) el.setAttribute('aria-label', messages[el.dataset.label]);
        for (const link of all('[data-readive]')) link.href = lang === 'ko' ? 'readive/' : 'readive/en/';
        for (const meta of all('meta[name="description"], meta[property="og:description"]')) meta.content = messages.pitch;
        document.querySelector('meta[property="og:title"]').content = document.title;
        const canonical = new URL('https://dongkkase.github.io/BookManager/');
        if (choice !== 'auto') canonical.searchParams.set('lang', lang);
        document.querySelector('link[rel="canonical"]').href = canonical;
        document.querySelector('meta[property="og:url"]').content = canonical;
        if (platform) {
            const os = platform === 'mac' ? 'macOS' : 'Windows';
            byId('download-label').textContent = messages.downloadFor.replace('{os}', os);
        }
        showView(view);
    }

    let saved;
    try {
        saved = localStorage.getItem(preferenceKey);
    } catch {
        // A blocked storage area should not disable language switching.
    }
    translate(homePreferences.locale(url.searchParams.get('lang')) || homePreferences.locale(saved) || 'auto');
    language.addEventListener('change', () => {
        const choice = language.value;
        translate(choice);
        const current = new URL(location.href);
        if (choice === 'auto') current.searchParams.delete('lang');
        else current.searchParams.set('lang', choice);
        try {
            if (choice === 'auto') localStorage.removeItem(preferenceKey);
            else localStorage.setItem(preferenceKey, choice);
        } catch {
            // An explicit language in the URL still works in private browsing.
        }
        if (current.protocol !== 'file:') history.replaceState(null, '', current);
    });

    function setSystems(open) {
        systems.hidden = !open;
        choose.setAttribute('aria-expanded', String(open));
        if (!platform) download.setAttribute('aria-expanded', String(open));
    }

    if (platform) {
        const icon = byId('os-icon');
        icon.src = byId(platform).querySelector('img').src;
        icon.hidden = false;
        byId('generic-icon').setAttribute('hidden', '');
        download.href = byId(platform).href;
    } else {
        download.setAttribute('role', 'button');
        download.setAttribute('aria-controls', 'systems');
        download.setAttribute('aria-expanded', 'false');
        download.addEventListener('click', event => {
            event.preventDefault();
            setSystems(systems.hidden);
        });
        download.addEventListener('keydown', event => {
            if (event.key === ' ') {
                event.preventDefault();
                download.click();
            }
        });
    }

    choose.addEventListener('click', () => setSystems(systems.hidden));
    systems.addEventListener('click', () => setSystems(false));
    const toggle = document.querySelector('.mobile-toggle');
    const nav = byId('navigation');
    function setNavigation(open) {
        toggle.setAttribute('aria-expanded', String(open));
        nav.classList.toggle('open', open);
    }
    toggle.addEventListener('click', () => {
        const open = !nav.classList.contains('open');
        setNavigation(open);
        if (open) nav.querySelector('a').focus();
    });
    nav.addEventListener('click', () => setNavigation(false));
    function dismissPopovers(event) {
        if (!event.target.closest('.get-app')) setSystems(false);
        if (!nav.contains(event.target) && !toggle.contains(event.target)) setNavigation(false);
    }
    document.addEventListener('click', dismissPopovers);
    document.addEventListener('focusin', dismissPopovers);
    document.addEventListener('keydown', event => {
        if (event.key !== 'Escape') return;
        if (!systems.hidden) {
            setSystems(false);
            choose.focus();
        }
        if (nav.classList.contains('open')) {
            setNavigation(false);
            toggle.focus();
        }
    });

    for (const [i, item] of views.entries()) {
        item.addEventListener('click', () => showView(item));
        item.addEventListener('keydown', event => {
            if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
            event.preventDefault();
            const direction = event.key === 'ArrowRight' ? 1 : -1;
            const next = views[(i + views.length + direction) % views.length];
            next.focus();
            showView(next);
        });
    }
    byId('live').addEventListener('click', () => byId('waiting').showModal());

    const tour = byId('tour');
    const player = byId('player');
    const watch = byId('watch');
    const youtubeId = 'i9pdW5G_2gA';

    function playLocal() {
        const video = document.createElement('video');
        video.src = watch.href;
        video.poster = 'home/tour.jpg';
        video.controls = true;
        video.playsInline = true;
        video.setAttribute('aria-label', watch.textContent.trim());
        player.replaceChildren(video);
        byId('local-video').hidden = true;
        video.play().catch(() => {});
    }

    watch.addEventListener('click', event => {
        event.preventDefault();
        tour.showModal();
        if (!youtubeId || location.protocol === 'file:') {
            playLocal();
            return;
        }
        const iframe = document.createElement('iframe');
        iframe.title = watch.textContent.trim();
        iframe.referrerPolicy = 'strict-origin-when-cross-origin';
        iframe.allow = 'autoplay; encrypted-media; picture-in-picture; fullscreen';
        iframe.allowFullscreen = true;
        iframe.src = 'https://www.youtube-nocookie.com/embed/' + youtubeId + '?autoplay=1&playsinline=1&rel=0';
        player.replaceChildren(iframe);
        byId('youtube-link').href = 'https://www.youtube.com/watch?v=' + youtubeId;
        byId('local-video').hidden = false;
        tour.querySelector('.alternatives').hidden = false;
    });
    byId('local-video').addEventListener('click', playLocal);
    tour.addEventListener('close', () => player.replaceChildren());
})();
