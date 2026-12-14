import fs from 'node:fs/promises';
import path from 'node:path';
import { setImmediate } from 'node:timers/promises';
import { filenameExtension, filenameKey, suggestFilename, validateFilename } from './policy.js';

export function fileIdentity(stat) {
    return [stat.dev, stat.ino, stat.size, stat.mtimeMs, stat.ctimeMs, stat.nlink].join(':');
}

async function destinationStat(targetPath) {
    try {
        return await fs.lstat(targetPath);
    } catch (error) {
        if (error.code === 'ENOENT') return null;
        throw error;
    }
}

async function hasLinkedParent(directory, realDirectory) {
    if (directory === realDirectory) return false;
    let current = directory;
    while (path.dirname(current) !== current) {
        // macOS 기본 경로의 /private 별칭은 시스템이 제공한 같은 임시 폴더다.
        if (process.platform === 'darwin' && ['/tmp', '/var', '/etc'].includes(current)
            && realDirectory.startsWith('/private' + current + '/')) break;
        if ((await fs.lstat(current)).isSymbolicLink()) return true;
        current = path.dirname(current);
    }
    return false;
}

export async function scanFilenames(paths, options = {}, { signal, onProgress } = {}) {
    const rows = [];
    const errors = [];
    const directories = new Set();
    const explicitFiles = new Set();
    const destinations = new Map();
    const extensions = new Set((options.extensions || []).map(filenameKey));
    const pending = [...new Set(paths)].reverse();
    let scanned = 0;
    let lastProgress = 0;
    let reported = 0;
    let lastPath = '';
    let visited = 0;

    function excluded(name) {
        return (!options.includeHidden && name.startsWith('.'))
            || (!options.includeBackup && (name.toLowerCase() === 'bak' || /\.bak(?:\.|$)/i.test(name)));
    }

    function report(filePath, error) {
        errors.push({ path: filePath, code: error.code || 'EIO' });
    }

    async function inspect(filePath, directoryRealPath, originalStat) {
        const name = path.basename(filePath);
        if (extensions.size && !extensions.has(filenameKey(filenameExtension(name)))) return;
        // 폴더 전체 파일 경로를 메모리에 보관하지 않고 개별 선택과 겹치는 항목만 확인한다.
        if (originalStat || explicitFiles.size) {
            const key = path.join(directoryRealPath, name);
            if (explicitFiles.has(key)) return;
            if (originalStat) explicitFiles.add(key);
        }
        scanned += 1;
        lastPath = filePath;
        const now = Date.now();
        if (now - lastProgress >= 100) {
            lastProgress = now;
            reported = scanned;
            onProgress?.({ scanned, currentPath: filePath });
        }
        if (signal?.aborted) return;
        const suggestion = suggestFilename(name, options);
        if (!suggestion) return;
        const { newName } = suggestion;
        if (!validateFilename(name, newName)) {
            report(filePath, { code: 'EINVAL' });
            return;
        }
        const source = originalStat || await fs.lstat(filePath);
        if (!source.isFile()) return;
        const directory = path.dirname(filePath);
        const targetPath = path.join(directory, newName);
        const target = await destinationStat(targetPath);
        // 정규형만 다른 두 경로가 같은 디렉터리 항목을 가리키면 변경할 필요가 없다.
        if (target?.isFile() && name.normalize('NFC') === newName.normalize('NFC')
            && target.dev === source.dev && target.ino === source.ino
            && (source.nlink === 1 || await fs.realpath(filePath) === await fs.realpath(targetPath))) return;

        const targetKey = path.join(directoryRealPath, filenameKey(newName));
        const previous = destinations.get(targetKey);
        const row = {
            path: filePath, directory, directoryRealPath, name, ...suggestion,
            identity: fileIdentity(source), occupied: Boolean(target), conflict: Boolean(target || previous),
        };
        if (previous) previous.conflict = true;
        destinations.set(targetKey, row);
        rows.push(row);
    }

    async function visit(directory, directoryRealPath) {
        const entries = await fs.opendir(directory);
        directories.add(directoryRealPath);
        for await (const entry of entries) {
            if (++visited % 256 === 0) await setImmediate();
            if (signal?.aborted) return;
            if (entry.isSymbolicLink() || excluded(entry.name)) continue;
            const filePath = path.join(directory, entry.name);
            if (entry.isDirectory() && options.recursive !== false) {
                pending.push(filePath);
            } else if (entry.isFile()) {
                try {
                    await inspect(filePath, directoryRealPath);
                } catch (error) {
                    report(filePath, error);
                }
            }
        }
    }

    while (pending.length && !signal?.aborted) {
        const input = pending.pop();
        if (typeof input !== 'string' || !path.isAbsolute(input) || input.includes('\0')) {
            report(typeof input === 'string' ? input : '', { code: 'EINVAL' });
            continue;
        }
        const filePath = path.resolve(input);
        if (filePath.split(path.sep).some(excluded)) continue;
        try {
            const stat = await fs.lstat(filePath);
            if (stat.isSymbolicLink()) continue;
            const directory = stat.isDirectory() ? filePath : path.dirname(filePath);
            const directoryRealPath = await fs.realpath(directory);
            if (directories.has(directoryRealPath) || signal?.aborted) continue;
            if (directory !== directoryRealPath && (directoryRealPath.split(path.sep).some(excluded)
                || await hasLinkedParent(directory, directoryRealPath))) continue;
            if (stat.isDirectory()) await visit(directory, directoryRealPath);
            else if (stat.isFile()) await inspect(filePath, directoryRealPath, stat);
        } catch (error) {
            report(filePath, error);
        }
    }
    if (reported !== scanned && !signal?.aborted) onProgress?.({ scanned, currentPath: lastPath });
    const cancelled = signal?.aborted === true;
    return { rows: cancelled ? [] : rows, scanned, errors, cancelled };
}
