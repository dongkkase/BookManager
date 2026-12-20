# 최종 C 화면 143개와 실제 앱 진입 경로

[검증 기록](README.md) · [기능별 검토표](README.checks.md) · [기존 화면 대조표](../phase-0/01-screens.md)

0단계의 화면 번호, 화면 키, 선택한 안을 그대로 쓴다. 단계나 창 일부를 따로 그렸던 경우 기존 조작을 유지했다. 예를 들어 064와 075의 실행 전 확인은 체크 수·출력 수·백업과 영향을 실행 단추 옆에 둔다. 이 표에서 실제 명령을 누르면 데스크톱에서는 실제 변경이 발생할 수 있다. 보기만 할 때는 격리한 가상 자료의 사진이나 웹 데모를 사용한다.

사진은 로컬 검토 페이지에서 화면 키로 찾을 수 있다. 실제 UI에 합성 자료를 연결한 여러 검사를 모았기 때문에 사진끼리 책과 숫자가 다를 수 있다. 네이티브 대화상자와 외부 기기 동작은 진입점만 표시했다.

## 서재

| 번호 | 선택 | 이름과 키 | 앱에서 확인할 위치 | 0단계 |
| --- | --- | --- | --- | --- |
| <a id="s001"></a>001 | B | 기본 레이아웃 · `layout` | 실행 → 폴더 탭. 상단 작업 탭, 탐색과 상세 패널, 전체 메뉴와 테마를 확인한다. | [NAV-01](../phase-0/03-platform.md#nav-01) |
| <a id="s002"></a>002 | A | 대시보드 · `home` | 폴더 → 모아보기 → 대시보드. 이어 읽기·추천에서 출발한다. | [DASH-09](../phase-0/04-library.md#dash-09) |
| <a id="s003"></a>003 | B | 표지 격자 · `grid` | 폴더 선택 → 아래 보기 단추 중 표지 격자. 알파벳·초성과 순번 이동은 같은 목록에서 동작한다. | [KEY-09](../phase-0/04-library.md#key-09) |
| <a id="s004"></a>004 | A | 선택 상세 · `detail` | 파일 한 개 선택 → 아래 또는 오른쪽 상세. 표지와 더보기에서 각각 확대와 명령을 연다. | [ITEM-02](../phase-0/05-items.md#item-02) |
| <a id="s005"></a>005 | A | 다중 선택 · `multi` | Ctrl/Cmd 클릭 또는 빈 곳에서 여러 항목까지 드래그. 상세의 수량·크기와 일괄 명령을 확인한다. | [KEY-11](../phase-0/04-library.md#key-11) |
| <a id="s006"></a>006 | A | 선택 없음 · `none` | 목록에 초점을 두고 Esc. 열어 둔 창과 입력창이 먼저 키를 처리한다. | [LIST-04](../phase-0/04-library.md#list-04) |
| <a id="s007"></a>007 | A | 결과 없음 · `empty` | 검색 범위를 현재 위치로 정하고 일치하지 않는 검색어 입력 → Enter. 조건을 해제한다. | [FIND-04](../phase-0/04-library.md#find-04) |
| <a id="s008"></a>008 | A | 빈 폴더 · `folder` | 읽을 수 있고 자식이 없는 폴더를 연다. 권한 오류와 검색 결과 없음은 별도 상태다. | [SCAN-06](../phase-0/04-library.md#scan-06) |

## 탐색·선택

| 번호 | 선택 | 이름과 키 | 앱에서 확인할 위치 | 0단계 |
| --- | --- | --- | --- | --- |
| <a id="s009"></a>009 | A | 하위 폴더 · `folderlist` | 탐색에서 라이브러리 선택 → 아래 폴더 트리 → 하위 폴더. 파일만 보기를 끈다. | [ITEM-06](../phase-0/05-items.md#item-06) |
| <a id="s010"></a>010 | A | 폴더 상세 · `folderdetail` | 목록의 폴더를 한 번 선택한다. 안의 표지 겹침과 폴더별 집계를 확인한다. | [ITEM-05](../phase-0/05-items.md#item-05) |
| <a id="s011"></a>011 | A | 자세히 보기 · `listview` | 목록 아래 자세히 보기 → 열 머리글 클릭, 너비 조정, 이동. | [LIST-10](../phase-0/04-library.md#list-10) |
| <a id="s012"></a>012 | A | 타일 보기 · `tiles` | 목록 아래 타일 보기. 기존 선택 위치와 표시 배율을 확인한다. | [LIST-03](../phase-0/04-library.md#list-03) |
| <a id="s013"></a>013 | A | 키보드 범위 선택 · `keyrange` | 목록 선택 → Shift와 방향키. 역방향 이동 후에도 처음 누른 항목이 기준이다. | [KEY-02](../phase-0/04-library.md#key-02) |
| <a id="s014"></a>014 | A | 상세 접기 · `folded` | 목록의 상세 접기 단추. 왼쪽 탐색 숨기기는 별도 명령이다. | [TREE-10](../phase-0/04-library.md#tree-10) |
| <a id="s015"></a>015 | A | 그룹화 · `groupview` | 목록 위 그룹화 → 시리즈 등 → 그룹 머리글에서 접기와 펼치기. 옆의 정렬과 별도다. | [LIST-07](../phase-0/04-library.md#list-07) |
| <a id="s016"></a>016 | A | 컬럼과 레이아웃 · `layoutedit` | 자세히 보기 → 레이아웃 관리 → 편집. 열 선택과 순서를 바꾸고 이름으로 저장한다. | [LIST-12](../phase-0/04-library.md#list-12) |
| <a id="s017"></a>017 | A | CSV 내보내기 · `csv` | 표시 열 설정 → CSV 내보내기. 실제 저장 장소는 운영체제 창에서 정한다. CSV 저장 창은 OS에서 제공한다. | [LIST-13](../phase-0/04-library.md#list-13) |
| <a id="s018"></a>018 | A | 경로 이동 · `pathjump` | 폴더 위 경로란 → 직접 입력 또는 최근 경로. 이전·다음·상위 폴더 이동을 구별한다. | [TREE-06](../phase-0/04-library.md#tree-06) |
| <a id="s019"></a>019 | A | 최근 검색어 · `searchhistory` | 검색 실행 → 검색창의 최근 검색어. 항목 하나 삭제와 전체 지우기를 구별한다. | [FIND-02](../phase-0/04-library.md#find-02) |
| <a id="s020"></a>020 | A | 내용 검색 · `searchbody` | 등록 라이브러리 검색 → 내용 검색 또는 통합 범위 → Enter. 일반 폴더와 달리 검색 결과 상한이 있다. | [FIND-03](../phase-0/04-library.md#find-03) |
| <a id="s021"></a>021 | A | 내용 검색 인덱스 · `indexing` | 검색창의 내용 검색 인덱스 단추 → 생성·갱신·중단·삭제와 상태 확인. | [FIND-06](../phase-0/04-library.md#find-06) |
| <a id="s022"></a>022 | A | 태그 조건 · `facet` | 태그 검색 → 분류별 값 선택 → 전체 또는 일부 일치 → 필터 적용. | [FIND-08](../phase-0/04-library.md#find-08) |
| <a id="s023"></a>023 | A | 파일 우클릭 · `contextmenu` | 파일 우클릭. 선택 항목 외부를 누른 경우에는 그 파일이 명령 대상이다. | [FILE-01](../phase-0/05-items.md#file-01) |
| <a id="s024"></a>024 | A | 폴더 우클릭 · `foldermenu` | 트리나 목록 폴더 우클릭. 라이브러리 이름 우클릭은 별도 관리 메뉴다. | [SCAN-03](../phase-0/04-library.md#scan-03) |
| <a id="s025"></a>025 | A | 선택 항목 보내기 · `sendtools` | 선택 후 F1~F3, 상단 작업 탭 또는 아래 펼쳐지는 카드에 드롭. 같은 대상을 한 번만 전달한다. | [NAV-07](../phase-0/03-platform.md#nav-07) |
| <a id="s026"></a>026 | A | 이동 경로 확인 · `moveitems` | 선택 → 라이브러리로 이동 → 목적지·원본·예정 경로 미리보기. 중복이 있으면 충돌 처리로 이어진다. | [FILE-06](../phase-0/05-items.md#file-06) |
| <a id="s027"></a>027 | A | 컬렉션에 추가 · `addlist` | 파일 또는 폴더 → 우클릭 → 추가 → 컬렉션. 이미 포함된 항목은 중복 등록하지 않는다. | [SHELF-05](../phase-0/06-reading.md#shelf-05) |
| <a id="s028"></a>028 | A | 표지 확대 · `largecover` | 선택 상세 → 표지. 좌우 이동 후 Esc로 닫는다. 동작 줄이기 설정을 존중한다. | [ITEM-08](../phase-0/05-items.md#item-08) |
| <a id="s029"></a>029 | A | 파일 위치 확인 · `location` | 파일 메뉴에서 소속 폴더 열기와 운영체제에 위치 표시를 구별한다. 실제 위치 표시는 OS 기능이다. 외부 파일 관리자 호출 직전의 메뉴다. | [FILE-02](../phase-0/05-items.md#file-02) |
| <a id="s030"></a>030 | B | 이름 바꾸기 · `renamedoc` | 파일 선택 → Shift+R → 이름 미리보기. 확장자와 충돌을 확인한다. | [FILE-10](../phase-0/05-items.md#file-10) |
| <a id="s031"></a>031 | A | 폴더 이름 변경 · `folderrename` | 트리 또는 목록의 폴더 메뉴 → 이름 변경. 새 경로와 즐겨찾기 참조를 함께 갱신한다. | [FILE-12](../phase-0/05-items.md#file-12) |
| <a id="s032"></a>032 | A | 삭제 확인 · `trash` | 목록에서 삭제 명령 → 휴지통 확인. 실패했을 때만 영구 삭제를 따로 묻는다. 휴지통 및 영구 삭제 확인은 운영체제 창이다. | [FILE-13](../phase-0/05-items.md#file-13) |
| <a id="s033"></a>033 | A | 최근 읽음 · `recentlist` | 모아보기 → 최근 읽음. 최대 50건의 기록만 제거할 수 있다. | [SHELF-02](../phase-0/06-reading.md#shelf-02) |
| <a id="s034"></a>034 | A | 최근 활동 필터 · `recentfilters` | 모아보기 → 최근 추가됨·최근 업데이트 됨·최근 읽음 → 기간과 종류 필터. | [SHELF-03](../phase-0/06-reading.md#shelf-03) |
| <a id="s035"></a>035 | A | 모아보기 편집 · `sidebarprefs` | 탐색의 모아보기 설정 → 표시 여부와 순서. 대시보드는 고정이다. | [SHELF-01](../phase-0/06-reading.md#shelf-01) |

## 모아보기

| 번호 | 선택 | 이름과 키 | 앱에서 확인할 위치 | 0단계 |
| --- | --- | --- | --- | --- |
| <a id="s036"></a>036 | A | 컬렉션 · `collections` | 모아보기 → 컬렉션. 가상 루트에서 표지 격자·자세히·타일을 전환한다. | [SHELF-06](../phase-0/06-reading.md#shelf-06) |
| <a id="s037"></a>037 | A | 컬렉션 안에서 탐색 · `albumlist` | 컬렉션 열기 → 포함된 폴더 진입 → 뒤로. 이전 목록과 위치를 복원한다. | [SHELF-07](../phase-0/06-reading.md#shelf-07) |
| <a id="s038"></a>038 | A | 컬렉션 생성 · `newcollection` | 컬렉션 루트 → 새 컬렉션. 기존 이름과 빈 이름을 확인한다. | [SHELF-08](../phase-0/06-reading.md#shelf-08) |
| <a id="s039"></a>039 | A | 즐겨찾기 · `favorites` | 모아보기 → 즐겨찾기. 링크 해제와 실제 폴더 삭제를 구별한다. | [SHELF-10](../phase-0/06-reading.md#shelf-10) |
| <a id="s040"></a>040 | A | 저자 · `authors` | 모아보기 → 저자 → 저자 한 명 선택. 해당 저자의 소장 도서를 확인한다. | [AUTH-02](../phase-0/06-reading.md#auth-02) |
| <a id="s041"></a>041 | A | 저자 정보 편집 · `profile` | 저자 상세에서 프로필 편집 → 기본 정보·사진과 검색 결과. | [AUTH-03](../phase-0/06-reading.md#auth-03) |
| <a id="s042"></a>042 | A | 주석 · `notes` | 모아보기 → 주석 → 책 또는 색상 필터 → 문장 펼치기, 복사, 해당 위치 열기. | [AUTH-08](../phase-0/06-reading.md#auth-08) |
| <a id="s043"></a>043 | A | 독서 달력 · `journal` | 대시보드 아래 독서 달력 → 월 변경과 날짜 선택. | [DASH-11](../phase-0/04-library.md#dash-11) |
| <a id="s044"></a>044 | A | 월간 목표 편집 · `journalgoal` | 독서 달력 → 목표 편집. 권수와 시간을 따로 설정하며 0은 끔이다. | [DASH-12](../phase-0/04-library.md#dash-12) |
| <a id="s045"></a>045 | A | 대시보드 하단 · `readingstats` | 대시보드 아래 통계 → 기간과 지표별 산정 기준. | [DASH-13](../phase-0/04-library.md#dash-13) |
| <a id="s046"></a>046 | A | 추천 취향 · `recommend` | 대시보드 → 오늘의 추천 설정 → 취향·제외 복원. 새 추천에서 전환을 확인한다. | [DASH-08](../phase-0/04-library.md#dash-08) |
| <a id="s047"></a>047 | A | 추천 표지 확대 · `pickcover` | 오늘의 추천 표지 확대 → 추천 안에서 앞뒤 이동 → 닫기. | [DASH-10](../phase-0/04-library.md#dash-10) |

## 폴더와 검사

| 번호 | 선택 | 이름과 키 | 앱에서 확인할 위치 | 0단계 |
| --- | --- | --- | --- | --- |
| <a id="s048"></a>048 | A | 첫 실행 · `onboard` | 라이브러리 없는 새 프로필 → 첫 폴더 등록 안내. 취소 시 안내로 돌아간다. | [SCAN-01](../phase-0/04-library.md#scan-01) |
| <a id="s049"></a>049 | A | 폴더 스캔 · `scan` | 라이브러리 등록 또는 인덱스 갱신 → 수집 중 고양이 → 표지 준비 후 왼쪽으로 흐르는 작업창. | [LOCK-03](../phase-0/03-platform.md#lock-03) |
| <a id="s050"></a>050 | A | 장르·태그 검색 · `tagsearch` | 등록 라이브러리 범위의 태그 검색 → 장르·태그 등 DB 후보를 불러온다. | [FIND-07](../phase-0/04-library.md#find-07) |
| <a id="s051"></a>051 | B | 중복 검사 · `duplicates` | 폴더 또는 컬렉션의 중복 검사. 가상 목록은 해당 파일만 비교한다. | [CHECK-02](../phase-0/05-items.md#check-02) |
| <a id="s052"></a>052 | A | 중복 후보 상세 · `dupeinfo` | 중복 후보가 있는 행 선택 → 상세의 경로, 크기와 유사도. 같은 파일임을 보장하지 않는다. | [CHECK-01](../phase-0/05-items.md#check-01) |
| <a id="s053"></a>053 | A | 누락 권수 · `missing` | 모아보기의 누락 권수 확인 → 누락 구간 선택과 해당 시리즈 이동. | [CHECK-05](../phase-0/05-items.md#check-05) |
| <a id="s054"></a>054 | B | 일괄 이름 변경 · `renameall` | 여러 파일 선택 → Shift+R → 일괄 규칙, 변경 전후, 충돌 검사. | [FILE-09](../phase-0/05-items.md#file-09) |
| <a id="s055"></a>055 | A | 이동 확인 · `moving` | 책 제목 기반 시리즈 분류 또는 라이브러리 이동 → 이동 예정 확인. 서로 다른 경로 계산을 사용한다. 이동 확정 직전의 경로 미리보기다. | [FILE-07](../phase-0/05-items.md#file-07) |
| <a id="s056"></a>056 | A | 평점 편집 · `rating` | 평점을 지원하는 도서의 상세 → 평점 편집. 반 개 단위로 바꾼다. | [ITEM-11](../phase-0/05-items.md#item-11) |

## 압축 파일 구조 정리(평탄화)

| 번호 | 선택 | 이름과 키 | 앱에서 확인할 위치 | 0단계 |
| --- | --- | --- | --- | --- |
| <a id="s057"></a>057 | A | 시리즈 작업 목록 · `organizer` | 압축 파일 구조 정리(평탄화) → 대상 추가 또는 F1 전달. 시리즈별 트리와 고정 상위 행이 작업 중심이다. | [ORG-03](../phase-0/07-archives.md#org-03) |
| <a id="s058"></a>058 | A | 빈 목록 · `orgempty` | 평탄화 탭에서 아직 추가하지 않았거나 목록을 모두 비운 상태. | [ORG-01](../phase-0/07-archives.md#org-01) |
| <a id="s059"></a>059 | A | 내부 구조 · `orgtree` | 트리 상위 행 펼치기 또는 전체 펼치기. 하위 권·화와 경로를 그 자리에서 확인한다. | [ORG-04](../phase-0/07-archives.md#org-04) |
| <a id="s060"></a>060 | A | 그룹별 폴더명 규칙 · `orgrules` | 그룹 행의 폴더명·경로를 직접 입력하고 규칙·검색·제거를 행에서 조작한다. | [ORG-07](../phase-0/07-archives.md#org-07) |
| <a id="s061"></a>061 | A | 일괄 폴더·파일명 · `orgbatch` | 작업 목록 위 일괄 폴더명·파일명. 여덟 규칙을 적용할 행을 먼저 확인한다. | [ORG-08](../phase-0/07-archives.md#org-08) |
| <a id="s062"></a>062 | B | 하위 파일 이름 바꾸기 · `orgrename` | 하위 파일 대상의 이름 변경 명령 → 공통 미리보기와 충돌 검사. | [ORG-09](../phase-0/07-archives.md#org-09) |
| <a id="s063"></a>063 | A | 분석 제외 항목 · `orgskipped` | 분석 중 형식 오류 등으로 제외된 항목 → 작업 목록의 제외 내역. | [ORG-01](../phase-0/07-archives.md#org-01) |
| <a id="s064"></a>064 | A | 정리 대상 확인 · `orgconfirm` | 작업 목록 아래 실행 영역에서 체크 수, 출력 수와 다른 목록 초기화 영향을 확인한다. 기존처럼 실행 단추로 바로 시작한다. | [ORG-11](../phase-0/07-archives.md#org-11) |
| <a id="s065"></a>065 | A | 경로 중복 · `orgwarning` | 중복 목적지 지정 → 경고에서 해당 행으로 이동. 수정하기 전 실행을 막는다. | [ORG-10](../phase-0/07-archives.md#org-10) |
| <a id="s066"></a>066 | A | 작업 진행 · `orgprogress` | 실행 중 → 전체 잠금창. 취소 가능한 단계에만 중지를 표시한다. | [ORG-12](../phase-0/07-archives.md#org-12) |
| <a id="s067"></a>067 | A | 결과 로그 · `orgdone` | 작업 종료 → 결과 검색·전체 복사 → 유효한 결과를 내부 파일명 변경으로 전달. | [ORG-13](../phase-0/07-archives.md#org-13) |

## 내부 파일명 변경

| 번호 | 선택 | 이름과 키 | 앱에서 확인할 위치 | 0단계 |
| --- | --- | --- | --- | --- |
| <a id="s068"></a>068 | A | 작업 목록 · `renamer` | 내부 파일명 변경 → 대상 추가 또는 F2 전달. 바깥 파일과 내부 목록의 초점을 구별한다. | [REN-02](../phase-0/07-archives.md#ren-02) |
| <a id="s069"></a>069 | A | 빈 목록 · `renempty` | 변경 탭 진입 직후 대상이 없는 상태. | [REN-01](../phase-0/07-archives.md#ren-01) |
| <a id="s070"></a>070 | A | 변경 전후 · `renpreview` | 바깥 파일 활성화 → 내부 행에서 전후 이름, 번호, 순서 확인. 행을 직접 끌어 이동한다. | [REN-09](../phase-0/07-archives.md#ren-09) |
| <a id="s071"></a>071 | A | 이름 규칙 · `renrules` | 이름 패턴과 시작 번호 → 적용 대상의 변경 결과 확인. | [REN-04](../phase-0/07-archives.md#ren-04) |
| <a id="s072"></a>072 | A | 압축 파일 이름 바꾸기 · `renfile` | 바깥 압축 파일 우클릭 → 원본 압축 파일 이름 변경. | [REN-06](../phase-0/07-archives.md#ren-06) |
| <a id="s073"></a>073 | A | 내부 이미지 미리보기 · `renimage` | 내부 이미지 행에 초점 → 해당 이미지 미리보기. 이전 요청이 현재 행을 덮지 않아야 한다. | [REN-07](../phase-0/07-archives.md#ren-07) |
| <a id="s074"></a>074 | A | 내부 파일 삭제 표시 · `rendelete` | 내부 파일 삭제 표시와 취소. 전체 삭제 요청은 차단한다. | [REN-08](../phase-0/07-archives.md#ren-08) |
| <a id="s075"></a>075 | A | 변경 대상 확인 · `renconfirm` | 바깥 행 체크 → 아래 실행 영역에서 최종 페이지 수와 삭제 표시, 다른 작업 목록 초기화 영향을 확인한다. | [REN-11](../phase-0/07-archives.md#ren-11) |
| <a id="s076"></a>076 | A | 누락 페이지 · `renwarning` | 페이지 번호가 건너뛴 자료 분석 → 바깥 행의 누락 표시. | [REN-10](../phase-0/07-archives.md#ren-10) |
| <a id="s077"></a>077 | A | 작업 진행 · `renprogress` | 이름 변경 실행 중 → 진행 및 잠금창. | [REN-12](../phase-0/07-archives.md#ren-12) |
| <a id="s078"></a>078 | A | 결과 로그 · `rendone` | 완료 → 재분석과 결과 로그 → 유효한 경로만 메타데이터로 전달. | [REN-13](../phase-0/07-archives.md#ren-13) |

## 메타데이터

| 번호 | 선택 | 이름과 키 | 앱에서 확인할 위치 | 0단계 |
| --- | --- | --- | --- | --- |
| <a id="s079"></a>079 | A | 메타데이터 관리 · `meta` | 메타데이터 관리 → 대상 추가 또는 F3 전달. 작업 트리와 원본·일괄 필드, 저장 편집일을 확인한다. | [META-03](../phase-0/08-metadata.md#meta-03) |
| <a id="s080"></a>080 | A | 빈 목록 · `metaempty` | 메타데이터 탭에 대상이 없는 상태. 편집일이 없는 행의 No Data 표기와 구별한다. | [META-01](../phase-0/08-metadata.md#meta-01) |
| <a id="s081"></a>081 | A | 검색 · `metasearch` | 검색창에 질의 입력 → 검색. 왼쪽에서 소스별 결과를 비교한다. | [SRC-03](../phase-0/08-metadata.md#src-03) |
| <a id="s082"></a>082 | A | 후보 상세 · `metapick` | 왼쪽 결과 선택 → 오른쪽의 책 정보와 표지 확인 후 적용. | [SRC-07](../phase-0/08-metadata.md#src-07) |
| <a id="s083"></a>083 | A | 검색 결과 없음 · `metanone` | 일치하는 후보가 없는 질의. 제공처 오류와 정상 빈 결과를 구별한다. | [SRC-04](../phase-0/08-metadata.md#src-04) |
| <a id="s084"></a>084 | A | 장르·태그 편집 · `metafields` | 장르·태그 필드 → 제시된 값 체크와 개별 칩 삭제. 숫자 필드의 증감과 양방향 복사를 확인한다. | [META-08](../phase-0/08-metadata.md#meta-08) |
| <a id="s085"></a>085 | A | 검색 설정 · `metafilter` | 검색창의 톱니 → 검색 설정 창. 검색 결과 제외와 적용할 때 뺄 태그가 다른 설정이다. | [SRC-06](../phase-0/08-metadata.md#src-06) |
| <a id="s086"></a>086 | A | 시리즈 자동 매칭 · `metamatch` | 시리즈 자동 매칭 → 제외 조건을 통과한 첫 후보를 같은 그룹·유형에 반영한다. 개별 권·화는 다시 추론한다. | [SRC-08](../phase-0/08-metadata.md#src-08) |
| <a id="s087"></a>087 | A | 시리즈 일괄 편집 · `metabatch` | 활성 항목에서 시리즈 일괄 편집 → 같은 그룹의 같은 책 유형 전체. 체크 여부는 저장 범위에서 사용한다. | [META-09](../phase-0/08-metadata.md#meta-09) |
| <a id="s088"></a>088 | A | 체크한 저장 대상 · `metacheck` | 개별 저장은 활성 항목, 모두 저장은 체크한 쓰기 가능 항목이 대상이다. | [META-13](../phase-0/08-metadata.md#meta-13) |
| <a id="s089"></a>089 | A | 저장 결과 · `metadone` | 저장 뒤 결과에서 성공·실패를 확인한다. 실패한 초안은 보존한다. | [META-15](../phase-0/08-metadata.md#meta-15) |

## 파일 도구

| 번호 | 선택 | 이름과 키 | 앱에서 확인할 위치 | 0단계 |
| --- | --- | --- | --- | --- |
| <a id="s090"></a>090 | A | 도구 목록 · `tools` | 파일 도구 → 사용 가능한 도구 선택. 준비 중인 항목과 구별한다. | [TOOLS-01](../phase-0/09-tools.md#tools-01) |
| <a id="s091"></a>091 | A | 텍본 정리기 · `textclean` | 파일 도구 → 텍본 정리기 → TXT 하나 열기. 원본·정리본과 변경 줄을 비교한다. | [TXT-07](../phase-0/09-tools.md#txt-07) |
| <a id="s092"></a>092 | A | 찾기 및 바꾸기 · `textfind` | 각 텍스트 편집 영역의 찾기 도구와 찾기·바꾸기 창. 바꾸기는 편집 가능한 쪽에 적용한다. | [TXT-11](../phase-0/09-tools.md#txt-11) |
| <a id="s093"></a>093 | A | 파일명 최적화 · `filename` | 파일 도구 → 파일명 최적화 → 분석 후 그룹별 편집·검증. 전용 페이지 단위는 일반 서재와 다르다. | [TOOLS-06](../phase-0/09-tools.md#tools-06) |
| <a id="s094"></a>094 | A | 표지 추가 및 교체 · `coveredit` | 파일 도구 → 표지 추가 및 교체. 작업 목록과 원본·교체 표지, 지원 형식에 따른 동작을 확인한다. | [ART-06](../phase-0/08-metadata.md#art-06) |
| <a id="s095"></a>095 | A | 표지 후보 선택 · `coverpick` | 작업 행 선택 → 내부 이미지·로컬 파일·이미지 검색 등 가능한 출처에서 후보 선택. | [ART-11](../phase-0/08-metadata.md#art-11) |
| <a id="s096"></a>096 | A | 장르·태그 정리 · `tags` | 파일 도구 → 장르·태그 정리 → CBZ 분석 → 제거할 값 선택과 적용 미리보기. | [TOOLS-09](../phase-0/09-tools.md#tools-09) |
| <a id="s097"></a>097 | A | 장르·태그 추가 · `tagadd` | 장르·태그 추가 → 누적할 값 선택 → 중복·변경 대상 확인. | [TOOLS-10](../phase-0/09-tools.md#tools-10) |
| <a id="s098"></a>098 | A | EPUB 용량 최적화 · `optimize` | 파일 도구 → EPUB 용량 최적화 → 품질과 자료별 설정 및 추정치 확인. | [TOOLS-17](../phase-0/09-tools.md#tools-17) |
| <a id="s099"></a>099 | A | 최적화 결과 · `optresult` | 최적화 종료 → 실제 절감량과 성공·실패 내역. 바꾸기 조건을 충족한 항목만 교체한다. | [TOOLS-18](../phase-0/09-tools.md#tools-18) |

## EPUB 제작

| 번호 | 선택 | 이름과 키 | 앱에서 확인할 위치 | 0단계 |
| --- | --- | --- | --- | --- |
| <a id="s100"></a>100 | A | 시작·가져오기 · `project` | 상단 EPUB 제작 또는 파일 도구 → 제작 시작. 새 프로젝트·최근 작업·가져오기를 구별한다. | [WRITE-03](../phase-0/09-tools.md#write-03) |
| <a id="s101"></a>101 | A | 본문 작성 · `editor` | 프로젝트 열기 → 장 선택 → 본문 편집. 저장과 내보내기는 별도다. | [NAV-13](../phase-0/03-platform.md#nav-13) |
| <a id="s102"></a>102 | A | 소스 보기 · `source` | 본문의 소스 보기 전환 → XHTML 확인. 오류가 있으면 복귀 전에 고친다. | [WRITE-20](../phase-0/09-tools.md#write-20) |
| <a id="s103"></a>103 | A | 찾기·바꾸기 · `epubfind` | 제작 편집기의 찾기와 바꾸기 → 범위와 일치 목록 확인. | [WRITE-14](../phase-0/09-tools.md#write-14) |
| <a id="s104"></a>104 | A | 책 스타일 · `epubstyle` | 책 스타일 → 책 전체 설정과 CSS 편집. 본문 개별 효과와 구별한다. | [WRITE-16](../phase-0/09-tools.md#write-16) |
| <a id="s105"></a>105 | A | 자료 관리 · `assets` | 자료 관리 → 등록 자료 선택, 확대와 참조 확인. | [WRITE-23](../phase-0/09-tools.md#write-23) |
| <a id="s106"></a>106 | A | 책 정보 · `bookinfo` | 책 정보 → 서지 필드와 표지 편집. | [WRITE-21](../phase-0/09-tools.md#write-21) |
| <a id="s107"></a>107 | A | 교정 미리보기 · `proof` | 교정 미리보기 → 보고서에서 문제 위치 확인. | [WRITE-29](../phase-0/09-tools.md#write-29) |
| <a id="s108"></a>108 | A | 내보내기 확인 · `exportbook` | 내보내기 실행 전 점검 → 경고·차단 항목과 저장 위치. 작업 프로젝트와 출력 EPUB을 구별한다. | [WRITE-30](../phase-0/09-tools.md#write-30) |

## 뷰어

| 번호 | 선택 | 이름과 키 | 앱에서 확인할 위치 | 0단계 |
| --- | --- | --- | --- | --- |
| <a id="s109"></a>109 | A | EPUB · `epub` | EPUB 파일을 내장 뷰어로 열기 → 본문과 목차, 위치 제어. | [READ-15](../phase-0/10-viewer.md#read-15) |
| <a id="s110"></a>110 | A | 텍스트 · `txt` | TXT 파일을 내장 뷰어로 열기 → 본문과 보기 설정. | [READ-17](../phase-0/10-viewer.md#read-17) |
| <a id="s111"></a>111 | A | 만화 · `comic` | 지원하는 만화 압축 파일 또는 이미지 폴더 열기 → 페이지·스크롤 탐색. | [COMIC-03](../phase-0/10-viewer.md#comic-03) |
| <a id="s112"></a>112 | A | PDF · `pdf` | PDF를 내장 뷰어로 열기 → 페이지 이동, 확대와 텍스트 선택. | [COMIC-09](../phase-0/10-viewer.md#comic-09) |
| <a id="s113"></a>113 | A | 오디오북 · `audio` | 오디오북을 내장 뷰어로 열기 → 재생 위치·트랙·미니 플레이어. | [SOUND-07](../phase-0/10-viewer.md#sound-07) |
| <a id="s114"></a>114 | A | 음성 읽기 · `tts` | 지원 본문 → 음성 읽기 → 엔진·목소리와 재생 상태. | [SOUND-10](../phase-0/10-viewer.md#sound-10) |
| <a id="s115"></a>115 | A | 보기 설정 · `viewoptions` | 뷰어의 보기 설정 → 여백·글꼴·배경 등 해당 형식에 맞는 항목. | [READ-06](../phase-0/10-viewer.md#read-06) |
| <a id="s116"></a>116 | A | 책갈피·주석 · `readingmarks` | 뷰어에서 책갈피 또는 주석 목록 → 저장 위치 이동. | [READ-10](../phase-0/10-viewer.md#read-10) |
| <a id="s117"></a>117 | A | 본문 검색 · `booksearch` | 텍스트 지원 뷰어 → 본문 검색 → 결과에서 해당 위치로 이동. | [READ-09](../phase-0/10-viewer.md#read-09) |
| <a id="s118"></a>118 | A | 선택 텍스트 도구 · `texttools` | 선택 가능한 본문에서 문장을 드래그 → 선택 도구 및 주석. | [READ-12](../phase-0/10-viewer.md#read-12) |
| <a id="s119"></a>119 | A | 만화 보기 설정 · `comicoptions` | 만화 뷰어 → 보기 설정 → 표시 방식, 방향, 효과 조절. | [COMIC-06](../phase-0/10-viewer.md#comic-06) |
| <a id="s120"></a>120 | A | 썸네일 탐색 · `thumbstrip` | 만화 뷰어 → 썸네일 패널 → 페이지 선택. | [COMIC-07](../phase-0/10-viewer.md#comic-07) |
| <a id="s121"></a>121 | A | 오디오 재생 설정 · `audiooptions` | 오디오북 설정 → 속도, 이동과 재생 옵션. | [SOUND-03](../phase-0/10-viewer.md#sound-03) |
| <a id="s122"></a>122 | A | 뷰어 사용법 · `viewerhelp` | 뷰어의 도움말 → 해당 형식의 키와 조작 안내. | [READ-18](../phase-0/10-viewer.md#read-18) |

## 공유 서버

| 번호 | 선택 | 이름과 키 | 앱에서 확인할 위치 | 0단계 |
| --- | --- | --- | --- | --- |
| <a id="s123"></a>123 | A | 공유 서버 · `sharing` | 공유 서버 → 서비스별 상태, 주소·포트와 대상 라이브러리. | [SHARE-01](../phase-0/11-settings.md#share-01) |
| <a id="s124"></a>124 | A | Readive 연결 · `readive` | 공유 서버 → Readive 연결 → 연결 방법 및 기기 목록. | [SHARE-09](../phase-0/11-settings.md#share-09) |
| <a id="s125"></a>125 | A | 파일 전송 · `transfer` | 서재에서 선택 → 리디브로 전송 → 기기·대상과 전송 가능 항목 확인. | [SHARE-12](../phase-0/11-settings.md#share-12) |
| <a id="s126"></a>126 | A | 기기 등록 확인 · `pairing` | 기기가 등록을 요청한 경우만 PC 승인 창이 열린다. 실제 기기와 OS 승인은 별도 인수 대상이다. 승인 요청 전의 등록 안내다. | [SHARE-10](../phase-0/11-settings.md#share-10) |
| <a id="s127"></a>127 | A | 기기 등록 해제 · `unpair` | 등록 기기 선택 → 등록 해제 요청 → 확인 또는 취소. | [SHARE-11](../phase-0/11-settings.md#share-11) |
| <a id="s128"></a>128 | A | 전송 작업 · `sendstatus` | 전송 시작 후 작업 상태 → 진행량·실패·취소와 내역 확인. | [SHARE-14](../phase-0/11-settings.md#share-14) |

## 설정

| 번호 | 선택 | 이름과 키 | 앱에서 확인할 위치 | 0단계 |
| --- | --- | --- | --- | --- |
| <a id="s129"></a>129 | A | 일반 · `settings` | 오른쪽 위 설정 → 일반 → 언어, 표시와 동작 설정. 저장 전 미리보기와 취소를 확인한다. | [PREF-04](../phase-0/11-settings.md#pref-04) |
| <a id="s130"></a>130 | A | 파일 처리 · `processing` | 설정 → 파일 처리 → 원본 보관과 처리 정책. | [PREF-07](../phase-0/11-settings.md#pref-07) |
| <a id="s131"></a>131 | A | 라이브러리 · `libraries` | 설정 → 라이브러리 → 경로 목록과 스캔·관리 선택. | [PREF-13](../phase-0/11-settings.md#pref-13) |
| <a id="s132"></a>132 | A | 폴더 정보 수정 · `libraryedit` | 라이브러리 관리 → 폴더별 편집 → 표시 이름과 그룹 변경. | [PREF-12](../phase-0/11-settings.md#pref-12) |
| <a id="s133"></a>133 | A | 뷰어 및 파일 연결 · `viewprefs` | 설정 → 뷰어 및 파일 연결. OS의 실제 연결 상태는 별도 확인한다. | [PREF-17](../phase-0/11-settings.md#pref-17) |
| <a id="s134"></a>134 | A | 메타데이터 검색 및 API · `providers` | 설정 → 메타데이터 검색 및 API. 편집 화면의 검색 설정 창과 진입점이 다르다. | [PREF-19](../phase-0/11-settings.md#pref-19) |
| <a id="s135"></a>135 | A | 검색 소스 설정 · `apisetup` | 검색 소스별 설정 → 인증 안내, 옵션과 캐시 관리. 실제 인증은 외부 환경이 필요하다. | [PREF-20](../phase-0/11-settings.md#pref-20) |
| <a id="s136"></a>136 | A | 음성 읽기 · `speech` | 설정 → 음성 읽기 → 엔진과 음성 설정. | [PREF-27](../phase-0/11-settings.md#pref-27) |
| <a id="s137"></a>137 | A | 음성 모델 설치 · `ttsinstall` | 설정 → 음성 모델 설치 → 동의·진행·오류·다시 시도. 설치 동작은 격리 시험에서 모의했다. | [PREF-26](../phase-0/11-settings.md#pref-26) |
| <a id="s138"></a>138 | A | 개인정보 · `privacy` | 설정 → 개인정보 → 전송 관련 선택과 안내. | [PREF-28](../phase-0/11-settings.md#pref-28) |
| <a id="s139"></a>139 | A | 라이선스 · `licenses` | 설정 → 라이선스 → 항목별 고지와 상세. | [PREF-29](../phase-0/11-settings.md#pref-29) |

## 업데이트

| 번호 | 선택 | 이름과 키 | 앱에서 확인할 위치 | 0단계 |
| --- | --- | --- | --- | --- |
| <a id="s140"></a>140 | A | 업데이트 및 릴리즈 노트 · `releases` | 상단 업데이트 → 버전별 릴리즈 노트. 조회 중·캐시·오류·빈 목록을 구분한다. | [REL-03](../phase-0/11-settings.md#rel-03) |
| <a id="s141"></a>141 | A | 업데이트 확인 · `updating` | 업데이트 확인 → 버전 확인과 설치 동의 → 진행 또는 오류. 실제 설치를 실행하지 않는다. | [REL-08](../phase-0/11-settings.md#rel-08) |
| <a id="s142"></a>142 | A | 단축키 안내 · `shortcuthelp` | 업데이트 탭의 단축키 안내 또는 전체 메뉴의 단축키 → 작업별 검색. | [REL-09](../phase-0/11-settings.md#rel-09) |
| <a id="s143"></a>143 | A | 도움말·문의 · `support` | 도움말·문의 → 안내와 자주 묻는 질문, 외부 문의 경로. 외부 메시지를 전송하지 않는다. | [REL-10](../phase-0/11-settings.md#rel-10) |
