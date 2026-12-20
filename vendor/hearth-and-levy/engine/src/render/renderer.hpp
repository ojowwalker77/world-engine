// The frame: cull -> rasterise -> bridge -> sun rays -> refresh cache -> light -> water -> filter ->
// characters -> present -> final.
#pragma once
#include "actors/actors.hpp"
#include "render/land.hpp"
#include "render/crowd.hpp"
#include "render/sky.hpp"
#include "render/waves.hpp"

namespace iso {

// What else there is to say about a frame besides the camera.
struct Scene {
  const iso_perspective* perspective = nullptr;
  const iso_crowd* crowd = nullptr;
  const iso_overlay* overlay = nullptr;
  double time = 0;
  Sky sky;
  iso_lantern lantern{};
  std::span<const iso_fire> fires;
  std::span<const iso_lantern> lamps;
  Vec3 cut_position;  // the middle of whoever stands behind the see-through circle
  double cut_feet = 0, cut_radius = 1, cut_strength = 0;
  bool cut_moved = false;
  Float4 marker;
  double softness = 0;  // pixels
  uint32_t debug_view = 0;
  double history_limit = 0;    // how many old frames a pixel may lean on
  double cache_refreshes = 0;  // the same for the light cache
  double min_samples = 0;      // minimum samples accumulated across all screen pixels
  bool is_finished = false;    // the image needs no more light. Only water and characters move on
};

class Renderer {
 public:
  Renderer(Device& device, Frames& frames, Land& land);

  void resize(uint32_t render_width, uint32_t render_height, uint32_t output_width, uint32_t output_height);
  void render(const Projection& camera, const Scene& scene, const std::vector<std::unique_ptr<Actor>>& everyone);

  Outfit tailor(const SkinnedMesh& mesh, const gpu::Look& look) { return actors_.tailor(mesh, look); }
  const Image& picture() const { return targets_.picture[picture_idx_]; }
  bool isWaterInView() const { return water_in_view_; }
  uint32_t plantsInView() const;

 private:
  struct Targets {
    Image albedo, shown, normal, depth, sunlight, soft;
    std::array<Image, 2> picture;  // ping-pong output for temporal upscaling when output != render
    std::array<Image, 2> irradiance, light, mean_albedo, carried, bed, mirror, water;
    Buffer queue;  // of sun rays, see bridge.slang
  };

  gpu::View viewOf(const Projection& camera, const Projection& past, const Scene& scene, bool starts_over) const;
  void lookAround(const Projection& camera);
  void cull(Commands& commands);
  void rasterise(Commands& commands, double pixels_per_metre);
  void trace(Commands& commands, uint32_t filter_passes);
  void perspective(Commands& commands, const Scene& scene, gpu::View view);
  void display(Commands& commands, const Scene& scene);
  void present(Commands& commands, const Scene& scene);
  // Draws one triangle over a whole image.
  void fill(Commands& commands, const Image& image, const Program& program, std::span<const Bound> bounds);

  Float4 changedPixels(const Projection& camera);
  std::array<double, 2> toScreen(const Projection& camera, Vec3 point) const;
  Bounds rays() const;
  const Buffer& view() const { return view_[frames_.turn()]; }

  Device& device_;
  Frames& frames_;
  Land& land_;

  Program cull_, terrain_, terrain_half_, cards_, bridge_, cache_, sun_, light_, water_, soft_, present_, final_;
  std::vector<Program> filters_;
  Waves waves_;
  Wake wake_;
  Drops drops_;
  Wading wading_;
  Actors actors_;
  std::unique_ptr<Crowd> crowd_;

  std::array<Buffer, Frames::count> view_, counts_, seen_;
  Buffer visible_, draw_, cache_cells_;
  Targets targets_;
  uint32_t width_ = 0, height_ = 0;              // of what is traced, which is a little more than what is shown
  uint32_t render_width_ = 0, render_height_ = 0;
  uint32_t output_width_ = 0, output_height_ = 0;
  uint32_t picture_idx_ = 0;
  bool taau_reset_ = true;
  std::vector<uint32_t> ground_;     // slots of the chunks whose ground is on screen
  bool water_in_view_ = false;

  uint32_t frame_ = 0;
  uint32_t jitter_frame_ = 0;
  bool gbuffer_valid_ = false;
  std::optional<Projection> previous_;
  std::optional<double> time_;
};

}  // namespace iso
