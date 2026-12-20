// Upward-moving turbulence shared by the flame sheets and the smoke.
#pragma once
#include "view.slang"

float fireNoise(float2 p) {
  let cell = uint2(int2(floor(p)));
  let index = cell.x + 157u * cell.y;
  let f = smoothstep(float2(0.0), float2(1.0), frac(p));
  let a = lerp(float(scramble(index)), float(scramble(index + 1u)), f.x);
  let b = lerp(float(scramble(index + 157u)), float(scramble(index + 158u)), f.x);
  return lerp(a, b, f.y) / 4294967296.0;
}

// Sample a vertical slice through the fuel bed. A different depth for each
// slice lets the near logs and stones hide the flame at its roots.
float3 flame(float2 p, float t, float strength) {
  let h = (p.y - 0.07) / (0.25 + strength * 0.5);
  if (h < 0.0 || h >= 1.0) { return float3(0.0); }
  let flow = float2(p.x * 8.0, h * 3.8 - t * 4.1);
  let sway = (fireNoise(flow * 0.58) - 0.5) * (0.08 + 0.21 * h);
  let wisps = fireNoise(flow + float2(sway * 7.0, 0.0)) + 0.42 * fireNoise(flow * 2.4);
  let edge = 1.0 - h - abs(p.x + sway) * 3.95 + (wisps - 0.82) * 0.84;
  let heat = smoothstep(-0.04, 0.62, edge);
  let gold = float3(10.0, 2.6, 0.17);
  let tint = lerp(float3(2.3, 0.19, 0.012), gold, heat * heat);
  return tint * smoothstep(-0.08, 0.08, edge) * smoothstep(0.0, 0.12, h) * strength;
}

float3 plume(float2 p, float t) {
  let h = p.y;
  let drift = 0.18 * h * h + 0.07 * sin(7.0 * h - t * 2.7);
  let smoke = fireNoise(float2((p.x - drift) * 7.0, h * 4.0 - t * 2.1));
  let density = smoke * exp(-18.0 * pow(abs(p.x - drift), 2.0)) * smoothstep(0.35, 0.8, h);
  var glow = float3(0.05, 0.039, 0.033) * density * (1.0 - smoothstep(0.85, 1.65, h));
  let size = max(0.006, 0.65 / view.pixelsPerMetre);
  for (var i = 0; i < 12; i++) {
    let phase = float(i) * 2.39996;
    let age = frac(phase + t * (0.74 + 0.21 * sin(phase)));
    let x = 0.15 * sin(phase) + age * (0.12 + 0.09 * sin(phase + 6.0 * age));
    let delta = (p - float2(x, 0.25 + age * (0.7 + 0.38 * cos(phase)))) * float2(1.0, 0.55);
    let spark = 1.0 - smoothstep(0.0, size * 1.6, length(delta));
    glow += float3(6.0, 1.3, 0.1) * (1.0 - age) * spark;
  }
  return glow;
}

float3 withFlames(int2 pixel, float3 colour, float height) {
  var result = colour;
  for (var i = 0u; i < view.fireCount; i++) {
    let fire = view.fires[i];
    if (fire.w == 0.0) { continue; }
    let offset = (float2(pixel) + 0.5 - screenPosition(fire.xyz)) / view.pixelsPerMetre;
    let p = float2(offset.x, -offset.y / view.up.y);
    if (abs(p.x) > 0.8 || p.y < -0.44 || p.y > 1.65) { continue; }
    let t = view.time + fire.x;
    // Depth along the eye ray relative to the vertical plane through the pit.
    let front = height - dot(fire.xyz - view.focus, view.toEye) - p.y * view.toEye.y;
    if (front > 0.36) { continue; }
    if (front < 0.0) {
      let d = p - float2(0.0, 0.34);
      result += (plume(p, t) + float3(0.42, 0.095, 0.012) * exp(-10.0 * dot(d, d))) * fire.w;
    }
    if (abs(p.x) > 0.35 || p.y > 1.0) { continue; }
    for (var j = -1; j <= 1; j++) {
      let layer = 0.145 * float(j);
      if (layer < front) { continue; }
      let local = p + float2(layer * 0.28, layer * view.toEye.y);
      result += flame(local, t + 9.0 * layer, fire.w * (1.0 - abs(layer) * 2.0));
    }
  }
  return result;
}
