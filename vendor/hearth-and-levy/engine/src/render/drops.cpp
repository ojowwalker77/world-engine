#include "render/drops.hpp"

#include <bit>

#include "all.hpp"

namespace iso {

using namespace gpu;

constexpr double gravity = 9.81;

Drops::Drops(Device& device, Frames& frames, VkFormat format, float margin)
    : frames_(frames),
      program_(device, dropsVertex_spirv, dropsFragment_spirv,
               {.topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP, .colours = {format}, .blend = true},
               {{0, std::bit_cast<uint32_t>(margin)}}),
      buffer_(device.buffer(MAX_DROPS * sizeof(Drop))) {
  frames.commands().fill(buffer_);
}

void Drops::fling(Vec3 place, Vec3 speed, double floor, double time, double size) {
  const double fall = std::max(0.0, place.y - floor);
  const double seconds = (speed.y + std::sqrt(speed.y * speed.y + 2 * gravity * fall)) / gravity;
  const Drop drop{{float(place.x), float(place.y), float(place.z)},
                  float(time),
                  {float(speed.x), float(speed.y), float(speed.z)},
                  float(size)};
  frames_.uploads().write(frames_.commands(), buffer_, next_ * sizeof drop, &drop, sizeof drop);
  next_ = (next_ + 1) % MAX_DROPS;
  falling_.push_back({{place.x + speed.x * seconds, place.z + speed.z * seconds}, size, time + seconds,
                      gravity * seconds - speed.y});
}

std::vector<Drops::Landed> Drops::landed(double time) {
  std::vector<Landed> down;
  std::erase_if(falling_, [&](const Landed& drop) {
    if (drop.until > time) return false;
    down.push_back(drop);
    return true;
  });
  return down;
}

void Drops::draw(Commands& commands, const Buffer& view, const Image& depth) {
  commands.use(program_, {view, buffer_, depth});
  vkCmdDraw(commands.handle, 4, MAX_DROPS, 0, 0);
}

}  // namespace iso
