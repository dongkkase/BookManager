import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, realpathSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import electron from 'electron';
import { serveDemo } from './server.mjs';

const { server, origin, id } = await serveDemo(process.argv[2], 0);
const run = realpathSync(mkdtempSync(join(tmpdir(), 'bookmanager-demo-')));
try {
    console.log('가상 서재 브라우저 검사', id);
    const home = join(run, 'home');
    const temp = join(run, 'tmp');
    const profile = join(run, 'profile');
    const env = { HOME: home, CFFIXED_USER_HOME: home, USERPROFILE: home, TEMP: temp, TMP: temp, TMPDIR: temp + sep,
        APPDATA: join(home, 'Roaming'), LOCALAPPDATA: join(home, 'Local'), XDG_CONFIG_HOME: join(home, '.config'),
        XDG_CACHE_HOME: join(home, '.cache'), BOOKMANAGER_DEMO_CHECK: origin, LANG: 'ko_KR.UTF-8', TZ: 'Asia/Seoul' };
    for (const name of ['PATH', 'SystemRoot', 'WINDIR', 'DISPLAY', 'XAUTHORITY', 'WAYLAND_DISPLAY', 'XDG_RUNTIME_DIR']) {
        if (process.env[name]) env[name] = process.env[name];
    }
    for (const folder of [profile, home, temp, env.APPDATA, env.LOCALAPPDATA]) mkdirSync(folder, { recursive: true });
    const probe = fileURLToPath(new URL('./browserProbe.cjs', import.meta.url));
    const status = await new Promise((resolve, reject) => {
        const child = spawn(electron, ['--user-data-dir=' + profile, '--disable-background-networking', probe], {
            cwd: run, env, stdio: 'inherit', timeout: 90000, killSignal: 'SIGKILL',
        });
        child.once('error', reject);
        child.once('exit', (code, signal) => signal ? reject(new Error(signal)) : resolve(code));
    });
    if (status !== 0) process.exitCode = 1;
} finally {
    server.close();
    rmSync(run, { recursive: true, force: true });
}
