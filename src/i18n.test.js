import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { FILE_TOOL_CATEGORIES, FILE_TOOLS } from './fileTools.js';
import { formatTranslation, legacyTranslations, translate, translateKnownText } from './utils/i18n.js';

test('애니메이션 설정 이름과 세 선택을 모든 지원 언어로 제공한다', () => {
    for (const language of ['ko', 'en', 'ja']) {
        for (const key of ['label', 'system', 'full', 'reduced']) {
            const translationKey = `settings.motion.${key}`;
            assert.notEqual(translate(translationKey, language), translationKey);
        }
    }
    assert.equal(translate('settings.motion.full', 'ko'), '애니메이션 켜기');
});

test('인덱스 및 순차 자리표시자에 동적 값을 삽입한다', () => {
    assert.equal(formatTranslation('{0}개 성공, {1}개 실패', [3, 1]), '3개 성공, 1개 실패');
    assert.equal(formatTranslation('{} series have {} missing volumes', [2, 4]), '2 series have 4 missing volumes');
});

test('누락 권수 Toast 문구를 각 언어에서 동적으로 생성한다', () => {
    assert.match(translate('tf_toast_missing', 'ko', [2]), /2/);
    assert.match(translate('tf_toast_missing', 'en', [2]), /2/);
    assert.match(translate('tf_toast_missing', 'ja', [2]), /2/);
});

test('한국어, 영어, 일본어는 동일한 원본 번역 키 집합을 제공한다', () => {
    const allKeys = new Set(
        Object.values(legacyTranslations).flatMap(translations => Object.keys(translations)),
    );
    for (const language of ['ko', 'en', 'ja']) {
        for (const key of allKeys) {
            assert.notEqual(translate(key, language), key, `${language}:${key}`);
        }
    }
});

test('지원하지 않는 언어와 누락된 현지어 문구는 한국어로 fallback한다', () => {
    assert.equal(translate('tab_folders', 'unknown'), legacyTranslations.ko.tab_folders);
    assert.equal(translate('folder.status.files_found', 'en', { count: 3 }), '3 files found');
});

test('공유 서버는 포트 수정과 OPDS HTTP 호환 안내를 세 언어로 제공한다', () => {
    for (const language of ['ko', 'en', 'ja']) {
        assert.match(translate('tab_sharing_port_desc', language), /1024.*65535/);
        assert.match(translate('tab_sharing_https_desc', language), /OPDS/);
        assert.match(translate('tab_sharing_https_desc', language), /HTTP/);
    }
});

test('named placeholder와 반복 placeholder를 모두 치환한다', () => {
    assert.equal(
        formatTranslation('{count}개 중 {count}개 완료: {msg}', { count: 2, msg: '완료' }),
        '2개 중 2개 완료: 완료',
    );
});

test('이미 표시 중인 번역 문자열을 현재 언어 문구로 다시 해석한다', () => {
    assert.equal(translateKnownText(legacyTranslations.ko.status_wait, 'en'), legacyTranslations.en.status_wait);
    assert.equal(translateKnownText(legacyTranslations.en.status_wait, 'ja'), legacyTranslations.ja.status_wait);
    assert.equal(translateKnownText('사용자 입력 문자열', 'en'), '사용자 입력 문자열');
});

test('폴더 리스트의 출판 레이블 라벨은 메타데이터 필드와 일치한다', () => {
    assert.equal(legacyTranslations.ko.col_imprint, legacyTranslations.ko.t3_f_imp);
    assert.equal(legacyTranslations.en.col_imprint, legacyTranslations.en.t3_f_imp);
    assert.equal(legacyTranslations.ja.col_imprint, legacyTranslations.ja.t3_f_imp);
});

test('구조 정리 일괄 폴더명 추출 메뉴를 세 언어로 표시한다', () => {
    assert.equal(translate('org_batch_folder_name', 'ko'), '일괄: 폴더명 추출');
    assert.equal(translate('org_batch_folder_name', 'en'), 'All: Folder Name');
    assert.equal(translate('org_batch_folder_name', 'ja'), '一括: フォルダ名抽出');
});

