// Places in the window of the world that is loaded, and how it wraps around.
#pragma once
#include "shared.slang"

int cellIndex(int2 cell) {
  let wrapped = cell & int2(WINDOW_CELLS - 1);
  return wrapped.y * WINDOW_CELLS + wrapped.x;
}

// Metres from a spot to the edge of the window.
float windowEdge(float2 p) {
  let inside = min(p - world.corner, world.corner + WINDOW - p);
  return min(inside.x, inside.y);
}

static const float GROUND_METRES = 4.0; // one repeat of the ground textures
static const float GROUND_TEXELS = 256.0; // per metre
