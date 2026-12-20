// Traces sun rays for exactly the pixels the bridge listed. Every thread has work to do.
#include "surface.slang"

[[vk::binding(35)]] StructuredBuffer<uint> queue; // see bridge.slang
[[vk::binding(36)]] RWTexture2D<float2> sunlightOut; // visibility, frames between rays

// entry: sunMain compute rays
[shader("compute")]
[numthreads(256, 1, 1)]
void sunMain(uint3 id : SV_DispatchThreadID) {
  if (id.x >= queue[QUEUE_COUNT]) { return; }
  let entry = queue[QUEUE_PIXELS + id.x];
  let pixel = int2(uint2(entry, entry >> 14u) & uint2(0x3fffu));
  let hash = pixelHash(pixel);
  seed = scramble(hash ^ scramble(view.frame + 0x5bd1e995u));
  let surface = loadSurface(pixel);
  let direction = sunTarget(hash);
  var visible = 0.0;
  if (surface.position.y < waterLevel(surface.position.xz)) {
    visible = visibility(leaveWater(surface.position, direction), direction, FAR);
  } else {
    visible = reaches(surface, pixel, direction, FAR);
  }
  sunlightOut[pixel] = float2(visible, float(entry >> 28u));
}
