#!/bin/bash
# ./build.sh            build "target/Myosaic.app"
# ./build.sh test       unit tests, clippy, the text contrast check and the extension's rules
# ./build.sh probe      check that YouTube Music's page still works with ui/bridge.js (muted, signed out)
# ./build.sh install    build, then copy to /Applications
# ./build.sh extension  the Edge and Chrome extension, as target/extension and a zip (needs Node)
# ./build.sh dmg        build one disk image for Apple silicon and Intel Macs (needs both Rust targets)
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
    if command -v node >/dev/null; then node ui/tone.test.mjs || tests=1; node extension/match.test.mjs || tests=1; else echo "skipped the contrast check and the extension's tests: no node"; fi
    wait "$lint" || tests=1
    exit "$tests" ;;
  probe) CARGO_TARGET_DIR=target/probe exec cargo run --locked --features probe -- "${@:2}" ;;
  extension)
    node extension/build.mjs
    ZIP="target/Myosaic-extension-$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1).zip"
    rm -f "$ZIP"
    ditto -c -k --norsrc --noextattr target/extension "$ZIP"
    echo "Built $ZIP"
    exit ;;
  ""|install|dmg) ;;
  *) sed -n '2,7p' "$0"; exit 2 ;;
esac

VERSION=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
if [[ "${1:-}" == dmg ]]; then
  BUILT=target/universal
  mkdir -p "$BUILT"
  for plist in macos/*Info.plist; do
    grep -q "<string>$VERSION</string>" "$plist" || { echo "$plist doesn't say version $VERSION"; exit 1; }
  done
  for arch in aarch64 x86_64; do cargo build --release --locked --target "$arch-apple-darwin"; done
  for bin in myosaic myosaic-shell; do
    lipo -create -output "$BUILT/$bin" "target/aarch64-apple-darwin/release/$bin" "target/x86_64-apple-darwin/release/$bin"
  done
else
  BUILT=target/release
  cargo build --release --locked
fi
APP="target/Myosaic.app"
rm -rf "$APP"
SHELL_APP="$APP/Contents/Helpers/Myosaic Shell.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$SHELL_APP/Contents/MacOS"
cp "$BUILT/myosaic" "$APP/Contents/MacOS/Myosaic"
cp macos/Info.plist "$APP/Contents/Info.plist"
cp macos/AppIcon.icns LICENSE "$APP/Contents/Resources/"
cp ui/vendor/LICENSE "$APP/Contents/Resources/LICENSE-xterm"
cp "$BUILT/myosaic-shell" "$SHELL_APP/Contents/MacOS/MyosaicShell"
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

if [[ "${1:-}" == dmg ]]; then
  STAGE=target/dmg
  DMG="target/Myosaic-$VERSION.dmg"
  rm -rf "$STAGE" "$DMG"
  mkdir "$STAGE"
  ditto "$APP" "$STAGE/Myosaic.app"
  ln -s /Applications "$STAGE/Applications"
  # Busy cloud machines sometimes fail this once.
  for try in 1 2 3; do hdiutil create -quiet -volname Myosaic -srcfolder "$STAGE" -format UDZO -ov "$DMG" && break; sleep 5; done
  hdiutil verify -quiet "$DMG"
  echo "Built $DMG"
fi
