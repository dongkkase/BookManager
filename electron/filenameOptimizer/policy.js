const INITIALS = 'ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ';
const VOWELS = 'ㅏㅐㅑㅒㅓㅔㅕㅖㅗㅘㅙㅚㅛㅜㅝㅞㅟㅠㅡㅢㅣ';
const FINALS = ' ㄱㄲㄳㄴㄵㄶㄷㄹㄺㄻㄼㄽㄾㄿㅀㅁㅂㅄㅅㅆㅇㅈㅊㅋㅌㅍㅎ';
const VOWEL_PAIRS = {
    ㅗㅏ: 'ㅘ', ㅗㅐ: 'ㅙ', ㅗㅣ: 'ㅚ', ㅜㅓ: 'ㅝ', ㅜㅔ: 'ㅞ', ㅜㅣ: 'ㅟ', ㅡㅣ: 'ㅢ',
};
const FINAL_PAIRS = {
    ㄱㅅ: 'ㄳ', ㄴㅈ: 'ㄵ', ㄴㅎ: 'ㄶ', ㄹㄱ: 'ㄺ', ㄹㅁ: 'ㄻ', ㄹㅂ: 'ㄼ',
    ㄹㅅ: 'ㄽ', ㄹㅌ: 'ㄾ', ㄹㅍ: 'ㄿ', ㄹㅎ: 'ㅀ', ㅂㅅ: 'ㅄ',
};

function composeJamo(run) {
    let result = '';
    let index = 0;
    while (index < run.length) {
        const initial = INITIALS.indexOf(run[index++]);
        const vowelPair = VOWEL_PAIRS[run.slice(index, index + 2)];
        const vowel = VOWELS.indexOf(vowelPair || run[index]);
        // 일부만 조합하면 남겨야 할 자음을 앞 음절의 받침으로 오인할 수 있다.
        if (initial < 0 || vowel < 0) return run;
        index += vowelPair ? 2 : 1;

        let final = 0;
        // 뒤에 모음이 이어지는 자음은 다음 음절의 초성으로 남긴다.
        if (FINALS.includes(run[index]) && !VOWELS.includes(run[index + 1])) {
            const finalPair = !VOWELS.includes(run[index + 2]) && FINAL_PAIRS[run.slice(index, index + 2)];
            final = FINALS.indexOf(finalPair || run[index]);
            index += finalPair ? 2 : 1;
        }
        result += String.fromCharCode(0xac00 + (initial * VOWELS.length + vowel) * FINALS.length + final);
    }
    return result;
}

function isBasename(name) {
    return typeof name === 'string' && name.length > 0 && name !== '.' && name !== '..' && !/[\\/\0]/u.test(name);
}

export function filenameExtension(name) {
    if (!isBasename(name)) return '';
    const dot = name.lastIndexOf('.');
    return dot > 0 && dot < name.length - 1 ? name.slice(dot) : '';
}

export function filenameKey(name) {
    return name.normalize('NFC').toLowerCase();
}

export function validateFilename(original, newName) {
    if (!isBasename(original) || !isBasename(newName) || newName.length > 255) return false;
    if (/[<>:"|?*\x00-\x1f\x7f\ud800-\udfff]/u.test(newName) || /[. ]$/u.test(newName)) return false;
    const device = newName.split('.', 1)[0].trimEnd();
    if (/^(?:con|prn|aux|nul|conin\$|conout\$|com[1-9¹²³]|lpt[1-9¹²³])$/iu.test(device)) return false;
    const extension = filenameExtension(original);
    return filenameExtension(newName) === extension && newName.slice(0, newName.length - extension.length).trim() !== '';
}

export function suggestFilename(name, { nfc = true, jamo = true } = {}) {
    if (!isBasename(name)) return null;
    const extension = filenameExtension(name);
    const stem = name.slice(0, name.length - extension.length);
    // 파일명 전체를 정규화하면 외국어의 결합 문자나 호환 기호도 바뀐다.
    const normalized = nfc
        ? stem.replace(/[\u1100-\u1112][\u1161-\u1175][\u11a8-\u11c2]?|[가-힣][\u11a8-\u11c2]/gu, part => part.normalize('NFC'))
        : stem;
    let syllables = 0;
    let uncertain = false;
    // 호환 자모에 표준 종성만 붙은 불완전한 묶음은 통째로 남긴다.
    const composed = jamo ? normalized.replace(/[ㄱ-ㅣ]+[\u11a8-\u11c2]*/gu, run => {
        const result = composeJamo(run);
        if (result !== run) {
            syllables += result.length;
            // 연속 자음은 받침과 초성 또는 하나의 된소리로 읽힐 수 있다.
            if (/([ㄱㄷㅂㅅㅈ])\1[ㅏ-ㅣ]/u.test(run)) uncertain = true;
        } else if (/[ㄱ-ㅎ]/u.test(run) && /[ㅏ-ㅣ]/u.test(run)) {
            uncertain = true;
        }
        return result;
    }) : normalized;
    if (composed === stem) return null;
    return {
        newName: composed + extension,
        reason: normalized === stem ? 'jamo' : syllables ? 'both' : 'nfc',
        review: syllables === 1 || uncertain,
    };
}
