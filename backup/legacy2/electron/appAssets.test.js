import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const projectRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const require = createRequire(import.meta.url);
const { createSingleFileZip } = require('./zipWindowsPortable.cjs');
const afterPackHook = require('./afterPack.cjs');
const { Arch } = require('builder-util');
const { getFileMatchers } = require('app-builder-lib/out/fileMatcher');
const packageConfig = JSON.parse(
    fs.readFileSync(path.join(projectRoot, 'package.json'), 'utf8'),
);

function readPngSize(filePath) {
    const data = fs.readFileSync(filePath);
    assert.deepEqual([...data.subarray(1, 4)], [80, 78, 71]);
    return {
        width: data.readUInt32BE(16),
        height: data.readUInt32BE(20),
    };
}

function readZipEntryNames(filePath) {
    const signature = Buffer.from([0x50, 0x4b, 0x01, 0x02]);
    const data = fs.readFileSync(filePath);
    const names = [];
    let offset = 0;
    while ((offset = data.indexOf(signature, offset)) !== -1) {
        const nameLength = data.readUInt16LE(offset + 28);
        const extraLength = data.readUInt16LE(offset + 30);
        const commentLength = data.readUInt16LE(offset + 32);
        const nameStart = offset + 46;
        names.push(data.toString('utf8', nameStart, nameStart + nameLength));
        offset = nameStart + nameLength + extraLength + commentLength;
    }
    return names;
}

function createSevenZipFixture(projectDir, platform, arch) {
    const packagePath = path.join(projectDir, 'node_modules', '7zip-bin-full');
    const sourceDir = path.join(packagePath, platform, arch);
    const binaries = platform === 'win' ? ['7z.exe', '7z.dll'] : ['7zz'];
    fs.mkdirSync(sourceDir, { recursive: true });
    for (const fileName of [...binaries, 'License.txt']) {
        const sourcePath = path.join(sourceDir, fileName);
        fs.writeFileSync(sourcePath, `${platform}/${arch}/${fileName}`);
        fs.chmodSync(sourcePath, 0o644);
    }
    fs.writeFileSync(path.join(packagePath, 'LICENSE.txt'), 'package license');
}

test('macOS 고해상도 앱 아이콘은 1024px 정사각형이다', () => {
    const iconPath = path.join(projectRoot, packageConfig.build.mac.icon);
    assert.deepEqual(readPngSize(iconPath), { width: 1024, height: 1024 });
});

test('macOS 배포본은 고정 파일명의 universal ZIP이다', () => {
    assert.deepEqual(packageConfig.build.mac.target, [{
        target: 'zip',
        arch: ['universal'],
    }]);
    assert.equal(
        packageConfig.build.mac.artifactName,
        'BookManager-mac.${ext}',
    );
});

test('macOS 배포본은 Developer ID 서명과 공증 설정을 사용한다', () => {
    assert.equal(packageConfig.devDependencies['@electron/notarize'], '^2.2.1');
    assert.equal(packageConfig.build.afterSign, 'electron/notarize.cjs');
    assert.equal(packageConfig.build.mac.hardenedRuntime, true);
    assert.equal(packageConfig.build.mac.gatekeeperAssess, false);
    assert.equal(
        packageConfig.build.mac.x64ArchFiles,
        'Contents/Resources/bin/mac/universal/file-association-helper',
    );
    assert.equal(packageConfig.build.mac.entitlements, 'electron/entitlements.mac.plist');
    assert.equal(packageConfig.build.mac.entitlementsInherit, 'electron/entitlements.mac.plist');

    const entitlements = fs.readFileSync(path.join(projectRoot, 'electron', 'entitlements.mac.plist'), 'utf8');
    const notarizeSource = fs.readFileSync(path.join(projectRoot, 'electron', 'notarize.cjs'), 'utf8');

    assert.match(entitlements, /com\.apple\.security\.cs\.allow-jit/);
    assert.match(entitlements, /com\.apple\.security\.cs\.disable-library-validation/);
    assert.match(notarizeSource, /@electron\/notarize/);
    assert.match(notarizeSource, /APPLE_API_KEY/);
    assert.match(notarizeSource, /APPLE_APP_SPECIFIC_PASSWORD/);
    assert.match(notarizeSource, /APPLE_KEYCHAIN_PROFILE/);
});

