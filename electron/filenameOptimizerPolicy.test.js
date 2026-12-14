import assert from 'node:assert/strict';
import test from 'node:test';
import {
    filenameExtension,
    filenameKey,
    suggestFilename,
    validateFilename,
} from './filenameOptimizer/policy.js';

test('현대 한글 전체의 표준 분해형과 받침만 분리된 음절을 조합한다', () => {
    for (let code = 0xac00; code <= 0xd7a3; code += 1) {
        const syllable = String.fromCharCode(code);
        const raw = syllable.normalize('NFD');
        const expected = { newName: syllable + '.txt', reason: 'nfc', review: false };
        assert.deepEqual(suggestFilename(raw + '.txt'), expected);
        if (raw.length === 3) {
            assert.deepEqual(suggestFilename(raw.slice(0, 2).normalize('NFC') + raw[2] + '.txt'), expected);
        }
    }
});

test('호환 자모의 받침과 다음 초성을 구분하고 공백과 기호를 보존한다', () => {
    const name = '[Ａ①] ㄴㅏ  ㅎㅗㄴㅈㅏ ㅅㅏㄴㄷㅏ 001화 (完).CbZ';
    const expected = '[Ａ①] 나  혼자 산다 001화 (完).CbZ';
    assert.deepEqual(suggestFilename(name), { newName: expected, reason: 'jamo', review: false });
    assert.equal(suggestFilename(expected), null);
    assert.equal(suggestFilename('ㅎㅏㄴㄱㅡㄹ ㅋㅋ ㅠㅠ')?.newName, '한글 ㅋㅋ ㅠㅠ');
});

test('복합 모음과 겹받침은 자모 한 글자 또는 두 글자로 표현할 수 있다', () => {
    for (const [run, expected] of [
        ['ㄱㅗㅏㅈㅏ', '과자'], ['ㄱㅘㅈㅏ', '과자'], ['ㄷㅗㅐㅈㅣ', '돼지'],
        ['ㅅㅟㅇㅝ', '쉬워'], ['ㅇㅡㅣㅇㅝㄴ', '의원'], ['ㄲㅗㅊ', '꽃'],
        ['ㄷㅏㄺ', '닭'], ['ㄷㅏㄹㄱ', '닭'], ['ㅇㅣㄹㄱㅇㅓ', '읽어'],
        ['ㅇㅣㄹㄱㅣ', '일기'], ['ㅇㅓㅂㅅㄷㅏ', '없다'], ['ㄱㅏㅂㅅㅣㄷㅏ', '갑시다'],
    ]) {
        assert.equal(suggestFilename(run + '.txt')?.newName, expected + '.txt', run);
    }
});

test('분해형과 호환 자모 옵션은 독립적이며 다른 언어와 확장자는 유지한다', () => {
    const raw = '한글'.normalize('NFD');
    const prefix = 'e\u0301 か\u3099 ';
    const name = prefix + raw + 'ㅎㅏㄴㄱㅡㄹ.ㄴㅏ';
    assert.deepEqual(suggestFilename(name), {
        newName: prefix + '한글한글.ㄴㅏ', reason: 'both', review: false,
    });
    assert.deepEqual(suggestFilename(name, { nfc: false }), {
        newName: prefix + raw + '한글.ㄴㅏ', reason: 'jamo', review: false,
    });
    assert.deepEqual(suggestFilename(name, { jamo: false }), {
        newName: prefix + '한글ㅎㅏㄴㄱㅡㄹ.ㄴㅏ', reason: 'nfc', review: false,
    });
    assert.equal(suggestFilename(name, { nfc: false, jamo: false }), null);
});

test('독립 자모와 불완전한 묶음을 억지로 붙이지 않고 모호한 후보는 확인 대상으로 둔다', () => {
    for (const stem of ['ㅋㅋ', 'ㅠㅠ', 'ㄱㄴㄷ', 'ㄴ ㅏ', 'ㄱㅏㅋㅋ', 'ㅎㅏㄴㄱ', 'ㄱㅏ\u11a8', '정상']) {
        assert.equal(suggestFilename(stem + '.txt'), null, stem);
    }
    assert.deepEqual(suggestFilename('ㄴㅏ.txt'), { newName: '나.txt', reason: 'jamo', review: true });
    assert.equal(suggestFilename('ㄱㅏㄱㄱㅏ.txt')?.review, true);
    assert.deepEqual(suggestFilename('ㅎㅏㄴㄱㅡㄹ ㄴㅏㄷㄹ.txt'), {
        newName: '한글 ㄴㅏㄷㄹ.txt', reason: 'jamo', review: true,
    });
});

test('이름 비교만 NFC와 소문자로 통일하고 확장자는 원본 그대로 구분한다', () => {
    assert.equal(filenameKey('한글.CBZ'.normalize('NFD')), filenameKey('한글.cbz'));
    assert.notEqual(filenameKey('한글.cbz'), filenameKey('ㅎㅏㄴㄱㅡㄹ.cbz'));
    assert.equal(filenameExtension('name.bak.TXT'), '.TXT');
    for (const name of ['.hidden', 'noExtension', 'trailing.', '..', '', null]) {
        assert.equal(filenameExtension(name), '');
    }
    assert.ok(validateFilename('원본.bak.TXT', '새 이름.TXT'));
    assert.ok(validateFilename('원본', '사본'));
    assert.equal(validateFilename('원본.TXT', '원본.txt'), false);
    assert.equal(validateFilename('원본.txt', '원본.txt.exe'), false);
    assert.equal(validateFilename('원본.txt', '원본'), false);
    assert.equal(validateFilename('원본', '원본.txt'), false);
});

test('경로, 예약 장치명과 파일명으로 사용할 수 없는 문자를 거부한다', () => {
    for (const name of ['../ㄴㅏ.txt', '..\\ㄴㅏ.txt', '/tmp/ㄴㅏ.txt', 'ㄴㅏ\0.txt', null, {}, '', '.', '..']) {
        assert.equal(suggestFilename(name), null);
        assert.equal(validateFilename(name, '나.txt'), false);
    }
    for (const stem of [
        '../a', '..\\a', 'D:\\a', 'C:stream', 'a/b', 'a\\b', 'a\0b', 'line\nbreak', 'a\ud800',
        'a<', 'a>', 'a?', 'a*', 'a|', '"a"', ' ', 'aux', 'NUL', 'CoN .old', 'PRN', 'conin$',
        'conout$', 'COM1', 'com²', 'LPT9', 'lpt³', 'a'.repeat(252),
    ]) {
        assert.equal(validateFilename('원본.txt', stem + '.txt'), false, stem);
    }
    assert.equal(validateFilename('원본', '새 이름.'), false);
    assert.equal(validateFilename('원본', '새 이름 '), false);
    assert.ok(validateFilename('원본.txt', 'console COM10 𠮷.txt'));
});
