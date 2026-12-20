import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { isDeepStrictEqual } from 'node:util';

// A running copy of the earlier dev app can still hold the repository's original lock.
const project = fileURLToPath(new URL('..', import.meta.url));
const lockRoot = path.basename(project) === 'legacy2' && path.basename(path.dirname(project)) === 'backup'
    ? path.resolve(project, '../..') : project;
const defaultLock = path.join(lockRoot, '.cache', 'dev-settings.lock');

function revision(file) {
    const stat = fs.statSync(file, { throwIfNoEntry: false });
    return stat && [stat.ino, stat.mtimeMs, stat.size].join('/');
}

// 각 앱은 전체 설정을 캐시한다. 다른 앱의 저장 이후에는 이 앱이 바꾼 키만 적용한다.
function changedSettings(previous, updates) {
    const patch = Object.fromEntries(Object.entries(updates).filter(([key, value]) => (
        !isDeepStrictEqual(previous[key], value)
        || (key === 'telemetry_error_reports' || key === 'telemetry_usage_stats') && value === false
    )));
    // ConfigManager.saveConfig가 하위 키 단위로 합치는 설정은 변경한 하위 키만 전달한다.
    for (const key of ['viewer_paths', 'metadata_providers', 'metadata_api_enabled', 'api_keys']) {
        if (!patch[key] || !previous[key]) continue;
        patch[key] = Object.fromEntries(Object.entries(patch[key]).filter(([name, value]) => (
            !isDeepStrictEqual(previous[key][name], value)
        )));
    }
    return patch;
}

export function shareDevelopmentConfig(manager, lockPath = defaultLock) {
    const read = manager.getConfig.bind(manager);
    const save = manager.saveConfig.bind(manager);
    const load = manager.loadConfig.bind(manager);
    const Database = createRequire(path.resolve('package.json'))('better-sqlite3');
    let seen;
    let reading = false;

    manager.loadConfig = () => {
        const before = revision(manager.configPath);
        seen = undefined;
        const loaded = load();
        seen ??= before;
        return loaded;
    };

    function refresh() {
        const current = revision(manager.configPath);
        if (current === seen) return false;
        // 실행 중 잘못된 파일을 읽어도 초기 설정으로 덮어쓰거나 라이브러리를 정리하지 않는다.
        const data = JSON.parse(fs.readFileSync(manager.configPath, 'utf8'));
        if (!data || typeof data !== 'object' || Array.isArray(data)) throw new Error('Invalid shared settings');
        const config = manager.normalizeConfig(data);
        manager.configLoadTrusted = !manager.configInitializationFailed
            && data.library_data_prune_pending !== true && manager.hasTrustedLibraryPaths(data);
        if (!manager.configLoadTrusted) config.library_data_prune_pending = true;
        manager.libraryDataPruneReady = manager.configInitialized && manager.configLoadTrusted;
        manager.config = config;
        seen = current;
        return true;
    }

    manager.getConfig = () => {
        // 같은 IPC 요청에서 여러 번 조회해도 저장 직전까지 하나의 기준값을 사용한다.
        if (reading) return read();
        try {
            refresh();
            reading = true;
            queueMicrotask(() => { reading = false; });
        } catch {
            manager.configLoadTrusted = false;
            manager.libraryDataPruneReady = false;
        }
        return read();
    };

    manager.saveConfig = (updates, options) => {
        // 잠금은 개발 캐시에서만 획득한다. 프로세스가 중단돼도 SQLite가 잠금을 해제한다.
        let lock;
        try {
            fs.mkdirSync(path.dirname(lockPath), { recursive: true, mode: 0o700 });
            lock = new Database(lockPath, { timeout: 1500 });
            return lock.transaction(() => {
                const previous = read();
                const patch = refresh() && previous ? changedSettings(previous, updates || {}) : updates;
                const saved = save(patch, options);
                if (saved) seen = revision(manager.configPath);
                return saved;
            }).immediate();
        } catch (error) {
            manager.lastSaveFailure = { error, stage: 'config-write' };
            return false;
        } finally {
            reading = false;
            lock?.close();
        }
    };
}
