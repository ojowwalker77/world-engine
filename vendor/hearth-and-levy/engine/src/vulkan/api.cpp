#include "vulkan/api.hpp"

#ifdef _WIN32
#include <windows.h>
#else
#include <dlfcn.h>

#include <cstdlib>
#endif

#include "base/error.hpp"

namespace iso::vk {

void loadGlobal() {
  if (vkGetInstanceProcAddr) return;
#ifdef _WIN32
  const HMODULE driver = LoadLibraryA("vulkan-1.dll");
  if (!driver) fail(ISO_ERROR_DEVICE, "This computer has no Vulkan driver (vulkan-1.dll is missing)");
  vkGetInstanceProcAddr =
      reinterpret_cast<PFN_vkGetInstanceProcAddr>(reinterpret_cast<void*>(GetProcAddress(driver, "vkGetInstanceProcAddr")));
#else
#ifdef __APPLE__
  // The loader from the Vulkan SDK or Homebrew. ISO_VULKAN names another one.
  const char* names[] = {getenv("ISO_VULKAN"), "libvulkan.1.dylib", "/usr/local/lib/libvulkan.1.dylib",
                         "/opt/homebrew/lib/libvulkan.1.dylib", "libMoltenVK.dylib"};
#else
  const char* names[] = {getenv("ISO_VULKAN"), "libvulkan.so.1", "libvulkan.so"};
#endif
  void* driver = nullptr;
  for (const char* name : names)
    if (!driver && name) driver = dlopen(name, RTLD_NOW | RTLD_LOCAL);
  if (!driver) fail(ISO_ERROR_DEVICE, "This computer has no Vulkan loader");
  vkGetInstanceProcAddr = reinterpret_cast<PFN_vkGetInstanceProcAddr>(dlsym(driver, "vkGetInstanceProcAddr"));
#endif
#define LOAD(name) name = reinterpret_cast<PFN_##name>(vkGetInstanceProcAddr(nullptr, #name));
  ISO_VK_GLOBAL(LOAD)
#undef LOAD
}

void loadInstance(VkInstance instance) {
#define LOAD(name) name = reinterpret_cast<PFN_##name>(vkGetInstanceProcAddr(instance, #name));
#define LOAD_NEEDED(name) LOAD(name) if (!name) fail(ISO_ERROR_DEVICE, "The Vulkan driver lacks {}", #name);
  ISO_VK_INSTANCE(LOAD_NEEDED)
  ISO_VK_INSTANCE_OPTIONAL(LOAD)
  ISO_VK_PLATFORM(LOAD)
#undef LOAD_NEEDED
#undef LOAD
}

void loadDevice(VkDevice device) {
#define LOAD(name) name = reinterpret_cast<PFN_##name>(vkGetDeviceProcAddr(device, #name));
#define LOAD_NEEDED(name) LOAD(name) if (!name) fail(ISO_ERROR_DEVICE, "The Vulkan driver lacks {}", #name);
  ISO_VK_DEVICE(LOAD_NEEDED)
  ISO_VK_DEVICE_OPTIONAL(LOAD)
#undef LOAD_NEEDED
#undef LOAD
}

}  // namespace iso::vk
