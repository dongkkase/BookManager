// Run the existing database implementation with its own SQLite ABI. No UI,
// startup or migration code from the archived application touches a real profile.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { once } from 'node:events';
import { spawn, spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { createServer } from 'node:net';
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
        const song = join(folder, 'spoken.wav');
        const selection = { organize: true, samples: { 'sample-wav': song } };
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
        writeFileSync(join(source, 'config.json'), JSON.stringify({ libraries: [folder], favorites: [folder],
            app_accent: 'amber', app_pattern_density: 0, app_background: 'us-deco' }));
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
        let lines;
        const launch = () => {
            child = spawn(executable, ['--linked-fixture', '--reader-check', fixture], {
                cwd: temp, env, stdio: ['pipe', 'pipe', 'inherit'],
            });
            lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
        };
        async function step(command, expected = command || 'dashboard') {
            if (command) child.stdin.write(command + '\n');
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
        // Verify the saved preference on a new process, before the main scenario.
        // Each launch uses the same private profile, never a desktop user's settings.
        if (!env.BM_QA_CPU) {
            const settingsPath = join(source, 'config.json');
            const originalSettings = readFileSync(settingsPath);
            const prefs = async op => (await step('organize-work-prefs-' + op)).work.prefs;
            for (const [index, cpu] of [false, true, false].entries()) {
                launch();
                await step();
                await prefs('open');
                const current = await prefs('processing');
                assert.equal(current.accel, !cpu);
                assert.deepEqual(current.rendering, {cpu, restart:false, unsaved:false});
                if (index < 2) {
                    const toggled = await prefs('accel');
                    assert.deepEqual(toggled.rendering, {cpu, restart:false, unsaved:true});
                    const saved = await prefs('apply');
                    assert.deepEqual(saved.rendering, {cpu, restart:true, unsaved:false});
                    assert.equal(JSON.parse(readFileSync(settingsPath, 'utf8')).hardware_acceleration, cpu);
                }
                const exit = once(child, 'exit');
                const deadline = setTimeout(() => child.kill(), 25000);
                try {
                    child.stdin.end('quit\n');
                    assert.equal((await exit)[0], 0);
                } finally {
                    clearTimeout(deadline);
                }
            }
            writeFileSync(settingsPath, originalSettings);
            console.log('화면 표시 · 하드웨어 가속 변경을 저장한 뒤 다음 실행에서 CPU로 전환하고 다시 복원했습니다.');
        }
        launch();
        const first = await step();
        assert.ok(first.shared && first.reading === 1 && first.count === 2);
        const { readViewerFileStatus, viewerReadingProgressParts } = await import('../backup/legacy2/src/viewerStatusState.js');
        const checkProgress = async (path, report) => {
            const [readingState] = await library.listReadingStatesByPaths([path]);
            assert.ok(readingState);
            const status = readViewerFileStatus({ path, ext: extname(path), readingState });
            const { pageText, percentText } = viewerReadingProgressParts(status);
            assert.deepEqual(report.latestProgress, [pageText, Number.parseInt(percentText, 10)]);
        };
        await checkProgress(pdf, first);
        {
            const { checkAppearance } = await import('../scripts/check-appearance.mjs');
            await checkAppearance({source, step});
            const { checkRecents } = await import('../scripts/check-recents.mjs');
            await checkRecents({source, folder, step});
            const { workspaceCommands, matchWorkspaceCommands, TAB_ICONS } = await import('../backup/legacy2/src/workspaceCommands.js');
            const { TABS } = await import('../backup/legacy2/src/appShell.js');
            const { FOLDER_SORT_KEYS, FOLDER_GROUP_KEYS } = await import('../backup/legacy2/src/folderToolbarState.js');
            const { FOLDER_COLUMNS } = await import('../backup/legacy2/src/folderColumnLayout.js');
            const { translate } = await import('../backup/legacy2/src/utils/i18n.js');
            const { checkShortcutGuide } = await import('./check-shortcut-guide.mjs');
            await checkShortcutGuide();
            const commands = workspaceCommands(key => translate(key, 'ko'));
            const rows = items => items.map(({ group, label, icon }) => [group, label, icon]);
            const menu = (await step('organize-work-menu')).work;
            assert.deepEqual(menu.layout.tabs, TABS.map(({ id, labelKey }) =>
                [id, translate(id === 'releases' ? 'workspace.release' : labelKey, 'ko'), TAB_ICONS[id]]));
            assert.deepEqual(menu.layout.sort, FOLDER_SORT_KEYS);
            assert.deepEqual(menu.layout.groups, FOLDER_GROUP_KEYS);
            assert.deepEqual(menu.layout.columns, FOLDER_COLUMNS.map(({ key, width, visible, sortable }) =>
                [key, width, visible, sortable !== false]));
            assert.deepEqual(menu.commands, rows(commands));
            assert.deepEqual((await step('organize-work-query')).work.commands, rows(matchWorkspaceCommands(commands, '메타데이터')));
            await step('organize-work-cancel');
            const { checkActionMenus } = await import('../scripts/check-action-menus.mjs');
            await checkActionMenus({step});
        }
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
        async function waitForSave(pending, error = false) {
            const until = performance.now() + 10000;
            do {
                const state = await step('status');
                if (state.savePending === pending && state.saveError === error) return;
                await new Promise(resolve => setTimeout(resolve, 80));
            } while (performance.now() < until);
            assert.fail('독서 기록 저장 상태가 바뀌지 않았습니다.');
        }
        async function whileLocked(action) {
            db.exec('BEGIN IMMEDIATE');
            try {
                await action();
            } finally {
                if (db.inTransaction) db.exec('ROLLBACK');
            }
        }
        const position = async () => (await library.listReadingStatesByPaths([pdf]))[0].pageIndex;
        await whileLocked(async () => {
            assert.equal((await step('next')).saved, 2);
            await waitForSave(true);
            assert.equal(await position(), 1);
        });
        await waitForSave(false);
        assert.equal(await position(), 2);
        await whileLocked(async () => {
            assert.equal((await step('previous')).saved, 1);
            await waitForSave(true);
            await step('close');
            assert.equal(await position(), 2);
        });
        assert.equal((await step('pdf')).saved, 1);
        await waitForSave(false);
        assert.equal(await position(), 1);
        await whileLocked(async () => {
            assert.equal((await step('next')).saved, 2);
            await waitForSave(true);
            await library.upsertReadingState(pdf, {
                format: 'pdf', pageIndex: 0, pageCount: 12, status: 'reading',
                locator: { kind: 'page', pageIndex: 0, scrollPercent: 0 }, scrollPercent: 0,
            });
            db.exec('COMMIT');
        });
        await waitForSave(false, true);
        await step('close');
        assert.equal(await position(), 0);
        assert.equal((await step('pdf')).saved, 0);
        await step('next');
        assert.equal((await step('next')).saved, 2);
        await step('close');
        console.log('공유 저장 · 잠금 해제, 닫았다 다시 열기, 다른 앱에서 바꾼 위치 보존을 확인했습니다.');
        const [saved] = await library.listReadingStatesByPaths([pdf]);
        assert.equal(saved.itemId, seed.itemId);
        assert.equal(saved.deviceId, seed.deviceId);
        assert.equal(saved.pageIndex, 2);
        assert.ok(saved.revision > seed.revision);
        console.log('PDF · 기존 앱의 위치에서 이어 읽고 같은 항목의 다음 쪽을 저장했습니다.');
        const reopenedPdf = await step('pdf');
        assert.equal(reopenedPdf.saved, saved.pageIndex);
        const pdfView = await step('file-state');
        assert.ok(pdfView.another && !pdfView.atEnd);
        await step('adjacent', 'epub');
        const epubView = await step('file-state');
        assert.equal(epubView.kind, 'epub');
        assert.equal(epubView.window, pdfView.window);
        const [pdfAfterSwitch] = await library.listReadingStatesByPaths([pdf]);
        assert.equal(pdfAfterSwitch.itemId, saved.itemId);
        assert.equal(pdfAfterSwitch.pageIndex, saved.pageIndex);
        assert.equal(pdfAfterSwitch.deviceId, saved.deviceId);
        assert.ok(pdfAfterSwitch.revision >= saved.revision);
        console.log('다음 파일 · 같은 뷰어 창에서 EPUB을 열고 이전 PDF의 위치가 기존 DB에 유지됐습니다.');
        await step('next');
        await step('close');
        const [location] = await library.listReadingStatesByPaths([epub]);
        assert.equal(location.format, 'epub');
        assert.equal(location.locator.kind, 'epub-text');
        assert.ok(location.locator.nativeAnchor);
        assert.ok(Number.isFinite(location.locator.normalizedPosition));
        const { sectionHref, sourceOffset } = location.locator;
        assert.ok(sectionHref && !sectionHref.startsWith('/') && Number.isSafeInteger(sourceOffset));
        const { resolveReadiveResumePage, mergeReadiveResumeState } =
            await import('../backup/legacy2/src/readiveViewerResume.js');
        const restored = mergeReadiveResumeState({ updatedAt: 1 }, location);
        // A layout with another page count should follow the chapter and
        // JavaScript string offset before falling back to a percentage.
        const epubPages = [{ name: 'title.xhtml', text: '' },
            { name: sectionHref, text: '가'.repeat(sourceOffset) },
            { name: sectionHref, text: '이어 읽기' }, { name: 'end.xhtml', text: '' }];
        assert.equal(resolveReadiveResumePage(restored, { type: 'epub', pageCount: 4, epubPages }), 2);
        await step('organize-finish');
        assert.equal((await library.listReadingStatesByPaths([epub]))[0].status, 'completed');
        assert.ok(db.prepare('SELECT COUNT(*) AS n FROM reading_completions WHERE path=?').get(epub).n === 1);
        console.log('EPUB · 본문 위치와 완독 기록을 기존 앱에서 확인했습니다.');
        for (const op of ['organize-edit', 'organize-enter', 'organize-check',
            'organize-choose', 'organize-new', 'organize-enter', 'organize-add', 'organize-wishes']) await step(op);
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
        assert.equal((await library.listReadingStatesByPaths([pdf]))[0].revision, pdfAfterSwitch.revision);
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
        const { findMissingVolumes } = await import('../backup/legacy2/src/missingVolumesPolicy.js');
        const volumeNames = [
            '권수 확인 1권.txt', '권수 확인 3권.txt',
            '합본 001화~004화.cbz', '합본 7권.pdf',
            '하늘 01.zip', '하늘 03.zip', '하 늘 02.zip',
            '새벽 Vol. 03.txt', '새벽 Vol. 06.txt', '숲 1권 (2024).txt', '숲 3권 [1080p].txt',
            'A 1.epub', 'a 3.epub', '별 1.txt', '별 151.txt',
            '낭독 1.mp3', '낭독 3.mp3', '만화 01.cb7', '만화 03.cb7',
            '낭독집 01권.mp3', '낭독집 03권.mp3',
        ];
        const volumeFiles = volumeNames.map(name => ({ name, full_path: join(folder, name) }));
        for (const file of volumeFiles) writeFileSync(file.full_path, 'fixture');
        const expectedGaps = findMissingVolumes(volumeFiles).map(({ series, missing }) => [series, missing.map(Number)]);
        const volumeReport = await step('organize-gap-recheck');
        assert.equal(volumeReport.count, expectedGaps.length);
        assert.deepEqual(volumeReport.gaps.sort(), expectedGaps.sort());
        for (const file of volumeFiles) rmSync(file.full_path);
        assert.equal((await step('organize-gap-recheck')).count, 0);
        console.log('검사 · 다른 폴더의 새 후보, 0건과 복원, 결과 비우기와 취소, 색인과 디스크의 누락 권수를 확인했습니다.');
        await step('organize-work-books');
        assert.deepEqual((await step('organize-files-move')).moves, [2, 0, 0]);
        const afterMove = await step('organize-files-move-apply');
        assert.equal(afterMove.shelfFocus, true, '이동 대화상자를 닫고 서재에 초점 복귀');
        assert.equal(afterMove.renderedFocus, true);
        const moved = [pdf, epub].map(file => join(folder, 'books', file.split('/').at(-1)));
        assert.ok(moved.every(path => existsSync(path)) && !existsSync(epub) && !existsSync(pdf));
        assert.equal((await lists('membership', { id, paths: moved })).memberCount, 2);
        assert.equal(db.prepare('SELECT direct_file_count FROM library_folders WHERE folder_path=?').get(join(folder, 'books')).direct_file_count, 2);
        assert.equal((await step('organize-key-undo')).work.menu, 'Rename');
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
        const renamedSource = join(folder, 'Next Volume.cbz');
        const openName = async () => {
            await step('organize-ren-source');
            assert.equal((await step('organize-ren-name')).work.menu, 'ArchiveName');
        };
        const submitName = async command => {
            await step('organize-ren-' + command);
            const result = (await step('organize-enter')).work;
            assert.equal(result.menu, 'None');
            assert.deepEqual(result.pages, [4, 0, 0]);
            assert.equal(result.queues[1][1], 1);
        };
        await openName();
        await step('organize-key-escape');
        assert.deepEqual(readFileSync(original), archiveBefore);
        writeFileSync(renamedSource, 'occupied');
        await openName();
        await submitName('set');
        assert.equal(readFileSync(renamedSource, 'utf8'), 'occupied');
        assert.deepEqual(readFileSync(original), archiveBefore);
        rmSync(renamedSource);
        await openName();
        await submitName('set');
        assert.ok(!existsSync(original));
        assert.deepEqual(readFileSync(renamedSource), archiveBefore);
        const reloaded = (await step('organize-ren-sync')).work;
        assert.deepEqual(reloaded.images, [true, true]);
        assert.equal(reloaded.queues[1][1], 1);
        await openName();
        await submitName('revert');
        assert.ok(!existsSync(renamedSource));
        assert.deepEqual(readFileSync(original), archiveBefore);
        await step('organize-ren-edit');
        await step('organize-enter');
        assert.deepEqual((await step('organize-ren-delete')).work.pages, [3, 1, 2]);
        const complete = await step('organize-ren-run');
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
        await step('organize-key-escape');
        assert.equal((await step('organize-ren-cbr')).work.menu, 'ArchiveConfirm');
        await step('organize-ren-compat');
        await step('organize-key-escape');
        assert.deepEqual(new Zip(output).readFile('Second.png'), cover);
        await step('organize-ren-cbr');
        await step('organize-ren-compat');
        assert.equal((await step('organize-enter')).work.menu, 'ArchiveDone');
        const cbrOutput = join(folder, 'Pages.cbr');
        assert.deepEqual(new Zip(cbrOutput).readFile('Second.png'), cover);
        assert.equal(new Zip(cbrOutput).getZipComment(), 'Keep me');
        assert.ok(!existsSync(output));
        await step('organize-key-escape');
        assert.equal((await step('organize-ren-cbr')).work.menu, 'ArchiveConfirm');
        assert.equal((await step('organize-enter')).work.menu, 'ArchiveDone');
        assert.equal(readFileSync(cbrOutput).subarray(0, 4).toString(), 'Rar!');
        assert.equal(db.prepare('SELECT title FROM files WHERE path=?').get(cbrOutput).title, 'Sample');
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
        assert.deepEqual(grouped.work.organizer.slice(0, 4), [1, 4, 0, 3]);
        assert.equal((await step('organize-keys-down')).work.organizer[2], 1);
        assert.equal((await step('organize-org-fold')).work.organizer[1], 1);
        assert.equal((await step('organize-org-expand')).work.organizer[1], 4);
        await step('organize-org-path');
        await step('organize-enter');
        await step('organize-org-rules');
        await step('organize-key-escape');
        assert.equal((await step('organize-org-drafts')).work.menu, 'Rename');
        for (const op of ['batch', 'regex', 'regex']) {
            assert.deepEqual((await step('organize-files-' + op)).rename, [2, 2, 0]);
            await step('organize-files-draft-check');
        }
        await step('organize-key-escape');
        assert.deepEqual(readFileSync(seriesInput), stored);
        assert.equal((await step('organize-org-drafts')).work.menu, 'Rename');
        await step('organize-org-assign');
        const planned = await step('organize-enter');
        assert.equal(planned.work.menu, 'None');
        assert.deepEqual(planned.work.organizer, [1, 4, 2, 3, 2]);
        assert.deepEqual(readFileSync(seriesInput), stored);
        const organized = await step('organize-org-run');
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
        const { checkMetadataAssist } = await import('./check-metadata-assist.mjs');
        await checkMetadataAssist({ step });
        await step('organize-meta-edit');
        assert.equal((await step('organize-tab')).work.metadata.editing, 'writer');
        await step('organize-key-escape');
        await step('organize-meta-keywords');
        assert.ok((await step('organize-meta-genre')).work.metadata.pick > 0);
        await step('organize-meta-choice');
        await step('organize-key-escape');
        assert.ok((await step('organize-meta-first')).work.metadata.batch > 0);
        assert.equal((await step('organize-meta-second')).work.metadata.batch, 0);
        let task = (await step('organize-meta-first')).work.metadata;
        for (let i = 0; i < 64 && !task.treeFocused; i++) {
            task = (await step('organize-tab')).work.metadata;
        }
        assert.equal(task.treeFocused, true);
        assert.equal(task.treeCursor, 0);
        const firstTask = (await step('organize-tab')).work.metadata;
        assert.equal(firstTask.treeFocused, true);
        assert.equal(firstTask.treeCursor, 1);
        assert.equal(firstTask.current, 0);
        assert.equal((await step('organize-key-space')).work.queues[2][1], 4);
        assert.ok((await step('organize-meta-series')).work.metadata.draft);
        const secondBefore = readFileSync(volume2);
        const single = await step('organize-key-meta-save');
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
        const batchSaved = await step('organize-key-meta-batch');
        assert.equal(batchSaved.work.menu, 'MetaDone');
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
        const mixed = await step('organize-key-meta-batch');
        assert.equal(mixed.work.menu, 'MetaDone');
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
        assert.equal((await step('organize-meta-api-type-pdf')).work.metadata.search.type, 'pdf');
        assert.equal((await step('organize-meta-api-type-comic')).work.metadata.search.type, 'comic');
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
        writeFileSync(join(folder, 'sample.png'), page);
        assert.equal((await step('organize-tool-home')).work.tools.tool, 'Home');
        await step('organize-tool-covers');
        const intake = (await step('organize-tool-drop')).work.tools;
        assert.equal(intake.count, 2);
        assert.equal(intake.art.groups, 1);
        assert.equal(intake.art.missing, 0);
        assert.deepEqual(intake.art.view, [true, true]);
        const webHits = (await step('organize-tool-web')).work.tools.art;
        assert.equal(webHits.catalog, false);
        assert.equal(webHits.hits[0], 14);
        if (process.platform === 'darwin') assert.equal(webHits.zone, true);
        for (let attempt = 0; attempt < 3; attempt++) {
            const remote = (await step('organize-tool-web-link')).work;
            assert.equal(remote.menu, 'ArtRemote');
            assert.equal(remote.tools.art.zone, false);
            assert.equal(remote.tools.art.origin, 'https://covers.example.org');
            const cancelled = (await step('organize-key-escape')).work.tools.art;
            assert.equal(cancelled.origin, null);
            if (process.platform === 'darwin') assert.equal(cancelled.zone, true);
            assert.deepEqual(cancelled.size, intake.art.size);
            assert.deepEqual(cancelled.hits, webHits.hits);
        }
        const dropped = (await step('organize-tool-web-drop')).work.tools.art;
        assert.deepEqual(dropped.size, [113, 167]);
        assert.deepEqual(dropped.hits, webHits.hits);
        assert.equal((await step('organize-tool-api-tab')).work.tools.art.zone, false);
        const backToWeb = (await step('organize-tool-local-tab')).work.tools.art;
        assert.deepEqual(backToWeb.hits, webHits.hits);
        if (process.platform === 'darwin') assert.equal(backToWeb.zone, true);
        const closedWeb = (await step('organize-tool-web-close')).work.tools.art;
        assert.deepEqual(closedWeb.hits, [0, 0, 0]);
        assert.deepEqual(closedWeb.size, [113, 167]);
        assert.deepEqual((await step('organize-tool-image')).work.tools.art.size, intake.art.size);
        const artSearch = (await step('organize-tool-api')).work.tools.art.hits;
        assert.equal(artSearch[0], 14);
        assert.ok(artSearch[1] >= 2 && artSearch[1] < 14, JSON.stringify(artSearch));
        const lastCover = (await step('organize-tool-art-search-last')).work.tools.art;
        assert.equal(lastCover.range.end, 14);
        assert.equal(lastCover.hits[1], lastCover.range.end - lastCover.range.start);
        const firstCover = (await step('organize-tool-art-search-first')).work.tools.art;
        assert.equal(firstCover.range.start, 0);
        assert.equal((await step('organize-tool-sources')).work.menu, 'ToolChoice(Cover(3))');
        await step('organize-key-escape');
        const choice = (await step('organize-tool-choose')).work.tools.art;
        assert.equal(choice.hits[2], 1);
        assert.deepEqual(choice.view, [true, true]);
        const beforeEdit = readFileSync(volume2);
        const editor = (await step('organize-tool-edit')).work.tools.editor;
        assert.ok(editor.loaded && !editor.dirty);
        assert.deepEqual(editor.size, choice.size);
        assert.equal(editor.focus, 'Some(Cancel)');
        assert.equal((await step('organize-tab')).work.tools.editor.focus, 'Some(Apply)');
        assert.equal((await step('organize-tab')).work.tools.editor.focus, 'Some(Dismiss)');
        assert.equal((await step('organize-backtab')).work.tools.editor.focus, 'Some(Apply)');
        assert.deepEqual((await step('organize-tool-edit-rotate')).work.tools.editor.size, [...choice.size].reverse());
        const widthDraft = (await step('organize-tool-edit-size')).work.tools.editor;
        assert.equal(widthDraft.draft, '384');
        assert.deepEqual(widthDraft.size, [...choice.size].reverse());
        const resized = (await step('organize-enter')).work.tools.editor.size;
        assert.deepEqual(resized, [384, Math.round(384 * choice.size[0] / choice.size[1])]);
        assert.equal((await step('organize-tool-edit-draft')).work.tools.editor.draft, '257');
        const reverted = (await step('organize-key-escape')).work;
        assert.equal(reverted.menu, 'ImageEditor');
        assert.equal(reverted.tools.editor.draft, '384');
        assert.deepEqual(reverted.tools.editor.size, resized);
        assert.equal((await step('organize-tab')).work.tools.editor.focus, 'Some(Field(1))');
        assert.equal((await step('organize-backtab')).work.tools.editor.focus, 'Some(Field(0))');
        await step('organize-enter');
        const cancelledImage = await step('organize-key-escape');
        assert.equal(cancelledImage.work.menu, 'None');
        assert.deepEqual(cancelledImage.work.tools.art.size, choice.size);
        await step('organize-tool-edit');
        assert.deepEqual((await step('organize-gesture-edit-crop')).work.tools.editor.crop, [10, 25, 80, 50]);
        await step('organize-tool-edit-masks');
        assert.deepEqual((await step('organize-gesture-edit-mask')).work.tools.editor.mask, [25, 20, 50, 60]);
        assert.deepEqual((await step('organize-gesture-edit-corner')).work.tools.editor.mask, [25, 20, 55, 70]);
        assert.deepEqual((await step('organize-gesture-edit-move')).work.tools.editor.mask, [35, 30, 55, 70]);
        assert.equal((await step('organize-gesture-edit-remove')).work.tools.editor.masks, 0);
        assert.equal((await step('organize-key-escape')).work.menu, 'None');
        await step('organize-tool-edit');
        const crop = (await step('organize-tool-edit-crop')).work.tools.editor.size;
        assert.equal(crop[0], crop[1]);
        assert.equal((await step('organize-tool-edit-mask')).work.tools.editor.masks, 1);
        assert.equal((await step('organize-key-delete')).work.tools.editor.masks, 0);
        assert.equal((await step('organize-key-undo')).work.tools.editor.masks, 1);
        assert.equal((await step('organize-tool-edit-slider')).work.tools.editor.slider, 0);
        assert.equal((await step('organize-keys-end')).work.tools.editor.slider, 100);
        assert.equal((await step('organize-keys-home')).work.tools.editor.slider, -100);
        await step('organize-key-undo');
        await step('organize-key-undo');
        await step('organize-tool-edit-color');
        await step('organize-tool-edit-frame');
        const editedArt = await step('organize-tool-edit-apply');
        assert.equal(editedArt.work.menu, 'None');
        assert.deepEqual(editedArt.work.tools.art.size, crop);
        assert.deepEqual(readFileSync(volume2), beforeEdit);
        assert.deepEqual((await step('organize-tool-image')).work.tools.art.size, choice.size);
        assert.equal((await step('organize-tool-offer')).work.menu, 'ToolReceive');
        assert.equal((await step('organize-key-escape')).work.tools.count, 2);
        await step('organize-tool-offer');
        assert.equal((await step('organize-enter')).work.tools.count, 4);
        assert.equal((await step('organize-tool-art-help')).work.menu, 'ArtHelp');
        assert.equal((await step('organize-tab')).work.tools.art.helpFocus, 0);
        assert.equal((await step('organize-backtab')).work.tools.art.helpFocus, 2);
        assert.equal((await step('organize-enter')).work.menu, 'None');
        await step('organize-tool-art-list');
        assert.equal((await step('organize-keys-end')).work.tools.art.active, 3);
        assert.equal((await step('organize-keys-home')).work.tools.art.active, 0);
        assert.deepEqual((await step('organize-tab')).work.tools.art.queue, [0, 0]);
        assert.equal((await step('organize-enter')).work.tools.art.rows, 1);
        assert.equal((await step('organize-tool-collapse')).work.tools.art.rows, 5);
        assert.equal((await step('organize-tool-check')).work.tools.checked, 0);
        assert.equal((await step('organize-tool-check')).work.tools.checked, 4);
        await step('organize-tool-first');
        assert.equal((await step('organize-tool-file')).work.tools.art.missing, 4);
        const inner = (await step('organize-tool-gallery')).work;
        assert.equal(inner.menu, 'None');
        assert.equal(inner.tools.art.source, 2);
        assert.ok(inner.tools.art.gallery > 0);
        await step('organize-tool-art-select-page');
        assert.equal((await step('organize-enter')).work.tools.art.missing, 3);
        assert.equal((await step('organize-tool-confirm')).work.menu, 'None');
        assert.equal((await step('organize-tool-group')).work.tools.art.candidates, 2);
        const mixedCovers = (await step('organize-tool-append')).work.tools.art;
        assert.equal(mixedCovers.canAppend, false);
        assert.equal(mixedCovers.append, false);
        const supportedBooks = (await step('organize-tool-art-check-format')).work.tools;
        assert.equal(supportedBooks.checked, 2);
        assert.equal(supportedBooks.art.append, true);
        assert.equal(supportedBooks.art.numbered, true);
        const originalPages = new Zip(volume2).getEntries().filter(v => v.entryName.endsWith('.png')).length;
        const pdfBefore = readFileSync(fifth);
        const textBefore = await resolveTextMetadata(novel, { libraryDb: library });
        const noWrite = (await step('organize-key-meta-save')).work;
        assert.equal(noWrite.menu, 'None');
        assert.equal(noWrite.tools.art.results, null);
        const coversSaved = await step('organize-tool-confirm');
        assert.equal(coversSaved.work.menu, 'ArtDone');
        assert.deepEqual(coversSaved.work.tools.art.results, [2, 0, 0]);
        await step('organize-enter');
        assert.equal((await step('organize-tool-art-restart')).work.tools.art.results, null);
        const otherBooks = (await step('organize-tool-art-check-rest')).work.tools;
        assert.equal(otherBooks.checked, 2);
        assert.equal(otherBooks.art.append, false);
        assert.equal((await step('organize-tool-image')).work.tools.art.missing, 0);
        assert.deepEqual((await step('organize-tool-confirm')).work.tools.art.results, [2, 0, 0]);
        const updatedArchive = new Zip(volume2);
        assert.deepEqual(updatedArchive.readFile('0000.png'), page);
        assert.equal(updatedArchive.getEntries().filter(v => v.entryName.endsWith('.png')).length, originalPages + 1);
        assert.equal(parseComicInfoXml(updatedArchive.readAsText('ComicInfo.xml')).Writer, '완료');
        assert.deepEqual(readFileSync(fifth), pdfBefore);
        const local = db.prepare('SELECT cover_override_path,writer FROM files WHERE path=?').get(fifth);
        assert.deepEqual(readFileSync(local.cover_override_path), page);
        assert.equal(local.writer, '잉크');
        assert.deepEqual((await resolveTextMetadata(novel, { libraryDb: library })).metadata, textBefore.metadata);
        assert.deepEqual(readFileSync(novel), novelBefore);
        const epubAfter = new Zip(fourth);
        assert.deepEqual(epubAfter.readFile('OPS/images/bookmanager-cover-1.png'), page);
        assert.deepEqual(epubAfter.readFile('OPS/images/bookmanager-cover.png'), cover);
        assert.equal((await library.getFileInfo(fourth)).writer, '외부 편집');
        await step('organize-enter');
        assert.equal((await step('organize-tool-result')).work.menu, 'ArtDone');
        await step('organize-key-escape');
        await step('organize-tool-offer');
        assert.equal((await step('organize-tool-replace')).work.tools.count, 2);
        assert.equal((await step('organize-key-escape')).work.tools.count, 2);
        assert.equal((await step('organize-tool-back')).work.tools.tool, 'Home');
        console.log('표지 도구 · 혼합 전달과 추가·교체·취소, 그룹과 개별 후보, 내부 선택, 4개 형식 저장과 기존 정보 보존을 확인했습니다.');
        {
            const names = join(folder, 'Names');
            const many = join(folder, 'Many');
            mkdirSync(names);
            mkdirSync(many);
            for (const literal of ['ㅎㅏㄴㄱㅡㄹ.txt', 'ㄱㅣ.txt', 'ㄱㅏ.txt', '가.txt', '.ㅇㅣㄹㅡㅁ.txt']) {
                writeFileSync(join(names, literal), '내용 그대로');
            }
            for (let i = 0; i < 152; i++) writeFileSync(join(many, 'ㅇㅣㄹㅡㅁ ' + i + '.txt'), '숫자 ' + i);
            const prior = join(names, 'ㅎㅏㄴㄱㅡㄹ.txt');
            const after = join(names, '한글.txt');
            const { size, mtimeMs } = statSync(prior);
            await library.upsertFileInfo({ path: prior, size, mtime: mtimeMs, title: '유지할 제목', writer: '지은이' });
            const position = await library.upsertReadingState(prior, { format: 'txt', pageIndex: 3, pageCount: 10, status: 'reading' });
            const location = () => db.prepare('SELECT file_path FROM reading_states WHERE item_id=?').get(position.itemId).file_path;
            const opts = async name => (await step('organize-tool-opt-' + name)).work.tools.optimizer;
            let n = await opts('start');
            assert.deepEqual([n.count, n.ready, n.checked, n.review], [3, 2, 1, 2]);
            assert.ok((await opts('hidden')).stale);
            assert.equal((await step('organize-key-meta-save')).work.menu, 'None');
            assert.equal((await opts('check')).count, 4);
            await opts('hidden');
            await opts('check');
            assert.equal(n.conflicts, 1);
            await opts('scope');
            assert.equal((await step('organize-enter')).work.menu, 'ToolChoice(NameScope)');
            await step('organize-keys-down');
            await step('organize-keys-escape');
            assert.equal((await opts('edit')).scope, 'All');
            await opts('invalid');
            n = (await step('organize-key-escape')).work.tools.optimizer;
            assert.deepEqual([n.editing, n.invalid, n.checked], [null, 0, 1]);
            assert.notEqual((await opts('edit')).editing, null);
            await opts('invalid');
            n = (await step('organize-enter')).work.tools.optimizer;
            assert.deepEqual([n.editing, n.invalid, n.checked], [null, 1, 1]);
            await opts('edit');
            await opts('type');
            n = (await step('organize-tab')).work.tools.optimizer;
            assert.deepEqual([n.editing, n.invalid, n.checked], [null, 0, 2]);
            assert.equal((await step('organize-key-meta-save')).work.menu, 'None');
            assert.ok(existsSync(prior) && !existsSync(after));
            n = await opts('run');
            assert.ok(n.undo && n.success === 2);
            assert.equal(readFileSync(after, 'utf8'), '내용 그대로');
            assert.equal((await library.getFileInfo(after)).writer, '지은이');
            assert.equal(location(), library.normalizeFilePath(after));
            assert.ok(existsSync(join(names, '직접 수정.txt')));
            await step('organize-key-escape');
            assert.equal((await step('organize-key-undo')).work.menu, 'None');
            assert.ok(existsSync(after));
            assert.equal((await opts('undo')).undo, false);
            assert.ok(existsSync(prior) && !existsSync(after));
            assert.equal(location(), library.normalizeFilePath(prior));
            await opts('more');
            n = (await step('organize-enter')).work.tools.optimizer;
            assert.deepEqual([n.groups, n.pages, n.count], [2, 2, 155]);
            assert.deepEqual([n.visible, n.headers], [150, 2]);
            n = await opts('next');
            assert.deepEqual([n.page, n.visible, n.headers], [1, 5, 1]);
            assert.equal((await opts('remove')).groups, 1);
            assert.ok(existsSync(join(many, 'ㅇㅣㄹㅡㅁ 0.txt')));
            assert.equal((await step('organize-tool-back')).work.tools.tool, 'Home');
            console.log('파일명 · 범위 선택, 이름 충돌, 인라인 편집과 취소, 150개 단위 분할, 변경·복원 후 공유 서재와 읽던 위치를 확인했습니다.');
        }
        {
            const dir = join(folder, 'CBZ');
            mkdirSync(dir);
            const files = [1, 3, 5].map(n => join(dir, '같은 시리즈 ' + n + '권.cbz'));
            const cbzInfo = file => parseComicInfoXml(new Zip(file).readAsText('ComicInfo.xml'));
            for (const [i, file] of files.entries()) {
                const z = new Zip();
                z.addZipComment('keep');
                z.addFile('01.png', page);
                if (i !== 2) z.addFile('ComicInfo.xml', Buffer.from('<ComicInfo><Writer>작가</Writer><Genre>액션, 삭제</Genre><Tags>태그2, TaG, 태그10, TAG</Tags><Count>12</Count><Pages><Page Image="0"/></Pages></ComicInfo>'));
                z.writeZip(file);
            }
            const initial = readFileSync(files[0]);
            const { size, mtimeMs } = statSync(files[0]);
            await library.upsertFileInfo({ path: files[0], size, mtime: mtimeMs, title: '기존 제목', writer: '작가', genre: '액션, 삭제' });
            const row = () => db.prepare('SELECT title,writer,genre,tags,volume,volume_count FROM files WHERE path=?').get(library.normalizeFilePath(files[0]));
            const tags = async op => (await step(op.startsWith('organize-') ? op : 'organize-tool-cbz-' + op)).work.tools.tags;
            const previewTags = () => tags('preview');
            const saveTags = () => tags('apply');
            let t = await tags('start');
            assert.deepEqual([t.found,t.scanned,t.selected,t.genres,t.tags,t.backup], [3,2,0,2,4,true]);
            assert.equal((await tags('registered')).checked, 0);
            assert.equal((await tags('all')).checked, 1);
            assert.equal((await tags('given')).checked, 1);
            t = await tags('scan');
            assert.deepEqual([t.scanned, t.pendingVisible, t.pending], [2, true, 0]);
            await tags('kind');
            assert.equal((await step('organize-enter')).work.menu, 'ToolChoice(TagField)');
            await step('organize-keys-down');
            assert.equal((await tags('organize-enter')).field, 1);
            await tags('kind');
            await step('organize-enter');
            await step('organize-keys-up');
            assert.equal((await tags('organize-enter')).field, 0);
            await tags('genre');
            await tags('pick');
            assert.equal((await tags('filter')).selected, 2);
            assert.equal((await previewTags()).preview, 2);
            assert.equal((await tags('organize-key-meta-save')).preview, 2);
            assert.equal((await tags('backup')).preview, null);
            assert.deepEqual(readFileSync(files[0]), initial);
            await tags('backup');
            assert.equal((await previewTags()).preview, 2);
            t = await saveTags();
            assert.deepEqual([t.saved,t.errors,t.warnings,t.journals], [2,0,0,2]);
            assert.equal(cbzInfo(files[0]).Genre, '액션');
            assert.equal(cbzInfo(files[0]).Tags, '태그2, 태그10, TAG');
            assert.equal(row().genre, '액션');
            assert.equal(row().tags, cbzInfo(files[0]).Tags);
            assert.equal(row().title, '기존 제목');
            assert.equal(row().writer, '작가');
            assert.ok(readFileSync(files[0]).subarray(0, initial.length).equals(initial));
            const backups = readdirSync(join(dir, 'bak'));
            assert.equal(backups.length, 2);
            assert.ok(backups.some(sub => {
                const p = join(dir, 'bak', sub, '같은 시리즈 1권.cbz');
                return existsSync(p) && readFileSync(p).equals(initial);
            }));
            await step('organize-key-escape');
            await tags('scan');
            t = await tags('switch');
            assert.deepEqual([t.add,t.auto,t.selected,t.checked,t.scanned], [true,false,0,1,3]);
            await tags('focus');
            await tags('draft');
            t = await tags('organize-enter');
            assert.deepEqual([t.draft,t.committed,t.preview], ['', '판타지, 액션', null]);
            assert.equal((await tags('organize-key-backspace')).committed, '판타지');
            await tags('organize-tab');
            await tags('backup');
            await tags('add');
            await tags('auto');
            assert.equal((await previewTags()).preview, 3);
            t = await saveTags();
            assert.deepEqual([t.saved,t.errors,t.warnings,t.journals], [3,0,0,3]);
            assert.equal(cbzInfo(files[0]).Genre, '액션, 판타지');
            assert.equal(cbzInfo(files[0]).Tags, '태그2, 태그10, TAG, 로맨스/일상, 완결');
            for (const [i,file] of files.entries()) {
                const z = new Zip(file);
                assert.equal(Number(cbzInfo(file).Count), 5);
                assert.equal(Number(cbzInfo(file).Volume), 2*i+1);
                assert.deepEqual(z.readFile('01.png'), page);
                assert.equal(z.getZipComment(), 'keep');
                assert.equal(z.getEntries().length, 2);
            }
            assert.equal(Number(row().volume_count), 5);
            assert.equal(Number(row().volume), 1);
            assert.equal(readdirSync(join(dir, 'bak')).length, 2);
            await step('organize-key-escape');
            assert.equal((await tags('pending')).pending, 0);
            await step('organize-key-escape');
            assert.equal((await tags('invalid')).provided, 1);
            for (let i=0; i<58; ++i) mkdirSync(join(folder, 'Boxes', 'T' + i), { recursive: true });
            assert.equal((await tags('many')).pages, 2);
            assert.equal((await tags('next')).page, 1);
            t = await tags('search');
            assert.deepEqual([t.visible,t.page,t.checked], [1,0,58]);
            assert.equal((await tags('exclude')).checked, 57);
            await step('organize-key-escape');
            await step('organize-tool-back');
            console.log('장르·태그 · 선택과 미리보기 무효화, 추가·제거와 자동 번호, 원본·백업·XML·서재 보존을 확인했습니다.');
        }
        {
            const dir = join(folder, 'Optimize');
            const extra = join(folder, 'Compare');
            mkdirSync(dir);
            mkdirSync(extra);
            const files = ['책 1.epub','책 2.epub'].map(name => join(dir, name));
            const z = new Zip();
            const chapter = '<html><body><p>원래 본문</p><img src="inside.png"/></body></html>';
            z.addFile('mimetype', Buffer.from('application/epub+zip'));
            z.addFile('META-INF/container.xml', Buffer.from('<container><rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>'));
            z.addFile('book.opf', Buffer.from('<package version="3.0"><manifest><item id="front" href="front.png" properties="cover-image" media-type="image/png"/><item id="body" href="body.xhtml" media-type="application/xhtml+xml"/><item id="image" href="inside.png" media-type="image/png"/><item id="extra" href="extra.png" media-type="image/png"/></manifest><spine><itemref idref="body"/></spine></package>'));
            z.addFile('body.xhtml', Buffer.from(chapter));
            z.addFile('front.png', cover);
            z.addFile('inside.png', page);
            z.addFile('extra.png', cover);
            z.addZipComment('test note');
            z.writeZip(files[0]);
            const original = readFileSync(files[0]);
            copyFileSync(files[0], files[1]);
            for (let i=0; i<5; ++i) copyFileSync(files[0], join(extra, 'More ' + i + '.epub'));
            const { size, mtimeMs } = statSync(files[0]);
            await library.upsertFileInfo({ path: files[0], size, mtime: mtimeMs, title: '공유 제목', writer: '유지' });
            const run = async op => (await step('organize-tool-epub-' + op)).work.tools.compact;
            let s = await run('open');
            assert.deepEqual([s.count,s.checked,s.ready,s.backup,s.rows], [2,2,2,true,7]);
            const compactKey = async op => (await step('organize-' + op)).work.tools.compact;
            assert.equal((await run('manual')).quality, 72);
            await run('slider');
            assert.equal((await compactKey('keys-up')).quality, 73);
            await run('edge');
            assert.equal((await compactKey('tab')).dimension, 1600);
            await run('filter-kind');
            assert.equal((await step('organize-enter')).work.menu, 'ToolChoice(Epub(0))');
            await compactKey('keys-down');
            assert.equal((await compactKey('keys-escape')).kind, 0);
            assert.equal((await run('manual')).manual, true);
            assert.ok((await run('remove')).max > 0);
            await run('size');
            assert.equal((await run('dimension')).exception, 256);
            await run('copy');
            assert.equal((await run('more')).ready, 7);
            assert.equal((await run('compare')).comparing, true);
            await run('queue');
            assert.equal((await compactKey('keys-end')).selected, 6);
            assert.equal((await compactKey('key-space')).checked, 6);
            assert.deepEqual((await compactKey('tab')).queueFocus, [0, false]);
            assert.equal((await compactKey('backtab')).queueFocus, null);
            assert.equal((await compactKey('enter')).comparing, false);
            await run('queue');
            assert.equal((await compactKey('keys-home')).selected, 0);
            await run('compare');
            assert.equal((await run('filter')).matches, 5);
            assert.equal((await run('only')).checked, 5);
            await run('clear-filter');
            assert.equal((await run('drop')).count, 2);
            s = await run('all');
            assert.deepEqual([s.checked,s.exception],[2,256]);
            s = await run('run');
            assert.deepEqual([s.logs,s.ok,s.ready], [2,2,2]);
            for (const [i,file] of files.entries()) {
                const edited = new Zip(file);
                assert.ok(statSync(file).size < size);
                assert.deepEqual(readFileSync(join(dir,'bak','책 ' + (i+1) + '.epub')),original);
                assert.equal(edited.readAsText('body.xhtml'), chapter);
                assert.deepEqual(edited.readFile('front.png'),cover);
                assert.equal(edited.readFile('inside.png').readUInt32BE(20), i ? 1330 : 256);
                assert.equal(edited.getEntry('extra.png'), null);
                assert.ok(!edited.readAsText('book.opf').includes('extra.png'));
                assert.equal(edited.getZipComment(),'test note');
            }
            const row = db.prepare('SELECT title,writer,size FROM files WHERE path=?').get(library.normalizeFilePath(files[0]));
            assert.deepEqual([row.title,row.writer,row.size], ['공유 제목','유지',statSync(files[0]).size]);
            await run('close');
            await step('organize-key-escape');
            await step('organize-tool-back');
            console.log('EPUB 최적화 · 두 권의 설정과 예외, 비교·필터, 본문·표지·원본 백업과 공유 DB를 확인했습니다.');
        }
        {
            const path = join(folder, 'Manuscript.txt');
            const backup = join(folder, 'Manuscript.bak.txt');
            const original = '   작은 섬에  바다가 보였다.\r\n\r\n해가 지자 바다 위에 달이 떴다.\r\n' +
                '“이곳에 오래 머무르자.”\r\n\r\n   어제는  바다 가까이 걸었다.\r\n' +
                '오늘도 작은 배가 바람을 기다리고 있다.\r\n'.repeat(4000);
            writeFileSync(path, original);
            const { size, mtimeMs } = statSync(path);
            await library.upsertFileInfo({ path, size, mtime: mtimeMs, title: '바닷가', writer: '유지' });
            const run = async op => (await step('organize-tool-txt-' + op)).work.tools.cleaner;
            const escape = async () => (await step('organize-key-escape')).work.tools.cleaner;
            assert.equal((await run('home')).recent, 0);
            let t = await run('mixed');
            assert.ok(t.count >= 2 && t.dirty && t.backup && t.open && t.recent === 1);
            const key = async op => (await step('organize-' + op)).work.tools.cleaner;
            await run('focus-join');
            assert.equal((await key('enter')).menu, 'ToolChoice(Text(0))');
            await key('keys-down');
            assert.equal((await escape()).menu, 'None');
            await run('focus-backup');
            assert.equal((await key('key-space')).backup, false);
            assert.equal((await key('key-space')).backup, true);
            assert.equal((await run('row')).at, 0);
            assert.equal((await run('previous-change')).at, 0);
            assert.equal((await run('next-change')).at, 1);
            assert.equal((await run('quotes')).quote, true);
            await run('row');
            assert.equal((await run('preset')).presets, 1);
            await escape();
            assert.deepEqual((await run('search')).hits, [1,3]);
            await run('next');
            const find = await run('find');
            assert.equal(find.menu, 'TxtFind');
            assert.deepEqual(find.searchFocus, [1,0]);
            await key('backtab');
            assert.equal((await key('enter')).expanded, false);
            assert.equal((await key('enter')).expanded, true);
            assert.deepEqual((await key('tab')).searchFocus, [1,0]);
            assert.equal((await key('tab')).searchFocus, null);
            assert.deepEqual((await run('one')).hits, [1,2]);
            await escape();
            assert.deepEqual((await run('all')).hits, [1,0]);
            assert.deepEqual((await run('undo')).hits, [1,2]);
            assert.deepEqual((await run('redo')).hits, [1,0]);
            assert.equal((await run('symbols')).picker.items, 1018);
            assert.equal((await key('tab')).picker.category, true);
            await key('enter');
            assert.equal((await key('keys-down')).picker.dropdown, 1);
            assert.equal((await key('enter')).picker.group, 'punctuation');
            assert.equal((await key('tab')).picker.grid, true);
            const lastSymbol = (await key('keys-end')).picker;
            assert.equal(lastSymbol.at, lastSymbol.items - 1);
            assert.equal((await key('keys-home')).picker.at, 0);
            await escape();
            assert.equal((await run('emoji')).picker.items, 3944);
            await key('tab');
            await key('tab');
            assert.equal((await key('keys-end')).picker.at, 3943);
            assert.equal((await key('enter')).picker.inserted, true);
            await escape();
            await run('undo');
            await run('edit');
            assert.equal((await step('linked-close')).work.tools.cleaner.menu, 'TxtConfirm');
            assert.ok((await escape()).dirty);
            assert.equal((await run('reset')).confirm, true);
            await escape();
            const other = await run('double');
            assert.ok(other.open && other.confirm && other.dirty);
            assert.ok((await escape()).dirty);
            assert.equal(readFileSync(path, 'utf8'), original);
            assert.equal((await run('save')).dirty, false);
            const expected = '\ufeff한글\n' + original.replaceAll('\r\n', '\n').replace(/^ +/gm, '').replaceAll('  ', ' ').replaceAll('바다', '강물');
            assert.equal(readFileSync(backup, 'utf8'), original);
            assert.ok(readFileSync(path, 'utf8') === expected);
            const row = db.prepare('SELECT title,writer,size FROM files WHERE path=?').get(library.normalizeFilePath(path));
            assert.deepEqual([row.title,row.writer,row.size], ['바닷가','유지',statSync(path).size]);
            assert.equal((await run('back')).recent, 1);
            await run('close');
            console.log('텍본 · 드롭 제한, 양쪽 찾기, 치환과 실행 취소, 한글 조합, 백업과 기존 DB를 확인했습니다.');
        }
        {
            const run = async op => (await step('organize-tool-writer-' + op)).work.tools.writer;
            assert.equal((await run('home')).recent, 0);
            assert.equal((await run('new')).chapters, 1);
            const text = '하늘을 걷는 밤\n창을 열면 새벽이 보였다. 바다 건너에서 희미한 불빛이 떠올랐다.\n아침이 왔다.';
            const typed = await run('type');
            assert.equal(typed.chars, text.length);
            const away = (await step('organize-work-org')).work;
            assert.equal(away.tab,'organizer');
            const resumed = await run('shortcut');
            assert.ok(resumed.open && resumed.dirty && resumed.toolbar[1]);
            for (const key of ['index','chars','head','rev']) assert.equal(resumed[key],typed[key]);
            assert.equal((await run('home')).rev,typed.rev);
            await run('bold');
            for (const [chord, command] of [['p', 'Paragraph'], ['t', 'Style'], ['f', 'Marker']]) {
                const menu = await run('key-ctrl-alt-shift-' + chord);
                assert.equal(menu.menu, 'ToolChoice(Writer(' + command + '))');
                await run('key-escape');
                if ((await run('key-start')).toolbar[1] !== true) throw new Error('본문 포커스 복귀 실패');
            }
            const list = await run('list');
            assert.equal(list.block, 'orderedList');
            assert.equal(list.hitTest, true);
            assert.equal((await run('undo')).block, 'paragraph');
            await run('large');
            await run('colors');
            await run('custom');
            await run('yes');
            assert.equal((await run('indented')).hitTest, true);
            assert.equal((await run('heading')).hitTest, true);
            assert.equal((await run('split')).chapters, 2);
            assert.equal((await run('first')).index, 0);
            assert.equal((await run('merge')).dialog, 'Merge');
            assert.equal((await run('yes')).chapters, 1);
            assert.equal((await run('undo')).chapters, 2);
            assert.equal((await run('redo')).chapters, 1);
            assert.equal((await run('css')).dialog, 'Css(false)');
            assert.ok((await run('yes')).css > 0);
            assert.equal((await run('undo')).css, 0);
            assert.ok((await run('redo')).css > 0);
            assert.equal((await run('link')).dialog, 'Link');
            await run('yes');
            await run('follow');
            assert.equal((await run('note')).dialog, 'Footnote');
            await run('yes');
            await run('twocol');
            assert.equal((await run('separator')).dialog, 'Divider');
            assert.deepEqual((await run('select-star')).dividers, []);
            assert.deepEqual((await run('key-escape')).dividers, []);
            await run('separator');
            assert.deepEqual((await run('stars')).dividers, ['stars']);
            await run('down');
            await run('undo');
            await run('redo');
            const mixed = await run('assets');
            assert.equal(mixed.assets, 1);
            assert.equal(mixed.resources.rejected, 1);
            await run('place');
            const key = async op => (await step('organize-' + op)).work.tools.writer;
            assert.equal((await run('table')).dialog, 'Table(false)');
            assert.deepEqual((await run('key-down')).tableSize, ['2', '3']);
            await run('key-shift-tab');
            assert.deepEqual((await run('key-down')).tableSize, ['3', '3']);
            assert.deepEqual((await key('key-meta-down')).tableSize, ['4', '3']);
            assert.deepEqual((await key('enter')).cells, [4,3,12,0,0]);
            assert.deepEqual((await key('tab')).cells, [4,3,12,0,1]);
            assert.deepEqual((await key('backtab')).cells, [4,3,12,0,0]);
            assert.equal((await run('cells')).dialog, 'Table(true)');
            assert.deepEqual((await run('combine')).cells, [4,3,9,0,0]);
            assert.deepEqual((await run('divide')).cells, [4,3,12,0,0]);
            assert.deepEqual((await run('undo')).cells, [4,3,9,0,0]);
            assert.deepEqual((await run('redo')).cells, [4,3,12,0,0]);
            assert.equal((await run('pane-properties')).details.type, 'cell');
            assert.equal((await run('detail-cell')).details.cell.cellPadding, 16);
            const styledCell = (await run('key-right')).details.cell;
            assert.deepEqual([styledCell.cellPadding, styledCell.backgroundColor, styledCell.verticalAlign], [17, '#226699', 'bottom']);
            await run('detail-clear');
            assert.equal((await run('key-enter')).details.cell.backgroundColor, null);
            assert.equal((await run('undo')).details.cell.backgroundColor, '#226699');
            await run('tint');
            await run('width');
            assert.deepEqual((await run('table-end')).cells, [4,3,12,3,2]);
            assert.deepEqual((await key('tab')).cells, [5,3,15,4,0]);
            assert.deepEqual((await run('undo')).cells, [4,3,12,3,2]);
            assert.equal((await run('save')).saved, true);
            const { openProjectPackage } = await import('../backup/legacy2/electron/epubEditor/package.js');
            const project = await openProjectPackage(join(folder, 'Draft.bmepub'), join(temp, 'imported-assets'));
            assert.equal(project.chapters.length, 1);
            assert.equal(project.assets.length, 1);
            const blocks = project.chapters[0].content.content;
            const table = blocks.find(n => n.type === 'table');
            assert.equal(table.content.length, 4);
            const corner = table.content[0].content[0];
            assert.deepEqual([corner.type,corner.attrs.colwidth,corner.attrs.backgroundColor], ['tableHeader',[165],'#ff77dd']);
            assert.ok(blocks.some(n => n.type === 'image' && n.attrs.assetId === project.assets[0].id));
            assert.ok(blocks.some(n => n.type === 'heading' && n.content?.some(t => t.text === '하늘' && t.marks?.some(m => m.type === 'bold'))));
            const title = blocks.find(n => n.type === 'heading' && n.content?.[0]?.text === '하늘');
            const style = title.content[0].marks.find(m => m.type === 'textStyle').attrs;
            assert.deepEqual([style.color,style.fontSize,title.attrs.firstLineIndent], ['#112266','32px',-1]);
            assert.equal(title.content[0].marks.find(m => m.type === 'link').attrs.href, 'epub:' + project.chapters[0].id + '#' + title.attrs.id);
            assert.equal(title.content.find(n => n.type === 'footnote').attrs.text, '장 안의 첫 각주입니다.');
            assert.equal(blocks.find(n => n.type === 'columns').content.length, 2);
            assert.ok(blocks.findIndex(n => n.type === 'horizontalRule' && n.attrs.dividerStyle === 'stars') > blocks.findIndex(n => n.type === 'columns'));
            assert.equal((await run('add')).chapters, 2);
            assert.equal((await step('linked-close')).work.tools.writer.dialog, 'Leave');
            assert.equal((await step('organize-key-escape')).work.tools.writer.chapters, 2);
            assert.equal((await run('back')).dialog, 'Leave');
            assert.equal((await run('yes')).recent, 1);
            assert.equal((await run('resume')).chapters, 2);
            await run('back');
            await run('yes');
            assert.equal((await run('copy')).recent, 2);
            await run('remove');
            assert.equal((await run('yes')).recent, 1);
            assert.equal((await run('open')).chapters, 1);
            await run('back');
            await run('close');
            console.log('EPUB 제작 · 본문, 분할·병합, CSS 이력, 이미지, 프로젝트 호환과 자동 복구를 확인했습니다.');
        }
        {
            const run = async op => (await step('organize-tool-writer-' + op)).work.tools.writer;
            const z = new Zip();
            const target = join(folder, 'Incoming.epub');
            z.addFile('mimetype', Buffer.from('application/epub+zip'));
            z.addFile('META-INF/container.xml', Buffer.from('<container><rootfile full-path="book.opf"/></container>'));
            z.addFile('book.opf', Buffer.from('<package version="3.0"><metadata><title>가져온 원고</title><creator>누리</creator></metadata>' +
                '<manifest><item id="cover" properties="cover-image" href="cover.png" media-type="image/png"/><item id="one" href="main.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="one"/></spine></package>'));
            z.addFile('main.xhtml', Buffer.from('<html><head><title>새벽</title></head><body><h1>별이 지는 밤</h1><p style="color:#348">남은 이야기</p><img src="missing.png" alt="대체"/><a href="#lost">끊어진 링크</a></body></html>'));
            z.addFile('cover.png', cover);
            z.writeZip(target);
            const original = readFileSync(target);
            const info = await run('epub');
            assert.equal(info.dialog, 'Imported');
            assert.equal(info.issues, 3);
            assert.equal((await run('yes')).assets, 1);
            const incoming = await run('plain');
            assert.equal(incoming.dialog, 'Plain');
            assert.equal(incoming.plain, 5);
            assert.equal((await run('bad')).plain, 5);
            assert.equal((await run('utf')).plain, 5);
            assert.equal((await run('yes')).chapters, 6);
            await run('first');
            const hits = await run('find');
            assert.equal(hits.found, 4000);
            assert.ok(hits.index === 1 && hits.selected);
            assert.equal((await run('prev')).index, 5);
            assert.equal((await run('one')).found, 3999);
            assert.equal((await run('all')).found, 0);
            assert.equal((await run('undo')).found, 3999);
            assert.equal((await run('redo')).found, 0);
            assert.equal((await run('undo')).found, 3999);
            await step('organize-key-escape');
            assert.ok((await run('blanks')).blanks >= 2);
            await run('yes');
            await run('undo');
            await run('first');
            await run('last');
            await run('undo');
            assert.equal((await run('sundo')).chapters, 1);
            await run('plain');
            assert.equal((await run('short')).plain, 1);
            await run('cursor');
            const edited = await run('yes');
            assert.ok(edited.chapters === 1 && edited.chars > incoming.chars);
            await run('sym');
            await step('organize-key-escape');
            const picker = async op => (await step('organize-tool-writer-' + op)).work.tools.cleaner.picker;
            assert.equal((await picker('emoji')).items, 1914);
            assert.equal((await picker('symbol-search')).value, '👍');
            await picker('key-tab');
            assert.equal((await picker('key-tab')).skin, true);
            for (let i = 1; i <= 3; i++) assert.equal((await picker('key-down')).dropdown, i);
            assert.equal((await picker('key-enter')).value, '👍🏽');
            assert.equal((await picker('key-tab')).grid, true);
            assert.ok((await picker('key-space')).inserted);
            await run('key-escape');
            assert.ok((await picker('emoji')).recent > 0);
            await picker('key-tab');
            await picker('key-down');
            const recent = await picker('key-enter');
            assert.equal(recent.group, 'recent');
            assert.equal(recent.value, '👍🏽');
            await run('key-escape');
            assert.equal((await run('undo')).chars, edited.chars);
            assert.equal((await run('undo')).chars, incoming.chars);
            await run('back');
            await run('yes');
            await run('close');
            assert.ok(readFileSync(target).equals(original));
            console.log('원고 변환 · EPUB 원본 유지와 안내, TXT 인코딩 재해석 및 장·커서 삽입과 복귀를 확인했습니다.');
        }
        {
            const run = async op => (await step('organize-tool-writer-' + op)).work.tools.writer;
            const root = join(temp, 'rust', 'epub-editor');
            const { validateParagraphFormatLibrary } = await import('../backup/legacy2/electron/epubEditor/paragraphFormats.js');
            const { ContentTemplateLibrary } = await import('../backup/legacy2/electron/epubEditor/templateLibrary.js');
            const { openProjectPackage } = await import('../backup/legacy2/electron/epubEditor/package.js');
            await run('home');
            assert.equal((await run('open')).assets, 1);
            assert.equal((await run('preset-format')).dialog, 'Presets(Formats)');
            assert.equal((await run('preset-style')).presets.changed, true);
            assert.equal((await run('dismiss')).presets.confirm, true);
            assert.equal((await run('dismiss')).presets.confirm, false);
            const saved = await run('preset-save');
            assert.equal(saved.presets.formats, 1);
            assert.equal(saved.presets.changed, false);
            const formats = validateParagraphFormatLibrary(JSON.parse(readFileSync(join(root, 'paragraph-formats.json'))));
            assert.equal(formats.formats[0].name, '바다');
            assert.equal((await run('yes')).menu, 'None');
            assert.equal((await run('preset-manager')).presets.user, true);
            assert.equal((await run('preset-delete')).presets.confirm, true);
            assert.equal((await run('preset-confirm')).presets.formats, 0);
            await run('dismiss');
            assert.equal((await run('preset-book')).presets.readonly, true);
            assert.equal((await run('preset-clone')).presets.changed, true);
            await run('dismiss');
            await run('preset-confirm');
            await run('preset-book');
            assert.equal((await run('preset-chapter')).presets.resources, 1);
            await run('preset-title');
            await run('preset-mark');
            assert.equal((await run('preset-save')).presets.templates, 1);
            await run('dismiss');
            const original = (await new ContentTemplateLibrary(root).list()).templates[0];
            assert.equal(original.assets.length, 1);
            assert.equal(original.content.content[0].attrs.paragraphFormat.name, '바다');
            await run('back');
            await run('yes');
            await run('new');
            await run('preset-book');
            assert.equal((await run('preset-show')).presets.user, true);
            const inserted = await run('yes');
            assert.equal(inserted.assets, 1);
            assert.equal(inserted.block, 'heading');
            assert.equal((await run('undo')).chars, 0);
            assert.equal((await run('redo')).chars, inserted.chars);
            await run('preset-book');
            await run('preset-show');
            await run('preset-delete');
            assert.equal((await run('preset-confirm')).presets.templates, 0);
            await run('dismiss');
            assert.equal((await run('stamped')).saved, true);
            const project = await openProjectPackage(join(folder, 'Stamped.bmepub'), join(temp, 'preset-assets'));
            const chapter = project.chapters[0];
            const first = chapter.content.content[0];
            assert.equal(first.attrs.level, 3);
            assert.equal(first.attrs.paragraphFormat.alignment, 'center');
            assert.equal(first.attrs.paragraphFormat.spaceBefore, 0.2);
            assert.ok(first.content[0].marks.some(m => m.type === 'underline'));
            assert.equal(first.content[0].marks.find(m => m.type === 'link').attrs.href, 'epub:' + chapter.id + '#' + first.attrs.id);
            assert.notEqual(first.attrs.id, original.content.content[0].attrs.id);
            assert.notEqual(project.assets[0].id, original.assets[0].id);
            assert.ok(chapter.content.content.some(n => n.type === 'image' && n.attrs.assetId === project.assets[0].id));
            await run('back');
            await run('close');
            console.log('보관함 · 문단 형식, 템플릿 편집과 삽입, 참조·이력 및 삭제 뒤 독립 보존을 확인했습니다.');
        }
        {
            const run = async op => (await step('organize-tool-writer-' + op)).work.tools.writer;
            const { openProjectPackage } = await import('../backup/legacy2/electron/epubEditor/package.js');
            const read = name => openProjectPackage(join(folder, name + '.bmepub'), join(temp, 'verify-' + name));
            copyFileSync(join(root, 'assets/Reader500.ttf'), join(folder, 'Type.ttf'));
            await run('home');
            await run('new');
            const length = (await run('type')).chars;
            assert.equal((await run('book-assets')).assets, 2);
            assert.equal((await run('book-empty')).book.title, false);
            assert.equal((await run('book-metadata')).book.description, 7200);
            assert.equal((await run('book-style')).book.size, 19);
            assert.equal((await run('book-invalid')).book.valid, false);
            const fonts = await run('book-font');
            assert.ok(fonts.book.valid && fonts.book.font);
            assert.equal((await run('book-design')).book.mode, 'design');
            assert.equal((await run('book-save')).saved, true);
            const design = await read('Book');
            assert.equal(design.metadata.description, '책 이야기\n'.repeat(1200));
            assert.equal(design.metadata.title, '섬과 바람');
            assert.equal(design.metadata.language, 'ko-KR');
            assert.equal(design.metadata.isbn, '9781234567897');
            assert.equal(design.metadata.date, '2026-11-30');
            assert.equal(design.metadata.rights, '무단 전재 금지');
            assert.equal(design.cover.background, '#164135');
            assert.equal(design.cover.subtitle, '첫 번째 여행');
            assert.equal(design.style.font, 'font-' + design.assets.find(a => a.kind === 'font').id);
            assert.deepEqual([design.style.color,design.style.indent,design.style.fontSize], ['#334422',0.3,19]);
            assert.equal((await run('book-none')).book.mode, 'none');
            await run('book-other');
            assert.equal((await read('Other')).cover.mode, 'none');
            const emptyCover = await run('book-image');
            assert.equal(emptyCover.book.picture, false);
            const assigned = await run('book-cover-import');
            assert.equal(assigned.book.picture, true);
            assert.equal(assigned.assets, emptyCover.assets);
            assert.equal(assigned.chars, emptyCover.chars);
            await run('book-final');
            const pic = await read('Cover');
            assert.equal(pic.cover.assetId, pic.assets.find(a => a.kind === 'image').id);
            await run('back');
            const reopened = await run('book-open');
            assert.equal(reopened.chars, length);
            assert.equal(reopened.dirty, false);
            assert.deepEqual(reopened.book, { description:7200, font:true, mode:'design', picture:false, size:19, title:true, valid:true });
            await run('back');
            await run('close');
            console.log('책 정보 · 설명·발행일·ISBN·권리·글꼴·기본 서식과 세 표지 방식의 저장 및 재열기를 확인했습니다.');
        }
        {
            const run = async op => (await step('organize-tool-writer-' + op)).work.tools.writer;
            await run('home');
            await run('new');
            await run('type');
            await run('assets');
            const raw = readFileSync(join(folder,'sample.png'));
            await run('pic-first');
            await run('place');
            const selected = await run('pic-select');
            assert.equal(selected.picture.count, 2);
            assert.equal(selected.picture.same, true);
            assert.equal((await run('pane-properties')).details.type, 'image');
            const scaled = await run('detail-image');
            assert.equal(scaled.details.mirrored, true);
            assert.equal(scaled.picture.width, 76);
            assert.equal((await run('key-left')).picture.width, 75);
            const entered = await run('pic-caption');
            assert.ok(entered.picture.alt && entered.picture.caption);
            assert.equal((await run('pic-wrap')).picture.width, 50);
            assert.equal((await run('pic-unit')).picture.unit, 'px');
            assert.equal((await run('pic-drag')).picture.width, 212);
            assert.equal((await run('pic-decoration')).picture.decorative, true);
            assert.equal((await run('undo')).picture.decorative, false);
            assert.equal((await run('pic-editor')).menu, 'ImageEditor');
            await step('organize-tool-edit-rotate');
            assert.equal((await step('organize-key-escape')).work.tools.writer.assets, 1);
            await run('pic-editor');
            await step('organize-tool-edit-resize');
            await step('organize-tool-edit-size');
            assert.equal((await step('organize-enter')).work.tools.editor.size[0], 384);
            await step('organize-tool-edit-mask');
            await step('organize-tool-edit-color');
            const edited = (await step('organize-tool-edit-apply')).work.tools.writer;
            assert.equal(edited.assets, 2);
            assert.equal(edited.picture.same, false);
            assert.equal((await run('undo')).picture.same, true);
            assert.equal((await run('redo')).picture.same, false);
            assert.equal((await run('pic-save')).saved, true);
            const { openProjectPackage } = await import('../backup/legacy2/electron/epubEditor/package.js');
            const extracted = join(temp,'verify-Picture');
            const project = await openProjectPackage(join(folder, 'Picture.bmepub'), extracted);
            const [first,last] = project.chapters[0].content.content.filter(n => n.type === 'image').map(n => n.attrs);
            assert.notEqual(first.assetId,last.assetId);
            assert.deepEqual([first.width,first.widthUnit,first.textWrap,first.caption,first.alt], [212,'px','right','그림 1. 바람의 방향','두 개의 바람개비']);
            assert.equal(last.width,100);
            assert.ok(readFileSync(join(extracted,last.assetId + '.png')).equals(raw));
            assert.ok(!readFileSync(join(extracted,first.assetId + '.png')).equals(raw));
            await run('back');
            await run('close');
            console.log('본문 그림 · 글 배치·단위·설명·대체 텍스트, 편집 취소와 한 곳만 픽셀 편집, 실행 취소 및 원본을 확인했습니다.');
        }
        {
            const run = async op => (await step('organize-tool-writer-' + op)).work.tools.writer;
            const { openProjectPackage } = await import('../backup/legacy2/electron/epubEditor/package.js');
            const { assetFilename } = await import('../backup/legacy2/electron/epubEditor/model.js');
            const source = join(root, 'docs/home/fonts/dm-sans.woff2');
            const target = join(temp, 'verify-woff');
            copyFileSync(source, join(folder, 'Reader.woff2'));
            await run('home');
            await run('new');
            await run('type');
            assert.equal((await run('asset-web-font')).assets, 1);
            let info = (await run('asset-open')).resources.preview;
            for (let i = 0; info.loading && i < 16; i++) info = (await run('asset-wait')).resources.preview;
            assert.equal(info.font, true);
            await run('asset-show-woff');
            assert.equal((await run('yes')).book.font, true);
            assert.equal((await run('asset-web-save')).saved, true);
            const book = await openProjectPackage(join(folder, 'WebFont.bmepub'), target);
            assert.equal(book.style.font, 'font-' + book.assets[0].id);
            assert.equal(book.assets[0].mime, 'font/woff2');
            assert.deepEqual(readFileSync(join(target, assetFilename(book.assets[0]))), readFileSync(source));
            await run('back');
            await run('close');
            console.log('글꼴 · WOFF2 미리보기와 책 전체 적용, 원본 글꼴 보존을 확인했습니다.');
        }
        {
            const run = async op => (await step('organize-tool-writer-' + op)).work.tools.writer;
            const { openProjectPackage } = await import('../backup/legacy2/electron/epubEditor/package.js');
            copyFileSync(join(root, 'assets/books.png'), join(folder, 'sample.png'));
            copyFileSync(join(root, 'backup/legacy2/src/sounds/meow-1.mp3'), join(folder, 'Voice.mp3'));
            const drop = async where => {
                await step('organize-gesture-asset-over-' + where);
                const result = (await step('organize-gesture-asset-end-' + where)).work;
                assert.equal(result.dragging, false);
                return result.tools.writer;
            };
            await run('home');
            await run('new');
            await run('type');
            const outside = await drop('outside');
            assert.equal(outside.assets, 1);
            assert.equal(outside.resources.images, 0);
            const text = await drop('text');
            assert.equal(text.media.audio, 1);
            assert.equal(text.assets, 2);
            const before = await drop('before');
            assert.equal(before.resources.images, 1);
            assert.deepEqual(before.resources.blocks.slice(0, 4), ['paragraph', 'image', 'audio', 'paragraph']);
            assert.equal((await run('undo')).resources.images, 0);
            await run('asset-reveal');
            const reused = await drop('internal-before');
            assert.equal(reused.assets, 2);
            assert.deepEqual(reused.resources.blocks, before.resources.blocks);
            assert.equal((await run('undo')).resources.images, 0);
            assert.equal((await drop('after')).resources.images, 1);
            assert.equal((await run('asset-drop-save')).saved, true);
            const saved = await openProjectPackage(join(folder, 'Drop.bmepub'), join(temp, 'verify-dropped'));
            const blocks = saved.chapters[0].content.content;
            assert.deepEqual(blocks.slice(0, 4).map(n => n.type), ['paragraph', 'audio', 'image', 'paragraph']);
            assert.equal(blocks[0].content.map(n => n.text).join(''), '하늘을');
            assert.equal(blocks[3].content.map(n => n.text).join(''), ' 걷는 밤');
            assert.equal(saved.assets.length, 2);
            await run('back');
            await run('close');
            console.log('자료 드롭 · 본문 밖 등록, 문장 분할, 블록 전후 삽입과 원고 저장을 확인했습니다.');
        }
        {
            const run = async op => (await step('organize-tool-writer-' + op)).work.tools.writer;
            const { openProjectPackage } = await import('../backup/legacy2/electron/epubEditor/package.js');
            copyFileSync(join(root, 'assets/books.png'), join(folder, 'sample.png'));
            copyFileSync(join(root, 'assets/Reader500.ttf'), join(folder, 'Type.ttf'));
            copyFileSync(join(root, 'backup/legacy2/src/sounds/meow-1.mp3'), join(folder, 'Voice.mp3'));
            const preview = async kind => {
                let { resources: { preview: info } } = await run('asset-open');
                for (let i = 0; info?.loading && i < 16; i++) info = (await run('asset-wait')).resources.preview;
                assert.equal(info.kind, kind);
                assert.ok(!info.loading && !info.failed, JSON.stringify(info));
                await run('asset-show-' + kind);
                return info;
            };
            await run('home');
            await run('new');
            await run('type');
            const files = await run('asset-files');
            assert.equal(files.assets, 3);
            assert.equal(files.resources.count, 3);
            await run('asset-reveal');
            const narrowed = (await run('asset-search')).resources;
            assert.equal(narrowed.count, 1);
            assert.equal(narrowed.selection, files.resources.selection);
            assert.equal((await run('asset-fonts')).resources.count, 0);
            assert.equal((await run('asset-clear')).resources.count, 1);
            assert.equal((await preview('font')).font, true);
            assert.equal((await run('yes')).book.font, true);
            assert.equal((await run('asset-images')).resources.count, 1);
            assert.equal((await run('asset-immediate-close')).resources.preview, null);
            await run('asset-audio');
            const sound = await preview('audio');
            assert.ok(sound.audio && sound.length > 0);
            let played = (await run('asset-audition')).resources.preview;
            for (let i = 0; !played.time && i < 10; i++) played = (await run('asset-wait')).resources.preview;
            assert.ok(played.gain === 0.5 && Math.abs(played.time - sound.length / 2) <= 1);
            assert.equal((await run('asset-dismiss')).resources.preview, null);
            assert.equal((await run('asset-images')).resources.thumbnails, 1);
            assert.ok((await preview('image')).picture.every(n => n > 0));
            assert.equal((await run('yes')).resources.images, 1);
            assert.equal((await run('asset-all')).resources.count, 3);
            assert.equal((await run('asset-save')).saved, true);
            const project = await openProjectPackage(join(folder, 'Mixed.bmepub'), join(temp, 'verify-materials'));
            assert.equal(project.style.font, 'font-' + project.assets.find(a => a.kind === 'font').id);
            const blocks = project.chapters[0].content.content;
            assert.equal(blocks.find(n => n.type === 'image').attrs.assetId, project.assets.find(a => a.kind === 'image').id);
            assert.equal(blocks.some(n => n.type === 'audio'), false);
            await run('back');
            await run('close');
            console.log('자료 관리 · 검색, 종류, 글꼴 적용, 오디오 위치, 그림 미리보기와 재사용을 확인했습니다.');
        }
        {
            const run = async op => (await step('organize-tool-writer-' + op)).work.tools.writer;
            const { openProjectPackage } = await import('../backup/legacy2/electron/epubEditor/package.js');
            copyFileSync(join(root, 'backup/legacy2/src/sounds/meow-1.mp3'), join(folder, 'Voice.mp3'));
            await run('home');
            await run('new');
            await run('type');
            await run('bold');
            assert.equal((await run('clip-file')).assets, 1);
            assert.equal((await run('clip-block')).media.audio, 1);
            assert.equal((await run('detail-audio')).details.type, 'audio');
            assert.equal((await run('detail-tune')).details.audio.volume, 0.67);
            assert.equal((await run('key-right')).details.audio.volume, 0.68);
            await run('detail-loop');
            assert.equal((await run('key-space')).details.audio.loop, true);
            assert.equal((await run('detail-save')).saved, true);
            const draft = await openProjectPackage(join(folder, 'Details.bmepub'), join(temp, 'verify-detail'));
            const sound = draft.chapters[0].content.content.find(n => n.type === 'audio').attrs;
            assert.deepEqual([sound.title, sound.volume, sound.loop, sound.kind], ['저녁 바다', 0.68, true, 'background']);
            const attached = await run('clip-attach');
            assert.equal(attached.menu, 'Writer');
            const moved = attached.media.form;
            assert.ok(moved[1] && Number.isInteger(moved[3]) && moved[4] === 68 && moved[5] && moved[7]);
            await run('key-space');
            assert.deepEqual((await run('key-end')).media.form[2], [false, 1]);
            const asset = (await run('key-enter')).media.form;
            assert.equal(asset[3], null);
            assert.deepEqual(asset.slice(4, 8), moved.slice(4, 8));
            await run('key-space');
            await run('key-home');
            assert.equal((await run('key-enter')).media.form[3], moved[3]);
            await run('clip-tune');
            await run('clip-check');
            const linked = (await run('yes')).media;
            assert.ok(linked.groups === 1 && linked.audio === 0 && linked.parts >= 3);
            assert.equal((await run('undo')).media.audio, 1);
            assert.equal((await run('redo')).media.groups, 1);
            assert.equal((await run('device-on')).device.audible, 1);
            await run('device-off');
            const settings = (await run('clip-edit')).media.form;
            assert.deepEqual(settings.slice(4), [45, true, false, true, '바닷소리']);
            assert.equal((await run('clip-remove')).media.parts, 0);
            await run('undo');
            assert.equal((await run('clip-media')).media.form[1], false);
            assert.equal((await run('clip-error')).media.form[1], false);
            assert.equal((await run('key-enter')).menu, 'Writer');
            assert.equal((await run('clip-valid')).media.form[1], true);
            await run('key-escape');
            await run('clip-web');
            assert.equal((await run('yes')).media.video, 1);
            await run('clip-reveal');
            assert.equal((await run('clip-card-edit')).media.editing, true);
            await run('clip-change');
            assert.equal((await run('yes')).media.video, 1);
            assert.equal((await run('clip-save')).saved, true);
            const project = await openProjectPackage(join(folder, 'Soundtrack.bmepub'), join(temp, 'verify-track'));
            const blocks = project.chapters[0].content.content;
            const media = blocks.find(n => n.type === 'media');
            assert.equal(media.attrs.url, 'https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=135');
            assert.equal(media.attrs.title, '두 번째 영상');
            const parts = blocks.flatMap(n => n.content ?? []).flatMap(n => n.marks ?? []).filter(m => m.type === 'audioRange');
            assert.equal(parts.length, linked.parts);
            const a = parts[0].attrs;
            for (const part of parts) assert.deepEqual(part.attrs, a);
            assert.deepEqual([a.assetId,a.title,a.kind,a.loop,a.controls,a.volume],[project.assets[0].id,'바닷소리','background',true,false,0.45]);
            await run('back');
            await run('close');
            console.log('오디오 · 블록을 다중 문단 구간으로 옮기고 연결 해제·취소, 음량·반복·영상 링크 보존을 확인했습니다.');
        }
        {
            const run = async op => (await step('organize-tool-writer-' + op)).work.tools.writer;
            const { openProjectPackage } = await import('../backup/legacy2/electron/epubEditor/package.js');
            const { documentTtsPreview } = await import('../backup/legacy2/electron/epubEditor/tts.js');
            await run('home');
            await run('new');
            await run('type');
            await run('bold');
            const v = (await run('voice-panel')).voice;
            assert.equal(v.warning, false);
            assert.match(v.spoken, /파란 하늘을/);
            assert.match(v.spoken, /이른 아침/);
            assert.equal((await run('voice-add')).voice.spoken, v.spoken);
            assert.equal((await run('dismiss')).voice.confirm, true);
            assert.equal((await run('dismiss')).voice.confirm, false);
            const applied = (await run('yes')).voice;
            assert.deepEqual([applied.parts,applied.words],[2,1]);
            const reverted = (await run('undo')).voice;
            assert.deepEqual([reverted.parts,reverted.words],[0,0]);
            assert.equal((await run('redo')).voice.words,1);
            assert.equal((await run('voice-focus')).voice.mode,'replace');
            await run('dismiss');
            assert.equal((await run('voice-save')).saved,true);
            const project = await openProjectPackage(join(folder,'Voice.bmepub'), join(temp,'verify-voice'));
            const preview = documentTtsPreview(project.chapters[0].content,project.tts.dictionary);
            assert.deepEqual([preview.original,preview.text],[v.original,v.spoken]);
            await run('back');
            await run('close');
            console.log('낭독 교정 · 발음 사전과 구간 지정을 함께 취소·복원하고 기존 제작기의 낭독문과 대조했습니다.');
        }
        {
            const run = async op => (await step('organize-tool-writer-' + op)).work.tools.writer;
            const { openProjectPackage } = await import('../backup/legacy2/electron/epubEditor/package.js');
            const { validatePresetLibrary, BUILTIN_CSS_PRESETS } = await import('../backup/legacy2/electron/epubEditor/cssPresets.js');
            const { inspectProject } = await import('../backup/legacy2/electron/epubEditor/model.js');
            await run('home');
            await run('new');
            await run('type');
            const length = (await run('css')).sheets.length;
            assert.ok(length > 0);
            const seed = await run('sheet-seed');
            assert.deepEqual([seed.menu,seed.sheets.saved],['Writer',0]);
            const kept = await run('sheet-save');
            assert.deepEqual([kept.menu,kept.sheets.saved],['Writer',1]);
            const list = validatePresetLibrary(JSON.parse(readFileSync(join(temp,'rust','epub-editor','css-presets.json'))));
            assert.equal(list.presets[0].name,'넉넉한 본문');
            assert.equal((await run('dismiss')).sheets.saved,null);
            await run('sheet-browse');
            assert.ok((await run('yes')).sheets.length > length);
            assert.equal((await run('sheet-undo')).sheets.length,length);
            assert.ok((await run('sheet-redo')).sheets.length > length);
            await run('sheet-undo');
            assert.equal((await run('yes')).css,length);
            assert.equal((await run('sheet-invalid')).sheets.invalid,true);
            assert.ok((await run('yes')).sheets.local > 0);
            assert.equal((await run('sheet-reopen')).sheets.invalid,true);
            assert.equal((await run('sheet-browse')).sheets.saved,1);
            assert.equal((await run('sheet-replace')).sheets.confirm,true);
            assert.equal((await run('sheet-reset')).sheets.invalid,false);
            assert.equal((await run('sheet-undo')).sheets.invalid,true);
            await run('sheet-redo');
            await run('yes');
            assert.equal((await run('sheet-export')).saved,true);
            const book = await openProjectPackage(join(folder,'Css.bmepub'),join(temp,'verify-css'));
            assert.equal(book.commonCss,list.presets[0].css);
            assert.equal(book.chapters[0].css,BUILTIN_CSS_PRESETS[0].css);
            assert.equal(inspectProject(book).filter(e=>e.code.startsWith('CSS_')).length,0);
            await run('back');
            await run('close');
            console.log('CSS · 사용자 프리셋과 초안 보존, 외부 참조 오류, 공통·장별 추가·교체·취소 및 복원까지 확인했습니다.');
        }
        {
            const run = async op => (await step('organize-tool-writer-' + op)).work.tools.writer;
            const { openProjectPackage } = await import('../backup/legacy2/electron/epubEditor/package.js');
            const { epubTextEntries } = await import('../backup/legacy2/electron/epubEditor/package.js');
            const out = join(folder,'Writer edition.epub');
            await run('home');
            await run('new');
            await run('type');
            await run('sheet-invalid');
            await run('yes');
            const denied = await run('press-inspect');
            assert.deepEqual([denied.press.errors,denied.press.ready],[1,false]);
            assert.ok((await run('press-jump')).press.position > 0);
            await run('dismiss');
            await run('undo');
            assert.equal((await run('press-dialog')).press.ready,true);
            const unsaved = await run('press-write');
            assert.ok(unsaved.press.published && unsaved.dirty && !unsaved.saved);
            assert.ok(existsSync(out));
            await run('back');
            await run('yes');
            for (const [action,sourceFile] of [['open','Draft'],['press-audio','Soundtrack'],['press-tts','Voice'],['press-picture','Cover']]) {
                const ready = await run(action);
                assert.equal(ready.open,true);
                const current = (await run('press-source')).press.source;
                assert.ok(current);
                await run('press-body');
                assert.equal((await run('press-dialog')).press.ready,true);
                const before = readFileSync(out);
                assert.equal((await run('press-write')).dialog,'OverwriteEpub');
                if (action === 'open') {
                    await run('dismiss');
                    assert.deepEqual(readFileSync(out),before);
                    await run('press-dialog');
                    await run('press-write');
                }
                assert.equal((await run('yes')).press.published,true);
                const path = join(temp,'inspect-' + sourceFile);
                const project = await openProjectPackage(join(folder,sourceFile + '.bmepub'),path);
                const zip = new Zip(out);
                const opf = zip.readAsText('EPUB/package.opf');
                const time = opf.match(/dcterms:modified">([^<]+)/)[1];
                const chapters = epubTextEntries(project,time);
                for (const item of chapters) {
                    if (item.name.endsWith('.css')) continue;
                    assert.equal(zip.readAsText(item.name),item.data,item.name);
                }
                const first = zip.readFile('EPUB/text/' + project.chapters[0].id + '.xhtml');
                assert.equal(createHash('sha256').update(first).digest('hex'),current);
                for (const a of project.assets) {
                    const file = a.id + '.' + a.extension;
                    assert.deepEqual(zip.readFile('EPUB/assets/' + file), readFileSync(join(path,file)));
                }
                const row = await library.getFileInfo(library.normalizeFilePath(out));
                assert.equal(row.title,project.metadata.title);
                await run('back');
            }
            await run('close');
            console.log('EPUB 3 · 오류 위치 이동과 차단, 미저장 원고 출력, 교체 취소, 장 XHTML·자료·발음·오디오·표지·글꼴과 서재 반영을 확인했습니다.');
        }
        {
            const run = async op => (await step('organize-tool-writer-' + op)).work.tools.writer;
            const records = () => {
                const linked = ['reading_states','reading_daily_activity'].map(t => db.prepare('SELECT * FROM ' + t + ' ORDER BY 1,2').all());
                const reader = join(temp, 'rust','Reader.sqlite');
                const local = [];
                if (existsSync(reader)) {
                    db.prepare('ATTACH DATABASE ? AS qa_reader').run(reader);
                    try {
                        for (const table of ['storage','activity','completed']) {
                            local.push(db.prepare('SELECT * FROM qa_reader.' + table + ' ORDER BY 1,2').all());
                        }
                    } finally { db.exec('DETACH DATABASE qa_reader'); }
                }
                return createHash('sha256').update(JSON.stringify([linked,local])).digest('hex');
            };
            await run('home');
            await run('new');
            await run('type');
            const before = records();
            const first = (await run('press-viewer')).press.viewer;
            assert.ok(first.ready && first.pages > 1 && !first.regular && !first.saved);
            assert.equal((await run('press-last')).press.viewer.page,first.pages-1);
            await run('add');
            await run('type');
            const second = (await run('press-viewer')).press.viewer;
            assert.ok(second.ready && second.pages > first.pages && second.generation > first.generation);
            assert.equal(second.page,0);
            const editor = await run('press-return');
            assert.ok(editor.dirty && !editor.saved && editor.press.viewer === null);
            assert.equal(editor.index,1);
            await run('sheet-invalid');
            await run('yes');
            const blocked = await run('press-viewer');
            assert.equal(blocked.press.errors,1);
            assert.equal(blocked.press.viewer,null);
            await run('dismiss');
            await run('back');
            await run('yes');
            await run('close');
            assert.equal(records(),before);
            console.log('원고 뷰어 · 두 번 연 최신 초안과 교정 창의 오류 차단, 원고 복귀, 공유 DB·로컬 주석과 진도 미기록을 확인했습니다.');
        }
        {
            const run = async op => (await step('organize-tool-writer-' + op)).work.tools.writer;
            await run('home');
            await run('new');
            const base = await run('long-body');
            assert.equal(base.zoom,100);
            const middle = await run('middle');
            const wheel = await run('zoom-in');
            assert.equal(wheel.zoom,120);
            assert.ok(wheel.sample[2] && wheel.sample[0] === middle.sample[0] && Math.abs(wheel.sample[1]-middle.sample[1]) < 1,
                JSON.stringify([middle.sample,wheel.sample]));
            const wide = await run('zoom-wide');
            assert.ok(wide.zoom === 200 && wide.sample[2] && wide.rev === base.rev && wide.head === base.head);
            const restored = await run('zoom-reset');
            assert.equal(restored.rev,base.rev);
            await run('add');
            await run('type');
            const first = await run('first');
            assert.equal(first.index,0);
            assert.equal(first.top,restored.top);
            assert.equal(first.sample[0],middle.sample[0]);
            assert.ok(Math.abs(first.sample[1]-middle.sample[1]) < 1);
            assert.deepEqual((await run('edge-end')).edge,[false,true]);
            const next = await run('edge-next');
            assert.ok(next.index === 1 && next.head === 0 && next.rev === first.rev);
            const prev = await run('edge-prev');
            assert.ok(prev.index === 0 && prev.head > 5000 && prev.rev === first.rev);
            const forward = (await step('organize-gesture-sheet-next')).work.tools.writer;
            assert.ok(forward.index === 1 && forward.head === 0 && forward.rev === first.rev);
            const back = (await step('organize-gesture-sheet-prev')).work.tools.writer;
            assert.ok(back.index === 0 && back.head > 5000 && back.rev === first.rev);
            assert.deepEqual((await run('edge-start')).edge,[true,false]);
            await run('back');
            await run('yes');
            await run('close');
            console.log('원고 스크롤 · 190문단 확대와 복원, 다음 장 첫 위치와 이전 장 끝 위치, 원고의 수정 번호 보존을 확인했습니다.');
        }
        {
            const run = async op => (await step('organize-tool-writer-' + op)).work.tools.writer;
            await run('home');
            await run('new');
            await run('long-body');
            await run('add');
            await run('type');
            const edit = await run('first');
            const on = await run('device-on');
            assert.ok(!on.device.error && on.device.tiles > 0 && on.device.height > 3000);
            assert.deepEqual(on.device.view,[768,1024]);
            assert.deepEqual(on.device.overflow,[0,0]);
            await run('device-presets');
            assert.deepEqual((await run('device-phone')).device.view,[375,667]);
            const size = await run('device-input');
            assert.deepEqual(size.device.view,[817,961]);
            assert.equal(size.device.preset,0);
            assert.deepEqual((await run('device-cancel')).device.view,[817,961]);
            assert.deepEqual((await run('device-rotate')).device.view,[961,817]);
            assert.ok((await run('device-dark')).device.dark);
            const full = await run('device-full');
            assert.ok(full.device.zoom === 100 && full.device.overflow[1] > 0);
            const scaled = await run('device-zoom');
            assert.equal(scaled.device.zoom,110);
            assert.equal(scaled.device.height,full.device.height);
            assert.equal(scaled.zoom,edit.zoom);
            assert.ok((await run('device-page')).device.top > 100);
            assert.deepEqual((await run('device-end')).device.edge,[false,true]);
            const next = await run('device-next');
            assert.ok(next.index === 1 && next.device.edge[0] && next.device.dark);
            const prev = await run('device-prev');
            assert.ok(prev.index === 0 && prev.device.edge[1]);
            assert.equal(prev.rev,edit.rev);
            assert.equal((await run('device-off')).device,null);
            const again = await run('device-on');
            assert.deepEqual(again.device.view,[961,817]);
            assert.ok(again.device.zoom === 110 && again.device.edge[1]);
            assert.deepEqual((await run('device-fit')).device.overflow,[0,0]);
            await run('device-off');
            await run('back');
            await run('yes');
            await run('close');
            console.log('기기 미리보기 · 휴대폰·직접 입력과 취소, 회전과 확대, 안팎 스크롤 경계, 모드 전환 뒤 위치 복원을 확인했습니다.');
        }
        {
            const run = async op => (await step('organize-tool-writer-' + op)).work.tools.writer;
            await run('home');
            await run('new');
            const primary = process.platform === 'darwin' ? 'key-cmd-k' : 'key-ctrl-k';
            assert.ok((await run('compose')).composing);
            const composing = await run(primary);
            assert.ok(composing.composing && composing.menu === 'None');
            await run('uncompose');
            const text = await run('type');
            assert.ok((await run('key-start')).toolbar[1]);
            assert.equal((await run(primary)).dialog,'Link');
            assert.equal((await run('key-ctrl-k')).menu,'Writer');
            await run('key-tab');
            assert.equal((await run('key-space')).linkForm[2], 0);
            assert.equal((await run('key-end')).linkForm[2], 1);
            assert.deepEqual((await run('key-enter')).linkForm.slice(0, 3), ['', 1, null]);
            await run('key-tab');
            assert.equal((await run('key-enter')).menu, 'None');
            await run('key-ctrl-z');
            await run('key-start');
            await run(primary);
            await run('link-url');
            assert.equal((await run('key-enter')).menu, 'None');
            await run('key-ctrl-z');
            assert.ok((await run('key-ctrl-f')).finding);
            const searchFocus = await run(primary);
            assert.ok(searchFocus.menu === 'None' && searchFocus.finding);
            await run('find-clear');
            assert.equal((await run('key-tab')).searchPanel[0], 3);
            assert.equal((await run('key-tab')).searchPanel[0], 4);
            assert.equal((await run('key-tab')).searchPanel[0], 7);
            assert.equal((await run('key-down')).menu, 'ToolChoice(Writer(SearchScope))');
            await run('key-end');
            assert.equal((await run('key-enter')).searchPanel[1], true);
            await run('key-tab');
            assert.equal((await run('key-space')).searchPanel[2], true);
            await run('key-tab');
            assert.equal((await run('key-space')).searchPanel[3], true);
            await run('key-escape');
            await run('key-start');
            const strike = await run('key-ctrl-shift-x');
            assert.ok(strike.strike && strike.chars === text.chars && strike.rev > text.rev);
            assert.equal((await run('key-ctrl-z')).strike,false);
            assert.equal((await run('key-ctrl-alt-2')).block,'heading');
            assert.equal((await run('key-ctrl-alt-0')).block,'paragraph');
            assert.equal((await run('key-start')).contextTools[0], 'Text');
            assert.equal((await run('key-alt-f10')).contextTools[3], 0);
            assert.equal((await run('key-right')).contextTools[3], 1);
            const endContext = (await run('key-end')).contextTools;
            assert.equal(endContext[3], endContext[2] - 1);
            assert.equal((await run('key-right')).contextTools[3], 0);
            assert.equal((await run('key-escape')).contextTools[1], false);
            assert.equal((await run('key-alt-f10')).toolbar[0],0);
            assert.equal((await run('key-right')).toolbar[0],1);
            const lastTool=await run('key-end');
            assert.ok(lastTool.toolbar[0] > 34);
            assert.ok(lastTool.rack[0]>0 && lastTool.rack[1]>=lastTool.rack[2]-6);
            const firstTool=await run('key-home');
            assert.equal(firstTool.toolbar[0],0);
            assert.ok(firstTool.rack[1]<=6);
            assert.equal((await run('key-alt-0')).dialog,'Shortcuts');
            assert.equal((await run('key-end')).help, 0);
            await run('key-tab');
            assert.ok((await run('key-end')).help < -500);
            assert.equal((await run('key-home')).help, 0);
            assert.equal((await run('key-escape')).toolbar[0],0);
            assert.ok((await run('key-escape')).toolbar[1]);
            await run('key-start');
            await run('key-alt-0');
            await run('help-strike');
            await run('key-tab');
            assert.equal((await run('key-enter')).strike, true);
            assert.equal((await run('key-ctrl-z')).strike, false);
            assert.equal((await run('key-ctrl-alt-v')).dialog,'Export(false)');
            await run('key-escape');
            assert.ok((await run('key-ctrl-alt-u')).press.source);
            const sourceFocus = await run(primary);
            assert.ok(sourceFocus.press.source && sourceFocus.menu === 'None');
            assert.ok((await run('key-ctrl-alt-w')).device.tiles);
            assert.equal((await run('key-ctrl-alt-w')).device,null);
            assert.equal((await run('key-ctrl-alt-t')).dialog,'Table(false)');
            const table = await run('yes');
            assert.deepEqual(table.cells.slice(0,2),[3,3]);
            assert.deepEqual((await run('key-ctrl-alt-down')).cells.slice(0,2),[4,3]);
            assert.deepEqual((await run('key-ctrl-alt-right')).cells.slice(0,2),[4,4]);
            assert.deepEqual((await run('key-ctrl-alt-delete')).cells.slice(0,2),[4,3]);
            assert.deepEqual((await run('key-ctrl-alt-backspace')).cells.slice(0,2),[3,3]);
            const range = await run('key-ctrl-alt-r');
            assert.equal(range.dialog, 'Table(true)');
            assert.deepEqual(range.tableRange, ['1', '1', '1', '2']);
            await run('key-tab');
            await run('key-tab');
            assert.deepEqual((await run('key-up')).tableRange, ['1', '1', '2', '2']);
            const selectedCells = await run('key-enter');
            assert.equal(selectedCells.rev, range.rev);
            assert.equal(selectedCells.contextTools[0], 'Table');
            assert.equal((await run('key-ctrl-alt-m')).cells[2], 6);
            assert.equal((await run('key-ctrl-alt-p')).cells[2], 9);
            assert.equal((await run('key-ctrl-alt-shift-delete')).cells,null);
            assert.equal((await run('key-ctrl-alt-shift-r')).dialog,'Pronunciation');
            await run('key-escape');
            await run('back');
            await run('yes');
            await run('close');
            console.log('제작 단축키 · 서식·되돌리기, 도구 모음과 초점 복귀, 검사·소스·기기 전환과 표 행열 조작을 확인했습니다.');
        }
        {
            const run = async op => (await step('organize-tool-writer-' + op)).work.tools.writer;
            const voice = async op => (await run('press-voice-' + op)).press.viewer;
            // The silent sink finishes after 750 ms. A fast GPUI surface
            // can render 30 checks before that timer has elapsed.
            const untilVoice = async (state, waiting) => {
                const deadline = performance.now() + 5000;
                while (waiting(state) && performance.now() < deadline) {
                    await new Promise(resolve => setTimeout(resolve, 30));
                    state = await voice('check');
                }
                return state;
            };
            await run('home');
            await run('new');
            await run('type');
            for (let i=0; i<4; ++i) {
                await run('add');
                await run('type');
            }
            const opened = (await run('press-viewer')).press.viewer;
            assert.ok(opened.ready && opened.pages >= 6 && !opened.saved);
            const layout = state => [state.page,state.pages,state.voice.height,state.voice.layout];
            const original = layout(opened);
            for (const op of ['open','voices','local','styles','advanced']) {
                const state = await voice(op);
                assert.deepEqual(layout(state), original);
                assert.ok(state.voice.open && !state.voice.motion);
                if (op === 'advanced') {
                    assert.equal(state.voice.engine, 'supertonic');
                    assert.equal(state.voice.choice, 'F1');
                    assert.ok(state.voice.panel && state.voice.advanced[1]);
                    assert.equal(state.voice.steps, 9);
                }
            }
            await voice('demo');
            const close = await voice('escape');
            assert.ok(close.voice.open && !close.voice.panel && !close.voice.state[0]);
            assert.ok((await voice('rate')).voice.panel);
            assert.equal((await voice('faster')).voice.rate, 1.05);
            await voice('escape');
            const moved = await voice('next');
            assert.ok(moved.page > opened.page && !moved.voice.state[0]);
            // The generated cover has no readable text. Seeking stays on
            // the first readable page when there is no preceding text.
            assert.equal((await voice('previous')).page, moved.page);
            assert.ok((await voice('next')).page > moved.page);
            assert.equal((await voice('previous')).page, moved.page);
            await voice('first');
            assert.ok((await voice('auto')).voice.auto);
            const play = await voice('space');
            assert.ok(play.voice.state[0] && !play.voice.state[1]);
            assert.equal(play.page, moved.page);
            assert.ok((await voice('space')).voice.state[1]);
            assert.ok((await voice('held')).voice.state[1]);
            await voice('space');
            const advanced = await untilVoice(play, state => state.page === play.page);
            assert.ok(advanced.page > play.voice.to);
            assert.ok(!(await voice('stop')).voice.state[0]);
            const cancelled = await voice('cancel');
            assert.ok(!cancelled.voice.state[0] && cancelled.page === 0);
            const closed = await voice('escape');
            assert.ok(!closed.voice.open && !closed.voice.panel && !closed.saved);
            assert.deepEqual(layout(closed), original);
            await voice('spread');
            await voice('open');
            const pair = await voice('space');
            assert.equal(pair.voice.to,pair.voice.from+1);
            const nextPair = await untilVoice(pair, state => state.page === pair.page);
            assert.equal(nextPair.page,pair.voice.to+1);
            await voice('stop');
            let selection = await voice('sentence');
            assert.ok(selection.voice.state[0]);
            selection = await untilVoice(selection, state => state.voice.state[0]);
            assert.ok(!selection.voice.state[0] && selection.page===nextPair.page);
            await run('press-return');
        }
        {
            const run = async op => (await step('organize-tool-writer-' + op)).work.tools.writer;
            const auth = async op => (await run('press-auth-' + op)).press.auth;
            const cfg = () => JSON.parse(readFileSync(join(source, 'config.json'), 'utf8'));
            const old = cfg().api_keys || {};
            await run('home');
            assert.deepEqual((await auth('open')).present, [false,false]);
            assert.ok((await auth('download')).confirm);
            assert.ok(!(await auth('back')).confirm);
            assert.ok((await auth('progress')).busy);
            assert.ok((await auth('error')).corrupt);
            assert.ok((await auth('complete')).valid);
            assert.deepEqual((await auth('key')).edited,[true,false]);
            await auth('invalid');
            const conflict = await auth('save');
            assert.ok(conflict.notice && conflict.edited.every(Boolean));
            assert.deepEqual(cfg().api_keys || {},old);
            await auth('undo');
            assert.deepEqual((await auth('save')).present,[true,false]);
            assert.deepEqual(cfg().api_keys,{...old,tts_openai_key:'fixture-only'});
            await auth('close');
            assert.deepEqual((await auth('open')).present,[true,false]);
            await auth('delete');
            assert.deepEqual((await auth('save')).present,[false,false]);
            assert.deepEqual(cfg().api_keys,{...old,tts_openai_key:''});
            await auth('close');
        }
        {
            const run = async op => (await step('organize-tool-writer-' + op)).work.tools.writer;
            const page = async op => (await run('press-page-' + op)).press.viewer;
            const { default: Zip } = await import('../backup/legacy2/node_modules/adm-zip/adm-zip.js');
            const epub = new Zip();
            epub.addFile('META-INF/container.xml', Buffer.from('<container><rootfile full-path="O/book.opf"/></container>'));
            epub.addFile('O/book.opf', Buffer.from('<package><manifest><item id="a" href="a.xhtml" media-type="application/xhtml+xml"/>' +
                '<item id="b" href="b.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="a"/><itemref idref="b"/></spine></package>'));
            epub.addFile('O/art.svg', Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180">' +
                '<rect width="320" height="180" fill="#c9e7ed"/><circle cx="247" cy="55" r="25" fill="#ffe59a"/>' +
                '<path d="M0 140L100 43L250 180H0Z" fill="#84adb2"/><path d="M0 178L199 77L320 137V180H0Z" fill="#425974"/></svg>'));
            epub.addFile('O/a.xhtml', Buffer.from('<body><h2>산책길</h2><p>여기서 <a href="b.xhtml#note">각주로 이동</a></p>' +
                '<img src="art.svg" alt="산 너머 보이는 해" style="width:240px"/><p><a href="https://example.org/guide">자료 보기</a></p></body>'));
            epub.addFile('O/b.xhtml', Buffer.from('<body><h3 id="note">보충 설명</h3><p>그림 속 풍경에 관한 짧은 각주입니다.</p></body>'));
            epub.writeZip(join(folder, 'Actions.epub'));
            await run('home');
            await run('new');
            assert.ok((await run('press-sample')).press.viewer.ready);
            const first = await page('single');
            assert.equal(first.pages, 2);
            const link = await page('link');
            assert.ok(link.page === 1 && link.interaction.back && !link.interaction.turning);
            await page('font');
            const restored = await page('backspace');
            assert.ok(restored.page === 0 && !restored.interaction.back);
            await page('link');
            assert.equal((await page('alt-left')).page, 0);
            const picture = await page('picture');
            assert.ok(picture.interaction.alt && picture.interaction.photo === 1 && picture.page === 0);
            assert.equal((await page('zoom')).interaction.photo, 1.25);
            assert.equal((await page('right')).page, 0);
            assert.equal((await page('escape')).interaction.photo, null);
            const site = await page('site');
            assert.ok(site.interaction.site && site.page === 0 && !site.interaction.turning);
            assert.equal((await page('escape')).interaction.site, false);
            await run('press-return');
        }
        {
            const run = async op => (await step('organize-tool-writer-' + op)).work.tools.writer;
            const page = async op => (await run('press-page-' + op)).press.viewer.sound;
            const { default: Zip } = await import('../backup/legacy2/node_modules/adm-zip/adm-zip.js');
            const epub = new Zip();
            epub.addFile('META-INF/container.xml', Buffer.from('<container><rootfile full-path="book.opf"/></container>'));
            epub.addFile('book.opf', Buffer.from('<package><manifest><item id="a" href="a.xhtml" media-type="application/xhtml+xml"/>' +
                '</manifest><spine><itemref idref="a"/></spine></package>'));
            epub.addFile('bad.mp3', Buffer.alloc(32));
            epub.addFile('bell.mp3', readFileSync(join(root, 'backup/legacy2/src/sounds/meow-1.mp3')));
            epub.addFile('a.xhtml', Buffer.from('<body><h2>산길의 새벽</h2><p>숲에서 들려온 소리</p>' +
                '<audio loop="loop" controls="controls" title="첫 번째 소리" src="bad.mp3"><source src="bell.mp3"/></audio>' +
                '<p><audio src="bell.mp3" loop="loop" controls="controls" title="두 번째 소리"></audio></p>' +
                '<p style="break-before:page"><audio hidden="hidden" loop="loop" data-bookmanager-audio-range="field" src="bell.mp3"/>' +
                '<span data-bookmanager-audio-range="field">소리가 이어지는 첫 문단입니다.</span></p>' +
                '<p style="break-before:page"><span data-bookmanager-audio-range="field">다음 쪽에도 이어집니다.</span></p>' +
                '<p style="break-before:page">조용한 쪽입니다.</p><input type="checkbox" id="more"/>' +
                '<label for="more"><p style="visibility:hidden" data-story-sound="bird">아침 새소리</p></label>' +
                '<audio id="bird" loop="loop" src="bell.mp3"></audio></body>'));
            epub.writeZip(join(folder, 'Actions.epub'));
            await run('home');
            await run('new');
            assert.ok((await run('press-sample')).press.viewer.ready);
            const first = await page('single');
            assert.ok(first.enabled && first.playing && first.count === 2 && first.source === 1);
            assert.ok((await page('cue-open')).menu);
            assert.ok((await page('cue-list')).choices);
            assert.ok((await page('cue-mute')).opts.muted);
            const volume = await page('cue-volume');
            assert.ok(!volume.opts.muted && Math.round(volume.opts.volume * 100) === 35);
            assert.ok(!(await page('escape')).menu);
            assert.ok((await page('cue')).manual);
            const stopped = await page('cue-next');
            assert.ok(stopped.count === 1 && stopped.manual && !stopped.playing);
            const resumed = await page('cue-play');
            assert.ok(resumed.playing);
            const continued = await page('cue-next');
            assert.ok(continued.playing && continued.request === resumed.request);
            const quiet = await page('cue-next');
            assert.ok(!quiet.playing && quiet.count === 0);
            assert.ok((await page('reveal')).playing);
            const hidden = await page('collapse');
            assert.ok(!hidden.playing && hidden.count === 0);
            assert.ok(!(await page('cue-auto')).opts.autoplay);
            assert.ok(!(await page('cue-first')).playing);
            assert.ok((await page('cue')).playing);
            await run('press-return');
        }
        {
            const data = Buffer.alloc(44 + 60 * 16000);
            data.write('RIFF');
            data.writeUInt32LE(data.length - 8, 4);
            data.write('WAVEfmt ', 8);
            data.writeUInt32LE(16, 16);
            data.writeUInt16LE(1, 20);
            data.writeUInt16LE(1, 22);
            data.writeUInt32LE(8000, 24);
            data.writeUInt32LE(16000, 28);
            data.writeUInt16LE(2, 32);
            data.writeUInt16LE(16, 34);
            data.write('data', 36);
            data.writeUInt32LE(data.length - 44, 40);
            writeFileSync(song, data);
            const { size, mtimeMs } = statSync(song);
            await library.upsertFileInfo({ path: song, size, mtime: mtimeMs, title: '테스트 오디오' });
            const record = positionSeconds => library.upsertReadingState(song, {
                format: 'audio', durationSeconds: 60, positionSeconds, status: 'reading',
                locator: { kind: 'audio-time', positionSeconds },
            });
            const before = await record(9.25);
            const opened = await step('sample-wav', 'audio');
            assert.equal(opened.position, 9.25);
            assert.equal(opened.duration, 60);
            assert.equal((await step('audio-ms-20250', 'audio-seek')).position, 20.25);
            const [moved] = await library.listReadingStatesByPaths([song]);
            assert.equal(moved.itemId, before.itemId);
            assert.equal(moved.revision, before.revision + 1);
            assert.equal(moved.positionSeconds, 20.25);
            assert.equal(moved.locator.positionSeconds, 20.25);
            assert.equal(moved.locator.kind, 'audio-time');
            assert.equal((await step('audio-key-b', 'audio-seek')).marks, 1);
            await step('audio-close');
            await record(37.5);
            const after = await step('sample-wav', 'audio');
            assert.equal(after.position, 37.5);
            assert.equal(after.marks, 1);
            await step('audio-close');
            await checkProgress(song, await step('home'));
            console.log('오디오북 · 같은 DB에서 두 앱의 초 단위 복귀, 대시보드 재생 시간과 진행률, Rust 북마크 보존을 확인했습니다.');
        }
        {
            const probe = createServer();
            probe.listen(0,'127.0.0.1');
            await once(probe,'listening');
            const port = probe.address().port;
            const opds = createServer();
            opds.listen(0,'127.0.0.1');
            await once(opds,'listening');
            const opdsPort = opds.address().port;
            const browser = createServer();
            browser.listen(0,'127.0.0.1');
            await once(browser,'listening');
            const webPort = browser.address().port;
            await new Promise(resolve => browser.close(resolve));
            await new Promise(resolve => opds.close(resolve));
            await new Promise(resolve => probe.close(resolve));
            const path = join(source,'config.json');
            const config = () => JSON.parse(readFileSync(path,'utf8'));
            writeFileSync(path,JSON.stringify({ ...config(), sharing_server_address:'127.0.0.1', sharing_https_enabled:false,
                opds_port:opdsPort, web_port:webPort, webdav_port:port, webdav_username:'qa',webdav_password:'temporary' }));
            const run = async op => (await step('organize-work-' + op)).work.sharing;
            const initial = await run('sharing');
            assert.ok(initial.ready && initial.masked && !initial.waiting && !initial.error);
            const key = name => run('service-key-' + name);
            assert.equal((await run('service-help')).control, 'network-help');
            assert.ok((await key('enter')).help);
            assert.ok(!(await key('enter')).help);
            assert.equal((await run('service-address')).control, 'network-list');
            assert.equal((await key('down')).direct.picker, 0);
            assert.equal((await key('escape')).direct.picker, null);
            assert.equal((await key('tab')).control, 'https');
            assert.equal((await run('service-mask')).control, 'show-password');
            assert.ok(!(await key('space')).masked);
            assert.equal((await key('shift-tab')).focus, 4);
            assert.equal((await key('tab')).control, 'show-password');
            assert.ok((await key('space')).masked);
            await run('service-credentials');
            assert.equal(config().webdav_username,'qa-reader');
            assert.equal(config().webdav_password,'fixture only');
            const started = await run('service-run');
            assert.ok(started.started === 1 && started.masked && !started.error);
            await run('service-help');
            assert.equal((await key('shift-tab')).control, 'toggle-service');
            assert.equal((await key('shift-tab')).control, 'copy-link');
            assert.equal((await key('shift-tab')).focus, 9);
            const url = 'http://127.0.0.1:' + port + '/';
            const check = async (status,headers={}) => {
                const res = await fetch(url,{ method:'PROPFIND',headers:{ Connection:'close',Depth:'1',...headers },signal:AbortSignal.timeout(4500) });
                assert.equal(res.status,status);
                return res.text();
            };
            await check(401);
            assert.ok((await check(207,{Authorization:'Basic ' + Buffer.from('qa-reader:fixture only').toString('base64')})).includes('multistatus'));
            const shared = join(folder,'Interop');
            mkdirSync(shared);
            const loose = join(folder,'Incoming');
            mkdirSync(loose);
            const draft = join(loose,'fresh.txt');
            writeFileSync(draft,'incoming');
            await library.upsertFileInfo({path:draft,title:'Incoming title',size:8,mtime:statSync(draft).mtimeMs,writer:'Writer'});
            const sample = join(shared,'reader.txt');
            writeFileSync(sample,'same book');
            await library.upsertFileInfo({path:sample,title:'Reader',size:9,mtime:statSync(sample).mtimeMs,
                writer:'Author',genre:'SF',tags:'Science|Space',publish_date:'2018-01-01'});
            assert.equal((await run('service-opds')).started,2);
            assert.equal((await run('shelf')).started,2);
            assert.equal((await run('sharing')).started,2);
            await library.replaceLibraryFolders(folder,[
                {folder_path:folder,parent_path:'',name:'Library'},
                {folder_path:shared,parent_path:folder,name:'Interop'},
            ]);
            const { buildOpdsApp } = await import('../backup/legacy2/electron/servers/opdsServer.js');
            const previous = buildOpdsApp(config(),() => {},{dbPath:join(source,'library.db')}).listen(0,'127.0.0.1');
            try {
                await once(previous,'listening');
                const read = async (port,route,body) => {
                    const res = await fetch('http://127.0.0.1:' + port + route,{
                        method:body ? 'POST' : 'GET', body:body ? JSON.stringify(body) : undefined,
                        headers:{'Content-Type':'application/json',Connection:'close'},signal:AbortSignal.timeout(6000),
                    });
                    assert.equal(res.status,200);
                    return body ? res.json() : res.text();
                };
                const fields = xml => [...xml.matchAll(/<(title|id|name|summary)>([^<]*)<\//g)].map(m => m[0]).sort();
                const dir = '?dir=' + encodeURIComponent(shared);
                const old = previous.address().port;
                for (const route of ['/opds','/opds' + dir,'/opds?dir=' + encodeURIComponent(loose)]) {
                    const before = fields(await read(old,route));
                    const after = fields(await read(opdsPort,route));
                    assert.deepEqual(after,before);
                }
                const tag = {filter:{genres:['sf'],tags:['space'],match:'all'}};
                const result = await read(opdsPort,'/opds/tags' + dir,tag);
                const prior = await read(old,'/opds/tags' + dir,tag);
                for (const key of ['genres','tags','authors','years']) assert.deepEqual(result[key],prior[key]);
                assert.deepEqual(fields(result.feed),fields(prior.feed));
                assert.match(result.feed,/Reader/);
                assert.equal(await read(opdsPort,'/download?file=' + encodeURIComponent(sample)),'same book');
            } finally {
                previous.closeAllConnections?.();
                await new Promise(resolve => previous.close(resolve));
            }
            const { checkWebLibrary } = await import('../scripts/check-web-library.mjs');
            assert.equal((await run('service-web')).started,3);
            const restored = await step('tray-cycle');
            assert.equal(restored.work.sharing.started,3);
            const active = [['OPDS',`http://127.0.0.1:${opdsPort}/opds`],['Web',`http://127.0.0.1:${webPort}/`],['WebDAV',url]];
            const elsewhere = (await step('organize-work-org')).work;
            assert.equal(elsewhere.tab,'organizer');
            assert.deepEqual(elsewhere.sharing.running,active);
            assert.deepEqual((await run('sharing')).running,active);
            const cleared = await run('service-reset');
            assert.deepEqual(cleared.running,active);
            assert.deepEqual([cleared.events,cleared.queuedEvents],[0,0]);
            await check(401);
            await checkWebLibrary({webPort,source,folder,root,library,archived,config:config()});
            assert.deepEqual((await run('service-web-off')).running,[active[0],active[2]]);
            assert.deepEqual((await run('service-opds-off')).running,[active[2]]);
            console.log('OPDS · 동일 서재에서 기존 서버와 루트·폴더·필터 결과 및 수록 정보를 비교했습니다.');
            const stopped = await run('service-stop');
            assert.ok(stopped.started === 0 && stopped.events >= 4);
            assert.equal(stopped.queuedEvents,0);
            assert.deepEqual(stopped.running,[]);
            const emptyLog = await run('service-reset');
            assert.deepEqual([emptyLog.events,emptyLog.queuedEvents],[0,0]);
            const { checkReadive } = await import('../scripts/check-readive.mjs');
            await checkReadive({ source,port,config,run,folder,library,root });
            console.log('공유 서버 · 설정 저장과 자격 증명, 탭 이동 중 WebDAV 유지 및 종료를 확인했습니다.');
        }
        {
            const { checkPreferences } = await import('../scripts/check-preferences.mjs');
            const run = async op => (await step('organize-work-prefs-'+op)).work.prefs;
            await checkPreferences({run,config,source});
        }
        {
            const { checkLanguage } = await import('../scripts/check-language.mjs');
            const run = async op => (await step('organize-work-prefs-'+op)).work.prefs;
            await checkLanguage({run,config,source});
        }
        {
            const { checkProcessing } = await import('../scripts/check-processing.mjs');
            await checkProcessing({source,folder,config,step,root});
        }
        {
            const { checkViewers } = await import('../scripts/check-viewers.mjs');
            const run = async op => (await step('organize-work-prefs-'+op)).work.prefs;
            await checkViewers({run,source,folder,config,db,library});
        }
        {
            const { checkAssociations } = await import('../scripts/check-associations.mjs');
            const run = async op => (await step('organize-work-prefs-'+op)).work.prefs;
            await checkAssociations({run,source,config});
        }
        {
            const { checkProviderPreferences } = await import('../scripts/check-provider-preferences.mjs');
            const run = async op => (await step('organize-work-prefs-'+op)).work.prefs;
            await checkProviderPreferences({ run, source, config });
            const { checkSpeechPreferences } = await import('../scripts/check-speech-preferences.mjs');
            await checkSpeechPreferences({ run, source, config });
        }
        {
            const { checkStartup } = await import('../scripts/check-startup.mjs');
            const run = async op => (await step('organize-work-prefs-'+op)).work.prefs;
            await checkStartup({run,executable});
        }
        {
            const { checkFirstLibrary } = await import('../scripts/check-first-library.mjs');
            await checkFirstLibrary({step,source,folder,db,library});
            const { checkFolderRefresh } = await import('../scripts/check-folder-refresh.mjs');
            await checkFolderRefresh({step,folder,db,library});
            const { checkLibraryPreferences } = await import('../scripts/check-library-preferences.mjs');
            const run = async op => (await step('organize-work-prefs-'+op)).work.prefs;
            await checkLibraryPreferences({run,source,folder,config,db,library});
        }
        const probe = createServer();
        probe.listen(0, '127.0.0.1');
        await once(probe, 'listening');
        const port = probe.address().port;
        await new Promise(resolve => probe.close(resolve));
        writeFileSync(join(source, 'config.json'), JSON.stringify({ ...config(), sharing_server_address: '127.0.0.1',
            webdav_port: port, sharing_https_enabled: false, webdav_username: 'qa', webdav_password: 'local' }));
        // A preview can leave a draft open behind the sharing tab. A quit
        // attempt must keep serving until the user has reviewed that draft.
        const previous = (await step('organize-work-sharing')).work.tools.writer;
        if (!previous.open) {
            await step('organize-tool-writer-home');
            await step('organize-tool-writer-new');
            await step('organize-work-sharing');
        }
        assert.equal((await step('organize-work-service-run')).work.sharing.started, 1);
        const pending = (await step('linked-close')).work;
        assert.equal(pending.tools.writer.dialog, 'Leave');
        assert.ok(pending.tools.writer.open && pending.tools.writer.dirty);
        assert.equal(pending.sharing.started, 1);
        const retained = (await step('organize-key-escape')).work;
        assert.ok(retained.tools.writer.open && retained.tools.writer.dirty);
        assert.equal(retained.sharing.started, 1);
        assert.equal((await step('organize-tool-writer-back')).work.tools.writer.dialog, 'Leave');
        assert.equal((await step('organize-tool-writer-yes')).work.tools.writer.open, false);
        const response = await fetch('http://127.0.0.1:' + port + '/', { method: 'PROPFIND', signal: AbortSignal.timeout(3500) });
        assert.equal(response.status, 401);
        await response.text();
        const done = once(child, 'exit');
        const deadline = setTimeout(() => child.kill(), 25000);
        try {
            child.stdin.end('linked-final\n');
            assert.equal((await done)[0], 0);
        } finally {
            clearTimeout(deadline);
        }
        probe.listen(port, '127.0.0.1');
        await once(probe, 'listening');
        await new Promise(resolve => probe.close(resolve));
        console.log('종료 · 두 편집기에서 종료 취소와 편집 유지, WebDAV 포트 반환을 확인했습니다.');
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
