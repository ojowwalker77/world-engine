#include "render/bench.hpp"

namespace iso {

Bench::Bench(Device& device, Queue& queue) : device_(device), queue_(queue) {
  VkCommandPoolCreateInfo pool{VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO};
  pool.queueFamilyIndex = queue.family;
  check(vkCreateCommandPool(device.handle, &pool, nullptr, &pool_), "Making a command pool");
  VkCommandBufferAllocateInfo info{VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO};
  info.commandPool = pool_;
  info.commandBufferCount = 1;
  check(vkAllocateCommandBuffers(device.handle, &info, &commands_.handle), "Making a command buffer");
}

Bench::~Bench() {
  vkDestroyCommandPool(device_.handle, pool_, nullptr);
}

void Bench::begin() {
  check(vkResetCommandPool(device_.handle, pool_, 0), "Starting to prepare a plant");
  VkCommandBufferBeginInfo info{VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
  info.flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT;
  check(vkBeginCommandBuffer(commands_.handle, &info), "Starting to prepare a plant");
  commands_.sync();
}

void Bench::finish() {
  commands_.sync();
  check(vkEndCommandBuffer(commands_.handle), "Preparing a plant");
  device_.wait(queue_, device_.submit(queue_, commands_.handle));
}

}  // namespace iso
