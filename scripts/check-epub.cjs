// macOS comparison for the bundled sample. Only the archived reader component
// runs in Electron. Both engines use a disposable, offline profile.
const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const fs = require('node:fs');
const { tmpdir } = require('node:os');
const { basename, dirname, join, resolve } = require('node:path');
const { pathToFileURL } = require('node:url');

const root = resolve(__dirname, '..');
const legacy = join(root, 'backup', 'legacy2');
const modules = join(legacy, 'node_modules');
const executable = resolve(root, process.env.CARGO_TARGET_DIR || 'target', 'release', 'examples', 'epub_layout');
const sample = join(root, 'examples', 'typography', '방파제의 작은 기록.epub');
const temp = fs.realpathSync(tmpdir());
const sizes = [[526, 779, 40, 4], [382, 566, 30, 6]];
const get = path => JSON.parse(fs.readFileSync(path, 'utf8'));

async function fontProbes(inspector, probes) {
    const send = (name, parameters = {}) => inspector.sendCommand(name, parameters);
    await send('DOM.getDocument', { depth: 1, pierce: true });
    try {
        for (const [index, probe] of probes.entries()) {
            const { result } = await send('Runtime.evaluate', {
                expression: 'window.sampleNodes[' + index + ']', objectGroup: 'sample',
            });
            const { nodeId } = await send('DOM.requestNode', { objectId: result.objectId });
            const { fonts } = await send('CSS.getPlatformFontsForNode', { nodeId });
            probe.face = fonts.sort((a, b) => b.glyphCount - a.glyphCount)[0];
            assert.ok(probe.face);
        }
    } finally {
        await send('Runtime.releaseObjectGroup', { objectGroup: 'sample' });
    }
}

async function reference(work) {
    const { app, BrowserWindow, session, protocol } = require('electron');
    assert.equal(dirname(work), temp);
    assert.match(basename(work), /^bm-epub-[a-zA-Z0-9]{6}$/);
    assert.equal(fs.realpathSync(work), work);
    assert.equal(fs.statSync(work).mode & 0o077, 0);
    const file = join(work, 'pool', 'demo.epub');
    assert.equal(fs.realpathSync(file), file);
    assert.ok(fs.readFileSync(file).equals(fs.readFileSync(sample)));
    app.setPath('userData', work);
    app.setPath('sessionData', work);
    app.commandLine.appendSwitch('force-device-scale-factor', '1');
    protocol.registerSchemesAsPrivileged([{ scheme: 'bookmanager-document',
        privileges: { standard: true, secure: true, supportFetchAPI: true, stream: true } }]);
    app.dock?.hide();
    await app.whenReady();
    const base = pathToFileURL(work + '/').href;
    session.defaultSession.webRequest.onBeforeRequest(({ url }, done) => {
        done({ cancel: !url.startsWith(base) && !/^(bookmanager-document:|data:|about:)/.test(url) });
    });
    const load = name => import(pathToFileURL(join(legacy, 'electron', name)).href);
    const { ViewerSessionManager } = await load('viewerSessions.js');
    const { epubAssetResponseData } = await load('epubAudio.js');
    const manager = new ViewerSessionManager();
    protocol.handle('bookmanager-document', async request => {
        const asset = await manager.getDocumentAssetFromRequest(request.url);
        if (!asset) return new Response('', { status: 404 });
        const { body, status, headers } = epubAssetResponseData(asset, request.headers.get('range') || '', request.method);
        return new Response(body, { status, headers });
    });
    const win = new BrowserWindow({
        show: false, width: 620, height: 840, useContentSize: true, paintWhenInitiallyHidden: true,
        webPreferences: { sandbox: true, contextIsolation: true, nodeIntegration: false, backgroundThrottling: false },
    });
    const contents = win.webContents;
    contents.setWindowOpenHandler(() => ({ action: 'deny' }));
    contents.on('will-navigate', event => event.preventDefault());
    await win.loadFile(join(work, 'reader.html'));
    const inspector = contents.debugger;
    inspector.attach('1.3');
    await inspector.sendCommand('DOM.enable');
    await inspector.sendCommand('CSS.enable');
    const sessionId = manager.create(file, { skipAdjacent: true }).id;
    const { chapters } = await manager.getEpubText(sessionId);
    assert.equal(chapters.length, 3);
    for (const [width, height, pad] of sizes) {
        const items = [];
        for (const [idx, chapter] of chapters.entries()) {
            const { original, name, audioTracks } = chapter;
            assert.ok(original);
            const args = JSON.stringify([{ original, name, audioTracks, title: '예제' }, width, height, pad]);
            const result = await contents.executeJavaScript('readSample(...' + args + ')');
            await fontProbes(inspector, result.probes);
            items.push({ idx, name: name.normalize('NFC'), ...result });
        }
        fs.writeFileSync(join(work, 'reference', 'demo-' + width + '.json'), JSON.stringify({ width, height, pad, items }));
    }
    inspector.detach();
    app.exit(0);
}

// Merge adjacent text runs across inline formatting. Rust reports a baseline,
// whereas the browser reports a bounding box. Use the same estimate as the
// 200-book comparison and keep the vertical tolerance separate from x.
function lines(section, browser) {
    const rows = [];
    for (const [page, x, top, w, h, style, text] of section.runs) {
        const y = top + (browser ? 0.77 * h : 0);
        const previous = rows.at(-1);
        const size = section.styles[style][1];
        if (previous && previous.page === page && Math.abs(y - previous.y) <= 0.48 * Math.max(h, previous.h)
            && x >= previous.x - 0.5 && x > previous.right - Math.min(h, w) / 2 - 1) {
            previous.text += text;
            previous.right = Math.max(previous.right, x + w);
            if (h > previous.h) Object.assign(previous, { y, h, size });
        } else {
            rows.push({ page, x, y, h, size, right: x + w, text });
        }
    }
    return rows;
}