test('파일 도구 카탈로그 문구를 세 언어로 제공한다', () => {
    const registryKeys = [
        ...FILE_TOOL_CATEGORIES.map(category => category.labelKey),
        ...FILE_TOOLS.map(tool => tool.labelKey),
    ];
    for (const language of ['ko', 'en', 'ja']) {
        for (const key of [
            'tools.tab',
            'tools.title',
            'tools.description',
            'tools.status_legend',
            'tools.status.available',
            'tools.status.next',
            'tools.status.planned',
            ...registryKeys,
        ]) {
            assert.notEqual(translate(key, language), key);
        }
    }
});

test('경로 이동 입력과 최근 기록 문구를 세 언어로 제공한다', () => {
    const expectedTranslations = {
        ko: {
            placeholder: '이동할 폴더 경로 입력',
            input_label: '이동할 폴더 경로',
            go: '이동',
            recent: '최근 이동 경로',
            empty: '최근 이동 경로가 없습니다.',
        },
        en: {
            placeholder: 'Enter a folder path',
            input_label: 'Folder path to open',
            go: 'Go',
            recent: 'Recent paths',
            empty: 'No recent paths.',
        },
        ja: {
            placeholder: '移動先のフォルダーパスを入力',
            input_label: '移動先のフォルダーパス',
            go: '移動',
            recent: '最近移動したパス',
            empty: '最近移動したパスはありません。',
        },
    };

    for (const [language, translations] of Object.entries(expectedTranslations)) {
        for (const [key, value] of Object.entries(translations)) {
            assert.equal(translate(`folder.goto.${key}`, language), value);
        }
    }
});

test('상세 패널 접기와 열기 문구를 세 언어로 제공한다', () => {
    const expectedTranslations = {
        ko: ['상세', '상세 패널 접기', '상세 패널 열기'],
        en: ['Details', 'Collapse details panel', 'Open details panel'],
        ja: ['詳細', '詳細パネルを折りたたむ', '詳細パネルを開く'],
    };

    for (const [language, translations] of Object.entries(expectedTranslations)) {
        assert.equal(translate('folder.detail.label', language), translations[0]);
        assert.equal(translate('folder.detail.collapse', language), translations[1]);
        assert.equal(translate('folder.detail.expand', language), translations[2]);
    }
});

test('상세 패널 배치와 크기 조절 문구를 세 언어로 제공한다', () => {
    for (const language of ['ko', 'en', 'ja']) {
        for (const key of ['heading', 'folder_heading', 'empty', 'select_item', 'position', 'bottom', 'right', 'resize', 'more_actions', 'edit_metadata', 'edit_cover',
            'preview_title', 'preview_move', 'preview_previous', 'preview_next', 'preview_previous_hint', 'preview_next_hint']) {
            const translationKey = `folder.detail.${key}`;
            assert.notEqual(translate(translationKey, language), translationKey);
        }
    }
});

test('Readive transfer confirmations and pairing instructions are localized in all supported languages', () => {
    const keys = new Set(['send', 'pair_instructions', 'confirm', 'confirm_large', 'hard_limit', 'scan_failed', 'enqueue_failed', 'destination', 'status_queued', 'qr_alt', 'shared_libraries', 'shared_libraries_description', 'no_libraries', 'mobile_requested', 'copy', 'copied', 'pair_ticket', 'manual_instructions', 'manual_approval_title', 'manual_approval_message', 'manual_approval_detail', 'manual_approve', 'manual_deny', 'copy_failed', 'destination_waiting', 'destination_parent', 'destination_refresh', 'destination_loading', 'destination_failed', 'destination_empty', 'destination_more', 'open_app_hint', 'destination_selected', 'destination_required']);
    for (const component of ['ReadiveConnectionPanel', 'ReadiveTransferDialog']) {
        const source = readFileSync(new URL(`./components/${component}.jsx`, import.meta.url), 'utf8');
        for (const [, key] of source.matchAll(/['"]readive\.([a-z_]+)['"]/g)) keys.add(key);
    }
    for (const language of ['ko', 'en', 'ja']) {
        const translations = translate('readive', language);
        for (const key of keys) {
            assert.ok(Object.hasOwn(translations, key), `${language}:readive.${key}`);
            assert.notEqual(translate(`readive.${key}`, language), `readive.${key}`, `${language}:readive.${key}`);
        }
        assert.match(translate('readive.confirm_large', language), /100.*30.*2 GiB/);
        assert.match(translate('readive.hard_limit', language), /1,000.*300.*10 GiB/);
    }
});
