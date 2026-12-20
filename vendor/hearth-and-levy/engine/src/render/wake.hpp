// The water and the ground close to the hero, on a grid that moves along. Waves run over it from
// whatever moves in the water, and the ground keeps drops and footprints until they dry. See wake.slang.
#pragma once
#include "render/land.hpp"
#include "render/shared.hpp"

namespace iso {

class Wake {
 public:
  Wake(Device& device, Frames& frames);

  // Something that happened at a place: `push` is how high a body that came `from` elsewhere lifts the
  // water, `splash` a sudden blow in metres per second, `wet` what falls on dry ground, from 0 to 1.
  struct Event {
    double radius;
    std::optional<std::array<double, 2>> from = {};
    double push = 0, splash = 0, wet = 0;
  };
  void mark(std::array<double, 2> place, const Event& event);

  // Moves everything on. `middle` is the place to be around.
  void update(Commands& commands, const Land& land, std::array<double, 2> middle, double seconds);

  // Its corner and width in metres, and whether there is anything to see.
  Float4 view() const;
  const Image& texture() const { return textures_[0]; }

 private:
  Device& device_;
  Frames& frames_;
  Program program_;
  std::array<Image, 2> textures_;
  std::array<std::array<Buffer, 2>, Frames::count> steps_;
  std::vector<gpu::Mark> marks_;
  Int2 corner_;  // of the grid, in cells
  double quiet_;  // seconds since the last mark
};

}  // namespace iso
