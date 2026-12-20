// Run the existing database implementation with its own SQLite ABI. No UI,
// startup or migration code from the archived application touches a real profile.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { once } from 'node:events';
import { spawn, spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { extname, join } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const archived = join(root, 'backup/legacy2/node_modules/electron/dist/Electron.app/Contents/MacOS/Electron');
const executable = join(root, 'dist/BookManager QA.app/Contents/MacOS/BookManager');

async function verify() {
    const { LibraryDB } = await import('../backup/legacy2/electron/database/library_db.js');
    const { ContentIndexDB } = await import('../backup/legacy2/electron/database/content_index_db.js');
    const { readingListsRequest } = await import('../backup/legacy2/electron/readingLists.js');
    const temp = mkdtempSync(join(realpathSync(tmpdir()), 'bm-interop-'));
    const source = join(temp, 'catalog');
    const folder = join(temp, 'books');
    const fixture = join(temp, 'selection.json');
    const library = new LibraryDB({ dbPath: join(source, 'library.db') });
    const body = new ContentIndexDB({ userDataPath: source });
    const lists = (operation, args) => readingListsRequest(library, { operation, ...args }, [folder]);
    let child;
    try {
        mkdirSync(folder, { mode: 0o700 });
        mkdirSync(source, { mode: 0o700 });
        const db = library.getConnection();
        const selection = { organize: true };
        for (const file of readdirSync(join(root, 'examples/books'))) {
            const format = extname(file).slice(1);
            if (!['pdf', 'epub'].includes(format)) continue;
            const path = join(folder, file);
            copyFileSync(join(root, 'examples/books', file), path);
            const { size, mtimeMs } = statSync(path);
            await library.upsertFileInfo({ path, size, mtime: mtimeMs, title: format.toUpperCase(),
                tags: '여행 | 해안 | 여행', publisher: '서점', publish_date: '2021-04-05', penciller: '그림' });
            selection[format] = library.normalizeFilePath(path);
        }
        const { pdf, epub } = selection;
        assert.ok(pdf && epub);
        writeFileSync(fixture, JSON.stringify(selection));
        writeFileSync(join(source, 'config.json'), JSON.stringify({ libraries: [folder], favorites: [folder] }));
        const seed = await library.upsertReadingState(pdf, {
            format: 'pdf', pageIndex: 1, pageCount: 12, status: 'reading',
        });
        const { readingActivityDate } = await import('../backup/legacy2/electron/readingActivity.js');
        const today = readingActivityDate();
        const month = today.slice(0, 7);
        const { source_id: sourceId, current_epoch_id: epoch } = db.prepare('SELECT * FROM local_reading_activity_identity').get();
        db.prepare('INSERT INTO reading_daily_activity (date,path,seconds,reading_epoch_id) VALUES (?,?,?,?)')
            .run(today, pdf, 58.95, epoch);
        const stamp = new Date().toISOString();
        for (const [device, seconds, generation, removed] of [
            [sourceId, 58, epoch, null], ['tablet', 62, epoch, null], ['phone', 8, epoch, null],
            ['previous', 120, 'old', null], ['removed', 200, epoch, stamp],
        ]) {
            db.prepare('INSERT INTO synced_reading_activity_days (device_id,local_date,duration_seconds,page_turn_count,' +
                'book_keys_json,epoch_id,revision,writer_device_id,updated_at,deleted_at) VALUES (?,?,?,?,?,?,1,?,?,?)')
                .run(device, today, seconds, 2, JSON.stringify(['reading_book_' + 'a'.repeat(64)]), generation, device, stamp, removed);
        }
        const checkJournal = async () => {
            const old = await lists('dashboard', { month });
            const day = old.days.find(item => item.date === today);
            const actual = (await step('organize-journal')).journal;
            assert.deepEqual(actual, {
                ...old.totals, date: today, selectedSeconds: day.seconds, bookCount: day.bookCount,
                syncedSeconds: day.syncedSeconds, syncedBookCount: day.syncedBookCount, pageTurnCount: day.pageTurnCount,
                devices: old.sync.syncedDevices,
            });
            return actual;
        };
        assert.ok(await library.prepareSearchIndex());
        const env = { ...process.env, BM_NATIVE_PROFILE: join(temp, 'rust'), BM_LEGACY_DATA: source,
            BM_LEGACY_ANNOTATIONS: '', HOME: temp, CFFIXED_USER_HOME: temp };
        for (const key of ['BM_READER_PICTURES', 'BM_GPUI_PICTURES', 'ELECTRON_RUN_AS_NODE']) delete env[key];
        if (process.env.BM_INTEROP_PICTURES) env.BM_GPUI_PICTURES = process.env.BM_INTEROP_PICTURES;
        child = spawn(executable, ['--linked-fixture', '--reader-check', fixture], {
            cwd: temp, env, stdio: ['pipe', 'pipe', 'inherit'],
        });
        const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
        async function step(command) {
            if (command) child.stdin.write(command + '\n');
            const expected = command || 'dashboard';
            const deadline = setTimeout(() => child.kill(), 25000);
            try {
                for (;;) {
                    const { done, value } = await lines.next();
                    if (done) throw new Error('GPUI 검사 중단 · ' + expected);
                    if (!value.startsWith('BM ')) continue;
                    const result = JSON.parse(value.slice(3));
                    assert.equal(result.stage, expected);
                    assert.ok(!result.error);
                    return result;
                }
            } finally {
                clearTimeout(deadline);
            }
        }
        const first = await step();
        assert.ok(first.shared && first.reading === 1 && first.count === 2);
        assert.equal((await checkJournal()).seconds, 128);
        assert.equal((await step('organize-month')).journal.syncedSeconds, 70);
        console.log('달력 · 기기 중복과 이전 통계를 제외하고 두 앱의 일별·월별 수치가 일치했습니다.');
        for (const op of ['address', 'go-to', 'invert', 'remember', 'revisit', 'recalled', 'groups', 'fold', 'expand', 'layout', 'layout-save', 'layout-right', 'rescan', 'layout-check']) await step('organize-' + op);
        for (const op of ['links', 'link-check', 'period', 'favorites']) await step('organize-' + op);
        assert.ok(statSync(folder).isDirectory());
        console.log('모아보기 · 순서·표시 설정, 일자별 검색과 정렬 복원, 즐겨찾기 폴더 복귀와 등록 해제를 확인했습니다.');
        console.log('폴더 · 경로와 선택 복원, 그룹 접기와 펼치기, 레이아웃 저장과 재조회를 확인했습니다.');
        await body.upsertDocumentTokens({ path: epub, library_path: folder, status: 'ok' }, ['조약돌검사', 'pdf']);
        assert.equal((await step('organize-content')).count, 1);
        assert.equal((await step('organize-combined')).count, 2);
        await step('organize-clear-query');
        await step('organize-index');
        await step('organize-index-changes');
        const initialIndex = await body.getStatus([folder]);
        assert.equal(initialIndex.readyCount, 2);
        assert.ok(initialIndex.tokenCount > 10);
        assert.equal((await body.search('조약돌검사', [folder])).length, 0);
        assert.deepEqual((await body.search('가게', [folder])).map(row => row.path), [epub]);
        assert.deepEqual((await body.search('blue', [folder])).map(row => row.path), [pdf]);
        const before = (await body.getDocument(epub)).indexed_at;
        await step('organize-index-changes');
        assert.equal((await body.getDocument(epub)).indexed_at, before);
        await step('organize-index-full');
        assert.equal((await body.getDocument(epub)).indexed_at, before);
        await step('organize-index-full');
        assert.notEqual((await body.getDocument(epub)).indexed_at, before);
        await step('organize-index-clear');
        assert.equal((await body.getStatus([folder])).totalCount, 2);
        await step('organize-index-clear');
        assert.equal((await body.getStatus([folder])).totalCount, 0);
        assert.equal(body.getConnection().pragma('integrity_check', { simple: true }), 'ok');
        console.log('본문 · 기존 색인 읽기, 합산 검색, 갱신·건너뛰기·재구축과 삭제 확인을 검사했습니다.');
        for (const op of ['tags', 'tag-choice', 'tag-apply', 'tag-all', 'tag-any', 'tag-reset']) await step('organize-' + op);
        console.log('태그 · 서재 범주와 PDF 키워드 분리, 모두 일치와 하나 이상 일치를 확인했습니다.');
        const open = await step('pdf');
        assert.equal(open.saved, seed.pageIndex);
        const turned = await step('next');
        assert.equal(turned.saved, 2);
        await step('close');
        const [saved] = await library.listReadingStatesByPaths([pdf]);
        assert.equal(saved.itemId, seed.itemId);
        assert.equal(saved.deviceId, seed.deviceId);
        assert.equal(saved.pageIndex, 2);
        assert.ok(saved.revision > seed.revision);
        console.log('PDF · 기존 앱의 위치에서 이어 읽고 같은 항목의 다음 쪽을 저장했습니다.');
        await step('epub');
        await step('next');
        await step('close');
        const [location] = await library.listReadingStatesByPaths([epub]);
        assert.equal(location.format, 'epub');
        assert.equal(location.locator.kind, 'normalized');
        assert.ok(location.locator.nativeAnchor);
        await step('organize-finish');
        assert.equal((await library.listReadingStatesByPaths([epub]))[0].status, 'completed');
        assert.ok(db.prepare('SELECT COUNT(*) AS n FROM reading_completions WHERE path=?').get(epub).n === 1);
        console.log('EPUB · 본문 위치와 완독 기록을 기존 앱에서 확인했습니다.');
        for (const op of ['organize-edit', 'organize-enter', 'organize-check',
            'organize-choose', 'organize-new', 'organize-enter', 'organize-wishes']) await step(op);
        const row = db.prepare('SELECT title,writer,rating FROM files WHERE path=?').get(pdf);
        assert.equal(row.title, '함께 걷는 해안');
        assert.equal(row.writer, '테스트 작가');
        assert.equal(Number(row.rating), 8.5);
        const overview = await lists('overview');
        assert.equal(overview.collections[0].count, 2);
        assert.ok(overview.wishlistCount >= 1);
        const id = overview.collections[0].id;
        assert.equal((await lists('membership', { id, paths: [pdf, epub] })).memberCount, 2);
        console.log('서재 · 서지 정보와 평점, 컬렉션, 읽고 싶은 책을 두 프로세스에서 확인했습니다.');
        for (const op of ['registry', 'key-escape', 'root', 'scan-dialog', 'key-escape']) await step('organize-' + op);
        assert.equal(await library.getLibraryScanState(folder), null);
        await step('organize-scan-smart');
        const scan = await library.getLibraryScanState(folder);
        assert.equal(scan.status, 'ready');
        assert.equal(scan.file_count, 2);
        assert.equal(scan.added_count, 2);
        const hash = createHash('sha1');
        for (const path of [pdf, epub].sort()) {
            const current = statSync(path);
            hash.update(path).update('\u001f').update(String(current.size)).update('\u001f').update(String(current.mtimeMs)).update('\u001e');
        }
        assert.equal(scan.fingerprint, 'sha1:2:' + hash.digest('hex'));
        assert.equal((await library.getTargetIndex(folder)).length, 2);
        await step('organize-scan-smart');
        assert.equal((await library.getLibraryScanState(folder)).added_count, 0);
        await step('organize-scan-force');
        await step('organize-scan-metadata');
        assert.equal((await library.getLibraryScanState(folder)).scan_reason, 'metadata');
        await step('organize-scan-selected');
        assert.ok(existsSync((await library.getFileInfo(epub)).thumb_path));
        assert.equal(JSON.parse(readFileSync(join(source, 'config.json'))).index_last_mtimes[folder], scan.fingerprint);
        assert.equal((await library.listReadingStatesByPaths([pdf]))[0].revision, saved.revision);
        assert.deepEqual(db.prepare('SELECT title,writer,rating FROM files WHERE path=?').get(pdf), row);
        console.log('갱신 · 스마트·강제·메타데이터와 선택 도서 갱신, 색인 서명과 읽기 기록 보존을 확인했습니다.');
        const duplicate = join(folder, 'test-other', pdf.split('/').at(-1));
        mkdirSync(join(folder, 'test-other'));
        copyFileSync(pdf, duplicate);
        const newHits = await step('organize-check-list');
        assert.deepEqual(newHits.matched, [2, 1]);
        await step('organize-dup-save');
        const cache = await library.getDupMatch(pdf);
        assert.equal(cache.dup_count, 1);
        assert.equal(cache.max_ratio, 100);
        assert.equal(cache.duplicate_matches[0].path, duplicate);
        assert.equal((await library.getDupMatch(epub)).dup_count, 0);
        assert.deepEqual((await step('organize-dup-off')).matched, [0, 0]);
        assert.deepEqual((await step('organize-dup-load')).matched, [2, 1]);
        rmSync(join(folder, 'test-other'), { recursive: true });
        assert.deepEqual((await step('organize-dup-load')).matched, [2, 0]);
        await step('organize-dup-clear');
        await step('organize-key-escape');
        assert.equal((await library.getDupMatch(pdf)).dup_count, 1);
        await step('organize-dup-clear');
        await step('organize-dup-delete');
        assert.equal(await library.getDupMatch(pdf), null);
        assert.equal((await library.getTargetIndex(folder)).length, 2);
        assert.equal((await step('missing')).count, 0);
        for (const n of [1, 3]) writeFileSync(join(folder, '권수 확인 ' + n + '권.txt'), 'fixture');
        assert.equal((await step('organize-gap-recheck')).count, 1);
        for (const n of [1, 3]) rmSync(join(folder, '권수 확인 ' + n + '권.txt'));
        assert.equal((await step('organize-gap-recheck')).count, 0);
        console.log('검사 · 다른 폴더의 새 후보, 0건과 복원, 결과 비우기와 취소, 색인과 디스크의 누락 권수를 확인했습니다.');
        await step('organize-work-books');
        assert.deepEqual((await step('organize-files-move')).moves, [2, 0, 0]);
        await step('organize-files-move-apply');
        const moved = [pdf, epub].map(file => join(folder, 'books', file.split('/').at(-1)));
        assert.ok(moved.every(path => existsSync(path)) && !existsSync(epub) && !existsSync(pdf));
        assert.equal((await lists('membership', { id, paths: moved })).memberCount, 2);
        assert.equal(db.prepare('SELECT direct_file_count FROM library_folders WHERE folder_path=?').get(join(folder, 'books')).direct_file_count, 2);
        await step('organize-key-undo');
        await step('organize-files-undo');
        assert.ok(!existsSync(join(folder, 'books')) && existsSync(pdf) && existsSync(epub));
        assert.equal((await lists('membership', { id, paths: [pdf, epub] })).memberCount, 2);
        console.log('이동 · 새 폴더 생성과 인덱스·컬렉션, 실행 취소 뒤 원본 경로 복원을 확인했습니다.');
        const originalEpub = readFileSync(epub);
        await step('organize-files-single');
        assert.deepEqual((await step('organize-key-rename')).rename, [1, 0, 0]);
        assert.deepEqual((await step('organize-files-set')).rename, [1, 1, 0]);
        await step('organize-enter');
        const renamed = library.normalizeFilePath(join(folder, '바꾼 이름.epub'));
        assert.ok(!existsSync(epub) && readFileSync(renamed).equals(originalEpub));
        assert.equal((await library.listReadingStatesByPaths([renamed]))[0].status, 'completed');
        assert.equal((await lists('membership', { id, paths: [pdf, renamed] })).memberCount, 2);
        assert.equal(db.prepare('SELECT count(*) AS n FROM reading_completions WHERE path=?').get(renamed).n, 1);
        assert.deepEqual((await step('organize-key-undo')).rename, [1, 1, 0]);
        await step('organize-files-undo');
        assert.ok(!existsSync(renamed) && readFileSync(epub).equals(originalEpub));
        assert.equal((await lists('membership', { id, paths: [pdf, epub] })).memberCount, 2);
        console.log('이름 변경 · 새 경로와 실행 취소 후의 컬렉션과 완독 기록을 확인했습니다.');
        await step('organize-rating-linked');
        await step('organize-rating-half');
        await step('organize-rating-cancel');
        assert.ok(readFileSync(epub).equals(originalEpub));
        await step('organize-rating-linked');
        await step('organize-rating-half');
        await step('organize-enter');
        const rated = await library.getFileInfo(epub);
        assert.equal(Number(rated.rating), 7);
        assert.equal(rated.rating_override, '');
        assert.equal(Number(rated.size), statSync(epub).size);
        assert.ok(!readFileSync(epub).equals(originalEpub));
        const backupDir = join(folder, 'bak');
        assert.ok(readdirSync(backupDir).some(name => readFileSync(join(backupDir, name)).equals(originalEpub)));
        const { analyzeMetadataInputs } = await import('../backup/legacy2/electron/tasks/metadataTask.js');
        const analyzed = await analyzeMetadataInputs([epub], {
            libraryDb: library, includeCovers: false, includeCachedMetadata: false, includeLibraryOptions: false,
        });
        assert.equal(Number(analyzed.items[0].metadata.CommunityRating), 7);
        console.log('평점 · 취소, 원본 백업, EPUB의 OPF와 공유 DB를 기존 앱 코드로 확인했습니다.');
        await step('organize-files-recent');
        assert.equal((await step('organize-key-backspace')).work.menu, 'ForgetReading');
        await step('organize-key-escape');
        await step('organize-files-collection');
        await step('organize-key-delete');
        assert.equal((await lists('membership', { id, paths: [pdf, epub] })).memberCount, 1);
        await step('organize-files-want');
        await step('organize-key-backspace');
        assert.equal((await lists('overview')).wishlistCount, overview.wishlistCount - 1);
        assert.ok(existsSync(pdf) && existsSync(epub));
        await lists('delete', { id });
        await library.upsertReadingState(pdf, {
            pageIndex: 0, status: 'reading', locator: { kind: 'page', pageIndex: 0, scrollPercent: 0 },
        });
        const fresh = await step('organize-sync');
        assert.ok(fresh.shared && fresh.stats[2] === 0 && fresh.finished === 1);
        assert.equal((await step('pdf')).saved, 0);
        await step('close');
        assert.equal((await step('organize-history')).count, 2);
        assert.equal((await step('organize-history-clear')).count, 0);
        assert.deepEqual(await library.listRecentReadingStates(), []);
        assert.equal(db.prepare('SELECT count(*) AS n FROM reading_states').get().n, 2);
        assert.equal(db.prepare('SELECT count(*) AS n FROM files').get().n, 2);
        assert.equal((await checkJournal()).completedBooks, 1);
        await step('organize-work-books');
        assert.deepEqual((await step('organize-key-delete')).deletion, [2, 0, 0, 0]);
        await step('organize-key-escape');
        assert.ok(existsSync(pdf) && existsSync(epub));
        await step('organize-key-backspace');
        assert.deepEqual((await step('organize-files-trash')).deletion, [1, 1, 1, 0]);
        await step('organize-enter');
        assert.equal((await step('organize-key-escape')).deletion, null);
        assert.ok(existsSync(pdf) && !existsSync(epub));
        assert.equal(db.prepare('SELECT count(*) AS n FROM files').get().n, 1);
        assert.equal(db.prepare('SELECT path FROM files').get().path, pdf);
        assert.equal(db.prepare('SELECT count(*) AS n FROM reading_completions WHERE path=?').get(epub).n, 1);
        console.log('삭제 · 출처에 따른 키, 휴지통 일부 실패, 영구 삭제 취소와 성공분 반영을 확인했습니다.');
        const { default: Zip } = await import('../backup/legacy2/node_modules/adm-zip/adm-zip.js');
        const original = join(folder, 'Pages.cbz');
        const sample = new Zip();
        const cover = readFileSync(join(root, 'assets/app.png'));
        const page = readFileSync(join(root, 'assets/books.png'));
        const xml = '<ComicInfo><Title>Sample</Title></ComicInfo>';
        sample.addFile('ComicInfo.xml', Buffer.from(xml));
        sample.addFile('Chapter/cover.png', cover);
        sample.addFile('Chapter/001.png', page);
        sample.addFile('Chapter/003.png', cover);
        sample.addFile('Chapter/004.png', page);
        sample.addZipComment('Keep me');
        sample.writeZip(original);
        const archiveBefore = readFileSync(original);
        const queue = await step('organize-ren-add');
        assert.deepEqual(queue.work.images, [true, true]);
        assert.deepEqual(queue.work.pages, [4, 0, 0]);
        await step('organize-ren-edit');
        await step('organize-enter');
        assert.deepEqual((await step('organize-ren-delete')).work.pages, [3, 1, 2]);
        await step('organize-ren-confirm');
        const complete = await step('organize-enter');
        assert.equal(complete.work.menu, 'ArchiveDone');
        assert.deepEqual(complete.work.pages, [3, 0, 0]);
        const output = join(folder, 'Pages.zip');
        assert.ok(!existsSync(original));
        assert.deepEqual(readFileSync(join(folder, 'bak', 'Pages.cbz')), archiveBefore);
        const converted = new Zip(output);
        assert.equal(converted.getZipComment(), 'Keep me');
        assert.deepEqual(converted.readFile('Cover.png'), page);
        assert.deepEqual(converted.readFile('Second.png'), cover);
        assert.deepEqual(converted.readFile('Page_03.png'), page);
        assert.equal(converted.readAsText('ComicInfo.xml'), xml);
        assert.equal(converted.getEntries().length, 4);
        assert.equal(db.prepare('SELECT title FROM files WHERE path=?').get(output).title, 'Sample');
        const next = await step('organize-ren-next');
        assert.equal(next.work.tab, 'metadata');
        assert.deepEqual(next.work.queues[2], [1, 1, 0, 0]);
        console.log('압축 · 내부 순서, 직접 입력, 삭제, 빠진 번호, 주석과 백업 보존, 메타데이터 전달을 확인했습니다.');
        const series = new Zip();
        const seriesInput = join(folder, 'Series.zip');
        const secondSource = join(folder, 'Series 02.zip');
        series.addFile('One/001.png', cover);
        series.addFile('One/ComicInfo.xml', Buffer.from(xml));
        series.addFile('Two/nested/002.png', page);
        series.writeZip(seriesInput);
        const part = new Zip();
        part.addFile('Three/003.png', cover);
        part.writeZip(secondSource);
        const stored = readFileSync(seriesInput);
        const reserved = join(folder, 'Saved.cbz');
        writeFileSync(reserved, archiveBefore);
        const grouped = await step('organize-org-add');
        assert.deepEqual(grouped.work.organizer.slice(0, 4), [1, 4, 1, 3]);
        assert.equal((await step('organize-org-fold')).work.organizer[1], 1);
        assert.equal((await step('organize-org-expand')).work.organizer[1], 4);
        await step('organize-org-path');
        await step('organize-enter');
        await step('organize-org-rules');
        await step('organize-key-escape');
        assert.equal((await step('organize-org-drafts')).work.menu, 'Rename');
        await step('organize-org-assign');
        const planned = await step('organize-enter');
        assert.equal(planned.work.menu, 'None');
        assert.deepEqual(planned.work.organizer, [1, 4, 2, 3, 2]);
        assert.deepEqual(readFileSync(seriesInput), stored);
        await step('organize-org-confirm');
        const organized = await step('organize-enter');
        assert.equal(organized.work.menu, 'OrgDone');
        assert.deepEqual(organized.work.queues.map(values => values[0]), [0, 0, 0]);
        assert.deepEqual(readFileSync(join(folder, 'bak', 'Series.zip')), stored);
        assert.ok(!existsSync(seriesInput) && !existsSync(secondSource));
        assert.deepEqual(readFileSync(reserved), archiveBefore);
        const volume1 = join(folder, 'Saved_1.cbz');
        const volume2 = join(folder, 'Saved_2.cbz');
        assert.deepEqual(new Zip(volume1).readFile('001.png'), cover);
        assert.equal(new Zip(volume1).readAsText('ComicInfo.xml'), xml);
        assert.deepEqual(new Zip(volume2).readFile('002.png'), page);
        assert.equal(db.prepare('SELECT title FROM files WHERE path=?').get(volume1).title, 'Sample');
        assert.ok(db.prepare('SELECT path FROM files WHERE path=?').get(volume2));
        const renameQueue = await step('organize-org-next');
        assert.equal(renameQueue.work.tab, 'renamer');
        assert.deepEqual(renameQueue.work.queues[1], [3, 3, 0, 0]);
        console.log('평탄화 · 그룹, 이름 충돌, 권별 분리, 백업, 공유 서재와 다음 작업 목록을 확인했습니다.');
        const novel = join(folder, 'First 3.txt');
        const novelBefore = Buffer.from('테스트용 텍스트 본문\n');
        writeFileSync(novel, novelBefore);
        const fourth = join(folder, 'Fourth.epub');
        const fifth = join(folder, 'Fifth.pdf');
        writeFileSync(fourth, originalEpub);
        copyFileSync(pdf, fifth);
        const { parseComicInfoXml } = await import('../backup/legacy2/electron/comicInfoXml.js');
        const { resolveTextMetadata } = await import('../backup/legacy2/electron/textMetadataStore.js');
        const loaded = await step('organize-meta-add');
        assert.deepEqual(loaded.work.queues[2], [5, 5, 0, 0]);
        assert.equal((await step('organize-meta-group')).work.metadata.rows, 1);
        assert.equal((await step('organize-meta-first')).work.metadata.rows, 6);
        await step('organize-meta-edit');
        assert.equal((await step('organize-tab')).work.metadata.editing, 'writer');
        await step('organize-key-escape');
        await step('organize-meta-keywords');
        assert.ok((await step('organize-meta-genre')).work.metadata.pick > 0);
        await step('organize-meta-choice');
        await step('organize-key-escape');
        assert.ok((await step('organize-meta-first')).work.metadata.batch > 0);
        assert.equal((await step('organize-meta-second')).work.metadata.batch, 0);
        await step('organize-meta-first');
        assert.equal((await step('organize-key-space')).work.queues[2][1], 4);
        assert.ok((await step('organize-meta-series')).work.metadata.draft);
        const secondBefore = readFileSync(volume2);
        assert.equal((await step('organize-key-meta-save')).work.menu, 'MetaSave(false)');
        const single = await step('organize-enter');
        assert.deepEqual(single.work.metadata.result, [1, 0, 0, 0]);
        assert.equal(single.work.menu, 'MetaDone');
        assert.equal(single.work.queues[1][0], 0);
        const firstInfo = parseComicInfoXml(new Zip(volume1).readAsText('ComicInfo.xml'));
        assert.equal(firstInfo.Writer, '연필');
        assert.equal(firstInfo.Genre, '소설');
        assert.equal(firstInfo.Summary, '첫 번째 문장 & 설명\n두 번째 줄');
        assert.equal(Number(firstInfo.CommunityRating), 3);
        assert.deepEqual(new Zip(volume1).readFile('001.png'), cover);
        assert.deepEqual(readFileSync(volume2), secondBefore);
        await step('organize-enter');
        const firstAfter = readFileSync(volume1);
        assert.equal((await step('organize-meta-second')).work.metadata.batch, 0);
        assert.ok((await step('organize-key-meta-latest')).work.metadata.batch > 0);
        assert.ok((await step('organize-meta-query')).work.metadata.results > 0);
        await step('organize-key-escape');
        await step('organize-meta-art-book');
        await step('organize-meta-api-art');
        const fromSearch = await step('organize-key-meta-cover');
        assert.ok(fromSearch.work.metadata.artwork);
        assert.equal(fromSearch.work.metadata.batch, 0);
        assert.deepEqual(readFileSync(fourth), originalEpub);
        await step('organize-meta-art-text');
        await step('organize-meta-api-art');
        const emptyText = await step('organize-key-meta-select');
        assert.ok(emptyText.work.metadata.artwork && emptyText.work.metadata.batch > 0);
        await step('organize-meta-second');
        await step('organize-meta-edit-books');
        assert.equal((await step('organize-key-meta-batch')).work.menu, 'MetaSave(true)');
        const batchSaved = await step('organize-enter');
        assert.deepEqual(batchSaved.work.metadata.result, [4, 0, 0, 0]);
        assert.deepEqual(readFileSync(volume1), firstAfter);
        assert.equal(Number(parseComicInfoXml(new Zip(volume2).readAsText('ComicInfo.xml')).CommunityRating), 9);
        assert.deepEqual(readFileSync(novel), novelBefore);
        const resolvedText = await resolveTextMetadata(novel, { libraryDb: library });
        assert.equal(resolvedText.metadata.Title, '북매니저 2권');
        const linkedCover = db.prepare('SELECT cover_override_path FROM files WHERE path=?').get(novel).cover_override_path;
        assert.ok(linkedCover.startsWith(join(source, 'text-thumbnails')));
        assert.equal(readFileSync(linkedCover).subarray(8, 12).toString(), 'WEBP');
        const edited = new Zip(fourth);
        assert.deepEqual(edited.readFile('OPS/images/bookmanager-cover.png'), cover);
        assert.equal(edited.readAsText('OPS/s0.xhtml'), new Zip(originalEpub).readAsText('OPS/s0.xhtml'));
        assert.ok(edited.readAsText('OPS/package.opf').includes('properties="cover-image"'));
        for (const file of [volume2, novel, fourth, fifth]) {
            const row = await library.getFileInfo(file);
            assert.equal(row.writer, '잉크');
            assert.equal(Number(row.rating), 9);
            assert.equal(Number(row.size), statSync(file).size);
        }
        const reopened = await analyzeMetadataInputs([fourth, fifth], {
            libraryDb: library, includeCovers: false, includeCachedMetadata: false, includeLibraryOptions: false,
        });
        assert.deepEqual(reopened.items.map(item => item.metadata.Title).sort(), ['북매니저 3권', '북매니저 4권']);
        await step('organize-enter');
        await step('organize-meta-art-text');
        await step('organize-meta-api-art');
        assert.equal((await step('organize-key-meta-select')).work.metadata.artwork, false);
        await step('organize-meta-art-book');
        assert.equal((await step('organize-meta-art-gallery')).work.menu, 'MetaPictures');
        assert.ok((await step('organize-meta-art-choose')).work.metadata.artwork);
        assert.equal((await step('organize-meta-art-reset')).work.metadata.artwork, false);
        await step('organize-meta-second');
        console.log('표지 · 검색 선택, 빈 TXT만 자동 적용, 저장 전 원본 보존, EPUB 내부 그림과 초기화를 확인했습니다.');
        await step('organize-meta-retry');
        const conflicting = readFileSync(fourth);
        db.prepare("UPDATE files SET writer='외부 편집' WHERE path=?").run(fourth);
        await step('organize-key-meta-batch');
        const mixed = await step('organize-enter');
        assert.deepEqual(mixed.work.metadata.result, [1, 1, 0, 0]);
        assert.deepEqual(readFileSync(fourth), conflicting);
        assert.equal((await library.getFileInfo(fourth)).writer, '외부 편집');
        assert.equal((await library.getFileInfo(volume2)).writer, '완료');
        console.log('메타데이터 · 원본·일괄 편집, 최신권과 검색, 한 권·체크 저장, 충돌, TXT 본문 보존과 만화·PDF·EPUB 재열기를 확인했습니다.');
        await step('organize-enter');
        const config = () => JSON.parse(readFileSync(join(source, 'config.json')));
        const beforeSearch = config();
        assert.equal((await step('organize-meta-api-sources')).work.menu, 'MetaSources');
        await step('organize-key-escape');
        assert.equal((await step('organize-meta-api')).work.metadata.results, 3);
        assert.equal((await step('organize-key-meta-down')).work.metadata.search.index, 1);
        assert.equal((await step('organize-meta-api-tag')).work.metadata.search.omitted, 1);
        assert.deepEqual(config().metadata_search_settings.comic.excludedTags, ['모험']);
        assert.equal((await step('organize-meta-api-settings')).work.metadata.search.draft, true);
        await step('organize-meta-api-providers');
        await step('organize-meta-api-keys');
        await step('organize-meta-api-rule');
        assert.equal((await step('organize-key-escape')).work.menu, 'MetaSearch');
        assert.equal(config().metadata_search_settings.comic.excludedTitleTerms, undefined);
        assert.equal((await step('organize-key-meta-select')).work.metadata.search.saved, true);
        await step('organize-meta-api');
        await step('organize-meta-api-settings');
        await step('organize-meta-api-rule');
        const filtered = await step('organize-meta-api-save');
        assert.equal(filtered.work.metadata.results, 0);
        assert.equal(filtered.work.metadata.search.next, true);
        const { metadata_search_settings: searchSettings, ...otherSettings } = config();
        assert.deepEqual(searchSettings.comic, {
            excludedTags: ['모험'], excludedResultTags: ['연재 중'], excludedTitleTerms: ['바다', 'sea'],
        });
        assert.deepEqual(otherSettings, beforeSearch);
        assert.equal((await library.getFileInfo(volume2)).writer, '완료');
        await step('organize-key-escape');
        console.log('검색 · 모의 후보 이동과 선택, 태그 선택, 기존 설정 저장·취소 및 숨긴 결과의 다음 쪽을 확인했습니다.');
        const done = once(child, 'exit');
        child.stdin.end('quit\n');
        assert.equal((await done)[0], 0);
        assert.equal(db.pragma('integrity_check', { simple: true }), 'ok');
        assert.deepEqual(db.pragma('foreign_key_check'), []);
        assert.deepEqual(JSON.parse(readFileSync(join(source, 'config.json'))).libraries, [folder]);
        console.log('재연결 · 기존 앱에서 바꾼 위치와 목록을 Rust가 반영했고 무결성 검사도 통과했습니다.');
    } finally {
        if (child && child.exitCode === null && child.signalCode === null) {
            const done = once(child, 'exit');
            child.kill();
            await done;
        }
        await body.close();
        library.close();
        rmSync(temp, { recursive: true, force: true });
    }
}

if (!process.versions.electron) {
    assert.ok(existsSync(archived) && existsSync(executable), 'macOS용 기존 개발 환경과 별도 QA 빌드가 필요합니다.');
    const check = spawnSync(archived, [fileURLToPath(import.meta.url)], {
        cwd: root, stdio: 'inherit', env: { ...process.env, ELECTRON_RUN_AS_NODE: '1' },
    });
    process.exitCode = check.status ?? 1;
} else {
    await verify();
}
