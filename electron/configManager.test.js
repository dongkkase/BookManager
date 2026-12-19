import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { ConfigManager } from './configManager.js';
import { normalizeMetadataApiEnabled } from './metadataProviderSettings.js';

function dataConfigPath(root) {
    return path.join(root, 'BookManagerData', 'config.json');
}

function legacyDataConfigPath(root) {
    return path.join(root, 'data', 'config.json');
}

function writeDataConfig(root, config) {
    const configPath = dataConfigPath(root);
    fs.mkdirSync(path.dirname(configPath), { recursive: true });
    fs.writeFileSync(configPath, JSON.stringify(config));
    return configPath;
}

test('MangaBaka 기본 검색 소스와 활성 상태는 저장·재시작 후 유지한다', t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-mangabaka-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    const manager = new ConfigManager(root, root, { platform: 'linux' });
    manager.loadConfig();
    assert.equal(manager.saveConfig({
        preferred_meta_api_comic: 'MangaBaka', preferred_meta_api_book: 'MangaBaka',
        preferred_meta_api_pdf: 'MangaBaka', preferred_meta_api_audio: 'MangaBaka',
    }), true);
    const restored = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
    for (const type of ['comic', 'book', 'pdf']) assert.equal(restored[`preferred_meta_api_${type}`], 'MangaBaka');
    assert.equal(restored.preferred_meta_api_audio, '리디북스');
    assert.equal(restored.metadata_api_enabled.MangaBaka, true);
    assert.equal(manager.saveConfig({ metadata_api_enabled: { MangaBaka: false } }), true);
    const disabled = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
    assert.equal(disabled.metadata_api_enabled.MangaBaka, false);
    for (const type of ['comic', 'book', 'pdf']) assert.equal(disabled[`preferred_meta_api_${type}`], '리디북스');
});

test('파일 처리 로그 설정은 기본 해제 상태로 불러오고 저장 후에도 유지한다', t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-operation-log-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    writeDataConfig(root, { language: 'ko' });
    const manager = new ConfigManager(root, root, { platform: 'linux' });
    assert.equal(manager.loadConfig().file_processing_log_enabled, false);
    assert.equal(manager.getConfig().file_processing_log_detailed, false);
    assert.equal(manager.saveConfig({ file_processing_log_detailed: true }), true);
    for (const file_processing_log_enabled of [true, false]) {
        assert.equal(manager.saveConfig({ file_processing_log_enabled }), true);
        assert.equal(manager.saveConfig({ language: 'en' }), true);
        const restored = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
        assert.equal(restored.file_processing_log_enabled, file_processing_log_enabled);
        assert.equal(restored.file_processing_log_detailed, true);
    }
    assert.equal(manager.normalizeConfig({ file_processing_log_enabled: 'true' }).file_processing_log_enabled, false);
    assert.equal(manager.normalizeConfig({ file_processing_log_detailed: 'true' }).file_processing_log_detailed, false);
    assert.equal(manager.saveConfig({ file_processing_log_detailed: false }), true);
    assert.equal(new ConfigManager(root, root, { platform: 'linux' }).loadConfig().file_processing_log_detailed, false);
});

test('알라딘 기본 검색 소스는 설정을 다시 불러올 때 사용 가능한 소스로 대체한다', t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-retired-provider-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    const preferenceKeys = ['comic', 'book', 'pdf', 'audio'].map(type => `preferred_meta_api_${type}`);
    writeDataConfig(root, {
        ...Object.fromEntries(preferenceKeys.map(key => [key, '알라딘'])),
        last_meta_api: '알라딘',
        api_keys: { aladin: 'saved-key' },
        metadata_api_enabled: { '알라딘': true, '리디북스': false },
    });
    const manager = new ConfigManager(root, root, { platform: 'linux' });
    const loaded = manager.loadConfig();
    for (const key of preferenceKeys) assert.equal(loaded[key], '문피아');
    assert.equal(Object.hasOwn(loaded.metadata_api_enabled, '알라딘'), false);
    assert.equal(manager.saveConfig(loaded), true);
    const restarted = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
    for (const key of preferenceKeys) assert.equal(restarted[key], '문피아');
});

test('모션 설정은 이전 설정에 기본값을 부여하고 저장 후 다시 읽는다', t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-motion-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    writeDataConfig(root, { language: 'ko' });
    const manager = new ConfigManager(root, root, { platform: 'linux' });
    assert.equal(manager.loadConfig().motion_preference, 'full');
    for (const motion_preference of ['full', 'reduced', 'system']) {
        assert.equal(manager.saveConfig({ ...manager.getConfig(), motion_preference }), true);
        const restarted = new ConfigManager(root, root, { platform: 'linux' });
        assert.equal(restarted.loadConfig().motion_preference, motion_preference);
    }
    assert.equal(manager.normalizeConfig({ motion_preference: 'invalid' }).motion_preference, 'full');
});

test('상세 패널은 기존 하단 배치를 기본으로 유지하고 배치별 크기를 저장한다', t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-detail-layout-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    writeDataConfig(root, { folder_detail_panel_height: 260 });
    const manager = new ConfigManager(root, root, { platform: 'linux' });
    const config = manager.loadConfig();
    assert.equal(config.folder_detail_panel_position, 'bottom');
    assert.equal(config.folder_detail_panel_width, null);
    assert.equal(config.folder_detail_panel_height, 260);

    assert.equal(manager.saveConfig({
        ...config,
        folder_detail_panel_position: 'right',
        folder_detail_panel_width: 420,
    }), true);
    const restarted = new ConfigManager(root, root, { platform: 'linux' });
    const restored = restarted.loadConfig();
    assert.equal(restored.folder_detail_panel_position, 'right');
    assert.equal(restored.folder_detail_panel_width, 420);
    assert.equal(restored.folder_detail_panel_height, 260);

    assert.equal(restarted.saveConfig({ ...restored, folder_detail_panel_position: 'bottom' }), true);
    const bottom = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
    assert.equal(bottom.folder_detail_panel_position, 'bottom');
    assert.equal(bottom.folder_detail_panel_width, 420);
    assert.equal(bottom.folder_detail_panel_height, 260);
});

