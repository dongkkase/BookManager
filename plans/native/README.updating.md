# Rust 앱의 업데이트와 배포 파일

## 이용자 확인

- **업데이트** 탭의 버전을 누르면 새 정식 버전이 있을 때 설치 여부를 묻습니다. 숫자 단위로 비교하며 초안과 사전 공개본은 건너뜁니다. 새 목록을 확인하지 못했거나 새 버전이 없을 때는 GitHub 배포 페이지를 열지 묻습니다.
- 기본 선택은 **나중에**입니다. Tab과 Shift+Tab으로 닫기, 나중에, 다운로드 및 설치 사이를 이동합니다. 방향키로 선택이 바뀌지 않으며 Esc로 취소합니다. 승인 전까지 설치 파일을 받지 않습니다. 목록이 새로 고쳐지면 버전, 태그, 첨부 파일과 해시를 다시 대조합니다.
- 다운로드를 시작하면 준비 안내와 진행 막대를 표시합니다. 중단 버튼이 없고 Esc를 눌러도 다운로드와 검증을 계속합니다. 동작 줄이기를 켜면 막대를 숨깁니다. 하단의 버전 표시가 **업데이트 다운로드 중...**으로 바뀌며 왼쪽에는 기존 서재 정보가 남습니다. 서명, 압축 해제, 앱 식별 검사와 정상 종료를 모두 통과해야 교체를 시작합니다.
- 배포 페이지를 열 수 없으면 확인 창에 오류가 표시됩니다. 같은 버튼으로 다시 시도하거나 창을 닫을 수 있습니다.
- 설치 준비가 끝나면 앱 종료 후 업데이트가 진행된다는 안내가 표시됩니다. 다른 작업이 끝나기를 기다리는 동안에는 준비한 파일을 유지합니다. 종료를 취소하거나 대기 시간이 초과되면 설치도 취소합니다.
- 개발판, 서명 키가 설정되지 않은 빌드, 다른 운영체제와 CPU용 패키지, 이전 Electron ZIP은 직접 설치할 수 없습니다. 사용자가 선택한 지원 페이지 외에 별도 업로드나 문의 전송은 없습니다.

## 최신 ZIP과 자동 업데이트용 파일

