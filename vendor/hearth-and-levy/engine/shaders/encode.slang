// Turns one heading of a card into tiles.
//
// Every tile starts with one surface that fits all its texels as well as possible. The texel that is
// described worst then founds a surface of its own, everybody moves to the surface that suits them
// best, and so on, until all are described well or eight surfaces are taken.
#include "tile.slang"

[[vk::binding(0)]] ConstantBuffer<CardJob> card;
[[vk::binding(1)]] Texture2D<float4> fineColour; // both have two by two samples per texel
[[vk::binding(2)]] Texture2D<float4> fineSurface;
[[vk::binding(3)]] RWStructuredBuffer<uint> directory;
[[vk::binding(4)]] RWStructuredBuffer<uint> tiles; // the number of words taken, then the words

static const uint TEXELS = 64u;
static const int ROUNDS = 2; // of moving and fitting after every new surface

// The size of an error that counts as one: texels of depth, part of a normal, share of full colour.
static const float DEPTH_ERROR = 3.3;
static const float NORMAL_ERROR = 0.15;
static const float COLOUR_ERROR = 0.1;
static const float WRONG_KIND = 16.0; // leaf instead of wood
static const float GOOD_ENOUGH = 4.0; // sum of squared errors

struct Texel { float coverage; float depth; float2 normal; float3 colour; float leaf; };

static Texel texels[TEXELS];
static uint owner[TEXELS];
static Surface surfaces[MAX_SURFACES];

// Colour is averaged by coverage. Depth and normal cannot be averaged across the edge of a leaf,
// so the front-most sample speaks for them.
Texel loadTexel(uint2 corner) {
  var colour = float3(0.0);
  var covered = 0.0;
  var front = float4(0.0);
  for (var i = 0u; i < 4u; i++) {
    let sample = corner + uint2(i & 1u, i >> 1u);
    let c = fineColour[sample];
    if (c.a == 0.0) { continue; }
    let s = fineSurface[sample];
    if (covered == 0.0 || heightOf(s) > heightOf(front)) { front = s; }
    colour += c.rgb * c.rgb;
    covered += 1.0;
  }
  let e = front.rg * 2.0 - 1.0;
  let q = float2(e.x + e.y, e.x - e.y) * 0.5;
  let normal = q * rsqrt(dot(q, q) + pow(1.0 - abs(q.x) - abs(q.y), 2.0));
  let leaf = float(uint(front.a * 255.0 + 0.5) & 1u);
  return Texel(covered * 0.25, (heightOf(front) * 2.0 - 1.0) * card.depthRadius, normal, sqrt(colour / max(covered, 1.0)), leaf);
}

// 15 bits of depth and one leaf bit share two channels, see capture.slang.
float heightOf(float4 surface) {
  let bits = uint(surface.b * 255.0 + 0.5) * 256u + uint(surface.a * 255.0 + 0.5);
  return float(bits >> 1u) / 32767.0;
}

float3 placeOf(uint texel) { return placeInTile(uint2(texel % TILE, texel / TILE)); }

// The point between the two colours of a surface that comes closest to a texel.
float blendOf(Texel t, Surface s) {
  let range = s.bright - s.dark;
  return clamp(dot(t.colour - s.dark, range) / max(dot(range, range), 1e-6), 0.0, 1.0);
}

float errorOf(Texel t, float3 place, Surface s) {
  let depth = (t.depth - dot(place, s.depth)) / DEPTH_ERROR;
  let normal = (t.normal - float2(dot(place, s.normalX), dot(place, s.normalY))) / NORMAL_ERROR;
  let colour = (t.colour - lerp(s.dark, s.bright, blendOf(t, s))) / COLOUR_ERROR;
  return min(depth * depth, 100.0) + dot(normal, normal) + dot(colour, colour) + WRONG_KIND * abs(t.leaf - s.leaf);
}

// Every texel moves to the surface that describes it best. Returns the one that is still worst off.
float2 assign(uint count) {
  var worst = float2(0.0); // error, texel
  for (var i = 0u; i < TEXELS; i++) {
    if (texels[i].coverage == 0.0) { continue; }
    let place = placeOf(i);
    var least = 1e9;
    for (var k = 0u; k < count; k++) {
      let error = errorOf(texels[i], place, surfaces[k]);
      if (error < least) { least = error; owner[i] = k; }
    }
    if (least > worst.x) { worst = float2(least, float(i)); }
  }
  return worst;
}

// Slopes of the straight line through the values of a surface's texels, by least squares.
// `spread` holds the sums of squares xx, yy and xy. The last term keeps narrow surfaces steady.
float2 slopes(float2 sums, float3 spread, float steadiness) {
  let a = spread.x + steadiness;
  let b = spread.y + steadiness;
  return float2(b * sums.x - spread.z * sums.y, a * sums.y - spread.z * sums.x) / (a * b - spread.z * spread.z);
}

