# BookManager

[프로젝트 페이지](https://dongkkase.github.io/BookManager/) · [기존 배포판 다운로드](https://github.com/dongkkase/BookManager/releases/latest) · [기존 사용 설명서](https://github.com/dongkkase/BookManager/wiki) · [Discord](https://discord.gg/DRVUbPewaV)

**저장소 루트에서 실행되는 앱은 Rust와 GPUI로 만든 BookManager 개발판입니다.** 대시보드, 서재, 독립 뷰어 창과 오디오북 재생기를 네이티브로 구현했습니다. 책을 표시할 때 Electron, WebKit, PDF.js를 로드하지 않습니다. 공개 배포판과 자동 업데이트 정보는 별도로 관리합니다.

기존 Electron 개편판은 [backup/legacy2](backup/legacy2/README.md)에 보관했습니다. 두 앱은 같은 책 파일을 열 수 있습니다. Rust 앱은 별도의 서재 사본과 독서 기록을 사용합니다.

## 시작하기

macOS에서 Xcode Command Line Tools와 [rustup](https://rustup.rs/)을 준비합니다. [rust-toolchain.toml](rust-toolchain.toml)은 Rust 1.100.1, [Cargo.lock](Cargo.lock)은 GPUI 0.3.0을 포함한 의존성 버전을 고정합니다. 첫 빌드는 도구와 패키지 다운로드, 컴파일에 시간이 걸립니다.

```sh
cargo run --release --locked
```

Node.js와 npm이 있으면 저장소 루트에서 아래 단축 명령을 쓸 수 있습니다. Rust 앱만 사용할 때 루트에서 `npm install`을 실행할 필요가 없습니다.

| 목적 | 명령 |
| --- | --- |
| Rust 기본 앱 | `npm run dev`, `npm start` 또는 `npm run electron:dev` |
| 가상 서재로 화면 체험 | `npm run demo` |
| 예제 폴더 열기 | `npm run dev -- --folder examples/books` |
| 책 한 권 열기 | `npm run dev -- --open "examples/books/01 Coast.pdf"` |
| 가져온 서재로 시작 | `npm run dev -- --snapshot` |
| 서재 사본의 집계 확인 | `npm run library:check` |
| 사본에 등록된 파일의 경로와 크기 확인 | `npm run library:verify` |
| 누락 권·화 후보 수 확인 | `npm run library:check -- --check-volumes` |
| 기존 앱에서 최신 서재 다시 가져오기 | `npm run library:import` |
| 기존 문서 책갈피·강조 개수만 확인 | `npm run annotations:check` |
| 기존 문서 책갈피·강조를 현재 사본에 추가 | `npm run annotations:import` |
| 기존 Electron 개편판 | `npm run electron:dev:legacy2` |
| 이전 3.20.0 로컬 보관본 | `npm run electron:dev:legacy` |

`legacy2`는 첫 실행 때 필요한 패키지가 없으면 `backup/legacy2` 안에서 설치합니다. 설치가 중단됐거나 Node 버전을 바꿨다면 `npm run legacy2:install`로 해당 폴더의 의존성을 다시 설치합니다. `legacy` 명령은 예전의 로컬 보관본이 있는 환경에서만 동작합니다. Electron 두 버전은 기존 데이터를 공유하므로 같은 파일을 양쪽에서 동시에 처리하지 마세요.

## 읽기와 듣기

- 서재 폴더나 책을 창에 끌어 놓으세요. `⌘O`는 로컬 폴더를 추가하고 `⇧⌘O`는 파일 하나를 엽니다. 라이브러리 메뉴에서 가져온 서재와 로컬 서재를 오갈 수 있습니다. 로컬 서재에서 폴더 연결을 해제해도 실제 파일은 남습니다.
- 로컬 폴더에서는 화면에 보이는 책부터 미리보기를 만듭니다. EPUB에 지정된 표지와 ZIP·CBZ의 표지 이미지를 우선 사용합니다. 별도 표지가 없는 EPUB은 4 MiB, PDF는 16 MiB까지 첫 쪽을 그립니다. 미리보기를 만들 수 없으면 제목과 형식을 표시합니다. 가져온 서재에서는 기존 표지 캐시를 사용합니다.
- 마지막으로 보던 폴더, 컬렉션이나 저자 화면은 가져온 서재와 로컬 서재에서 따로 기억합니다. 연결이 끊긴 로컬 폴더는 라이브러리 메뉴에 남습니다. 저장소를 다시 연결한 뒤 `F5`를 누르거나 ‘다시 연결’을 선택하세요. 등록을 지우려면 메뉴에서 해당 폴더의 ‘연결 해제’를 선택하세요.
- 대시보드에서 읽는 중인 책, 독서 기록, 최근 추가 도서와 추천을 확인합니다. `⌘F`로 검색하고 `1`, `2`, `3`으로 목록·타일·표지를 전환합니다. 초성 검색, 정렬, 그룹, 형식 필터와 다중 선택을 지원합니다.
- 서재에서 책과 폴더를 선택하고 우클릭하면 ‘읽고 싶은 책’이나 컬렉션에 한 번에 추가하거나 제외할 수 있습니다. 폴더와 그 안의 책은 따로 등록됩니다. ‘컬렉션 관리’에서 이름을 바꾸거나 직접 만든 목록을 삭제할 수 있습니다. 기존 앱에서 가져온 컬렉션은 최근에 가져온 상태로 복원할 수 있습니다. 파일과 독서 기록은 그대로 남습니다.
- 가져온 서재의 상세 패널에는 DB에 저장된 책 설명과 태그, 시리즈 번호, 발행일, ISBN, 평점 등이 표시됩니다. 로컬 폴더에서도 주간 독서 시간, 달력, 월간 목표와 완독 목록을 확인할 수 있습니다.
- 책을 우클릭해 ‘도서 정보 편집’을 열면 제목, 저자, 장르, 출판사와 10점 만점 평점을 바꿀 수 있습니다. `Tab`으로 입력란을 이동하고 `Enter`로 저장합니다. 평점은 소수 첫째 자리까지 지원하며 비우면 해제됩니다. ‘원래 값 불러오기’ 후 저장하면 변경을 취소합니다. 수정한 항목만 새 앱에 따로 저장하므로 나중에 다시 가져와도 다른 항목은 최신 값으로 갱신됩니다.
- ‘누락 권수 확인’은 시리즈 정보와 파일명에서 권·화 및 합본 범위를 추정합니다. 처음과 마지막 번호 사이만 확인하며 차이가 150 이상인 시리즈는 제외합니다. 목록을 복사하거나 항목을 더블클릭해 해당 폴더를 열 수 있습니다.
- ‘전체 메뉴’에서 현재 목록의 중복을 검사할 수 있습니다. 대시보드에서는 전체 도서가 대상입니다. 책을 여러 권 선택하고 우클릭하면 선택 도서만 검사합니다. 비교할 라이브러리를 고르면 해당 폴더의 현재 파일명에서 숫자가 일치하고 제목 유사도가 70% 이상인 후보를 찾습니다. 내용이 같은지는 직접 확인하세요. 파일 위치 열기와 경로 복사를 지원하며 원본을 바꾸지 않습니다.
- [PDF](src/reader/pdf.rs)는 Hayro로 그립니다. [EPUB](src/reader/epub)은 XHTML·CSS와 내장 글꼴을 해석하고 Rustybuzz와 Swash로 글자를 배치합니다. 원본 스타일과 글꼴·줄 간격을 조절하는 보기 사이를 전환할 수 있습니다.
- PDF와 EPUB은 1 GiB까지 열 수 있습니다. [문서 읽기](src/lib.rs)에서 연 시점의 내용을 메모리에 복사하므로 읽는 도중 원본이 바뀌거나 NAS 연결이 끊겨도 이미 연 문서를 계속 읽을 수 있습니다. macOS에서는 1 MiB 이상인 PDF·EPUB의 원본 바이트를 별도 메모리에 두고 뷰어가 사용을 마치면 운영체제에 반환합니다.
- [만화](src/reader/comic.rs)는 CBZ·ZIP·7z·CB7의 그림을 자연순으로 읽습니다. 압축을 디스크에 모두 풀지 않습니다. 그림 없이 텍스트만 들어 있는 압축 자료는 여러 장을 이어 읽습니다. [텍스트](src/reader/epub/plain.rs)는 UTF-8, BOM이 있는 UTF-16과 한글 완성형을 읽습니다.
- 뷰어에서 `1`, `2`, `3`은 한 쪽·두 쪽·스크롤 보기입니다. 화살표와 드래그로 페이지를 넘기고 `P`로 책장 효과를 전환합니다. `B`는 책갈피, 선택 후 `H`는 강조, `S`는 설정, `?`는 도움말입니다. 화면 설정의 동작 줄이기는 대시보드와 뷰어에 함께 적용됩니다.
- [오디오북](src/audio.rs)은 MP3·M4A·M4B·FLAC·WAV 등의 지원 코덱을 스트리밍합니다. 하단에서 재생을 누른 뒤 15초 이동, 배속, 음량, 책갈피와 이어듣기를 사용할 수 있습니다.
- ‘주석’에서 저장한 문장을 검색하고 더블클릭해 해당 위치로 이동합니다. 우클릭하면 문장을 복사하거나 책 정보를 열 수 있습니다.

## 데이터 이전과 복구

macOS의 기본 원본은 `~/Library/Application Support/BookManager/BookManagerData`입니다. 첫 실행에 원본이 있으면 [가져오기](src/import.rs)가 DB와 WAL을 복사하고 사본에서 무결성을 확인합니다. 복사하는 중에 원본이 바뀌면 기존 연결을 유지합니다. 원본 앱의 쓰기 작업이 끝나면 다시 가져오세요. 필요한 서재 경로와 표시 설정만 설정 파일에서 옮기며 API 키는 가져오지 않습니다.

새 앱의 기본 폴더는 `~/Library/Application Support/BookManager Rust`입니다. Windows에서는 `%LOCALAPPDATA%\BookManager Rust`를 사용합니다.

| 파일 | 용도 |
| --- | --- |
| `current`, `snapshot-*/` | 현재 연결 정보와 시점별 서재 사본. 이전 사본을 유지하므로 다시 가져올 때 여유 공간이 필요합니다. |
| `Reader.sqlite` | 읽던 위치, 책갈피, 강조, 뷰어 설정, 독서 시간과 오디오 재생 위치. 기존 Rust 비교판의 기록이 있고 새 기록이 없으면 최초 가져오기 때 복사합니다. |
| `Reader.pre-annotations.sqlite` | 기존 앱의 주석을 처음 가져오기 직전의 Rust 독서 기록 백업 |
| `Catalog.sqlite` | 편집한 도서 정보, 컬렉션과 읽고 싶은 책·폴더의 변경 사항. 현재 서재에 없는 경로도 보관하므로 다시 연결하면 복원됩니다. |
| `workspace.json` | 화면 설정, 서재별 마지막 위치, 로컬 폴더 연결, 즐겨찾기, 검색어, 월간 목표 |

- **원본 책과 표지 캐시는 등록된 위치에서 읽습니다.** 외장 드라이브나 NAS가 연결되어 있어야 합니다. Rust 앱의 기록은 Electron과 자동 동기화되지 않습니다. 원본 서재 변경은 다시 가져오기로 반영합니다. `F5`는 현재 사본을 다시 읽거나 로컬 폴더를 다시 스캔합니다.
- 등록된 파일을 찾지 못하면 상위 폴더부터 한 단계씩 유니코드 조합 방식만 다른 이름을 찾습니다. 각 단계에서 한 개만 일치할 때 열며, 원본의 이름과 독서 기록에 쓰는 경로를 유지합니다. 대소문자, 띄어쓰기나 권수가 다른 파일은 자동으로 연결하지 않습니다.
- Rust 앱에서 계속 읽으려면 앱을 완전히 종료한 뒤 전용 폴더 전체를 백업하세요. 기존 앱으로 돌아갈 때는 `npm run electron:dev:legacy2`를 실행하면 됩니다. 사본을 원본 DB 위에 복사하지 마세요.
- 별도 경로가 필요하면 `BM_LEGACY_DATA`에 기존 `config.json`과 `library.db`가 있는 폴더, `BM_NATIVE_PROFILE`에 다른 절대 경로의 전용 폴더를 지정합니다. macOS의 전용 폴더 권한은 소유자 전용이어야 합니다. 새 프로필 경로만 지정한 경우 원본을 자동 탐색하지 않습니다.
- 기존 EPUB 진행률을 처음 가져올 때는 원래 위치와 차이가 생길 수 있습니다. Rust 앱에서 다시 저장한 위치는 본문 기준으로 복원합니다. 암호화된 문서, 일부 코덱, RAR·CBR과 복잡한 EPUB 고정 레이아웃에는 제한이 있습니다.

### 서재 파일 연결 검사

외장 드라이브와 NAS를 연결한 뒤 **전체 메뉴 → 서재 파일 연결 검사 → 검사 시작**을 선택하세요. 현재 서재에 등록된 경로와 파일 크기를 확인합니다. 폴더나 파일이 없거나 크기가 달라진 책, 접근할 수 없는 항목, 유니코드 표기만 다른 항목을 구분합니다.

- 경로를 찾지 못한 책은 다른 서재에 상대 경로와 실제 크기가 일치하는 파일이 한 개 있을 때만 후보로 표시합니다. 검사 후 책을 우클릭하고 ‘다른 서재의 일치 후보 보기’를 선택해 확인하세요. 자동으로 연결하거나 지우지 않습니다.
- ‘목록에서 검색’을 누르면 해당 결과만 모아 제목 검색, 정렬과 형식 필터를 사용할 수 있습니다. 다른 서재 후보 목록에는 발견한 쪽의 책이 표시됩니다. 서재를 다시 불러오면 검사 결과가 초기화됩니다.
- 검사는 수동으로 시작하며 원본과 DB를 수정하지 않습니다. `npm run library:verify`는 가져온 사본을 대상으로 실행하며 파일명과 경로를 제외한 집계만 출력합니다. `missing_folder`와 `candidate`는 `missing`에 포함된 값이며, `normalized`는 이름 표기 차이로 찾은 파일 수입니다.

### 기존 문서의 책갈피와 강조

서재 DB와 별도로 저장되는 기록입니다. 뷰어 창을 닫고 **주석 → 주석 가져오기**에서 도서와 기록 수를 확인한 뒤 ‘새 주석만 가져오기’를 누르세요. 화면에서는 현재 서재, 위의 npm 명령에서는 가져온 서재 사본을 대상으로 합니다.

- [가져오기 코드](src/reader/legacy.rs)는 기존 앱의 Local Storage를 메모리에 복사하고 BookManager의 책갈피와 강조 키만 조회합니다. 등록된 PDF, EPUB, 텍스트와 만화의 기록만 처리합니다. 다른 프로필은 `BM_LEGACY_ANNOTATIONS`에 기존 BookManager의 `Local Storage/leveldb` 절대 경로를 지정해야 합니다.
- 새 항목은 전용 `Reader.sqlite`에 추가합니다. 원본 앱의 변경과 삭제는 자동 동기화하지 않습니다. 같은 항목을 다시 가져와도 중복되거나 Rust 앱에서 지운 기록이 되살아나지 않습니다.
- EPUB과 텍스트는 처음 열 때 [본문에서 저장 문장 찾기](src/reader/relocate.rs)를 수행합니다. 같은 문장이 반복되거나 본문이 바뀌면 정확도가 떨어질 수 있습니다. 문장을 찾지 못하면 저장된 쪽 번호를 기준으로 엽니다.

## 빌드와 검증

```sh
npm run build
npm test
npm run lint
npm run test:desktop
npm run build:mac
```

- `npm run build`는 `target/release/bookmanager-native`를 만듭니다. macOS에서는 `npm run build:mac` 또는 `bash build-mac.sh`가 `dist/BookManager.app`을 만들고 로컬 서명, 번들 정보와 링크된 프레임워크를 검사합니다. 공개 배포 전에는 별도의 서명과 공증이 필요합니다.
- `npm test`는 생성한 테스트 자료와 예제 책으로 수행합니다. `npm run test:desktop`에는 그래픽 세션이 필요합니다. 별도 임시 프로필에서 대시보드, 서재 탐색과 실제 뷰어 창을 검증합니다. 기존 앱 테스트는 `npm run legacy2:test`, 웹 빌드는 `npm run legacy2:build`입니다.
- Windows 배포 빌드는 Windows 호스트, Visual Studio C++ 빌드 도구와 `fxc.exe`가 포함된 Windows SDK가 필요합니다. 현재 실행 검증의 기준은 macOS입니다. 다른 운영체제에서 Windows 대상 `cargo check`를 통과해도 Direct3D 화면과 음성·입력은 Windows에서 확인해야 합니다.
- `layout-audit` 기능으로 빌드하는 `epub_layout` 예제는 macOS 전용 비교 도구입니다. 소유자만 접근하는 임시 폴더에서 실행하세요. 기본 뷰어에는 이 도구가 필요하지 않습니다.

## 전환 범위

[기존 앱과의 비교](plans/native/README.md)에서 [기능·UX 373개](plans/native/README.checks.md)와 [화면 143개](plans/native/README.screens.md)의 지원 범위, 기존 앱 진입 경로와 남은 차이를 확인할 수 있습니다.

기본 앱은 한국어 UI로 서재 탐색과 열람을 제공합니다. 파일 일괄 편집, EPUB 제작·최적화, 메타데이터 외부 조회·원본 쓰기, 기기 간 공유 서버와 기존 자동 업데이트는 [Electron 개편판](backup/legacy2)에서 이용하세요. [프로젝트 홈페이지](docs)와 [배포 버전 정보](version.json)는 기존 공개판을 유지합니다.

[MIT 라이선스](LICENSE) · [Rust 구성 요소 고지](THIRD_PARTY_NOTICES.md) · [Electron 구성 요소 고지](backup/legacy2/THIRD_PARTY_NOTICES.md)
