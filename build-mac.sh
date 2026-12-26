#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
umask 077
base="$(pwd -P)"
target="${CARGO_TARGET_DIR:-$base/target}"
args=()
name="BookManager"
id="com.bookmanager.native"
output="$base/dist"
secondary=""
if [ "${1:-}" = "--visual-checks" ]; then
    args=(--features visual-checks)
    name="BookManager QA"
    id="$id.qa"
elif [ "$#" = 3 ] && [ "$1" = "--stage" ]; then
    output="$(cd "$2" && pwd -P)"
    case "$3" in
        aarch64-apple-darwin|x86_64-apple-darwin) secondary="$target/$3/release/bookmanager-native" ;;
        *) exit 2 ;;
    esac
    if [ "$(dirname "$output")" != "$base/dist" ] || [[ "${output##*/}" != .bookmanager-all.* ]] ||
        [ -e "$output/$name.app" ] || [ -L "$output/$name.app" ]; then
        echo "배포용 임시 폴더를 확인하세요." >&2
        exit 2
    fi
elif [ "$#" != 0 ]; then
    printf '사용법  bash build-mac.sh [--visual-checks]\n' >&2
    exit 2
fi
if ! command -v cargo >/dev/null && [ -x "$base/.cache/native-dev/cargo/bin/cargo" ]; then
    export CARGO_HOME="$base/.cache/native-dev/cargo"
    export RUSTUP_HOME="$base/.cache/native-dev/rustup"
    export PATH="$CARGO_HOME/bin:$PATH"
fi
cargo build --release --locked --bin bookmanager-native "${args[@]+"${args[@]}"}"
mkdir -p "$base/dist"
dest="$output/$name.app"
if [ -e "$dest" ] || [ -L "$dest" ]; then
    if [ -L "$dest" ] || [ ! -f "$dest/Contents/Resources/bookmanager-build" ] ||
        [ "$(plutil -extract CFBundleIdentifier raw "$dest/Contents/Info.plist")" != "$id" ]; then
        printf '출력 위치에 다른 앱이 있습니다. 기존 앱을 보관한 뒤 다시 시도하세요.\n' >&2
        exit 1
    fi
fi
work="$(mktemp -d "$output/.bookmanager.XXXXXXXX")"
trap 'if [ ! -e "$work/previous.app" ]; then rm -rf -- "$work"; fi' EXIT
app="$work/$name.app"
exe="$app/Contents/MacOS/BookManager"
res="$app/Contents/Resources"
mkdir -p "$app/Contents/MacOS" "$res/assets"
cp Info.plist "$app/Contents/Info.plist"
plutil -replace CFBundleIdentifier -string "$id" "$app/Contents/Info.plist"
plutil -replace CFBundleDisplayName -string "$name" "$app/Contents/Info.plist"
cp assets/BookManager.icns LICENSE THIRD_PARTY_NOTICES.md "$res/"
cp assets/*.txt "$res/assets/"
mkdir -p "$res/third_party/gpui_platform_apple" "$res/third_party/gpui_renderer_d3d11"
cp third_party/README.md "$res/third_party/"
for package in gpui_platform_apple gpui_renderer_d3d11; do
    cp "third_party/$package/LICENSE-APACHE" "$res/third_party/$package/"
done
if command -v node >/dev/null; then
    node scripts/build-web-client.mjs --if-available
fi
if [ -f dist/bookmanager-web-client.zip ]; then
    cp dist/bookmanager-web-client.zip "$res/"
fi
printf '%s\n' "$id" > "$res/bookmanager-build"
plutil -lint "$app/Contents/Info.plist"
if [ -n "$secondary" ]; then
    # The release driver signs the finished bundle with Developer ID.
    /usr/bin/lipo -create "$target/release/bookmanager-native" "$secondary" -output "$exe"
    for cpu in arm64 x86_64; do
        /usr/bin/lipo "$exe" -verify_arch "$cpu"
    done
else
    cp "$target/release/bookmanager-native" "$exe"
    /usr/bin/codesign --force --sign - --timestamp=none "$app"
    /usr/bin/codesign --verify --deep --strict "$app"
fi
links="$(otool -arch all -L "$exe")"
if grep -Eiq 'WebKit|PDFKit|JavaScriptCore|Electron|Chromium' <<<"$links"; then
    echo "뷰어 의존성 검사 실패" >&2
    exit 1
fi
if [ -d "$dest" ]; then
    mv "$dest" "$work/previous.app"
fi
if ! mv "$app" "$dest"; then
    if [ -d "$work/previous.app" ]; then mv "$work/previous.app" "$dest"; fi
    exit 1
fi
if [ -d "$work/previous.app" ]; then rm -rf -- "$work/previous.app"; fi
printf '%s\n' "$dest"