test('배포본은 RAR를 지원하는 full 7-Zip 리소스를 포함한다', () => {
    assert.equal(packageConfig.devDependencies['7zip-bin'], '^5.2.0');
    assert.equal(packageConfig.devDependencies['7zip-bin-full'], '26.5.1');
    assert.equal(packageConfig.build.afterPack, 'electron/afterPack.cjs');
    assert.deepEqual(afterPackHook.MAC_SEVEN_ZIP_RELATIVE_PATHS, [
        path.join('Contents', 'Resources', 'bin', 'mac', 'x64', '7zz'),
        path.join('Contents', 'Resources', 'bin', 'mac', 'arm64', '7zz'),
    ]);
    assert.equal(
        afterPackHook.MAC_FILE_ASSOCIATION_HELPER_RELATIVE_PATH,
        path.join('Contents', 'Resources', 'bin', 'mac', 'universal', 'file-association-helper'),
    );
});

test('macOS full 7-Zip 패키지는 x64와 arm64를 모두 포함한 universal 바이너리다', () => {
    for (const arch of ['x64', 'arm64']) {
        const binary = fs.readFileSync(path.join(projectRoot, 'node_modules', '7zip-bin-full', 'mac', arch, '7zz'));
        assert.equal(binary.readUInt32BE(0), 0xcafebabe);
        const architectureCount = binary.readUInt32BE(4);
        const cpuTypes = Array.from({ length: architectureCount }, (_, index) => binary.readUInt32BE(8 + index * 20));
        assert.ok(cpuTypes.includes(0x01000007), 'x86_64 architecture is required');
        assert.ok(cpuTypes.includes(0x0100000c), 'arm64 architecture is required');
    }
});

test('macOS 배포본은 지원 확장자와 코믹 UTI를 선언한다', () => {
    const declaredExtensions = packageConfig.build.fileAssociations
        .flatMap(association => association.ext)
        .sort();
    assert.deepEqual(declaredExtensions, [
        '3gp', '7z', 'aac', 'aif', 'aiff', 'amr', 'caf', 'cb7', 'cbr', 'cbz',
        'epub', 'flac', 'log', 'm4a', 'm4b', 'md', 'mp3', 'oga', 'ogg', 'opus',
        'pdf', 'rar', 'text', 'txt', 'wav', 'wave', 'webm', 'zip',
    ]);
    assert.deepEqual(
        packageConfig.build.mac.extendInfo.UTExportedTypeDeclarations
            .map(declaration => declaration.UTTypeTagSpecification['public.filename-extension'][0])
            .sort(),
        ['cb7', 'cbr', 'cbz'],
    );
});

test('Supertonic ONNX 런타임과 제3자 고지는 배포본에 포함한다', () => {
    assert.equal(packageConfig.dependencies['onnxruntime-node'], '1.22.0');
    assert.deepEqual(packageConfig.build.asarUnpack, ['node_modules/onnxruntime-node/**/*']);
    assert.ok(packageConfig.build.files.includes('THIRD_PARTY_NOTICES.md'));
    assert.equal(fs.existsSync(path.join(projectRoot, 'THIRD_PARTY_NOTICES.md')), true);
});

test('macOS 커서 보정 모듈은 macOS 배포본에만 포함한다', () => {
    assert.equal(packageConfig.build.beforePack, 'electron/beforePack.cjs');
    const binary = 'electron/native/build/MacCursorCompat.node';
    assert.deepEqual(packageConfig.build.mac.asarUnpack, [binary]);
    const fileStat = { isDirectory: () => false };
    for (const platform of ['mac', 'win', 'linux']) {
        const matchers = getFileMatchers(packageConfig.build, 'files', path.join(projectRoot, 'dist-electron'), {
            defaultSrc: projectRoot,
            customBuildOptions: packageConfig.build[platform],
            globalOutDir: path.join(projectRoot, 'dist-electron'),
            macroExpander: value => value,
        });
        const filter = matchers.find(matcher => matcher.from === projectRoot).createFilter();
        assert.equal(filter(path.join(projectRoot, binary), fileStat), platform === 'mac', platform);
        for (const file of ['MacCursorCompat.build.json', '.MacCursorCompat-arm64-123.node']) {
            assert.equal(filter(path.join(projectRoot, 'electron', 'native', 'build', file), fileStat), false, `${platform}/${file}`);
        }
    }
});

