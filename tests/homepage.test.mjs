import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { test } from 'node:test';
import { runInNewContext } from 'node:vm';

const docs = new URL('../docs/', import.meta.url);
const read = path => readFileSync(new URL(path, docs), 'utf8');
const html = read('index.html');
const preferences = runInNewContext(read('home/preferences.js') + '\nhomePreferences');
const translations = runInNewContext(read('home/locales.js') + '\nhomeTranslations');

test('language detection handles regional and script tags, then falls back to English', () => {
    const cases = [
        [['en-US'], 'Asia/Seoul', 'ko'],
        [['en'], 'Asia/Tokyo', 'ja'],
        [['zh'], 'Asia/Taipei', 'zh-Hant'],
        [['zh-Hant-CN'], 'Asia/Shanghai', 'zh-Hant'],
        [['zh-Hans-HK'], 'Asia/Hong_Kong', 'zh-Hans'],
        [['zh-HK'], 'UTC', 'zh-Hant'],
        [['zh-MO'], 'UTC', 'zh-Hant'],
        [['zh-SG'], 'UTC', 'zh-Hans'],
        [['fr-CA', 'en'], 'America/Toronto', 'fr'],
        [['de-CH'], 'Europe/Zurich', 'de'],
        [['pt-PT'], 'UTC', 'pt-BR'],
        [['es-MX'], 'UTC', 'es'],
        [['it-IT'], 'UTC', 'it'],
        [['xx', 'ko-KR'], 'UTC', 'ko'],
        [['xx'], 'UTC', 'en'],
        [[], undefined, 'en']
    ];
    for (const [languages, zone, expected] of cases) {
        assert.equal(preferences.automatic(languages, zone), expected, [languages, zone].join(' '));
    }
    assert.equal(preferences.locale('unknown'), null);
    assert.equal(preferences.locale('zh_TW'), 'zh-Hant');
});

test('manual language follows internal links and survives history, storage changes and blocked storage', () => {
    function openPage(href, storage, previousState = null) {
        const select = new EventTarget();
        select.options = ['auto', 'en', ...Object.keys(translations)].map(value => ({ value, textContent: value }));
        const link = { href: 'https://example.org/BookManager/index.html?ref=nav#guides' };
        const location = new URL(href);
        const history = {
            state: previousState,
            replaceState(state, unused, url) {
                this.state = state;
                location.href = url;
            }
        };
        const window = new EventTarget();
        const document = Object.assign(new EventTarget(), {
            documentElement: {},
            getElementById: id => id === 'language' ? select : {},
            querySelectorAll: () => [link]
        });
        const site = runInNewContext(read('home/preferences.js') + '\nhomePreferences', {
            URL, Event, history, location, window, document, localStorage: storage, navigator: { languages: ['ja-JP'] }
        });
        site.bindLanguage(() => { select.options[0].textContent = 'Auto'; });
        function choose(value) {
            select.value = value;
            select.dispatchEvent(new Event('change'));
        }
        return { select, link, location, history, window, choose };
    }

    const url = 'https://example.org/BookManager/guides/nas-library.html?lang=zh-TW#connect';
    const storage = {
        saved: 'fr',
        getItem() { return this.saved; },
        setItem(key, value) { this.saved = value; },
        removeItem() { this.saved = null; }
    };
    const page = openPage(url, storage);
    assert.equal(page.select.value, 'zh-Hant');
    assert.equal(storage.saved, 'fr');
    assert.equal(openPage(url, storage, page.history.state).select.value, 'zh-Hant');
    storage.saved = 'de';
    assert.equal(openPage(url, storage, page.history.state).select.value, 'de');
    page.window.dispatchEvent(Object.assign(new Event('storage'), { key: 'bookmanager.site.language' }));
    assert.equal(page.select.value, 'de');
    assert.equal(page.link.href, 'https://example.org/BookManager/index.html?ref=nav&lang=de#guides');
    page.choose('auto');
    assert.equal(storage.saved, null);
    assert.equal(page.location.search, '');
    assert.equal(page.link.hreflang, 'ja');
    assert.equal(page.link.href, 'https://example.org/BookManager/index.html?ref=nav#guides');

    const blocked = openPage(url, null);
    blocked.choose('pt-BR');
    assert.equal(blocked.location.search + blocked.location.hash, '?lang=pt-BR#connect');
    assert.equal(new URL(blocked.link.href).searchParams.get('lang'), 'pt-BR');
});

