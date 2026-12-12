import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFile, spawn } from 'node:child_process';
import { promisify } from 'node:util';
import test from 'node:test';
import { createPortableRuntimeCleanup } from './portableRuntimeCleanup.js';

const execFileAsync = promisify(execFile);
const script = fs.readFileSync(new URL('./portable/cleanupRuntime.ps1', import.meta.url), 'utf8');
const currentName = `${'a'.repeat(32)}-64`;
const oldName = `${'b'.repeat(32)}-64`;
const baseDir = "D:\\Books [test]\\한글's";
const env = { PORTABLE_EXECUTABLE_DIR: baseDir, PORTABLE_EXECUTABLE_FILE: path.win32.join(baseDir, 'BookManager.exe') };
const execPath = path.win32.join(baseDir, 'BookManagerData', 'runtime', currentName, 'BookManager.exe');
const silentLogger = { info() {}, warn() {} };

test('cleanup launches once in the background with literal Unicode paths and a bounded hidden process', async () => {
    const calls = [];
    const cleanup = createPortableRuntimeCleanup({
        platform: 'win32', env, execPath, isPackaged: true, logger: silentLogger,
        run: async (...args) => {
            calls.push(args);
            return { stdout: '{"removed":3,"skipped":1,"failed":0}' };
        },
    });
    const [result] = await Promise.all([cleanup(), cleanup()]);
    await cleanup();
    assert.equal(result.removed, 3);
    assert.equal(calls.length, 1);
    const [command, args, options] = calls[0];
    assert.equal(command, 'powershell.exe');
    assert.equal(Buffer.from(args.at(-1), 'base64').toString('utf16le'), script);
    assert.equal(args.includes(baseDir), false);
    assert.equal(options.env.BOOKMANAGER_CLEANUP_BASE, baseDir);
    assert.equal(options.env.BOOKMANAGER_CLEANUP_EXE, execPath);
    assert.equal(options.windowsHide, true);
    assert.equal(options.timeout, 60000);
    assert.ok(args.join(' ').length < 30000, 'Encoded command must fit Windows command-line limits');
});

test('cleanup is disabled for development, other platforms, direct EXEs and untrusted runtime locations', async () => {
    const options = { platform: 'win32', env, execPath, isPackaged: true };
    for (const overrides of [
        { platform: 'darwin' }, { platform: 'linux' }, { isPackaged: false }, { env: {} },
        { execPath: env.PORTABLE_EXECUTABLE_FILE },
        { execPath: execPath.replace(currentName, 'user-books') },
        { execPath: execPath.replace('runtime', 'thumbnails') },
        { execPath: execPath.replace('BookManager.exe', 'other.exe') },
        { env: { ...env, PORTABLE_EXECUTABLE_FILE: 'C:\\Other\\BookManager.exe' } },
        { env: { ...env, PORTABLE_EXECUTABLE_DIR: 'relative' } },
    ]) {
        const cleanup = createPortableRuntimeCleanup({
            ...options, ...overrides,
            readFile: async () => { assert.fail('Unsafe context must not start cleanup'); },
        });
        await cleanup();
    }
});

test('cleanup failures do not reject startup and a later app session retries', async () => {
    const warnings = [];
    let calls = 0;
    const options = {
        platform: 'win32', env, execPath, isPackaged: true,
        logger: { info() {}, warn: message => warnings.push(message) },
        run: async () => { calls++; throw Object.assign(new Error('Unavailable'), { code: 'ENOENT' }); },
    };
    const first = createPortableRuntimeCleanup(options);
    await first();
    await first();
    await createPortableRuntimeCleanup(options)();
    assert.equal(calls, 2);
    assert.equal(warnings.length, 2);
});

