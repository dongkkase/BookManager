import assert from 'node:assert/strict';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { resolveArchiveResultPaths } from './archiveResultPaths.js';

const directory = path.join(os.tmpdir(), 'archive-paths', '한글 폴더'.normalize('NFD'));

test('결과 경로는 파일시스템의 한글 파일명 원문을 사용하고 부모 경로를 보존한다', async () => {
    const requestedName = '한글 책 001권.cbz';
    const actualName = requestedName.normalize('NFD');
    const result = await resolveArchiveResultPaths([path.join(directory, requestedName)], {
        readDirectory: async requestedDirectory => {
            assert.equal(requestedDirectory, directory);
            return [actualName];
        },
    });

    assert.deepEqual(result, [path.join(directory, actualName)]);
});

test('정규형이 같은 별개 파일이 있으면 정확한 이름을 우선한다', async () => {
    const composedName = '한글 책.cbz';
    const decomposedName = composedName.normalize('NFD');
    const paths = [path.join(directory, decomposedName), path.join(directory, composedName)];
    const result = await resolveArchiveResultPaths(paths, {
        readDirectory: async () => [composedName, decomposedName],
    });

    assert.deepEqual(result, paths);
});

test('정규형이 같은 후보가 여러 개면 다른 파일을 임의로 선택하지 않는다', async () => {
    const requestedName = '가나.cbz';
    const alternatives = [`가${'나'.normalize('NFD')}.cbz`, `${'가'.normalize('NFD')}나.cbz`];
    assert.equal(new Set(alternatives.map(name => name.normalize('NFC'))).size, 1);
    const requestedPath = path.join(directory, requestedName);

    assert.deepEqual(await resolveArchiveResultPaths([requestedPath], {
        readDirectory: async () => alternatives,
    }), [requestedPath]);
});

test('다른 이름이나 대소문자만 다른 이름을 결과 경로로 대신 선택하지 않는다', async () => {
    const paths = [path.join(directory, 'Book.cbz'), path.join(directory, 'Missing.cbz')];
    assert.deepEqual(await resolveArchiveResultPaths(paths, {
        readDirectory: async () => ['book.cbz', 'Missing_1.cbz'],
    }), paths);
});

test('같은 폴더는 한 번 조회하고 결과 순서와 중복 입력을 유지한다', async () => {
    const secondDirectory = path.join(os.tmpdir(), 'archive-paths-other');
    const firstName = '첫 책.cbz';
    const secondName = '둘째 책.cbz';
    const directories = [];
    const result = await resolveArchiveResultPaths([
        path.join(directory, firstName),
        path.join(secondDirectory, secondName),
        path.join(directory, firstName),
    ], {
        readDirectory: async value => {
            directories.push(value);
            return [value === directory ? firstName.normalize('NFD') : secondName];
        },
    });

    assert.deepEqual(directories.sort(), [directory, secondDirectory].sort());
    assert.deepEqual(result, [
        path.join(directory, firstName.normalize('NFD')),
        path.join(secondDirectory, secondName),
        path.join(directory, firstName.normalize('NFD')),
    ]);
});

test('한 폴더 조회가 실패해도 입력 경로를 보존하고 다른 폴더를 처리한다', async () => {
    const unavailableDirectory = path.join(os.tmpdir(), 'archive-paths-unavailable');
    const requestedName = '한글 책.cbz';
    const unavailablePath = path.join(unavailableDirectory, requestedName);
    const result = await resolveArchiveResultPaths([unavailablePath, path.join(directory, requestedName)], {
        readDirectory: async value => {
            if (value === unavailableDirectory) throw Object.assign(new Error('unavailable'), { code: 'EACCES' });
            return [requestedName.normalize('NFD')];
        },
    });

    assert.deepEqual(result, [unavailablePath, path.join(directory, requestedName.normalize('NFD'))]);
});

test('결과 파일이 없으면 폴더를 조회하지 않는다', async () => {
    assert.deepEqual(await resolveArchiveResultPaths([], {
        readDirectory: async () => assert.fail('empty input must not access the filesystem'),
    }), []);
});

test('분석을 취소하면 남은 폴더를 조회하지 않고 입력 경로를 유지한다', async () => {
    const filename = '한글 책.cbz';
    const paths = [path.join(directory, filename), path.join(os.tmpdir(), 'unread', filename)];
    let cancelled = false;
    let reads = 0;
    const result = await resolveArchiveResultPaths(paths, {
        shouldCancel: () => cancelled,
        readDirectory: async () => {
            reads += 1;
            cancelled = true;
            return [filename.normalize('NFD')];
        },
    });

    assert.equal(reads, 1);
    assert.deepEqual(result, [path.join(directory, filename.normalize('NFD')), paths[1]]);
});
