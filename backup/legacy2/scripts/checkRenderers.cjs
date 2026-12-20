const { spawnSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const root = path.resolve(__dirname, '..');
const toolsOnly = process.argv.includes('--tools');
const requested = process.argv.slice(2).filter(arg => arg !== '--tools').map(arg => path.relative(root, path.resolve(root, arg)));

function collect(directory) {
    return fs.readdirSync(path.join(root, directory), { withFileTypes: true }).flatMap(entry => {
        const name = path.join(directory, entry.name);
        if (entry.isDirectory()) return collect(name);
        if (!entry.isFile() || !entry.name.endsWith('.test.js')) return [];
        const source = fs.readFileSync(path.join(root, name), 'utf8');
        if (source.includes('BOOKMANAGER_NATIVE_CURSOR_TESTS')) return [];
        const needsWindow = entry.name.endsWith('.render.test.js') || /BOOKMANAGER_RENDERER_TESTS|regression\/renderer\.mjs/.test(source);
        return toolsOnly !== needsWindow ? [name] : [];
    });
}

const available = (toolsOnly ? [path.join('src', 'features', 'fileTools')] : ['electron', 'src'])
    .flatMap(collect).sort();
if (!toolsOnly && process.platform === 'linux' && !process.env.DISPLAY) throw new Error('A display is required.');
const tests = requested.length ? [...new Set(requested)] : available;
if (!tests.length || tests.some(name => !available.includes(name))) throw new Error('Select a test from the requested suite.');

const directory = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-renderers-')));
const failures = [];
try {
    const env = {};
    for (const key of ['PATH', 'LANG', 'SystemRoot', 'ComSpec', 'PATHEXT', 'DISPLAY', 'XAUTHORITY', 'WAYLAND_DISPLAY', 'XDG_RUNTIME_DIR']) {
        if (process.env[key]) env[key] = process.env[key];
    }
    const command = toolsOnly ? process.execPath : require('electron');
    const args = toolsOnly ? [] : ['--require', path.join(root, 'electron', 'testElectronPackagePreload.cjs')];
    if (!toolsOnly) Object.assign(env, { ELECTRON_RUN_AS_NODE: '1', BOOKMANAGER_RENDERER_TESTS: '1' });
    // Old renderer cases use the same Vite port. Never run two fixtures at once.
    for (const [index, name] of tests.entries()) {
        const home = path.join(directory, String(index));
        const temp = path.join(home, 'tmp');
        const local = path.join(home, 'Local');
        const roaming = path.join(home, 'Roaming');
        for (const dir of [temp, local, roaming]) fs.mkdirSync(dir, { recursive: true });
        console.log('[BookManager] ' + (index + 1) + '/' + tests.length + ' ' + name);
        const result = spawnSync(command, [...args, '--test', name], {
            cwd: root,
            stdio: 'inherit',
            env: {
                ...env, HOME: home, CFFIXED_USER_HOME: home, USERPROFILE: home, TMPDIR: temp + path.sep,
                TEMP: temp, TMP: temp, APPDATA: roaming, LOCALAPPDATA: local,
            },
        });
        if (result.error) throw result.error;
        if (result.signal) throw new Error(name + ' interrupted by ' + result.signal);
        if (result.status !== 0) failures.push(name);
    }
} finally {
    fs.rmSync(directory, { recursive: true, force: true, maxRetries: 4 });
}

if (failures.length) {
    console.error('[BookManager] Failed tests\n' + failures.join('\n'));
    process.exitCode = 1;
}
