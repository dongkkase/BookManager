# 기능과 UX 대조표

[이식 순서와 판정 기준](README.md) · [화면 대조표](README.screens.md)

시작은 `47fb595` 기준이다. 항목 번호는 기존 앱의 검토 내용과 관련 테스트로, 화면 번호는 해당 화면의 진입 경로로 이어진다.

## <a id="sys"></a>SYS · 실행·창·데이터

[main](../../src/main.rs) · [profile](../../src/profile.rs) · [import](../../src/import.rs) · [shared](../../src/shared.rs) · [work/jobs](../../src/work/jobs.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="sys-01"></a>[SYS-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L17) | P0 | 단일 인스턴스와 파일 연결 | [048](README.screens.md#s048) [001](README.screens.md#s001) [133](README.screens.md#s133) | 부분 | 부분 | 파일 인수·URL 지원, 두 번째 프로세스 인계 없음 |
| <a id="sys-02"></a>[SYS-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L18) | P0 | 데이터 위치와 이전 실패 | [048](README.screens.md#s048) [129](README.screens.md#s129) | 부분 | 부분 | 원본·WAL 검증과 복구 사본, 원본 연결 실패 안내. 이전 설치 경로 일부만 자동 확인 |
| <a id="sys-03"></a>[SYS-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L19) | P1 | 앱 부팅과 첫 라이브러리 등록 | [048](README.screens.md#s048) [049](README.screens.md#s049) [129](README.screens.md#s129) | 부분 | 부분 | 기본 실행에서 기존 DB 연결과 새 주석 확인, 신규 등록은 로컬 중심 |
| <a id="sys-04"></a>[SYS-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L20) | P0 | 메인과 독립 뷰어 경계 | [001](README.screens.md#s001) [109](README.screens.md#s109) [133](README.screens.md#s133) | 지원 | 지원 | 독립 창 열기와 읽기 상태 반영 |
| <a id="sys-05"></a>[SYS-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L21) | P1 | 창 위치·최대화와 복원 | [001](README.screens.md#s001) [014](README.screens.md#s014) [133](README.screens.md#s133) | 없음 | 없음 | — |
| <a id="sys-06"></a>[SYS-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L22) | P1 | 운영체제 뒤로·앞으로 | [001](README.screens.md#s001) [018](README.screens.md#s018) | 부분 | 부분 | 키보드로 기록 이동 |
| <a id="sys-07"></a>[SYS-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L23) | P1 | 트레이·Dock 복귀 | [001](README.screens.md#s001) [123](README.screens.md#s123) [140](README.screens.md#s140) | 없음 | 없음 | — |
| <a id="sys-08"></a>[SYS-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L24) | P0 | 작업 중 앱 종료 | [049](README.screens.md#s049) [066](README.screens.md#s066) [077](README.screens.md#s077) [088](README.screens.md#s088) [123](README.screens.md#s123) | 부분 | 부분 | 서재 기록·분석·색인 중 닫기 제한과 중단 대기, 운영체제 강제 종료 제외 |
| <a id="sys-09"></a>[SYS-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L25) | P0 | 오류 격리와 복구 안내 | [001](README.screens.md#s001) [109](README.screens.md#s109) [138](README.screens.md#s138) | 부분 | 부분 | 불러오기 오류 안내, 개별 작업 복구 제한 |

## <a id="ui"></a>UI · 공통 디자인과 입력

[style](../../src/style.rs) · [settings](../../src/settings.rs) · [popup](../../src/popup.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="ui-01"></a>[UI-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L26) | P1 | 라이트·다크와 공통 색 | [001](README.screens.md#s001) [002](README.screens.md#s002) [003](README.screens.md#s003) [079](README.screens.md#s079) [109](README.screens.md#s109) [129](README.screens.md#s129) | 부분 | 부분 | 밝고 어두운 모드와 강조색, 배경·모서리 옵션 없음 |
| <a id="ui-02"></a>[UI-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L27) | P1 | 테마 말풍선 | [001](README.screens.md#s001) [003](README.screens.md#s003) [129](README.screens.md#s129) | 부분 | 부분 | 강조색 선택만 지원 |
| <a id="ui-03"></a>[UI-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L28) | P1 | 다국어 미리보기와 빠른 전환 | [001](README.screens.md#s001) [129](README.screens.md#s129) [142](README.screens.md#s142) | 없음 | 없음 | — |
| <a id="ui-04"></a>[UI-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L29) | P1 | 글꼴과 배율 적용 | [001](README.screens.md#s001) [011](README.screens.md#s011) [016](README.screens.md#s016) [129](README.screens.md#s129) | 없음 | 없음 | — |
| <a id="ui-05"></a>[UI-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L30) | P1 | 동작 줄이기 | [002](README.screens.md#s002) [028](README.screens.md#s028) [047](README.screens.md#s047) [049](README.screens.md#s049) [109](README.screens.md#s109) [129](README.screens.md#s129) | 지원 | 지원 | 전체·시스템·줄이기 |
| <a id="ui-06"></a>[UI-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L31) | P1 | 메뉴·도움말·알림의 계층 | [001](README.screens.md#s001) [023](README.screens.md#s023) [024](README.screens.md#s024) [081](README.screens.md#s081) [142](README.screens.md#s142) | 부분 | 부분 | 메뉴와 알림 표시, 작업별 수준 차이 |
| <a id="ui-07"></a>[UI-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L32) | P0 | 한국어 입력과 단축키 우선순위 | [001](README.screens.md#s001) [013](README.screens.md#s013) [019](README.screens.md#s019) [030](README.screens.md#s030) [087](README.screens.md#s087) | 부분 | 부분 | 조합 중 검색·편집, 일부 전역 키 우선 |
| <a id="ui-08"></a>[UI-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L33) | P1 | 툴바·상세 메뉴·모달의 Tab 동작 | [003](README.screens.md#s003) [011](README.screens.md#s011) [015](README.screens.md#s015) [016](README.screens.md#s016) [019](README.screens.md#s019) [023](README.screens.md#s023) | 부분 | 부분 | 편집 입력란에서 Tab 이동 |

## <a id="nav"></a>NAV · 작업 전환과 메뉴

[shell](../../src/shell.rs) · [controls](../../src/controls.rs) · [popup](../../src/popup.rs) · [work](../../src/work.rs) · [work/commands](../../src/work/commands.rs) · [work/transfer](../../src/work/transfer.rs) · [work/panel](../../src/work/panel.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="nav-01"></a>[NAV-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L34) | P1 | 주 작업의 위치 | [001](README.screens.md#s001) [002](README.screens.md#s002) [003](README.screens.md#s003) | 부분 | 부분 | 상단 폴더·압축 평탄화·내부 파일명 변경·메타데이터. 다른 탭은 작업별로 추가 |
| <a id="nav-02"></a>[NAV-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L35) | P1 | EPUB 제작 바로가기 | [001](README.screens.md#s001) [090](README.screens.md#s090) [100](README.screens.md#s100) | 없음 | 없음 | — |
| <a id="nav-03"></a>[NAV-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L36) | P1 | 전체 메뉴와 화면 찾기 | [001](README.screens.md#s001) [142](README.screens.md#s142) | 부분 | 지원 | 전체 메뉴에서 현재 실행 가능한 화면·명령 검색, 방향키·Enter·Esc |
| <a id="nav-04"></a>[NAV-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L37) | P0 | 첫 진입과 탭 복귀 | [001](README.screens.md#s001) [011](README.screens.md#s011) [057](README.screens.md#s057) [068](README.screens.md#s068) [079](README.screens.md#s079) | 부분 | 부분 | 탭별 목록·스크롤·체크 보존, 작업 탭 ID와 예전 순번 복원. 미구현 탭은 폴더로 복귀 |
| <a id="nav-05"></a>[NAV-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L38) | P0 | 공통 파일 툴바 | [001](README.screens.md#s001) [005](README.screens.md#s005) [057](README.screens.md#s057) [068](README.screens.md#s068) [079](README.screens.md#s079) [090](README.screens.md#s090) | 없음 | 지원 | 파일·폴더 추가, 전체·일부 체크, 선택 제외 및 목록 비우기 확인 |
| <a id="nav-06"></a>[NAV-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L39) | P0 | 상단 탭 드래그와 호버 | [001](README.screens.md#s001) [025](README.screens.md#s025) [057](README.screens.md#s057) [068](README.screens.md#s068) [079](README.screens.md#s079) [090](README.screens.md#s090) | 없음 | 부분 | 전달할 항목을 든 채 상단 탭에 350ms 머무르면 전환, 파일 도구 제외 |
| <a id="nav-07"></a>[NAV-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L40) | P1 | 하단 부채꼴 세 카드 | [003](README.screens.md#s003) [005](README.screens.md#s005) [025](README.screens.md#s025) | 없음 | 지원 | 선택 항목과 원래 경로를 고정해 하단 세 작업 카드 또는 탭에 전달 |
| <a id="nav-08"></a>[NAV-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L41) | P0 | 외부 드롭 교체와 추가 | [025](README.screens.md#s025) [057](README.screens.md#s057) [068](README.screens.md#s068) [079](README.screens.md#s079) | 부분 | 지원 | 외부 파일은 작업 본문 상단 30%만 교체, 그 외 추가. 중단·유효 결과 없음은 기존 목록 유지 |
| <a id="nav-09"></a>[NAV-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L42) | P0 | 대상 확장자와 혼합 드롭 | [003](README.screens.md#s003) [025](README.screens.md#s025) [057](README.screens.md#s057) [068](README.screens.md#s068) [079](README.screens.md#s079) | 부분 | 부분 | 작업별 확장자·폴더와 미지원 파일 구별, 메타데이터 부모 폴더 포함 선택. 나머지 도구는 별도 이식 |
| <a id="nav-10"></a>[NAV-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L43) | P0 | 경로 정규화와 중첩 드롭 | [025](README.screens.md#s025) [093](README.screens.md#s093) [094](README.screens.md#s094) [056](README.screens.md#s056) | 부분 | 부분 | 중복·조합형·UNC·Windows 처리 및 창 잠금, 파일명 검사 별도 경로 제외 |
| <a id="nav-11"></a>[NAV-11](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L44) | P1 | 작업 중 서버 표시 | [001](README.screens.md#s001) [123](README.screens.md#s123) | 없음 | 없음 | — |
| <a id="nav-12"></a>[NAV-12](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L45) | P1 | 버전·언어·매뉴얼·지원 | [001](README.screens.md#s001) [129](README.screens.md#s129) [143](README.screens.md#s143) | 부분 | 부분 | 전체 메뉴에 안내·신고·GitHub·후원·Discord·Readive. 빠른 언어 전환 미지원 |
| <a id="nav-13"></a>[NAV-13](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L46) | P0 | 전체 메뉴가 본문의 링크 키를 선점 | [001](README.screens.md#s001) [101](README.screens.md#s101) [142](README.screens.md#s142) | 없음 | 없음 | — |

## <a id="lock"></a>LOCK · 진행·잠금·취소

[main](../../src/main.rs) · [file_check](../../src/file_check.rs) · [duplicates](../../src/duplicates.rs) · [work/jobs](../../src/work/jobs.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="lock-01"></a>[LOCK-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L47) | P0 | 전체 잠금의 범위 | [021](README.screens.md#s021) [049](README.screens.md#s049) [066](README.screens.md#s066) [077](README.screens.md#s077) [079](README.screens.md#s079) [088](README.screens.md#s088) | 부분 | 부분 | 공통 분석과 저장·색인 중 전환 및 드롭 제한. 일부 이전 작업별 예외 |
| <a id="lock-02"></a>[LOCK-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L48) | P0 | 취소 가능한 단계와 대기 | [049](README.screens.md#s049) [066](README.screens.md#s066) [077](README.screens.md#s077) [088](README.screens.md#s088) | 부분 | 부분 | 체크·분석·조회 중단 및 반영 단계 경계, 실제 종료 후 잠금 해제 |
| <a id="lock-03"></a>[LOCK-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L49) | P0 | 수집 중 레인보우캣과 표지 전환 | [049](README.screens.md#s049) [131](README.screens.md#s131) | 없음 | 없음 | — |
| <a id="lock-04"></a>[LOCK-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L50) | P1 | 표지 대기열과 메모리 | [049](README.screens.md#s049) [066](README.screens.md#s066) [077](README.screens.md#s077) [089](README.screens.md#s089) | 부분 | 부분 | 화면 표지 요청과 보관량 제한 |
| <a id="lock-05"></a>[LOCK-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L51) | P0 | 진행률·현재 항목과 종료 | [021](README.screens.md#s021) [049](README.screens.md#s049) [066](README.screens.md#s066) [077](README.screens.md#s077) [088](README.screens.md#s088) | 부분 | 부분 | 분석 단계·현재 이름·수량·진행률, 종료까지 대기 |
| <a id="lock-06"></a>[LOCK-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L52) | P0 | 일반 분석과 저장 진행 | [057](README.screens.md#s057) [066](README.screens.md#s066) [068](README.screens.md#s068) [077](README.screens.md#s077) [079](README.screens.md#s079) [086](README.screens.md#s086) [088](README.screens.md#s088) | 없음 | 부분 | 공통 작업 분석 진행과 중지, 탭별 실제 저장은 별도 단계 |
| <a id="lock-07"></a>[LOCK-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L53) | P0 | 결과와 다음 작업 | [067](README.screens.md#s067) [078](README.screens.md#s078) [089](README.screens.md#s089) | 부분 | 부분 | 중복·제외 사유 가상 목록, 연결 검사 결과로 이동 |

## <a id="dash"></a>DASH · 대시보드

[dashboard](../../src/dashboard.rs) · [dashboard/continue_reading](../../src/dashboard/continue_reading.rs) · [dashboard/journal](../../src/dashboard/journal.rs) · [notes/feed](../../src/notes/feed.rs) · [snapshot/statistics](../../src/snapshot/statistics.rs) · [shared/progress](../../src/shared/progress.rs) · [daily](../../src/daily.rs) · [daily/volume](../../src/daily/volume.rs) · [daily/picker](../../src/daily/picker.rs) · [daily/preferences](../../src/daily/preferences.rs) · [daily/shuffle](../../src/daily/shuffle.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="dash-01"></a>[DASH-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L59) | P1 | 빈 서재와 기본 화면 | [002](README.screens.md#s002) [048](README.screens.md#s048) | 지원 | 지원 | 미등록, 연결 끊김, 등록된 빈 서재 구분과 새로고침 |
| <a id="dash-02"></a>[DASH-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L60) | P1 | 이어서 읽기 우선순위 | [002](README.screens.md#s002) [033](README.screens.md#s033) | 부분 | 지원 | 최근 50건에서 미완독과 읽은 시각 우선, 중복·누락 제외 후 3권 |
| <a id="dash-03"></a>[DASH-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L61) | P1 | 요약 숫자와 이동 | [002](README.screens.md#s002) [034](README.screens.md#s034) [036](README.screens.md#s036) | 지원 | 지원 | 합계와 목록 간 이동 |
| <a id="dash-04"></a>[DASH-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L62) | P1 | 최신 도서와 완독 책장 | [002](README.screens.md#s002) [034](README.screens.md#s034) [045](README.screens.md#s045) | 지원 | 지원 | 전체 서재 추가일·수정일 기준 최신순, 완독일 기준 각 12권과 페이지 경계 |
| <a id="dash-05"></a>[DASH-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L63) | P1 | 내가 남긴 문장 | [002](README.screens.md#s002) [042](README.screens.md#s042) | 지원 | 지원 | 남긴 문장에서 다른 문장·책 위치로 이동, 원문 복사와 수동 대안 |
| <a id="dash-06"></a>[DASH-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L64) | P1 | 하루 추천 후보 | [002](README.screens.md#s002) [046](README.screens.md#s046) | 부분 | 지원 | 미독 첫 권·단권 최대 8권, 권차·날짜·당일 선택 경로·로컬 자정 복원 |
| <a id="dash-07"></a>[DASH-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L65) | P1 | 추천 자동 전환 | [002](README.screens.md#s002) [046](README.screens.md#s046) [047](README.screens.md#s047) | 부분 | 지원 | 7초 자동 전환과 일시 정지, 호버·포커스·표시·동작 줄이기 확인 |
| <a id="dash-08"></a>[DASH-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L66) | P1 | 추천 취향과 제외 복원 | [002](README.screens.md#s002) [046](README.screens.md#s046) | 없음 | 지원 | 라이브러리·장르·형식 선택 및 책·시리즈 제외, 복원·취소·저장 |
| <a id="dash-09"></a>[DASH-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L67) | P1 | 새로운 추천 애니메이션 | [002](README.screens.md#s002) [046](README.screens.md#s046) [047](README.screens.md#s047) | 부분 | 지원 | 후보 확인·표지 전환·착지 후 적용, 중간 취소와 동작 줄이기 |
| <a id="dash-10"></a>[DASH-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L68) | P1 | 추천 표지에서 좌우 탐색 | [002](README.screens.md#s002) [047](README.screens.md#s047) [028](README.screens.md#s028) | 없음 | 지원 | 표지가 있는 추천만 탐색하고 마지막 위치로 복귀 |
| <a id="dash-11"></a>[DASH-11](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L69) | P1 | 월별 달력과 선택 일자 | [043](README.screens.md#s043) [045](README.screens.md#s045) | 지원 | 지원 | 달력·방향키·일별 도서와 완독, 서재 밖 기록과 Readive 합계 |
| <a id="dash-12"></a>[DASH-12](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L70) | P1 | 월간 목표 입력과 복구 | [044](README.screens.md#s044) [045](README.screens.md#s045) | 부분 | 지원 | 0~1,000권·0~744시간 입력, 분 단위 DB 저장·충돌 시 편집 유지 |
| <a id="dash-13"></a>[DASH-13](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L71) | P1 | 통계 기간과 집계 설명 | [002](README.screens.md#s002) [043](README.screens.md#s043) [045](README.screens.md#s045) | 부분 | 지원 | 주간 비교·월별 그래프·일평균·기록 시작과 동기화 안내 |

## <a id="tree"></a>TREE · 폴더 탐색

[shell](../../src/shell.rs) · [controls](../../src/controls.rs) · [settings](../../src/settings.rs) · [navigation](../../src/navigation.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="tree-01"></a>[TREE-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L72) | P0 | 그룹형 라이브러리와 트리 연결 | [001](README.screens.md#s001) [003](README.screens.md#s003) [009](README.screens.md#s009) [131](README.screens.md#s131) | 지원 | 지원 | 그룹과 하위 트리 연결 |
| <a id="tree-02"></a>[TREE-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L73) | P1 | 섹션·표시 개수와 정보 | [001](README.screens.md#s001) [009](README.screens.md#s009) [035](README.screens.md#s035) | 부분 | 부분 | 섹션과 수량 표시 |
| <a id="tree-03"></a>[TREE-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L74) | P1 | 시스템 루트와 바로가기 | [001](README.screens.md#s001) [009](README.screens.md#s009) [018](README.screens.md#s018) | 없음 | 부분 | 홈·문서·다운로드 이동과 폴더 선택. 드라이브 자동 나열 미지원 |
| <a id="tree-04"></a>[TREE-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L75) | P0 | 하위 폴더 지연 조회 | [009](README.screens.md#s009) [018](README.screens.md#s018) [024](README.screens.md#s024) | 부분 | 부분 | 등록된 트리의 보이는 행만 그린다. 디스크 전체 트리 탐색은 제한 |
| <a id="tree-05"></a>[TREE-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L76) | P0 | 키보드 트리와 선택 드러내기 | [009](README.screens.md#s009) [013](README.screens.md#s013) [018](README.screens.md#s018) | 부분 | 지원 | 현재 위치와 키보드 초점 분리, 방향·처음·끝·Enter·Space, 트리 화면 이동 |
| <a id="tree-06"></a>[TREE-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L77) | P1 | 경로 입력과 기록 15개 | [018](README.screens.md#s018) [009](README.screens.md#s009) | 없음 | 지원 | ⌘/Ctrl+L, 경로 전체 선택·기록 15개·키보드 이동·실패 시 이전 위치 유지 |
| <a id="tree-07"></a>[TREE-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L78) | P0 | 뒤로·앞으로·상위 폴더 | [009](README.screens.md#s009) [010](README.screens.md#s010) [018](README.screens.md#s018) | 지원 | 지원 | 뒤·앞·상위, 마우스 옆 버튼과 방문 위치별 선택·스크롤 복구 |
| <a id="tree-08"></a>[TREE-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L79) | P1 | 마지막 위치와 대체 경로 | [001](README.screens.md#s001) [009](README.screens.md#s009) [018](README.screens.md#s018) [033](README.screens.md#s033) [037](README.screens.md#s037) | 부분 | 지원 | 마지막 위치·서재 대체 경로와 삭제 후 인접 선택 복원 |
| <a id="tree-09"></a>[TREE-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L80) | P1 | 새로고침과 검색 상태 | [009](README.screens.md#s009) [011](README.screens.md#s011) [018](README.screens.md#s018) [019](README.screens.md#s019) | 부분 | 부분 | F5로 선택·검색·펼침·이력 복구. 등록 서재는 기존 DB, 로컬은 디스크에서 재조회 |
| <a id="tree-10"></a>[TREE-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L81) | P1 | 패널 폭과 접기 | [001](README.screens.md#s001) [014](README.screens.md#s014) [016](README.screens.md#s016) | 지원 | 지원 | 너비 조절과 섹션 접기 |

## <a id="scan"></a>SCAN · 갱신과 색인

[registry](../../src/registry.rs) · [registry/panel](../../src/registry/panel.rs) · [registry/browse](../../src/registry/browse.rs) · [shared/scan](../../src/shared/scan.rs) · [shared/scan/disk](../../src/shared/scan/disk.rs) · [shared/scan/extract](../../src/shared/scan/extract.rs) · [shared/scan/registry](../../src/shared/scan/registry.rs) · [shared/tests/scanning](../../src/shared/tests/scanning.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="scan-01"></a>[SCAN-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L82) | P1 | 첫 서재 등록의 실제 진입점 | [048](README.screens.md#s048) [049](README.screens.md#s049) [131](README.screens.md#s131) | 부분 | 지원 | 공유 DB의 설정 초안으로 추가·적용, 빈 등록 상태와 원본 위치 안내. 로컬 폴더 선택 분리 |
| <a id="scan-02"></a>[SCAN-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L83) | P1 | 라이브러리별 상태와 재시도 | [001](README.screens.md#s001) [009](README.screens.md#s009) [049](README.screens.md#s049) [131](README.screens.md#s131) | 부분 | 지원 | 미스캔·오류·중단·진행·변경 감지, 연결 상태와 폴더별 최근 시각 및 두 개수 표시, 재시도 |
| <a id="scan-03"></a>[SCAN-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L84) | P1 | 라이브러리 전용 메뉴 복원 | [001](README.screens.md#s001) [024](README.screens.md#s024) [131](README.screens.md#s131) | 부분 | 부분 | 우클릭과 더보기에서 독립된 루트 선택, 등록 해제와 파일 삭제 분리. 이름·태그 도구는 후속 |
| <a id="scan-04"></a>[SCAN-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L85) | P0 | 스마트 갱신·전체 재스캔·취소 | [009](README.screens.md#s009) [049](README.screens.md#s049) [131](README.screens.md#s131) | 부분 | 지원 | 목록과 메타데이터 각각 스마트·강제·취소, 우선 폴더와 기존 색인 범위, 내용 검색 별도 |
| <a id="scan-05"></a>[SCAN-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L86) | P0 | 선행 작업 정리와 완료 후 복귀 | [009](README.screens.md#s009) [049](README.screens.md#s049) [066](README.screens.md#s066) [079](README.screens.md#s079) | 부분 | 지원 | 누락 검사 취소, 종료 후 위치와 선택·검색·하위 폴더 포함 복구, 연결 오류를 구분해 재시도 |
| <a id="scan-06"></a>[SCAN-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L87) | P0 | 평소 폴더 조회와 잠금 작업 구분 | [003](README.screens.md#s003) [008](README.screens.md#s008) [009](README.screens.md#s009) [049](README.screens.md#s049) | 부분 | 지원 | 평소에는 목록을 먼저 표시하고 표지·폴더 크기·파일 변화를 뒤에서 확인. 쓰기 작업은 명시적으로 실행 |
| <a id="scan-07"></a>[SCAN-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L88) | P0 | 폴더 캐시와 점진 갱신 | [003](README.screens.md#s003) [009](README.screens.md#s009) [011](README.screens.md#s011) | 부분 | 부분 | 최근 폴더 대조 결과 8개와 표지 캐시, 지연 응답 격리. 파일 추가·제외 반영은 갱신에서 실행 |

## <a id="list"></a>LIST · 목록과 레이아웃

[shelves](../../src/shelves.rs) · [browser](../../src/browser.rs) · [columns](../../src/columns.rs) · [columns/table](../../src/columns/table.rs) · [columns/editor](../../src/columns/editor.rs) · [columns/export](../../src/columns/export.rs) · [columns/sort](../../src/columns/sort.rs) · [columns/disk](../../src/columns/disk.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="list-01"></a>[LIST-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L89) | P0 | 연속 목록·표지 격자·타일 | [003](README.screens.md#s003) [009](README.screens.md#s009) [011](README.screens.md#s011) [012](README.screens.md#s012) [037](README.screens.md#s037) | 지원 | 지원 | 세 가지 보기와 가상 스크롤 |
| <a id="list-02"></a>[LIST-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L90) | P0 | 그룹과 긴 스크롤 위치 | [003](README.screens.md#s003) [009](README.screens.md#s009) [011](README.screens.md#s011) [012](README.screens.md#s012) [015](README.screens.md#s015) | 부분 | 부분 | 방문 위치 및 보기별 스크롤 복원. 그룹별 첫 행 대신 상단 이동·접기 목록 |
| <a id="list-03"></a>[LIST-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L91) | P1 | 보기별 항목 크기 기억 | [003](README.screens.md#s003) [011](README.screens.md#s011) [012](README.screens.md#s012) [013](README.screens.md#s013) | 부분 | 지원 | 표 10~100, 타일·표지 10~150 독립 조절·복원 |
| <a id="list-04"></a>[LIST-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L92) | P1 | 선택 없음·결과 없음·빈 폴더 | [006](README.screens.md#s006) [007](README.screens.md#s007) [008](README.screens.md#s008) [009](README.screens.md#s009) | 지원 | 지원 | 빈 상태별 안내 |
| <a id="list-05"></a>[LIST-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L93) | P0 | 정렬 기준과 방향 | [009](README.screens.md#s009) [011](README.screens.md#s011) [012](README.screens.md#s012) [015](README.screens.md#s015) | 부분 | 지원 | 폴더 우선, 자연순, 생성일·수정일·파일명·제목·서지 정보 정렬, 미상값 뒤 배치 |
| <a id="list-06"></a>[LIST-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L94) | P1 | 폴더 크기 보완 | [009](README.screens.md#s009) [010](README.screens.md#s010) [011](README.screens.md#s011) | 지원 | 지원 | 직계 하위 폴더의 실제 파일 용량을 별도 계산. 숨김 포함·링크 제외·미완료 구분 |
| <a id="list-07"></a>[LIST-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L95) | P1 | 그룹화와 접기 | [003](README.screens.md#s003) [011](README.screens.md#s011) [012](README.screens.md#s012) [015](README.screens.md#s015) | 부분 | 지원 | 기존 8종과 폴더별 그룹, 일부와 전체 접기·펼치기, 그룹 이동 |
| <a id="list-08"></a>[LIST-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L96) | P1 | 필터·하위 포함·파일만 | [003](README.screens.md#s003) [009](README.screens.md#s009) [011](README.screens.md#s011) [022](README.screens.md#s022) | 부분 | 지원 | 파일만, 하위 폴더, 메타데이터·독서 상태·확장자 조건 |
| <a id="list-09"></a>[LIST-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L97) | P1 | 문자 인덱스와 초성 필터 | [003](README.screens.md#s003) [011](README.screens.md#s011) [012](README.screens.md#s012) | 지원 | 지원 | 한글·가나·다른 문자·숫자·기호별 이동과 추리기 |
| <a id="list-10"></a>[LIST-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L98) | P1 | 24개 컬럼과 저장 호환 | [011](README.screens.md#s011) [016](README.screens.md#s016) | 부분 | 지원 | 기존 키 24개와 순서·표시·폭·프리셋 불러오기. 이후 레이아웃은 Rust 설정에 저장 |
| <a id="list-11"></a>[LIST-11](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L99) | P1 | 표 헤더 폭·순서 직접 변경 | [011](README.screens.md#s011) [016](README.screens.md#s016) | 없음 | 지원 | 머리글 직접 재배치와 폭 조절, 가로 스크롤·Shift 휠 |
| <a id="list-12"></a>[LIST-12](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L100) | P1 | 이름 있는 레이아웃 관리 | [016](README.screens.md#s016) [017](README.screens.md#s017) | 없음 | 지원 | 이름 있는 열 구성 저장·편집·적용·삭제, 정렬·그룹 복원 |
| <a id="list-13"></a>[LIST-13](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L101) | P1 | CSV 내보내기 | [017](README.screens.md#s017) | 없음 | 지원 | 필터 통과 항목 전체, 접힌 행 포함. 현재 보이는 열 순서·UTF-8 BOM·수식 보호 |
| <a id="list-14"></a>[LIST-14](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L102) | P1 | 문자 레일에서 연속 탐색 | [003](README.screens.md#s003) [011](README.screens.md#s011) [012](README.screens.md#s012) [013](README.screens.md#s013) | 부분 | 지원 | 키보드와 포인터 연속 이동, 레일 가장자리 스크롤과 접힌 그룹 펼치기 |

## <a id="key"></a>KEY · 키보드·선택·드래그

[main](../../src/main.rs) · [browser](../../src/browser.rs) · [navigation](../../src/navigation.rs) · [shelves](../../src/shelves.rs) · [work/marquee](../../src/work/marquee.rs) · [work/transfer](../../src/work/transfer.rs) · [files](../../src/files.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="key-01"></a>[KEY-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L103) | P0 | 클릭·토글·연속 범위 | [003](README.screens.md#s003) [005](README.screens.md#s005) [013](README.screens.md#s013) | 지원 | 지원 | 클릭·조합키·범위 선택 |
| <a id="key-02"></a>[KEY-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L104) | P0 | 방향키와 Shift 범위 | [011](README.screens.md#s011) [012](README.screens.md#s012) [013](README.screens.md#s013) [015](README.screens.md#s015) | 지원 | 지원 | 격자와 목록의 Shift 이동 |
| <a id="key-03"></a>[KEY-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L105) | P0 | 전체·반전·선택 취소 | [003](README.screens.md#s003) [005](README.screens.md#s005) [011](README.screens.md#s011) [013](README.screens.md#s013) [142](README.screens.md#s142) | 부분 | 지원 | ⌘/Ctrl+A·I, Esc와 필터 범위 |
| <a id="key-04"></a>[KEY-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L106) | P0 | F1·F2·F3로 보내기 | [003](README.screens.md#s003) [005](README.screens.md#s005) [025](README.screens.md#s025) [142](README.screens.md#s142) | 없음 | 지원 | F1 평탄화·F2 내부 이름·F3 메타데이터, 입력 보호와 우클릭·카드 공통 수신 |
| <a id="key-05"></a>[KEY-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L107) | P0 | Enter·더블클릭·숫자키 | [009](README.screens.md#s009) [011](README.screens.md#s011) [013](README.screens.md#s013) [029](README.screens.md#s029) [142](README.screens.md#s142) | 지원 | 지원 | 읽기와 보기 키 |
| <a id="key-06"></a>[KEY-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L108) | P0 | 출처별 검색과 키 제한 | [018](README.screens.md#s018) [019](README.screens.md#s019) [033](README.screens.md#s033) [040](README.screens.md#s040) [142](README.screens.md#s142) | 부분 | 부분 | 조합 중·입력·대화상자·작업 중 전송 차단, 일부 출처별 키 차이 |
| <a id="key-07"></a>[KEY-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L109) | P0 | 이름 변경과 최근 실행 취소 | [023](README.screens.md#s023) [024](README.screens.md#s024) [030](README.screens.md#s030) [031](README.screens.md#s031) [054](README.screens.md#s054) | 없음 | 지원 | 트리·목록·컬렉션별 Shift+R과 최근 변경 ⌘/Ctrl+Z, 입력 포커스 보호 |
| <a id="key-08"></a>[KEY-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L110) | P0 | Delete·Backspace의 대상 | [032](README.screens.md#s032) [033](README.screens.md#s033) [036](README.screens.md#s036) [037](README.screens.md#s037) [039](README.screens.md#s039) | 부분 | 지원 | Delete·Backspace의 출처 구분, 목록 제외·기록 제거·컬렉션 삭제·파일 삭제 |
| <a id="key-09"></a>[KEY-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L111) | P0 | 파일 들기와 사각 선택 구분 | [003](README.screens.md#s003) [005](README.screens.md#s005) [009](README.screens.md#s009) [011](README.screens.md#s011) [012](README.screens.md#s012) | 없음 | 지원 | 선택 묶음·미선택 파일 들기와 목록 빈 곳 사각 선택 분리, 3px 클릭 유지 |
| <a id="key-10"></a>[KEY-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L112) | P0 | 화면 밖 연속 영역 선택 | [003](README.screens.md#s003) [005](README.screens.md#s005) [011](README.screens.md#s011) [012](README.screens.md#s012) [037](README.screens.md#s037) | 없음 | 지원 | 가상 목록 좌표로 화면 밖 행과 상하 자동 스크롤, 좌우 이탈 정지 |
| <a id="key-11"></a>[KEY-11](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L113) | P0 | 여러 번 누적 드래그 | [003](README.screens.md#s003) [005](README.screens.md#s005) [011](README.screens.md#s011) [012](README.screens.md#s012) [037](README.screens.md#s037) | 없음 | 지원 | 보조키를 누른 채 영역 누적·중복 제외, 일반 드래그는 교체 |
| <a id="key-12"></a>[KEY-12](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L114) | P0 | 드래그 회수와 선택 복원 | [003](README.screens.md#s003) [005](README.screens.md#s005) [011](README.screens.md#s011) [025](README.screens.md#s025) | 없음 | 지원 | Esc·포커스 변경·창 밖 놓기 시 전송 중단과 선택 복원 |

## <a id="find"></a>FIND · 검색과 태그

[find](../../src/find.rs) · [find/database](../../src/find/database.rs) · [find/extract](../../src/find/extract.rs) · [find/update](../../src/find/update.rs) · [find/panel](../../src/find/panel.rs) · [find/tags](../../src/find/tags.rs) · [find/tag_panel](../../src/find/tag_panel.rs) · [find/tests](../../src/find/tests.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="find-01"></a>[FIND-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L115) | P0 | 검색 범위와 대상 | [007](README.screens.md#s007) [019](README.screens.md#s019) [020](README.screens.md#s020) [033](README.screens.md#s033) | 부분 | 지원 | 전체 서재·현재 위치·목록 내 범위와 파일 정보·내용·전체 대상 |
| <a id="find-02"></a>[FIND-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L116) | P1 | 검색 실행과 최근 검색어 | [019](README.screens.md#s019) [020](README.screens.md#s020) | 부분 | 지원 | 별도 입력값·Enter·방향키·개별 삭제·최근 20개 |
| <a id="find-03"></a>[FIND-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L117) | P0 | 검색 결과 3,000건 경계 | [007](README.screens.md#s007) [020](README.screens.md#s020) | 부분 | 지원 | 제공처별 한도 적용 후 경로 중복 제거·3,000개 상한 안내 |
| <a id="find-04"></a>[FIND-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L118) | P0 | 합산 검색의 부분 실패 | [007](README.screens.md#s007) [020](README.screens.md#s020) [021](README.screens.md#s021) | 없음 | 지원 | 두 검색을 독립 처리하고 한쪽 오류와 빈 색인을 구분 |
| <a id="find-05"></a>[FIND-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L119) | P1 | 내용 색인의 원인별 상태 | [021](README.screens.md#s021) [049](README.screens.md#s049) | 없음 | 지원 | 서재별 문서·단어·용량·추출 상태·제한·저장 경로 안내 |
| <a id="find-06"></a>[FIND-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L120) | P0 | 색인 갱신·중지·삭제 | [021](README.screens.md#s021) | 없음 | 지원 | 변경 갱신·전체 재구축·중지·삭제 확인 및 분리된 볼륨 보호 |
| <a id="find-07"></a>[FIND-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L121) | P0 | DB 태그와 샘플 필드 구분 | [022](README.screens.md#s022) [050](README.screens.md#s050) | 부분 | 지원 | 서재 전수의 DB 기반 16개 분류와 로컬 도서 속성 |
| <a id="find-08"></a>[FIND-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L122) | P1 | 다중 태그 선택과 좁히기 | [022](README.screens.md#s022) [050](README.screens.md#s050) | 없음 | 지원 | 분류·값 검색, 정렬·더 보기·선택 칩, 모두·하나 이상, 적용·취소 |

## <a id="item"></a>ITEM · 상세와 표지

[shelves](../../src/shelves.rs) · [metadata](../../src/metadata.rs) · [art](../../src/art.rs) · [cover](../../src/cover.rs) · [cover/raster](../../src/cover/raster.rs) · [cover/cache](../../src/cover/cache.rs) · [cover/view](../../src/cover/view.rs) · [inspect](../../src/inspect.rs) · [inspect/panel](../../src/inspect/panel.rs) · [inspect/folder](../../src/inspect/folder.rs) · [catalog/rating](../../src/catalog/rating.rs) · [catalog/rating/dialog](../../src/catalog/rating/dialog.rs) · [publication](../../src/publication.rs) · [publication/replace](../../src/publication/replace.rs) · [publication/packed](../../src/publication/packed.rs) · [publication/info](../../src/publication/info.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="item-01"></a>[ITEM-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L128) | P0 | 선택 상세와 다중 선택 요약 | [004](README.screens.md#s004) [005](README.screens.md#s005) [006](README.screens.md#s006) [014](README.screens.md#s014) | 지원 | 지원 | 단일 항목·다중 선택 개수와 용량·일괄 작업 분리 |
| <a id="item-02"></a>[ITEM-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L129) | P1 | 도서 상세 필드 | [004](README.screens.md#s004) [011](README.screens.md#s011) [109](README.screens.md#s109) [110](README.screens.md#s110) | 부분 | 지원 | 선택한 책의 서지·발행일·태그·설명 펼침과 이어 읽기 |
| <a id="item-03"></a>[ITEM-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L130) | P1 | 만화 전용 정보 | [004](README.screens.md#s004) [023](README.screens.md#s023) [111](README.screens.md#s111) | 부분 | 지원 | 제작진·해상도·방향·줄거리·관련 정보·중복 검사와 웹 링크 |
| <a id="item-04"></a>[ITEM-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L131) | P1 | PDF·오디오 상세 분기 | [004](README.screens.md#s004) [112](README.screens.md#s112) [113](README.screens.md#s113) | 부분 | 지원 | PDF 버전·생성기·트래핑과 오디오 앨범·아티스트·트랙·실제 길이 구분 |
| <a id="item-05"></a>[ITEM-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L132) | P1 | 폴더 상세 집계 | [009](README.screens.md#s009) [010](README.screens.md#s010) | 지원 | 지원 | 폴더 하위 집계와 미확인 분량·오류 표시. 선택이 바뀌면 취소 |
| <a id="item-06"></a>[ITEM-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L133) | P1 | 폴더 안 표지 겹침 | [003](README.screens.md#s003) [009](README.screens.md#s009) [010](README.screens.md#s010) [012](README.screens.md#s012) [037](README.screens.md#s037) | 부분 | 지원 | 폴더와 컬렉션의 표지 후보 최대 12개 중 불러온 세 장 겹침·실패 대체 |
| <a id="item-07"></a>[ITEM-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L134) | P1 | 표지 요청과 무효화 | [003](README.screens.md#s003) [004](README.screens.md#s004) [009](README.screens.md#s009) [028](README.screens.md#s028) | 부분 | 부분 | 보이는 범위 요청·재검사, 7z·RAR·오디오 내장 그림. 일부 대형 도서의 표지 제한 |
| <a id="item-08"></a>[ITEM-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L135) | P1 | 표지 가장자리의 앰비언트 | [028](README.screens.md#s028) [047](README.screens.md#s047) | 없음 | 지원 | 가장자리 4%를 방향별 55%로 확장한 조명과 투명 이미지 대체 |
| <a id="item-09"></a>[ITEM-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L136) | P1 | 확대 탐색과 닫기 | [028](README.screens.md#s028) [047](README.screens.md#s047) | 없음 | 지원 | 원점 확대와 닫기, 포인터 기울기·방향키·카드/상세 복귀 |
| <a id="item-10"></a>[ITEM-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L137) | P1 | 반별 단위 평점 편집 | [004](README.screens.md#s004) [023](README.screens.md#s023) [056](README.screens.md#s056) | 부분 | 지원 | 1~10점 반별·호버·키보드·선택 효과·저장 중 잠금·취소와 재시도 |
| <a id="item-11"></a>[ITEM-11](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L138) | P0 | 파일과 DB의 평점 저장 차이 | [004](README.screens.md#s004) [056](README.screens.md#s056) | 부분 | 지원 | 형식별 원본·DB 저장, 재검증·선택 백업·충돌 중단·DB 확정 실패 시 원본 복원 |
| <a id="item-12"></a>[ITEM-12](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L139) | P1 | 표지와 상세의 읽기 상태 | [003](README.screens.md#s003) [004](README.screens.md#s004) [011](README.screens.md#s011) [012](README.screens.md#s012) [033](README.screens.md#s033) [039](README.screens.md#s039) | 지원 | 지원 | 진도·완독 상태 표시 |

## <a id="file"></a>FILE · 파일 작업

[popup](../../src/popup.rs) · [reading](../../src/reading.rs) · [files](../../src/files.rs) · [files/engine](../../src/files/engine.rs) · [files/rule](../../src/files/rule.rs) · [files/preview](../../src/files/preview.rs) · [files/dialog](../../src/files/dialog.rs) · [shared/paths](../../src/shared/paths.rs) · [files/removal](../../src/files/removal.rs) · [files/delete_dialog](../../src/files/delete_dialog.rs) · [shared/paths/removal](../../src/shared/paths/removal.rs) · [files/movement](../../src/files/movement.rs) · [files/move_dialog](../../src/files/move_dialog.rs) · [files/copy](../../src/files/copy.rs) · [shared/tree](../../src/shared/tree.rs) · [registry](../../src/registry.rs) · [shared/scan](../../src/shared/scan.rs) · [work/transfer](../../src/work/transfer.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="file-01"></a>[FILE-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L140) | P0 | 같은 명령의 다른 진입점 | [004](README.screens.md#s004) [023](README.screens.md#s023) [024](README.screens.md#s024) | 부분 | 부분 | 읽기·위치·이름 변경·작업 전송·정보 편집의 복수 진입점 |
| <a id="file-02"></a>[FILE-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L141) | P1 | 읽기·위치 열기와 외부 뷰어 | [023](README.screens.md#s023) [024](README.screens.md#s024) [029](README.screens.md#s029) [133](README.screens.md#s133) | 부분 | 부분 | 내장 열람·위치 열기, 외부 연결 없음 |
| <a id="file-03"></a>[FILE-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L142) | P0 | 파일 도구로 보내는 대상 | [023](README.screens.md#s023) [024](README.screens.md#s024) [025](README.screens.md#s025) [090](README.screens.md#s090) | 없음 | 부분 | 압축 평탄화·내부 이름·서지·표지·파일명·장르/태그 추가와 제거로 보내기. EPUB·텍본은 후속 |
| <a id="file-04"></a>[FILE-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L143) | P1 | 선택 파일 강제 업데이트 | [004](README.screens.md#s004) [023](README.screens.md#s023) | 없음 | 지원 | 선택 도서의 표지·정보 강제 갱신, 등록 외 경로 제외와 직접 편집 우선 |
| <a id="file-05"></a>[FILE-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L144) | P1 | 책 제목 기반 시리즈 분류 | [023](README.screens.md#s023) [026](README.screens.md#s026) [055](README.screens.md#s055) | 없음 | 지원 | 제목·권차·부가 표기 분리, 이미 분류된 폴더와 제목 없는 파일 제외 |
| <a id="file-06"></a>[FILE-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L145) | P0 | 라이브러리로 파일·폴더 이동 | [026](README.screens.md#s026) [055](README.screens.md#s055) | 없음 | 지원 | 파일·폴더별 대상 경로와 이전 라이브러리, 폴더 겹침 처리와 전체 경로 미리보기 |
| <a id="file-07"></a>[FILE-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L146) | P0 | 이동 충돌과 일괄 처리 | [026](README.screens.md#s026) [055](README.screens.md#s055) | 없음 | 지원 | 기존·예정 경로 충돌, 표지와 크기 비교, 이름 변경·건너뜀·대상 교체와 남은 항목 일괄 적용 |
| <a id="file-08"></a>[FILE-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L147) | P0 | 대량 이동 중간 상태 | [026](README.screens.md#s026) [055](README.screens.md#s055) | 없음 | 지원 | 대상 준비·복사·대조·저장과 중단, 실패 시 변경 묶음 복구, 빈 폴더 선택 정리 |
| <a id="file-09"></a>[FILE-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L148) | P1 | 공통 일괄 이름 규칙 | [030](README.screens.md#s030) [054](README.screens.md#s054) [062](README.screens.md#s062) [072](README.screens.md#s072) | 없음 | 부분 | 파일명 패턴 추론·%번호·정규식 전환과 순번, 내부·외부 작업 연동은 후속 |
| <a id="file-10"></a>[FILE-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L149) | P0 | 이름 미리보기와 검증 | [030](README.screens.md#s030) [054](README.screens.md#s054) | 없음 | 지원 | 늦은 응답 폐기, 실시간 오류·중복·유효 건수, 열 폭과 가로 스크롤 |
| <a id="file-11"></a>[FILE-11](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L150) | P0 | 변경 이력과 되돌리기 | [030](README.screens.md#s030) [054](README.screens.md#s054) [093](README.screens.md#s093) | 없음 | 지원 | 최근 30회, 파일 버전·경로 재검사, 교차 변경·실패 복구와 재실행 후 취소 |
| <a id="file-12"></a>[FILE-12](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L151) | P0 | 폴더명과 연관 경로 갱신 | [024](README.screens.md#s024) [031](README.screens.md#s031) [039](README.screens.md#s039) | 없음 | 지원 | 루트·하위 폴더의 설정·폴더 트리·독서 상태·색인·목록과 경로 기록 갱신 |
| <a id="file-13"></a>[FILE-13](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L152) | P0 | 휴지통 실패와 영구 삭제 확인 | [024](README.screens.md#s024) [032](README.screens.md#s032) | 없음 | 지원 | 폴더 포함 경고, OS 휴지통 실패분 별도 확인과 버전 재검증·취소 |
| <a id="file-14"></a>[FILE-14](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L153) | P0 | 부분 삭제 후 화면 정합성 | [024](README.screens.md#s024) [032](README.screens.md#s032) [033](README.screens.md#s033) [037](README.screens.md#s037) | 없음 | 지원 | 성공분만 서재·최근·컬렉션·설정·색인과 작업에서 정리, 실패·중단·저장 재시도 구분 |

## <a id="check"></a>CHECK · 중복과 누락 검사

[duplicates](../../src/duplicates.rs) · [duplicates/compare](../../src/duplicates/compare.rs) · [duplicates/scan](../../src/duplicates/scan.rs) · [duplicates/cache](../../src/duplicates/cache.rs) · [duplicates/tracking](../../src/duplicates/tracking.rs) · [volumes](../../src/volumes.rs) · [volumes/scope](../../src/volumes/scope.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="check-01"></a>[CHECK-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L154) | P1 | 중복 후보의 의미 | [051](README.screens.md#s051) [052](README.screens.md#s052) | 지원 | 지원 | 파일명 유사도와 후보 안내 |
| <a id="check-02"></a>[CHECK-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L155) | P0 | 목록별 검사 범위 | [011](README.screens.md#s011) [033](README.screens.md#s033) [037](README.screens.md#s037) [051](README.screens.md#s051) | 부분 | 지원 | 현재 목록과 선택의 실제 파일만 비교, 직접 폴더 탐색으로 미등록 후보 반영, 조건 변경과 중단 처리 |
| <a id="check-03"></a>[CHECK-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L156) | P1 | 중복 수·결과 보존 | [004](README.screens.md#s004) [011](README.screens.md#s011) [051](README.screens.md#s051) [052](README.screens.md#s052) | 부분 | 지원 | 0건과 미검사 구분, 표지·타일·열·상세 연동, 복수 후보와 크기·유사도, 결과 저장·복원·해제 |
| <a id="check-04"></a>[CHECK-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L157) | P1 | 누락 권수 자동·수동 검사 | [035](README.screens.md#s035) [053](README.screens.md#s053) | 부분 | 지원 | 등록한 DB와 색인 자동 확인, 실제 디스크 수동 재검사, 중단·지연 응답 폐기·경고와 재시도 |
| <a id="check-05"></a>[CHECK-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L158) | P1 | 누락 구간과 이동 | [053](README.screens.md#s053) | 지원 | 지원 | 누락 범위와 원본 폴더 이동 |

## <a id="shelf"></a>SHELF · 모아보기

[sidebar](../../src/sidebar.rs) · [recent](../../src/recent.rs) · [browser](../../src/browser.rs) · [navigation](../../src/navigation.rs) · [catalog/lists](../../src/catalog/lists.rs) · [shared/lists](../../src/shared/lists.rs) · [shared/progress](../../src/shared/progress.rs) · [shared/config](../../src/shared/config.rs) · [shared/watch](../../src/shared/watch.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="shelf-01"></a>[SHELF-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L164) | P1 | 고정 대시보드와 모아보기 맞춤 | [001](README.screens.md#s001) [035](README.screens.md#s035) | 부분 | 지원 | 대시보드 고정·기존 9개 항목의 숨김과 순서 복원, 드래그·키보드 편집 |
| <a id="shelf-02"></a>[SHELF-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L165) | P1 | 최근 읽음 50건과 기록만 제거 | [033](README.screens.md#s033) [034](README.screens.md#s034) | 부분 | 지원 | 직접 열었던 외부 항목과 미독 초기화를 포함한 최근 50건, 개별·전체 확인 및 DB 반영 |
| <a id="shelf-03"></a>[SHELF-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L166) | P1 | 최근 추가·업데이트·읽음의 필터 | [033](README.screens.md#s033) [034](README.screens.md#s034) | 부분 | 지원 | 각 화면의 기준일과 기간·확장자·상태·정렬·입력 복원, 서재 범위 안의 1,000개 상한 |
| <a id="shelf-04"></a>[SHELF-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L167) | P0 | 읽고 싶은 책 소속 판정 | [023](README.screens.md#s023) [024](README.screens.md#s024) [027](README.screens.md#s027) [037](README.screens.md#s037) | 지원 | 지원 | 기존 DB 소속과 선택 경로별 판정. 혼합 선택의 추가·제거와 저장 시 현재 소속 확인 |
| <a id="shelf-05"></a>[SHELF-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L168) | P0 | 파일과 폴더를 독립 항목으로 등록 | [023](README.screens.md#s023) [024](README.screens.md#s024) [027](README.screens.md#s027) [037](README.screens.md#s037) | 지원 | 지원 | 폴더·파일 독립 등록. 연결이 끊긴 항목도 유형 유지, 파일과 폴더가 바뀌면 저장 중단 |
| <a id="shelf-06"></a>[SHELF-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L169) | P0 | 컬렉션 가상 루트와 공통 목록 | [036](README.screens.md#s036) [037](README.screens.md#s037) | 부분 | 지원 | 책과 폴더를 가상 루트로 열고 하위에서 상위로 돌아가기 |
| <a id="shelf-07"></a>[SHELF-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L170) | P0 | 컬렉션 안팎 복귀 | [036](README.screens.md#s036) [037](README.screens.md#s037) [038](README.screens.md#s038) | 부분 | 지원 | 컬렉션과 즐겨찾기·희망 목록의 폴더 진입 출처와 이동 상태 유지 |
| <a id="shelf-08"></a>[SHELF-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L171) | P1 | 등록·이름 변경·삭제와 추가 | [027](README.screens.md#s027) [036](README.screens.md#s036) [038](README.screens.md#s038) | 지원 | 지원 | 기존 목록 ID로 생성·변경·삭제·다중 등록, 동시 편집 시 보호 |
| <a id="shelf-09"></a>[SHELF-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L172) | P1 | 재방문과 목록 캐시 | [027](README.screens.md#s027) [036](README.screens.md#s036) [037](README.screens.md#s037) | 부분 | 지원 | 현재 서재의 항목 ID를 재사용하고 창 복귀·1분 주기·F5에 변경 반영. 위치별 선택·스크롤을 별도 보관 |
| <a id="shelf-10"></a>[SHELF-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L173) | P1 | 즐겨찾기 폴더의 작업 방식 | [018](README.screens.md#s018) [024](README.screens.md#s024) [039](README.screens.md#s039) | 부분 | 지원 | 경로와 별칭을 보존하고 뒤로·상위 복귀, 선택 항목 등록만 해제 |
| <a id="shelf-11"></a>[SHELF-11](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L174) | P0 | 읽음 표시와 진행률 초기화 | [004](README.screens.md#s004) [023](README.screens.md#s023) [024](README.screens.md#s024) [033](README.screens.md#s033) | 없음 | 지원 | 파일·폴더 단위 완독·진도 초기화, 사용 중·미연결 파일 제외, 한 번에 최대 1만 권 |

## <a id="auth"></a>AUTH · 저자와 주석

[library](../../src/library.rs) · [reading](../../src/reading.rs) · [notes](../../src/notes.rs) · [notes/index](../../src/notes/index.rs) · [notes/feed](../../src/notes/feed.rs) · [notes/actions](../../src/notes/actions.rs) · [notes/export](../../src/notes/export.rs) · [reader/legacy](../../src/reader/legacy.rs) · [authors](../../src/authors.rs) · [authors/index](../../src/authors/index.rs) · [authors/panel](../../src/authors/panel.rs) · [authors/editor](../../src/authors/editor.rs) · [authors/search](../../src/authors/search.rs) · [authors/photo](../../src/authors/photo.rs) · [authors/store](../../src/authors/store.rs) · [net](../../src/net.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="auth-01"></a>[AUTH-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L175) | P1 | 저자 목록의 집계와 탐색 | [040](README.screens.md#s040) | 부분 | 지원 | 공동 저자 분리·정규화·파일 중복 제외, 문자 인덱스와 가상 목록 검색 |
| <a id="auth-02"></a>[AUTH-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L176) | P1 | 저자 상세와 소장 도서 | [040](README.screens.md#s040) [004](README.screens.md#s004) | 부분 | 지원 | 소장 도서, 정렬·검색·보기·선택 복귀와 상세 저자명에서 이동 |
| <a id="auth-03"></a>[AUTH-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L177) | P1 | 저자 정보 편집의 4개 탭 | [040](README.screens.md#s040) [041](README.screens.md#s041) | 없음 | 지원 | 소개·출처·사진 및 검색·업로드 4개 탭, 초안과 최종 확정 구분 |
| <a id="auth-04"></a>[AUTH-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L178) | P1 | 저자 검색 소스와 부분 실패 | [041](README.screens.md#s041) | 없음 | 부분 | 직접 통합한 7개 소스와 부분 실패·더 보기. Google·나무위키·네이버 사진은 기본 브라우저 |
| <a id="auth-05"></a>[AUTH-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L179) | P1 | 저자 사진 선택·편집·업로드 | [041](README.screens.md#s041) [094](README.screens.md#s094) | 없음 | 부분 | 5개 형식·16 MiB 제한, 파일 드롭·붙여넣기·후보 선택·회전·자르기. 브라우저 URL 직접 드롭 제외 |
| <a id="auth-06"></a>[AUTH-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L180) | P1 | 프로필 저장과 자동 정보 | [040](README.screens.md#s040) [041](README.screens.md#s041) | 없음 | 부분 | 기존 수동·자동 정보 읽기와 우선순위·숨김·복원, 조회 후 일치할 때 자동 정보 저장. 무인 갱신 제외 |
| <a id="auth-07"></a>[AUTH-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L181) | P1 | 주석 모아보기와 필터 | [042](README.screens.md#s042) [116](README.screens.md#s116) | 부분 | 지원 | 월별 그래프와 기간·표시 방식·색·도서·검색 필터, 날짜·도서별 묶기와 내보내기 |
| <a id="auth-08"></a>[AUTH-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L182) | P0 | 문장 펼치기·복사·읽기·삭제 | [002](README.screens.md#s002) [042](README.screens.md#s042) [116](README.screens.md#s116) [118](README.screens.md#s118) | 부분 | 지원 | 원문 펼치기·복사, 해당 위치 열기, 확인 후 개별 삭제와 열린 뷰어 반영 |

## <a id="org"></a>ORG · 압축 정리

[work/organizer](../../src/work/organizer.rs) · [work/organizer/plan](../../src/work/organizer/plan.rs) · [work/organizer/layout](../../src/work/organizer/layout.rs) · [work/organizer/names](../../src/work/organizer/names.rs) · [work/organizer/panel](../../src/work/organizer/panel.rs) · [work/organizer/engine](../../src/work/organizer/engine.rs) · [files/output](../../src/files/output.rs) · [shared/paths/outputs](../../src/shared/paths/outputs.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="org-01"></a>[ORG-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L188) | P0 | 평탄화 입력과 분석 제외 | [057](README.screens.md#s057) [058](README.screens.md#s058) [063](README.screens.md#s063) | 없음 | 지원 | 원본 중복 제외, 하위 폴더와 내부 압축, 같은 이름의 ZIP 한 겹을 분석하고 실패 사유를 표시 |
| <a id="org-02"></a>[ORG-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L189) | P0 | 시리즈 그룹과 실제 작업 단위 | [057](README.screens.md#s057) [059](README.screens.md#s059) | 없음 | 지원 | 경로와 공백·대소문자를 정리한 시리즈로 그룹화. 원본별 체크·출력 폴더 지원 |
| <a id="org-03"></a>[ORG-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L190) | P0 | 고정 헤더·상위 행과 대량 트리 | [057](README.screens.md#s057) [059](README.screens.md#s059) [064](README.screens.md#s064) | 없음 | 지원 | 가상 트리, 고정 열 제목과 현재 그룹, 전체·그룹 펼침 |
| <a id="org-04"></a>[ORG-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L191) | P0 | 행 강조·작업 체크·제거 | [057](README.screens.md#s057) [059](README.screens.md#s059) [064](README.screens.md#s064) | 없음 | 지원 | 실행 체크·행 강조·하위 이름 선택 분리, 체크와 강조를 따로 제거 |
| <a id="org-05"></a>[ORG-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L192) | P0 | 트리 키보드와 하위 선택 | [057](README.screens.md#s057) [059](README.screens.md#s059) [062](README.screens.md#s062) [142](README.screens.md#s142) | 없음 | 지원 | 위·아래, 좌우 펼침, Home·End, 전체 강조, 삭제, 하위 선택과 Shift+R |
| <a id="org-06"></a>[ORG-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L193) | P0 | 저장 경로 직접 입력과 폴더명 | [057](README.screens.md#s057) [060](README.screens.md#s060) [061](README.screens.md#s061) | 없음 | 지원 | 경로 입력·선택, 원본/제목/파일명으로 출력 폴더 지정 |
| <a id="org-07"></a>[ORG-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L194) | P1 | 혼합 경로·폴더명 복사·Everything | [057](README.screens.md#s057) [060](README.screens.md#s060) [065](README.screens.md#s065) | 없음 | 지원 | 다중 경로 표시와 단일 폴더명 복사, Everything es 프로토콜 호출. 외부 앱 필요 |
| <a id="org-08"></a>[ORG-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L195) | P0 | 일괄 파일명 8개 규칙 | [060](README.screens.md#s060) [061](README.screens.md#s061) [062](README.screens.md#s062) | 없음 | 지원 | 권·화·기존 이름·폴더명·제목 복원과 폴더별 연속 순번 3종 |
| <a id="org-09"></a>[ORG-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L196) | P0 | 하위 파일 일괄 이름 바꾸기 | [059](README.screens.md#s059) [062](README.screens.md#s062) | 없음 | 지원 | Shift 범위·사각 선택, 공통 편집기의 출력 이름 미리보기. 실행 전 파일 불변 |
| <a id="org-10"></a>[ORG-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L197) | P1 | 실행 전 중복 경로 표시 | [064](README.screens.md#s064) [065](README.screens.md#s065) | 없음 | 지원 | 기존 경로와 예약된 출력의 충돌 번호 미리보기, 실행 직전 재확인 |
| <a id="org-11"></a>[ORG-11](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L198) | P0 | 체크 기준 실행과 다음 큐 초기화 | [064](README.screens.md#s064) [066](README.screens.md#s066) [130](README.screens.md#s130) | 없음 | 지원 | 체크한 원본별 옵션과 최대 두 작업, 실행 잠금. 다음 탭은 성공 시 초기화 |
| <a id="org-12"></a>[ORG-12](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L199) | P0 | 변환·원본 보관·실패 정리 | [066](README.screens.md#s066) [067](README.screens.md#s067) [130](README.screens.md#s130) | 없음 | 지원 | 직접 복사와 권별 분리·재압축, 원본 보관·교체와 실패 시 묶음 복원 |
| <a id="org-13"></a>[ORG-13](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L200) | P0 | 결과와 이름 변경 이어서 하기 | [067](README.screens.md#s067) [068](README.screens.md#s068) | 없음 | 지원 | 저장·유지·오류, 설정한 완료음, 실제 존재하는 결과만 내부 이름 편집으로 전달 |

## <a id="ren"></a>REN · 압축 내부 이름 변경

[work](../../src/work.rs) · [work/intake](../../src/work/intake.rs) · [work/panel](../../src/work/panel.rs) · [work/renamer](../../src/work/renamer.rs) · [work/renamer/engine](../../src/work/renamer/engine.rs) · [work/renamer/panel](../../src/work/renamer/panel.rs) · [work/renamer/dialogs](../../src/work/renamer/dialogs.rs) · [work/renamer/pages](../../src/work/renamer/pages.rs) · [work/bitmap](../../src/work/bitmap.rs) · [work/container](../../src/work/container.rs) · [files/output](../../src/files/output.rs) · [shared/paths/outputs](../../src/shared/paths/outputs.rs) · [work/history](../../src/work/history.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="ren-01"></a>[REN-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L201) | P0 | 대상 분석·빈 상태·추가 | [068](README.screens.md#s068) [069](README.screens.md#s069) [076](README.screens.md#s076) | 없음 | 지원 | 폴더·외부 드롭 수집, 기존 편집 보존, 중복·중첩·미지원·암호·손상 구분 |
| <a id="ren-02"></a>[REN-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L202) | P0 | 압축 파일과 내부 행의 연결 | [068](README.screens.md#s068) [070](README.screens.md#s070) [073](README.screens.md#s073) | 없음 | 지원 | 두 표와 표지·선택 이미지, 누락·쪽수·용량·압축·EXIF 연동 |
| <a id="ren-03"></a>[REN-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L203) | P0 | 두 표의 키보드 포커스 | [068](README.screens.md#s068) [070](README.screens.md#s070) [142](README.screens.md#s142) | 없음 | 지원 | Tab으로 표 전환, 각 표의 상하·처음·끝·삭제 대상 구분 |
| <a id="ren-04"></a>[REN-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L204) | P1 | 이름 패턴과 시작 번호 | [068](README.screens.md#s068) [071](README.screens.md#s071) | 없음 | 지원 | 패턴 5종과 시작 번호 0~999999, 유지·직접 입력 |
| <a id="ren-05"></a>[REN-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L205) | P1 | 이미지 압축·EXIF·변환 배지 | [068](README.screens.md#s068) [071](README.screens.md#s071) [130](README.screens.md#s130) | 없음 | 지원 | 체크와 별개인 행별·전체 이미지 압축과 EXIF, 후속 기본값 및 형식 표시 |
| <a id="ren-06"></a>[REN-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L206) | P0 | 원본 압축 파일의 우클릭 메뉴 | [068](README.screens.md#s068) [072](README.screens.md#s072) | 없음 | 부분 | 원본 위치·다시 불러오기, 이름 변경은 등록된 서재 안에서 지원 |
| <a id="ren-07"></a>[REN-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L207) | P1 | 표지와 포커스 이미지 지연 로딩 | [070](README.screens.md#s070) [073](README.screens.md#s073) | 없음 | 지원 | 표지와 선택 이미지 별도 지연 요청, 원본 버전 및 요청 재검증 |
| <a id="ren-08"></a>[REN-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L208) | P0 | 내부 행 직접 수정과 삭제 예정 | [070](README.screens.md#s070) [071](README.screens.md#s071) [074](README.screens.md#s074) | 없음 | 지원 | 새 이름 셀·Enter 편집, 삭제 표시·취소와 순번 재계산 |
| <a id="ren-09"></a>[REN-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L209) | P0 | 행 드래그와 네 이동 버튼 | [070](README.screens.md#s070) [074](README.screens.md#s074) [075](README.screens.md#s075) | 없음 | 지원 | 끌기와 위·아래·맨 위·맨 아래 버튼, ⌘/Ctrl+방향키 |
| <a id="ren-10"></a>[REN-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L210) | P1 | 누락 페이지 경고 | [068](README.screens.md#s068) [076](README.screens.md#s076) | 없음 | 지원 | 경로·접두사·유니코드 숫자별 누락 구간 표시 |
| <a id="ren-11"></a>[REN-11](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L211) | P0 | 실행 전 검증과 다른 탭 초기화 | [074](README.screens.md#s074) [075](README.screens.md#s075) [077](README.screens.md#s077) | 없음 | 지원 | 중복 이름·전체 삭제·기존 경로 거절, 수량·백업 확인과 성공 후 다른 목록 초기화 |
| <a id="ren-12"></a>[REN-12](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L212) | P0 | 재압축 방식과 보호 | [075](README.screens.md#s075) [077](README.screens.md#s077) [078](README.screens.md#s078) [130](README.screens.md#s130) | 없음 | 부분 | 일괄 검증·복원, ZIP 압축 본문과 주석 보존, 7z·RAR, JPEG·EXIF·WebP. 무손실 WebP만 사용하며 CBR은 RAR로 출력 |
| <a id="ren-13"></a>[REN-13](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L213) | P0 | 완료 후 재분석과 메타데이터 전달 | [078](README.screens.md#s078) [079](README.screens.md#s079) | 없음 | 지원 | 검증 후 원래 행과 활성 위치 유지, 결과 재분석 및 메타데이터 전달 |

## <a id="meta"></a>META · 메타데이터 편집

[catalog/details](../../src/catalog/details.rs) · [work](../../src/work.rs) · [work/intake](../../src/work/intake.rs) · [work/panel](../../src/work/panel.rs) · [publication/info](../../src/publication/info.rs) · [work/metadata](../../src/work/metadata.rs) · [work/metadata/actions](../../src/work/metadata/actions.rs) · [work/metadata/fields](../../src/work/metadata/fields.rs) · [work/metadata/lookup](../../src/work/metadata/lookup.rs) · [work/metadata/save](../../src/work/metadata/save.rs) · [shared/metadata](../../src/shared/metadata.rs) · [shared/metadata/text](../../src/shared/metadata/text.rs) · [publication/metadata](../../src/publication/metadata.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="meta-01"></a>[META-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L219) | P0 | 분석과 중복 추가 | [079](README.screens.md#s079) [080](README.screens.md#s080) | 없음 | 지원 | 중첩·비지원 사유 구분, 같은 경로의 체크·일괄 초안 유지. 저장하지 않은 수정이 있으면 덮지 않고 안내 |
| <a id="meta-02"></a>[META-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L220) | P0 | 작업 트리의 활성·체크·제거 | [079](README.screens.md#s079) [080](README.screens.md#s080) [088](README.screens.md#s088) | 없음 | 지원 | 폴더명 그룹 접기·펼치기, 체크와 활성 분리, 그룹 삭제 확인·인접 파일 선택 |
| <a id="meta-03"></a>[META-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L221) | P1 | 작업 목록의 메타데이터 편집일 | [079](README.screens.md#s079) [088](README.screens.md#s088) [089](README.screens.md#s089) | 없음 | 지원 | 기존 만화·PDF 메타데이터 날짜, 한국 표준시와 No Data 구분 |
| <a id="meta-04"></a>[META-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L222) | P0 | 자료 유형과 파일별 일괄 편집 초안 | [079](README.screens.md#s079) [084](README.screens.md#s084) [087](README.screens.md#s087) | 부분 | 지원 | 자료 유형별 필드와 일괄 초안, EPUB·TXT·오디오 표지와 저장 지원 여부 표시 |
| <a id="meta-05"></a>[META-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L223) | P0 | 필드 화살표와 책 한 권 복사 | [079](README.screens.md#s079) [084](README.screens.md#s084) [087](README.screens.md#s087) | 없음 | 지원 | 한 항목 양방향 복사, 원본 전체 복사·현재 책 반영·빈 값 정책 |
| <a id="meta-06"></a>[META-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L224) | P0 | 권·화·날짜의 증감 | [079](README.screens.md#s079) [087](README.screens.md#s087) | 없음 | 지원 | 두 열 숫자 증감, 날짜 범위와 권·화의 소수 끝자리 유지 |
| <a id="meta-07"></a>[META-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L225) | P1 | 긴 소개와 검색형 후보 선택 | [079](README.screens.md#s079) [084](README.screens.md#s084) | 없음 | 지원 | 한글 여러 줄 편집, 기존 값·출판사·시리즈 그룹 검색과 직접 입력 |
| <a id="meta-08"></a>[META-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L226) | P0 | 장르·태그 칩과 필드별 시리즈 적용 | [079](README.screens.md#s079) [084](README.screens.md#s084) [087](README.screens.md#s087) | 없음 | 지원 | 통합 장르·태그 / 만화 개별 필드, 칩 추가·삭제·중복 방지, 한 필드 적용 |
| <a id="meta-09"></a>[META-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L227) | P0 | 시리즈 일괄 적용 범위 | [079](README.screens.md#s079) [087](README.screens.md#s087) | 없음 | 지원 | 체크와 독립된 그룹·유형별 시리즈 편집, 제목·쪽수·권·화 추정과 TXT 번호 유지 |
| <a id="meta-10"></a>[META-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L228) | P1 | 개별 자동 입력과 시리즈 초기화 | [079](README.screens.md#s079) [087](README.screens.md#s087) | 없음 | 지원 | 필드 자동 추정과 시리즈 원복 확인, TXT 표지 변경 취소 |
| <a id="meta-11"></a>[META-11](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L229) | P0 | 최신권에서 공통값 불러오기 | [079](README.screens.md#s079) [087](README.screens.md#s087) | 없음 | 지원 | 서재 조회, 경로와 유형 확인, 권·화·수정일 순서, 파일 내부 제목 재확인, 늦은 응답 제외 |
| <a id="meta-12"></a>[META-12](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L230) | P0 | 메타데이터 키모드 | [079](README.screens.md#s079) [081](README.screens.md#s081) [087](README.screens.md#s087) [088](README.screens.md#s088) [142](README.screens.md#s142) | 없음 | 지원 | S·D·X·C, Ctrl/⌘ F·S와 Shift, 조합·포커스·모달·반복·작업 가드 |
| <a id="meta-13"></a>[META-13](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L231) | P0 | 읽기 전용 형식과 저장 대상 | [079](README.screens.md#s079) [088](README.screens.md#s088) [089](README.screens.md#s089) | 부분 | 지원 | 개별·체크 저장, 읽기 전용 사유 및 결과 구분 |
| <a id="meta-14"></a>[META-14](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L232) | P0 | 형식별 기록 경로와 백업 | [079](README.screens.md#s079) [088](README.screens.md#s088) [089](README.screens.md#s089) [130](README.screens.md#s130) | 없음 | 부분 | ComicInfo·OPF·PDF 정보와 XMP·오디오 태그 및 TXT DB, 원본 백업. 대형 PDF 제한 |
| <a id="meta-15"></a>[META-15](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L233) | P0 | 저장 중 잠금과 부분 성공 | [088](README.screens.md#s088) [089](README.screens.md#s089) [057](README.screens.md#s057) [068](README.screens.md#s068) | 없음 | 지원 | 단일·체크 저장 중복 방지, 업무 목록 정리·서재 재조회, 표지 반영과 성공·실패·중단 구분 |

## <a id="src"></a>SRC · 자료 검색과 적용

[work/metadata/discovery](../../src/work/metadata/discovery.rs) · [work/metadata/discovery/render](../../src/work/metadata/discovery/render.rs) · [work/metadata/discovery/settings](../../src/work/metadata/discovery/settings.rs) · [work/metadata/discovery/assist](../../src/work/metadata/discovery/assist.rs) · [providers](../../src/providers.rs) · [providers/service](../../src/providers/service.rs) · [providers/policy](../../src/providers/policy.rs) · [providers/rank](../../src/providers/rank.rs) · [providers/http](../../src/providers/http.rs) · [providers/ai](../../src/providers/ai.rs) · [providers/tests](../../src/providers/tests.rs) · [shared/providers](../../src/shared/providers.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="src-01"></a>[SRC-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L234) | P1 | 매체별 검색 소스 | [079](README.screens.md#s079) [081](README.screens.md#s081) [134](README.screens.md#s134) [135](README.screens.md#s135) | 없음 | 지원 | 만화·책·PDF·오디오 유형에 맞는 개별 및 통합 검색원, 필수 키 없음과 사용 불가 구분 |
| <a id="src-02"></a>[SRC-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L235) | P1 | 통합 검색과 늦은 응답 | [081](README.screens.md#s081) [082](README.screens.md#s082) [083](README.screens.md#s083) [086](README.screens.md#s086) | 없음 | 지원 | 동시에 최대 3개 제공처, 제목 유사도 정렬, 일부 실패 보존과 이전 조회 무효화 |
| <a id="src-03"></a>[SRC-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L236) | P1 | 왼쪽 결과와 오른쪽 상세 | [081](README.screens.md#s081) [082](README.screens.md#s082) [083](README.screens.md#s083) | 없음 | 지원 | 결과 이동·표지·정보·원문·태그와 S·C·X, 검색어 입력 중 단축키 보호 |
| <a id="src-04"></a>[SRC-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L237) | P1 | 제외 후 페이지 이동 | [081](README.screens.md#s081) [082](README.screens.md#s082) [083](README.screens.md#s083) [085](README.screens.md#s085) | 없음 | 지원 | 제공처별 다음 쪽 여부와 제외 조건을 구분, 표시 0건일 때도 다음 쪽 유지 |
| <a id="src-05"></a>[SRC-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L238) | P1 | 톱니 설정·취소·캐시 비우기 | [081](README.screens.md#s081) [082](README.screens.md#s082) [085](README.screens.md#s085) [134](README.screens.md#s134) | 없음 | 지원 | 톱니와 환경설정에서 같은 설정 편집, 취소와 확인 후 Rust 캐시 삭제·첫 쪽 재조회 |
| <a id="src-06"></a>[SRC-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L239) | P0 | 목록 제외와 적용 태그 제외의 차이 | [081](README.screens.md#s081) [082](README.screens.md#s082) [083](README.screens.md#s083) [084](README.screens.md#s084) [085](README.screens.md#s085) [086](README.screens.md#s086) [134](README.screens.md#s134) | 없음 | 지원 | 제목 포함어, 결과 태그 일치, 태그 변환 전후 제외와 상세 태그 토글 |
| <a id="src-07"></a>[SRC-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L240) | P0 | 선택한 결과를 일괄 편집란으로 | [081](README.screens.md#s081) [082](README.screens.md#s082) [086](README.screens.md#s086) | 없음 | 지원 | 제목 장식·언어·만화 방향 보완, 수동 선택을 일괄 초안으로 병합하고 비어 있는 TXT만 표지도 자동 지정 |
| <a id="src-08"></a>[SRC-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L241) | P0 | 시리즈 자동 매칭 | [079](README.screens.md#s079) [081](README.screens.md#s081) [086](README.screens.md#s086) [087](README.screens.md#s087) | 없음 | 지원 | 추정 검색어, 첫 표시 후보와 같은 그룹·유형의 초안 채우기, 권차 등 파일별 보완 |
| <a id="src-09"></a>[SRC-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L242) | P1 | 리디 출간일과 Comic Vine 상세 | [081](README.screens.md#s081) [082](README.screens.md#s082) | 없음 | 지원 | 리디와 Vine 등 세부 조회, 요청과 책 식별자 검사, 보완 후 다시 제외 조건 적용 |
| <a id="src-10"></a>[SRC-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L243) | P1 | 번역·표지 제목 추정·원문 연결 | [081](README.screens.md#s081) [082](README.screens.md#s082) [085](README.screens.md#s085) | 없음 | 부분 | 원문·번역, 축소 표지 확인·검색 대조와 제목 후보 선택, 원문 연결. 실서비스 미검증 |

## <a id="art"></a>ART · 표지 편집

[publication/artwork](../../src/publication/artwork.rs) · [publication/artwork/epub](../../src/publication/artwork/epub.rs) · [publication/sound](../../src/publication/sound.rs) · [shared/metadata/cover](../../src/shared/metadata/cover.rs) · [shared/positions](../../src/shared/positions.rs) · [work/images](../../src/work/images.rs) · [work/metadata/covers](../../src/work/metadata/covers.rs) · [work/metadata/covers/panel](../../src/work/metadata/covers/panel.rs) · [publication/artwork/comic](../../src/publication/artwork/comic.rs) · [work/tools/covers](../../src/work/tools/covers.rs) · [work/tools/covers/search](../../src/work/tools/covers/search.rs) · [work/tools/covers/save](../../src/work/tools/covers/save.rs) · [shared/metadata/artwork](../../src/shared/metadata/artwork.rs) · [work/imaging](../../src/work/imaging.rs) · [work/imaging/recipe](../../src/work/imaging/recipe.rs) · [work/imaging/render](../../src/work/imaging/render.rs) · [work/imaging/pointer](../../src/work/imaging/pointer.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="art-01"></a>[ART-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L244) | P0 | 편집기 안의 표지와 전용 도구 | [079](README.screens.md#s079) [081](README.screens.md#s081) [082](README.screens.md#s082) [094](README.screens.md#s094) | 없음 | 지원 | 편집기 EPUB 내부·외부 이미지, TXT 지정·제거, 오디오 내장 원복·이미지 추출, 검색 결과 X |
| <a id="art-02"></a>[ART-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L245) | P0 | TXT 시리즈 표지와 메모리 | [079](README.screens.md#s079) [087](README.screens.md#s087) [094](README.screens.md#s094) | 없음 | 지원 | 표지만 시리즈의 다른 TXT에 전파. 활성 파일 미리보기 1개와 원본 임시 파일 공유 |
| <a id="art-03"></a>[ART-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L246) | P0 | 대상 전달과 대기 요청 | [090](README.screens.md#s090) [094](README.screens.md#s094) [095](README.screens.md#s095) | 없음 | 지원 | 파일·폴더 전달, 추가·교체·취소, 처리 중 대기와 중복·제외 안내 |
| <a id="art-04"></a>[ART-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L247) | P1 | 기존·새 표지와 목록 조작 | [094](README.screens.md#s094) [095](README.screens.md#s095) | 없음 | 지원 | 기존·새 표지 비교와 저장·해제, 그룹별 열기·체크·제거, 방향키와 크기 조절 |
| <a id="art-05"></a>[ART-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L248) | P0 | 그룹별·파일별 후보 보존 | [094](README.screens.md#s094) [095](README.screens.md#s095) | 없음 | 지원 | 전체 경로별 그룹과 파일 후보 분리, 누락 개수 안내와 저장 차단 |
| <a id="art-06"></a>[ART-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L249) | P0 | 교체·추가·재번호와 저장 위치 | [094](README.screens.md#s094) [095](README.screens.md#s095) [130](README.screens.md#s130) | 없음 | 지원 | 만화·EPUB 추가와 교체, 연속 번호, 오디오 앞표지, DB 표지와 RAR 원본 유지 CBZ 변환 |
| <a id="art-07"></a>[ART-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L250) | P1 | 로컬 이미지·클립보드·혼합 드롭 | [094](README.screens.md#s094) | 없음 | 지원 | 이미지와 공개 주소 붙여넣기, 이미지 1장과 서재 파일 혼합 전달, 추가·교체 구분 |
| <a id="art-08"></a>[ART-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L251) | P1 | 웹 이미지 검색과 세션 | [094](README.screens.md#s094) [095](README.screens.md#s095) | 없음 | 부분 | GPUI에서 Google·Bing·네이버 검색어 공유, 정적 이미지 결과와 외부 브라우저 열기. 스크립트·로그인이 필요한 사이트는 외부에서 복사 |
| <a id="art-09"></a>[ART-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L252) | P1 | 표지 전용 검색과 고화질 대체 | [094](README.screens.md#s094) [095](README.screens.md#s095) | 없음 | 지원 | 통합·개별 검색원과 형식별 대체, 일부 실패와 페이지, 작은 이미지 표시 후 고해상도 갱신, 휠 이동 보간 |
| <a id="art-10"></a>[ART-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L253) | P1 | 내부 이미지 탐색 | [094](README.screens.md#s094) [095](README.screens.md#s095) | 없음 | 지원 | 만화·EPUB 내부 이미지 12개씩, 원본 변경과 손상 구분, 방향키와 페이지 이동 |
| <a id="art-11"></a>[ART-11](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L254) | P1 | 후보 도착·취소와 임시 이미지 수명 | [094](README.screens.md#s094) [095](README.screens.md#s095) | 없음 | 지원 | 선택 범위별 로딩·취소와 임시 파일 수명, 등장 효과와 동작 줄이기, 확인 중 저장 방지 |
| <a id="art-12"></a>[ART-12](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L255) | P1 | 표지 이미지 편집 | [094](README.screens.md#s094) [095](README.screens.md#s095) | 없음 | 지원 | 원본 유지, 크기와 비율·회전·반전·자르기, 22개 필터와 조정, 영역·테두리, 투명 PNG와 16 MiB 상한 |
| <a id="art-13"></a>[ART-13](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L256) | P0 | 뷰어와 동시 접근·교체 안전 | [094](README.screens.md#s094) [095](README.screens.md#s095) [111](README.screens.md#s111) | 없음 | 지원 | 열람과 동시 저장 제한, 파일·DB 재검사와 백업·복원, 만화와 EPUB 위치 보정 |
| <a id="art-14"></a>[ART-14](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L257) | P0 | 일괄 처리·중지·결과 재검사 | [094](README.screens.md#s094) [095](README.screens.md#s095) | 없음 | 지원 | 중복 제거, 파일 사이에서 중지, 전체 처리 내역과 경로 복사·위치 열기, 저장 후 서재 재조회 |

## <a id="tools"></a>TOOLS · 파일 도구

[work/tools](../../src/work/tools.rs) · [work/tools/catalog](../../src/work/tools/catalog.rs) · [work/tools/receive](../../src/work/tools/receive.rs) · [work/tools/covers](../../src/work/tools/covers.rs) · [work/tools/optimizer](../../src/work/tools/optimizer.rs) · [work/tools/optimizer/scan](../../src/work/tools/optimizer/scan.rs) · [shared/paths/names](../../src/shared/paths/names.rs) · [work/tools/tags](../../src/work/tools/tags.rs) · [shared/metadata/tags](../../src/shared/metadata/tags.rs) · [shared/metadata/tags/journal](../../src/shared/metadata/tags/journal.rs) · [publication/packed/tags](../../src/publication/packed/tags.rs) · [work/tools/epub](../../src/work/tools/epub.rs) · [work/tools/epub/panel](../../src/work/tools/epub/panel.rs) · [publication/optimize](../../src/publication/optimize.rs) · [publication/optimize/references](../../src/publication/optimize/references.rs) · [publication/optimize/save](../../src/publication/optimize/save.rs) · [publication/packed/epub](../../src/publication/packed/epub.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="tools-01"></a>[TOOLS-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L263) | P1 | 도구 카탈로그와 준비 중 표시 | [090](README.screens.md#s090) [057](README.screens.md#s057) [068](README.screens.md#s068) [079](README.screens.md#s079) [100](README.screens.md#s100) | 없음 | 부분 | 작업 탭 3개와 표지·파일명·장르·태그 추가·제거·EPUB 용량 최적화, 이식 대기와 기존 준비 중 9개 표시 |
| <a id="tools-02"></a>[TOOLS-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L264) | P0 | 도구별 경로 전달과 이탈 보호 | [090](README.screens.md#s090) [091](README.screens.md#s091) [092](README.screens.md#s092) [093](README.screens.md#s093) [094](README.screens.md#s094) [096](README.screens.md#s096) [097](README.screens.md#s097) [098](README.screens.md#s098) [100](README.screens.md#s100) | 없음 | 부분 | 경로 추가·교체와 검사 중 요청 대기, 닫기 확인과 모드 전환. 텍본과 EPUB 제작 분기는 후속 |
| <a id="tools-03"></a>[TOOLS-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L265) | P1 | 파일명 검사 범위 | [093](README.screens.md#s093) | 없음 | 지원 | 모든 파일·지원·사용자 확장자, 하위·숨김·백업 설정, 링크 제외, 단일 규칙 이상, 설정 변경 시 재검사 |
| <a id="tools-04"></a>[TOOLS-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L266) | P0 | 분리 한글과 검토 필요 후보 | [093](README.screens.md#s093) | 없음 | 지원 | 한글 자모와 호환 자모 조합, 모호한 조합·한 음절 수동 체크, 외국어 결합·확장자 보존 |
| <a id="tools-05"></a>[TOOLS-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L267) | P1 | 그룹 목록·편집·제거 | [093](README.screens.md#s093) | 없음 | 지원 | 폴더 접기·체크·제외, 행별 편집, 폴더와 선택 모두 제거, 150개씩 표시 |
| <a id="tools-06"></a>[TOOLS-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L268) | P0 | 이름 유효성·중복 판정 | [093](README.screens.md#s093) | 없음 | 지원 | 확장자·예약명·금지 문자·이름 길이, 폴더 단위 중복·기존 이름·변경 직전 버전 검사 |
| <a id="tools-07"></a>[TOOLS-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L269) | P0 | 파일명 적용 후 되돌리기 | [093](README.screens.md#s093) | 없음 | 지원 | 최근 변경 ID 대조와 경로 재연결, 부분 처리와 남은 복원 목록 유지, 파일별 결과 |
| <a id="tools-08"></a>[TOOLS-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L270) | P0 | CBZ 작업 범위와 검사 | [096](README.screens.md#s096) [097](README.screens.md#s097) | 없음 | 지원 | 직접 추가·등록 루트 체크, 입력 중복·하위·링크 제외, 50개씩 검색과 접기, 읽기 전용 검사 |
| <a id="tools-09"></a>[TOOLS-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L271) | P1 | 장르·태그 집계와 제거 | [096](README.screens.md#s096) | 없음 | 지원 | 장르·태그별 파일 수, 일치 항목만 제거, 검색·분류·자연 정렬과 선택 해제 |
| <a id="tools-10"></a>[TOOLS-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L272) | P0 | 장르·태그 누적 추가 | [097](README.screens.md#s097) | 없음 | 지원 | 문자·항목 개수 검증, 유니코드·대소문자 중복 제외, 기존 표기와 구분자 보존, XML 생성 |
| <a id="tools-11"></a>[TOOLS-11](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L273) | P0 | 권·화·전체 권수 자동 수정 | [097](README.screens.md#s097) | 없음 | 지원 | 권·화·소수·완결 표시와 시리즈 묶음, 동일 단위 최대 양의 정수일 때 전체 권수, 모호할 때 보류 |
| <a id="tools-12"></a>[TOOLS-12](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L274) | P0 | 검사·미리보기·적용과 편집기 동기화 | [096](README.screens.md#s096) [097](README.screens.md#s097) [079](README.screens.md#s079) | 없음 | 지원 | 일회용 계획과 입력 무효화, 저장과 공유 DB 결과 구분, 편집기 미저장 입력과 병합 |
| <a id="tools-13"></a>[TOOLS-13](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L275) | P0 | 중단된 태그 작업 복구 | [096](README.screens.md#s096) [097](README.screens.md#s097) | 없음 | 지원 | 백업 기본 켜짐, 여유 공간, 개별 중단 확인과 원본·추가 바이트 검증, 기록 폴더. 복구는 작업을 시작한 앱에서 실행 |
| <a id="tools-14"></a>[TOOLS-14](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L276) | P1 | EPUB 최적화 분석과 대상 | [098](README.screens.md#s098) [099](README.screens.md#s099) | 없음 | 지원 | 4권까지 카드, 5권부터 검색·정렬·비교 및 가상 목록, 선택·체크와 전체 백업 분리, 취소·재검사 |
| <a id="tools-15"></a>[TOOLS-15](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L277) | P1 | 품질·해상도·빠른 설정 | [098](README.screens.md#s098) | 없음 | 지원 | 기본 82·2048, 40~100과 0 또는 256~8192 px, 표지·고정 레이아웃, 빠른 설정과 공통 설정 복사 |
| <a id="tools-16"></a>[TOOLS-16](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L278) | P1 | 자료별 조정과 추정값 | [098](README.screens.md#s098) | 없음 | 지원 | 종류·처리·경로 필터와 40개씩 표시, 개별 이미지·폰트 변환 및 품질·해상도와 예상 용량 |
| <a id="tools-17"></a>[TOOLS-17](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L279) | P0 | 미사용 자료 삭제와 참조 보호 | [098](README.screens.md#s098) [099](README.screens.md#s099) | 없음 | 지원 | 전체 패키지·본문·CSS·SVG·목차·미디어 참조 보호, 미사용 음원·폰트·이미지 선택, 불확실하면 보류 |
| <a id="tools-18"></a>[TOOLS-18](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L280) | P0 | 최적화 결과와 교체 조건 | [098](README.screens.md#s098) [099](README.screens.md#s099) | 없음 | 지원 | SHA-256·ZIP CRC·참조와 누락 목록 대조, 축소 시에만 번호 백업과 원본 교체, 공유 DB 및 재분석·로그 |

## <a id="txt"></a>TXT · 텍본 정리기

[cleaner](../../src/cleaner.rs) · [cleaner/analyze](../../src/cleaner/analyze.rs) · [cleaner/quotes](../../src/cleaner/quotes.rs) · [cleaner/disk](../../src/cleaner/disk.rs) · [cleaner/prefs](../../src/cleaner/prefs.rs) · [cleaner/search](../../src/cleaner/search.rs) · [cleaner/search/worker](../../src/cleaner/search/worker.rs) · [manuscript](../../src/manuscript.rs) · [manuscript/layout](../../src/manuscript/layout.rs) · [manuscript/document](../../src/manuscript/document.rs) · [manuscript/ime](../../src/manuscript/ime.rs) · [work/tools/cleaner](../../src/work/tools/cleaner.rs) · [work/tools/cleaner/actions](../../src/work/tools/cleaner/actions.rs) · [work/tools/cleaner/review](../../src/work/tools/cleaner/review.rs) · [work/tools/cleaner/search](../../src/work/tools/cleaner/search.rs) · [work/tools/cleaner/symbols](../../src/work/tools/cleaner/symbols.rs) · [shared/metadata/text](../../src/shared/metadata/text.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="txt-01"></a>[TXT-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L281) | P1 | 단일 TXT와 최근 작업 | [090](README.screens.md#s090) [091](README.screens.md#s091) | 없음 | 지원 | 단일 TXT 열기·드롭·최근 20개·기록만 제거·미저장 전환 확인 |
| <a id="txt-02"></a>[TXT-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L282) | P0 | 인코딩·크기와 열기 경합 | [091](README.screens.md#s091) | 없음 | 지원 | 6가지 인코딩·128 MiB·LF 정규화·작업 직렬화·취소 |
| <a id="txt-03"></a>[TXT-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L283) | P0 | 정리 규칙과 보호해야 할 줄 | [091](README.screens.md#s091) | 없음 | 지원 | 공백·문장 경계와 표·코드·회차 보호. 기존 정리·따옴표 사례와 대조 |
| <a id="txt-04"></a>[TXT-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L284) | P1 | 빈 줄·들여쓰기·낱말 연결 세부 옵션 | [091](README.screens.md#s091) | 없음 | 지원 | 개행 사이 띄기·붙이기, 빈 줄 삭제, 문단 들여쓰기·따옴표 제외 |
| <a id="txt-05"></a>[TXT-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L285) | P1 | 설정 묶음과 재분석 확인 | [091](README.screens.md#s091) | 없음 | 지원 | 설정 묶음 최대 20개·기본값·재분석 확인. 이전 설정을 읽고 Rust 프로필에 보관 |
| <a id="txt-06"></a>[TXT-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L286) | P0 | 대용량 편집과 한글 입력 | [091](README.screens.md#s091) [092](README.screens.md#s092) | 없음 | 지원 | Rope 기반 가상 편집·읽기 전용 원본·한글 조합·실행 취소와 다시 실행 |
| <a id="txt-07"></a>[TXT-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L287) | P1 | 변경 전후 목록과 동기 스크롤 | [091](README.screens.md#s091) [092](README.screens.md#s092) | 없음 | 지원 | 변경별 원문·결과 위치, 유형과 순환 이동, 최대 1만 건 및 생략 수, 양방향 스크롤 |
| <a id="txt-08"></a>[TXT-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L288) | P1 | 따옴표 검토와 수동 편집 후 재검사 | [091](README.screens.md#s091) | 없음 | 지원 | 최대 1천 건 의심 위치와 전체 건수. 편집 후 350ms 재검사·오래된 응답 폐기 |
| <a id="txt-09"></a>[TXT-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L289) | P1 | 선택 도구와 문자 삽입 | [091](README.screens.md#s091) | 없음 | 지원 | 선택 플로팅 도구·겹따옴표 추적·괄호·기존 문자와 이모지 검색 |
| <a id="txt-10"></a>[TXT-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L290) | P1 | 원본·결과 독립 찾기 | [091](README.screens.md#s091) [092](README.screens.md#s092) | 없음 | 지원 | 독립 검색·대소문자·단어·정규식·검색 프로세스 취소와 시간 제한 |
| <a id="txt-11"></a>[TXT-11](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L291) | P0 | 바꾸기·모두 바꾸기 | [092](README.screens.md#s092) | 없음 | 지원 | 한 건 및 전체 치환·대소문자 보존·캡처·빈 일치·독립 실행 취소 |
| <a id="txt-12"></a>[TXT-12](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L292) | P0 | 텍본 저장·충돌·복구 | [091](README.screens.md#s091) [092](README.screens.md#s092) [130](README.screens.md#s130) | 없음 | 지원 | UTF-8 BOM·원본 해시 재검증·백업 회전·공유 DB와 내용별 메타데이터 재연결·실패 시 복구 |

## <a id="write"></a>WRITE · EPUB 제작

[writer](../../src/writer.rs) · [writer/model](../../src/writer/model.rs) · [writer/package](../../src/writer/package.rs) · [writer/recovery](../../src/writer/recovery.rs) · [writer/structure](../../src/writer/structure.rs) · [writer/flow](../../src/writer/flow.rs) · [writer/history](../../src/writer/history.rs) · [manuscript/paper](../../src/manuscript/paper.rs) · [work/tools/writer](../../src/work/tools/writer.rs) · [work/tools/writer/session](../../src/work/tools/writer/session.rs) · [work/tools/writer/layout](../../src/work/tools/writer/layout.rs) · [work/tools/writer/assets](../../src/work/tools/writer/assets.rs) · [work/tools/writer/format](../../src/work/tools/writer/format.rs) · [writer/plain](../../src/writer/plain.rs) · [writer/incoming](../../src/writer/incoming.rs) · [writer/incoming/manifest](../../src/writer/incoming/manifest.rs) · [writer/incoming/markup](../../src/writer/incoming/markup.rs) · [work/tools/writer/plain](../../src/work/tools/writer/plain.rs) · [writer/blank](../../src/writer/blank.rs) · [writer/search](../../src/writer/search.rs) · [writer/search/replacement](../../src/writer/search/replacement.rs) · [work/tools/writer/find](../../src/work/tools/writer/find.rs) · [work/tools/writer/changes](../../src/work/tools/writer/changes.rs) · [writer/blocks](../../src/writer/blocks.rs) · [writer/selection](../../src/writer/selection.rs) · [manuscript/typeset](../../src/manuscript/typeset.rs) · [work/tools/writer/typography](../../src/work/tools/writer/typography.rs) · [writer/table](../../src/writer/table.rs) · [writer/table/edit](../../src/writer/table/edit.rs) · [work/tools/writer/table](../../src/work/tools/writer/table.rs) · [manuscript/layout/band](../../src/manuscript/layout/band.rs) · [writer/elements](../../src/writer/elements.rs) · [writer/elements/inline](../../src/writer/elements/inline.rs) · [work/tools/writer/elements](../../src/work/tools/writer/elements.rs) · [manuscript/reorder](../../src/manuscript/reorder.rs) · [writer/presets](../../src/writer/presets.rs) · [writer/presets/paragraph](../../src/writer/presets/paragraph.rs) · [writer/presets/template](../../src/writer/presets/template.rs) · [work/tools/writer/presets](../../src/work/tools/writer/presets.rs) · [work/tools/writer/inspector](../../src/work/tools/writer/inspector.rs) · [work/tools/writer/inspector/panel](../../src/work/tools/writer/inspector/panel.rs) · [writer/illustration](../../src/writer/illustration.rs) · [work/tools/writer/illustration](../../src/work/tools/writer/illustration.rs) · [manuscript/picture](../../src/manuscript/picture.rs) · [writer/soundtrack](../../src/writer/soundtrack.rs) · [work/tools/writer/media](../../src/work/tools/writer/media.rs) · [audio/cues](../../src/audio/cues.rs) · [writer/tts](../../src/writer/tts.rs) · [writer/tts/render](../../src/writer/tts/render.rs) · [work/tools/writer/tts](../../src/work/tools/writer/tts.rs) · [narration](../../src/narration.rs) · [reader/speech_windows](../../src/reader/speech_windows.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="write-01"></a>[WRITE-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L293) | P1 | 책 만들기와 진입 | [090](README.screens.md#s090) [100](README.screens.md#s100) | 없음 | 지원 | 빈 책·에세이·가이드북과 선택 언어, 프로젝트·발행 EPUB·TXT 열기, 최근 작업 |
| <a id="write-02"></a>[WRITE-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L294) | P0 | 작업 이어하기 관리 | [100](README.screens.md#s100) [101](README.screens.md#s101) | 없음 | 지원 | 최근 복구 20개·별도 프로젝트, 이어 쓰기·복제·삭제. 기존 앱의 복구는 읽기 전용, 목록 숨기기 |
| <a id="write-03"></a>[WRITE-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L295) | P0 | 기존 EPUB을 새 편집 프로젝트로 | [100](README.screens.md#s100) [101](README.screens.md#s101) [105](README.screens.md#s105) | 없음 | 지원 | EPUB 2/3 spine과 NCX·nav·목차명, 장·본문 앵커·이미지 너비·표지·자료를 새 원고로 가져오며 제외 항목 표시 |
| <a id="write-04"></a>[WRITE-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L296) | P0 | 프로젝트 저장·복구·내보내기 | [100](README.screens.md#s100) [101](README.screens.md#s101) [108](README.screens.md#s108) | 없음 | 부분 | 프로젝트 저장·다른 이름, 경로와 SHA-256 충돌 확인, 증분 자동 복구, 종료 확인. EPUB 발행 대기 |
| <a id="write-05"></a>[WRITE-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L297) | P1 | 작업 공간과 맥락 유지 | [101](README.screens.md#s101) [102](README.screens.md#s102) [104](README.screens.md#s104) [105](README.screens.md#s105) [106](README.screens.md#s106) [107](README.screens.md#s107) | 없음 | 부분 | 구성·요소·자료·장 속성, 검색·접기·집중, 장마다 선택 복원. 미리보기·책 정보 대기 |
| <a id="write-06"></a>[WRITE-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L298) | P1 | 장 구성과 드래그 | [101](README.screens.md#s101) | 없음 | 지원 | 장 제목 검색·추가·복제·삭제·드래그·위아래 이동, 목차 포함과 표시명 |
| <a id="write-07"></a>[WRITE-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L299) | P0 | 커서 분할과 범위 병합 | [101](README.screens.md#s101) [107](README.screens.md#s107) | 없음 | 지원 | 커서 분할·연속 범위 병합, 목록 번호·목차·본문 내부 링크·CSS 보존. 표 안 분할 보호 |
| <a id="write-08"></a>[WRITE-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L300) | P0 | 실행 취소의 범위 | [101](README.screens.md#s101) [102](README.screens.md#s102) [103](README.screens.md#s103) | 없음 | 지원 | 장별 본문과 책 일괄 편집의 적용 순서, 구성 및 공통·장 CSS 별도 이력과 충돌 보호 |
| <a id="write-09"></a>[WRITE-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L301) | P0 | TXT 원고 삽입과 자동 분할 | [100](README.screens.md#s100) [101](README.screens.md#s101) | 없음 | 지원 | 파일 선택·드롭, 자동·5종 수동 인코딩·미리보기, 새 장·커서 삽입과 단일 구성 이력. 50 MiB·5천만 자·100만 문단 제한 |
| <a id="write-10"></a>[WRITE-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L302) | P0 | 범위 서식과 본문 엔진 | [101](README.screens.md#s101) | 없음 | 지원 | 선택·이후 입력 서식, 제목 1~6, 굵기와 위치·색·강조·서식 초기화. 원고 사이 복사와 외부 HTML 선별 변환 |
| <a id="write-11"></a>[WRITE-11](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L303) | P1 | 문단·목록과 Tab | [101](README.screens.md#s101) [104](README.screens.md#s104) | 없음 | 지원 | 문단·목록·인용·코드, 첫 줄과 Tab·Shift+Tab, 셀 이동·행 추가, 사용자 문단 형식 및 목록 구조 보호 |
| <a id="write-12"></a>[WRITE-12](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L304) | P1 | 문자·따옴표와 조합 입력 | [101](README.screens.md#s101) | 없음 | 지원 | 특수문자·이모지 검색, 선택 감싸기·짝 건너뛰기·따옴표 단축키·한글 조합과 원문 복귀 |
| <a id="write-13"></a>[WRITE-13](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L305) | P1 | 빈 줄 삭제의 범위와 보호 | [101](README.screens.md#s101) [103](README.screens.md#s103) | 없음 | 지원 | 현재 장·책 전체 빈 줄 수와 영향받을 장 확인, 구조·링크 대상·낭독 구간 보호와 한 번에 취소 |
| <a id="write-14"></a>[WRITE-14](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L306) | P0 | 장 및 책 전체 찾기·바꾸기 | [101](README.screens.md#s101) [103](README.screens.md#s103) | 없음 | 지원 | 선택 검색, 현재 장·책 전체, 대소문자·정규식, 결과 순환, 캡처 서식과 링크 보존, 현재·전부 치환과 취소 |
| <a id="write-15"></a>[WRITE-15](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L307) | P1 | 선택 도구와 색상·스타일 | [101](README.screens.md#s101) [104](README.screens.md#s104) | 없음 | 지원 | 선택 도구, 문단·글자 스타일 10개, 글자색·배경색과 별도 강조 6개, HEX와 사용자 색 10칸, 기본 복귀. OS 색 선택은 제외 |
| <a id="write-16"></a>[WRITE-16](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L308) | P1 | 본문 템플릿·문단 형식 관리 | [101](README.screens.md#s101) [104](README.screens.md#s104) | 없음 | 지원 | 기본 10종·3개 언어, 선택·장 가져오기, 문단 형식과 템플릿의 생성·복제·검색·보관·삭제·재사용. 포함 자료와 이력 분리 |
| <a id="write-17"></a>[WRITE-17](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L309) | P1 | 본문 요소 이동 | [101](README.screens.md#s101) [105](README.screens.md#s105) | 없음 | 지원 | 손잡이 드래그·위아래·전후 문단·삭제, 자동 스크롤, 자기 내부 및 원고 변경 보호와 취소 |
| <a id="write-18"></a>[WRITE-18](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L310) | P1 | 표 삽입과 셀 편집 | [101](README.screens.md#s101) [107](README.screens.md#s107) | 없음 | 지원 | 수치와 8×8 격자, 셀 범위, 행열·머리글·병합·분할·배경·정렬·여백·열 너비와 이력. 각 행에는 시작 셀 하나 이상 유지 |
| <a id="write-19"></a>[WRITE-19](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L311) | P1 | 링크·각주·구분선·단 | [101](README.screens.md#s101) [107](README.screens.md#s107) | 없음 | 지원 | 외부·장·제목 링크 및 장 이동, 각주 번호·편집과 복귀, 구분선 디자인, 2·3단과 좁은 폭 순차 배치 |
| <a id="write-20"></a>[WRITE-20](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L312) | P0 | XHTML 확인과 두 CSS 편집기 | [101](README.screens.md#s101) [102](README.screens.md#s102) [104](README.screens.md#s104) | 없음 | 부분 | 공통 CSS·현재 장 CSS 편집 및 취소. XHTML 표시 대기 |
| <a id="write-21"></a>[WRITE-21](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L313) | P1 | 책 정보·기본 서식·표지 | [101](README.screens.md#s101) [104](README.screens.md#s104) [106](README.screens.md#s106) | 없음 | 지원 | 책 정보 8개·제목 누락 안내, 세 가지 서식·등록 글꼴·색상, 디자인·이미지·표지 없음. 날짜는 텍스트 입력 |
| <a id="write-22"></a>[WRITE-22](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L314) | P0 | 자료 등록과 본문으로 드롭 | [101](README.screens.md#s101) [105](README.screens.md#s105) [106](README.screens.md#s106) | 없음 | 지원 | 자료 등록·본문 드롭·재사용·미지원 제외 보고·참조 보호. 이력만 참조하는 자료는 다시 연 뒤 삭제 |
| <a id="write-23"></a>[WRITE-23](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L315) | P1 | 이미지 속성과 픽셀 편집 | [101](README.screens.md#s101) [105](README.screens.md#s105) | 없음 | 지원 | 그림 설명 직접 입력·대체 텍스트·장식, %와 px·조절점, 글 배치·정렬, 자르기·가림·회전·필터로 선택한 곳만 새 PNG 등록 |
| <a id="write-24"></a>[WRITE-24](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L316) | P1 | 오디오 삽입과 텍스트 연결 | [101](README.screens.md#s101) [105](README.screens.md#s105) [107](README.screens.md#s107) | 없음 | 부분 | 오디오 삽입·설정·미리듣기, 다중 문단 연결·해제·이동과 그룹 이력. 독서 화면 표시 범위와 연동 대기 |
| <a id="write-25"></a>[WRITE-25](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L317) | P1 | 미디어 삽입과 출력 차이 | [101](README.screens.md#s101) [105](README.screens.md#s105) [107](README.screens.md#s107) | 없음 | 부분 | YouTube·Vimeo 블록·링크 붙여넣기와 수정, 시작 시각 보존. 원본 영상은 외부 브라우저로 열며 EPUB 링크 출력 대기 |
| <a id="write-26"></a>[WRITE-26](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L318) | P1 | 저자용 TTS 교정과 발음 사전 | [101](README.screens.md#s101) [107](README.screens.md#s107) [114](README.screens.md#s114) | 없음 | 부분 | 한 문단의 교정 구간을 자동·원문·바꿔 읽기·생략으로 지정한다. 기존 구간 확장, 대소문자와 긴 항목 우선, 사전 500건, 구간·장별 원문 대조와 시스템 음성을 지원한다. EPUB 출력과 뷰어 연결 확인은 남았다. |
| <a id="write-27"></a>[WRITE-27](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L319) | P1 | 휠 장 이동·확대·기기 미리보기 | [101](README.screens.md#s101) [102](README.screens.md#s102) [107](README.screens.md#s107) | 없음 | 없음 | — |
| <a id="write-28"></a>[WRITE-28](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L320) | P0 | 제작 전용 명령과 키보드 | [101](README.screens.md#s101) [102](README.screens.md#s102) [103](README.screens.md#s103) [107](README.screens.md#s107) [142](README.screens.md#s142) | 없음 | 부분 | 저장·열기·서식·이력 단축키, Alt+0 안내, 장 이동·집중 모드. 전체 전용 명령 검증 대기 |
| <a id="write-29"></a>[WRITE-29](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L321) | P1 | 현재 원고를 별도 뷰어로 열기 | [101](README.screens.md#s101) [102](README.screens.md#s102) [107](README.screens.md#s107) [109](README.screens.md#s109) | 없음 | 없음 | — |
| <a id="write-30"></a>[WRITE-30](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L322) | P0 | 검사와 EPUB 3 출력 | [107](README.screens.md#s107) [108](README.screens.md#s108) | 없음 | 없음 | — |

## <a id="read"></a>READ · 문서 뷰어

[reader/input](../../src/reader/input.rs) · [reader/view](../../src/reader/view.rs) · [reader/panels](../../src/reader/panels.rs) · [reader/lookup](../../src/reader/lookup.rs) · [reader/annotations](../../src/reader/annotations.rs) · [reader/epub](../../src/reader/epub) · [reader/storage](../../src/reader/storage.rs) · [shared/progress](../../src/shared/progress.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="read-01"></a>[READ-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L328) | P0 | 독립 뷰어와 세션 전환 | [109](README.screens.md#s109) [110](README.screens.md#s110) [111](README.screens.md#s111) [112](README.screens.md#s112) [113](README.screens.md#s113) [122](README.screens.md#s122) [133](README.screens.md#s133) | 지원 | 지원 | 독립 뷰어 창과 책 교체 |
| <a id="read-02"></a>[READ-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L329) | P0 | 형식 설정과 책별 위치 복원 | [109](README.screens.md#s109) [110](README.screens.md#s110) [111](README.screens.md#s111) [112](README.screens.md#s112) [113](README.screens.md#s113) [116](README.screens.md#s116) | 부분 | 부분 | 두 앱의 읽던 위치·시간·완독 공유. 다른 조판의 EPUB은 위치 근사 |
| <a id="read-03"></a>[READ-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L330) | P0 | 페이지와 이전·다음 파일 이동 | [109](README.screens.md#s109) [110](README.screens.md#s110) [111](README.screens.md#s111) [112](README.screens.md#s112) [120](README.screens.md#s120) [122](README.screens.md#s122) | 지원 | 지원 | 쪽과 인접 파일 이동 |
| <a id="read-04"></a>[READ-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L331) | P0 | 툴바·전체 화면·닫기 우선순위 | [109](README.screens.md#s109) [110](README.screens.md#s110) [111](README.screens.md#s111) [112](README.screens.md#s112) [115](README.screens.md#s115) [122](README.screens.md#s122) | 지원 | 지원 | 툴바와 전체 화면 |
| <a id="read-05"></a>[READ-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L332) | P0 | 자동 보기와 수동 선택 | [109](README.screens.md#s109) [110](README.screens.md#s110) [111](README.screens.md#s111) [112](README.screens.md#s112) [115](README.screens.md#s115) [119](README.screens.md#s119) | 부분 | 부분 | 수동 모드 위주 |
| <a id="read-06"></a>[READ-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L333) | P1 | 스크롤 전용 조작 | [109](README.screens.md#s109) [110](README.screens.md#s110) [111](README.screens.md#s111) [112](README.screens.md#s112) [115](README.screens.md#s115) [119](README.screens.md#s119) | 지원 | 지원 | 자동 스크롤과 설정 |
| <a id="read-07"></a>[READ-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L334) | P1 | 바깥 배경과 넘김 효과 | [109](README.screens.md#s109) [110](README.screens.md#s110) [111](README.screens.md#s111) [112](README.screens.md#s112) [115](README.screens.md#s115) [119](README.screens.md#s119) | 부분 | 부분 | 배경·페이지 효과, 형식별 예외 차이 |
| <a id="read-08"></a>[READ-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L335) | P1 | 목차·하이라이트·검색 패널 | [109](README.screens.md#s109) [110](README.screens.md#s110) [112](README.screens.md#s112) [117](README.screens.md#s117) [122](README.screens.md#s122) | 지원 | 지원 | 목차·강조·찾기 |
| <a id="read-09"></a>[READ-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L336) | P1 | 책 전체 검색 | [109](README.screens.md#s109) [110](README.screens.md#s110) [112](README.screens.md#s112) [117](README.screens.md#s117) | 부분 | 부분 | 열린 문서 검색, 일부 형식 제한 |
| <a id="read-10"></a>[READ-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L337) | P0 | 책갈피 메뉴와 본문 위치 | [109](README.screens.md#s109) [110](README.screens.md#s110) [111](README.screens.md#s111) [112](README.screens.md#s112) [116](README.screens.md#s116) | 지원 | 지원 | 책갈피와 위치 이동 |
| <a id="read-11"></a>[READ-11](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L338) | P0 | 선택 도구와 강조 표시 | [109](README.screens.md#s109) [110](README.screens.md#s110) [112](README.screens.md#s112) [116](README.screens.md#s116) [118](README.screens.md#s118) | 지원 | 지원 | 선택 도구 10색·밑줄·취소선, 최근 300개와 원문 위치, 목록 삭제 동기화 |
| <a id="read-12"></a>[READ-12](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L339) | P1 | 선택 문장의 검색·사전·번역 | [109](README.screens.md#s109) [110](README.screens.md#s110) [112](README.screens.md#s112) [118](README.screens.md#s118) | 없음 | 부분 | 책 안 검색, 웹 검색·사전 3종·번역 2종은 선택 문장 확인 후 브라우저로 연결 |
| <a id="read-13"></a>[READ-13](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L340) | P1 | 용지 판형과 확대 범위 | [109](README.screens.md#s109) [110](README.screens.md#s110) [115](README.screens.md#s115) | 부분 | 부분 | 판형과 확대 수준 차이 |
| <a id="read-14"></a>[READ-14](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L341) | P1 | 서체·테마와 문단 배치 | [109](README.screens.md#s109) [110](README.screens.md#s110) [115](README.screens.md#s115) | 부분 | 부분 | 글꼴과 문단 설정 일부 |
| <a id="read-15"></a>[READ-15](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L342) | P0 | EPUB 원본 스타일·읽기 최적화 | [109](README.screens.md#s109) [115](README.screens.md#s115) [117](README.screens.md#s117) | 부분 | 부분 | 원본·최적화, CSS 일부 미지원 |
| <a id="read-16"></a>[READ-16](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L343) | P1 | EPUB 본문 내 상호작용 | [109](README.screens.md#s109) [114](README.screens.md#s114) [118](README.screens.md#s118) | 없음 | 없음 | — |
| <a id="read-17"></a>[READ-17](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L344) | P1 | TXT 읽기와 오프셋 | [110](README.screens.md#s110) [115](README.screens.md#s115) [117](README.screens.md#s117) | 지원 | 지원 | 텍스트 인코딩과 위치 |
| <a id="read-18"></a>[READ-18](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L345) | P2 | 도움말과 문맥 안내 | [109](README.screens.md#s109) [110](README.screens.md#s110) [111](README.screens.md#s111) [112](README.screens.md#s112) [122](README.screens.md#s122) | 부분 | 부분 | 기본 단축키 중심 |

## <a id="comic"></a>COMIC · 만화·PDF

[reader/comic](../../src/reader/comic.rs) · [reader/pdf](../../src/reader/pdf.rs) · [reader/scroll](../../src/reader/scroll.rs) · [reader/rar](../../src/reader/rar.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="comic-01"></a>[COMIC-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L346) | P0 | 만화 페이지 요청과 취소 | [111](README.screens.md#s111) [119](README.screens.md#s119) [120](README.screens.md#s120) | 부분 | 부분 | ZIP·CBZ·7z·CB7 및 일반 RAR·CBR 읽기와 캐시. 분할 RAR과 일부 솔리드 파일 취소 제한 |
| <a id="comic-02"></a>[COMIC-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L347) | P0 | 공유 캐시와 렌더러 대체 경로 | [111](README.screens.md#s111) [119](README.screens.md#s119) [120](README.screens.md#s120) | 부분 | 부분 | 페이지 캐시, 별도 디코더 대체 경로 없음 |
| <a id="comic-03"></a>[COMIC-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L348) | P0 | 연속 스크롤과 복원 | [111](README.screens.md#s111) [119](README.screens.md#s119) [120](README.screens.md#s120) | 지원 | 지원 | 연속 스크롤과 복원 |
| <a id="comic-04"></a>[COMIC-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L349) | P0 | 긴 PNG 분할 렌더링 | [111](README.screens.md#s111) [119](README.screens.md#s119) | 없음 | 없음 | — |
| <a id="comic-05"></a>[COMIC-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L350) | P1 | 웹툰 판별과 공통 폭 | [111](README.screens.md#s111) [119](README.screens.md#s119) | 없음 | 없음 | — |
| <a id="comic-06"></a>[COMIC-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L351) | P0 | 단독장·읽기 방향과 키 | [111](README.screens.md#s111) [119](README.screens.md#s119) [120](README.screens.md#s120) | 지원 | 지원 | 표지 단독·읽기 방향 |
| <a id="comic-07"></a>[COMIC-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L352) | P1 | 슬라이드 탐색 바 | [109](README.screens.md#s109) [110](README.screens.md#s110) [111](README.screens.md#s111) [112](README.screens.md#s112) [120](README.screens.md#s120) | 지원 | 지원 | 미리보기 탐색 |
| <a id="comic-08"></a>[COMIC-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L353) | P1 | 확대·드래그 이동·스와이프 | [111](README.screens.md#s111) [112](README.screens.md#s112) [119](README.screens.md#s119) | 부분 | 부분 | 수동 확대와 이동 |
| <a id="comic-09"></a>[COMIC-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L354) | P0 | PDF 데이터와 텍스트 레이어 | [112](README.screens.md#s112) [115](README.screens.md#s115) [117](README.screens.md#s117) | 지원 | 지원 | PDF 렌더링과 텍스트 |
| <a id="comic-10"></a>[COMIC-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L355) | P1 | PDF 회전과 두 장 배치 | [112](README.screens.md#s112) [120](README.screens.md#s120) | 부분 | 부분 | 두 장 배치, 회전 없음 |

## <a id="sound"></a>SOUND · 오디오북·낭독

[audio](../../src/audio.rs) · [reader/speech](../../src/reader/speech.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="sound-01"></a>[SOUND-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L356) | P0 | 파일별 재생목록과 복귀 | [113](README.screens.md#s113) [121](README.screens.md#s121) | 부분 | 부분 | 재생 순서와 위치 기억 |
| <a id="sound-02"></a>[SOUND-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L357) | P1 | 앞·뒤 건너뛰기 간격 | [113](README.screens.md#s113) [121](README.screens.md#s121) | 부분 | 부분 | 15초 고정 |
| <a id="sound-03"></a>[SOUND-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L358) | P1 | 취침 타이머와 연속 재생 | [113](README.screens.md#s113) [121](README.screens.md#s121) | 없음 | 없음 | — |
| <a id="sound-04"></a>[SOUND-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L359) | P0 | 재생 키와 조절기 | [113](README.screens.md#s113) [121](README.screens.md#s121) [122](README.screens.md#s122) | 부분 | 부분 | 미니 조절기 |
| <a id="sound-05"></a>[SOUND-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L360) | P1 | 시간 북마크 | [113](README.screens.md#s113) [116](README.screens.md#s116) [121](README.screens.md#s121) | 부분 | 부분 | 공유 DB의 재생 위치를 읽고 저장, 오디오 책갈피는 로컬 |
| <a id="sound-06"></a>[SOUND-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L361) | P1 | 파일 정보와 재생 중 표지 변경 | [113](README.screens.md#s113) [121](README.screens.md#s121) [079](README.screens.md#s079) | 부분 | 부분 | 일부 파일 정보만 |
| <a id="sound-07"></a>[SOUND-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L362) | P1 | 주 창 미니 플레이어 | [113](README.screens.md#s113) [001](README.screens.md#s001) [002](README.screens.md#s002) | 부분 | 부분 | 메인 창 재생기, 별도 창 없음 |
| <a id="sound-08"></a>[SOUND-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L363) | P1 | 낭독 툴바와 본문 고정 | [109](README.screens.md#s109) [110](README.screens.md#s110) [114](README.screens.md#s114) [118](README.screens.md#s118) | 부분 | 부분 | 현재 쪽 낭독 |
| <a id="sound-09"></a>[SOUND-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L364) | P1 | 엔진·목소리·속도·미리 듣기 | [114](README.screens.md#s114) [136](README.screens.md#s136) [137](README.screens.md#s137) | 부분 | 부분 | macOS 음성 및 속도 변경 |
| <a id="sound-10"></a>[SOUND-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L365) | P0 | 다음 읽기·연속 낭독과 취소 | [109](README.screens.md#s109) [110](README.screens.md#s110) [114](README.screens.md#s114) [118](README.screens.md#s118) | 부분 | 부분 | 중지·일시정지, 다음 쪽 자동 이동 없음 |
| <a id="sound-11"></a>[SOUND-11](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L366) | P1 | 선택 낭독과 원고 교정 반영 | [109](README.screens.md#s109) [110](README.screens.md#s110) [114](README.screens.md#s114) [118](README.screens.md#s118) | 부분 | 부분 | 선택 낭독, 교정 없음 |
| <a id="sound-12"></a>[SOUND-12](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L367) | P1 | Supertonic 역할별 스타일 | [114](README.screens.md#s114) [136](README.screens.md#s136) | 없음 | 없음 | — |
| <a id="sound-13"></a>[SOUND-13](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L368) | P1 | 사용자 스타일과 비명 표현 처리 | [114](README.screens.md#s114) [136](README.screens.md#s136) | 없음 | 없음 | — |

## <a id="share"></a>SHARE · 공유와 기기 연결

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="share-01"></a>[SHARE-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L374) | P1 | 공유 서버와 직접 연결의 구분 | [123](README.screens.md#s123) [124](README.screens.md#s124) [128](README.screens.md#s128) | 없음 | 없음 | — |
| <a id="share-02"></a>[SHARE-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L375) | P0 | 주소·포트·HTTPS 잠금 | [123](README.screens.md#s123) | 없음 | 없음 | — |
| <a id="share-03"></a>[SHARE-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L376) | P0 | WebDAV 계정·비밀번호와 읽기 범위 | [123](README.screens.md#s123) | 없음 | 없음 | — |
| <a id="share-04"></a>[SHARE-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L377) | P1 | URL 복사와 상태 로그 | [123](README.screens.md#s123) | 없음 | 없음 | — |
| <a id="share-05"></a>[SHARE-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L378) | P0 | OPDS와 공유 읽기 목록 | [123](README.screens.md#s123) [124](README.screens.md#s124) | 없음 | 없음 | — |
| <a id="share-06"></a>[SHARE-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L379) | P1 | 기존 Web Library 사용자 화면 | [123](README.screens.md#s123) [124](README.screens.md#s124) | 없음 | 없음 | — |
| <a id="share-07"></a>[SHARE-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L380) | P1 | 공유 웹 뷰어 | [123](README.screens.md#s123) [109](README.screens.md#s109) [110](README.screens.md#s110) [111](README.screens.md#s111) [112](README.screens.md#s112) [113](README.screens.md#s113) | 없음 | 없음 | — |
| <a id="share-08"></a>[SHARE-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L381) | P1 | 원격 검색 조건 | [123](README.screens.md#s123) [124](README.screens.md#s124) | 없음 | 없음 | — |
| <a id="share-09"></a>[SHARE-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L382) | P0 | 네트워크와 QR 등록 | [124](README.screens.md#s124) [126](README.screens.md#s126) | 없음 | 없음 | — |
| <a id="share-10"></a>[SHARE-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L383) | P0 | IP와 포트로 등록할 때 승인 주체 | [124](README.screens.md#s124) [126](README.screens.md#s126) | 없음 | 없음 | — |
| <a id="share-11"></a>[SHARE-11](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L384) | P0 | 등록 기기 해제 | [124](README.screens.md#s124) [127](README.screens.md#s127) [128](README.screens.md#s128) | 없음 | 없음 | — |
| <a id="share-12"></a>[SHARE-12](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L385) | P0 | 전송 진입과 기기 보관함 | [124](README.screens.md#s124) [125](README.screens.md#s125) | 없음 | 없음 | — |
| <a id="share-13"></a>[SHARE-13](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L386) | P0 | 재귀 검사와 포함 항목 | [125](README.screens.md#s125) [128](README.screens.md#s128) | 없음 | 없음 | — |
| <a id="share-14"></a>[SHARE-14](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L387) | P0 | 수락·수신 확인·부분 실패와 취소 | [124](README.screens.md#s124) [125](README.screens.md#s125) [128](README.screens.md#s128) | 없음 | 없음 | — |
| <a id="share-15"></a>[SHARE-15](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L388) | P1 | 모바일 직접 탐색과 미리보기 | [124](README.screens.md#s124) [125](README.screens.md#s125) | 없음 | 없음 | — |
| <a id="share-16"></a>[SHARE-16](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L389) | P0 | OPDS 책 연결·평점·독서 기록 동기화 | [123](README.screens.md#s123) [124](README.screens.md#s124) [109](README.screens.md#s109) [113](README.screens.md#s113) | 없음 | 없음 | — |

## <a id="pref"></a>PREF · 환경설정

[settings](../../src/settings.rs) · [popup](../../src/popup.rs) · [registry](../../src/registry.rs) · [registry/panel](../../src/registry/panel.rs) · [shared/scan/registry](../../src/shared/scan/registry.rs) · [duplicates/cache](../../src/duplicates/cache.rs) · [work/history](../../src/work/history.rs) · [work/renamer/options](../../src/work/renamer/options.rs) · [work/metadata/discovery/settings](../../src/work/metadata/discovery/settings.rs) · [providers/policy](../../src/providers/policy.rs) · [providers/settings](../../src/providers/settings.rs) · [providers/guides](../../src/providers/guides.rs) · [shared/providers](../../src/shared/providers.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="pref-01"></a>[PREF-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L390) | P1 | 설정 진입과 두 단계 탐색 | [129](README.screens.md#s129) [130](README.screens.md#s130) [131](README.screens.md#s131) [132](README.screens.md#s132) [133](README.screens.md#s133) [134](README.screens.md#s134) [135](README.screens.md#s135) [136](README.screens.md#s136) [137](README.screens.md#s137) [138](README.screens.md#s138) [139](README.screens.md#s139) | 부분 | 부분 | 빠른 화면 설정 메뉴 |
| <a id="pref-02"></a>[PREF-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L391) | P0 | 초안과 저장 중 변경 | [129](README.screens.md#s129) [130](README.screens.md#s130) [131](README.screens.md#s131) [132](README.screens.md#s132) [133](README.screens.md#s133) [134](README.screens.md#s134) [135](README.screens.md#s135) [136](README.screens.md#s136) [137](README.screens.md#s137) [138](README.screens.md#s138) | 없음 | 없음 | — |
| <a id="pref-03"></a>[PREF-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L392) | P0 | 설정 변경의 실제 영향 | [129](README.screens.md#s129) [130](README.screens.md#s130) [131](README.screens.md#s131) | 부분 | 부분 | 목록·동작 등 일부 적용 |
| <a id="pref-04"></a>[PREF-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L393) | P1 | 언어·설치 글꼴·표시 비율 | [129](README.screens.md#s129) | 없음 | 없음 | — |
| <a id="pref-05"></a>[PREF-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L394) | P1 | 알림음 목록과 미리 듣기 | [129](README.screens.md#s129) | 없음 | 없음 | — |
| <a id="pref-06"></a>[PREF-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L395) | P1 | 실제 저장 폴더 확인과 열기 | [129](README.screens.md#s129) | 없음 | 없음 | — |
| <a id="pref-07"></a>[PREF-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L396) | P0 | 변환·백업·평탄화·건너뛴 파일 전달 | [130](README.screens.md#s130) [057](README.screens.md#s057) [068](README.screens.md#s068) [079](README.screens.md#s079) | 없음 | 없음 | — |
| <a id="pref-08"></a>[PREF-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L397) | P0 | 이미지 품질과 재압축 범위 | [130](README.screens.md#s130) [068](README.screens.md#s068) | 없음 | 부분 | 내부 파일명 변경에서 JPEG 품질·자동/빠른 저장/최대 압축과 WebP, 백업·하위 경로 설정 |
| <a id="pref-09"></a>[PREF-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L398) | P1 | 동시 처리 수와 하드웨어 가속 | [130](README.screens.md#s130) | 없음 | 없음 | — |
| <a id="pref-10"></a>[PREF-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L399) | P1 | 간단·상세 작업 기록 | [130](README.screens.md#s130) [067](README.screens.md#s067) [078](README.screens.md#s078) [089](README.screens.md#s089) | 없음 | 부분 | 간단·상세 기록의 명시적 설정, 내부 파일명 변경의 실제 전후 측정, 용량·압축률·EXIF 상태, 로그 연결 보호. 다른 작업은 후속 연결 |
| <a id="pref-11"></a>[PREF-11](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L400) | P0 | 폴더 등록·중복 거부·해제 | [131](README.screens.md#s131) [132](README.screens.md#s132) | 부분 | 지원 | 폴더별 중복 검사와 등록·해제 초안, 기존 설정의 서재와 검사 대상 동시 반영 |
| <a id="pref-12"></a>[PREF-12](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L401) | P1 | 선택한 폴더의 이름과 그룹 | [131](README.screens.md#s131) [132](README.screens.md#s132) | 부분 | 지원 | 선택한 폴더 표시 이름·그룹, 미리보기와 취소, 적용 시 다른 창의 변경 검사 |
| <a id="pref-13"></a>[PREF-13](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L402) | P1 | 그룹과 폴더 순서 편집 | [131](README.screens.md#s131) [132](README.screens.md#s132) | 없음 | 지원 | 폴더와 그룹별 손잡이, 그룹 간 이동, Alt+방향키와 Shift 조합 |
| <a id="pref-14"></a>[PREF-14](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L403) | P0 | 인덱스 갱신과 중복 결과 캐시 | [131](README.screens.md#s131) [049](README.screens.md#s049) | 부분 | 지원 | 라이브러리별 색인 갱신과 별도 중복 결과 삭제·확인·취소·삭제 수. 전체 메뉴에서 실행 |
| <a id="pref-15"></a>[PREF-15](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L404) | P1 | 형식별 외부 뷰어 | [133](README.screens.md#s133) | 없음 | 없음 | — |
| <a id="pref-16"></a>[PREF-16](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L405) | P0 | 연결 후보와 현재 기본 앱 | [133](README.screens.md#s133) | 없음 | 없음 | — |
| <a id="pref-17"></a>[PREF-17](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L406) | P0 | 파일 연결 즉시 적용과 시스템 안내 | [133](README.screens.md#s133) | 없음 | 없음 | — |
| <a id="pref-18"></a>[PREF-18](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L407) | P1 | 파일 연결 확장자 전체 목록 | [133](README.screens.md#s133) | 없음 | 없음 | — |
| <a id="pref-19"></a>[PREF-19](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L408) | P1 | 책 유형별 우선 검색 소스 | [134](README.screens.md#s134) [135](README.screens.md#s135) | 없음 | 지원 | 만화·전자책·PDF·오디오 기본 검색원과 인증 상태, 기존 설정 반영 |
| <a id="pref-20"></a>[PREF-20](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L409) | P0 | 소스별 활성화와 자격 정보 | [134](README.screens.md#s134) [135](README.screens.md#s135) | 없음 | 지원 | 19개 제공처 활성화, API 키 붙여넣기·삭제, 지역과 언어·표지 화질 설정. 네이버 ID·Secret 별도 |
| <a id="pref-21"></a>[PREF-21](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L410) | P1 | 설정 안내와 등록 경로 | [134](README.screens.md#s134) [135](README.screens.md#s135) | 없음 | 지원 | 고정한 서비스별 안내·등록 주소와 도움말, 뒤로 가기 |
| <a id="pref-22"></a>[PREF-22](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L411) | P1 | 표지 제목 판독용 AI | [134](README.screens.md#s134) [135](README.screens.md#s135) [136](README.screens.md#s136) | 없음 | 지원 | Gemini·OpenAI 별도 키와 모델 설정, 기존 공통 키 구분, 음성 키 보존 |
| <a id="pref-23"></a>[PREF-23](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L412) | P1 | 태그 표준화 규칙 | [134](README.screens.md#s134) | 없음 | 지원 | 여러 원본을 한 태그로 바꾸는 줄 단위 규칙, 저장과 적용 |
| <a id="pref-24"></a>[PREF-24](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L413) | P0 | 검색과 공통으로 쓰는 제외 조건 | [134](README.screens.md#s134) [135](README.screens.md#s135) | 없음 | 지원 | 책 5종별 세 가지 제외 조건 저장과 검색창에서의 공통 사용 |
| <a id="pref-25"></a>[PREF-25](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L414) | P1 | 검색 캐시 비우기 | [134](README.screens.md#s134) | 없음 | 지원 | 확인 후 Rust 메모리 캐시만 비움. 기존 앱의 디스크 캐시는 보존 |
| <a id="pref-26"></a>[PREF-26](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L415) | P0 | 로컬 음성 모델 설치 | [136](README.screens.md#s136) [137](README.screens.md#s137) | 없음 | 없음 | — |
| <a id="pref-27"></a>[PREF-27](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L416) | P0 | 클라우드 음성 인증 | [136](README.screens.md#s136) | 없음 | 없음 | — |
| <a id="pref-28"></a>[PREF-28](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L417) | P0 | 오류 보고와 사용 통계 | [138](README.screens.md#s138) | 없음 | 없음 | — |
| <a id="pref-29"></a>[PREF-29](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L418) | P1 | 앱과 서드파티 고지 원문 | [139](README.screens.md#s139) | 없음 | 없음 | — |

## <a id="rel"></a>REL · 업데이트와 도움말

[popup](../../src/popup.rs)

| 항목 | 순위 | 기존 기능 | 화면 | 시작 | 현재 | 차이와 확인 범위 |
| --- | --- | --- | --- | --- | --- | --- |
| <a id="rel-01"></a>[REL-01](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L419) | P1 | 릴리즈 조회·오프라인·갱신 | [140](README.screens.md#s140) | 없음 | 없음 | — |
| <a id="rel-02"></a>[REL-02](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L420) | P1 | 새 소식 표시와 읽음 | [001](README.screens.md#s001) [140](README.screens.md#s140) | 없음 | 없음 | — |
| <a id="rel-03"></a>[REL-03](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L421) | P1 | 버전 목록과 본문 연동 | [140](README.screens.md#s140) | 없음 | 없음 | — |
| <a id="rel-04"></a>[REL-04](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L422) | P1 | Markdown·이미지·외부 링크 | [140](README.screens.md#s140) | 없음 | 없음 | — |
| <a id="rel-05"></a>[REL-05](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L423) | P2 | 소개 항목에서 화면으로 이동 | [140](README.screens.md#s140) | 없음 | 없음 | — |
| <a id="rel-06"></a>[REL-06](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L424) | P0 | 업데이트 가능 여부와 확인 대화상자 | [140](README.screens.md#s140) [141](README.screens.md#s141) | 없음 | 없음 | — |
| <a id="rel-07"></a>[REL-07](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L425) | P0 | 설치 가능 환경과 오류 | [141](README.screens.md#s141) | 없음 | 없음 | — |
| <a id="rel-08"></a>[REL-08](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L426) | P0 | 실제 진행 정보와 종료 시점 | [141](README.screens.md#s141) | 없음 | 없음 | — |
| <a id="rel-09"></a>[REL-09](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L427) | P1 | 단축키 안내와 플랫폼 전환 | [142](README.screens.md#s142) | 부분 | 부분 | 서재·뷰어 기본 키 안내 |
| <a id="rel-10"></a>[REL-10](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L428) | P1 | 사용방법·버그 신고 및 건의 | [143](README.screens.md#s143) | 부분 | 부분 | 간단한 사용법 |
| <a id="rel-11"></a>[REL-11](../../backup/legacy2/plans/phase-5-12/README.checks.md?plain=1#L429) | P2 | FAQ와 문의 예시 | [143](README.screens.md#s143) | 없음 | 없음 | — |
