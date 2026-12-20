// Shows the finished image. The path tracer works on whole pixels of the world, but the camera glides
// between them, so the image is moved by the part of a pixel that is left. When the output is larger
// than the internal render resolution, temporal upscaling (Catmull-Rom + exact reprojection + YCoCg
// variance clipping) keeps edges smooth while panning and zooming.
#include "view.slang"

[[vk::binding(0)]] ConstantBuffer<View> view;
[[vk::binding(1)]] Texture2D<float4> image;
[[vk::binding(2)]] SamplerState linearClamp;
[[vk::binding(3)]] Texture2D<float4> history;

[vk::constant_id(0)] const float EDGE = 2.0; // spare pixels around the image

// entry: finalVertex vertex
[shader("vertex")]
float4 finalVertex(uint index : SV_VertexID) : SV_Position {
  return float4(float(index & 1u) * 4.0 - 1.0, float(index >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

// A Catmull-Rom curve through four by four pixels, read with five filtered taps. It keeps edges sharp
// where plain filtering would blur them, and leaves an image alone that does not move at all.
float3 catmullRom(Texture2D<float4> tex, float2 place) {
  let middle = floor(place - 0.5) + 0.5;
  let f = place - middle;
  let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
  let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
  let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
  let w3 = f * f * (-0.5 + 0.5 * f);
  let both = w1 + w2;
  float2 size;
  tex.GetDimensions(size.x, size.y);
  let low = (middle - 1.0) / size;
  let mid = (middle + w2 / both) / size;
  let high = (middle + 2.0) / size;
  let sum = float4(tex.SampleLevel(linearClamp, mid, 0.0).rgb, 1.0) * both.x * both.y
    + float4(tex.SampleLevel(linearClamp, float2(low.x, mid.y), 0.0).rgb, 1.0) * w0.x * both.y
    + float4(tex.SampleLevel(linearClamp, float2(high.x, mid.y), 0.0).rgb, 1.0) * w3.x * both.y
    + float4(tex.SampleLevel(linearClamp, float2(mid.x, low.y), 0.0).rgb, 1.0) * both.x * w0.y
    + float4(tex.SampleLevel(linearClamp, float2(mid.x, high.y), 0.0).rgb, 1.0) * both.x * w3.y;
  return max(sum.rgb / sum.a, float3(0.0));
}

float3 rgbToYCoCg(float3 c) {
  return float3(
    0.25 * c.r + 0.5 * c.g + 0.25 * c.b,
    0.5 * c.r - 0.5 * c.b,
    -0.25 * c.r + 0.5 * c.g - 0.25 * c.b
  );
}

float3 yCoCgToRgb(float3 c) {
  return float3(
    c.x + c.y - c.z,
    c.x + c.z,
    c.x - c.y - c.z
  );
}

// entry: finalFragment fragment
[shader("fragment")]
float4 finalFragment(float4 position : SV_Position) : SV_Target {
  // 1:1 path: exact Catmull-Rom shift, no extra history overhead.
  if (all(view.outputSize == view.renderSize)) {
    let place = position.xy + EDGE + view.shift * float2(1.0, -1.0);
    return float4(catmullRom(image, place), 1.0);
  }

  let scale = view.renderSize / view.outputSize;
  let internalXY = position.xy * scale;
  let place = internalXY + EDGE + view.shift * float2(1.0, -1.0);
  // Load 5-tap cross first so pure-sky regions skip Catmull-Rom and history fetches.
  let center = int2(floor(place));
  int2 imgSize;
  image.GetDimensions(imgSize.x, imgSize.y);
  let hiIdx = imgSize - 1;
  let r0 = image[clamp(center, int2(0), hiIdx)].rgb;
  let r1 = image[clamp(center + int2(1, 0), int2(0), hiIdx)].rgb;
  let r2 = image[clamp(center + int2(-1, 0), int2(0), hiIdx)].rgb;
  let r3 = image[clamp(center + int2(0, 1), int2(0), hiIdx)].rgb;
  let r4 = image[clamp(center + int2(0, -1), int2(0), hiIdx)].rgb;
  if (all(max(max(r0, max(r1, r2)), max(r3, r4)) == float3(0.0))) {
    return float4(0.0, 0.0, 0.0, 1.0);
  }
  let currRaw = saturate(catmullRom(image, place));
  // Mild contrast-adaptive sharpening clamped to the 5-tap neighbourhood restores foliage
  // crispness after 1.5x upscaling without ringing or haloing.
  let mn = min(min(r0, min(r1, r2)), min(r3, r4));
  let mx = max(max(r0, max(r1, r2)), max(r3, r4));
  let amp = sqrt(saturate(min(mn, 1.0 - mx) / max(mx, float3(1e-4))));
  let crossAvg = (r1 + r2 + r3 + r4) * 0.25;
  let curr = clamp(currRaw + (currRaw - crossAvg) * (amp * 0.32), mn, mx);
  if (view.taauReset != 0u) { return float4(curr, 1.0); }

  // Exact orthographic reprojection in output pixel space.
  let flip = float2(1.0, -1.0);
  let worldPx = (view.origin + view.shift) + (internalXY - view.renderSize * 0.5) * flip;
  let ratio = view.previousPixelsPerMetre / view.pixelsPerMetre;
  let prevInternalXY = (worldPx * ratio - (view.previousOrigin + view.previousShift)) * flip + view.renderSize * 0.5;
  let prevOutXY = prevInternalXY / scale;
  if (any(prevOutXY < float2(0.5)) || any(prevOutXY >= view.outputSize - 0.5)) {
    return float4(curr, 1.0);
  }

  // 5-tap cross YCoCg variance clamp prevents ghosting while smoothing edges across motion.
  let c0 = rgbToYCoCg(r0);
  let c1 = rgbToYCoCg(r1);
  let c2 = rgbToYCoCg(r2);
  let c3 = rgbToYCoCg(r3);
  let c4 = rgbToYCoCg(r4);
  let m1 = (c0 + c1 + c2 + c3 + c4) * 0.2;
  let m2 = (c0 * c0 + c1 * c1 + c2 * c2 + c3 * c3 + c4 * c4) * 0.2;
  let sigma = sqrt(max(m2 - m1 * m1, float3(0.0)));
  let moved = any(view.origin != view.previousOrigin) || any(view.shift != view.previousShift) || isZooming();
  let gamma = select(isZooming(), 1.0, select(moved, 1.35, 1.5));
  let lo = m1 - gamma * sigma;
  let hi = m1 + gamma * sigma;

  // When still, history is at the exact current output pixel. During panning or zooming,
  // use Catmull-Rom when reprojected history falls between output pixels (e.g. 1.5x pan)
  // and fast bilinear when it lands on an output pixel centre.
  float3 prev;
  if (!moved) {
    prev = history[int2(position.xy)].rgb;
  } else {
    let subpx = abs(frac(prevOutXY - 0.5) - 0.5);
    if (all(subpx > float2(0.49))) {
      prev = saturate(history.SampleLevel(linearClamp, prevOutXY / view.outputSize, 0.0).rgb);
    } else {
      prev = saturate(catmullRom(history, prevOutXY));
    }
  }
  let prevClipped = saturate(yCoCgToRgb(clamp(rgbToYCoCg(prev), lo, hi)));
  let alpha = select(isZooming(), 0.28, select(moved, 0.14, 0.18));
  return float4(lerp(prevClipped, curr, alpha), 1.0);
}
