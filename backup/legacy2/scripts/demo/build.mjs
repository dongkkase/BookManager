import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { join, relative } from 'node:path';
import { build } from 'vite';
import react from '@vitejs/plugin-react';
import { pairingQrDataUrl } from '../../electron/readive/qr.js';
import { assetFingerprint, buildName, inspectBuild } from './server.mjs';
import { project, output, readMaterials, sha256 } from './materials.mjs';

const git = (...args) => execFileSync('git', args, { cwd: project, encoding: 'utf8' }).trim();
const { manifest, seed, samples } = readMaterials();
seed.pairingImage = pairingQrDataUrl('BookManager / local preview / no pairing');
const root = join(project, 'web-demo');
const appVersion = JSON.parse(readFileSync(join(project, 'version.json'))).latest_version;
const number = process.env.BOOKMANAGER_DEMO_BUILD || '1';
if (!/^\d{1,6}$/.test(number) || !/^\d+\.\d+\.\d+$/.test(appVersion)) throw new Error('잘못된 빌드 번호');
const commit = git('rev-parse', 'HEAD');
const dirty = !!git('status', '--porcelain', '--', 'electron', 'src', 'web-demo', 'scripts/demo', 'package*.json', 'version.json');
const tag = dirty ? null : git('tag', '--points-at', commit).split('\n').find(name => [appVersion, 'v' + appVersion].includes(name)) || null;
const revision = { appVersion, commit, dirty, tag, number, dataVersion: manifest.dataVersion };
const assets = {};
const entry = join(root, 'index.html');
const frame = join(root, 'frame.html');

// The desktop renderer imports these pure format and policy helpers from the electron directory.
const sharedModules = new Set([
    'coverReadingState', 'comicTagCleanup/addition', 'comicTagCleanup/model', 'epubOriginal', 'epubTts', 'epubOptimizer/model', 'filenameOptimizer/policy',
    'metadataProviderSettings', 'scanTargets', 'supertonicReading',
    ...['authoring', 'contentTemplates', 'css', 'cssPresets', 'dividers', 'imageSizing', 'model', 'paragraphFormats',
        'paragraphIndent', 'projectChanges', 'textImportLimits', 'tts'].map(name => 'epubEditor/' + name),
].map(name => 'electron/' + name + '.js'));

function demoOnly() {
    return {
        name: 'bookmanager-demo-data',
        enforce: 'pre',
        resolveId(id) {
            if (id === 'tts-react') return join(root, 'silentTts.js');
            if (id === 'virtual:sample-library' || id === 'virtual:demo-version') return '\0' + id;
            if (/(^|\/)telemetry(?:\.js)?$/.test(id)) return '\0demo-no-telemetry';
        },
        load(id) {
            if (id === '\0virtual:sample-library') return 'export default ' + JSON.stringify(seed);
            if (id === '\0virtual:demo-version') return 'export default ' + JSON.stringify(revision);
            if (id === '\0demo-no-telemetry') {
                return 'export function trackTelemetry(){} export function reportTelemetryError(){} export function installTelemetryErrorHandlers(){}';
            }
        },
        buildStart() {
            for (const [name, source] of Object.entries(samples)) {
                // The dashboard CSS and the example editor refer to the same Vite asset.
                if (name !== 'sea.png') this.emitFile({ type: 'asset', fileName: 'samples/' + name, source });
            }
        },
        moduleParsed({ id }) {
            const file = relative(project, id).replaceAll('\\', '/');
            if (file.startsWith('electron/') && !sharedModules.has(file)) {
                throw new Error('웹 빌드에 포함할 수 없는 모듈 — ' + file);
            }
            if (file.includes('node_modules/tts-react/')) throw new Error('브라우저 음성 엔진 차단');
            if (file.includes('node_modules/@sentry/') || file.endsWith('/telemetry.js')) throw new Error('원격 분석 모듈 차단');
        },
    };
}

mkdirSync(output, { recursive: true });
const staging = mkdtempSync(join(output, 'building-'));
try {
    const result = await build({
        configFile: false, envFile: false, publicDir: false, mode: 'bookmanager-demo', root, base: './',
        plugins: [react(), demoOnly()], logLevel: 'warn',
        build: {
            outDir: staging, emptyOutDir: false, sourcemap: false, assetsInlineLimit: 2048,
            rollupOptions: { input: { index: entry, frame } },
        },
    });
    for (const item of result.output) {
        const name = item.fileName;
        if (!/^(?:(?:index|frame)\.html|(?:assets|samples)\/[^/]+\.(?:js|mjs|css|gif|webp|png|svg|jpe?g|ttf|woff2?))$/i.test(name)) {
            throw new Error('허용되지 않은 출력 파일 — ' + name);
        }
        const bytes = readFileSync(join(staging, name));
        if (/\.(?:m?js|html|css)$/.test(name)) {
            const text = bytes.toString('utf8');
            if (/(?:^|[^\w-])(?:AIza[\w-]{35}|sk-(?:proj-)?[\w-]{32,}|gh[pousr]_[a-zA-Z0-9]{36})(?![\w-])|[a-f0-9]{30,}@[a-z0-9]+\.ingest\./.test(text)) {
                throw new Error('웹 빌드의 자격 증명 형식 확인 필요 — ' + name);
            }
            if (text.includes(project) || /\/Users\/[^/]+\/|[A-Z]:\\Users\\|-----BEGIN [A-Z ]*PRIVATE KEY-----|telemetry-config\.json|ipcRenderer|contextBridge|\/api\/viewer\/session\?|chrome-extension:|node_modules\/electron\/dist\//.test(text)) {
                throw new Error('웹에 포함할 수 없는 경로 또는 실행 설정 — ' + name);
            }
        }
        assets[name] = { sha256: sha256(bytes), size: bytes.length };
    }
    const sea = sha256(samples['sea.png']);
    if (Object.values(assets).filter(asset => asset.sha256 === sea).length !== 1) {
        throw new Error('대시보드와 EPUB 제작용 예시 배경이 기준본과 다릅니다.');
    }
    const fingerprint = assetFingerprint(assets);
    const id = buildName({ ...revision, fingerprint });
    const target = join(output, id);
    const metadata = {
        id, ...revision, fingerprint, catalogSha256: manifest.catalogSha256,
        books: manifest.books, fields: manifest.fields.length, screens: Object.keys(seed.screenChoices).length,
        distribution: 'local-review-only', assets,
    };
    writeFileSync(join(staging, 'demo.json'), JSON.stringify(metadata, null, 4));
    if (!existsSync(target)) renameSync(staging, target);
    else inspectBuild(id);
    writeFileSync(join(output, 'current.txt'), id + '\n');
    console.log('로컬 데모 빌드', id);
    console.log('카탈로그 대조', metadata.books, '×', metadata.fields, '· 화면', metadata.screens);
    console.log('실행 명령 npm run demo:preview');
} finally {
    rmSync(staging, { recursive: true, force: true });
}
