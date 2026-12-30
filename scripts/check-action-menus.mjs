import assert from 'node:assert/strict';

// Exercise the real popup buttons and restore the same two-book fixture.
export async function checkActionMenus({step}) {
    const key = async op => step('organize-keys-' + op);
    const controls = async op => (await key(op)).controls;
    const submenu = async index => {
        await step('organize-root');
        assert.equal((await controls('end')).row, 7);
        let row;
        for (let n = 0; n < (index === 9 ? 2 : 3); n++) row = (await controls('up')).row;
        assert.equal(row, index);
        const nested = await controls('enter');
        assert.equal(nested.menu, index === 9 ? 'root-tools' : 'root-lists');
        assert.equal(nested.inView, true);
        assert.equal(nested.selection, 2);
        return nested;
    };
    const closeTool = async () => {
        const result = await step('organize-key-escape');
        assert.notEqual(result.work.tools.tool, 'Home');
        assert.equal(result.work.menu, 'None');
        assert.equal((await step('organize-tool-back')).work.tools.tool, 'Home');
        assert.equal((await controls('menu-back')).selection, 2);
    };
    await controls('all');
    assert.equal((await controls('ctrl-a')).selection, 2);
    assert.equal((await submenu(8)).count, 2);
    assert.equal((await controls('down')).row, 1);
    const picker = await controls('enter');
    assert.equal(picker.menu, 'picker');
    assert.equal(picker.sidebar.picker, 1);
    // FolderTab closes the popup and its submenu before opening the collection picker.
    const afterLibrary = await controls('escape');
    assert.equal(afterLibrary.menu, 'none');
    assert.equal(afterLibrary.selection, 2);
    assert.equal((await controls('detail-epub')).menu, 'detail-actions');
    await controls('home');
    await controls('down');
    const detail = await controls('down');
    assert.deepEqual(detail.sidebar.actions.slice(1), ['option-1', 'option-10', 'option-11', 'option-3', 'option-4', 'option-5']);
    assert.equal(detail.row, 10);
    assert.equal((await controls('up')).row, 1);
    const fromDetail = await controls('enter');
    assert.equal(fromDetail.menu, 'picker');
    assert.equal(fromDetail.sidebar.picker, 1);
    const afterDetail = await controls('escape');
    assert.equal(afterDetail.menu, 'none');
    assert.equal(afterDetail.selection, 2);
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
    console.log('우클릭 · 라이브러리와 도서 한 권의 대상 구분, 표지와 파일명·태그 전달, 목록 유지와 포커스 복귀를 확인했습니다.');
}
