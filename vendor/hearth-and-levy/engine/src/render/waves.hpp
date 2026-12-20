// The small waves that wind makes on all water. They are added up once per frame on two square tiles
// that repeat, instead of for every pixel, so there can be many of them. See waves.slang.
#pragma once
#include "render/frames.hpp"

namespace iso {

class Waves {
 public:
  Waves(Device& device, Frames& frames);
  void update(Commands& commands, double time);

  Image texture;

 private:
  void shrink(Commands& commands, uint32_t layers);

  Buffer spectrum_;
  std::array<Buffer, Frames::count> time_;
  Frames& frames_;
  Program add_, shrink_, clouds_;
};

}  // namespace iso
