import assert from 'node:assert/strict';
import fs from 'node:fs';
import test from 'node:test';

const sources = {
    app: fs.readFileSync(new URL('./App.jsx', import.meta.url), 'utf8'),
    workspaceCss: fs.readFileSync(new URL('./styles/Workspace.css', import.meta.url), 'utf8'),
    folder: fs.readFileSync(new URL('./tabs/FolderTab.jsx', import.meta.url), 'utf8'),
    multiRenameDialog: fs.readFileSync(new URL('./components/MultiRenameDialog.jsx', import.meta.url), 'utf8'),
    fileTable: fs.readFileSync(new URL('./components/folder/FileTableView.jsx', import.meta.url), 'utf8'),
    folderGrid: fs.readFileSync(new URL('./hooks/useFolderGrid.js', import.meta.url), 'utf8'),
    thumbnailView: fs.readFileSync(new URL('./components/folder/ThumbnailView.jsx', import.meta.url), 'utf8'),
    tileView: fs.readFileSync(new URL('./components/folder/TileView.jsx', import.meta.url), 'utf8'),
    coverImage: fs.readFileSync(new URL('./components/folder/CoverImage.jsx', import.meta.url), 'utf8'),
    viewerStatusBadges: fs.readFileSync(new URL('./components/folder/ViewerStatusBadges.jsx', import.meta.url), 'utf8'),
    detailPanelDisclosure: fs.readFileSync(new URL('./components/folder/DetailPanelDisclosure.jsx', import.meta.url), 'utf8'),
    rubberSelection: fs.readFileSync(new URL('./hooks/useRafRubberSelection.js', import.meta.url), 'utf8'),
    folderToolbar: fs.readFileSync(new URL('./components/folder/FolderToolbar.jsx', import.meta.url), 'utf8'),
    folderPathBar: fs.readFileSync(new URL('./components/folder/FolderPathBar.jsx', import.meta.url), 'utf8'),
    detailPanel: [
        './components/folder/DetailPanel.jsx',
        './components/folder/ComicDetailPanel.jsx',
        './components/folder/BookDetailPanel.jsx',
        './components/folder/AudiobookDetailPanel.jsx',
        './components/folder/detailPanelCommon.jsx',
    ].map(file => fs.readFileSync(new URL(file, import.meta.url), 'utf8')).join('\n'),
    folderCss: fs.readFileSync(new URL('./styles/FolderTab.css', import.meta.url), 'utf8'),
    faIcon: fs.readFileSync(new URL('./components/FaIcon.jsx', import.meta.url), 'utf8'),
    metadata: [
        './tabs/MetadataTab.jsx',
        './metadata/comicMetadataFields.js',
        './metadata/bookMetadataFields.js',
        './metadata/audiobookMetadataFields.js',
        './components/metadata/ComicMetadataEditor.jsx',
        './components/metadata/MetadataTagInput.jsx',
        './components/metadata/BookMetadataEditor.jsx',
        './components/metadata/AudiobookMetadataEditor.jsx',
    ].map(file => fs.readFileSync(new URL(file, import.meta.url), 'utf8')).join('\n'),
    audiobookMetadataEditor: fs.readFileSync(new URL('./components/metadata/AudiobookMetadataEditor.jsx', import.meta.url), 'utf8'),
    audiobookMetadataFields: fs.readFileSync(new URL('./metadata/audiobookMetadataFields.js', import.meta.url), 'utf8'),
    organizer: fs.readFileSync(new URL('./tabs/OrganizerTab.jsx', import.meta.url), 'utf8'),
    organizerPolicy: fs.readFileSync(new URL('./organizerPolicy.js', import.meta.url), 'utf8'),
    organizerCss: fs.readFileSync(new URL('./styles/OrganizerTab.css', import.meta.url), 'utf8'),
    renamer: fs.readFileSync(new URL('./tabs/RenamerTab.jsx', import.meta.url), 'utf8'),
    settings: fs.readFileSync(new URL('./components/SettingsModal.jsx', import.meta.url), 'utf8'),
    sharing: fs.readFileSync(new URL('./tabs/SharingTab.jsx', import.meta.url), 'utf8'),
    sharingCss: fs.readFileSync(new URL('./styles/SharingTab.css', import.meta.url), 'utf8'),
    ipcHandlers: fs.readFileSync(new URL('../electron/ipcHandlers.js', import.meta.url), 'utf8'),
};

function assertInventory(sourceName, controls) {
    const source = sources[sourceName];
    for (const [label, fragment] of controls) {
        assert.ok(source.includes(fragment), `${label} 제어가 ${sourceName}에 있어야 합니다.`);
    }
}

