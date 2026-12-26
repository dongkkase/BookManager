import assert from 'node:assert/strict';
import { sign } from 'node:crypto';
import {
    chmodSync, linkSync, mkdirSync, mkdtempSync, readdirSync, renameSync, rmSync,
    statSync, symlinkSync, writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { selectIdentity, sha256, updateKey, verifyArchive } from './release-signing.mjs';
import { otherMacTarget, prepareTargets, releaseEnv, windowsEnv, windowsTarget } from './release-toolchain.mjs';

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
