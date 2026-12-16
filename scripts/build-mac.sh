#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
case "${1:-$(uname -m)}" in
 arm64) cpu=arm64; target=aarch64-apple-darwin ;;
 x86_64|x64) cpu=x86_64; target=x86_64-apple-darwin ;;
 *) echo 'usage: build-mac.sh [arm64|x86_64]' >&2; exit 2 ;;
esac
export MACOSX_DEPLOYMENT_TARGET=15.0
cargo build --locked --manifest-path core/Cargo.toml --release --target "$target"
cargo build --locked --manifest-path apps/mcp/Cargo.toml --target-dir "$PWD/core/target" --release --target "$target"
lib="$PWD/core/target/$target/release/libxopc_core.a"
args=(--package-path apps/macos --scratch-path "$PWD/apps/macos/.build/xopc-$cpu" -c release --triple "$cpu-apple-macosx15.0" -Xlinker "$lib")
swift build "${args[@]}"
bin="$(swift build "${args[@]}" --show-bin-path)"
stage="dist/$cpu"
app="$stage/xopc.app"
mkdir -p "$app/Contents/Helpers" "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin/xopc" "$app/Contents/MacOS/"
cp "$PWD/core/target/$target/release/xopc-mcp" "$app/Contents/Helpers/"
codesign --force --sign - "$app/Contents/Helpers/xopc-mcp"
cp apps/macos/Info.plist "$app/Contents/"
if [[ -f apps/macos/xopc.icns ]]; then cp apps/macos/xopc.icns "$app/Contents/Resources/"; fi
codesign --force --sign - "$app"
codesign --verify --strict "$app"
file "$app/Contents/MacOS/xopc"
if [[ "${DMG:-0}" == 1 ]]; then
  version="$(/usr/libexec/PlistBuddy -c "Print :CFBundleShortVersionString" apps/macos/Info.plist)"
  image="dist/xopc-${version}-macos-${cpu/x86_64/x64}.dmg"
  if ! hdiutil create -ov -fs HFS+ -format UDZO -srcfolder "$stage" -volname xopc "$image" ||
     ! hdiutil verify "$image" >/dev/null; then
    echo "Retrying image creation with UDBZ" >&2
    hdiutil create -ov -size 48m -fs HFS+ -format UDBZ -srcfolder "$stage" -volname "xopc $version" "$image"
    hdiutil verify "$image" >/dev/null
  fi
fi
