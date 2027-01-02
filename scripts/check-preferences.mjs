// Only the disposable catalog created by check-interop.mjs is writable.
import assert from 'node:assert/strict';
import { basename,dirname,join } from 'node:path';
import { copyFileSync,existsSync,readFileSync,readdirSync,writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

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

async function checkCustomMedia({run,config,source}) {
    const temp = dirname(source);
    assert.ok(basename(temp).startsWith('bm-interop-') && basename(source) === 'catalog');
    const assets = fileURLToPath(new URL('../assets/', import.meta.url));
    for (const [file, original] of [['자유 그림.gif','working.gif'], ['표지.png','app.png'],
        ['알림.wav','comic-click.wav'], ['Default.wav','comic-click.wav']]) {
        copyFileSync(join(assets, original), join(temp, file));
    }
    writeFileSync(join(temp, 'broken.gif'), 'invalid');
    const old = config();
    const images = join(source, 'loading-images');
    const sounds = join(source, 'notification-sounds');
    const write = value => writeFileSync(join(source, 'config.json'), JSON.stringify(value));
    const tab = async count => {
        let result;
        for (let i=0; i<count; i++) result = await run('press-tab');
        return result.form.focus;
    };
    try {
        write({...old, language: 'ko', font_scale: 100, play_sound: true, completion_sound: 'Default.wav'});
        const defaults = (await run('open')).media;
        assert.deepEqual(defaults.loading, {index:0,count:1,name:'레인보우캣'});
        assert.deepEqual(defaults.chime, {index:0,count:15,name:'Default'});
        const invalid = await run('upload-invalid');
        assert.ok(invalid.media.invalid && !invalid.dirty);
        assert.equal((await run('upload-image')).media.loading.name, '자유 그림.gif');
        assert.equal((await run('upload-sound')).media.chime.name, '알림.wav');
        await run('cancel');
        assert.deepEqual(readdirSync(images), []);
        assert.deepEqual(readdirSync(sounds), []);

        await run('open');
        assert.equal(await tab(10), 'Body(6)');
        assert.deepEqual((await run('drop-sounds')).media.chime, {index:16,count:17,name:'Default.wav'});
        assert.equal(await tab(1), 'Body(7)');
        await run('press-space');
        const last = await run('press-end');
        assert.equal(last.form.selection, 16);
        const heard = await run('preview-previous');
        assert.equal(heard.audition, 15);
        assert.deepEqual(heard.media, last.media);
        assert.ok(heard.list && heard.form.selection === 16);
        assert.equal((await run('preview-previous')).audition, null);
        assert.equal((await run('press-shift-space')).audition, 16);
        await run('press-home');
        const builtin = await run('preview-first');
        assert.equal(builtin.audition, 0);
        assert.ok(builtin.list && builtin.form.selection === 0);
        assert.deepEqual(builtin.media, last.media);
        assert.equal((await run('press-escape')).audition, null);
        await run('press-space');
        await run('press-end');
        const removed = await run('remove-last');
        assert.ok(removed.list && removed.media.chime.count === 16 && removed.media.chime.index === 0);
        assert.equal((await run('press-enter')).media.chime.name, '알림.wav');
        assert.equal(await tab(1), 'Body(8)');
        assert.deepEqual((await run('click-shuffle')).media.random, [false,true]);
        assert.deepEqual((await run('press-space')).media.random, [false,false]);
        assert.equal(await tab(4), 'Body(12)');
        // A failed batch must not keep the valid first image or undo an
        // earlier audio selection. Retrying the same paths should work.
        writeFileSync(join(temp, '표지.png'), 'invalid');
        const incomplete = await run('drop-images');
        assert.ok(incomplete.media.invalid && incomplete.media.loading.count === 1);
        assert.equal(incomplete.media.chime.name, '알림.wav');
        assert.deepEqual(readdirSync(images), []);
        copyFileSync(join(assets, 'app.png'), join(temp, '표지.png'));
        assert.deepEqual((await run('drop-images')).media.loading, {index:2,count:3,name:'표지.png'});
        assert.equal(await tab(1), 'Body(13)');
        await run('press-space');
        const gallery = await run('press-end');
        assert.ok(gallery.form.choiceHeight >= 3 * 58);
        assert.deepEqual((await run('press-up')).media, gallery.media);
        await run('press-end');
        const popped = await run('remove-last');
        assert.ok(popped.list && popped.media.loading.count === 2 && popped.media.loading.index === 0);
        await run('press-home');
        assert.equal((await run('press-delete')).media.loading.count, 2);
        await run('press-end');
        assert.equal((await run('press-enter')).media.loading.name, '자유 그림.gif');
        assert.equal(await tab(1), 'Body(14)');
        assert.deepEqual((await run('click-shuffle')).media.random, [true,false]);
        const applied = await run('apply');
        assert.ok(!applied.error && !applied.dirty);
        const saved = config();
        assert.ok(saved.loading_images.random && !saved.completion_sounds.random);
        assert.equal(saved.completion_sound, 'Default.wav');
        const image = join(images, saved.loading_images.selected);
        const sound = join(sounds, saved.completion_sounds.selected);
        assert.ok(readFileSync(image).equals(readFileSync(join(temp,'자유 그림.gif'))));
        assert.ok(readFileSync(sound).equals(readFileSync(join(temp,'알림.wav'))));

        await run('cancel');
        assert.deepEqual((await run('open')).media, applied.media);
        assert.deepEqual((await run('shuffle-sounds')).media.random, [true,true]);
        assert.deepEqual((await run('shuffle-images')).media.random, [false,true]);
        await run('sounds');
        assert.equal((await run('press-backspace')).media.chime.count, 15);
        await run('escape');
        await run('loading-images');
        assert.equal((await run('press-delete')).media.loading.count, 1);
        await run('cancel');
        assert.ok(existsSync(image) && existsSync(sound));
        assert.deepEqual((await run('open')).media, applied.media);

        // A competing edit can reject Apply. Reload must restore both the
        // removed entry and its file, and discard the uncommitted upload.
        await run('sounds');
        await run('press-backspace');
        await run('escape');
        await run('upload-image');
        assert.equal(readdirSync(images).length, 2);
        write({...saved, completion_sounds: {...saved.completion_sounds, random: true}});
        const conflict = await run('apply');
        assert.ok(conflict.error && conflict.dirty && existsSync(sound));
        const restored = await run('read');
        assert.deepEqual(restored.media, {...applied.media, random: [true,true]});
        assert.deepEqual(readdirSync(images), [saved.loading_images.selected]);
        assert.ok(readFileSync(sound).equals(readFileSync(join(temp,'알림.wav'))));
        const muted = await run('sound');
        assert.equal(muted.media.actions, 17);
        assert.deepEqual(muted.media.random, [true,true]);
        await run('sound');
        await run('sounds');
        await run('press-backspace');
        await run('escape');
        await run('loading-images');
        await run('press-delete');
        await run('escape');
        const cleared = await run('apply');
        assert.ok(!cleared.dirty && !cleared.error);
        assert.deepEqual(cleared.media.chime, defaults.chime);
        assert.deepEqual(cleared.media.loading, defaults.loading);
        assert.deepEqual(readdirSync(images), []);
        assert.deepEqual(readdirSync(sounds), []);
        assert.ok(existsSync(join(temp,'자유 그림.gif')) && existsSync(join(temp,'알림.wav')));
        await run('cancel');
    } finally {
        write(old);
    }
}

export async function checkPreferences({run,config,source}) {
    await checkCustomMedia({run,config,source});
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
    const draggedScale = await run('drag-choices');
    assert.equal(draggedScale.form.choiceY, draggedScale.form.choiceMax);
    assert.equal(draggedScale.form.selection, 0);
    assert.equal(draggedScale.draftScale, initial.draftScale);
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
    const lastGeneral = initial.media.actions - 1;
    assert.equal(lastGeneral, 19);
    for (let i=1;i<=lastGeneral;i++) {
        const item = await run('press-tab');
        assert.equal(item.form.focus,'Body('+i+')');
        assert.ok(item.form.visible,'general preference '+i);
        if (i===4) {
            const muted = await run('press-space');
            assert.ok(!muted.comicSound && muted.sound && muted.dirty);
            assert.ok((await run('press-space')).comicSound);
        }
        if (i===lastGeneral && item.scrollMax>item.paneHeight*0.2) {
            assert.equal(item.scrollY,-item.scrollMax);
        }
    }
    for (let i=lastGeneral-1;i>=0;i--) {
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
