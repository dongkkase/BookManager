import { constants, copyFileSync, lstatSync, readdirSync, renameSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { sha256 } from './release-signing.mjs';

// Update signatures bind the archive name. Keep those originals in the dated
// folder and publish independent copies for manual downloads.
const downloads = new Map([
    ['BookManager-native-win-x64.zip', 'BookManager-win.zip'],
    ['BookManager-native-mac-universal.zip', 'bookmanager-mac.zip'],
]);
const copyFlags = constants.COPYFILE_EXCL | constants.COPYFILE_FICLONE;

export function publishRelease(output, destination, archives) {
    const work = dirname(output);
    const parent = dirname(destination);
    if (lstatSync(destination, { throwIfNoEntry: false }) || !archives.length
        || readdirSync(output).length !== archives.length * 2) {
        throw new Error('배포 폴더를 확인하세요.');
    }
    const hashes = [];
    const copies = archives.map(({ name, digest, signatureDigest }, index) => {
        const filename = downloads.get(name);
        if (!filename) throw new Error('지원하지 않는 배포 파일입니다.');
        const path = join(parent, filename);
        const existing = lstatSync(path, { throwIfNoEntry: false });
        if (existing && !existing.isFile()) throw new Error(filename + ' 위치에 일반 파일만 저장할 수 있습니다.');
        const staged = join(work, filename);
        copyFileSync(join(output, name), staged, copyFlags);
        if (sha256(staged) !== digest || sha256(join(output, name + '.sig')) !== signatureDigest) {
            throw new Error(filename + ' 복사본 또는 업데이트 서명 검증에 실패했습니다.');
        }
        hashes.push(digest + '  ' + name, signatureDigest + '  ' + name + '.sig');
        const backup = existing && index < archives.length - 1 && join(work, 'previous-' + filename);
        if (backup) copyFileSync(path, backup, copyFlags);
        return { path, staged, backup };
    });
    writeFileSync(join(output, 'SHA256SUMS'), hashes.join('\n') + '\n', { flag: 'wx' });

    // Each rename replaces a complete file. Roll back earlier replacements if
    // the second platform cannot be published.
    renameSync(output, destination);
    const replaced = [];
    try {
        for (const copy of copies) {
            renameSync(copy.staged, copy.path);
            replaced.push(copy);
        }
    } catch (error) {
        for (const { path, staged, backup } of replaced.reverse()) {
            if (backup) renameSync(backup, path);
            else renameSync(path, staged);
        }
        renameSync(destination, output);
        throw error;
    }
    return copies.map(copy => copy.path);
}
