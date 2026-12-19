// Models as they come in: triangles with pictures on them.
#pragma once
#include <cstdint>
#include <vector>

#include "base/maths.hpp"

namespace iso {

struct Picture {
  std::vector<uint8_t> texels;  // red, green, blue, alpha
  uint32_t width = 0, height = 0;
  std::vector<Picture> smaller;  // copies, each half as wide as the one before
};

struct Part {
  std::vector<Float3> positions, normals, colours;
  std::vector<Float2> uvs;
  std::vector<uint32_t> index;
  Picture albedo, normal, orm;
  bool leaf = false;
};

// The smallest card, in metres around the origin of a model, that fits it from every heading.
struct CardBounds {
  double left, bottom, right, top;
  double depth_radius;
};

CardBounds cardBounds(const std::vector<Part>& parts);

// Adds the smaller copies that are missing, made by averaging, down to a single texel.
void completeMips(Picture& picture);

}  // namespace iso
