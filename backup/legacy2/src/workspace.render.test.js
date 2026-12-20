import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { createRequire } from 'node:module';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { build } from 'vite';

test('격리한 작업창에서 대량 결과·다음 작업·취소·키보드 포커스를 검증한다', async t => {
    if (process.env.BOOKMANAGER_RENDERER_TESTS !== '1' || (process.platform === 'linux' && !process.env.DISPLAY)) {
        return t.skip('Set BOOKMANAGER_RENDERER_TESTS=1 with a display to run the isolated Electron renderer.');
    }
    const scratch = await mkdtemp(path.join(os.tmpdir(), 'bm-workspace-'));
    try {
        await build({
            configFile: false, publicDir: false, base: './', logLevel: 'error',
            define: { 'process.env.NODE_ENV': JSON.stringify('production') },
            build: {
                outDir: scratch,
                emptyOutDir: false,
                lib: {
                    entry: fileURLToPath(new URL('../scripts/regression/workspace.fixture.jsx', import.meta.url)),
                    name: 'WorkspaceFixture', formats: ['iife'], fileName: () => 'fixture.js',
                },
                rollupOptions: { output: { assetFileNames: '[name][extname]' } },
            },
        });
        await writeFile(path.join(scratch, 'index.html'), `<!doctype html><html lang="ko" data-app-mode="light">
            <link rel="stylesheet" href="style.css"><body><button id="trigger">작업</button><div id="root"></div>
            <script src="fixture.js"></script></body></html>`);
        const main = path.join(scratch, 'check.cjs');
        await writeFile(main, `
const { app, BrowserWindow } = require('electron');
const path = require('node:path');
app.setPath('userData', path.join(__dirname, 'profile'));
app.disableHardwareAcceleration();
app.whenReady().then(async () => {
    const win = new BrowserWindow({ show: false, width: 1040, height: 720, webPreferences: { backgroundThrottling: false } });
    win.webContents.on('console-message', (_, level, message) => { if (level >= 2) console.error(message); });
    await win.loadFile(path.join(__dirname, 'index.html'));
    for (const length of [10000, 100000]) {
        const result = await win.webContents.executeJavaScript('window.runWorkspaceTest(' + length + ')');
        console.log('WORKSPACE_OK', JSON.stringify(result));
    }
    app.exit(0);
}).catch(error => { console.error(error); app.exit(1); });
`);
        const env = { ...process.env };
        delete env.ELECTRON_RUN_AS_NODE;
        const electron = createRequire(import.meta.url)('electron');
        const { stdout } = await promisify(execFile)(electron, [main], { env, timeout: 45000 });
        const runs = [...stdout.matchAll(/WORKSPACE_OK (.+)/g)].map(([, row]) => JSON.parse(row));
        assert.deepEqual(runs.map(row => row.length), [10000, 100000]);
        t.diagnostic(JSON.stringify(runs));
    } finally {
        await rm(scratch, { recursive: true, force: true });
    }
});