test('14.3 input 전수 목록이 실제 제어와 연결되어 있다', () => {
    assertInventory('app', [
        ['설정 기반 언어 동기화', 'useI18n(config)'],
    ]);
    assertInventory('ipcHandlers', [
        ['설정 저장 시 메인 프로세스 언어 갱신', 'setLanguage(nextLang)'],
        ['등록 라이브러리 검색 IPC', "folder:searchLibraryFiles"],
        ['라이브러리 이동 증분 인덱스 IPC', "folder:applyLibraryMoveIndex"],
    ]);
    assertInventory('folder', [
        ['폴더 검색', 'value={searchQuery}'],
        ['등록 라이브러리 검색 API', 'searchLibraryFiles'],
        ['등록 라이브러리 검색 placeholder', 'folder_search_library_ph'],
        ['폴더/파일 단일 이름 변경 내부 입력 다이얼로그', 'requestTextInput'],
        ['폴더 이름 변경 입력 필드', 'folder-tree-rename-input'],
        ['파일 이름 변경 입력 필드', 'folder-file-rename-input'],
        ['폴더 탭 숨김 상태 단축키 차단', 'isFolderTabVisible'],
        ['폴더 탭 이름 변경 단축키 분기', 'handleRenameShortcut'],
        ['탐색기 패널 포커스 추적', "markFolderPanelFocus('explorer')"],
        ['리스트 패널 포커스 추적', "markFolderPanelFocus('list')"],
        ['여러 파일 이름 변경 공용 컴포넌트', '<MultiRenameDialog'],
        ['레이아웃 이름 저장', "t('dlg_save_lay_msg')"],
        ['현재·저장된 레이아웃 편집 대상', 'id="layout-edit-target"'],
        ['경로 이동 입력 영역', '<FolderPathBar'],
        ['경로 이동 단축키', "isShortcutKey(event, 'l')"],
        ['보이는 항목 표지 지연 로드 큐', 'handleVisibleFilesChange'],
        ['표지 지연 로드 동시성 제한', 'COVER_PREVIEW_CONCURRENCY'],
    ]);
    assertInventory('folderPathBar', [
        ['경로 이동 라벨', "t('fm_title')"],
        ['경로 이동 입력', 'id="folder-goto-path-input"'],
        ['최근 경로 목록', 'role="listbox"'],
    ]);
    assertInventory('fileTable', [
        ['리스트 보이는 항목 표지 요청', 'onVisibleFilesChange?.(visibleCoverRows)'],
    ]);
    assertInventory('folderGrid', [
        ['화면 근처 표지 조회', 'layout.visible(viewport.scrollTop)'],
        ['현재 창에 있는 표지 요청', 'onVisibleFilesChange?.(items)'],
    ]);
    for (const view of ['thumbnailView', 'tileView']) {
        const grid = sources[view].match(/useFolderGrid\(\{([^}]*)\}\)/)?.[1] || '';
        for (const handler of ['onScroll', 'onVisibleFilesChange', 'onFirstRowHeightChange']) {
            assert.ok(grid.split(',').some(value => value.trim() === handler), view + '의 ' + handler + ' 전달');
        }
        if (view === 'tileView') assert.match(grid, /\btiles\s*:\s*true\b/);
    }
    assertInventory('organizer', [
        ['구조 정리 출력 경로', 'item.out_path'],
        ['구조 정리 하위 항목 다중 선택', 'useFileSelection(visibleVolumeRows)'],
        ['구조 정리 하위 항목 다중 이름 변경', 'executeVolumeMultiRename'],
        ['구조 정리 탭 숨김 상태 단축키 차단', 'isOrganizerTabVisible'],
        ['구조 정리 작업 리스트 키보드 포커스', 'tabIndex={0}'],
        ['구조 정리 원본 디렉터리 그룹', 'groupOrganizerItems(fileList, runtimePlatform)'],
        ['구조 정리 1뎁스 폴더 아이콘', 'className="org-icon"><UiIcon name="Folder"'],
        ['구조 정리 2뎁스 압축 파일 아이콘', 'className="org-icon"><UiIcon name="FileArchive"'],
    ]);
    assertInventory('multiRenameDialog', [
        ['여러 파일 이름 변경 기존 형식', 'value={oldPattern}'],
        ['여러 파일 이름 변경 새 형식', 'value={newPattern}'],
        ['여러 파일 이름 변경 ESC 닫기', 'useModalAccessibility(true, () => { if (!executing) onClose(); })'],
    ]);
    assertInventory('renamer', [
        ['내부 파일명 custom pattern', 'value={customText}'],
        ['내부 파일명 시작 번호', 'value={startNum}'],
        ['내부 파일명 표지 미리보기 빈 상태', '<CoverArtwork fallbackAlt={activeArchive ?'],
        ['내부 파일명 내부 미리보기 빈 상태', '<CoverArtwork fallbackAlt={activeEntry ?'],
    ]);
    assertInventory('metadata', [
        ['메타데이터 검색어', 'value={searchQuery}'],
        ['ComicInfo 필드 정의', 'const META_FIELDS'],
        ['ComicInfo multiline 입력', "field.type === 'textarea'"],
        ['ComicInfo tag 입력', 'renderDualTextarea'],
        ['ComicInfo tag 칩 입력', 'function TagInput'],
        ['ComicInfo tag 추가 정규화', 'joinTagValues'],
        ['ComicInfo tag 칩 클래스', 'meta-tag-chip'],
        ['ComicInfo 권 정수 입력', "{ id: 'Volume', labelKey: 't3_f_vol', type: 'number' }"],
        ['ComicInfo 화 문자열 입력', "{ id: 'Number', labelKey: 't3_f_num', type: 'text' }"],
        ['메타데이터 소수 입력 모드', "field.type === 'decimal' ? 'decimal'"],
        ['메타데이터 소수 입력 정규화', 'normalizeMetadataDecimal(nextValue)'],
        ['메타데이터 자동 제목 권화 동시 적용', 'applyInferredMetadataField(item.metadata || {}, inferred, field)'],
        ['메타데이터 시리즈 전체 일괄 복사', 'applyBatchMetadataFields(item.metadata || {}, batchMetadata, currentMetaFieldIds, applyEmpty)'],
        ['메타데이터 시리즈 전체 자동 후처리', 'applySeriesAutoMetadata(copiedMetadata, inferred, {'],
        ['텍스트 시리즈 일괄 적용 권화 보존', 'preserveNumber: isTxtMetadataItem(item)'],
        ['메타데이터 아이템 수정일 표시', 'metadataModifiedDate(file)'],
        ['메타데이터 아이템 수정일 fallback', "'No Data'"],
        ['메타데이터 파일명 중간 말줄임 분리', 'splitMetadataFileDisplayName(file.name)'],
        ['메타데이터 파일명 끝부분 보존', 'meta-tree-file-name-tail'],
        ['메타데이터 트리 전체 선택 버튼', 'className={`meta-tree-toggle-all'],
        ['메타데이터 트리 전체 선택 카운트', 'meta-tree-toggle-count'],
        ['메타데이터 폴더 원클릭 접기 펼치기', 'toggleGroupCollapsed(groupName)'],
        ['메타데이터 폴더 원클릭 핸들러', 'onClick={() => handleGroupClick(dir.name)}'],
        ['메타데이터 작업 리스트 키보드 포커스', 'ref={treeContainerRef}'],
        ['메타데이터 작업 리스트 활성 상태 유지', 'metadataTreeKeyboardActiveRef'],
        ['메타데이터 작업 리스트 방향키 핸들러', 'handleMetadataTreeKeyDown'],
        ['메타데이터 작업 리스트 보이는 항목 순회', 'metadataTreeVisibleNodes(groupedItems, collapsedGroups)'],
        ['메타데이터 작업 리스트 선택 행 스크롤', "querySelectorAll('[data-meta-tree-key]')"],
        ['메타데이터 작업 리스트 위 이동', "event.key === 'ArrowUp'"],
        ['메타데이터 작업 리스트 아래 이동', "event.key === 'ArrowDown'"],
        ['메타데이터 작업 리스트 폴더 접기', "event.key === 'ArrowLeft'"],
        ['메타데이터 작업 리스트 폴더 펼치기', "event.key === 'ArrowRight'"],
        ['메타데이터 검색형 select 필드 제한', "SEARCHABLE_SELECT_FIELDS = new Set(['SeriesGroup', 'Format', 'AgeRating'])"],
        ['메타데이터 검색형 select 컴포넌트', 'function SearchableSelect'],
        ['메타데이터 시리즈 그룹 후보 수집', 'seriesGroupOptions'],
        ['메타데이터 저장 시리즈 그룹 후보 상태', 'savedSeriesGroupOptions'],
        ['메타데이터 DB 시리즈 그룹 후보 반영', 'rememberSeriesGroupOptions(result.seriesGroupOptions || [])'],
        ['메타데이터 저장 성공 시리즈 그룹 후보 반영', 'savedGroupTargets.map(item => item.metadata?.SeriesGroup)'],
        ['메타데이터 포맷 Python i18n 후보', 'const FORMAT_OPTIONS'],
        ['메타데이터 포맷 WebComic 후보', "'WebComic'"],
        ['메타데이터 포맷 Digital 후보', "'Digital'"],
        ['메타데이터 연령등급 Python i18n 후보', 'const AGE_RATING_OPTIONS'],
        ['ComicInfo 표준 연령등급 후보', 'COMICINFO_AGE_RATINGS'],
        ['메타데이터 읽기 방향 Python i18n 후보', 'const MANGA_READING_OPTIONS'],
        ['메타데이터 읽기 방향 우좌 후보', "'YesAndRightToLeft'"],
        ['API 검색 다이얼로그 검색어', 'value={dialogQuery}'],
        ['EPUB 표지 내부 이미지 목록 IPC', 'listMetadataEpubImages'],
        ['EPUB 표지 내부 이미지 선택 IPC', 'loadMetadataEpubImage'],
        ['EPUB 표지 로컬 이미지 선택 IPC', 'loadMetadataImageFile'],
        ['EPUB 표지 API 캐시 IPC', 'cacheMetadataRemoteCover'],
        ['EPUB 표지 저장 지시값', 'epubCoverChange'],
        ['EPUB 표지 도구 클래스', 'meta-epub-cover-tools'],
        ['EPUB 표지 기본정보 필드 주입', 'renderCoverField?.()'],
        ['EPUB 표지 해상도 표시', 'meta-epub-cover-resolution'],
        ['리디 표지 원본 URL 사용', 'ridiOriginalCoverUrl'],
        ['리디 표지 xxlarge 요청', 'xxlarge?dpi=xxhdpi#1'],
        ['API 검색 결과 표지 사용 버튼', "t('metadata_search_settings.useCover')"],
    ]);
    assertInventory('settings', [
        ['형식별 뷰어 경로', "localConfig.viewer_paths?.[option.key] || ''"],
        ['코믹 뷰어 연결 확장자 안내', 'viewer_type_comic_extensions'],
        ['API secret key', 'renderSecretInput'],
        ['TTS API key 탭', "activeTab === 'ttsApi'"],
        ['TTS API key 탭 문구', 'tab_tts_api_key'],
        ['TTS 전용 OpenAI API key', "renderSecretInput('tts_openai_key'"],
        ['TTS 전용 Google 인증 정보', "renderSecretInput('tts_google_key'"],
        ['태그 치환 규칙 textarea', "localConfig.api_keys?.tag_rules || ''"],
    ]);
    assertInventory('sharing', [
        ['서버 주소 선택', 'id="sharing-server-address"'],
        ['공유 서버 포트 수정 안내', 'tab_sharing_port_desc'],
        ['프로토콜별 서버 포트', 'id={`${key}-port`}'],
        ['프로토콜별 서버 카드', 'sharingProtocols.map('],
        ['WebDAV 아이디', 'id="webdav-id"'],
        ['WebDAV 비밀번호', 'id="webdav-password"'],
    ]);
    assertInventory('sharingCss', [
        ['서버 주소 select 스타일', '.sharing-input-select'],
        ['서버 상태 로그 텍스트 선택', 'user-select: text'],
    ]);
});

