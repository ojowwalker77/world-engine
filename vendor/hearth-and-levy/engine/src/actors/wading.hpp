// What water does to whoever walks through it. Legs push waves ahead, clothes soak, then they drip,
// leave wet footprints and dry.
#pragma once
#include <random>

#include "render/drops.hpp"
#include "render/wake.hpp"

namespace iso {

// The water in someone's clothes and on their skin.
class Soak {
 public:
  static constexpr int bands = 8;  // of wetness, from the soles up

  double at(double height) const;  // wetness at a height above the soles
  // Returns how many drops fall. `immersed` is how far up the body the water reaches.
  int update(double seconds, double depth, double speed, double immersed);

  std::array<double, bands> wet{};
  double depth = 0;  // metres of water they stand in

 private:
  double drip_ = 0;
};

// The joints that water meets, for the left and the right side.
struct WetJoints {
  std::array<Vec3, 2> thigh, shin, foot, toe, hand;
};

class Wading {
 public:
  // What is remembered about someone from the frame before.
  struct Track {
    double time = -1e9;
    Vec3 position;
    WetJoints joints;
  };

  Wading(const Land& land, Wake& wake, Drops& drops) : land_(land), wake_(wake), drops_(drops) {}

  // Call once per frame for everyone who was posed. `hem` is how high their clothes end.
  void follow(Track& track, Soak& soak, Vec3 position, const WetJoints& joints, double afloat, double hem, double time);

 private:
  void stir(const WetJoints& now, const WetJoints& before, double level, double seconds, double time, double afloat);
  void printFeet(Soak& soak, const WetJoints& now, const WetJoints& before);
  void drip(const Soak& soak, Vec3 position, const WetJoints& joints, double hem, Vec3 velocity, double time);
  double random(double low, double high) { return std::uniform_real_distribution(low, high)(luck_); }

  const Land& land_;
  Wake& wake_;
  Drops& drops_;
  std::minstd_rand luck_{7};
};

}  // namespace iso
