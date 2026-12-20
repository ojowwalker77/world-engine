#!/usr/bin/env bash
# Compiles the iso renderer's Slang shaders to SPIR-V, one file per entry point, into
# vendor/hearth-and-levy/engine/spirv. Run it after changing a shader; the Rust build reads the
# .spv files and needs no shader compiler. Needs `slangc` (Vulkan SDK, or SLANGC=/path/to/slangc).
#
# An entry point is a line such as `// entry: lightMain compute`. Those that end with "rays" are
# built twice: lightMain walks voxels, lightMainHardware uses ray tracing hardware.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
src="$here/vendor/hearth-and-levy/engine/shaders"
out="$here/vendor/hearth-and-levy/engine/spirv"
slangc="${SLANGC:-slangc}"
rm -rf "$out"
mkdir -p "$out"
for module in "$src"/*.slang; do
  while read -r _ _ function stage kind _; do
    variants=("$function")
    [[ "${kind:-}" == "rays" ]] && variants+=("${function}Hardware")
    for variant in "${variants[@]}"; do
      defines=()
      [[ "$variant" != "$function" ]] && defines=(-D HARDWARE_RAYS)
      "$slangc" "$module" -entry "$function" -stage "$stage" ${defines[@]+"${defines[@]}"} -target spirv -profile spirv_1_6 \
        -fvk-use-entrypoint-name -matrix-layout-row-major -O3 -warnings-disable 41012 -I "$src" \
        -o "$out/$variant.spv" </dev/null &
    done
  done < <(grep -E '^// entry: ' "$module")
done
wait
echo "$(ls "$out" | wc -l) shaders in $out"
