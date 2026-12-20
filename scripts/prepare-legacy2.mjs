import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const cwd = fileURLToPath(new URL('../backup/legacy2/', import.meta.url));
const modules = join(cwd, 'node_modules');
if (!existsSync(modules)) {
    console.log('[BookManager] 처음 실행하는 Electron 개편판에 필요한 패키지를 backup/legacy2에 설치합니다.');
    const result = spawnSync(process.execPath, [process.env.npm_execpath, 'ci', '--include=dev'], {
        cwd, stdio: 'inherit',
    });
    if (result.error) throw result.error;
    if (result.status !== 0) process.exit(result.status ?? 1);
}
for (const entry of ['electron/path.txt', 'vite/package.json', 'better-sqlite3/package.json']) {
    if (!existsSync(join(modules, entry))) {
        console.error('[BookManager] Electron 의존성이 불완전합니다. npm run legacy2:install 후 다시 실행하세요.');
        process.exit(1);
    }
}
