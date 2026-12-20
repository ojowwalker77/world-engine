// A fixed-pitch orthographic camera. The path tracer only ever sees it on whole pixels, which lets it
// keep its samples while scrolling. What is left of a pixel moves the finished image, see final.slang.
#pragma once
#include "base/maths.hpp"
#include "iso/iso.h"

namespace iso {

struct Basis {
  Vec3 right, up, to_eye;
};

Basis viewBasis(int heading);

// What the renderer knows of a camera.
struct Projection {
  Basis basis;
  int heading = 0;
  double pixels_per_metre = 1;
  std::array<double, 2> origin{};  // the screen centre in whole world-pixels
  std::array<double, 2> shift{};   // what is missing to the exact one
  Vec3 focus, target;
};

Projection project(const iso_camera& camera, double image_height);

// The nearest place to look at from which the image needs no shift and is as sharp as it can be.
Vec3 snap(const iso_camera& camera, double image_height);

}  // namespace iso
