// The bridge between rasterising and ray tracing. As surfaces pass through, it sorts them by
// how they meet the sun and lists the pixels that need a sun ray this frame:
//
//   AWAY    turned from the sun. Never listed.
//   SETTLED well inside light or shade. Listed every few frames, otherwise the carried answer holds.
//   EDGE    on the terminator or a shadow outline. Always listed.
//
// Finished pixels rest, whatever they are.
#include "view.slang"

[[vk::binding(0)]] ConstantBuffer<View> view;
[[vk::binding(1)]] Texture2D<float4> albedoBuffer;
[[vk::binding(2)]] Texture2D<float4> normalBuffer;
[[vk::binding(3)]] Texture2D<float4> carried; // sun visibility, then bounce light
[[vk::binding(4)]] Texture2D<float4> previousLight; // sample count in alpha
[[vk::binding(5)]] RWTexture2D<float2> sunlightOut;
[[vk::binding(6)]] RWStructuredBuffer<uint> queue; // size of a dispatch, number of pixels, then the pixels

static const float AWAY = -2.0;
static const float CARRY = -1.0;
static const uint SETTLED_INTERVAL = 4u; // frames between rays where the answer is settled
static const uint SETTLED_INTERVAL_LATE = 8u; // after 32 samples, settled interiors need fewer rays
static const float MIN_SAMPLES = 4.0; // before the carried visibility can be trusted
static const float DISAGREEMENT = 0.08; // between neighbours, as a share of full sunlight
static const uint SUN_GROUP = 256u; // threads per group in sun.slang

// Bark and ground turned away are dark. Leaves turned away still glow, so they count as facing.
bool facesSun(int2 pixel) {
  let normal = normalBuffer[pixel].xyz;
  let leaf = albedoBuffer[pixel].a > 0.5;
  return leaf || dot(normal, view.sunDirection) > 0.0;
}

bool onEdge(int2 pixel, int2 source, float samples) {
  if (samples < MIN_SAMPLES) { return true; }
  let visible = carried[source].x;
  // A pixel firmly in full sun or deep shadow after >= 12 samples is not in a penumbra,
  // even when an adjacent branch has different visibility.
  if (samples >= 12.0 && (visible <= 0.02 || visible >= 0.98)) { return false; }
  let facing = facesSun(pixel);
  // 4-connected cross catches all shadow boundaries and silhouettes with half the texture reads.
  const int2 cross[4] = { int2(1, 0), int2(-1, 0), int2(0, 1), int2(0, -1) };
  for (var i = 0; i < 4; i++) {
    let offset = cross[i];
    if (onScreen(pixel + offset) && facesSun(pixel + offset) != facing) { return true; }
    if (onScreen(source + offset) && abs(carried[source + offset].x - visible) > DISAGREEMENT) { return true; }
  }
  return false;
}

groupshared uint found;
groupshared uint firstSlot;

// entry: bridgeMain compute
[shader("compute")]
[numthreads(8, 8, 1)]
void bridgeMain(uint3 id : SV_DispatchThreadID, uint thread : SV_GroupIndex) {
  if (thread == 0) { found = 0; }
  GroupMemoryBarrierWithGroupSync();
  let pixel = int2(id.xy);
  var interval = 0u; // zero when no ray is needed
  if (onScreen(pixel)) {
    if (facesSun(pixel)) {
      let source = previousPixel(pixel);
      let previous = select(onScreen(source), previousLight[source].a, 0.0);
      let samples = min(previous, historyLimitAt(pixel));
      if (samples < FINISHED) {
        let moved = any(view.origin != view.previousOrigin) || isZooming();
        let edge = onEdge(pixel, source, samples);
        // Trace immediately for newly revealed pixels (< 2 samples), then time-slice edge rays
        // so every frame stays fast while penumbrae still converge cleanly.
        let edgeStep = select(
          samples < 2.0, 1u,
          select(moved, 4u, select(samples >= 64.0, 6u, select(samples >= 24.0, 4u, 2u)))
        );
        let settledStep = select(
          moved, 12u,
          select(samples >= 64.0, 12u, select(samples >= 24.0, SETTLED_INTERVAL_LATE, SETTLED_INTERVAL))
        );
        let step = select(edge, edgeStep, settledStep);
        let due = step == 1u || (scramble(id.x + scramble(id.y)) + view.frame) % step == 0u;
        interval = select(due, step, 0u);
      }
      sunlightOut[pixel] = float2(CARRY, 1.0);
    } else {
      sunlightOut[pixel] = float2(AWAY, 1.0);
    }
  }

  // Each tile claims its slots in one go. Its pixels stay together, so their rays do too.
  uint slot = 0;
  if (interval > 0) { InterlockedAdd(found, 1, slot); }
  GroupMemoryBarrierWithGroupSync();
  if (thread == 0) {
    InterlockedAdd(queue[QUEUE_COUNT], found, firstSlot);
    InterlockedMax(queue[0], (firstSlot + found + SUN_GROUP - 1) / SUN_GROUP);
  }
  GroupMemoryBarrierWithGroupSync();
  if (interval > 0) { queue[QUEUE_PIXELS + firstSlot + slot] = id.x | (id.y << 14u) | (interval << 28u); }
}
