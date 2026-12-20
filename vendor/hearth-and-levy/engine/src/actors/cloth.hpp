// Simulates a few bends per actor. The vertex shader interpolates between them, so the cost is the same
// for any garment and any zoom.
#pragma once
#include "actors/model.hpp"
#include "render/shared.hpp"

namespace iso {

// What cloth has to know of whoever wears it.
struct Wearer {
  Vec3 position;
  double heading = 0;
  double stride = 0;     // sine of the step that the legs are in
  double walking = 0;    // shares of the gaits in the present motion
  double running = 0;
  double wetness = 0;    // at the hem
  double depth = 0;      // of the water they stand in
  double swimming = 0;
  double uphill = 0;     // slope of the ground under water along their way
  const Matrix* chest = nullptr;  // these three as skinning matrices, or null
  const Matrix* arms[2] = {};
};

class Cloth {
 public:
  void update(const Wearer& wearer, double time);
  void write(gpu::ActorTile& tile) const;

  static constexpr double hem_height = 0.6;  // metres above the soles, where skirts and tunics end

 private:
  struct Spring {
    double offset = 0, velocity = 0;
    void step(double target, double frequency, double seconds);
  };
  // Tracks an elbow in the chest's frame, so that leaning or turning the whole character doesn't pull
  // the mantle. The bound edge trails the sleeve slightly.
  struct Sleeve {
    Spring lag;
    double out = 0, forward = 0;
    void update(const Matrix& chest, const Matrix& arm, int side, bool starts_over);
    Float2 bend() const { return {float(out), float(0.75 * forward + 0.25 * lag.offset)}; }
  };

  Sleeve left_, right_;
  Spring shoulder_, train_, drag_, lift_, hem_, flare_, swing_, trail_;
  Vec3 position_;
  double time_ = -1e9, heading_ = 0;
};

}  // namespace iso
