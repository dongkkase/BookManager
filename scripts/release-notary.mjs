import { lstatSync, realpathSync } from 'node:fs';
import { dirname, isAbsolute, join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { checkParent } from './release-signing.mjs';

const xcrun = '/usr/bin/xcrun';
const missingItem = /no keychain (?:password )?item found for profile/i;
const register = '터미널에서 xcrun notarytool store-credentials "BookManager"로 공증 인증 정보를 키체인에 한 번 등록하세요.';
const authFailure = 'Apple 공증 인증을 확인할 수 없습니다. 키체인 프로필과 연결 상태를 확인하세요. 401이면 개발자 계정과 팀 ID를 확인하고 새 앱 전용 암호로 프로필을 갱신하세요.';
const ticketFailure = '앱의 Apple 공증 티켓을 확인하지 못했습니다.';

// Only a Keychain reference can be forwarded. Credentials are entered directly
// into Apple's interactive tool and are never read by the build scripts.
export function notarySettings(env) {
    const profile = env.APPLE_KEYCHAIN_PROFILE || 'BookManager';
    if (profile.startsWith('-') || !profile.trim() || /[\x00-\x1f\x7f]/.test(profile)) {
        throw new Error('APPLE_KEYCHAIN_PROFILE에 키체인 프로필 이름을 지정하세요.');
    }
    const args = ['--keychain-profile', profile];
    if (env.APPLE_KEYCHAIN) {
        const path = env.APPLE_KEYCHAIN;
        if (!isAbsolute(path) || !lstatSync(path, { throwIfNoEntry: false })?.isFile()) {
            throw new Error('APPLE_KEYCHAIN에 저장소 밖의 키체인 파일 절대 경로를 지정하세요.');
        }
        checkParent(dirname(path));
        checkParent(dirname(realpathSync(path)));
        args.push('--keychain', path);
    }
    return { args, standard: profile === 'BookManager' && !env.APPLE_KEYCHAIN };
}

export function checkNotary(run, settings, interactive) {
    for (const tool of ['notarytool', 'stapler']) {
        run(xcrun, ['--find', tool], { capture: true, failure: 'Xcode의 ' + tool + ' 설치를 확인하세요.' });
    }
    const check = () => run(xcrun, ['notarytool', 'history', ...settings.args, '--output-format', 'json'], {
        capture: true, failure: authFailure, missing: missingItem,
    });
    if (check() !== null) return;
    if (!settings.standard) throw new Error('지정한 Apple 공증 키체인 프로필을 찾지 못했습니다.');
    if (!interactive) throw new Error(register);
    console.log('처음 한 번 Apple 도구에 공증 인증 정보를 등록합니다. Apple 계정 사용 시 API 키 경로는 Enter로 넘기세요.');
    console.log('팀 ID는 Developer ID Application 인증서 이름 끝 괄호 안의 10자리입니다.');
    console.log('https://account.apple.com/ → 로그인 및 보안 → 앱 암호에서 새 암호를 생성하세요.');
    console.log('App-specific password에 발급된 앱 암호를 붙여 넣으세요. 입력 중에는 화면에 표시되지 않습니다.');
    run(xcrun, ['notarytool', 'store-credentials', 'BookManager'], {
        interactive: true, failure: '키체인 등록에 실패했습니다. 401 오류는 개발자 계정, 팀 ID와 새로 발급한 앱 전용 암호를 확인하세요.',
    });
    if (check() === null) throw new Error(register);
}

export function validateTicket(run, app) {
    run(xcrun, ['stapler', 'validate', '-q', app], { capture: true, failure: ticketFailure });
}

export async function notarizeMac(run, settings, work, sleep = delay) {
    const app = join(work, 'BookManager.app');
    const upload = join(work, 'BookManager-notary.zip');
    // Submit just the signed Mac bundle. Apple attaches the ticket to the app,
    // so this temporary ZIP must never become the signed update archive.
    run('/usr/bin/ditto', ['-c', '-k', '--keepParent', '--norsrc', '--noextattr', app, upload]);
    const result = run(xcrun, [
        'notarytool', 'submit', upload, ...settings.args, '--wait', '--output-format', 'json', '--no-progress',
    ], {
        capture: 'stdout', failure: 'Apple 공증 제출 또는 승인 대기에 실패했습니다. Apple 연결 및 공증 이력을 확인하세요.',
    });
    let job;
    try {
        job = JSON.parse(result);
    } catch {
        throw new Error('Apple 공증 응답을 해석하지 못했습니다.');
    }
    if (typeof job?.id !== 'string' || !/^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/i.test(job.id)) {
        throw new Error('Apple 공증 제출 번호를 확인하지 못했습니다.');
    }
    if (job.status !== 'Accepted') {
        throw new Error('Apple이 공증을 승인하지 않았습니다. notarytool log에서 제출 번호 ' + job.id + '의 결과를 확인하세요.');
    }
    // Ticket publication can lag the Accepted response. Never resubmit on a
    // temporary retrieval failure.
    const retries = [5000, 10000, 20000, 30000];
    for (let attempt = 0; ; attempt++) {
        try {
            run(xcrun, ['stapler', 'staple', '-q', app], { capture: true, failure: ticketFailure });
            validateTicket(run, app);
            return;
        } catch (error) {
            if (attempt === retries.length) throw error;
            await sleep(retries[attempt]);
        }
    }
}