test('작업 화면은 외부 링크와 아이콘 전용 환경 설정 버튼을 제공한다', () => {
    assertInventory('app', [
        ['Discord URL import', 'DISCORD_URL'],
        ['Discord 버튼', "openExternal(DISCORD_URL)"],
        ['Discord 아이콘', 'name="discord"'],
        ['Discord 버그 신고 및 건의 문구', "t('btn_issue')"],
        ['Discord 버그 신고 및 건의 접근성 이름', "aria-label={t('btn_issue')}"],
        ['매뉴얼 URL import', 'MANUAL_URL'],
        ['매뉴얼 버튼', "openExternal(MANUAL_URL)"],
        ['매뉴얼 아이콘', 'name="BookOpen"'],
        ['매뉴얼 문구', "t('btn_manual')"],
        ['환경 설정 아이콘 전용 버튼', 'className="ui-icon-button top-btn-settings"'],
        ['환경 설정 아이콘', 'name="Settings"'],
        ['환경 설정 접근성 이름', "aria-label={t('settings_btn')}"],
    ]);
    assert.doesNotMatch(sources.app, /<UiIcon name="Settings" \/>\{t\('settings_btn'\)\}/);
    assert.doesNotMatch(sources.app, /openExternal\?\.\(ISSUE_URL\)/);
    assert.match(sources.app, /className="workspace-utilities"[\s\S]*?className="top-language-switcher"[\s\S]*?className="ui-icon-button top-btn-settings"/);
    assert.doesNotMatch(sources.app, /className="workspace-support"[\s\S]*?top-language-switcher/);
    assert.match(sources.app, /className="workspace-support"[\s\S]*?AppSupportActions/);
    assert.match(sources.workspaceCss, /\.workspace-header\s*\{[\s\S]*?var\(--control-height-lg\)/);
    assert.match(sources.workspaceCss, /\.workspace-support \.top-btn\s*\{[\s\S]*?var\(--control-height-sm\)/);
});

test('폴더 탭은 Electron 미지원 window.prompt 대신 내부 입력 다이얼로그를 사용한다', () => {
    assert.doesNotMatch(sources.folder, /window\.prompt/);
    assertInventory('folder', [
        ['공용 텍스트 입력 다이얼로그', 'function TextInputDialog'],
        ['텍스트 입력 다이얼로그 상태', 'textInputDialog'],
        ['텍스트 입력 확인 콜백', 'closeTextInputDialog(value)'],
        ['레이아웃 이름 저장 입력 필드', 'folder-layout-save-input'],
    ]);
});

test('14.4 dropdown 전수 목록이 실제 제어와 연결되어 있다', () => {
    assertInventory('settings', [
        ['환경설정 언어', 'LANGUAGE_OPTIONS.map'],
        ['완료 알림 소리', 'soundOptions.map'],
        ['폰트', "localConfig.font_family || 'Noto Sans KR'"],
        ['폰트 배율', 'localConfig.font_scale || 100'],
        ['출력 포맷', "localConfig.target_format || 'none'"],
        ['내부 파일명 변경 재압축 강도', "localConfig.renamer_archive_compression || 'auto'"],
        ['AI provider', 'value={aiProvider}'],
    ]);
    assertInventory('folderToolbar', [
        ['폴더 그룹 기준', 'groupLabels'],
        ['폴더 필터 checkable action', 'metadataMissingOnly'],
        ['폴더 정렬 기준/순서', 'FOLDER_SORT_KEYS.map'],
        ['저장 레이아웃 적용', 'onApplyLayout'],
    ]);
    assertInventory('folder', [
        ['저장 레이아웃 삭제 확인', "t('layout_delete_confirm', [name])"],
        ['라이브러리 이동 대상', 'id="library-move-select"'],
        ['라이브러리 이동 요약', 'className="library-move-summary"'],
        ['라이브러리 이동 옵션', 'library_move_option'],
        ['라이브러리 이동 미리보기 개수', 'library_move_preview_count'],
        ['라이브러리 이동 일괄 충돌 확인', 'findLibraryMoveConflicts'],
        ['라이브러리 이동 즉시 상태 표시', 'folder:libraryMove'],
        ['라이브러리 이동 슬라이드 항목 표시', 'slideItemReady'],
        ['라이브러리 이동 상태 문구', 'library_move_status_prepare'],
    ]);
    assertInventory('multiRenameDialog', [
        ['여러 파일 이름 변경 순번 위치', 'value={sequencePosition}'],
        ['여러 파일 이름 변경 취소 버튼', 'multi-rename-cancel'],
    ]);
    assertInventory('renamer', [
        ['내부 파일명 패턴', 'value={patternIndex}'],
    ]);
    assertInventory('metadata', [
        ['메타데이터 검색 API', 'value={apiSource}'],
        ['메타데이터 combo', "field.type === 'select'"],
        ['API 검색 다이얼로그 API', 'value={dialogApi}'],
    ]);
});

test('내부 파일명 변경 리스트는 키보드 이동과 대상 삭제를 지원한다', () => {
    assertInventory('renamer', [
        ['대상 압축 파일 리스트 키보드 핸들러', 'handleArchiveTableKeyDown'],
        ['내부 파일 리스트 키보드 핸들러', 'handleInnerTableKeyDown'],
        ['대상 압축 파일 리스트 포커스', 'ref={archiveTableRef}'],
        ['내부 파일 리스트 포커스', 'ref={innerTableRef}'],
        ['방향키 아래 이동', "event.key === 'ArrowDown'"],
        ['대상 압축 파일 Delete 삭제', "event.key === 'Delete'"],
        ['대상 압축 파일 삭제 컬럼', "{t('btn_remove')}</th>"],
        ['대상 압축 파일 행 삭제 버튼', 'className="renamer-archive-delete-btn"'],
        ['대상 압축 파일 행 삭제 동작', 'handleRemoveArchive(file.id)'],
        ['sticky 헤더 고려 선택 행 스크롤', 'scrollTableRowIntoView'],
        ['내부 파일 삭제 체크박스', "t('renamer.delete_entry')"],
        ['내부 파일 삭제 상태', 'entry.deleteChecked'],
        ['내부 파일 삭제 토글', 'handleToggleEntryDelete'],
    ]);
});

test('내부 파일명 변경 대상 리스트는 출력 포맷 변경 배지를 표시한다', () => {
    assertInventory('renamer', [
        ['대상 압축 파일 포맷 변경 배지 계산', 'archiveChangeBadges(file, config)'],
        ['대상 압축 파일 포맷 변경 배지 클래스', 'renamer-format-badge'],
        ['대상 압축 파일 누락페이지 컬럼', "t('col_missing_pages')"],
        ['대상 압축 파일 누락페이지 값', 'file.missingPages ||'],
        ['대상 압축 파일 누락페이지 스타일', 'renamer-missing-pages'],
    ]);
});

test('압축 파일 구조 정리 로컬 툴바는 공통 파일 액션을 중복 노출하지 않는다', () => {
    const start = sources.organizer.indexOf('className="org-local-toolbar"');
    assert.notEqual(start, -1);
    const end = sources.organizer.indexOf('<div className="org-content-area"', start);
    const block = sources.organizer.slice(start, end);
    assert.doesNotMatch(block, /t\('add_folder'\)/);
    assert.doesNotMatch(block, /t\('add_file'\)/);
    assert.doesNotMatch(block, /t\('clear_all'\)/);
    assert.match(block, /t\('org_expand_collapse_all'\)/);
    assert.match(block, /t\('org_batch_folder_menu'\)/);
    assert.match(block, /t\('org_default_path'\)/);
    assert.match(block, /t\('org_title_path'\)/);
    assert.match(block, /t\('org_filename_path'\)/);
});

test('압축 파일 구조 정리는 하위 항목 다중 선택과 공용 이름 변경을 사용한다', () => {
    assertInventory('organizer', [
        ['하위 항목 선택 경로', 'selectedVolumePathSet.has(volumeRow.path)'],
        ['하위 항목 활성 선택 표시', "activeVolumePath === volumeRow.path"],
        ['하위 항목 드래그 범위 선택 시작', 'onMouseDown={event => handleVolumeRowMouseDown(volumeRow, event, volumeIndex)}'],
        ['하위 항목 드래그 영역 표시', 'ref={volumeSelectionBoxRef}'],
        ['하위 항목 드래그 영역 선택 계산', 'onMouseMove={volumeRubberSelection.update}'],
        ['하위 항목 드래그 영역 선택 반영', 'onSelectPaths: selectVolumePaths'],
        ['하위 항목 드래그 선택 확정', 'volumeRubberSelection.commit()'],
        ['폴더명 드롭다운 메뉴 버튼', "t('org_folder_menu')"],
        ['폴더명 드롭다운 메뉴 상태', 'openFolderMenuId === item.id'],
        ['폴더명 드롭다운 마우스 오버 열기', 'onMouseEnter={() => openFolderRowMenu(item.id)}'],
        ['폴더명 드롭다운 마우스 아웃 닫기', 'onMouseLeave={() => closeFolderRowMenu(item.id)}'],
        ['폴더명 파일명 항목', "t('org_filename_path')"],
        ['폴더명 파일명 메뉴 연결', "handleFolderMenuAction(item, 'filename')"],
        ['폴더명 그룹 내 원본별 파일명 경로 적용', "mode === 'filename' ? filenameOutputPath(source)"],
        ['일괄 드롭다운 메뉴 버튼', "t('org_batch_menu')"],
        ['일괄 드롭다운 메뉴 상태', 'openBatchMenuId === item.id'],
        ['일괄 드롭다운 마우스 오버 열기', 'onMouseEnter={() => openBatchRowMenu(item.id)}'],
        ['일괄 드롭다운 마우스 아웃 닫기', 'onMouseLeave={() => closeBatchRowMenu(item.id)}'],
        ['일괄 드롭다운 메뉴 액션', 'renderBatchFilenameOptions(item.id)'],
        ['일괄 기존 파일명 버튼', "t('org_batch_original_name')"],
        ['일괄 제목추출 버튼', "t('org_batch_extracted_title')"],
        ['분석 결과 추출명 보존', 'hydrateOrganizerItem(item)'],
        ['일괄 조작 전 추출명 고정', 'preserveOrganizerExtractedTitle(volume)'],
        ['작업 리스트 빈 영역 선택 해제', "event.target.closest('.org-tree-row')"],
        ['작업 리스트 빈 영역 하위 선택 해제', 'clearVolumeSelection();'],
        ['다중 이름 변경 단축키', "event.shiftKey && isShortcutKey(event, 'r')"],
        ['하위 항목 클릭 시 작업 리스트 포커스', 'treeBodyRef.current?.focus'],
        ['공용 이름 변경 실행 연결', 'onExecute={executeVolumeMultiRename}'],
    ]);
    assertInventory('organizerPolicy', [
        ['일괄 기존 파일명에 원본 압축 파일 정보 적용', 'organizerOriginalFilenameName(preserved, item)'],
        ['일괄 제목추출 적용', 'organizerExtractedTitleName(preserved)'],
    ]);
    assertInventory('organizerCss', [
        ['하위 항목 드래그 영역 스타일', '.org-drag-selection-box'],
        ['행 드롭다운 메뉴 스타일', '.org-row-menu'],
        ['행 드롭다운 hover 이탈 방지 위치', 'top: 100%;'],
    ]);
    assertInventory('rubberSelection', [
        ['드래그 선택 프레임 단위 계산', 'window.requestAnimationFrame(applySelection)'],
        ['드래그 선택 영역과 항목 교차 확인', 'itemRect.right >= left'],
        ['드래그 선택 경로 수집', 'selectedElements.map(itemPath).filter(Boolean)'],
        ['드래그 종료 시 선택 경로 반영', 'onSelectPaths?.(selectedPathsRef.current)'],
    ]);
    assert.doesNotMatch(sources.organizer, /OrganizerFilenameDialog|org-filename-input|openVolumeEditor|editingVolume|org-context-menu/);
    assert.doesNotMatch(sources.organizer, /image_count\}p/);
});

test('압축 파일 구조 정리 일괄 메뉴는 폴더명 추출을 적용한다', () => {
    assertInventory('organizer', [
        ['일괄 폴더명 추출 버튼', "t('org_batch_folder_name')"],
        ['일괄 폴더명 추출 액션', "handleBatchMenuAction(itemId, 'folder')"],
    ]);
    assertInventory('organizerPolicy', [
        ['일괄 폴더명 추출 작업 항목과 기존 권수 전달', 'organizerFolderName(item, preserved)'],
    ]);
});

test('여러 파일 이름 변경 UI는 공용 컴포넌트로 분리된다', () => {
    assertInventory('multiRenameDialog', [
        ['미리보기 컬럼 폭 상태', 'columnWidths'],
        ['미리보기 컬럼 리사이저', 'multi-rename-column-resizer'],
        ['미리보기 컬럼 자동 리사이즈', 'autoResizeColumn'],
        ['미리보기 컬럼 더블클릭 자동 리사이즈', 'onDoubleClick'],
        ['변경된 새 파일명 색상 클래스', 'rename-new-name-changed'],
        ['미리보기 갱신 표시 지연 상태', 'previewProgressVisible'],
        ['파일 객체 배경 갱신에 흔들리지 않는 미리보기 기준', 'renameFilesSignature'],
    ]);
    assertInventory('folder', [
        ['폴더 탭 공용 다중 이름 변경', '<MultiRenameDialog'],
    ]);
    assertInventory('organizer', [
        ['구조 정리 공용 다중 이름 변경', '<MultiRenameDialog'],
    ]);
});

test('폴더 탭 컨텍스트 메뉴는 기존 Python 메뉴 항목과 단축키를 노출한다', () => {
    assertInventory('folder', [
        ['컨텍스트 메뉴 단축키 표시', 'folder-context-menu-shortcut'],
        ['탐색기 폴더 이름 변경 단축키', 'shortcut="Shift+R"'],
        ['탐색기 폴더 구조 정리 단축키', 'shortcut="F1"'],
        ['탐색기 폴더 내부 이름 변경 단축키', 'shortcut="F2"'],
        ['탐색기 폴더 메타데이터 편집 단축키', 'shortcut="F3"'],
        ['탐색기 폴더 삭제 단축키', 'shortcut="Del"'],
        ['리스트 파일 강제 업데이트', "t('action_update_files')"],
        ['리스트 이름 변경 취소', "t('tf_undo_rename')"],
        ['리스트 전체 선택', "t('action_sel_all')"],
        ['리스트 primary modifier 단축키 표시', 'formatPrimaryShortcut'],
        ['리스트 primary modifier 선택', 'hasPrimaryModifier(event, runtimePlatform)'],
        ['리스트 새로고침 단축키', 'shortcut="F5"'],
    ]);
});

test('경로 표시줄 새로고침은 현재 읽기 목록을 갱신하고 일반 폴더는 강제 스캔한다', () => {
    assert.match(
        sources.folder,
        /<FolderPathBar[\s\S]*onRefresh=\{\(\) => isReadingList \? handleRefresh\(\) : handleSmartRefresh\(true\)\}/,
    );
    assert.match(sources.folder, /const handleRefresh = useCallback\(async \(\) => \{[\s\S]*?if \(isReadingList\) \{\s*await refreshActiveReadingList\(\);\s*return;/);
    assert.match(
        sources.folder,
        /event\.key === 'F5'[\s\S]*handleRefreshShortcut\(\)/,
    );
});

test('리스트 패널 사이드바 토글은 SVG 아이콘과 접근성 상태를 제공한다', () => {
    assertInventory('folder', [
        ['왼쪽 사이드바 SVG 아이콘', "import leftSidebarIcon from '../images/left_sidebar.svg'"],
        ['사이드바 아이콘 이미지', 'src={leftSidebarIcon}'],
        ['사이드바 토글 접근성 이름', "aria-label={t(isSidebarVisible ? 'folder_sidebar_on' : 'folder_sidebar_off')}"],
        ['사이드바 토글 활성 상태', 'aria-pressed={isSidebarVisible}'],
    ]);
    assertInventory('folderCss', [
        ['사이드바 아이콘 버튼 스타일', '.folder-list-sidebar-toggle'],
        ['사이드바 SVG 아이콘 스타일', '.folder-list-sidebar-toggle-icon'],
    ]);
});

test('폴더 헤더 새로고침과 F5는 탐색기와 현재 목록을 함께 갱신한다', () => {
    assertInventory('folder', [
        ['폴더 헤더 새로고침 연결', 'onRefresh={handleRefreshTree}'],
        ['폴더 헤더 새로고침 진행 상태', 'refreshing={folderRefreshBusy}'],
        ['폴더 헤더 중복 새로고침 방지', 'refreshDisabled={folderRefreshBusy}'],
        ['F5 단축키 핸들러', 'handleRefreshShortcut()'],
    ]);
    assert.match(
        sources.folder,
        /const handleRefreshShortcut = useCallback\(async \(\) => \{\s*await handleRefreshTree\(\);\s*\}, \[handleRefreshTree\]\)/,
    );
});

test('폴더 탭 패널 splitter는 드래그 중 React 상태 갱신을 프레임 단위로 제한한다', () => {
    assertInventory('folder', [
        ['패널 리사이즈 가이드 생성', 'createFolderResizeGuide'],
        ['패널 리사이즈 가이드 이동', 'updateFolderResizeGuide'],
        ['패널 리사이즈 가이드 제거', 'guide?.remove()'],
        ['패널 리사이즈 중 측정 업데이트 보류', 'panelResizingRef'],
        ['리사이즈 중 ResizeObserver 상태 갱신 차단', 'if (!panelResizingRef.current) updateRightPanelWidth()'],
        ['패널 리사이즈 프레임 예약', 'window.requestAnimationFrame'],
        ['좌우 splitter 종료 시 상태 커밋', 'setLeftPanelWidth(current => current === savedWidth ? current : savedWidth)'],
        ['아래 상세패널 splitter 종료 시 높이 커밋', 'setDetailPanelHeight(savedSize)'],
        ['우측 상세패널 splitter 종료 시 너비 커밋', 'if (isDetailPanelRight) setDetailPanelWidth(savedSize)'],
    ]);
    assertInventory('folderCss', [
        ['패널 리사이즈 중 선택 방지', 'body.is-resizing-panel'],
        ['좌우 패널 리사이즈 커서', 'body.is-resizing-folder-horizontal'],
        ['상하 패널 리사이즈 커서', 'body.is-resizing-folder-vertical'],
        ['패널 리사이즈 중 포인터 이벤트 차단', 'pointer-events: none'],
        ['패널 리사이즈 가이드 스타일', '.folder-resize-guide'],
    ]);
    const detailResize = sources.folder.slice(sources.folder.indexOf('const startDetailResize ='), sources.folder.indexOf('const handleSort ='));
    const pointerMove = detailResize.slice(detailResize.indexOf('const handleMove ='), detailResize.indexOf('const handleUp ='));
    assert.match(pointerMove, /window\.requestAnimationFrame[\s\S]*updateFolderResizeGuide/);
    assert.doesNotMatch(pointerMove, /setDetailPanel(?:Height|Width)/);
    assert.match(detailResize, /const handleUp = [\s\S]*setDetailPanelWidth\(savedSize\)[\s\S]*setDetailPanelHeight\(savedSize\)/);
});

test('이름 바꾸기 미리보기는 컬럼 크기 조절과 변경 색상 표시를 제공한다', () => {
    assertInventory('multiRenameDialog', [
        ['미리보기 컬럼 폭 상태', 'columnWidths'],
        ['미리보기 컬럼 리사이저', 'multi-rename-column-resizer'],
        ['미리보기 컬럼 자동 리사이즈', 'autoResizeColumn'],
        ['미리보기 컬럼 더블클릭 자동 리사이즈', 'onDoubleClick'],
        ['변경된 새 파일명 색상 클래스', 'rename-new-name-changed'],
    ]);
});

test('자세히 보기 테이블도 빈 영역 드래그 선택 콜백을 받는다', () => {
    assertInventory('folder', [
        ['테이블 드래그 선택 콜백 전달', 'onDragSelect={selectPaths}'],
    ]);
});

test('파일 보기 항목은 mouseup에서 선택 상태를 확정한다', () => {
    assertInventory('fileTable', [
        ['테이블 mouseup 선택 확정', 'onMouseUp={(event) => handleRowMouseUp(file, event, fileIndex)}'],
        ['테이블 마우스 click 재선택 방지', 'if (e.detail > 0) return;'],
    ]);
    assertInventory('thumbnailView', [
        ['썸네일 mouseup 선택 확정', 'onMouseUp={(event) => handleItemMouseUp(file, event, fileIndex)}'],
        ['썸네일 마우스 click 재선택 방지', 'if (e.detail > 0) return;'],
    ]);
    assertInventory('tileView', [
        ['타일 mouseup 선택 확정', 'onMouseUp={(event) => handleItemMouseUp(file, event, fileIndex)}'],
        ['타일 마우스 click 재선택 방지', 'if (e.detail > 0) return;'],
    ]);
});

test('폴더 탭은 앱 공통 하단 상태바와 중복되는 자체 상태바를 렌더링하지 않는다', () => {
    assert.equal(sources.folder.includes('className="global-status-bar"'), false);
});

test('폴더 빈 상태 이미지는 보기 영역 중앙에 고정된다', () => {
    assertInventory('folderCss', [
        ['폴더 빈 상태 오버레이', '.empty-folder-page'],
        ['폴더 빈 상태 절대 배치', 'position: absolute;'],
        ['폴더 빈 상태 전체 영역', 'inset: 0;'],
        ['폴더 빈 상태 중앙 정렬', 'justify-content: center;'],
    ]);
});

test('썸네일 모드는 커버 카드 오버레이 디자인을 사용한다', () => {
    assertInventory('thumbnailView', [
        ['썸네일 커버 카드 구조', 'thumbnail-cover-card'],
        ['썸네일 평점 배지', 'thumbnail-rating-badge'],
        ['썸네일 공통 상태 배지', '<ViewerStatusBadgeRow'],
        ['썸네일 페이지 수 전달', 'pageText={displayPages(file) ? `${displayPages(file)}p` : \'\'}'],
    ]);
    assertInventory('viewerStatusBadges', [
        ['공통 페이지 수 배지 표시', '{pageText && <span className="viewer-page-count-badge">{pageText}</span>}'],
    ]);
});

test('폴더 커버 이미지는 보이는 항목에만 로딩 스피너를 표시한다', () => {
    assertInventory('coverImage', [
        ['커버 로딩 스피너 기본 지원', 'showLoadingIndicator = true'],
        ['커버 로딩 스피너 명시 조건', 'showLoadingIndicator && !loaded'],
    ]);
    assertInventory('fileTable', [
        ['테이블 커버 스피너 가시 항목 제한', 'visibleCoverPathSet.has(file.path)'],
    ]);
    assertInventory('thumbnailView', [
        ['썸네일 커버 스피너 가시 항목 제한', 'virtualRows.map(row =>'],
        ['썸네일 커버 스피너 렌더링', 'showLoadingIndicator'],
    ]);
    assertInventory('tileView', [
        ['타일 커버 스피너 가시 항목 제한', 'virtualRows.map(row =>'],
        ['타일 커버 스피너 렌더링', 'showLoadingIndicator'],
    ]);
    assertInventory('folderCss', [
        ['커버 로딩 컨테이너 상대 배치', '.folder-cover-loading'],
        ['타일 커버 스피너 절대 배치 유지', '.tile-image .folder-cover-spinner'],
        ['커버 로딩 스피너 지연 표시', 'folder-cover-spinner-delay'],
    ]);
});

test('폴더 커버 이미지는 이미 로드한 썸네일을 재진입 시 즉시 표시 상태로 시작한다', () => {
    assertInventory('coverImage', [
        ['로드 완료 커버 URL 캐시 제한', 'LOADED_COVER_SRC_CACHE_LIMIT'],
        ['로드 완료 커버 URL 기억', 'rememberLoadedCoverSource(src)'],
        ['초기 로드 상태 캐시 재사용', 'useState(() => isCoverSourceLoaded(src))'],
        ['src 변경 시 캐시 상태 적용', 'setLoaded(isCoverSourceLoaded(src))'],
    ]);
});

test('상세보기 패널은 선택 항목 내용 높이에 맞춰 자동 조절한다', () => {
    assertInventory('folder', [
        ['상세보기 내용 높이 변경 핸들러', 'handleDetailContentHeightChange'],
        ['상세보기 내용 높이 콜백 연결', 'onContentHeightChange={handleDetailContentHeightChange}'],
    ]);
});

test('상세보기 패널 접기 상태는 선택 항목과 독립적으로 유지한다', () => {
    assertInventory('folder', [
        ['상세보기 독립 접기 상태', 'const [isDetailPanelCollapsed, setIsDetailPanelCollapsed] = useState(false)'],
        ['상세보기 접기 상태 토글', 'setIsDetailPanelCollapsed(current => !current)'],
        ['상세보기 토글 확장 상태', 'aria-expanded={!isDetailPanelCollapsed}'],
        ['상세보기 토글 제어 대상', 'aria-controls="folder-detail-panel"'],
        ['상세보기 접힘 컴포넌트', '<DetailPanelDisclosure'],
        ['상세보기 접힘 상태 전달', 'open={!isDetailPanelCollapsed}'],
    ]);
    assertInventory('detailPanelDisclosure', [
        ['상세보기 토글 제어 대상 ID', 'id="folder-detail-panel"'],
        ['상세보기 접기 모션 완료 후 숨김', 'hidden={!visible}'],
        ['접힌 상세보기 접근성 숨김', 'aria-hidden={!open}'],
        ['접힌 상세보기 입력 차단', "inert={open ? undefined : ''}"],
    ]);
    assert.match(
        sources.folder,
        /folder-view-tools[\s\S]*folder-detail-panel-toggle[\s\S]*browse-actions/,
        '상세보기 토글은 보기 방식과 파일 작업 사이에 배치되어야 합니다.',
    );
    assert.match(
        sources.folder,
        /folder-detail-resizer-row[\s\S]*folder-resizer-horizontal[\s\S]*?\/>\s*<button type="button" className="folder-detail-edge-toggle"/,
        '선택 여부에 관계없이 경계선에서 상세 패널을 접거나 펼칠 수 있어야 합니다.',
    );
    assertInventory('folderCss', [
        ['상세보기 리사이저 바 스타일', '.folder-detail-resizer-row'],
        ['상세보기 토글 버튼 스타일', '.folder-detail-panel-toggle'],
        ['숨겨진 상세보기 패널 제거', '.detail-panel-wrap[hidden]'],
    ]);
});

test('상세보기 패널은 링크 열기와 메타데이터 값 스타일을 제공한다', () => {
    assertInventory('detailPanel', [
        ['상세보기 링크 외부 열기', 'openExternalLink(value)'],
        ['상세보기 링크 역할', 'role="link"'],
        ['상세보기 링크 키보드 실행', "event.key !== 'Enter' && event.key !== ' '"],
        ['상세보기 등장인물 users 아이콘', 'icon="users"'],
    ]);
    assertInventory('folderCss', [
        ['상세보기 메타데이터 값 색상', 'color: var(--ui-ink, rgba(255, 255, 255, 0.8));'],
        ['상세보기 메타데이터 값 굵기', 'font-weight: normal;'],
        ['상세보기 링크 색상', '.metadata-link-value'],
        ['상세보기 링크 포인터', 'cursor: pointer;'],
    ]);
    assertInventory('faIcon', [
        ['users 아이콘 매핑', 'users: faUsers'],
    ]);
});

test('도서 상세보기 패널은 메타데이터 관리와 같은 책 항목을 표시한다', () => {
    assertInventory('detailPanel', [
        ['만화책 상세 출간일', "t('col_pub_date')"],
        ['도서 상세 제목 헤딩', 'className="detail-title"'],
        ['도서 상세 시리즈 헤딩', 'className="detail-series"'],
        ['도서 상세 시리즈번호', "metadataText(t, 't3_f_series_number'"],
        ['도서 상세 책설명', "metadataText(t, 't3_f_book_description'"],
        ['도서 상세 작가', "metadataText(t, 't3_f_writer'"],
        ['도서 상세 장르/키워드/카테고리', "metadataText(t, 't3_f_genre_keywords_categories'"],
        ['도서 상세 태그 칩 영역', 'className="detail-tags" aria-label={tagLabel}'],
        ['도서 상세 출판사', "metadataText(t, 't3_f_pub'"],
        ['도서 상세 발행일', "metadataText(t, 'book_detail_publish_date'"],
        ['도서 상세 ISBN', "metadataText(t, 't3_f_isbn'"],
        ['도서 상세 언어 코드', "metadataText(t, 't3_f_iso'"],
        ['도서 상세 평점', "metadataText(t, 't3_f_rating'"],
    ]);
});

test('오디오북 상세보기와 메타데이터 편집기는 수정 가능 정보와 기술 정보를 분리한다', () => {
    assertInventory('detailPanel', [
        ['오디오북 상세보기 타입 분기', "resolveBookType(selectedFile) === 'audio'"],
        ['오디오북 표지 폴백', '<CoverArtwork className="detail-cover-placeholder" fallbackAlt={t(\'audio_no_cover\')} />'],
        ['오디오북 아티스트', "metadataText(t, 'audio_f_artist'"],
        ['오디오북 앨범', "metadataText(t, 'audio_f_album'"],
        ['오디오북 트랙', "metadataText(t, 'audio_f_track'"],
        ['오디오북 재생 시간', "metadataText(t, 'audio_f_duration'"],
        ['오디오북 비트레이트', "metadataText(t, 'audio_f_bitrate'"],
        ['오디오북 샘플레이트', "metadataText(t, 'audio_f_sample_rate'"],
        ['오디오북 MIME 형식', "metadataText(t, 'audio_f_mime_type'"],
    ]);
    assertInventory('metadata', [
        ['오디오북 편집기 타입 분기', "activeBookType === 'audio'"],
        ['오디오북 메타데이터 필드 목록', 'AUDIOBOOK_META_FIELD_IDS'],
        ['오디오북 앨범 필드', "{ id: 'Album'"],
        ['오디오북 앨범 아티스트 필드', "{ id: 'AlbumArtist'"],
        ['오디오북 작곡가 필드', "{ id: 'Composer'"],
        ['오디오북 트랙 필드', "{ id: 'TrackNumber'"],
        ['오디오북 디스크 필드', "{ id: 'DiscNumber'"],
        ['오디오북 저장 필드 목록', 'AUDIOBOOK_SAVE_FIELD_IDS'],
        ['오디오북 표지 편집 필드', 'renderAudioCoverField'],
        ['오디오북 썸네일 저장', 'exportMetadataCover'],
        ['오디오북 썸네일 교체', 'handleSelectLocalAudioCover'],
        ['오디오북 원본 표지 복원', 'handleResetAudioCoverChange'],
        ['오디오북 표지 저장 지시값', 'audioCoverChange'],
    ]);
    assert.match(sources.audiobookMetadataEditor, /renderCoverField\?\.\(\)/);
    assert.doesNotMatch(sources.audiobookMetadataEditor, /sectionRef\(sectionRefs, 'technical'\)/);
    assert.doesNotMatch(
        sources.audiobookMetadataFields.match(/export const AUDIOBOOK_META_FIELDS = \[[\s\S]*?\n\];/)?.[0] || '',
        /AUDIOBOOK_TECHNICAL_FIELDS/,
    );
    assertInventory('folderCss', [
        ['오디오북 정사각형 표지', '.audiobook-detail-panel .detail-cover-image'],
        ['오디오북 기술 정보', '.audiobook-technical-details .detail-line'],
    ]);
});

test('타일 모드는 항목 크기 변화에도 카드 레이아웃을 유지한다', () => {
    assertInventory('folderGrid', [
        ['타일 최소 폭은 배율 기반 계산', 'Math.max(260, 234 + size * 1.8)'],
        ['타일 높이는 표지와 글자 크기 반영', 'Math.max(imageHeight + 18, Math.ceil(viewport.fontSize * 8.5))'],
    ]);
    assertInventory('tileView', [
        ['타일 커버 카드 구조', 'tile-cover-card'],
        ['타일 이미지 높이 CSS 변수', "'--tile-image-height'"],
        ['타일 작가 출판사 장르 표시', 'tile-meta-line'],
        ['타일 줄거리 표시', 'tile-summary'],
    ]);
    assertInventory('folderCss', [
        ['타일 커버 카드 크기 스타일', '.tile-cover-card {'],
        ['타일 이미지 배경색', 'background: var(--ui-bg, #1c1c1c);'],
    ]);
    assert.match(sources.folderCss, /\.tile-cover-card\s*\{[^}]*width: var\(--tile-image-width, 94px\);[^}]*height: var\(--tile-image-height, 124px\);[^}]*min-width: var\(--tile-image-width, 94px\);/);
    assert.match(sources.folderCss, /\.tile-image\s*\{[^}]*width: 100%;[^}]*height: 100%;/);
});

test('리스트 파일 강제 업데이트는 선택 파일을 단일 파일 미리보기로 갱신한다', () => {
    assertInventory('folder', [
        ['파일 강제 업데이트 메뉴', "handleContextAction('update-files')"],
        ['파일 강제 업데이트 단일 파일 추출', 'getFilePreview'],
        ['보이는 항목 표지 캐시 우선 로드', "getFilePreview(coverPreviewFilePath(file), { force: false })"],
        ['보이는 항목 표지 결과 캐시 반영', 'context.updateCachedFiles(context.folderPath, context.scanOptions'],
        ['파일 강제 업데이트 표지 강제 추출', "getFilePreview?.(filePath, { force: true })"],
        ['파일 강제 업데이트 캐시 반영', 'updateCachedFiles'],
    ]);
});

test('자세히 보기 테이블 헤더는 컬럼 조작과 정렬 상태를 노출한다', () => {
    assertInventory('folder', [
        ['테이블 컬럼 폭 조절 콜백', 'onColumnLayoutChange'],
    ]);
    assertInventory('fileTable', [
        ['테이블 컬럼 리사이저', 'file-table-column-resizer'],
        ['테이블 컬럼 드래그 순서 변경', 'moveColumnTo'],
        ['테이블 컬럼 드래그 그립 아이콘', 'name="grip-vertical"'],
        ['테이블 컬럼 드래그 고스트', 'file-table-column-drag-ghost'],
        ['테이블 컬럼 드래그 시작 표시', 'drag-source'],
        ['테이블 지정 컬럼 중앙 정렬', 'centeredColumnKeys'],
        ['테이블 중앙 정렬 셀 클래스', 'center-cell'],
        ['테이블 정렬 활성 클래스', 'active-sort'],
        ['테이블 정렬 방향 아이콘', 'file-table-sort-icon'],
    ]);
});

test('14.1의 추가 확인 동작은 기본값 아니오로 구성된다', () => {
    assertInventory('app', [
        ['업데이트 페이지 이동 확인', 'shouldOpenUpdatePage(response)'],
        ['업데이트 확인 기본값', "defaultChoice: 'no'"],
    ]);
    assertInventory('metadata', [
        ['시리즈 그룹 삭제 확인', "t('t3_msg_delete_series_group')"],
        ['시리즈 삭제 확인 기본값', "defaultChoice: 'no'"],
    ]);
});
