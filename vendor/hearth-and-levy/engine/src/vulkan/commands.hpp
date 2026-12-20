// Writes down what the graphics card shall do next. All images stay in the general layout for life,
// which current cards read as fast as any other, so there is nothing to keep track of.
#pragma once
#include <initializer_list>
#include <span>
#include <vector>

#include "vulkan/program.hpp"

namespace iso {

// Anything a shader can be given. What a shader does not use is left out by itself.
struct Bound {
  enum class Kind { none, buffer, image, sampler, rays } kind = Kind::none;
  VkDescriptorBufferInfo buffer{};
  VkDescriptorImageInfo image{};
  VkAccelerationStructureKHR rays = nullptr;

  Bound() = default;
  Bound(std::nullptr_t) {}
  Bound(const Buffer& buffer) : kind(Kind::buffer), buffer{buffer.handle, 0, VK_WHOLE_SIZE} {}
  Bound(const Image& image) : Bound(image.view) {}
  Bound(VkImageView view) : kind(Kind::image), image{nullptr, view, VK_IMAGE_LAYOUT_GENERAL} {}
  Bound(VkSampler sampler) : kind(Kind::sampler), image{sampler, nullptr, VK_IMAGE_LAYOUT_UNDEFINED} {}
  Bound(VkAccelerationStructureKHR rays) : kind(Kind::rays), rays(rays) {}
};

using Bounds = std::vector<Bound>;

struct Target {
  VkImageView view;
  bool clear = true;  // or goes on from what is there
};

class Commands {
 public:
  explicit Commands(VkCommandBuffer handle = nullptr) : handle(handle) {}

  // Binds a program with what it works on: the first list is group 0 of the shader, the second group 1.
  void use(const Program& program, std::span<const Bound> first, std::span<const Bound> second = {});
  void use(const Program& program, std::initializer_list<Bound> first, std::initializer_list<Bound> second = {}) {
    use(program, std::span(first.begin(), first.size()), std::span(second.begin(), second.size()));
  }
  template <typename T>
  void push(const T& constants) {
    static_assert(sizeof(T) <= push_bytes);
    vkCmdPushConstants(handle, program_->layout, program_->stages, 0, sizeof(T), &constants);
  }
  void bindSet(VkDescriptorSet set);  // the second set

  void dispatch(uint32_t x, uint32_t y = 1, uint32_t z = 1) { vkCmdDispatch(handle, x, y, z); }
  void dispatch(const Buffer& counts, VkDeviceSize offset = 0) { vkCmdDispatchIndirect(handle, counts.handle, offset); }

  // Everything before is finished and visible to everything after.
  void sync();
  // Makes new images usable. Their content is undefined.
  void ready(std::initializer_list<const Image*> images);
  void ready(std::span<const Image* const> images);

  void beginDrawing(std::initializer_list<Target> colours, VkImageView depth, uint32_t width, uint32_t height,
                    bool clear_depth = true);
  void endDrawing() { vkCmdEndRendering(handle); }

  void copy(const Buffer& from, VkDeviceSize start, const Buffer& to, VkDeviceSize offset, VkDeviceSize bytes);
  void fill(const Buffer& buffer, uint32_t value = 0, VkDeviceSize offset = 0, VkDeviceSize bytes = VK_WHOLE_SIZE) {
    vkCmdFillBuffer(handle, buffer.handle, offset, bytes, value);
  }

  VkCommandBuffer handle;

 private:
  const Program* program_ = nullptr;
};

// Where a piece of an image lies.
struct Region {
  uint32_t x = 0, y = 0, z = 0;
  uint32_t width = 1, height = 1, depth = 1;
  uint32_t layer = 0, mip = 0;
};

// Memory that the processor fills and from which the card copies. It lives as long as one batch.
class Uploads {
 public:
  Uploads(Device& device, VkDeviceSize size) : device_(device), size_(size) {}

  // Copies data into a buffer or an image as part of the commands.
  void write(Commands& commands, const Buffer& to, VkDeviceSize offset, const void* data, VkDeviceSize bytes);
  template <typename T>
  void write(Commands& commands, const Buffer& to, VkDeviceSize offset, std::span<const T> data) {
    write(commands, to, offset, data.data(), data.size_bytes());
  }
  void write(Commands& commands, const Image& to, const Region& region, const void* data, VkDeviceSize bytes);

  // Starts over. Only call it when the card is done with the last batch.
  void reset();

 private:
  struct Piece {
    const Buffer* buffer;
    VkDeviceSize offset;
  };
  Piece take(const void* data, VkDeviceSize bytes);

  Device& device_;
  VkDeviceSize size_, used_ = 0;
  std::vector<Buffer> buffers_;  // the first is kept, further ones are only for a crowded batch
};

}  // namespace iso