- `npm run build:mac`은 `dist/releases/bookmanager-mac.zip`, `npm run build:win`은 `dist/releases/BookManager-win.zip`을 갱신합니다. `npm run build:all`은 두 파일을 함께 갱신합니다.
- [배포 파일 저장 단계](../../scripts/release-output.mjs)에서 모든 대상의 서명과 압축 해제 검사를 통과한 ZIP을 복사하고 SHA-256을 대조한 뒤 고정 경로의 파일을 교체합니다. 최신 ZIP과 버전별 원본은 독립된 파일입니다.
- 자동 업데이트는 원본 ZIP의 파일명까지 검증합니다. GitHub 릴리스에는 `dist/releases/<버전>-<UTC 시각>/`에 저장된 [플랫폼별 원본 ZIP과 서명](#수동-패키징과-업데이트-규격)을 사용하세요. 최신 ZIP은 직접 전달하거나 압축을 풀어 사용할 수 있습니다.

## 앱 아이콘 갱신

[홈페이지 로고](../../docs/home/mark.svg)가 앱과 웹의 원본입니다. Rust 앱은 시작 화면과 상단 버튼, 업데이트 탭, 종료 창과 동작 줄이기 화면에서 이 SVG를 직접 그립니다.

- 로고를 바꾼 뒤 `cargo run --release --locked --example app_icons`를 실행하면 [아이콘 생성기](../../examples/app_icons.rs)가 macOS 앱과 메뉴 막대, Windows 실행 파일과 알림 영역, 웹과 Electron용 아이콘을 갱신합니다.
- `cargo run --release --locked --example app_icons -- --check`는 파일을 쓰지 않고 원본과 일치하는지 검사합니다. macOS 메뉴 막대는 시스템 색상에 맞춰 단색으로 표시합니다.

## Mac만 빌드

```sh
npm run build:mac
```

- Apple Silicon과 Intel을 지원하는 Universal 앱을 만들고 Developer ID로 서명한 뒤 [Apple 공증](#apple-공증-설정)을 받습니다. Windows용 Rust 표준 라이브러리와 LLVM-MinGW는 설치하지 않습니다. `npm run build:mac -- --check`로 앱을 제출하지 않고 준비 상태를 확인할 수 있습니다.
- 공증 티켓과 Gatekeeper 검사까지 통과한 결과의 원본은 버전별 폴더에 `BookManager-native-mac-universal.zip`, `BookManager-native-mac-universal.zip.sig`, `SHA256SUMS`로 저장합니다.
- 로컬 테스트에는 `npm run build:mac:local`을 사용하세요. 기존처럼 `dist/BookManager.app`에 임시 서명한 앱을 만들고, Apple 공증과 배포 ZIP 생성을 건너뜁니다.

## Mac에서 Windows만 빌드

```sh
npm run build:win
```

- Node.js와 npm, rustup, Mac의 명령줄 개발 도구가 필요합니다. 처음 실행할 때 Windows x64용 Rust 표준 라이브러리와 LLVM-MinGW가 없으면 설치합니다. `npm run build:win -- --check`로 설치나 키 생성 없이 준비 상태를 확인할 수 있습니다.
- 통합 빌드와 같은 웹 서재, Windows 실행 파일 생성기와 [업데이트 키](#키-보관과-설정)를 사용합니다. Mac 앱과 다른 Mac CPU용 빌드 대상, Developer ID 인증서와 Apple 공증 프로필은 필요하지 않습니다.
- Windows EXE에 인증서 서명을 하지 않습니다. ZIP에 업데이트 서명을 적용한 뒤 서명과 압축을 푼 실행 파일을 검증합니다. 성공하면 `dist/releases/<버전>-<UTC 시각>/`에 `BookManager-native-win-x64.zip`, `BookManager-native-win-x64.zip.sig`, `SHA256SUMS` 세 파일만 저장합니다. 이전 배포 폴더는 유지하고 GitHub에 자동으로 업로드하지 않습니다.

## Mac에서 두 플랫폼 빌드

프로젝트 최상위 폴더에서 Node.js와 npm, rustup 및 Xcode의 `notarytool`과 `stapler`를 사용할 수 있어야 합니다. 아래 두 명령 중 실제 빌드에는 두 번째만 필요합니다.

```sh
npm run build:all -- --check
npm run build:all
```

- 첫 명령은 버전, Mac 도구, 키체인 인증서, Apple 공증 인증, 업데이트 키와 Windows 도구를 확인합니다. Apple 서비스에 연결하지만 앱을 제출하거나 인증 정보를 새로 등록하지 않습니다. 개인 키 생성, Windows 도구 설치와 서명은 실제 빌드에서 진행합니다.
- [통합 빌드](../../scripts/build-all.mjs)는 Mac용 Universal 앱과 Windows x64 실행 파일을 만듭니다. 처음에는 rustup으로 현재 Mac에 없는 macOS 대상과 [Windows GNU LLVM 대상](https://doc.rust-lang.org/rustc/platform-support/windows-gnullvm.html)을 추가하고 [LLVM-MinGW](https://github.com/mstorsjo/llvm-mingw/releases/tag/20261215)를 내려받아 SHA-256을 확인한 뒤 프로젝트의 `.cache`에 풉니다. 웹 서재 빌드에 필요한 기존 앱의 패키지는 없을 때만 설치합니다.
- Mac은 Apple Silicon과 Intel용 실행 파일을 `lipo`로 합칩니다. 키체인에서 유효한 **Developer ID Application**을 한 개 찾아 런타임 보호와 [보안 타임스탬프](https://developer.apple.com/documentation/technotes/tn3161-inside-code-signing-certificates)를 적용합니다. 인증서가 없거나 서명이 실패하면 빌드를 중단합니다.
- Windows용 `BookManager.exe`에는 아이콘, 버전과 웹 서재를 포함합니다. 실행 파일에 Authenticode 인증서 서명은 하지 않습니다. Mac에서 실행 파일의 형식, CPU, 그래픽 앱 여부, 리소스와 배포 버전·공개 키를 확인합니다. [Windows의 셰이더 처리](../../third_party/README.md#변경-지점)는 일반 Windows 호스트에서 빌드할 때와 다릅니다.
- Mac Universal 빌드는 두 CPU 모두 `BookManager-native-mac-universal.zip`을 업데이트 파일로 사용합니다. 기존 단일 CPU 빌드에서는 CPU별 파일명을 유지합니다.
- 두 ZIP은 같은 Ed25519 업데이트 키로 서명합니다. 서명을 별도로 검증하고, 압축을 해제해 Mac 앱의 서명과 Windows 실행 파일의 SHA-256을 다시 확인합니다. 둘 다 통과하면 `dist/releases/<버전>-<UTC 시각>/`에 ZIP 2개, `.sig` 2개와 `SHA256SUMS`를 남깁니다. 다시 빌드해도 이전 버전별 폴더는 그대로 유지합니다.
- [공증 단계](../../scripts/release-notary.mjs)에서 서명한 Mac 앱만 별도 ZIP에 담아 Apple에 제출합니다. `Accepted` 승인을 받으면 앱에 티켓을 붙이고 검증합니다. 티켓 발급이 지연되면 같은 제출 건에서 티켓 부착을 다시 시도합니다. 최종 ZIP을 풀어 두 CPU의 서명과 공증 티켓, Gatekeeper를 확인합니다. 실패하면 이번 결과를 저장하지 않고 이전 배포본을 유지합니다.
- GitHub 배포 파일은 따로 업로드하세요. Windows는 실제 기기에서 실행을 확인하세요. ZIP을 수정하면 기존 `.sig`와 일치하지 않으므로 앱 파일을 변경했다면 다시 빌드하세요.

### Apple 공증 설정

Developer ID로 앱에 서명하는 절차와 Apple 공증 서비스 인증은 별개입니다. [Apple 공증 절차](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow)에 따라 공증 인증 정보는 Mac 키체인에 한 번만 등록합니다.

1. Mac 터미널에서 `npm run build:mac` 또는 `npm run build:all`을 실행합니다. 기본 프로필 `BookManager`가 없으면 Apple 도구가 등록을 시작합니다. 먼저 등록하거나 갱신하려면 `xcrun notarytool store-credentials "BookManager"`를 실행합니다.
2. Apple 계정을 사용할 때는 API 키 경로를 Enter로 건너뜁니다. 배포할 팀에 속한 [개발자 계정](https://developer.apple.com/account/)의 이메일, 해당 계정에서 발급한 [앱 전용 암호](https://support.apple.com/ko-kr/102654), 팀 ID를 순서대로 입력합니다. 팀 ID는 `security find-identity -v -p codesigning` 결과 중 배포에 쓰는 `Developer ID Application` 이름 끝의 괄호 안 10자리입니다. App Store Connect API 키를 사용할 경우 키 파일은 저장소 밖에 보관합니다.
3. 등록을 마치면 이후에는 해당 배포 명령만 실행합니다. 기존 키체인 프로필은 아래 환경 변수로 선택할 수 있습니다. 직접 입력할 수 없는 환경에서는 미리 프로필을 등록하세요. 인증이 실패하면 공증 없이 배포 파일을 만들지 않습니다.

등록 중 `401 Invalid credentials`가 나오면 [Apple 계정](https://account.apple.com/)의 **로그인 및 보안 → 앱 암호**에서 새 앱 전용 암호를 생성하고 다시 등록하세요. 입력할 때는 터미널에 암호가 표시되지 않습니다. 계정의 일반 암호나 6자리 확인 코드는 사용할 수 없습니다. 앱 암호를 생성하려면 이중 인증이 필요합니다. Apple 계정 기본 암호를 변경하거나 재설정하면 기존 앱 암호는 무효화됩니다. 개발자 계정에서 같은 팀에 속해 있는지도 확인하세요.

비밀번호와 API 키 내용은 소스, 명령행 인수, `.env`와 빌드 로그에 넣지 마세요. 빌드는 키체인 참조만 사용합니다. 공증이 거절되면 Apple 도구의 `notarytool log`로 제출 번호에 대한 진단을 로컬에서 확인하세요. 공개 전송할 때는 계정과 파일 경로 등 개인 정보를 지우세요.

### 키 보관과 설정

Mac 코드 서명과 ZIP 업데이트 서명은 서로 다른 키를 사용합니다. Mac 개인 키는 키체인에서 사용합니다. 서명된 앱에는 배포자 확인에 필요한 공개 인증서 정보가 포함됩니다. 인증서 파일이나 개인 키를 Git에 추가하지 마세요.

새 배포 환경에서는 최초 빌드가 `~/Library/Application Support/BookManager Signing/`에 `update.pk8`과 대조용 `update.pk8.pub`를 만듭니다. **이 폴더를 본인만 접근할 수 있는 위치에 백업하고 다른 Mac에서는 첫 빌드 전에 복원하세요.** 서명에 사용했던 개인 키가 없으면 이미 배포한 앱이 새 업데이트를 검증할 수 없습니다. 대조용 파일만 남았거나 서로 맞지 않는 경우 빌드를 중단합니다.

| 필요한 경우에만 설정하는 환경 변수 | 값 |
| --- | --- |
| `APPLE_KEYCHAIN_PROFILE` | 기존 공증 프로필 이름. 기본값은 `BookManager`입니다. |
| `APPLE_KEYCHAIN` | 별도 파일 키체인을 사용하는 경우에만 지정하는 저장소 밖의 절대 경로 |
| `BOOKMANAGER_MAC_SIGN_IDENTITY` | Developer ID Application이 여러 개일 때 사용할 인증서의 SHA-1 지문 또는 키체인의 정확한 이름 |
| `BOOKMANAGER_UPDATE_KEY_FILE` | 이미 사용하는 Ed25519 PKCS#8 DER 개인 키의 절대 경로. 저장소 밖의 본인 소유 일반 파일로 권한은 `600`을 권장합니다. 경로를 지정하면 자동으로 새 키를 만들지 않습니다. |
| `BOOKMANAGER_UPDATE_PUBLIC_KEY` | 이전에 배포한 앱과의 일치 여부를 확인할 64자리 공개 키. 세 배포 명령은 모두 개인 키에서 이 값을 계산합니다. 미리 설정한 값과 다르면 중단합니다. |
| `BOOKMANAGER_LLVM_MINGW` | 별도로 설치한 도구 폴더의 절대 경로. 하위에 `bin/x86_64-w64-mingw32-clang` 등이 있어야 합니다. |

서명 키 내용이나 인증서 비밀번호는 명령줄에 넣지 않습니다. `npm run test:build`로 인증서 선택, 키 재사용·보호, 공증 실패 처리와 변경한 ZIP의 거부 동작을 검사할 수 있습니다.

## 수동 패키징과 업데이트 규격

설치 파일은 [GitHub 릴리스 자산](https://docs.github.com/en/rest/releases/assets)에 올리는 ZIP과 같은 이름의 `.sig` 두 개입니다. [릴리스 목록](https://docs.github.com/en/rest/releases/releases)에서 받은 태그, 파일명, 다운로드 URL, 길이와 SHA-256을 검증합니다. 사용자 서재와 설정은 ZIP에 포함하지 않습니다.

| 대상 | ZIP | 설치 대상 |
| --- | --- | --- |
| macOS Universal (통합 빌드) | `BookManager-native-mac-universal.zip` | `BookManager.app` |
| macOS Apple Silicon | `BookManager-native-mac-arm64.zip` | `BookManager.app` |
| macOS Intel | `BookManager-native-mac-x64.zip` | `BookManager.app` |
| Windows x64 | `BookManager-native-win-x64.zip` | `BookManager.exe` |
| Windows ARM64 | `BookManager-native-win-arm64.zip` | `BookManager.exe` |

파일명은 실행 중인 빌드와 일치해야 합니다. 표는 검증기가 인식하는 파일명입니다. 실제 배포 지원 여부는 각 플랫폼에서 빌드·실행 검증 후 결정합니다.

1. 관리 중인 Ed25519 배포 키를 사용합니다. 개인 키는 저장소와 앱 외부에서만 관리합니다. 배포용 프로그램은 [ring의 Ed25519 API](https://docs.rs/ring/latest/ring/signature/struct.Ed25519KeyPair.html)를 사용해 표준 입력으로 PKCS#8 DER를 읽습니다. 공개 키를 바꿀 경우 기존 앱에서 새 서명을 검증할 수 없으므로 미리 배포 계획을 세웁니다.
2. 배포 환경에서 `cargo run --release --locked --example package_update -- --public-key`에 키를 표준 입력으로 전달합니다. 결과인 64자리 공개 키만 `BOOKMANAGER_UPDATE_PUBLIC_KEY` 환경 변수로 지정하고, 앱과 패키지 생성기를 모두 다시 빌드합니다. 이 값을 지정하지 않은 일반 로컬 빌드는 직접 설치를 거부합니다.
3. 같은 버전과 CPU로 빌드한 앱을 준비합니다. macOS에서는 앱 식별자 `com.bookmanager.native`, 정식 앱 이름, 버전과 [코드 서명](https://developer.apple.com/library/archive/technotes/tn2206/_index.html)을 확인합니다. 수동으로 로컬 Mac 빌드를 패키징할 때는 배포자의 서명·공증을 별도로 처리합니다.
4. 신뢰하는 빌드 결과에만 `cargo run --release --locked --example package_update -- APP OUTPUT_DIR`를 실행합니다. 개인 키를 표준 입력으로 전달하고 `APP`은 위 표의 앱 경로, `OUTPUT_DIR`은 비어 있는 출력 폴더로 바꿉니다. 생성기는 해당 실행 파일의 `--version --update-format` 결과로 빌드 정보를 대조합니다. 기존 ZIP과 서명은 덮어쓰지 않습니다.
5. ZIP과 64바이트 서명을 함께 준비합니다. 서명 대상은 `src/work/update/format.rs`의 버전, 정식 ZIP 이름, 바이트 길이와 해시를 포함하는 메시지입니다. GitHub에서 변경하지 않은 파일의 다이제스트가 일치해야 합니다. 버전 태그에는 영문자·숫자와 점, 밑줄, 하이픈만 씁니다. 기존 Electron의 배포 파일명을 재사용하지 않습니다.

## 실패와 복구

- 같은 볼륨에 전용 임시 폴더를 만든 뒤 현재 실행 파일의 복사본이 서명과 ZIP을 다시 확인합니다. 압축 내부 경로는 허용 목록으로 제한하고 링크, 중복, 용량 초과, 잘못된 버전과 다른 플랫폼을 차단합니다.
- 앱에서 편집기 종료와 저장, 서버·오디오 종료를 확인한 뒤 교체를 요청합니다. 도우미는 원래 프로세스가 실제로 종료될 때까지 기다립니다. [Windows 대기 API](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-waitforsingleobject)와 macOS의 부모 프로세스 변경을 사용합니다.
- macOS에서는 같은 볼륨의 두 앱을 `renamex_np(RENAME_SWAP)`으로 맞바꾸고 Windows에서는 [ReplaceFileW](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew)로 교체합니다. 이전 앱은 앱 옆 `.bookmanager-update-…` 안의 `ready/BookManager.app` 또는 `previous.exe`에 남습니다. 새 프로세스를 시작하지 못하면 이전 앱으로 복귀를 시도합니다. 시작한 프로세스 내부의 이후 오류까지 자동 복구하지는 않습니다.
- 작업 중단·종료 취소는 교체 승인을 해제합니다. 검사가 실패하면 기존 앱을 계속 쓰고 오류 안내에 따라 다시 확인합니다. 기동 후 교체 자체가 실패하면 전용 폴더의 `result.txt`에서 원인을 확인할 수 있습니다. 원본 서재, 읽기 기록과 프로필은 교체 대상에 포함하지 않습니다.

## 검사

`cargo test --release --locked --bin bookmanager-native work::update`는 임시 키, 메모리 ZIP, 임시 텍스트 파일로 서명, 용량, 경로, 버전, 교체와 복귀를 확인합니다. `npm run test:desktop`의 버전 대화상자 검사는 네트워크와 설치를 차단한 별도 빌드에서 실행합니다. 실제 업데이트를 배포하려면 별도 시험 기기에서 새 앱의 설치와 재실행도 확인합니다.
