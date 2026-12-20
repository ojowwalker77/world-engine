#include "render/frames.hpp"

namespace iso {

constexpr uint32_t most_steps = 64;

Frames::Frames(Device& device) : device_(device), frames_{Frame(device), Frame(device)} {
  for (Frame& frame : frames_) {
    VkCommandPoolCreateInfo pool{VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO};
    pool.flags = VK_COMMAND_POOL_CREATE_TRANSIENT_BIT;
    pool.queueFamilyIndex = device.draw.family;
    check(vkCreateCommandPool(device.handle, &pool, nullptr, &frame.pool), "Making a command pool");
    VkCommandBufferAllocateInfo info{VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO};
    info.commandPool = frame.pool;
    info.commandBufferCount = 1;
    check(vkAllocateCommandBuffers(device.handle, &info, &frame.commands.handle), "Making a command buffer");
    VkQueryPoolCreateInfo times{VK_STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO};
    times.queryType = VK_QUERY_TYPE_TIMESTAMP;
    times.queryCount = most_steps;
    check(vkCreateQueryPool(device.handle, &times, nullptr, &frame.clock), "Making a clock");
  }
}

Frames::~Frames() {
  vkDeviceWaitIdle(device_.handle);
  for (Frame& frame : frames_) {
    vkDestroyQueryPool(device_.handle, frame.clock, nullptr);
    vkDestroyCommandPool(device_.handle, frame.pool, nullptr);
  }
}

void Frames::begin() {
  Frame& frame = frames_[turn_];
  if (frame.batch) {
    device_.wait(device_.draw, frame.batch);
    readClock(frame);
  }
  device_.collect();
  frame.uploads.reset();
  check(vkResetCommandPool(device_.handle, frame.pool, 0), "Starting a frame");
  VkCommandBufferBeginInfo info{VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
  info.flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT;
  check(vkBeginCommandBuffer(frame.commands.handle, &info), "Starting a frame");
  is_open_ = true;
  vkCmdResetQueryPool(frame.commands.handle, frame.clock, 0, most_steps);
  frame.commands.sync();  // with the frame before
  frame.steps.clear();
  mark("start");
}

void Frames::mark(const char* name) {
  Frame& frame = frames_[turn_];
  if (frame.steps.size() == most_steps) return;
  vkCmdWriteTimestamp2(frame.commands.handle, VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT, frame.clock,
                       uint32_t(frame.steps.size()));
  frame.steps.push_back(name);
}

void Frames::readClock(const Frame& frame) {
  std::array<uint64_t, most_steps> times{};
  const auto steps = uint32_t(frame.steps.size());
  if (vkGetQueryPoolResults(device_.handle, frame.clock, 0, steps, sizeof times, times.data(), 8,
                            VK_QUERY_RESULT_64_BIT | VK_QUERY_RESULT_WAIT_BIT) != VK_SUCCESS)
    return;
  const auto between = [&](uint32_t from, uint32_t to) {
    return float(double(times[to] - times[from]) * device_.timestamp_period / 1e6);
  };
  timings_.clear();
  for (uint32_t i = 1; i < steps; i++) timings_.push_back({frame.steps[i], between(i - 1, i)});
  milliseconds_ = between(0, steps - 1);
}

Commands& Frames::commands() {
  if (!is_open_) begin();
  return frames_[turn_].commands;
}

Uploads& Frames::uploads() {
  if (!is_open_) begin();
  return frames_[turn_].uploads;
}

uint64_t Frames::submit(std::span<const VkSemaphoreSubmitInfo> waits, std::span<const VkSemaphoreSubmitInfo> signals) {
  Frame& frame = frames_[turn_];
  mark("show");
  check(vkEndCommandBuffer(frame.commands.handle), "Finishing a frame");
  frame.batch = device_.submit(device_.draw, frame.commands.handle, waits, signals);
  is_open_ = false;
  turn_ = (turn_ + 1) % count;
  return frame.batch;
}

}  // namespace iso
