// Rasterises what the camera sees. This replaces primary rays.
#include "view.slang"
#include "terrain.slang"
#include "soil.slang"
#include "tile.slang"

[[vk::binding(0)]] ConstantBuffer<View> view;
[[vk::binding(1)]] ConstantBuffer<World> world;
[[vk::binding(2)]] Texture2D<float4> heights;
[[vk::binding(3)]] SamplerState linearRepeat;
[[vk::binding(4)]] Texture2DArray<float4> soil;
[[vk::binding(5)]] Texture2DArray<float4> groundAlbedo;
[[vk::binding(6)]] Texture2DArray<float4> groundDetail;
[[vk::binding(7)]] StructuredBuffer<Instance> instances;
[[vk::binding(8)]] StructuredBuffer<Species> speciesTable;
[[vk::binding(9)]] StructuredBuffer<uint> visible;

struct Pixel {
  float4 albedo : SV_Target0; // square-root encoded, leaf mask in alpha
  float4 normal : SV_Target1; // height toward the eye in alpha, so the filter reads one texture less
};

// --- Terrain: one instance per chunk in view ------------------------------
//
// Corners lie on the texels of the heights, so what is drawn is what rays meet.

struct Ground {
  float4 clip : SV_Position;
  float2 point : L0;
};

[vk::constant_id(0)] const uint TERRAIN_STEP = 1u; // 1 for 96x96, 2 for 48x48 when zoomed out

// entry: terrainVertex vertex
[shader("vertex")]
Ground terrainVertex(uint index : SV_VertexID, uint chunk : SV_VulkanInstanceID) {
  let side = CHUNK_TEXELS / TERRAIN_STEP;
  let quad = index / 6u;
  const uint2 corners[] = { uint2(0, 0), uint2(0, 1), uint2(1, 0), uint2(1, 0), uint2(0, 1), uint2(1, 1) };
  let texel = (uint2(quad % side, quad / side) + corners[index % 6u]) * TERRAIN_STEP;
  let corner = world.corner + float2(uint2(chunk % WINDOW_CHUNKS, chunk / WINDOW_CHUNKS)) * CHUNK;
  let p = corner + (float2(texel) + 0.5) / float(CHUNK_TEXELS) * CHUNK;
  return Ground(clipPosition(float3(p.x, groundHeight(p), p.y)), p);
}

// Two scales turned against each other hide the repeat.
#include "ground.slang"

// entry: terrainFragment fragment
[shader("fragment")]
Pixel terrainFragment(Ground input) {
  float3 albedo, normal;
  terrainMaterial(input.point, view.pixelsPerMetre, albedo, normal);
  return Pixel(float4(sqrt(albedo), 0.0), float4(normal, fromDepth(input.clip.z)));
}

// --- Impostor cards -------------------------------------------------------

struct Card {
  float4 clip : SV_Position;
  float2 uv : L0;
  float height : L1; // toward the eye, relative to the focus plane
  nointerpolation uint heading : L2;
  nointerpolation float2 size : L3; // in texels
  nointerpolation float2 depth : L4; // the deepest, in texels, and the length of a texel
  nointerpolation float3 tint : L5;
  nointerpolation uint salt : L6;
  nointerpolation uint species : L7;
};

float3 leafTint(float variation) {
  let warm = variation - 0.5;
  let shade = 1.0 + 0.2 * (frac(variation * 7.3) - 0.5);
  return float3(1.0 + 0.35 * warm, 1.0 + 0.08 * warm, 1.0 - 0.2 * warm) * shade;
}

// Height of the ground where a point of a card meets it, relative to the instance.
float groundRise(float3 position, float2 corner, float2 backDir) {
  return groundHeight(position.xz + view.right.xz * corner.x + backDir * corner.y) - position.y;
}

// entry: cardVertex vertex
[shader("vertex")]
Card cardVertex(uint vertex : SV_VertexID, uint index : SV_VulkanInstanceID) {
  let id = visible[index];
  let item = instances[id];
  let kind = item.kind & 0xffff;
  let species = speciesTable[kind];
  let side = float2(float(vertex & 1u), float(vertex >> 1u));
  let uv = float2(side.x, 1.0 - side.y); // texture rows run downward
  let corner = lerp(species.rect.xy, species.rect.zw, side) * item.scale;
  var point = item.position + view.right * corner.x + view.up * corner.y;
  var height = dot(item.position - view.focus, view.toEye);
  if (item.tilt != 0.0) {
    let h = corner.y / view.up.y;
    // Rotate the card width as well as its centre line. Otherwise the
    // whole crown collapses into one scanline in a side-on fall.
    let axis = float3(sin(item.tiltHeading), 0.0, cos(item.tiltHeading));
    let across = corner.x * dot(axis, view.right);
    let shift = h * sin(item.tilt) + across * (cos(item.tilt) - 1.0);
    let drop = h * (cos(item.tilt) - 1.0) - across * sin(item.tilt);
    let delta = axis * shift + float3(0.0, drop, 0.0);
    point += delta;
    height += dot(delta, view.toEye);
  }

  if (species.followsGround != 0) {
    // Shear low plants along the slope. Valid because they hug the ground plane.
    // On a rounded bank the middle would sink in, so the whole card is raised by that much.
    let backDir = normalize(view.toEye.xz) * (-1.0 / view.toEye.y);
    let low = species.rect.xy * item.scale;
    let high = species.rect.zw * item.scale;
    let corners = groundRise(item.position, low, backDir) + groundRise(item.position, high, backDir)
      + groundRise(item.position, float2(low.x, high.y), backDir) + groundRise(item.position, float2(high.x, low.y), backDir);
    let sag = groundRise(item.position, (low + high) * 0.5, backDir) - corners * 0.25;
    let rise = groundRise(item.position, corner, backDir) + max(0.0, sag);
    point.y += rise;
    height += rise * view.toEye.y;
  }

  let heading = (view.heading + 8 - (item.kind >> 16)) % 8;
  let density = species.texelsPerMetre;
  return Card(
    clipPosition(point), uv, height, heading, round((species.rect.zw - species.rect.xy) * density),
    float2(species.depthRadius * density, item.scale / density), leafTint(item.tint), scramble(id), kind
  );
}

