(() => {
    const select = document.getElementById('language');
    const fields = [...document.querySelectorAll('[data-text]')].map(element => ({
        element,
        original: [...element.childNodes],
        links: [...element.querySelectorAll('a')]
    }));
    const labels = [...document.querySelectorAll('[data-label]')].map(element => ({
        element,
        original: element.getAttribute('aria-label')
    }));
    const shots = [...document.querySelectorAll('[data-shot]')].map(link => ({
        link,
        image: link.querySelector('img'),
        file: link.getAttribute('href').split('/').pop(),
        title: link.dataset.screen,
        alt: link.querySelector('img').alt
    }));

    // Keep destinations in the original HTML. Translations supply only the link text.
    function renderText({ element, original, links }, text) {
        if (!text) {
            element.replaceChildren(...original);
            return;
        }
        let nextLink = 0;
        const parts = text.split(/(\*\*[^*]+\*\*|\[[^\]]+\]|`[^`]+`)/g);
        element.replaceChildren(...parts.map((part, index) => {
            if (index % 2 === 0) return part;
            const node = part.startsWith('[')
                ? links[nextLink++].cloneNode(false)
                : document.createElement(part.startsWith('*') ? 'strong' : 'code');
            node.textContent = part.startsWith('*') ? part.slice(2, -2) : part.slice(1, -1);
            return node;
        }));
    }

    const canonical = document.querySelector('link[rel="canonical"]');
    const articleURL = canonical.href;
    const metadata = document.querySelector('script[type="application/ld+json"]');
    const graph = JSON.parse(metadata.textContent);
    const [article, breadcrumbs] = graph['@graph'];
    const originalDescription = article.description;
    const locales = {
        en: 'en_US', ko: 'ko_KR', ja: 'ja_JP', 'zh-Hans': 'zh_CN', 'zh-Hant': 'zh_TW',
        fr: 'fr_FR', de: 'de_DE', es: 'es_ES', 'pt-BR': 'pt_BR', it: 'it_IT'
    };

    function updateMetadata(lang, messages) {
        const title = document.getElementById('guide-title').textContent;
        const description = messages.description || originalDescription;
        const url = articleURL + '?lang=' + lang;
        document.title = title + ' | BookManager';
        canonical.href = url;
        for (const meta of document.querySelectorAll('meta[name="description"], meta[property="og:description"], meta[name="twitter:description"]')) {
            meta.content = description;
        }
        for (const meta of document.querySelectorAll('meta[property="og:title"], meta[name="twitter:title"]')) {
            meta.content = document.title;
        }
        document.querySelector('meta[property="og:locale"]').content = locales[lang];
        document.querySelector('meta[property="og:url"]').content = url;
        document.querySelector('meta[property="og:image:alt"]').content = messages.icon || 'BookManager 앱 아이콘';
        Object.assign(article, { '@id': url + '#article', headline: title, description, inLanguage: lang, url, mainEntityOfPage: url });
        const [home, page] = breadcrumbs.itemListElement;
        home.item = new URL('../', articleURL).href + '?lang=' + lang;
        Object.assign(page, { name: title, item: url });
        metadata.textContent = JSON.stringify(graph);
    }

    homePreferences.bindLanguage(lang => {
        const messages = lang === 'ko' ? {} : {
            ...homeTranslations[lang],
            ...guideLabels[lang],
            ...guideTranslations[lang]
        };
        for (const field of fields) renderText(field, messages[field.element.dataset.text]);
        for (const { element, original } of labels) {
            element.setAttribute('aria-label', messages[element.dataset.label] || original);
        }
        const date = document.querySelector('time');
        date.textContent = new Intl.DateTimeFormat(lang, { dateStyle: 'long', timeZone: 'UTC' }).format(new Date(date.dateTime));
        const prefix = lang === 'ko' ? '' : lang === 'ja' ? 'ja-' : 'en-';
        for (const { link, image, file, title, alt } of shots) {
            const key = link.dataset.shot;
            link.dataset.screen = messages[key + 'Title'] || title;
            image.alt = messages[key + 'Alt'] || alt;
            link.href = 'screens/' + prefix + file;
            if (image.src !== link.href) image.src = link.href;
        }
        updateMetadata(lang, messages);
        select.closest('.language').hidden = false;
    });

    const platform = homePreferences.platform(navigator);
    if (platform) {
        const archive = platform === 'mac' ? 'BookManager-mac.zip' : 'BookManager-win.zip';
        for (const link of document.querySelectorAll('[data-download]')) {
            link.href += '/download/' + archive;
        }
    }

    const links = [...document.querySelectorAll('.toc a')];
    const sections = links.map(link => document.getElementById(link.hash.slice(1)));
    let current;
    function highlightSection() {
        const line = Math.min(innerHeight * .3, 220);
        const index = sections.findIndex(section => section.getBoundingClientRect().bottom > line);
        const next = links[index];
        if (next === current) return;
        current?.removeAttribute('aria-current');
        next?.setAttribute('aria-current', 'location');
        current = next;
    }
    highlightSection();
    document.addEventListener('sitelanguagechange', highlightSection);
    window.addEventListener('scroll', highlightSection, { passive: true });
    window.addEventListener('resize', highlightSection);
})();
