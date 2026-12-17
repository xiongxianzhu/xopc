#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
case "${1:-$(uname -m)}" in
 arm64) cpu=arm64; target=aarch64-apple-darwin ;;
 x86_64|x64) cpu=x86_64; target=x86_64-apple-darwin ;;
 *) echo 'usage: build-mac.sh [arm64|x86_64|x64]' >&2; exit 2 ;;
esac
plist=apps/macos/Info.plist
MACOSX_DEPLOYMENT_TARGET="$(/usr/libexec/PlistBuddy -c 'Print :LSMinimumSystemVersion' "$plist")"
SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
sdk_version="$(xcrun --sdk macosx --show-sdk-version)"
export MACOSX_DEPLOYMENT_TARGET SDKROOT

check_sdk() {
  local metadata
  metadata="$(xcrun otool -l "$1" | awk '/cmd LC_BUILD_VERSION/{build=1}
    build && $1=="minos"{min=$2} build && $1=="sdk"{print min, $2; build=0}')"
  echo "$1: minOS SDK = $metadata"
  if [[ "$metadata" != "$MACOSX_DEPLOYMENT_TARGET $sdk_version" ]]; then
    echo "Expected minOS $MACOSX_DEPLOYMENT_TARGET and SDK $sdk_version" >&2
    exit 1
  fi
}

cargo build --locked --manifest-path core/Cargo.toml --release --target "$target"
# Keep the final link distinct from a standalone Cargo build using the host defaults.
cargo rustc --locked --manifest-path apps/mcp/Cargo.toml --target-dir "$PWD/core/target" \
  --release --target "$target" --bin xopc-mcp -- -C "metadata=xopc-$MACOSX_DEPLOYMENT_TARGET-$sdk_version"
check_sdk "$PWD/core/target/$target/release/xopc-mcp"
lib="$PWD/core/target/$target/release/libxopc_core.a"
# SwiftPM's Swift Build engine can record the deployment target as the SDK.
# Link directly against the selected macOS SDK and the Rust static library.
bin="$PWD/apps/macos/.build/package-$cpu"
mkdir -p "$bin"
printf 'module CXOpc { header "%s" export * }\n' "$PWD/apps/macos/Sources/CXOpc/include/CXOpc.h" > "$bin/module.modulemap"
xcrun swiftc -swift-version 6 -parse-as-library -O -whole-module-optimization \
  -target "$cpu-apple-macosx$MACOSX_DEPLOYMENT_TARGET" -sdk "$SDKROOT" \
  -I "$bin" -Xlinker -dead_strip apps/macos/Sources/XOpc/*.swift "$lib" -o "$bin/xopc"
check_sdk "$bin/xopc"
stage="dist/$cpu"
app="$stage/xopc.app"
mkdir -p "$app/Contents/Helpers" "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin/xopc" "$app/Contents/MacOS/"
cp "$PWD/core/target/$target/release/xopc-mcp" "$app/Contents/Helpers/"
codesign --force --sign - "$app/Contents/Helpers/xopc-mcp"
cp "$plist" "$app/Contents/"
if [[ -f apps/macos/xopc.icns ]]; then cp apps/macos/xopc.icns "$app/Contents/Resources/"; fi
codesign --force --sign - "$app"
codesign --verify --strict "$app"
file "$app/Contents/MacOS/xopc"
if [[ "${DMG:-0}" == 1 ]]; then
  version="$(/usr/libexec/PlistBuddy -c "Print :CFBundleShortVersionString" "$plist")"
  image="dist/xopc-${version}-macos-${cpu/x86_64/x64}.dmg"
  tmp="$(mktemp -d dist/.xopc-dmg.XXXXXX)"
  trap 'rm -rf -- "$tmp"' EXIT
  package_dmg() {
    uv run --no-project --with dmgbuild==1.6.7 dmgbuild -s scripts/dmg-settings.py \
      -D "app=$app" -D "format=$1" "xopc $version" "$tmp/$1.dmg" &&
      hdiutil verify "$tmp/$1.dmg" >/dev/null
  }
  format=UDZO
  if ! package_dmg "$format"; then
    echo "Retrying image creation with UDBZ" >&2
    format=UDBZ
    package_dmg "$format"
  fi
  mv -f "$tmp/$format.dmg" "$image"
  echo "$image"
fi
