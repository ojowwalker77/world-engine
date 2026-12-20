// Commands that run on a queue beside the frames. Whoever sends them off waits for them.
#pragma once
#include "vulkan/commands.hpp"

namespace iso {

class Bench {
 public:
  Bench(Device& device, Queue& queue);
  ~Bench();
  Bench(const Bench&) = delete;

  template <typename Work>
  void run(Work&& work) {
    begin();
    work(commands_);
    finish();
  }

 private:
  void begin();
  void finish();

  Device& device_;
  Queue& queue_;
  VkCommandPool pool_ = nullptr;
  Commands commands_;
};

// For things that no frame ever sees. They are freed as soon as their owner drops them.
template <typename Thing>
Thing own(Thing thing) {
  thing.at_once = true;
  return thing;
}

}  // namespace iso
