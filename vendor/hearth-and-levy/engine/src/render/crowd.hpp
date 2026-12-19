#pragma once
#include "render/frames.hpp"
#include "render/paths.hpp"
#include <iso/iso.h>

namespace iso {

// A depth-tested, supersampled layer shared by all the figures. Its cost in pixels is
// bounded by the window size even if thousands overlap. Only the poses grow with the crowd.
class Crowd {
 public:
  Crowd(Device& device, Frames& frames, VkFormat shown, VkFormat output);
  void prepare(std::span<const Bound> rays, const Buffer& view, const Image& depth, const Image& light,
               const iso_crowd* crowd, const iso_overlay* overlay, uint32_t width, uint32_t height,
               const iso_perspective* lens = nullptr, const Image* terrain_detail = nullptr);
  void composite(const Buffer& view, const Image& depth);
  void overlay(const iso_overlay& overlay, uint32_t width, uint32_t height);

 private:
  struct Batch {
    Buffer vertices, indices, poses, sprites, coverage, placements, sheet;
    uint64_t sheet_revision = 0;
    uint64_t revision = 0;
    std::array<uint32_t, ISO_MESH_PARTS + 1> first{};
  };
  Device& device_;
  Frames& frames_;
  Program cast_, draw_, feet_, resolve_, ui_;
  Image shadow_, colour_, depth_;
  VkFormat shown_;
  bool traced_ = false;
  std::unique_ptr<Paths> paths_;
  uint32_t count_ = 0;
  std::array<Batch, Frames::count> batches_;
};
}  // namespace iso
