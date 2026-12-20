import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { comicVineSearchThumbnail } from './comicVineSearchEnrichment.js';

const projectRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

function readProjectFile(relativePath) {
    return fs.readFileSync(path.join(projectRoot, relativePath), 'utf8');
}

test('메타데이터 저장 IPC는 표지 data URL 없이 필요한 필드만 전달한다', () => {
    const source = readProjectFile('src/tabs/MetadataTab.jsx');
    const sanitizeStart = source.indexOf('const sanitizeItemForSave = (item) => {');
    const sanitizeEnd = source.indexOf('const handleSave = async', sanitizeStart);
    const sanitizeSource = source.slice(sanitizeStart, sanitizeEnd);

    assert.match(sanitizeSource, /id:\s*item\.id/);
    assert.match(sanitizeSource, /filepath:\s*item\.filepath \|\| item\.path \|\| ''/);
    assert.match(sanitizeSource, /metadata:\s*pickMetadataFields/);
    assert.doesNotMatch(sanitizeSource, /\.\.\.item/);
    assert.doesNotMatch(sanitizeSource, /coverDataUrl/);
});

test('메타데이터 표지는 렌더러 메모리에 무제한 누적하지 않는다', () => {
    const source = readProjectFile('src/tabs/MetadataTab.jsx');

    assert.match(source, /const METADATA_COVER_CACHE_LIMIT = 50/);
    assert.match(source, /function trimMetadataCoverCache/);
    assert.match(source, /trimMetadataCoverCache\(prev\.map/);
});

test('검색 API 표지는 base64 대신 파일 캐시 URL을 우선 사용한다', async () => {
    const rendererSource = readProjectFile('src/tabs/MetadataTab.jsx');
    const ipcSource = readProjectFile('electron/ipcHandlers.js');
    const mainSource = readProjectFile('electron/main.js');

    const remote = 'https://example.invalid/cover.jpg';
    const data = 'data:image/png;base64,AA';
    const cache = 'bookmanager-thumbnail://api-cover/example.webp';
    for (const [sample, expected] of [
        [{ coverCacheUrl: cache, coverDataUrl: data, coverUrl: remote }, cache],
        [{ coverDataUrl: data, coverUrl: remote }, data],
        [{ coverUrl: remote }, remote],
        [{ coverUrl: remote, comicVineEnrichmentDeferred: true }, ''],
        [{ coverCacheUrl: cache, coverUrl: remote, comicVineEnrichmentDeferred: true }, cache],
    ]) assert.equal(comicVineSearchThumbnail(sample), expected);
    assert.match(rendererSource, /src=\{comicVineSearchThumbnail\(result\)\}/);
    assert.match(rendererSource, /url\.startsWith\('bookmanager-thumbnail:'\)/);
    const { parseAst } = await import('vite');
    const methods = parseAst(ipcSource).body.filter(node => node.type === 'FunctionDeclaration'
        && ['stripTransientApiImageFields', 'stripTransientApiImageFieldsFromResults', 'enrichResultImages'].includes(node.id.name));
    const attempts = [];
    const enrich = new Function('fetchImageCacheUrlFromUrl',
        methods.map(node => ipcSource.slice(node.start, node.end)).join('\n') + '\nreturn enrichResultImages;'
    )(async url => {
        attempts.push(url);
        if (url === remote) throw new Error('first image unavailable');
        return cache;
    });
    const original = { coverDataUrl: data, coverUrl: remote, CoverUrls: [remote, 'second', 'third'] };
    const [enriched] = await enrich([original], 'test');
    assert.deepEqual(attempts, [remote, 'second']);
    assert.equal(enriched.coverUrl, 'second');
    assert.equal(enriched.coverCacheUrl, cache);
    assert.equal(enriched.coverDataUrl, undefined);
    assert.equal(original.coverDataUrl, data);
    assert.match(ipcSource, /setCachedApiResults\(writeCacheDb, apiName, cacheQuery, stripTransientApiImageFieldsFromResults\(results\)\)/);
    assert.match(mainSource, /requestUrl\.hostname === 'api-cover'/);
    assert.match(mainSource, /resolveApiCoverCacheDir\(getExecutableDir\(\)\)/);
});
