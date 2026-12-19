// Turns a mesh into a brick of coloured opacity that rays can hit from any direction.
//
// Three quarters of a tree's box are empty air. So only the blocks of 8 x 8 x 8 voxels that hold
// something are kept, and a directory says for every block of the box where it went, or how far a ray
// may jump from there. Empty voxels of kept blocks say the same for themselves.
#pragma once
#include <array>

#include "world/mesh.hpp"

namespace iso {

struct Brick {
  Vec3 min;                      // corner in metres around the origin of the model
  double voxel = 0;              // metres
  std::array<int, 3> size{};     // of the box in blocks
  std::vector<std::array<uint8_t, 3>> filled;  // places of the blocks that hold something
  std::vector<uint32_t> voxels;     // of those blocks, side by side in planks, ready for a 3D texture
  std::vector<uint32_t> directory;  // FILLED plus the number of the block, or how far a ray may go
};

Brick voxelize(const std::vector<Part>& parts);

}  // namespace iso
