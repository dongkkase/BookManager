import assert from 'node:assert/strict';

// Exercise the real popup buttons and restore the same two-book fixture.
export async function checkActionMenus({step}) {
    const key = async op => step('organize-keys-' + op);
    const controls = async op => (await key(op)).controls;
    const submenu = async index => {
        await step('organize-root');
        assert.equal((await controls('end')).row, 7);
        let row;
        for (let n = 0; n < (index === 9 ? 3 : 4); n++) row = (await controls('up')).row;
        assert.equal(row, index);
        const nested = await controls('enter');
        assert.equal(nested.menu, index === 9 ? 'root-tools' : 'root-lists');
        assert.equal(nested.inView, true);
        assert.equal(nested.selection, 2);
        return nested;
    };
    const closeTool = async () => {
        const result = await step('organize-key-escape');
        assert.equal(result.work.menu, 'ToolLeave');
        assert.equal((await step('organize-tool-leave')).work.tools.tool, 'Home');
        assert.equal((await controls('menu-back')).selection, 2);
    };
    await controls('all');
    assert.equal((await controls('ctrl-a')).selection, 2);
    assert.equal((await submenu(8)).count, 2);
    assert.equal((await controls('down')).row, 1);
    const picker = await controls('enter');
    assert.equal(picker.menu, 'picker');
    assert.equal(picker.sidebar.picker, 1);
    assert.equal((await controls('escape')).menu, 'root-lists');
    assert.equal((await controls('escape')).row, 8);
    assert.equal((await controls('escape')).menu, 'none');
    assert.equal((await controls('detail-epub')).menu, 'detail-actions');
    await controls('home');
    await controls('down');
    assert.equal((await controls('down')).row, 2);
    const reading = await controls('enter');
    assert.equal(reading.menu, 'progress');
    assert.equal(reading.sidebar.progress, 1);
    assert.equal((await controls('escape')).menu, 'detail-actions');
    assert.equal((await controls('escape')).menu, 'none');
    for (const [row, tool] of ['Names', 'RemoveTags', 'AddTags'].entries()) {
        assert.equal((await submenu(9)).count, 3);
        let item = await controls('home');
        for (let n = 0; n < row; n++) item = await controls('down');
        assert.equal(item.row, row);
        const sent = (await key('enter')).work.tools;
        assert.equal(sent.tool, tool);
        if (row) {
            assert.equal(sent.tags.add, row === 2);
            assert.equal(sent.tags.provided, 1);
            assert.equal(sent.tags.checked, 1);
        } else {
            assert.ok(sent.optimizer.scanned >= 2);
        }
        await closeTool();
    }
    await controls('detail-epub');
    assert.equal((await controls('end')).row, 5);
    const single = (await key('enter')).work.tools;
    assert.equal(single.tool, 'Cover');
    assert.equal(single.count, 1);
    await closeTool();
    await controls('dashboard');
    console.log('우클릭 · 라이브러리와 도서 한 권의 대상 구분, 표지와 파일명·태그 전달, 이탈 확인과 포커스 복귀를 확인했습니다.');
}
