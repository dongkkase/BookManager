// The QA binary validates the program and file but never launches a user app.
import assert from 'node:assert/strict';
import { basename,dirname,join } from 'node:path';
import { mkdirSync,renameSync,writeFileSync } from 'node:fs';

export async function checkViewers({run,source,folder,config,db,library}) {
    const dir=dirname(source);
    assert.ok(basename(dir).startsWith('bm-interop-') && basename(source)==='catalog' && folder===join(dir,'books'));
    const old=config();
    const write=value=>writeFileSync(join(source,'config.json'),JSON.stringify(value));
    const types=['comic','epub','pdf','text'];
    const path=kind=>join(dir,kind+' Reader.app');
    for (const type of types) {
        mkdirSync(join(path(type),'Contents/MacOS'),{recursive:true});
        writeFileSync(join(path(type),'Contents/Info.plist'),'test');
    }
    const pdf=join(folder,'Sample - one & two.PDF');
    const comic=join(folder,'Trial 01.CBR');
    const outside=join(dir,'Outside.MD');
    const epub=join(folder,'Sample.epub');
    for (const file of [pdf,outside,comic]) writeFileSync(file,'test');
    const row=file=>db.prepare('SELECT * FROM reading_states WHERE file_path=?').get(library.normalizeFilePath(file));
    await library.upsertReadingState(pdf,{format:'pdf',pageCount:43,pageIndex:42,status:'completed',
        lastReadAt:Date.now()-65000,locator:{kind:'page',pageIndex:42,privateField:'legacy'}});
    const before=row(pdf);
    const completions=()=>db.prepare('SELECT count(*) AS n FROM reading_completions WHERE path=?').get(pdf).n;
    const count=completions();
    write({...old,viewer_path:'old',viewer_paths:{other:'untouched'}});
    try {
        const empty=[false,false,false,false];
        assert.deepEqual((await run('open')).viewerDraft,empty);
        await run('reader');
        await run('viewer-pdf');
        const label = await run('viewhit-name-click');
        assert.equal(label.form.viewerPath, 0);
        assert.equal(label.form.focus, 'Body(0)');
        assert.equal((await run('tab')).form.focus, 'Body(1)');
        await run('viewhit-find-hover');
        await run('viewhit-find-down');
        const browse = await run('viewhit-find-up');
        assert.equal(browse.form.focus, 'Body(1)');
        assert.deepEqual(browse.viewerDraft,label.viewerDraft);
        assert.equal((await run('backtab')).form.viewerPath, 0);
        assert.equal((await run('backtab')).form.focus,'Panel');
        for (let i=0;i<3;i++) {
            const path = await run('tab');
            assert.equal(path.form.viewerPath,i);
            assert.equal(path.form.focus,'Body('+(2*i)+')');
            assert.ok(path.form.visible && path.viewerDraft[2]);
            if (i === 2) {
                assert.ok(path.form.selectedPaths[i]);
                const end = await run('press-end');
                assert.equal(end.scrollY, -end.scrollMax);
                assert.ok(end.form.selectedPaths[i]);
                assert.equal((await run('press-home')).scrollY, 0);
                assert.equal((await run('press-down')).scrollY, -Math.min(40, end.scrollMax));
                await run('press-up');
                await run('viewhit-start-reveal');
                assert.ok((await run('viewhit-start-click')).form.pdfStart);
                assert.ok((await run('viewhit-end-click')).form.pdfEnd);
            }
            const find = await run('tab');
            assert.equal(find.form.focus,'Body('+(2*i+1)+')');
            assert.equal(find.form.viewerPath,null);
            assert.ok(find.form.visible);
        }
        assert.equal((await run('tab')).form.focus,'Body(6)');
        assert.deepEqual((await run('enter')).viewerDraft,empty);
        assert.equal((await run('tab')).form.focus, 'Dismiss');
        for (const focus of ['Pages', 'Panel', 'Body(0)', 'Body(1)', 'Body(2)', 'Body(3)', 'Body(4)', 'Body(5)']) {
            assert.equal((await run('tab')).form.focus, focus);
        }
        await run('viewer-pdf');
        assert.deepEqual((await run('backspace')).viewerDraft, [false, false, true, false]);
        assert.equal((await run('tab')).form.focus, 'Body(6)');
        assert.equal((await run('tab')).form.viewerPath, 3);
        assert.equal((await run('backtab')).form.focus, 'Body(6)');
        await run('cancel');
        assert.deepEqual(config().viewer_paths,{other:'untouched'});
        await run('open');
        await run('reader');
        for (const kind of types) await run('viewer-'+kind);
        const all=[true,true,true,true];
        assert.deepEqual((await run('inspect')).viewerDraft,all);
        const applied=await run('apply');
        assert.ok(!applied.error && !applied.dirty);
        assert.deepEqual(applied.viewerSaved,all);
        assert.equal(config().viewer_path,'old');
        assert.equal(config().viewer_paths.other,'untouched');
        for (const type of types) assert.equal(config().viewer_paths[type],path(type));
        await run('cancel');
        await run('open-pdf');
        const after=row(pdf);
        for (const key of ['item_id','locator_json','status','page_count','page_index','scroll_percent','device_id']) {
            assert.equal(after[key],before[key],key);
        }
        assert.equal(completions(),count);
        assert.ok(after.last_read_at>before.last_read_at);
        assert.equal(after.revision,before.revision+1);
        assert.equal(after.retain_outside_library,0);
        await run('open-comic');
        assert.equal(row(comic).format,'comic');
        await run('open-text');
        assert.equal(row(outside).retain_outside_library,1);
        await run('open-epub');
        assert.equal(row(epub),undefined);
        renameSync(path('pdf'),path('pdf')+'.moved');
        await run('open-pdf');
        assert.deepEqual(row(pdf),after);
        assert.deepEqual((await run('open')).viewerDraft,all);
        await run('reader');
        await run('clear-pdf');
        const cleared=await run('apply');
        assert.deepEqual(cleared.viewerSaved,[true,true,false,true]);
        assert.equal(config().viewer_paths.pdf,'');
        assert.equal(config().viewer_paths.epub,path('epub'));
        await run('cancel');
        console.log('외부 뷰어 · 네 형식의 저장·취소·제거, 누락된 앱과 책, 기존 위치 보존과 외부 기록을 확인했습니다.');
    } finally {
        write(old);
    }
}
