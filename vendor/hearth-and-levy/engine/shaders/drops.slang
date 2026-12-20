// Draws drops in the air as short bright streaks.
#include "view.slang"

[[vk::binding(0)]] ConstantBuffer<View> view;
[[vk::binding(1)]] StructuredBuffer<Drop> drops;
[[vk::binding(2)]] Texture2D<float> depthBuffer;

[vk::constant_id(0)] const float MARGIN = 0; // pixels that the traced image is wider on each side than the one drawn to

static const float EXPOSED = 0.014; // seconds for which an eye sees a drop in one place

struct Streak {
  float4 clip : SV_Position;
  float across : L0;
  float height : L1;
  float strength : L2;
};

float3 placeOf(Drop drop, float t) { return drop.place + drop.speed * t - float3(0.0, 4.905 * t * t, 0.0); }

// entry: dropsVertex vertex
[shader("vertex")]
Streak dropsVertex(uint corner : SV_VertexID, uint index : SV_VulkanInstanceID) {
  let drop = drops[index];
  let age = view.time - drop.start;
  if (drop.size == 0.0 || age < 0.0 || age > 2.0) { return Streak(float4(0.0, 0.0, 2.0, 1.0), 0.0, 0.0, 0.0); }
  let head = placeOf(drop, age);
  let a = screenPosition(head);
  let b = screenPosition(placeOf(drop, max(0.0, age - EXPOSED)));
  let along = (a - b) / max(length(a - b), 1e-3);
  let wide = max(drop.size * view.pixelsPerMetre, 1.3);
  let side = float2(-along.y, along.x) * (float(corner & 1u) - 0.5) * wide;
  let end = select(corner >= 2u, a + along * wide * 0.5, b - along * wide * 0.5);
  let image = view.size - 2.0 * MARGIN;
  let place = (end + side - MARGIN) / image * 2.0 - 1.0;
  // Thinner than a pixel means fainter, not smaller.
  let strength = min(1.0, drop.size * view.pixelsPerMetre / 1.3);
  return Streak(float4(place.x, -place.y, 0.5, 1.0), float(corner & 1u) * 2.0 - 1.0, dot(head - view.focus, view.toEye), strength);
}

// entry: dropsFragment fragment
[shader("fragment")]
float4 dropsFragment(Streak input) : SV_Target {
  let pixel = int2(input.clip.xy + MARGIN);
  if (fromDepth(depthBuffer[pixel]) > input.height + 0.02) { discard; }
  let round = 1.0 - input.across * input.across;
  return float4(0.86, 0.93, 0.97, 0.75 * round * input.strength);
}
