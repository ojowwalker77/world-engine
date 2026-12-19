#include "vulkan/commands.hpp"

#include <cstring>

namespace iso {

void Commands::use(const Program& program, std::span<const Bound> first, std::span<const Bound> second) {
  program_ = &program;
  vkCmdBindPipeline(handle, program.point, program.pipeline);
  VkWriteDescriptorSet writes[2 * group_size];
  VkWriteDescriptorSetAccelerationStructureKHR structures[2];
  uint32_t count = 0, rays = 0;
  for (const auto& [binding, type] : program.slots) {
    const auto& list = binding < group_size ? first : second;
    const size_t index = binding % group_size;
    if (index >= list.size() || list[index].kind == Bound::Kind::none)
      fail(ISO_ERROR_INTERNAL, "A shader lacks binding {}", binding);
    const Bound& bound = list[index];
    VkWriteDescriptorSet& write = writes[count++];
    write = {VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET};
    write.dstBinding = binding;
    write.descriptorCount = 1;
    write.descriptorType = type;
    write.pBufferInfo = &bound.buffer;
    write.pImageInfo = &bound.image;
    if (type == VK_DESCRIPTOR_TYPE_ACCELERATION_STRUCTURE_KHR) {
      auto& structure = structures[rays++];
      structure = {VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET_ACCELERATION_STRUCTURE_KHR};
      structure.accelerationStructureCount = 1;
      structure.pAccelerationStructures = &bound.rays;
      write.pNext = &structure;
    }
  }
  if (count) vkCmdPushDescriptorSet(handle, program.point, program.layout, 0, count, writes);
}

void Commands::bindSet(VkDescriptorSet set) {
  vkCmdBindDescriptorSets(handle, program_->point, program_->layout, 1, 1, &set, 0, nullptr);
}

void Commands::sync() {
  VkMemoryBarrier2 barrier{VK_STRUCTURE_TYPE_MEMORY_BARRIER_2};
  barrier.srcStageMask = barrier.dstStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT;
  barrier.srcAccessMask = VK_ACCESS_2_MEMORY_WRITE_BIT;
  barrier.dstAccessMask = VK_ACCESS_2_MEMORY_READ_BIT | VK_ACCESS_2_MEMORY_WRITE_BIT;
  VkDependencyInfo info{VK_STRUCTURE_TYPE_DEPENDENCY_INFO};
  info.memoryBarrierCount = 1;
  info.pMemoryBarriers = &barrier;
  vkCmdPipelineBarrier2(handle, &info);
}

void Commands::ready(std::initializer_list<const Image*> images) {
  ready(std::span(images.begin(), images.size()));
}

void Commands::ready(std::span<const Image* const> images) {
  std::vector<VkImageMemoryBarrier2> barriers;
  for (const Image* image : images) {
    if (!*image) continue;
    VkImageMemoryBarrier2 barrier{VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2};
    barrier.srcStageMask = barrier.dstStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT;
    barrier.dstAccessMask = VK_ACCESS_2_MEMORY_READ_BIT | VK_ACCESS_2_MEMORY_WRITE_BIT;
    barrier.oldLayout = VK_IMAGE_LAYOUT_UNDEFINED;
    barrier.newLayout = VK_IMAGE_LAYOUT_GENERAL;
    barrier.image = image->handle;
    barrier.subresourceRange = {image->aspect, 0, VK_REMAINING_MIP_LEVELS, 0, VK_REMAINING_ARRAY_LAYERS};
    barriers.push_back(barrier);
  }
  VkDependencyInfo info{VK_STRUCTURE_TYPE_DEPENDENCY_INFO};
  info.imageMemoryBarrierCount = uint32_t(barriers.size());
  info.pImageMemoryBarriers = barriers.data();
  vkCmdPipelineBarrier2(handle, &info);
}

void Commands::beginDrawing(std::initializer_list<Target> colours, VkImageView depth, uint32_t width, uint32_t height,
                            bool clear_depth) {
  std::vector<VkRenderingAttachmentInfo> targets;
  for (const Target& colour : colours) {
    VkRenderingAttachmentInfo target{VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO};
    target.imageView = colour.view;
    target.imageLayout = VK_IMAGE_LAYOUT_GENERAL;
    target.loadOp = colour.clear ? VK_ATTACHMENT_LOAD_OP_CLEAR : VK_ATTACHMENT_LOAD_OP_LOAD;
    target.storeOp = VK_ATTACHMENT_STORE_OP_STORE;
    targets.push_back(target);
  }
  VkRenderingAttachmentInfo deep{VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO};
  deep.imageView = depth;
  deep.imageLayout = VK_IMAGE_LAYOUT_GENERAL;
  deep.loadOp = clear_depth ? VK_ATTACHMENT_LOAD_OP_CLEAR : VK_ATTACHMENT_LOAD_OP_LOAD;
  deep.storeOp = VK_ATTACHMENT_STORE_OP_STORE;
  deep.clearValue.depthStencil.depth = 1;
  VkRenderingInfo info{VK_STRUCTURE_TYPE_RENDERING_INFO};
  info.renderArea = {{0, 0}, {width, height}};
  info.layerCount = 1;
  info.colorAttachmentCount = uint32_t(targets.size());
  info.pColorAttachments = targets.data();
  info.pDepthAttachment = depth ? &deep : nullptr;
  vkCmdBeginRendering(handle, &info);
  // Upside down for Vulkan: up is positive, as everywhere else.
  const VkViewport viewport{0, float(height), float(width), -float(height), 0, 1};
  vkCmdSetViewport(handle, 0, 1, &viewport);
  vkCmdSetScissor(handle, 0, 1, &info.renderArea);
}

void Commands::copy(const Buffer& from, VkDeviceSize start, const Buffer& to, VkDeviceSize offset, VkDeviceSize bytes) {
  const VkBufferCopy region{start, offset, bytes};
  vkCmdCopyBuffer(handle, from.handle, to.handle, 1, &region);
}

Uploads::Piece Uploads::take(const void* data, VkDeviceSize bytes) {
  if (buffers_.empty()) buffers_.push_back(device_.buffer(size_, Place::shared));
  if (used_ + bytes > buffers_.back().size) {
    buffers_.push_back(device_.buffer(std::max(size_, bytes), Place::shared));
    used_ = 0;
  }
  const Buffer& buffer = buffers_.back();
  const VkDeviceSize offset = used_;
  std::memcpy(buffer.memory.mapped + offset, data, bytes);
  used_ = alignUp<VkDeviceSize>(used_ + bytes, 16);
  return {&buffer, offset};
}

void Uploads::write(Commands& commands, const Buffer& to, VkDeviceSize offset, const void* data, VkDeviceSize bytes) {
  if (!bytes) return;
  const Piece piece = take(data, bytes);
  commands.copy(*piece.buffer, piece.offset, to, offset, bytes);
}

void Uploads::write(Commands& commands, const Image& to, const Region& region, const void* data, VkDeviceSize bytes) {
  const Piece piece = take(data, bytes);
  VkBufferImageCopy copy{};
  copy.bufferOffset = piece.offset;
  copy.imageSubresource = {to.aspect, region.mip, region.layer, 1};
  copy.imageOffset = {int32_t(region.x), int32_t(region.y), int32_t(region.z)};
  copy.imageExtent = {region.width, region.height, region.depth};
  vkCmdCopyBufferToImage(commands.handle, piece.buffer->handle, to.handle, VK_IMAGE_LAYOUT_GENERAL, 1, &copy);
}

void Uploads::reset() {
  if (buffers_.size() > 1) buffers_.resize(1);
  used_ = 0;
}

}  // namespace iso
