// Ray queries against the world. They are answered by ray tracing hardware where there is some, and by
// walking through voxels otherwise.
#pragma once
#include "view.slang"
#include "world.slang"
#include "terrain.slang"
#include "soil.slang"

[[vk::binding(0)]] ConstantBuffer<View> view;
[[vk::binding(1)]] ConstantBuffer<World> world;
[[vk::binding(2)]] Texture2D<float4> heights;
[[vk::binding(3)]] SamplerState linearRepeat;
[[vk::binding(4)]] Texture2DArray<float4> soil;
[[vk::binding(5)]] Texture2DArray<float4> groundAlbedo;
[[vk::binding(7)]] StructuredBuffer<Cell> cells;

static const float FAR = 400.0;

struct Matter {
  float3 albedo;
  float3 normal; // zero for foliage, which scatters in all directions
};

Matter groundMatter(float2 p) {
  var blend = groundBlend(p);
  var albedo = float3(0.0);
  var total = 0.0;
  for (var layer = 0u; layer < GROUND_LAYERS; layer++) {
    if (blend[layer] < 0.01) { continue; }
    albedo += blend[layer] * groundAlbedo.SampleLevel(linearRepeat, float3(p / GROUND_METRES, layer), 7.0).rgb;
    total += blend[layer];
  }
  // Water darkens the bed below it on the way in and out.
  let depth = max(0.0, waterLevel(p) - groundHeight(p));
  return Matter(albedo / max(total, 0.01) * exp(-2.4 * depth * world.waterAbsorption), groundNormal(p));
}

#ifdef HARDWARE_RAYS
#include "triangles.slang"
#else
#include "voxels.slang"
#endif

float visibility(float3 origin, float3 direction, float limit) {
  return select(traceRay(origin, direction, limit, true).distance >= 0.0, 0.0, 1.0);
}
