# BookManager의 구성 요소

- [기존 BookManager](backup/legacy2/README.md)의 화면과 페이지 넘김 알고리즘을 바탕으로 Rust 앱을 만들었습니다. [원본](assets/BookManager-LICENSE.txt)에는 MIT 라이선스가 적용됩니다.
- 검색 설정의 국가명과 언어명은 기존 앱의 `Intl.DisplayNames`에서 추출한 [Unicode CLDR 43](assets/UNICODE-LICENSE.txt) 데이터입니다.
- 편집기의 문자 목록에는 기존 BookManager의 문자 자료와 [Unicode Emoji 17.0 및 CLDR 48](assets/UNICODE-LICENSE.txt)의 한국어 설명을 포함합니다.
- GPUI의 입력 예제와 Apple·Windows용 그리기 모듈을 수정해 사용했습니다. [GPUI 라이선스](assets/GPUI-LICENSE.txt)와 [원본 패키지 및 수정 내역](third_party/README.md)을 확인할 수 있습니다.
- 아이콘에 대한 [Lucide 라이선스](assets/Lucide-LICENSE.txt)와 글꼴에 대한 [Noto Sans KR 라이선스](assets/NotoSansKR-OFL.txt)를 포함했습니다. BM Reader는 기존 비교판에서 사용한 Noto Sans KR 한글·라틴 부분 글꼴입니다.
- [탐색기, 파일 도구, 뷰어와 하단 상태 표시줄 아이콘](assets/support-icons.json)은 기존 앱에서 사용한 [Font Awesome Free](https://fontawesome.com/)의 아이콘 경로를 단색 SVG로 옮겼습니다. 저작권은 Fonticons, Inc.에 있으며 [CC BY 4.0 라이선스](https://creativecommons.org/licenses/by/4.0/)가 적용됩니다.
- 뷰어의 [Nanum Gothic](https://raw.githubusercontent.com/google/fonts/main/ofl/nanumgothic/OFL.txt), [Nanum Gothic Coding](https://raw.githubusercontent.com/google/fonts/main/ofl/nanumgothiccoding/OFL.txt), [Jua](https://raw.githubusercontent.com/google/fonts/main/ofl/jua/OFL.txt)는 기존 BookManager와 같은 글꼴 파일입니다. [글꼴별 저작권과 SIL Open Font License 원문](assets/ViewerFonts-OFL.txt)을 포함했습니다.
- [방파제의 작은 기록](examples/typography/방파제의%20작은%20기록.epub)의 글과 그림은 비교용으로 직접 제작했습니다. 예제의 두 글꼴은 BM Reader를 사용하며 EPUB 안에도 OFL 원문을 포함합니다. 실제 서재 도서의 본문과 화면은 예제와 보고서에 포함하지 않았습니다.

- 선택 사항인 웹 클라이언트는 기존 Web Library의 Font Awesome Free 아이콘, React와 PDF.js 등 브라우저 구성 요소를 사용합니다. 버전과 라이선스는 웹 클라이언트 묶음의 `licenses.txt` 및 실행 중인 웹 서버의 `/licenses.txt`에서 확인할 수 있습니다. PDF.js의 CMap과 표준 글꼴은 `assets/pdfjs`에 라이선스 파일과 함께 포함합니다.

## Supertonic inference reference implementation

The local Supertonic TTS inference code is adapted from the Supertonic Node.js reference implementation.

Copyright (c) 2025 Supertone Inc.

MIT License

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## Cargo 패키지

이 목록은 macOS arm64 대상의 Cargo 메타데이터에서 만들었습니다. 빌드 단계에서만 쓰이는 항목도 포함됩니다. 배포 시에는 각 패키지의 원문과 추가 자산 고지를 함께 확인해 주세요.

| 패키지 | 버전 | 선언된 라이선스 |
| --- | --- | --- |
| [ab_glyph_rasterizer](https://crates.io/crates/ab_glyph_rasterizer/0.1.10) | 0.1.10 | Apache-2.0 |
| [accesskit](https://crates.io/crates/accesskit/0.24.1) | 0.24.1 | MIT OR Apache-2.0 |
| [accesskit_consumer](https://crates.io/crates/accesskit_consumer/0.38.0) | 0.38.0 | MIT OR Apache-2.0 |
| [accesskit_macos](https://crates.io/crates/accesskit_macos/0.26.3) | 0.26.3 | MIT OR Apache-2.0 |
| [addr2line](https://crates.io/crates/addr2line/0.27.1) | 0.27.1 | Apache-2.0 OR MIT |
| [adler2](https://crates.io/crates/adler2/2.0.1) | 2.0.1 | 0BSD OR MIT OR Apache-2.0 |
| [aes](https://crates.io/crates/aes/0.9.4) | 0.9.4 | MIT OR Apache-2.0 |
| [aho-corasick](https://crates.io/crates/aho-corasick/1.1.5) | 1.1.5 | Unlicense OR MIT |
| [aligned](https://crates.io/crates/aligned/0.4.3) | 0.4.3 | MIT OR Apache-2.0 |
| [aligned-vec](https://crates.io/crates/aligned-vec/0.6.4) | 0.6.4 | MIT |
| [alloc-no-stdlib](https://crates.io/crates/alloc-no-stdlib/2.0.4) | 2.0.4 | BSD-3-Clause |
| [alloc-stdlib](https://crates.io/crates/alloc-stdlib/0.2.4) | 0.2.4 | BSD-3-Clause |
| [allocator-api2](https://crates.io/crates/allocator-api2/0.2.22) | 0.2.22 | MIT OR Apache-2.0 |
| [amr-nb](https://crates.io/crates/amr-nb/0.2.4) | 0.2.4 | Apache-2.0 |
| [amr-wb](https://crates.io/crates/amr-wb/0.4.4) | 0.4.4 | Apache-2.0 |
| [anyhow](https://crates.io/crates/anyhow/1.0.105) | 1.0.105 | MIT OR Apache-2.0 |
| [anymap3](https://crates.io/crates/anymap3/1.1.0) | 1.1.0 | BlueOak-1.0.0 OR MIT OR Apache-2.0 |
| [arg_enum_proc_macro](https://crates.io/crates/arg_enum_proc_macro/0.3.4) | 0.3.4 | MIT |
| [arrayref](https://crates.io/crates/arrayref/0.3.9) | 0.3.9 | BSD-2-Clause |
| [arrayvec](https://crates.io/crates/arrayvec/0.7.9) | 0.7.9 | MIT OR Apache-2.0 |
| [as-slice](https://crates.io/crates/as-slice/0.2.1) | 0.2.1 | MIT OR Apache-2.0 |
| [asn1-rs](https://crates.io/crates/asn1-rs/0.7.2) | 0.7.2 | MIT OR Apache-2.0 |
| [asn1-rs-derive](https://crates.io/crates/asn1-rs-derive/0.6.0) | 0.6.0 | MIT OR Apache-2.0 |
| [asn1-rs-impl](https://crates.io/crates/asn1-rs-impl/0.2.0) | 0.2.0 | MIT/Apache-2.0 |
| [async-channel](https://crates.io/crates/async-channel/2.5.0) | 2.5.0 | Apache-2.0 OR MIT |
| [async-task](https://crates.io/crates/async-task/4.8.0) | 4.8.0 | Apache-2.0 OR MIT |
| [atomic-waker](https://crates.io/crates/atomic-waker/1.1.2) | 1.1.2 | Apache-2.0 OR MIT |
| [autocfg](https://crates.io/crates/autocfg/1.5.2) | 1.5.2 | Apache-2.0 OR MIT |
| [av-scenechange](https://crates.io/crates/av-scenechange/0.14.1) | 0.14.1 | MIT |
| [av1-grain](https://crates.io/crates/av1-grain/0.2.5) | 0.2.5 | BSD-2-Clause |
| [avif-serialize](https://crates.io/crates/avif-serialize/0.8.9) | 0.8.9 | BSD-3-Clause |
| [aws-lc-rs](https://crates.io/crates/aws-lc-rs/1.20.0) | 1.20.0 | ISC AND (Apache-2.0 OR ISC) |
| [aws-lc-sys](https://crates.io/crates/aws-lc-sys/0.48.0) | 0.48.0 | ISC AND (Apache-2.0 OR ISC) AND Apache-2.0 AND MIT AND BSD-3-Clause AND (Apache-2.0 OR ISC OR MIT) AND (Apache-2.0 OR ISC OR MIT-0) |
| [backtrace](https://crates.io/crates/backtrace/0.3.77) | 0.3.77 | MIT OR Apache-2.0 |
| [base64](https://crates.io/crates/base64/0.23.1) | 0.23.1 | MIT OR Apache-2.0 |
| [bit-set](https://crates.io/crates/bit-set/0.11.1) | 0.11.1 | Apache-2.0 OR MIT |
| [bit-vec](https://crates.io/crates/bit-vec/0.10.2) | 0.10.2 | Apache-2.0 OR MIT |
| [bit-vec](https://crates.io/crates/bit-vec/0.9.1) | 0.9.1 | Apache-2.0 OR MIT |
| [bit_field](https://crates.io/crates/bit_field/0.10.4) | 0.10.4 | MIT OR Apache-2.0 |
| [bitflags](https://crates.io/crates/bitflags/1.3.2) | 1.3.2 | MIT/Apache-2.0 |
| [bitflags](https://crates.io/crates/bitflags/2.13.2) | 2.13.2 | MIT OR Apache-2.0 |
| [bitstream-io](https://crates.io/crates/bitstream-io/4.10.0) | 4.10.0 | MIT/Apache-2.0 |
| [blake2s_simd](https://crates.io/crates/blake2s_simd/1.0.5) | 1.0.5 | MIT |
| [block-buffer](https://crates.io/crates/block-buffer/0.12.3) | 0.12.3 | MIT OR Apache-2.0 |
| [block-padding](https://crates.io/crates/block-padding/0.4.2) | 0.4.2 | MIT OR Apache-2.0 |
| [block2](https://crates.io/crates/block2/0.5.1) | 0.5.1 | MIT |
| [block2](https://crates.io/crates/block2/0.6.2) | 0.6.2 | MIT |
| [borsh](https://crates.io/crates/borsh/1.9.0) | 1.9.0 | MIT OR Apache-2.0 |
| [borsh-derive](https://crates.io/crates/borsh-derive/1.9.0) | 1.9.0 | Apache-2.0 |
| [brotli](https://crates.io/crates/brotli/8.0.4) | 8.0.4 | BSD-3-Clause AND MIT |
| [brotli-decompressor](https://crates.io/crates/brotli-decompressor/5.0.3) | 5.0.3 | BSD-3-Clause/MIT |
| [built](https://crates.io/crates/built/0.8.1) | 0.8.1 | MIT |
| [bumpalo](https://crates.io/crates/bumpalo/3.20.4) | 3.20.4 | MIT OR Apache-2.0 |
| [bytemuck](https://crates.io/crates/bytemuck/1.25.2) | 1.25.2 | Zlib OR Apache-2.0 OR MIT |
| [bytemuck_derive](https://crates.io/crates/bytemuck_derive/1.12.1) | 1.12.1 | Zlib OR Apache-2.0 OR MIT |
| [byteorder](https://crates.io/crates/byteorder/1.5.1) | 1.5.1 | Unlicense OR MIT |
| [byteorder-lite](https://crates.io/crates/byteorder-lite/0.1.0) | 0.1.0 | Unlicense OR MIT |
| [bytes](https://crates.io/crates/bytes/1.12.2) | 1.12.2 | MIT |
| [bzip2](https://crates.io/crates/bzip2/0.6.1) | 0.6.1 | MIT OR Apache-2.0 |
| [cbc](https://crates.io/crates/cbc/0.2.1) | 0.2.1 | MIT OR Apache-2.0 |
| [cbindgen](https://crates.io/crates/cbindgen/0.28.0) | 0.28.0 | MPL-2.0 |
| [cc](https://crates.io/crates/cc/1.15.0) | 1.15.0 | MIT OR Apache-2.0 |
| [cfg-if](https://crates.io/crates/cfg-if/1.0.5) | 1.0.5 | MIT OR Apache-2.0 |
| [cfg_aliases](https://crates.io/crates/cfg_aliases/0.2.2) | 0.2.2 | MIT |
| [chacha20](https://crates.io/crates/chacha20/0.10.2) | 0.10.2 | MIT OR Apache-2.0 |
| [chardetng](https://crates.io/crates/chardetng/1.0.0) | 1.0.0 | Apache-2.0 OR MIT |
| [chrono](https://crates.io/crates/chrono/0.4.46) | 0.4.46 | MIT OR Apache-2.0 |
| [cipher](https://crates.io/crates/cipher/0.5.2) | 0.5.2 | MIT OR Apache-2.0 |
| [cmake](https://crates.io/crates/cmake/0.1.58) | 0.1.58 | MIT OR Apache-2.0 |
| [cmov](https://crates.io/crates/cmov/0.5.4) | 0.5.4 | Apache-2.0 OR MIT |
| [color](https://crates.io/crates/color/0.3.3) | 0.3.3 | Apache-2.0 OR MIT |
| [color_quant](https://crates.io/crates/color_quant/1.1.0) | 1.1.0 | MIT |
| [concurrent-queue](https://crates.io/crates/concurrent-queue/2.5.0) | 2.5.0 | Apache-2.0 OR MIT |
| [const-oid](https://crates.io/crates/const-oid/0.10.3) | 0.10.3 | Apache-2.0 OR MIT |
| [constant_time_eq](https://crates.io/crates/constant_time_eq/0.4.2) | 0.4.2 | CC0-1.0 OR MIT-0 OR Apache-2.0 |
| [convert_case](https://crates.io/crates/convert_case/0.10.0) | 0.10.0 | MIT |
| [core-foundation](https://crates.io/crates/core-foundation/0.10.1) | 0.10.1 | MIT OR Apache-2.0 |
| [core-foundation-sys](https://crates.io/crates/core-foundation-sys/0.8.7) | 0.8.7 | MIT OR Apache-2.0 |
| [core-graphics](https://crates.io/crates/core-graphics/0.24.0) | 0.24.0 | MIT OR Apache-2.0 |
| [core-graphics-types](https://crates.io/crates/core-graphics-types/0.2.0) | 0.2.0 | MIT OR Apache-2.0 |
| [core-text](https://crates.io/crates/core-text/21.0.0) | 21.0.0 | MIT OR Apache-2.0 |
| [core_maths](https://crates.io/crates/core_maths/0.1.1) | 0.1.1 | MIT |
| [coreaudio-rs](https://crates.io/crates/coreaudio-rs/0.14.2) | 0.14.2 | MIT/Apache-2.0 |
| [cpal](https://crates.io/crates/cpal/0.18.2) | 0.18.2 | Apache-2.0 |
| [cpubits](https://crates.io/crates/cpubits/0.1.1) | 0.1.1 | MIT OR Apache-2.0 |
| [cpufeatures](https://crates.io/crates/cpufeatures/0.3.2) | 0.3.2 | MIT OR Apache-2.0 |
| [crc32c](https://crates.io/crates/crc32c/0.6.9) | 0.6.9 | MIT OR Apache-2.0 |
| [crc32fast](https://crates.io/crates/crc32fast/1.5.6) | 1.5.6 | MIT OR Apache-2.0 |
| [crossbeam-channel](https://crates.io/crates/crossbeam-channel/0.5.17) | 0.5.17 | MIT OR Apache-2.0 |
| [crossbeam-deque](https://crates.io/crates/crossbeam-deque/0.8.8) | 0.8.8 | MIT OR Apache-2.0 |
| [crossbeam-epoch](https://crates.io/crates/crossbeam-epoch/0.9.21) | 0.9.21 | MIT OR Apache-2.0 |
| [crossbeam-utils](https://crates.io/crates/crossbeam-utils/0.8.23) | 0.8.23 | MIT OR Apache-2.0 |
| [crypto-common](https://crates.io/crates/crypto-common/0.2.2) | 0.2.2 | MIT OR Apache-2.0 |
| [cssparser](https://crates.io/crates/cssparser/0.35.0) | 0.35.0 | MPL-2.0 |
| [cssparser-macros](https://crates.io/crates/cssparser-macros/0.6.1) | 0.6.1 | MPL-2.0 |
| [ctor](https://crates.io/crates/ctor/1.0.15) | 1.0.15 | Apache-2.0 OR MIT |
| [ctutils](https://crates.io/crates/ctutils/0.4.9) | 0.4.9 | Apache-2.0 OR MIT |
| [dasp_sample](https://crates.io/crates/dasp_sample/0.11.0) | 0.11.0 | MIT OR Apache-2.0 |
| [data-encoding](https://crates.io/crates/data-encoding/2.11.1) | 2.11.1 | MIT |
| [data-url](https://crates.io/crates/data-url/0.3.2) | 0.3.2 | MIT OR Apache-2.0 |
| [der-parser](https://crates.io/crates/der-parser/10.0.0) | 10.0.0 | MIT OR Apache-2.0 |
| [deranged](https://crates.io/crates/deranged/0.5.9) | 0.5.9 | MIT OR Apache-2.0 |
| [derive-new](https://crates.io/crates/derive-new/0.7.0) | 0.7.0 | MIT |
| [derive_more](https://crates.io/crates/derive_more/2.1.1) | 2.1.1 | MIT |
| [derive_more-impl](https://crates.io/crates/derive_more-impl/2.1.1) | 2.1.1 | MIT |
| [digest](https://crates.io/crates/digest/0.11.3) | 0.11.3 | MIT OR Apache-2.0 |
| [dirs](https://crates.io/crates/dirs/6.0.0) | 6.0.0 | MIT OR Apache-2.0 |
| [dirs-sys](https://crates.io/crates/dirs-sys/0.5.0) | 0.5.0 | MIT OR Apache-2.0 |
| [dispatch2](https://crates.io/crates/dispatch2/0.3.1) | 0.3.1 | Zlib OR Apache-2.0 OR MIT |
| [displaydoc](https://crates.io/crates/displaydoc/0.2.7) | 0.2.7 | MIT OR Apache-2.0 |
| [downcast-rs](https://crates.io/crates/downcast-rs/2.0.2) | 2.0.2 | MIT OR Apache-2.0 |
| [dtoa](https://crates.io/crates/dtoa/1.0.11) | 1.0.11 | MIT OR Apache-2.0 |
| [dtoa-short](https://crates.io/crates/dtoa-short/0.3.5) | 0.3.5 | MPL-2.0 |
| [dunce](https://crates.io/crates/dunce/1.0.5) | 1.0.5 | CC0-1.0 OR MIT-0 OR Apache-2.0 |
| [dyn-clone](https://crates.io/crates/dyn-clone/1.0.20) | 1.0.20 | MIT OR Apache-2.0 |
| [dyn-hash](https://crates.io/crates/dyn-hash/1.0.0) | 1.0.0 | MIT OR Apache-2.0 |
| [ecb](https://crates.io/crates/ecb/0.2.1) | 0.2.1 | MIT OR Apache-2.0 |
| [ego-tree](https://crates.io/crates/ego-tree/0.10.0) | 0.10.0 | ISC |
| [either](https://crates.io/crates/either/1.19.0) | 1.19.0 | MIT OR Apache-2.0 |
| [embed-resource](https://crates.io/crates/embed-resource/3.0.12) | 3.0.12 | MIT |
| [encoding_rs](https://crates.io/crates/encoding_rs/0.8.44) | 0.8.44 | (Apache-2.0 OR MIT) AND BSD-3-Clause |
| [enumn](https://crates.io/crates/enumn/0.1.14) | 0.1.14 | MIT OR Apache-2.0 |
| [equator](https://crates.io/crates/equator/0.4.2) | 0.4.2 | MIT |
| [equator-macro](https://crates.io/crates/equator-macro/0.4.2) | 0.4.2 | MIT |
| [equivalent](https://crates.io/crates/equivalent/1.0.3) | 1.0.3 | Apache-2.0 OR MIT |
| [erased-serde](https://crates.io/crates/erased-serde/0.4.12) | 0.4.12 | MIT OR Apache-2.0 |
| [errno](https://crates.io/crates/errno/0.3.15) | 0.3.15 | MIT OR Apache-2.0 |
| [etagere](https://crates.io/crates/etagere/0.2.15) | 0.2.15 | MIT/Apache-2.0 |
| [euclid](https://crates.io/crates/euclid/0.22.14) | 0.22.14 | MIT OR Apache-2.0 |
| [event-listener](https://crates.io/crates/event-listener/5.4.2) | 5.4.2 | Apache-2.0 OR MIT |
| [event-listener-strategy](https://crates.io/crates/event-listener-strategy/0.5.4) | 0.5.4 | Apache-2.0 OR MIT |
| [exr](https://crates.io/crates/exr/1.74.3) | 1.74.3 | BSD-3-Clause |
| [extended](https://crates.io/crates/extended/0.1.0) | 0.1.0 | MIT |
| [fallible-iterator](https://crates.io/crates/fallible-iterator/0.3.0) | 0.3.0 | MIT/Apache-2.0 |
| [fallible-streaming-iterator](https://crates.io/crates/fallible-streaming-iterator/0.1.9) | 0.1.9 | MIT/Apache-2.0 |
| [fastrand](https://crates.io/crates/fastrand/2.5.0) | 2.5.0 | Apache-2.0 OR MIT |
| [fax](https://crates.io/crates/fax/0.2.7) | 0.2.7 | MIT |
| [fdeflate](https://crates.io/crates/fdeflate/0.3.7) | 0.3.7 | MIT OR Apache-2.0 |
| [fearless_simd](https://crates.io/crates/fearless_simd/1.3.0) | 1.3.0 | Apache-2.0 OR MIT |
| [fearless_simd_macros](https://crates.io/crates/fearless_simd_macros/0.1.0) | 0.1.0 | Apache-2.0 OR MIT |
| [filetime](https://crates.io/crates/filetime/0.2.30) | 0.2.30 | MIT/Apache-2.0 |
| [find-msvc-tools](https://crates.io/crates/find-msvc-tools/0.1.18) | 0.1.18 | MIT OR Apache-2.0 |
| [flate2](https://crates.io/crates/flate2/1.1.11) | 1.1.11 | MIT OR Apache-2.0 |
| [float-cmp](https://crates.io/crates/float-cmp/0.9.0) | 0.9.0 | MIT |
| [float-ord](https://crates.io/crates/float-ord/0.3.2) | 0.3.2 | MIT / Apache-2.0 |
| [flume](https://crates.io/crates/flume/0.12.0) | 0.12.0 | Apache-2.0/MIT |
| [foldhash](https://crates.io/crates/foldhash/0.1.5) | 0.1.5 | Zlib |
| [foldhash](https://crates.io/crates/foldhash/0.2.0) | 0.2.0 | Zlib |
| [font-types](https://crates.io/crates/font-types/0.12.7) | 0.12.7 | MIT OR Apache-2.0 |
| [fontdb](https://crates.io/crates/fontdb/0.24.0) | 0.24.0 | MIT |
| [foreign-types](https://crates.io/crates/foreign-types/0.5.0) | 0.5.0 | MIT/Apache-2.0 |
| [foreign-types-macros](https://crates.io/crates/foreign-types-macros/0.2.4) | 0.2.4 | MIT/Apache-2.0 |
| [foreign-types-shared](https://crates.io/crates/foreign-types-shared/0.3.1) | 0.3.1 | MIT/Apache-2.0 |
| [form_urlencoded](https://crates.io/crates/form_urlencoded/1.2.3) | 1.2.3 | MIT OR Apache-2.0 |
| [futf](https://crates.io/crates/futf/0.1.5) | 0.1.5 | MIT / Apache-2.0 |
| [futures](https://crates.io/crates/futures/0.3.34) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-channel](https://crates.io/crates/futures-channel/0.3.34) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-core](https://crates.io/crates/futures-core/0.3.34) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-executor](https://crates.io/crates/futures-executor/0.3.34) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-io](https://crates.io/crates/futures-io/0.3.34) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-macro](https://crates.io/crates/futures-macro/0.3.34) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-sink](https://crates.io/crates/futures-sink/0.3.34) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-task](https://crates.io/crates/futures-task/0.3.34) | 0.3.34 | MIT OR Apache-2.0 |
| [futures-util](https://crates.io/crates/futures-util/0.3.34) | 0.3.34 | MIT OR Apache-2.0 |
| [fxhash](https://crates.io/crates/fxhash/0.2.1) | 0.2.1 | Apache-2.0/MIT |
| [getopts](https://crates.io/crates/getopts/0.2.24) | 0.2.24 | MIT OR Apache-2.0 |
| [getrandom](https://crates.io/crates/getrandom/0.2.17) | 0.2.17 | MIT OR Apache-2.0 |
| [getrandom](https://crates.io/crates/getrandom/0.3.4) | 0.3.4 | MIT OR Apache-2.0 |
| [getrandom](https://crates.io/crates/getrandom/0.4.4) | 0.4.4 | MIT OR Apache-2.0 |
| [gif](https://crates.io/crates/gif/0.14.2) | 0.14.2 | MIT OR Apache-2.0 |
| [gimli](https://crates.io/crates/gimli/0.34.1) | 0.34.1 | MIT OR Apache-2.0 |
| [glifo](https://crates.io/crates/glifo/0.5.0) | 0.5.0 | Apache-2.0 OR MIT |
| [gpui](https://crates.io/crates/gpui/0.3.0) | 0.3.0 | Apache-2.0 |
| [gpui-macros](https://crates.io/crates/gpui-macros/0.3.0) | 0.3.0 | Apache-2.0 |
| [gpui_derive_refineable](https://crates.io/crates/gpui_derive_refineable/0.3.0) | 0.3.0 | Apache-2.0 |
| [gpui_http_client](https://crates.io/crates/gpui_http_client/0.3.0) | 0.3.0 | Apache-2.0 |
| [gpui_platform](https://crates.io/crates/gpui_platform/0.3.0) | 0.3.0 | Apache-2.0 |
| [gpui_platform_apple](https://crates.io/crates/gpui_platform_apple/0.3.0) | 0.3.0 | Apache-2.0 |
| [gpui_platform_macos](https://crates.io/crates/gpui_platform_macos/0.3.0) | 0.3.0 | Apache-2.0 |
| [gpui_refineable](https://crates.io/crates/gpui_refineable/0.3.0) | 0.3.0 | Apache-2.0 |
| [gpui_scheduler](https://crates.io/crates/gpui_scheduler/0.3.0) | 0.3.0 | Apache-2.0 |
| [gpui_shared_string](https://crates.io/crates/gpui_shared_string/0.3.0) | 0.3.0 | Apache-2.0 |
| [gpui_sum_tree](https://crates.io/crates/gpui_sum_tree/0.3.0) | 0.3.0 | Apache-2.0 |
| [gpui_util](https://crates.io/crates/gpui_util/0.3.0) | 0.3.0 | Apache-2.0 |
| [guillotiere](https://crates.io/crates/guillotiere/0.7.0) | 0.7.0 | MIT/Apache-2.0 |
| [half](https://crates.io/crates/half/2.7.1) | 2.7.1 | MIT OR Apache-2.0 |
| [harfrust](https://crates.io/crates/harfrust/0.12.0) | 0.12.0 | MIT |
| [hash32](https://crates.io/crates/hash32/0.3.1) | 0.3.1 | MIT OR Apache-2.0 |
| [hashbrown](https://crates.io/crates/hashbrown/0.15.5) | 0.15.5 | MIT OR Apache-2.0 |
| [hashbrown](https://crates.io/crates/hashbrown/0.16.1) | 0.16.1 | MIT OR Apache-2.0 |
| [hashbrown](https://crates.io/crates/hashbrown/0.17.2) | 0.17.2 | MIT OR Apache-2.0 |
| [hashlink](https://crates.io/crates/hashlink/0.10.0) | 0.10.0 | MIT OR Apache-2.0 |
| [hayro](https://crates.io/crates/hayro/0.10.0) | 0.10.0 | Apache-2.0 OR MIT |
| [hayro-ccitt](https://crates.io/crates/hayro-ccitt/0.6.0) | 0.6.0 | Apache-2.0 OR MIT |
| [hayro-cmap](https://crates.io/crates/hayro-cmap/0.1.2) | 0.1.2 | Apache-2.0 OR MIT |
| [hayro-font](https://crates.io/crates/hayro-font/0.6.0) | 0.6.0 | Apache-2.0 OR MIT |
| [hayro-interpret](https://crates.io/crates/hayro-interpret/0.10.0) | 0.10.0 | Apache-2.0 OR MIT |
| [hayro-jbig2](https://crates.io/crates/hayro-jbig2/0.5.0) | 0.5.0 | Apache-2.0 OR MIT |
| [hayro-jpeg2000](https://crates.io/crates/hayro-jpeg2000/0.6.0) | 0.6.0 | Apache-2.0 OR MIT |
| [hayro-postscript](https://crates.io/crates/hayro-postscript/0.2.0) | 0.2.0 | Apache-2.0 OR MIT |
| [hayro-syntax](https://crates.io/crates/hayro-syntax/0.10.0) | 0.10.0 | Apache-2.0 OR MIT |
| [heapless](https://crates.io/crates/heapless/0.9.4) | 0.9.4 | MIT OR Apache-2.0 |
| [heck](https://crates.io/crates/heck/0.4.1) | 0.4.1 | MIT OR Apache-2.0 |
| [heck](https://crates.io/crates/heck/0.5.0) | 0.5.0 | MIT OR Apache-2.0 |
| [html5ever](https://crates.io/crates/html5ever/0.35.0) | 0.35.0 | MIT OR Apache-2.0 |
| [http](https://crates.io/crates/http/1.6.0) | 1.6.0 | MIT OR Apache-2.0 |
| [http-body](https://crates.io/crates/http-body/1.1.0) | 1.1.0 | MIT |
| [http-body-util](https://crates.io/crates/http-body-util/0.1.5) | 0.1.5 | MIT |
| [httparse](https://crates.io/crates/httparse/1.10.1) | 1.10.1 | MIT OR Apache-2.0 |
| [httpdate](https://crates.io/crates/httpdate/1.0.4) | 1.0.4 | MIT OR Apache-2.0 |
| [hybrid-array](https://crates.io/crates/hybrid-array/0.4.16) | 0.4.16 | MIT OR Apache-2.0 |
| [hyper](https://crates.io/crates/hyper/1.13.1) | 1.13.1 | MIT |
| [hyper-util](https://crates.io/crates/hyper-util/0.1.22) | 0.1.22 | MIT |
| [iana-time-zone](https://crates.io/crates/iana-time-zone/0.1.65) | 0.1.65 | MIT OR Apache-2.0 |
| [icu_collections](https://crates.io/crates/icu_collections/2.4.0) | 2.4.0 | Unicode-3.0 |
| [icu_locale_core](https://crates.io/crates/icu_locale_core/2.4.0) | 2.4.0 | Unicode-3.0 |
| [icu_locale_fallback](https://crates.io/crates/icu_locale_fallback/2.4.0) | 2.4.0 | Unicode-3.0 |
| [icu_locale_fallback_data](https://crates.io/crates/icu_locale_fallback_data/2.4.0) | 2.4.0 | Unicode-3.0 |
| [icu_normalizer](https://crates.io/crates/icu_normalizer/2.4.0) | 2.4.0 | Unicode-3.0 |
| [icu_normalizer_data](https://crates.io/crates/icu_normalizer_data/2.4.0) | 2.4.0 | Unicode-3.0 |
| [icu_properties](https://crates.io/crates/icu_properties/2.4.0) | 2.4.0 | Unicode-3.0 |
| [icu_properties_data](https://crates.io/crates/icu_properties_data/2.4.0) | 2.4.0 | Unicode-3.0 |
| [icu_provider](https://crates.io/crates/icu_provider/2.4.0) | 2.4.0 | Unicode-3.0 |
| [icu_segmenter](https://crates.io/crates/icu_segmenter/2.4.0) | 2.4.0 | Unicode-3.0 |
| [icu_segmenter_data](https://crates.io/crates/icu_segmenter_data/2.4.0) | 2.4.0 | Unicode-3.0 |
| [idna](https://crates.io/crates/idna/1.1.0) | 1.1.0 | MIT OR Apache-2.0 |
| [idna_adapter](https://crates.io/crates/idna_adapter/1.2.2) | 1.2.2 | Apache-2.0 OR MIT |
| [if-addrs](https://crates.io/crates/if-addrs/0.15.0) | 0.15.0 | MIT OR BSD-3-Clause |
| [image](https://crates.io/crates/image/0.25.10) | 0.25.10 | MIT OR Apache-2.0 |
| [image-webp](https://crates.io/crates/image-webp/0.2.5) | 0.2.5 | MIT OR Apache-2.0 |
| [imagesize](https://crates.io/crates/imagesize/0.15.0) | 0.15.0 | MIT |
| [imgref](https://crates.io/crates/imgref/1.12.3) | 1.12.3 | CC0-1.0 OR Apache-2.0 |
| [indexmap](https://crates.io/crates/indexmap/2.15.0) | 2.15.0 | Apache-2.0 OR MIT |
| [inout](https://crates.io/crates/inout/0.2.6) | 0.2.6 | MIT OR Apache-2.0 |
| [integer-encoding](https://crates.io/crates/integer-encoding/3.0.4) | 3.0.4 | MIT |
| [inventory](https://crates.io/crates/inventory/0.3.27) | 0.3.27 | MIT OR Apache-2.0 |
| [itertools](https://crates.io/crates/itertools/0.14.0) | 0.14.0 | MIT OR Apache-2.0 |
| [itertools](https://crates.io/crates/itertools/0.15.0) | 0.15.0 | MIT OR Apache-2.0 |
| [itoa](https://crates.io/crates/itoa/1.0.19) | 1.0.19 | MIT OR Apache-2.0 |
| [jiff](https://crates.io/crates/jiff/0.2.46) | 0.2.46 | Unlicense OR MIT |
| [jiff-core](https://crates.io/crates/jiff-core/0.1.8) | 0.1.8 | Unlicense OR MIT |
| [jiff-static](https://crates.io/crates/jiff-static/0.2.46) | 0.2.46 | Unlicense OR MIT |
| [jobserver](https://crates.io/crates/jobserver/0.1.36) | 0.1.36 | MIT OR Apache-2.0 |
| [kurbo](https://crates.io/crates/kurbo/0.13.2) | 0.13.2 | Apache-2.0 OR MIT |
| [lazy_static](https://crates.io/crates/lazy_static/1.5.1) | 1.5.1 | MIT OR Apache-2.0 |
| [lebe](https://crates.io/crates/lebe/0.5.3) | 0.5.3 | BSD-3-Clause |
| [libbz2-rs-sys](https://crates.io/crates/libbz2-rs-sys/0.2.8) | 0.2.8 | bzip2-1.0.6 |
| [libc](https://crates.io/crates/libc/0.2.191) | 0.2.191 | MIT OR Apache-2.0 |
| [libm](https://crates.io/crates/libm/0.2.16) | 0.2.16 | MIT |
| [libsqlite3-sys](https://crates.io/crates/libsqlite3-sys/0.35.0) | 0.35.0 | MIT |
| [linebender_resource_handle](https://crates.io/crates/linebender_resource_handle/0.1.1) | 0.1.1 | Apache-2.0 OR MIT |
| [link-section](https://crates.io/crates/link-section/0.19.5) | 0.19.5 | Apache-2.0 OR MIT |
| [linktime-proc-macro](https://crates.io/crates/linktime-proc-macro/0.2.3) | 0.2.3 | Apache-2.0 OR MIT |
| [litemap](https://crates.io/crates/litemap/0.8.3) | 0.8.3 | Unicode-3.0 |
| [lock_api](https://crates.io/crates/lock_api/0.4.14) | 0.4.14 | MIT OR Apache-2.0 |
| [lofty](https://crates.io/crates/lofty/0.26.0) | 0.26.0 | MIT OR Apache-2.0 |
| [lofty_attr](https://crates.io/crates/lofty_attr/0.14.0) | 0.14.0 | MIT OR Apache-2.0 |
| [log](https://crates.io/crates/log/0.4.35) | 0.4.35 | MIT OR Apache-2.0 |
| [loop9](https://crates.io/crates/loop9/0.1.5) | 0.1.5 | MIT |
| [lopdf](https://crates.io/crates/lopdf/0.48.0) | 0.48.0 | MIT |
| [lyon_geom](https://crates.io/crates/lyon_geom/1.0.20) | 1.0.20 | MIT OR Apache-2.0 |
| [lyon_path](https://crates.io/crates/lyon_path/1.0.19) | 1.0.19 | MIT OR Apache-2.0 |
| [lzma-rust2](https://crates.io/crates/lzma-rust2/0.26.1) | 0.26.1 | Apache-2.0 |
| [mac](https://crates.io/crates/mac/0.1.1) | 0.1.1 | MIT/Apache-2.0 |
| [mach2](https://crates.io/crates/mach2/0.6.0) | 0.6.0 | BSD-2-Clause OR MIT OR Apache-2.0 |
| [maplit](https://crates.io/crates/maplit/1.0.2) | 1.0.2 | MIT/Apache-2.0 |
| [markup5ever](https://crates.io/crates/markup5ever/0.35.0) | 0.35.0 | MIT OR Apache-2.0 |
| [match_token](https://crates.io/crates/match_token/0.35.0) | 0.35.0 | MIT OR Apache-2.0 |
| [matrixmultiply](https://crates.io/crates/matrixmultiply/0.3.11) | 0.3.11 | MIT/Apache-2.0 |
| [maybe-rayon](https://crates.io/crates/maybe-rayon/0.1.1) | 0.1.1 | MIT |
| [md-5](https://crates.io/crates/md-5/0.11.0) | 0.11.0 | MIT OR Apache-2.0 |
| [memchr](https://crates.io/crates/memchr/2.8.4) | 2.8.4 | Unlicense OR MIT |
| [memmap2](https://crates.io/crates/memmap2/0.9.12) | 0.9.12 | MIT OR Apache-2.0 |
| [metrics](https://crates.io/crates/metrics/0.24.6) | 0.24.6 | MIT |
| [minijinja](https://crates.io/crates/minijinja/3.1.0) | 3.1.0 | Apache-2.0 |
| [minimal-lexical](https://crates.io/crates/minimal-lexical/0.2.1) | 0.2.1 | MIT/Apache-2.0 |
| [miniz_oxide](https://crates.io/crates/miniz_oxide/0.8.9) | 0.8.9 | MIT OR Zlib OR Apache-2.0 |
| [miniz_oxide](https://crates.io/crates/miniz_oxide/0.9.1) | 0.9.1 | MIT OR Zlib OR Apache-2.0 |
| [mio](https://crates.io/crates/mio/1.2.6) | 1.2.6 | MIT |
| [moxcms](https://crates.io/crates/moxcms/0.8.2) | 0.8.2 | BSD-3-Clause OR Apache-2.0 |
| [multiversion_no_op](https://crates.io/crates/multiversion_no_op/1.0.0) | 1.0.0 | Apache-2.0 OR MIT |
| [ndarray](https://crates.io/crates/ndarray/0.17.2) | 0.17.2 | MIT OR Apache-2.0 |
| [new_debug_unreachable](https://crates.io/crates/new_debug_unreachable/1.0.6) | 1.0.6 | MIT |
| [no_std_io2](https://crates.io/crates/no_std_io2/0.9.4) | 0.9.4 | Apache-2.0 OR MIT |
| [nom](https://crates.io/crates/nom/7.1.3) | 7.1.3 | MIT |
| [nom](https://crates.io/crates/nom/8.0.0) | 8.0.0 | MIT |
| [nom-language](https://crates.io/crates/nom-language/0.1.0) | 0.1.0 | MIT |
| [noop_proc_macro](https://crates.io/crates/noop_proc_macro/0.3.0) | 0.3.0 | MIT |
| [num-bigint](https://crates.io/crates/num-bigint/0.4.8) | 0.4.8 | MIT OR Apache-2.0 |
| [num-complex](https://crates.io/crates/num-complex/0.4.6) | 0.4.6 | MIT OR Apache-2.0 |
| [num-conv](https://crates.io/crates/num-conv/0.2.2) | 0.2.2 | MIT OR Apache-2.0 |
| [num-derive](https://crates.io/crates/num-derive/0.4.2) | 0.4.2 | MIT OR Apache-2.0 |
| [num-integer](https://crates.io/crates/num-integer/0.1.47) | 0.1.47 | MIT OR Apache-2.0 |
| [num-rational](https://crates.io/crates/num-rational/0.4.2) | 0.4.2 | MIT OR Apache-2.0 |
| [num-traits](https://crates.io/crates/num-traits/0.2.19) | 0.2.19 | MIT OR Apache-2.0 |
| [num_cpus](https://crates.io/crates/num_cpus/1.17.0) | 1.17.0 | MIT OR Apache-2.0 |
| [objc-sys](https://crates.io/crates/objc-sys/0.3.5) | 0.3.5 | MIT |
| [objc2](https://crates.io/crates/objc2/0.5.3) | 0.5.3 | MIT |
| [objc2](https://crates.io/crates/objc2/0.6.5) | 0.6.5 | MIT |
| [objc2-app-kit](https://crates.io/crates/objc2-app-kit/0.2.2) | 0.2.2 | MIT |
| [objc2-app-kit](https://crates.io/crates/objc2-app-kit/0.3.2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-audio-toolbox](https://crates.io/crates/objc2-audio-toolbox/0.3.2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-avf-audio](https://crates.io/crates/objc2-avf-audio/0.3.2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-core-audio](https://crates.io/crates/objc2-core-audio/0.3.2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-core-audio-types](https://crates.io/crates/objc2-core-audio-types/0.3.2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-core-data](https://crates.io/crates/objc2-core-data/0.2.2) | 0.2.2 | MIT |
| [objc2-core-foundation](https://crates.io/crates/objc2-core-foundation/0.3.2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-core-graphics](https://crates.io/crates/objc2-core-graphics/0.3.2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-core-image](https://crates.io/crates/objc2-core-image/0.2.2) | 0.2.2 | MIT |
| [objc2-core-text](https://crates.io/crates/objc2-core-text/0.3.2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-core-video](https://crates.io/crates/objc2-core-video/0.3.2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-encode](https://crates.io/crates/objc2-encode/4.1.0) | 4.1.0 | MIT |
| [objc2-foundation](https://crates.io/crates/objc2-foundation/0.2.2) | 0.2.2 | MIT |
| [objc2-foundation](https://crates.io/crates/objc2-foundation/0.3.2) | 0.3.2 | MIT |
| [objc2-io-surface](https://crates.io/crates/objc2-io-surface/0.3.2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-metal](https://crates.io/crates/objc2-metal/0.2.2) | 0.2.2 | MIT |
| [objc2-metal](https://crates.io/crates/objc2-metal/0.3.2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-quartz-core](https://crates.io/crates/objc2-quartz-core/0.2.2) | 0.2.2 | MIT |
| [objc2-quartz-core](https://crates.io/crates/objc2-quartz-core/0.3.2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-security](https://crates.io/crates/objc2-security/0.3.2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-uniform-type-identifiers](https://crates.io/crates/objc2-uniform-type-identifiers/0.3.2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-user-notifications](https://crates.io/crates/objc2-user-notifications/0.3.2) | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [object](https://crates.io/crates/object/0.40.0) | 0.40.0 | Apache-2.0 OR MIT |
| [ogg_pager](https://crates.io/crates/ogg_pager/0.8.0) | 0.8.0 | MIT OR Apache-2.0 |
| [oid-registry](https://crates.io/crates/oid-registry/0.8.1) | 0.8.1 | MIT OR Apache-2.0 |
| [once_cell](https://crates.io/crates/once_cell/1.21.4) | 1.21.4 | MIT OR Apache-2.0 |
| [option-ext](https://crates.io/crates/option-ext/0.2.0) | 0.2.0 | MPL-2.0 |
| [opus-decoder](https://crates.io/crates/opus-decoder/0.1.1) | 0.1.1 | MIT OR Apache-2.0 |
| [parking](https://crates.io/crates/parking/2.2.1) | 2.2.1 | Apache-2.0 OR MIT |
| [parking_lot](https://crates.io/crates/parking_lot/0.12.5) | 0.12.5 | MIT OR Apache-2.0 |
| [parking_lot_core](https://crates.io/crates/parking_lot_core/0.9.12) | 0.9.12 | MIT OR Apache-2.0 |
| [paste](https://crates.io/crates/paste/1.0.15) | 1.0.15 | MIT OR Apache-2.0 |
| [pastey](https://crates.io/crates/pastey/0.1.1) | 0.1.1 | MIT OR Apache-2.0 |
| [pastey](https://crates.io/crates/pastey/0.2.3) | 0.2.3 | MIT OR Apache-2.0 |
| [pathfinder_geometry](https://crates.io/crates/pathfinder_geometry/0.5.1) | 0.5.1 | MIT/Apache-2.0 |
| [pathfinder_simd](https://crates.io/crates/pathfinder_simd/0.5.7) | 0.5.7 | MIT OR Apache-2.0 |
| [pem](https://crates.io/crates/pem/4.0.1) | 4.0.1 | MIT |
| [peniko](https://crates.io/crates/peniko/0.6.1) | 0.6.1 | Apache-2.0 OR MIT |
| [percent-encoding](https://crates.io/crates/percent-encoding/2.3.2) | 2.3.2 | MIT OR Apache-2.0 |
| [phf](https://crates.io/crates/phf/0.11.3) | 0.11.3 | MIT |
| [phf](https://crates.io/crates/phf/0.13.1) | 0.13.1 | MIT |
| [phf_codegen](https://crates.io/crates/phf_codegen/0.11.3) | 0.11.3 | MIT |
| [phf_generator](https://crates.io/crates/phf_generator/0.11.3) | 0.11.3 | MIT |
| [phf_generator](https://crates.io/crates/phf_generator/0.13.1) | 0.13.1 | MIT |
| [phf_macros](https://crates.io/crates/phf_macros/0.11.3) | 0.11.3 | MIT |
| [phf_macros](https://crates.io/crates/phf_macros/0.13.1) | 0.13.1 | MIT |
| [phf_shared](https://crates.io/crates/phf_shared/0.11.3) | 0.11.3 | MIT |
| [phf_shared](https://crates.io/crates/phf_shared/0.13.1) | 0.13.1 | MIT |
| [pic-scale](https://crates.io/crates/pic-scale/0.7.17) | 0.7.17 | BSD-3-Clause OR Apache-2.0 |
| [pico-args](https://crates.io/crates/pico-args/0.5.0) | 0.5.0 | MIT |
| [pin-project](https://crates.io/crates/pin-project/1.2.0) | 1.2.0 | Apache-2.0 OR MIT |
| [pin-project-internal](https://crates.io/crates/pin-project-internal/1.2.0) | 1.2.0 | Apache-2.0 OR MIT |
| [pin-project-lite](https://crates.io/crates/pin-project-lite/0.2.19) | 0.2.19 | Apache-2.0 OR MIT |
| [pkg-config](https://crates.io/crates/pkg-config/0.3.34) | 0.3.34 | MIT OR Apache-2.0 |
| [png](https://crates.io/crates/png/0.18.1) | 0.18.1 | MIT OR Apache-2.0 |
| [pollster](https://crates.io/crates/pollster/0.4.0) | 0.4.0 | Apache-2.0/MIT |
| [polycool](https://crates.io/crates/polycool/0.4.0) | 0.4.0 | MIT OR Apache-2.0 |
| [potential_utf](https://crates.io/crates/potential_utf/0.1.6) | 0.1.6 | Unicode-3.0 |
| [powerfmt](https://crates.io/crates/powerfmt/0.2.1) | 0.2.1 | MIT OR Apache-2.0 |
| [ppmd-rust](https://crates.io/crates/ppmd-rust/1.6.0) | 1.6.0 | CC0-1.0 OR MIT-0 |
| [ppv-lite86](https://crates.io/crates/ppv-lite86/0.2.21) | 0.2.21 | MIT OR Apache-2.0 |
| [precomputed-hash](https://crates.io/crates/precomputed-hash/0.1.1) | 0.1.1 | MIT |
| [primal-check](https://crates.io/crates/primal-check/0.3.4) | 0.3.4 | MIT OR Apache-2.0 |
| [proc-macro-crate](https://crates.io/crates/proc-macro-crate/3.5.0) | 3.5.0 | MIT OR Apache-2.0 |
| [proc-macro2](https://crates.io/crates/proc-macro2/1.0.107) | 1.0.107 | MIT OR Apache-2.0 |
| [profiling](https://crates.io/crates/profiling/1.0.18) | 1.0.18 | MIT OR Apache-2.0 |
| [profiling-procmacros](https://crates.io/crates/profiling-procmacros/1.0.18) | 1.0.18 | MIT OR Apache-2.0 |
| [prost](https://crates.io/crates/prost/0.14.6) | 0.14.6 | Apache-2.0 |
| [prost-derive](https://crates.io/crates/prost-derive/0.14.6) | 0.14.6 | Apache-2.0 |
| [pxfm](https://crates.io/crates/pxfm/0.2.2) | 0.2.2 | BSD-3-Clause OR Apache-2.0 |
| [qoi](https://crates.io/crates/qoi/0.4.1) | 0.4.1 | MIT/Apache-2.0 |
| [qrcode](https://crates.io/crates/qrcode/0.14.1) | 0.14.1 | MIT OR Apache-2.0 |
| [quick-error](https://crates.io/crates/quick-error/2.0.1) | 2.0.1 | MIT/Apache-2.0 |
| [quote](https://crates.io/crates/quote/1.0.47) | 1.0.47 | MIT OR Apache-2.0 |
| [rand](https://crates.io/crates/rand/0.10.5) | 0.10.5 | MIT OR Apache-2.0 |
| [rand](https://crates.io/crates/rand/0.8.8) | 0.8.8 | MIT OR Apache-2.0 |
| [rand](https://crates.io/crates/rand/0.9.5) | 0.9.5 | MIT OR Apache-2.0 |
| [rand_chacha](https://crates.io/crates/rand_chacha/0.3.1) | 0.3.1 | MIT OR Apache-2.0 |
| [rand_chacha](https://crates.io/crates/rand_chacha/0.9.0) | 0.9.0 | MIT OR Apache-2.0 |
| [rand_core](https://crates.io/crates/rand_core/0.10.1) | 0.10.1 | MIT OR Apache-2.0 |
| [rand_core](https://crates.io/crates/rand_core/0.6.4) | 0.6.4 | MIT OR Apache-2.0 |
| [rand_core](https://crates.io/crates/rand_core/0.9.5) | 0.9.5 | MIT OR Apache-2.0 |
| [rand_distr](https://crates.io/crates/rand_distr/0.6.0) | 0.6.0 | MIT OR Apache-2.0 |
| [rangemap](https://crates.io/crates/rangemap/1.10.0) | 1.10.0 | MIT/Apache-2.0 |
| [rapidhash](https://crates.io/crates/rapidhash/4.5.1) | 4.5.1 | MIT OR Apache-2.0 |
| [rars](https://crates.io/crates/rars/0.13.5) | 0.13.5 | Apache-2.0 |
| [rav1e](https://crates.io/crates/rav1e/0.8.1) | 0.8.1 | BSD-2-Clause |
| [ravif](https://crates.io/crates/ravif/0.13.0) | 0.13.0 | BSD-3-Clause |
| [raw-window-handle](https://crates.io/crates/raw-window-handle/0.6.2) | 0.6.2 | MIT OR Apache-2.0 OR Zlib |
| [rawpointer](https://crates.io/crates/rawpointer/0.2.1) | 0.2.1 | MIT/Apache-2.0 |
| [rayon](https://crates.io/crates/rayon/1.12.0) | 1.12.0 | MIT OR Apache-2.0 |
| [rayon-core](https://crates.io/crates/rayon-core/1.13.0) | 1.13.0 | MIT OR Apache-2.0 |
| [rcgen](https://crates.io/crates/rcgen/0.14.12) | 0.14.12 | MIT OR Apache-2.0 |
| [read-fonts](https://crates.io/crates/read-fonts/0.41.0) | 0.41.0 | MIT OR Apache-2.0 |
| [read-fonts](https://crates.io/crates/read-fonts/0.46.0) | 0.46.0 | MIT OR Apache-2.0 |
| [read-fonts](https://crates.io/crates/read-fonts/0.47.0) | 0.47.0 | MIT OR Apache-2.0 |
| [ref-cast](https://crates.io/crates/ref-cast/1.0.27) | 1.0.27 | MIT OR Apache-2.0 |
| [ref-cast-impl](https://crates.io/crates/ref-cast-impl/1.0.27) | 1.0.27 | MIT OR Apache-2.0 |
| [regex](https://crates.io/crates/regex/1.13.2) | 1.13.2 | MIT OR Apache-2.0 |
| [regex-automata](https://crates.io/crates/regex-automata/0.4.19) | 0.4.19 | MIT OR Apache-2.0 |
| [regex-syntax](https://crates.io/crates/regex-syntax/0.8.12) | 0.8.12 | MIT OR Apache-2.0 |
| [regress](https://crates.io/crates/regress/0.10.5) | 0.10.5 | MIT OR Apache-2.0 |
| [resvg](https://crates.io/crates/resvg/0.49.0) | 0.49.0 | Apache-2.0 OR MIT |
| [rgb](https://crates.io/crates/rgb/0.8.53) | 0.8.53 | MIT |
| [ring](https://crates.io/crates/ring/0.17.14) | 0.17.14 | Apache-2.0 AND ISC |
| [rodio](https://crates.io/crates/rodio/0.23.0) | 0.23.0 | MIT OR Apache-2.0 |
| [ropey](https://crates.io/crates/ropey/1.6.1) | 1.6.1 | MIT |
| [roxmltree](https://crates.io/crates/roxmltree/0.21.3) | 0.21.3 | MIT OR Apache-2.0 |
| [rusqlite](https://crates.io/crates/rusqlite/0.37.0) | 0.37.0 | MIT |
| [rustc-demangle](https://crates.io/crates/rustc-demangle/0.1.28) | 0.1.28 | MIT/Apache-2.0 |
| [rustc-hash](https://crates.io/crates/rustc-hash/2.1.5) | 2.1.5 | Apache-2.0 OR MIT |
| [rustc_version](https://crates.io/crates/rustc_version/0.4.1) | 0.4.1 | MIT OR Apache-2.0 |
| [rustfft](https://crates.io/crates/rustfft/6.4.1) | 6.4.1 | MIT OR Apache-2.0 |
| [rusticata-macros](https://crates.io/crates/rusticata-macros/4.1.0) | 4.1.0 | MIT/Apache-2.0 |
| [rustix](https://crates.io/crates/rustix/1.1.6) | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| [rustls](https://crates.io/crates/rustls/0.23.49) | 0.23.49 | Apache-2.0 OR ISC OR MIT |
| [rustls-pki-types](https://crates.io/crates/rustls-pki-types/1.16.0) | 1.16.0 | MIT OR Apache-2.0 |
| [rustls-webpki](https://crates.io/crates/rustls-webpki/0.103.17) | 0.103.17 | ISC |
| [rustversion](https://crates.io/crates/rustversion/1.0.23) | 1.0.23 | MIT OR Apache-2.0 |
| [rusty-leveldb](https://crates.io/crates/rusty-leveldb/4.0.2) | 4.0.2 | MIT |
| [rustybuzz](https://crates.io/crates/rustybuzz/0.20.1) | 0.20.1 | MIT |
| [ryu](https://crates.io/crates/ryu/1.0.23) | 1.0.23 | Apache-2.0 OR BSL-1.0 |
| [same-file](https://crates.io/crates/same-file/1.0.6) | 1.0.6 | Unlicense/MIT |
| [schemars](https://crates.io/crates/schemars/1.2.3) | 1.2.3 | MIT |
| [schemars_derive](https://crates.io/crates/schemars_derive/1.2.3) | 1.2.3 | MIT |
| [scopeguard](https://crates.io/crates/scopeguard/1.2.0) | 1.2.0 | MIT OR Apache-2.0 |
| [scraper](https://crates.io/crates/scraper/0.24.0) | 0.24.0 | ISC |
| [seahash](https://crates.io/crates/seahash/4.1.0) | 4.1.0 | MIT |
| [selectors](https://crates.io/crates/selectors/0.31.0) | 0.31.0 | MPL-2.0 |
| [semver](https://crates.io/crates/semver/1.0.28) | 1.0.28 | MIT OR Apache-2.0 |
| [serde](https://crates.io/crates/serde/1.0.230) | 1.0.230 | MIT OR Apache-2.0 |
| [serde_core](https://crates.io/crates/serde_core/1.0.230) | 1.0.230 | MIT OR Apache-2.0 |
| [serde_derive](https://crates.io/crates/serde_derive/1.0.230) | 1.0.230 | MIT OR Apache-2.0 |
| [serde_derive_internals](https://crates.io/crates/serde_derive_internals/0.30.0) | 0.30.0 | MIT OR Apache-2.0 |
| [serde_json](https://crates.io/crates/serde_json/1.0.157) | 1.0.157 | MIT OR Apache-2.0 |
| [serde_spanned](https://crates.io/crates/serde_spanned/0.6.9) | 0.6.9 | MIT OR Apache-2.0 |
| [serde_spanned](https://crates.io/crates/serde_spanned/1.1.3) | 1.1.3 | MIT OR Apache-2.0 |
| [serde_urlencoded](https://crates.io/crates/serde_urlencoded/0.7.1) | 0.7.1 | MIT/Apache-2.0 |
| [servo_arc](https://crates.io/crates/servo_arc/0.4.3) | 0.4.3 | MIT OR Apache-2.0 |
| [sevenz-rust2](https://crates.io/crates/sevenz-rust2/0.28.0) | 0.28.0 | Apache-2.0 |
| [sha1_smol](https://crates.io/crates/sha1_smol/1.0.1) | 1.0.1 | BSD-3-Clause |
| [sha2](https://crates.io/crates/sha2/0.11.3) | 0.11.3 | MIT OR Apache-2.0 |
| [shlex](https://crates.io/crates/shlex/2.0.1) | 2.0.1 | MIT OR Apache-2.0 |
| [signal-hook-registry](https://crates.io/crates/signal-hook-registry/1.4.9) | 1.4.9 | MIT OR Apache-2.0 |
| [simd-adler32](https://crates.io/crates/simd-adler32/0.3.10) | 0.3.10 | MIT |
| [simd_helpers](https://crates.io/crates/simd_helpers/0.1.1) | 0.1.1 | MIT |
| [simdutf8](https://crates.io/crates/simdutf8/0.1.5) | 0.1.5 | MIT OR Apache-2.0 |
| [simplecss](https://crates.io/crates/simplecss/0.2.2) | 0.2.2 | Apache-2.0 OR MIT |
| [siphasher](https://crates.io/crates/siphasher/1.0.5) | 1.0.5 | MIT OR Apache-2.0 |
| [skrifa](https://crates.io/crates/skrifa/0.44.0) | 0.44.0 | MIT OR Apache-2.0 |
| [skrifa](https://crates.io/crates/skrifa/0.49.0) | 0.49.0 | MIT OR Apache-2.0 |
| [skrifa](https://crates.io/crates/skrifa/0.50.0) | 0.50.0 | MIT OR Apache-2.0 |
| [slab](https://crates.io/crates/slab/0.4.12) | 0.4.12 | MIT |
| [slotmap](https://crates.io/crates/slotmap/1.1.1) | 1.1.1 | Zlib |
| [smallvec](https://crates.io/crates/smallvec/1.16.7) | 1.16.7 | MIT OR Apache-2.0 |
| [smol_str](https://crates.io/crates/smol_str/0.3.7) | 0.3.7 | MIT OR Apache-2.0 |
| [snap](https://crates.io/crates/snap/1.1.2) | 1.1.2 | BSD-3-Clause |
| [socket2](https://crates.io/crates/socket2/0.6.7) | 0.6.7 | MIT OR Apache-2.0 |
| [spin](https://crates.io/crates/spin/0.10.1) | 0.10.1 | MIT |
| [spin](https://crates.io/crates/spin/0.9.9) | 0.9.9 | MIT |
| [stable_deref_trait](https://crates.io/crates/stable_deref_trait/1.2.1) | 1.2.1 | MIT OR Apache-2.0 |
| [str_indices](https://crates.io/crates/str_indices/0.4.4) | 0.4.4 | MIT OR Apache-2.0 |
| [strength_reduce](https://crates.io/crates/strength_reduce/0.2.4) | 0.2.4 | MIT OR Apache-2.0 |
| [strict-num](https://crates.io/crates/strict-num/0.1.1) | 0.1.1 | MIT |
| [string-interner](https://crates.io/crates/string-interner/0.20.0) | 0.20.0 | MIT/Apache-2.0 |
| [string_cache](https://crates.io/crates/string_cache/0.8.9) | 0.8.9 | MIT OR Apache-2.0 |
| [string_cache_codegen](https://crates.io/crates/string_cache_codegen/0.5.4) | 0.5.4 | MIT OR Apache-2.0 |
| [stringprep](https://crates.io/crates/stringprep/0.1.5) | 0.1.5 | MIT/Apache-2.0 |
| [strum](https://crates.io/crates/strum/0.28.0) | 0.28.0 | MIT |
| [strum_macros](https://crates.io/crates/strum_macros/0.28.0) | 0.28.0 | MIT |
| [subtle](https://crates.io/crates/subtle/2.6.1) | 2.6.1 | BSD-3-Clause |
| [svg_fmt](https://crates.io/crates/svg_fmt/0.4.5) | 0.4.5 | MIT/Apache-2.0 |
| [svgtypes](https://crates.io/crates/svgtypes/0.16.2) | 0.16.2 | Apache-2.0 OR MIT |
| [swash](https://crates.io/crates/swash/0.2.11) | 0.2.11 | Apache-2.0 OR MIT |
| [symphonia](https://crates.io/crates/symphonia/0.5.5) | 0.5.5 | MPL-2.0 |
| [symphonia-bundle-flac](https://crates.io/crates/symphonia-bundle-flac/0.5.5) | 0.5.5 | MPL-2.0 |
| [symphonia-bundle-mp3](https://crates.io/crates/symphonia-bundle-mp3/0.5.5) | 0.5.5 | MPL-2.0 |
| [symphonia-codec-aac](https://crates.io/crates/symphonia-codec-aac/0.5.5) | 0.5.5 | MPL-2.0 |
| [symphonia-codec-alac](https://crates.io/crates/symphonia-codec-alac/0.5.5) | 0.5.5 | MPL-2.0 |
| [symphonia-codec-pcm](https://crates.io/crates/symphonia-codec-pcm/0.5.5) | 0.5.5 | MPL-2.0 |
| [symphonia-codec-vorbis](https://crates.io/crates/symphonia-codec-vorbis/0.5.5) | 0.5.5 | MPL-2.0 |
| [symphonia-core](https://crates.io/crates/symphonia-core/0.5.5) | 0.5.5 | MPL-2.0 |
| [symphonia-format-caf](https://crates.io/crates/symphonia-format-caf/0.5.5) | 0.5.5 | MPL-2.0 |
| [symphonia-format-isomp4](https://crates.io/crates/symphonia-format-isomp4/0.5.5) | 0.5.5 | MPL-2.0 |
| [symphonia-format-mkv](https://crates.io/crates/symphonia-format-mkv/0.5.5) | 0.5.5 | MPL-2.0 |
| [symphonia-format-ogg](https://crates.io/crates/symphonia-format-ogg/0.5.5) | 0.5.5 | MPL-2.0 |
| [symphonia-format-riff](https://crates.io/crates/symphonia-format-riff/0.5.5) | 0.5.5 | MPL-2.0 |
| [symphonia-metadata](https://crates.io/crates/symphonia-metadata/0.5.5) | 0.5.5 | MPL-2.0 |
| [symphonia-utils-xiph](https://crates.io/crates/symphonia-utils-xiph/0.5.5) | 0.5.5 | MPL-2.0 |
| [syn](https://crates.io/crates/syn/2.0.119) | 2.0.119 | MIT OR Apache-2.0 |
| [syn](https://crates.io/crates/syn/3.0.10) | 3.0.10 | MIT OR Apache-2.0 |
| [synstructure](https://crates.io/crates/synstructure/0.13.2) | 0.13.2 | MIT |
| [synstructure](https://crates.io/crates/synstructure/0.14.0) | 0.14.0 | MIT |
| [sysinfo](https://crates.io/crates/sysinfo/0.31.4) | 0.31.4 | MIT |
| [taffy](https://crates.io/crates/taffy/0.16.1) | 0.16.1 | MIT |
| [tar](https://crates.io/crates/tar/0.4.47) | 0.4.47 | MIT OR Apache-2.0 |
| [tempfile](https://crates.io/crates/tempfile/3.27.0) | 3.27.0 | MIT OR Apache-2.0 |
| [tendril](https://crates.io/crates/tendril/0.4.3) | 0.4.3 | MIT/Apache-2.0 |
| [thiserror](https://crates.io/crates/thiserror/2.0.21) | 2.0.21 | MIT OR Apache-2.0 |
| [thiserror-impl](https://crates.io/crates/thiserror-impl/2.0.21) | 2.0.21 | MIT OR Apache-2.0 |
| [tiff](https://crates.io/crates/tiff/0.11.3) | 0.11.3 | MIT |
| [time](https://crates.io/crates/time/0.3.55) | 0.3.55 | MIT OR Apache-2.0 |
| [time-core](https://crates.io/crates/time-core/0.1.9) | 0.1.9 | MIT OR Apache-2.0 |
| [time-macros](https://crates.io/crates/time-macros/0.2.32) | 0.2.32 | MIT OR Apache-2.0 |
| [tiny-skia](https://crates.io/crates/tiny-skia/0.12.0) | 0.12.0 | BSD-3-Clause |
| [tiny-skia-path](https://crates.io/crates/tiny-skia-path/0.12.0) | 0.12.0 | BSD-3-Clause |
| [tinystr](https://crates.io/crates/tinystr/0.8.5) | 0.8.5 | Unicode-3.0 |
| [tinyvec](https://crates.io/crates/tinyvec/1.13.3) | 1.13.3 | Zlib OR Apache-2.0 OR MIT |
| [tokio](https://crates.io/crates/tokio/1.54.2) | 1.54.2 | MIT |
| [tokio-macros](https://crates.io/crates/tokio-macros/2.7.2) | 2.7.2 | MIT |
| [tokio-rustls](https://crates.io/crates/tokio-rustls/0.26.6) | 0.26.6 | MIT OR Apache-2.0 |
| [toml](https://crates.io/crates/toml/0.8.23) | 0.8.23 | MIT OR Apache-2.0 |
| [toml](https://crates.io/crates/toml/1.2.3+spec-1.1.0) | 1.2.3+spec-1.1.0 | MIT OR Apache-2.0 |
| [toml_datetime](https://crates.io/crates/toml_datetime/0.6.11) | 0.6.11 | MIT OR Apache-2.0 |
| [toml_datetime](https://crates.io/crates/toml_datetime/1.1.3+spec-1.1.0) | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 |
| [toml_edit](https://crates.io/crates/toml_edit/0.22.27) | 0.22.27 | MIT OR Apache-2.0 |
| [toml_edit](https://crates.io/crates/toml_edit/0.25.22+spec-1.1.0) | 0.25.22+spec-1.1.0 | MIT OR Apache-2.0 |
| [toml_parser](https://crates.io/crates/toml_parser/1.1.7+spec-1.1.0) | 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 |
| [toml_write](https://crates.io/crates/toml_write/0.1.2) | 0.1.2 | MIT OR Apache-2.0 |
| [toml_writer](https://crates.io/crates/toml_writer/1.2.0+spec-1.1.0) | 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 |
| [tract-core](https://crates.io/crates/tract-core/0.23.12) | 0.23.12 | MIT OR Apache-2.0 |
| [tract-data](https://crates.io/crates/tract-data/0.23.12) | 0.23.12 | MIT OR Apache-2.0 |
| [tract-extra](https://crates.io/crates/tract-extra/0.23.12) | 0.23.12 | MIT OR Apache-2.0 |
| [tract-hir](https://crates.io/crates/tract-hir/0.23.12) | 0.23.12 | MIT OR Apache-2.0 |
| [tract-linalg](https://crates.io/crates/tract-linalg/0.23.12) | 0.23.12 | MIT OR Apache-2.0 |
| [tract-nnef](https://crates.io/crates/tract-nnef/0.23.12) | 0.23.12 | MIT OR Apache-2.0 |
| [tract-onnx](https://crates.io/crates/tract-onnx/0.23.12) | 0.23.12 | MIT OR Apache-2.0 |
| [tract-onnx-opl](https://crates.io/crates/tract-onnx-opl/0.23.12) | 0.23.12 | MIT OR Apache-2.0 |
| [transpose](https://crates.io/crates/transpose/0.2.3) | 0.2.3 | MIT OR Apache-2.0 |
| [ttf-parser](https://crates.io/crates/ttf-parser/0.25.1) | 0.25.1 | MIT OR Apache-2.0 |
| [typeid](https://crates.io/crates/typeid/1.0.3) | 1.0.3 | MIT OR Apache-2.0 |
| [typenum](https://crates.io/crates/typenum/1.20.1) | 1.20.1 | MIT OR Apache-2.0 |
| [unicode-bidi](https://crates.io/crates/unicode-bidi/0.3.18) | 0.3.18 | MIT OR Apache-2.0 |
| [unicode-bidi-mirroring](https://crates.io/crates/unicode-bidi-mirroring/0.4.0) | 0.4.0 | MIT/Apache-2.0 |
| [unicode-ccc](https://crates.io/crates/unicode-ccc/0.4.0) | 0.4.0 | MIT/Apache-2.0 |
| [unicode-ident](https://crates.io/crates/unicode-ident/1.0.27) | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| [unicode-linebreak](https://crates.io/crates/unicode-linebreak/0.1.5) | 0.1.5 | Apache-2.0 |
| [unicode-normalization](https://crates.io/crates/unicode-normalization/0.1.26) | 0.1.26 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| [unicode-properties](https://crates.io/crates/unicode-properties/0.1.3) | 0.1.3 | MIT/Apache-2.0 |
| [unicode-script](https://crates.io/crates/unicode-script/0.5.9) | 0.5.9 | MIT OR Apache-2.0 |
| [unicode-segmentation](https://crates.io/crates/unicode-segmentation/1.14.0) | 1.14.0 | MIT OR Apache-2.0 |
| [unicode-vo](https://crates.io/crates/unicode-vo/0.1.0) | 0.1.0 | MIT/Apache-2.0 |
| [unicode-width](https://crates.io/crates/unicode-width/0.2.3) | 0.2.3 | MIT OR Apache-2.0 |
| [untrusted](https://crates.io/crates/untrusted/0.9.0) | 0.9.0 | ISC |
| [ureq](https://crates.io/crates/ureq/3.6.0) | 3.6.0 | MIT OR Apache-2.0 |
| [ureq-proto](https://crates.io/crates/ureq-proto/0.7.2) | 0.7.2 | MIT OR Apache-2.0 |
| [url](https://crates.io/crates/url/2.5.9) | 2.5.9 | MIT OR Apache-2.0 |
| [usvg](https://crates.io/crates/usvg/0.49.0) | 0.49.0 | Apache-2.0 OR MIT |
| [utf-8](https://crates.io/crates/utf-8/0.7.6) | 0.7.6 | MIT OR Apache-2.0 |
| [utf8-zero](https://crates.io/crates/utf8-zero/0.8.1) | 0.8.1 | MIT OR Apache-2.0 |
| [utf8_iter](https://crates.io/crates/utf8_iter/1.1.0) | 1.1.0 | Apache-2.0 OR MIT |
| [utf_types](https://crates.io/crates/utf_types/1.0.0) | 1.0.0 | Apache-2.0 OR MIT |
| [uuid](https://crates.io/crates/uuid/1.29.3) | 1.29.3 | Apache-2.0 OR MIT |
| [v_frame](https://crates.io/crates/v_frame/0.3.9) | 0.3.9 | BSD-2-Clause |
| [vcpkg](https://crates.io/crates/vcpkg/0.2.15) | 0.2.15 | MIT/Apache-2.0 |
| [vello_common](https://crates.io/crates/vello_common/0.4.0) | 0.4.0 | Apache-2.0 OR MIT |
| [vello_cpu](https://crates.io/crates/vello_cpu/0.4.0) | 0.4.0 | Apache-2.0 OR MIT |
| [version_check](https://crates.io/crates/version_check/0.9.5) | 0.9.5 | MIT/Apache-2.0 |
| [waker-fn](https://crates.io/crates/waker-fn/1.2.0) | 1.2.0 | Apache-2.0 OR MIT |
| [walkdir](https://crates.io/crates/walkdir/2.5.1) | 2.5.1 | Unlicense/MIT |
| [walkdir](https://crates.io/crates/walkdir/3.1.1) | 3.1.1 | Unlicense OR MIT |
| [wasm-bindgen](https://crates.io/crates/wasm-bindgen/0.2.130) | 0.2.130 | MIT OR Apache-2.0 |
| [wasm-bindgen-macro](https://crates.io/crates/wasm-bindgen-macro/0.2.130) | 0.2.130 | MIT OR Apache-2.0 |
| [wasm-bindgen-macro-support](https://crates.io/crates/wasm-bindgen-macro-support/0.2.130) | 0.2.130 | MIT OR Apache-2.0 |
| [wasm-bindgen-shared](https://crates.io/crates/wasm-bindgen-shared/0.2.130) | 0.2.130 | MIT OR Apache-2.0 |
| [web-time](https://crates.io/crates/web-time/1.1.0) | 1.1.0 | MIT OR Apache-2.0 |
| [web_atoms](https://crates.io/crates/web_atoms/0.1.3) | 0.1.3 | MIT OR Apache-2.0 |
| [webp-lossy](https://crates.io/crates/webp-lossy/0.2.0) | 0.2.0 | MIT OR Apache-2.0 |
| [webpki-roots](https://crates.io/crates/webpki-roots/1.0.12) | 1.0.12 | CDLA-Permissive-2.0 |
| [weezl](https://crates.io/crates/weezl/0.1.12) | 0.1.12 | MIT OR Apache-2.0 |
| [weezl](https://crates.io/crates/weezl/0.2.1) | 0.2.1 | MIT OR Apache-2.0 |
| [winnow](https://crates.io/crates/winnow/0.7.15) | 0.7.15 | MIT |
| [winnow](https://crates.io/crates/winnow/1.0.5) | 1.0.5 | MIT |
| [writeable](https://crates.io/crates/writeable/0.6.4) | 0.6.4 | Unicode-3.0 |
| [x509-parser](https://crates.io/crates/x509-parser/0.18.1) | 0.18.1 | MIT OR Apache-2.0 |
| [xattr](https://crates.io/crates/xattr/1.7.0) | 1.7.0 | MIT OR Apache-2.0 |
| [xmlwriter](https://crates.io/crates/xmlwriter/0.1.0) | 0.1.0 | MIT |
| [y4m](https://crates.io/crates/y4m/0.8.0) | 0.8.0 | MIT |
| [yasna](https://crates.io/crates/yasna/0.6.0) | 0.6.0 | MIT OR Apache-2.0 |
| [yazi](https://crates.io/crates/yazi/0.2.2) | 0.2.2 | Apache-2.0 OR MIT |
| [yoke](https://crates.io/crates/yoke/0.8.4) | 0.8.4 | Unicode-3.0 |
| [yoke-derive](https://crates.io/crates/yoke-derive/0.8.4) | 0.8.4 | Unicode-3.0 |
| [zed-font-kit](https://crates.io/crates/zed-font-kit/0.3.0) | 0.3.0 | MIT OR Apache-2.0 |
| [zeno](https://crates.io/crates/zeno/0.3.3) | 0.3.3 | Apache-2.0 OR MIT |
| [zerocopy](https://crates.io/crates/zerocopy/0.8.66) | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT |
| [zerocopy-derive](https://crates.io/crates/zerocopy-derive/0.8.66) | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT |
| [zerofrom](https://crates.io/crates/zerofrom/0.1.8) | 0.1.8 | Unicode-3.0 |
| [zerofrom-derive](https://crates.io/crates/zerofrom-derive/0.1.8) | 0.1.8 | Unicode-3.0 |
| [zeroize](https://crates.io/crates/zeroize/1.9.2) | 1.9.2 | Apache-2.0 OR MIT |
| [zeroize_derive](https://crates.io/crates/zeroize_derive/1.5.0) | 1.5.0 | Apache-2.0 OR MIT |
| [zerotrie](https://crates.io/crates/zerotrie/0.2.5) | 0.2.5 | Unicode-3.0 |
| [zerovec](https://crates.io/crates/zerovec/0.11.9) | 0.11.9 | Unicode-3.0 |
| [zerovec-derive](https://crates.io/crates/zerovec-derive/0.11.7) | 0.11.7 | Unicode-3.0 |
| [zip](https://crates.io/crates/zip/4.6.1) | 4.6.1 | MIT |
| [zlib-rs](https://crates.io/crates/zlib-rs/0.6.10) | 0.6.10 | Zlib |
| [zmij](https://crates.io/crates/zmij/1.0.23) | 1.0.23 | MIT |
| [zopfli](https://crates.io/crates/zopfli/0.8.4) | 0.8.4 | Apache-2.0 |
| [zune-core](https://crates.io/crates/zune-core/0.5.5) | 0.5.5 | MIT OR Apache-2.0 OR Zlib |
| [zune-inflate](https://crates.io/crates/zune-inflate/0.2.55) | 0.2.55 | MIT OR Apache-2.0 OR Zlib |
| [zune-jpeg](https://crates.io/crates/zune-jpeg/0.5.17) | 0.5.17 | MIT OR Apache-2.0 OR Zlib |
