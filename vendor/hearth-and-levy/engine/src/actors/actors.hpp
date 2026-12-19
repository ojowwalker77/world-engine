// Characters as live impostors. Every frame each one is drawn into a small tile of its own, lit
// there, and laid over the finished world. The world never has to relight because someone moves.
#pragma once
#include "actors/cloth.hpp"
#include "actors/wading.hpp"

namespace iso {

struct Outfit {
  Buffer vertices, indices;
  uint32_t count = 0;
  gpu::Look look;
  double hem = 1;  // how high it ends, if it is cloth that swings
  bool swings = false;
};

// Something that stands in the world. Those without a skeleton are things, placed by their mounts.
struct Actor {
  std::shared_ptr<const Skeleton> skeleton;
  std::vector<Outfit> outfits;
  Vec3 position;
  double heading = 0;
  iso_build build{1, 1, 1, 1, 1, 1, 1};
  Sizes sizes;
  std::vector<Matrix> joints;  // in the world, see poseJoints
  double stride = 0, walking = 0, running = 0;
  std::optional<Float2> ground_slope;  // for poses in contact with the ground
  double afloat = 0;                   // share of the transition from standing to swimming
  double bed_offset = 0;               // bed height relative to the floating origin
  Float2 bank_slope;                   // of the bed under someone who wades
  bool is_hidden = false;
  Soak soak;
  Cloth cloth;
  Wading::Track track;
};

class Actors {
 public:
  Actors(Device& device, Frames& frames);

  Outfit tailor(const SkinnedMesh& mesh, const gpu::Look& look);

  // Finds out where the tiles of everyone lie, and writes it into the view.
  void update(const Projection& camera, double time, Wading& wading, const std::vector<std::unique_ptr<Actor>>& all,
              gpu::View& view);
  // Draws everyone twice: as the camera sees them, and as the sun does for their shadows.
  void draw(Commands& commands, const Buffer& view);
  // Lights everyone who was drawn. `rays` are the bindings of rays.slang.
  void light(Commands& commands, std::span<const Bound> rays);

  // What present.slang needs to lay the characters over the image.
  Bounds shown() const { return {info_[frames_.turn()], tiles_.colour, tiles_.height, tiles_.sun}; }
  const Actor* first() const { return shown_.empty() ? nullptr : shown_.front(); }

 private:
  struct Tiles {
    Image albedo, normal, depth, sun, colour, height;
  };
  void makeTiles(uint32_t pixels);
  void choose(const Projection& camera, const std::vector<std::unique_ptr<Actor>>& all);
  // Both return how high the middle of the tile lies above the place of the actor.
  double describeThing(gpu::ActorTile& tile) const;
  double describe(Actor& actor, gpu::ActorTile& tile, std::span<Matrix> skin, double time, Wading& wading) const;

  Device& device_;
  Frames& frames_;
  Program seen_, shadow_, light_;
  std::array<Buffer, Frames::count> info_, joints_;
  Tiles tiles_;
  std::vector<Actor*> shown_;
  uint32_t most_pixels_ = 0, seats_ = 0, tile_pixels_ = 0;
};

}  // namespace iso