test('마지막 모아보기 페이지와 컬렉션은 다른 설정 저장 및 재실행 후에도 유지한다', t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-reading-location-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    writeDataConfig(root, { folder_last_path: '/Books/Last Folder' });
    const manager = new ConfigManager(root, root, { platform: 'linux' });
    const config = manager.loadConfig();
    assert.equal(config.folder_last_source, 'folder');
    assert.equal(config.folder_last_collection_id, '');
    for (const source of ['dashboard', 'favorites', 'recent-reading', 'recent-added', 'recent-updated', 'wishlist', 'collections', 'collection', 'authors', 'annotations', 'folder']) {
        const collectionId = source === 'collection' ? 'saved-collection' : '';
        assert.equal(manager.saveConfig({ folder_last_source: source, folder_last_collection_id: collectionId }), true);
        assert.equal(manager.saveConfig({ play_sound: false }), true);
        const restarted = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
        assert.equal(restarted.folder_last_source, source);
        assert.equal(restarted.folder_last_collection_id, collectionId);
        assert.equal(restarted.folder_last_path, '/Books/Last Folder');
    }
});

test('라이브러리 데이터 정리는 정상 등록 경로 설정의 초기화가 끝난 뒤에만 허용한다', async t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-prune-ready-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    writeDataConfig(root, { libraries: [] });
    const manager = new ConfigManager(root, root, { platform: 'linux' });
    assert.equal(manager.canPruneLibraryData(), false);
    manager.loadConfig();
    assert.equal(manager.canPruneLibraryData(), false);
    await manager.initialize();
    assert.equal(manager.canPruneLibraryData(), true);
    manager.loadConfig();
    assert.equal(manager.canPruneLibraryData(), true);
    assert.equal(manager.getConfig().library_data_prune_pending, undefined);
});

test('설정 파일이 없어서 생성한 빈 라이브러리는 일반 설정 저장과 재시작 후에도 정리를 허용하지 않는다', async t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-prune-missing-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    const manager = new ConfigManager(root, root, { platform: 'linux' });
    await manager.initialize();
    assert.equal(manager.canPruneLibraryData(), false);
    assert.equal(manager.getConfig().library_data_prune_pending, true);
    assert.equal(manager.saveConfig({ ...manager.getConfig(), language: 'en', library_data_prune_pending: false }), true);
    assert.equal(manager.canPruneLibraryData(), false);
    const restarted = new ConfigManager(root, root, { platform: 'linux' });
    await restarted.initialize();
    assert.equal(restarted.canPruneLibraryData(), false);
    assert.equal(restarted.getConfig().library_data_prune_pending, true);
    assert.equal(restarted.saveConfig({ libraries: [], dup_check_folders: [], library_entries: [] }), true);
    assert.equal(restarted.canPruneLibraryData(), false);
});

test('손상 설정의 빈 라이브러리 복구는 실제 등록 경로를 저장하기 전까지 정리를 보류한다', async t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-prune-corrupt-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    t.mock.method(console, 'error', () => {});
    const configPath = writeDataConfig(root, {});
    fs.writeFileSync(configPath, '{broken');
    const manager = new ConfigManager(root, root, { platform: 'linux' });
    await manager.initialize();
    manager.loadConfig();
    assert.equal(manager.canPruneLibraryData(), false);
    const restarted = new ConfigManager(root, root, { platform: 'linux' });
    await restarted.initialize();
    assert.equal(restarted.canPruneLibraryData(), false);
    const library = path.join(root, 'Books');
    assert.equal(restarted.saveConfig({ libraries: [library] }), true);
    assert.equal(restarted.canPruneLibraryData(), true);
    assert.equal(restarted.getConfig().library_data_prune_pending, undefined);
    assert.equal(restarted.saveConfig({ libraries: [], dup_check_folders: [], library_entries: [] }), true);
    assert.equal(restarted.canPruneLibraryData(), true);
    const empty = new ConfigManager(root, root, { platform: 'linux' });
    await empty.initialize();
    assert.deepEqual(empty.getConfig().libraries, []);
    assert.equal(empty.canPruneLibraryData(), true);
});

test('등록 경로가 없거나 잘못된 기존 설정과 별칭만 변경한 보류 설정은 정리를 허용하지 않는다', async t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-prune-invalid-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    const cases = [{ language: 'ko' }, { libraries: ['relative/books'] }, { libraries: ['/Books/invalid\0'] }, { library_entries: [{}] }, {
        libraries: [path.join(root, 'Books')], library_data_prune_pending: true,
    }];
    for (const config of cases) {
        writeDataConfig(root, config);
        const manager = new ConfigManager(root, root, { platform: 'linux' });
        await manager.initialize();
        assert.equal(manager.canPruneLibraryData(), false);
        const entries = manager.getConfig().library_entries.map(entry => ({ ...entry, alias: '다른 이름' }));
        assert.equal(manager.saveConfig({ ...manager.getConfig(), library_entries: entries }), true);
        assert.equal(manager.canPruneLibraryData(), false);
        assert.equal(manager.getConfig().library_data_prune_pending, true);
    }
});

test('라이브러리 변경 저장에 실패하면 정리 허용 상태로 승격하지 않는다', async t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-prune-save-failure-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    t.mock.method(console, 'error', () => {});
    const manager = new ConfigManager(root, root, { platform: 'linux' });
    await manager.initialize();
    const blocker = path.join(root, 'blocker');
    fs.writeFileSync(blocker, 'file');
    manager.configPath = path.join(blocker, 'config.json');
    assert.equal(manager.saveConfig({ libraries: [path.join(root, 'Books')] }), false);
    assert.equal(manager.canPruneLibraryData(), false);
    assert.deepEqual(manager.getConfig().libraries, []);
    assert.equal(manager.getConfig().library_data_prune_pending, true);
});

test('정리 허용 상태에서도 잘못된 등록 경로를 저장하면 보류로 전환한다', async t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-prune-invalid-save-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    for (const invalidPath of ['/Books/invalid\0', 'relative/books']) {
        writeDataConfig(root, { libraries: [path.join(root, 'Books')] });
        const manager = new ConfigManager(root, root, { platform: 'linux' });
        await manager.initialize();
        assert.equal(manager.canPruneLibraryData(), true);
        assert.equal(manager.saveConfig({ libraries: [invalidPath], dup_check_folders: [], library_entries: [] }), true);
        assert.equal(manager.canPruneLibraryData(), false);
        assert.equal(manager.getConfig().library_data_prune_pending, true);
        manager.loadConfig();
        assert.equal(manager.canPruneLibraryData(), false);
        assert.equal(manager.saveConfig({ language: 'en' }), true);
        assert.equal(manager.canPruneLibraryData(), false);
    }
});

