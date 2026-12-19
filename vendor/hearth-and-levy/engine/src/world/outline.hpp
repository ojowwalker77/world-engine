// What rays need to know of a model: its real triangles, what each of them reflects, and the outlines of
// the leaves that are drawn on them. Knows nothing of the graphics card.
#pragma once
#include "render/shared.hpp"
#include "world/mesh.hpp"

namespace iso {

struct Outline {
  std::vector<Float3> positions;
  std::vector<uint32_t> index;
  std::vector<gpu::RayTriangle> triangles;

  // A leaf is cut out of a triangle by one bit for each of its smaller triangles. Leaves that look alike
  // share their bits. Empty if nothing is cut out.
  struct Cut {
    uint32_t offset;  // of the first byte
    uint16_t level;   // there are four to the power of this many bits
  };
  std::vector<Cut> cuts;
  std::vector<uint8_t> bits;
  std::vector<int32_t> cut_of;  // for every triangle, or one of the following
  static constexpr int32_t open = -1, solid = -2;
};

Outline outlineOf(const std::vector<Part>& parts);

}  // namespace iso
