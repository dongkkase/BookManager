import assert from 'node:assert/strict';
import test from 'node:test';
import { readMaterials, verified } from '../scripts/demo/materials.mjs';
import { filterAnnotations, readAnnotationCatalog, summarizeAnnotations } from '../src/annotationCatalog.js';
import { summarizeFolderContents } from '../src/folderSelectionState.js';
import { createLibrary, ALL } from './library.js';
import { createLibraryApi } from './libraryApi.js';
import { createEvents, memoryStorage } from './session.js';
import { createWorkshop } from './workshop.js';
import { createEdits } from './edits.js';
import { createBatchTools, NAME_INBOX } from './batchTools.js';
import { createReader } from './reader.js';
import { createAuthoring } from './authoring.js';
import { demoServices } from './services.js';
import { comicPages, epubBook, pdfBook, silentTrack, CLIP_DURATION } from './bookContent.js';
import { defaultSettings } from '../electron/epubOptimizer/model.js';

const { seed, totals, manifest } = readMaterials();
const pause = async () => {};
const fake = () => createLibrary({
    seed, platform: 'darwin', events: createEvents(), storage: memoryStorage(),
    art: {
        samples: seed.coverTiles.map((_, index) => 'blob:example-' + index),
        sizes: seed.coverTiles.map(() => 100), cover: file => file.cover || 'image-' + file.id,
    },
});

test('원본의 모든 필드와 화면 선택, 손상된 입력 거부', () => {
    assert.equal(manifest.books, 128640);
    assert.equal(manifest.fields.length, 16);
    assert.equal(Object.keys(seed.screenChoices).length, 143);
    assert.equal(seed.screenChoices.layout, 'B');
    assert.equal(seed.screenChoices.home, 'A');
    assert.deepEqual(totals, { reading: 37, finished: 4438, want: 164 });
    assert.throws(() => verified(new Uint8Array([1]), manifest.catalogSha256, 'changed'), /검증 실패/);
});

test('중단한 작업은 저장 전에 멈추고 구독을 해제할 수 있다', async () => {
    const events = createEvents();
    const { createJobs } = await import('./jobs.js');
    let release;
    const jobs = createJobs(events, () => new Promise(resolve => { release = resolve; }));
    const frames = [];
    const off = events.subscribe('onTaskProgress', frame => frames.push(frame));
    const pending = jobs.run('metadata', 'save', ['a']);
    assert.equal(jobs.stop('organizer').success, false);
    await assert.rejects(jobs.run('organizer', 'execute', ['b']));
    assert.equal(jobs.stop('metadata').success, true);
    release();
    assert.equal(await pending, false);
    assert.equal(jobs.active, undefined);
    off();
    events.emit('onTaskProgress', {});
    assert.equal(frames.length, 1);
});

