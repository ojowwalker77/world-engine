#include "render/renderer.hpp"

#include <bit>

#include "all.hpp"

namespace iso {

using namespace gpu;

namespace {

// Reduced from 48 to 18 (16 px beyond t.shown, matching the 4-pass filter's max radius)
// to cut per-pixel ray tracing, rasterisation and VRAM without border artefacts.
constexpr uint32_t guard = 18;       // pixels lit beyond each edge, so panning reveals finished light
constexpr uint32_t edge = 2;         // pixels around the image that is shown, for the curve in final.slang
constexpr double zoom_history = 10;  // frames a pixel may lean on while the image changes its scale
constexpr double overhang = 12;      // metres a plant may reach beyond its chunk
constexpr double fire_reach = 5.5;   // metres
constexpr uint32_t ground_corners = CHUNK_TEXELS * CHUNK_TEXELS * 6;
constexpr uint32_t ground_half_corners = (CHUNK_TEXELS / 2) * (CHUNK_TEXELS / 2) * 6;
constexpr double terrain_half_ppm = 8.0;  // below this pixels/m, half-density terrain is < 2.7 px/quad
constexpr uint32_t slots = WINDOW_CHUNKS * WINDOW_CHUNKS;

constexpr VkFormat byte_format = VK_FORMAT_R8G8B8A8_UNORM;
constexpr VkFormat half_format = VK_FORMAT_R16G16B16A16_SFLOAT;
constexpr VkFormat shown_format = VK_FORMAT_A2B10G10R10_UNORM_PACK32;  // of the graded image

Drawing surfaces(VkPrimitiveTopology topology) {
  return {.topology = topology, .colours = {byte_format, half_format}, .depth = true};
}

Constant constant(uint32_t value) { return {0, std::bit_cast<uint32_t>(float(value))}; }

double halton(uint32_t index, uint32_t base) {
  double result = 0;
  for (double f = 1.0 / base; index > 0; index /= base, f /= base) result += f * (index % base);
  return result;
}

Float3 narrow(Vec3 v) { return {float(v.x), float(v.y), float(v.z)}; }
Float2 narrow(const std::array<double, 2>& v) { return {float(v[0]), float(v[1])}; }

// Whether any part of a chunk, grown by a margin, may be on screen. `wide` and `high` are half the size
// of the image in metres.
bool isInView(const Chunk& chunk, const Projection& camera, double wide, double high, double margin) {
  const Vec3 middle{(chunk.i + 0.5) * CHUNK, (chunk.lowest + chunk.top) / 2, (chunk.j + 0.5) * CHUNK};
  const Vec3 offset = middle - camera.focus;
  const double side = CHUNK / 2 + margin, tall = (chunk.top - chunk.lowest) / 2;
  const auto reachOf = [&](Vec3 axis) {
    return (std::abs(axis.x) + std::abs(axis.z)) * side + std::abs(axis.y) * tall;
  };
  const auto& [right, up, to_eye] = camera.basis;
  return std::abs(dot(offset, right)) < wide + reachOf(right) && std::abs(dot(offset, up)) < high + reachOf(up);
}

}  // namespace

Renderer::Renderer(Device& device, Frames& frames, Land& land)
    : device_(device),
      frames_(frames),
      land_(land),
      cull_(device, cullMain_spirv),
      terrain_(device, terrainVertex_spirv, terrainFragment_spirv, surfaces(VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST)),
      terrain_half_(device, terrainVertex_spirv, terrainFragment_spirv, surfaces(VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST),
                    {{0, 2u}}),
      cards_(device, cardVertex_spirv, cardFragment_spirv, surfaces(VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP)),
      bridge_(device, bridgeMain_spirv),
      cache_(device, device.has_rays ? cacheMainHardware_spirv : Code(cacheMain_spirv), {{0, VK_TRUE}}),
      sun_(device, device.has_rays ? sunMainHardware_spirv : Code(sunMain_spirv), {{0, VK_TRUE}}),
      light_(device, device.has_rays ? lightMainHardware_spirv : Code(lightMain_spirv)),
      water_(device, device.has_rays ? waterMainHardware_spirv : Code(waterMain_spirv), {{0, VK_TRUE}}),
      soft_(device, presentVertex_spirv, softFragment_spirv, {.colours = {half_format}}),
      present_(device, presentVertex_spirv, presentFragment_spirv, {.colours = {shown_format}}, {constant(guard - edge)}),
      final_(device, finalVertex_spirv, finalFragment_spirv, {.colours = {byte_format}}, {constant(edge)}),
      waves_(device, frames),
      wake_(device, frames),
      drops_(device, frames, shown_format, float(guard - edge)),
      wading_(land, wake_, drops_),
      actors_(device, frames),
      visible_(device.buffer(VkDeviceSize(slots) * MAX_PLANTS * 4)),
      draw_(device.buffer(sizeof(VkDrawIndirectCommand))),
      cache_cells_(device.buffer(VkDeviceSize(CACHE_SIDE) * CACHE_SIDE * CACHE_LAYERS * sizeof(CacheCell))) {
  // An even number of rounds leaves the result in the first texture.
  for (const uint32_t spacing : {1, 2, 4, 8})
    filters_.push_back(Program(device, filterMain_spirv, {{0, spacing}}));
  for (Buffer& view : view_) view = device.buffer(sizeof(View), Place::shared);
  for (Buffer& counts : counts_) counts = device.buffer(slots * 4, Place::shared);
  for (Buffer& seen : seen_) seen = device.buffer(sizeof(VkDrawIndirectCommand), Place::back);
  frames.commands().fill(cache_cells_);
  frames.commands().sync();
}

// Screen-sized textures. History comes in pairs: one to read, one to write.
void Renderer::resize(uint32_t render_width, uint32_t render_height, uint32_t output_width, uint32_t output_height) {
  render_width_ = render_width;
  render_height_ = render_height;
  output_width_ = output_width;
  output_height_ = output_height;
  width_ = render_width + 2 * guard;
  height_ = render_height + 2 * guard;
  picture_idx_ = 0;
  taau_reset_ = true;
  gbuffer_valid_ = false;
  previous_.reset();
  constexpr auto drawn = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT, written = VK_IMAGE_USAGE_STORAGE_BIT;
  const auto image = [&](VkFormat format, VkImageUsageFlags usage, uint32_t w, uint32_t h) {
    return device_.image({.format = format, .width = w, .height = h, .usage = usage});
  };
  const auto pair = [&](VkFormat format) {
    return std::array{image(format, written, width_, height_), image(format, written, width_, height_)};
  };
  const auto waterPair = [&] {
    const uint32_t w = land_.has_water ? width_ : 1, h = land_.has_water ? height_ : 1;
    return std::array{image(half_format, written, w, h), image(half_format, written, w, h)};
  };
  const bool scaled = output_width != render_width || output_height != render_height;
  targets_ = {};
  Targets& t = targets_;
  t.albedo = image(byte_format, drawn, width_, height_);
  t.normal = image(half_format, drawn, width_, height_);
  t.depth = image(VK_FORMAT_D32_SFLOAT, VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT, width_, height_);
  t.sunlight = image(VK_FORMAT_R32G32_SFLOAT, written, width_, height_);
  t.soft = image(half_format, drawn, width_ / 2, height_ / 2);
  t.shown = image(shown_format, drawn, render_width + 2 * edge, render_height + 2 * edge);
  t.picture = {image(byte_format, drawn, output_width, output_height),
               image(byte_format, drawn, scaled ? output_width : 1, scaled ? output_height : 1)};
  t.irradiance = pair(half_format);
  t.light = pair(VK_FORMAT_R32G32B32A32_SFLOAT);
  t.mean_albedo = pair(half_format);
  t.carried = pair(half_format);
  t.bed = waterPair();
  t.mirror = waterPair();
  t.water = waterPair();
  t.queue = device_.buffer((QUEUE_PIXELS + VkDeviceSize(width_) * height_) * 4);

  std::vector<const Image*> all{&t.albedo, &t.normal, &t.depth, &t.sunlight, &t.soft, &t.shown};
  for (const auto* both : {&t.picture, &t.irradiance, &t.light, &t.mean_albedo, &t.carried, &t.bed, &t.mirror, &t.water})
    for (const Image& one : *both) all.push_back(&one);
  frames_.commands().ready(all);
}

uint32_t Renderer::plantsInView() const {
  return seen_[frames_.turn()].map<VkDrawIndirectCommand>()[0].instanceCount;
}

void Renderer::render(const Projection& camera, const Scene& scene,
                      const std::vector<std::unique_ptr<Actor>>& everyone) {
  Commands& commands = frames_.commands();
  const Projection past = previous_.value_or(camera);
  const bool starts_over = !previous_ || past.heading != camera.heading;
  const bool was_wet = water_in_view_;
  if (scene.perspective) {
    land_.placeBodies(true);
    perspective(commands, scene, viewOf(camera, past, scene, true));
    return;
  }
  land_.useCardsFor(camera.pixels_per_metre);
  land_.placeBodies();
  lookAround(camera);

  const bool camera_moved = starts_over || past.origin[0] != camera.origin[0] || past.origin[1] != camera.origin[1] ||
                            past.pixels_per_metre != camera.pixels_per_metre;
  // When still, rasterise a fresh jittered G-buffer every 2nd frame (128 jitters over 256 frames)
  // and reuse the G-buffer on in-between frames while continuing to trace new shadow/bounce rays.
  const bool need_gbuffer = !gbuffer_valid_ || camera_moved || !land_.changes.empty() || scene.cut_moved ||
                            frame_ < 4 || (frame_ % 2 == 0);
  if (!scene.is_finished && need_gbuffer) jitter_frame_++;

  View view = viewOf(camera, past, scene, starts_over);
  view.water = !water_in_view_ ? WATER_NONE : was_wet && !starts_over ? WATER_FOLLOWED : WATER_NEW;
  view.changed = changedPixels(camera);
  // Poses the characters and lets them stir the water around the first of them.
  actors_.update(camera, scene.time, wading_, everyone, view);
  const Vec3 middle = actors_.first() ? actors_.first()->position : camera.target;
  frames_.mark("uploads");
  wake_.update(commands, land_, {middle.x, middle.z}, clamp(scene.time - time_.value_or(scene.time), 0, 0.1));
  time_ = scene.time;
  view.wake = wake_.view();
  view_[frames_.turn()].map<View>()[0] = view;

  if (!scene.is_finished) {
    if (need_gbuffer) {
      cull(commands);
      frames_.mark("cull");
      rasterise(commands, camera.pixels_per_metre);
      frames_.mark("rasterise");
      gbuffer_valid_ = true;
    }
    // 0 passes once all pixels pass 96 samples; 2 passes (spacing 1, 4) while moving or past 24 samples;
    // full 4 passes only on early still frames.
    const uint32_t filter_passes =
        (!scene.cut_moved && scene.min_samples >= 97.0) ? 0u : (camera_moved || scene.min_samples >= 24.0) ? 2u : 4u;
    trace(commands, filter_passes);
    previous_ = camera;
    frame_++;
  }
  // Characters are drawn and lit anew every frame, also over an image that is finished.
  if (actors_.first()) {
    actors_.draw(commands, this->view());
    frames_.mark("characters");
    actors_.light(commands, rays());
    frames_.mark("light on characters");
  }
  if (water_in_view_) {
    waves_.update(commands, scene.time);
    frames_.mark("waves");
  }
  if (scene.crowd || scene.overlay) {
    if (!crowd_) crowd_ = std::make_unique<Crowd>(device_, frames_, shown_format, byte_format);
    crowd_->prepare(rays(), this->view(), targets_.depth, targets_.carried[(frame_ + 1) % 2], scene.crowd,
                    scene.overlay, targets_.shown.desc.width, targets_.shown.desc.height);
    frames_.mark("crowd");
  }
  present(commands, scene);
  taau_reset_ = false;
  frames_.mark("present");
}

View Renderer::viewOf(const Projection& camera, const Projection& past, const Scene& scene, bool starts_over) const {
  const bool zooms = past.pixels_per_metre != camera.pixels_per_metre;
  const double history = starts_over ? 0 : zooms ? std::min(scene.history_limit, zoom_history) : scene.history_limit;
  const uint32_t turn = jitter_frame_ % 64 + 1;
  const auto cut = toScreen(camera, scene.cut_position);
  const auto cornerOf = [](double metres) { return float(std::floor(metres / CACHE_CELL) - CACHE_SIDE / 2); };
  const auto& [position, radius, colour] = scene.lantern;

  View view{};
  view.right = narrow(camera.basis.right);
  view.up = narrow(camera.basis.up);
  view.toEye = narrow(camera.basis.to_eye);
  view.focus = narrow(camera.focus);
  view.heading = uint32_t(camera.heading);
  view.frame = frame_;
  view.pixelsPerMetre = float(camera.pixels_per_metre);
  view.previousPixelsPerMetre = float(past.pixels_per_metre);
  view.origin = narrow(camera.origin);
  view.previousOrigin = narrow(past.origin);
  view.shift = narrow(camera.shift);
  view.previousShift = narrow(past.shift);
  view.renderSize = {float(render_width_), float(render_height_)};
  view.outputSize = {float(output_width_), float(output_height_)};
  view.taauReset = (taau_reset_ || starts_over) ? 1u : 0u;
  view.size = {float(width_), float(height_)};
  view.jitter = {float(halton(turn, 2) - 0.5), float(halton(turn, 3) - 0.5)};
  view.sunDirection = narrow(scene.sky.direction);
  view.sunRadius = float(scene.sky.radius);
  view.sunColour = narrow(scene.sky.sun);
  view.zenith = narrow(scene.sky.zenith);
  view.horizon = narrow(scene.sky.horizon);
  view.exposure = float(scene.sky.exposure);
  view.lantern = {position[0], position[1], position[2], radius};
  view.lanternColour = {colour[0], colour[1], colour[2]};
  for (const auto& [centre, size, light] : scene.lamps) {
    view.lampPosition[view.lampCount] = {centre[0], centre[1], centre[2], size};
    view.lampColour[view.lampCount++] = {light[0], light[1], light[2], 0};
  }
  view.historyLimit = float(history);
  view.cacheRefreshes = float(scene.cache_refreshes);
  view.cacheCorner = {cornerOf(camera.target.x), cornerOf(camera.target.z)};
  view.debugView = scene.debug_view;
  view.time = float(scene.time);
  view.cutFeet = float(scene.cut_feet);
  view.cutMoved = scene.cut_moved;
  view.cut = {float(cut[0]), float(cut[1]), float(scene.cut_radius * camera.pixels_per_metre),
              float(scene.cut_strength)};
  view.softness = float(scene.softness);
  view.marker = scene.marker;
  // No per-pixel work for distant camps. Include the light's entire reach even if the fire itself is
  // just off screen.
  const double margin = fire_reach * camera.pixels_per_metre;
  for (const auto& [place, strength] : scene.fires) {
    const auto [x, y] = toScreen(camera, {place[0], place[1], place[2]});
    if (!scene.perspective && (x < -margin || y < -margin || x > width_ + margin || y > height_ + margin)) continue;
    if (view.fireCount < MAX_FIRES) view.fires[view.fireCount++] = {place[0], place[1], place[2], strength};
  }
  return view;
}

// Accumulated light is kept outside the bounds of moving world objects.
Float4 Renderer::changedPixels(const Projection& camera) {
  double left = width_, top = height_, right = 0, bottom = 0;
  for (const auto& [position, radius, shadows] : land_.changes) {
    const auto [x, y] = toScreen(camera, position);
    const double pixels = radius * camera.pixels_per_metre + 2;
    left = std::min(left, x - pixels);
    top = std::min(top, y - pixels);
    right = std::max(right, x + pixels);
    bottom = std::max(bottom, y + pixels);
  }
  land_.changes.clear();
  return {float(left), float(top), float(right), float(bottom)};
}

// Where a point of the world lies in the image, in pixels.
std::array<double, 2> Renderer::toScreen(const Projection& camera, Vec3 point) const {
  const Vec3 offset = point - camera.focus;
  return {dot(offset, camera.basis.right) * camera.pixels_per_metre + width_ / 2.0,
          -dot(offset, camera.basis.up) * camera.pixels_per_metre + height_ / 2.0};
}

// Everything that rays look at, in the order of rays.slang.
Bounds Renderer::rays() const {
  const auto& scene = land_.scene;
  return {view(),
          land_.info,
          land_.heights,
          device_.samplers.repeat,
          land_.soil,
          land_.ground_albedo,
          scene ? Bound(scene->top()) : Bound(land_.bricks.voxels),
          land_.cells,
          scene ? scene->things() : land_.brick_parts,
          cache_cells_,
          land_.bricks.directories};
}

// --- Passes -----------------------------------------------------------------

// Finds the ground on screen, and whether it holds any water.
void Renderer::lookAround(const Projection& camera) {
  const double wide = width_ / 2.0 / camera.pixels_per_metre, high = height_ / 2.0 / camera.pixels_per_metre;
  const auto counts = counts_[frames_.turn()].map<uint32_t>();
  water_in_view_ = false;
  ground_.clear();
  for (uint32_t slot = 0; slot < slots; slot++) {
    const auto& chunk = land_.chunks()[slot];
    const bool may_show = chunk && isInView(*chunk, camera, wide, high, overhang);
    counts[slot] = may_show ? uint32_t(chunk->instances.size()) : 0;
    if (!may_show || !isInView(*chunk, camera, wide, high, 0)) continue;
    ground_.push_back(slot);
    water_in_view_ |= chunk->wet;
  }
}

void Renderer::cull(Commands& commands) {
  const VkDrawIndirectCommand nothing{.vertexCount = 4};
  vkCmdUpdateBuffer(commands.handle, draw_.handle, 0, sizeof nothing, &nothing);
  commands.sync();
  commands.use(cull_, {view(), land_.instances, land_.species_table, counts_[frames_.turn()], visible_, draw_});
  commands.dispatch(MAX_PLANTS / 64, slots);
  commands.sync();
  commands.copy(draw_, 0, seen_[frames_.turn()], 0, sizeof nothing);
}

void Renderer::rasterise(Commands& commands, double pixels_per_metre) {
  const Bounds bounds{view(),
                      land_.info,
                      land_.heights,
                      device_.samplers.repeat,
                      land_.soil,
                      land_.ground_albedo,
                      land_.ground_normal,
                      land_.instances,
                      land_.species_table,
                      visible_};
  commands.beginDrawing({{targets_.albedo.view}, {targets_.normal.view}}, targets_.depth.view, width_, height_);
  commands.use(cards_, bounds);
  vkCmdDrawIndirect(commands.handle, draw_.handle, 0, 1, 0);
  land_.props.draw(commands, view());
  const bool half_grid = pixels_per_metre < terrain_half_ppm;
  commands.use(half_grid ? terrain_half_ : terrain_, bounds);
  const uint32_t corners = half_grid ? ground_half_corners : ground_corners;
  const auto [left, back] = land_.origin();
  for (const uint32_t slot : ground_) {
    const Chunk& chunk = *land_.chunks()[slot];
    const int place = (chunk.j - back) * int(WINDOW_CHUNKS) + chunk.i - left;
    vkCmdDraw(commands.handle, corners, 1, 0, uint32_t(place));
  }
  commands.endDrawing();
  commands.sync();
}

void Renderer::trace(Commands& commands, uint32_t filter_passes) {
  const Targets& t = targets_;
  const uint32_t now = frame_ % 2, before = 1 - now;
  const uint32_t across = (width_ + 7) / 8, down = (height_ + 7) / 8;
  const Bounds rays = this->rays();

  const uint32_t empty_queue[QUEUE_PIXELS] = {0, 1, 1, 0};
  vkCmdUpdateBuffer(commands.handle, t.queue.handle, 0, sizeof empty_queue, empty_queue);
  commands.sync();
  commands.use(bridge_, {view(), t.albedo, t.normal, t.carried[before], t.light[before], t.sunlight, t.queue});
  commands.dispatch(across, down);
  commands.sync();
  frames_.mark("bridge");
  commands.use(sun_, rays, Bounds{t.albedo, t.normal, t.depth, t.queue, t.sunlight});
  commands.dispatch(t.queue);
  commands.use(cache_, rays);
  commands.dispatch(CACHE_SIDE / 8, CACHE_LAYERS / CACHE_SLICES, CACHE_SIDE / 8);
  commands.sync();
  frames_.mark("sun and cache");
  commands.use(light_, rays,
               Bounds{t.albedo, t.normal, t.depth, t.sunlight, t.light[before], t.mean_albedo[before], t.light[now],
                      t.mean_albedo[now], t.irradiance[0], t.carried[before], t.carried[now]});
  commands.dispatch(across, down);
  commands.sync();
  frames_.mark("light");
  if (water_in_view_) {
    commands.use(water_, rays,
                 Bounds{t.albedo, t.normal, t.depth, t.light[before], t.light[now], t.bed[before], t.mirror[before],
                        t.water[before], t.bed[now], t.mirror[now], t.water[now]});
    commands.dispatch(across, down);
    frames_.mark("water");
  }
  if (filter_passes == 4u) {
    for (uint32_t i = 0; i < filters_.size(); i++) {
      commands.use(filters_[i], {view(), t.irradiance[i % 2], t.normal, t.irradiance[1 - i % 2]});
      commands.dispatch(across, down);
      commands.sync();
    }
  } else if (filter_passes == 2u) {
    // Two passes (spacing 1 and 4) leave the result in irradiance[0] at half the memory bandwidth.
    constexpr uint32_t pair[2] = {0u, 2u};
    for (uint32_t i = 0; i < 2u; i++) {
      commands.use(filters_[pair[i]], {view(), t.irradiance[i % 2], t.normal, t.irradiance[1 - i % 2]});
      commands.dispatch(across, down);
      commands.sync();
    }
  }
  frames_.mark("filter");
}

// Pinhole frames do not rasterise a ground buffer, sample the overhead cache
// or retain its history. The scene and posed meshes share every ray.
void Renderer::perspective(Commands& commands, const Scene& scene, View view) {
  const auto& lens = *scene.perspective;
  const auto& t = targets_;
  const float x = std::sin(lens.yaw), z = std::cos(lens.yaw);
  const float rise = std::sin(lens.pitch), run = std::cos(lens.pitch);
  view.right = {-z, 0, x};
  view.up = {-rise * x, run, -rise * z};
  view.toEye = {-run * x, -rise, -run * z};
  view.focus = {float(lens.eye[0]), float(lens.eye[1]), float(lens.eye[2])};
  view.pixelsPerMetre = .5f * output_height_ / std::tan(.5f * lens.vertical_fov);
  view.shift = {};
  view.previousShift = {};
  view.renderSize = {float(render_width_), float(render_height_)};
  view.outputSize = {float(output_width_), float(output_height_)};
  view.taauReset = 1u;
  view.jitter = {};
  view_[frames_.turn()].map<View>()[0] = view;
  previous_.reset();
  gbuffer_valid_ = false;
  time_.reset();
  water_in_view_ = false;
  land_.changes.clear();
  frames_.mark("uploads");
  if (!crowd_) crowd_ = std::make_unique<Crowd>(device_, frames_, shown_format, byte_format);
  crowd_->prepare(rays(), this->view(), t.depth, t.carried[0], scene.crowd, scene.overlay,
                  t.shown.desc.width, t.shown.desc.height, scene.perspective, &land_.ground_normal);
  frames_.mark("perspective rays");
  commands.beginDrawing({{t.shown.view}}, nullptr, t.shown.desc.width, t.shown.desc.height);
  crowd_->composite(this->view(), t.depth);
  frames_.mark("path resolve");
  display(commands, scene);
  frames_.mark("present");
}

void Renderer::present(Commands& commands, const Scene& scene) {
  const double softness = scene.softness;
  const Targets& t = targets_;
  const uint32_t now = (frame_ + 1) % 2;
  Bounds bounds{view(),     t.light[now],   t.mean_albedo[now], t.irradiance[0], t.normal,    nullptr,
                land_.info, t.carried[now], t.bed[now],         t.mirror[now],   t.water[now]};
  { const auto& more_ = actors_.shown(); bounds.insert(bounds.end(), more_.begin(), more_.end()); }
  { const Bounds more{t.depth, land_.heights, device_.samplers.repeat, t.soft, waves_.texture, wake_.texture()}; bounds.insert(bounds.end(), more.begin(), more.end()); }
  if (softness > 0) {
    fill(commands, t.soft, soft_, bounds);
    commands.endDrawing();
    commands.sync();
  }
  fill(commands, t.shown, present_, bounds);
  if (scene.crowd && (scene.crowd->count || scene.crowd->piece_count)) crowd_->composite(view(), t.depth);
  if (!drops_.isEmpty()) drops_.draw(commands, view(), t.depth);
  display(commands, scene);
}

void Renderer::display(Commands& commands, const Scene& scene) {
  const Targets& t = targets_;
  const bool scaled = output_width_ != render_width_ || output_height_ != render_height_;
  const uint32_t dst = scaled ? (taau_reset_ ? 0u : 1u - picture_idx_) : 0u;
  const uint32_t src = 1u - dst;
  commands.endDrawing();
  commands.sync();
  fill(commands, t.picture[dst], final_, Bounds{view(), t.shown, device_.samplers.clamp, t.picture[src]});
  if (scene.overlay && scene.overlay->count)
    crowd_->overlay(*scene.overlay, t.picture[dst].desc.width, t.picture[dst].desc.height);
  commands.endDrawing();
  commands.sync();
  picture_idx_ = dst;
}

void Renderer::fill(Commands& commands, const Image& image, const Program& program, std::span<const Bound> bounds) {
  commands.beginDrawing({{image.view}}, nullptr, image.desc.width, image.desc.height);
  commands.use(program, bounds);
  vkCmdDraw(commands.handle, 3, 1, 0, 0);
}

}  // namespace iso
