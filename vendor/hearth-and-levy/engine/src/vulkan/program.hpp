// Shaders made ready to run. Which buffers and images a shader wants is read from its code, so nobody
// has to write that down a second time.
#pragma once
#include <cstdint>
#include <initializer_list>
#include <span>
#include <vector>

#include "vulkan/device.hpp"

namespace iso {

using Code = std::span<const uint32_t>;

struct Constant {
  uint32_t id;     // [vk::constant_id(id)] in the shader
  uint32_t value;  // the bits of a number or a truth value
};

// The second group of bindings in a shader starts here: binding 3 of group 1 is 35.
inline constexpr uint32_t group_size = 32;
inline constexpr uint32_t push_bytes = 128;

// How a vertex is laid out, and how triangles are drawn.
struct Drawing {
  std::vector<VkVertexInputBindingDescription> buffers;
  std::vector<VkVertexInputAttributeDescription> attributes;
  VkPrimitiveTopology topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST;
  std::vector<VkFormat> colours;
  bool depth = false;  // tests and writes a depth buffer, nearer is less
  bool blend = false;  // mixes by alpha
};

class Program {
 public:
  Program() = default;
  // A compute shader. `extra` is the layout of a further set that the caller binds by hand.
  Program(Device& device, Code code, std::initializer_list<Constant> constants = {},
          VkDescriptorSetLayout extra = nullptr);
  Program(Device& device, Code vertex, Code fragment, const Drawing& drawing,
          std::initializer_list<Constant> constants = {}, VkDescriptorSetLayout extra = nullptr);
  Program(Program&& other) noexcept { swap(other); }
  Program& operator=(Program&& other) noexcept {
    swap(other);
    return *this;
  }
  ~Program();

  struct Slot {
    uint32_t binding;
    VkDescriptorType type;
  };

  VkPipeline pipeline = nullptr;
  VkPipelineLayout layout = nullptr;
  VkPipelineBindPoint point = VK_PIPELINE_BIND_POINT_COMPUTE;
  VkShaderStageFlags stages = VK_SHADER_STAGE_COMPUTE_BIT;
  std::vector<Slot> slots;  // what the shaders use of the first set

 private:
  void swap(Program& other) noexcept;
  void makeLayout(Device& device, std::initializer_list<Code> codes, VkDescriptorSetLayout extra);
  Device* device_ = nullptr;
  VkDescriptorSetLayout set_ = nullptr;
};

}  // namespace iso