test('macOS universal afterPack은 full 7-Zip과 라이선스를 복사하고 실행 권한을 보정한다', async () => {
    const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-afterpack-'));
    try {
        const projectDir = path.join(tempDir, 'project');
        const appOutDir = path.join(tempDir, 'out');
        const appRoot = path.join(appOutDir, 'BookManager.app');
        for (const arch of ['x64', 'arm64']) {
            createSevenZipFixture(projectDir, 'mac', arch);
        }
        const helperPath = path.join(
            appRoot,
            afterPackHook.MAC_FILE_ASSOCIATION_HELPER_RELATIVE_PATH,
        );
        fs.mkdirSync(path.dirname(helperPath), { recursive: true });
        fs.writeFileSync(helperPath, 'file association helper');
        fs.chmodSync(helperPath, 0o644);

        await afterPackHook.afterPack({
            electronPlatformName: 'darwin',
            arch: Arch.universal,
            appOutDir,
            packager: {
                projectDir,
                appInfo: {
                    productFilename: 'BookManager',
                },
            },
        });

        for (const relativePath of afterPackHook.MAC_SEVEN_ZIP_RELATIVE_PATHS) {
            const destinationPath = path.join(appRoot, relativePath);
            const arch = path.basename(path.dirname(relativePath));
            const mode = fs.statSync(destinationPath).mode;
            assert.equal(fs.readFileSync(destinationPath, 'utf8'), `mac/${arch}/7zz`);
            assert.equal((mode & 0o111) !== 0, true);
            assert.equal(fs.readFileSync(path.join(path.dirname(destinationPath), 'License.txt'), 'utf8'), `mac/${arch}/License.txt`);
            assert.equal(fs.readFileSync(path.join(path.dirname(destinationPath), '7zip-bin-full-LICENSE.txt'), 'utf8'), 'package license');
        }
        assert.equal((fs.statSync(helperPath).mode & 0o111) !== 0, true);
    } finally {
        fs.rmSync(tempDir, { recursive: true, force: true });
    }
});

test('macOS universal 임시 앱 afterPack에서는 full 7-Zip을 복사하지 않는다', async () => {
    const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-afterpack-temp-'));
    try {
        await afterPackHook.afterPack({
            electronPlatformName: 'darwin',
            arch: Arch.x64,
            appOutDir: path.join(tempDir, 'mac-universal-x64-temp'),
            packager: {
                projectDir: tempDir,
                appInfo: {
                    productFilename: 'BookManager',
                },
            },
        });
    } finally {
        fs.rmSync(tempDir, { recursive: true, force: true });
    }
});

test('afterPack은 대상 플랫폼과 아키텍처의 full 7-Zip 파일만 복사한다', async t => {
    for (const [electronPlatformName, platform, arch] of [
        ['darwin', 'mac', 'x64'],
        ['darwin', 'mac', 'arm64'],
        ['win32', 'win', 'x64'],
        ['linux', 'linux', 'x64'],
        ['linux', 'linux', 'arm64'],
    ]) {
        await t.test(`${platform}/${arch}`, async () => {
            const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-afterpack-target-'));
            try {
                const projectDir = path.join(tempDir, 'project');
                const appOutDir = path.join(tempDir, 'out');
                for (const sourcePlatform of ['mac', 'win', 'linux']) {
                    for (const sourceArch of ['x64', 'arm64']) createSevenZipFixture(projectDir, sourcePlatform, sourceArch);
                }
                const resourcesPath = electronPlatformName === 'darwin'
                    ? path.join(appOutDir, 'BookManager.app', 'Contents', 'Resources')
                    : path.join(appOutDir, 'resources');
                if (electronPlatformName === 'darwin') {
                    const helperPath = path.join(appOutDir, 'BookManager.app', afterPackHook.MAC_FILE_ASSOCIATION_HELPER_RELATIVE_PATH);
                    fs.mkdirSync(path.dirname(helperPath), { recursive: true });
                    fs.writeFileSync(helperPath, 'file association helper');
                }
                await afterPackHook.afterPack({
                    electronPlatformName,
                    arch: Arch[arch],
                    appOutDir,
                    packager: { projectDir, appInfo: { productFilename: 'BookManager' } },
                });
                assert.deepEqual(fs.readdirSync(path.join(resourcesPath, 'bin')), [platform]);
                assert.deepEqual(fs.readdirSync(path.join(resourcesPath, 'bin', platform)).filter(name => name !== 'universal'), [arch]);
                const destinationDir = path.join(resourcesPath, 'bin', platform, arch);
                const binaries = platform === 'win' ? ['7z.exe', '7z.dll'] : ['7zz'];
                assert.deepEqual(fs.readdirSync(destinationDir).sort(), [...binaries, 'License.txt', '7zip-bin-full-LICENSE.txt'].sort());
                for (const binary of binaries) {
                    assert.equal(fs.readFileSync(path.join(destinationDir, binary), 'utf8'), `${platform}/${arch}/${binary}`);
                    if (platform !== 'win') assert.notEqual(fs.statSync(path.join(destinationDir, binary)).mode & 0o111, 0);
                }
            } finally {
                fs.rmSync(tempDir, { recursive: true, force: true });
            }
        });
    }
});

