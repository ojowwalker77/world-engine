// Refreshes one slice of the radiance cache per frame. Its rays end in the cache itself,
// so light gains a bounce with every refresh.
#include "radiance.slang"

[[vk::binding(9)]] RWStructuredBuffer<CacheCell> cache;

static const uint RAYS = 1u; // 1 R2-stratified sphere ray per refresh; 8-cell trilinear jitter + pixel accumulation stays smooth
static const float CACHE_REACH = 24.0; // metres before falling back to cache/sky
static const int BELOW_GROUND = 2; // layers under the middle of a column, for slopes
static const float SETTLED = 32.0; // refreshes after which a cell rests, until the light changes
static const float LEARNING = 24.0; // the most that counts near the edge of the window, where the neighbours are missing
static const float EDGE = 48.0; // metres

// Counts up from `start` through the cells that share a slot and finds the one that is covered.
int2 unwrap(int2 slot, int2 start, int size) { return start + ((slot - start) % size + size) % size; }

void gather(inout CacheCell cell, float3 light, float3 direction) {
  cell.mean += light;
  cell.red += light.r * direction;
  cell.green += light.g * direction;
  cell.blue += light.b * direction;
}

// entry: cacheMain compute rays
[shader("compute")]
[numthreads(8, 1, 8)]
void cacheMain(uint3 id : SV_DispatchThreadID) {
  let frame = view.frame;
  // Interleave the slices, so neighbouring cells refresh at different times.
  let slot = int3(uint3(id.x, id.y * CACHE_SLICES + (id.x + id.z * 3u + frame) % CACHE_SLICES, id.z));
  if (slot.y >= CACHE_LAYERS) { return; }
  let column = unwrap(slot.xz, int2(view.cacheCorner), CACHE_SIDE);
  let middle = (float2(column) + 0.5) * CACHE_CELL;
  let edgeDist = windowEdge(middle);
  if (edgeDist < 0.0) { return; }
  // Skip cells far outside the camera's visible frustum (keep 20 m margin for off-screen bounce).
  let ground = groundHeight(middle);
  let rel = float3(middle.x, ground, middle.y) - view.focus;
  let halfSpan = view.size * 0.5 / view.pixelsPerMetre + 20.0;
  if (abs(dot(rel, view.right)) > halfSpan.x || abs(dot(rel, view.up)) > halfSpan.y) { return; }
  let most = select(edgeDist < EDGE, LEARNING, SETTLED);

  // The layers follow the ground up and down, so mountains need no taller cache than plains.
  let floorLayer = int(floor(ground / CACHE_CELL)) - BELOW_GROUND;
  let cell = int3(column.x, unwrap(int2(slot.y), int2(floorLayer), CACHE_LAYERS).x, column.y);
  let index = cacheIndex(cell);
  let old = cacheCell(cell);
  let refreshes = min(old.age, view.cacheRefreshes);
  // While panning/zooming, refresh on even frames and only warm newly uncovered cells.
  let moved = any(view.origin != view.previousOrigin) || isZooming();
  if (moved && (frame & 1u) != 0u) { return; }
  if (refreshes >= most || (moved && old.place != 0u && old.age >= 6.0)) { return; }
  seed = scramble(uint(index) ^ scramble(frame));

  let corner = float3(cell) * CACHE_CELL;
  let top = corner.y + CACHE_CELL;
  var p = corner + float3(random(), random(), random()) * CACHE_CELL;
  let groundAtP = groundHeight(p.xz) + 0.1;
  if (groundAtP > top) { return; }
  if (p.y < groundAtP) { p.y = lerp(groundAtP, top, random()); }
  let roof = cells[cellIndex(int2(floor(p.xz / CELL)))].roof;
  if (corner.y > roof + CACHE_CELL) { return; } // open air, where no ray can end

  CacheCell fresh = {};
  fresh.sun = visibility(p, sunSample(random2()), FAR);
  // Low-discrepancy R2 sphere direction per cell converges faster than white noise.
  let base = float2(float(scramble(uint(index) + 3u) >> 8u), float(scramble(uint(index) + 80u) >> 8u)) / 16777216.0;
  let ageIdx = uint(old.age) % 4096u;
  for (var i = 0u; i < RAYS; i++) {
    let xi = frac(base + float(ageIdx * RAYS + i) * float2(0.7548776662, 0.569840291));
    let direction = sphereDirection(xi);
    gather(fresh, incoming(p, direction, CACHE_REACH) / float(RAYS), direction);
  }
  let odds = lanternOdds(p);
  if (random() < odds) {
    let lamp = sampleLantern(p);
    gather(fresh, lamp.irradiance * visibility(p, lamp.direction, lamp.distance) / (4.0 * PI * odds), lamp.direction);
  }

  // A plain average would hold on to light from before a change. Weighing fresh samples three times
  // as much lets old light fade with the cube of time.
  let t = select(old.place == 0u, 1.0, min(0.5, 3.0 / (refreshes + 3.0)));
  cache[index] = CacheCell(
    lerp(old.mean, fresh.mean, t), lerp(old.sun, fresh.sun, t),
    lerp(old.red, fresh.red, t), placeOf(cell),
    lerp(old.green, fresh.green, t), min(old.age + 1.0, most),
    lerp(old.blue, fresh.blue, t), 0.0
  );
}
