// Walks rays through voxels, for graphics cards without ray tracing hardware. Expects rays.slang.
#pragma once

[[vk::binding(6)]] Texture3D<uint> voxels; // of filled blocks, see below
[[vk::binding(8)]] StructuredBuffer<BrickPart> brickParts;
[[vk::binding(10)]] StructuredBuffer<uint> directories; // what each block of a brick holds

// Rays carry only what finds the surface again. `matterAt` works out the rest for the last hit.
struct Hit {
  float distance; // negative on a miss
  uint texel; // colour and opacity of the voxel
  uint source; // brick part, then two bits per axis for the faces crossed last
};

static const Hit MISS = Hit(-1.0, 0u, 0u);
static const uint GROUND = 0xffffffffu; // as a source
static const uint SOLID = 217u; // opacity of 255 above which a voxel counts as a surface
[vk::constant_id(0)] const bool STOP_ABOVE = false; // pays off in small shaders only, the light pass gets slower
static const float SELF_SKIP = 2.0; // voxels ignored around the ray origin. Screen-space rays cover that gap.

// A brick is a box of blocks, and a block is 8 x 8 x 8 voxels. Only blocks that hold something are
// stored. The directory tells where, or how far a ray may go from an empty one. A stored
// voxel is a colour and an opacity, or tells how many voxels a ray may jump if it is empty.

// Where a stored block lies in the texture, which is 32 blocks wide and high.
int3 blockPlace(uint entry) {
  return int3((uint3(entry & ~FILLED) >> uint3(0u, 5u, 10u)) & uint3(31u, 31u, 0xffffu)) * BLOCK;
}

int3 unpackBlocks(uint bits) { return int3((uint3(bits) >> uint3(0u, 5u, 10u)) & uint3(31u)) * BLOCK; }

// How far a ray may jump, from three bits for each way it can head. Either 1, 2, 3, 4, 6, 8, 12 or 16
// voxels from an empty voxel, or 8, 10, 12, 14, 16, 24, 32 or 38 from the near corner of an empty block.
int reachOf(uint bits, uint shift, bool isBlock) {
  let code = ((bits >> shift) & 7u) * 4u;
  return select(isBlock, int((0xFC843210u >> code) & 15u) * 2 + BLOCK, int((0xFB753210u >> code) & 15u) + 1);
}

// Walks one brick between two distances. Empty voxels know how much open space lies ahead.
Hit traceBrick(uint index, BrickPart part, float3 origin, float3 direction, float near, float far, bool anyHit) {
  let c = part.cosine;
  let s = part.sine;
  let offset = origin - part.corner;
  let start = float3(c * offset.x - s * offset.z, offset.y / part.voxelMetres, s * offset.x + c * offset.z);
  let turned = float3(c * direction.x - s * direction.z, direction.y / part.voxelMetres, s * direction.x + c * direction.z);
  // Never exactly along an axis. Mirror rays often are, because plants and camera share headings.
  let ray = select(abs(turned) < float3(1e-4), float3(1e-4), turned);
  let inverse = 1.0 / ray;

  let low = unpackBlocks(part.low);
  let high = unpackBlocks(part.high);
  let t0 = (float3(low) - start) * inverse;
  let t1 = (float3(high) - start) * inverse;
  let enter = min(t0, t1);
  let leave = max(t0, t1);
  var t = max(max(near, SELF_SKIP * part.voxelMetres), max(enter.x, max(enter.y, enter.z)));
  let end = min(far, min(leave.x, min(leave.y, leave.z)));
  if (t >= end) { return MISS; }

  let forward = sign(ray);
  let ahead = ray > float3(0.0);
  let shift = dot(uint3(ahead), uint3(3u, 6u, 12u)); // to the three bits for this way
  let towards = select(ahead, int3(1), int3(-1));
  let cornerNear = select(ahead, int3(0), int3(1)); // corner of a box, seen from where the ray comes from
  let directory = (part.low >> 15u) * DIRECTORY_STEP;
  let size = int2((uint2(part.high) >> uint2(15u, 20u)) & uint2(31u));
  // One random number decides how much opacity the ray survives. Multiplying up the
  // transmittance gives the same odds as rolling a die in every voxel.
  let luck = random();
  var transmittance = 1.0;
  var voxel = clamp(int3(floor(start + ray * t)), low, high - 1);
  var axis = float3(0.0); // the faces crossed last, pointing along the ray
  for (var i = 0; i < 200; i++) {
    let block = voxel >> uint3(3u);
    let entry = directories[directory + uint(block.x + size.x * (block.y + size.y * block.z))];
    var corner = (block + cornerNear) * BLOCK;
    var reach = 0;
    if (entry < FILLED) {
      reach = reachOf(entry, shift, true);
    } else {
      let texel = voxels[blockPlace(entry) + (voxel & int3(BLOCK - 1))].x;
      let opacity = texel >> 24u;
      corner = voxel + cornerNear;
      if (opacity > 0u) {
        reach = 1;
        transmittance *= 1.0 - float(opacity) / 255.0;
        if (transmittance < luck) {
          if (anyHit) { return Hit(t, 0u, 0u); }
          let faces = dot(uint3(axis + 1.0), uint3(1u, 4u, 16u));
          return Hit(t, texel, (index << 6u) | faces);
        }
      } else {
        reach = reachOf(texel, shift, false);
      }
    }
    let edge = float3(corner + towards * reach);
    let exits = (edge - start) * inverse;
    t = max(t, min(exits.x, min(exits.y, exits.z)));
    if (t >= end) { break; }
    axis = select(exits <= float3(t), forward, float3(0.0));
    voxel = clamp(int3(floor(start + ray * t + axis * 1e-3)), low, high - 1);
  }
  return MISS;
}

