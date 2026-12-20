import assert from 'node:assert/strict';
import test from 'node:test';
import {
    TOAST_DUPLICATE_WINDOW_MS,
    createToastDescriptor,
    resolveToastMessage,
    resolveToastTone,
    shouldShowToast,
    toastIdentity,
} from './toastPolicy.js';

test('서로 다른 Toast 문구는 연속 표시할 수 있다', () => {
    assert.equal(
        shouldShowToast({ message: '완료', shownAt: 1000 }, '캐시 삭제 완료', 1100),
        true,
    );
});

test('같은 Toast가 짧은 시간에 반복되면 무시한다', () => {
    assert.equal(
        shouldShowToast({ message: '완료', shownAt: 1000 }, '완료', 1500),
        false,
    );
});

test('중복 방지 시간이 지나면 같은 Toast를 다시 표시한다', () => {
    assert.equal(
        shouldShowToast(
            { message: '완료', shownAt: 1000 },
            '완료',
            1000 + TOAST_DUPLICATE_WINDOW_MS,
        ),
        true,
    );
});

test('번역 키 Toast는 현재 언어로 문구를 다시 계산한다', () => {
    const toast = createToastDescriptor({ key: 'msg_rename_success' });
    const translations = {
        ko: { msg_rename_success: '파일 이름이 성공적으로 변경되었습니다.' },
        en: { msg_rename_success: 'File name changed successfully.' },
    };

    assert.equal(resolveToastMessage(toast, key => translations.ko[key]), translations.ko.msg_rename_success);
    assert.equal(resolveToastMessage(toast, key => translations.en[key]), translations.en.msg_rename_success);
});

test('번역 키와 인자가 같은 Toast는 같은 알림으로 판정한다', () => {
    const first = createToastDescriptor({ key: 'tf_toast_missing', values: [2] });
    const second = createToastDescriptor({ key: 'tf_toast_missing', values: [2] });

    assert.equal(toastIdentity(first), toastIdentity(second));
});

test('표시 언어와 무관하게 번역 키로 토스트 상태를 정하고 출처가 지정한 상태를 우선한다', () => {
    for (const [key, tone] of [
        ['msg_rename_success', 'success'], ['tab_sharing_url_copied', 'success'], ['setting_update_index_msg', 'success'],
        ['tf_toast_missing', 'warning'], ['t3_msg_search_keyword_required', 'warning'],
        ['config_save_failed', 'error'], ['folder_tag_load_error', 'error'], ['viewer.toast.next_book_hint', 'info'],
    ]) {
        const descriptor = createToastDescriptor({ key, values: [2] });
        assert.equal(resolveToastTone(descriptor), tone, key);
    }
    assert.equal(resolveToastTone(createToastDescriptor({ key: 'config_save_failed', tone: 'warning' })), 'warning');
    assert.equal(resolveToastTone(createToastDescriptor({ key: 'custom', tone: 'unknown' })), 'info');
    assert.equal(resolveToastTone(createToastDescriptor('error.pdf')), 'info');
    assert.equal(resolveToastTone(null), 'info');
});

test('토스트의 색상과 아이콘은 기존 중복 판단이나 사용자 지정 시간에 영향을 주지 않는다', () => {
    const short = createToastDescriptor({ key: 'demo', suffix: ' (1)' });
    const long = createToastDescriptor({ key: 'demo', suffix: ' (1)', tone: 'success' }, 6000);
    assert.equal(long.duration, 6000);
    assert.equal(toastIdentity(short), toastIdentity(long));
    assert.equal(resolveToastMessage(long, () => '저장했습니다.'), '저장했습니다. (1)');
});
