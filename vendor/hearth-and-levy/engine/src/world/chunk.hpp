// Packs one square of the world into the tables that rays walk through. An isometric world is wide
// and low, so a flat 2D grid does the job of a hierarchy of boxes. Knows nothing of the graphics card.
#pragma once
#include <array>
#include <span>
#include <vector>

#include "render/shared.hpp"
#include "world/voxelize.hpp"

namespace iso {

// What has to be known about a species in order to plant it.
struct Planted {
  bool solid = false;             // whether rays meet it at all
  double reach = 0, height = 0;   // metres from its foot
  // These are those of its brick, and empty if rays are traced by hardware.
  Vec3 min;
  double voxel = 0;
  std::array<int, 3> size{};
  std::vector<std::array<uint8_t, 3>> filled;
  uint32_t directory = 0;   // where it starts, in steps
};

struct Chunk {
  int i = 0, j = 0;
  std::vector<Float2> heights;  // of the ground and of the water
  std::vector<uint8_t> soil;
  std::vector<gpu::Instance> instances;
  std::vector<uint32_t> order;  // where every plant went that came in, or `gone`
  std::vector<gpu::Cell> cells;
  std::vector<gpu::BrickPart> parts;
  double lowest = 0, top = 0, steepest = 0;
  bool wet = false;
  static constexpr uint32_t gone = ~0u;
};

// Without bricks, only the roofs of the cells are worked out. Plants count species from one, as everyone outside of the library does. Inside they start at zero.
Chunk packChunk(const iso_chunk& desc, std::span<const Planted* const> species);

}  // namespace iso
