// The radiance cache: a dense block of cells around the camera. Expects rays.slang and a storage
// buffer named `cache`.
//
// Each cell keeps the light arriving from all directions (without the sun), its main
// direction, and how much of the sun gets through. Rays end here instead of bouncing on.
//
// The block never grows, however large the world is. It wraps around in all three directions, so
// ground that falls behind hands its cells to the ground ahead. Every cell remembers which place
// it holds. Whoever asks for another place finds it empty.
#pragma once
#include "rays.slang"

static const float FOLIAGE_GAIN = 1.5; // reflected plus transmitted light, relative to albedo

int cacheIndex(int3 cell) {
  let c = cell.xz & int2(CACHE_SIDE - 1);
  return c.x + CACHE_SIDE * (c.y + CACHE_SIDE * ((cell.y + CACHE_LAYERS * 64) % CACHE_LAYERS));
}

// One number per cell of the whole world, up to six kilometres across.
uint placeOf(int3 cell) {
  let c = uint3(cell + int3(2048, 64, 2048));
  return c.x | (c.z << 12u) | (c.y << 24u);
}

CacheCell cacheCell(int3 cell) {
  let found = cache[cacheIndex(cell)];
  if (found.place != placeOf(cell)) { return {}; }
  return found;
}

CacheCell cacheAt(float3 p) { return cacheCell(int3(floor(p / CACHE_CELL))); }

// Jittering the lookup by one cell equals trilinear filtering once samples are averaged.
CacheCell readCache(float3 p) {
  let offset = float3(random(), random(), random()) - 0.5;
  var cell = cacheAt(p + offset * CACHE_CELL);
  if (cell.place == 0u) { cell = cacheAt(p); }
  if (cell.place == 0u) { cell = cacheAt(p + float3(0.0, CACHE_CELL, 0.0)); }
  return cell;
}

// Light leaving a surface toward a ray that just hit it.
float3 shade(Matter matter, float3 p) {
  let light = readCache(p);
  let n = matter.normal;
  if (all(n == float3(0.0))) {
    return matter.albedo * FOLIAGE_GAIN * (light.mean + view.sunColour * light.sun / (4.0 * PI));
  }
  let bounced = light.mean + 2.0 * float3(dot(light.red, n), dot(light.green, n), dot(light.blue, n));
  let direct = view.sunColour * light.sun * max(0.0, dot(n, view.sunDirection)) / PI;
  return matter.albedo * (max(bounced, float3(0.0)) + direct);
}

float3 incoming(float3 origin, float3 direction, float reach) {
  let hit = traceRay(origin, direction, reach, false);
  if (hit.distance >= 0.0) {
    let p = origin + direction * hit.distance;
    return shade(matterAt(hit, p), p);
  }
  // A ray that stopped early asks the cache what lies further along. Open air means sky.
  let end = origin + direction * reach;
  let light = cacheAt(end);
  if (end.y > world.top || light.place == 0u) { return sky(direction); }
  let ahead = 3.0 * float3(dot(light.red, direction), dot(light.green, direction), dot(light.blue, direction));
  return max(light.mean + ahead, float3(0.0));
}

// --- Lantern --------------------------------------------------------------

static const float LANTERN_FULL = 0.05; // irradiance above which every frame gets a lantern ray

struct LanternSample { float3 direction; float distance; float3 irradiance; };

LanternSample sampleLantern(float3 p) {
  let offset = view.lantern.xyz + sphereDirection(random2()) * view.lantern.w - p;
  let distance = length(offset);
  return LanternSample(offset / distance, distance, view.lanternColour / max(distance * distance, 0.04));
}

// The share of frames in which a point needs a lantern ray.
float lanternOdds(float3 p) {
  let offset = view.lantern.xyz - p;
  let odds = luminance(view.lanternColour) / (dot(offset, offset) * LANTERN_FULL);
  return select(odds > 0.02, min(odds, 1.0), 0.0);
}
