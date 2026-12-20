#include "engine.hpp"

#include <algorithm>
#include <bit>
#include <cstring>

namespace iso {

namespace {

constexpr double moving_frames = 12;  // history kept while the light changes
constexpr uint32_t cut_frames = 14;   // frames a see-through circle counts as moving after it stopped
constexpr double chest = 0.9;         // metres above the feet
constexpr double pick_range = 40;     // metres above and below the camera's target in which to look for the ground
constexpr double pick_step = 0.25;
constexpr iso_lantern dark{{0, -100, 0}, 0.1f, {0, 0, 0}};

Picture copyOf(const iso_image& image) {
  if (!image.texels) return {};
  expect(std::has_single_bit(image.width) && std::has_single_bit(image.height),
         "A picture of {} x {} is no power of two", image.width, image.height);
  const uint8_t* texels = image.texels;
  const auto levelOf = [&](uint32_t level) {
    const uint32_t width = std::max(1u, image.width >> level), height = std::max(1u, image.height >> level);
    const uint8_t* start = std::exchange(texels, texels + size_t(width) * height * 4);
    return Picture{{start, texels}, width, height, {}};
  };
  Picture picture = levelOf(0);
  const uint32_t most = uint32_t(std::bit_width(std::max(image.width, image.height))) - 1;
  for (uint32_t level = 1; level <= std::min(image.levels, most); level++) picture.smaller.push_back(levelOf(level));
  return picture;
}

Part copyOf(const iso_part& part) {
  expect(part.positions && part.normals && part.uvs && part.indices, "A part of a plant lacks positions, normals, uvs or indices");
  expect(part.index_count % 3 == 0, "The number of indices has to be a multiple of three");
  for (uint32_t i = 0; i < part.index_count; i++) expect(part.indices[i] < part.vertex_count, "An index points beyond the vertices");
  Part copy;
  const auto take = [&]<typename T>(const float* from, std::vector<T>& to) {
    const auto* first = reinterpret_cast<const T*>(from);
    to.assign(first, first + part.vertex_count);
  };
  take(part.positions, copy.positions);
  take(part.normals, copy.normals);
  take(part.uvs, copy.uvs);
  if (part.colours) take(part.colours, copy.colours);
  else copy.colours.assign(part.vertex_count, {1, 1, 1});
  copy.index.assign(part.indices, part.indices + part.index_count);
  copy.albedo = copyOf(part.albedo);
  copy.normal = copyOf(part.normal);
  copy.orm = copyOf(part.orm);
  copy.leaf = part.leaf != 0;
  return copy;
}

// Counts for how many frames a list of numbers has not changed.
uint32_t track(std::vector<double>& last, std::vector<double> now, uint32_t since, uint32_t initial = 0) {
  if (last == now) return since + 1;
  const bool first = last.empty();
  last = std::move(now);
  return first ? initial : 0;
}

}  // namespace

Engine::Engine(const iso_engine_desc& desc)
    : log_{desc.log, desc.log_user},
      device_({.validate = (desc.flags & ISO_ENGINE_VALIDATE) != 0,
               .software_rays = (desc.flags & ISO_ENGINE_SOFTWARE_RAYS) != 0,
               .window = desc.window},
              log_),
      frames_(device_),
      width_(desc.width),
      height_(desc.height),
      render_width_(desc.render_width ? desc.render_width : desc.width),
      render_height_(desc.render_height ? desc.render_height : desc.height) {
  expect(width_ >= 2 && height_ >= 2 && width_ <= 16384 && height_ <= 16384, "A picture of {} x {} makes no sense", width_, height_);
  expect(render_width_ >= 2 && render_height_ >= 2 && render_width_ <= 16384 && render_height_ <= 16384,
         "An internal picture of {} x {} makes no sense", render_width_, render_height_);
  perspective_plants_ = (desc.flags & ISO_ENGINE_PERSPECTIVE_PLANTS) != 0;
  if (desc.window) screen_ = std::make_unique<Screen>(device_, !(desc.flags & ISO_ENGINE_NO_VSYNC));
  log_(ISO_LOG_INFO, "{}, {} threads", device_.name, jobs_.threads() + 1);
}

Engine::~Engine() {
  baker_.reset();
}

void Engine::resize(uint32_t width, uint32_t height, uint32_t render_width, uint32_t render_height) {
  if (width == width_ && height == height_ && render_width == render_width_ && render_height == render_height_) return;
  expect(width >= 2 && height >= 2 && width <= 16384 && height <= 16384, "A picture of {} x {} makes no sense", width, height);
  expect(render_width >= 2 && render_height >= 2 && render_width <= 16384 && render_height <= 16384,
         "An internal picture of {} x {} makes no sense", render_width, render_height);
  width_ = width;
  height_ = height;
  render_width_ = render_width;
  render_height_ = render_height;
  if (renderer_) renderer_->resize(render_width_, render_height_, width_, height_);
  if (screen_) screen_->resize();
}

void Engine::createWorld(const iso_world_desc& desc) {
  expect(desc.soils && desc.soil_count >= 1 && desc.soil_count <= ISO_SOILS, "A world needs one to eight soils");
  std::vector<Soil> soils(desc.soil_count);
  for (uint32_t i = 0; i < desc.soil_count; i++) {
    const auto& [albedo, normal] = desc.soils[i];
    const auto& first = desc.soils[0].albedo;
    for (const iso_image& image : {albedo, normal})
      expect(image.texels && image.width == first.width && image.height == first.height,
             "All pictures of soils need the same size");
    soils[i] = {copyOf(albedo), copyOf(normal)};
  }
  std::optional<Water> water;
  if (desc.reflectivity != 0)
    water = Water{{desc.absorption[0], desc.absorption[1], desc.absorption[2]},
                  {desc.tint[0], desc.tint[1], desc.tint[2]}, desc.reflectivity, desc.ripple};
  const std::scoped_lock lock(newcomers_.mutex);
  newcomers_.names.clear();
  newcomers_.count = 0;
  baker_.reset();
  renderer_.reset();
  land_.reset();
  land_ = std::make_unique<Land>(device_, frames_, jobs_, soils, water);
  renderer_ = std::make_unique<Renderer>(device_, frames_, *land_);
  renderer_->resize(render_width_, render_height_, width_, height_);
  baker_ = std::make_unique<Baker>(device_, jobs_);
}

Land& Engine::land() {
  expect(land_ != nullptr, "There is no world yet, see iso_world_create");
  return *land_;
}

// --- Species ----------------------------------------------------------------

uint32_t Engine::addSpecies(const iso_species_desc& desc) {
  expect(desc.parts && desc.part_count, "A species needs at least one part");
  SpeciesSource source;
  source.name = desc.name ? desc.name : "a plant";
  for (const iso_part& part : std::span(desc.parts, desc.part_count)) source.parts.push_back(copyOf(part));
  source.follows_ground = desc.flags & ISO_SPECIES_FOLLOWS_GROUND;
  source.light = desc.flags & ISO_SPECIES_LIGHT;
  source.perspective_only = source.light && perspective_plants_ && device_.has_rays;
  source.close_density = desc.close_density;
  // Other threads may be here while this engine draws, so its tables hear of the newcomer later.
  const std::scoped_lock lock(newcomers_.mutex);
  land();
  if (newcomers_.count == ISO_MAX_SPECIES) fail(ISO_ERROR_FULL, "There is no room for more than {} species", ISO_MAX_SPECIES);
  const uint32_t number = newcomers_.count++;
  newcomers_.names.push_back(source.name);
  baker_->add(number, std::move(source));
  return number;
}


void Engine::adoptSpecies() {
  std::vector<Prepared> prepared = baker_->collect();
  {
    const std::scoped_lock lock(newcomers_.mutex);
    for (std::string& name : newcomers_.names) land_->welcome(std::move(name));
    newcomers_.names.clear();
  }
  for (Prepared& species : prepared) {
    if (!species.error.empty()) log_(ISO_LOG_ERROR, "{} could not be prepared: {}", species.name, species.error);
    land_->adopt(std::move(species));
  }
}

const Land::Kind& Engine::species(uint32_t number) {
  land();
  adoptSpecies();
  if (number >= land_->kinds().size()) fail(ISO_ERROR_NOT_FOUND, "There is no species {}", number + 1);
  return *land_->kinds()[number];
}

// --- Frames -----------------------------------------------------------------

// Samples in the oldest pixels on screen. They cannot be finished before the light has settled.
double Engine::samples() const {
  return std::min<double>(seen_.since_picture, seen_.since_light / 2.0) + 1;
}

bool Engine::render(const iso_frame& frame) {
  const auto start = std::chrono::steady_clock::now();
  land();
  auto overhead = frame.camera;
  if (frame.perspective && overhead.view_height == 0) overhead.view_height = 10;
  expect(overhead.view_height > 0, "The camera has to see more than nothing");
  if (const auto* lens = frame.perspective) {
    if (!device_.has_rays) fail(ISO_ERROR_DEVICE, "Perspective rendering requires hardware ray queries");
    expect(frame.crowd && frame.crowd->size >= sizeof(iso_crowd) &&
               (frame.crowd->count || frame.crowd->piece_count) && frame.crowd->path_samples > 0,
           "Perspective rendering requires a nonempty path-traced crowd");
    expect(lens->vertical_fov >= .3f && lens->vertical_fov <= 2.6f && std::abs(lens->pitch) <= pi * .5 + 1e-6 &&
               std::isfinite(lens->yaw) && std::ranges::all_of(lens->eye, [](double v) { return std::abs(v) < 1e8; }),
           "Invalid perspective camera");
    if (const auto* mesh = lens->foreground) {
      expect(mesh->vertices && mesh->vertex_count && mesh->vertex_count <= (1u << 20) &&
             mesh->indices && mesh->index_count && !(mesh->index_count % 3) && mesh->index_count <= (6u << 20),
             "Invalid deformed geometry");
      for (auto& v : std::span(mesh->vertices, mesh->vertex_count)) {
        expect(v.source < frame.crowd->vertex_count &&
               std::isfinite(v.position[0] + v.position[1] + v.position[2]) &&
               std::isfinite(v.normal[0] + v.normal[1] + v.normal[2]), "Invalid deformed vertex");
      }
      for (auto i : std::span(mesh->indices, mesh->index_count))
        expect(i < mesh->vertex_count, "Invalid deformed triangle");
    }
  }
  expect(!frame.fire_count || frame.fires, "The fires are missing");
  expect(frame.lamp_count <= ISO_MAX_LAMPS && (!frame.lamp_count || frame.lamps), "Invalid local lights");
  const std::span lamps{frame.lamps, frame.lamp_count};
  for (const auto& [centre, radius, colour] : lamps) {
    expect(radius > 0 && std::isfinite(radius) &&
           std::ranges::all_of(centre, [](float v) { return std::isfinite(v); }) &&
           std::ranges::all_of(colour, [](float v) { return v >= 0 && std::isfinite(v); }),
           "Invalid local light position, radius or colour");
  }
  adoptSpecies();
  const Projection camera = project(overhead, render_height_);
  const iso_lantern lantern = frame.lantern ? *frame.lantern : dark;
  const bool has_cut = frame.cut_strength > 0;

  const auto& [lp, lr, lc] = lantern;
  std::vector<double> lighting{frame.sun_elevation, frame.sun_azimuth, lp[0], lp[1], lp[2], lr, lc[0], lc[1], lc[2]};
  std::vector<double> cut;
  if (has_cut) cut = {frame.cut_position[0], frame.cut_position[1], frame.cut_position[2], frame.cut_radius, frame.cut_strength};
  std::vector<double> picture{double(camera.heading), camera.pixels_per_metre, camera.origin[0], camera.origin[1],
                              camera.focus.x, camera.focus.y, camera.focus.z, double(render_width_), double(width_),
                              double(height_), double(frame.debug_view), double(land_->version), double(land_->props.version)};
  { const auto& more_ = lighting; picture.insert(picture.end(), more_.begin(), more_.end()); }
  { const auto& more_ = cut; picture.insert(picture.end(), more_.begin(), more_.end()); }
  const bool is_moving = !land_->changes.empty();
  const bool shadows_moved = std::ranges::any_of(land_->changes, &Change::shadows);
  seen_.since_cut = track(seen_.cut, std::move(cut), seen_.since_cut);
  // On cold start there is no prior lighting to fade out, so let history reach STILL_FRAMES directly.
  // Subsequent lighting changes still reset since_light to 0 and fade old light quadratically.
  seen_.since_light = track(seen_.lighting, std::move(lighting), seen_.since_light, uint32_t(gpu::STILL_FRAMES) * 2);
  seen_.since_picture = track(seen_.picture, std::move(picture), seen_.since_picture);
  // A perspective frame never contributes to the isometric accumulation.
  if (is_moving || frame.perspective) seen_.since_picture = 0;
  if (shadows_moved) seen_.since_light = 0;

  Scene scene;
  scene.time = frame.time;
  scene.crowd = frame.crowd;
  scene.perspective = frame.perspective;
  scene.overlay = frame.overlay;
  scene.sky = skyFor(frame.sun_elevation, frame.sun_azimuth);
  scene.lantern = lantern;
  scene.lamps = lamps;
  scene.fires = {frame.fires, frame.fire_count};
  scene.cut_position = {frame.cut_position[0], frame.cut_position[1] + chest, frame.cut_position[2]};
  scene.cut_feet = frame.cut_position[1];
  scene.cut_radius = has_cut ? frame.cut_radius : 1;
  scene.cut_strength = frame.cut_strength;
  scene.cut_moved = seen_.since_cut < cut_frames;
  scene.marker = {frame.marker_position[0], frame.marker_position[1], frame.marker_radius, frame.marker_strength};
  scene.softness = double(frame.softness) * render_height_;
  scene.debug_view = frame.debug_view;
  // A plain average would hold on to light from before a change. This weighs fresh samples
  // twice as much, so old light fades with the square of time.
  scene.history_limit = shadows_moved ? 0 : clamp(seen_.since_light / 2.0, moving_frames, gpu::STILL_FRAMES);
  scene.cache_refreshes = seen_.since_light / gpu::CACHE_SLICES;
  scene.min_samples = samples();
  scene.is_finished = samples() > gpu::STILL_FRAMES;

  renderer_->render(camera, scene, actors_);
  if (screen_) screen_->show(frames_, renderer_->picture());
  else frames_.submit();
  const std::chrono::duration<double, std::milli> spent = std::chrono::steady_clock::now() - start;
  cpu_milliseconds_ += (spent.count() - cpu_milliseconds_) * 0.1;
  return scene.is_finished;
}

std::vector<uint8_t> Engine::pixels() {
  expect(renderer_ != nullptr, "There is no world yet, see iso_world_create");
  const Buffer copy = device_.buffer(VkDeviceSize(width_) * height_ * 4, Place::back);
  VkBufferImageCopy region{};
  region.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1};
  region.imageExtent = {width_, height_, 1};
  Commands& commands = frames_.commands();
  vkCmdCopyImageToBuffer(commands.handle, renderer_->picture().handle, VK_IMAGE_LAYOUT_GENERAL, copy.handle, 1, &region);
  commands.sync();
  device_.wait(device_.draw, frames_.submit());
  const auto bytes = copy.map<uint8_t>();
  return {bytes.begin(), bytes.begin() + ptrdiff_t(width_) * height_ * 4};
}

