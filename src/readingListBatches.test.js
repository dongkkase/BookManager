import test from 'node:test';
import assert from 'node:assert/strict';
import { membershipSummary, readingListRequest, updateReadingSelection } from './readingListBatches.js';

const paths = Array.from({ length: 20001 }, (_, i) => '/fixture/' + i + '.epub');

test('membership and list updates preserve every path and do not exceed the IPC limit', async () => {
    for (const operation of ['membership', 'add', 'remove']) {
        const requests = [];
        const api = { async readingLists(request) {
            requests.push(request);
            return {
                success: true, changes: request.paths.length - 1, matchedCount: request.paths.length,
                totalCount: request.paths.length, memberCount: 1,
            };
        } };
        const result = await readingListRequest(api, { operation, paths, id: 'books' });
        assert.deepEqual(requests.map(request => request.paths.length), [10000, 10000, 1]);
        assert.deepEqual(requests.flatMap(request => request.paths), paths);
        assert.ok(requests.every(request => request.operation === operation && request.id === 'books'));
        assert.equal(result.memberCount, 3);
        assert.equal(result.totalCount, paths.length);
        assert.deepEqual(membershipSummary(result, (key, data) => data), [19998, 3, 0]);
    }
});

test('failed lookup disables ambiguous membership and failed write reports the committed prefix', async () => {
    for (const operation of ['membership', 'add', 'remove']) {
        let calls = 0;
        const api = { async readingLists() {
            if (calls++) throw new Error('offline');
            return { success: true, totalCount: 10000, memberCount: 10, changes: 9900, matchedCount: 9900, errors: Array(100) };
        } };
        const result = await readingListRequest(api, { operation, paths });
        assert.equal(calls, 2);
        if (operation === 'membership') assert.equal(result.success, false);
        else assert.deepEqual(membershipSummary(result, (key, data) => data), [9900, 10101]);
    }
});

test('closing membership stops the next batch, viewer-open errors never become completed states', async () => {
    let count = 0;
    const closed = await readingListRequest({ readingLists: () => ({ success: true, memberCount: ++count }) },
        { operation: 'membership', paths }, () => !count);
    assert.equal(closed, null);
    assert.equal(count, 1);
    const result = await updateReadingSelection({ updateReadingProgress: async (batch, action) => {
        assert.equal(action, 'mark-read');
        if (batch[0] === paths[10000]) throw new Error('offline');
        return { states: batch.slice(1).map(filePath => ({ filePath })), errors: [{ code: 'READING_VIEWER_OPEN', filePath: batch[0] }] };
    } }, paths, 'mark-read');
    assert.equal(result.states.length, 9999);
    assert.equal(result.errors.length, 10002);
    assert.equal(result.errors.at(-1).filePath, paths.at(-1));
});
