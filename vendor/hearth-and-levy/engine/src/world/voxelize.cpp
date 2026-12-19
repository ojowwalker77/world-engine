#include "world/voxelize.hpp"

#include <cstring>
#include <limits>

#include "render/shared.hpp"

namespace iso {

using gpu::BLOCK, gpu::PLANK, gpu::FILLED;

namespace {

constexpr double longest_side = 160;  // voxels
constexpr double smallest_voxel = 0.03;  // metres
constexpr double alpha_cutoff = 0.43;
constexpr int block_voxels = BLOCK * BLOCK * BLOCK;

// How far a ray may jump from an empty voxel, and from the near corner of an empty block. Both in
// voxels. Three bits pick one. Keep in step with rays.slang
constexpr std::array<int, 8> jumps = {1, 2, 3, 4, 6, 8, 12, 16};
constexpr std::array<int, 8> strides = {8, 10, 12, 14, 16, 24, 32, 38};
constexpr int longest = strides.back();

using Dims = std::array<int, 3>;

struct Grid {
  Vec3 min;
  double voxel;
  Dims dims;  // in voxels
  std::vector<float> colour, weight, blocked;

  size_t cellAt(double x, double y, double z) const {
    const auto i = size_t((x - min.x) / voxel), j = size_t((y - min.y) / voxel), k = size_t((z - min.z) / voxel);
    return i + dims[0] * (j + dims[1] * k);
  }
};

double triangleArea(const Float3& a, const Float3& b, const Float3& c) {
  const double ux = double(b.x) - a.x, uy = double(b.y) - a.y, uz = double(b.z) - a.z;
  const double vx = double(c.x) - a.x, vy = double(c.y) - a.y, vz = double(c.z) - a.z;
  const double x = uy * vz - uz * vy, y = uz * vx - ux * vz, z = ux * vy - uy * vx;
  return std::sqrt(x * x + y * y + z * z) / 2;
}

// Adds evenly spread points of every triangle that survive the alpha test.
void sampleSurface(const Part& part, Grid& grid) {
  static const auto to_linear = [] {
    std::array<float, 256> table;
    for (int i = 0; i < 256; i++) table[i] = float(std::pow(i / 255.0, 2.2));
    return table;
  }();
  const double voxel = grid.voxel;
  const double area_per_sample = voxel * voxel / 8;
  // Mean projected area per unit of surface: one half for a flat blade, one quarter for a solid.
  // A solid surface crossing the voxel stops light completely. Thin twigs stay translucent.
  const double projection = (part.leaf ? 0.5 : 0.25 * 8) / (voxel * voxel);
  const auto [texels, width, height] = std::tuple(part.albedo.texels.data(), part.albedo.width, part.albedo.height);
  const auto texelOf = [](double value, uint32_t size) {
    return uint32_t((value - std::floor(value)) * size) % size;
  };
  for (size_t t = 0; t + 2 < part.index.size(); t += 3) {
    const uint32_t a = part.index[t], b = part.index[t + 1], c = part.index[t + 2];
    const double area = triangleArea(part.positions[a], part.positions[b], part.positions[c]);
    const auto samples = size_t(std::ceil(area / area_per_sample));
    const double share = area / double(samples);
    for (size_t s = 0; s < samples; s++) {
      // The R2 sequence covers the triangle without clumping, also across neighbouring triangles.
      double v = double(s + t) * 0.7548776662, w = double(s + t) * 0.569840291;
      v -= std::floor(v);
      w -= std::floor(w);
      if (v + w > 1) {
        v = 1 - v;
        w = 1 - w;
      }
      const double u = 1 - v - w;
      const auto between = [&](const auto& list, auto axis) {
        return double(list[a].*axis) * u + double(list[b].*axis) * v + double(list[c].*axis) * w;
      };
      const uint32_t row = texelOf(between(part.uvs, &Float2::y), height);
      const uint32_t column = texelOf(between(part.uvs, &Float2::x), width);
      const uint8_t* texel = texels + (size_t(row) * width + column) * 4;
      if (texel[3] < 255 * alpha_cutoff) continue;
      const size_t cell = grid.cellAt(between(part.positions, &Float3::x), between(part.positions, &Float3::y),
                                      between(part.positions, &Float3::z));
      grid.colour[cell * 3] += float(to_linear[texel[0]] * between(part.colours, &Float3::x) * share);
      grid.colour[cell * 3 + 1] += float(to_linear[texel[1]] * between(part.colours, &Float3::y) * share);
      grid.colour[cell * 3 + 2] += float(to_linear[texel[2]] * between(part.colours, &Float3::z) * share);
      grid.weight[cell] += float(share);
      grid.blocked[cell] += float(share * projection);
    }
  }
}

// The code of the longest way that still fits into an empty cube of every size.
constexpr auto codesFor(const std::array<int, 8>& lengths) {
  std::array<uint32_t, longest + 1> codes{};
  for (int size = 0; size <= longest; size++)
    for (uint32_t i = 0; i < 8; i++)
      if (lengths[i] <= size) codes[size] = i;
  return codes;
}

// Says how far a ray may go without meeting anything: from every empty voxel, and from the near
// corner of every block. Three bits for each of the eight ways it can head. Both stay inside a cube
// known to be empty.
void addEmptyReach(std::vector<uint32_t>& words, std::vector<uint32_t>& directory, const Dims& dims) {
  static constexpr auto jump_codes = codesFor(jumps), stride_codes = codesFor(strides);
  const auto [w, h, d] = dims;
  // A border of open space around the box saves bounds checks.
  const ptrdiff_t row = w + 2, slab = row * (h + 2);
  std::vector<uint8_t> cube(slab * (d + 2));
  // Filled voxels have an opacity. The jumps are collected apart, so that the two never mix.
  std::vector<uint32_t> found(words.size());

  for (int octant = 0; octant < 8; octant++) {
    const int sx = octant & 1 ? 1 : -1, sy = octant & 2 ? 1 : -1, sz = octant & 4 ? 1 : -1;
    const ptrdiff_t dx = sx, dy = sy * row, dz = sz * slab;
    const int near_x = sx > 0 ? 0 : BLOCK - 1, near_y = sy > 0 ? 0 : BLOCK - 1, near_z = sz > 0 ? 0 : BLOCK - 1;
    std::memset(cube.data(), longest, cube.size());
    // The largest empty cube growing from a voxel is one more than the smallest of its neighbours'.
    for (int k = 0; k < d; k++)
      for (int j = 0; j < h; j++) {
        const int y = sy > 0 ? h - 1 - j : j, z = sz > 0 ? d - 1 - k : k;
        const bool along_corners = y % BLOCK == near_y && z % BLOCK == near_z;
        int x = sx > 0 ? w - 1 : 0;
        for (int i = 0; i < w; i++, x -= sx) {
          const size_t cell = x + size_t(w) * (y + size_t(h) * z);
          uint8_t* at = &cube[x + 1 + row * (y + 1) + slab * (z + 1)];
          if (words[cell]) {
            *at = 0;
            continue;
          }
          int size = std::min({at[dx], at[dy], at[dz], at[dx + dy], at[dx + dz], at[dy + dz], at[dx + dy + dz]});
          if (size < longest) size++;
          *at = uint8_t(size);
          found[cell] |= jump_codes[size] << (octant * 3);
          if (along_corners && x % BLOCK == near_x)
            directory[x / BLOCK + w / BLOCK * (y / BLOCK + h / BLOCK * (z / BLOCK))] |=
                stride_codes[size] << (octant * 3);
        }
      }
  }
  for (size_t i = 0; i < words.size(); i++)
    if (!words[i]) words[i] = found[i];
}

bool holdsSomething(const std::vector<uint32_t>& words, const Dims& dims, int bx, int by, int bz) {
  for (int z = bz * BLOCK; z < (bz + 1) * BLOCK; z++)
    for (int y = by * BLOCK; y < (by + 1) * BLOCK; y++) {
      const uint32_t* row = &words[bx * BLOCK + size_t(dims[0]) * (y + size_t(dims[1]) * z)];
      for (int x = 0; x < BLOCK; x++)
        if (row[x] >> 24) return true;  // opacity
    }
  return false;
}

void packBlocks(Brick& brick, const std::vector<uint32_t>& words, const Dims& dims) {
  const auto [w, h, d] = brick.size;
  // Along a winding curve, whose coordinates take their bits in turn from one counter, so that blocks
  // close to each other are stored close to each other.
  for (uint32_t n = 0; n < 32 * 32 * 32; n++) {
    int x = 0, y = 0, z = 0;
    for (int bit = 0; bit < 5; bit++) {
      x |= (n >> (bit * 3) & 1) << bit;
      y |= (n >> (bit * 3 + 1) & 1) << bit;
      z |= (n >> (bit * 3 + 2) & 1) << bit;
    }
    if (x >= w || y >= h || z >= d || !holdsSomething(words, dims, x, y, z)) continue;
    brick.directory[x + w * (y + h * z)] = FILLED + uint32_t(brick.filled.size());
    brick.filled.push_back({uint8_t(x), uint8_t(y), uint8_t(z)});
  }
  const size_t blocks = brick.filled.size();
  brick.voxels.resize(alignUp<size_t>(blocks, PLANK) * block_voxels);
  for (size_t b = 0; b < blocks; b++) {
    const auto [x, y, z] = brick.filled[b];
    uint32_t* start = &brick.voxels[b / PLANK * PLANK * block_voxels + b % PLANK * BLOCK];
    for (int line = 0; line < BLOCK * BLOCK; line++) {
      const size_t from = x * BLOCK + size_t(dims[0]) * (y * BLOCK + line % BLOCK + size_t(dims[1]) * (z * BLOCK + line / BLOCK));
      std::memcpy(start + line * PLANK * BLOCK, &words[from], BLOCK * sizeof(uint32_t));
    }
  }
}

}  // namespace

Brick voxelize(const std::vector<Part>& parts) {
  constexpr double far = std::numeric_limits<double>::infinity();
  Vec3 min{far, far, far}, max{-far, -far, -far};
  for (const Part& part : parts)
    for (const Float3& p : part.positions) {
      min = {std::min<double>(min.x, p.x), std::min<double>(min.y, p.y), std::min<double>(min.z, p.z)};
      max = {std::max<double>(max.x, p.x), std::max<double>(max.y, p.y), std::max<double>(max.z, p.z)};
    }
  const Vec3 extent = max - min;
  Grid grid{min, std::max(std::max({extent.x, extent.y, extent.z}) / longest_side, smallest_voxel), {}, {}, {}, {}};
  for (int axis = 0; axis < 3; axis++)
    grid.dims[axis] = alignUp(int(std::floor(extent[axis] / grid.voxel)) + 1, BLOCK);
  const size_t count = size_t(grid.dims[0]) * grid.dims[1] * grid.dims[2];
  grid.colour.resize(count * 3);
  grid.weight.resize(count);
  grid.blocked.resize(count);
  for (const Part& part : parts) sampleSurface(part, grid);

  std::vector<uint32_t> words(count);
  for (size_t i = 0; i < count; i++) {
    if (grid.weight[i] == 0) continue;
    for (int c = 0; c < 3; c++) {
      const double mean = double(grid.colour[i * 3 + c]) / grid.weight[i];
      words[i] |= uint32_t(255 * std::sqrt(std::min(1.0, mean))) << (c * 8);
    }
    words[i] |= uint32_t(std::max(1.0, 255 * (1 - std::exp(-double(grid.blocked[i]))))) << 24;
  }

  Brick brick;
  brick.min = min;
  brick.voxel = grid.voxel;
  for (int axis = 0; axis < 3; axis++) brick.size[axis] = grid.dims[axis] / BLOCK;
  brick.directory.resize(count / block_voxels);
  addEmptyReach(words, brick.directory, grid.dims);
  packBlocks(brick, words, grid.dims);
  return brick;
}

}  // namespace iso
