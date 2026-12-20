import assert from 'node:assert/strict';
import test from 'node:test';
import { searchCatalogMetadataProvider } from './catalogMetadataProviders.js';

const series = {
    id: 377, state: 'active', type: 'manga', original_language: 'ja',
    title: 'Legacy title', titles: [
        { language: 'ko', title: '별칭', is_primary: false },
        { language: 'ko', title: '한국어 제목', is_primary: true },
        { language: 'en', title: 'Sample Series', is_primary: true },
        { language: 'ja', title: 'サンプル', is_primary: true },
    ],
    authors: ['Writer', 'Writer'], artists: ['Artist'], description: '<p>A &amp; B</p><p>Story</p>',
    publishers: [{ name: 'Original Press', type: 'Original' }, { name: 'Other Edition', type: 'English' }],
    canonical_url: 'https://mangabaka.org/manga/377/Sample-Series',
    cover: { url_template: 'https://cdn.mangabaka.org/plain/w{width}/cover.{format}' },
    tags_v2: [{ name: 'Action', is_genre: true }, { name: 'Adventure', is_genre: true }, { name: 'Pirates', is_genre: false }],
    published: { start_date: '1997-07-22', start_date_is_estimated: false },
    final_volume: '12', total_chapters: '120', rating: 89.4455714285714,
};

function fixture(items = [series], pagination = {}, status = 200) {
    const calls = [];
    const delays = [];
    let now = 1000;
    return {
        calls, delays,
        now: () => now,
        sleep: async delay => { delays.push(delay); now += delay; },
        requestJson: async (...args) => {
            calls.push(args);
            return { status, data: items, pagination: { page: 1, limit: 20, next: null, ...pagination } };
        },
    };
}

const search = (runtime, options = {}) => searchCatalogMetadataProvider('mangabaka', { query: 'Sample', ...options }, runtime);

test('MangaBaka maps series metadata and normalized ratings without treating chapters as volumes', async () => {
    const runtime = fixture();
    const results = await search(runtime, { query: '한국어 & 제목' });
    const url = new URL(runtime.calls[0][0]);
    assert.equal(url.origin, 'https://api.mangabaka.org');
    assert.equal(url.pathname, '/v1/series/search');
    assert.equal(url.searchParams.get('q'), '한국어 & 제목');
    assert.equal(url.searchParams.get('limit'), '20');
    assert.deepEqual(url.searchParams.getAll('type'), ['manga', 'manhwa', 'manhua', 'oel', 'other']);
    assert.match(runtime.calls[0][1]['User-Agent'], /BookManager/);
    assert.equal(results.hasNext, false);
    assert.deepEqual(results[0], {
        ID: '377', Title: '한국어 제목', Series: '한국어 제목', Writer: 'Writer', Penciller: 'Artist',
        Publisher: 'Original Press', Summary: 'A & B\nStory',
        CoverUrl: 'https://cdn.mangabaka.org/plain/w960/cover.jpg', Web: series.canonical_url,
        Genre: 'Action, Adventure', Tags: 'Pirates', Count: '12',
        Year: '1997', Month: '7', Day: '22', PubDate: '1997-07-22',
        CommunityRating: '8.94', RatingScore: '89.45', Rating: '89.45 / 100',
    });
});

test('MangaBaka selects titles with fallbacks and keeps unknown fields empty', async () => {
    for (const [query, title] of [['Sample', 'Sample Series'], ['サンプル', 'サンプル']]) {
        assert.equal((await search(fixture(), { query }))[0].Title, title);
    }
    const [result] = await search(fixture([{
        ...series, titles: null, authors: null, artists: null, publishers: null, rating: null,
        published: { start_date: '1997-01-01', start_date_is_estimated: true },
        final_volume: '12.5', cover: null, tags_v2: null, genres: ['action'], tags: ['Pirates'],
    }]));
    assert.equal(result.Title, 'Legacy title');
    assert.equal(result.PubDate, '1997');
    assert.equal(result.Month, undefined);
    assert.equal(result.Day, undefined);
    assert.equal(result.Count, '');
    assert.equal(result.Writer, '');
    assert.equal(result.Penciller, '');
    assert.equal(result.Publisher, '');
    assert.equal(result.CoverUrl, '');
    assert.equal(result.CommunityRating, undefined);
    assert.equal(result.Genre, 'action');
    assert.equal(result.Tags, 'Pirates');
    assert.equal(result.ISBN, undefined);
    assert.equal(result.LanguageISO, undefined);
});

test('MangaBaka filters book media and preserves pagination even when all rows are skipped', async () => {
    for (const bookType of ['book', 'pdf']) {
        const runtime = fixture([{ ...series, type: 'novel' }, series]);
        assert.equal((await search(runtime, { bookType })).length, 1);
        assert.deepEqual(new URL(runtime.calls[0][0]).searchParams.getAll('type'), ['novel']);
    }
    const runtime = fixture([null, { ...series, state: 'merged' }, { ...series, state: 'deleted' },
        { ...series, id: '../private' }, { ...series, type: 'novel' }], {
        page: 2, next: 'https://api.mangabaka.org/v1/series/search?q=Sample&page=3&limit=20',
    });
    const results = await search(runtime, { page: 2 });
    assert.equal(results.length, 0);
    assert.equal(results.hasNext, true);
    assert.equal(new URL(runtime.calls[0][0]).searchParams.get('page'), '2');
    assert.equal(runtime.calls.length, 1);
    assert.equal((await search(runtime, { page: 601 })).hasNext, false);
    assert.equal((await search(runtime, { bookType: 'audio' })).length, 0);
    assert.equal(runtime.calls.length, 1);
    assert.equal((await search(fixture([], { page: 600, next: 'https://api.mangabaka.org/v1/series/search?page=601' }), { page: 600 })).hasNext, false);
});

test('MangaBaka rejects untrusted cover and series links while allowing the legacy image host', async () => {
    for (const url of ['file:///tmp/cover', 'http://127.0.0.1/cover', 'https://cdn.mangabaka.org.evil.invalid/cover', 'https://user:password@cdn.mangabaka.org/cover']) {
        const [result] = await search(fixture([{ ...series, cover: { url_template: url }, canonical_url: url }]));
        assert.equal(result.CoverUrl, '');
        assert.equal(result.Web, 'https://mangabaka.org/377');
    }
    const cover = 'https://images.mangabaka.dev/example';
    assert.equal((await search(fixture([{ ...series, cover: { raw: { url: cover } } }])))[0].CoverUrl, cover);
});

test('MangaBaka enforces request spacing and reports malformed responses and rate limits', async () => {
    const runtime = fixture();
    await search(runtime);
    await search(runtime);
    assert.deepEqual(runtime.delays, [2050]);
    for (const response of [null, { status: 200, data: [] }, { status: 200, data: {}, pagination: {} }]) {
        await assert.rejects(search({ requestJson: async () => response }), { code: 'API_INVALID_RESPONSE' });
    }
    await assert.rejects(search(fixture([], { page: 2 })), { code: 'API_INVALID_RESPONSE' });
    await assert.rejects(search(fixture([], {}, 429)), { code: 'API_RATE_LIMIT' });
    await assert.rejects(search({ requestJson: async () => { throw Object.assign(new Error('server details'), { statusCode: 429 }); } }), { code: 'API_RATE_LIMIT' });
});
