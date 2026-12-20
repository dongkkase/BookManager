const { spawn } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');

const snapshot = 'legacy-3.20.0-561b821';
// Keep the first local backup usable both in the repository and in an unpacked copy.
const project = path.resolve(__dirname, '..');
const backups = path.basename(project) === 'legacy2' ? path.dirname(project) : path.join(project, 'backup');
const backup = path.join(backups, snapshot);
const root = path.join(backup, 'app');

for (const file of ['package.json', 'electron/bootstrap.js', 'dist/index.html', 'node_modules/electron/path.txt']) {
    if (!fs.existsSync(path.join(root, file))) {
        console.error(`[BookManager] 이전 빌드를 찾을 수 없습니다. 로컬 백업을 확인하세요.\n${path.join(root, file)}`);
        process.exit(1);
    }
}

// HOME은 유지해 서재와 설정을 공유하고 Chromium 세션과 단일 인스턴스 잠금만 분리한다.
const profile = path.join(backup, 'shared-data-profile');
fs.mkdirSync(profile, { recursive: true, mode: 0o700 });
delete process.env.ELECTRON_OVERRIDE_DIST_PATH;
const env = { ...process.env };
for (const key of Object.keys(env)) {
    if (key.startsWith('BOOKMANAGER_') || key.startsWith('PORTABLE_EXECUTABLE_')) delete env[key];
}
delete env.ELECTRON_RUN_AS_NODE;
env.BOOKMANAGER_DEV_LOAD_DIST = '1';

const { prepareElectronRuntime } = require(path.join(root, 'electron/prepareElectronRuntime.cjs'));
const electron = prepareElectronRuntime();
console.log(`[BookManager] 이전 빌드 ${snapshot}\n[BookManager] ${root}`);
console.log('[BookManager] 개발본과 원본 서재·설정을 공유합니다. 같은 파일 처리나 인덱스 갱신은 한쪽에서만 실행하세요.');
const entry = process.platform === 'darwin' ? path.join(__dirname, 'legacyBootstrap.mjs') : '.';
const child = spawn(electron, [`--user-data-dir=${profile}`, entry, '--dev'], {
    cwd: root,
    env,
    stdio: 'inherit',
});

for (const signal of ['SIGINT', 'SIGTERM']) {
    process.on(signal, () => {
        if (!child.killed) child.kill(signal);
    });
}
child.once('error', error => {
    console.error('[BookManager] 이전 빌드 실행 실패', error.message);
    process.exitCode = 1;
});
child.once('exit', (code, signal) => {
    process.exitCode = code ?? (signal === 'SIGINT' || signal === 'SIGTERM' ? 0 : 1);
});
