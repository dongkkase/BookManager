import version from 'virtual:demo-version';
import './shell.css';

const $ = selector => document.querySelector(selector);
const library = $('#bookmanager');
const tour = $('#tour');
const loading = $('#loading');
const toast = $('output');
let messageTimer;
let run;
let working = false;
let reader;
let viewer;
let ready = false;

const scenarios = [
    ['dashboard', '대시보드', '이어서 읽기 · 오늘의 추천'],
    ['books', '전체 도서', '128,640권 연속 탐색'],
    ['collection', '컬렉션', '파일과 폴더를 함께 관리'],
    ['organizer', '압축 파일 구조 정리(평탄화)', '시리즈 32개 · 일괄 규칙'],
    ['renamer', '내부 파일명 변경', '압축 파일 40개 · 순서 변경'],
    ['metadata', '메타데이터 관리', '원본 비교 · 검색 · 저장'],
    ['cover-editor', '표지 추가 및 교체', '기존 표지와 새 이미지 비교'],
    ['text-cleaner', '텍본 정리기', '예시 원고 편집 · 찾기'],
    ['epub-editor', 'EPUB 제작', '장 구성과 본문 편집'],
    ['filename-optimizer', '파일명 최적화', '한글 분리 · 낱자 조합'],
    ['comic-tag-cleanup', '장르·태그 일괄 제거', '태그별 개수 · 변경 확인'],
    ['comic-tag-add', '장르·태그 일괄 추가', '기존 값 선택 · 번호 추론'],
    ['epub-optimizer', 'EPUB 최적화', '자료 분석 · 용량 예측'],
    ['reader', '별의 항해자', '전자책 · 독서 기록'],
    ['comic', '도시의 밤', '만화 · 두 장 보기'],
    ['text', '검은 숲', '텍스트 · 글꼴과 읽기 설정'],
    ['pdf', 'PDF 뷰어', '페이지 탐색과 확대'],
    ['audio', '오디오북', '무음 예시 · 재생 위치'],
    ['sharing', '공유 서버', '가상 서버와 연결 상태'],
    ['settings', '환경 설정', '화면과 동작 · 키모드'],
    ['releases', '업데이트', '예시 기록과 사용 안내'],
];

function updateControls() {
    $('#library').hidden = !reader;
    $('#guide').disabled = !ready || working || Boolean(reader);
    $('#reset').disabled = working;
}
function notify(message) {
    clearTimeout(messageTimer);
    toast.textContent = message;
    toast.hidden = false;
    messageTimer = setTimeout(() => { toast.hidden = true; }, 3500);
}
function closeReader() {
    const existing = reader;
    reader = undefined;
    existing?.remove();
    viewer?.finish();
    viewer = undefined;
    document.body.classList.remove('expanded');
    library.inert = false;
    library.contentWindow.focus();
    updateControls();
}
function showReader(bridge) {
    if (reader) closeReader();
    viewer = bridge;
    reader = document.createElement('iframe');
    reader.title = '가상 도서 뷰어';
    reader.id = 'reader';
    library.inert = true;
    reader.src = './frame.html?viewer=1';
    $('main').append(reader);
    reader.contentWindow.focus();
    updateControls();
}
window.demoFrame = source => {
    if (source === reader?.contentWindow) return {
        ...viewer, notify, closeReader,
        expand: () => ({ fullscreen: document.body.classList.toggle('expanded') }),
        fail() { closeReader(); notify('가상 뷰어를 열지 못했습니다.'); },
    };
    if (source !== library.contentWindow) throw new Error('잘못된 데모 창입니다.');
    return {
        showReader, notify, closeReader,
        progress(value, total) {
            $('#loading progress').value = value;
            $('#loading span').textContent = `${value.toLocaleString('ko-KR')} / ${total.toLocaleString('ko-KR')}권`;
        },
        ready(command) {
            run = command;
            ready = true;
            loading.hidden = true;
            updateControls();
        },
        busy(state) { working = state; updateControls(); },
        fail(text) {
            loading.hidden = false;
            $('#loading b').textContent = '가상 서재를 열지 못했습니다';
            $('#loading span').textContent = text;
        },
    };
};

$('#library').addEventListener('click', closeReader);
$('#version').textContent = `v${version.appVersion} ${version.tag ? '' : '개발판'}`;
$('footer').textContent = `${version.dataVersion} · ${version.tag || '개발판'} ${version.commit.slice(0, 8)}${version.dirty ? ' + 로컬 변경' : ''} · 데모 ${version.number}`;
for (const [key, name, description] of scenarios) {
    const button = document.createElement('button');
    button.dataset.scene = key;
    button.textContent = name;
    const info = document.createElement('span');
    info.textContent = description;
    button.append(info);
    button.addEventListener('click', () => {
        tour.close();
        library.contentWindow.focus();
        if (!working && ready && !reader) run(key);
    });
    $('#scenes').append(button);
}
$('#reset').onclick = () => $('#confirm').showModal();
$('#guide').onclick = () => tour.showModal();
$('#restart').onclick = () => location.reload();
for (const button of document.querySelectorAll('.close')) button.onclick = () => button.closest('dialog').close();
library.src = './frame.html';