function fixture(t) {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-runtime-cleanup-'));
    const base = path.join(root, "한글's [portable]");
    const runtimeRoot = path.join(base, 'BookManagerData', 'runtime');
    fs.mkdirSync(runtimeRoot, { recursive: true });
    fs.writeFileSync(path.join(base, 'BookManagerData', 'library.db'), 'library');
    fs.writeFileSync(path.join(base, 'BookManagerData', 'config.json'), 'settings');
    const addRuntime = (name, hash = name.slice(0, 32).repeat(4)) => {
        const directory = path.join(runtimeRoot, name);
        fs.mkdirSync(path.join(directory, 'resources'), { recursive: true });
        fs.writeFileSync(path.join(directory, '.complete'), hash);
        fs.writeFileSync(path.join(directory, 'BookManager.exe'), 'fixture executable');
        fs.writeFileSync(path.join(directory, 'resources', 'helper.dll'), 'fixture library');
        fs.writeFileSync(path.join(directory, 'resources', 'app.asar'), 'fixture resources');
        return directory;
    };
    const current = addRuntime(currentName);
    const old = addRuntime(oldName);
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    return { root, base, runtimeRoot, current, old, addRuntime };
}

async function runCleanup(f, { prefix = '', extraEnv = {} } = {}) {
    const { stdout } = await execFileAsync('powershell.exe', [
        '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass',
        '-EncodedCommand', Buffer.from(`${prefix}\n${script}`, 'utf16le').toString('base64'),
    ], {
        windowsHide: true, timeout: 30000,
        env: {
            ...process.env,
            BOOKMANAGER_CLEANUP_BASE: f.base,
            BOOKMANAGER_CLEANUP_EXE: path.join(f.current, 'BookManager.exe'),
            ...extraEnv,
        },
    });
    return JSON.parse(stdout.trim());
}

const windowsOnly = { skip: process.platform !== 'win32' };

test('Windows removes old and repaired generations while preserving the current runtime and all user data', windowsOnly, async t => {
    const f = fixture(t);
    const repaired = f.addRuntime(`${'c'.repeat(32)}-64-123--456`);
    const result = await runCleanup(f);
    assert.equal(result.removed, 2);
    assert.equal(fs.existsSync(f.old), false);
    assert.equal(fs.existsSync(repaired), false);
    assert.equal(fs.readFileSync(path.join(f.current, 'resources', 'app.asar'), 'utf8'), 'fixture resources');
    assert.equal(fs.readFileSync(path.join(f.base, 'BookManagerData', 'library.db'), 'utf8'), 'library');
    assert.equal(fs.readFileSync(path.join(f.base, 'BookManagerData', 'config.json'), 'utf8'), 'settings');
    assert.equal((await runCleanup(f)).removed, 0);
});

test('Windows preserves unknown folders, partial extractions, invalid markers and nested user data', windowsOnly, async t => {
    const f = fixture(t);
    const protectedDirs = [
        f.addRuntime('my-books'),
        f.addRuntime(`.${'d'.repeat(32)}-64-1-2.partial`),
        f.addRuntime(`${'e'.repeat(32)}-64`, 'f'.repeat(128)),
    ];
    for (const [index, name] of ['BookManagerData', 'data'].entries()) {
        const directory = f.addRuntime(`${String(index + 1).repeat(32)}-64`);
        fs.mkdirSync(path.join(directory, name));
        fs.writeFileSync(path.join(directory, name, 'library.db'), 'keep');
        protectedDirs.push(directory);
    }
    const noMarker = f.addRuntime(`${'2a'.repeat(16)}-64`);
    fs.unlinkSync(path.join(noMarker, '.complete'));
    protectedDirs.push(noMarker);
    assert.equal((await runCleanup(f)).removed, 1);
    for (const directory of protectedDirs) assert.equal(fs.existsSync(path.join(directory, 'resources', 'app.asar')), true);
});

test('Windows refuses all cleanup if the current runtime cannot be verified', windowsOnly, async t => {
    const f = fixture(t);
    fs.writeFileSync(path.join(f.current, '.complete'), 'f'.repeat(128));
    const result = await runCleanup(f);
    assert.equal(result.removed, 0);
    assert.equal(result.failed, 1);
    assert.equal(fs.existsSync(path.join(f.old, 'resources', 'app.asar')), true);
});

