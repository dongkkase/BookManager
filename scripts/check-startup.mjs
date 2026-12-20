import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { LibraryDB } from '../backup/legacy2/electron/database/library_db.js';

const schema = db => db.prepare("SELECT type, name, sql FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%' AND sql IS NOT NULL ORDER BY type, name").all()
    .map(row => ({ ...row, sql: row.sql.replace(/\s+/g, ' ').replace(/\s+([,)])/g, '$1').replace(/\( /g, '(') }));

async function fixture(executable, mode) {
    const temp = mkdtempSync(join(realpathSync(tmpdir()), 'bm-startup-'));
    const catalog = join(temp, 'catalog');
    const portable = join(temp, 'data');
    const source = mode === 'fresh' ? catalog : portable;
    const dbPath = join(source, 'library.db');
    const folder = join(temp, 'books');
    const read = name => readFileSync(join(source, name));
    const start = () => spawnSync(executable, ['--startup-fixture'], {
        env: { ...process.env, BM_NATIVE_PROFILE: join(temp, 'rust'), BM_LEGACY_DATA: catalog, BM_LEGACY_ANNOTATIONS: '' },
        encoding: 'utf8', timeout: 30000,
    });
    const success = () => {
        const result = start();
        assert.equal(result.status, 0, result.stderr);
        return JSON.parse(result.stdout);
    };
    let library;
    try {
        mkdirSync(folder, { mode: 0o700 });
        if (mode === 'fresh') {
            assert.deepEqual(success(), { origin: 'Created', roots: 0, books: 0, reading: 0, page: null });
            const reference = new LibraryDB({ dbPath: join(temp, 'reference.db') });
            try {
                const db = reference.getConnection();
                const native = new db.constructor(dbPath, { readonly: true, fileMustExist: true });
                try {
                    assert.deepEqual(schema(native), schema(db));
                    assert.equal(native.pragma('quick_check', { simple: true }), 'ok');
                } finally {
                    native.close();
                }
            } finally {
                reference.close();
            }
        } else {
            mkdirSync(portable, { mode: 0o700 });
        }
        library = new LibraryDB({ dbPath });
        const path = join(folder, 'book.pdf');
        copyFileSync('examples/books/01 Coast.pdf', path);
        const { size, mtimeMs } = statSync(path);
        await library.upsertFileInfo({ path, size, mtime: mtimeMs, title: 'PDF' });
        await library.upsertReadingState(library.normalizeFilePath(path), {
            format: 'pdf', pageIndex: 3, pageCount: 12, status: 'reading',
        });
        library.close();
        library = undefined;
        writeFileSync(join(source, 'config.json'), JSON.stringify({ libraries: [folder], favorites: [folder] }));
        if (mode === 'invalid') {
            writeFileSync(join(source, '.portable-data-migration.json'), '{"version":9,"completed":true}');
            assert.equal(start().status, 1);
            assert.ok(!existsSync(catalog));
            return;
        }
        const previous = read('library.db');
        const config = read('config.json');
        const expected = { origin: 'Existing', roots: 1, books: 1, reading: 1, page: 3 };
        assert.deepEqual(success(), { ...expected, origin: mode === 'fresh' ? 'Existing' : 'Migrated' });
        assert.deepEqual(success(), expected);
        if (mode === 'migrate') {
            assert.deepEqual(read('library.db'), previous);
            assert.deepEqual(read('config.json'), config);
        }
    } finally {
        library?.close();
        rmSync(temp, { recursive: true, force: true });
    }
}

export async function checkStartup({ run, executable }) {
    for (const mode of ['fresh', 'migrate', 'invalid']) await fixture(executable, mode);
    for (const [key, stage] of [['loading', 1], ['reading', 2], ['ready', 3], ['failed', 4], ['end', 0]]) {
        assert.equal((await run('boot-' + key)).boot, stage);
    }
    console.log('시작 · 새 DB 구조와 기존 앱의 쓰기, 이전·재실행, 손상 감지, 시작 화면을 확인했습니다.');
}
