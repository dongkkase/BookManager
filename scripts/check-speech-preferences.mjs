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
        assert.equal(first.count,5);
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
        assert.equal((await run('tts-progress')).speech.busy,true);
        assert.equal((await run('tts-corrupt')).speech.installable,true);
        assert.equal((await run('tts-ready')).speech.valid,true);
        for (let i=1;i<first.count;i++) assert.ok((await run('tab')).form.visible);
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
        const keys={ ...initial.api_keys, tts_openai_key:'fixture-speech', google:'fixture-google' };
        assert.deepEqual(config().api_keys,keys);
        await run('services');
        await run('search-remove');
        assert.equal((await run('apply')).error,false);
        assert.deepEqual(config().api_keys,{ ...keys, google:'' });
        await run('cancel');

        assert.deepEqual((await open()).present,[true,false]);
        assert.equal((await run('tts-clear')).speech.staged[0],false);
        assert.equal((await run('tts-clear')).dirty,false);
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
