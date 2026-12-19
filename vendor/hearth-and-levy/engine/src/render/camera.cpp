#include "render/camera.hpp"

namespace iso {

constexpr double depth_step = 64;  // metres

Basis viewBasis(int heading) {
  const double turn = double(heading) / ISO_HEADINGS * 2 * pi;
  const double sine = std::sin(turn), cosine = std::cos(turn);
  // True isometric: 35.26 degrees above the ground.
  static const double elevation = std::atan(std::numbers::sqrt2 / 2);
  static const double rise = std::sin(elevation), run = std::cos(elevation);
  return {{cosine, 0, -sine}, {-sine * rise, run, -cosine * rise}, {sine * run, rise, cosine * run}};
}

static Vec3 placeOf(const double (&target)[3]) {
  return {target[0], target[1], target[2]};
}

Projection project(const iso_camera& camera, double image_height) {
  Projection view;
  view.heading = wrap(camera.heading, ISO_HEADINGS);
  view.basis = viewBasis(view.heading);
  view.target = placeOf(camera.target);
  view.pixels_per_metre = image_height / camera.view_height;
  const double exact[] = {dot(view.target, view.basis.right) * view.pixels_per_metre,
                          dot(view.target, view.basis.up) * view.pixels_per_metre};
  for (int i = 0; i < 2; i++) {
    view.origin[i] = roundUp(exact[i]);
    view.shift[i] = exact[i] - view.origin[i];
  }
  // The depth of the focus moves in steps, because finished pixels remember heights relative to it.
  const double depth = roundUp(dot(view.target, view.basis.to_eye) / depth_step) * depth_step;
  view.focus = view.basis.right * (view.origin[0] / view.pixels_per_metre) +
               view.basis.up * (view.origin[1] / view.pixels_per_metre) + view.basis.to_eye * depth;
  return view;
}

Vec3 snap(const iso_camera& camera, double image_height) {
  const Projection view = project(camera, image_height);
  return view.target - view.basis.right * (view.shift[0] / view.pixels_per_metre) -
         view.basis.up * (view.shift[1] / view.pixels_per_metre);
}

}  // namespace iso
