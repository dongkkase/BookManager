const readiveStores = (() => {
    function detect(browser) {
        const os = [browser.userAgentData?.platform, browser.platform, browser.userAgent].join(' ');
        if (/Windows Phone|Windows NT|Win32|Win64|CrOS/i.test(os)) return null;
        if (/Android/i.test(os)) return 'google';
        if (/iPhone|iPod|iPad|\biOS\b|iPadOS|visionOS|Macintosh|MacIntel|macOS/i.test(os)) return 'apple';
        return null;
    }

    function bind() {
        const stores = document.getElementById('stores');
        const choice = detect(navigator);
        const target = choice && document.getElementById(choice);
        const choose = document.getElementById('choose-os');
        const canOpen = typeof stores.showModal === 'function';
        for (const link of document.querySelectorAll('a[data-download]')) {
            if (target) {
                link.href = target.href;
            } else if (canOpen) {
                link.setAttribute('aria-haspopup', 'dialog');
                link.addEventListener('click', event => {
                    event.preventDefault();
                    stores.showModal();
                });
            }
        }
        if (target && choose) {
            const icon = document.getElementById('os-icon');
            icon.src = target.querySelector('span img').src;
            icon.hidden = false;
            document.querySelector('#download svg').setAttribute('hidden', '');
            if (canOpen) {
                choose.hidden = false;
                choose.addEventListener('click', () => stores.showModal());
            }
        }
        return target?.querySelector('span').textContent.trim();
    }

    return { detect, bind };
})();

