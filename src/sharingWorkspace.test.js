import assert from 'node:assert/strict';
import test from 'node:test';
import { connectionUrl, createSharingWriter, normalizeSharingPort } from './sharingWorkspace.js';

test('공유 주소는 OPDS 경로, 정수 포트 범위와 실제 프로토콜을 보존한다', () => {
    assert.equal(normalizeSharingPort('12', 8080), 1024);
    assert.equal(normalizeSharingPort('65540', 8080), 65535);
    assert.equal(normalizeSharingPort('5555.5', 8080), 8080);
    assert.equal(connectionUrl('OPDS', '127.0.0.1', 8443, true), 'https://127.0.0.1:8443/opds');
    assert.equal(connectionUrl('WebDAV', '127.0.0.1', 8081, false), 'http://127.0.0.1:8081/');
});

test('공유 설정은 먼저 요청한 저장이 끝난 뒤 최신 입력을 합쳐 저장하고 실패 다음에도 다시 시도한다', async () => {
    let resolve;
    const calls = [];
    const save = createSharingWriter(patch => {
        calls.push(patch);
        if (calls.length === 1) return new Promise(done => { resolve = done; });
        if (calls.length === 2) throw new Error('save');
    });
    const first = save({ web_port: 8082 });
    await Promise.resolve();
    const second = save({ webdav_username: 'A' });
    assert.equal(second, save({ webdav_username: 'AB', opds_port: 8080 }));
    assert.equal(calls.length, 1);
    resolve();
    await first;
    await assert.rejects(second, /save/);
    await save({ webdav_username: 'ABC' });
    assert.deepEqual(calls, [
        { web_port: 8082 }, { webdav_username: 'AB', opds_port: 8080 }, { webdav_username: 'ABC' },
    ]);
});
