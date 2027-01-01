// Only the disposable catalog created by check-interop.mjs is writable.
import assert from 'node:assert/strict';
import { basename,dirname,join } from 'node:path';
import { writeFileSync } from 'node:fs';

export async function checkMotion({run,config,source}) {
    assert.ok(basename(dirname(source)).startsWith('bm-interop-') && basename(source)==='catalog');
    const old=config();
    const write=value=>writeFileSync(join(source,'config.json'),JSON.stringify(value));
    write({...old,motion_preference:'full'});
    try {
        const initial=await run('open');
        assert.deepEqual(initial.motion,{saved:'full',draft:'full',running:'full',local:false});
        assert.ok((await run('motion')).list);
        await run('end');
        const draft=await run('enter');
        assert.deepEqual(draft.motion,{...initial.motion,draft:'reduced'});
        assert.equal((await run('cancel')).motion.running,'full');
        assert.equal(config().motion_preference,'full');
        await run('open');
        await run('motion-reduced');
        const edited=await run('motion-race');
        assert.deepEqual(edited.motion,{saved:'reduced',draft:'system',running:'reduced',local:false});
        assert.ok(edited.dirty && edited.apply);
        assert.equal(config().motion_preference,'reduced');
        await run('cancel');
        const reopened=await run('open');
        assert.equal(reopened.motion.draft,'reduced');
        await run('motion');
        await run('home');
        assert.equal((await run('enter')).motion.draft,'system');
        write({...config(),motion_preference:'full'});
        const conflict=await run('apply');
        assert.ok(conflict.error && conflict.dirty);
        assert.equal(conflict.motion.running,'reduced');
        assert.equal(config().motion_preference,'full');
        assert.deepEqual((await run('read')).motion,initial.motion);
        await run('cancel');
        const quick=await run('motion-system');
        assert.ok(!quick.open && !quick.error);
        assert.deepEqual(quick.motion,{saved:'system',draft:'system',running:'system',local:false});
        assert.equal(config().motion_preference,'system');
        assert.deepEqual((await run('motion-full')).motion,initial.motion);
        assert.equal(config().motion_preference,'full');
    } finally {
        write(old);
    }
    console.log('애니메이션 · 적용·취소, 동시 변경, 저장 중 재편집과 빠른 설정을 확인했습니다.');
}

