// The visible surface under a pixel, and rays that start from it. Expects rays.slang.
#pragma once
#include "rays.slang"

[[vk::binding(32)]] Texture2D<float4> albedoBuffer;
[[vk::binding(33)]] Texture2D<float4> normalBuffer;
[[vk::binding(34)]] Texture2D<float> depthBuffer;

static const float NEAR_REACH = 0.8; // metres covered by screen-space rays
static const int NEAR_STEPS = 12;
static const float NEAR_THICKNESS = 0.2;

struct Surface {
  float3 position;
  float height; // toward the eye, relative to the focus plane
  float3 normal;
  float3 albedo;
  bool leaf;
};

Surface loadSurface(int2 pixel) {
  let albedo = albedoBuffer[pixel];
  let normal = normalBuffer[pixel].xyz;
  let depth = depthBuffer[pixel];
  let position = worldPosition(float2(pixel) + 0.5, depth) + view.toEye * 0.02;
  return Surface(position, fromDepth(depth), normalize(normal), albedo.rgb * albedo.rgb, albedo.a > 0.5);
}

// Follows a ray through the depth buffer to catch grass blades and single leaves.
// Orthographic depth is linear, so each step is a plain addition.
int2 nearHit(int2 pixel, float height, float3 direction, float reach) {
  let across = float2(dot(direction, view.right), -dot(direction, view.up)) * view.pixelsPerMetre;
  let climb = dot(direction, view.toEye);
  let bias = 1.5 / view.pixelsPerMetre;
  let offset = random();
  // Cap steps to the screen-space pixel span of the ray so zoomed-out views don't re-sample the same pixel.
  let span = length(across) * reach;
  let steps = clamp(int(ceil(span)) + 1, 2, NEAR_STEPS);
  let invSteps = 1.0 / float(steps);
  var prev = pixel;
  for (var i = 0; i < steps; i++) {
    let u = (float(i) + offset) * invSteps;
    let t = reach * u * sqrt(u);
    let q = int2(floor(float2(pixel) + 0.5 + across * t));
    if (all(q == prev)) { continue; }
    prev = q;
    if (!onScreen(q)) { break; }
    let gap = fromDepth(depthBuffer[q]) - (height + climb * t);
    if (gap > bias && gap < bias + NEAR_THICKNESS) { return q; }
  }
  return int2(-1);
}

// Light bends as it enters water. A ray from the bed therefore starts where its light came in,
// a little below the surface so that floating leaves still block it.
float3 leaveWater(float3 p, float3 direction) {
  let level = waterLevel(p.xz);
  let depth = level - p.y;
  let across = direction.xz / REFRACTION;
  let shift = across / sqrt(1.0 - dot(across, across)) * depth;
  return float3(p.x + shift.x, level, p.z + shift.y) - direction * min(depth, 0.12);
}

float reaches(Surface s, int2 pixel, float3 direction, float distance) {
  if (nearHit(pixel, s.height, direction, min(distance, NEAR_REACH)).x >= 0) { return 0.0; }
  return visibility(s.position, direction, distance);
}

// Seeding by world pixel keeps the noise pattern fixed to the ground while panning.
uint pixelHash(int2 pixel) {
  let worldPixel = int2(view.origin) + (pixel - int2(view.size) / 2) * int2(1, -1);
  return scramble(asuint(worldPixel.x) + scramble(asuint(worldPixel.y)));
}

// An R2 sequence per pixel converges faster than plain random numbers.
float2 sequence(uint hash, uint dimension, uint index) {
  let base = float2(float(scramble(hash + dimension) >> 8u), float(scramble(hash + dimension + 77u) >> 8u)) / 16777216.0;
  return frac(base + float(index % 4096u) * float2(0.7548776662, 0.569840291));
}

// The point on the sun a pixel looks at this frame. The sun and light passes must agree on it.
float3 sunTarget(uint hash) { return sunSample(sequence(hash, 2u, view.frame)); }
