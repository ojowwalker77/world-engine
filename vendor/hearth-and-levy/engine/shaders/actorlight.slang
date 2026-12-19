// Lights the characters. They cover few pixels, so each one can afford many rays per frame and
// needs no history: nothing trails behind a moving character.
//
#include "radiance.slang"
#include "material.slang"
#include "actors.slang"

[[vk::binding(9)]] StructuredBuffer<CacheCell> cache;

[[vk::binding(32)]] StructuredBuffer<ActorTile> actors;
[[vk::binding(33)]] Texture2DArray<float4> albedoTiles;
[[vk::binding(34)]] Texture2DArray<float4> normalTiles;
[[vk::binding(35)]] Texture2DArray<float> depthTiles;
[[vk::binding(36)]] Texture2DArray<float> sunTiles;
[[vk::binding(37)]] RWTexture2DArray<float4> colourOut;
[[vk::binding(38)]] RWTexture2DArray<float> heightOut;

static const int SUN_RAYS = 12;
static const int LANTERN_RAYS = 4;
// Decoded only in lighting. Hair shares normal type zero with metal and
// uses the upper half of albedo alpha for its strand direction.
static const uint HAIR = 4u;

// The share of the sun that the character itself leaves over at a point. The edge of a shadow widens
// with the distance to what casts it, so a first look around finds out how far away that is.
float ownShadow(ActorTile tile, float3 p, float turn) {
  let place = sunPlace(tile, p);
  let texels = float(SUN_TEXELS) / TILE_METRES; // per metre
  let at = (place.xy * float2(0.5, -0.5) + 0.5) * TILE_METRES * texels;
  let layer = int(tile.layer);
  let sharp = 1.5 / texels;

  // Only what reaches into the cone between the point and the disc of the sun is in the way.
  let reach = max(sharp, 0.5 * view.sunRadius);
  let looks = samplesFor(reach * texels);
  var gap = 0.0;
  var blockers = 0.0;
  for (var i = 0; i < looks; i++) {
    let offset = onDisc(i, looks, turn);
    let away = dot(offset, offset) * reach; // closer together in the middle, where the cone is narrow
    let depth = sunTiles[uint3(int2(at + offset * length(offset) * reach * texels), layer)];
    if (sunPasses(depth, place.z + away / max(view.sunRadius, 0.1)) > 0.0) { continue; }
    gap += (0.5 - depth) * SUN_RANGE - place.z;
    blockers += 1.0;
  }
  let blur = clamp(view.sunRadius * gap / max(blockers, 1.0), sharp, reach);
  let count = samplesFor(blur * texels);
  var lit = 0.0;
  for (var i = 0; i < count; i++) {
    let offset = onDisc(i, count, turn) * blur;
    lit += sunPasses(sunTiles[uint3(int2(at + offset * texels), layer)], place.z + length(offset));
  }
  return lit / float(count);
}

// Wide discs need more samples to look smooth. `radius` in texels.
int samplesFor(float radius) { return clamp(int(radius * 5.0), 8, 96); }

// Point `i` of `count`, spread evenly over a disc of radius one.
float2 onDisc(int i, int count, float turn) {
  let angle = turn + float(i) * 2.3999632;
  return float2(cos(angle), sin(angle)) * sqrt((float(i) + 0.5) / float(count));
}

// All eight cache cells around a point, blended. Characters get no second frame to average over.
CacheCell lightAround(float3 p) {
  let place = p / CACHE_CELL - 0.5;
  let base = floor(place);
  let f = place - base;
  CacheCell sum = {};
  var total = 0.0;
  for (var i = 0; i < 8; i++) {
    let corner = int3(i & 1, (i >> 1) & 1, i >> 2);
    let near = lerp(1.0 - f, f, float3(corner));
    let cell = cacheCell(int3(base) + corner);
    if (cell.place == 0u) { continue; }
    let weight = near.x * near.y * near.z;
    sum.mean += cell.mean * weight;
    sum.red += cell.red * weight;
    sum.green += cell.green * weight;
    sum.blue += cell.blue * weight;
    total += weight;
  }
  let scale = 1.0 / max(total, 1e-3);
  return CacheCell(sum.mean * scale, 0.0, sum.red * scale, 1u, sum.green * scale, 0.0, sum.blue * scale, 0.0);
}

float heightAt(int2 texel, int layer) { return (0.5 - depthTiles[uint3(texel, layer)]) * 2.0 * TILE_METRES; }

// Folds and the hollows between limbs see less of the sky.
float openness(int2 texel, int layer, float height, float turn) {
  let reach = 0.16 * view.tilePixels * float(SUPERSAMPLE) / TILE_METRES;
  var closed = 0.0;
  for (var i = 0; i < 12; i++) {
    let offset = onDisc(i, 12, turn);
    let rise = heightAt(texel + int2(offset * reach), layer) - height;
    let metres = length(offset) * 0.16;
    closed += clamp(rise / metres, 0.0, 1.0) * smoothstep(0.45, 0.1, rise);
  }
  return 1.0 - 0.75 * closed / 12.0;
}

