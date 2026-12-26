import { existsSync, mkdirSync, mkdtempSync, renameSync, rmSync } from 'node:fs';
import { homedir } from 'node:os';
import { delimiter, isAbsolute, join, resolve } from 'node:path';
import { sha256 } from './release-signing.mjs';

export const windowsTarget = 'x86_64-pc-windows-gnullvm';
const archive = 'llvm-mingw-20261215-ucrt-macos-universal';
const url = 'https://github.com/mstorsjo/llvm-mingw/releases/download/20261215/' + archive + '.tar.xz';
const digest = 'b4351e7d29b9b0a706802a29e9006b0c617e06608d8d781d521d463c783bf46c';
const tools = ['clang', 'clang++', 'ar', 'windres', 'dlltool'];
const prefix = 'x86_64-w64-mingw32-';

export function releaseEnv(original, root) {
    const env = { ...original };
    const flags = env.CARGO_ENCODED_RUSTFLAGS?.split('\x1f') ?? (env.RUSTFLAGS || '').split(/\s+/);
    // Each flag remains one argument even when the checkout path has spaces.
    const paths = [[homedir(), '/home/build'], [root, '/bookmanager']];
    if (env.CARGO_HOME) paths.push([resolve(root, env.CARGO_HOME), '/cargo']);
    if (env.RUSTUP_HOME) paths.push([resolve(root, env.RUSTUP_HOME), '/rustup']);
    for (const [path, replacement] of paths) flags.push('--remap-path-prefix=' + path + '=' + replacement);
    env.CARGO_ENCODED_RUSTFLAGS = flags.filter(Boolean).join('\x1f');
    env.CARGO_PROFILE_RELEASE_STRIP = 'symbols';
    env.CARGO_TARGET_DIR = resolve(root, env.CARGO_TARGET_DIR || 'target', 'distribution');
    delete env.RUSTFLAGS;
    delete env.CARGO_BUILD_TARGET;
    delete env.BOOKMANAGER_WINDOWS_BUNDLE;
    delete env.BOOKMANAGER_MAC_UNIVERSAL;
    delete env.BOOKMANAGER_UPDATE_KEY_FILE;
    delete env.BOOKMANAGER_MAC_SIGN_IDENTITY;
    // Legacy signing variables must not reach compilers, npm hooks or the web client.
    for (const name of Object.keys(env)) {
        if (/^(?:APPLE_|(?:WIN_)?CSC_|NOTARYTOOL_|APP_STORE_CONNECT_)/i.test(name)) delete env[name];
    }
    return env;
}

function valid(folder) {
    return tools.every(tool => existsSync(join(folder, 'bin', prefix + tool)));
}

function install(base, run) {
    mkdirSync(base, { recursive: true });
    const tmp = mkdtempSync(join(base, '.llvm-mingw-'));
    try {
        console.log('Windows 빌드 도구를 처음 한 번 내려받습니다.');
        const file = join(tmp, 'llvm-mingw.tar.xz');
        run('/usr/bin/curl', ['--fail', '--location', '--proto', '=https', '--retry', '2', '--output', file, url]);
        if (sha256(file) !== digest) throw new Error('LLVM-MinGW 압축 파일의 SHA-256이 일치하지 않습니다.');
        run('/usr/bin/tar', ['-xJf', file, '-C', tmp]);
        const unpacked = join(tmp, archive);
        if (!valid(unpacked)) throw new Error('LLVM-MinGW 구성 요소가 부족합니다.');
        renameSync(unpacked, join(base, archive));
    } finally {
        rmSync(tmp, { recursive: true, force: true });
    }
}

export function windowsEnv(env, directory) {
    return {
        ...env,
        PATH: join(directory, 'bin') + delimiter + env.PATH,
        CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER: prefix + 'clang',
        CC_x86_64_pc_windows_gnullvm: prefix + 'clang',
        CXX_x86_64_pc_windows_gnullvm: prefix + 'clang++',
        AR_x86_64_pc_windows_gnullvm: prefix + 'ar',
        BOOKMANAGER_WINDOWS_BUNDLE: '1',
    };
}

export function otherMacTarget(arch) {
    if (arch === 'arm64') return 'x86_64-apple-darwin';
    if (arch === 'x64') return 'aarch64-apple-darwin';
    throw new Error('지원되지 않는 Mac 프로세서입니다.');
}

export function releaseOptions(args) {
    const windowsOnly = args[0] === '--windows-only';
    const macOnly = args[0] === '--mac-only';
    const rest = windowsOnly || macOnly ? args.slice(1) : args;
    const check = rest.length === 1 && rest[0] === '--check';
    if (rest.length && !check) {
        const command = windowsOnly ? 'win' : macOnly ? 'mac' : 'all';
        throw new Error('사용법  npm run build:' + command + ' [-- --check]');
    }
    return { windowsOnly, macOnly, check };
}

export function prepareTargets(root, env, run, check, { windowsOnly = false, macOnly = false } = {}) {
    const installed = run('rustup', ['target', 'list', '--installed'], { capture: true });
    const targets = [];
    if (!windowsOnly) targets.push(otherMacTarget(process.arch));
    if (!macOnly) targets.push(windowsTarget);
    for (const triple of targets) {
        if (installed.split(/\s+/).includes(triple)) continue;
        if (check) console.log('첫 빌드 때 Rust 표준 라이브러리를 설치합니다. ' + triple);
        else run('rustup', ['target', 'add', triple]);
    }
    if (macOnly) return;
    const base = join(root, '.cache', 'native-dev', 'tools');
    const directory = env.BOOKMANAGER_LLVM_MINGW || join(base, archive);
    if (!isAbsolute(directory)) throw new Error('BOOKMANAGER_LLVM_MINGW에 도구 폴더의 절대 경로를 지정하세요.');
    if (!existsSync(directory) && !env.BOOKMANAGER_LLVM_MINGW) {
        if (check) {
            console.log('첫 빌드 때 LLVM-MinGW를 설치합니다.');
            return;
        }
        install(base, run);
    }
    if (!valid(directory)) throw new Error('LLVM-MinGW 설치 경로와 Windows x64 도구를 확인하세요.');
    const result = windowsEnv(env, directory);
    run(prefix + 'clang', ['--version'], { env: result, capture: true });
    return result;
}
