#!/usr/bin/env bash
# Build the iOS Xcode project for the corner (the look target) in build/ios/.
#
# 1. Builds the Godot bridge for iPhone (aarch64-apple-ios) and puts it where the iOS export
#    looks for it; Godot's export wraps the dylib into a framework itself.
# 2. Draws the app icon in code (scripts/ios-icon.gd).
# 3. Exports the Godot project as an Xcode project (export_presets.cfg, preset "iOS").
#
# Needs macOS with Xcode (to link for iOS), Godot 4.8 and its iOS export template. Set GODOT to
# the Godot binary if it is not on PATH or in /Applications. Then open
# build/ios/world-engine.xcodeproj in Xcode, pick your team under Signing & Capabilities, plug in
# the phone and press Run.
#
# `--build` also compiles the Xcode project without signing, to check that it links (CI does).
set -euo pipefail
cd "$(dirname "$0")/.."

rustup target add aarch64-apple-ios >/dev/null
IPHONEOS_DEPLOYMENT_TARGET=16.0 cargo build --release -p we-view --target aarch64-apple-ios
mkdir -p godot/addons/world_engine/bin
cp "${CARGO_TARGET_DIR:-target}/aarch64-apple-ios/release/libwe_view.dylib" \
  godot/addons/world_engine/bin/libwe_view.ios.dylib
echo "Copied libwe_view.ios.dylib into godot/addons/world_engine/bin/"

godot_bin="${GODOT:-}"
if [[ -z "$godot_bin" ]]; then
  if [[ -x /Applications/Godot.app/Contents/MacOS/Godot ]]; then
    godot_bin=/Applications/Godot.app/Contents/MacOS/Godot
  else
    godot_bin=godot
  fi
fi

"$godot_bin" --headless --path godot -s "$PWD/scripts/ios-icon.gd"
rm -rf build/ios
mkdir -p build/ios
# The export imports the project first; it prints a warning that it cannot build the .ipa
# itself (project-only export), which is expected.
"$godot_bin" --headless --path godot --export-debug "iOS" "$PWD/build/ios/world-engine.ipa"
test -d build/ios/world-engine.xcodeproj
echo "Xcode project: build/ios/world-engine.xcodeproj"

if [[ "${1:-}" == "--build" ]]; then
  xcodebuild -project build/ios/world-engine.xcodeproj -scheme world-engine -configuration Debug \
    -sdk iphoneos -destination 'generic/platform=iOS' \
    CODE_SIGNING_ALLOWED=NO CODE_SIGNING_REQUIRED=NO build | tail -n 20
fi
