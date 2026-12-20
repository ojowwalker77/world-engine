// Follows the water: what lies under it and what it mirrors.
//
// Every view ray meets calm water at the same angle, so all mirror rays run parallel. What a
// spot on the water mirrors therefore never changes while the camera pans. The mirror image
// sharpens over frames like all other light, and ripples.slang bends it afterwards.
#include "surface.slang"
#include "radiance.slang"

[[vk::binding(9)]] StructuredBuffer<CacheCell> cache;

[[vk::binding(35)]] Texture2D<float4> lightBefore;
[[vk::binding(36)]] Texture2D<float4> lightNow;
[[vk::binding(37)]] Texture2D<float4> bedBefore;
[[vk::binding(38)]] Texture2D<float4> mirrorBefore;
[[vk::binding(39)]] Texture2D<float4> waterBefore;
[[vk::binding(40)]] RWTexture2D<float4> bedOut; // light from under water, share of samples under water
[[vk::binding(41)]] RWTexture2D<float4> mirrorOut; // mirrored light, share of mirror rays that hit
[[vk::binding(42)]] RWTexture2D<float4> waterOut; // mean hit distance, mean depth, mirror rays

static const float MIRROR_SAMPLES = 256.0;
static const float MIRROR_NEAR = 1.2; // metres covered by screen-space rays, which catch the grass on the bank
static const float SAME_PLACE = 0.2; // metres between a hit and a visible surface that still count as one
#ifdef HARDWARE_RAYS
static const float SOFTENING = 0.0;
#else
static const float SOFTENING = 0.08; // metres, about one voxel of a tree. Jitter this wide smooths the voxels
#endif
static const float BRIGHTEST = 12.0;

struct Reflection { float3 light; float distance; }; // the distance is negative for open sky

// Where the screen already shows the hit, its finished light is sharper than any new estimate.
Reflection mirrored(int2 pixel, float3 origin, float height) {
  let direction = reflect(-view.toEye, float3(0.0, 1.0, 0.0));
  let near = nearHit(pixel, height, direction, MIRROR_NEAR);
  if (near.x >= 0) {
    let distance = float(pixel.y - near.y) / (dot(direction, view.up) * view.pixelsPerMetre);
    return Reflection(lightNow[near].rgb, distance);
  }
  let jitter = (float3(random(), 0.5, random()) - 0.5) * SOFTENING;
  let hit = traceRay(origin + jitter, direction, FAR, false);
  if (hit.distance < 0.0) { return Reflection(float3(0.0), -1.0); }
  let p = origin + direction * hit.distance;
  let shown = int2(floor(screenPosition(p) + view.jitter));
  if (onScreen(shown)) {
    let gap = fromDepth(depthBuffer[shown]) - dot(p - view.focus, view.toEye);
    if (abs(gap) < SAME_PLACE) { return Reflection(lightNow[shown].rgb, hit.distance); }
  }
  return Reflection(shade(matterAt(hit, p), p), hit.distance);
}

// entry: waterMain compute rays
[shader("compute")]
[numthreads(8, 8, 1)]
void waterMain(uint3 id : SV_DispatchThreadID) {
  let pixel = int2(id.xy);
  if (!onScreen(pixel)) { return; }
  // Fast exit for sky without loading history buffers.
  let rawDepth = depthBuffer[pixel];
  if (rawDepth >= 1.0) {
    bedOut[pixel] = float4(0.0);
    mirrorOut[pixel] = float4(0.0);
    waterOut[pixel] = float4(0.0);
    return;
  }
  let source = previousPixel(pixel);
  let followed = onScreen(source) && view.water == WATER_FOLLOWED;
  var bed = select(followed, bedBefore[source], float4(0.0));
  // Compute world position from depth only (albedo/normal are unused here).
  let height = fromDepth(rawDepth);
  let position = worldPosition(float2(pixel) + 0.5, rawDepth) + view.toEye * 0.02;
  let depth = waterLevel(position.xz) - position.y;
  // Fast exit for dry land with no carried water coverage.
  if (depth <= 0.0 && bed.a == 0.0) {
    bedOut[pixel] = float4(0.0);
    mirrorOut[pixel] = float4(0.0);
    waterOut[pixel] = float4(0.0);
    return;
  }

  var before = select(onScreen(source), lightBefore[source], float4(0.0));
  var mirror = select(followed, mirrorBefore[source], float4(0.0));
  var water = select(followed, waterBefore[source], float4(0.0));

  if (isFinished(before.a, pixel)) {
    bedOut[pixel] = bed;
    mirrorOut[pixel] = mirror;
    waterOut[pixel] = water;
    return;
  }

  seed = scramble(pixelHash(pixel) ^ scramble(view.frame + 0x9e3779b9u));
  let now = lightNow[pixel];
  if (depth > 0.0 && now.a > 0.0) {
    // The light pass only keeps a mean. Undoing its last step gives back this frame's sample.
    bed = lerp(bed, float4(max(before.rgb + (now.rgb - before.rgb) * now.a, float3(0.0)), 1.0), 1.0 / now.a);

    // Interleave mirror rays per 8x8 tile once initial reflection samples exist.
    let tile = scramble(id.x / 8u + scramble(id.y / 8u));
    let moved = any(view.origin != view.previousOrigin) || isZooming();
    let mirrorStep = select(moved, 8u, select(water.z >= 12.0, 8u, 4u));
    if (water.z < 2.0 || (tile + view.frame) % mirrorStep == 0u) {
      let rise = depth / view.toEye.y;
      let found = mirrored(pixel, position + view.toEye * rise, height + rise);
      let count = min(water.z, select(isZooming(), view.historyLimit, MIRROR_SAMPLES - 1.0)) + 1.0;
      if (found.distance >= 0.0) {
        // The shape of the mirror image outlives a change of light. Its colours do not.
        let hits = round((count - 1.0) * mirror.a);
        let colours = mirror.rgb / max(mirror.a, 1e-4);
        let fresh = lerp(colours, min(found.light, float3(BRIGHTEST)), 1.0 / (min(hits, view.historyLimit) + 1.0));
        mirror.a = lerp(mirror.a, 1.0, 1.0 / count);
        mirror = float4(fresh * mirror.a, mirror.a);
        water.x = lerp(water.x, found.distance, 1.0 / (hits + 1.0));
      } else {
        mirror *= 1.0 - 1.0 / count;
      }
      water = float4(water.x, lerp(water.y, depth, 1.0 / count), count, 0.0);
    }
  } else {
    bed *= 1.0 - 1.0 / max(now.a, 1.0);
  }
  bedOut[pixel] = fairHalf(bed);
  mirrorOut[pixel] = fairHalf(mirror);
  waterOut[pixel] = fairHalf(water);
}
