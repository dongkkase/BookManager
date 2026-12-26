import {
    closeSync, constants, existsSync, fstatSync, lstatSync, mkdirSync, openSync,
    readFileSync, readSync, realpathSync, writeFileSync,
} from 'node:fs';
import { createHash, createPrivateKey, createPublicKey, generateKeyPairSync, verify } from 'node:crypto';
import { homedir } from 'node:os';
import { dirname, isAbsolute, join, resolve } from 'node:path';

export const defaultKey = join(homedir(), 'Library', 'Application Support', 'BookManager Signing', 'update.pk8');

export function selectIdentity(list, preference = '') {
    const candidates = [];
    for (const line of list.split('\n')) {
        const row = line.match(/^\s*\d+\)\s+([0-9a-f]{40})\s+"(Developer ID Application: [^"]+)"/i);
        if (row && (!preference || row[1].toLowerCase() === preference.toLowerCase() || row[2] === preference)) {
            candidates.push(row[1].toUpperCase());
        }
    }
    if (!candidates.length) throw new Error('키체인에서 유효한 Developer ID Application 서명 인증서를 찾지 못했습니다.');
    if (new Set(candidates).size > 1) {
        throw new Error('배포 인증서가 여러 개입니다. BOOKMANAGER_MAC_SIGN_IDENTITY에 사용할 인증서의 SHA-1을 지정하세요.');
    }
    return candidates[0];
}

export function checkParent(folder) {
    for (let path = folder; ; path = dirname(path)) {
        if (existsSync(join(path, '.git'))) throw new Error('서명용 키와 키체인은 Git 저장소 밖에서만 사용할 수 있습니다.');
        if (path === dirname(path)) return;
    }
}

function keyBytes(file) {
    const fd = openSync(file, constants.O_RDONLY | constants.O_NOFOLLOW);
    try {
        const info = fstatSync(fd);
        if (!info.isFile() || info.size > 4096 || info.nlink !== 1 || info.uid !== process.getuid() || (info.mode & 0o077)) {
            throw new Error('개인 키는 사용자 소유의 독립된 일반 파일이어야 하며 본인만 읽을 수 있어야 합니다. 권한은 600을 권장합니다.');
        }
        return readFileSync(fd);
    } finally {
        closeSync(fd);
    }
}

// The private key stays outside the checkout. Only the public hex string
// reaches Cargo. A missing key beside an existing receipt is a recovery case.
export function updateKey({ file = defaultKey, pin, allowCreate = false, check = false } = {}) {
    if (!isAbsolute(file)) throw new Error('업데이트 키는 저장소 밖의 절대 경로로 지정하세요.');
    if (pin && !/^[0-9a-f]{64}$/i.test(pin)) throw new Error('BOOKMANAGER_UPDATE_PUBLIC_KEY 형식을 확인하세요.');
    const folder = dirname(resolve(file));
    checkParent(folder);
    if (!existsSync(folder)) {
        if (!allowCreate || pin) throw new Error('지정한 업데이트 키를 찾을 수 없습니다. 기존 키를 복원하세요.');
        if (check) return null;
        mkdirSync(folder, { recursive: true, mode: 0o700 });
    }
    checkParent(realpathSync(folder));
    const receipt = file + '.pub';
    let created = false;
    const found = lstatSync(file, { throwIfNoEntry: false });
    if (!found) {
        if (!allowCreate || pin || lstatSync(receipt, { throwIfNoEntry: false })) {
            throw new Error('발급했던 업데이트 개인 키가 없습니다. 이전 키를 복원한 후 다시 시도하세요.');
        }
        if (check) return null;
        const info = lstatSync(folder);
        if (info.isSymbolicLink() || info.uid !== process.getuid() || (info.mode & 0o077)) {
            throw new Error('업데이트 키를 보관할 전용 폴더의 소유자와 권한(700)을 확인하세요.');
        }
        const pair = generateKeyPairSync('ed25519');
        const der = pair.privateKey.export({ format: 'der', type: 'pkcs8' });
        try {
            writeFileSync(file, der, { flag: 'wx', mode: 0o600 });
        } finally {
            der.fill(0);
        }
        created = true;
    } else if (!found.isFile()) {
        throw new Error('심볼릭 링크나 특수 파일을 개인 키로 사용할 수 없습니다.');
    }
    const bytes = keyBytes(file);
    let key;
    try {
        key = createPrivateKey({ key: bytes, format: 'der', type: 'pkcs8' });
    } finally {
        bytes.fill(0);
    }
    if (key.asymmetricKeyType !== 'ed25519') throw new Error('Ed25519 PKCS#8 DER 개인 키가 필요합니다.');
    const publicKey = createPublicKey(key);
    const hex = publicKey.export({ format: 'der', type: 'spki' }).subarray(-32).toString('hex');
    if (pin && pin.toLowerCase() !== hex) throw new Error('지정한 업데이트 공개 키와 개인 키가 일치하지 않습니다.');
    if (allowCreate) {
        const marker = lstatSync(receipt, { throwIfNoEntry: false });
        if (marker) {
            if (!marker.isFile() || marker.size > 128 || readFileSync(receipt, 'utf8').trim() !== hex) {
                throw new Error('보관 중인 업데이트 공개 키와 일치하지 않습니다. 원래 개인 키를 복원하세요.');
            }
        } else if (!check) {
            writeFileSync(receipt, hex + '\n', { flag: 'wx', mode: 0o600 });
        }
    }
    return { key, publicKey, hex, created };
}

export function sha256(file) {
    const hash = createHash('sha256');
    const buffer = Buffer.allocUnsafe(1024 * 1024);
    const fd = openSync(file, constants.O_RDONLY | constants.O_NOFOLLOW);
    try {
        for (;;) {
            const size = readSync(fd, buffer);
            if (!size) break;
            hash.update(buffer.subarray(0, size));
        }
    } finally {
        closeSync(fd);
    }
    return hash.digest('hex');
}

export function verifyArchive(folder, name, version, publicKey) {
    const archive = join(folder, name);
    const signature = archive + '.sig';
    const size = lstatSync(archive).size;
    const hash = sha256(archive);
    const payload = ['BookManager/native/update/v1', version, name, size, hash, ''].join('\n');
    const meta = lstatSync(signature);
    if (!meta.isFile() || meta.size !== 64 || !verify(null, Buffer.from(payload), publicKey, readFileSync(signature))) {
        throw new Error('업데이트 ZIP의 서명 검증에 실패했습니다. ' + name);
    }
    return hash;
}
