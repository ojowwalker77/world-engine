// Shared by every frame pass: the view, the sky and small maths helpers.
#pragma once
#include "shared.slang"

// The overhead land pass has already resolved its history. Add bounded
// pools of light here so changing a lamp never discards that history.
float3 lampFill(float3 point, float3 normal) {
  var light = float3(0.0);
  for (uint i = 0; i < view.lampCount; ++i) {
    let delta = view.lampPosition[i].xyz - point;
    let d2 = dot(delta, delta);
    if (d2 >= 36.) continue;
    let facing = saturate(dot(normal, delta) * rsqrt(max(.0001, d2)));
    light += view.lampColour[i].rgb * (facing * .31831 * (1. - smoothstep(16., 36., d2)) / (.12 + d2));
  }
  return light;
}

// Local light is added after temporal filtering so the flame can flicker
// without restarting the path tracer. Use the same phase on skin and ground.
float3 fireLight(float3 point, float3 normal) {
  var light = float3(0.0);
  for (uint i = 0; i < view.fireCount; i++) {
    let fire = view.fires[i];
    let delta = fire.xyz + float3(0.0, 0.42, 0.0) - point;
    let d2 = dot(delta, delta);
    if (d2 > 25.0 || fire.w == 0.0) { continue; }
    let t = view.time + fire.x;
    let pulse = 1.0 + 0.1 * sin(t * 9.1) + 0.064 * sin(t * 16.4) + 0.05 * sin(t * 26.3);
    let facing = max(0.0, dot(normal, delta) * rsqrt(d2 + 0.04));
    let falloff = (0.12 + 0.88 * facing) * (1.0 - smoothstep(9.0, 25.0, d2)) / (0.36 + d2);
    light += float3(3.8, 1.08, 0.19) * pulse * fire.w * falloff;
  }
  return light;
}

static const float PI = 3.14159265;
static const float DEPTH_RANGE = 512.0; // metres covered by the depth buffer, centred on the focus plane

float toDepth(float height) { return 0.5 - height / DEPTH_RANGE; }
float fromDepth(float depth) { return (0.5 - depth) * DEPTH_RANGE; }

// Orthographic: one direction for all pixels and depth that is linear in metres.
float3 worldPosition(float2 pixel, float depth) {
  let offset = (pixel - view.jitter - view.size * 0.5) * float2(1.0, -1.0) / view.pixelsPerMetre;
  return view.focus + view.right * offset.x + view.up * offset.y + view.toEye * fromDepth(depth);
}

// The inverse, without the jitter.
float2 screenPosition(float3 point) {
  let offset = point - view.focus;
  return float2(dot(offset, view.right), -dot(offset, view.up)) * view.pixelsPerMetre + view.size * 0.5;
}

float4 clipPosition(float3 point) {
  let clip = ((screenPosition(point) + view.jitter) * 2.0 / view.size - 1.0) * float2(1.0, -1.0);
  return float4(clip, toDepth(dot(point - view.focus, view.toEye)), 1.0);
}

// Where the middle of this pixel was last frame. Panning moves the image by whole pixels, so the match
// is exact. Zooming scales it, and without perspective it stays the same image.
float2 previousPlace(int2 pixel) {
  let flip = float2(1.0, -1.0);
  let centre = view.size * 0.5;
  let worldPixel = view.origin + (float2(pixel) + 0.5 - centre) * flip;
  let ratio = view.previousPixelsPerMetre / view.pixelsPerMetre;
  return (worldPixel * ratio - view.previousOrigin) * flip + centre;
}

int2 previousPixel(int2 pixel) { return int2(floor(previousPlace(pixel))); }

bool isZooming() { return view.previousPixelsPerMetre != view.pixelsPerMetre; }

bool onScreen(int2 pixel) {
  return all(pixel >= int2(0)) && all(pixel < int2(view.size));
}

float3 sky(float3 direction) {
  let gradient = lerp(view.horizon, view.zenith, pow(max(direction.y, 0.0), 0.45));
  let glow = pow(max(dot(direction, view.sunDirection), 0.0), 24.0);
  return gradient + view.sunColour * glow * 0.06;
}

// A pixel with this many samples is finished. It rests until the light changes, which lowers
// the history limit. Panning carries it along unchanged.
static const float FINISHED = STILL_FRAMES;

bool isFinished(float samples, int2 pixel) { return min(samples, historyLimitAt(pixel)) >= FINISHED; }

static const float CUT_HISTORY = 10.0; // samples kept while the see-through circle moves over a pixel
static const float RIM_HISTORY = 2.0; // along its rim, where nothing is see-through any more

// The rim makes a pixel forget what it saw through the circle before the circle leaves it.
float historyLimitAt(int2 pixel) {
  if (all(float2(pixel) >= view.changed.xy) && all(float2(pixel) < view.changed.zw)) { return 0.0; }
  let away = (distance(float2(pixel) + 0.5, view.cut.xy) - 2.0) / view.cut.z;
  if (view.cutMoved == 0 || away > 1.0) { return view.historyLimit; }
  return min(view.historyLimit, select(away > 0.93, RIM_HISTORY, CUT_HISTORY));
}

float luminance(float3 colour) { return dot(colour, float3(0.2126, 0.7152, 0.0722)); }

// --- Random numbers -------------------------------------------------------

static uint seed;

uint scramble(uint value) {
  let state = value * 747796405u + 2891336453u;
  let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
  return (word >> 22u) ^ word;
}

float random() {
  seed = scramble(seed);
  return float(seed >> 8u) / 16777216.0;
}

float2 random2() { return float2(random(), random()); }

// Rounds to a 16-bit float, up or down by chance, so that the average stays exact. Plain
// rounding makes a running mean drift a little further with every frame.
float4 fairHalf(float4 value) {
  let unit = exp2(floor(log2(max(abs(value), float4(1e-4)))) - 10.0);
  return floor(value / unit + float4(random2(), random2())) * unit;
}

// Two directions across a third one, as rows: mul(place, basis) leads out of it.
float3x3 basisAround(float3 n) {
  let s = select(n.z >= 0.0, 1.0, -1.0);
  let a = -1.0 / (s + n.z);
  let b = n.x * n.y * a;
  return float3x3(float3(1.0 + s * n.x * n.x * a, s * b, -s * n.x), float3(b, s + n.y * n.y * a, -n.y), n);
}

float3 cosineDirection(float3 n, float2 xi) {
  let r = sqrt(xi.x);
  let phi = 2.0 * PI * xi.y;
  return mul(float3(r * cos(phi), r * sin(phi), sqrt(1.0 - xi.x)), basisAround(n));
}

float3 sphereDirection(float2 xi) {
  let y = 1.0 - 2.0 * xi.x;
  let r = sqrt(max(0.0, 1.0 - y * y));
  let phi = 2.0 * PI * xi.y;
  return float3(r * cos(phi), y, r * sin(phi));
}

float3 sunSample(float2 xi) {
  let r = sqrt(xi.x) * view.sunRadius;
  let phi = 2.0 * PI * xi.y;
  return normalize(mul(float3(r * cos(phi), r * sin(phi), 1.0), basisAround(view.sunDirection)));
}
