import { existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import AdmZip from 'adm-zip';
import { cache, readManifest, readMaterials, sampleImages, verified } from './materials.mjs';

if (!process.argv[2]) throw new Error('BookManager-web-demo-plan 폴더 경로를 지정하세요.');
const source = resolve(process.argv[2]);
const manifest = readManifest(source);
const read = name => verified(readFileSync(join(source, name)), manifest.files[name].sha256, name);
const archive = new AdmZip(read('BookManager-final.zip'));
mkdirSync(dirname(cache), { recursive: true });
const staging = mkdtempSync(join(dirname(cache), 'import-'));
try {
    writeFileSync(join(staging, 'manifest.json'), readFileSync(join(source, 'manifest.json')));
    for (const file of ['preview-state.json', 'catalog.ndjson.gz']) writeFileSync(join(staging, file), read(file));
    for (const image of sampleImages) {
        const name = 'assets/' + image;
        const bytes = archive.readFile('BookManager-final/' + name);
        writeFileSync(join(staging, image), verified(bytes, manifest.sources[name], name));
    }
    readMaterials(staging);
    if (existsSync(cache)) {
        readManifest(cache);
        for (const image of sampleImages) {
            if (!existsSync(join(cache, image))) writeFileSync(join(cache, image), readFileSync(join(staging, image)), { flag: 'wx' });
        }
        readMaterials(cache);
    } else renameSync(staging, cache);
    console.log(manifest.dataVersion, manifest.books, '×', manifest.fields.length, manifest.catalogSha256);
} finally {
    rmSync(staging, { recursive: true, force: true });
}