// Walks down the view ray from above the highest tree until it is below the ground, then closes in.
Vec3 Engine::pick(const iso_camera& camera, double x, double y) {
  const Land& land = this->land();
  const Basis basis = viewBasis(wrap(camera.heading, ISO_HEADINGS));
  const double pixels_per_metre = height_ / double(camera.view_height);
  const Vec3 target{camera.target[0], camera.target[1], camera.target[2]};
  const Vec3 start = target + basis.right * ((x - width_ / 2.0) / pixels_per_metre) +
                     basis.up * ((height_ / 2.0 - y) / pixels_per_metre);
  const auto at = [&](double height) { return start + basis.to_eye * ((height - start.y) / basis.to_eye.y); };
  const auto isAbove = [&](double height) {
    const Vec3 spot = at(height);
    return !land.covers(spot.x, spot.z) || height > land.height(spot.x, spot.z);
  };
  double height = target.y + pick_range;
  while (height > target.y - pick_range && isAbove(height)) height -= pick_step;
  for (double step = pick_step / 2; step > 0.005; step /= 2)
    if (!isAbove(height + step)) height += step;
  return at(height);
}

bool Engine::isHidden(const iso_camera& camera, Vec3 feet) {
  return land().isCovered(feet + Vec3{0, chest, 0}, viewBasis(wrap(camera.heading, ISO_HEADINGS)));
}

