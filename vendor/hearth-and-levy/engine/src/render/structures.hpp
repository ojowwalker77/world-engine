// What ray tracing hardware walks through: one structure for every species, one for the ground of every
// chunk, and one above them that says where in the world they stand.
#pragma once
#include "render/bench.hpp"
#include "render/frames.hpp"
#include "world/outline.hpp"

namespace iso {

// A structure and the memory it lies in.
class Structure {
 public:
  Structure() = default;
  Structure(Device& device, VkAccelerationStructureTypeKHR type, VkDeviceSize bytes);
  Structure(Structure&& other) noexcept { swap(other); }
  Structure& operator=(Structure&& other) noexcept {
    swap(other);
    return *this;
  }
  ~Structure();

  explicit operator bool() const { return handle; }
  VkAccelerationStructureKHR handle = nullptr;
  VkDeviceAddress address = 0;
  Buffer memory;

 private:
  void swap(Structure& other) noexcept;
  Device* device_ = nullptr;
};

// Geometry for repeated articulated parts. Triangles are shared, instance poses change each frame.
Structure buildPart(Device& device, Commands& commands, const Buffer& positions, uint32_t points,
                    const Buffer& index, uint32_t start, uint32_t count);
void rebuildPart(Device& device, Commands& commands, Structure& part, Buffer& scratch,
                 const Buffer& vertices, uint32_t points, uint32_t stride, const Buffer& indices, uint32_t count);
void rebuildTop(Device& device, Commands& commands, Structure& top, Buffer& scratch,
                const Buffer& list, uint32_t count);

// The outlines of the leaves of one species.
class Micromap {
 public:
  Micromap() = default;
  Micromap(Device& device, VkDeviceSize bytes);
  Micromap(Micromap&& other) noexcept { swap(other); }
  Micromap& operator=(Micromap&& other) noexcept {
    swap(other);
    return *this;
  }
  ~Micromap();

  VkMicromapEXT handle = nullptr;
  Buffer memory;

 private:
  void swap(Micromap& other) noexcept;
  Device* device_ = nullptr;
};

// All that rays need of a species.
struct RayBody {
  Structure structure;
  Micromap micromap;  // has to live as long as the structure
  Buffer triangles;   // RayTriangle
  uint64_t bytes() const { return structure.memory.size + micromap.memory.size + triangles.size; }
};

// Builds one on a queue beside the frames.
RayBody buildBody(Device& device, Bench& bench, Uploads& uploads, const Outline& outline);

struct Standing {
  const RayBody* body;
  VkTransformMatrixKHR place;
};

// The ground of all chunks and everything that stands on it.
class RayScene {
 public:
  RayScene(Device& device, Frames& frames);

  // `corners` are the points of a chunk's ground in the world, row by row.
  void setGround(uint32_t slot, std::span<const Float3> corners);
  void removeGround(uint32_t slot) { ground_[slot] = {}; }
  // Builds the structure above everything anew.
  void place(std::span<const Standing> standing);

  VkAccelerationStructureKHR top() const { return top_.handle; }
  const Buffer& things() const { return things_; }  // RayThing, in the order in which they were placed
  uint64_t bytes() const;

  static constexpr uint32_t side = gpu::CHUNK_TEXELS + 1;  // corners along one side of a chunk

 private:
  Device& device_;
  Frames& frames_;
  std::array<Structure, gpu::WINDOW_CHUNKS * gpu::WINDOW_CHUNKS> ground_;
  Buffer ground_index_;
  Structure top_;
  Buffer things_;
};

}  // namespace iso
