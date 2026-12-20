import { shortcuts } from './features/fileTools/epubEditor/shortcuts.js';

const contexts = [
    ['library', 'Folders', '서재 탐색', 'Library', 'ライブラリ', [
        ['Mod+K', 'workspace.menu'],
        ['Mod+L', 'workspace.path'],
        ['Mod+F', 'workspace.searchFiles'],
        ['F5', 'workspace.refresh'],
        ['Alt+← →', '뒤로 · 앞으로', 'Back / forward', '戻る・進む', '⌘+[ ] / Alt+← →'],
        ['↑ ↓ / Home / End', '트리에서 이동', 'Navigate the tree', 'ツリー内を移動'],
        ['← →', '부모 · 자식 또는 접기 · 펼치기', 'Parent / child or collapse / expand', '親子の移動・開閉'],
        ['Enter / Space', '트리의 폴더 선택', 'Choose folder in tree', 'ツリーのフォルダを選択'],
        ['1 / 2 / 3', 'workspace.modes'],
        ['Esc', 'workspace.closeLayer'],
    ]],
    ['selection', 'SquareCheck', '목록 선택', 'Selection', 'リストの選択', [
        ['↑ ↓ / ← →', '줄 이동 · 격자에서 열 이동', 'Move by row or grid column', '行・グリッド内の列移動'],
        ['Shift+↑ ↓ ← →', '선택 범위 늘리기 · 줄이기', 'Extend / shrink selection', '選択範囲を拡大・縮小'],
        ['Mod+Click', '개별 항목 선택 전환', 'Toggle an item', '項目の選択切り替え'],
        ['Shift+Click', '기준점부터 연속 선택', 'Select a range', '範囲選択'],
        ['Mod+Drag', '빈 곳에서 추가 영역 선택', 'Add a rectangle from empty space', '空白から範囲を追加選択'],
        ['Mod+A', 'workspace.selectAll'],
        ['Mod+I', 'workspace.invert'],
        ['Enter', '폴더 진입 · 파일 위치 확인', 'Enter folder / reveal file', 'フォルダを開く・ファイルの場所を表示'],
        ['Shift+R', 'workspace.rename'],
        ['Mod+Z', 'workspace.undo'],
        ['Delete / Backspace', '파일 삭제 · 모아보기에서 제외', 'Delete file / remove from shelf', 'ファイル削除・一覧から除外'],
        ['Esc', '선택 해제', 'Clear selection', '選択解除'],
    ]],
    ['files', 'FileArchive', '파일 작업', 'File tasks', 'ファイル操作', [
        ['F1', 'tab1'], ['F2', 'tab2'], ['F3', 'tab3'],
        ['↑ ↓ / Home / End', '그룹 · 초점이 있는 파일 표 이동', 'Move in group / focused file table', 'グループ・ファイル表の移動'],
        ['← →', 'workspace.fold'],
        ['Mod+A', '평탄화 목록 강조 선택', 'Highlight all flattening rows', '平坦化リストを全行選択'],
        ['Shift+R', '선택한 하위 파일 이름 변경', 'Rename selected children', '選択した子ファイルの名前変更'],
        ['Delete / Backspace', '작업 행 · 바깥 표의 압축 파일 제외', 'Remove task row / selected archive in outer list', '作業行・外側の圧縮ファイルを除外'],
        ['Enter / Esc', '이름 변경 확정 · 취소', 'Confirm / cancel rename', '名前変更の確定・中止'],
    ]],
    ['metadata', 'Tags', '메타데이터 관리', 'Metadata', 'メタデータ管理', [
        ['↑ ↓ / ← →', '작업 트리 이동 · 접기와 펼치기', 'Move in tree / collapse and expand', '作業ツリーの移動・開閉'],
        ['Delete', 'workspace.exclude'],
        ['Mod+F', '검색창으로 이동', 'Focus search', '検索へ移動'],
        ['S', '검색 실행', 'Run search', '検索実行'],
        ['D', '최신권의 공통 정보 가져오기', 'Get shared fields from latest volume', '最新巻の共通情報を取得'],
        ['X', '일괄 편집 값을 현재 책에 적용', 'Apply edits to current book', '一括編集を現在の本に適用'],
        ['C', '같은 그룹·유형 전체에 적용', 'Apply to the same group and type', '同じグループ・種類すべてに適用'],
        ['Mod+S', '현재 책 저장', 'Save current book', '現在の本を保存'],
        ['Mod+Shift+S', '체크한 책 모두 저장', 'Save all checked books', 'チェックした本を保存'],
    ]],
    ['results', 'Search', '메타데이터 검색과 태그', 'Search results and tags', '検索結果とタグ', [
        ['Mod+F', '검색어 입력란으로 이동', 'Focus the query', '検索欄に移動'],
        ['S', '다시 검색', 'Search again', '再検索'],
        ['↑ ↓', '검색 후보 선택', 'Select a match', '検索候補の選択'],
        ['X', '선택한 표지만 사용', 'Use only the selected cover', '選択した表紙のみ使用'],
        ['C', '선택한 후보의 정보 사용', 'Use selected metadata', '選択した候補の情報を使用'],
        ['Esc', '검색창 닫기', 'Close search', '検索ウィンドウを閉じる'],
        ['Enter / ,', '태그 입력 확정', 'Confirm tag', 'タグを確定'],
        ['Backspace', '빈 입력란에서 마지막 태그 삭제', 'Remove last tag in empty field', '空欄で最後のタグを削除'],
    ]],
    ['audio', 'Play', '오디오북', 'Audiobook', 'オーディオブック', [
        ['Space', '재생 · 일시정지', 'Play / pause', '再生・一時停止'],
        ['← →', '설정한 시간 간격으로 이동', 'Seek by the configured interval', '設定秒数で移動'],
        ['↑ ↓', '음량 5%씩 조절', 'Adjust volume by 5%', '音量を5%ずつ調整'],
        ['[ / ]', '이전 · 다음 트랙', 'Previous / next track', '前後のトラックへ'],
        ['M', '음소거 전환', 'Toggle mute', 'ミュート切り替え'],
        ['B', '현재 시각에 책갈피', 'Bookmark playback time', '現在時刻にしおりを追加'],
        ['Enter / F11', '전체 화면 전환', 'Toggle full screen', '全画面切り替え'],
        ['Esc', '패널 · 뷰어 닫기', 'Close panel / viewer', 'パネル・ビューアを閉じる'],
    ]],
    ['reader', 'BookOpen', '뷰어', 'Viewer', 'ビューア', [
        ['← →', '읽기 방향에 맞춰 페이지 이동', 'Page in reading direction', '読み方向に応じて移動'],
        ['↑ ↓ / PageUp / PageDown', '이전 · 다음 페이지', 'Previous / next page', '前後のページへ'],
        ['Home / End', '처음 · 끝', 'Beginning / end', '先頭・末尾'],
        ['[ / ]', '이전 · 다음 책', 'Previous / next book', '前後の本へ'],
        ['Tab', '툴바 고정 전환', 'Pin / unpin toolbar', 'ツールバー固定切り替え'],
        ['Enter / F11', '전체 화면 전환', 'Toggle full screen', '全画面切り替え'],
        ['L', '목차 열기', 'Table of contents', '目次を開く'],
        ['Mod+F', '본문 검색', 'Find in book', '本文検索'],
        ['B', '현재 위치에 책갈피', 'Bookmark position', 'しおりを追加'],
        ['+ / = / − / 0', '확대 · 축소 · 실제 크기', 'Zoom in / out / actual size', '拡大・縮小・実寸'],
        ['7 / 8 / 9', '너비 · 높이 · 화면 맞춤', 'Fit width / height / screen', '幅・高さ・画面に合わせる'],
        ['Space', '낭독 재생 · 일시정지', 'Play / pause narration', '読み上げの再生・一時停止'],
        ['Esc', '열린 도구부터 닫고 뷰어 닫기', 'Dismiss tools before closing the viewer', 'ツールを閉じてからビューアを閉じる'],
    ]],
    ['covers', 'Image', '추천과 표지', 'Picks and covers', 'おすすめと表紙', [
        ['← →', '오늘의 추천 이동', 'Browse daily picks', '今日のおすすめを移動'],
        ['← ↑ / → ↓', '확대 표지 이전 · 다음', 'Previous / next enlarged cover', '前後の拡大表紙'],
        ['Esc', 'workspace.closeLayer'],
    ]],
    ['editing', 'Settings', '편집과 설정', 'Editing and settings', '編集と設定', [
        ["Mod+' / Mod+Shift+'", '텍본에서 작은따옴표 · 큰따옴표', 'Single / double quotes in text cleaner', 'テキスト整理で引用符の挿入'],
        ['← → / Home / End', '선택 도구 · 저자 정보 탭 이동', 'Move in selection tools / author tabs', '選択ツール・著者タブの移動'],
        ['↑ ↓ ← → / Home / End', '설정 · 검색 API 하위 메뉴 이동', 'Settings / API submenu navigation', '設定・検索API内の移動'],
        ['Alt+↑ ↓', '등록 폴더 · 그룹 순서 변경', 'Reorder library folders / groups', '登録フォルダ・グループの並べ替え'],
    ]],
];

