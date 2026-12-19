// Reads the ground layers.
#pragma once
#include "world.slang"

// The share of every ground layer. They add up to about one.
Array<float, GROUND_LAYERS> groundBlend(float2 p) {
  let a = soil.SampleLevel(linearRepeat, float3(p / WINDOW, 0), 0.0);
  let b = soil.SampleLevel(linearRepeat, float3(p / WINDOW, 1), 0.0);
  return { a.x, a.y, a.z, a.w, b.x, b.y, b.z, b.w };
}
