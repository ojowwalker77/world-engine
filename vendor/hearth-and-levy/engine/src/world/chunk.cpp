#include "world/chunk.hpp"

#include <algorithm>
#include <limits>
#include <numeric>

namespace iso {

using namespace gpu;

namespace {

constexpr int cells_per_side = CHUNK_CELLS;
constexpr int texels_per_side = int(CHUNK_TEXELS);

// How a plant's brick sits in the world: its corner, its turn and half the width of a turned block.
struct Turn {
  Vec3 corner;
  double voxel_metres, sine, cosine;  // the last two convert metres to voxels
  double span, sin, cos, reach;

  Turn(const iso_plant& plant, const Planted& brick) {
    const double angle = double(plant.heading) / ISO_HEADINGS * 2 * pi;
    sin = std::sin(angle);
    cos = std::cos(angle);
    voxel_metres = brick.voxel * plant.scale;
    corner = {plant.x + plant.scale * (cos * brick.min.x + sin * brick.min.z), plant.y + plant.scale * brick.min.y,
              plant.z + plant.scale * (cos * brick.min.z - sin * brick.min.x)};
    span = BLOCK * voxel_metres;
    sine = sin / voxel_metres;
    cosine = cos / voxel_metres;
    reach = span / 2 * (std::abs(sin) + std::abs(cos));
  }
};

struct Piece {
  uint32_t plant;
  std::array<uint8_t, 3> low, high;  // in blocks, both inside
  double roof;
};

// Sorted by species, so that plants that look alike are drawn one after another.
void packInstances(Chunk& chunk, std::span<const iso_plant> plants) {
  std::vector<uint32_t> sorted(plants.size());
  std::iota(sorted.begin(), sorted.end(), 0);
  std::ranges::stable_sort(sorted, {}, [&](uint32_t i) { return plants[i].species; });
  chunk.order.assign(plants.size(), Chunk::gone);
  if (sorted.size() > MAX_PLANTS) sorted.resize(MAX_PLANTS);
  chunk.instances.reserve(sorted.size());
  for (const uint32_t i : sorted) {
    const iso_plant& plant = plants[i];
    chunk.order[i] = uint32_t(chunk.instances.size());
    chunk.instances.push_back({{plant.x, plant.y, plant.z}, plant.scale,
                               (plant.species - 1) | (plant.heading % ISO_HEADINGS) << 16, plant.tint, 0, 0});
  }
}

// Rise per metre, in both directions at once.
double steepestSlope(const std::vector<Float2>& heights) {
  float most = 0;
  for (int j = 0, i = 0; j < texels_per_side; j++)
    for (int k = 0; k < texels_per_side; k++, i++) {
      if (k) most = std::max(most, std::abs(heights[i].x - heights[i - 1].x));
      if (j) most = std::max(most, std::abs(heights[i].x - heights[i - texels_per_side].x));
    }
  return double(most) * std::numbers::sqrt2 * texels_per_side / CHUNK;
}

// The highest ground in a cell, and a little more. The ground goes on between the texels and beyond
// those of the chunk, where it is taken to rise as it did before.
double highestGround(const std::vector<Float2>& heights, int cell_x, int cell_z) {
  constexpr int span = texels_per_side / cells_per_side;
  const auto at = [&](int x, int z) {
    const int kx = std::clamp(x, 0, texels_per_side - 1), kz = std::clamp(z, 0, texels_per_side - 1);
    const double here = heights[kz * texels_per_side + kx].x;
    if (kx == x && kz == z) return here;
    const int ix = std::clamp(2 * kx - x, 0, texels_per_side - 1), iz = std::clamp(2 * kz - z, 0, texels_per_side - 1);
    return 2 * here - heights[iz * texels_per_side + ix].x;
  };
  double most = -std::numeric_limits<double>::infinity();
  for (int z = cell_z * span - 1; z <= (cell_z + 1) * span; z++)
    for (int x = cell_x * span - 1; x <= (cell_x + 1) * span; x++) most = std::max(most, at(x, z));
  return most + 0.1;
}

uint32_t packBlocks(const std::array<uint8_t, 3>& place, uint32_t more, uint32_t extra) {
  return (place[0] + more) | (place[1] + more) << 5 | (place[2] + more) << 10 | extra << 15;
}

using Roofs = std::array<double, cells_per_side * cells_per_side>;

// Without a brick, a plant is taken to fill the whole box around it.
void raiseRoofs(Roofs& roofs, const iso_plant& plant, const Planted& species, double x0, double z0) {
  const double reach = species.reach * plant.scale;
  const auto cellOf = [](double metres) { return std::clamp(int(std::floor(metres / CELL)), 0, cells_per_side - 1); };
  const double x = plant.x - x0, z = plant.z - z0;
  if (x + reach < 0 || z + reach < 0 || x - reach > CHUNK || z - reach > CHUNK) return;
  for (int j = cellOf(z - reach); j <= cellOf(z + reach); j++)
    for (int i = cellOf(x - reach); i <= cellOf(x + reach); i++) {
      double& roof = roofs[size_t(j * cells_per_side + i)];
      roof = std::max(roof, plant.y + species.height * plant.scale);
    }
}

// Each cell lists the plants above it, the height below which a ray has to look closer, and
// the tight bounds of every plant within the cell. Rays then skip what they cannot touch.
void buildGrid(Chunk& chunk, std::span<const iso_plant> plants, std::span<const iso_plant> around,
               std::span<const Planted* const> species) {
  const double x0 = chunk.i * double(CHUNK), z0 = chunk.j * double(CHUNK);
  std::array<std::vector<Piece>, cells_per_side * cells_per_side> lists;
  std::vector<std::pair<Turn, const Planted*>> turns;
  Roofs roofs;
  roofs.fill(-std::numeric_limits<double>::infinity());
  for (const auto& group : {plants, around})
    for (const iso_plant& plant : group) {
      const Planted& brick = *species[plant.species - 1];
      if (!brick.solid) continue;
      if (brick.filled.empty()) {
        raiseRoofs(roofs, plant, brick, x0, z0);
        continue;
      }
      const Turn turn(plant, brick);
      const auto number = uint32_t(turns.size());
      std::array<Piece*, lists.size()> pieces{};
      for (const auto& block : brick.filled) {
        const double bx = block[0] + 0.5, bz = block[2] + 0.5;
        const double x = turn.corner.x + turn.span * (turn.cos * bx + turn.sin * bz) - x0;
        const double z = turn.corner.z + turn.span * (turn.cos * bz - turn.sin * bx) - z0;
        const int left = std::max(0, int(std::floor((x - turn.reach) / CELL)));
        const int right = std::min(cells_per_side - 1, int(std::floor((x + turn.reach) / CELL)));
        const int back = std::max(0, int(std::floor((z - turn.reach) / CELL)));
        const int front = std::min(cells_per_side - 1, int(std::floor((z + turn.reach) / CELL)));
        for (int j = back; j <= front; j++)
          for (int i = left; i <= right; i++) {
            const int cell = j * cells_per_side + i;
            if (!pieces[cell]) pieces[cell] = &lists[cell].emplace_back(number, block, block, 0);
            Piece& piece = *pieces[cell];
            for (int axis = 0; axis < 3; axis++) {
              piece.low[axis] = std::min(piece.low[axis], block[axis]);
              piece.high[axis] = std::max(piece.high[axis], block[axis]);
            }
          }
      }
      for (Piece* piece : pieces)
        if (piece) piece->roof = turn.corner.y + (piece->high[1] + 1) * turn.span;
      turns.emplace_back(turn, &brick);
    }

  chunk.top = -std::numeric_limits<double>::infinity();
  for (int i = 0; i < int(lists.size()); i++) {
    auto& list = lists[i];
    // The tallest plants block the most light, so they are tested first.
    std::ranges::stable_sort(list, std::greater{}, &Piece::roof);
    list.resize(std::min(list.size(), MAX_PARTS - chunk.parts.size()));
    const double ground = highestGround(chunk.heights, i % cells_per_side, i / cells_per_side);
    const double roof = std::max({ground, roofs[size_t(i)], list.empty() ? ground : list.front().roof});
    chunk.top = std::max(chunk.top, roof);
    chunk.cells.push_back({uint32_t(chunk.parts.size()), uint32_t(list.size()), float(roof), float(ground)});
    for (const Piece& piece : list) {
      const auto& [turn, brick] = turns[piece.plant];
      chunk.parts.push_back({{float(turn.corner.x), float(turn.corner.y), float(turn.corner.z)},
                             float(turn.cosine), float(turn.sine), float(turn.voxel_metres),
                             packBlocks(piece.low, 0, brick->directory),
                             packBlocks(piece.high, 1, uint32_t(brick->size[0] | brick->size[1] << 5))});
    }
  }
}

}  // namespace

Chunk packChunk(const iso_chunk& desc, std::span<const Planted* const> species) {
  constexpr size_t texels = size_t(CHUNK_TEXELS) * CHUNK_TEXELS;
  Chunk chunk;
  chunk.i = desc.i;
  chunk.j = desc.j;
  const auto* heights = reinterpret_cast<const Float2*>(desc.heights);
  chunk.heights.assign(heights, heights + texels);
  chunk.soil.assign(desc.soil, desc.soil + texels * 8);
  chunk.lowest = std::numeric_limits<double>::infinity();
  for (const auto& [ground, water] : chunk.heights) {
    chunk.lowest = std::min<double>(chunk.lowest, ground);
    chunk.wet |= ground < water;
  }
  chunk.steepest = steepestSlope(chunk.heights);
  const std::span plants(desc.plants, desc.plant_count), around(desc.around, desc.around_count);
  packInstances(chunk, plants);
  buildGrid(chunk, plants, around, species);
  return chunk;
}

}  // namespace iso