const epubGlobal = new Set(['save', 'saveAs', 'shortcuts', 'toolbar', 'importText', 'mergeChapters', 'previewViewer', 'focusMode', 'search']);
const epubTable = new Set([
    'addRowBefore', 'addRowAfter', 'addColumnBefore', 'addColumnAfter', 'mergeCells', 'splitCell',
    'selectCells', 'deleteRow', 'deleteColumn', 'deleteTable', 'toggleHeaderRow', 'toggleHeaderColumn',
]);

export function shortcutSections(t, editorText, language, mac) {
    const index = { ko: 0, en: 1, ja: 2 }[language] ?? 0;
    const format = raw => raw.replaceAll('Mod', mac ? '⌘' : 'Ctrl').replaceAll('Alt', mac ? '⌥' : 'Alt');
    const sections = contexts.map(([id, icon, ko, en, ja, rows]) => ({
        id, icon, title: [ko, en, ja][index],
        rows: rows.map(([key, label, english, japanese, macKey]) => ({
            key: format(mac && macKey ? macKey : key),
            text: english ? [label, english, japanese][index] : t(label),
        })),
    }));
    const groups = [
        ['global', ['EPUB 원고', 'EPUB project', 'EPUB原稿']],
        ['table', ['EPUB 표 편집', 'EPUB tables', 'EPUB表編集']],
        ['editor', ['EPUB 본문 편집', 'EPUB editing', 'EPUB本文編集']],
    ];
    for (const [id, titles] of groups) {
        const rows = Object.entries(shortcuts).filter(([name]) => (
            (epubGlobal.has(name) ? 'global' : epubTable.has(name) ? 'table' : 'editor') === id
        )).map(([name, value]) => ({
            key: format(value.replaceAll('-', '+').replaceAll('Arrow', '')),
            text: editorText(name),
        }));
        sections.push({ id, icon: 'NotebookPen', title: titles[index], rows });
    }
    return sections;
}

function searchable(value) {
    return value.normalize('NFKC').toLowerCase().replaceAll('⌘', 'cmd').replaceAll('command', 'cmd')
        .replaceAll('⌥', 'alt').replaceAll('option', 'alt').replaceAll('control', 'ctrl').replace(/\s/g, '');
}

export function matchShortcuts(sections, section, query) {
    const term = searchable(query.trim());
    return sections.filter(item => !section || item.id === section).map(item => ({
        ...item,
        rows: item.rows.filter(row => !term || searchable([item.title, row.text, row.key].join(' ')).includes(term)),
    })).filter(item => item.rows.length);
}
