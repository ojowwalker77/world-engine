#include "render/bricks.hpp"

#include "render/shared.hpp"

namespace iso {

using namespace gpu;

// The texture is one plank wide and as many planks high.
constexpr uint32_t side = PLANK * BLOCK;  // voxels
constexpr uint32_t plank_words = side * BLOCK * BLOCK;

static ImageDesc textureOf(uint32_t layers) {
  return {.format = VK_FORMAT_R32_UINT, .width = side, .height = side, .depth = layers * BLOCK};
}

BrickStore::BrickStore(Device& device, Frames& frames)
    : voxels(device.image(textureOf(8))), directories(device.buffer(2 << 20)), device_(device), frames_(frames) {
  frames.commands().ready({&voxels});
}

uint64_t BrickStore::bytes() const {
  return (uint64_t(planks_) * plank_words + words_) * 4;
}

uint32_t BrickStore::add(const Brick& brick) {
  const uint32_t first = planks_, start = words_;
  std::vector<uint32_t> entries = brick.directory;
  for (uint32_t& entry : entries)
    if (entry >= FILLED) entry += first * PLANK;
  entries.resize(alignUp<size_t>(entries.size(), DIRECTORY_STEP));
  makeRoom(first + uint32_t(brick.voxels.size() / plank_words), start + uint32_t(entries.size()));
  Commands& commands = frames_.commands();
  Uploads& uploads = frames_.uploads();
  for (uint32_t plank = first; plank < planks_; plank++) {
    Region region;
    region.y = plank % PLANK * BLOCK;
    region.z = plank / PLANK * BLOCK;
    region.width = side;
    region.height = region.depth = BLOCK;
    uploads.write(commands, voxels, region, &brick.voxels[size_t(plank - first) * plank_words], plank_words * 4);
  }
  uploads.write(commands, directories, VkDeviceSize(start) * 4, std::span<const uint32_t>(entries));
  commands.sync();
  return start / DIRECTORY_STEP;
}

void BrickStore::makeRoom(uint32_t planks, uint32_t words) {
  Commands& commands = frames_.commands();
  const uint32_t layers = (planks + PLANK - 1) / PLANK, before = voxels.desc.depth / BLOCK;
  if (layers > before) {
    Image larger = device_.image(textureOf(std::max(layers, before * 2)));
    commands.ready({&larger});
    VkImageCopy whole{};
    whole.srcSubresource = whole.dstSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1};
    whole.extent = {side, side, voxels.desc.depth};
    vkCmdCopyImage(commands.handle, voxels.handle, VK_IMAGE_LAYOUT_GENERAL, larger.handle, VK_IMAGE_LAYOUT_GENERAL, 1,
                   &whole);
    commands.sync();
    std::swap(voxels, larger);
  }
  if (VkDeviceSize(words) * 4 > directories.size) {
    Buffer larger = device_.buffer(std::max(directories.size * 2, VkDeviceSize(words) * 4));
    commands.copy(directories, 0, larger, 0, VkDeviceSize(words_) * 4);
    commands.sync();
    std::swap(directories, larger);
  }
  planks_ = planks;
  words_ = words;
}

}  // namespace iso