test('only supported desktop devices get a direct download', () => {
    const testPlatforms = [
        [{ userAgentData: { platform: 'Windows' } }, 'windows'],
        [{ platform: 'Win32', maxTouchPoints: 10 }, 'windows'],
        [{ userAgent: 'Windows NT 10.0; Win64; x64' }, 'windows'],
        [{ userAgentData: { platform: 'macOS' } }, 'mac'],
        [{ platform: 'MacIntel', maxTouchPoints: 0 }, 'mac'],
        [{ userAgent: 'Macintosh; Intel Mac OS X 10_15_7' }, 'mac'],
        [{ platform: 'MacIntel', maxTouchPoints: 5 }, null],
        [{ userAgent: 'iPhone; CPU iPhone OS 16_0 like Mac OS X' }, null],
        [{ userAgent: 'Windows Phone 10.0' }, null],
        [{ userAgentData: { platform: 'Android', mobile: true } }, null],
        [{ platform: 'Linux x86_64' }, null],
        [{ userAgent: 'X11; CrOS x86_64' }, null],
        [{}, null]
    ];
    for (const [browser, expected] of testPlatforms) {
        assert.equal(preferences.platform(browser), expected, JSON.stringify(browser));
    }
    const release = 'https://github.com/dongkkase/BookManager/releases/latest/download/';
    assert.ok(html.includes('id="windows" href="' + release + 'BookManager-win.zip"'));
    assert.ok(html.includes('id="mac" href="' + release + 'BookManager-mac.zip"'));
});

test('each language covers all page text and accessible labels', () => {
    const keys = new Set([...html.matchAll(/data-(?:copy|label)="(\w+)"/g)].map(match => match[1]));
    keys.add('downloadFor');
    const languages = [...html.matchAll(/<option value="([^"]+)" lang=/g)].map(match => match[1]);
    assert.deepEqual(languages, ['en', ...Object.keys(translations)]);
    for (const lang of languages) {
        assert.ok(html.includes('hreflang="' + lang + '"'));
        assert.equal(preferences.locale(lang), lang);
        if (lang === 'en') continue;
        const text = translations[lang];
        assert.deepEqual(new Set(Object.keys(text)), keys, lang);
        for (const key of keys) assert.ok(text[key].trim(), lang + '.' + key);
        assert.equal(text.downloadFor.split('{os}').length, 2);
    }
    assert.equal(translations.ko.soon, '준비중입니다');
});

test('the gallery, navigation and local media resolve under the Pages project path', () => {
    for (const [, view] of html.matchAll(/data-view="(\w+)"/g)) {
        assert.ok(html.includes('data-copy="' + view + 'Info"'));
        for (const lang of ['en', 'ko', 'ja']) {
            const asset = 'home/screens/' + lang + '-' + view + '.webp';
            assert.ok(existsSync(new URL(asset, docs)), asset);
        }
    }
    for (const [, link] of html.matchAll(/(?:href|src)="([^"]+)"/g)) {
        if (link.startsWith('https://')) continue;
        if (link.startsWith('#')) assert.ok(html.includes('id="' + link.slice(1) + '"'), link);
        else assert.ok(existsSync(new URL(link, docs)), link);
    }
    assert.ok(existsSync(new URL('home/tour.jpg', docs)));
    assert.ok(existsSync(new URL('home/library-cat-small.webp', docs)));
    for (const [, file] of read('home/site.css').matchAll(/url\("([^"]+)"\)/g)) {
        assert.ok(existsSync(new URL('home/' + file, docs)), file);
    }
    assert.equal(JSON.parse(html.match(/<script type="application\/ld\+json">([^<]+)<\/script>/)[1]).name, 'BookManager');
});

