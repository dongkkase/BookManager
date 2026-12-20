function splitName(filename = '') {
    const value = String(filename);
    const index = value.lastIndexOf('.');
    return index > 0
        ? { stem: value.slice(0, index), extension: value.slice(index) }
        : { stem: value, extension: '' };
}

function tokenizeFilename(filename = '') {
    return String(filename).match(/(\p{L}+|\d+|\s+|[^\p{L}\d\s_]+|_)/gu) || [];
}

function matchingRefIndexes(refTokens, tokens) {
    const lengths = Array.from({ length: refTokens.length + 1 }, () => (
        Array(tokens.length + 1).fill(0)
    ));
    for (let i = refTokens.length - 1; i >= 0; i -= 1) {
        for (let j = tokens.length - 1; j >= 0; j -= 1) {
            lengths[i][j] = refTokens[i] === tokens[j]
                ? lengths[i + 1][j + 1] + 1
                : Math.max(lengths[i + 1][j], lengths[i][j + 1]);
        }
    }

    const indexes = new Set();
    let i = 0;
    let j = 0;
    while (i < refTokens.length && j < tokens.length) {
        if (refTokens[i] === tokens[j]) {
            indexes.add(i);
            i += 1;
            j += 1;
        } else if (lengths[i + 1][j] >= lengths[i][j + 1]) {
            i += 1;
        } else {
            j += 1;
        }
    }
    return indexes;
}

export function inferRenamePattern(filenames = []) {
    const names = filenames.map(name => String(name || '').split(/[\\/]/).pop() || '').filter(Boolean);
    if (names.length === 0) return { oldPattern: '%1', newPattern: '%1' };

    const extension = splitName(names[0]).extension;
    const sharedExtension = extension && names.every(name => splitName(name).extension === extension)
        ? extension : '';
    const patternNames = sharedExtension ? names.map(name => name.slice(0, -sharedExtension.length)) : names;
    const refTokens = tokenizeFilename(patternNames[0]);
    const commonMask = Array(refTokens.length).fill(true);
    for (const name of patternNames.slice(1)) {
        const matches = matchingRefIndexes(refTokens, tokenizeFilename(name));
        for (let index = 0; index < commonMask.length; index += 1) {
            commonMask[index] = commonMask[index] && matches.has(index);
        }
    }

    let pattern = '';
    let variableIndex = 1;
    let inDiff = false;
    for (let index = 0; index < refTokens.length; index += 1) {
        if (commonMask[index]) {
            inDiff = false;
            pattern += refTokens[index];
        } else if (!inDiff) {
            pattern += `%${variableIndex}`;
            variableIndex += 1;
            inDiff = true;
        }
    }
    if (!pattern) pattern = '%1';
    pattern += sharedExtension;
    return { oldPattern: pattern, newPattern: pattern };
}

export function normalPatternToRegex(pattern = '') {
    const variables = new Map();
    let groupCount = 0;
    const source = String(pattern)
        .split(/(%\d+|\*|\?)/g)
        .map(part => {
            if (/^%\d+$/.test(part)) {
                variables.set(Number(part.slice(1)), ++groupCount);
                return '(.*?)';
            }
            if (part === '*') return '.*?';
            if (part === '?') return '.';
            return escapeRegExp(part);
        })
        .join('');
    const anchored = groupCount > 0 || /[*?]/.test(pattern);
    return { source: anchored ? '^' + source + '$' : source, groupCount, variables };
}

export function normalReplacementToRegex(pattern = '', variables) {
    return String(pattern).replace(/\$|%(\d+)/g, (token, index) => {
        if (token === '$') return '$$';
        const group = variables ? variables.get(Number(index)) : index;
        return group ? '\\' + group : token;
    });
}

export function regexReplacementToNormal(pattern = '') {
    return String(pattern).replace(/\\(\d+)/g, (_, index) => `%${index}`);
}

