import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { sign } from 'node:crypto';
import {
    chmodSync, existsSync, linkSync, lstatSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, renameSync, rmSync,
    statSync, symlinkSync, writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { selectIdentity, sha256, updateKey, verifyArchive } from './release-signing.mjs';
import { checkNotary, notarizeMac, notarySettings, validateTicket } from './release-notary.mjs';
import { publishRelease } from './release-output.mjs';
import { otherMacTarget, prepareTargets, releaseEnv, releaseOptions, windowsEnv, windowsTarget } from './release-toolchain.mjs';

function temporary(t) {
    const folder = mkdtempSync(join(tmpdir(), 'BookManager build test '));
    t.after(() => rmSync(folder, { recursive: true, force: true }));
    return folder;
}

test('only a single unambiguous Developer ID Application identity is selected', () => {
    const a = 'A'.repeat(40);
    const b = 'B'.repeat(40);
    const invalid = ' 1) ' + a + ' "Apple Development: Example"\n  2) ' + b + ' "Developer ID Installer: Example"\n';
    const single = invalid + ' 3) ' + a + ' "Developer ID Application: One (TEST)"\n';
    const multiple = single + ' 4) ' + b + ' "Developer ID Application: Two (TEST)"\n';
    assert.throws(() => selectIdentity(invalid));
    assert.equal(selectIdentity(single), a);
    assert.equal(selectIdentity(single + single), a);
    assert.throws(() => selectIdentity(multiple));
    assert.equal(selectIdentity(multiple, b.toLowerCase()), b);
    assert.equal(selectIdentity(multiple, 'Developer ID Application: One (TEST)'), a);
    assert.throws(() => selectIdentity(single, b));
});

test('preflight makes no key, first run creates it, rebuild reuses it and a missing key stops the build', t => {
    const dir = temporary(t);
    const file = join(dir, 'Signing', 'update.pk8');
    const options = { file, allowCreate: true };
    assert.equal(updateKey({ ...options, check: true }), null);
    assert.deepEqual(readdirSync(dir), []);
    assert.throws(() => updateKey({ file }));
    assert.throws(() => updateKey({ ...options, pin: '0'.repeat(64) }));
    const key = updateKey(options);
    assert.equal(key.created, true);
    assert.match(key.hex, /^[0-9a-f]{64}$/);
    assert.equal(statSync(file).mode & 0o777, 0o600);
    assert.equal(statSync(join(dir, 'Signing')).mode & 0o777, 0o700);
    assert.equal(updateKey({ ...options, pin: key.hex }).created, false);
    assert.equal(updateKey(options).hex, key.hex);
    assert.throws(() => updateKey({ ...options, pin: 'f'.repeat(64) }));
    renameSync(file, file + '.saved');
    assert.throws(() => updateKey(options), /복원/);
});

test('unsafe key locations, extra links, permissive modes and broken receipts are refused', t => {
    const dir = temporary(t);
    const file = join(dir, 'update.pk8');
    const options = { file, allowCreate: true };
    assert.throws(() => updateKey({ file: 'relative.pk8' }));
    mkdirSync(join(dir, 'repo', '.git'), { recursive: true });
    const repoKey = join(dir, 'repo', 'update.pk8');
    assert.throws(() => updateKey({ ...options, file: repoKey }), /Git/);
    symlinkSync(join(dir, 'repo'), join(dir, 'alias'));
    assert.throws(() => updateKey({ ...options, file: join(dir, 'alias', 'update.pk8') }), /Git/);
    updateKey(options);
    symlinkSync(file, file + '.link');
    assert.throws(() => updateKey({ file: file + '.link' }));
    chmodSync(file, 0o644);
    assert.throws(() => updateKey(options), /600/);
    chmodSync(file, 0o600);
    writeFileSync(file + '.pub', 'wrong');
    assert.throws(() => updateKey(options), /공개 키/);
    linkSync(file, file + '.copy');
    assert.throws(() => updateKey({ file }), /독립/);
});

test('the update verifier binds the ZIP bytes, name, version, length and public key', t => {
    const dir = temporary(t);
    const { key, publicKey } = updateKey({ file: join(dir, 'test.pk8'), allowCreate: true });
    const name = 'BookManager-native-mac-arm64.zip';
    const path = join(dir, name);
    const data = Buffer.from('test archive data');
    writeFileSync(path, data);
    const digest = sha256(path);
    const version = '1.2.3';
    const message = Buffer.from(['BookManager/native/update/v1', version, name, data.length, digest, ''].join('\n'));
    const proof = sign(null, message, key);
    writeFileSync(path + '.sig', proof);
    assert.equal(verifyArchive(dir, name, version, publicKey), digest);
    assert.throws(() => verifyArchive(dir, name, '1.2.4', publicKey));
    const other = updateKey({ file: join(dir, 'other.pk8'), allowCreate: true });
    assert.throws(() => verifyArchive(dir, name, version, other.publicKey));
    const win = 'BookManager-native-win-x64.zip';
    writeFileSync(join(dir, win), data);
    writeFileSync(join(dir, win + '.sig'), proof);
    assert.throws(() => verifyArchive(dir, win, version, publicKey));
    writeFileSync(path, Buffer.alloc(data.length));
    assert.throws(() => verifyArchive(dir, name, version, publicKey));
    writeFileSync(path, data);
    writeFileSync(path + '.sig', proof.subarray(1));
    assert.throws(() => verifyArchive(dir, name, version, publicKey));
});

test('both Mac hosts pick the complementary CPU for the universal app', () => {
    assert.equal(otherMacTarget('arm64'), 'x86_64-apple-darwin');
    assert.equal(otherMacTarget('x64'), 'aarch64-apple-darwin');
    assert.throws(() => otherMacTarget('ia32'));
});

test('Mac releases use Universal builds without consulting Windows tools or installing a Windows target', t => {
    const root = temporary(t);
    const commands = [];
    const run = (program, args) => {
        commands.push([program, ...args]);
        return '';
    };
    const options = releaseOptions(['--mac-only']);
    const win = prepareTargets(root, { BOOKMANAGER_LLVM_MINGW: 'invalid' }, run, false, options);
    assert.equal(win, undefined);
    assert.deepEqual(commands, [
        ['rustup', 'target', 'list', '--installed'],
        ['rustup', 'target', 'add', otherMacTarget(process.arch)],
    ]);
    assert.deepEqual(readdirSync(root), []);
    assert.deepEqual(releaseOptions(['--mac-only', '--check']), { macOnly: true, windowsOnly: false, check: true });
    assert.deepEqual(releaseOptions([]), { macOnly: false, windowsOnly: false, check: false });
    assert.throws(() => releaseOptions(['--mac-only', '--windows-only']), /build:mac/);
    assert.throws(() => releaseOptions(['--windows-only', '--mac-only']), /build:win/);
});

const macZip = 'BookManager-native-mac-universal.zip';
const winZip = 'BookManager-native-win-x64.zip';

function stagedRelease(root, version, names) {
    const output = join(mkdtempSync(join(root, 'build-')), 'packages');
    mkdirSync(output);
    const archives = names.map(name => {
        const path = join(output, name);
        writeFileSync(path, version + '-' + name);
        writeFileSync(path + '.sig', 'test signature');
        return { name, digest: sha256(path), signatureDigest: sha256(path + '.sig') };
    });
    const destination = join(root, 'releases', version);
    return { output, archives, destination, publish: () => publishRelease(output, destination, archives) };
}

test('fixed ZIPs are independent files, keep signed originals and update only selected platforms', t => {
    const root = temporary(t);
    const releases = join(root, 'releases');
    mkdirSync(releases);
    const mac = join(releases, 'bookmanager-mac.zip');
    const win = join(releases, 'BookManager-win.zip');
    const both = stagedRelease(root, 'first', [macZip, winZip]);
    assert.deepEqual(both.publish(), [mac, win]);
    assert.deepEqual(readdirSync(releases).sort(), ['BookManager-win.zip', 'bookmanager-mac.zip', 'first']);
    for (const [path, name] of [[mac, macZip], [win, winZip]]) {
        const original = join(both.destination, name);
        assert.ok(lstatSync(path).isFile());
        assert.notEqual(statSync(original).ino, statSync(path).ino);
        assert.equal(sha256(original), sha256(path));
    }
    const sums = both.archives.map(({ name, digest, signatureDigest }) =>
        digest + '  ' + name + '\n' + signatureDigest + '  ' + name + '.sig\n').join('');
    assert.equal(readFileSync(join(both.destination, 'SHA256SUMS'), 'utf8'), sums);
    const firstMac = sha256(mac);
    const second = stagedRelease(root, 'second', [winZip]);
    second.publish();
    assert.equal(sha256(mac), firstMac);
    assert.equal(sha256(win), second.archives[0].digest);
    const third = stagedRelease(root, 'third', [macZip]);
    third.publish();
    assert.equal(sha256(mac), third.archives[0].digest);
    assert.equal(sha256(win), second.archives[0].digest);
    assert.equal(sha256(join(both.destination, macZip)), firstMac);
    assert.equal(sha256(join(both.destination, winZip)), both.archives[1].digest);
});

test('corrupt copies, conflicting paths and repeat destinations preserve the prior release', t => {
    const root = temporary(t);
    const releases = join(root, 'releases');
    mkdirSync(releases);
    const [mac, win] = stagedRelease(root, 'first', [macZip, winZip]).publish();
    const before = [sha256(mac), sha256(win)];
    const changed = stagedRelease(root, 'changed', [macZip, winZip]);
    writeFileSync(join(changed.output, winZip), 'changed after verification');
    assert.throws(changed.publish, /검증/);
    assert.ok(!existsSync(changed.destination));
    const signature = stagedRelease(root, 'invalid-signature', [macZip]);
    writeFileSync(join(signature.output, macZip + '.sig'), 'modified signature');
    assert.throws(signature.publish, /서명 검증/);
    assert.ok(!existsSync(signature.destination));
    assert.throws(stagedRelease(root, 'first', [macZip]).publish, /배포 폴더/);
    assert.deepEqual([sha256(mac), sha256(win)], before);
    renameSync(win, win + '.saved');
    symlinkSync(win + '.saved', win);
    assert.throws(stagedRelease(root, 'conflict', [macZip, winZip]).publish, /일반 파일/);
    assert.ok(lstatSync(win).isSymbolicLink());
    assert.deepEqual([sha256(mac), sha256(win + '.saved')], before);
});

test('preflight does not install targets or create a tool cache', t => {
    const root = temporary(t);
    const calls = [];
    const run = (program, args) => {
        calls.push([program, ...args]);
        return '';
    };
    prepareTargets(root, { PATH: '/usr/bin' }, run, true);
    assert.deepEqual(calls, [['rustup', 'target', 'list', '--installed']]);
    assert.deepEqual(readdirSync(root), []);
});

function mockWindowsTools(root) {
    const bin = join(root, 'bin');
    mkdirSync(bin);
    for (const tool of ['clang', 'clang++', 'ar', 'windres', 'dlltool']) {
        writeFileSync(join(bin, 'x86_64-w64-mingw32-' + tool), '#!/bin/sh\nexit 0\n', { mode: 0o700 });
    }
    return bin;
}

test('Windows alone installs only its Rust target, while build:all still prepares both targets', t => {
    const root = temporary(t);
    mockWindowsTools(root);
    const env = { PATH: '/usr/bin', BOOKMANAGER_LLVM_MINGW: root };
    const added = [];
    const run = (program, args) => {
        if (program === 'rustup' && args[1] === 'add') added.push(args[2]);
        return '';
    };
    const win = prepareTargets(root, env, run, false, { windowsOnly: true });
    assert.deepEqual(added, [windowsTarget]);
    assert.equal(win.BOOKMANAGER_WINDOWS_BUNDLE, '1');
    added.length = 0;
    prepareTargets(root, env, run, false);
    assert.deepEqual(added, [otherMacTarget(process.arch), windowsTarget]);
});

test('build:win --check needs no Apple credentials and creates no signing key', {
    skip: process.platform !== 'darwin',
}, t => {
    const root = temporary(t);
    const bin = mockWindowsTools(root);
    const cpu = process.arch === 'arm64' ? 'aarch64' : 'x86_64';
    writeFileSync(join(bin, 'rustc'), '#!/bin/sh\necho "host: ' + cpu + '-apple-darwin"\n', { mode: 0o700 });
    writeFileSync(join(bin, 'rustup'), '#!/bin/sh\necho ' + windowsTarget + '\n', { mode: 0o700 });
    const run = (...args) => spawnSync('npm', ['run', 'build:win', '--', ...args], {
        cwd: new URL('../', import.meta.url), encoding: 'utf8',
        env: {
            HOME: root, CARGO_HOME: root, BOOKMANAGER_LLVM_MINGW: root, PATH: bin + ':' + process.env.PATH,
            CI: 'true', npm_config_offline: 'true', BOOKMANAGER_MAC_SIGN_IDENTITY: 'invalid',
            APPLE_KEYCHAIN_PROFILE: '--invalid', APPLE_KEYCHAIN: 'invalid',
        },
    });
    const check = run('--check');
    assert.equal(check.status, 0, check.stderr);
    assert.match(check.stdout, /Windows x64/);
    assert.doesNotMatch(check.stdout, /Apple|Developer ID|apple-darwin|Mac Universal/);
    const invalid = run('--check', '--check');
    assert.equal(invalid.status, 1);
    assert.match(invalid.stderr, /npm run build:win/);
    assert.equal(existsSync(join(root, 'Library', 'Application Support', 'BookManager Signing')), false);
});

test('a corrupt LLVM download is never extracted or kept', t => {
    const root = temporary(t);
    const calls = [];
    const run = (program, args) => {
        calls.push(program);
        if (program === 'rustup') return [otherMacTarget(process.arch), windowsTarget].join('\n');
        if (program === '/usr/bin/curl') {
            writeFileSync(args[args.indexOf('--output') + 1], 'wrong toolchain');
            return '';
        }
        assert.fail(program);
    };
    assert.throws(() => prepareTargets(root, { PATH: '/usr/bin' }, run, false), /SHA-256/);
    assert.deepEqual(calls, ['rustup', '/usr/bin/curl']);
    assert.deepEqual(readdirSync(join(root, '.cache', 'native-dev', 'tools')), []);
});

test('LLVM and bundled web assets apply only to the Windows target', () => {
    const original = { PATH: '/usr/bin', BOOKMANAGER_UPDATE_PUBLIC_KEY: '1'.repeat(64) };
    const env = windowsEnv(original, '/Volumes/Tools Folder');
    assert.equal(windowsTarget, 'x86_64-pc-windows-gnullvm');
    assert.equal(env.BOOKMANAGER_WINDOWS_BUNDLE, '1');
    assert.equal(env.CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER, 'x86_64-w64-mingw32-clang');
    assert.equal(env.BOOKMANAGER_UPDATE_PUBLIC_KEY, original.BOOKMANAGER_UPDATE_PUBLIC_KEY);
    assert.equal(original.PATH, '/usr/bin');
    assert.equal(original.BOOKMANAGER_WINDOWS_BUNDLE, undefined);
});

test('release builds keep the developer cache separate and remap absolute paths', () => {
    const before = {
        RUSTFLAGS: '-C opt-level=3', BOOKMANAGER_UPDATE_KEY_FILE: '/private/test.pk8',
        BOOKMANAGER_MAC_UNIVERSAL: '1', BOOKMANAGER_WINDOWS_BUNDLE: '1',
    };
    const after = releaseEnv(before, '/Project Folder');
    const flags = after.CARGO_ENCODED_RUSTFLAGS.split('\x1f');
    assert.deepEqual(flags.slice(0, 2), ['-C', 'opt-level=3']);
    assert.ok(flags.includes('--remap-path-prefix=/Project Folder=/bookmanager'));
    assert.equal(after.CARGO_TARGET_DIR, '/Project Folder/target/distribution');
    assert.equal(after.BOOKMANAGER_UPDATE_KEY_FILE, undefined);
    assert.equal(after.BOOKMANAGER_WINDOWS_BUNDLE, undefined);
    assert.equal(after.BOOKMANAGER_MAC_UNIVERSAL, undefined);
    assert.equal(before.RUSTFLAGS, '-C opt-level=3');
});

test('only the keychain reference is used and no Apple credentials reach the compilation environment', t => {
    const folder = temporary(t);
    const file = join(folder, 'external.keychain-db');
    writeFileSync(file, 'test keychain path');
    const source = {
        APPLE_KEYCHAIN_PROFILE: 'Signing Profile', APPLE_KEYCHAIN: file,
        APPLE_ID: 'example', APPLE_APP_SPECIFIC_PASSWORD: 'unused', APPLE_TEAM_ID: 'example',
        APPLE_API_KEY: 'unused', APPLE_API_KEY_ID: 'unused', APPLE_API_ISSUER: 'unused',
        CSC_LINK: 'unused', CSC_KEY_PASSWORD: 'unused', WIN_CSC_KEY_PASSWORD: 'unused',
        NOTARYTOOL_PASSWORD: 'unused', APP_STORE_CONNECT_API_KEY: 'unused',
    };
    const settings = notarySettings(source);
    assert.deepEqual(settings.args, ['--keychain-profile', 'Signing Profile', '--keychain', file]);
    const child = releaseEnv(source, folder);
    for (const name of Object.keys(source)) assert.equal(child[name], undefined);
    assert.deepEqual(notarySettings({}).args, ['--keychain-profile', 'BookManager']);
    assert.throws(() => notarySettings({ APPLE_KEYCHAIN_PROFILE: '--password' }));
    assert.throws(() => notarySettings({ APPLE_KEYCHAIN: './example.keychain-db' }));
    mkdirSync(join(folder, '.git'));
    assert.throws(() => notarySettings(source), /Git/);
});

test('preflight checks both Apple tools and credentials without creating any profile or uploading', () => {
    const actions = [];
    const run = (file, args, options) => {
        assert.equal(file, '/usr/bin/xcrun');
        assert.ok(options.capture);
        actions.push(args);
        if (args[1] === 'history') return null;
        return '';
    };
    assert.throws(() => checkNotary(run, notarySettings({}), false), /store-credentials/);
    assert.deepEqual(actions.map(a => a[1]), ['notarytool', 'stapler', 'history']);
    assert.throws(() => checkNotary(run, notarySettings({ APPLE_KEYCHAIN_PROFILE: 'other' }), true), /프로필/);
    assert.equal(actions.some(a => a.includes('store-credentials') || a.includes('submit')), false);
});

test('an interactive first build uses the Apple prompt once and rechecks the saved profile', () => {
    let registered = false;
    let checked = 0;
    let prompts = 0;
    const run = (file, args, options) => {
        if (args[1] === 'store-credentials') {
            assert.deepEqual(args, ['notarytool', 'store-credentials', 'BookManager']);
            assert.equal(options.interactive, true);
            assert.equal(options.input, undefined);
            registered = true;
            prompts++;
        } else if (args[1] === 'history') {
            checked++;
            assert.ok(options.missing.test('Error: No Keychain password item found for profile: BookManager'));
            assert.ok(!options.missing.test('Authentication failed'));
            return registered ? '{}' : null;
        }
    };
    checkNotary(run, notarySettings({}), true);
    checkNotary(run, notarySettings({}), true);
    assert.equal(prompts, 1);
    assert.equal(checked, 3);
});

test('an authentication error never overwrites an existing profile or bypasses the check', () => {
    const calls = [];
    const run = (file, args, options) => {
        calls.push(args[1]);
        if (args[1] === 'history') {
            assert.ok(!options.missing.test('HTTP status code: 401. Invalid credentials.'));
            throw new Error(options.failure);
        }
    };
    assert.throws(() => checkNotary(run, notarySettings({}), true), /공증 인증.*401.*앱 전용 암호/);
    assert.deepEqual(calls, ['notarytool', 'stapler', 'history']);
});

const jobId = '00000000-0000-4000-8000-000000000001';
const acceptance = JSON.stringify({ id: jobId, status: 'Accepted' });

test('submits only the signed app, waits for acceptance and retries ticket delivery without resubmission', async t => {
    const folder = temporary(t);
    const actions = [];
    const pauses = [];
    let unavailable = true;
    const run = (file, args, options) => {
        if (file === '/usr/bin/ditto') {
            assert.deepEqual(args.slice(-2), [join(folder, 'BookManager.app'), join(folder, 'BookManager-notary.zip')]);
            assert.ok(args.includes('--keepParent'));
            actions.push('archive');
            return '';
        }
        assert.equal(file, '/usr/bin/xcrun');
        assert.ok(options.capture);
        actions.push(args[1]);
        if (args[1] === 'submit') {
            assert.deepEqual(args, ['notarytool', 'submit', join(folder, 'BookManager-notary.zip'),
                '--keychain-profile', 'BookManager', '--wait', '--output-format', 'json', '--no-progress']);
            return acceptance;
        }
        assert.equal(args.at(-1), join(folder, 'BookManager.app'));
        if (args[1] === 'staple' && unavailable) {
            unavailable = false;
            throw new Error('ticket pending');
        }
    };
    await notarizeMac(run, notarySettings({}), folder, async ms => pauses.push(ms));
    assert.deepEqual(actions, ['archive', 'submit', 'staple', 'staple', 'validate']);
    assert.deepEqual(pauses, [5000]);
});

test('unapproved or malformed Apple responses never reach stapling and raw responses are not printed', async t => {
    const folder = temporary(t);
    for (const response of ['untrusted details', 'null', '{}', '{"status":"Accepted","id":"untrusted details"}',
        ...['Invalid', 'Rejected', 'In Progress', 'accepted'].map(status =>
            JSON.stringify({ id: jobId, status, message: 'untrusted details' }))]) {
        const actions = [];
        const run = (file, args) => {
            actions.push(file === '/usr/bin/ditto' ? 'archive' : args[1]);
            return response;
        };
        await assert.rejects(notarizeMac(run, notarySettings({}), folder), error =>
            /공증/.test(error.message) && !error.message.includes('untrusted details'));
        assert.deepEqual(actions, ['archive', 'submit']);
    }
});

test('a missing ticket fails closed both before packaging and after extraction', async t => {
    const folder = temporary(t);
    let submits = 0;
    let validates = 0;
    const run = (file, args) => {
        if (args[1] === 'submit') {
            submits++;
            return acceptance;
        }
        if (args[1] === 'validate') {
            validates++;
            throw new Error('no ticket');
        }
    };
    await assert.rejects(notarizeMac(run, notarySettings({}), folder, async () => {}), /no ticket/);
    assert.equal(submits, 1);
    assert.equal(validates, 5);
    assert.throws(() => validateTicket(run, join(folder, 'restored', 'BookManager.app')), /no ticket/);
});
