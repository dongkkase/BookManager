import assert from 'node:assert/strict';

export async function checkMetadataAssist({ step }) {
    const initial = (await step('organize-meta-api')).work.metadata;
    const inspect = async (command, results = 3) => {
        const { work } = await step(command);
        assert.equal(work.menu, 'MetaSearch');
        assert.equal(work.metadata.current, initial.current);
        assert.equal(work.metadata.draft, initial.draft);
        assert.equal(work.metadata.results, results);
        return work.metadata.search;
    };
    const send = async action => (await inspect('organize-meta-api-assist-' + action)).assist;
    const key = async name => (await inspect('organize-key-meta-' + name)).assist;
    const dismiss = async () => (await inspect('organize-key-escape')).assist;

    assert.equal((await send('translate')).confirm, 'ko');
    assert.equal((await key('down')).confirm, 'ko');
    assert.equal((await dismiss()).confirm, null);
    await send('translate');
    const late = await inspect('organize-meta-api-assist-late');
    assert.equal(late.index, 1);
    assert.equal(late.assist.cached, false);
    assert.equal(late.assist.translation, false);
    assert.equal((await key('up')).source, true);
    await send('translate');
    assert.equal((await send('replace')).cached, false);
    await send('translate');
    assert.equal((await send('cancel')).cached, false);
    await send('language');
    assert.equal((await send('translate')).confirm, 'en');
    const reply = await send('reply');
    assert.ok(reply.translation && reply.translated && reply.cached && reply.source);
    const original = await send('translate');
    assert.ok(!original.translation && !original.translated && original.cached && original.source);
    assert.equal((await send('translate')).translation, true);
    assert.equal((await send('language')).cached, false);
    assert.equal((await send('translate')).confirm, 'ja');
    assert.equal((await send('error')).error, true);

    const missing = await send('empty');
    assert.ok(missing.error && !missing.preview && !missing.confirm);
    const preview = await send('identify');
    assert.ok(preview.confirm === 'cover' && preview.preview);
    assert.equal((await dismiss()).preview, false);
    await send('identify');
    const failed = await send('error');
    assert.ok(failed.error && !failed.preview && !failed.candidates);
    await send('identify');
    assert.equal((await send('reply')).candidates, 3);
    assert.equal((await key('down')).selected, 1);
    assert.equal((await key('up')).selected, 0);
    assert.equal((await key('up')).selected, 2);
    assert.equal((await key('down')).selected, 0);
    assert.equal((await dismiss()).candidates, 0);
    await send('identify');
    await send('reply');
    await key('down');
    const searched = await inspect('organize-enter', 0);
    assert.equal(searched.assist.candidates, 0);
    assert.equal(searched.searchTerm, 'Song of the Sea');
    await inspect('organize-meta-api-assist-query', 0);
    assert.equal((await step('organize-key-escape')).work.menu, 'None');
    // Search only the isolated library. The dialog contains an unsent edit.
    const previousTerm = (await step('organize-meta-api-results')).work.metadata.search.searchTerm;
    await step('organize-meta-type-query');
    const filters = async op => {
        const { work } = await step('organize-keys-' + op);
        assert.equal(work.menu, 'MetaFilters');
        assert.equal(work.metadata.draft, initial.draft);
        return work.metadata.search;
    };
    assert.notEqual(previousTerm, 'Sample');
    await filters('bar-meta-result-settings');
    await filters('tab');
    await filters('tab');
    await step('organize-meta-filter-type');
    const rules = (await filters('tab')).terms;
    assert.deepEqual(rules, [2, 0, 0]);
    assert.equal((await filters('bar-meta-purge')).confirmCache, true);
    const cancelled = await filters('bar-meta-cache-no');
    assert.equal(cancelled.searchTerm, previousTerm);
    assert.equal(cancelled.confirmCache, false);
    assert.equal((await filters('bar-meta-purge')).confirmCache, true);
    let refreshed = await filters('bar-meta-cache-yes');
    for (let i = 0; refreshed.clearingCache && i < 20; i++) {
        refreshed = (await step('organize-gap-notice')).work.metadata.search;
    }
    assert.equal(refreshed.clearingCache, false);
    assert.equal(refreshed.filterError, false);
    assert.equal(refreshed.searchTerm, 'Sample');
    assert.equal(refreshed.searchPage, 1);
    assert.deepEqual(refreshed.terms, rules);
    assert.equal((await step('organize-keys-tab')).controls.control, 'meta-filter-cancel');
    const back = await step('organize-keys-escape');
    assert.equal(back.controls.control, 'meta-preferences');
    assert.equal(back.work.menu, 'MetaSearch');
    assert.equal(back.work.metadata.search.searchTerm, 'Sample');
    assert.ok(back.work.metadata.results > 0);
    assert.equal((await step('organize-key-escape')).work.menu, 'None');
    console.log('메타데이터 · 모의 번역·원문, 늦은 응답 폐기, 표지 미리보기와 후보 키보드 조작을 확인했습니다.');
}
