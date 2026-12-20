// Only the disposable catalog created by check-interop.mjs is writable.
import assert from 'node:assert/strict';
import { basename,dirname,join } from 'node:path';
import { writeFileSync } from 'node:fs';

export async function checkPreferences({run,config,source}) {
    assert.ok(basename(dirname(source)).startsWith('bm-interop-') && basename(source)==='catalog');
    const old = config();
    const write = value => writeFileSync(join(source,'config.json'),JSON.stringify(value));
    write({...old,play_sound:true,completion_sound:'Default.wav',telemetry_error_reports:true,telemetry_usage_stats:true,
        img_quality:88,customExtra:{keep:true}});
    const initial = await run('open');
    assert.ok(initial.open && initial.ready && initial.source && !initial.dirty && !initial.apply);
    assert.equal(initial.page,0);
    assert.equal(initial.choice,0);
    assert.equal((await run('up')).page,7);
    const licenses = await run('notice');
    assert.ok(licenses.expanded===0 && licenses.licenses>1);
    assert.equal((await run('escape')).expanded,null);
    await run('general');
    assert.ok((await run('sounds')).list);
    await run('down');
    const cancelled = await run('escape');
    assert.ok(cancelled.open && !cancelled.list && !cancelled.dirty);
    await run('sounds');
    await run('down');
    assert.equal((await run('enter')).choice,1);
    await run('listen');
    assert.ok(!(await run('sound')).sound);
    assert.ok(!(await run('cancel')).open);
    assert.equal(config().completion_sound,'Default.wav');
    assert.ok((await run('open')).sound);
    assert.ok(!(await run('data')).error);
    assert.ok(!(await run('platform')).error);
    assert.equal((await run('libraries')).page,2);
    assert.equal((await run('reader')).page,3);
    assert.equal((await run('voice')).page,5);
    assert.equal((await run('services')).section,0);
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
