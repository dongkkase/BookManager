import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { prepareElectronRuntime } from './prepareElectronRuntime.cjs';

function createFixture(t) {
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-runtime-'));
    t.after(() => fs.rmSync(directory, { recursive: true, force: true }));
    const bundle = path.join(directory, 'source', 'Electron.app');
    const electronPath = path.join(bundle, 'Contents', 'MacOS', 'Electron');
    const plistPath = path.join(bundle, 'Contents', 'Info.plist');
    fs.mkdirSync(path.dirname(electronPath), { recursive: true });
    fs.writeFileSync(electronPath, 'electron executable');
    fs.writeFileSync(plistPath, `<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleDisplayName</key><string>Electron</string>
<key>CFBundleName</key><string>Electron</string>
<key>CFBundleIdentifier</key><string>com.github.Electron</string>
<key>CFBundleExecutable</key><string>Electron</string>
</dict></plist>`);
    const versions = path.join(bundle, 'Contents', 'Frameworks', 'Sample.framework', 'Versions');
    fs.mkdirSync(path.join(versions, 'A'), { recursive: true });
    fs.writeFileSync(path.join(versions, 'A', 'resource'), 'framework resource');
    if (process.platform !== 'win32') fs.symlinkSync('A', path.join(versions, 'Current'));
    const calls = [];
    const options = {
        electronPath,
        electronVersion: '28.3.3',
        platform: 'darwin',
        cacheRoot: path.join(directory, 'cache'),
        run(command, args) {
            calls.push({ command, args });
            if (command === '/usr/bin/plutil') {
                const [, key, , value, target] = args;
                const source = fs.readFileSync(target, 'utf8');
                fs.writeFileSync(target, source.replace(
                    new RegExp(`(<key>${key}</key>\\s*<string>)[^<]*(</string>)`),
                    `$1${value}$2`,
                ));
            }
            return { status: 0 };
        },
    };
    return { directory, electronPath, plistPath, calls, options };
}

test('macOS 개발 복사본에 앱 표시 이름을 적용하고 원본과 실행 파일 이름을 보존한다', t => {
    const fixture = createFixture(t);
    const originalPlist = fs.readFileSync(fixture.plistPath, 'utf8');
    const executablePath = prepareElectronRuntime(fixture.options);
    const bundle = path.dirname(path.dirname(path.dirname(executablePath)));
    const plist = fs.readFileSync(path.join(bundle, 'Contents', 'Info.plist'), 'utf8');

    assert.equal(path.basename(bundle), 'BookManager.app');
    assert.equal(path.basename(executablePath), 'Electron');
    assert.match(plist, /<key>CFBundleDisplayName<\/key><string>BookManager<\/string>/);
    assert.match(plist, /<key>CFBundleName<\/key><string>BookManager<\/string>/);
    assert.match(plist, /<key>CFBundleIdentifier<\/key><string>com\.bookmanager\.app\.dev<\/string>/);
    assert.match(plist, /<key>CFBundleExecutable<\/key><string>Electron<\/string>/);
    assert.equal(fs.readFileSync(fixture.plistPath, 'utf8'), originalPlist);
    assert.equal(fs.readFileSync(executablePath, 'utf8'), fs.readFileSync(fixture.electronPath, 'utf8'));
    if (process.platform !== 'win32') {
        assert.equal(fs.readlinkSync(path.join(bundle, 'Contents', 'Frameworks', 'Sample.framework', 'Versions', 'Current')), 'A');
        assert.equal(fs.readFileSync(path.join(bundle, 'Contents', 'Frameworks', 'Sample.framework', 'Versions', 'Current', 'resource'), 'utf8'), 'framework resource');
    }
    assert.equal(fixture.calls.at(-2).command, '/usr/bin/codesign');
    assert.ok(fixture.calls.at(-2).args.includes('--sign'));
    assert.deepEqual(fixture.calls.at(-1).args.slice(0, 3), ['--verify', '--deep', '--strict']);
});

test('동일한 Electron 복사본은 재사용하고 원본과 버전이 바뀌면 다시 준비한다', t => {
    const fixture = createFixture(t);
    const first = prepareElectronRuntime(fixture.options);
    const preparationCalls = fixture.calls.length;
    assert.equal(prepareElectronRuntime(fixture.options), first);
    assert.equal(fixture.calls.length, preparationCalls);

    fs.appendFileSync(fixture.electronPath, ' updated');
    assert.equal(prepareElectronRuntime(fixture.options), first);
    assert.equal(fixture.calls.length, preparationCalls * 2);
    assert.equal(fs.readFileSync(first, 'utf8'), 'electron executable updated');

    prepareElectronRuntime({ ...fixture.options, electronVersion: '29.0.0' });
    assert.equal(fixture.calls.length, preparationCalls * 3);
    fs.appendFileSync(fixture.plistPath, '\n');
    prepareElectronRuntime({ ...fixture.options, electronVersion: '29.0.0' });
    assert.equal(fixture.calls.length, preparationCalls * 4);
});

test('복사본 실행 파일이 없으면 캐시 기록이 있어도 다시 준비한다', t => {
    const fixture = createFixture(t);
    const executablePath = prepareElectronRuntime(fixture.options);
    const preparationCalls = fixture.calls.length;
    fs.unlinkSync(executablePath);
    prepareElectronRuntime(fixture.options);
    assert.equal(fixture.calls.length, preparationCalls * 2);
    assert.ok(fs.existsSync(executablePath));
});

test('이름 설정 또는 서명 검증 실패 후 불완전 복사본을 재사용하지 않는다', t => {
    for (const failedStep of ['-replace', '--force', '--verify']) {
        const fixture = createFixture(t);
        assert.throws(() => prepareElectronRuntime({
            ...fixture.options,
            run(command, args, options) {
                if (args[0] === failedStep) return { status: 1, stderr: 'fixture failure' };
                return fixture.options.run(command, args, options);
            },
        }), /fixture failure/);
        assert.deepEqual(fs.readdirSync(fixture.options.cacheRoot), []);
        const executablePath = prepareElectronRuntime(fixture.options);
        assert.ok(fs.existsSync(executablePath));
        assert.ok(fs.existsSync(path.join(fixture.options.cacheRoot, 'runtime.json')));
    }
});

test('다른 운영체제는 파일이나 서명 명령에 접근하지 않고 원래 Electron 경로를 반환한다', () => {
    for (const platform of ['win32', 'linux']) {
        const electronPath = `/nonexistent/${platform}/electron`;
        assert.equal(prepareElectronRuntime({
            platform,
            electronPath,
            run() { assert.fail('No preparation process should run.'); },
        }), electronPath);
    }
});
