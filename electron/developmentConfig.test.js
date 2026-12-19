import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { ConfigManager } from './configManager.js';
import { shareDevelopmentConfig } from './developmentConfig.js';
import { resolveAppDataDir, resolveLibraryDbPath } from './dataPaths.js';

test('레거시 실행기는 같은 HOME과 고정된 전용 Electron 프로필을 사용한다', { skip: process.platform !== 'darwin' }, t => {
    const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-두 버전-')));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    const scripts = path.join(root, 'scripts');
    const backup = path.join(root, 'backup', 'legacy-3.20.0-561b821');
    const legacy = path.join(backup, 'app');
    const home = path.join(root, 'home');
    fs.mkdirSync(scripts);
    fs.mkdirSync(home);
    for (const file of ['runLegacyElectron.cjs', 'legacyBootstrap.mjs']) {
        fs.copyFileSync(new URL('../scripts/' + file, import.meta.url), path.join(scripts, file));
    }
    for (const file of ['package.json', 'electron/bootstrap.js', 'dist/index.html', 'node_modules/electron/path.txt']) {
        const target = path.join(legacy, file);
        fs.mkdirSync(path.dirname(target), { recursive: true });
        fs.writeFileSync(target, '{}');
    }
    // 앱을 띄우지 않고 자식 프로세스에 전달된 환경과 인자를 확인한다.
    fs.writeFileSync(path.join(legacy, 'electron/prepareElectronRuntime.cjs'),
        "exports.prepareElectronRuntime = () => require('node:path').join(__dirname, 'probe');");
    fs.writeFileSync(path.join(legacy, 'electron/probe'),
        '#!/bin/sh\nprintf "%s\\n" "$HOME" "$BOOKMANAGER_DEV_LOAD_DIST" "$@" > launch.txt\n', { mode: 0o700 });
    for (let i = 0; i < 2; i++) {
        execFileSync(process.execPath, [path.join(scripts, 'runLegacyElectron.cjs')], {
            cwd: root,
            env: { PATH: process.env.PATH, HOME: home, CFFIXED_USER_HOME: home, ELECTRON_RUN_AS_NODE: '1' },
        });
        const profile = path.join(backup, 'shared-data-profile');
        assert.equal(fs.statSync(profile).isDirectory(), true);
        assert.deepEqual(fs.readFileSync(path.join(legacy, 'launch.txt'), 'utf8').trim().split('\n'), [
            home, '1', '--user-data-dir=' + profile, path.join(scripts, 'legacyBootstrap.mjs'), '--dev',
        ]);
    }
});

async function pair(t) {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-dual-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    const env = { HOME: root };
    const current = path.join(root, 'current');
    const legacy = path.join(root, 'backup', 'app');
    const data = resolveAppDataDir(current, 'darwin', env);
    fs.mkdirSync(data, { recursive: true });
    const config = path.join(data, 'config.json');
    const lock = path.join(root, '.cache', 'dev-settings.lock');
    fs.writeFileSync(config, JSON.stringify({
        language: 'ko', libraries: [path.join(root, '서재')], motion_preference: 'full',
        telemetry_error_reports: false, telemetry_usage_stats: false,
    }));
    const open = async (app, profile) => {
        const manager = new ConfigManager(profile, app, { platform: 'darwin', env });
        shareDevelopmentConfig(manager, lock);
        await manager.initialize();
        manager.loadConfig();
        return manager;
    };
    const a = await open(current, path.dirname(data));
    const b = await open(legacy, path.join(root, 'backup', 'shared-data-profile'));
    assert.notEqual(a.userDataPath, b.userDataPath);
    assert.equal(a.configPath, b.configPath);
    assert.equal(resolveLibraryDbPath(current, 'darwin', env), resolveLibraryDbPath(legacy, 'darwin', env));
    return { a, b, config, disk: () => JSON.parse(fs.readFileSync(config, 'utf8')) };
}

test('다른 버전의 설정을 다시 조회하고 창 위치 자동 저장 후에도 유지한다', async t => {
    const { a, b, disk } = await pair(t);
    assert.equal(a.saveConfig({ motion_preference: 'reduced' }), true);
    assert.equal(b.getConfig().motion_preference, 'reduced');
    assert.equal(b.saveConfig({ language: 'en' }), true);
    assert.equal(a.updateConfig({ x: 70, width: 1400 }), true);
    assert.equal(disk().language, 'en');
    assert.equal(disk().motion_preference, 'reduced');
    assert.equal(b.updateConfig({ height: 900 }), true);
    assert.equal(disk().width, 1400);
    assert.equal(disk().height, 900);
});

test('한쪽에서 이전 설정 전체를 전송해도 다른 쪽에서 바꾼 값과 서재 경로를 유지한다', async t => {
    const { a, b, disk } = await pair(t);
    const previous = b.getConfig();
    const library = path.join(path.dirname(previous.libraries[0]), '다른 서재');
    assert.equal(a.saveConfig({
        libraries: [library], dup_check_folders: [library], language: 'ja', viewer_paths: { comic: 'viewer-A' },
    }), true);
    assert.equal(b.saveConfig({ ...previous, viewer_paths: { ...previous.viewer_paths, pdf: 'viewer-B' } }), true);
    assert.equal(disk().language, 'ja');
    assert.deepEqual(disk().libraries, [library]);
    assert.equal(disk().viewer_paths.comic, 'viewer-A');
    assert.equal(disk().viewer_paths.pdf, 'viewer-B');
});

test('실행 중 외부 설정이 손상되면 덮어쓰기와 라이브러리 정리를 보류한다', async t => {
    const { a, config } = await pair(t);
    fs.writeFileSync(config, '{invalid');
    assert.equal(a.getConfig().language, 'ko');
    assert.equal(a.canPruneLibraryData(), false);
    assert.equal(a.updateConfig({ x: 11 }), false);
    assert.equal(a.getLastSaveFailure().stage, 'config-write');
    assert.equal(fs.readFileSync(config, 'utf8'), '{invalid');
    fs.writeFileSync(config, JSON.stringify({ language: 'en', libraries: [], library_data_prune_pending: true }));
    assert.equal(a.getConfig().language, 'en');
    assert.equal(a.canPruneLibraryData(), false);
    assert.equal(a.updateConfig({ x: 11 }), true);
    assert.equal(a.getLastSaveFailure(), null);
});
