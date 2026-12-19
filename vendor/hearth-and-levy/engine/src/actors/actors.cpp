#include "actors/actors.hpp"

#include "all.hpp"

namespace iso {

using namespace gpu;

namespace {

// How many screen pixels a tile can cover. The closer the camera, the larger the tiles and the fewer
// characters fit on screen, so all sizes share about the same memory.
constexpr uint32_t tile_sizes[] = {448, 896, 1264};
constexpr double all_pixels = double(MAX_ACTORS) * tile_sizes[0] * tile_sizes[0];
// The middle of a tile above the soles, and above a thing. Keep in step with centreHeight in actors.slang
constexpr double middle = 1.12;
constexpr double lower = middle - 0.45;

Drawing drawingOf(std::vector<VkFormat> colours) {
  return {.buffers = {{0, sizeof(SkinnedVertex), VK_VERTEX_INPUT_RATE_VERTEX}},
          .attributes = {{0, 0, VK_FORMAT_R32G32B32_SFLOAT, offsetof(SkinnedVertex, position)},
                         {1, 0, VK_FORMAT_R8G8B8A8_SNORM, offsetof(SkinnedVertex, normal)},
                         {2, 0, VK_FORMAT_R16G16B16A16_UNORM, offsetof(SkinnedVertex, colour)},
                         {3, 0, VK_FORMAT_R32G32_SFLOAT, offsetof(SkinnedVertex, hair)},
                         {4, 0, VK_FORMAT_R8G8B8A8_UINT, offsetof(SkinnedVertex, joints)},
                         {5, 0, VK_FORMAT_R8G8B8A8_UNORM, offsetof(SkinnedVertex, weights)}},
          .colours = std::move(colours),
          .depth = true};
}

}  // namespace

Actors::Actors(Device& device, Frames& frames)
    : device_(device),
      frames_(frames),
      seen_(device, seenByCamera_spirv, drawActor_spirv,
            drawingOf({VK_FORMAT_R8G8B8A8_UNORM, VK_FORMAT_A2B10G10R10_UNORM_PACK32})),
      shadow_(device, seenBySun_spirv, castShadow_spirv, drawingOf({})),
      light_(device, device.has_rays ? actorlightMainHardware_spirv : Code(actorlightMain_spirv), {{0, VK_TRUE}}) {
  for (Buffer& info : info_) info = device.buffer(MAX_ACTORS * sizeof(ActorTile), Place::shared);
  for (Buffer& joints : joints_) joints = device.buffer(MAX_ACTORS * MAX_JOINTS * sizeof(Matrix), Place::shared);
  makeTiles(tile_sizes[0]);
}

void Actors::makeTiles(uint32_t pixels) {
  most_pixels_ = pixels;
  seats_ = std::max(1u, uint32_t(all_pixels / (double(pixels) * pixels)));
  const auto layers = [&](uint32_t size, VkFormat format, VkImageUsageFlags usage) {
    return device_.image(
        {.format = format, .width = size, .height = size, .layers = seats_, .usage = usage, .array = true});
  };
  constexpr auto colour = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT, depth = VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT;
  constexpr auto written = VK_IMAGE_USAGE_STORAGE_BIT;
  const uint32_t fine = pixels * SUPERSAMPLE;
  tiles_ = {.albedo = layers(fine, VK_FORMAT_R8G8B8A8_UNORM, colour),  // square-root encoded, roughness in alpha
            .normal = layers(fine, VK_FORMAT_A2B10G10R10_UNORM_PACK32, colour),
            .depth = layers(fine, VK_FORMAT_D32_SFLOAT, depth),
            .sun = layers(SUN_TEXELS, VK_FORMAT_D32_SFLOAT, depth),
            .colour = layers(pixels, VK_FORMAT_R16G16B16A16_SFLOAT, written),  // covered share in alpha
            .height = layers(pixels, VK_FORMAT_R32_SFLOAT, written)};
  frames_.commands().ready(
      {&tiles_.albedo, &tiles_.normal, &tiles_.depth, &tiles_.sun, &tiles_.colour, &tiles_.height});
}

Outfit Actors::tailor(const SkinnedMesh& mesh, const Look& look) {
  Outfit outfit;
  const std::span vertices(mesh.vertices);
  const std::span indices(mesh.indices);
  outfit.vertices = device_.buffer(vertices.size_bytes());
  outfit.indices = device_.buffer(indices.size_bytes());
  outfit.count = uint32_t(indices.size());
  outfit.look = look;
  frames_.uploads().write(frames_.commands(), outfit.vertices, 0, vertices);
  frames_.uploads().write(frames_.commands(), outfit.indices, 0, indices);
  frames_.commands().sync();
  return outfit;
}

// Who is drawn, and how large the tiles have to be for that.
void Actors::choose(const Projection& camera, const std::vector<std::unique_ptr<Actor>>& all) {
  shown_.clear();
  std::vector<Actor*> things;
  for (const auto& actor : all)
    if (actor && !actor->is_hidden) (actor->skeleton ? shown_ : things).push_back(actor.get());

  // The smallest tiles that still show every pixel, as long as there is a seat for everybody.
  const auto wanted = uint32_t(2 * std::ceil(TILE_METRES * camera.pixels_per_metre / 2));
  const double budget = std::sqrt(all_pixels / double(std::max<size_t>(1, shown_.size() + things.size())));
  uint32_t pixels = tile_sizes[0];
  for (const uint32_t size : tile_sizes)
    if (size <= budget && pixels < wanted) pixels = size;
  if (pixels != most_pixels_) makeTiles(pixels);
  tile_pixels_ = std::min(pixels, wanted);

  // The nearest things get the seats that are left.
  std::ranges::sort(things, {}, [&](const Actor* thing) {
    return std::hypot(thing->position.x - camera.target.x, thing->position.z - camera.target.z);
  });
  shown_.insert(shown_.end(), things.begin(), things.end());
  if (shown_.size() > seats_) shown_.resize(seats_);
}

void Actors::update(const Projection& camera, double time, Wading& wading,
                    const std::vector<std::unique_ptr<Actor>>& all, View& view) {
  choose(camera, all);
  view.actorCount = uint32_t(shown_.size());
  view.tilePixels = float(tile_pixels_);
  const auto tiles = info_[frames_.turn()].map<ActorTile>();
  const auto joints = joints_[frames_.turn()].map<Matrix>();
  for (uint32_t i = 0; i < shown_.size(); i++) {
    Actor& actor = *shown_[i];
    ActorTile tile{};
    std::array<Matrix, MAX_JOINTS> skin;
    const double height = actor.skeleton ? describe(actor, tile, skin, time, wading) : describeThing(tile);
    tile.layer = i;
    tile.middle = {float(actor.position.x), float(actor.position.y + height), float(actor.position.z)};
    tiles[i] = tile;
    std::ranges::copy(skin, joints.begin() + i * MAX_JOINTS);
  }
}

double Actors::describeThing(ActorTile& tile) const {
  tile.water.y = 2;
  return middle - lower;
}

double Actors::describe(Actor& actor, ActorTile& tile, std::span<Matrix> skin, double time, Wading& wading) const {
  const Skeleton& skeleton = *actor.skeleton;
  skinJoints(skeleton, actor.joints, actor.sizes, skin);
  double height = middle;
  if (actor.ground_slope) {
    // Follow the hips down, so the whole body fits even when lying along the view axis.
    const double hips = (actor.joints[0].place().y - actor.position.y) / actor.sizes.legs;
    const double low = clamp((0.88 - hips) / 0.36);
    height -= lower * low;
    tile.water = {0, float(1 + low), actor.ground_slope->x, actor.ground_slope->y};
  } else {
    // Lower the tile around the submerged limbs without activating rest.
    height -= 0.4 * actor.afloat;
    tile.water = {0, float(-actor.afloat), actor.afloat > 0 ? float(actor.bed_offset) : 0, 0};
    tile.bankSlope = actor.bank_slope;
  }

  const auto joint = [&](std::string_view name) {
    const int found = skeleton.find(name);
    return found < 0 ? actor.position : actor.joints[size_t(found)].place();
  };
  double hem = 0.7;
  bool swings = false;
  for (const Outfit& outfit : actor.outfits) {
    swings |= outfit.swings;
    hem = std::min(hem, outfit.hem);
  }
  const WetJoints wet{.thigh = {joint("thigh.L"), joint("thigh.R")},
                      .shin = {joint("shin.L"), joint("shin.R")},
                      .foot = {joint("foot.L"), joint("foot.R")},
                      .toe = {joint("toe.L"), joint("toe.R")},
                      .hand = {joint("hand.L"), joint("hand.R")}};
  wading.follow(actor.track, actor.soak, actor.position, wet, actor.afloat, hem, time);
  const auto& bands = actor.soak.wet;
  for (size_t half = 0; half < 2; half++)
    tile.wet[half] = {float(bands[half * 4]), float(bands[half * 4 + 1]), float(bands[half * 4 + 2]),
                      float(bands[half * 4 + 3])};
  tile.water.x = float(actor.soak.depth);
  if (!swings) return height;

  const auto skinOf = [&](std::string_view name) {
    const int found = skeleton.find(name);
    return found < 0 ? nullptr : &skin[size_t(found)];
  };
  actor.cloth.update(
      {.position = actor.position,
       .heading = actor.heading,
       .stride = actor.stride,
       .walking = actor.walking,
       .running = actor.running,
       .wetness = actor.soak.at(Cloth::hem_height),
       .depth = actor.soak.depth,
       .swimming = actor.afloat,
       .uphill = actor.bank_slope.x * std::sin(actor.heading) + actor.bank_slope.y * std::cos(actor.heading),
       .chest = skinOf("chest"),
       .arms = {skinOf("upperarm.L"), skinOf("upperarm.R")}},
      time);
  actor.cloth.write(tile);
  return height;
}

void Actors::draw(Commands& commands, const Buffer& view) {
  const Bounds bounds{view, info_[frames_.turn()], joints_[frames_.turn()]};
  const uint32_t side = tile_pixels_ * SUPERSAMPLE;
  for (uint32_t layer = 0; layer < shown_.size(); layer++)
    for (const bool by_sun : {false, true}) {
      if (by_sun) commands.beginDrawing({}, tiles_.sun.layer(layer), SUN_TEXELS, SUN_TEXELS);
      else
        commands.beginDrawing({{tiles_.albedo.layer(layer)}, {tiles_.normal.layer(layer)}}, tiles_.depth.layer(layer),
                              side, side);
      commands.use(by_sun ? shadow_ : seen_, bounds);
      for (const Outfit& outfit : shown_[layer]->outfits) {
        commands.push(outfit.look);
        const VkDeviceSize start = 0;
        vkCmdBindVertexBuffers(commands.handle, 0, 1, &outfit.vertices.handle, &start);
        vkCmdBindIndexBuffer(commands.handle, outfit.indices.handle, 0, VK_INDEX_TYPE_UINT32);
        vkCmdDrawIndexed(commands.handle, outfit.count, 1, 0, 0, layer);
      }
      commands.endDrawing();
    }
  commands.sync();
}

void Actors::light(Commands& commands, std::span<const Bound> rays) {
  const Bounds tiles{info_[frames_.turn()], tiles_.albedo, tiles_.normal, tiles_.depth,
                     tiles_.sun,            tiles_.colour, tiles_.height};
  commands.use(light_, rays, tiles);
  const uint32_t across = (tile_pixels_ + 7) / 8;
  commands.dispatch(across, across, uint32_t(shown_.size()));
  commands.sync();
}

}  // namespace iso