(() => {
    const id = name => document.getElementById(name);
    const all = selector => [...document.querySelectorAll(selector)];
    const root = document.documentElement;
    const storeName = readiveStores.bind();
    const article = document.body.dataset.article;
    const english = {};
    const fields = all('[data-copy]');
    const labels = all('[data-label]');
    for (const el of fields) english[el.dataset.copy] = el.textContent;
    for (const el of labels) english[el.dataset.label] = el.getAttribute('aria-label');
    const canonical = document.querySelector('link[rel="canonical"]');
    const permanentURL = canonical.href;
    const metadata = document.querySelector('script[type="application/ld+json"]');
    const entity = JSON.parse(metadata.textContent);
    const shots = all('[data-shot]');
    const gallery = document.querySelector('.devices');
    const views = all('[data-view]');
    const themes = all('[data-theme]');
    const devices = all('[data-device]');
    const forms = all('button[data-form]');
    const compact = matchMedia('(max-width: 760px)');
    const mixed = { phone: 'dark', pad: 'light', duo: 'dancheong' };
    let view = 'now';
    let theme = 'mixed';
    let device = 'phone';
    let form = 'fold';
    let text;
    const comic = gallery && bindComicTurns(gallery, shots, showScreens);

    function select(items, attribute, selected) {
        for (const button of items) {
            button.setAttribute('aria-pressed', String(button.dataset[attribute] === selected));
        }
    }

    function showScreens() {
        for (const link of shots) {
            const type = link.dataset.shot;
            const format = type === 'duo' ? form : type;
            const image = link.querySelector('img');
            const topic = link.dataset.topic || view;
            const isHome = topic === 'now';
            const style = theme === 'mixed' ? mixed[type] : theme;
            const asset = isHome ? style : topic;
            const lang = ['comic', 'reader'].includes(topic) ? 'all' : root.lang === 'it' ? 'en' : root.lang;
            const folder = gallery ? 'home/screens/' : '../home/screens/';
            const source = topic === 'comic' && comic ? comic.folder(format) : folder;
            const path = source + lang + '-' + format + '-' + asset + '.webp';
            const state = type === 'duo' && (form === 'fold' ? text.closedDuo : text.openDuo);
            image.alt = [link.dataset.name, state, text[article || topic], isHome && text[style]].filter(Boolean).join(' · ');
            link.setAttribute('aria-label', text.expand + ' · ' + image.alt);
            link.href = path;
            if (image.getAttribute('src') !== path) image.src = path;
        }
        if (!gallery) return;
        gallery.dataset.active = device;
        gallery.dataset.form = form;
        comic.update(view === 'comic');
        select(forms, 'form', form);
        select(views, 'view', view);
        select(devices, 'device', device);
        select(themes, 'theme', compact.matches && theme === 'mixed' ? mixed[device] : theme);
        document.querySelector('.themes').hidden = view !== 'now';
        for (const caption of all('.preview figcaption p')) caption.hidden = caption.dataset.copy !== view + 'Info';
    }

    function bindGroup(items, choose) {
        for (const [index, button] of items.entries()) {
            button.addEventListener('click', () => {
                if (button.getAttribute('aria-pressed') === 'true') return;
                if (button.dataset.view && window.homeMotion?.enabled()) {
                    const from = items.find(el => el.getAttribute('aria-pressed') === 'true').getBoundingClientRect();
                    const to = button.getBoundingClientRect();
                    button.style.setProperty('--from-tab', 'translate(' + (from.x - to.x) + 'px,' +
                        (from.y - to.y) + 'px) scaleX(' + from.width / to.width + ')');
                }
                choose(button.dataset);
                showScreens();
                window.homeMotion?.animate(gallery, { opacity: [.68, 1] }, { duration: .25 });
            });
            button.addEventListener('keydown', event => {
                if (!['ArrowLeft', 'ArrowRight'].includes(event.key)) return;
                event.preventDefault();
                const direction = event.key === 'ArrowRight' ? 1 : -1;
                let next = index;
                do {
                    next = (next + items.length + direction) % items.length;
                } while (next !== index && !items[next].getClientRects().length);
                items[next].focus();
                items[next].click();
            });
        }
    }

    bindGroup(views, selected => { view = selected.view; });
    bindGroup(themes, selected => { theme = selected.theme; });
    bindGroup(devices, selected => { device = selected.device; });
    bindGroup(forms, selected => { form = selected.form; });
    compact.addEventListener('change', showScreens);

    function translate(lang, choice) {
        text = { ...english, ...readiveTranslations[lang], ...window.guideTranslations?.[lang] };
        for (const el of fields) el.textContent = text[el.dataset.copy];
        for (const el of labels) el.setAttribute('aria-label', text[el.dataset.label]);
        if (article) document.title = text[article] + ' · Readive';
        if (storeName) {
            for (const link of all('[data-download]')) {
                link.setAttribute('aria-label', text.download + ' · ' + storeName);
            }
        }
        const url = new URL(permanentURL);
        if (choice !== 'auto') url.searchParams.set('lang', lang);
        canonical.href = url.href;
        document.querySelector('meta[property="og:url"]').content = url.href;
        const description = id('pitch').textContent;
        for (const meta of all('meta[name="description"], meta[property="og:description"], meta[name="twitter:description"]')) {
            meta.content = description;
        }
        for (const meta of all('meta[property="og:title"], meta[name="twitter:title"]')) meta.content = document.title;
        Object.assign(entity, { description, url: url.href });
        if (entity['@type'] === 'Article') Object.assign(entity, { headline: id('headline').textContent, inLanguage: lang });
        metadata.textContent = JSON.stringify(entity);
        showScreens();
    }

    homePreferences.bindLanguage(translate, {
        ru: ['Europe/Moscow', 'Europe/Kaliningrad', 'Europe/Volgograd', 'Europe/Samara',
            'Asia/Yekaterinburg', 'Asia/Novosibirsk', 'Asia/Omsk', 'Asia/Irkutsk', 'Asia/Vladivostok']
    });

    const toggle = document.querySelector('.mobile-toggle');
    const nav = id('navigation');
    function setMenu(open) {
        nav.classList.toggle('open', open);
        toggle.setAttribute('aria-expanded', String(open));
        if (open) nav.querySelector('a').focus();
    }
    toggle.addEventListener('click', () => setMenu(!nav.classList.contains('open')));
    nav.addEventListener('click', () => setMenu(false));
    for (const event of ['click', 'focusin']) {
        document.addEventListener(event, e => {
            if (!nav.contains(e.target) && !toggle.contains(e.target)) setMenu(false);
        });
    }
    document.addEventListener('keydown', event => {
        if (event.key === 'Escape' && nav.classList.contains('open')) {
            setMenu(false);
            toggle.focus();
        }
    });

    const cost = id('cost');
    if (cost) {
        const reveal = () => { if (location.hash === '#cost') cost.open = true; };
        reveal();
        window.addEventListener('hashchange', reveal);
        document.querySelector('[href="#cost"]').addEventListener('click', () => { cost.open = true; });
    }
    root.classList.add('enhanced');
})();
