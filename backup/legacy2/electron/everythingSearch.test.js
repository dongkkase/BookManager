import assert from 'node:assert/strict';
import test from 'node:test';
import { openEverythingSearch } from './everythingSearch.js';

test('Everything은 매칭매니저와 같은 es 프로토콜에 인코딩한 검색어를 전달한다', async () => {
    const queries = ['작품 [특별] #1 & 2', '100% "제목"?', 'file:///example', 'javascript:alert(1)'];
    for (const query of queries) {
        let opened;
        assert.equal(await openEverythingSearch(query, {
            shell: { openExternal: async url => { opened = url; } },
        }), true);
        assert.equal(opened, `es:${encodeURIComponent(query)}`);
        assert.equal(decodeURIComponent(opened.slice(3)), query);
    }
});

test('비어 있거나 문자열이 아닌 검색어는 외부 프로그램을 실행하지 않는다', async () => {
    for (const query of ['', '   ', undefined, null, {}, 42]) {
        await assert.rejects(openEverythingSearch(query, {
            shell: { openExternal: () => assert.fail('검색어 없이 프로그램을 실행하면 안 됩니다.') },
        }), /Search text required/);
    }
});

test('Everything 연결 프로그램 실행 실패는 호출자에게 전달한다', async () => {
    await assert.rejects(openEverythingSearch('작품', {
        shell: { openExternal: async () => { throw new Error('No protocol handler'); } },
    }), /No protocol handler/);
});
