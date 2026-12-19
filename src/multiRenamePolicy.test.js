import assert from 'node:assert/strict';
import test from 'node:test';
import {
    buildRenameMap,
    folderNameRenamePattern,
    inferRenamePattern,
    normalPatternToRegex,
    normalReplacementToRegex,
    padNumbers,
    previewRegexRenames,
    previewRename,
    regexPatternToNormal,
    regexReplacementToNormal,
    renameFileFolderName,
    resolveRenamePreviewConflicts,
} from './multiRenamePolicy.js';

test('공통 접두·접미사를 기준으로 %1 패턴을 추론한다', () => {
    assert.deepEqual(inferRenamePattern(['Book 1 Final.cbz', 'Book 2 Final.cbz']), {
        oldPattern: 'Book %1 Final.cbz',
        newPattern: 'Book %1 Final.cbz',
    });
});

test('여러 가변 숫자 토큰을 %1, %2 순서로 추론한다', () => {
    assert.deepEqual(inferRenamePattern(['Book 1 Chapter 2.cbz', 'Book 3 Chapter 4.cbz']), {
        oldPattern: 'Book %1 Chapter %2.cbz',
        newPattern: 'Book %1 Chapter %2.cbz',
    });
});

test('원본 권명에 괄호가 섞여 있어도 확장자를 보존해 새 형식을 적용한다', () => {
    const names = [
        '이토 준지 걸작집 1권 토미에 (상).zip',
        '이토 준지 걸작집 2권 토미에 (하).zip',
        '이토 준지 걸작집 6권 뒷골목.zip',
        '이토 준지 걸작집 11권 괴담 (완결).zip',
    ];
    for (const normalization of ['NFC', 'NFD']) {
        const originalNames = names.map(name => name.normalize(normalization));
        const inferred = inferRenamePattern(originalNames);
        assert.equal(inferred.oldPattern, '이토 준지 걸작집 %1권 %2.zip'.normalize(normalization));
        const newPattern = inferred.newPattern.replace(
            '이토 준지'.normalize(normalization),
            '이토준지'.normalize(normalization),
        );
        for (const name of originalNames) {
            const row = previewRename({ name, path: `/books/${name}` }, { ...inferred, newPattern });
            assert.equal(row.newName, name.replace(
                '이토 준지'.normalize(normalization),
                '이토준지'.normalize(normalization),
            ));
            assert.equal(row.status, 'ok');
            assert.equal(row.targetPath, `/books/${row.newName}`);
        }
    }
});

test('일반 패턴과 정규식 치환 형식을 상호 변환한다', () => {
    assert.equal(normalPatternToRegex('Book %1').source, '^Book (.*?)$');
    assert.equal(normalReplacementToRegex('%1 New'), '\\1 New');
    assert.equal(regexPatternToNormal('Book (.*?) (\\d+)'), 'Book %1 %2');
    assert.equal(regexReplacementToNormal('\\1 New'), '%1 New');
});

test('정규식 전환은 끝의 변수와 순서가 바뀐 변수·와일드카드·리터럴의 변경 범위를 유지한다', () => {
    const file = { name: 'Book 12.cbz', path: '/books/Book 12.cbz' };
    for (const [oldPattern, newPattern, expected] of [
        ['Book %1', '%1 Volume', '12 Volume.cbz'],
        ['%1', 'X%1', 'XBook 12.cbz'],
        ['%2 %1', '%1 %2', '12 Book.cbz'],
        ['%1 %2', '%2 %1', '12 Book.cbz'],
        ['Book *.cbz', '새 제목.cbz', '새 제목.cbz'],
        ['B??k %1.cbz', '책 %1.cbz', '책 12.cbz'],
        ['ook', 'OOK', 'BOOK 12.cbz'],
        ['Book %1.cbz', '$1 %1.cbz', '$1 12.cbz'],
    ]) {
        const { source, variables } = normalPatternToRegex(oldPattern);
        const converted = { regexMode: true, oldPattern: source, newPattern: normalReplacementToRegex(newPattern, variables) };
        assert.equal(previewRename(file, { oldPattern, newPattern }).newName, expected);
        assert.equal(previewRegexRenames([file], converted)[0].newName, expected);
    }
});

