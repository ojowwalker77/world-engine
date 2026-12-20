// Lays the characters over the finished world, with the shadows they cast on it.
//
#pragma once
#include "fire.slang"
#include "actors.slang"
#include "terrain.slang"

[[vk::binding(11)]] StructuredBuffer<ActorTile> actors;
[[vk::binding(12)]] Texture2DArray<float4> actorColour;
[[vk::binding(13)]] Texture2DArray<float4> actorHeight;
[[vk::binding(14)]] Texture2DArray<float> actorSun;
[[vk::binding(15)]] Texture2D<float> depthBuffer;

static const float MOST_SUN = 0.86; // of the light on a surface, some always comes from the sky
static const float BODY = 0.34; // metres, how far a standing body darkens the ground around it

// The share of sunlight that the characters leave over at a point of the world.
float sunPastActors(float3 p) {
  var lit = 1.0;
  for (var i = 0u; i < view.actorCount; i++) {
    let tile = actors[i];
    let place = sunPlace(tile, p);
    if (any(abs(place.xy) > float2(0.99)) || place.z > 1.5) { continue; }
    let size = float(SUN_TEXELS);
    let at = (place.xy * float2(0.5, -0.5) + 0.5) * size;
    // The sun is a disc, so shadows soften with the distance to what casts them.
    let blur = max(1.5, -place.z * view.sunRadius * size / TILE_METRES);
    var free = 0.0;
    for (var k = 0; k < 12; k++) {
      let angle = float(k) * 2.3999632;
      let texel = int2(at + float2(cos(angle), sin(angle)) * sqrt((float(k) + 0.5) / 12.0) * blur);
      free += sunPasses(actorSun[uint3(texel, i)], place.z);
    }
    lit *= free / 12.0;
  }
  return lit;
}

// The share of sky that the characters leave over near their feet.
float skyPastActors(float3 p) {
  var open = 1.0;
  for (var i = 0u; i < view.actorCount; i++) {
    let offset = p - actors[i].middle;
    let away = length(offset.xz) / BODY;
    let below = clamp(1.0 - abs(offset.y + centreHeight(actors[i])) / 1.2, 0.0, 1.0);
    open *= 1.0 - 0.6 * below * exp(-away * away);
  }
  return open;
}

float3 shadeWorld(int2 pixel, float3 colour) {
  let depth = depthBuffer[pixel];
  if (view.actorCount == 0u || depth >= 1.0) { return colour; }
  let p = worldPosition(float2(pixel) + 0.5 + view.jitter, depth);
  let normal = normalBuffer[pixel].xyz;
  let facing = dot(normal, view.sunDirection);
  let direct = carried[pixel].x * luminance(view.sunColour) * max(facing, -0.5 * facing) / PI;
  let sunShare = clamp(direct / max(luminance(irradiance[pixel].rgb), 1e-4), 0.0, MOST_SUN);
  return colour * ((1.0 - sunShare) * skyPastActors(p) + sunShare * sunPastActors(p)) * dampness(p, pixel);
}

// Wet ground is darker. Grass hardly shows it.
float dampness(float3 p, int2 pixel) {
  if (view.wake.w == 0.0) { return 1.0; }
  let low = smoothstep(0.3, 0.08, p.y - groundHeight(p.xz));
  let leaf = albedoMean[pixel].g > 1.25 * albedoMean[pixel].r;
  return 1.0 - wakeAt(p.xz).b * low * select(leaf, 0.35, 0.68);
}

// How much of the world around a pixel stands in front of a height. Single leaves come out soft.
float inFront(int2 pixel, float height) {
  let spacing = 1 + int(view.softness); // what is blurred has no sharp edge either
  var count = 0.0;
  for (var i = 0; i < 9; i++) {
    count += select(fromDepth(depthBuffer[pixel + (int2(i % 3, i / 3) - 1) * spacing]) > height + 0.05, 1.0, 0.0);
  }
  return count / 9.0;
}

static const float RING_WIDTH = 0.034; // metres, half of it
static const float3 RING_COLOUR = float3(5.2, 4.3, 2.7); // as bright as the exposure makes it

// The place to which the hero walks: a thin ring on the ground. It lies on the land or the water and
// shines faintly through whatever stands in front of it.
float3 withMarker(int2 pixel, float3 world) {
  let ring = view.marker;
  if (ring.w <= 0.0) { return world; }
  let middle = float3(ring.x, surfaceHeight(ring.xy), ring.y);
  let place = float2(pixel) + 0.5;
  if (distance(place, screenPosition(middle)) > (ring.z + 0.3) * 1.5 * view.pixelsPerMetre) { return world; }
  var spot = middle;
  for (var i = 0; i < 3; i++) {
    let offset = (place - view.size * 0.5) * float2(1.0, -1.0) / view.pixelsPerMetre;
    let start = view.focus + view.right * offset.x + view.up * offset.y;
    spot = start + view.toEye * ((surfaceHeight(spot.xz) - start.y) / view.toEye.y);
  }
  let pixelWidth = 1.2 / view.pixelsPerMetre;
  let away = distance(spot.xz, ring.xy);
  let line = smoothstep(RING_WIDTH + pixelWidth, RING_WIDTH, abs(away - ring.z));
  let shade = smoothstep(RING_WIDTH * 3.5 + pixelWidth, RING_WIDTH, abs(away - ring.z));
  let rise = fromDepth(depthBuffer[pixel]) - dot(spot - view.focus, view.toEye);
  let shown = ring.w * lerp(1.0, 0.3, smoothstep(0.35, 0.8, rise));
  return lerp(world * (1.0 - 0.5 * shade * shown), RING_COLOUR / view.exposure, line * shown * 0.9);
}

// Where feet or a boat would be: the ground, or the water above it.
float surfaceHeight(float2 p) { return max(groundHeight(p), waterLevel(p)); }

float3 withActors(int2 pixel, float3 world) {
  var colour = world;
  if (view.fireCount > 0) {
    colour = withFlames(pixel, colour, fromDepth(depthBuffer[pixel]));
  }
  var nearest = -1e30;
  for (var i = 0u; i < view.actorCount; i++) {
    let place = int2(float2(pixel) - tileCorner(actors[i]));
    if (any(place < int2(0)) || any(float2(place) >= view.tilePixels)) { continue; }
    let seen = actorColour[uint3(place, int(i))];
    if (seen.a == 0.0) { continue; }
    let height = actorHeight[uint3(place, int(i))].x;
    if (height < nearest) { continue; }
    nearest = height;
    var free = 1.0 - inFront(pixel, height);
    if (actors[i].water.x > 0.0) {
      // What is under water was drawn with it.
      let p = worldPosition(float2(pixel) + 0.5 + view.jitter, toDepth(height));
      free *= smoothstep(-0.008, 0.008, p.y - surfaceOf(p.xz));
    }
    var surface = seen.rgb / seen.a;
    if (view.fireCount > 0) { surface = withFlames(pixel, surface, height); }
    colour = lerp(colour, surface, seen.a * free);
  }
  return colour;
}