struct CardPixel {
  float4 albedo : SV_Target0;
  float4 normal : SV_Target1;
  float depth : SV_Depth;
};

// How see-through a plant is at a pixel. Only what rises in front of the character opens up, and
// it does so by chance: accumulated frames turn that into smooth transparency.
float openingAt(float2 pixel, float height) {
  if (view.cut.w <= 0.0) { return 0.0; }
  let away = distance(pixel, view.cut.xy) / view.cut.z;
  if (away >= 1.0 || worldPosition(pixel, toDepth(height)).y < view.cutFeet + 0.6) { return 0.0; }
  return view.cut.w * (1.0 - smoothstep(0.55, 1.0, away));
}

// entry: cardFragment fragment
[shader("fragment")]
CardPixel cardFragment(Card input) {
  let texel = uint2(clamp(input.uv * input.size, float2(0.0), input.size - 1.0));
  let across = uint2(input.size) / TILE;
  let species = speciesTable[input.species];
  let tiles = (uint*)species.tiles;
  let tile = tiles[(input.heading * across.y + texel.y / TILE) * across.x + texel.x / TILE];
  // After `discard` a shader still runs on, and would read beyond the card without a texel.
  if (tile == 0u) { discard; return {}; }
  let i = (texel.y % TILE) * TILE + texel.x % TILE;
  let code = (tiles[tile + i / 4u] >> (i % 4u * 8u)) & 255u;
  if (code == 0u) { discard; return {}; }
  let seen = unpackTexel(code);
  // Coverage becomes a probability. Accumulated frames turn it back into clean edges.
  seed = scramble(uint(input.clip.x) + scramble(uint(input.clip.y) + scramble(view.frame ^ input.salt)));
  if (seen.coverage <= random()) { discard; return {}; }

  let first = tile + TEXEL_WORDS + seen.surface * SURFACE_WORDS;
  let surface = unpackSurface(uint4(tiles[first], tiles[first + 1u], tiles[first + 2u], tiles[first + 3u]), input.depth.x);
  let place = placeInTile(texel);
  let height = input.height + dot(place, surface.depth) * input.depth.y;
  if (view.fireCount > 0) {
    let point = worldPosition(input.clip.xy, toDepth(height));
    for (uint j = 0; j < view.fireCount; j++) {
      let relative = point - view.fires[j].xyz;
      let radius = length(relative.xz);
      if (relative.y < 0.6 && radius < 0.44) { discard; return {}; }
      // Tread down grass around the bed. Feather its edge back into the meadow.
      if (species.followsGround != 0 && radius < 2.15 && random() > smoothstep(1.45, 2.15, radius)) {
        discard;
        return {};
      }
    }
  }
  if (random() < openingAt(input.clip.xy, height)) { discard; return {}; }
  let n = float2(dot(place, surface.normalX), dot(place, surface.normalY));
  let normal = normalize(view.right * n.x + view.up * n.y + view.toEye * sqrt(max(1.0 - dot(n, n), 4e-4)));
  let colour = lerp(surface.dark, surface.bright, seen.blend) * sqrt(lerp(float3(1.0), input.tint, surface.leaf));
  return CardPixel(float4(colour, surface.leaf), float4(normal, height), toDepth(height));
}

struct Rigid {
  float4 clip : SV_Position;
  float3 colour : L0;
  float3 normal : L1;
  float height : L2;
};

// entry: rigidVertex vertex
[shader("vertex")]
Rigid rigidVertex(
  [[vk::location(0)]] float3 position, [[vk::location(1)]] float4 normal, [[vk::location(2)]] float4 colour,
  [[vk::location(6)]] float4 x, [[vk::location(7)]] float4 y, [[vk::location(8)]] float4 z, [[vk::location(9)]] float4 origin
) {
  let basis = float3x3(x.xyz, y.xyz, z.xyz);
  let point = mul(position, basis) + origin.xyz;
  return Rigid(clipPosition(point), sqrt(colour.rgb), mul(normal.xyz, basis), dot(point - view.focus, view.toEye));
}

// entry: rigidFragment fragment
[shader("fragment")]
Pixel rigidFragment(Rigid input) {
  return Pixel(float4(input.colour, 0.0), float4(normalize(input.normal), input.height));
}
