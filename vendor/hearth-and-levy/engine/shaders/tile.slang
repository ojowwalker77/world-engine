// How a card is stored. The format is made for this camera:
//
//   Without perspective, a flat leaf is an exact plane on every card: its depth changes by the same
//   amount from texel to texel. So a tile of 8 x 8 texels lists the few flat surfaces it shows,
//   and a texel only says which of them it belongs to.
//   Most of a card is empty. Empty tiles take no space at all.
//   There are no smaller copies. Every pixel averages many frames that are shifted by parts of a
//   pixel, so it looks at all the texels it covers by itself.
//
// A card is one buffer. It starts with a directory: for every heading and every tile the place of
// its first word, or zero if it is empty. A tile is 16 words with one byte per texel, followed by
// up to eight surfaces of four words each.
//
//   texel    zero if empty, or one of 224 codes: 4 steps of coverage x 7 blends x 8 surfaces
//   surface  15 bits depth in the middle of the tile, 1 bit leaf or solid, 2 x 8 bits slope
//            3 x 8 bits darkest colour, 8 bits normal to the right, in the middle of the tile
//            3 x 8 bits brightest colour, 8 bits normal upward
//            4 x 8 bits bend of both normals, to the right and down
//
// Lengths are measured in texels.
#pragma once
#include "shared.slang"

static const uint MAX_SURFACES = 8u;
static const uint TEXEL_WORDS = 16u;
static const uint SURFACE_WORDS = 4u;
static const uint BLENDS = 7u;
static const float STEEPEST_DEPTH = 8.0; // texels of depth per texel
static const float WIDEST_NORMAL = 1.5; // in the middle of the tile, which may lie beside the surface
static const float STRONGEST_BEND = 0.35; // of the normal per texel

struct Surface {
  float3 depth; // in the middle of the tile, then its slope to the right and down
  float leaf;
  float3 normalX; float3 normalY; // the same for both parts of the normal
  float3 dark; float3 bright; // square-root encoded
};

struct TexelCode {
  float coverage; // quarters, which is all that two by two samples can tell
  float blend; // from the dark to the bright colour of the surface
  uint surface;
};

// The place of a texel seen from the middle of its tile, ready for the slopes above.
float3 placeInTile(uint2 texel) { return float3(1.0, float2(texel % TILE) - 3.5); }

uint packTexel(TexelCode code) {
  return uint(code.coverage * 4.0) + 4u * (uint(round(code.blend * float(BLENDS - 1u))) + BLENDS * code.surface);
}

TexelCode unpackTexel(uint bits) {
  let rest = (bits - 1u) / 4u;
  return TexelCode(float((bits - 1u) % 4u + 1u) * 0.25, float(rest % BLENDS) / float(BLENDS - 1u), rest / BLENDS);
}

// Small bends get finer steps than strong ones.
uint packBends(float4 bends) { return packSnorm4x8(sign(bends) * sqrt(abs(bends) / STRONGEST_BEND)); }

float4 unpackBends(uint bits) {
  let root = unpackSnorm4x8ToFloat(bits);
  return root * abs(root) * STRONGEST_BEND;
}

// Three bytes of colour and one of a normal.
uint packColour(float3 colour, float normal) {
  return packUnorm4x8(float4(colour, normal / WIDEST_NORMAL * 0.5 + 0.5));
}

float normalIn(float bits) { return (bits * 2.0 - 1.0) * WIDEST_NORMAL; }

uint4 packSurface(Surface s, float depthRadius) {
  let depth = uint(round(clamp(s.depth.x / depthRadius * 0.5 + 0.5, 0.0, 1.0) * 32767.0));
  let slope = packSnorm4x8(float4(0.0, 0.0, s.depth.yz / STEEPEST_DEPTH));
  return uint4(
    (depth << 1u) | uint(s.leaf) | slope,
    packColour(s.dark, s.normalX.x), packColour(s.bright, s.normalY.x),
    packBends(float4(s.normalX.yz, s.normalY.yz))
  );
}

Surface unpackSurface(uint4 words, float depthRadius) {
  let depth = (float((words.x >> 1u) & 0x7fffu) / 32767.0 * 2.0 - 1.0) * depthRadius;
  let dark = unpackUnorm4x8ToFloat(words.y);
  let bright = unpackUnorm4x8ToFloat(words.z);
  let bends = unpackBends(words.w);
  return Surface(
    float3(depth, unpackSnorm4x8ToFloat(words.x).zw * STEEPEST_DEPTH), float(words.x & 1u),
    float3(normalIn(dark.a), bends.xy), float3(normalIn(bright.a), bends.zw),
    dark.rgb, bright.rgb
  );
}