test('Windows skips the whole runtime when an EXE, DLL or native module is locked', windowsOnly, async t => {
    const f = fixture(t);
    fs.writeFileSync(path.join(f.old, 'resources', 'native.node'), 'native module');
    for (const file of ['BookManager.exe', 'resources/helper.dll', 'resources/native.node']) {
        const result = await runCleanup(f, {
            prefix: '$testGuard = [IO.FileStream]::new($env:TEST_LOCK_FILE, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)',
            extraEnv: { TEST_LOCK_FILE: path.join(f.old, file) },
        });
        assert.equal(result.removed, 0);
        assert.equal(fs.readFileSync(path.join(f.old, 'BookManager.exe'), 'utf8'), 'fixture executable');
        assert.equal(fs.readFileSync(path.join(f.old, 'resources', 'app.asar'), 'utf8'), 'fixture resources');
    }
    assert.equal((await runCleanup(f)).removed, 1);
});

test('Windows defers cleanup while another launcher holds the root lock', windowsOnly, async t => {
    const f = fixture(t);
    const result = await runCleanup(f, {
        prefix: '$testGuard = [IO.FileStream]::new($env:TEST_LOCK_FILE, [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)',
        extraEnv: { TEST_LOCK_FILE: path.join(f.base, '.BookManager-runtime.lock') },
    });
    assert.equal(result.skipped, 1);
    assert.equal(fs.existsSync(path.join(f.old, 'BookManager.exe')), true);
    assert.equal((await runCleanup(f)).removed, 1);
});

test('Windows retries partial deletion without requiring the already removed executable', windowsOnly, async t => {
    const f = fixture(t);
    const result = await runCleanup(f, {
        prefix: '$testGuard = [IO.FileStream]::new($env:TEST_LOCK_FILE, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)',
        extraEnv: { TEST_LOCK_FILE: path.join(f.old, 'resources', 'app.asar') },
    });
    assert.equal(result.failed, 1);
    assert.equal(fs.existsSync(path.join(f.old, '.complete')), true);
    assert.equal((await runCleanup(f)).removed, 1);
    assert.equal(fs.existsSync(f.old), false);
});

test('Windows does not follow junctions in runtime contents or the runtime root', windowsOnly, async t => {
    const f = fixture(t);
    const external = path.join(f.root, 'external-books');
    fs.mkdirSync(external);
    fs.writeFileSync(path.join(external, 'book.txt'), 'keep');
    const linked = path.join(f.old, 'resources', 'books');
    fs.symlinkSync(external, linked, 'junction');
    assert.equal((await runCleanup(f)).removed, 0);
    assert.equal(fs.existsSync(path.join(f.old, 'BookManager.exe')), true);
    fs.unlinkSync(linked);
    const movedRoot = path.join(f.root, 'moved-runtime');
    fs.renameSync(f.runtimeRoot, movedRoot);
    fs.symlinkSync(movedRoot, f.runtimeRoot, 'junction');
    assert.equal((await runCleanup(f)).removed, 0);
    assert.equal(fs.existsSync(path.join(movedRoot, oldName, 'BookManager.exe')), true);
    assert.equal(fs.readFileSync(path.join(external, 'book.txt'), 'utf8'), 'keep');
});

test('Windows preserves a genuinely running executable image until its process exits', windowsOnly, async t => {
    let child;
    t.after(async () => {
        if (child && child.exitCode === null && child.signalCode === null) {
            const exited = new Promise(resolve => child.once('exit', resolve));
            child.kill();
            await exited;
        }
    });
    const f = fixture(t);
    const binary = path.join(f.old, 'BookManager.exe');
    fs.copyFileSync(path.join(process.env.SystemRoot, 'System32', 'cmd.exe'), binary);
    child = spawn(binary, ['/d', '/q', '/c', 'echo READY & set /p input='], { windowsHide: true, stdio: 'pipe' });
    await new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error('Fixture process did not start')), 5000);
        child.once('error', error => { clearTimeout(timer); reject(error); });
        child.stdout.once('data', () => { clearTimeout(timer); resolve(); });
        child.once('exit', () => { clearTimeout(timer); reject(new Error('Fixture process exited early')); });
    });
    assert.equal((await runCleanup(f)).removed, 0);
    assert.equal(fs.existsSync(path.join(f.old, 'resources', 'app.asar')), true);
    const exited = new Promise(resolve => child.once('exit', resolve));
    child.stdin.end('done\r\n');
    await exited;
    assert.equal((await runCleanup(f)).removed, 1);
});
