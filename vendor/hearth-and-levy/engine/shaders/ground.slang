// Common surface evaluation for raster terrain and primary hardware hits.
#pragma once
float4 groundLayer(Texture2DArray<float4> maps, float2 p, uint layer, float lod) {
  let a = maps.SampleLevel(linearRepeat, float3(p / GROUND_METRES, layer), lod);
  let q = float2(p.x * 0.8 - p.y * 0.6, p.x * 0.6 + p.y * 0.8) * 0.37;
  let b = maps.SampleLevel(linearRepeat, float3(q / GROUND_METRES, layer), max(0.0, lod - 1.4));
  return lerp(a, b, 0.5);
}

void terrainMaterial(float2 point, float pixelsPerMetre, out float3 baseColour, out float3 surfaceNormal) {
  let lod = max(0.0, log2(GROUND_TEXELS / pixelsPerMetre));
  var blend = groundBlend(point);
  var albedo = float3(0.0);
  var detail = float3(0.0, 0.0, 1e-4);
  var total = 0.0;
  for (var layer = 0u; layer < GROUND_LAYERS; layer++) {
    // Weight is cubed below, so layers under 0.08 contribute < 0.2%.
    if (blend[layer] < 0.08) { continue; }
    let colour = groundLayer(groundAlbedo, point, layer, lod);
    // Raised parts of a layer cover the edge first.
    let weight = pow(blend[layer] * (0.3 + colour.a), 3.0);
    albedo += colour.rgb * weight;
    let dSample = select(
      lod > 4.0,
      groundDetail.SampleLevel(linearRepeat, float3(point / GROUND_METRES, layer), lod).xyz,
      groundLayer(groundDetail, point, layer, lod).xyz
    );
    detail += (dSample * 2.0 - 1.0) * weight;
    total += weight;
  }
  detail = normalize(detail);
  // Soaked ground along the water is darker.
  let height = groundHeight(point) - waterLevel(point);
  albedo *= lerp(0.5, 1.0, smoothstep(0.03, 0.16, height));
  let normal = normalize(groundNormal(point) + float3(detail.x, 0.0, -detail.y));
  baseColour = albedo / max(total, 1e-5);
  surfaceNormal = normal;
}
