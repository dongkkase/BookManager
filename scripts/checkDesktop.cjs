// 자동 검사는 사용자의 두 개발 프로필을 실행하거나 복사하지 않는다.
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const { spawnSync } = require('node:child_process');
const { createRequire } = require('node:module');

const project = path.resolve(__dirname, '..');
const args = new Set(process.argv.slice(2));
const legacy = args.has('--legacy');
const source = legacy ? path.join(project, 'backup/legacy-3.20.0-561b821/app') : project;
const localRequire = createRequire(path.join(source, 'package.json'));
const electron = localRequire('electron');
const run = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-check-')));
const home = path.join(run, 'home');
const profile = path.join(run, 'profile');
const work = path.join(run, 'app');
const performanceCheck = args.has('--performance');
const mode = performanceCheck ? 'performance' : args.has('--empty') ? 'empty' : 'library';
const label = legacy ? 'legacy' : 'current';
const evidence = path.join(project, '.cache', 'desktop-check', `${new Date().toISOString().replace(/[:.]/g, '-')}-${label}-${mode}`);
const env = {
    PATH: process.env.PATH,
    HOME: home,
    CFFIXED_USER_HOME: home,
    USERPROFILE: home,
    APPDATA: path.join(home, 'AppData', 'Roaming'),
    LOCALAPPDATA: path.join(home, 'AppData', 'Local'),
    XDG_CONFIG_HOME: path.join(home, '.config'),
    XDG_CACHE_HOME: path.join(home, '.cache'),
    LANG: 'ko_KR.UTF-8',
    TZ: 'Asia/Seoul',
    TMPDIR: path.join(run, 'tmp'),
    TEMP: path.join(run, 'tmp'),
    TMP: path.join(run, 'tmp'),
    BOOKMANAGER_CHECK: run,
};
for (const key of ['SystemRoot', 'WINDIR', 'DISPLAY', 'WAYLAND_DISPLAY', 'XAUTHORITY', 'XDG_RUNTIME_DIR']) {
    if (process.env[key]) env[key] = process.env[key];
}

function execute(command, argv, options = {}) {
    const result = spawnSync(command, argv, {
        cwd: work,
        timeout: 90000,
        killSignal: 'SIGKILL',
        stdio: ['ignore', 'pipe', 'pipe'],
        maxBuffer: 8 * 1024 * 1024,
        encoding: 'utf8',
        env,
        ...options,
    });
    if (result.error) throw result.error;
    if (result.status !== 0) {
        throw new Error(`${command} exited with ${result.status ?? result.signal}\n${result.stdout.slice(-1200)}\n${result.stderr.slice(-2500)}`);
    }
}

function copy(name) {
    fs.cpSync(path.join(source, name), path.join(work, name), {
        recursive: true,
        filter: file => {
            const base = path.basename(file);
            if (base.startsWith('.') || base === 'node_modules' || base === 'telemetry-config.json'
                || base.endsWith('.test.js') || base === 'BookManagerData' || fs.lstatSync(file).isSymbolicLink()) return false;
            return true;
        },
    });
}

try {
    for (const dir of [home, profile, work, env.TMPDIR, env.APPDATA, env.LOCALAPPDATA, path.join(run, 'results')]) {
        fs.mkdirSync(dir, { recursive: true });
    }
    for (const name of ['electron', 'src', 'index.html', 'LICENSE', 'THIRD_PARTY_NOTICES.md', 'version.json', 'vite.config.js', 'viteTelemetryConfigPlugin.js', 'vitePdfAssetsPlugin.js']) copy(name);
    if (fs.existsSync(path.join(source, 'public'))) copy('public');
    fs.symlinkSync(path.join(source, 'node_modules'), path.join(work, 'node_modules'), 'junction');
    const { name, productName, version } = localRequire('./package.json');
    const main = performanceCheck ? 'performance.cjs' : 'session.mjs';
    fs.writeFileSync(path.join(work, 'package.json'), JSON.stringify({ name, productName, version, type: 'module', main }));
    for (const file of performanceCheck ? [main, 'libraryProbe.js'] : [main, 'seed.mjs']) {
        fs.copyFileSync(path.join(__dirname, 'regression', file), path.join(work, file));
    }
    if (legacy) copy('dist');
    else execute(process.execPath, [path.join(path.dirname(localRequire.resolve('vite/package.json')), 'bin', 'vite.js'), 'build']);
    fs.writeFileSync(path.join(work, 'dist', 'telemetry-config.json'), '{}');
    if (!performanceCheck) execute(electron, ['seed.mjs', mode], { env: { ...env, ELECTRON_RUN_AS_NODE: '1' } });
    execute(electron, [
        `--user-data-dir=${profile}`, '--disable-background-networking', work, `--check-${mode}`, `--check-${label}`,
        ...(performanceCheck && args.has('--quick') ? ['--quick'] : []),
    ], { timeout: performanceCheck ? 900000 : 90000 });
    const report = JSON.parse(fs.readFileSync(path.join(run, 'results', 'summary.json'), 'utf8'));
    if (!report.passed) throw new Error('Desktop checks did not finish.');
    if (legacy && report.resumeMatches === false) {
        console.warn(`[BookManager] 보관본의 한글 경로 읽기 위치 불일치 · ${report.progress} → ${report.restoredProgress}`);
    }
    console.log(`[BookManager] ${label} ${mode} · ${report.readyMs} ms · ${report.rendererKiB} KiB`);
} finally {
    const results = path.join(run, 'results');
    if (fs.existsSync(results)) {
        fs.cpSync(results, evidence, { recursive: true, errorOnExist: true, force: false });
        console.log(`[BookManager] ${evidence}`);
    }
    fs.rmSync(run, { recursive: true, force: true, maxRetries: 3 });
}
