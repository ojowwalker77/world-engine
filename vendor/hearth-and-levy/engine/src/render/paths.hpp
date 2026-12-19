#pragma once
#include "render/structures.hpp"
#include <iso/iso.h>

namespace iso {
// One static bottom-level acceleration structure per rigid part, a fresh top level
// for all their placements. Traces camera, visibility and indirect rays per sample.
class Paths {
 public:
  Paths(Device& device, Frames& frames, VkFormat format);
  void draw(std::span<const Bound> rays, const Image& terrain, const iso_crowd& crowd, const Buffer& vertices,
            uint32_t width, uint32_t height, const iso_perspective* lens);
  void composite();

 private:
  void geometry(const iso_crowd& crowd);
  Device& device_;
  Frames& frames_;
  Program trace_, perspective_, show_;
  std::vector<iso_crowd_vertex> old_vertices_;
  std::vector<uint32_t> old_indices_;
  std::array<Structure, ISO_MESH_PARTS> parts_;
  std::array<uint32_t, ISO_MESH_PARTS> start_{};
  uint64_t revision_ = 0;
  Buffer indices_, scratch_;
  Structure top_;
  struct Batch {
    Buffer list, colours;
    Buffer posed_vertices, posed_indices;
    Structure posed;
  };
  std::array<Batch, Frames::count> batches_;
  Image result_, guide_, bounce_, response_;
  Bound view_;
  uint32_t samples_ = 0;
  bool pinhole_ = false;
};
}  // namespace iso
