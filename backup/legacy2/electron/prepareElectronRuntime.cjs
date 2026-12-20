const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const { spawnSync } = require('node:child_process');

const RUNTIME_VERSION = 1;

function sourceStat(filePath) {
    const stat = fs.statSync(filePath);
    return { size: stat.size, mtimeMs: stat.mtimeMs, ctimeMs: stat.ctimeMs, ino: stat.ino };
}

function prepareElectronRuntime({
    electronPath = require('electron'),
    platform = process.platform,
    electronVersion,
    cacheRoot = path.join(__dirname, '..', '.cache', 'electron-runtime'),
    run = spawnSync,
} = {}) {
    if (platform !== 'darwin') return electronPath;

    const sourceExecutable = fs.realpathSync(electronPath);
    const sourceBundle = path.dirname(path.dirname(path.dirname(sourceExecutable)));
    const sourcePlist = path.join(sourceBundle, 'Contents', 'Info.plist');
    const fingerprint = crypto.createHash('sha256').update(JSON.stringify({
        runtimeVersion: RUNTIME_VERSION,
        sourceExecutable,
        electronVersion: electronVersion || require('electron/package.json').version,
        executable: sourceStat(sourceExecutable),
        plist: sourceStat(sourcePlist),
    })).digest('hex');
    const bundlePath = path.join(cacheRoot, 'BookManager.app');
    const executablePath = path.join(bundlePath, 'Contents', 'MacOS', path.basename(sourceExecutable));
    const manifestPath = path.join(cacheRoot, 'runtime.json');

    try {
        if (JSON.parse(fs.readFileSync(manifestPath, 'utf8')).fingerprint === fingerprint
            && fs.statSync(executablePath).size > 0
            && fs.statSync(path.join(bundlePath, 'Contents', 'Info.plist')).size > 0) {
            return executablePath;
        }
    } catch {
        // Missing or incomplete copies are prepared again before launch.
    }

    function execute(command, args) {
        const result = run(command, args, { encoding: 'utf8', timeout: 60000 });
        if (result.error || result.status !== 0) {
            const details = result.error?.message || result.stderr?.trim() || result.signal || `exit code ${result.status}`;
            throw new Error(`Could not prepare the BookManager development runtime: ${details}`);
        }
    }

    fs.mkdirSync(cacheRoot, { recursive: true });
    const stagingRoot = fs.mkdtempSync(path.join(cacheRoot, '.prepare-'));
    const stagingBundle = path.join(stagingRoot, 'BookManager.app');
    try {
        fs.cpSync(sourceBundle, stagingBundle, {
            recursive: true,
            verbatimSymlinks: true,
            mode: fs.constants.COPYFILE_FICLONE,
        });
        const plistPath = path.join(stagingBundle, 'Contents', 'Info.plist');
        for (const [key, value] of Object.entries({
            CFBundleDisplayName: 'BookManager',
            CFBundleName: 'BookManager',
            CFBundleIdentifier: 'com.bookmanager.app.dev',
        })) {
            execute('/usr/bin/plutil', ['-replace', key, '-string', value, plistPath]);
        }
        // npm's Electron archive can contain framework signatures without resource seals.
        execute('/usr/bin/codesign', [
            '--force', '--deep', '--sign', '-', '--preserve-metadata=entitlements,flags,runtime',
            '--timestamp=none', stagingBundle,
        ]);
        execute('/usr/bin/codesign', ['--verify', '--deep', '--strict', stagingBundle]);

        fs.rmSync(manifestPath, { force: true });
        fs.rmSync(bundlePath, { recursive: true, force: true });
        fs.renameSync(stagingBundle, bundlePath);
        fs.writeFileSync(manifestPath, JSON.stringify({ fingerprint }));
        return executablePath;
    } finally {
        fs.rmSync(stagingRoot, { recursive: true, force: true });
    }
}

module.exports = { prepareElectronRuntime };
