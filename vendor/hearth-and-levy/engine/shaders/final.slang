// Shows the finished image. The path tracer works on whole pixels of the world, but the camera glides
// between them, so the image is moved by the part of a pixel that is left.
#include "view.slang"

[[vk::binding(0)]] ConstantBuffer<View> view;
[[vk::binding(1)]] Texture2D<float4> image;
[[vk::binding(2)]] SamplerState linearClamp;

[vk::constant_id(0)] const float EDGE = 2.0; // spare pixels around the image

// entry: finalVertex vertex
[shader("vertex")]
float4 finalVertex(uint index : SV_VertexID) : SV_Position {
  return float4(float(index & 1u) * 4.0 - 1.0, float(index >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

// A Catmull-Rom curve through four by four pixels, read with five filtered taps. It keeps edges sharp
// where plain filtering would blur them, and leaves an image alone that does not move at all.
// entry: finalFragment fragment
[shader("fragment")]
float4 finalFragment(float4 position : SV_Position) : SV_Target {
  let place = position.xy + EDGE + view.shift * float2(1.0, -1.0);
  let middle = floor(place - 0.5) + 0.5;
  let f = place - middle;
  let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
  let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
  let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
  let w3 = f * f * (-0.5 + 0.5 * f);
  let both = w1 + w2;
  float2 size;
  image.GetDimensions(size.x, size.y);
  let low = (middle - 1.0) / size;
  let mid = (middle + w2 / both) / size;
  let high = (middle + 2.0) / size;
  let sum = float4(image.SampleLevel(linearClamp, mid, 0.0).rgb, 1.0) * both.x * both.y
    + float4(image.SampleLevel(linearClamp, float2(low.x, mid.y), 0.0).rgb, 1.0) * w0.x * both.y
    + float4(image.SampleLevel(linearClamp, float2(high.x, mid.y), 0.0).rgb, 1.0) * w3.x * both.y
    + float4(image.SampleLevel(linearClamp, float2(mid.x, low.y), 0.0).rgb, 1.0) * both.x * w0.y
    + float4(image.SampleLevel(linearClamp, float2(mid.x, high.y), 0.0).rgb, 1.0) * both.x * w3.y;
  return float4(sum.rgb / sum.a, 1.0);
}
