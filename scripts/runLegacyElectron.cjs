const { spawn } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');

const snapshot = 'legacy-3.20.0-561b821';
const backup = path.resolve(__dirname, '..', 'backup', snapshot);
const root = path.join(backup, 'app');

for (const file of ['package.json', 'electron/bootstrap.js', 'dist/index.html', 'node_modules/electron/path.txt']) {
    if (!fs.existsSync(path.join(root, file))) {
        console.error(`[BookManager] 이전 빌드를 찾을 수 없습니다. 로컬 백업을 확인하세요.\n${path.join(root, file)}`);
        process.exit(1);
    }
}

// 일반 개발 실행과 같은 HOME과 Electron 기본 프로필을 사용해 서재와 단일 인스턴스 잠금을 공유한다.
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
console.log('[BookManager] 기존 서재와 설정을 사용합니다. 다른 버전이 실행 중이면 먼저 완전히 종료하세요.');
const child = spawn(electron, ['.', '--dev'], {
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