test('afterPack은 필요한 7-Zip DLL이나 라이선스가 없으면 배포를 중단한다', async t => {
    for (const missingFile of ['7z.dll', 'License.txt']) {
        await t.test(missingFile, async () => {
            const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-afterpack-missing-'));
            try {
                createSevenZipFixture(tempDir, 'win', 'x64');
                fs.unlinkSync(path.join(tempDir, 'node_modules', '7zip-bin-full', 'win', 'x64', missingFile));
                await assert.rejects(afterPackHook.afterPack({
                    electronPlatformName: 'win32',
                    arch: Arch.x64,
                    appOutDir: path.join(tempDir, 'out'),
                    packager: { projectDir: tempDir },
                }), error => error.message.includes('Missing bundled 7-Zip resource') && error.message.endsWith(missingFile));
            } finally {
                fs.rmSync(tempDir, { recursive: true, force: true });
            }
        });
    }
});

test('Windows 배포본은 portable exe를 단일 파일 ZIP으로 감싼다', () => {
    assert.deepEqual(packageConfig.build.win.target, [{
        target: 'portable',
        arch: ['x64'],
    }]);
    assert.equal(
        packageConfig.build.win.artifactName,
        'BookManager.exe',
    );
    assert.equal(packageConfig.build.win.signAndEditExecutable, true);
    assert.equal(packageConfig.build.afterAllArtifactBuild, 'electron/zipWindowsPortable.cjs');
    assert.equal(packageConfig.build.portable.splashImage, 'electron/portable/splash.bmp');
});

test('Windows 배포 ZIP에는 BookManager.exe만 포함한다', () => {
    const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-zip-'));
    try {
        const exePath = path.join(tempDir, 'BookManager.exe');
        const zipPath = path.join(tempDir, 'BookManager-win.zip');
        fs.writeFileSync(exePath, 'portable executable placeholder');
        createSingleFileZip(exePath, zipPath, 'BookManager.exe');

        assert.deepEqual(readZipEntryNames(zipPath), ['BookManager.exe']);
    } finally {
        fs.rmSync(tempDir, { recursive: true, force: true });
    }
});

test('Windows 빌드와 런타임은 ICO 앱 아이콘을 사용한다', () => {
    const iconPath = path.join(projectRoot, packageConfig.build.win.icon);
    const data = fs.readFileSync(iconPath);

    assert.equal(data.readUInt16LE(0), 0);
    assert.equal(data.readUInt16LE(2), 1);
    assert.equal(path.extname(iconPath), '.ico');
    assert.equal(packageConfig.build.win.signAndEditExecutable, true);
});

test('앱 번들 이름과 식별자는 BookManager 정책을 사용한다', () => {
    assert.equal(packageConfig.build.productName, 'BookManager');
    assert.equal(packageConfig.build.executableName, 'BookManager');
    assert.equal(packageConfig.build.appId, 'com.bookmanager.app');
});

