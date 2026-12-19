#!/usr/bin/env bash
# Build the Godot bridge (release) and put it where the Godot project looks for it.
# Then open godot/project.godot in Godot 4.6+ and press Play, or pass --run to launch it
# (--corner opens the look-target corner instead; anything after it goes to Godot, e.g.
# --corner -- --bench 20).
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release -p we-view

case "$(uname -s)" in
  Darwin) lib=libwe_view.dylib ;;
  Linux) lib=libwe_view.so ;;
  *) lib=we_view.dll ;;
esac
mkdir -p godot/addons/world_engine/bin
cp "${CARGO_TARGET_DIR:-target}/release/$lib" godot/addons/world_engine/bin/
echo "Copied $lib into godot/addons/world_engine/bin/"

if [[ "${1:-}" == "--run" || "${1:-}" == "--corner" ]]; then
  godot_bin="${GODOT:-}"
  if [[ -z "$godot_bin" ]]; then
    if [[ -x /Applications/Godot.app/Contents/MacOS/Godot ]]; then
      godot_bin=/Applications/Godot.app/Contents/MacOS/Godot
    else
      godot_bin=godot
    fi
  fi
  # No separate `--import` pass: the project has only scripts, scenes and shaders, which load
  # without importing. On Godot 4.8 (macOS) a headless editor import of a fresh project with our
  # extension loaded crashes while loading the editor, and each crash pops a macOS
  # "Godot quit unexpectedly" dialog even though the game then opens fine.
  if [[ "$1" == "--corner" ]]; then
    shift
    exec "$godot_bin" --path godot corner/corner.tscn "$@"
  fi
  shift
  exec "$godot_bin" --path godot valley/valley.tscn "$@"
fi
