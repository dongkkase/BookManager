# GPUI의 그래픽 설정 지원

BookManager는 GPUI 0.3.0을 사용한다. 앱 시작 시 사용자가 저장한 가속 설정을 적용하려면 첫 창이나 그래픽 장치를 만들기 전에 렌더러를 정해야 한다. 두 플랫폼의 관련 패키지만 Cargo의 `[patch.crates-io]`로 고정했다.

| 원본 패키지 | crates.io 원본 .crate의 SHA-256 | 원본 라이선스 |
| --- | --- | --- |
| [gpui_platform_apple 0.3.0](https://crates.io/crates/gpui_platform_apple/0.3.0) | `40c66e5c761edd470af0006b280667165bc660767e4baf1f426eed6315ee7c52` | [Apache 2.0](gpui_platform_apple/LICENSE-APACHE) |
| [gpui_renderer_d3d11 0.3.0](https://crates.io/crates/gpui_renderer_d3d11/0.3.0) | `45d177a9bb51b2ce8ec40209b89bee463d9571e4cb6844546ee8455512e07447` | [Apache 2.0](gpui_renderer_d3d11/LICENSE-APACHE) |

각 패키지에서 배포용 Cargo.toml, build.rs, LICENSE-APACHE와 src를 가져왔다. 원본의 별도 잠금 파일은 사용하지 않는다. 앱 전체 버전은 루트 Cargo.lock에서 관리한다.

## 변경 지점

- macOS에서는 단일 창, 기존 글꼴과 입력 처리를 공유한다. 가속을 끄면 GPUI 장면을 CPU에서 그려 Core Animation 레이어에 넘긴다. 운영체제의 최종 화면 합성은 별개다. Metal 장치 준비에 실패하면 같은 경로로 전환한다.
- Apple 패키지의 Cargo.toml에는 이미 쓰던 라이브러리와 레이어 설정 기능을 연결했다. build.rs는 앱 잠금 파일에서 대상 플랫폼의 GPUI 소스를 찾는다. gpui_platform_apple.rs와 metal_renderer.rs는 창 생성 전에 받은 옵션을 반영한다. software.rs와 software 디렉터리가 CPU 전용 구현이다. 그림자·경로 계산은 원본 shaders.metal의 알고리즘을 따른다.
- Apple의 `text_system.rs`는 기울임꼴 요청에 일반 글꼴만 있으면 같은 글자 폭을 유지하면서 비트맵과 그리기 영역에 동일한 기울기를 적용한다. 일반 글꼴과 캐시는 분리하고 원래 기울임꼴과 컬러 이모지는 그대로 사용한다.
- Windows의 `directx_devices.rs`는 소프트웨어 모드에서 DXGI의 WARP 어댑터를 명시적으로 사용한다. gpui_renderer_d3d11.rs가 시작 설정과 선택된 장치의 상태를 전달한다. 장치 복구에도 같은 설정을 쓴다.
- Windows 호스트에서는 기존과 같이 Windows SDK의 `fxc.exe`로 컴파일한다. 다른 호스트에서 Windows 앱을 만들 때는 `build.rs`가 18개의 진입점을 확인하고 `directx_renderer.rs`가 같은 `shaders.hlsl`을 앱에 포함한다. 첫 사용 시 Windows의 [D3DCompile](https://learn.microsoft.com/en-us/windows/win32/api/d3dcompiler/nf-d3dcompiler-d3dcompile)로 `vs_4_1`과 `ps_4_1`을 준비해 모든 창에서 재사용한다. 외부 셰이더 소스를 읽지 않는다. 기존 `GPUI_SHADERS_DIR` 지정 시에는 미리 만든 DXBC 파일을 사용한다.
- [gpui_backdrop.rs](gpui_backdrop.rs)는 전체 창이나 창 너비를 채우는 패널 뒤에 흐림 효과를 그린다. 편집 영역에만 적용할 때는 첫 번째 샘플 쌍의 네 번째 성분에 아래쪽 경계를 기록하고 위아래 경계 밖의 픽셀은 그대로 둔다. 보이지 않는 0px 점선 테두리의 투명 색상에 반경을 담아 별도 장면 형식 없이 전달한다. Metal과 D3D11은 표시된 배경을 두 방향으로 흐리게 한 뒤 모달을 그린다. 모달이 없는 프레임에는 중간 텍스처를 해제한다. macOS의 CPU 모드는 같은 위치에서 이미지 필터를 실행한다.
- `backdrop::edges`는 추천 표지 배경에만 쓰인다. 전체 너비 영역의 가운데는 원본을 유지하고 중심에서 모서리까지 거리의 50%, 70%, 92%에서 흐림 비율을 각각 0%, 4/15, 100%로 맞춘다. 가로 방향 처리 시 세로 방향의 필터 범위까지 포함한다. 마지막 세로 방향 처리에서 경계 밖의 제목 표시줄을 제외하고 원본과 흐린 배경을 한 번 섞는다. CPU 모드는 표지 배경을 축소해 가우시안 흐림을 계산하고, 마스크 안에서 보이는 픽셀만 원래 해상도로 보간한다.
- Windows에서 `GPUI_SHADERS_DIR`을 지정할 때는 현재 `shaders.hlsl`로 다시 컴파일한 `backdrop_vs.cso`와 `backdrop_ps.cso`를 포함한다. 흐림 효과의 원본 텍스처는 `t4`를 쓴다. `t2`와 `t3`는 흐림 처리 후에도 그려야 하는 벡터 경로의 곡선과 색상에 사용한다.
- [gpui_card.rs](gpui_card.rs)는 표지 안의 그림자, 테두리, 글자, 이미지에 픽셀 반올림 후 같은 이동량을 적용한다. 서재의 표지 호버는 세로, 진행 화면의 슬라이드는 가로 방향이다. 슬라이드 양 끝의 투명도 마스크는 화면에 고정한다. 시작과 끝은 폭이 0인 점선 테두리에 표시한다. Metal과 D3D11, CPU에서 PolychromeSprite의 기본값이 0인 pad에 RGB 밝기 증가분을 담는다. 기존 DXBC 파일을 사용하면 polychrome_sprite 셰이더도 다시 컴파일한다.
- [표지 확대](../src/cover/projection.rs)는 `PolychromeSprite`의 좌상단 반경이 음수일 때만 원근 변환을 적용한다. 좌상단 절댓값은 기기 배율, 우상단과 좌하단은 두 회전축의 사인값에 배율을 곱한 값이다. 우하단은 여백이며 음수면 배경 조명이다. GPUI를 갱신할 때 `paint_image`가 음수 반경과 배율을 보존하는지, 각 렌더러가 이미지 끝의 반 픽셀 안에서 색을 읽는지 확인한다.
- GPUI 버전을 올릴 때 장면 구조, 색상 직렬화, 텍스처 채널 순서, 곡선 타일 및 레이어 소유권을 먼저 확인한다. 앱의 자동 검사 전용 빌드에서 `BM_QA_CPU=1`로 CPU 화면을 재현할 수 있다. 일반 실행에는 적용되지 않는다.
