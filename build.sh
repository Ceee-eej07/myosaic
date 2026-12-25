#!/bin/bash
# ./build.sh            build "target/Myosaic.app"
# ./build.sh test       unit tests, clippy and the text contrast check
# ./build.sh probe      check that YouTube Music's page still works with ui/bridge.js (muted, signed out)
# ./build.sh install    build, then copy to /Applications
set -euo pipefail
cd "$(dirname "$0")"
# The Command Line Tools' default SDK link matches their linker; the newest SDK may not.
SDK="$(xcode-select -p)/SDKs/MacOSX.sdk"
if [[ -z "${SDKROOT:-}" && -d "$SDK" ]]; then export SDKROOT="$SDK"; fi
export MACOSX_DEPLOYMENT_TARGET=14.0

case "${1:-}" in
  test)
    # Side by side, each with its own build folder so neither waits for the other's lock.
    CARGO_TARGET_DIR=target/lint cargo clippy -j 4 --locked --all-targets --all-features -- -D warnings & lint=$!
    cargo test -j 4 --locked && tests=0 || tests=$?
    if command -v node >/dev/null; then node ui/tone.test.mjs || tests=1; else echo "skipped ui/tone.test.mjs: no node"; fi
    wait "$lint" || tests=1
    exit "$tests" ;;
  probe) CARGO_TARGET_DIR=target/probe exec cargo run --locked --features probe -- "${@:2}" ;;
  ""|install) ;;
  *) sed -n '2,5p' "$0"; exit 2 ;;
esac

cargo build --release --locked
APP="target/Myosaic.app"
rm -rf "$APP"
SHELL_APP="$APP/Contents/Helpers/Myosaic Shell.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$SHELL_APP/Contents/MacOS"
cp target/release/myosaic "$APP/Contents/MacOS/Myosaic"
cp macos/Info.plist "$APP/Contents/Info.plist"
cp macos/AppIcon.icns "$APP/Contents/Resources/"
cp target/release/myosaic-shell "$SHELL_APP/Contents/MacOS/MyosaicShell"
cp macos/Shell-Info.plist "$SHELL_APP/Contents/Info.plist"
# The helper that runs the terminal's shells is outside the sandbox. The player stays inside.
codesign --force --sign - --options runtime "$SHELL_APP"
codesign --force --sign - --options runtime --entitlements macos/app.entitlements "$APP"
codesign --verify --strict "$APP"
echo "Built $APP"

if [[ "${1:-}" == install ]]; then
  rm -rf "/Applications/Myosaic.app"
  ditto "$APP" "/Applications/Myosaic.app"
  echo "Installed in /Applications"
fi