void Engine::describe(iso_engine_info& info) const {
  std::strncpy(info.device, device_.name.c_str(), sizeof info.device - 1);
  info.hardware_rays = device_.has_rays;
  info.threads = jobs_.threads() + 1;
  info.memory = device_.memory_total;
  info.memory_used = device_.memory_used;
}

void Engine::measure(iso_stats& stats) const {
  stats.gpu_milliseconds = frames_.gpuMilliseconds();
  stats.cpu_milliseconds = float(cpu_milliseconds_);
  stats.samples = uint32_t(std::min<double>(samples(), gpu::STILL_FRAMES));
  if (!renderer_) return;
  stats.plants = renderer_->plantsInView();
  stats.species = uint32_t(land_->kinds().size());
  stats.water_in_view = renderer_->isWaterInView();
  stats.picture_bytes = land_->cardBytes();
  stats.ray_bytes = land_->rayBytes();
}

// --- Models and actors ------------------------------------------------------

const Model& Engine::model(uint32_t number) const {
  if (number == 0 || number > models_.size() || !models_[number - 1]) fail(ISO_ERROR_NOT_FOUND, "There is no model {}", number);
  return *models_[number - 1];
}

uint32_t Engine::loadModel(std::span<const std::byte> glb, uint32_t skeleton_of) {
  auto skeleton = skeleton_of ? model(skeleton_of).skeleton : nullptr;
  models_.push_back(std::make_unique<Model>(readModel(glb, std::move(skeleton))));
  return uint32_t(models_.size());
}

