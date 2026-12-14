# 오류 보고와 기능 사용 통계

BookManager는 Sentry에 제한된 JavaScript 오류 정보를, PostHog에 메뉴·기능 사용 이벤트를 전송할 수 있습니다. 두 항목은 기본으로 켜져 있으며, 원하지 않으면 환경 설정에서 각각 끌 수 있습니다. 서비스 연결 설정이 있고 해당 사용 설정이 켜진 경우에 전송합니다. 이 문서는 코드의 동작과 운영 프로젝트의 연결·배포 설정을 설명합니다.

## 운영 프로젝트

- [Sentry 오류 목록](https://devmore.sentry.io/issues/?project=4512186958217296)
- [PostHog 프로젝트](https://us.posthog.com/project/642044)
- [PostHog 기능 사용 대시보드](https://us.posthog.com/project/642044/dashboard/2162649)

현재 개발 기기의 연결 값은 Git에서 제외되는 `.env.local`에 저장합니다. 이 파일은 다른 기기나 CI로 전달되지 않으므로, CI 빌드에는 아래 배포 설정의 세 환경 변수를 별도로 지정해야 합니다. 실제 사용자 통계는 연결 설정을 포함한 앱을 배포한 뒤 사용 통계 설정이 켜진 설치에서부터 쌓입니다.

연결 검증 이벤트에는 `0.0.0-telemetry-test` 버전을 사용합니다. 실제 사용량을 볼 때는 PostHog의 `app_version`에서 이 값을 제외하고, Sentry에서는 `development` 환경 또는 `bookmanager@0.0.0-telemetry-test` 릴리스를 구분합니다.

Sentry 프로젝트의 **Security & Privacy**에서는 아래 두 설정을 함께 적용합니다. 현재 운영 프로젝트에도 적용되어 있으며, 새 프로젝트로 옮길 때 다시 설정해야 합니다.

- **Prevent Storing of IP Addresses**를 켭니다.
- **Advanced Data Scrubbing**에 `[Remove] [Anything] from [$user.geo.**]` 규칙을 추가합니다.

앱에서 사용자 정보를 보내지 않아도 Sentry는 연결 IP로 위치를 추론할 수 있습니다. IP 저장 중지만으로 위치 정보가 제거되지는 않으므로 별도의 위치 제거 규칙이 필요합니다. 설정은 이후 수신한 이벤트에 적용되며 기존 이벤트를 소급 수정하지 않습니다. 운영 프로젝트의 새 `metadata-save` 테스트 이벤트에서 Geography 정보가 제거된 것을 상세 화면으로 확인했습니다. 새 프로젝트를 설정하거나 규칙을 바꾸면 새 이벤트의 IP와 국가·도시 등 위치 값을 다시 확인합니다. 관련 동작은 [Sentry 공식 저장소의 안내](https://github.com/getsentry/sentry/issues/92201)를 참고합니다.

## 사용 설정과 수집 범위

환경 설정 → 기본 설정 → 오류 보고 및 사용 통계에서 원하지 않는 항목의 체크를 해제하고 저장합니다. 설정 키는 `telemetry_error_reports`, `telemetry_usage_stats`이며, 설정이 없으면 기본값 `true`를 사용하고 기존에 저장된 `false`는 유지합니다. 실행 중 설정을 저장하면 재시작 없이 적용됩니다. 설정 파일 저장에 실패해도 명시적인 수집 중단 요청은 이번 실행에 즉시 적용하고, 화면에서 저장 실패와 재시도를 안내합니다. 재시작 후에도 유지하려면 설정 저장을 완료해야 합니다. 서비스가 연결되어 있지 않으면 설정 화면에 전송되지 않는 상태를 표시합니다.

| 구분 | 전송하는 정보 | 전송하지 않는 정보 |
| --- | --- | --- |
| Sentry | 허용된 오류 유형·오류 코드와 고정 설명, 전역 예외·Promise 거부 구분과 거부 값의 자료형, 허용된 브라우저 오류 분류·IPC 호출명, 실패 단계·외부 도구 종류·종료 코드·종료 시그널·시스템 호출 분류, 프로세스 종료 사유·종류와 창 종류·앱 종료 상태, 메인 화면의 응답 없음·프로세스 종료 시 마지막 탭·작업 중 표시, 앱 내부 코드의 상대 위치와 행·열, 앱 버전, OS, 고정 기능·발생 위치 식별자 | 원본 오류 메시지·외부 도구 출력·명령 인수, 책 이름·본문·메타데이터, 실제 파일 경로, 검색어, 사용자 설정, API 키, 첨부 파일 |
| PostHog | 무작위 설치 ID, 이벤트 시각, 앱 버전, 앱 설정 언어, OS, 고정 메뉴·도구·기능 식별자, 작업 결과, 처리 시간, 허용된 파일 형식 분류, 실제 사용한 TTS 엔진·모델 분류 | 책 이름·본문·메타데이터, 파일 경로, 검색어, 계정·기기 이름, 음성 이름·스타일, 앱 언어 외 사용자 설정, API 키 |

화면 녹화, 자동 클릭 수집, 성능 추적, Sentry breadcrumbs와 일반 로그 전송은 사용하지 않습니다. PostHog 이벤트는 `$process_person_profile: false`, `$geoip_disable: true`, `$ip: null`을 지정하며 앱에서 사용자 프로필을 만들거나 로그인 계정과 연결하지 않습니다. 다만 HTTPS 요청을 받는 서비스에는 네트워크 통신의 출발지 IP가 보일 수 있으므로 이를 개인정보가 전혀 없는 전송이라고 설명하지 않습니다. PostHog의 익명 이벤트 동작은 [공식 문서](https://posthog.com/docs/data/anonymous-vs-identified-events)를 참고합니다.

사용 통계 전송이 활성화되면 무작위 UUID를 생성해 설정 폴더의 `telemetry-state.json`에 저장합니다. 오류 보고만 켠 경우 이 ID를 생성하지 않습니다. 사용 통계를 끄면 대기 중인 전송을 폐기하고 진행 중인 요청을 중단하며 설치 ID를 삭제합니다. 다시 켜면 새 ID를 사용합니다. 이미 서비스에 도착한 데이터까지 소급해 삭제하는 기능은 아닙니다. 설정 폴더를 복사하면 ID도 함께 복사될 수 있고, 쓰기 권한이 없으면 앱 실행마다 ID가 달라질 수 있습니다.

## 서비스 프로젝트와 배포 설정

1. Sentry의 기존 조직에 BookManager 전용 프로젝트를 만들고 플랫폼은 Node.js로 선택합니다. 오류 수집용 공개 DSN을 사용합니다. 현재 앱에는 수동 전송 코드가 있으므로 설치 마법사로 자동 계측 코드를 추가하지 않습니다.
2. PostHog에 BookManager 전용 프로젝트를 만들고 Product analytics용 프로젝트 토큰과 수집 호스트를 확인합니다. 개인 API 키나 관리용 API 키를 앱에 넣지 않습니다. 프로젝트 지역에 따라 `https://us.i.posthog.com` 또는 `https://eu.i.posthog.com`을 사용합니다.
3. 저장소 루트에 `.env.example`을 참고한 `.env.local`을 만들고 아래 값을 입력합니다. 기존 `.env.local`이 있으면 해당 키만 추가하거나 수정합니다. 이 파일은 Git에서 제외됩니다.
4. Vite 빌드 후 플랫폼별 배포 앱을 생성합니다. 배포 앱에서 수집 항목이 켜져 있는지 확인한 뒤 실제 오류·사용 이벤트가 해당 프로젝트에 들어오는지 확인합니다.

```dotenv
BOOKMANAGER_SENTRY_DSN=
BOOKMANAGER_POSTHOG_TOKEN=
BOOKMANAGER_POSTHOG_HOST=https://us.i.posthog.com
```

값이 비어 있는 서비스는 연결되지 않은 상태로 유지됩니다. DSN과 프로젝트 토큰은 이벤트를 보내는 공개 수집 설정이며 배포 앱에서 확인할 수 있습니다. Sentry 관리 토큰, PostHog 개인 API 키, Google 로그인 자격 증명은 포함하지 않습니다. PostHog 프로젝트 토큰은 [프로젝트 설정 안내](https://posthog.com/docs/libraries/next-js)에 설명되어 있습니다.

`viteTelemetryConfigPlugin.js`는 Vite가 읽은 `.env.local` 등의 설정과 실행 환경 변수에서 위 세 키만 골라 `dist/telemetry-config.json`을 생성합니다. 메인 프로세스는 이 파일을 읽으며, 실행 환경에 지정된 비어 있지 않은 `BOOKMANAGER_*` 값이 번들 설정보다 우선합니다. Electron이 `.env.local`을 직접 읽는 구조가 아니므로 값을 바꾼 뒤에는 다시 빌드해야 합니다. CI에서는 같은 세 환경 변수를 빌드 작업에 지정합니다.

개발 실행에서는 기본적으로 전송하지 않습니다. 개발 수신 검증이 필요할 때는 프로젝트 수집 값을 준비하고 아래처럼 Electron 실행 프로세스에 별도 환경 변수를 지정합니다. 앱 안의 해당 사용 설정도 켜져 있어야 합니다. `.env.local`의 `BOOKMANAGER_TELEMETRY_DEV=1`만으로는 활성화되지 않습니다.

```bash
BOOKMANAGER_TELEMETRY_DEV=1 npm run electron:dev
```

개발 검증에는 별도 테스트 프로젝트를 사용하는 편이 좋습니다. Sentry에는 `development` 환경 태그가 붙지만 PostHog 사용 이벤트에는 개발 환경 구분 속성이 없으므로 같은 프로젝트를 쓰면 사용량에 섞입니다.

## 오류 수집 구현

Electron 28 앱의 메인 프로세스에서 `@sentry/node` 10.75.3의 독립적인 `NodeClient`를 사용합니다. 자동 통합을 끄고 `captureEvent`로 정제한 이벤트만 전송합니다. 렌더러·뷰어 오류는 제한된 IPC를 거쳐 메인 프로세스에서 다시 정제합니다. 도서 본문을 띄운 iframe이나 외부 URL은 이 IPC의 호출 대상으로 허용하지 않습니다.

앱 내부에 실제 존재하는 코드 파일의 위치만 `app:///electron/...`, `app:///src/...`, `app:///dist/assets/...`로 바꾸어 보냅니다. 원본 오류 메시지는 버리고 허용 목록에 있는 오류 유형·코드·진단 분류만 유지합니다. 오류 설명은 코드 또는 실패 단계에 대응하는 고정 문구를 사용합니다. 스택이 없는 오류는 기능·발생 위치·유형·코드와 존재하는 진단 분류로 묶습니다. 스택이 있으면 기본 오류 그룹에 코드와 존재하는 진단 분류를 더해, 같은 외부 도구 호출 위치에서도 실패 단계·종료 코드가 다르면 구분합니다. 릴리스는 `bookmanager@<version.json의 latest_version>`이며 릴리스 정보가 없으면 앱 패키지 버전을 사용합니다.

JavaScript 예외와 처리하지 않은 Promise 거부, 연결된 프로세스 이상 상태, 계측된 작업 오류를 대상으로 합니다. 네이티브 크래시 덤프·미니덤프는 수집하지 않습니다. 소스맵 업로드도 포함하지 않으므로 배포 렌더러 스택은 원본 JSX 위치가 아닌 번들 파일의 행·열로 나타납니다.

렌더러·뷰어의 전역 오류는 `error_kind`를 `uncaught-error` 또는 `unhandled-rejection`으로 구분하며 오류 그룹에도 반영합니다. 오류 객체의 코드는 IPC를 거쳐 기존 허용 목록으로 제한합니다. 사용할 수 있는 스택이 없으면 브라우저 `ErrorEvent`의 파일 위치와 행·열을 같은 앱 내부 파일 검사에 통과한 경우에만 대체 프레임으로 사용합니다. 열 번호가 없거나 `0`이면 열은 생략하고 확인된 파일과 행은 보존합니다. Windows에서는 설치 경로의 대소문자 차이로 앱 스택이 빠지지 않도록 루트를 비교합니다. 원본 메시지나 사용자 파일 위치를 보관하지 않으므로, 이미 `details omitted`와 스택 없이 수집된 이벤트의 구체적인 원인은 이 개선으로 복원할 수 없습니다.

전역 예외의 메시지가 알려진 고정 문구와 정확히 일치하면 `browser_error`로 `resize-observer-loop` 또는 `script-error`를 기록하고 설명·오류 그룹을 구분합니다. 각각 ResizeObserver 알림의 다음 프레임 지연과 브라우저가 상세 내용을 숨긴 스크립트 오류를 나타내며 원문이나 URL은 추가로 보내지 않습니다. 스택·오류 코드·IPC 진단이 없는 고정 ResizeObserver 알림만 renderer/viewer별 첫 발생과 1시간 뒤 다음 발생을 전송하고, 중간 반복은 `suppressed_repeats` 숫자로 다음 보고에 합산합니다. 반복 알림은 공용 오류 전송 한도를 소비하지 않으며 오류 보고 동의를 끄면 집계도 초기화합니다. 이 집계는 프로세스 메모리에만 보관되므로 종료 전 다음 보고가 없으면 마지막 반복 횟수는 전송되지 않습니다. 스크립트 오류·스택이 있는 예외·IPC 오류·앱 멈춤·프로세스 크래시·메모리 부족은 이 제한에 포함하지 않으며 기존 오류 등급과 샘플링을 유지합니다. `Uncaught TypeError:`처럼 허용된 오류 유형으로 시작하는 메시지는 유형만 복원합니다. 알려지지 않은 메시지와 임의의 분류값은 보관하지 않습니다. 이미 `Uncaught JavaScript error`로 묶인 이벤트의 원인은 복원할 수 없으며, 새 분류는 변경된 앱에서 발생한 오류부터 적용됩니다. 분류의 기준은 [Resize Observer 명세](https://drafts.csswg.org/resize-observer/#deliver-resize-loop-error)와 [HTML 런타임 오류 명세](https://html.spec.whatwg.org/multipage/webappapis.html#runtime-script-errors)를 참고합니다.

Electron IPC 실패는 원래 오류 코드나 앱 스택을 잃을 수 있습니다. 메인 프로세스는 렌더러가 보낸 메시지를 폐기하기 전에 Electron의 고정된 IPC 오류 접두부를 확인하고, `rendererErrorDiagnostics.js`의 정적 허용 목록에 있는 호출명만 `ipc_channel`로 남깁니다. 접두부 바로 뒤의 허용된 오류 유형·코드도 복원하되, 명시적인 허용 코드가 있으면 우선합니다. 메시지 본문에서 임의로 코드를 검색하지 않으며 원본 메시지와 호출 인수는 전송하지 않습니다. 새 IPC 호출을 진단하려면 정적 허용 목록도 갱신합니다. Promise 거부의 `rejection_type`은 `null` 또는 JavaScript `typeof` 결과만 기록하고 값 자체는 보관하지 않습니다. 호출명이 다르면 오류 그룹을 구분하고, 거부 값의 자료형은 스택이 없는 경우에만 그룹을 구분하는 데 사용합니다. 기존에 `Unhandled promise rejection`만 남은 이벤트의 원인은 소급해 복원할 수 없으며, 추가 진단 정보는 변경된 앱에서 새로 발생한 오류부터 적용됩니다.

설정 저장은 원래 오류가 IPC에서 소실되기 전에 메인 프로세스에서 `ipc_channel: config:save`와 함께 보고합니다. `config-normalize`, `config-write`, `config-replace`, `config-maintenance`, `config-notify`로 설정 준비·임시 파일 쓰기·설정 파일 교체·라이브러리 정리·창 알림을 구분하고, 원래 오류의 허용된 코드·시스템 호출·앱 스택을 보존합니다. 렌더러에 전달되는 `CONFIG_SAVE_FAILED`도 고정 코드로 구분합니다. 설정값·API 키·파일 경로·원본 메시지는 보내지 않으며 수집 중단 요청은 저장 실패 시에도 먼저 적용합니다. 이미 저장된 설정을 창에 알리지 못한 경우는 저장 실패로 되돌리지 않고 알림 단계의 오류로 보고합니다.

`render-process-gone`과 `child-process-gone`은 JavaScript 예외가 아닌 프로세스 종료 알림이므로 스택 없이 보고될 수 있습니다. `process_reason`은 Electron이 제공한 정상 종료·비정상 종료·외부 종료·충돌·메모리 부족·시작 실패·코드 무결성 실패·메모리 회수 사유의 고정 값으로 제한합니다. `process_type`은 GPU 등 허용된 자식 프로세스 종류, `window_type`은 `main` 또는 `viewer`, `app_lifecycle`은 `running` 또는 `quitting`만 보관하고 오류 그룹에도 반영합니다. 뷰어도 원래 종료 코드를 보존합니다. 서비스 이름·프로세스 이름·책 제목·사용자 경로는 전송하지 않습니다.

`renderer-unresponsive`는 화면의 응답 없음 알림으로, 예외 스택이나 프로세스 종료 사유를 제공하지 않습니다. `Renderer is not responding`이라는 고정 설명과 `window_type`, `app_lifecycle`을 기록하며, 뷰어의 현재 형식을 알 수 있으면 허용된 `format`도 보관합니다. 응답 없음 오류는 창 종류·실행/종료 상태·뷰어 형식별로 구분합니다. `quitting`은 앱 또는 해당 창의 종료가 확정된 상태를 뜻하며 이때도 보고를 유지합니다. 취소할 수 있는 종료 확인 요청만으로 `quitting`으로 바꾸지 않습니다. 이 보고만으로 지연 시간·응답 회복 여부·멈춤 원인을 알 수 없으며, 이미 수집된 `details omitted` 이벤트의 누락 정보는 복원할 수 없습니다.

메인 창의 응답 없음(`renderer-unresponsive`)과 렌더러 종료(`render-process-gone`)에는 해당 창에서 마지막으로 전달받은 탭을 기존 허용 목록의 `menu`로, 작업 중 표시를 `task_state: busy|idle`로 보관합니다. 이 상태를 아직 받지 않았거나 창이 닫혀 제거됐으면 기본 화면으로 추정하지 않고 생략합니다. 다른 창의 상태를 가져오지 않으며 탭·작업 상태로 기존 오류 그룹을 나누지 않습니다. 마지막으로 전달된 상태이므로 열린 설정 대화상자, CPU 유휴 상태, 실제 멈추거나 메모리가 부족해진 코드나 원인을 확정하는 정보는 아닙니다. 뷰어와 GPU 등 자식 프로세스에는 메인 창의 작업 상태를 추가하지 않으며, 원래 종료 사유·종료 코드와 복구 동작을 유지합니다. 책 이름·파일 경로·검색어·설정값은 추가로 보내지 않습니다.

Windows의 GPU 자식 프로세스가 종료 코드 `34`와 `crashed`·`abnormal-exit` 또는 사유 누락으로 보고되면, [Chromium의 종료 코드 정의](https://github.com/chromium/chromium/blob/main/content/public/common/result_codes.cc)에 따라 `RESULT_CODE_GPU_EXIT_ON_CONTEXT_LOST`의 고정 설명을 표시합니다. GPU 그래픽 컨텍스트를 잃은 뒤 종료됐다는 의미이며 특정 드라이버 결함·메모리 부족·앱 전체 종료·복구 성공을 확정하지 않습니다. 원래 종료 사유·코드·오류 그룹은 유지하고 보고를 생략하지 않습니다. 다른 프로세스·플랫폼이나 명시적인 외부 종료·메모리 부족·시작 실패에는 이 설명을 적용하지 않습니다. 증상이 반복되면 기존 설정의 **하드웨어 가속 사용**을 끄고 저장한 뒤 앱을 다시 시작해 우회할 수 있습니다. 가속 설정은 앱 시작 전에 적용되므로 실행 중 설정 저장만으로는 바뀌지 않습니다.

Windows의 `-1073741510`(부호 없는 값 `3221225786`, `0xC000013A`)은 `STATUS_CONTROL_C_EXIT`로 분류해 고정 설명을 표시합니다. 이는 [Microsoft가 정의한 콘솔 제어 종료 상태](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-erref/596a1078-e883-4972-9bbc-49e60bebca55)이며, 이 값만으로 종료 주체나 사용자가 수행한 작업을 알 수는 없습니다. 명시적인 충돌·메모리 부족 등 다른 종료 사유가 있으면 해당 사유를 우선합니다. 정상 종료는 보고하지 않으며, 앱 또는 창의 종료가 확정되었을 때만 `killed` 또는 사유가 없거나 `abnormal-exit`인 Windows 콘솔 제어 종료를 Sentry에서 제외합니다. 실행 중 발생한 종료와 명시적인 충돌·메모리 부족·시작 실패 등은 계속 보고합니다. 메인 창의 로컬 프로세스 로그는 유지하고, 앱 종료 확정 및 Windows 세션 종료 후에는 렌더러 복구를 예약하거나 이미 예약한 재로드를 실행하지 않습니다. 취소할 수 있는 종료 확인 요청만으로는 복구나 보고를 중단하지 않습니다.

작업의 반환값에 있는 `ok: false`, `success: false`, 오류 목록과 명시적인 취소 상태를 구분합니다. 사용자 취소, 파일 없음·권한 부족·용량 부족과 지정된 입력 검증 오류는 일반적으로 Sentry 이슈로 올리지 않습니다. 단, 외부 도구 실행의 `ENOENT`는 실행 파일 또는 작업 폴더 누락 등 시작 실패를 진단하기 위해 보고합니다. 상세 정보를 문자열로만 돌려주는 작업은 원본 문자열 대신 `TASK_FAILED`로 보고될 수 있어, 원인 분석에는 기존 로컬 로그가 필요할 수 있습니다.

뷰어 세션 생성은 `stat`의 원래 파일 시스템 오류 코드를 보존합니다. 대상 파일의 `ENOENT`는 열기 실패로 처리하되 Sentry의 프로그램 오류로 보고하지 않고, `viewer:open` 응답에 고정 코드와 앱 언어에 맞는 목록 새로 고침·파일 위치·저장 장치 연결 확인 안내를 반환합니다. 실패 시 새 세션을 만들거나 기존 뷰어 세션과 읽기 목록을 제거하지 않습니다. 권한 오류와 예상하지 못한 입출력 오류를 파일 없음으로 바꾸지 않으며, `EIO` 등 기존 보고 대상 오류는 계속 보고합니다.

압축 구조 정리, 내부 파일명 변경과 메타데이터 저장 작업은 결과 창의 오류 문자열과 별도로 원래 예외를 메인 프로세스의 `WeakMap`에 보관합니다. `operationDiagnostics.js`의 `attachOperationErrors(result, errors)`로 연결하고, `observeOperation`이 같은 결과 객체에서 읽어 전송하므로 IPC 반환값에 예외·스택·추가 사용자 데이터를 넣지 않습니다. 예상된 오류를 제외한 뒤 오류 유형·코드·단계·도구·종료 상태·스택 위치가 같은 실패는 중복을 제거하고 작업당 최대 3건을 보고합니다. 취소된 작업이나 실행 중 오류 수집 설정이 해제된 작업은 보고하지 않습니다.

압축 구조 정리의 `error_stage`는 준비, 추출, 중첩 압축 추출, 이미지 검사·변환·평탄화, 재압축, 출력 저장, 백업, 원본 삭제와 임시 파일 정리 등을 고정 값으로 구분합니다. `error_tool`은 `7z`, `cwebp`만 허용하고, `exit_code`는 정수 종료 코드, `signal`과 `syscall`은 허용 목록의 값만 전송합니다. `PROCESS_FAILED`, `TOOL_MISSING`, `ARCHIVE_NO_IMAGES`는 각각 외부 도구 실패, 도구 누락, 추출 후 이미지 없음으로 구분합니다. 외부 도구의 원문 출력은 Sentry에 보내지 않고, 파일별 상세 메시지는 기존 작업 결과 창에만 표시합니다. 새 진단 정보는 변경된 앱을 배포한 이후 발생한 오류부터 수집되며 기존 Sentry 이벤트에는 소급 적용되지 않습니다.

압축 구조 정리는 크기를 제한한 외부 도구 출력을 로컬 오류 안내에 사용하며, Sentry에는 암호 필요·미지원 압축 방식·잘못된 압축 파일·데이터 손상·접근 거부·저장 공간 부족·경로 길이 초과·파일 사용 중·파일 또는 경로 없음·잘못된 경로·장치 입출력 오류·메모리 부족·파일 열기 실패를 구분하는 허용 목록의 `error_reason`만 추가합니다. 같은 실패 단계와 종료 코드라도 분류한 원인이 다르면 오류 그룹과 작업 내 중복 보고를 구분합니다.

압축 구조 정리의 추출·이름 변경·재압축 명령은 `-sccUTF-8`로 출력 인코딩을 명시하고, 확인된 영어·한국어 고정 오류 문구만 분류합니다. Windows 기본 OEM 출력과 앱의 UTF-8 디코딩이 다르면 현지화된 오류가 손상될 수 있으므로 [7-Zip 출력 코드페이지](https://github.com/ip7z/7zip/blob/main/CPP/Common/StdOutStream.cpp)와 [Windows 오류 문구](https://learn.microsoft.com/ko-kr/windows/win32/debug/system-error-codes--0-499-)를 기준으로 처리합니다. stdout·stderr를 각각 줄 단위로 분류해 로컬 출력의 마지막 16,384문자에서 앞부분이 잘려도 이미 확인한 사유는 유지합니다. 미완성 줄도 스트림마다 16,384문자로 제한하고 초과한 줄은 건너뜁니다. `cannot open file`은 구체적인 시스템 오류가 없을 때만 `file-open-failed`로 남기며 권한·용량 등 원인을 추정하지 않습니다. 알려지지 않은 문구와 원문 출력·파일명·경로는 전송하지 않습니다.

내부 파일명 변경도 같은 진단 규격을 사용합니다. 압축 내부 이름을 직접 변경하는 `direct-rename`, 추출 후 항목을 이동하는 `rename-entries`, 항목 삭제 `delete-entries`, 이미지 최적화 `optimize-images`와 추출·변환·재압축·백업·저장·정리 단계를 구분합니다. 출력 교체 실패는 `write-output`, 다른 확장자로 저장한 뒤 원본 삭제 실패는 `remove-source`로 구분합니다. 원본 삭제에 실패해도 저장된 출력 경로를 결과에 유지하고 삭제 실패를 안내합니다. 모든 항목이 삭제 대상으로 지정돼 실행할 수 없는 경우는 `ARCHIVE_NO_ENTRIES`로 구분합니다. WebP 변환 실패 후 원본 이미지를 유지하는 경우처럼 기존 대체 처리로 완료한 작업은 실패로 보고하지 않습니다. 임시 폴더 정리에서도 오류가 나면 먼저 발생한 작업 오류를 유지합니다.

내부 파일명 변경의 7-Zip 추출·직접 이름 변경·재압축 실패도 `archiveFailureReason.js`로 분류합니다. 출력은 UTF-8로 읽고 stdout·stderr의 로컬 오류 안내를 각각 마지막 16,384문자로 제한합니다. Sentry에는 허용 목록의 `error_reason`만 보내며, 출력 원문과 파일명은 보내지 않습니다. 이름을 문자 그대로 전달하기 위한 `--` 앞에 출력 인코딩 옵션을 배치합니다. 압축 항목 목록을 읽는 작업의 정상 출력은 이 제한으로 자르지 않습니다. 연쇄 변경·이름 교환의 결과가 원래 항목의 이름·CRC·크기·압축 방식과 일치하지 않으면 `ARCHIVE_RENAME_MISMATCH`로 보고하고 원본을 교체하지 않습니다.

메타데이터 저장은 `write-metadata`와 `write-database`로 메타데이터 쓰기와 DB 저장을 구분하고 준비·검사·파일 복사·백업·출력 교체·정리 단계를 함께 기록합니다. 7z 실행 실패는 도구와 종료 상태를 보존하고, 출력 크기 제한은 `PROCESS_OUTPUT_TOO_LARGE`로 구분합니다. ZIP 빠른 저장에서 전체 재작성으로 복구한 경우나 선택적인 DB 캐시·썸네일 갱신 실패는 새 작업 실패로 보고하지 않습니다. 책 제목·저자·메타데이터 내용·파일 경로와 외부 도구의 원문 출력은 전송하지 않습니다.

ZIP 일괄 갱신이 불완전한 끝 레코드·주석이나 지원하지 않는 ZIP 구조를 거부하면 `ZIP_REWRITE_UNSUPPORTED` 코드와 고정 설명을 보존합니다. 원본 오류 메시지와 파일 내용은 전송하지 않으며, 이 코드만으로 파일 손상과 지원 범위 제한을 구분할 수는 없습니다.

ComicInfo 검증 실패는 `INVALID_COMICINFO`, TXT를 읽거나 저장하기 전 파일 변경 감지는 `TEXT_FILE_CHANGED`, 암호화된 PDF의 메타데이터 편집 제한은 `PDF_ENCRYPTED`로 구분합니다. 기존 검증과 저장 중단 동작을 유지하며 코드와 고정 설명만 전송합니다. 잘못된 필드 값·파일 내용·원본 메시지는 포함하지 않습니다. 이 분류는 변경된 앱에서 새로 발생한 이벤트부터 적용됩니다.

## PostHog 이벤트 규격

이벤트·속성은 `electron/telemetry.js`의 허용 목록으로 제한합니다. 임의의 제목·경로·작업 옵션·결과 객체를 속성에 추가해도 전송되지 않습니다. 브라우저 SDK의 자동 계측 없이 메인 프로세스에서 `/capture/`로 직접 전송합니다.

| 이벤트 | 의미 | 주요 속성 |
| --- | --- | --- |
| `app_active` | 사용 통계 전송 활성화 또는 UTC 날짜가 바뀐 뒤 첫 관측 활동 | 공통 속성 |
| `menu_opened` | 사용자가 메뉴를 선택하거나 기능 이동으로 메뉴가 전환됨 | `menu`, `source` |
| `tool_opened` | 파일 도구에서 사용 가능한 도구를 열음 | `tool`, `source` |
| `feature_used` | 오늘의 추천에서 사용자가 새로운 추천 버튼을 누름. 작업 결과와 별도로 집계 | `feature = daily-recommendation-refresh`, `source` |
| `feature_started` | 계측된 작업 시작 | `feature`, 선택적인 `format` |
| `feature_completed` | 계측된 작업이 정상 결과를 반환함 | `feature`, `duration_ms`, 선택적인 `format` |
| `feature_failed` | 계측된 작업이 실패를 반환하거나 예외 발생 | `feature`, `duration_ms` |
| `feature_cancelled` | 계측된 작업이 명시적으로 취소됨 | `feature`, `duration_ms` |
| `viewer_tts_used` | EPUB·텍스트 뷰어에서 TTS 음성이 실제로 재생됨 | `feature = viewer-tts`, `format`, `tts_engine`, `tts_model` |

공통 속성은 `distinct_id`, `app_version`, `app_language`, `os`입니다. `app_language`는 앱 설정 언어인 `ko`(한국어), `en`(영어), `ja`(일본어) 중 하나이며 운영체제 언어나 책의 언어를 뜻하지 않습니다. 설정이 없거나 지원하지 않는 값이면 앱 기본값인 `ko`를 사용합니다. 언어 설정을 저장하면 이후 이벤트부터 반영하며, 사용 통계를 끈 경우에는 전송하지 않습니다. OS 값은 `win32`, `darwin`, `linux`, `other` 중 하나이며 `platform`이라는 이벤트 속성을 사용하지 않습니다. `source`는 `menu`, `navigation`, `catalog`, `drop` 등 코드에 정의된 분류입니다. `duration_ms`는 최대 24시간으로 제한하며, `format`은 `comic`, `epub`, `pdf`, `text`, `audio` 중 하나입니다.

`app_active`는 실행 중인 프로세스에서 UTC 날짜당 최대 한 번 발생합니다. 앱을 재시작하거나 사용 통계를 껐다 다시 켜면 같은 날짜에도 발생할 수 있으므로 이벤트 횟수를 활성 설치 수로 해석하지 않습니다. 활동이 없는 앱에 주기적으로 발생시키는 타이머는 없습니다. 시작할 때 자동 복원된 탭과 이미 열려 있는 메뉴·도구의 반복 선택은 별도의 열기 이벤트로 기록하지 않습니다.

현재 계측 범위는 다음과 같습니다.

| 식별자 | 계측 대상과 해석 |
| --- | --- |
| 메뉴 `folder`, `organizer`, `renamer`, `metadata`, `tools`, `sharing`, `releases`, `settings` | 각 메뉴로 이동하거나 설정을 열기 |
| 메뉴 `dashboard`, `authors`, `annotations` | 폴더 화면에서 대시보드·저자·주석 페이지를 선택해 이동하기. 같은 페이지 반복 선택과 시작 시 자동 복원은 제외 |
| 도구 `text-cleaner`, `epub-editor`, `filename-optimizer`, `cover-editor`, `epub-optimizer` | 텍본 정리기·EPUB 제작 에디터·파일명 최적화·표지 추가 및 교체·EPUB 용량 최적화 열기 |
| 기능 `archive-organizer`, `archive-renamer` | 압축 구조 정리·내부 파일명 변경 실행 |
| 기능 `metadata-save` | 메타데이터 저장 작업 |
| 기능 `text-cleaner` | 텍본 정리기의 저장 작업. 분석·편집 횟수 전체를 나타내지 않음 |
| 기능 `epub-save`, `epub-export`, `epub-import` | EPUB 제작 에디터의 저장·내보내기·가져오기 |
| 기능 `epub-optimize` | EPUB 용량 최적화의 파일별 실행. `format = epub`이며 저장과 용량 변화 없음 모두 정상 완료로 집계 |
| 기능 `viewer-open` | 일반 내장 뷰어 세션 생성과 열기 요청. 외부 뷰어·미리보기·이전/다음 책 이동은 제외하며, 책의 렌더링 완료나 읽기 완료를 의미하지 않음 |
| 기능 `viewer-tts` | EPUB·텍스트 뷰어의 낭독 또는 선택한 텍스트 듣기에서 실제 재생한 엔진·모델. 전용 이벤트 `viewer_tts_used`로 전송 |
| 기능 `sharing-start` | 공유 서버 시작. 실제 접속자 수나 파일 전송량을 의미하지 않음 |
| 기능 `daily-recommendation-refresh` | 오늘의 추천의 새로운 추천 버튼 클릭. `feature_used`로 기록하며 자동 갱신·슬라이드 이동·좌우 탐색은 제외. 추천 성공·실패·취소를 나타내지 않음 |

내장 뷰어의 모든 버튼·책갈피 등 아직 연결되지 않은 기능을 사용하지 않는 기능으로 판단하면 안 됩니다. 파일 도구 카탈로그의 다른 작업 탭 바로가기는 대상 메뉴의 `menu_opened`로 집계합니다.

파일명 최적화는 도구를 열 때만 집계하며 원본 경로와 변경 전후 파일명은 전송하지 않습니다. 아래 운영 대시보드의 기존 도구 4개 목록에는 포함되지 않습니다.

대시보드·저자·주석 페이지와 새로운 추천 통계는 고정 식별자만 전송합니다. 저자명, 주석 본문, 책 제목·경로, 추천 목록·선호 설정은 포함하지 않습니다. 기존 사용 통계 동의·개발 실행 제한·전송량 제한을 그대로 적용하며, 이 계측이 포함된 앱을 배포한 이후의 이용부터 수집됩니다.

EPUB 용량 최적화는 도구를 여는 횟수와 실제 최적화 실행을 구분합니다. `epub-optimize`는 최적화가 시작된 EPUB 파일마다 시작·결과를 기록하므로 여러 파일을 일괄 실행하면 파일 수만큼 집계됩니다. 분석과 취소 요청 자체는 별도 실행으로 세지 않습니다. 파일명·경로·자료 목록·작업 옵션·절감 용량은 전송하지 않습니다. 실행 통계는 이 계측을 포함한 앱을 배포한 뒤부터 수집되며, 기존 도구 열기 기록으로 과거 실행 횟수를 복원하지 않습니다.

### 앱 설정 언어별 사용 현황

PostHog Trends에서 `app_active` 이벤트를 선택하고, 집계를 `Unique users`, 속성별 분리(Breakdown)를 이벤트 속성 `app_language`로 지정하면 언어별 활성 설치 수를 확인할 수 있습니다. `app_version = 0.0.0-telemetry-test`는 제외합니다. 사용자 프로필을 생성하지 않으므로 이벤트 속성을 선택하며, 고유 수는 로그인 사용자 수가 아닌 관측된 설치 수입니다.

이 값은 사용자가 현재 앱에 설정한 언어이며, 별도로 응답한 선호 언어는 아닙니다. 언어 변경만으로 별도 이벤트를 보내지는 않고 다음 사용 이벤트에 반영합니다. `app_active`에는 다음 활성 이벤트가 발생할 때 반영되며, 조회 기간 중 언어를 바꾼 설치는 여러 언어에 집계될 수 있습니다. 변경된 앱 배포 이후 수신한 이벤트부터 속성이 채워지고, 이전 기록에는 소급 적용되지 않습니다. 기존 운영 대시보드의 SQL 인사이트에는 언어별 집계가 자동으로 추가되지 않습니다.

### 뷰어 종류와 TTS 모델 확인

PostHog에서 아래 조건으로 별도 인사이트를 만들면 뷰어 종류와 TTS 모델별 사용량을 볼 수 있습니다. 기간은 최근 28일로 설정하고 `app_version = 0.0.0-telemetry-test`를 제외합니다. 집계는 이벤트 수와 고유 `distinct_id` 수를 사용하며, 고유 수는 로그인 사용자 수가 아닌 관측된 설치 수입니다.

| 분석 | 이벤트와 필터 | 속성별 분리 |
| --- | --- | --- |
| 뷰어 종류 | `feature_completed`, `feature = viewer-open` | `format`: `comic`(만화책), `epub`, `pdf`, `text`(텍스트), `audio`(오디오북) |
| TTS 모델 | `viewer_tts_used`, `feature = viewer-tts` | `tts_engine`, `tts_model`. 뷰어별 비교는 `format = epub` 또는 `text`로 필터 |

TTS 엔진과 모델은 다음 허용 값만 전송합니다.

| `tts_engine` | `tts_model` | 해석 |
| --- | --- | --- |
| `system` | `system` | 운영체제 음성 합성 사용. 개별 음성·모델 이름은 수집하지 않음 |
| `supertonic` | `supertonic-3` | Supertonic 3 사용 |
| `openai` | `gpt-4o-mini-tts`, `tts-1` | 실제 음성을 생성한 모델. `tts-1`로 대체 실행한 경우도 구분 |
| `google` | `google-cloud-default` | 앱이 모델을 지정하지 않는 Google Cloud 기본 서비스 사용. 실제 내부 모델 이름을 뜻하지 않음 |

`viewer_tts_used`는 뷰어 세션마다 엔진·모델 조합별로 한 번 전송합니다. 사용 통계를 껐다 다시 켜면 이후 재생에서 새 이벤트가 발생할 수 있습니다. 이벤트 수는 해당 조합을 사용한 뷰어 세션의 참고 수치이며, 버튼을 누른 횟수·문장 수·낭독 시간을 나타내지 않습니다. 음성을 미리 생성하는 동작, 설정의 음성 미리듣기, EPUB 제작 에디터 미리보기는 제외합니다. 미리 생성한 음성도 실제로 재생하면 집계합니다. 책 식별자·제목·본문·경로나 음성 이름·스타일·설정값은 전송하지 않습니다.

아래 운영 대시보드의 기존 SQL 인사이트 세 개에는 이 두 분석을 추가하지 않았습니다. TTS 모델 통계는 해당 계측이 포함된 앱을 배포한 뒤 실제 재생이 발생한 설치부터 쌓입니다.

## 최근 28일 대시보드

[운영 대시보드](https://us.posthog.com/project/642044/dashboard/2162649)는 아래 SQL 인사이트 세 개로 구성되어 있습니다. 각 쿼리는 실행 시점의 `now() - 28일`부터 `now()`까지를 집계하고, `app_version = '0.0.0-telemetry-test'`인 연결 검증 이벤트를 제외합니다.

| 인사이트 | 현재 집계 내용 |
| --- | --- |
| 활성 설치 | `app_active`의 기간 전체 `uniqExact(distinct_id)` |
| 메뉴·도구·추천 사용 | 메뉴 11개와 도구 4개의 열기 및 새로운 추천 버튼의 클릭 횟수, 고유 사용 설치 수, 활성 설치 대비 사용 비율 |
| 기능 사용과 작업 결과 | 계측된 기능 10개별 고유 사용 설치 수와 시작·완료·실패·취소 건수 |

메뉴·도구·추천 표는 위 계측 목록의 메뉴 11개와 도구 4개, 새로운 추천 버튼 1개를 고정 목록으로 합친 뒤 이벤트 집계를 `LEFT JOIN`하여 사용량이 0인 항목도 표시합니다. 대시보드·저자·주석은 `menu_opened`의 `menu = dashboard`, `authors`, `annotations`로 집계합니다. 새로운 추천은 `feature_used`의 `feature = daily-recommendation-refresh`로 버튼 클릭을 집계하며 추천 성공·실패·취소를 의미하지 않습니다. 표지 추가 및 교체는 `tool_opened`의 `tool = cover-editor`로 페이지 열기를 집계하며 표지 저장 실행 횟수를 의미하지 않습니다. EPUB 용량 최적화의 열기는 `tool = epub-optimizer`로 집계합니다. 기능 표는 실제 계측된 기능 10개의 고정 목록을 사용하며 `EPUB 용량 최적화 (파일별 실행)`은 `feature = epub-optimize`를 집계합니다. 기능 사용 설치 수는 `feature_started`, `feature_completed`, `feature_failed`, `feature_cancelled` 중 하나라도 관측된 고유 `distinct_id` 수입니다. 시작 이벤트만을 기준으로 한 수와는 다를 수 있습니다.

기간과 테스트 버전 제외 조건이 SQL에 직접 들어 있으므로 대시보드 상단의 날짜·속성 필터를 바꾸어도 현재 세 인사이트에 적용되지 않습니다. 다른 기간이나 특정 `app_version`·`os`를 분석하려면 해당 SQL 조건을 수정하거나 별도 인사이트를 만듭니다.

메뉴·도구·추천 사용 비율은 해당 항목을 쓴 고유 설치 수를 같은 기간의 활성 설치 수로 나눕니다. 일별 고유 수를 합산하면 같은 설치가 중복되므로 기간 전체 고유 수로 계산합니다. 창 종료·전송 누락·기간 경계 때문에 시작과 종료 횟수가 맞지 않을 수 있습니다. 작업 ID를 보내지 않아 개별 실행을 정확히 짝지은 감사 기록으로는 사용할 수 없습니다.

추가 분석으로는 버전·OS별 추이, `feature_completed`의 `duration_ms` 중앙값·상위 백분위, 다른 날의 반복 사용을 별도 Trends 인사이트로 만들 수 있습니다. 성공률도 완료 건수를 완료·실패·취소 건수의 합으로 나눈 참고 지표로 추가할 수 있으며 시작 건수와 함께 해석합니다. 이 항목들은 현재 세 인사이트에 포함되어 있지 않습니다. 집계와 속성별 분리는 [Trends 공식 문서](https://posthog.com/docs/product-analytics/trends/overview)를 참고합니다.

새 메뉴·도구·기능을 계측하면 대시보드 SQL의 고정 목록도 함께 갱신합니다. `src/fileTools.js`의 사용 가능한 도구, `src/appShell.js`의 메뉴 정의, 이 문서의 실제 계측 목록을 대조해 0과 미계측을 구분합니다. 신규 기능은 제공된 앱 버전의 설치만 비교하고 준비 중인 도구는 분석 대상에서 제외합니다.

로그인 사용자 수가 아닌 사용 통계 설정이 켜져 있고 이벤트가 수신된 설치 수입니다. 여러 기기, 앱 데이터 복사·삭제, 사용 통계를 껐다 다시 켜는 것은 집계에 영향을 줍니다. 사용 통계를 끈 설치·구버전·오프라인 실행은 관측되지 않으며, 도입 이전의 사용 기록을 복원하지 않습니다.

## 전송과 장애 처리

전송은 앱 작업과 분리해 수행하며, 네트워크 오류나 SDK 로드 실패를 원래 작업에 전파하지 않습니다. 메모리 대기는 최대 40건, 동시 요청은 2건, 요청 제한 시간은 기본 3초입니다. 사용 이벤트는 분당 120건, 오류는 분당 20건으로 제한합니다. 초과·실패한 이벤트를 디스크에 저장하거나 오프라인에서 다시 전송하지 않습니다. 사용 통계를 끄기 전에 시작된 작업의 종료 이벤트는 설정을 껐다 다시 켜도 수집하지 않습니다.

이 구조는 정상 동작을 방해하지 않는 범위에서 개선용 신호를 얻기 위한 것입니다. 결제·감사·정확한 총 사용자 수를 위한 기록으로 사용하지 않습니다.

## 검증

실제 외부 수집 키 없이도 사용 설정 기본값, 허용 목록, 민감 정보 제거, 저장한 ID 복원과 삭제, 네트워크 오류·전송 중단, IPC 호출 주체, 작업 결과 분류를 검증할 수 있습니다.

```bash
node --test electron/telemetry.test.js electron/observability.test.js electron/configManager.test.js src/telemetry.test.js src/settingsPolicy.test.js
node --test electron/rendererDiagnostics.test.js electron/rendererErrorDiagnostics.test.js
node --test electron/processSafety.test.js electron/viewerProcessDiagnostics.test.js
node --test electron/metadataDiagnostics.test.js electron/zipOpenRetry.test.js
node --test electron/viewerTelemetry.test.js src/viewerTtsTelemetry.test.js src/viewerTtsHistory.test.js src/viewerSelectionToolbar.test.js
BOOKMANAGER_RENDERER_TESTS=1 BOOKMANAGER_DASHBOARD_TELEMETRY_ONLY=1 node --test src/readingDashboard.render.test.js
BOOKMANAGER_RENDERER_TESTS=1 node --test src/dailyRecommendationCarousel.render.test.js
npx vite build
```

배포 전에는 설정이 없는 상태·각 항목만 켠 상태·사용 설정을 끈 상태를 실제 앱에서 확인합니다. 서비스 수신 확인은 테스트 프로젝트에서 메뉴 열기와 계측된 작업을 수행한 후 PostHog 이벤트를 확인하고, Sentry에는 책 정보가 없는 테스트 오류를 보고해 확인합니다. 외부 프로젝트와 대시보드 생성 여부는 각 서비스 화면에서 별도로 확인해야 합니다.
