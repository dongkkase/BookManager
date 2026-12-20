// Only the isolated test suite loads the frozen JS implementation.
import assert from 'node:assert/strict';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { compileFunction } from 'node:vm';
import * as reference from '../backup/legacy2/electron/supertonicReading.js';

if (process.argv.includes('--wave')) {
    const { createSupertonicTtsDataUrl } = await import('../backup/legacy2/electron/supertonicTts.js');
    let state = 7;
    Math.random = () => (state = (Math.imul(state, 1664525) + 1013904223) >>> 0) / 4294967296;
    const modelDir = process.env.BM_AUDIT_MODEL;
    const samples = [['M1', '안녕하세요.'], ['F1', '다음 문장도 함께 읽습니다.'], ['M4', 'We read the same book.']];
    for (const [voice, text] of samples) {
        const { dataUrl } = await createSupertonicTtsDataUrl({ text, voice, reading: {} }, { modelDir });
        writeFileSync(join(process.argv.at(-1), 'verified-' + voice + '.wav'),
            Buffer.from(dataUrl.split(',')[1], 'base64'), { flag: 'wx', mode: 0o600 });
    }
} else {
    const bindings = {
        assert, ...reference, test: (name, run) => run(),
        planSupertonicSpeech(text, options = {}, voice = 'M1') {
            const plan = reference.planSupertonicSpeech(text, options, voice);
            process.stdout.write(JSON.stringify({ text, options, voice, plan }) + '\n');
            return plan;
        },
    };
    const source = readFileSync(new URL('../backup/legacy2/electron/supertonicReading.test.js', import.meta.url), 'utf8');
    const tests = source.slice(source.indexOf('\ntest('));
    assert.ok(tests.startsWith('\ntest('));
    compileFunction(tests, Object.keys(bindings))(...Object.values(bindings));
}
