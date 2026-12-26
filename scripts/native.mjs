// npm is an optional shortcut. Cargo builds the app and its viewer without Node.
import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { delimiter, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const [action, ...extra] = process.argv.slice(2);
const actions = {
    run: ['cargo', 'run', '--release', '--locked', '--bin', 'bookmanager-native', '--'],
    build: ['cargo', 'build', '--release', '--locked', '--bin', 'bookmanager-native'],
    test: ['cargo', 'test', '--release', '--locked'],
    'build-epub': ['cargo', 'build', '--release', '--locked', '--features', 'layout-audit', '--example', 'epub_layout'],
    'build-turn': ['cargo', 'build', '--release', '--locked', '--example', 'turn', '--example', 'measure_pages'],
    desktop: ['cargo', 'test', '--release', '--locked', '--features', 'visual-checks', '--test', 'desktop', '--', '--ignored', '--test-threads=1'],
    lint: ['cargo', 'clippy', '--release', '--locked', '--all-targets', '--all-features', '--', '-D', 'warnings'],
    mac: ['/bin/bash', 'build-mac.sh'],
    all: [process.execPath, join(root, 'scripts', 'build-all.mjs')],
};
if (!Object.hasOwn(actions, action)) throw new Error('지원하지 않는 작업입니다.');
if (action === 'build-epub' && process.platform !== 'darwin') throw new Error('예제 EPUB 대조는 macOS에서 실행하세요.');
if (['mac','all'].includes(action) && process.platform !== 'darwin') throw new Error('macOS에서 앱 번들을 빌드하세요.');

if (['run','build'].includes(action) && !extra.length) {
    const { buildBrowser } = await import('./build-web-client.mjs');
    await buildBrowser({optional:true});
}

const env = { ...process.env };
const local = join(root, '.cache', 'native-dev');
const bin = join(local, 'cargo', 'bin');
if (!env.CARGO_HOME && !env.RUSTUP_HOME && existsSync(join(bin, 'cargo')) && existsSync(join(local, 'rustup'))) {
    env.CARGO_HOME = join(local, 'cargo');
    env.RUSTUP_HOME = join(local, 'rustup');
    env.PATH = bin + delimiter + env.PATH;
}

const [program, ...args] = actions[action];
const child = spawn(program, [...args, ...extra], { cwd: root, env, stdio: 'inherit' });
for (const signal of ['SIGINT', 'SIGTERM']) {
    process.on(signal, () => {
        if (!child.killed) child.kill(signal);
    });
}
child.once('error', error => {
    console.error(error.code === 'ENOENT' && program === 'cargo'
        ? 'Cargo가 필요합니다. README의 Rust 설치 방법을 확인하세요.'
        : error.message);
    process.exitCode = 1;
});
child.once('exit', (code, signal) => {
    process.exitCode = code ?? (signal === 'SIGINT' ? 130 : 1);
});
