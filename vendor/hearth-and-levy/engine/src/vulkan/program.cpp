#include "vulkan/program.hpp"

#include <algorithm>
#include <unordered_map>

namespace iso {

namespace {

// Reads the bindings out of SPIR-V: a list of words, in which every instruction starts with its length
// and its number.
std::vector<Program::Slot> slotsOf(Code code) {
  struct Type {
    uint32_t operation = 0, inner = 0, storage = 0, sampled = 0, dimension = 0;
  };
  std::unordered_map<uint32_t, Type> types;
  std::unordered_map<uint32_t, uint32_t> binding, set;
  std::vector<Program::Slot> slots;
  struct Variable {
    uint32_t id, pointer;
  };
  std::vector<Variable> variables;
  for (size_t at = 5; at < code.size(); at += code[at] >> 16) {
    const uint32_t operation = code[at] & 0xffff;
    const auto word = [&](size_t i) { return code[at + i]; };
    switch (operation) {
      case 71:  // OpDecorate
        if (word(2) == 33) binding[word(1)] = word(3);
        if (word(2) == 34) set[word(1)] = word(3);
        break;
      case 25: types[word(1)] = {operation, 0, 0, word(7), word(3)}; break;  // OpTypeImage
      case 26: case 30: case 5341: types[word(1)] = {operation}; break;      // sampler, struct, rays
      case 27: case 28: case 29: types[word(1)] = {operation, word(2)}; break;  // with an image, lists
      case 32: types[word(1)] = {operation, word(3), word(2)}; break;        // OpTypePointer
      case 59: variables.push_back({word(2), word(1)}); break;               // OpVariable
      default: break;
    }
  }
  for (const auto& [id, pointer] : variables) {
    if (!binding.contains(id) || set[id] != 0) continue;
    const Type& outer = types[pointer];
    Type inner = types[outer.inner];
    while (inner.operation == 28 || inner.operation == 29) inner = types[inner.inner];
    VkDescriptorType type{};
    switch (inner.operation) {
      case 25:
        type = inner.sampled == 2 ? VK_DESCRIPTOR_TYPE_STORAGE_IMAGE : VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE;
        if (inner.dimension == 5)
          type = inner.sampled == 2 ? VK_DESCRIPTOR_TYPE_STORAGE_TEXEL_BUFFER : VK_DESCRIPTOR_TYPE_UNIFORM_TEXEL_BUFFER;
        break;
      case 26: type = VK_DESCRIPTOR_TYPE_SAMPLER; break;
      case 27: type = VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER; break;
      case 5341: type = VK_DESCRIPTOR_TYPE_ACCELERATION_STRUCTURE_KHR; break;
      default: type = outer.storage == 2 ? VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER : VK_DESCRIPTOR_TYPE_STORAGE_BUFFER;
    }
    slots.push_back({binding[id], type});
  }
  return slots;
}

class Module {
 public:
  Module(Device& device, Code code) : device_(device) {
    VkShaderModuleCreateInfo info{VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO};
    info.codeSize = code.size_bytes();
    info.pCode = code.data();
    check(vkCreateShaderModule(device.handle, &info, nullptr, &handle_), "Reading a shader");
    // The name of the entry point stands in its own instruction, OpEntryPoint.
    for (size_t at = 5; at < code.size(); at += code[at] >> 16)
      if ((code[at] & 0xffff) == 15) {
        entry_ = reinterpret_cast<const char*>(&code[at + 3]);
        break;
      }
  }
  ~Module() { vkDestroyShaderModule(device_.handle, handle_, nullptr); }
  Module(const Module&) = delete;

  VkPipelineShaderStageCreateInfo stage(VkShaderStageFlagBits stage, const VkSpecializationInfo* constants) const {
    VkPipelineShaderStageCreateInfo info{VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO};
    info.stage = stage;
    info.module = handle_;
    info.pName = entry_;
    info.pSpecializationInfo = constants;
    return info;
  }

