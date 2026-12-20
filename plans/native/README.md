# 기존 BookManager와 Rust판 비교

[373개 기능과 UX](README.checks.md) · [143개 화면](README.screens.md) · [기존 앱 검토 기준](../../backup/legacy2/plans/phase-5-12/README.md)

## 범위

- 기준점은 [47fb595](https://github.com/dongkkase/BookManager/commit/47fb5953bbbe1f175ec33b74b87b9d2dc053bb0f)다. 저장소에 남은 기존 앱의 항목 번호와 우선순위를 유지한다.
- 기능은 처음에 지원 37 · 부분 109 · 없음 227, 이번 반영 후 지원 41 · 부분 106 · 없음 226이다.
- 화면은 처음에 지원 21 · 부분 37 · 없음 85, 이번 반영 후 지원 23 · 부분 35 · 없음 85이다.
- **지원**은 핵심 조작을 Rust 앱에서 할 수 있다는 뜻이다. **부분**은 경로·처리 범위·데이터·저장 방식·입력 중 차이가 남아 있다. **없음**은 독립된 Rust 경로를 찾지 못했다는 뜻이다. 메뉴 표시만으로 지원으로 판정하지 않는다.
- 하나의 화면에서 여러 기능을 제공할 수 있다. 표의 숫자는 검토 항목의 개수다. 픽셀 일치율이나 인수 검사 통과율로 환산할 수 없다. P0~P2는 기존 검토표에서 지정한 중요도다.
- 코드와 기존 앱의 테스트 조건을 대조했다. 설치판과 외부 계정·기기 연동은 실제 확인 범위를 구분한다. 실데이터의 이름·경로·본문·인증값은 이 문서에 포함하지 않는다.

## 이식 순서

1. 기존 저장소와 사본의 일관성, 서재·읽기 상태·화면 설정 복원
2. 대시보드, 폴더 탐색, 목록·검색·선택, 모아보기·저자·주석
3. 작업 탭과 입력 전달, 파일 처리·백업·복구, 압축과 메타데이터, 도구·제작기
4. 문서·만화·오디오와 접근성, 설정·도움말, 기기·네트워크·배포 연동

## 영역별 상태

| 영역 | 시작 시 없음 | 현재 지원 | 현재 부분 | 현재 없음 | 전체 |
| --- | ---: | ---: | ---: | ---: | ---: |
| [실행·창·데이터](README.checks.md#sys) | 2 | 1 | 6 | 2 | 9 |
| [공통 디자인과 입력](README.checks.md#ui) | 2 | 1 | 5 | 2 | 8 |
| [작업 전환과 메뉴](README.checks.md#nav) | 6 | 0 | 7 | 6 | 13 |
| [진행·잠금·취소](README.checks.md#lock) | 2 | 0 | 5 | 2 | 7 |
| [대시보드](README.checks.md#dash) | 2 | 6 | 5 | 2 | 13 |
| [폴더 탐색](README.checks.md#tree) | 2 | 3 | 5 | 2 | 10 |
| [갱신과 색인](README.checks.md#scan) | 0 | 0 | 7 | 0 | 7 |
| [목록과 레이아웃](README.checks.md#list) | 3 | 5 | 6 | 3 | 14 |
| [키보드·선택·드래그](README.checks.md#key) | 6 | 3 | 3 | 6 | 12 |
| [검색과 태그](README.checks.md#find) | 4 | 0 | 4 | 4 | 8 |
| [상세와 표지](README.checks.md#item) | 2 | 3 | 7 | 2 | 12 |
| [파일 작업](README.checks.md#file) | 12 | 0 | 2 | 12 | 14 |
| [중복과 누락 검사](README.checks.md#check) | 0 | 2 | 3 | 0 | 5 |
| [모아보기](README.checks.md#shelf) | 1 | 5 | 6 | 0 | 11 |
| [저자와 주석](README.checks.md#auth) | 4 | 0 | 4 | 4 | 8 |
| [압축 정리](README.checks.md#org) | 13 | 0 | 0 | 13 | 13 |
| [압축 내부 이름 변경](README.checks.md#ren) | 13 | 0 | 0 | 13 | 13 |
| [메타데이터 편집](README.checks.md#meta) | 13 | 0 | 2 | 13 | 15 |
| [자료 검색과 적용](README.checks.md#src) | 10 | 0 | 0 | 10 | 10 |
| [표지 편집](README.checks.md#art) | 14 | 0 | 0 | 14 | 14 |
| [파일 도구](README.checks.md#tools) | 18 | 0 | 0 | 18 | 18 |
| [텍본 정리기](README.checks.md#txt) | 12 | 0 | 0 | 12 | 12 |
| [EPUB 제작](README.checks.md#write) | 30 | 0 | 0 | 30 | 30 |
| [문서 뷰어](README.checks.md#read) | 2 | 8 | 8 | 2 | 18 |
| [만화·PDF](README.checks.md#comic) | 2 | 4 | 4 | 2 | 10 |
| [오디오북·낭독](README.checks.md#sound) | 3 | 0 | 10 | 3 | 13 |
| [공유와 기기 연결](README.checks.md#share) | 16 | 0 | 0 | 16 | 16 |
| [환경설정](README.checks.md#pref) | 24 | 0 | 5 | 24 | 29 |
| [업데이트와 도움말](README.checks.md#rel) | 9 | 0 | 2 | 9 | 11 |
| **전체** | **227** | **41** | **106** | **226** | **373** |

## 공유 저장소 검증

- [일반 실행과 복구 절차](../../README.md#같은-서재-사용과-복구) · [복구 사본 검사](../../tests/catalog.rs) · [공유 DB 검사](../../src/shared/tests.rs) · [기존 코드와 상호 검증](../../scripts/check-interop.mjs)
- 확인된 복구 사본을 남긴 뒤 기존 앱의 DB를 엽니다. 브라우저 저장소의 기존 문서 주석은 Rust로 가져옵니다. Rust에서 작성한 새 문서 주석은 전용 프로필에 저장합니다.
- 기존 앱의 DB 모듈과 Rust GPUI 창이 같은 임시 서재에 접속해 PDF 이어 읽기, EPUB 완독, 서지와 평점, 컬렉션과 읽고 싶은 책, 이력 변경을 양방향으로 확인했습니다. 개인 서재의 쓰기 검증은 분리된 복사본에서 수행했습니다.
