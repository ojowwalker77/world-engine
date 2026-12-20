// Gathers the light of every pixel: the traced sun, one bounce ray and, when close, one lantern ray.
// Rays are skipped for whole 8x8 tiles: a GPU only saves time when neighbours skip together.
#include "surface.slang"
#include "radiance.slang"
#include "material.slang"

[[vk::binding(9)]] StructuredBuffer<CacheCell> cache;

[[vk::binding(35)]] Texture2D<float4> sunlight; // from the bridge and the sun pass
[[vk::binding(36)]] Texture2D<float4> previousLight;
[[vk::binding(37)]] Texture2D<float4> previousAlbedo;
[[vk::binding(38)]] RWTexture2D<float4> lightOut; // mean radiance, sample count
[[vk::binding(39)]] RWTexture2D<float4> albedoOut; // mean albedo
[[vk::binding(40)]] RWTexture2D<float4> irradianceOut; // input of the filter
[[vk::binding(41)]] Texture2D<float4> previousCarried;
[[vk::binding(42)]] RWTexture2D<float4> carriedOut; // mean sun visibility, mean bounce light

static const float AWAY = -2.0; // Keep in step with bridge.slang
static const uint BOUNCE_INTERVAL = 6u; // frames between bounce rays once established (1/6 of tiles per frame)
static const float ESTABLISHED = 1.0; // samples before bounce rays interleave by tile

static const float BOUNCE_REACH = 8.0; // metres traced before the cache takes over
static const float BRIGHTEST = 12.0; // clamps rare samples that would show up as sparkles
static const float LEAF_TRANSMISSION = 0.5;
static const float LEAF_ROUGHNESS = 0.42;
static const float BARK_ROUGHNESS = 0.8;

// Thin leaves glow with light from behind. Bark and ground only reflect.
float3 scatter(Surface s, float3 l) {
  let facing = dot(s.normal, l);
  if (facing < 0.0) {
    if (!s.leaf) { return float3(0.0); }
    return s.albedo * float3(1.1, 1.0, 0.5) * LEAF_TRANSMISSION * -facing / PI;
  }
  return reflected(s.albedo, select(s.leaf, LEAF_ROUGHNESS, BARK_ROUGHNESS), s.normal, l);
}

// Light reaching the surface from everywhere but the sun and lantern, before its albedo.
float3 bounceLight(Surface s, int2 pixel, float2 xi) {
  var n = s.normal;
  var gain = 1.0;
  if (s.leaf) {
    gain += LEAF_TRANSMISSION;
    if (random() * gain < LEAF_TRANSMISSION) { n = -n; }
  }
  let direction = cosineDirection(n, xi);
  let near = nearHit(pixel, s.height, direction, NEAR_REACH);
  if (near.x < 0) { return gain * incoming(s.position, direction, BOUNCE_REACH); }
  let other = loadSurface(near);
  let normal = select(other.leaf, float3(0.0), other.normal);
  return gain * shade(Matter(other.albedo, normal), other.position);
}

// Reads between the pixels. While zooming, the nearest one would make the image crawl.
float4 between(Texture2D<float4> map, float2 place) {
  let corner = floor(place - 0.5);
  let f = place - 0.5 - corner;
  let low = clamp(int2(corner), int2(0), int2(view.size) - 2);
  return lerp(
    lerp(map[low], map[low + int2(1, 0)], f.x),
    lerp(map[low + int2(0, 1)], map[low + 1], f.x),
    f.y
  );
}

// entry: lightMain compute rays
[shader("compute")]
[numthreads(8, 8, 1)]
void lightMain(uint3 id : SV_DispatchThreadID) {
  let pixel = int2(id.xy);
  if (!onScreen(pixel)) { return; }
  if (depthBuffer[pixel] >= 1.0) {
    lightOut[pixel] = float4(0.0);
    albedoOut[pixel] = float4(1.0);
    irradianceOut[pixel] = float4(0.0);
    carriedOut[pixel] = float4(0.0);
    return;
  }
  let source = previousPixel(pixel);
  var history = float4(0.0);
  var albedo = float3(0.0);
  var carried = float4(0.0);
  if (onScreen(source) && isZooming()) {
    let place = previousPlace(pixel);
    history = between(previousLight, place);
    albedo = between(previousAlbedo, place).rgb;
    carried = between(previousCarried, place);
  } else if (onScreen(source)) {
    history = previousLight[source];
    albedo = previousAlbedo[source].rgb;
    carried = previousCarried[source];
  }
  if (isFinished(history.a, pixel)) {
    lightOut[pixel] = history;
    albedoOut[pixel] = float4(albedo, 1.0);
    irradianceOut[pixel] = float4(history.rgb / max(albedo, float3(0.01)), history.a);
    carriedOut[pixel] = carried;
    return;
  }

  let hash = pixelHash(pixel);
  let frame = view.frame;
  seed = scramble(hash ^ scramble(frame));
  let surface = loadSurface(pixel);
  let past = min(history.a, historyLimitAt(pixel));
  let established = past >= ESTABLISHED;
  let tile = scramble(id.x / 8u + scramble(id.y / 8u));

  // Bounce light. On skipped frames the carried mean stands in for a fresh ray.
  var bounce = carried.yzw;
  let moved = any(view.origin != view.previousOrigin) || isZooming();
  let interval = select(moved, BOUNCE_INTERVAL + 4u, select(past >= 48.0, BOUNCE_INTERVAL * 2u, BOUNCE_INTERVAL));
  if (!established || (tile + frame) % interval == 0u) {
    bounce = min(bounceLight(surface, pixel, sequence(hash, 1u, frame / interval)), float3(BRIGHTEST));
    let samples = select(established, ESTABLISHED + (past - ESTABLISHED) / float(interval), past);
    carried = float4(carried.x, lerp(carried.yzw, bounce, 1.0 / (samples + 1.0)));
  }
  var light = surface.albedo * bounce;

  // Sunlight. Pixels without a fresh ray use the visibility they carry.
  let traced = sunlight[pixel].xy;
  if (traced.x != AWAY) {
    var reached = carried.x;
    if (traced.x >= 0.0) {
      reached = traced.x;
      carried.x = lerp(carried.x, reached, 1.0 / (past / traced.y + 1.0));
    }
    light += scatter(surface, sunTarget(hash)) * view.sunColour * reached;
  }

  // Faint lantern light gets fewer rays that count for more, so the average stays exact.
  let odds = lanternOdds(surface.position);
  if (frac(float(tile % 1024u) / 1024.0 + float(frame % 1024u) * 0.6180339887) < odds) {
    let lamp = sampleLantern(surface.position);
    let reached = reaches(surface, pixel, lamp.direction, lamp.distance);
    light += min(scatter(surface, lamp.direction) * lamp.irradiance * reached, float3(BRIGHTEST * 2.0)) / odds;
  }

  let count = past + 1.0;
  light = lerp(history.rgb, light, 1.0 / count);
  albedo = lerp(albedo, surface.albedo, 1.0 / count);
  lightOut[pixel] = float4(light, count);
  albedoOut[pixel] = fairHalf(float4(albedo, 1.0));
  irradianceOut[pixel] = float4(light / max(albedo, float3(0.01)), count);
  carriedOut[pixel] = fairHalf(carried);
}
