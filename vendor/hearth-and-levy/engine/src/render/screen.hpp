// Shows finished pictures in a window.
#pragma once
#include "render/frames.hpp"

namespace iso {

class Screen {
 public:
  Screen(Device& device, bool vsync);
  ~Screen();
  Screen(const Screen&) = delete;

  // Adds the copy into the window to the frame, sends the frame off and shows it.
  void show(Frames& frames, const Image& picture);
  void resize() { is_stale_ = true; }

 private:
  void build();
  void clear();

  Device& device_;
  const bool vsync_;
  VkSwapchainKHR chain_ = nullptr;
  VkExtent2D extent_{};
  std::vector<VkImage> images_;
  std::vector<VkSemaphore> drawn_;                    // one for each image
  std::array<VkSemaphore, Frames::count> acquired_{};  // one for each frame on its way
  bool is_stale_ = true;
};

}  // namespace iso
