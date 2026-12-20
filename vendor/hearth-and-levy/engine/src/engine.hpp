// What stands behind the functions of iso.h: one world, one camera, one window.
#pragma once
#include <chrono>

#include "render/renderer.hpp"
#include "render/screen.hpp"

namespace iso {

class Engine {
 public:
  explicit Engine(const iso_engine_desc& desc);
  ~Engine();

  void resize(uint32_t width, uint32_t height, uint32_t render_width, uint32_t render_height);
  void createWorld(const iso_world_desc& desc);

  uint32_t addSpecies(const iso_species_desc& desc);  // the only one that other threads may call
  const Land::Kind& species(uint32_t number);
  Land& land();

  // Returns true once the picture no longer gets any better.
  bool render(const iso_frame& frame);
  std::vector<uint8_t> pixels();

  Vec3 pick(const iso_camera& camera, double x, double y);
  // Snap camera in internal render pixels so history survives panning.
  Vec3 snap(const iso_camera& camera) const { return iso::snap(camera, render_height_); }
  bool isHidden(const iso_camera& camera, Vec3 feet);
  void describe(iso_engine_info& info) const;
  void measure(iso_stats& stats) const;
  const std::vector<iso_timing>& timings() const { return frames_.timings(); }

  uint32_t loadModel(std::span<const std::byte> glb, uint32_t skeleton_of);
  void releaseModel(uint32_t number);
  uint32_t createActor(uint32_t skeleton);
  void destroyActor(uint32_t number);
  Actor& actor(uint32_t number);
  const SkinnedMesh& mesh(uint32_t model, const char* name) const;
  void placeProps(uint32_t model, const char* mesh, std::span<const Matrix> places);
  void dress(uint32_t number, std::span<const iso_actor_part> parts);
  void move(uint32_t number, Vec3 position, double heading, std::span<const iso_layer> layers);

 private:
  struct History;
  void adoptSpecies();
  const Model& model(uint32_t number) const;
  double samples() const;

  const Log log_;
  Jobs jobs_;
  Device device_;
  Frames frames_;
  std::unique_ptr<Screen> screen_;
  uint32_t width_, height_;
  uint32_t render_width_, render_height_;
  std::unique_ptr<Land> land_;
  std::unique_ptr<Renderer> renderer_;
  std::unique_ptr<Baker> baker_;
  std::vector<std::unique_ptr<Model>> models_;
  std::vector<std::unique_ptr<Actor>> actors_;

  // What the last picture was drawn with, and for how many frames that has been so.
  struct Seen {
    std::vector<double> lighting, cut, picture;
    uint32_t since_light = 0, since_cut = 0, since_picture = 0;
  } seen_;
  // Species that have a number already, but no entry in the tables of the land yet.
  struct {
    std::mutex mutex;
    std::vector<std::string> names;
    uint32_t count = 0;
  } newcomers_;
  bool perspective_plants_ = false;
  double cpu_milliseconds_ = 0;
};

}  // namespace iso
