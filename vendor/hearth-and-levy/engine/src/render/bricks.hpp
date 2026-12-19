// Keeps the voxel bricks of all species: a 3D texture with the filled blocks of all of them, and a
// buffer with their directories, see voxelize.hpp. Species are only ever added. All those of a large
// map fit into a hundred megabytes or so.
#pragma once
#include "render/frames.hpp"
#include "world/voxelize.hpp"

namespace iso {

class BrickStore {
 public:
  BrickStore(Device& device, Frames& frames);

  // Returns where the directory starts, in steps. Afterwards `voxels` and `directories` may be others.
  uint32_t add(const Brick& brick);
  uint64_t bytes() const;

  Image voxels;
  Buffer directories;

 private:
  void makeRoom(uint32_t planks, uint32_t words);

  Device& device_;
  Frames& frames_;
  uint32_t planks_ = 0, words_ = 0;
};

}  // namespace iso