// Soften the terminator on skin, with red light travelling furthest.
// Wool picks up a broad grazing sheen from the ends of its fibres.
float3 actorReflection(float4 albedo, uint material, float3 normal, float3 tangent, float3 direction) {
  let cosine = dot(normal, direction);
  if (material == HAIR) {
    // Hair reflects in a band across the strand, strongest when the
    // half-vector is perpendicular to the shaft (Kajiya-Kay).
    let alignment = dot(tangent, normalize(direction + view.toEye));
    let sheen = pow(max(0.0, 1.0 - alignment * alignment), 32.0);
    let glint = (0.045 + 0.30 * sqrt(albedo.rgb)) * sheen;
    return (albedo.rgb + glint) * max(cosine, 0.0) / PI;
  }
  if (material == SKIN) {
    let wrap = float3(0.38, 0.17, 0.10);
    let diffuse = max(float3(0.0), cosine + wrap) / (1.0 + wrap);
    return albedo.rgb * diffuse / PI + 0.55 * specular(normal, direction, albedo.a);
  }
  if (material == CLOTH) {
    let edge = 1.0 - clamp(dot(normal, view.toEye), 0.0, 1.0);
    let fibres = sqrt(albedo.rgb) * (0.48 * edge * edge);
    // Only wet cloth is this smooth.
    let film = smoothstep(0.68, 0.45, albedo.a) * specular(normal, direction, albedo.a);
    return (albedo.rgb + fibres) * max(cosine, 0.0) / PI + film;
  }
  return reflected(albedo.rgb, albedo.a, normal, direction);
}

// entry: actorlightMain compute rays
[shader("compute")]
[numthreads(8, 8, 1)]
void actorlightMain(uint3 id : SV_DispatchThreadID) {
  if (id.z >= view.actorCount || any(float2(id.xy) >= view.tilePixels)) { return; }
  let tile = actors[id.z];
  let layer = int(id.z);
  var albedo = float4(0.0);
  var normal = float3(0.0);
  var material = 0u;
  var tangent = float3(0.0);
  var height = 0.0;
  var covered = 0.0;
  for (var i = 0; i < SUPERSAMPLE * SUPERSAMPLE; i++) {
    let texel = int2(id.xy) * SUPERSAMPLE + int2(i % SUPERSAMPLE, i / SUPERSAMPLE);
    if (depthTiles[uint3(texel, layer)] >= 1.0) { continue; }
    let colour = albedoTiles[uint3(texel, layer)];
    let surface = normalTiles[uint3(texel, layer)];
    let n = surface.xyz * 2.0 - 1.0;
    normal += n;
    let kind = uint(round(surface.a * 3.0));
    let hair = kind == 0u && colour.a > 0.5;
    let roughness = select(kind == 0u, colour.a * (255.0 / 127.0), colour.a);
    albedo += float4(colour.rgb * colour.rgb, select(hair, 0.5, roughness));
    if (covered == 0.0) {
      material = select(hair, HAIR, kind);
      if (hair) {
        let angle = (colour.a * 255.0 - 128.0) * (PI / 127.0);
        tangent = mul(float3(cos(angle), sin(angle), 0.0), basisAround(normalize(n)));
      }
    }
    height += heightAt(texel, layer);
    covered += 1.0;
  }
  if (covered == 0.0) {
    colourOut[uint3(id.xy, layer)] = float4(0.0);
    return;
  }
  albedo /= covered;
  normal = normalize(normal + view.toEye * 1e-3);
  height = height / covered + heightToEye(tile.middle);
  let pixel = tileCorner(tile) + float2(id.xy) + 0.5;
  let p = worldPosition(pixel + view.jitter, toDepth(height)) + normal * 0.015;

  // The pattern of random numbers belongs to the tile and never changes, so shadows do not flicker.
  seed = scramble(id.x + scramble(id.y + 1u));
  let turn = random() * 6.2831853;
  let around = lightAround(p);
  let bounced = around.mean + 1.6 * float3(dot(around.red, normal), dot(around.green, normal), dot(around.blue, normal));
  let open = openness(int2(id.xy) * SUPERSAMPLE, layer, height - heightToEye(tile.middle), turn);
  var light = albedo.rgb * max(bounced, around.mean * 0.15) * open;
  light += albedo.rgb * fireLight(p, normal) * open;

  if (dot(normal, view.sunDirection) > select(material == SKIN, -0.38, 0.0)) {
    var lit = ownShadow(tile, p, turn);
    if (lit > 0.0) {
      var through = 0.0;
      for (var i = 0; i < SUN_RAYS; i++) { through += visibility(p, sunSample(random2()), FAR); }
      lit *= through / float(SUN_RAYS);
    }
    light += actorReflection(albedo, material, normal, tangent, view.sunDirection) * view.sunColour * lit;
  }
  if (lanternOdds(p) > 0.0) {
    var lamp = float3(0.0);
    for (var i = 0; i < LANTERN_RAYS; i++) {
      let ray = sampleLantern(p);
      lamp += actorReflection(albedo, material, normal, tangent, ray.direction) * ray.irradiance * visibility(p, ray.direction, ray.distance);
    }
    light += lamp / float(LANTERN_RAYS);
  }
  let share = covered / float(SUPERSAMPLE * SUPERSAMPLE);
  colourOut[uint3(id.xy, layer)] = float4(light * share, share);
  heightOut[uint3(id.xy, layer)] = height;
}
