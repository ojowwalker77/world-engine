// Vulkan without a link library: every function is looked up in the driver itself, which also saves a
// jump per call.
#pragma once
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <vulkan/vulkan.h>

#define ISO_VK_GLOBAL(X)                                                                                     \
  X(vkCreateInstance) X(vkEnumerateInstanceLayerProperties) X(vkEnumerateInstanceVersion)                    \
  X(vkEnumerateInstanceExtensionProperties)

#define ISO_VK_INSTANCE(X)                                                                                   \
  X(vkDestroyInstance) X(vkEnumeratePhysicalDevices) X(vkGetPhysicalDeviceProperties2)                       \
  X(vkGetPhysicalDeviceFeatures2) X(vkGetPhysicalDeviceQueueFamilyProperties)                                \
  X(vkGetPhysicalDeviceMemoryProperties2) X(vkEnumerateDeviceExtensionProperties) X(vkCreateDevice)          \
  X(vkGetDeviceProcAddr)

#define ISO_VK_INSTANCE_OPTIONAL(X)                                                                          \
  X(vkCreateDebugUtilsMessengerEXT) X(vkDestroyDebugUtilsMessengerEXT) X(vkDestroySurfaceKHR)                \
  X(vkGetPhysicalDeviceSurfaceSupportKHR) X(vkGetPhysicalDeviceSurfaceCapabilitiesKHR)                       \
  X(vkGetPhysicalDeviceSurfaceFormatsKHR) X(vkGetPhysicalDeviceSurfacePresentModesKHR)

#if defined(VK_USE_PLATFORM_WIN32_KHR)
#define ISO_VK_PLATFORM(X) X(vkCreateWin32SurfaceKHR)
#elif defined(VK_USE_PLATFORM_METAL_EXT)
#define ISO_VK_PLATFORM(X) X(vkCreateMetalSurfaceEXT)
#else
#define ISO_VK_PLATFORM(X)
#endif

#define ISO_VK_DEVICE(X)                                                                                     \
  X(vkDestroyDevice) X(vkGetDeviceQueue) X(vkDeviceWaitIdle) X(vkQueueSubmit2) X(vkQueueWaitIdle)            \
  X(vkAllocateMemory) X(vkFreeMemory) X(vkMapMemory) X(vkBindBufferMemory) X(vkBindImageMemory)              \
  X(vkGetBufferMemoryRequirements) X(vkGetImageMemoryRequirements) X(vkCreateBuffer) X(vkDestroyBuffer)      \
  X(vkGetBufferDeviceAddress) X(vkCreateImage) X(vkDestroyImage) X(vkCreateImageView) X(vkDestroyImageView)  \
  X(vkCreateSampler) X(vkDestroySampler) X(vkCreateShaderModule) X(vkDestroyShaderModule)                    \
  X(vkCreateDescriptorSetLayout) X(vkDestroyDescriptorSetLayout) X(vkCreatePipelineLayout)                   \
  X(vkDestroyPipelineLayout) X(vkCreateComputePipelines) X(vkCreateGraphicsPipelines) X(vkDestroyPipeline)   \
  X(vkCreatePipelineCache) X(vkDestroyPipelineCache) X(vkCreateDescriptorPool) X(vkDestroyDescriptorPool)    \
  X(vkAllocateDescriptorSets) X(vkUpdateDescriptorSets) X(vkCreateCommandPool) X(vkDestroyCommandPool)       \
  X(vkResetCommandPool) X(vkAllocateCommandBuffers) X(vkBeginCommandBuffer) X(vkEndCommandBuffer)            \
  X(vkCreateSemaphore) X(vkDestroySemaphore) X(vkWaitSemaphores) X(vkGetSemaphoreCounterValue)               \
  X(vkSignalSemaphore) X(vkCreateQueryPool) X(vkDestroyQueryPool) X(vkGetQueryPoolResults)                   \
  X(vkCmdPipelineBarrier2) X(vkCmdBindPipeline) X(vkCmdPushDescriptorSet) X(vkCmdBindDescriptorSets)         \
  X(vkCmdPushConstants) X(vkCmdDispatch) X(vkCmdDispatchIndirect) X(vkCmdBeginRendering)                     \
  X(vkCmdEndRendering) X(vkCmdSetViewport) X(vkCmdSetScissor) X(vkCmdSetViewportWithCount)                   \
  X(vkCmdSetScissorWithCount) X(vkCmdBindVertexBuffers) X(vkCmdBindIndexBuffer) X(vkCmdDraw)                 \
  X(vkCmdDrawIndexed) X(vkCmdDrawIndirect) X(vkCmdDrawIndirectCount) X(vkCmdCopyBuffer) X(vkCmdCopyImage)    \
  X(vkCmdCopyBufferToImage) X(vkCmdCopyImageToBuffer) X(vkCmdBlitImage)  X(vkCmdFillBuffer)                  \
  X(vkCmdUpdateBuffer) X(vkCmdClearColorImage) X(vkCmdResetQueryPool) X(vkCmdWriteTimestamp2)

#define ISO_VK_DEVICE_OPTIONAL(X)                                                                            \
  X(vkCreateSwapchainKHR) X(vkDestroySwapchainKHR) X(vkGetSwapchainImagesKHR) X(vkAcquireNextImageKHR)       \
  X(vkQueuePresentKHR) X(vkCreateAccelerationStructureKHR) X(vkDestroyAccelerationStructureKHR)              \
  X(vkGetAccelerationStructureBuildSizesKHR) X(vkGetAccelerationStructureDeviceAddressKHR)                   \
  X(vkCmdBuildAccelerationStructuresKHR) X(vkCmdCopyAccelerationStructureKHR)                                \
  X(vkCmdWriteAccelerationStructuresPropertiesKHR) X(vkCreateMicromapEXT) X(vkDestroyMicromapEXT)            \
  X(vkGetMicromapBuildSizesEXT) X(vkCmdBuildMicromapsEXT)

#define ISO_VK_DECLARE(name) inline PFN_##name name = nullptr;
namespace iso::vk {
ISO_VK_DECLARE(vkGetInstanceProcAddr)
ISO_VK_GLOBAL(ISO_VK_DECLARE)
ISO_VK_INSTANCE(ISO_VK_DECLARE)
ISO_VK_INSTANCE_OPTIONAL(ISO_VK_DECLARE)
ISO_VK_PLATFORM(ISO_VK_DECLARE)
ISO_VK_DEVICE(ISO_VK_DECLARE)
ISO_VK_DEVICE_OPTIONAL(ISO_VK_DECLARE)

void loadGlobal();                      // finds the driver
void loadInstance(VkInstance instance);
void loadDevice(VkDevice device);
}  // namespace iso::vk
#undef ISO_VK_DECLARE
using namespace iso::vk;
