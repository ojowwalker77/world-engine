// One pass of an edge-aware blur over irradiance. It fades out as real samples arrive.
#include "view.slang"

[[vk::binding(0)]] ConstantBuffer<View> view;
[[vk::binding(1)]] Texture2D<float4> irradianceIn;
[[vk::binding(2)]] Texture2D<float4> normalBuffer; // height toward the eye in alpha
[[vk::binding(3)]] RWTexture2D<float4> irradianceOut;

[vk::constant_id(0)] const int SPACING = 1;
static const float ENOUGH_SAMPLES = 96.0;

// entry: filterMain compute
[shader("compute")]
[numthreads(8, 8, 1)]
void filterMain(uint3 id : SV_DispatchThreadID) {
  let pixel = int2(id.xy);
  if (!onScreen(pixel)) { return; }
  let centre = irradianceIn[pixel];
  if (centre.a >= ENOUGH_SAMPLES) {
    irradianceOut[pixel] = centre;
    return;
  }
  let shape = normalBuffer[pixel];
  let brightness = luminance(centre.rgb);
  let tolerance = 4.0 / sqrt(centre.a + 1.0) * (brightness + 0.3);
  let slope = 0.15 + 2.0 * float(SPACING) / view.pixelsPerMetre;

  let kernel = float3(0.375, 0.25, 0.0625);
  var sum = float3(0.0);
  var total = 0.0;
  for (var y = -2; y <= 2; y++) {
    for (var x = -2; x <= 2; x++) {
      let q = pixel + int2(x, y) * SPACING;
      if (!onScreen(q)) { continue; }
      let other = irradianceIn[q];
      let otherShape = normalBuffer[q];
      let facing = max(0.0, dot(shape.xyz, otherShape.xyz));
      let facing2 = facing * facing;
      let facing4 = facing2 * facing2;
      let apart = abs(shape.w - otherShape.w) / slope + abs(brightness - luminance(other.rgb)) / tolerance;
      // Trust settled neighbours more than fresh ones.
      let trust = min(other.a, 16.0);
      let weight = kernel[abs(x)] * kernel[abs(y)] * (facing4 * facing4 + 0.02) * exp(-apart) * trust;
      sum += other.rgb * weight;
      total += weight;
    }
  }
  irradianceOut[pixel] = float4(sum / max(total, 1e-6), centre.a);
}