// Refines a crossing between a point above the ground and one below it.
float groundHit(float3 origin, float3 direction, float above, float below) {
  var range = float2(above, below);
  for (var i = 0; i < 6; i++) {
    let middle = (range.x + range.y) * 0.5;
    let p = origin + direction * middle;
    range = select(p.y > groundHeight(p.xz), float2(middle, range.y), float2(range.x, middle));
  }
  return range.x;
}

Matter matterAt(Hit hit, float3 p) {
  if (hit.source == GROUND) { return groundMatter(p.xz); }
  let texel = uint4(hit.texel, hit.texel >> 8, hit.texel >> 16, hit.texel >> 24) & 255;
  let colour = float3(texel.rgb) / 255.0;
  if (texel.a <= SOLID) { return Matter(colour * colour, float3(0.0)); }
  let part = brickParts[hit.source >> 6u];
  let n = 1.0 - float3((uint3(hit.source) >> uint3(0u, 2u, 4u)) & uint3(3u)); // against the ray
  let turn = float2(part.cosine, part.sine) * part.voxelMetres;
  return Matter(colour * colour, float3(turn.x * n.x + turn.y * n.z, n.y, turn.x * n.z - turn.y * n.x));
}

// Steps through the flat grid. Everything inside a cell is tested before moving on, so the
// first cell with a hit ends the ray. With `anyHit` the first blocker found ends it.
Hit traceRay(float3 origin, float3 along, float limit, bool anyHit) {
  let direction = select(abs(along) < float3(1e-5), float3(1e-5), along);
  let p = origin.xz / CELL;
  let low = int2(world.corner / CELL);
  var cell = int2(floor(p));
  let forward = int2(sign(direction.xz));
  let delta = abs(CELL / direction.xz);
  var next = (float2(cell) + float2(direction.xz > float2(0.0)) - p) * CELL / direction.xz;
  // Distance at which a climbing ray clears the tallest tree.
  let clear = select(direction.y > 0.0, min(limit, (world.top - origin.y) / direction.y), limit);
  // A ray that climbs faster than the steepest slope leaves the ground for good.
  let mayDescend = direction.y < world.steepest * length(direction.xz);
  var t = 0.0;
  while (t < clear && all(cell >= low) && all(cell < low + WINDOW_CELLS)) {
    let leave = min(min(next.x, next.y), clear);
    let data = cells[cellIndex(cell)];
    let lowest = origin.y + direction.y * select(direction.y < 0.0, leave, t);
    if (lowest < data.roof) {
      var hit = MISS;
      var nearest = leave;
      if (lowest < data.ground && mayDescend) {
        // Climbing shadow rays need fewer terrain checks per 4 m cell than grazing/descending rays.
        let steps = select(anyHit && direction.y > 0.2, 2, 4);
        let invSteps = 1.0 / float(steps);
        var before = t;
        for (var i = 1; i <= steps; i++) {
          let after = lerp(t, leave, float(i) * invSteps);
          let q = origin + direction * after;
          if (q.y < groundHeight(q.xz)) {
            nearest = groundHit(origin, direction, before, after);
            hit = Hit(nearest, 0u, GROUND);
            break;
          }
          before = after;
        }
        if (anyHit && hit.distance >= 0.0) { return hit; }
      }
      for (uint i = 0; i < data.count; i++) {
        let index = data.first + i;
        let part = brickParts[index];
        // The tallest come first. Once the ray passes over one, it passes over the rest.
        if (STOP_ABOVE && lowest > part.corner.y + float(unpackBlocks(part.high).y) * part.voxelMetres) { break; }
        let found = traceBrick(index, part, origin, direction, t, nearest, anyHit);
        if (found.distance >= 0.0) {
          if (anyHit) { return found; }
          hit = found;
          nearest = found.distance;
        }
      }
      if (hit.distance >= 0.0) { return hit; }
    }
    t = leave;
    let alongX = next.x < next.y;
    cell += select(alongX, int2(forward.x, 0), int2(0, forward.y));
    next += select(alongX, float2(delta.x, 0.0), float2(0.0, delta.y));
  }
  return MISS;
}
