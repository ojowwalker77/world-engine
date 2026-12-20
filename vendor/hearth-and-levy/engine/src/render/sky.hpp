// A clear sky reduced to a few colours that follow the sun's height.
#pragma once
#include "base/maths.hpp"

namespace iso {

// Radiance is in arbitrary units where the noon sun delivers roughly 12.
struct Sky {
  Vec3 direction;  // toward the sun
  double radius;   // of the sun, radians
  Vec3 sun, zenith, horizon;
  double exposure;
};

Sky skyFor(double elevation, double azimuth);

}  // namespace iso
