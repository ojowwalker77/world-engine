// Prepares species in the background: every plant is drawn from all eight headings of the camera and
// packed into tiles, see tile.slang. This happens on queues of its own, so that frames go on meanwhile.
#pragma once
#include <condition_variable>
#include <deque>
#include <optional>
#include <thread>

#include "base/jobs.hpp"
#include "render/structures.hpp"
#include "world/voxelize.hpp"

namespace iso {

inline constexpr double texels_per_metre = 96;  // of a usual card

struct Card {
  Buffer tiles;
  Float4 rect;  // metres: left, bottom, right, top
  float depth_radius = 0, texels_per_metre = 0;
};

struct SpeciesSource {
  std::string name;
  std::vector<Part> parts;
  bool follows_ground = false, light = false, perspective_only = false;
  double close_density = 0;
};

// A species that is ready for the world.
struct Prepared {
  uint32_t number = 0;
  std::string name, error;
  Card card, close;  // the second only if it was asked for
  std::optional<Brick> brick;  // one of these two, if rays meet it at all
  std::optional<RayBody> body;
  float reach = 0, height = 0;  // metres from its foot
  bool follows_ground = false, perspective_only = false;
};

class Baker {
 public:
  Baker(Device& device, Jobs& jobs);
  ~Baker();

  void add(uint32_t number, SpeciesSource source);
  // Those that were finished since the last call.
  std::vector<Prepared> collect();

 private:
  struct Job;
  struct Workshop;
  void run();
  void prepare(const std::shared_ptr<Job>& job);
  Card bake(Workshop& workshop, const Job& job, double density);

  Device& device_;
  Jobs& jobs_;
  std::mutex mutex_;
  std::condition_variable wake_;
  std::deque<std::shared_ptr<Job>> waiting_;
  std::vector<Prepared> done_;
  bool ends_ = false;
  std::thread thread_;
};

}  // namespace iso
