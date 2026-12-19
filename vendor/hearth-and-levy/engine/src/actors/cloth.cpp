#include "actors/cloth.hpp"

namespace iso {

namespace {

// A free end swings as a short pendulum. Fabric stiffness adds a restoring
// force to gravity. The lengths are measured from the last supporting fold.
double frequencyOf(double length, double stiffness) { return std::sqrt(9.81 / length + stiffness); }
const double cape = frequencyOf(0.96, 90);
const double skirt = frequencyOf(0.39, 420);
const double locks = frequencyOf(0.32, 110);

double within(double value, double limit) { return clamp(value, -limit, limit); }

}  // namespace

void Cloth::Spring::step(double target, double frequency, double seconds) {
  // Damped oscillator, semi-implicit Euler. Frequency is in radians/second.
  const double force = frequency * (target - offset) - 1.25 * velocity;
  velocity += seconds * frequency * force;
  offset += seconds * velocity;
}

void Cloth::Sleeve::update(const Matrix& chest, const Matrix& arm, int side, bool starts_over) {
  // Rest elbow on the shared figure, transformed by the upper arm skin matrix.
  const double x = side * 0.371;
  Vec3 relative;
  for (int k = 0; k < 3; k++)
    relative[k] = arm[size_t(k)] * x + arm[size_t(4 + k)] * 1.228 - arm[size_t(8 + k)] * 0.01 + arm[size_t(12 + k)] -
                  chest[size_t(12 + k)];
  const auto along = [&](size_t axis) {
    return relative.x * chest[axis] + relative.y * chest[axis + 1] + relative.z * chest[axis + 2];
  };
  out = within(side * along(0) - 0.24, 0.1);
  forward = within(along(8) + 0.03, 0.2);
  if (starts_over) lag = {forward, 0};
}

void Cloth::update(const Wearer& wearer, double time) {
  const double dt = time - time_;
  const double dx = wearer.position.x - position_.x, dz = wearer.position.z - position_.z;
  const double turn = wearer.heading - heading_;
  time_ = time;
  position_ = wearer.position;
  heading_ = wearer.heading;
  const double farthest = 0.08 + 7 * dt;
  const bool starts_over = !(dt >= 0 && dt <= 0.25) || dx * dx + dz * dz > farthest * farthest;
  if (wearer.chest && wearer.arms[0] && wearer.arms[1]) {
    left_.update(*wearer.chest, *wearer.arms[0], 1, starts_over);
    right_.update(*wearer.chest, *wearer.arms[1], -1, starts_over);
  }
  // The trailing boot can reach the cape before air drag builds up, so every gait has its clearance.
  const double clearance = wearer.walking * 0.15;
  // A swap or teleport can put a new garment in the middle of a stride.
  if (starts_over) {
    shoulder_ = train_ = drag_ = hem_ = swing_ = trail_ = {};
    lift_ = {clearance + wearer.running * 0.38, 0};
    flare_ = {wearer.running * 0.085, 0};
  }
  if (starts_over || dt == 0) return;

  const double speed = std::min(5.0, std::hypot(dx, dz) / dt);
  // Wet cloth is heavy: it swings slowly and clings. Where the water reaches it, it floats up.
  const double heavy = wearer.wetness;
  const double afloat = clamp((wearer.depth - hem_height + 0.05) / 0.25);
  const double loose = 1 - 0.65 * heavy * (1 - afloat);
  const double slow = skirt * (1 - 0.45 * std::max(heavy, afloat));
  const double drift = afloat * std::sin(time * 1.7);
  // The surface lifts a wader's hem. Once horizontal, the flow trails
  // it behind the hips instead of spreading the skirt like a bell.
  const double buoyancy = afloat * (0.075 - 0.065 * wearer.swimming);
  const double sideways = (dx * std::cos(wearer.heading) - dz * std::sin(wearer.heading)) / dt;
  const double yaw = std::atan2(std::sin(turn), std::cos(turn)) / dt;
  const double sway = within(0.023 * yaw - 0.035 * sideways, 0.15);
  const double step = wearer.stride * std::min(speed, 2.0);
  // Limit the substep even on a slow frame. The train follows the upper fold
  // with a delay, while the shorter tunic reacts more quickly to the legs.
  const int steps = int(std::ceil(dt * 90));
  const double h = dt / steps;
  for (int i = 0; i < steps; i++) {
    left_.lag.step(left_.forward, 24, h);
    right_.lag.step(right_.forward, 24, h);
    shoulder_.step(sway + 0.022 * step, 21, h);
    train_.step(shoulder_.offset, cape, h);
    drag_.step(0.064 * speed + 0.021 * std::abs(step), 17, h);
    lift_.step(drag_.offset, cape, h);
    hem_.step((0.14 * sway - 0.009 * step) * loose + 0.02 * drift, slow, h);
    flare_.step((0.005 * speed + 0.009 * std::abs(step)) * loose + buoyancy + 0.012 * drift, slow, h);
    swing_.step(0.42 * sway + 0.018 * step, locks, h);
    trail_.step(0.015 * speed + 0.012 * std::abs(step), locks, h);
  }
  lift_.offset = std::max(clearance + wearer.running * 0.38, lift_.offset);
  // Make room for the driving knee and the recovering heel even during acceleration.
  const double climbing = std::min(1.0, clearance / 0.15) * std::min(1.0, wearer.uphill / 0.45);
  flare_.offset = std::max({wearer.running * 0.085, climbing * 0.08, flare_.offset});
}

void Cloth::write(gpu::ActorTile& tile) const {
  // Metres in local space. Keep the back of the cloak clear of the legs on recoil.
  const auto behind = [](const Spring& spring) { return float(std::max(0.0, spring.offset)); };
  tile.cloak = {float(shoulder_.offset), behind(drag_), float(train_.offset), behind(lift_)};
  tile.hem = {float(hem_.offset), behind(flare_)};
  tile.hair = {float(swing_.offset), behind(trail_)};
  const Float2 left = left_.bend(), right = right_.bend();
  tile.mantle = {left.x, left.y, right.x, right.y};
}

}  // namespace iso
