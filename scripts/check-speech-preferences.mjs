// Test only the linked fixture. Model installation is never started.
import assert from 'node:assert/strict';
import { basename, dirname, join } from 'node:path';
import { writeFileSync } from 'node:fs';

export async function checkSpeechPreferences({ run, source, config }) {
    assert.ok(basename(dirname(source)).startsWith('bm-interop-') && basename(source)==='catalog');
    const write=value=>writeFileSync(join(source,'config.json'),JSON.stringify(value));
    const original=config();
    const initial={ ...original, api_keys:{ ai_key:'preserved', google:'untouched', other:42 } };
    const open=async()=>{
        await run('open');
        return (await run('voice')).speech;
    };
    write(initial);
    try {
        const first=await open();
        assert.equal(first.busy,false);
        assert.deepEqual(first.present,[false,false]);
        assert.equal(first.count,first.valid ? 4 : 5);
        assert.equal((await run('tab')).form.focus,'Panel');
        assert.equal((await run('tab')).form.visible,true);
        const unknown=await run('tts-unknown');
        assert.equal(unknown.speech.unknown,true);
        assert.equal(unknown.speech.installable,false);
        const retry=await run('enter');
        assert.equal(retry.speech.unknown,false);
        assert.equal(retry.speech.confirm,null);
        assert.equal(retry.speech.valid,first.valid);
        assert.equal(retry.form.focus,'Body(0)');
        if (!first.valid) {
            assert.equal((await run('enter')).speech.confirm,false);
            assert.equal((await run('right')).speech.confirm,true);
            assert.equal((await run('escape')).speech.confirm,null);
            assert.equal((await run('enter')).speech.confirm,false);
            assert.equal((await run('enter')).speech.confirm,null);
        }
        const progress = await run('tts-progress');
        assert.equal(progress.speech.busy, true);
        assert.equal(progress.speech.count, 4);
        if (!first.valid) {
            assert.equal(progress.form.focus, 'Dialog');
            assert.equal((await run('press-tab')).form.focus, 'Dismiss');
            assert.equal((await run('press-tab')).form.focus, 'Pages');
            assert.equal((await run('press-tab')).form.focus, 'Panel');
            assert.ok((await run('press-tab')).credentialFocused);
            assert.equal((await run('press-shift-tab')).form.focus, 'Panel');
        }
        const failed = await run('tts-failed');
        assert.ok(failed.speech.installError && failed.speech.installable && !failed.speech.completionNotice);
        assert.equal((await run('tts-corrupt')).speech.installable,true);
        const installed=await run('tts-ready');
        assert.equal(installed.speech.valid,true);
        assert.equal(installed.speech.completionNotice,false);
        assert.equal(installed.speech.count,4);
        assert.equal(installed.form.focus,'Panel');
        assert.equal((await run('tab')).form.focus,'Body(0)');
        const retrying = await run('tts-progress');
        assert.equal(retrying.form.focus,'Body(0)');
        assert.equal(retrying.speech.installError, false);
        const completed = await run('tts-ready');
        assert.equal(completed.form.focus,'Body(0)');
        assert.ok(completed.speech.completionNotice && !completed.speech.installError);
        assert.ok((await run('press-enter')).credentialFocused);
        assert.ok((await run('press-pagedown')).credentialFocused);
        assert.ok((await run('press-pageup')).credentialFocused);
        const privacy = await run('privacy-hit');
        assert.equal(privacy.page, 6);
        assert.equal(privacy.credentialFocused, false);
        assert.equal((await run('press-tab')).form.focus, 'Panel');
        for (const focus of ['Body(0)', 'Body(1)', 'Body(2)', 'Close']) {
            assert.equal((await run('press-tab')).form.focus, focus);
        }
        await run('voice');
        // Leaving the page discards the simulated model status.
        assert.equal((await run('tts-ready')).speech.valid, true);
        assert.equal((await run('press-tab')).form.focus, 'Panel');
        assert.ok((await run('press-tab')).credentialFocused);
        for (let i=1;i<installed.speech.count;i++) {
            const control=await run('tab');
            assert.equal(control.form.focus,'Body('+i+')');
            assert.ok(control.form.visible);
        }
        assert.equal((await run('tts-invalid')).dirty,false);
        assert.equal((await run('tts-key')).speech.staged[0],true);
        assert.equal((await run('tts-clear')).dirty,false);
        assert.equal((await run('tts-key')).dirty,true);
        await run('cancel');
        assert.deepEqual(config(),initial);

        await open();
        await run('tts-key');
        await run('services');
        await run('search-catalog');
        await run('search-google');
        await run('voice');
        await run('tts-invalid-json');
        const invalid=await run('apply');
        assert.equal(invalid.error,true);
        assert.equal(invalid.dirty,true);
        assert.deepEqual(config(),initial);
        await run('tts-undo-json');
        const both=await run('apply');
        assert.equal(both.error,false);
        assert.equal(both.dirty,false);
        assert.deepEqual(both.speech.present,[true,false]);
        assert.equal(both.savedInputs[8],true);
        assert.equal(both.savedInputs[1],true);
        assert.equal((await run('tts-drag-key')).partialSelection,true);
        const shown = await run('tts-show-key');
        assert.equal(shown.dirty,false);
        assert.equal(shown.savedInputs[8],true);
        assert.deepEqual(shown.edits,[0,1]);
        assert.equal((await run('tts-quick-drag-key')).partialSelection,true);
        const keys={ ...initial.api_keys, tts_openai_key:'fixture-speech', google:'fixture-google' };
        assert.deepEqual(config().api_keys,keys);
        await run('services');
        await run('search-remove');
        assert.equal((await run('apply')).error,false);
        assert.deepEqual(config().api_keys,{ ...keys, google:'' });
        await run('cancel');

        assert.deepEqual((await open()).present,[true,false]);
        const cleared = await run('tts-clear');
        assert.equal(cleared.speech.staged[0],false);
        assert.equal(cleared.savedInputs[8],false);
        const restored = await run('tts-clear');
        assert.equal(restored.dirty,false);
        assert.equal(restored.savedInputs[8],true);
        await run('tts-clear');
        const changed={ ...config(), api_keys:{ ...config().api_keys,tts_openai_key:'concurrent' } };
        write(changed);
        assert.equal((await run('apply')).error,true);
        assert.deepEqual(config(),changed);
        await run('cancel');
        await open();
        await run('tts-clear');
        const clear=await run('apply');
        assert.equal(clear.error,false);
        assert.deepEqual(clear.speech.present,[false,false]);
        assert.equal(config().api_keys.tts_openai_key,'');
        await run('cancel');
    } finally {
        write(original);
    }
}