test('이름 바꾸기 정규식은 확장자 그룹·대소문자·유니코드와 캡처를 처리한다', () => {
    const file = name => ({ name, path: '/books/' + name });
    const rename = (name, oldPattern, newPattern, caseSensitive = false) =>
        previewRename(file(name), { regexMode: true, oldPattern, newPattern, caseSensitive });
    assert.equal(rename('제12장.cbz', '^제(\\d+)장$', '제\\1권').newName, '제12권.cbz');
    assert.equal(rename('제12장.cbz', '^제(\\d+)장$', '제$1권.cbz').newName, '제12권.cbz');
    assert.equal(rename('제12장.CBZ', '^(.*)\\.(cbz|zip)$', '\\1 - \\2.rar').newName, '제12장 - CBZ.rar');
    assert.equal(rename('책.CBZ', '\\.(cbz|zip)$', '.rar', true).newName, '책.CBZ');
    assert.equal(rename('책.zip', '\\.(cbz|zip)$', '.cbz').newName, '책.cbz');
    assert.equal(rename('책장😀.zip', '^(?<title>\\p{L}+).$', '$<title>').newName, '책장.zip');
    assert.equal(rename('책장😀.zip', '😀', '').newName, '책장.zip');
    assert.equal(rename('a1 b2.zip', '\\d', '0').newName, 'a0 b0.zip');
    assert.equal(rename('제1장.cbz', '(', '').status, 'invalid');
    assert.equal(rename('제1장.cbz', '(\\d+)', '\\2').status, 'invalid');
    assert.equal(rename('책.cbz', '^.*\\.cbz$', '').status, 'invalid');
    assert.throws(() => previewRegexRenames([file('책.cbz')], { regexMode: true, oldPattern: '[', newPattern: '' }), SyntaxError);
});

test('Python 방식으로 숫자 패딩과 순번을 미리보기에 적용한다', () => {
    assert.equal(padNumbers('Book 2', 3), 'Book 002');
    assert.equal(previewRename(
        { name: 'Book 2.cbz', path: '/Books/Book 2.cbz' },
        {
            oldPattern: 'Book %1',
            newPattern: 'Volume %1',
            padNumbers: true,
            numberDigits: 3,
            addSequence: true,
            sequenceStart: 1,
            sequenceDigits: 2,
            sequencePosition: 'before',
        },
        0,
    ).newName, '01_Volume 002.cbz');
});

test('숫자 자리수는 기존 선행 0을 줄이거나 늘리고 유효 숫자는 보존한다', () => {
    const cases = [
        ['Book 01', 1, 'Book 1'],
        ['Book 001', 2, 'Book 01'],
        ['Book 1', 3, 'Book 001'],
        ['Book 000', 1, 'Book 0'],
        ['Book 0', 3, 'Book 000'],
        ['Book 0012', 1, 'Book 12'],
        ['Book 0009007199254740993', 2, 'Book 9007199254740993'],
        ['Book 001 Chapter 002', 1, 'Book 1 Chapter 2'],
    ];
    for (const [name, digits, expected] of cases) {
        assert.equal(padNumbers(name, digits), expected);
    }
});

test('숫자 자리수 변경은 미리보기에 반영하고 옵션을 끄면 원래 자리수를 유지한다', () => {
    const file = { name: 'Book 01.cbz', path: '/Books/Book 01.cbz' };
    const options = {
        oldPattern: 'Book %1.cbz',
        newPattern: 'Volume %1.cbz',
        padNumbers: true,
        numberDigits: 1,
    };
    const row = previewRename(file, options);
    assert.equal(row.newName, 'Volume 1.cbz');
    assert.equal(row.targetPath, '/Books/Volume 1.cbz');
    assert.equal(row.status, 'ok');
    assert.equal(previewRename(file, { ...options, padNumbers: false }).newName, 'Volume 01.cbz');
});

test('확장자가 패턴에 포함되면 전체 파일명을 대상으로 이름을 바꾼다', () => {
    assert.equal(previewRename(
        { name: 'Book 01.cbz', path: '/Books/Book 01.cbz' },
        {
            oldPattern: 'Book %1.cbz',
            newPattern: 'Volume %1.zip',
        },
    ).newName, 'Volume 01.zip');
});

test('일반 문자열과 와일드카드 패턴은 Python 미리보기 규칙을 따른다', () => {
    assert.equal(previewRename(
        { name: 'Book 01 Final.cbz', path: '/Books/Book 01 Final.cbz' },
        {
            oldPattern: 'Book',
            newPattern: 'Volume',
        },
    ).newName, 'Volume 01 Final.cbz');
    assert.equal(previewRename(
        { name: 'Book 01 Final.cbz', path: '/Books/Book 01 Final.cbz' },
        {
            oldPattern: 'Book * Final',
            newPattern: 'Volume',
        },
    ).newName, 'Volume.cbz');
    assert.equal(previewRename(
        { name: 'Book A Final.cbz', path: '/Books/Book A Final.cbz' },
        {
            oldPattern: 'Book ? Final',
            newPattern: 'Volume %1',
        },
    ).newName, 'Volume %1.cbz');
});