function faceMatches(section, faces, probe) {
    const content = section.runs.map(run => run[6]).join('');
    const start = content.indexOf(probe.text);
    assert.ok(start >= 0 && content.lastIndexOf(probe.text) === start);
    let offset = 0;
    const counts = new Map();
    for (const run of section.runs) {
        const end = offset + run[6].length;
        const length = Math.min(end, start + probe.text.length) - Math.max(offset, start);
        if (length > 0) counts.set(run[5], (counts.get(run[5]) || 0) + length);
        offset = end;
    }
    const [dominant] = [...counts].sort((a, b) => b[1] - a[1])[0];
    const [id, size] = section.styles[dominant];
    const key = name => name.normalize('NFKC').toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');
    return Math.abs(size - probe.size) <= 0.02 && faces[id].embedded === probe.face.isCustomFont
        && faces[id].names.some(name => key(name) === key(probe.face.familyName));
}

function compare(work) {
    for (const [width, height, , pages] of sizes) {
        const name = 'demo-' + width + '.json';
        const expected = get(join(work, 'reference', name));
        const actual = get(join(work, 'native', name));
        assert.equal(actual.items.length, expected.items.length);
        const totals = { pages: 0, lines: 0, wraps: 0, positions: 0, samples: 0, faces: 0, embedded: 0, images: 0, boxes: 0 };
        for (const before of expected.items) {
            const after = actual.items.find(item => item.idx === before.idx);
            assert.ok(after);
            assert.equal(after.missing, 0);
            assert.equal(after.count, before.count);
            assert.equal(before.textUnits.length, before.count);
            assert.deepEqual(after.textUnits, before.textUnits, '공유 위치를 계산할 때 쪽별 글자 수가 다릅니다.');
            totals.pages += before.count;
            const a = lines(before, true);
            const b = lines(after, false);
            assert.equal(a.map(r => r.text).join(''), b.map(r => r.text).join(''));
            assert.equal(a.length, b.length);
            totals.lines += a.length;
            for (const [i, r] of a.entries()) {
                const s = b[i];
                if (r.text !== s.text || r.page !== s.page) continue;
                totals.wraps++;
                if (Math.abs(r.x - s.x) <= 1 && Math.abs(r.y - s.y) <= 3 && Math.abs(r.size - s.size) <= 0.02) {
                    totals.positions++;
                }
            }
            for (const probe of before.probes) {
                totals.samples++;
                if (probe.face.isCustomFont) totals.embedded++;
                if (faceMatches(after, actual.faces, probe)) totals.faces++;
            }
            assert.equal(before.images.length, after.images.length);
            for (const [i, rect] of before.images.entries()) {
                totals.images++;
                const other = after.images[i];
                if (rect[0] === other[0] && [1, 2, 3, 4].every(j => Math.abs(rect[j] - other[j]) <= 2)) totals.boxes++;
            }
        }
        console.log(width + ' × ' + height, totals.pages + '쪽',
            '공유 위치 글자 수', totals.pages + '/' + pages, '주 글꼴과 크기', totals.faces + '/' + totals.samples, '내장', totals.embedded,
            '쪽과 줄바꿈', totals.wraps + '/' + totals.lines,
            '위치와 글자 크기', totals.positions + '/' + totals.lines, '그림', totals.boxes + '/' + totals.images);
        assert.equal(totals.pages, pages);
        assert.equal(totals.lines, width === 526 ? 47 : 56);
        assert.equal(totals.samples, 15);
        assert.equal(totals.embedded, 4);
        assert.equal(totals.images, 3);
        assert.equal(totals.boxes, totals.images);
        assert.equal(totals.faces, totals.samples);
        assert.equal(totals.wraps, totals.lines);
        assert.equal(totals.positions, totals.lines);
    }
}

function prepare() {
    assert.equal(process.platform, 'darwin', '이 비교 검사는 macOS에서 실행하세요.');
    assert.ok(fs.existsSync(join(modules, 'electron')), '비교하려면 먼저 npm run legacy2:install을 실행하세요.');
    const electron = require(join(modules, 'electron'));
    const work = fs.mkdtempSync(join(temp, 'bm-epub-'));
    try {
        for (const dir of ['reference', 'pool']) fs.mkdirSync(join(work, dir));
        fs.copyFileSync(sample, join(work, 'pool', 'demo.epub'));
        require(join(modules, 'esbuild')).buildSync({
            entryPoints: [join(__dirname, 'measure-epub.jsx')], nodePaths: [modules],
            bundle: true, outfile: join(work, 'reader.js'), platform: 'browser',
            define: { 'process.env.NODE_ENV': '"production"' },
        });
        fs.writeFileSync(join(work, 'reader.html'), '<!doctype html><meta charset="utf-8">' +
            '<link rel="stylesheet" href="reader.css"><style>html,body{margin:0;overflow:hidden}</style>' +
            '<div id="reader"></div><script src="reader.js"></script>');
        const env = { ...process.env, HOME: work, USERPROFILE: work, CFFIXED_USER_HOME: work };
        delete env.ELECTRON_RUN_AS_NODE;
        const opts = { env, cwd: work, stdio: 'inherit', timeout: 120000 };
        execFileSync(electron, [__filename, work, '--disable-background-networking', '--disable-component-update'], opts);
        execFileSync(executable, ['reference', 'native'], opts);
        compare(work);
    } finally {
        fs.rmSync(work, { recursive: true, force: true, maxRetries: 3 });
    }
}

if (process.versions.electron) {
    reference(resolve(process.argv[2])).catch(error => {
        console.error(error);
        require('electron').app.exit(1);
    });
} else {
    prepare();
}
