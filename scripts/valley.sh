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
  # First run imports the project (shaders, scene), then plays it.
  "$godot_bin" --headless --path godot --import >/dev/null 2>&1 || true
  if [[ "$1" == "--corner" ]]; then
    shift
    exec "$godot_bin" --path godot corner/corner.tscn "$@"
  fi
  exec "$godot_bin" --path godot
fi
