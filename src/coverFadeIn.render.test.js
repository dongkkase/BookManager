import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { createServer } from 'vite';

test('cover fade cleanup survives hidden parents, source changes and reduced motion', async t => {
    if (process.env.BOOKMANAGER_RENDERER_TESTS !== '1' || (process.platform === 'linux' && !process.env.DISPLAY)) {
        t.skip('Set BOOKMANAGER_RENDERER_TESTS=1 with a display to run the isolated Electron renderer.');
        return;
    }
    const projectRoot = fileURLToPath(new URL('..', import.meta.url));
    const directory = await fs.realpath(await fs.mkdtemp(path.join(os.tmpdir(), 'cover-fade-render-')));
    let server;
    try {
        await fs.writeFile(path.join(directory, 'fixture.jsx'), `
import React, { useRef } from 'react';
import { createRoot } from 'react-dom/client';
import { flushSync } from 'react-dom';
import { useCoverFadeIn } from ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/hooks/useCoverFadeIn.js')}`)};
import { applyMotionPreference } from ${JSON.stringify(`/@fs/${path.join(projectRoot, 'src/motionPolicy.js')}`)};
const check = (condition, message) => { if (!condition) throw new Error(message); };
const pause = duration => new Promise(resolve => setTimeout(resolve, duration));
const errors = [];
window.addEventListener('error', event => errors.push(String(event.error || event.message)));
window.addEventListener('unhandledrejection', event => errors.push(String(event.reason)));
function Cover({ source, loaded }) {
    const image = useRef(null);
    useCoverFadeIn(image, source, loaded);
    return <img ref={image} alt="Fixture cover" style={{ width: 20, height: 20 }} />;
}
const container = document.getElementById('root');
const root = createRoot(container);
const render = (source, loaded = true) => flushSync(() => root.render(<Cover source={source} loaded={loaded} />));
window.runCoverFadeTests = async () => {
    applyMotionPreference('full');
    render('first');
    let image = container.querySelector('img');
    const active = image.getAnimations();
    check(active.length === 1, 'Fixture must interrupt an active native fade');
    active[0].currentTime = 80;
    container.style.display = 'none';
    check(image.isConnected && image.getClientRects().length === 0, 'Fixture must hide a connected cover');
    flushSync(() => root.render(null));
    check(active[0].playState === 'idle', 'Hidden cover kept an active animation after cleanup');
    check(container.childElementCount === 0, 'Hidden cover did not unmount');

    container.style.display = '';
    render('second');
    image = container.querySelector('img');
    const replaced = image.getAnimations()[0];
    replaced.currentTime = 80;
    render('third');
    check(replaced.playState === 'idle', 'Previous source animation was not cancelled');
    check(image.getAnimations().length === 1, 'Source replacement left overlapping fades');
    flushSync(() => applyMotionPreference('reduced'));
    check(image.getAnimations().length === 0, 'Reduced motion left a running fade');
    check(getComputedStyle(image).opacity === '1', 'Reduced motion kept partial opacity');
    render('loading', false);
    check(getComputedStyle(image).opacity === '0', 'Unloaded cover became visible');
    render('loading');
    check(getComputedStyle(image).opacity === '1' && image.getAnimations().length === 0,
        'Reduced motion did not reveal the loaded cover immediately');

    flushSync(() => applyMotionPreference('full'));
    render('completed');
    image.getAnimations()[0].finish();
    await pause(80);
    check(image.getAnimations().length === 0 && getComputedStyle(image).opacity === '1',
        'Completed fade did not retain full opacity');
    root.unmount();
    await pause(80);
    check(errors.length === 0, errors.join('\\n'));
    return { hiddenCleanup: true, sourceReplacement: true, reducedMotion: true, completed: true };
};
`);
        await fs.writeFile(path.join(directory, 'index.html'), '<!doctype html><html><body><div id="root"></div><script type="module" src="/fixture.jsx"></script></body></html>');
        server = await createServer({
            configFile: false, root: directory, cacheDir: path.join(directory, '.vite'), logLevel: 'error',
            resolve: { alias: { react: path.join(projectRoot, 'node_modules/react'), 'react-dom': path.join(projectRoot, 'node_modules/react-dom') } },
            server: { host: '127.0.0.1', port: 0, strictPort: false, fs: { allow: [directory, projectRoot] } },
        });
        await server.listen();
        await fs.writeFile(path.join(directory, 'main.cjs'), `
const { app, BrowserWindow } = require('electron');
app.setPath('userData', ${JSON.stringify(path.join(directory, 'profile'))});
app.disableHardwareAcceleration();
app.whenReady().then(async () => {
    const window = new BrowserWindow({ show: false, webPreferences: { backgroundThrottling: false } });
    window.webContents.on('console-message', (_event, level, message) => { if (level >= 2) console.error(message); });
    await window.loadURL(${JSON.stringify(`http://127.0.0.1:${server.httpServer.address().port}/`)});
    const result = await window.webContents.executeJavaScript('window.runCoverFadeTests()');
    console.log('COVER_FADE_RESULT=' + JSON.stringify(result));
    app.exit(0);
}).catch(error => { console.error(error); app.exit(1); });
`);
        const env = { ...process.env };
        delete env.ELECTRON_RUN_AS_NODE;
        const output = await new Promise((resolve, reject) => {
            const child = spawn(createRequire(import.meta.url)('electron'), [path.join(directory, 'main.cjs')], { env, stdio: ['ignore', 'pipe', 'pipe'] });
            let result = '';
            child.stdout.on('data', data => { result += data; });
            child.stderr.on('data', data => { result += data; });
            const timeout = setTimeout(() => { child.kill(); reject(new Error('Cover fade renderer timed out: ' + result)); }, 45000);
            child.once('error', error => { clearTimeout(timeout); reject(error); });
            child.once('close', code => { clearTimeout(timeout); resolve({ code, result }); });
        });
        assert.equal(output.code, 0, output.result);
        assert.deepEqual(JSON.parse(output.result.match(/COVER_FADE_RESULT=(.+)/)?.[1] || '{}'), {
            hiddenCleanup: true, sourceReplacement: true, reducedMotion: true, completed: true,
        });
    } finally {
        await server?.close();
        await fs.rm(directory, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 });
    }
});
