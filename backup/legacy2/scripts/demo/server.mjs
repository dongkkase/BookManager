import { createServer } from 'node:http';
import { lstatSync, readFileSync, realpathSync } from 'node:fs';
import { join } from 'node:path';
import { output, sha256, verified } from './materials.mjs';

const types = {
    html: 'text/html; charset=utf-8', js: 'text/javascript; charset=utf-8', mjs: 'text/javascript; charset=utf-8',
    css: 'text/css; charset=utf-8', jpg: 'image/jpeg', jpeg: 'image/jpeg', webp: 'image/webp', gif: 'image/gif',
    png: 'image/png', svg: 'image/svg+xml', ttf: 'font/ttf', woff: 'font/woff', woff2: 'font/woff2', json: 'application/json',
};

export function assetFingerprint(assets) {
    return sha256(JSON.stringify(Object.entries(assets).sort())).slice(0, 12);
}

export function buildName({ appVersion, commit, dirty, dataVersion, number, fingerprint }) {
    return [appVersion, commit.slice(0, 10), dirty ? 'local' : 'clean', dataVersion, number, fingerprint].join('-');
}

export function inspectBuild(id = readFileSync(join(output, 'current.txt'), 'utf8').trim()) {
    if (!/^[0-9][a-z0-9.-]{1,160}$/.test(id)) throw new Error('잘못된 데모 빌드 이름');
    const root = realpathSync(join(output, id));
    if (root !== join(realpathSync(output), id)) throw new Error('데모 빌드 경로를 확인해 주세요.');
    const read = name => {
        const file = join(root, name);
        if (realpathSync(file) !== file || !lstatSync(file).isFile()) throw new Error('잘못된 데모 경로');
        return readFileSync(file);
    };
    const bytes = read('demo.json');
    const manifest = JSON.parse(bytes);
    if (manifest.id !== id || manifest.distribution !== 'local-review-only' ||
        assetFingerprint(manifest.assets) !== manifest.fingerprint || buildName(manifest) !== id ||
        !manifest.assets['index.html'] || !manifest.assets['frame.html']) throw new Error('빌드 정보 불일치');
    const responses = new Map([['/demo.json', bytes]]);
    for (const [name, asset] of Object.entries(manifest.assets)) {
        if (name !== 'index.html' && name !== 'frame.html' && !/^(?:samples|assets)\/[^/.][^/\\]+$/.test(name)) throw new Error('잘못된 파일명');
        const key = '/' + name.split('/').map(encodeURIComponent).join('/');
        responses.set(key, verified(read(name), asset.sha256, name));
    }
    return { id, responses };
}

export async function serveDemo(build, port) {
    const { id, responses } = inspectBuild(build);
    const host = '127.0.0.1';
    let origin;
    const server = createServer((req, res) => {
        const path = req.url.split('?')[0];
        const name = path === '/' ? '/index.html' : path;
        const body = responses.get(name);
        const type = types[name.split('.').at(-1)];
        if (!['GET', 'HEAD'].includes(req.method) || req.headers.host !== host + ':' + server.address().port ||
            (req.headers.origin && req.headers.origin !== origin) || !type || !body) {
            res.writeHead(404, { 'Cache-Control': 'no-store' });
            res.end();
            return;
        }
        res.writeHead(200, {
            'Content-Type': type, 'Content-Length': body.length, 'X-Content-Type-Options': 'nosniff',
            'Cache-Control': 'no-store', 'Referrer-Policy': 'no-referrer', 'Cross-Origin-Resource-Policy': 'same-origin',
            'Permissions-Policy': 'camera=(), microphone=(), geolocation=(), usb=(), clipboard-read=(), clipboard-write=()',
            'Content-Security-Policy': "default-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; font-src 'self' data:; img-src 'self' blob: data:; media-src 'self' blob: data:; connect-src 'self' blob: data:; worker-src 'self' blob:; frame-src 'self' blob: about:",
        });
        res.end(req.method === 'HEAD' ? undefined : body);
    });
    await new Promise((resolve, reject) => {
        server.once('error', reject);
        server.listen(port, host, resolve);
    });
    origin = `http://${host}:${server.address().port}`;
    return { server, origin, id };
}
