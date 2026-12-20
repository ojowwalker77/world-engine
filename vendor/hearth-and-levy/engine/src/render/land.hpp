// The part of the world that is in memory: a window of chunks around the camera. Its tables on the
// graphics card have a fixed size and wrap around, so moving on only replaces chunks. Only a species
// that is met for the first time takes more memory.
#pragma once
#include <memory>
#include <optional>

#include "base/jobs.hpp"
#include "render/baker.hpp"
#include "render/bricks.hpp"
#include "render/camera.hpp"
#include "render/props.hpp"
#include "world/chunk.hpp"

namespace iso {

struct Soil {
  Picture albedo, normal;
};

struct Water {
  Float3 absorption, tint;
  float reflectivity = 0, ripple = 0;
};

// What has to be drawn anew because something stirred: a ball in the world.
struct Change {
  Vec3 position;
  double radius;
  bool shadows;  // also moved, which may lie far away
};

class Land {
  Device& device_;
  Frames& frames_;
  Jobs& jobs_;

 public:
  struct Kind {
    std::string name, error;
    bool is_ready = false, follows_ground = false, perspective_only = false;
    Card card, close;
    Planted planted;
    RayBody body;
  };
  struct Tall {
    Float3 position;
    float scale;
    const Float4* rect;
  };
  struct Loaded : Chunk {
    uint32_t slot = 0;
    std::vector<Tall> tall;
    std::optional<std::pair<Vec3, double>> tilted;  // a plant that leans, and its size
  };

  Land(Device& device, Frames& frames, Jobs& jobs, std::span<Soil> soils, const std::optional<Water>& water);

  // --- Species
  void welcome(std::string name);  // an entry for the next species, which is on its way
  void adopt(Prepared species);
  const std::vector<std::unique_ptr<Kind>>& kinds() const { return kinds_; }
  // Near cameras are shown finer pictures.
  void useCardsFor(double pixels_per_metre);

  // --- Chunks
  bool holds(int i, int j) const;
  bool covers(double x, double z) const;
  void show(int i, int j, std::span<const iso_chunk> arrivals);
  void tilt(int i, int j, uint32_t plant, double angle, double heading);

  // Call it once per frame, after everything has found its place.
  void placeBodies(bool perspective = false);

  // --- Questions
  double groundHeight(double x, double z) const { return read(x, z, &Float2::x); }  // as it is drawn
  double waterLevel(double x, double z) const { return read(x, z, &Float2::y); }
  double height(double x, double z) const;  // of the ground, or of the water above it
  // Whether the card of a tall plant near a spot lies over it.
  bool isCovered(Vec3 spot, const Basis& basis) const;
  const std::array<std::unique_ptr<Loaded>, gpu::WINDOW_CHUNKS * gpu::WINDOW_CHUNKS>& chunks() const { return chunks_; }
  Int2 origin() const { return origin_; }  // the first chunk of the window
  uint64_t cardBytes() const;
  uint64_t rayBytes() const;

  const bool has_water;
  uint32_t version = 0;  // goes up with every change to what stands in the world
  std::vector<Change> changes;

  Buffer info, instances, species_table, cells, brick_parts;
  Image heights, soil, ground_albedo, ground_normal;
  BrickStore bricks;                // these two are what rays meet, depending on the graphics card
  std::optional<RayScene> scene;
  Props props;

 private:
  static uint32_t slotOf(int i, int j);
  const Card& cardOf(const Kind& kind) const { return is_close_ && kind.close.tiles ? kind.close : kind.card; }
  void describe(uint32_t number);
  void store(Chunk chunk);
  void buildGround(std::span<const Chunk* const> changed);
  double read(double x, double z, float Float2::*part) const;
  Image upload(std::span<Soil> soils, Picture Soil::*picture, VkFormat format);

  const Water water_;
  std::vector<std::unique_ptr<Kind>> kinds_;
  std::array<std::unique_ptr<Loaded>, gpu::WINDOW_CHUNKS * gpu::WINDOW_CHUNKS> chunks_;
  Int2 origin_;
  std::vector<Float2> all_heights_;
  std::vector<gpu::Cell> all_cells_;
  bool is_close_ = false;
  bool placed_perspective_ = false;
  bool is_crooked_ = false;  // something moved, and the structures for rays do not know it yet
  uint32_t placed_props_ = 0;
};

}  // namespace iso