test('가상 서재에서 메뉴 진입, 직접 선택, 결과 전달과 편집을 구분한다', async t => {
    const store = await fake();
    const user = createLibraryApi(store);
    const work = createWorkshop(store, pause);
    const api = work.operations;
    const edits = createEdits(store, work, pause);
    const batch = createBatchTools(store, work, pause);
    const selected = [0, 1, 4].map(i => store.byId(i).path);
    const title = '별의 항해자';
    const song = store.byId(27);
    const host = { notify() {} };

    await t.test('주석 페이지가 최종 시안의 표시 방식과 색상, 날짜를 함께 보존한다', () => {
        const books = Object.keys(seed.annotations).map(id => store.byId(Number(id)));
        const { entries, errors } = readAnnotationCatalog(books, store.storage);
        assert.deepEqual(errors, []);
        assert.equal(entries.length, 6);
        const summary = summarizeAnnotations(entries, new Date(2026, 11, 17));
        assert.deepEqual(summary.styles.map(item => item.count), [3, 2, 1]);
        assert.deepEqual(summary.months.map(month => month.count), [0, 0, 0, 1, 0, 0, 0, 0, 1, 1, 1, 2]);
        const [green] = filterAnnotations(entries, { style: 'underline', color: 'green' });
        assert.equal(green.text, seed.annotations[3][0].text);
        assert.equal(green.pageIndex, 78);
        assert.equal(filterAnnotations(entries, { style: 'strikethrough', color: 'pink' }).length, 1);
    });

    await t.test('같은 표지와 날짜를 쓰는 주간 기록, 월간 기록과 완독 전체 목록', () => {
        const current = store.list({ operation: 'dashboard', month: '2026-12' });
        const past = store.list({ operation: 'dashboard', month: '2026-11' });
        assert.deepEqual(current.recentDays, past.recentDays);
        assert.equal(current.recentDays.length, 14);
        assert.deepEqual(current.totals, { readingDays: 13, seconds: 813 * 60, completedBooks: 6 });
        const day = current.days[16];
        assert.equal(day.bookCount, 2);
        assert.equal(day.syncedSeconds, 14 * 60);
        assert.equal(day.books.reduce((total, book) => total + book.seconds, day.syncedSeconds), day.seconds);
        const completed = store.list({ operation: 'list', id: 'completed' }).files;
        assert.equal(completed.length, totals.finished);
        assert.equal(current.completedFiles.length, 12);
        assert.ok(current.completedFiles.every((book, index) => book.cover && book.path === completed[index].path));
    });

    await t.test('초기 서재와 중첩된 폴더, 대표 표지', () => {
        const data = store.list({ operation: 'overview' });
        assert.equal(store.scan(ALL).length, manifest.books);
        assert.equal(store.byId(128639).id, 128639);
        assert.deepEqual([data.recentAddedCount, data.wishlistCount, data.collections.length], [186, 164, 4]);
        assert.deepEqual([data.collections[0].name, data.collections[0].count, data.collections[0].folderCount], ['밤에 읽는 소설', 7, 1]);
        assert.equal(store.config.libraries.length, 4);
        assert.equal(new Set(store.config.library_entries.map(row => row.group)).size, 2);
        assert.equal(store.scan(store.folders.get('미분류')).length, 0);
        const rows = store.scan('/서재/소설');
        const totals = summarizeFolderContents(rows);
        const expanded = store.scan('/서재/소설', true);
        const mixed = user.scanFolder('/서재/소설', { includeSubfolders: true, includeDirectories: true });
        assert.deepEqual(summarizeFolderContents(mixed), totals);
        assert.equal(totals.fileCount, expanded.length);
        assert.equal(totals.totalBytes, expanded.reduce((bytes, file) => bytes + file.size, 0));
        const folder = rows.find(item => item.file_count > 3);
        assert.equal(folder.folder_covers.length, 2);
        assert.equal(song.cover, store.byId(3).cover);
        assert.equal(user.listRecentReading(1)[0].title, title);
        assert.equal(store.byId(0).readingState.scrollPercent, 64);
        assert.equal(store.byId(seed.suggestions[0]).title, '시간 수집가');
    });

    await t.test('본문 색인과 파일 정보 검색은 범위 및 삭제·취소·완료를 구분한다', async () => {
        const library = createLibraryApi(store, pause);
        const roots = store.config.libraries;
        const first = store.byId(0);
        assert.equal(library.searchLibraryFiles('별의 항해자', roots)[0].path, first.path);
        assert.equal(library.searchLibraryFiles('별의 항해자', ['/서재/만화']).length, 0);
        assert.equal(library.getContentIndexStatus().totalCount, 94216);
        assert.equal(library.searchLibraryContent('흰 돛', roots)[0].path, first.path);
        library.clearContentIndex();
        assert.equal(library.searchLibraryContent('흰 돛', roots).length, 0);
        assert.equal(library.searchLibraryFiles('별의 항해자', roots)[0].path, first.path);
        const task = library.startContentIndex(roots);
        assert.equal(library.getContentIndexStatus().running, true);
        library.stopContentIndex();
        assert.equal((await task).totalCount, 0);
        assert.equal((await library.startContentIndex(roots)).readyCount, 88021);
        assert.equal(library.searchLibraryContent('흰 돛', roots)[0].path, first.path);
        const candidates = library.checkFileDuplicates([first, store.byId(8)]);
        assert.equal(candidates.files[0].max_ratio, 80);
        assert.deepEqual(library.checkMissingVolumes(roots).missing.map(item => item.missing), [['3', '6'], ['2'], ['4', '5']]);
        assert.equal(library.checkMissingVolumes(['/서재/소설']).missing.length, 0);
    });

    await t.test('작업 드롭의 형식과 예시 40개, 32개 그룹, 156개 권·화', async () => {
        assert.equal((await api.analyzeOrganizer(selected)).items.length, 1);
        assert.equal((await api.analyzeRenamer(selected)).items[0].filepath, selected[2]);
        assert.equal((await api.analyzeMetadata(selected)).items.length, 3);
        const { items } = await api.analyzeOrganizer(work.examples.organizer);
        assert.equal(items.length, 40);
        assert.equal(new Set(items.map(item => item.series_title)).size, 32);
        assert.equal(work.examples.renamer.length, 40);
        assert.equal(work.examples['cover-editor'].length, 12);
        const { createdFiles, stats } = await api.executeOrganizer(items, { target_format: 'cbz' });
        assert.equal(stats.error.length, 0);
        assert.equal(createdFiles.length, 156);
        const item = (await api.analyzeRenamer(createdFiles.slice(0, 1))).items[0];
        item.entries.reverse().forEach((entry, index) => { entry.newName = index + '.jpg'; });
        item.entries.at(-1).deleteChecked = true;
        const result = await api.executeRenamer([item]);
        const after = (await api.analyzeRenamer(result.outputFiles)).items[0];
        assert.equal(after.entries[0].oldName, '0.jpg');
        assert.equal(after.entries.length, item.entries.length - 1);
        const book = (await api.analyzeMetadata(result.outputFiles)).items[0];
        book.metadata.Title = '테스트 도서';
        assert.deepEqual((await api.saveMetadata([book])).stats.successPaths, result.outputFiles);
        const next = (await api.analyzeMetadata(result.outputFiles)).items[0];
        assert.equal(next.originalMetadata.Title, '테스트 도서');
        assert.ok(next.originalMetadata.ComicZipModifiedDate);
        assert.equal(store.catalog().length, 128640);
    });

    await t.test('정보 검색 결과와 선택 저장, 인덱스 단계 및 표지 준비 신호', async () => {
        assert.equal(api.fetchMetadata({ query: '도시의 밤', apiSource: '리디북스' }).results[0].title, '도시의 밤');
        assert.deepEqual(api.fetchMetadata({ query: '없는가상도서명' }).results, []);
        const frames = [];
        const phases = [];
        const unsubscribe = store.events.subscribe('onFolderFileReady', frame => frames.push(frame));
        const task = store.events.subscribe('onTaskProgress', frame => phases.push(frame.libraryPhase));
        await api.updateFolderIndex(store.config.libraries, { requestId: 'sync' });
        assert.equal(phases[0], 'indexing');
        assert.equal(phases.at(-1), 'metadata');
        assert.equal(frames[0].requestId, 'sync');
        assert.ok(frames[0].file.cover);
        phases.length = 0;
        await api.updateFolderIndex(store.config.libraries, { metadataOnly: true });
        assert.ok(phases.every(name => name === 'metadata'));
        unsubscribe();
        task();
    });

    await t.test('파일명 선택 적용과 실행 취소', async () => {
        const scan = () => batch.filenameOptimizer({ operationId: 'name', action: 'scan', paths: [NAME_INBOX], options: { recursive: true } });
        const { rows: items, scanId } = await scan();
        assert.deepEqual(items.map(row => row.newName), ['도시의 밤.cbz', '달의 뒷면.cbz', '별의 항해자.epub', '여름의 문장.epub']);
        const { moves, undoId } = await batch.filenameOptimizer({ action: 'apply', scanId, items });
        assert.equal(moves.length, 4);
        assert.equal((await scan()).rows.length, 0);
        assert.equal(batch.undoNames(undoId).moves.length, 4);
        assert.equal(batch.undoNames(undoId).code, 'UNDO_STALE');
        assert.equal((await scan()).rows.length, 4);
    });

    await t.test('장르·태그 제거와 추가가 메타데이터에 반영된다', async () => {
        const paths = [4, 8, 13, 16].map(i => store.byId(i).path);
        const tag = batch.comicTagCleanup;
        const scan = await tag({ action: 'scan', paths, mode: 'remove' });
        const choice = scan.tags.find(item => item.value === '연재 중');
        assert.equal(choice.count, 3);
        const remove = await tag({ action: 'preview', selectedIds: [choice.id], backup: true });
        assert.equal(remove.count, 3);
        assert.equal((await tag({ action: 'apply', previewId: remove.id })).results.length, 3);
        assert.equal(store.byId(4).tags, '도시, 미스터리');
        await tag({ action: 'scan', paths, mode: 'add' });
        const add = await tag({ action: 'preview', additions: { Tags: '작업 중' }, autoNumber: true });
        await tag({ action: 'apply', previewId: add.id });
        assert.equal((await api.analyzeMetadata(paths)).items[0].metadata.Tags, '도시, 미스터리, 작업 중');
    });

    await t.test('표지와 원고는 읽은 버전에서만 변경할 수 있다', async () => {
        const filePath = selected[2];
        const current = edits.inspectCoverEditor(filePath);
        const image = edits.previewCoverEditorImage('/가상 이미지/3.png');
        const request = { filePath, version: current.version, ...image, mode: 'add' };
        const result = await edits.applyCoverEditor(request);
        assert.equal(result.readingAdjustment.pageOffset, 1);
        assert.equal(edits.inspectCoverEditor(filePath).pageCount, current.pageCount + 1);
        assert.equal(store.byId(4).cover, song.cover);
        await assert.rejects(edits.applyCoverEditor(request));
        const text = edits.loadTextCleanerFile(store.byId(2).path);
        assert.match(text.text, /발자국이 하나/);
        assert.ok(edits.saveTextCleanerFile({ ...text, text: '바꾼 원고', backup: true }).ok);
        assert.equal(edits.loadTextCleanerFile(text.filePath).text, '바꾼 원고');
        assert.equal(edits.saveTextCleanerFile(text).ok, false);
    });

    await t.test('EPUB 최적화에서 추정치와 재검사의 크기가 일치한다', async () => {
        const filePath = selected[0];
        const inspect = () => batch.epubOptimizer({ action: 'inspect', filePath });
        const input = await inspect();
        const request = { action: 'optimize', filePath, expectedFingerprint: input.fingerprint, settings: defaultSettings() };
        const unchanged = await batch.epubOptimizer({ ...request, settings: { images: false, fonts: false, recompress: false } });
        assert.equal(unchanged.status, 'unchanged');
        assert.equal(unchanged.savedBytes, 0);
        assert.equal((await inspect()).fingerprint, input.fingerprint);
        const result = await batch.epubOptimizer(request);
        assert.ok(result.savedBytes > 0);
        assert.equal((await inspect()).size, result.outputSize);
        assert.ok((await batch.epubOptimizer(request)).error);
    });

    await t.test('EPUB 제작 복구와 가상 출력', async () => {
        let output;
        const editor = createAuthoring(store, host, (path, content) => { output = { path, content }; },
            async () => new Uint8Array(40));
        const { projects } = await editor({ action: 'list' });
        const { id } = projects[0];
        const draft = await editor({ action: 'restore', id });
        assert.equal(draft.project.chapters.length, 5);
        draft.project.metadata.title = '수정한 원고';
        draft.project.revision++;
        const change = { sessionId: id, project: draft.project };
        assert.equal((await editor({ ...change, action: 'save' })).revision, 1);
        assert.equal((await editor({ action: 'restore', id })).project.metadata.title, '수정한 원고');
        await editor({ ...change, action: 'export' });
        assert.equal(output.path, '/가상 원고/수정한 원고.epub');
        assert.equal(output.content.toc.length, 5);
        const copy = await editor({ action: 'recoveryDuplicate', id });
        assert.equal(copy.projects.length, 2);
        assert.equal((await editor({ action: 'recoveryDelete', id: copy.duplicatedId })).projects.length, 1);
    });

    await t.test('가상 기기의 수신 대기, 진행, 취소와 종료', () => {
        let clock = 0;
        const service = demoServices(store, host, work, '', () => clock);
        const status = service.getServerStatus();
        status.OPDS.running = false;
        assert.equal(service.getServerStatus().OPDS.running, true);
        assert.throws(() => service.startServer('OPDS', { address: 'localhost' }));
        const deviceId = service.getReadiveStatus().devices[0].id;
        const send = () => service.enqueueReadiveTransfer({
            snapshotId: service.scanReadiveTransfer({ paths: selected }).id, deviceId, excludedIds: ['entry-1'],
        });
        const first = send();
        assert.equal(first.summary.files, 2);
        clock = 4430;
        assert.equal(service.getReadiveStatus().jobs[0].status, 'receiving');
        service.cancelReadiveTransfer({ jobId: first.id });
        clock = 9100;
        assert.equal(service.getReadiveStatus().jobs[0].status, 'cancelled');
        send();
        clock += 8000;
        assert.equal(service.getReadiveStatus().jobs[0].status, 'completed');
        service.stopReadiveServer();
        assert.equal(service.getReadiveStatus().running, false);
    });

    await t.test('한 번에 이름을 바꾸고 되돌리면 읽기 위치·주석·작업 결과는 같은 가상 책을 따른다', async () => {
        const highlights = 'bookmanager-viewer-highlights:';
        const [first, second, comic] = selected;
        const original = store.storage.getItem(highlights + first);
        const newPath = path => path.replace(/(\.[a-z0-9]+)$/, ' 수정$1');
        const mapping = Object.fromEntries(selected.map(path => [path, newPath(path)]));
        const before = await api.analyzeMetadata([comic]);
        const renamed = user.multiRenameFiles(mapping);
        assert.equal(renamed.successCount, 3);
        assert.equal(user.listRecentReading(1)[0].path, newPath(first));
        assert.equal(store.storage.getItem(highlights + newPath(first)), original);
        assert.equal(store.byId(0).readingState.filePath, newPath(first));
        assert.equal(user.exists(second), false);
        assert.equal(user.renameFile(newPath(first), newPath(second)).success, false);
        const after = await api.analyzeMetadata([newPath(comic)]);
        assert.deepEqual(after.items[0].originalMetadata, before.items[0].originalMetadata);
        assert.equal(user.undoRename().successCount, 3);
        assert.equal(user.listRecentReading(1)[0].path, first);
        assert.equal(store.storage.getItem(highlights + first), original);
        assert.ok(store.members(store.list({ operation: 'overview' }).collections[0].id).has(first));
    });

    await t.test('라이브러리 이동, 이름 충돌, 폴더 이동 후의 경로와 합계', () => {
        const first = store.byId(0);
        const second = store.byId(1);
        const from = first.folder_path;
        const target = '/서재/에세이';
        const folder = target + '/내 독서';
        const dest = folder + '/' + first.name;
        const count = store.find(target).file_count;
        const move = plan => user.executeLibraryMove([plan]);
        const moved = move({ src: first.path, dest });
        assert.equal(moved.successCount, 1);
        assert.equal(store.byId(0).folder_path, folder);
        assert.equal(store.find(target).file_count, count + 1);
        assert.ok(store.scan(target).some(item => item.path === folder));
        assert.ok(!store.scan(from, true).some(item => item.id === 0));
        const collision = { src: second.path, dest };
        assert.equal(user.findLibraryMoveConflicts([collision]).conflicts.length, 1);
        assert.equal(move(collision).skippedCount, 1);
        assert.equal(move({ ...collision, conflictAction: 'rename' }).successCount, 1);
        assert.ok(store.byId(1).path.endsWith('_1.epub'));
        const renamed = folder + ' 기록';
        assert.equal(user.renameFile(folder, renamed).successCount, 1);
        assert.equal(store.scan(renamed).length, 2);
        assert.equal(store.find(folder), undefined);
        assert.equal(user.expandFolderMove(renamed, from).plans.length, 2);
        assert.equal(user.undoRename().successCount, 1);
        assert.equal(move({ src: folder, dest: folder + '/하위' }).success, false);
        assert.equal(move({ src: folder, dest: '/서재/../외부' }).success, false);
        assert.equal(user.executeLibraryMove([first, second].map(file => ({
            src: store.byId(file.id).path, dest: file.path,
        }))).successCount, 2);
        assert.equal(user.removeEmptyTree(folder).removed, true);
        assert.equal(store.find(target).file_count, count);
        assert.equal(store.scan(ALL).length, 128640);
    });

    await t.test('이어서 읽기와 재개, 삭제 후 다른 방문의 원본 복원', async () => {
        let bridge;
        const open = createReader(store, { showReader(value) { bridge = value; } }, () => 1800000000000);
        open(selected[0]);
        const { id } = bridge.reading.first;
        bridge.reading.save(id, { format: 'epub', pageIndex: 206, pageCount: 320, locator: { normalizedPosition: 206 / 319 } });
        bridge.finish();
        assert.equal(user.listRecentReading(1)[0].readingState.pageIndex, 206);
        open(selected[0]);
        assert.equal(bridge.reading.book(id).readingState.pageIndex, 206);
        bridge.finish();
        const list = store.list({ operation: 'create', name: '별' });
        store.list({ operation: 'add', id: list.id, paths: selected });
        store.remove([selected[2]]);
        assert.equal(store.list({ operation: 'list', id: list.id }).files.length, 2);
        assert.equal(store.scan(ALL).length, 128639);
        store.storage.setItem('only-in-test', 'edited');
        const restored = await fake();
        assert.equal(restored.storage.getItem('only-in-test'), null);
        assert.equal(restored.list({ operation: 'overview' }).collections.length, 4);
        assert.equal(restored.scan(ALL).length, 128640);
        assert.equal(restored.byId(0).readingState.pageIndex, 204);
        assert.equal(restored.byId(4).cover, restored.art.samples[4]);
        assert.equal(restored.byId(4).tags, '도시, 미스터리, 연재 중');
    });
});

test('예시 EPUB과 만화의 장 위치, 메모리 PDF 인덱스와 오디오 길이', async () => {
    const epub = epubBook({ page_count: 320 });
    assert.equal(epub.toc[4].chapterIndex, 204);
    assert.equal(epub.chapters[204].title, '별의 궤적');
    assert.equal(comicPages({ page_count: 192 }, '/comic.png')[155].name, '도시의 소리/156.png');
    const pdf = await pdfBook(264, async () => new Uint8Array([0, 20, 255]));
    const bytes = Buffer.from(await pdf.arrayBuffer());
    const offset = Number(bytes.toString('latin1').match(/startxref\n(\d+)/)[1]);
    const table = bytes.toString('latin1', offset).split('\n');
    assert.equal(table[0], 'xref');
    for (let i = 1; i < Number(table[1].split(' ')[1]); i++) {
        assert.ok(bytes.toString('latin1', Number(table[i + 2].slice(0, 10)), Number(table[i + 2].slice(0, 10)) + 16).startsWith(i + ' 0 obj'));
    }
    assert.equal(silentTrack().size, 44 + CLIP_DURATION * 8000);
});
