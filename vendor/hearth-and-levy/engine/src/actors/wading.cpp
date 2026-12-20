#include "actors/wading.hpp"

namespace iso {

namespace {

constexpr double band_metres = 0.22;  // of the standing body that each band covers
constexpr double soaks = 5;           // of full wetness per second while under water
constexpr double holds = 0.6;         // share of the water that cloth keeps. The rest runs down and drips off
constexpr double runs_down = 0.55;    // of what is too much, per second
constexpr double creeps_up = 0.2;     // between neighbours, per second
constexpr double dries = 1.0 / 75;    // per second, standing still
constexpr double drips = 130;         // drops for all the water in one band
constexpr double step_height = 0.135; // metres of the ankle above the ground while a foot is down
constexpr double print_radius = 0.085, print_takes = 0.05;  // metres, and the wetness each footprint takes along
constexpr double splash_speed = 0.9;  // metres per second at which a foot has to come down to splash
constexpr double shoulders = 1.52;    // metres

struct Crossing {
  double x, z;
  bool is_trunk;
};

// Where a leg comes out of the water, or the trunk if it reaches that high.
std::optional<Crossing> crossing(const WetJoints& joints, size_t side, double level) {
  const Vec3 &hip = joints.thigh[side], &knee = joints.shin[side], &foot = joints.foot[side];
  if (level < foot.y) return {};
  if (level >= hip.y - 0.08) return Crossing{hip.x, hip.z, true};
  const auto& [low, high] = level < knee.y ? std::tie(foot, knee) : std::tie(knee, hip);
  const double share = clamp((level - low.y) / std::max(0.01, high.y - low.y));
  return Crossing{mix(low.x, high.x, share), mix(low.z, high.z, share), false};
}

}  // namespace

double Soak::at(double height) const {
  const double band = clamp(height / band_metres - 0.5, 0, bands - 1);
  const int low = int(band);
  return mix(wet[size_t(low)], wet[size_t(std::min(bands - 1, low + 1))], band - low);
}

int Soak::update(double seconds, double now_deep, double speed, double immersed) {
  depth = now_deep;
  double lost = 0;
  for (size_t i = 0; i < bands; i++) {
    const double under = clamp(immersed / band_metres - double(i));
    if (under > 0) wet[i] += (std::max(wet[i], under) - wet[i]) * std::min(1.0, soaks * seconds);
    if (under == 1) continue;
    const double spare = std::max(0.0, wet[i] - holds) * std::min(1.0, runs_down * seconds);
    wet[i] -= spare;
    if (i && immersed < double(i) * band_metres) wet[i - 1] = std::min(1.0, wet[i - 1] + spare * 0.5);
    lost += i ? spare * 0.5 : spare;
    const double above = i + 1 < bands ? wet[i] - wet[i + 1] : 0;
    if (above > 0.3) wet[i + 1] += (above - 0.3) * creeps_up * seconds;
    wet[i] = std::max(0.0, wet[i] - dries * (1 + 0.25 * speed) * seconds);
  }
  drip_ += lost * drips;
  const double drops = std::floor(drip_);
  drip_ -= drops;
  return int(drops);
}

void Wading::follow(Track& track, Soak& soak, Vec3 position, const WetJoints& joints, double afloat, double hem,
                    double time) {
  const Track before = std::exchange(track, {time, position, joints});
  const double seconds = time - before.time;
  const Vec3 moved = position - before.position;
  if (!(seconds > 0 && seconds < 0.25) || std::hypot(moved.x, moved.z) > 1.5) return;
  const double level = land_.height(position.x, position.z);
  const double depth = std::max(0.0, level - position.y);
  const Vec3 velocity = moved * (1 / seconds);
  // Bands follow rest-pose vertices. Wet the shoulders as the chest goes
  // under, keeping the actual water depth for refraction.
  const double immersed = depth + (shoulders - depth) * afloat;
  const int count = soak.update(seconds, depth, std::hypot(velocity.x, velocity.z), immersed);
  if (depth > 0.03) stir(joints, before.joints, level, seconds, time, afloat);
  else if (soak.at(0) > 0.04) printFeet(soak, joints, before.joints);
  for (int i = 0; i < count; i++) drip(soak, position, joints, hem, velocity, time);
  for (const auto& [place, size, until, speed] : drops_.landed(time))
    wake_.mark(place, {.radius = random(0.04, 0.055) + size, .splash = -0.03 * speed, .wet = 0.8});
}

// Waves from legs, and from the trunk where it is deep enough.
void Wading::stir(const WetJoints& now, const WetJoints& before, double level, double seconds, double time,
                  double afloat) {
  for (size_t side = 0; side < 2; side++) {
    if (afloat > 0) {
      const Vec3 &hand = now.hand[side], &last = before.hand[side];
      const double surface = std::max(0.0, 1 - std::abs(hand.y - level) / 0.3);
      if (surface > 0)
        wake_.mark({hand.x, hand.z}, {.radius = 0.115, .from = {{last.x, last.z}}, .push = 0.05 * surface * afloat});
    }
    const auto here = crossing(now, side, level), was = crossing(before, side, level);
    if (here && was)
      wake_.mark({here->x, here->z}, {.radius = here->is_trunk ? 0.24 : 0.1,
                                      .from = {{was->x, was->z}},
                                      .push = here->is_trunk ? 0.04 : 0.035});
    const Vec3 &foot = now.foot[side], &last = before.foot[side];
    const double down = (last.y - foot.y) / seconds;
    if (last.y <= level || foot.y > level || down <= splash_speed) continue;
    wake_.mark({foot.x, foot.z}, {.radius = 0.12, .splash = -0.5 * std::min(3.0, down)});
    for (int i = 0; i < 9; i++) {
      const double turn = random(0, 2 * pi), out = random(0.3, 1.1);
      const Vec3 start{foot.x + std::sin(turn) * 0.09, level, foot.z + std::cos(turn) * 0.09};
      const Vec3 speed{std::sin(turn) * out, random(0.8, 2.1) * std::min(1.3, down / 1.5), std::cos(turn) * out};
      drops_.fling(start, speed, level, time, random(0.004, 0.011));
    }
  }
}

// A foot that comes down leaves a print and takes a little water along.
void Wading::printFeet(Soak& soak, const WetJoints& now, const WetJoints& before) {
  for (size_t side = 0; side < 2; side++) {
    const Vec3 &foot = now.foot[side], &toe = now.toe[side];
    const double ground = land_.groundHeight(foot.x, foot.z);
    if (foot.y - ground > step_height || before.foot[side].y - ground <= step_height) continue;
    const double wet = std::min(0.85, soak.at(0) * 1.3);
    wake_.mark({foot.x, foot.z}, {.radius = print_radius * 0.8, .wet = wet});
    wake_.mark({toe.x, toe.z}, {.radius = print_radius, .wet = wet});
    soak.wet[0] = std::max(0.0, soak.wet[0] - print_takes);
  }
}

// From the hem of the clothes mostly, or from a hand.
void Wading::drip(const Soak& soak, Vec3 position, const WetJoints& joints, double hem, Vec3 velocity, double time) {
  Vec3 start;
  if (soak.at(0.8) > 0.2 && random(0, 1) < 0.25) start = joints.hand[random(0, 1) < 0.5 ? 0 : 1];
  else {
    const double turn = random(0, 2 * pi);
    const bool from_hem = soak.at(hem) > 0.1;
    const double out = from_hem ? 0.2 : 0.09;
    start = position + Vec3{std::sin(turn) * out, from_hem ? hem : 0.2, std::cos(turn) * out};
  }
  const Vec3 speed{velocity.x * 0.7 + random(-0.1, 0.1), 0, velocity.z * 0.7 + random(-0.1, 0.1)};
  drops_.fling(start, speed, land_.height(start.x, start.z), time, random(0.0045, 0.0075));
}

}  // namespace iso
