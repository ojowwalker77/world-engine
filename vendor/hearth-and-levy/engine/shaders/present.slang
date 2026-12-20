// Puts texture detail back, then grades the image for the display.
#include "ripples.slang"
#include "presence.slang"

[[vk::binding(0)]] ConstantBuffer<View> view;
[[vk::binding(1)]] Texture2D<float4> lightBuffer;
[[vk::binding(2)]] Texture2D<float4> albedoMean;
[[vk::binding(3)]] Texture2D<float4> irradiance;
[[vk::binding(4)]] Texture2D<float4> normalBuffer;
[[vk::binding(6)]] ConstantBuffer<World> world;
[[vk::binding(7)]] Texture2D<float4> carried; // sun visibility, then bounce light
[[vk::binding(8)]] Texture2D<float4> bedBuffer; // these three come from water.slang
[[vk::binding(9)]] Texture2D<float4> mirrorBuffer;
[[vk::binding(10)]] Texture2D<float4> waterBuffer;
[[vk::binding(16)]] Texture2D<float4> heights;
[[vk::binding(17)]] SamplerState linearRepeat;
[[vk::binding(18)]] Texture2D<float4> softWorld; // the world at half size, see softFragment
[[vk::binding(19)]] Texture2DArray<float4> waves; // see waves.slang
[[vk::binding(20)]] Texture2D<float4> wakeMap; // see wake.slang

[vk::constant_id(0)] const float GUARD = 0.0; // pixels traced beyond each screen edge

// entry: presentVertex vertex
[shader("vertex")]
float4 presentVertex(uint index : SV_VertexID) : SV_Position {
  return float4(float(index & 1u) * 4.0 - 1.0, float(index >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

#include "grade.slang"

// Light leaving the surface under a pixel, smoothed while it is still young.
float3 finishedColour(int2 pixel) {
  let light = lightBuffer[pixel];
  if (light.a >= 96.0) { return light.rgb; }
  let albedo = max(albedoMean[pixel].rgb, float3(0.01));
  return lerp(irradiance[pixel].rgb * albedo, light.rgb, smoothstep(24.0, 96.0, light.a));
}

// The finished world without the characters, but with their shadows.
float3 worldAt(int2 pixel) {
  var colour = finishedColour(pixel);
  if (view.fireCount + view.lampCount > 0) {
    let point = worldPosition(float2(pixel) + 0.5 + view.jitter, depthBuffer[pixel]);
    let normal = normalBuffer[pixel].xyz;
    colour += albedoMean[pixel].rgb * (fireLight(point, normal) + lampFill(point, normal));
  }
  colour = shadeWorld(pixel, colour);
  if (view.water == WATER_NONE) { return colour; }
  let bed = bedBuffer[pixel];
  if (bed.a < 1.0) { colour = withSwash(pixel, colour); }
  if (bed.a <= 0.0) { return colour; }
  // Along the shore a pixel is part land, part water.
  let share = bed.rgb / max(lightBuffer[pixel].rgb, float3(1e-5));
  return colour * max(1.0 - share, float3(0.0)) + drawWater(pixel) * bed.a;
}

// Draws the world at half size, as the source of the blur. Two pixels on a diagonal stand for four.
// entry: softFragment fragment
[shader("fragment")]
float4 softFragment(float4 position : SV_Position) : SV_Target {
  let pixel = int2(position.xy) * 2;
  return float4((worldAt(pixel) + worldAt(pixel + 1)) * 0.5, 1.0);
}

// An even disc around a pixel, like a lens that is focused on the characters.
float3 blurredWorld(int2 pixel) {
  var sum = float3(0.0);
  for (var i = 0; i < 24; i++) {
    let angle = float(i) * 2.3999632;
    let offset = float2(cos(angle), sin(angle)) * sqrt((float(i) + 0.5) / 24.0) * view.softness;
    sum += softWorld.SampleLevel(linearRepeat, (float2(pixel) + 0.5 + offset) / view.size, 0.0).rgb;
  }
  return sum / 24.0;
}

// entry: presentFragment fragment
[shader("fragment")]
float4 presentFragment(float4 position : SV_Position) : SV_Target {
  let pixel = int2(position.xy + GUARD);
  // Fast exit for empty sky when no actors, marker, blur or debug view are active.
  if (view.debugView == 0u && view.softness == 0.0 && view.actorCount == 0u && view.marker.w == 0.0
      && lightBuffer[pixel].a == 0.0) {
    return float4(0.0, 0.0, 0.0, 1.0);
  }
  var colour = float3(0.0);
  if (view.softness < 1.0) { colour = worldAt(pixel); }
  // The first pixel of blur fades in, because half size alone is already a little soft.
  if (view.softness > 0.0) { colour = lerp(colour, blurredWorld(pixel), min(view.softness, 1.0)); }
  colour = withActors(pixel, withMarker(pixel, colour));
  switch (view.debugView) {
    case 6u: { return float4(0,0,0,1); }
    case 1u: { return float4(sqrt(albedoMean[pixel].rgb), 1.0); }
    case 2u: { return float4(normalBuffer[pixel].xyz * 0.5 + 0.5, 1.0); }
    case 3u: { return float4(agx(irradiance[pixel].rgb * 0.3 * view.exposure), 1.0); }
    case 4u: { return float4(float3(carried[pixel].x), 1.0); } // the share of the sun that gets through
    case 5u: {
      let mirror = mirrorBuffer[pixel] * float(view.water != WATER_NONE);
      let open = sky(reflect(-view.toEye, float3(0.0, 1.0, 0.0))) * (1.0 - mirror.a);
      return float4(agx(lerp(colour * 0.15, mirror.rgb + open, sign(bedBuffer[pixel].a)) * view.exposure), 1.0);
    }
    default: { return float4(agx(colour * view.exposure), 1.0); }
  }
}
