import { spawnSync } from 'node:child_process';
import {
    copyFileSync, existsSync, lstatSync, mkdirSync, mkdtempSync, readFileSync, readdirSync,
    realpathSync, renameSync, rmSync, writeFileSync,
} from 'node:fs';
import { basename, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { defaultKey, selectIdentity, sha256, updateKey, verifyArchive } from './release-signing.mjs';
import { checkNotary, notarizeMac, notarySettings, validateTicket } from './release-notary.mjs';
import { otherMacTarget, prepareTargets, releaseEnv, windowsTarget } from './release-toolchain.mjs';

const root = realpathSync(fileURLToPath(new URL('../', import.meta.url)));
const dist = join(root, 'dist');
const env = releaseEnv(process.env, root);
const target = env.CARGO_TARGET_DIR;

function run(command, args, options = {}) {
    const { capture, input } = options;
    const result = spawnSync(command, args, {
        cwd: root, env: options.env || env, encoding: 'utf8', input,
        stdio: [options.interactive ? 'inherit' : input ? 'pipe' : 'ignore', capture ? 'pipe' : 'inherit', capture ? 'pipe' : 'inherit'],
    });
    if (result.error) throw new Error(basename(command) + ' 실행 오류 (' + result.error.code + ')');
    if (result.status !== 0) {
        if (capture && options.missing?.test(result.stderr + result.stdout)) return null;
        const reason = result.signal || result.status;
        throw new Error((options.failure || basename(command) + ' 실행 실패') + ' (' + reason + ')');
    }
    if (capture === 'stdout') return result.stdout;
    return capture ? result.stdout + result.stderr : '';
}

function checkVersion(plist, version) {
    const meta = run('/usr/bin/plutil', ['-extract', 'CFBundleShortVersionString', 'raw', plist], { capture: true });
    if (meta.trim() !== version) throw new Error('Mac 번들 버전이 Cargo 버전과 일치하지 않습니다.');
}

function prepareMac(version, check) {
    checkVersion(join(root, 'Info.plist'), version);
    const identities = run('/usr/bin/security', ['find-identity', '-v', '-p', 'codesigning'], { capture: true });
    const identity = selectIdentity(identities, process.env.BOOKMANAGER_MAC_SIGN_IDENTITY);
    console.log('BookManager ' + version + ' · Mac Universal (Apple Silicon + Intel) / Windows x64 · Developer ID 확인');
    const notary = notarySettings(process.env);
    checkNotary(run, notary, !check && !process.env.CI && process.stdin.isTTY && process.stdout.isTTY);
    console.log('Apple 공증 키체인 인증 확인');
    return { identity, notary };
}

function inspectMac(app, version) {
    checkVersion(join(app, 'Contents', 'Info.plist'), version);
    run('/usr/bin/codesign', ['--verify', '--strict', '--deep', '--all-architectures', app]);
    for (const cpu of ['arm64', 'x86_64']) {
        run('/usr/bin/lipo', [join(app, 'Contents', 'MacOS', 'BookManager'), '-verify_arch', cpu]);
        const attributes = run('/usr/bin/codesign', ['-d', '--architecture', cpu, '--verbose=4', app], { capture: true });
        if (!/^Authority=Developer ID Application:/m.test(attributes) || !/^Timestamp=/m.test(attributes)
            || !/^Identifier=com\.bookmanager\.native$/m.test(attributes) || !/flags=.*runtime/.test(attributes)) {
            throw new Error(cpu + '용 Developer ID 서명, 타임스탬프와 런타임 보호를 확인하세요.');
        }
    }
}

function packageApp({ work, output, version, credentials }, windows) {
    const entry = windows ? 'BookManager.exe' : 'BookManager.app';
    const name = 'BookManager-native-' + (windows ? 'win-x64' : 'mac-universal') + '.zip';
    const source = join(work, entry);
    const helper = join(target, 'release', 'examples', 'package_update');
    const input = credentials.key.export({ format: 'der', type: 'pkcs8' });
    try {
        run(helper, [...(windows ? ['--windows-x64'] : []), source, output], { input });
    } finally {
        input.fill(0);
    }
    const digest = verifyArchive(output, name, version, credentials.publicKey);
    const verify = join(work, windows ? 'win-check' : 'mac-check');
    run('/usr/bin/ditto', ['-x', '-k', join(output, name), verify]);
    const manifest = readFileSync(join(verify, 'bookmanager-native.txt'), 'utf8');
    if (manifest !== ['com.bookmanager.native', version, name, ''].join('\n')) {
        throw new Error('ZIP에 기록된 앱 정보가 다릅니다.');
    }
    const restored = join(verify, entry);
    if (windows) {
        if (sha256(source) !== sha256(restored)) throw new Error('압축한 Windows 실행 파일이 다릅니다.');
    } else {
        inspectMac(restored, version);
        validateTicket(run, restored);
        run('/usr/sbin/spctl', ['--assess', '--type', 'execute', restored], {
            capture: true, failure: '압축을 푼 Mac 앱이 Gatekeeper 검사를 통과하지 못했습니다.',
        });
    }
    return [digest + '  ' + name, sha256(join(output, name + '.sig')) + '  ' + name + '.sig'];
}

function prepareOutput(version) {
    const parent = join(dist, 'releases');
    for (const path of [dist, parent]) {
        if (!existsSync(path)) mkdirSync(path);
        if (!lstatSync(path).isDirectory()) throw new Error('빌드 결과는 일반 폴더에만 저장할 수 있습니다.');
    }
    const stamp = new Date().toISOString().replace(/[-:]/g, '').replace(/\.\d+Z$/, 'Z');
    return join(parent, version + '-' + stamp);
}

async function main() {
    process.umask(0o077);
    const args = process.argv.slice(2);
    const windowsOnly = args[0] === '--windows-only';
    if (windowsOnly) args.shift();
    const check = args.length === 1 && args[0] === '--check';
    if (args.length && !check) throw new Error('사용법  npm run build:' + (windowsOnly ? 'win' : 'all') + ' [-- --check]');
    if (process.platform !== 'darwin' || !['arm64', 'x64'].includes(process.arch)) {
        throw new Error('지원되는 Mac에서 실행하세요.');
    }
    const version = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8')).version;
    const cargoVersion = readFileSync(join(root, 'Cargo.toml'), 'utf8').match(/^version\s*=\s*"([^"]+)"/m)?.[1];
    if (!/^\d+\.\d+\.\d+$/.test(version) || cargoVersion !== version) {
        throw new Error('package.json과 Cargo.toml의 버전을 확인하세요.');
    }
    const host = run('rustc', ['-vV'], { capture: true });
    if (!host.includes('host: ' + (process.arch === 'arm64' ? 'aarch64' : 'x86_64') + '-apple-darwin')) {
        throw new Error('Node와 Rust의 Mac 프로세서 종류가 다릅니다.');
    }
    const mac = windowsOnly ? null : prepareMac(version, check);
    if (windowsOnly) console.log('BookManager ' + version + ' · Windows x64');
    const keyFile = process.env.BOOKMANAGER_UPDATE_KEY_FILE;
    const credentials = updateKey({
        file: keyFile || defaultKey, allowCreate: !keyFile, pin: env.BOOKMANAGER_UPDATE_PUBLIC_KEY, check,
    });
    if (!credentials) console.log('첫 빌드 때 저장소 밖에 자동 업데이트용 키를 만듭니다.');
    else {
        env.BOOKMANAGER_UPDATE_PUBLIC_KEY = credentials.hex;
        console.log(credentials.created
            ? '새 업데이트 키를 저장했습니다. ~/Library/Application Support/BookManager Signing 폴더를 안전하게 백업하세요.'
            : '기존 업데이트 서명 키 확인');
    }
    const win = prepareTargets(root, env, run, check, { windowsOnly });
    if (check) return;
    if (mac) env.BOOKMANAGER_MAC_UNIVERSAL = '1';
    const steps = windowsOnly ? 3 : 5;
    const destination = prepareOutput(version);
    const work = mkdtempSync(join(dist, '.bookmanager-all.'));
    try {
        const output = join(work, 'packages');
        mkdirSync(output);
        console.log('1/' + steps + ' 웹 서재와 배포 파일 생성기 준비');
        if (!existsSync(join(root, 'backup', 'legacy2', 'node_modules'))) {
            run(process.execPath, ['scripts/prepare-legacy2.mjs']);
        }
        run(process.execPath, ['scripts/build-web-client.mjs']);
        run('cargo', ['build', '--release', '--locked', '--example', 'package_update']);
        console.log('2/' + steps + ' Windows x64 포터블 앱 빌드 · EXE 인증서 서명 생략');
        run('cargo', ['build', '--release', '--locked', '--bin', 'bookmanager-native', '--target', windowsTarget], { env: win });
        copyFileSync(join(target, windowsTarget, 'release', 'bookmanager-native.exe'), join(work, 'BookManager.exe'));
        if (mac) {
            const secondMac = otherMacTarget(process.arch);
            console.log('3/5 Mac Universal 앱 빌드와 Developer ID 서명');
            run('cargo', ['build', '--release', '--locked', '--bin', 'bookmanager-native', '--target', secondMac]);
            run('/bin/bash', ['build-mac.sh', '--stage', work, secondMac]);
            const app = join(work, 'BookManager.app');
            run('/usr/bin/codesign', ['--force', '--options', 'runtime', '--timestamp', '--sign', mac.identity, app], {
                capture: true, failure: 'Mac 서명에 실패했습니다. 키체인 접근 권한과 Apple 타임스탬프 서버 연결을 확인하세요.',
            });
            inspectMac(app, version);
            console.log('4/5 Mac 앱만 Apple 공증에 제출하고 승인 및 티켓 부착 대기');
            await notarizeMac(run, mac.notary, work);
            inspectMac(app, version);
        }
        console.log(windowsOnly ? '3/3 Windows 앱 압축, 업데이트 서명 및 압축 해제 검증'
            : '5/5 두 앱 압축, 업데이트 서명 및 압축 해제 후 공증 검증');
        const context = { work, output, version, credentials };
        const hashes = mac ? packageApp(context, false) : [];
        hashes.push(...packageApp(context, true));
        writeFileSync(join(output, 'SHA256SUMS'), hashes.join('\n') + '\n', { flag: 'wx' });
        if (readdirSync(output).length !== hashes.length + 1 || existsSync(destination)) throw new Error('배포 폴더를 확인하세요.');
        renameSync(output, destination);
        console.log(windowsOnly ? '완료 · Windows ZIP 1개와 .sig 1개, SHA256SUMS' : '완료 · ZIP 2개와 .sig 2개, SHA256SUMS');
        console.log(destination);
        if (mac) console.log('Apple 공증 및 Gatekeeper 검사 통과');
        console.log('GitHub에는 업로드하지 않았습니다.');
    } finally {
        rmSync(work, { recursive: true, force: true });
    }
}

try {
    await main();
} catch (error) {
    console.error('배포 빌드 중단 · ' + error.message);
    process.exitCode = 1;
}
