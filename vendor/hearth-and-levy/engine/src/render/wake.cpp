#include "render/wake.hpp"

#include "all.hpp"

namespace iso {

using namespace gpu;

namespace {

constexpr double longest_step = 1.0 / 60;  // seconds. Waves would leap over cells in longer ones
constexpr double quiet = 90;  // seconds without any mark after which everything has settled and dried
constexpr double cell_metres = 0.04;
constexpr int elsewhere = -(1 << 20);  // cells

}  // namespace

Wake::Wake(Device& device, Frames& frames)
    : device_(device), frames_(frames), program_(device, wakeMain_spirv), corner_{elsewhere, elsewhere}, quiet_(quiet) {
  for (Image& texture : textures_)
    texture = device.image({.format = VK_FORMAT_R16G16B16A16_SFLOAT,
                            .width = WAKE_CELLS,
                            .height = WAKE_CELLS,
                            .usage = VK_IMAGE_USAGE_STORAGE_BIT});
  frames.commands().ready({&textures_[0], &textures_[1]});
  for (auto& pair : steps_)
    for (Buffer& step : pair) step = device.buffer(sizeof(WakeStep), Place::shared);
}

Float4 Wake::view() const {
  return {float(corner_.x * cell_metres), float(corner_.y * cell_metres), float(cell_metres * WAKE_CELLS),
          quiet_ < quiet ? 1.0f : 0.0f};
}

void Wake::mark(std::array<double, 2> place, const Event& event) {
  const auto from = event.from.value_or(place);
  if (marks_.size() < WAKE_MARKS)
    marks_.push_back({{float(place[0]), float(place[1])},
                      {float(from[0]), float(from[1])},
                      float(event.radius),
                      float(event.push),
                      float(event.splash),
                      float(event.wet)});
  quiet_ = 0;
}

void Wake::update(Commands& commands, const Land& land, std::array<double, 2> middle, double seconds) {
  quiet_ += seconds;
  if (quiet_ > quiet || seconds <= 0) return;
  const Int2 before = corner_;
  corner_ = {int(roundUp(middle[0] / cell_metres)) - WAKE_CELLS / 2,
             int(roundUp(middle[1] / cell_metres)) - WAKE_CELLS / 2};
  const int rounds = std::min(3, int(std::ceil(seconds / (2 * longest_step))));  // of two steps, so that it ends in the first texture
  const auto& steps = steps_[frames_.turn()];
  for (int i = 0; i < 2 * rounds; i++) {
    // Only the first step knows the marks and the old corner.
    if (i < 2) {
      WakeStep step{corner_, i ? corner_ : before, float(seconds / (2 * rounds)), i ? 0 : uint32_t(marks_.size()), {}, {}};
      if (!i) std::ranges::copy(marks_, step.list);
      steps[i].map<WakeStep>()[0] = step;
    }
    const Buffer& step = steps[i == 0 ? 0 : 1];
    commands.use(program_, {step, land.info, land.heights, device_.samplers.repeat, textures_[i % 2], textures_[1 - i % 2]});
    commands.dispatch(WAKE_CELLS / 8, WAKE_CELLS / 8);
    commands.sync();
  }
  marks_.clear();
}

}  // namespace iso
