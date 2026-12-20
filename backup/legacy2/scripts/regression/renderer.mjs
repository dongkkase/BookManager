import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { createRequire } from 'node:module';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { build } from 'vite';

export async function checkRenderer(t, fixture, { emulateFocus = false } = {}) {
    if (process.env.BOOKMANAGER_RENDERER_TESTS !== '1' || (process.platform === 'linux' && !process.env.DISPLAY)) {
        return t.skip('Set BOOKMANAGER_RENDERER_TESTS=1 with a display to run the isolated Electron renderer.');
    }
    const directory = await mkdtemp(path.join(os.tmpdir(), 'bm-renderer-'));
    try {
        await build({
            configFile: false, publicDir: false, base: './', logLevel: 'error',
            build: {
                outDir: directory,
                emptyOutDir: false,
                minify: false,
                cssCodeSplit: false,
                rollupOptions: {
                    input: fileURLToPath(new URL(`./${fixture}.fixture.jsx`, import.meta.url)),
                    output: { entryFileNames: 'fixture.js', assetFileNames: '[name][extname]' },
                },
            },
        });
        await writeFile(path.join(directory, 'index.html'), `<!doctype html><html lang="ko" data-app-mode="light">
            <meta http-equiv="Content-Security-Policy" content="default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' blob:; font-src 'self' data:; worker-src 'self' blob:">
            <link rel="stylesheet" href="style.css"><body>
            <div id="root" style="height:100vh"></div><script type="module" src="./fixture.js"></script>
            </body></html>`);
        const main = path.join(directory, 'check.cjs');
        await writeFile(main, `
const { app, BrowserWindow } = require('electron');
const path = require('node:path');
app.setPath('userData', path.join(__dirname, 'profile'));
app.disableHardwareAcceleration();
app.whenReady().then(async () => {
    const win = new BrowserWindow({ show: false, width: 1200, height: 795, webPreferences: { backgroundThrottling: false } });
    win.webContents.session.webRequest.onBeforeRequest({ urls: ['http://*/*', 'https://*/*'] },
        (_, callback) => callback({ cancel: true }));
    win.webContents.on('console-message', (_, level, message) => { if (level >= 2) console.error(message); });
    await win.loadFile(path.join(__dirname, 'index.html'));
    // A hidden window updates activeElement without firing focusin or matching :focus.
    if (${emulateFocus}) {
        win.webContents.debugger.attach('1.3');
        await win.webContents.debugger.sendCommand('Emulation.setFocusEmulationEnabled', { enabled: true });
    }
    await win.webContents.executeJavaScript('window.runTest()');
    console.log('RENDERER_PASSED');
    app.exit(0);
}).catch(error => { console.error(error); app.exit(1); });
`);
        const env = { ...process.env };
        delete env.ELECTRON_RUN_AS_NODE;
        const electron = createRequire(import.meta.url)('electron');
        const { stdout } = await promisify(execFile)(electron, [main], { env, timeout: 55000, killSignal: 'SIGKILL' });
        assert.match(stdout, /RENDERER_PASSED/);
    } finally {
        await rm(directory, { recursive: true, force: true, maxRetries: 4, retryDelay: 100 });
    }
}