export function regexPatternToNormal(pattern = '') {
    let index = 1;
    return String(pattern).replace(/\(\.\*\?\)|\(\.\*\)|\(\\d\+\)/g, () => {
        const replacement = `%${index}`;
        index += 1;
        return replacement;
    });
}

export function padNumbers(value = '', digits = 3) {
    return String(value).replace(/\d+/g, match => (
        match.replace(/^0+(?=\d)/, '').padStart(digits, '0')
    ));
}

function escapeRegExp(value = '') {
    return String(value).replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function regexRenameRule(pattern, replacement, caseSensitive) {
    const expression = new RegExp(pattern, caseSensitive ? 'gu' : 'giu');
    // An empty alternative reveals the number of captures without running the pattern.
    const groupCount = /\\\d/.test(replacement) ? new RegExp('|' + pattern, 'u').exec('').length - 1 : 0;
    const template = replacement.replace(/\\(\d+)/g, (token, digits) => {
        const group = Number(digits);
        if (!group || group > groupCount || group > 99) throw new SyntaxError(token);
        return '$' + group;
    });
    return { expression, template };
}

export function previewRegexRenames(files, options) {
    const rule = regexRenameRule(options.oldPattern, options.newPattern, options.caseSensitive);
    return files.map((file, index) => previewRename(file, options, index, rule));
}

function pathDirname(filePath = '') {
    const value = String(filePath || '');
    const separatorIndex = Math.max(value.lastIndexOf('/'), value.lastIndexOf('\\'));
    return separatorIndex >= 0 ? value.slice(0, separatorIndex) : '';
}

function joinSiblingPath(filePath = '', filename = '') {
    const value = String(filePath || '');
    const separatorIndex = Math.max(value.lastIndexOf('/'), value.lastIndexOf('\\'));
    if (separatorIndex < 0) return filename;
    return `${value.slice(0, separatorIndex + 1)}${filename}`;
}

function applyPythonStyleWildcardPattern(currentName, oldPattern, newPattern, flags) {
    const { source, variables } = normalPatternToRegex(oldPattern);
    const match = String(currentName).match(new RegExp(source, flags + 'u'));
    if (!match) return currentName;
    return String(newPattern).replace(/%(\d+)/g, (token, index) => (
        match[variables.get(Number(index))] ?? token
    ));
}

export function previewRename(file, options = {}, index = 0, regexRule) {
    const oldName = file.name || String(file.path || '').split(/[\\/]/).pop() || '';
    const oldPath = file.full_path || file.path || '';
    const { stem, extension } = splitName(oldName);
    const oldPattern = String(options.oldPattern || '');
    const newPattern = String(options.newPattern || '');
    const oldHasExtension = extension && oldPattern.toLowerCase().includes(extension.toLowerCase());
    const newHasExtension = extension && newPattern.toLowerCase().includes(extension.toLowerCase());
    const patternIncludesExtension = oldHasExtension || (newHasExtension && !(oldPattern && options.regexMode));
    let currentExtension = patternIncludesExtension ? '' : extension;
    let currentName = patternIncludesExtension ? oldName : stem;
    const flags = options.caseSensitive ? 'g' : 'gi';
    let status = 'ok';
    let error = '';

    try {
        if (oldPattern) {
            if (options.regexMode) {
                const { expression, template } = regexRule || regexRenameRule(oldPattern, newPattern, options.caseSensitive);
                // A grouped extension such as \.(cbz|zip)$ is absent from the stem.
                expression.lastIndex = 0;
                if (currentExtension && /\\\.|\[\.\]/.test(oldPattern) && !expression.test(stem) && expression.test(oldName)) {
                    currentName = oldName;
                    currentExtension = '';
                }
                currentName = currentName.replace(expression, template);
                if (newHasExtension && currentName.toLowerCase().endsWith(extension.toLowerCase())) currentExtension = '';
            } else if (!/%\d+|\*|\?/.test(oldPattern)) {
                currentName = currentName.replace(new RegExp(escapeRegExp(oldPattern), flags), () => newPattern);
            } else {
                currentName = applyPythonStyleWildcardPattern(
                    currentName,
                    oldPattern,
                    newPattern,
                    options.caseSensitive ? '' : 'i',
                );
            }
        } else if (newPattern) {
            currentName = newPattern.replace(/%(\d+)/g, stem);
        }

        if (options.padNumbers) currentName = padNumbers(currentName, options.numberDigits);
        if (options.addSequence) {
            const sequence = String(Number(options.sequenceStart || 0) + index)
                .padStart(Number(options.sequenceDigits || 3), '0');
            currentName = options.sequencePosition === 'before'
                ? `${sequence}_${currentName}`
                : `${currentName}_${sequence}`;
        }
    } catch (caughtError) {
        status = 'invalid';
        error = caughtError.message;
    }

    const newName = `${currentName}${currentExtension}`;
    if (!newName || newName === '.' || newName === '..' || /[\\/:*?"<>|]/.test(newName)) status = 'invalid';

    return {
        oldName,
        newName,
        status,
        error,
        path: oldPath,
        displayPath: file.displayPath || oldPath,
        targetPath: joinSiblingPath(oldPath, newName),
        targetDisplayPath: joinSiblingPath(file.displayPath || oldPath, newName),
        directory: pathDirname(oldPath),
    };
}

export async function resolveRenamePreviewConflicts(rows = [], exists = async () => false, signal) {
    const seen = new Set();
    const resolved = new Array(rows.length);
    let next = 0;
    async function checkNext() {
        while (next < rows.length && !signal?.aborted) {
            // Reserve names in selection order before awaiting the filesystem.
            const index = next++;
            const row = rows[index];
            const key = String(row.targetDisplayPath || row.targetPath || '').toLowerCase();
            const duplicate = seen.has(key);
            seen.add(key);
            let { status, error } = row;
            if (status === 'ok' && row.targetPath !== row.path) {
                try {
                    if (duplicate || await exists(row.targetPath)) status = 'conflict';
                } catch (failure) {
                    status = 'error';
                    error = failure.message;
                }
            }
            resolved[index] = { ...row, status, error };
        }
    }
    await Promise.all(Array.from({ length: Math.min(rows.length, 8) }, checkNext));
    return signal?.aborted ? [] : resolved;
}

export function renameFileFolderName(file) {
    if (typeof file?.renameFolderName === 'string') return file.renameFolderName;
    return pathDirname(file?.full_path || file?.path || '').split(/[\\/]/).pop() || '';
}

export function folderNameRenamePattern(currentPattern = '', folderName = '', regexMode = false) {
    const variableSymbol = regexMode ? '\\\\' : '%';
    const match = String(currentPattern).match(new RegExp(`^(.*?)(${variableSymbol}\\d+)(.*)$`));
    if (match) return `${folderName} ${match[2]}${match[3]}`;

    const { stem, extension } = splitName(currentPattern);
    if (stem.normalize('NFC') === String(folderName).normalize('NFC')) return `${folderName}${extension}`;
    const units = ['권', '화', '회', '巻', '話', '卷'].flatMap(unit => [unit, unit.normalize('NFD')]).join('|');
    const numberSuffix = stem.match(new RegExp(`\\d+(?:\\s*[._~～\\-–—]\\s*\\d+)*(?:\\s*(?:${units}))?\\s*$`, 'u'))?.[0].trim();
    return `${folderName}${numberSuffix ? ` ${numberSuffix}` : ''}${extension}`;
}

export function buildRenameMap(rows = []) {
    return Object.fromEntries(rows
        .filter(row => (
            row.status === 'ok'
            && row.path
            && row.targetPath
            && row.oldName !== row.newName
        ))
        .map(row => [row.path, row.targetPath]));
}