test('기존 형식이 비어 있으면 새 형식의 변수는 원래 확장자 제외 이름으로 바뀐다', () => {
    assert.equal(previewRename(
        { name: 'Book 01.cbz', path: '/Books/Book 01.cbz' },
        {
            oldPattern: '',
            newPattern: 'New %1',
        },
    ).newName, 'New Book 01.cbz');
});

test('폴더명 모드는 기존 변수를 유지하며 없는 변수를 만들지 않는다', () => {
    assert.equal(folderNameRenamePattern('Book %1.cbz', 'Series', false), 'Series %1.cbz');
    assert.equal(folderNameRenamePattern('Book \\1.cbz', 'Series', true), 'Series \\1.cbz');
    assert.equal(folderNameRenamePattern('Book', 'Series', false), 'Series');
    assert.equal(folderNameRenamePattern('Book.cbz', 'Series', true), 'Series.cbz');
});

test('폴더 탭의 단일 파일은 폴더명으로 바꿀 때 기존 번호와 확장자를 유지한다', () => {
    for (const normalization of ['NFC', 'NFD']) {
        const name = '쵸비츠 8권.cbz'.normalize(normalization);
        const folderName = '쵸비츠'.normalize(normalization);
        const file = { name, full_path: `/books/${folderName}/${name}` };
        const inferred = inferRenamePattern([name]);
        for (const regexMode of [false, true]) {
            const oldPattern = regexMode ? normalPatternToRegex(inferred.oldPattern).source : inferred.oldPattern;
            const newPattern = folderNameRenamePattern(inferred.newPattern, renameFileFolderName(file), regexMode);
            const row = previewRename(file, { oldPattern, newPattern, regexMode });
            assert.equal(newPattern, name);
            assert.equal(row.newName, name);
            assert.equal(row.status, 'ok');
            assert.deepEqual(buildRenameMap([row]), {});
            assert.equal(row.displayPath, file.full_path);
        }
    }
});

test('단일 파일의 제목만 폴더명으로 바꾸고 번호·권·화와 확장자는 보존한다', () => {
    for (const normalization of ['NFC', 'NFD']) {
        for (const suffix of ['8권', '0005-04화', '01', '1.5권', '01~03권']) {
            const file = {
                name: `20세기 다른 제목 ${suffix}.cbz`.normalize(normalization),
                path: `/books/쵸비츠/20세기 다른 제목 ${suffix}.cbz`.normalize(normalization),
            };
            const inferred = inferRenamePattern([file.name]);
            const newPattern = folderNameRenamePattern(inferred.newPattern, renameFileFolderName(file));
            const row = previewRename(file, { ...inferred, newPattern });
            const targetName = `쵸비츠 ${suffix}.cbz`.normalize(normalization);
            assert.equal(row.newName, targetName);
            assert.deepEqual(buildRenameMap([row]), { [file.path]: `/books/쵸비츠/${targetName}`.normalize(normalization) });
        }
    }
    assert.equal(folderNameRenamePattern('1984.cbz', '1984'), '1984.cbz');
});

test('이미 저장 폴더명이 접두사인 이름은 변수와 확장자를 그대로 유지한다', () => {
    const names = ['귀령 0005-04화.cbz', '귀령 0006-05화.cbz'];
    const inferred = inferRenamePattern(names);
    const newPattern = folderNameRenamePattern(inferred.newPattern, '귀령');
    assert.equal(newPattern, '귀령 %1-%2화.cbz');
    for (const name of names) {
        assert.equal(previewRename({ name, path: `/books/${name}` }, { ...inferred, newPattern }).newName, name);
    }
});

test('압축 구조 정리의 가상 경로 대신 전달된 저장 폴더명으로 새 이름을 만든다', () => {
    const sourcePath = 'C:\\Users\\reader\\Downloads\\원본 압축파일 01-96.zip';
    const file = {
        name: '0001 - 프롤로그.cbz',
        path: `organizer://${encodeURIComponent(sourcePath)}/volume__0001 - 프롤로그.cbz`,
        renameFolderName: '완료 저장 작품명',
        displayPath: 'D:\\완료\\완료 저장 작품명\\0001 - 프롤로그.cbz',
    };
    const folderName = renameFileFolderName(file);
    assert.equal(folderName, '완료 저장 작품명');
    const newPattern = folderNameRenamePattern('%1 - %2.cbz', folderName);
    assert.equal(newPattern, '완료 저장 작품명 %1 - %2.cbz');
    const row = previewRename(file, { oldPattern: '%1 - %2.cbz', newPattern });
    assert.equal(row.newName, '완료 저장 작품명 0001 - 프롤로그.cbz');
    assert.equal(row.status, 'ok');
    assert.equal(row.path, file.path);
    assert.equal(row.displayPath, file.displayPath);
    assert.equal(Object.keys(buildRenameMap([row]))[0], file.path);
});

