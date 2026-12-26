import assert from 'node:assert/strict';
import { existsSync, readFileSync, statSync } from 'node:fs';
import { test } from 'node:test';
import { runInNewContext } from 'node:vm';

const docs = new URL('../docs/', import.meta.url);
const root = new URL('readive/', docs);
const read = file => readFileSync(new URL(file, root), 'utf8');
const home = read('index.html');
const languages = ['en', 'ko', 'ja', 'zh-Hans', 'zh-Hant', 'fr', 'de', 'es', 'pt-BR', 'it', 'ru'];
const pages = ['index.html', 'guides/import-books.html', 'guides/epub-tts.html', 'guides/bookmanager-connection.html'];
const translations = runInNewContext(read('home/locales.js') + '\nreadiveTranslations');
const preferences = runInNewContext(read('../home/preferences.js') + '\nhomePreferences');
const core = read('home/readive.js');
const stores = runInNewContext(core.split('\n\n(() => {')[0] + '\nreadiveStores');

test('Readive extends automatic language selection without changing the BookManager defaults', () => {
    const extra = { ru: ['Europe/Moscow'] };
    for (const tag of languages) assert.equal(preferences.locale(tag, 'UTC', extra), tag);
    assert.equal(preferences.automatic(['ru-RU'], 'Europe/Moscow'), 'en');
    for (const [language, region, expected] of [
        ['en', 'Asia/Seoul', 'ko'], ['en-GB', 'Asia/Tokyo', 'ja'],
        ['zh-HK', 'Asia/Shanghai', 'zh-Hant'], ['zh-CN', 'Asia/Taipei', 'zh-Hans'],
        ['pt-PT', 'UTC', 'pt-BR'], ['fr-CA', 'America/Toronto', 'fr'],
        ['en', 'Europe/Moscow', 'ru'], ['ru-RU', 'UTC', 'ru'], ['th', 'UTC', 'en']
    ]) {
        assert.equal(preferences.automatic([language], region, extra), expected);
    }
    assert.equal([...read('../index.html').matchAll(/href="readive\/" data-language-link/g)].length, 3);
    const location = new URL('https://dongkkase.github.io/BookManager/readive/en/?ref=guide#features');
    let next;
    location.replace = url => { next = url.href; };
    runInNewContext(read('en/index.html').match(/<script>([^]*?)<\/script>/)[1], { URL, location });
    assert.equal(next, 'https://dongkkase.github.io/BookManager/readive/?ref=guide&lang=en#features');
});

test('Readive and its guides translate every visible label, including controls and image descriptions', () => {
    const sitemap = read('../sitemap.xml');
    const base = 'https://dongkkase.github.io/BookManager/readive/';
    assert.deepEqual(Object.keys(translations), languages.slice(1));
    for (const file of pages) {
        const html = read(file);
        const keys = new Set([...html.matchAll(/data-(?:copy|label)="(\w+)"/g)].map(match => match[1]));
        const options = [...html.matchAll(/<option value="([^"]+)" lang=/g)].map(match => match[1]);
        assert.deepEqual(options, languages, file);
        const main = file === 'index.html';
        const url = main ? base : base + file;
        assert.ok(html.includes('rel="canonical" href="' + url + '"'));
        assert.ok(html.includes('hreflang="x-default" href="' + url + '"'));
        assert.ok(sitemap.includes('<loc>' + url + '</loc>'));
        const dictionary = main ? translations : runInNewContext(
            read(file.replace('.html', '.js')) + '\nwindow.guideTranslations', { window: {} }
        );
        for (const language of options) {
            const translated = url + '?lang=' + language;
            assert.ok(html.includes('hreflang="' + language + '" href="' + translated + '"'), file);
            assert.ok(sitemap.includes('<loc>' + translated + '</loc>'), translated);
            if (language === 'en') continue;
            const messages = dictionary[language];
            const needed = [...keys].filter(key => main || !Object.hasOwn(translations[language], key));
            assert.deepEqual(new Set(Object.keys(messages)), new Set(needed), file + ' ' + language);
            for (const key of needed) assert.ok(messages[key].trim(), language + '.' + key);
        }
    }
});