 private:
  Device& device_;
  VkShaderModule handle_ = nullptr;
  const char* entry_ = "main";
};

struct Constants {
  explicit Constants(std::initializer_list<Constant> list) {
    for (const auto& [id, value] : list) {
      entries.push_back({id, uint32_t(values.size() * 4), 4});
      values.push_back(value);
    }
    info = {uint32_t(entries.size()), entries.data(), values.size() * 4, values.data()};
  }
  std::vector<VkSpecializationMapEntry> entries;
  std::vector<uint32_t> values;
  VkSpecializationInfo info{};
};

}  // namespace

void Program::makeLayout(Device& device, std::initializer_list<Code> codes, VkDescriptorSetLayout extra) {
  device_ = &device;
  for (const Code& code : codes)
    for (const Slot& slot : slotsOf(code))
      if (std::ranges::none_of(slots, [&](const Slot& known) { return known.binding == slot.binding; }))
        slots.push_back(slot);
  std::ranges::sort(slots, {}, &Slot::binding);
  std::vector<VkDescriptorSetLayoutBinding> bindings;
  for (const auto& [binding, type] : slots) bindings.push_back({binding, type, 1, stages, nullptr});
  VkDescriptorSetLayoutCreateInfo set{VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO};
  set.flags = VK_DESCRIPTOR_SET_LAYOUT_CREATE_PUSH_DESCRIPTOR_BIT;
  set.bindingCount = uint32_t(bindings.size());
  set.pBindings = bindings.data();
  check(vkCreateDescriptorSetLayout(device.handle, &set, nullptr, &set_), "Laying out a shader");
  const VkDescriptorSetLayout sets[] = {set_, extra};
  const VkPushConstantRange push{stages, 0, push_bytes};
  VkPipelineLayoutCreateInfo info{VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO};
  info.setLayoutCount = extra ? 2 : 1;
  info.pSetLayouts = sets;
  info.pushConstantRangeCount = 1;
  info.pPushConstantRanges = &push;
  check(vkCreatePipelineLayout(device.handle, &info, nullptr, &layout), "Laying out a shader");
}

Program::Program(Device& device, Code code, std::initializer_list<Constant> constants, VkDescriptorSetLayout extra) {
  makeLayout(device, {code}, extra);
  const Module module(device, code);
  const Constants values(constants);
  VkComputePipelineCreateInfo info{VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO};
  info.stage = module.stage(VK_SHADER_STAGE_COMPUTE_BIT, &values.info);
  info.layout = layout;
  check(vkCreateComputePipelines(device.handle, device.cache, 1, &info, nullptr, &pipeline), "Compiling a shader");
}

Program::Program(Device& device, Code vertex, Code fragment, const Drawing& drawing,
                 std::initializer_list<Constant> constants, VkDescriptorSetLayout extra) {
  point = VK_PIPELINE_BIND_POINT_GRAPHICS;
  stages = VK_SHADER_STAGE_VERTEX_BIT | VK_SHADER_STAGE_FRAGMENT_BIT;
  makeLayout(device, {vertex, fragment}, extra);
  const Module first(device, vertex), second(device, fragment);
  const Constants values(constants);
  const VkPipelineShaderStageCreateInfo shaders[] = {first.stage(VK_SHADER_STAGE_VERTEX_BIT, &values.info),
                                                     second.stage(VK_SHADER_STAGE_FRAGMENT_BIT, &values.info)};
  VkPipelineVertexInputStateCreateInfo input{VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO};
  input.vertexBindingDescriptionCount = uint32_t(drawing.buffers.size());
  input.pVertexBindingDescriptions = drawing.buffers.data();
  input.vertexAttributeDescriptionCount = uint32_t(drawing.attributes.size());
  input.pVertexAttributeDescriptions = drawing.attributes.data();
  VkPipelineInputAssemblyStateCreateInfo assembly{VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO};
  assembly.topology = drawing.topology;
  VkPipelineViewportStateCreateInfo viewport{VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO};
  viewport.viewportCount = viewport.scissorCount = 1;
  VkPipelineRasterizationStateCreateInfo raster{VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO};
  raster.cullMode = VK_CULL_MODE_NONE;
  raster.lineWidth = 1;
  VkPipelineMultisampleStateCreateInfo samples{VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO};
  samples.rasterizationSamples = VK_SAMPLE_COUNT_1_BIT;
  VkPipelineDepthStencilStateCreateInfo depth{VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO};
  depth.depthTestEnable = depth.depthWriteEnable = drawing.depth;
  depth.depthCompareOp = VK_COMPARE_OP_LESS;
  VkPipelineColorBlendAttachmentState blending{};
  blending.colorWriteMask = 0xf;
  blending.blendEnable = drawing.blend;
  blending.srcColorBlendFactor = blending.srcAlphaBlendFactor = VK_BLEND_FACTOR_SRC_ALPHA;
  blending.dstColorBlendFactor = blending.dstAlphaBlendFactor = VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA;
  const std::vector<VkPipelineColorBlendAttachmentState> blends(drawing.colours.size(), blending);
  VkPipelineColorBlendStateCreateInfo blend{VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO};
  blend.attachmentCount = uint32_t(blends.size());
  blend.pAttachments = blends.data();
  const VkDynamicState changing[] = {VK_DYNAMIC_STATE_VIEWPORT, VK_DYNAMIC_STATE_SCISSOR};
  VkPipelineDynamicStateCreateInfo dynamic{VK_STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO};
  dynamic.dynamicStateCount = 2;
  dynamic.pDynamicStates = changing;
  VkPipelineRenderingCreateInfo targets{VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO};
  targets.colorAttachmentCount = uint32_t(drawing.colours.size());
  targets.pColorAttachmentFormats = drawing.colours.data();
  targets.depthAttachmentFormat = drawing.depth ? VK_FORMAT_D32_SFLOAT : VK_FORMAT_UNDEFINED;

  VkGraphicsPipelineCreateInfo info{VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO};
  info.pNext = &targets;
  info.stageCount = 2;
  info.pStages = shaders;
  info.pVertexInputState = &input;
  info.pInputAssemblyState = &assembly;
  info.pViewportState = &viewport;
  info.pRasterizationState = &raster;
  info.pMultisampleState = &samples;
  info.pDepthStencilState = &depth;
  info.pColorBlendState = &blend;
  info.pDynamicState = &dynamic;
  info.layout = layout;
  check(vkCreateGraphicsPipelines(device.handle, device.cache, 1, &info, nullptr, &pipeline), "Compiling a shader");
}

Program::~Program() {
  if (!device_) return;
  device_->afterUse([device = device_->handle, pipeline = pipeline, layout = layout, set = set_] {
    vkDestroyPipeline(device, pipeline, nullptr);
    vkDestroyPipelineLayout(device, layout, nullptr);
    vkDestroyDescriptorSetLayout(device, set, nullptr);
  });
}

void Program::swap(Program& other) noexcept {
  std::swap(pipeline, other.pipeline);
  std::swap(layout, other.layout);
  std::swap(point, other.point);
  std::swap(stages, other.stages);
  std::swap(slots, other.slots);
  std::swap(device_, other.device_);
  std::swap(set_, other.set_);
}

}  // namespace iso
