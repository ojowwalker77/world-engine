#include "vulkan/device.hpp"

#include <algorithm>
#include <cstring>

namespace iso {

namespace {

constexpr float priorities[] = {1.0f, 0.2f, 0.2f};

const char* wordFor(VkResult result) {
  switch (result) {
    case VK_ERROR_OUT_OF_HOST_MEMORY: return "out of main memory";
    case VK_ERROR_OUT_OF_DEVICE_MEMORY: return "out of graphics memory";
    case VK_ERROR_DEVICE_LOST: return "the graphics card stopped working";
    case VK_ERROR_INITIALIZATION_FAILED: return "the driver could not start";
    case VK_ERROR_LAYER_NOT_PRESENT: return "the validation layer is not installed";
    case VK_ERROR_EXTENSION_NOT_PRESENT: return "an extension is missing";
    case VK_ERROR_FEATURE_NOT_PRESENT: return "a feature is missing";
    case VK_ERROR_INCOMPATIBLE_DRIVER: return "the driver is too old";
    default: return "unexpected answer";
  }
}

VKAPI_ATTR VkBool32 VKAPI_CALL onMessage(VkDebugUtilsMessageSeverityFlagBitsEXT severity,
                                         VkDebugUtilsMessageTypeFlagsEXT,
                                         const VkDebugUtilsMessengerCallbackDataEXT* data, void* user) {
  const auto& log = *static_cast<const Log*>(user);
  const bool bad = severity & VK_DEBUG_UTILS_MESSAGE_SEVERITY_ERROR_BIT_EXT;
  log(bad ? ISO_LOG_ERROR : ISO_LOG_WARNING, "Vulkan: {}", data->pMessage);
  return VK_FALSE;
}

}  // namespace

void check(VkResult result, const char* what) {
  if (result >= 0) return;
  const bool memory = result == VK_ERROR_OUT_OF_HOST_MEMORY || result == VK_ERROR_OUT_OF_DEVICE_MEMORY;
  fail(memory ? ISO_ERROR_MEMORY : ISO_ERROR_DEVICE, "{}: {} ({})", what, wordFor(result), int(result));
}

Device::Device(const Options& options, const Log& log) : log(log) {
  vk::loadGlobal();
  createInstance(options);
  choosePhysical();
  createLogical(options);
  createSamplers();
}

Device::~Device() {
  if (handle) {
    finish();
    for (VkSampler sampler : {samplers.repeat, samplers.clamp, samplers.capture})
      vkDestroySampler(handle, sampler, nullptr);
    for (Queue* queue : {&draw, &prepare, &compute}) vkDestroySemaphore(handle, queue->timeline, nullptr);
    for (auto& [type, blocks] : blocks_)
      for (auto& block : blocks) vkFreeMemory(handle, block.handle, nullptr);
    vkDestroyPipelineCache(handle, cache, nullptr);
    vkDestroyDevice(handle, nullptr);
  }
  if (surface) vkDestroySurfaceKHR(instance, surface, nullptr);
  if (messenger_) vkDestroyDebugUtilsMessengerEXT(instance, messenger_, nullptr);
  if (instance) vkDestroyInstance(instance, nullptr);
}

void Device::createInstance(const Options& options) {
  uint32_t version = 0;
  vkEnumerateInstanceVersion(&version);
  // The loader may be older than the driver; the device check below is the one that counts.
  (void)version;

  std::vector<const char*> extensions, layers;
  if (options.window) {
    extensions.push_back(VK_KHR_SURFACE_EXTENSION_NAME);
#if defined(VK_USE_PLATFORM_WIN32_KHR)
    extensions.push_back(VK_KHR_WIN32_SURFACE_EXTENSION_NAME);
#elif defined(VK_USE_PLATFORM_METAL_EXT)
    extensions.push_back(VK_EXT_METAL_SURFACE_EXTENSION_NAME);
#endif
  }
  // Drivers layered on another API (MoltenVK on Metal) are listed only to those who ask for them.
  bool portable = false;
  {
    uint32_t count = 0;
    vkEnumerateInstanceExtensionProperties(nullptr, &count, nullptr);
    std::vector<VkExtensionProperties> known(count);
    vkEnumerateInstanceExtensionProperties(nullptr, &count, known.data());
    for (const auto& item : known)
      if (!std::strcmp(item.extensionName, VK_KHR_PORTABILITY_ENUMERATION_EXTENSION_NAME)) portable = true;
    if (portable) extensions.push_back(VK_KHR_PORTABILITY_ENUMERATION_EXTENSION_NAME);
  }
  if (options.validate) {
    extensions.push_back(VK_EXT_DEBUG_UTILS_EXTENSION_NAME);
    layers.push_back("VK_LAYER_KHRONOS_validation");
  }
  VkDebugUtilsMessengerCreateInfoEXT messages{VK_STRUCTURE_TYPE_DEBUG_UTILS_MESSENGER_CREATE_INFO_EXT};
  messages.messageSeverity =
      VK_DEBUG_UTILS_MESSAGE_SEVERITY_WARNING_BIT_EXT | VK_DEBUG_UTILS_MESSAGE_SEVERITY_ERROR_BIT_EXT;
  messages.messageType = VK_DEBUG_UTILS_MESSAGE_TYPE_VALIDATION_BIT_EXT | VK_DEBUG_UTILS_MESSAGE_TYPE_GENERAL_BIT_EXT;
  messages.pfnUserCallback = onMessage;
  messages.pUserData = &log;

  VkApplicationInfo application{VK_STRUCTURE_TYPE_APPLICATION_INFO};
  application.pEngineName = "iso";
  application.engineVersion = ISO_VERSION;
  application.apiVersion = VK_API_VERSION_1_4;
  VkInstanceCreateInfo info{VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO};
  info.pNext = options.validate ? &messages : nullptr;
  info.pApplicationInfo = &application;
  info.enabledLayerCount = uint32_t(layers.size());
  info.ppEnabledLayerNames = layers.data();
  info.enabledExtensionCount = uint32_t(extensions.size());
  info.ppEnabledExtensionNames = extensions.data();
  if (portable) info.flags |= VK_INSTANCE_CREATE_ENUMERATE_PORTABILITY_BIT_KHR;
  check(vkCreateInstance(&info, nullptr, &instance), "Starting Vulkan");
  vk::loadInstance(instance);
  if (options.validate) vkCreateDebugUtilsMessengerEXT(instance, &messages, nullptr, &messenger_);
#ifdef VK_USE_PLATFORM_WIN32_KHR
  if (options.window) {
    VkWin32SurfaceCreateInfoKHR window{VK_STRUCTURE_TYPE_WIN32_SURFACE_CREATE_INFO_KHR};
    window.hinstance = GetModuleHandle(nullptr);
    window.hwnd = static_cast<HWND>(options.window);
    check(vkCreateWin32SurfaceKHR(instance, &window, nullptr, &surface), "Connecting to the window");
  }
#elif defined(VK_USE_PLATFORM_METAL_EXT)
  if (options.window) {
    VkMetalSurfaceCreateInfoEXT window{VK_STRUCTURE_TYPE_METAL_SURFACE_CREATE_INFO_EXT};
    window.pLayer = static_cast<const CAMetalLayer*>(options.window);
    check(vkCreateMetalSurfaceEXT(instance, &window, nullptr, &surface), "Connecting to the window");
  }
#endif
}

// The strongest card that knows Vulkan 1.4: one of its own before one inside the processor, and the
// one with the most memory among equals.
void Device::choosePhysical() {
  uint32_t count = 0;
  vkEnumeratePhysicalDevices(instance, &count, nullptr);
  std::vector<VkPhysicalDevice> found(count);
  vkEnumeratePhysicalDevices(instance, &count, found.data());
  uint64_t best = 0;
  for (VkPhysicalDevice candidate : found) {
    VkPhysicalDeviceProperties2 properties{VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2};
    vkGetPhysicalDeviceProperties2(candidate, &properties);
    if (properties.properties.apiVersion < VK_API_VERSION_1_4) continue;
    VkPhysicalDeviceMemoryProperties2 memory{VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MEMORY_PROPERTIES_2};
    vkGetPhysicalDeviceMemoryProperties2(candidate, &memory);
    uint64_t local = 0;
    for (uint32_t i = 0; i < memory.memoryProperties.memoryHeapCount; i++)
      if (memory.memoryProperties.memoryHeaps[i].flags & VK_MEMORY_HEAP_DEVICE_LOCAL_BIT)
        local = std::max<uint64_t>(local, memory.memoryProperties.memoryHeaps[i].size);
    const bool own = properties.properties.deviceType == VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU;
    const uint64_t score = (own ? 1ull << 60 : 1) + local;
    if (score <= best) continue;
    best = score;
    physical = candidate;
    name = properties.properties.deviceName;
    timestamp_period = properties.properties.limits.timestampPeriod;
    memory_types_ = memory.memoryProperties;
    memory_total = local;
  }
  if (!physical) fail(ISO_ERROR_DEVICE, "No graphics card with Vulkan 1.4 was found");
}

void Device::createLogical(const Options& options) {
  uint32_t count = 0;
  vkEnumerateDeviceExtensionProperties(physical, nullptr, &count, nullptr);
  std::vector<VkExtensionProperties> known(count);
  vkEnumerateDeviceExtensionProperties(physical, nullptr, &count, known.data());
  const auto has = [&](const char* wanted) {
    return std::ranges::any_of(known, [&](auto& item) { return !std::strcmp(item.extensionName, wanted); });
  };
  has_rays = !options.software_rays && has(VK_KHR_RAY_QUERY_EXTENSION_NAME) &&
             has(VK_KHR_ACCELERATION_STRUCTURE_EXTENSION_NAME) &&
             has(VK_KHR_DEFERRED_HOST_OPERATIONS_EXTENSION_NAME) && has(VK_EXT_OPACITY_MICROMAP_EXTENSION_NAME);

  // What the card can do is asked for in the same list in which it is switched on afterwards.
  VkPhysicalDeviceOpacityMicromapFeaturesEXT micromaps{VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_OPACITY_MICROMAP_FEATURES_EXT};
  VkPhysicalDeviceRayQueryFeaturesKHR queries{VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_RAY_QUERY_FEATURES_KHR};
  VkPhysicalDeviceAccelerationStructureFeaturesKHR structures{
      VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ACCELERATION_STRUCTURE_FEATURES_KHR};
  VkPhysicalDeviceVulkan14Features f14{VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_4_FEATURES};
  VkPhysicalDeviceVulkan13Features f13{VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES};
  VkPhysicalDeviceVulkan12Features f12{VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_FEATURES};
  VkPhysicalDeviceVulkan11Features f11{VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_1_FEATURES};
  VkPhysicalDeviceFeatures2 features{VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2};
  features.pNext = &f11;
  f11.pNext = &f12;
  f12.pNext = &f13;
  f13.pNext = &f14;
  f14.pNext = has_rays ? &structures : nullptr;
  structures.pNext = &queries;
  queries.pNext = &micromaps;
  vkGetPhysicalDeviceFeatures2(physical, &features);
  has_rays = has_rays && queries.rayQuery && structures.accelerationStructure && micromaps.micromap;
  f14.pNext = has_rays ? &structures : nullptr;
  structures.accelerationStructureCaptureReplay = structures.accelerationStructureHostCommands = VK_FALSE;
  micromaps.micromapCaptureReplay = micromaps.micromapHostCommands = VK_FALSE;
  features.features.robustBufferAccess = options.validate;

  const auto need = [](VkBool32 feature, const char* what) {
    if (!feature) fail(ISO_ERROR_DEVICE, "The graphics card cannot do this: {}", what);
  };
  need(f14.pushDescriptor, "push descriptors");
  need(f13.dynamicRendering && f13.synchronization2, "dynamic rendering");
  need(f12.timelineSemaphore && f12.bufferDeviceAddress, "buffer addresses");
  need(f12.runtimeDescriptorArray && f12.shaderSampledImageArrayNonUniformIndexing, "lists of textures");
  need(f12.scalarBlockLayout && features.features.shaderInt64, "packed structures");
  need(features.features.shaderStorageImageWriteWithoutFormat, "images without a format");
  need(features.features.multiDrawIndirect && f11.shaderDrawParameters, "drawing from the card");

  // Frames draw on the first queue. New plants are drawn on a second one of the same kind if there is
  // any, and packed on a queue that only computes, so that neither holds up a frame.
  uint32_t families = 0;
  vkGetPhysicalDeviceQueueFamilyProperties(physical, &families, nullptr);
  std::vector<VkQueueFamilyProperties> family(families);
  vkGetPhysicalDeviceQueueFamilyProperties(physical, &families, family.data());
  const auto find = [&](VkQueueFlags wanted, VkQueueFlags avoided) {
    for (uint32_t i = 0; i < families; i++)
      if ((family[i].queueFlags & wanted) == wanted && !(family[i].queueFlags & avoided)) return i;
    return ~0u;
  };
  draw.family = find(VK_QUEUE_GRAPHICS_BIT | VK_QUEUE_COMPUTE_BIT, 0);
  if (draw.family == ~0u) fail(ISO_ERROR_DEVICE, "The graphics card cannot draw");
  prepare.family = draw.family;
  compute.family = find(VK_QUEUE_COMPUTE_BIT, VK_QUEUE_GRAPHICS_BIT);
  if (compute.family == ~0u) compute.family = draw.family;

  std::vector<VkDeviceQueueCreateInfo> queues;
  const uint32_t drawing = std::min(family[draw.family].queueCount, compute.family == draw.family ? 3u : 2u);
  VkDeviceQueueCreateInfo queue{VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO};
  queue.queueFamilyIndex = draw.family;
  queue.queueCount = drawing;
  queue.pQueuePriorities = priorities;
  queues.push_back(queue);
  if (compute.family != draw.family) {
    queue.queueFamilyIndex = compute.family;
    queue.queueCount = 1;
    queue.pQueuePriorities = priorities + 1;
    queues.push_back(queue);
  }

  std::vector<const char*> extensions;
  if (options.window) extensions.push_back(VK_KHR_SWAPCHAIN_EXTENSION_NAME);
  // A driver layered on another API must be told that we know it is one.
  if (has("VK_KHR_portability_subset")) extensions.push_back("VK_KHR_portability_subset");
  if (has_rays) {
    extensions.push_back(VK_KHR_RAY_QUERY_EXTENSION_NAME);
    extensions.push_back(VK_KHR_ACCELERATION_STRUCTURE_EXTENSION_NAME);
    extensions.push_back(VK_KHR_DEFERRED_HOST_OPERATIONS_EXTENSION_NAME);
    extensions.push_back(VK_EXT_OPACITY_MICROMAP_EXTENSION_NAME);
  }

  VkDeviceCreateInfo info{VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO};
  info.pNext = &features;
  info.queueCreateInfoCount = uint32_t(queues.size());
  info.pQueueCreateInfos = queues.data();
  info.enabledExtensionCount = uint32_t(extensions.size());
  info.ppEnabledExtensionNames = extensions.data();
  check(vkCreateDevice(physical, &info, nullptr, &handle), "Opening the graphics card");
  vk::loadDevice(handle);

  vkGetDeviceQueue(handle, draw.family, 0, &draw.handle);
  vkGetDeviceQueue(handle, draw.family, std::min(1u, drawing - 1), &prepare.handle);
  const bool apart = compute.family != draw.family;
  vkGetDeviceQueue(handle, compute.family, apart ? 0 : std::min(2u, drawing - 1), &compute.handle);
  for (Queue* item : {&draw, &prepare, &compute}) {
    VkSemaphoreTypeCreateInfo type{VK_STRUCTURE_TYPE_SEMAPHORE_TYPE_CREATE_INFO};
    type.semaphoreType = VK_SEMAPHORE_TYPE_TIMELINE;
    VkSemaphoreCreateInfo semaphore{VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO};
    semaphore.pNext = &type;
    check(vkCreateSemaphore(handle, &semaphore, nullptr, &item->timeline), "Making a semaphore");
  }
  const VkPipelineCacheCreateInfo cached{VK_STRUCTURE_TYPE_PIPELINE_CACHE_CREATE_INFO};
  check(vkCreatePipelineCache(handle, &cached, nullptr, &cache), "Making a cache for shaders");

  if (has_rays) {
    VkPhysicalDeviceAccelerationStructurePropertiesKHR limits{
        VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ACCELERATION_STRUCTURE_PROPERTIES_KHR};
    VkPhysicalDeviceProperties2 properties{VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2};
    properties.pNext = &limits;
    vkGetPhysicalDeviceProperties2(physical, &properties);
    scratch_alignment = limits.minAccelerationStructureScratchOffsetAlignment;
  }
}

void Device::createSamplers() {
  const auto make = [&](VkSamplerAddressMode mode, float anisotropy) {
    VkSamplerCreateInfo info{VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO};
    info.magFilter = info.minFilter = VK_FILTER_LINEAR;
    info.mipmapMode = VK_SAMPLER_MIPMAP_MODE_LINEAR;
    info.addressModeU = info.addressModeV = info.addressModeW = mode;
    info.anisotropyEnable = anisotropy > 1;
    info.maxAnisotropy = anisotropy;
    info.maxLod = VK_LOD_CLAMP_NONE;
    VkSampler sampler = nullptr;
    check(vkCreateSampler(handle, &info, nullptr, &sampler), "Making a sampler");
    return sampler;
  };
  samplers.repeat = make(VK_SAMPLER_ADDRESS_MODE_REPEAT, 1);
  samplers.clamp = make(VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE, 1);
  samplers.capture = make(VK_SAMPLER_ADDRESS_MODE_REPEAT, 8);
}

// --- Memory -----------------------------------------------------------------

constexpr VkDeviceSize block_size = 128ull << 20;
constexpr VkDeviceSize alone_size = 32ull << 20;  // from here on things get memory of their own

VkDeviceMemory Device::take(VkDeviceSize size, uint32_t type, std::byte*& mapped) {
  VkMemoryAllocateFlagsInfo flags{VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_FLAGS_INFO};
  flags.flags = VK_MEMORY_ALLOCATE_DEVICE_ADDRESS_BIT;
  VkMemoryAllocateInfo info{VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO};
  info.pNext = &flags;
  info.allocationSize = size;
  info.memoryTypeIndex = type;
  VkDeviceMemory memory = nullptr;
  check(vkAllocateMemory(handle, &info, nullptr, &memory), "Taking graphics memory");
  if (memory_types_.memoryTypes[type].propertyFlags & VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT) {
    void* address = nullptr;
    check(vkMapMemory(handle, memory, 0, VK_WHOLE_SIZE, 0, &address), "Reaching graphics memory");
    mapped = static_cast<std::byte*>(address);
  }
  memory_used += size;
  return memory;
}

// Small things share large blocks, in which the first gap that is wide enough is taken. Images and
// buffers never share one, because some cards want distance between them.
Memory Device::allocate(const VkMemoryRequirements& needs, VkMemoryPropertyFlags wanted,
                        VkMemoryPropertyFlags avoided, bool linear) {
  uint32_t type = ~0u;
  for (const VkMemoryPropertyFlags spurned : {avoided, VkMemoryPropertyFlags(0)})
    for (uint32_t i = 0; type == ~0u && i < memory_types_.memoryTypeCount; i++) {
      const auto flags = memory_types_.memoryTypes[i].propertyFlags;
      if ((needs.memoryTypeBits >> i & 1) && (flags & wanted) == wanted && !(flags & spurned)) type = i;
    }
  if (type == ~0u) fail(ISO_ERROR_MEMORY, "The graphics card has no memory of the kind that is needed");

  Memory memory;
  memory.type = type * 2 + linear;
  memory.size = needs.size;
  if (needs.size >= alone_size) {
    memory.block = Memory::alone;
    memory.handle = take(needs.size, type, memory.mapped);
    return memory;
  }
  std::lock_guard lock(memory_mutex_);
  auto& blocks = blocks_[memory.type];
  for (uint32_t b = 0;; b++) {
    if (b == blocks.size()) blocks.emplace_back();
    Block& block = blocks[b];
    if (!block.handle) {
      block.handle = take(block_size, type, block.mapped);
      block.free = {{0, block_size}};
    }
    for (auto gap = block.free.begin(); gap != block.free.end(); ++gap) {
      const auto [start, length] = *gap;
      const VkDeviceSize offset = alignUp(start, needs.alignment);
      const VkDeviceSize end = offset + needs.size;
      if (end > start + length) continue;
      block.free.erase(gap);
      if (offset > start) block.free[start] = offset - start;
      if (start + length > end) block.free[end] = start + length - end;
      memory.handle = block.handle;
      memory.offset = offset;
      memory.block = b;
      memory.mapped = block.mapped ? block.mapped + offset : nullptr;
      return memory;
    }
  }
}

void Device::release(const Memory& memory) {
  if (!memory.handle) return;
  if (memory.block == Memory::alone) {
    vkFreeMemory(handle, memory.handle, nullptr);
    memory_used -= memory.size;
    return;
  }
  std::lock_guard lock(memory_mutex_);
  Block& block = blocks_[memory.type][memory.block];
  auto& free = block.free;
  VkDeviceSize start = memory.offset, end = memory.offset + memory.size;
  auto next = free.upper_bound(start);
  if (next != free.end() && next->first == end) {
    end += next->second;
    next = free.erase(next);
  }
  if (next != free.begin()) {
    const auto before = std::prev(next);
    if (before->first + before->second == start) {
      start = before->first;
      free.erase(before);
    }
  }
  free[start] = end - start;
  if (end - start < block_size) return;
  // Nothing is left in this block, so others may have it.
  vkFreeMemory(handle, block.handle, nullptr);
  memory_used -= block_size;
  block = {};
}

Buffer Device::buffer(VkDeviceSize size, Place place, VkBufferUsageFlags extra) {
  Buffer buffer;
  buffer.device_ = this;
  buffer.size = std::max<VkDeviceSize>(size, 16);
  // Plants are prepared on one queue and drawn on another, so everything belongs to all of them.
  const uint32_t families[] = {draw.family, compute.family};
  const bool several = draw.family != compute.family;
  VkBufferCreateInfo info{VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO};
  info.size = buffer.size;
  info.usage = VK_BUFFER_USAGE_STORAGE_BUFFER_BIT | VK_BUFFER_USAGE_TRANSFER_SRC_BIT |
               VK_BUFFER_USAGE_TRANSFER_DST_BIT | VK_BUFFER_USAGE_SHADER_DEVICE_ADDRESS_BIT |
               VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT | VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT |
               VK_BUFFER_USAGE_VERTEX_BUFFER_BIT | VK_BUFFER_USAGE_INDEX_BUFFER_BIT | extra;
  info.sharingMode = several ? VK_SHARING_MODE_CONCURRENT : VK_SHARING_MODE_EXCLUSIVE;
  info.queueFamilyIndexCount = several ? 2u : 0u;
  info.pQueueFamilyIndices = families;
  check(vkCreateBuffer(handle, &info, nullptr, &buffer.handle), "Making a buffer");
  VkMemoryRequirements needs;
  vkGetBufferMemoryRequirements(handle, buffer.handle, &needs);
  needs.alignment = std::max<VkDeviceSize>(needs.alignment, 256);
  constexpr auto local = VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT;
  constexpr auto seen = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
  constexpr auto cached = VK_MEMORY_PROPERTY_HOST_CACHED_BIT;
  switch (place) {
    case Place::card: buffer.memory = allocate(needs, local, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT, true); break;
    case Place::shared: buffer.memory = allocate(needs, seen | local, cached, true); break;
    case Place::back: buffer.memory = allocate(needs, seen | cached, 0, true); break;
  }
  check(vkBindBufferMemory(handle, buffer.handle, buffer.memory.handle, buffer.memory.offset), "Placing a buffer");
  VkBufferDeviceAddressInfo where{VK_STRUCTURE_TYPE_BUFFER_DEVICE_ADDRESS_INFO};
  where.buffer = buffer.handle;
  buffer.address = vkGetBufferDeviceAddress(handle, &where);
  return buffer;
}

Image Device::image(const ImageDesc& desc) {
  Image image;
  image.device_ = this;
  image.desc = desc;
  if (desc.format == VK_FORMAT_D32_SFLOAT) image.aspect = VK_IMAGE_ASPECT_DEPTH_BIT;
  const uint32_t families[] = {draw.family, compute.family};
  const bool several = draw.family != compute.family;
  VkImageCreateInfo info{VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO};
  info.imageType = desc.depth > 1 ? VK_IMAGE_TYPE_3D : VK_IMAGE_TYPE_2D;
  info.format = desc.format;
  info.extent = {desc.width, desc.height, desc.depth};
  info.mipLevels = desc.mips;
  info.arrayLayers = desc.layers;
  info.samples = VK_SAMPLE_COUNT_1_BIT;
  info.tiling = VK_IMAGE_TILING_OPTIMAL;
  info.usage = desc.usage | VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT;
  info.sharingMode = several ? VK_SHARING_MODE_CONCURRENT : VK_SHARING_MODE_EXCLUSIVE;
  info.queueFamilyIndexCount = several ? 2u : 0u;
  info.pQueueFamilyIndices = families;
  check(vkCreateImage(handle, &info, nullptr, &image.handle), "Making an image");
  VkMemoryRequirements needs;
  vkGetImageMemoryRequirements(handle, image.handle, &needs);
  image.memory_ = allocate(needs, VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT, false);
  check(vkBindImageMemory(handle, image.handle, image.memory_.handle, image.memory_.offset), "Placing an image");
  image.view = image.part(0, desc.layers, 0, desc.mips, true);
  return image;
}

VkImageView Image::part(uint32_t layer, uint32_t layers, uint32_t mip, uint32_t mips, bool array) const {
  const uint64_t key = uint64_t(layer) << 40 | uint64_t(layers) << 24 | uint64_t(mip) << 12 | mips << 1 | uint64_t(array);
  VkImageView& found = parts_[key];
  if (found) return found;
  const bool list = array && (desc.array || desc.layers > 1);
  VkImageViewCreateInfo info{VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO};
  info.image = handle;
  info.viewType = desc.depth > 1 ? VK_IMAGE_VIEW_TYPE_3D : list ? VK_IMAGE_VIEW_TYPE_2D_ARRAY : VK_IMAGE_VIEW_TYPE_2D;
  info.format = desc.format;
  info.subresourceRange = {aspect, mip, mips, layer, layers};
  check(vkCreateImageView(device_->handle, &info, nullptr, &found), "Making a view of an image");
  return found;
}

Buffer::~Buffer() {
  if (!handle) return;
  const auto free = [device = device_, buffer = handle, memory = memory] {
    vkDestroyBuffer(device->handle, buffer, nullptr);
    device->release(memory);
  };
  if (at_once) free();
  else device_->afterUse(free);
}

void Buffer::swap(Buffer& other) noexcept {
  std::swap(handle, other.handle);
  std::swap(address, other.address);
  std::swap(size, other.size);
  std::swap(memory, other.memory);
  std::swap(at_once, other.at_once);
  std::swap(device_, other.device_);
}

Image::~Image() {
  if (!handle) return;
  const auto free = [device = device_, image = handle, memory = memory_, parts = std::move(parts_)] {
    for (auto& [key, view] : parts) vkDestroyImageView(device->handle, view, nullptr);
    vkDestroyImage(device->handle, image, nullptr);
    device->release(memory);
  };
  if (at_once) free();
  else device_->afterUse(free);
}

void Image::swap(Image& other) noexcept {
  std::swap(handle, other.handle);
  std::swap(view, other.view);
  std::swap(desc, other.desc);
  std::swap(aspect, other.aspect);
  std::swap(at_once, other.at_once);
  std::swap(memory_, other.memory_);
  std::swap(parts_, other.parts_);
  std::swap(device_, other.device_);
}

// --- Queues -----------------------------------------------------------------

uint64_t Device::submit(Queue& queue, VkCommandBuffer commands, std::span<const VkSemaphoreSubmitInfo> waits,
                        std::span<const VkSemaphoreSubmitInfo> signals) {
  std::lock_guard lock(queue.mutex);
  std::vector<VkSemaphoreSubmitInfo> all(signals.begin(), signals.end());
  VkSemaphoreSubmitInfo done{VK_STRUCTURE_TYPE_SEMAPHORE_SUBMIT_INFO};
  done.semaphore = queue.timeline;
  done.value = queue.submitted + 1;
  done.stageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT;
  all.push_back(done);
  VkCommandBufferSubmitInfo buffer{VK_STRUCTURE_TYPE_COMMAND_BUFFER_SUBMIT_INFO};
  buffer.commandBuffer = commands;
  VkSubmitInfo2 info{VK_STRUCTURE_TYPE_SUBMIT_INFO_2};
  info.waitSemaphoreInfoCount = uint32_t(waits.size());
  info.pWaitSemaphoreInfos = waits.data();
  info.commandBufferInfoCount = 1;
  info.pCommandBufferInfos = &buffer;
  info.signalSemaphoreInfoCount = uint32_t(all.size());
  info.pSignalSemaphoreInfos = all.data();
  check(vkQueueSubmit2(queue.handle, 1, &info, nullptr), "Sending work to the graphics card");
  return ++queue.submitted;
}

bool Device::isDone(const Queue& queue, uint64_t batch) const {
  uint64_t value = 0;
  check(vkGetSemaphoreCounterValue(handle, queue.timeline, &value), "Asking the graphics card");
  return value >= batch;
}

void Device::wait(const Queue& queue, uint64_t batch) const {
  VkSemaphoreWaitInfo info{VK_STRUCTURE_TYPE_SEMAPHORE_WAIT_INFO};
  info.semaphoreCount = 1;
  info.pSemaphores = &queue.timeline;
  info.pValues = &batch;
  const VkResult result = vkWaitSemaphores(handle, &info, 10'000'000'000ull);
  if (result == VK_TIMEOUT) fail(ISO_ERROR_DEVICE, "The graphics card has not answered for ten seconds");
  check(result, "Waiting for the graphics card");
}

void Device::afterUse(std::function<void()> release) {
  std::lock_guard lock(waiting_mutex_);
  // The commands of the frame that is being recorded may still use it, hence one more.
  waiting_.push_back({draw.submitted + 1, prepare.submitted, compute.submitted, std::move(release)});
}

void Device::collect() {
  std::vector<Waiting> done;
  {
    std::lock_guard lock(waiting_mutex_);
    const auto split = std::stable_partition(waiting_.begin(), waiting_.end(), [&](const Waiting& item) {
      return !isDone(draw, item.draw) || !isDone(prepare, item.prepare) || !isDone(compute, item.compute);
    });
    done.assign(std::make_move_iterator(split), std::make_move_iterator(waiting_.end()));
    waiting_.erase(split, waiting_.end());
  }
  for (auto& item : done) item.release();
}

void Device::finish() {
  vkDeviceWaitIdle(handle);
  std::vector<Waiting> rest;
  {
    std::lock_guard lock(waiting_mutex_);
    rest.swap(waiting_);
  }
  for (auto& item : rest) item.release();
}

}  // namespace iso
