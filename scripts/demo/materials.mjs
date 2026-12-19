import { createHash } from 'node:crypto';
import { existsSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';
import { gunzipSync } from 'node:zlib';
import { BOOK_COUNT, DATA_VERSION, bookFolderPaths, bookPath, createBookGenerator } from '../../web-demo/catalog.js';

export const project = fileURLToPath(new URL('../../', import.meta.url));
export const cache = join(project, '.cache', 'web-demo', DATA_VERSION);
export const output = join(project, 'dist-demo');
export const sampleImages = ['books.png', 'books2.png', 'comic.png', 'sea.png'];
export const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');

export function verified(bytes, digest, name) {
    if (sha256(bytes) !== digest) throw new Error(`가상 서재 검증 실패 — ${name}`);
    return bytes;
}

export function readManifest(base) {
    const digest = '43af9cc7a964bb7d8386fa0cbd038e7b4de7edcdde5e7a8d55799b38e6f8b42c';
    return JSON.parse(verified(readFileSync(join(base, 'manifest.json')), digest, 'manifest.json'));
}

export function readMaterials(base = cache) {
    if (!existsSync(join(base, 'manifest.json'))) {
        throw new Error('가상 서재가 없습니다. npm run demo:prepare -- "<BookManager-web-demo-plan 폴더>"를 먼저 실행하세요.');
    }
    const manifest = readManifest(base);
    if (manifest.dataVersion !== DATA_VERSION || manifest.books !== BOOK_COUNT) throw new Error('데이터 버전 불일치');
    const samples = Object.fromEntries(sampleImages.map(name =>
        [name, verified(readFileSync(join(base, name)), manifest.sources['assets/' + name], name)]));
    const state = JSON.parse(verified(readFileSync(join(base, 'preview-state.json')),
        manifest.files['preview-state.json'].sha256, 'preview-state.json'));
    const compressed = verified(readFileSync(join(base, 'catalog.ndjson.gz')),
        manifest.files['catalog.ndjson.gz'].sha256, 'catalog.ndjson.gz');
    const bytes = verified(gunzipSync(compressed), manifest.catalogSha256, 'catalog.ndjson');
    const rows = bytes.toString('utf8').trimEnd().split('\n');
    const featured = rows.slice(0, 24).map(row => JSON.parse(row));
    const seed = { ...state, featured, audio: JSON.parse(rows[27]) };
    if (rows.length !== BOOK_COUNT || Object.keys(state.screenChoices).length !== 143 ||
        state.screenChoices.layout !== 'B' || state.screenChoices.home !== 'A') throw new Error('화면 또는 도서 수 불일치');
    const generator = createBookGenerator(seed);
    const folderPaths = bookFolderPaths(seed.folders);
    const paths = new Set();
    const totals = { reading: 0, finished: 0, want: 0 };
    for (let id = 0; id < BOOK_COUNT; id++) {
        const book = generator(id);
        const row = JSON.parse(rows[id]);
        if (book.id !== id || Object.keys(book).length !== manifest.fields.length) throw new Error('도서 ID 또는 필드 수 오류');
        for (const key of manifest.fields) {
            if (book[key] !== row[key]) throw new Error(`도서 ${id}, ${key} 필드 불일치`);
        }
        const path = bookPath(book, folderPaths);
        if (paths.has(path)) throw new Error('중복된 가상 경로 — ' + path);
        paths.add(path);
        if (book.percent === 100) totals.finished++;
        else if (book.percent) totals.reading++;
        if (book.want) totals.want++;
    }
    if (totals.reading !== 37 || totals.finished !== 4438 || totals.want !== 164) throw new Error('가상 목록 수 불일치');
    return { samples, seed, manifest, totals };
}