void fit(uint k) {
  var count = 0.0;
  Texel mean = {};
  var middle = float2(0.0);
  for (var i = 0u; i < TEXELS; i++) {
    if (texels[i].coverage == 0.0 || owner[i] != k) { continue; }
    count += 1.0;
    middle += placeOf(i).yz;
    mean.depth += texels[i].depth;
    mean.normal += texels[i].normal;
    mean.colour += texels[i].colour;
    mean.leaf += texels[i].leaf;
  }
  if (count == 0.0) { return; }
  middle /= count;
  mean.depth /= count;
  mean.normal /= count;
  mean.colour /= count;

  var spread = float3(0.0);
  var depth = float2(0.0);
  var normalX = float2(0.0);
  var normalY = float2(0.0);
  var hues = float3x3(0.0); // how the colours vary together
  for (var i = 0u; i < TEXELS; i++) {
    if (texels[i].coverage == 0.0 || owner[i] != k) { continue; }
    let away = placeOf(i).yz - middle;
    spread += float3(away * away, away.x * away.y);
    depth += away * (texels[i].depth - mean.depth);
    normalX += away * (texels[i].normal.x - mean.normal.x);
    normalY += away * (texels[i].normal.y - mean.normal.y);
    let tone = texels[i].colour - mean.colour;
    hues += float3x3(tone * tone.x, tone * tone.y, tone * tone.z);
  }
  depth = clamp(slopes(depth, spread, 0.5), float2(-STEEPEST_DEPTH), float2(STEEPEST_DEPTH));
  normalX = clamp(slopes(normalX, spread, 4.5), float2(-STRONGEST_BEND), float2(STRONGEST_BEND));
  normalY = clamp(slopes(normalY, spread, 4.5), float2(-STRONGEST_BEND), float2(STRONGEST_BEND));

  // The line through the cloud of colours, and how far they reach along it.
  var line = float3(0.5, 0.7, 0.5);
  for (var i = 0; i < 6; i++) { line = normalize(mul(line, hues) + line * 1e-5); }
  var reach = float2(0.0);
  for (var i = 0u; i < TEXELS; i++) {
    if (texels[i].coverage == 0.0 || owner[i] != k) { continue; }
    let along = dot(texels[i].colour - mean.colour, line);
    reach = float2(min(reach.x, along), max(reach.y, along));
  }
  surfaces[k] = Surface(
    float3(mean.depth - dot(depth, middle), depth), round(mean.leaf / count),
    float3(mean.normal.x - dot(normalX, middle), normalX),
    float3(mean.normal.y - dot(normalY, middle), normalY),
    clamp(mean.colour + line * reach.x, float3(0.0), float3(1.0)), clamp(mean.colour + line * reach.y, float3(0.0), float3(1.0))
  );
}

// entry: encodeMain compute
[shader("compute")]
[numthreads(8, 4, 1)]
void encodeMain(uint3 thread : SV_DispatchThreadID) {
  let id = uint2(thread.x, thread.y + card.firstRow);
  if (any(id >= card.tiles)) { return; }
  let corner = id * TILE;
  var filled = false;
  for (var i = 0u; i < TEXELS; i++) {
    texels[i] = loadTexel((corner + uint2(i % TILE, i / TILE)) * 2u);
    owner[i] = 0u;
    filled |= texels[i].coverage > 0.0;
  }
  if (!filled) { return; } // the directory starts out as zeros

  var count = 1u;
  fit(0u);
  while (true) {
    let worst = assign(count);
    if (worst.x < GOOD_ENOUGH || count == MAX_SURFACES) { break; }
    let founder = texels[uint(worst.y)];
    surfaces[count] = Surface(
      float3(founder.depth, 0.0, 0.0), founder.leaf,
      float3(founder.normal.x, 0.0, 0.0), float3(founder.normal.y, 0.0, 0.0), founder.colour, founder.colour
    );
    count++;
    for (var round = 0; round < ROUNDS; round++) {
      assign(count);
      for (var k = 0u; k < count; k++) { fit(k); }
    }
  }

  uint first;
  InterlockedAdd(tiles[0], TEXEL_WORDS + count * SURFACE_WORDS, first);
  directory[(card.heading * card.tiles.y + id.y) * card.tiles.x + id.x] = card.directoryWords + first;
  for (var word = 0u; word < TEXEL_WORDS; word++) {
    var bits = 0u;
    for (var b = 0u; b < 4u; b++) {
      let i = word * 4u + b;
      if (texels[i].coverage == 0.0) { continue; }
      bits |= packTexel(TexelCode(texels[i].coverage, blendOf(texels[i], surfaces[owner[i]]), owner[i])) << (b * 8u);
    }
    tiles[1 + first + word] = bits;
  }
  for (var k = 0u; k < count; k++) {
    let words = packSurface(surfaces[k], card.depthRadius);
    for (var w = 0u; w < SURFACE_WORDS; w++) { tiles[1 + first + TEXEL_WORDS + k * SURFACE_WORDS + w] = words[w]; }
  }
}
