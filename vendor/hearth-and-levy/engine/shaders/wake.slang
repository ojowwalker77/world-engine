// One step of the water and the ground around the hero.
//
//   red     how far the water stands above its level, in metres
//   green   how fast it rises
//   blue    how wet the ground is, from 0 to 1
//   alpha   foam
//
// Every cell lives at its place modulo the grid, so moving on costs nothing. Cells that came in anew
// start out calm and dry.
#include "terrain.slang"

[[vk::binding(0)]] ConstantBuffer<WakeStep> tick;
[[vk::binding(1)]] ConstantBuffer<World> world;
[[vk::binding(2)]] Texture2D<float4> heights;
[[vk::binding(3)]] SamplerState linearRepeat;
[[vk::binding(4)]] Texture2D<float4> old;
[[vk::binding(5)]] RWTexture2D<float4> next;

static const float GRAVITY = 9.81;
static const float DEEP = 0.14; // metres. Deeper water carries these small waves no faster
static const float CALM = 0.75; // share of a wave that fades per second
static const float FOAM_FADES = 0.9; // the same for foam
static const float DRIES = 0.028; // of the wetness of the ground, per second
static const float HIGHEST = 0.16; // metres

float4 cellAt(int2 cell) {
  if (any(cell < tick.cornerBefore) || any(cell >= tick.cornerBefore + WAKE_CELLS)) { return float4(0.0); }
  return old[cell & int2(WAKE_CELLS - 1)];
}

// entry: wakeMain compute
[shader("compute")]
[numthreads(8, 8, 1)]
void wakeMain(uint3 id : SV_DispatchThreadID) {
  let cell = tick.corner + ((int2(id.xy) - tick.corner) & int2(WAKE_CELLS - 1));
  let p = (float2(cell) + 0.5) * WAKE_CELL;
  let depth = waterLevel(p) - groundHeight(p);
  var now = cellAt(cell);
  let dt = tick.seconds;

  if (depth > 0.0) {
    let around = cellAt(cell + int2(1, 0)).r + cellAt(cell - int2(1, 0)).r
      + cellAt(cell + int2(0, 1)).r + cellAt(cell - int2(0, 1)).r;
    let bend = (around - 4.0 * now.r) / (WAKE_CELL * WAKE_CELL);
    now.g += GRAVITY * min(depth, DEEP) * bend * dt;
    // Water falls asleep along the shore and the border of the grid.
    let inside = min(cell - tick.corner, tick.corner + WAKE_CELLS - 1 - cell);
    let border = smoothstep(0.0, 40.0, float(min(inside.x, inside.y)));
    now.g *= exp(-dt * (CALM + 5.0 * (1.0 - border) + 3.0 * smoothstep(0.05, 0.0, depth)));
    now.r += now.g * dt;
    now.b = 0.0;
  } else {
    // A wave that runs up the bank wets it.
    let reach = max(max(cellAt(cell + int2(1, 0)).r, cellAt(cell - int2(1, 0)).r),
      max(cellAt(cell + int2(0, 1)).r, cellAt(cell - int2(0, 1)).r));
    now = float4(0.0, 0.0, max(now.b * exp(-dt * DRIES) - dt * 0.002, select(reach > -depth + 0.004, 0.9, 0.0)), 0.0);
  }

  for (uint i = 0; i < tick.marks; i++) {
    let mark = tick.list[i];
    let away = (p - mark.place) / mark.radius;
    let shape = exp(-dot(away, away));
    if (depth > 0.0) {
      let was = (p - mark.before) / mark.radius;
      now.r += mark.push * (shape - exp(-dot(was, was)));
      now.g += mark.splash * shape;
      now.a += abs(mark.splash) * shape * 0.5;
    } else {
      now.b = max(now.b, mark.wet * smoothstep(1.35, 0.75, length(away)));
    }
  }
  // Churned water turns white.
  now.a = clamp(now.a * exp(-dt * FOAM_FADES) + dt * 3.0 * smoothstep(0.35, 1.1, abs(now.g)), 0.0, 1.0);
  now.r = clamp(now.r, -HIGHEST, HIGHEST);
  next[id.xy] = now;
}