test('경로 복원 실패 후 기본값이나 재로드한 설정은 같은 초기화에서 정리를 허용하지 않는다', async t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-prune-restore-failure-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    t.mock.method(console, 'error', () => {});
    const configPath = writeDataConfig(root, { libraries: [] });
    const manager = new ConfigManager(root, root, { platform: 'darwin', configPath });
    const loadConfig = manager.loadConfig.bind(manager);
    manager.loadConfig = () => {
        const config = loadConfig();
        Object.defineProperty(config, 'folder_goto_history', {
            get() { throw new Error('Path restoration failed'); },
        });
        return config;
    };
    await manager.initialize();
    assert.equal(manager.canPruneLibraryData(), false);
    assert.equal(manager.getConfig().library_data_prune_pending, true);
    manager.loadConfig = loadConfig;
    manager.loadConfig();
    assert.equal(manager.canPruneLibraryData(), false);
    assert.equal(manager.getConfig().library_data_prune_pending, true);
    assert.equal(manager.saveConfig({ ...manager.getConfig(), language: 'en' }), true);
    assert.equal(manager.canPruneLibraryData(), false);
    assert.equal(manager.getConfig().library_data_prune_pending, true);
    const restarted = new ConfigManager(root, root, { platform: 'darwin', configPath });
    await restarted.initialize();
    assert.equal(restarted.canPruneLibraryData(), false);
    assert.equal(manager.saveConfig({ libraries: [path.join(root, 'Books')] }), true);
    assert.equal(manager.canPruneLibraryData(), true);
    manager.loadConfig();
    assert.equal(manager.canPruneLibraryData(), true);
    assert.equal(manager.getConfig().library_data_prune_pending, undefined);
});

test('오류 보고와 사용 통계는 미설정 시 기본으로 켜지며 명시적인 false와 잘못된 값은 끈다', () => {
    const manager = new ConfigManager('/user/data', '/portable/app', { platform: 'linux' });
    const defaults = manager.getDefaultConfig();
    assert.equal(defaults.telemetry_error_reports, true);
    assert.equal(defaults.telemetry_usage_stats, true);
    const missing = manager.normalizeConfig({});
    assert.equal(missing.telemetry_error_reports, true);
    assert.equal(missing.telemetry_usage_stats, true);

    for (const value of [undefined, true]) {
        const normalized = manager.normalizeConfig({
            telemetry_error_reports: value,
            telemetry_usage_stats: value,
        });
        assert.equal(normalized.telemetry_error_reports, true);
        assert.equal(normalized.telemetry_usage_stats, true);
    }
    for (const value of [null, false, 'true', 'false', 0, 1, {}, []]) {
        const normalized = manager.normalizeConfig({
            telemetry_error_reports: value,
            telemetry_usage_stats: value,
        });
        assert.equal(normalized.telemetry_error_reports, false);
        assert.equal(normalized.telemetry_usage_stats, false);
    }
});

test('오류 보고와 사용 통계 해제는 독립적으로 저장되며 다른 설정 저장과 재시작에도 유지된다', t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-telemetry-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    const manager = new ConfigManager(root, root, { platform: 'linux' });
    const initial = manager.loadConfig();
    assert.equal(initial.telemetry_error_reports, true);
    assert.equal(initial.telemetry_usage_stats, true);

    manager.saveConfig({ telemetry_usage_stats: false });
    manager.saveConfig({ language: 'en' });
    const errorOnly = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
    assert.equal(errorOnly.telemetry_error_reports, true);
    assert.equal(errorOnly.telemetry_usage_stats, false);

    manager.saveConfig({ telemetry_error_reports: false, telemetry_usage_stats: true });
    const usageOnly = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
    assert.equal(usageOnly.telemetry_error_reports, false);
    assert.equal(usageOnly.telemetry_usage_stats, true);

    manager.saveConfig({ telemetry_usage_stats: false });
    manager.saveConfig({ language: 'ja' });
    const optedOut = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
    assert.equal(optedOut.telemetry_error_reports, false);
    assert.equal(optedOut.telemetry_usage_stats, false);
});

test('기존 설정에서 누락된 수집 항목만 기본값으로 보정하고 저장된 false는 유지한다', t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-telemetry-migration-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    writeDataConfig(root, { language: 'en', telemetry_error_reports: false });
    const manager = new ConfigManager(root, root, { platform: 'linux' });
    const loaded = manager.loadConfig();
    assert.equal(loaded.telemetry_error_reports, false);
    assert.equal(loaded.telemetry_usage_stats, true);
    manager.saveConfig({ play_sound: false });
    const restarted = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
    assert.equal(restarted.telemetry_error_reports, false);
    assert.equal(restarted.telemetry_usage_stats, true);
});

test('초기화 시 NAS의 기존 Unicode 경로를 복구하고 다음 설정 로드에도 보존한다', async t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-unicode-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    const nfc = '/Volumes/NAS/_소설/TEXT';
    const nfd = nfc.normalize('NFD');
    const configPath = writeDataConfig(root, {
        libraries: [nfc],
        library_entries: [{ path: nfc, alias: '소설', group: '도서' }],
        folder_last_path: nfc,
        language: 'en',
        api_keys: { custom_provider: 'preserved' },
    });
    t.mock.method(fs.promises, 'stat', async value => {
        if (value === nfd) return { isDirectory: () => true };
        throw Object.assign(new Error('Missing NFC path'), { code: 'ENOENT' });
    });
    const manager = new ConfigManager(root, root, { platform: 'darwin', configPath });
    await manager.initialize();
    assert.deepEqual(manager.getConfig().libraries, [nfd]);
    const loaded = manager.loadConfig();
    assert.deepEqual(loaded.library_entries, [{ path: nfd, alias: '소설', group: '도서' }]);
    assert.equal(loaded.folder_last_path, nfd);
    assert.equal(loaded.language, 'en');
    assert.equal(loaded.api_keys.custom_provider, 'preserved');
    assert.deepEqual(JSON.parse(fs.readFileSync(configPath, 'utf8')).libraries, [nfd]);
});

