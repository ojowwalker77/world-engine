// Where the tiles of the characters lie, for every pass that looks at them.
#pragma once
#include "view.slang"

float groundContact(ActorTile tile) {
  return max(0.0, tile.water.y - 1.0);
}

float centreHeight(ActorTile tile) {
  return lerp(1.12, 0.45, groundContact(tile)) + 0.4 * min(0.0, tile.water.y);
}

// Tiles lie on whole pixels, so that nothing is resampled when they are laid over the image.
float2 tileCorner(ActorTile tile) {
  return round(screenPosition(tile.middle) - view.tilePixels * 0.5);
}

float heightToEye(float3 p) { return dot(p - view.focus, view.toEye); }

// Place in the tile that the sun sees: -1 to 1 across, and the distance toward the sun in metres.
float3 sunPlace(ActorTile tile, float3 p) {
  return mul(basisAround(view.sunDirection), p - tile.middle) * float3(float2(2.0 / TILE_METRES), 1.0);
}

static const float SUN_RANGE = 4.0; // metres covered by the depth of a sun tile

// Whether the sun gets past what a texel of a sun tile holds. An empty texel stops nothing.
float sunPasses(float depth, float height) {
  return select(depth >= 1.0 || (0.5 - depth) * SUN_RANGE < height + 0.025, 1.0, 0.0);
}