void Engine::releaseModel(uint32_t number) {
  if (number && number <= models_.size()) models_[number - 1].reset();
}

uint32_t Engine::createActor(uint32_t skeleton) {
  auto actor = std::make_unique<Actor>();
  if (skeleton) {
    actor->skeleton = model(skeleton).skeleton;
    expect(actor->skeleton != nullptr, "Model {} has no skeleton", skeleton);
    expect(actor->skeleton->names.size() <= gpu::MAX_JOINTS, "Model {} has more than {} joints", skeleton, gpu::MAX_JOINTS);
    actor->sizes = actor->skeleton->sizesFor(actor->build);
  }
  // Places are used again, so that numbers stay small.
  auto free = std::ranges::find_if(actors_, [](const auto& a) { return !a; });
  if (free == actors_.end()) free = actors_.insert(free, nullptr);
  *free = std::move(actor);
  const auto number = uint32_t(free - actors_.begin()) + 1;
  move(number, {}, 0, {});
  return number;
}

void Engine::destroyActor(uint32_t number) {
  if (number && number <= actors_.size()) actors_[number - 1].reset();
}

Actor& Engine::actor(uint32_t number) {
  if (number == 0 || number > actors_.size() || !actors_[number - 1]) fail(ISO_ERROR_NOT_FOUND, "There is no actor {}", number);
  return *actors_[number - 1];
}