test('서로 다른 압축 파일 항목도 완료 저장 경로가 같으면 이름 충돌을 확인한다', async () => {
    const rows = ['첫 번째.zip', '두 번째.zip'].map((archive, index) => previewRename({
        path: `organizer://${encodeURIComponent(archive)}/volume__${index}.cbz`,
        name: `${index}.cbz`,
        displayPath: `/완료/귀령/${index}.cbz`,
    }, { oldPattern: '%1.cbz', newPattern: '귀령 01.cbz' }));
    const resolved = await resolveRenamePreviewConflicts(rows, async () => false);
    assert.deepEqual(resolved.map(row => row.status), ['ok', 'conflict']);
    assert.deepEqual(resolved.map(row => row.targetDisplayPath), ['/완료/귀령/귀령 01.cbz', '/완료/귀령/귀령 01.cbz']);
});

test('일반 파일은 실제 부모 폴더명을 그대로 사용하고 빈 명시적 폴더명은 경로로 대체하지 않는다', () => {
    assert.equal(renameFileFolderName({ path: 'C:\\Books\\한국어 작품\\01.cbz' }), '한국어 작품');
    assert.equal(renameFileFolderName({ full_path: '/books/100% 원본%20제목/01.cbz', path: '/other/01.cbz' }), '100% 원본%20제목');
    assert.equal(renameFileFolderName({ path: 'organizer://C%3A%5CBooks/volume', renameFolderName: '' }), '');
    assert.equal(renameFileFolderName(undefined), '');
});

test('금지 문자는 사용 불가 상태로 표시한다', () => {
    assert.equal(previewRename(
        { name: 'Book 01.cbz', path: '/Books/Book 01.cbz' },
        {
            oldPattern: 'Book %1',
            newPattern: 'Bad/%1',
        },
    ).status, 'invalid');
});

test('미리보기 충돌은 기존 파일과 이전 행의 결과를 Python 방식으로 판정한다', async () => {
    const rows = [
        previewRename({ name: 'A.cbz', path: '/Books/A.cbz' }, { oldPattern: 'A', newPattern: 'B' }),
        previewRename({ name: 'C.cbz', path: '/Books/C.cbz' }, { oldPattern: 'C', newPattern: 'B' }),
        previewRename({ name: 'D.cbz', path: '/Books/D.cbz' }, { oldPattern: 'D', newPattern: 'E' }),
    ];
    const resolved = await resolveRenamePreviewConflicts(rows, async targetPath => targetPath === '/Books/E.cbz');

    assert.equal(resolved[0].status, 'ok');
    assert.equal(resolved[1].status, 'conflict');
    assert.equal(resolved[2].status, 'conflict');
});

test('정상 행만 rename map에 포함한다', () => {
    assert.deepEqual(buildRenameMap([
        { status: 'ok', path: '/a', targetPath: '/b', oldName: 'a', newName: 'b' },
        { status: 'ok', path: '/c', targetPath: '/c', oldName: 'c', newName: 'c' },
        { status: 'conflict', path: '/d', targetPath: '/e', oldName: 'd', newName: 'e' },
    ]), { '/a': '/b' });
});

test('rename preview bounds outstanding checks and stops stale work without changing duplicate order', async () => {
    const rows = Array.from({ length: 120 }, (_, n) => ({
        path: '/fixture/' + n, targetPath: '/result/' + (n % 100), status: 'ok',
    }));
    let active = 0;
    let peak = 0;
    let checked = 0;
    const exists = async path => {
        active += 1;
        peak = Math.max(active, peak);
        checked += 1;
        await new Promise(resolve => setTimeout(resolve, path === '/result/0' ? 20 : 1));
        active -= 1;
        if (path === '/result/3') throw new Error('Permission');
        return path === '/result/4';
    };
    const result = await resolveRenamePreviewConflicts(rows, exists);
    assert.equal(checked, 100);
    assert.ok(peak <= 8);
    assert.equal(result[0].status, 'ok');
    assert.equal(result[100].status, 'conflict');
    assert.equal(result[3].error, 'Permission');
    assert.equal(result[3].status, 'error');
    assert.equal(result[4].status, 'conflict');
    checked = 0;
    const controller = new AbortController();
    const pending = resolveRenamePreviewConflicts(rows, exists, controller.signal);
    controller.abort();
    assert.deepEqual(await pending, []);
    assert.ok(checked <= 8);
});
