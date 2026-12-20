// The graphics card: its queues, its memory, and what lies in it. Buffers and images free themselves,
// but only once the card no longer uses them.
#pragma once
#include <atomic>
#include <cstddef>
#include <functional>
#include <map>
#include <mutex>
#include <span>
#include <string>
#include <vector>

#include "base/error.hpp"
#include "base/maths.hpp"
#include "vulkan/api.hpp"

namespace iso {

void check(VkResult result, const char* what);

class Device;

struct Queue {
  VkQueue handle = nullptr;
  uint32_t family = 0;
  VkSemaphore timeline = nullptr;  // counts the batches that are done
  std::atomic<uint64_t> submitted = 0;
  std::mutex mutex;
};

// A piece of the card's memory.
struct Memory {
  VkDeviceMemory handle = nullptr;
  VkDeviceSize offset = 0, size = 0;
  std::byte* mapped = nullptr;
  uint32_t block = 0;  // where it belongs in the pool of its type, or `alone`
  uint32_t type = 0;
  static constexpr uint32_t alone = ~0u;
};

class Buffer {
 public:
  Buffer() = default;
  Buffer(Buffer&& other) noexcept { swap(other); }
  Buffer& operator=(Buffer&& other) noexcept {
    swap(other);
    return *this;
  }
  ~Buffer();

  explicit operator bool() const { return handle; }
  template <typename T>
  std::span<T> map() const {
    return {reinterpret_cast<T*>(memory.mapped), size_t(size / sizeof(T))};
  }

  VkBuffer handle = nullptr;
  VkDeviceAddress address = 0;
  VkDeviceSize size = 0;
  Memory memory;
  bool at_once = false;  // is freed without waiting. For those who have done so themselves

 private:
  friend class Device;
  void swap(Buffer& other) noexcept;
  Device* device_ = nullptr;
};

struct ImageDesc {
  VkFormat format = VK_FORMAT_R8G8B8A8_UNORM;
  uint32_t width = 1, height = 1, depth = 1;
  uint32_t layers = 1, mips = 1;
  VkImageUsageFlags usage = 0;  // beyond being read and copied
  bool array = false;           // seen as a list of layers even if there is one
};

class Image {
 public:
  Image() = default;
  Image(Image&& other) noexcept { swap(other); }
  Image& operator=(Image&& other) noexcept {
    swap(other);
    return *this;
  }
  ~Image();

  explicit operator bool() const { return handle; }
  // One layer or one level of it, made when it is first asked for.
  VkImageView layer(uint32_t index) const { return part(index, 1, 0, 1, false); }
  VkImageView level(uint32_t mip) const { return part(0, desc.layers, mip, 1, true); }

  VkImage handle = nullptr;
  VkImageView view = nullptr;  // all of it
  ImageDesc desc;
  VkImageAspectFlags aspect = VK_IMAGE_ASPECT_COLOR_BIT;
  bool at_once = false;  // the same as for buffers

 private:
  friend class Device;
  void swap(Image& other) noexcept;
  VkImageView part(uint32_t layer, uint32_t layers, uint32_t mip, uint32_t mips, bool array) const;
  Device* device_ = nullptr;
  Memory memory_;
  mutable std::map<uint64_t, VkImageView> parts_;
};

enum class Place {
  card,    // only the graphics card sees it
  shared,  // in the card's memory, written by the processor
  back     // in main memory, written by the card and read by the processor
};

class Device {
 public:
  struct Options {
    bool validate = false;
    bool software_rays = false;
    void* window = nullptr;
  };
  Device(const Options& options, const Log& log);
  ~Device();
  Device(const Device&) = delete;

  Buffer buffer(VkDeviceSize size, Place place = Place::card, VkBufferUsageFlags extra = 0);
  Image image(const ImageDesc& desc);

  // Sends commands off. Returns the number at which the queue's timeline shows that they are done.
  uint64_t submit(Queue& queue, VkCommandBuffer commands, std::span<const VkSemaphoreSubmitInfo> waits = {},
                  std::span<const VkSemaphoreSubmitInfo> signals = {});
  bool isDone(const Queue& queue, uint64_t batch) const;
  void wait(const Queue& queue, uint64_t batch) const;

  // Calls back once everything that was sent off so far is done. Call `collect` now and then.
  void afterUse(std::function<void()> release);
  void collect();
  void finish();  // waits for everything and frees what waited for it

  VkInstance instance = nullptr;
  VkPhysicalDevice physical = nullptr;
  VkDevice handle = nullptr;
  VkSurfaceKHR surface = nullptr;
  VkPipelineCache cache = nullptr;
  // `draw` does everything a frame needs. The other two prepare new plants beside it.
  Queue draw, prepare, compute;
  std::string name;
  bool has_rays = false;  // in hardware, and outlines of leaves with them
  float timestamp_period = 1;  // nanoseconds
  uint64_t memory_total = 0;
  uint32_t scratch_alignment = 256;
  std::atomic<uint64_t> memory_used = 0;
  Log log;

  struct {
    VkSampler repeat = nullptr, clamp = nullptr, capture = nullptr;
  } samplers;

 private:
  friend class Buffer;
  friend class Image;
  struct Block {
    VkDeviceMemory handle = nullptr;
    std::byte* mapped = nullptr;
    std::map<VkDeviceSize, VkDeviceSize> free;  // offset to length
  };
  struct Waiting {
    uint64_t draw, prepare, compute;
    std::function<void()> release;
  };

  void createInstance(const Options& options);
  void choosePhysical();
  void createLogical(const Options& options);
  void createSamplers();
  VkDeviceMemory take(VkDeviceSize size, uint32_t type, std::byte*& mapped);
  Memory allocate(const VkMemoryRequirements& needs, VkMemoryPropertyFlags wanted, VkMemoryPropertyFlags avoided,
                  bool linear);
  void release(const Memory& memory);

  VkDebugUtilsMessengerEXT messenger_ = nullptr;
  VkPhysicalDeviceMemoryProperties memory_types_{};
  std::mutex memory_mutex_;
  std::map<uint32_t, std::vector<Block>> blocks_;  // by memory type, buffers and images apart
  std::mutex waiting_mutex_;
  std::vector<Waiting> waiting_;
};

}  // namespace iso
