#include "render/screen.hpp"

#include <algorithm>

namespace iso {

static VkSemaphore makeSemaphore(Device& device) {
  const VkSemaphoreCreateInfo info{VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO};
  VkSemaphore semaphore = nullptr;
  check(vkCreateSemaphore(device.handle, &info, nullptr, &semaphore), "Making a semaphore");
  return semaphore;
}

Screen::Screen(Device& device, bool vsync) : device_(device), vsync_(vsync) {
  VkBool32 can_show = VK_FALSE;
  vkGetPhysicalDeviceSurfaceSupportKHR(device.physical, device.draw.family, device.surface, &can_show);
  if (!can_show) fail(ISO_ERROR_DEVICE, "The graphics card cannot draw into this window");
  for (VkSemaphore& semaphore : acquired_) semaphore = makeSemaphore(device);
}

Screen::~Screen() {
  clear();
  vkDestroySwapchainKHR(device_.handle, chain_, nullptr);
  for (VkSemaphore semaphore : acquired_) vkDestroySemaphore(device_.handle, semaphore, nullptr);
}

void Screen::clear() {
  vkDeviceWaitIdle(device_.handle);
  for (VkSemaphore semaphore : drawn_) vkDestroySemaphore(device_.handle, semaphore, nullptr);
  drawn_.clear();
  images_.clear();
}

void Screen::build() {
  clear();
  VkSurfaceCapabilitiesKHR surface;
  check(vkGetPhysicalDeviceSurfaceCapabilitiesKHR(device_.physical, device_.surface, &surface), "Asking the window");
  extent_ = surface.currentExtent;
  if (extent_.width == 0 || extent_.height == 0) return;  // minimised
  uint32_t count = 0;
  vkGetPhysicalDeviceSurfaceFormatsKHR(device_.physical, device_.surface, &count, nullptr);
  std::vector<VkSurfaceFormatKHR> formats(count);
  vkGetPhysicalDeviceSurfaceFormatsKHR(device_.physical, device_.surface, &count, formats.data());
  // The picture is already as the display wants it, so nothing may convert it once more.
  const auto plain = std::ranges::find_if(formats, [](const VkSurfaceFormatKHR& format) {
    return format.format == VK_FORMAT_B8G8R8A8_UNORM || format.format == VK_FORMAT_R8G8B8A8_UNORM;
  });
  const VkSurfaceFormatKHR format = plain == formats.end() ? formats.at(0) : *plain;
  vkGetPhysicalDeviceSurfacePresentModesKHR(device_.physical, device_.surface, &count, nullptr);
  std::vector<VkPresentModeKHR> modes(count);
  vkGetPhysicalDeviceSurfacePresentModesKHR(device_.physical, device_.surface, &count, modes.data());
  VkPresentModeKHR mode = VK_PRESENT_MODE_FIFO_KHR;
  if (!vsync_)
    for (const auto wanted : {VK_PRESENT_MODE_IMMEDIATE_KHR, VK_PRESENT_MODE_MAILBOX_KHR})
      if (mode == VK_PRESENT_MODE_FIFO_KHR && (std::ranges::find(modes, wanted) != std::ranges::end(modes))) mode = wanted;

  VkSwapchainCreateInfoKHR info{VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR};
  info.surface = device_.surface;
  info.minImageCount = std::max(surface.minImageCount, surface.maxImageCount ? std::min(3u, surface.maxImageCount) : 3u);
  info.imageFormat = format.format;
  info.imageColorSpace = format.colorSpace;
  info.imageExtent = extent_;
  info.imageArrayLayers = 1;
  info.imageUsage = VK_IMAGE_USAGE_TRANSFER_DST_BIT;
  info.preTransform = surface.currentTransform;
  info.compositeAlpha = VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR;
  info.presentMode = mode;
  info.clipped = VK_TRUE;
  info.oldSwapchain = chain_;
  VkSwapchainKHR chain = nullptr;
  check(vkCreateSwapchainKHR(device_.handle, &info, nullptr, &chain), "Preparing the window");
  vkDestroySwapchainKHR(device_.handle, chain_, nullptr);
  chain_ = chain;
  vkGetSwapchainImagesKHR(device_.handle, chain_, &count, nullptr);
  images_.resize(count);
  vkGetSwapchainImagesKHR(device_.handle, chain_, &count, images_.data());
  for (uint32_t i = 0; i < count; i++) drawn_.push_back(makeSemaphore(device_));
  is_stale_ = false;
}

void Screen::show(Frames& frames, const Image& picture) {
  if (is_stale_) build();
  const VkSemaphore acquired = acquired_[frames.turn()];
  Commands& commands = frames.commands();
  uint32_t index = 0;
  VkResult result = VK_ERROR_OUT_OF_DATE_KHR;
  if (!is_stale_) result = vkAcquireNextImageKHR(device_.handle, chain_, UINT64_MAX, acquired, nullptr, &index);
  if (result < 0) {
    if (result != VK_ERROR_OUT_OF_DATE_KHR) check(result, "Waiting for the window");
    is_stale_ = true;
    frames.submit();  // without showing it
    return;
  }

  const auto change = [&](VkImageLayout from, VkImageLayout to) {
    VkImageMemoryBarrier2 barrier{VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2};
    barrier.srcStageMask = barrier.dstStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT;
    barrier.srcAccessMask = VK_ACCESS_2_MEMORY_WRITE_BIT;
    barrier.dstAccessMask = VK_ACCESS_2_MEMORY_READ_BIT | VK_ACCESS_2_MEMORY_WRITE_BIT;
    barrier.oldLayout = from;
    barrier.newLayout = to;
    barrier.image = images_[index];
    barrier.subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1};
    VkDependencyInfo info{VK_STRUCTURE_TYPE_DEPENDENCY_INFO};
    info.imageMemoryBarrierCount = 1;
    info.pImageMemoryBarriers = &barrier;
    vkCmdPipelineBarrier2(commands.handle, &info);
  };
  change(VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL);
  VkImageBlit blit{};
  blit.srcSubresource = blit.dstSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1};
  blit.srcOffsets[1] = {int32_t(picture.desc.width), int32_t(picture.desc.height), 1};
  blit.dstOffsets[1] = {int32_t(extent_.width), int32_t(extent_.height), 1};
  vkCmdBlitImage(commands.handle, picture.handle, VK_IMAGE_LAYOUT_GENERAL, images_[index],
                 VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &blit, VK_FILTER_LINEAR);
  change(VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, VK_IMAGE_LAYOUT_PRESENT_SRC_KHR);

  VkSemaphoreSubmitInfo wait{VK_STRUCTURE_TYPE_SEMAPHORE_SUBMIT_INFO};
  wait.semaphore = acquired;
  wait.stageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT;
  VkSemaphoreSubmitInfo signal = wait;
  signal.semaphore = drawn_[index];
  frames.submit({&wait, 1}, {&signal, 1});

  VkPresentInfoKHR info{VK_STRUCTURE_TYPE_PRESENT_INFO_KHR};
  info.waitSemaphoreCount = 1;
  info.pWaitSemaphores = &drawn_[index];
  info.swapchainCount = 1;
  info.pSwapchains = &chain_;
  info.pImageIndices = &index;
  {
    std::lock_guard lock(device_.draw.mutex);
    result = vkQueuePresentKHR(device_.draw.handle, &info);
  }
  if (result == VK_ERROR_OUT_OF_DATE_KHR || result == VK_SUBOPTIMAL_KHR) is_stale_ = true;
  else check(result, "Showing the picture");
}

}  // namespace iso
