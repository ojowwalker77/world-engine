#include "render/sky.hpp"

namespace iso {

constexpr double sun_power = 14;
constexpr double sun_radius = 0.0047;
constexpr Vec3 extinction{0.1, 0.17, 0.33};  // per air mass, for red, green and blue

static Vec3 mixed(Vec3 from, Vec3 to, double t) {
  return from + (to - from) * t;
}

Sky skyFor(double elevation, double azimuth) {
  const double sine = std::sin(elevation);
  const double degrees = elevation * 180 / pi;
  const double air_mass = 1 / (std::max(0.0, sine) + 0.15 * std::pow(std::max(0.0, degrees) + 3.885, -1.253));
  const double day = smooth(-0.1, 0.5, sine);
  const double brightness = 0.12 + 0.88 * day;
  const double dusk = smooth(0.45, 0.05, sine);
  // Fade the warm horizon into cool skylight through twilight.
  const double night = smooth(0, -0.2, sine);
  const Vec3 horizon = mixed({0.82, 0.98, 1.2}, {1.25, 0.78, 0.52}, dusk);
  Sky sky;
  sky.direction = {std::sin(azimuth) * std::cos(elevation), sine, std::cos(azimuth) * std::cos(elevation)};
  sky.radius = sun_radius;
  for (int i = 0; i < 3; i++) sky.sun[i] = sun_power * std::exp(-extinction[i] * air_mass) * (1 - night);
  sky.zenith = mixed(Vec3{0.24, 0.47, 1.0} * brightness, {0.036, 0.052, 0.25}, night);
  sky.horizon = mixed(horizon * brightness, {0.072, 0.085, 0.29}, night);
  sky.exposure = 0.95 / (0.3 + 0.7 * day);
  return sky;
}

}  // namespace iso