test('guides use the same new demo capture for the article and the full-size link', () => {
    const guides = [...html.matchAll(/href="(guides\/[^"]+\.html)"/g)];
    const captures = new Set();
    assert.equal(guides.length, 3);
    for (const [, file] of guides) {
        const guide = read(file);
        const base = new URL(file, docs);
        assert.doesNotMatch(guide, /\.\.\/demo\/demo\d+\.png/);
        for (const [, link] of guide.matchAll(/(?:href|src)="([^"]+)"/g)) {
            if (link.startsWith('https://')) continue;
            if (link.startsWith('#')) assert.ok(guide.includes('id="' + link.slice(1) + '"'), link);
            else assert.ok(existsSync(new URL(link, base)), link);
        }
        const figures = [...guide.matchAll(/<figure>([\s\S]+?)<\/figure>/g)];
        assert.equal(figures.length, 2, file);
        for (const [, figure] of figures) {
            const image = figure.match(/<img src="(screens\/[\w-]+\.webp)" alt="[^"]+"/)?.[1];
            assert.ok(image, file);
            assert.ok(figure.includes('href="' + image + '"'), image);
            assert.match(figure, /data-screen="[^"]+"/);
            assert.match(figure, /width="2160" height="1380"/);
            assert.ok(!captures.has(image), image);
            captures.add(image);
            for (const prefix of ['en-', 'ja-']) {
                const localized = image.replace('screens/', 'screens/' + prefix);
                assert.ok(existsSync(new URL(localized, base)), localized);
            }
        }
    }
});

test('all three guides translate every field, preserve inline links and list all language URLs', () => {
    const languages = [...html.matchAll(/<option value="([^"]+)" lang=/g)].map(match => match[1]);
    const labels = runInNewContext(read('guides/i18n/common.js') + '\nguideLabels');
    const sitemap = read('sitemap.xml');
    const guides = [...html.matchAll(/href="(guides\/[^"]+\.html)" data-language-link/g)];
    assert.equal(guides.length, 3);
    for (const [, file] of guides) {
        const guide = read(file);
        const script = guide.match(/src="(i18n\/(?!common)[\w-]+\.js)"/)[1];
        const content = runInNewContext(read('guides/' + script) + '\nguideTranslations');
        const options = [...guide.matchAll(/<option value="([^"]+)" lang=/g)].map(match => match[1]);
        assert.deepEqual(options, languages);
        const fields = [...guide.matchAll(/<(\w+)[^>]*data-text="(\w+)"[^>]*>([\s\S]*?)<\/\1>/g)];
        const keys = [...guide.matchAll(/data-(?:label|text)="(\w+)"/g)].map(match => match[1]);
        keys.push('description', 'icon', 'firstTitle', 'firstAlt', 'secondTitle', 'secondAlt');
        for (const [anchor, path] of guide.matchAll(/<a\b[^>]*href="([^"]+\.html(?:#\w+)?)"[^>]*>/g)) {
            assert.ok(anchor.includes('data-language-link'), path);
        }
        for (const lang of languages) {
            const url = 'https://dongkkase.github.io/BookManager/' + file + '?lang=' + lang;
            assert.ok(guide.includes('hreflang="' + lang + '" href="' + url + '"'), url);
            assert.ok(sitemap.includes('<loc>' + url + '</loc>'), url);
            if (lang === 'ko') continue;
            assert.deepEqual(Object.keys(content[lang]).sort(), Object.keys(content.en).sort(), file + ' ' + lang);
            const messages = { ...translations[lang], ...labels[lang], ...content[lang] };
            for (const key of keys) assert.ok(messages[key]?.trim(), file + ' ' + lang + '.' + key);
            for (const [, , key, original] of fields) {
                const links = original.match(/<a /g) || [];
                const captions = messages[key].match(/\[[^\]]+\]/g) || [];
                assert.equal(captions.length, links.length, file + ' ' + lang + '.' + key);
            }
        }
    }
});
