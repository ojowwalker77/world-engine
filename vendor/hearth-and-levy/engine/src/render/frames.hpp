// Two frames take turns: while the card draws one, the next is written down. Whoever has something for
// the card between two frames adds it to the one that is being written.
#pragma once
#include "vulkan/commands.hpp"

namespace iso {

class Frames {
 public:
  explicit Frames(Device& device);
  ~Frames();
  Frames(const Frames&) = delete;

  // What the next frame starts with. Waits for the card if it lies two frames behind.
  Commands& commands();
  Uploads& uploads();

  // Sends the frame off and returns the number of its batch.
  uint64_t submit(std::span<const VkSemaphoreSubmitInfo> waits = {}, std::span<const VkSemaphoreSubmitInfo> signals = {});

  // Which of the two is being written. Everything that the processor writes directly exists twice.
  uint32_t turn() const { return turn_; }
  // Names the step that ends here, to find out how long it took. The name has to be a literal.
  void mark(const char* name);
  // Of the last frame that is known to be done.
  const std::vector<iso_timing>& timings() const { return timings_; }
  float gpuMilliseconds() const { return milliseconds_; }

  static constexpr uint32_t count = 2;

 private:
  struct Frame {
    explicit Frame(Device& device) : uploads(device, 4 << 20) {}
    VkCommandPool pool = nullptr;
    Commands commands;
    Uploads uploads;
    VkQueryPool clock = nullptr;
    std::vector<const char*> steps;
    uint64_t batch = 0;
  };
  void begin();
  void readClock(const Frame& frame);

  Device& device_;
  std::array<Frame, count> frames_;
  uint32_t turn_ = 0;
  bool is_open_ = false;
  float milliseconds_ = 0;
  std::vector<iso_timing> timings_;
};

}  // namespace iso
