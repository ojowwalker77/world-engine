#include "world/mesh.hpp"

#include <limits>

#include "render/camera.hpp"

namespace iso {

CardBounds cardBounds(const std::vector<Part>& parts) {
  constexpr double far = std::numeric_limits<double>::infinity();
  CardBounds bounds{far, far, -far, -far, 0};
  for (int heading = 0; heading < ISO_HEADINGS; heading++) {
    const Basis basis = viewBasis(heading);
    for (const Part& part : parts)
      for (const Float3& p : part.positions) {
        const Vec3 point{p.x, p.y, p.z};
        const double x = dot(point, basis.right), y = dot(point, basis.up);
        bounds.left = std::min(bounds.left, x);
        bounds.bottom = std::min(bounds.bottom, y);
        bounds.right = std::max(bounds.right, x);
        bounds.top = std::max(bounds.top, y);
        bounds.depth_radius = std::max(bounds.depth_radius, std::abs(dot(point, basis.to_eye)));
      }
  }
  bounds.depth_radius *= 1.01;
  return bounds;
}

static Picture halve(const Picture& source) {
  Picture target;
  target.width = std::max(1u, source.width / 2);
  target.height = std::max(1u, source.height / 2);
  target.texels.resize(size_t(target.width) * target.height * 4);
  const size_t stride = size_t(source.width) * 4;
  const size_t below = source.height > 1 ? stride : 0, beside = source.width > 1 ? 4 : 0;
  uint8_t* to = target.texels.data();
  for (uint32_t y = 0; y < target.height; y++) {
    const uint8_t* from = source.texels.data() + y * 2 * stride;
    for (uint32_t x = 0; x < target.width; x++, from += 8)
      for (int c = 0; c < 4; c++)
        *to++ = uint8_t((from[c] + from[c + beside] + from[c + below] + from[c + below + beside] + 2) >> 2);
  }
  return target;
}

void completeMips(Picture& picture) {
  for (;;) {
    const Picture& last = picture.smaller.empty() ? picture : picture.smaller.back();
    if (last.width == 1 && last.height == 1) return;
    picture.smaller.push_back(halve(last));
  }
}

}  // namespace iso
