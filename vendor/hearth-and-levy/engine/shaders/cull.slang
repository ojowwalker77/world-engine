// Finds the plants on screen and writes the draw call that shows them. Looks at every plant in memory
// each frame, which a graphics card does in a few microseconds.
#include "view.slang"

[[vk::binding(0)]] ConstantBuffer<View> view;
[[vk::binding(1)]] StructuredBuffer<Instance> instances;
[[vk::binding(2)]] StructuredBuffer<Species> speciesTable;
[[vk::binding(3)]] StructuredBuffer<uint> counts; // of plants in each chunk, zero if it is out of sight
[[vk::binding(4)]] RWStructuredBuffer<uint> visible;
[[vk::binding(5)]] RWStructuredBuffer<uint> draw; // corners, plants, first corner, first plant

static const float SPARE = 1.0; // metres, for cards that bend along the slope

bool isInView(Instance item) {
  let rect = speciesTable[item.kind & 0xffff].rect * item.scale;
  // Skip sub-pixel plants (measured in output pixels so TSR keeps the same plants as native).
  let outputPpm = view.pixelsPerMetre * (view.outputSize.y / max(view.renderSize.y, 1.0));
  let extentPx = (rect.zw - rect.xy) * outputPpm;
  if (max(extentPx.x, extentPx.y) < 1.5) { return false; }
  let offset = item.position - view.focus;
  let place = float2(dot(offset, view.right), dot(offset, view.up));
  let reach = view.size * 0.5 / view.pixelsPerMetre + SPARE;
  // A leaning plant may lie anywhere around its foot.
  let long = item.tilt == 0.0 ? 0.0 : max(rect.w, rect.z - rect.x);
  return all(place + rect.zw + long >= -reach) && all(place + rect.xy - long <= reach);
}

// entry: cullMain compute
[shader("compute")]
[numthreads(64, 1, 1)]
void cullMain(uint3 id : SV_DispatchThreadID) {
  let index = id.y * MAX_PLANTS + id.x;
  let isSeen = id.x < counts[id.y] && isInView(instances[index]);
  // Threads that run side by side take their places together.
  let found = WaveActiveCountBits(isSeen);
  if (found == 0) { return; }
  uint first = 0;
  if (WaveIsFirstLane()) { InterlockedAdd(draw[1], found, first); }
  first = WaveReadLaneFirst(first);
  let place = first + WavePrefixCountBits(isSeen);
  if (isSeen) { visible[place] = index; }
}
