import assert from 'node:assert/strict';
import test from 'node:test';
import { fontFamilyForConfig, fontVarsForConfig } from './fontPolicy.js';

test('Default 폰트는 Noto Sans KR과 플랫폼 fallback을 제공한다', () => {
    const family = fontFamilyForConfig('Default');
    assert.ok(family.indexOf('Noto Sans KR') < family.indexOf('Jua'));
    assert.match(family, /Malgun Gothic/);
    assert.match(family, /Segoe UI/);
    assert.match(family, /Yu Gothic UI/);
});

test('폰트 배율은 80%부터 155%까지 제한하고 공통 크기에 적용한다', () => {
    assert.equal(fontVarsForConfig({ font_scale: 50 })['--font-scale'], '0.8');
    assert.equal(fontVarsForConfig({ font_scale: 100 })['--font-base'], '13px');
    assert.equal(fontVarsForConfig({ font_scale: 155 })['--font-2xl'], '31px');
    assert.equal(fontVarsForConfig({ font_scale: 155 })['--control-height'], '43px');
    assert.equal(fontVarsForConfig({ font_scale: 155 })['--checkbox-size'], '23px');
    assert.equal(fontVarsForConfig({ font_scale: 200 })['--font-scale'], '1.55');
});

test('잘못된 이전 배율로 시작해도 컨트롤과 가상 행은 유한한 치수다', () => {
    for (const font_scale of [undefined, 'broken', NaN, Infinity, -100, null]) {
        assert.deepEqual(fontVarsForConfig({ font_scale }), fontVarsForConfig());
    }
    assert.equal(fontVarsForConfig({ font_scale: '80' })['--table-cell-y'], '5px');
    assert.equal(fontVarsForConfig({ font_scale: '155' })['--table-cell-y'], '9px');
});