export async function checkPreferences({run,config,source}) {
    await checkMotion({run,config,source});
    assert.ok(basename(dirname(source)).startsWith('bm-interop-') && basename(source)==='catalog');
    const old = config();
    const write = value => writeFileSync(join(source,'config.json'),JSON.stringify(value));
    write({...old,play_sound:true,comic_button_sound:true,completion_sound:'Default.wav',telemetry_error_reports:true,telemetry_usage_stats:true,
        img_quality:88,customExtra:{keep:true}});
    const initial = await run('open');
    assert.ok(initial.open && initial.ready && initial.source && !initial.dirty && !initial.apply);
    assert.equal(initial.page,0);
    assert.equal(initial.choice,0);
    assert.equal(initial.form.focus,'Dialog');
    assert.equal((await run('tab')).form.focus,'Dismiss');
    assert.equal((await run('backtab')).form.focus,'Close');
    assert.equal((await run('tab')).form.focus,'Dismiss');
    assert.equal((await run('tab')).form.focus,'Pages');
    assert.equal((await run('space')).form.focus,'Pages');
    assert.equal((await run('tab')).form.focus,'Panel');
    assert.equal((await run('tab')).form.focus,'Body(0)');
    assert.ok((await run('enter')).list);
    assert.equal((await run('e')).form.selection,1);
    const escaped = await run('escape');
    assert.ok(!escaped.list && !escaped.dirty);
    assert.ok((await run('press-alt-down')).list);
    assert.equal((await run('press-end')).form.selection, 2);
    assert.equal((await run('press-right')).form.selection, 2);
    const font = await run('press-tab');
    assert.ok(!font.list && !font.dirty && font.draftLang === initial.draftLang);
    assert.equal(font.form.focus, 'Body(1)');
    assert.equal((await run('press-tab')).form.focus, 'Body(2)');
    const scale = await run('press-f4');
    assert.ok(scale.list && scale.form.choiceMax > 0);
    assert.equal((await run('press-home')).form.selection, 0);
    assert.equal((await run('press-pagedown')).form.selection, 8);
    const lastScale = await run('press-end');
    assert.equal(lastScale.form.selection, 15);
    assert.ok(lastScale.form.choiceY > 0 && lastScale.form.choiceMax - lastScale.form.choiceY <= 6);
    assert.equal(lastScale.draftScale, initial.draftScale);
    assert.equal((await run('press-pageup')).form.selection, 7);
    const cancelledScale = await run('press-alt-up');
    assert.ok(!cancelledScale.list && !cancelledScale.dirty);
    await run('press-shift-tab');
    assert.equal((await run('press-shift-tab')).form.focus, 'Body(0)');
    for (let i=1;i<=7;i++) {
        const item = await run('press-tab');
        assert.equal(item.form.focus,'Body('+i+')');
        assert.ok(item.form.visible,'general preference '+i);
        if (i===4) {
            const muted = await run('press-space');
            assert.ok(!muted.comicSound && muted.sound && muted.dirty);
            assert.ok((await run('press-space')).comicSound);
        }
        if (i===7 && item.scrollMax>item.paneHeight*0.2) {
            assert.equal(item.scrollY,-item.scrollMax);
        }
    }
    for (let i=6;i>=0;i--) {
        const item = await run('press-shift-tab');
        assert.equal(item.form.focus,'Body('+i+')');
        assert.ok(item.form.visible,'previous general preference '+i);
    }
    assert.equal((await run('backtab')).form.focus,'Panel');
    assert.equal((await run('backtab')).form.focus,'Pages');
    assert.equal((await run('up')).page,7);
    const licenses = await run('notice');
    assert.ok(licenses.expanded===0 && licenses.licenses>1);
    assert.equal((await run('notice-word')).noticeWord,true);
    assert.equal((await run('notice-all')).noticeFull,true);
    assert.equal((await run('notice-copy')).noticeFull,true);
    const page = await run('press-pagedown');
    const overlap = Math.min(40, licenses.paneHeight / 8);
    assert.equal(page.scrollY, -Math.min(licenses.scrollMax, Math.floor(licenses.paneHeight - overlap)));
    assert.equal(page.form.focus, 'Body(0)');
    assert.equal((await run('press-home')).scrollY, 0);
    assert.ok((await run('tab')).form.visible);
    const next = await run('press-tab');
    const expanded = await run('press-space');
    assert.deepEqual(expanded.notices, [0, 2]);
    assert.equal(expanded.scrollY, next.scrollY);
    await run('press-space');
    await run('press-shift-tab');
    assert.deepEqual((await run('enter')).notices,[0,1]);
    assert.deepEqual((await run('space')).notices,[0]);
    assert.ok(!(await run('escape')).open);
    assert.equal((await run('open')).expanded,null);
    await run('general');
    assert.ok((await run('sounds')).list);
    await run('down');
    const cancelled = await run('escape');
    assert.ok(cancelled.open && !cancelled.list && !cancelled.dirty);
    await run('sounds');
    await run('down');
    assert.equal((await run('enter')).choice,1);
    assert.ok((await run('sounds')).list);
    assert.equal((await run('enter')).choice,1);
    assert.ok(!(await run('sound')).sound);
    assert.ok(!(await run('sounds')).list);
    assert.ok(!(await run('cancel')).open);
    assert.equal(config().completion_sound,'Default.wav');
    assert.ok((await run('open')).sound);
    assert.ok(!(await run('data')).error);
    assert.ok(!(await run('platform')).error);
    assert.equal((await run('libraries')).page,2);
    assert.equal((await run('reader')).page,3);
    assert.equal((await run('voice')).page,5);
    await run('processing');
    assert.equal((await run('press-tab')).form.focus, 'Panel');
    const processingBottom = await run('press-end');
    assert.equal((await run('press-shift-tab')).form.focus, 'Pages');
    assert.equal((await run('press-space')).scrollY, processingBottom.scrollY);
    assert.equal((await run('press-enter')).scrollY, processingBottom.scrollY);
    assert.equal((await run('services')).section,0);
    assert.equal((await run('press-tab')).form.focus, 'Sections');
    assert.equal((await run('press-right')).section, 1);
    assert.equal((await run('press-tab')).form.focus, 'Panel');
    const providerBottom = await run('press-end');
    assert.ok(providerBottom.scrollY < 0);
    assert.equal((await run('press-shift-tab')).form.focus, 'Sections');
    assert.equal((await run('press-enter')).scrollY, providerBottom.scrollY);
    assert.equal((await run('press-shift-tab')).form.focus, 'Pages');
    const api = await run('press-enter');
    assert.equal(api.section, 0);
    assert.equal(api.scrollY, 0);
    await run('tab');
    assert.equal((await run('end')).section,5);
    assert.equal((await run('up')).section,4);
    await run('privacy');
    assert.ok(!(await run('reports')).reports);
    write({...config(),customExtra:{keep:'other editor'}});
    const race = await run('race');
    assert.ok(race.apply && !race.usage && !race.reports && !race.error);
    assert.equal(config().telemetry_error_reports,false);
    assert.equal(config().telemetry_usage_stats,true);
    const applied = await run('apply');
    assert.ok(applied.open && !applied.error && !applied.dirty && !applied.apply);
    assert.equal(config().telemetry_usage_stats,false);
    assert.equal(config().customExtra.keep,'other editor');
    assert.equal((await run('processing')).quality,88);
    assert.equal((await run('quality')).quality,87);
    write({...config(),img_quality:92});
    let conflict = await run('apply');
    if (conflict.reset===false) {
        await run('right');
        conflict = await run('enter');
    }
    assert.ok(conflict.error && conflict.dirty && conflict.quality===87);
    assert.equal(config().img_quality,92);
    const reload = await run('read');
    assert.ok(reload.ready && !reload.dirty && !reload.error && reload.quality===92);
    await run('scroll');
    await run('general');
    assert.ok(!(await run('escape')).open);
    write(old);
    console.log('환경 설정 · 8개 탭, 소리 선택 취소, 고지 펼침, 저장 중 재편집과 다른 창의 변경 보존을 확인했습니다.');
}