test('Readive download actions target the right store and leave a choice on other platforms', () => {
    for (const [browser, store] of [
        [{ userAgent: 'iPhone; CPU iPhone OS 18_0 like Mac OS X' }, 'apple'],
        [{ userAgent: 'iPad; CPU OS 18_0 like Mac OS X' }, 'apple'],
        [{ platform: 'MacIntel', maxTouchPoints: 5 }, 'apple'],
        [{ userAgentData: { platform: 'macOS' } }, 'apple'],
        [{ userAgent: 'Linux; Android 15; Tablet' }, 'google'],
        [{ userAgentData: { mobile: true, platform: 'Android' } }, 'google'],
        [{ userAgent: 'Windows Phone; Android' }, null],
        [{ platform: 'Win32' }, null], [{ userAgent: 'CrOS x86_64' }, null],
        [{ platform: 'Linux x86_64' }, null], [{}, null]
    ]) {
        assert.equal(stores.detect(browser), store, JSON.stringify(browser));
    }
    for (const page of pages) {
        const html = read(page);
        assert.match(html, /id="apple" href="https:\/\/apps\.apple\.com\/[^"]+\/id6796676237\?/);
        assert.match(html, /id="google" href="https:\/\/play\.google\.com\/store\/apps\/details\?id=com\.devmore\.readive&/);
        assert.match(html, /href="#get"[^>]* data-download/);
        assert.match(html, /<dialog id="stores"/);
        assert.equal([...html.matchAll(/class="qr" src="[^"]+-qr\.png"/g)].length, 2);
    }
});

test('Readive shows consistent minimum OS versions before download on every page', () => {
    const apple = 'iOS 15.1+ · iPadOS 15.1+';
    const google = 'Android 7.0+';
    const requirements = apple + ' · ' + google;
    const app = JSON.parse(home.match(/<script type="application\/ld\+json">([^]*?)<\/script>/)[1]);
    assert.equal(app.operatingSystem, requirements.replaceAll(' · ', ', '));
    for (const page of pages) {
        const html = read(page);
        const labels = [...html.matchAll(/class="requirements">([^<]+)/g)].map(match => match[1]);
        assert.deepEqual(labels, page === 'index.html' ? [requirements, requirements] : [requirements], page);
        for (const [id, version] of Object.entries({ apple, google })) {
            const link = html.split('id="' + id + '"')[1].split('</a>')[0];
            assert.ok(link.includes('<small>' + version + '</small>'), page + ' ' + id);
        }
    }
});

test('Readive local links, images and fragment targets resolve under the project site', () => {
    for (const page of pages) {
        const html = read(page);
        const local = new URL(page, root);
        const ids = [...html.matchAll(/\sid="([^"]+)"/g)].map(match => match[1]);
        assert.equal(new Set(ids).size, ids.length, page);
        for (const [, href] of html.matchAll(/(?:href|src)="([^"]+)"/g)) {
            if (href.startsWith('https://')) continue;
            const target = new URL(href, local);
            if (target.pathname.endsWith('/')) target.pathname += 'index.html';
            assert.ok(target.href.startsWith(docs.href) && existsSync(target), href);
            if (target.hash) {
                const content = readFileSync(target, 'utf8');
                assert.ok(content.includes('id="' + target.hash.slice(1) + '"'), href);
            }
        }
    }
});

test('Readive has real WebP screens for each app language, form factor and comic spread', () => {
    function check(file) {
        const bytes = readFileSync(new URL('home/' + file, root));
        assert.equal(bytes.toString('ascii', 8, 12), 'WEBP', file);
        assert.ok(bytes.length > 2000, file);
    }
    const themes = [...home.matchAll(/data-theme="(\w+)"/g)].map(match => match[1]).filter(t => t !== 'mixed');
    assert.deepEqual(themes, ['light', 'dark', 'dancheong', 'eInk']);
    for (const format of ['phone', 'pad', 'fold', 'duo']) {
        check('screens/all-' + format + '-comic.webp');
        check('screens/all-' + format + '-reader.webp');
        check('turns/all-' + format + '-comic.webp');
        check('turns/' + format + '-curl.webp');
        const screens = [...themes, 'library', 'audio', 'history'];
        if (format === 'phone') screens.push('voice', 'sources', 'connect');
        for (const language of languages.filter(code => code !== 'it')) {
            for (const screen of screens) check('screens/' + language + '-' + format + '-' + screen + '.webp');
        }
    }
    assert.match(home, /id="page-turns" hidden/);
    assert.match(read('home/turns.js'), /prefers-reduced-motion/);
});

test('Readive tour loads only on request and has matching two-minute captions for local playback', () => {
    const player = read('home/tour.js');
    assert.doesNotMatch(home, /<iframe|<video|<script[^>]+src="https:/);
    assert.match(player, /const youtubeId = '[\w-]{11}'/);
    assert.match(player, /www\.youtube-nocookie\.com\/embed\//);
    assert.ok(player.indexOf("watch.addEventListener('click'") < player.indexOf("document.createElement('iframe')"));
    assert.match(home, /id="watch" href="home\/tour.mp4"/);
    assert.ok(statSync(new URL('home/tour.mp4', root)).size > 1000000);
    function timestamps(tag) {
        const vtt = read('home/tour.' + tag + '.vtt');
        assert.match(vtt, /^WEBVTT/);
        const cues = [...vtt.matchAll(/^(\d\d:\d\d:\d\d\.\d{3}) --> (\d\d:\d\d:\d\d\.\d{3})\n(.+)$/gm)];
        assert.ok(cues.length >= 20);
        let time = '00:00:00.000';
        for (const [, start, end, line] of cues) {
            assert.equal(start, time);
            assert.ok(end > start && line.trim());
            time = end;
        }
        assert.equal(time, '00:02:00.000');
        return cues.map(cue => cue[1]);
    }
    assert.deepEqual(timestamps('en'), timestamps('ko'));
});
