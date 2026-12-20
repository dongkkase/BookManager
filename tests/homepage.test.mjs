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
        }
    }
});
