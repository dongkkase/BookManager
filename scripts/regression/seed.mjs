import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { resolveAppDataDir, resolveLibraryDbPath } from './electron/dataPaths.js';
import { LibraryDB } from './electron/database/library_db.js';

const root = process.env.BOOKMANAGER_CHECK;
const base = path.dirname(fileURLToPath(import.meta.url));
assert.equal(base, path.join(root, 'app'));
assert.equal(process.env.HOME, path.join(root, 'home'));
const data = resolveAppDataDir(base);
assert(data.startsWith(root + path.sep));
const books = path.join(root, '서재');
fs.mkdirSync(books);
fs.mkdirSync(data, { recursive: true });
const libraries = process.argv[2] === 'empty' ? [] : [books];
const config = {
    libraries, dup_check_folders: libraries, lang: 'ko', language: 'ko',
    folder_last_source: 'dashboard', last_tab_id: 'folder',
    motion_preference: 'reduced', hardware_acceleration: false,
    telemetry_usage_stats: false, telemetry_error_reports: false,
    play_sound: false, mac_cursor_compatibility: false,
    width: 1440, height: 960, x: 50, y: 26,
};
fs.writeFileSync(path.join(data, 'config.json'), JSON.stringify(config));
const db = new LibraryDB({ dbPath: resolveLibraryDbPath(base) });
const names = ['별의 항해자', '여름의 문장', '검은 숲', '기억의 정원', '도시의 밤', '사소한 기쁨', '파도의 이름', '시간 수집가'];
const authors = ['윤서린', '이하진', '정은재', '박서연', '김도윤', '한지민', '강서린', '이로운'];
try {
    for (const [index, title] of names.entries()) {
        const file = path.join(books, title + '.txt');
        fs.writeFileSync(file, (title + '\n\n미리보기 전용 본문입니다.\n').repeat(130));
        if (!libraries.length) continue;
        const stat = fs.statSync(file);
        await db.upsertFileInfo({
            path: file, title, writer: authors[index], mtime: stat.mtimeMs / 1000, size: stat.size,
            ext: '.txt', genre: '소설', pages: 100, has_metadata: 1,
        });
        if (index === 0 || index === 3) {
            await db.upsertReadingState(file, {
                format: 'txt', pageIndex: index === 0 ? 63 : 31, pageCount: 100,
                scrollPercent: index === 0 ? 64 : 32,
                lastReadAt: '2026-12-1' + (7 - index) + 'T06:20:00.000Z',
            });
        }
    }
} finally {
    await db.close();
}
