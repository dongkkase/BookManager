// Isolated settings file, no credential reads, clipboard access or requests.
import assert from 'node:assert/strict';
import { basename, dirname, join } from 'node:path';
import { writeFileSync } from 'node:fs';

export async function checkProviderPreferences({ run, source, config }) {
    assert.ok(basename(dirname(source)).startsWith('bm-interop-') && basename(source)==='catalog');
    const write=value=>writeFileSync(join(source,'config.json'),JSON.stringify(value));
    const original=config();
    const initial={
        ...original,
        pass_skip_meta:false,
        preferred_meta_api_comic:'통합검색',
        metadata_providers:{ itunes_country:'DK', other:'preserved' },
        metadata_api_enabled:{ extra:true },
        api_keys:{ ai_key:'prior-ai', google:'prior-google', tts_openai_key:'voice', other:'preserved' },
        metadata_search_settings:{ txt:{ extra:5 }, epub:{ excludedTitleTerms:['보관'] } },
    };
    const search=async op=>(await run('search-'+op)).search;
    const open=async()=>{
        await run('open');
        return (await run('services')).search;
    };
    write(initial);
    try {
        const first=await open();
        assert.equal(first.count,4);
        assert.equal(first.sources[0],'통합검색');
        assert.equal(first.options[0],'DK');
        assert.deepEqual(first.labels,['덴마크','고해상도','미국','영어','미국']);
        assert.equal(first.configured[1],true);
        assert.equal(first.configured[6],true);
        assert.equal((await run('tab')).form.focus,'Sections');
        assert.equal((await run('enter')).form.focus,'Sections');
        assert.equal((await run('tab')).form.focus,'Panel');
        assert.equal((await run('tab')).form.focus,'Body(0)');
        assert.equal((await run('enter')).list,true);
        await run('down');
        assert.equal((await run('enter')).search.sources[0],'리디북스');
        const catalog=await search('catalog');
        assert.equal(catalog.count,57);
        assert.equal((await run('tab')).form.focus,'Panel');
        for (let i=0;i<catalog.count;i++) {
            const state=await run('tab');
            assert.equal(state.form.visible,true,'source control '+i);
        }
        await search('catalog');
        assert.equal((await run('tab')).form.focus,'Panel');
        await run('tab');
        assert.equal((await run('enter')).search.manualFocus,0);
        assert.equal((await run('right')).search.manualFocus,0);
        assert.equal((await run('tab')).search.manualFocus,1);
        assert.equal((await run('space')).search.manualFocus,1);
        assert.equal((await run('tab')).search.manualFocus,2);
        assert.equal((await run('tab')).search.manualFocus,3);
        assert.equal((await run('tab')).search.manualFocus,0);
        assert.equal((await run('backtab')).search.manualFocus,3);
        const dismissed=await run('escape');
        assert.equal(dismissed.search.active,false);
        assert.equal(dismissed.form.focus,'Body(0)');
        const client=await run('press-tab');
        assert.ok(client.credentialFocused);
        assert.ok((await run('press-enter')).credentialFocused);
        const moved=await run('press-pagedown');
        assert.ok(moved.credentialFocused && moved.scrollY < client.scrollY);
        assert.equal((await run('press-pageup')).scrollY,client.scrollY);
        assert.equal((await run('press-shift-tab')).form.focus,'Body(0)');
        assert.equal((await search('yes24')).active,true);
        await run('tab');
        assert.equal((await run('escape')).search.active,false);
        const stored = await run('search-catalog');
        assert.deepEqual(stored.edits,[0,0]);
        assert.equal(stored.savedInputs[1],true);
        assert.equal(stored.savedInputs[6],true);
        assert.equal(stored.savedInputs[7],false);
        const revealed = await run('search-reveal');
        assert.equal(revealed.savedInputs[1],true);
        assert.deepEqual(revealed.edits,[0,1]);
        assert.equal(revealed.dirty,stored.dirty);
        assert.equal(revealed.search.staged[1],null);
        await run('search-reveal');
        const rejected = await run('search-bad-type');
        assert.ok(rejected.dirty && !rejected.apply);
        assert.equal(rejected.search.staged[1],null);
        assert.deepEqual((await run('search-type')).edits,[1,0]);
        assert.deepEqual((await run('search-reveal')).edits,[1,1]);
        assert.deepEqual((await run('search-cover')).edits,[1,0]);
        await search('catalog');
        assert.deepEqual((await run('search-erase')).edits,[0,0]);
        assert.equal((await search('invalid')).staged[1],null);
        assert.equal((await search('google')).staged[1],true);
        assert.equal((await search('remove')).staged[1],false);
        await run('cancel');
        assert.deepEqual(config(),initial);

        await open();
        await search('catalog');
        assert.equal((await search('ridi')).disabled[0],true);
        await search('itunes');
        await search('kobo');
        await search('audible');
        await search('type');
        await search('cover');
        assert.equal((await run('tab')).form.focus,'Panel');
        await run('tab');
        assert.equal((await run('enter')).list,true);
        await run('end');
        assert.equal((await run('enter')).search.ai,'OpenAI');
        assert.equal((await search('token')).staged[7],true);
        await search('model');
        await search('field-escape');
        await search('tags');
        assert.equal((await search('rules')).lines,2);
        const firstLine = '추리, 탐정 -> 미스터리'.length;
        const ruleEnd = firstLine + '\nSF -> 과학'.length;
        assert.deepEqual((await search('rules-left')).ruleSelection, [0, 0]);
        assert.deepEqual((await search('rules-right')).ruleSelection, [firstLine, firstLine]);
        assert.deepEqual((await search('rules-bottom')).ruleSelection, [ruleEnd, ruleEnd]);
        await search('field-enter');
        assert.equal((await search('field-tab')).lines,3);
        await search('filters');
        assert.deepEqual((await search('epub')).filters[1],[1,0,0]);
        await search('txt');
        await search('terms');
        assert.deepEqual((await search('field-enter')).filters[2],[2,0,0]);
        assert.deepEqual((await search('field-backspace')).filters[2],[1,0,0]);
        assert.deepEqual((await search('remove-term')).filters[2],[0,0,0]);
        await search('terms');
        await search('field-tab');
        await search('genres');
        await search('field-tab');
        await search('ignore');
        await search('field-tab');
        assert.deepEqual((await search('pdf')).filters[2],[2,1,2]);
        assert.deepEqual((await search('epub')).filters[1],[1,0,0]);
        const cache = await search('cache');
        assert.ok(cache.cacheButton[2] > 0 && cache.cacheButton[3] >= 34);
        assert.equal((await search('clear')).active,true);
        assert.equal((await run('enter')).search.active,false);
        await search('clear');
        await run('right');
        const confirmed = await run('enter');
        assert.equal(confirmed.search.active, false);
        assert.equal(confirmed.form.focus, 'Dialog');
        const next = await run('tab');
        assert.equal(next.form.focus, 'Dismiss');
        assert.equal(next.search.cacheFailed, false);
        assert.deepEqual(config(),initial);
        const saved=await run('apply');
        assert.equal(saved.error,false);
        assert.equal(saved.dirty,false);
        assert.deepEqual(saved.edits,[0,0]);
        assert.equal(saved.savedInputs[1],true);
        assert.deepEqual(saved.savedInputs.slice(6,9),[true,true,true]);
        const live=config();
        assert.equal(live.metadata_api_enabled['리디북스'],false);
        assert.equal(live.metadata_api_enabled.extra,true);
        assert.deepEqual(live.metadata_providers,{ itunes_country:'GB', kobo_language:'fr', audible_region:'uk', other:'preserved' });
        assert.deepEqual(live.api_keys,{
            ...initial.api_keys, google:'fixture-google', ai_provider:'OpenAI', ai_openai_model:'fixture-model',
            ai_key:'fixture-ai', ai_openai_key:'fixture-ai', ai_gemini_key:'prior-ai', tag_rules:'추리, 탐정 -> 미스터리\nSF -> 과학\n',
        });
        assert.deepEqual(live.metadata_search_settings,{
            ...initial.metadata_search_settings,
            txt:{ extra:5, excludedTitleTerms:['외전','완결'], excludedResultTags:['공포'], excludedTags:['종료','연재'] },
        });
        await run('cancel');

        const reopened=await open();
        assert.deepEqual(reopened.filters[2],[2,1,2]);
        assert.equal(reopened.ai,'OpenAI');
        await search('catalog');
        await search('google');
        await run('processing');
        await run('pass');
        const other={...live,api_keys:{...live.api_keys,google:'concurrent'}};
        write(other);
        const conflict=await run('apply');
        assert.equal(conflict.error,true);
        assert.equal(conflict.dirty,true);
        assert.deepEqual(config(),other);
        await run('cancel');

        await open();
        await search('catalog');
        await search('remove');
        const queued=await run('search-during-save');
        assert.equal(queued.error,false);
        assert.equal(queued.dirty,true);
        assert.equal(queued.search.staged[1],true);
        assert.equal(config().api_keys.google,'');
        assert.equal((await run('apply')).dirty,false);
        assert.equal(config().api_keys.google,'updated-fixture');
        await run('cancel');

        await open();
        await search('tags');
        await run('press-tab');
        await run('press-tab');
        assert.equal((await search('rules-taller')).ruleHeight,218);
        assert.equal((await search('rules-shorter')).ruleHeight,155);
        const large=await search('rules-large');
        assert.ok(large.ruleScroll>0);
        assert.ok((await search('rules-wheel')).ruleScroll<large.ruleScroll);
        assert.equal((await run('press-escape')).open,false);

        await open();
        await search('filters');
        await run('press-tab');
        await run('press-tab');
        await run('press-tab');
        const many=await search('many-terms');
        assert.deepEqual(many.filters[0],[42,0,0]);
        assert.ok(many.termMax[0]>0 && many.termY[0]===0);
        const last=await run('press-shift-tab');
        assert.equal(last.form.focus,'Body(42)');
        assert.equal(last.search.termY[0],last.search.termMax[0]);
        assert.equal(last.search.viewport[2],many.viewport[2]);
        assert.equal(last.form.visible,true);
        assert.equal((await run('press-tab')).form.focus,'Body(43)');
        const draft=await search('terms');
        assert.ok(draft.termDraft>0);
        const removed=await search('remove-term');
        assert.equal(removed.termDraft,draft.termDraft);
        assert.deepEqual(removed.filters[0],[41,0,0]);
        const committed=await run('press-enter');
        assert.deepEqual(committed.search.filters[0],[43,0,0]);
        assert.equal(committed.form.focus,'Body(44)');
        assert.equal((await run('press-shift-tab')).form.focus,'Body(43)');
        const deletion=await run('press-enter');
        assert.deepEqual(deletion.search.filters[0],[42,0,0]);
        assert.equal(deletion.form.focus,'Dialog');
        assert.deepEqual((await run('press-enter')).search.filters[0],[42,0,0]);
        assert.equal((await run('press-tab')).form.focus,'Dismiss');
        assert.equal((await run('press-shift-tab')).form.focus,'Apply');
        assert.equal((await run('press-escape')).open,false);
        assert.deepEqual(config().metadata_search_settings,live.metadata_search_settings);
    } finally {
        write(original);
    }
}