test('Electron 메인 프로세스가 직접 import하는 src 모듈은 app.asar 패키징 대상에 포함한다', () => {
    const utilsFileSet = packageConfig.build.files.find(item => (
        typeof item === 'object'
        && item.from === 'src/utils'
        && item.to === 'src/utils'
    ));
    const metadataFileSet = packageConfig.build.files.find(item => (
        typeof item === 'object'
        && item.from === 'src/metadata'
        && item.to === 'src/metadata'
    ));
    const folderTagFileSet = packageConfig.build.files.find(item => (
        typeof item === 'object'
        && item.from === 'src'
        && item.to === 'src'
    ));

    assert.ok(utilsFileSet);
    assert.equal(utilsFileSet.filter.includes('i18n.js'), true);
    assert.equal(utilsFileSet.filter.includes('i18nData.js'), true);
    assert.equal(utilsFileSet.filter.includes('folderUtils.js'), true);
    assert.ok(metadataFileSet);
    assert.equal(metadataFileSet.filter.includes('metadataTypes.js'), true);
    assert.ok(folderTagFileSet);
    assert.equal(folderTagFileSet.filter.includes('folderTagFilter.js'), true);
    assert.equal(folderTagFileSet.filter.includes('authorCatalog.js'), true);
    assert.equal(folderTagFileSet.filter.includes('folderCharacterIndex.js'), true);
    assert.equal(folderTagFileSet.filter.includes('missingVolumesPolicy.js'), true);
    assert.equal(folderTagFileSet.filter.includes('motionPolicy.js'), true);
});

test('Electron 진입점은 콘솔 파이프 가드를 먼저 설치한다', () => {
    assert.equal(packageConfig.main, 'electron/bootstrap.js');

    const bootstrapSource = fs.readFileSync(path.join(projectRoot, 'electron', 'bootstrap.js'), 'utf8');

    assert.match(bootstrapSource, /installConsolePipeGuard\(\)/);
    assert.match(bootstrapSource, /await import\('\.\/main\.js'\)/);
});

