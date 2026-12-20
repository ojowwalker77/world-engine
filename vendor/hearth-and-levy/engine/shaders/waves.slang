// Adds up the waves of both tiles, and shrinks the tiles for far zoom. See waves.js, and sizes.js for
// the sizes.
//
//   red, green   slope of the water
//   blue         height, in metres for a steepness of one
//   alpha        square of the slope. Its mean in a smaller copy tells how rough the water is
//                between the pixels, which no longer shows in the mean slope.
//
// The third layer holds clouds: how much of the sky they cover, then how thick they are.
#include "shared.slang"

static const float TURN = 6.28318531;

[[vk::binding(0)]] ConstantBuffer<float4> time;
[[vk::binding(1)]] StructuredBuffer<Wave> waves;
[[vk::binding(2)]] RWTexture2DArray<float4> tileOut;
[[vk::binding(3)]] Texture2DArray<float4> larger;

// entry: addWaves compute
[shader("compute")]
[numthreads(8, 8, 1)]
void addWaves(uint3 id : SV_DispatchThreadID) {
  let place = float2(id.xy) / float(WAVE_TEXELS);
  let metres = WAVE_TILES[id.z];
  var slope = float2(0.0);
  var height = 0.0;
  for (var i = 0u; i < WAVES; i++) {
    let wave = waves[id.z * WAVES + i];
    let phase = TURN * (dot(wave.fits, place) + frac(float(i) * 0.7548776662)) - wave.speed * time.x;
    let k = TURN * wave.fits / metres;
    let size = max(length(k), 1e-3);
    slope += k / size * (wave.steepness * cos(phase));
    height += wave.steepness / size * sin(phase);
  }
  tileOut[uint3(id.xy, id.z)] = float4(slope, height, dot(slope, slope));
}

// entry: shrink compute
[shader("compute")]
[numthreads(8, 8, 1)]
void shrink(uint3 id : SV_DispatchThreadID) {
  let corner = id.xy * 2u;
  var sum = float4(0.0);
  for (var i = 0u; i < 4u; i++) { sum += larger[uint3(corner + uint2(i & 1u, i >> 1u), id.z)]; }
  tileOut[uint3(id.xy, id.z)] = sum * 0.25;
}

float lot(uint2 cell) {
  var bits = cell.x * 747796405u + cell.y * 2891336453u + 277803737u;
  bits = ((bits >> ((bits >> 28u) + 4u)) ^ bits) * 277803737u;
  return float((bits >> 22u) ^ bits) / 4294967295.0;
}

// Noise that repeats after so many cells.
float noise(float2 place, uint cells) {
  let p = place * float(cells);
  let cell = uint2(floor(p)) % cells;
  let f = frac(p);
  let w = f * f * (3.0 - 2.0 * f);
  let next = (cell + 1) % cells;
  let salt = uint2(cells * 31u, cells * 17u);
  return lerp(
    lerp(lot(cell + salt), lot(uint2(next.x, cell.y) + salt), w.x),
    lerp(lot(uint2(cell.x, next.y) + salt), lot(next + salt), w.x),
    w.y);
}

// entry: drawClouds compute
[shader("compute")]
[numthreads(8, 8, 1)]
void drawClouds(uint3 id : SV_DispatchThreadID) {
  let place = (float2(id.xy) + 0.5) / float(WAVE_TEXELS);
  // Broad shapes, torn by finer ones.
  let bend = float2(noise(place, 5u), noise(place + 0.37, 5u)) * 0.11;
  var sum = 0.0;
  var weight = 0.5;
  var cells = 4u;
  for (var i = 0; i < 5; i++) {
    sum += noise(frac(place + bend), cells) * weight;
    weight *= 0.52;
    cells *= 2u;
  }
  tileOut[uint3(id.xy, 2)] = float4(smoothstep(0.54, 0.68, sum), smoothstep(0.35, 0.7, sum), 0.0, 0.0);
}
