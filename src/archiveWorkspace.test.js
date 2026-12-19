import assert from 'node:assert/strict';
import test from 'node:test';
import { archiveQueueState, checkOrganizerOutputs, formatQueueCount, organizerOutput, organizerOutputPlan } from './archiveWorkspace.js';
import { translate } from './utils/i18n.js';
import { revealTaskOffset, taskRows, treeGeometry, treeWindow } from './taskListWindow.js';
import { renamerConflicts } from './renamerPolicy.js';
import { groupOrganizerItems } from './organizerPolicy.js';

test('내부 파일명 변경의 대상 개수와 보유 쪽수에 언어별 단위와 숫자 구분을 적용한다', () => {
    const count = (language, unit, value) => formatQueueCount(
        (key, values) => translate(key, language, values), language, unit, value,
    );
    assert.equal(count('ko', 'renCount', 10), '10개');
    assert.equal(count('ko', 'numPages', 1234), '1,234쪽');
    assert.equal(count('en', 'renCount', 1), '1 file');
    assert.equal(count('en', 'renCount', 2), '2 files');
    assert.equal(count('en', 'numPages', 1), '1 page');
    assert.equal(count('en', 'numPages', 0), '0 pages');
    assert.equal(count('ja', 'renCount', 1), '1件');
    assert.equal(count('ja', 'numPages', 1234), '1,234ページ');
});

const file = (n, count = 4) => ({
    id: String(n), filepath: '/books/' + n + '.CBZ', out_path: '/books/', series_title: 'Group ' + n,
    checked: true, size_mb: 10, volumes: Array.from({ length: count }, (_, i) => ({
        id: n + '/' + i, new_name: 'Volume ' + n + '-' + i, type: 'folder',
    })),
});

test('archive queue distinguishes source, group, output and deletion counts', () => {
    const queue = archiveQueueState([file(0), { ...file(1), checked: false }], 2);
    assert.equal(queue.totalCount, 2);
    assert.equal(queue.checkedCount, 1);
    assert.equal(queue.outputCount, 4);
    assert.equal(queue.sizeMb, 10);
    const inner = archiveQueueState([{ checked: true, entries: [{}, { deleteChecked: true }] }]);
    assert.equal(inner.outputCount, 1);
    assert.equal(inner.marked, 1);
});

test('organizer preview uses the actual output extension and only checked groups reserve destinations', () => {
    const first = file(0, 1);
    const second = { ...file(1, 1), out_path: '/BOOKS/sub/..' };
    second.volumes[0].new_name = 'book_첫권'.normalize('NFD');
    first.volumes[0].new_name = '_BOOK:첫권';
    const groups = groupOrganizerItems([first, second], 'MacIntel');
    assert.equal(organizerOutput(first, first.volumes[0]).displayPath, '/books/BOOK_첫권.cbz');
    assert.equal(organizerOutput(first, first.volumes[0], 'ZIP').extension, '.zip');
    assert.equal(organizerOutputPlan(groups, 'none', 'MacIntel').conflicts.size, 2);
    assert.equal(organizerOutputPlan(groups, 'none', 'linux').conflicts.size, 0);
    second.checked = false;
    assert.equal(organizerOutputPlan(groups, 'none', 'MacIntel').conflicts.size, 0);
});

test('preflight excludes a permitted replacement, caps outstanding work, and discards stale checks', async () => {
    const source = file(1, 1024);
    source.volumes[0].new_name = '1';
    const groups = groupOrganizerItems([source]);
    const plan = organizerOutputPlan(groups, '', 'darwin');
    let concurrent = 0;
    let peak = 0;
    const visited = new Set();
    const conflicts = await checkOrganizerOutputs(plan, async path => {
        visited.add(path);
        peak = Math.max(++concurrent, peak);
        await Promise.resolve();
        concurrent--;
        return path.endsWith('-873.cbz');
    }, () => true);
    assert.equal(peak, 6);
    assert.equal(visited.size, 1023);
    assert.equal(visited.has('/books/1.cbz'), false);
    assert.deepEqual([...conflicts].map(x => x.index), [873]);
    let calls = 0;
    assert.equal(await checkOrganizerOutputs(plan, async () => ++calls, () => calls < 8), null);
    assert.equal(calls, 8);
});

test('task viewports preserve full heights and a focused editor across large jumps', () => {
    const groups = groupOrganizerItems(Array.from({ length: 122 }, (_, i) => file(i, i === 87 ? 1000 : 6)));
    const geometry = treeGeometry(groups, new Set(groups.map(group => group.id)), 54, 32);
    const view = { height: 456, top: geometry.rows[87].start + 600 * 32, header: 34, root: 54, unit: 32 };
    const { entries, tail } = treeWindow(geometry, view, groups[2].id);
    assert.deepEqual(entries.map(row => row.item.id), [groups[2].id, groups[87].id]);
    assert.ok(entries[1].start < 600 && entries[1].end > 600);
    assert.equal(tail + entries.reduce((sum, row) =>
        sum + row.gap + view.root + row.before + (row.end - row.start) * view.unit + row.after, 0), geometry.height);
    assert.equal(revealTaskOffset(view, 120, 32, 54), 66);
    assert.equal(revealTaskOffset(view, geometry.height - 32, 32, 54), geometry.height - 422);
    const range = taskRows(1008, 1008 * 38 - 189, 189, 38, 4);
    assert.equal(range.pinned, 4);
    assert.equal(range.end, 1008);
    assert.ok(range.start > 975);
});

test('renamer compares sanitized output names with directories, deletion and host case rules', () => {
    const entries = [{ originalPath: 'a/01.jpg', newName: 'A.jpg' }, { originalPath: 'b/02.jpg', newName: 'a.jpg' }];
    assert.equal(renamerConflicts(entries, false, 'darwin').size, 0);
    assert.equal(renamerConflicts(entries, true, 'Win32').size, 2);
    assert.equal(renamerConflicts(entries, true, 'Linux').size, 0);
    entries[0].deleteChecked = true;
    assert.equal(renamerConflicts(entries, true, 'darwin').size, 0);
});