test('config는 실행 경로의 BookManagerData 폴더에 둔다', () => {
    const manager = new ConfigManager('/user/data', '/portable/app', { platform: 'linux' });
    assert.equal(manager.configPath, path.join('/portable/app', 'BookManagerData', 'config.json'));
});

test('macOS config는 사용자 Application Support/BookManager의 BookManagerData 폴더에 둔다', () => {
    const manager = new ConfigManager('/user/data', '/Applications/BookManager.app/Contents/MacOS', {
        platform: 'darwin',
        useUserData: true,
        env: { HOME: '/Users/reader' },
    });
    assert.equal(manager.configPath, path.join('/Users/reader', 'Library', 'Application Support', 'BookManager', 'BookManagerData', 'config.json'));
});

test('기존 설정의 알 수 없는 key와 API key를 손실 없이 유지한다', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-'));
    try {
        const configPath = writeDataConfig(root, {
            lang: 'ja',
            legacy_plugin_option: { enabled: true },
            api_keys: { custom_provider: 'secret', aladin: 'key' },
        });
        const manager = new ConfigManager(root, root, { platform: 'linux' });
        const loaded = manager.loadConfig();
        assert.equal(loaded.lang, 'ja');
        assert.equal(loaded.language, 'ja');
        assert.deepEqual(loaded.legacy_plugin_option, { enabled: true });
        manager.saveConfig({ target_format: 'cbz', api_keys: { google: 'g' } });
        const saved = JSON.parse(fs.readFileSync(configPath, 'utf8'));
        assert.deepEqual(saved.legacy_plugin_option, { enabled: true });
        assert.equal(saved.api_keys.custom_provider, 'secret');
        assert.equal(saved.api_keys.aladin, 'key');
        assert.equal(saved.api_keys.google, 'g');
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('최근 검색어는 다른 설정 저장 후에도 유지되고 다시 실행할 때 복원된다', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-search-history-'));
    try {
        const manager = new ConfigManager(root, root, { platform: 'linux' });
        manager.loadConfig();
        manager.saveConfig({ folder_search_history: ['최근 검색', '이전 검색'] });
        manager.saveConfig({ language: 'en' });
        assert.deepEqual(new ConfigManager(root, root, { platform: 'linux' }).loadConfig().folder_search_history, ['최근 검색', '이전 검색']);
        manager.saveConfig({ folder_search_history: [] });
        assert.deepEqual(new ConfigManager(root, root, { platform: 'linux' }).loadConfig().folder_search_history, []);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('커버 편집의 마지막 적용 방식과 해제한 옵션 및 검색 API는 다른 설정 저장 및 재시작 후에도 유지된다', t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-cover-editor-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    const manager = new ConfigManager(root, root, { platform: 'linux' });
    assert.equal(manager.loadConfig().folder_cover_editor_options, undefined);
    assert.equal(manager.saveConfig({
        folder_cover_editor_options: { mode: 'replace', backup: true, renumber: true },
    }), true);
    const lastOptions = { mode: 'add', backup: false, renumber: false, apiSource: '문피아' };
    assert.equal(manager.saveConfig({ folder_cover_editor_options: lastOptions }), true);
    assert.equal(manager.saveConfig({ language: 'en' }), true);

    const saved = JSON.parse(fs.readFileSync(manager.configPath, 'utf8'));
    assert.deepEqual(saved.folder_cover_editor_options, lastOptions);
    const reloaded = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
    assert.deepEqual(reloaded.folder_cover_editor_options, lastOptions);
    assert.equal(reloaded.language, 'en');
});

test('네이버 이미지 검색 인증값은 부분 저장과 재시작 후 유지하고 개별 삭제할 수 있다', t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-naver-images-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    const manager = new ConfigManager(root, root, { platform: 'linux' });
    const defaults = manager.loadConfig();
    assert.equal(defaults.api_keys.naver_client_id, '');
    assert.equal(defaults.api_keys.naver_client_secret, '');
    assert.equal(manager.saveConfig({ api_keys: { naver_client_id: ' fixture-id ', naver_client_secret: ' fixture-secret ', google: 'google-key' } }), true);
    assert.equal(manager.saveConfig({ api_keys: { yes24: 'yes24-key' } }), true);
    const restarted = new ConfigManager(root, root, { platform: 'linux' });
    const reloaded = restarted.loadConfig();
    assert.equal(reloaded.api_keys.naver_client_id, 'fixture-id');
    assert.equal(reloaded.api_keys.naver_client_secret, 'fixture-secret');
    assert.equal(reloaded.api_keys.google, 'google-key');
    assert.equal(reloaded.api_keys.yes24, 'yes24-key');
    assert.equal(restarted.saveConfig({ api_keys: { naver_client_secret: '' } }), true);
    const cleared = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
    assert.equal(cleared.api_keys.naver_client_id, 'fixture-id');
    assert.equal(cleared.api_keys.naver_client_secret, '');
    const invalid = manager.normalizeConfig({ api_keys: { naver_client_id: {}, naver_client_secret: ['secret'] } });
    assert.equal(invalid.api_keys.naver_client_id, '');
    assert.equal(invalid.api_keys.naver_client_secret, '');
    const bounded = manager.normalizeConfig({ api_keys: { naver_client_id: 'x'.repeat(1200), naver_client_secret: 'y'.repeat(1200) } });
    assert.equal(bounded.api_keys.naver_client_id.length, 1024);
    assert.equal(bounded.api_keys.naver_client_secret.length, 1024);
});

test('폐기한 네이버 발급처 설정은 저장에서 제외하고 기존 인증값은 유지한다', t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-naver-migration-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    writeDataConfig(root, {
        naver_photo_api: 'legacy',
        api_keys: { naver_client_id: ' saved-id ', naver_client_secret: ' saved-secret ' },
    });
    const manager = new ConfigManager(root, root, { platform: 'linux' });
    const loaded = manager.loadConfig();
    assert.equal(Object.hasOwn(loaded, 'naver_photo_api'), false);
    assert.equal(loaded.api_keys.naver_client_id, 'saved-id');
    assert.equal(loaded.api_keys.naver_client_secret, 'saved-secret');
    assert.equal(manager.saveConfig({ language: 'en', naver_photo_api: 'hub' }), true);
    const saved = JSON.parse(fs.readFileSync(dataConfigPath(root), 'utf8'));
    assert.equal(Object.hasOwn(saved, 'naver_photo_api'), false);
    const restarted = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
    assert.equal(Object.hasOwn(restarted, 'naver_photo_api'), false);
    assert.equal(restarted.api_keys.naver_client_id, 'saved-id');
    assert.equal(restarted.api_keys.naver_client_secret, 'saved-secret');
    const input = { naver_photo_api: 'legacy' };
    manager.normalizeConfig(input);
    assert.equal(input.naver_photo_api, 'legacy');
});

test('YES24 키와 기본 검색 API를 저장 후 다시 불러온다', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-yes24-'));
    try {
        const manager = new ConfigManager(root, root, { platform: 'linux' });
        assert.equal(manager.loadConfig().api_keys.yes24, '');
        manager.saveConfig({
            api_keys: { yes24: '  yk_live_test  ', aladin: 'aladin-key' },
            preferred_meta_api_comic: 'YES24',
            preferred_meta_api_book: 'YES24',
            preferred_meta_api_pdf: 'YES24',
        });
        manager.saveConfig({ api_keys: { google: 'google-key' } });
        const loaded = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
        assert.equal(loaded.api_keys.yes24, 'yk_live_test');
        assert.equal(loaded.api_keys.aladin, 'aladin-key');
        assert.equal(loaded.api_keys.google, 'google-key');
        assert.equal(loaded.preferred_meta_api_comic, 'YES24');
        assert.equal(loaded.preferred_meta_api_book, 'YES24');
        assert.equal(loaded.preferred_meta_api_pdf, 'YES24');
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('문피아 기본 검색 API를 저장 후 다시 불러온다', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-munpia-'));
    try {
        const manager = new ConfigManager(root, root, { platform: 'linux' });
        manager.loadConfig();
        manager.saveConfig({
            preferred_meta_api_comic: '문피아',
            preferred_meta_api_book: '문피아',
            preferred_meta_api_pdf: '문피아',
            last_meta_api: '문피아',
        });
        const loaded = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
        assert.equal(loaded.preferred_meta_api_comic, '문피아');
        assert.equal(loaded.preferred_meta_api_book, '문피아');
        assert.equal(loaded.preferred_meta_api_pdf, '문피아');
        assert.equal(loaded.last_meta_api, '문피아');
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('한국웹툰 기본 검색 API는 만화책 설정에서 저장 후 다시 불러온다', t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-kmas-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    const manager = new ConfigManager(root, root, { platform: 'linux' });
    manager.loadConfig();
    manager.saveConfig({
        preferred_meta_api_comic: '한국웹툰',
        preferred_meta_api_book: '한국웹툰',
        preferred_meta_api_pdf: '한국웹툰',
        last_meta_api: '한국웹툰',
    });
    const loaded = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
    assert.equal(loaded.preferred_meta_api_comic, '한국웹툰');
    assert.equal(loaded.preferred_meta_api_book, '리디북스');
    assert.equal(loaded.preferred_meta_api_pdf, '리디북스');
    assert.equal(loaded.last_meta_api, '한국웹툰');
    const migrated = manager.normalizeConfig({ last_meta_api: '한국웹툰' });
    assert.equal(migrated.preferred_meta_api_comic, '한국웹툰');
    assert.equal(migrated.preferred_meta_api_book, '리디북스');
    assert.equal(migrated.preferred_meta_api_pdf, '리디북스');
});

test('통합검색 기본 API 설정을 저장 후 다시 불러온다', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-unified-search-'));
    try {
        const manager = new ConfigManager(root, root, { platform: 'linux' });
        manager.loadConfig();
        manager.saveConfig({
            preferred_meta_api_comic: '통합검색',
            preferred_meta_api_book: '통합검색',
            preferred_meta_api_pdf: '통합검색',
            last_meta_api: '통합검색',
        });
        manager.saveConfig({ language: 'en' });
        const loaded = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
        assert.equal(loaded.preferred_meta_api_comic, '통합검색');
        assert.equal(loaded.preferred_meta_api_book, '통합검색');
        assert.equal(loaded.preferred_meta_api_pdf, '통합검색');
        assert.equal(loaded.last_meta_api, '통합검색');
        const migrated = manager.normalizeConfig({ last_meta_api: '통합검색' });
        assert.equal(migrated.preferred_meta_api_comic, '통합검색');
        assert.equal(migrated.preferred_meta_api_book, '통합검색');
        assert.equal(migrated.preferred_meta_api_pdf, '통합검색');
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('경로 목록과 즐겨찾기는 형식을 유지하며 중복을 제거한다', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-paths-'));
    try {
        writeDataConfig(root, {
            libraries: ['/Books/', '/Comics'],
            dup_check_folders: ['/books', '/Manga'],
            favorites: [
                '/Books/A',
                { name: 'A duplicate', path: '/books/a/' },
                { name: 'B', path: '/Books/B' },
            ],
        });
        const manager = new ConfigManager(root, root, { platform: 'linux' });
        const loaded = manager.loadConfig();
        assert.deepEqual(loaded.libraries, ['/Books/', '/Comics', '/Manga']);
        assert.deepEqual(loaded.dup_check_folders, loaded.libraries);
        assert.deepEqual(loaded.library_entries, [
            { path: '/Books/', alias: '', group: '' },
            { path: '/Comics', alias: '', group: '' },
            { path: '/Manga', alias: '', group: '' },
        ]);
        assert.deepEqual(loaded.favorites, ['/Books/A', { name: 'B', path: '/Books/B' }]);
        assert.deepEqual(loaded.folder_favorites, loaded.favorites);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('라이브러리 별칭, 그룹, 표기 순서를 저장하고 기존 경로 업데이트와 동기화한다', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-library-meta-'));
    try {
        writeDataConfig(root, {
            library_entries: [
                { path: '/Comics', alias: 'Comics NAS', group: 'NAS' },
                { path: '/Books', alias: 'Bookshelf', group: 'Local' },
            ],
        });
        const manager = new ConfigManager(root, root, { platform: 'linux' });
        const loaded = manager.loadConfig();
        assert.deepEqual(loaded.libraries, ['/Comics', '/Books']);
        assert.deepEqual(loaded.library_entries, [
            { path: '/Comics', alias: 'Comics NAS', group: 'NAS' },
            { path: '/Books', alias: 'Bookshelf', group: 'Local' },
        ]);

        manager.updateConfig({
            libraries: ['/Books', '/Manga'],
            dup_check_folders: ['/Books', '/Manga'],
        });
        const saved = JSON.parse(fs.readFileSync(dataConfigPath(root), 'utf8'));
        assert.deepEqual(saved.libraries, ['/Books', '/Manga']);
        assert.deepEqual(saved.library_entries, [
            { path: '/Books', alias: 'Bookshelf', group: 'Local' },
            { path: '/Manga', alias: '', group: '' },
        ]);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('config가 없으면 기본 설정을 생성한다', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-default-'));
    try {
        const manager = new ConfigManager(root, root, { platform: 'linux' });
        const loaded = manager.loadConfig();
        assert.equal(fs.existsSync(dataConfigPath(root)), true);
        assert.equal(loaded.target_format, 'none');
        assert.equal(loaded.completion_sound, 'Default.wav');
        assert.equal(loaded.last_tab_id, 'folder');
        assert.equal(loaded.folder_last_path, '');
        assert.equal(loaded.folder_last_source, 'folder');
        assert.equal(loaded.folder_last_collection_id, '');
        assert.deepEqual(loaded.folder_goto_history, []);
        assert.deepEqual(loaded.folder_search_history, []);
        assert.equal(loaded.last_meta_api, '리디북스');
        assert.equal(loaded.preferred_meta_api_comic, '리디북스');
        assert.equal(loaded.preferred_meta_api_book, '리디북스');
        assert.equal(loaded.preferred_meta_api_pdf, '리디북스');
        assert.equal(loaded.renamer_default_cap_opt, false);
        assert.equal(loaded.renamer_default_exif_opt, false);
        assert.equal(loaded.font_family, 'Noto Sans KR');
        assert.equal(loaded.api_keys.ai_gemini_key, '');
        assert.equal(loaded.api_keys.ai_openai_key, '');
        assert.equal(loaded.api_keys.tts_openai_key, '');
        assert.equal(loaded.api_keys.tts_google_key, '');
        assert.deepEqual(loaded.viewer_paths, {
            comic: '',
            epub: '',
            pdf: '',
            text: '',
        });
        assert.equal(loaded.viewer_x, null);
        assert.equal(loaded.viewer_y, null);
        assert.equal(loaded.viewer_width, 1280);
        assert.equal(loaded.viewer_height, 860);
        assert.equal(loaded.viewer_is_maximized, false);
        assert.equal(loaded.audio_viewer_x, null);
        assert.equal(loaded.audio_viewer_y, null);
        assert.equal(loaded.audio_viewer_width, 1280);
        assert.equal(loaded.audio_viewer_height, 860);
        assert.equal(loaded.audio_viewer_is_maximized, false);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('기존 AI 표지 검색 키를 선택된 제공자 전용 키로 이전한다', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-ai-key-'));
    try {
        writeDataConfig(root, {
            api_keys: {
                ai_provider: 'OpenAI',
                ai_key: 'sk-legacy',
            },
        });
        const manager = new ConfigManager(root, root, { platform: 'linux' });
        const loaded = manager.loadConfig();
        assert.equal(loaded.api_keys.ai_provider, 'OpenAI');
        assert.equal(loaded.api_keys.ai_openai_key, 'sk-legacy');
        assert.equal(loaded.api_keys.ai_gemini_key, '');
        assert.equal(loaded.api_keys.ai_key, 'sk-legacy');
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('기존 마지막 검색 API를 책 타입별 기본 검색 API로 승계한다', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-meta-api-'));
    try {
        writeDataConfig(root, {
            last_meta_api: 'Google Books',
        });
        const manager = new ConfigManager(root, root, { platform: 'linux' });
        const loaded = manager.loadConfig();
        assert.equal(loaded.preferred_meta_api_comic, 'Google Books');
        assert.equal(loaded.preferred_meta_api_book, 'Google Books');
        assert.equal(loaded.preferred_meta_api_pdf, 'Google Books');
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('기존 Default 글꼴 설정은 Noto Sans KR 기본값으로 정규화한다', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-font-default-'));
    try {
        writeDataConfig(root, {
            font_family: 'Default',
        });
        const manager = new ConfigManager(root, root, { platform: 'linux' });
        const loaded = manager.loadConfig();
        assert.equal(loaded.font_family, 'Noto Sans KR');
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('손상된 config를 백업하고 안전한 기본값으로 복구한다', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-corrupt-'));
    try {
        const configPath = dataConfigPath(root);
        fs.mkdirSync(path.dirname(configPath), { recursive: true });
        fs.writeFileSync(configPath, '{broken');
        const manager = new ConfigManager(root, root, { platform: 'linux' });
        const loaded = manager.loadConfig();
        assert.equal(loaded.lang, 'ko');
        assert.equal(fs.existsSync(configPath), true);
        assert.equal(
            fs.readdirSync(path.dirname(configPath)).some(name => name.startsWith('config.json.corrupt-') && name.endsWith('.bak')),
            true,
        );
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('연속 부분 저장은 이전 변경과 임시 파일 정리를 유지한다', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-writes-'));
    try {
        const manager = new ConfigManager(root, root, { platform: 'linux' });
        manager.loadConfig();
        manager.updateConfig({ width: 1400 });
        manager.updateConfig({ height: 900 });
        manager.updateConfig({ viewer_width: 1440, viewer_height: 920, viewer_x: 30, viewer_y: 40, viewer_is_maximized: true });
        manager.updateConfig({ audio_viewer_width: 1180, audio_viewer_height: 760, audio_viewer_x: 80, audio_viewer_y: 90, audio_viewer_is_maximized: false });
        manager.updateConfig({ viewer_paths: { comic: 'C:/Tools/comic.exe' } });
        manager.updateConfig({ viewer_paths: { pdf: 'C:/Tools/pdf.exe' } });
        manager.updateConfig({ folder_view_mode: 'tile' });
        const configPath = dataConfigPath(root);
        const saved = JSON.parse(fs.readFileSync(configPath, 'utf8'));
        assert.equal(saved.width, 1400);
        assert.equal(saved.height, 900);
        assert.equal(saved.viewer_width, 1440);
        assert.equal(saved.viewer_height, 920);
        assert.equal(saved.viewer_x, 30);
        assert.equal(saved.viewer_y, 40);
        assert.equal(saved.viewer_is_maximized, true);
        assert.equal(saved.audio_viewer_width, 1180);
        assert.equal(saved.audio_viewer_height, 760);
        assert.equal(saved.audio_viewer_x, 80);
        assert.equal(saved.audio_viewer_y, 90);
        assert.equal(saved.audio_viewer_is_maximized, false);
        assert.equal(saved.viewer_paths.comic, 'C:/Tools/comic.exe');
        assert.equal(saved.viewer_paths.pdf, 'C:/Tools/pdf.exe');
        assert.equal(saved.viewer_paths.epub, '');
        assert.equal(saved.viewer_paths.text, '');
        assert.equal(saved.folder_view_mode, 'tile');
        assert.deepEqual(fs.readdirSync(path.dirname(configPath)).filter(name => name.endsWith('.tmp')), []);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('언어 부분 저장은 lang과 language를 같은 값으로 동기화한다', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-language-'));
    try {
        writeDataConfig(root, {
            lang: 'ko',
            language: 'ko',
        });
        const manager = new ConfigManager(root, root, { platform: 'linux' });
        manager.loadConfig();
        manager.updateConfig({ lang: 'en' });
        let saved = JSON.parse(fs.readFileSync(dataConfigPath(root), 'utf8'));
        assert.equal(saved.lang, 'en');
        assert.equal(saved.language, 'en');

        manager.updateConfig({ language: 'ja' });
        saved = JSON.parse(fs.readFileSync(dataConfigPath(root), 'utf8'));
        assert.equal(saved.lang, 'ja');
        assert.equal(saved.language, 'ja');
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('루트의 기존 config.json은 BookManagerData/config.json으로 복사해 읽는다', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-legacy-'));
    try {
        fs.writeFileSync(path.join(root, 'config.json'), JSON.stringify({
            language: 'en',
            target_format: 'cbz',
        }));
        const manager = new ConfigManager(root, root, { platform: 'linux' });
        const loaded = manager.loadConfig();
        assert.equal(loaded.language, 'en');
        assert.equal(loaded.target_format, 'cbz');
        assert.equal(fs.existsSync(dataConfigPath(root)), true);
        assert.equal(fs.existsSync(path.join(root, 'config.json')), true);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('userData의 기존 config.json도 BookManagerData/config.json으로 복사해 읽는다', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-userdata-'));
    const userData = path.join(root, 'userdata');
    const executableDir = path.join(root, 'app');
    try {
        fs.mkdirSync(userData, { recursive: true });
        fs.writeFileSync(path.join(userData, 'config.json'), JSON.stringify({
            language: 'ja',
            play_sound: false,
        }));
        const manager = new ConfigManager(userData, executableDir, { platform: 'linux' });
        const loaded = manager.loadConfig();
        assert.equal(loaded.language, 'ja');
        assert.equal(loaded.play_sound, false);
        assert.equal(fs.existsSync(dataConfigPath(executableDir)), true);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('기존 data 폴더는 BookManagerData로 이동해 읽는다', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-legacy-data-'));
    try {
        const configPath = legacyDataConfigPath(root);
        fs.mkdirSync(path.join(root, 'data', 'thumbnails'), { recursive: true });
        fs.writeFileSync(configPath, JSON.stringify({
            language: 'en',
            target_format: 'zip',
        }));
        fs.writeFileSync(path.join(root, 'data', 'library.db'), 'db');
        fs.writeFileSync(path.join(root, 'data', 'thumbnails', 'cover.jpg'), 'cover');

        const manager = new ConfigManager(root, root, { platform: 'linux' });
        const loaded = manager.loadConfig();
        assert.equal(loaded.language, 'en');
        assert.equal(loaded.target_format, 'zip');
        assert.equal(fs.existsSync(path.join(root, 'data')), false);
        assert.equal(fs.existsSync(dataConfigPath(root)), true);
        assert.equal(fs.readFileSync(path.join(root, 'BookManagerData', 'library.db'), 'utf8'), 'db');
        assert.equal(fs.readFileSync(path.join(root, 'BookManagerData', 'thumbnails', 'cover.jpg'), 'utf8'), 'cover');
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('macOS 앱 번들 내부 data의 기존 config도 Application Support로 복사해 읽는다', () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-mac-bundle-'));
    const executableDir = path.join(root, 'BookManager.app', 'Contents', 'MacOS');
    try {
        fs.mkdirSync(path.join(executableDir, 'data'), { recursive: true });
        fs.writeFileSync(path.join(executableDir, 'data', 'config.json'), JSON.stringify({
            language: 'en',
            target_format: 'webp',
        }));
        const manager = new ConfigManager(root, executableDir, { platform: 'darwin', env: { HOME: root } });
        const loaded = manager.loadConfig();
        assert.equal(loaded.language, 'en');
        assert.equal(loaded.target_format, 'webp');
        assert.equal(fs.existsSync(manager.configPath), true);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test('신규 제공자 기본값과 인증 및 지역 설정은 저장 후 유지되고 부분 저장 시 보존된다', t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-providers-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    writeDataConfig(root, { preferred_meta_api_book: 'Kobo' });
    const manager = new ConfigManager(root, root, { platform: 'linux' });
    assert.equal(manager.loadConfig().preferred_meta_api_audio, 'Kobo');
    assert.equal(manager.saveConfig({
        preferred_meta_api_comic: 'Hardcover', preferred_meta_api_book: 'Open Library',
        preferred_meta_api_pdf: 'iTunes', preferred_meta_api_audio: 'AudNexus',
        api_keys: { hardcover: ' Bearer hc_test ' },
        metadata_providers: { itunes_country: 'JP', kobo_country: 'ca', kobo_language: 'fr', audible_region: 'uk' },
    }), true);
    manager.saveConfig({ metadata_providers: { itunes_cover_resolution: 'standard' }, api_keys: { google: 'google-key' } });
    const loaded = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
    assert.equal(loaded.preferred_meta_api_comic, 'Hardcover');
    assert.equal(loaded.preferred_meta_api_book, 'Open Library');
    assert.equal(loaded.preferred_meta_api_pdf, 'iTunes');
    assert.equal(loaded.preferred_meta_api_audio, 'AudNexus');
    assert.equal(loaded.api_keys.hardcover, 'hc_test');
    assert.deepEqual(loaded.metadata_providers, {
        itunes_country: 'JP', itunes_cover_resolution: 'standard',
        kobo_country: 'ca', kobo_language: 'fr', audible_region: 'uk',
    });
    const normalized = manager.normalizeConfig({ preferred_meta_api_audio: 'Libro.fm', preferred_meta_api_book: 'Audible' });
    assert.equal(normalized.preferred_meta_api_audio, 'Libro.fm');
    assert.equal(normalized.preferred_meta_api_book, '리디북스');
});

test('검색 소스 토글은 부분 저장과 재실행에도 유지되고 비활성 기본값은 복구한다', t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-provider-toggles-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    writeDataConfig(root, {
        preferred_meta_api_comic: '리디북스', preferred_meta_api_book: 'Kobo',
        preferred_meta_api_pdf: 'Hardcover', preferred_meta_api_audio: 'Audible',
        api_keys: { hardcover: 'saved-token' },
        metadata_providers: { kobo_country: 'jp' },
    });
    const manager = new ConfigManager(root, root, { platform: 'linux' });
    assert.deepEqual(manager.loadConfig().metadata_api_enabled, normalizeMetadataApiEnabled());
    assert.equal(manager.saveConfig({ metadata_api_enabled: { '리디북스': false, Kobo: false, Audible: false } }), true);
    assert.equal(manager.saveConfig({ metadata_api_enabled: { Hardcover: false, unknown: false } }), true);
    assert.equal(manager.saveConfig({ language: 'en' }), true);
    const loaded = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
    assert.deepEqual(loaded.metadata_api_enabled, normalizeMetadataApiEnabled({ '리디북스': false, Kobo: false, Audible: false, Hardcover: false }));
    for (const type of ['comic', 'book', 'pdf', 'audio']) {
        assert.equal(loaded[`preferred_meta_api_${type}`], '문피아');
    }
    assert.equal(loaded.api_keys.hardcover, 'saved-token');
    assert.equal(loaded.metadata_providers.kobo_country, 'jp');
    assert.equal(manager.saveConfig({ metadata_api_enabled: { Hardcover: true } }), true);
    const reenabled = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
    assert.equal(reenabled.metadata_api_enabled.Hardcover, true);
    assert.equal(reenabled.metadata_api_enabled.Kobo, false);
    assert.equal(reenabled.api_keys.hardcover, 'saved-token');
});

test('사용 가능한 활성 소스로 기본값을 복구하고 모든 검색 소스가 꺼진 상태도 저장한다', t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-provider-all-off-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    const manager = new ConfigManager(root, root, { platform: 'linux' });
    manager.loadConfig();
    const disabled = Object.fromEntries(Object.keys(normalizeMetadataApiEnabled()).map(source => [source, false]));
    assert.equal(manager.saveConfig({ metadata_api_enabled: disabled, api_keys: { yes24: 'saved-key' } }), true);
    const loaded = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
    assert.deepEqual(loaded.metadata_api_enabled, disabled);
    for (const type of ['comic', 'book', 'pdf', 'audio']) {
        assert.equal(loaded[`preferred_meta_api_${type}`], '통합검색');
    }
    for (const apiKeys of [{}, { hardcover: 'Bearer' }, { hardcover: 'Bearer token' }]) {
        const normalized = manager.normalizeConfig({
            preferred_meta_api_book: '리디북스',
            metadata_api_enabled: { ...disabled, Hardcover: true },
            api_keys: apiKeys,
        });
        assert.equal(normalized.preferred_meta_api_book, apiKeys.hardcover === 'Bearer token' ? 'Hardcover' : '통합검색');
    }
});

test('앱 색상과 밝기를 부분 저장하고 재시작해도 언어·서재·독서 설정이 유지된다', t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-appearance-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    const manager = new ConfigManager(root, root, { platform: 'linux' });
    writeDataConfig(root, { lang: 'ja', libraries: [root], viewer_theme: 'sepia', font_scale: 125 });
    const before = manager.loadConfig();
    assert.equal(manager.saveConfig({ app_accent: 'rose', app_color_mode: 'dark' }), true);
    const surfaces = {
        app_style: 'classic', app_radius: 'square', app_background: 'dots',
        app_top_glow: 40, app_surface_opacity: 88, app_surface_brightness: 30,
    };
    assert.equal(manager.saveConfig(surfaces), true);
    const after = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
    for (const [key, value] of Object.entries(surfaces)) assert.equal(after[key], value, key);
    assert.equal(after.app_accent, 'rose');
    assert.equal(after.app_color_mode, 'dark');
    assert.equal(after.language, 'ja');
    assert.equal(after.lang, after.language);
    assert.equal(after.viewer_theme, 'sepia');
    assert.equal(after.font_scale, 125);
    assert.deepEqual(after.libraries, before.libraries);

    const pattern = { app_background: 'kr-dancheong', app_pattern_scale: 135, app_pattern_density: 0 };
    assert.equal(manager.saveConfig(pattern), true);
    const restored = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
    for (const [key, value] of Object.entries({ ...surfaces, ...pattern })) assert.equal(restored[key], value, key);
    assert.equal(manager.saveConfig({ app_pattern_density: null }), true);
    const reset = new ConfigManager(root, root, { platform: 'linux' }).loadConfig();
    assert.equal(reset.app_pattern_density, null);
    assert.equal(reset.app_background, pattern.app_background);
    assert.deepEqual(reset.libraries, before.libraries);
});

test('문자열 탭 ID 없이 저장한 이전 번호는 기본 폴더 ID에 덮이지 않는다', t => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'bookmanager-config-tabs-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    const manager = new ConfigManager(root, root, { platform: 'linux' });
    assert.equal(manager.normalizeConfig({}).last_tab_id, 'folder');
    assert.equal(manager.normalizeConfig({ last_tab_index: 4 }).last_tab_id, null);
    assert.equal(manager.normalizeConfig({ last_tab_index: 4, last_tab_id: 'tools' }).last_tab_id, 'tools');
});
