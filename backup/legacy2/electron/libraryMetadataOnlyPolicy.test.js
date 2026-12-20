import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const root = path.dirname(fileURLToPath(import.meta.url));
const source = readFileSync(path.join(root, 'ipcHandlers.js'), 'utf8');
const folderScanSource = readFileSync(path.join(root, 'tasks', 'folderScanTask.js'), 'utf8');

test('metadataOnly 최적화는 기존 인덱스 목록을 사용하고 인덱싱 스캔과 분리된다', () => {
    assert.match(source, /const metadataOnly = shouldOptimizeMetadata && options\.metadataOnly === true/);
    assert.match(source, /if \(metadataOnly\) \{[\s\S]*await db\.getTargetIndex\(folder\)/);
    assert.match(source, /metadataTargetsByFolder\.set\(folder,\s*targets\)/);
    assert.match(source, /\} else \{[\s\S]*scanArchivePaths\(/);
});

test('라이브러리 메타데이터 추출은 제한된 병렬 처리와 분리된 강제 재처리 옵션을 사용한다', () => {
    assert.match(source, /const DEFAULT_LIBRARY_METADATA_CONCURRENCY/);
    assert.match(source, /const MAX_LIBRARY_METADATA_CONCURRENCY/);
    assert.match(source, /const metadataConcurrency = resolveLibraryMetadataConcurrency\(options\)/);
    assert.match(source, /options\.metadataConcurrency \?\? options\.maxThreads \?\? options\.max_threads/);
    assert.match(source, /metadataConcurrency:\s*options\.metadataConcurrency \?\? options\.max_threads \?\? config\.max_threads/);
    assert.match(source, /await Promise\.all\([\s\S]*Array\.from\(/);
    assert.match(source, /const forceMetadata = mode === 'force'[\s\S]*options\.forceMetadata === true/);
    assert.match(source, /const skipMetadataCoverExtraction = options\.skipCoverExtraction === true/);
    assert.match(source, /force:\s*forceMetadata/);
    assert.match(source, /skipCoverExtraction:\s*skipMetadataCoverExtraction/);
    assert.match(source, /skipCoverExtraction,\s*[\r\n\s]*lang,/);
});

test('7z 메타데이터 전용 경로는 루트 XML 한 개만 읽고 표지와 중복 XML은 추출하지 않는다', async () => {
    const { readComicMetadata } = await import('./comicMetadataXml.js');
    const extract = folderScanSource.slice(folderScanSource.indexOf('async function extractWith7Zip('),
        folderScanSource.indexOf('async function extractEpubMetadata('));
    const calls = [];
    const archivePath = 'fixture.cb7';
    const deps = {
        path,
        readComicMetadata,
        parseComicInfo: data => data,
        COMICINFO_CACHE_VERSION: 1,
        MAX_INLINE_COVER_BYTES: 1048576,
        IMAGE_EXTS: ['.jpg'],
        compareComicPageNames: (a, b) => a.localeCompare(b),
        execFileAsync: async (_command, args) => {
            calls.push(args);
            if (args[0] === 'l') {
                return { stdout: ['cover.jpg', 'inside/ComicInfo.xml', 'ComicInfo.xml']
                    .map(name => 'Path = ' + name + '\nFolder = -').join('\n\n') };
            }
            return { stdout: Buffer.from('<ComicInfo><Title>Root</Title></ComicInfo>') };
        },
    };
    const run = new Function(...Object.keys(deps), extract + '\nreturn extractWith7Zip;')(...Object.values(deps));
    const result = await run(archivePath, 'fake-7z', { skipCoverExtraction: true });
    assert.equal(result.has_metadata, true);
    assert.equal(result.Title, 'Root');
    assert.equal(result.imageBuffer, undefined);
    assert.deepEqual(calls, [
        ['l', '-slt', archivePath],
        ['e', '-so', '-spd', '-ssc', '--', archivePath, 'ComicInfo.xml'],
    ]);
});
