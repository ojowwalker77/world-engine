// Drops of water in the air. Each one is a throw that the graphics card follows by itself, so they only
// cost something when a new one sets out. See drops.slang.
#pragma once
#include "render/frames.hpp"
#include "render/shared.hpp"

namespace iso {

class Drops {
 public:
  // `margin` is how many pixels wider the traced image is on each side than the one that is drawn to.
  Drops(Device& device, Frames& frames, VkFormat format, float margin);

  struct Landed {
    std::array<double, 2> place;
    double size, until, speed;
  };

  // Lets a drop go at a place with a speed. It lands at the height `floor`.
  void fling(Vec3 place, Vec3 speed, double floor, double time, double size);
  // Those that have landed since the last call.
  std::vector<Landed> landed(double time);

  bool isEmpty() const { return falling_.empty(); }
  void draw(Commands& commands, const Buffer& view, const Image& depth);

 private:
  Frames& frames_;
  Program program_;
  Buffer buffer_;
  uint32_t next_ = 0;
  std::vector<Landed> falling_;  // those that will land, with the time when they do
};

}  // namespace iso
