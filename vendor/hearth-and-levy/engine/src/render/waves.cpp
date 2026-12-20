#include "render/waves.hpp"

#include "all.hpp"
#include "render/shared.hpp"

namespace iso {

using namespace gpu;

namespace {

constexpr double lengths[2][2] = {{0.55, 6.5}, {0.1, 0.6}};  // metres from crest to crest
constexpr double share[2] = {0.45, 0.55};                    // of the steepness that each tile carries
constexpr double spread = 1.25;                              // radians to either side of the wind
constexpr double tile_metres[2] = {21, 5.3};
constexpr uint32_t moving_layers = 2;                        // the third holds clouds
constexpr uint32_t levels = 9;
static_assert(WAVE_TEXELS == 1 << (levels - 1));

// Waves of every length carry about the same steepness. Directions and phases are drawn by lot, so no
// pattern can form, and every wave fits its tile a whole number of times. The steepness of all waves
// together is one.
std::vector<Wave> spectrum() {
  uint32_t state = 20261217;
  const auto random = [&] {
    state = state * 1664525u + 1013904223u;
    return state / 4294967296.0;
  };
  std::vector<Wave> all;
  for (int tile = 0; tile < 2; tile++) {
    const auto [shortest, longest] = lengths[tile];
    std::array<std::array<double, 4>, WAVES> rows;
    double total = 0;
    for (uint32_t i = 0; i < WAVES; i++) {
      const double length = shortest * std::pow(longest / shortest, (i + random()) / WAVES);
      double lean = -1.5;  // most run with the wind
      for (int n = 0; n < 3; n++) lean += random();
      const double turn = 0.64 + lean * spread;
      const double u = roundUp(std::cos(turn) * tile_metres[tile] / length);
      const double v = roundUp(std::sin(turn) * tile_metres[tile] / length);
      const double k = 2 * pi * std::hypot(u, v) / tile_metres[tile];
      const double steepness = k ? 0.4 + random() : 0;
      rows[i] = {u, v, steepness, std::sqrt(9.81 * k + 7.3e-5 * k * k * k)};
      total += steepness * steepness / 2;
    }
    for (const auto& [u, v, steepness, speed] : rows)
      all.push_back({{float(u), float(v)}, float(steepness / std::sqrt(total) * std::sqrt(share[tile])), float(speed)});
  }
  return all;
}

}  // namespace

Waves::Waves(Device& device, Frames& frames)
    : texture(device.image({.format = VK_FORMAT_R16G16B16A16_SFLOAT,
                            .width = WAVE_TEXELS,
                            .height = WAVE_TEXELS,
                            .layers = moving_layers + 1,
                            .mips = levels,
                            .usage = VK_IMAGE_USAGE_STORAGE_BIT})),
      spectrum_(device.buffer(2 * WAVES * sizeof(Wave))),
      frames_(frames),
      add_(device, addWaves_spirv),
      shrink_(device, shrink_spirv),
      clouds_(device, drawClouds_spirv) {
  for (Buffer& time : time_) time = device.buffer(sizeof(float4), Place::shared);
  Commands& commands = frames.commands();
  commands.ready({&texture});
  frames.uploads().write(commands, spectrum_, 0, std::span<const Wave>(spectrum()));
  commands.sync();
  // The clouds only drift, so they are drawn once.
  commands.use(clouds_, {nullptr, nullptr, texture.level(0)});
  commands.dispatch(WAVE_TEXELS / 8, WAVE_TEXELS / 8);
  shrink(commands, moving_layers + 1);
}

void Waves::shrink(Commands& commands, uint32_t layers) {
  for (uint32_t level = 1; level < levels; level++) {
    commands.sync();
    commands.use(shrink_, {nullptr, nullptr, texture.level(level), texture.level(level - 1)});
    const uint32_t groups = std::max(1u, (WAVE_TEXELS >> level) / 8);
    commands.dispatch(groups, groups, layers);
  }
  commands.sync();
}

void Waves::update(Commands& commands, double time) {
  const Buffer& now = time_[frames_.turn()];
  now.map<float>()[0] = float(time);
  commands.use(add_, {now, spectrum_, texture.level(0)});
  commands.dispatch(WAVE_TEXELS / 8, WAVE_TEXELS / 8, moving_layers);
  shrink(commands, moving_layers);
}

}  // namespace iso
