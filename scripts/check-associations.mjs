// Only the linked visual-checks binary implements the simulated OS operations.
import assert from 'node:assert/strict';
import { basename, dirname, join } from 'node:path';
import { existsSync, mkdirSync, writeFileSync } from 'node:fs';

export async function checkAssociations({run,source,config}) {
    const dir=dirname(source);
    assert.ok(basename(dir).startsWith('bm-interop-') && basename(source)==='catalog');
    const old=config();
    const write=value=>writeFileSync(join(source,'config.json'),JSON.stringify(value));
    const app=join(dir,'pdf Reader.app');
    if (!existsSync(app)) {
        mkdirSync(join(app,'Contents/MacOS'),{recursive:true});
        writeFileSync(join(app,'Contents/Info.plist'),'mock');
    }
    const open=async()=>{
        await run('open');
        return (await run('reader')).associations;
    };
    const exec=async command=>(await run('assoc-'+command)).associations;
    write({...old,viewer_paths:{custom:'untouched'},pass_skip_meta:false});
    try {
        const initial=await open();
        assert.equal(initial.ready,true);
        assert.equal(initial.available,28);
        await run('viewhit-zip-reveal');
        await run('viewhit-zip-hover');
        assert.deepEqual((await run('viewhit-zip-down')).associations.selected, ['pdf']);
        assert.deepEqual((await run('viewhit-zip-up')).associations.selected, ['pdf','zip']);
        await run('viewhit-zip-leave');
        assert.equal((await run('tab')).form.focus, 'Body(9)');
        await exec('bottom');
        await run('viewhit-all-hover');
        await run('viewhit-all-down');
        const selected = await run('viewhit-all-up');
        assert.equal(selected.associations.selected.length,28);
        assert.equal(selected.associations.applies,0);
        await run('cancel');
        await open();
        assert.equal((await exec('missing-cb7')).available,27);
        await run('cancel');
        await open();
        assert.deepEqual(initial.selected,['pdf']);
        assert.deepEqual(initial.defaults,['pdf']);
        assert.equal((await run('tab')).form.focus,'Panel');
        // Move across every path and picker, four extension groups
        // and the commands at the bottom without invoking an OS operation.
        let last;
        for (let i=0;i<8+28+4;i++) {
            if (i===8+5) continue; // CB7 is unavailable in the simulated OS.
            last=await run('tab');
            assert.equal(last.form.focus,'Body('+i+')');
            assert.equal(last.form.visible,true,'viewer field '+i);
        }
        assert.equal(last.associations.applies,0);
        assert.deepEqual(last.associations.selected,['pdf']);
        assert.ok(last.scrollY < -100);
        const top=await run('assoc-top');
        // The settings body fills the window between the header and footer.
        assert.ok(top.scrollMax>100 && top.paneHeight>100 && top.paneHeight<=top.folders.frame[1]-100,JSON.stringify(top));
        assert.ok(top.scrollY<-100,JSON.stringify(top));
        assert.equal((await exec('all')).selected.length,27);
        assert.equal((await exec('none')).selected.length,0);
        assert.equal((await run('tab')).form.focus,'Dismiss');
        assert.equal((await run('backtab')).form.focus,'Close');
        assert.equal((await exec('cb7')).selected.length,0);
        const empty=await exec('apply');
        assert.equal(empty.applies,0);
        assert.equal(empty.error,true);
        assert.deepEqual((await exec('refresh')).selected,['pdf']);
        await exec('zip');
        const bottom=await run('assoc-bottom');
        assert.equal(bottom.associations.applies,0);
        assert.ok(Math.abs(bottom.scrollY+bottom.scrollMax)<2,JSON.stringify(bottom));
        assert.equal((await run('escape')).open,false);
        assert.deepEqual(config().viewer_paths,{custom:'untouched'});
        await open();
        await run('processing');
        await run('pass');
        await run('reader');
        await run('viewer-pdf');
        await exec('zip');
        write({...config(),viewer_paths:{pdf:'concurrent',custom:'untouched'}});
        const conflict=await run('assoc-apply');
        assert.equal(conflict.error,true);
        assert.equal(conflict.associations.applies,0);
        assert.equal(config().viewer_paths.pdf,'concurrent');
        await run('cancel');
        await open();
        await run('processing');
        await run('pass');
        await run('services');
        await run('search-catalog');
        const beforeKeys=config().api_keys;
        await run('search-google');
        await run('reader');
        await run('viewer-pdf');
        await exec('zip');
        await exec('rar');
        await exec('failure');
        await exec('bottom');
        const partial=await run('assoc-apply');
        assert.deepEqual(config().api_keys,beforeKeys);
        assert.equal((await run('services')).search.staged[1],true);
        await run('reader');
        assert.equal(partial.error,false);
        assert.equal(partial.associations.error,true);
        assert.equal(partial.associations.applies,1);
        assert.deepEqual(partial.associations.defaults,['pdf','zip']);
        assert.equal(partial.pass,true);
        assert.equal(partial.dirty,true);
        assert.equal(config().pass_skip_meta,false);
        assert.equal(config().viewer_paths.pdf,app);
        assert.equal(config().viewer_paths.custom,'untouched');
        await exec('result');
        await run('cancel');
        assert.deepEqual((await open()).selected,['pdf','zip']);
        assert.equal(config().viewer_paths.pdf,app);
        assert.equal(config().pass_skip_meta,false);
        const win=await exec('windows');
        assert.equal(win.windows,true);
        assert.deepEqual(win.defaults,['pdf']);
        assert.deepEqual(win.selected,['epub']);
        await exec('none');
        await exec('zip');
        await exec('bottom');
        const applied=(await run('assoc-apply')).associations;
        assert.equal(applied.error,false);
        assert.deepEqual(applied.registered,['pdf','zip']);
        assert.deepEqual(applied.defaults,['pdf']);
        const settings=await exec('system');
        assert.equal(settings.settings,1);
        assert.equal(settings.returning,true);
        assert.deepEqual(settings.defaults,['pdf']);
        const back=await exec('return');
        assert.equal(back.queries,settings.queries+1);
        assert.deepEqual(back.defaults,['pdf','zip']);
        await exec('none');
        const again=await exec('return');
        assert.deepEqual(again.selected,[]);
        assert.equal(again.queries,back.queries);
        const unsupported=await exec('disabled');
        assert.equal(unsupported.disabled,true);
        assert.equal((await exec('apply')).applies,1);
        await exec('mac');
        await run('cancel');
        console.log('파일 연결 · 선택, 저장 충돌, 부분 실패, 기본 앱 유지, 시스템 복귀 및 재조회 확인');
    } finally {
        write(old);
    }
}