test('Node 테스트는 Electron ABI를 유지한 런타임에서 실행한다', () => {
    const testRunnerSource = fs.readFileSync(path.join(projectRoot, 'electron', 'runNodeTests.cjs'), 'utf8');
    const testPreloadSource = fs.readFileSync(
        path.join(projectRoot, 'electron', 'testElectronPackagePreload.cjs'),
        'utf8',
    );

    assert.equal(packageConfig.scripts.test, 'node electron/runNodeTests.cjs');
    assert.equal(packageConfig.scripts['node:rebuild'], undefined);
    assert.equal(packageConfig.scripts.postinstall, 'electron-builder install-app-deps');
    assert.match(packageConfig.scripts['electron:rebuild'], /electron-builder install-app-deps/);
    assert.match(testRunnerSource, /const electronCommand = require\('electron'\)/);
    assert.match(testRunnerSource, /ELECTRON_RUN_AS_NODE: '1'/);
    assert.match(testRunnerSource, /new Database\(':memory:'\)/);
    assert.match(testRunnerSource, /if \(!electronNativeDependenciesAreReady\(\)\)/);
    assert.match(testRunnerSource, /run\(npmCommand, \['run', 'electron:rebuild'\]\)/);
    assert.doesNotMatch(testRunnerSource, /\['run', 'node:rebuild'\]/);
    assert.match(
        testRunnerSource,
        /\['--require', testElectronPackagePreloadPath, '--test', \.\.\.testArgs\]/,
    );
    assert.match(testPreloadSource, /require\(require\.resolve\('electron'\)\)/);
    assert.match(testPreloadSource, /request === 'electron'/);
    assert.match(testPreloadSource, /Reflect\.apply\(originalLoad/);
});

test('Electron 개발 실행은 ELECTRON_RUN_AS_NODE를 제거한 런처를 사용한다', () => {
    const devScript = packageConfig.scripts['electron:dev'];
    const rebuildDevScript = packageConfig.scripts['electron:dev:rebuild'];
    const unsafeDevScript = packageConfig.scripts['electron:dev:unsafe'];
    const unsafeRebuildDevScript = packageConfig.scripts['electron:dev:unsafe:rebuild'];
    const devRunnerSource = fs.readFileSync(path.join(projectRoot, 'electron', 'runElectronDev.cjs'), 'utf8');
    const launcherSource = fs.readFileSync(path.join(projectRoot, 'electron', 'launchElectronDev.cjs'), 'utf8');
    const fastDevScript = packageConfig.scripts['electron:dev:fast'];
    const watchLauncherSource = fs.readFileSync(path.join(projectRoot, 'electron', 'launchElectronWatch.cjs'), 'utf8');
    const mainSource = fs.readFileSync(path.join(projectRoot, 'electron', 'main.js'), 'utf8');

    assert.doesNotMatch(devScript, /npm run electron:rebuild/);
    assert.match(devScript, /node electron\/runElectronDev\.cjs --dist-watch/);
    assert.doesNotMatch(devScript, /wait-on/);
    assert.doesNotMatch(devScript, /&& electron \. --dev/);
    assert.match(rebuildDevScript, /npm run electron:rebuild/);
    assert.match(rebuildDevScript, /npm run electron:dev/);
    assert.match(unsafeDevScript, /node electron\/runElectronDev\.cjs --dist-watch --unsafe-dev-node/);
    assert.doesNotMatch(unsafeDevScript, /wait-on/);
    assert.doesNotMatch(unsafeDevScript, /npm run electron:rebuild/);
    assert.match(unsafeRebuildDevScript, /npm run electron:rebuild/);
    assert.match(unsafeRebuildDevScript, /npm run electron:dev:unsafe/);
    assert.match(devRunnerSource, /useDistWatch/);
    assert.match(devRunnerSource, /startDistWatch/);
    assert.match(devRunnerSource, /build\(\{/);
    assert.match(devRunnerSource, /BOOKMANAGER_DEV_LOAD_DIST/);
    assert.match(devRunnerSource, /restartElectron/);
    assert.match(devRunnerSource, /closeBuildWatcher/);
    assert.match(devRunnerSource, /fs\.watch\(electronSourceDir,\s*\{\s*recursive:\s*true\s*\}/);
    assert.match(devRunnerSource, /isElectronRuntimeSource/);
    assert.match(devRunnerSource, /scheduleElectronRestart/);
    assert.match(devRunnerSource, /closeElectronSourceWatcher/);
    assert.match(devRunnerSource, /electronSourceWatcher\.on\('error'/);
    assert.match(devRunnerSource, /createServer/);
    assert.match(devRunnerSource, /await viteServer\.listen\(\)/);
    assert.match(devRunnerSource, /viteServer\.printUrls\(\)/);
    assert.match(devRunnerSource, /strictPort:\s*false/);
    assert.match(devRunnerSource, /Cache-Control':\s*'no-store'/);
    assert.match(devRunnerSource, /resolveActiveDevServerUrl/);
    assert.match(devRunnerSource, /BOOKMANAGER_DEV_SERVER_URL:\s*activeDevServerUrl\.href/);
    assert.match(devRunnerSource, /stopExistingDevElectronInstances/);
    assert.match(devRunnerSource, /BOOKMANAGER_DEV_ELECTRON_PATH/);
    assert.match(devRunnerSource, /Get-CimInstance Win32_Process/);
    assert.match(devRunnerSource, /taskkill\.exe/);
    assert.match(devRunnerSource, /await server\.close\(\)/);
    assert.doesNotMatch(devRunnerSource, /http\.get\(devServerUrl/);
    assert.doesNotMatch(devRunnerSource, /shell:\s*process\.platform === 'win32'/);
    assert.match(devRunnerSource, /startElectron\(\)/);
    assert.match(devRunnerSource, /launchElectronDev\.cjs/);
    assert.match(launcherSource, /delete env\.ELECTRON_RUN_AS_NODE/);
    assert.match(launcherSource, /BOOKMANAGER_DEV_SERVER_URL/);
    assert.match(launcherSource, /BOOKMANAGER_UNSAFE_DEV_NODE/);
    assert.match(launcherSource, /electronArgs = \['\.',\s*'--dev'\]/);
    assert.match(launcherSource, /electronArgs\.push\('--unsafe-dev-node'\)/);
    assert.match(launcherSource, /spawn\(electron,\s*electronArgs/);
    assert.match(launcherSource, /process\.on\('SIGINT',\s*\(\)\s*=>\s*shutdown\('SIGINT'\)\)/);
    assert.match(launcherSource, /process\.on\('SIGTERM',\s*\(\)\s*=>\s*shutdown\('SIGTERM'\)\)/);
    assert.match(launcherSource, /child\.kill\(signal\)/);
    assert.match(mainSource, /useUnsafeDevNodeIntegration = isDev/);
    assert.match(mainSource, /BOOKMANAGER_DEV_LOAD_DIST/);
    assert.match(mainSource, /useDevServer/);
    assert.match(mainSource, /DEV_SERVER_URL/);
    assert.match(mainSource, /loadURL\(DEV_SERVER_URL\)/);
    assert.match(mainSource, /loadFile\(DIST_INDEX_PATH\)/);
    assert.match(mainSource, /Main window loaded\./);
    assert.match(mainSource, /mainWindow\.show\(\)/);
    assert.match(mainSource, /mainWindow\.focus\(\)/);
    assert.match(mainSource, /contextIsolation:\s*!useUnsafeDevNodeIntegration/);
    assert.match(mainSource, /nodeIntegration:\s*useUnsafeDevNodeIntegration/);
    assert.match(fastDevScript, /vite build --watch/);
    assert.match(fastDevScript, /node electron\/launchElectronWatch\.cjs/);
    assert.match(watchLauncherSource, /delete env\.ELECTRON_RUN_AS_NODE/);
    assert.match(watchLauncherSource, /BOOKMANAGER_DEV_LOAD_DIST/);
    assert.match(watchLauncherSource, /fs\.watch\(distDir,\s*\{\s*recursive:\s*true\s*\}/);
    assert.match(watchLauncherSource, /spawn\(electron,\s*\['\.',\s*'--dev'\]/);
});

test('macOS 메뉴 막대 아이콘은 32px 템플릿을 2배율로 읽어 16pt로 표시한다', () => {
    const mainSource = fs.readFileSync(path.join(projectRoot, 'electron', 'main.js'), 'utf8');
    const template = path.join(projectRoot, 'src', 'images', 'trayTemplate@2x.png');

    assert.deepEqual(readPngSize(template), { width: 32, height: 32 });
    assert.match(mainSource, /getResourcePath\('src',\s*'images',\s*'trayTemplate@2x\.png'\)/);
    assert.match(mainSource, /nativeImage\.createFromBuffer\(fs\.readFileSync\(template\),\s*\{\s*scaleFactor:\s*2\s*\}\)/);
    assert.match(mainSource, /trayIcon\.setTemplateImage\(true\)/);
    assert.match(mainSource, /new Tray\(trayIcon\)/);
});

test('저장된 썸네일은 제한된 전용 프로토콜로 제공한다', () => {
    const mainSource = fs.readFileSync(path.join(projectRoot, 'electron', 'main.js'), 'utf8');
    const bootstrapSource = fs.readFileSync(path.join(projectRoot, 'electron', 'bootstrap.js'), 'utf8');

    assert.match(bootstrapSource, /protocol\.registerSchemesAsPrivileged/);
    assert.match(mainSource, /protocol\.handle\('bookmanager-thumbnail'/);
    assert.match(mainSource, /resolveThumbnailDir\(getExecutableDir\(\)\)/);
    assert.match(mainSource, /path\.basename\(requestedName\) !== requestedName/);
});

test('렌더러 CSP는 전용 썸네일 프로토콜 이미지를 허용한다', () => {
    const indexSource = fs.readFileSync(path.join(projectRoot, 'index.html'), 'utf8');

    assert.match(indexSource, /script-src[^;]*'unsafe-inline'/);
    assert.match(indexSource, /connect-src[^;]*ws:\/\/127\.0\.0\.1:\*/);
    assert.match(indexSource, /connect-src[^;]*ws:\/\/localhost:\*/);
    assert.match(indexSource, /img-src[^;]*bookmanager-thumbnail:/);
    assert.match(indexSource, /img-src[^;]*bookmanager-comic:/);
    assert.match(indexSource, /img-src[^;]*bookmanager-document:/);
});