const SkinnedMesh& Engine::mesh(uint32_t model, const char* name) const {
  const auto& meshes = this->model(model).meshes;
  const auto found = std::ranges::find_if(meshes, [&](const SkinnedMesh& mesh) { return !name || mesh.name == name; });
  if (found == meshes.end()) fail(ISO_ERROR_NOT_FOUND, "Model {} has no mesh {}", model, name ? name : "at all");
  return *found;
}

void Engine::placeProps(uint32_t model, const char* name, std::span<const Matrix> places) {
  const SkinnedMesh& mesh = this->mesh(model, name);
  land().props.place({model, uint32_t(&mesh - this->model(model).meshes.data())}, mesh, places);
}

void Engine::dress(uint32_t number, std::span<const iso_actor_part> parts) {
  expect(renderer_ != nullptr, "There is no world yet, see iso_world_create");
  std::vector<Outfit> outfits;
  for (const iso_actor_part& part : parts) {
    gpu::Look look{};
    look.tint = {part.tint[0], part.tint[1], part.tint[2]};
    look.hair = float(part.hair);
    look.material = part.material;
    const bool drapes = part.drape_pin > part.drape_edge;
    if (drapes) {
      look.pin = part.drape_pin;
      look.inverseLength = 1 / (part.drape_pin - part.drape_edge);
      look.train = part.drape_train ? 1.0f : 0.0f;
    }
    if (part.rigid || !actor(number).skeleton) look.mount = std::bit_cast<gpu::float4x4>(Matrix{});
    Outfit outfit = renderer_->tailor(mesh(part.model, part.mesh), look);
    outfit.swings = drapes;
    if (drapes && !part.drape_train) outfit.hem = part.drape_edge;
    outfits.push_back(std::move(outfit));
  }
  actor(number).outfits = std::move(outfits);
}

void Engine::move(uint32_t number, Vec3 position, double heading, std::span<const iso_layer> layers) {
  Actor& actor = this->actor(number);
  actor.position = position;
  actor.heading = heading;
  actor.stride = actor.walking = actor.running = 0;
  if (!actor.skeleton) return;
  std::vector<Layer> motion;
  for (const iso_layer& layer : layers) {
    const std::string_view name = layer.clip ? layer.clip : "";
    const auto clip = actor.skeleton->clips.find(name);
    if (clip == actor.skeleton->clips.end()) fail(ISO_ERROR_NOT_FOUND, "There is no clip {}", name);
    motion.push_back({&clip->second, layer.phase, layer.weight});
    // Clothes swing with the legs.
    actor.stride += layer.weight * std::sin(layer.phase * 2 * pi);
    if (name.starts_with("walk")) actor.walking += layer.weight;
    if (name.starts_with("run")) actor.running += layer.weight;
  }
  const Float3 place{float(position.x), float(position.y), float(position.z)};
  const Float4 turn{0, float(std::sin(heading / 2)), 0, float(std::cos(heading / 2))};
  actor.joints = poseJoints(*actor.skeleton, motion, compose(place, turn), actor.sizes);
}

}  // namespace iso
