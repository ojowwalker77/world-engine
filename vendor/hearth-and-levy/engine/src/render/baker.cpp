#include "render/baker.hpp"

#include "all.hpp"
#include "render/bench.hpp"
#include "render/camera.hpp"
#include "render/shared.hpp"

namespace iso {

using namespace gpu;

namespace {

constexpr uint32_t most_texels = 2048;  // along one side of a card
constexpr uint32_t most_tile_words = 48;
constexpr uint32_t tiles_at_once = 16384;  // per piece of work, so that frames get their turn
constexpr VkFormat picture_format = VK_FORMAT_R8G8B8A8_UNORM;

const Picture white{{255, 255, 255, 255}, 1, 1, {}};
const Picture flat{{128, 128, 255, 255}, 1, 1, {}};
const Picture plain{{255, 255, 0, 255}, 1, 1, {}};

// The three pictures of a part, and how the graphics card shall read them.
constexpr std::array<Picture Part::*, 3> maps_of_part = {&Part::albedo, &Part::normal, &Part::orm};
constexpr std::array<VkFormat, 3> map_formats = {VK_FORMAT_R8G8B8A8_SRGB, picture_format, picture_format};

}  // namespace

// A species on its way. What rays meet is made by many threads, before its turn comes.
struct Baker::Job {
  uint32_t number;
  SpeciesSource source;
  CardBounds bounds{};
  std::optional<Brick> brick;      // one of these two, if rays meet it at all
  std::optional<Outline> outline;
  std::future<void> ready;
};

// What all species are drawn with. It is large, so it only exists while there is something to do.
struct Baker::Workshop {
  static constexpr uint32_t side = most_texels * SUPERSAMPLE;
  static constexpr uint32_t directory_words = (most_texels / TILE) * (most_texels / TILE) * ISO_HEADINGS;

  static ImageDesc picture(VkImageUsageFlags usage, VkFormat format = picture_format) {
    return {.format = format, .width = side, .height = side, .usage = usage};
  }

  explicit Workshop(Device& device)
      : drawing(device, device.prepare),
        packing(device, device.compute),
        colour(own(device.image(picture(VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT)))),
        surface(own(device.image(picture(VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT)))),
        depth(own(device.image(picture(VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT, VK_FORMAT_D32_SFLOAT)))),
        directory(own(device.buffer(VkDeviceSize(directory_words) * 4))),
        tiles(own(device.buffer(4 + VkDeviceSize(directory_words) * most_tile_words * 4))),
        used(own(device.buffer(16, Place::back))),
        uploads(device, 16 << 20) {
    const Drawing cards{
        .buffers = {{0, 12, VK_VERTEX_INPUT_RATE_VERTEX},
                    {1, 12, VK_VERTEX_INPUT_RATE_VERTEX},
                    {2, 8, VK_VERTEX_INPUT_RATE_VERTEX},
                    {3, 12, VK_VERTEX_INPUT_RATE_VERTEX}},
        .attributes = {{0, 0, VK_FORMAT_R32G32B32_SFLOAT, 0},
                       {1, 1, VK_FORMAT_R32G32B32_SFLOAT, 0},
                       {2, 2, VK_FORMAT_R32G32_SFLOAT, 0},
                       {3, 3, VK_FORMAT_R32G32B32_SFLOAT, 0}},
        .colours = {picture_format, picture_format},
        .depth = true};
    capture = Program(device, captureVertex_spirv, captureFragment_spirv, cards);
    encode = Program(device, encodeMain_spirv);
    drawing.run([&](Commands& commands) { commands.ready({&colour, &surface, &depth}); });
  }

  Bench drawing, packing;
  Program capture, encode;
  Image colour, surface, depth;
  Buffer directory, tiles, used;
  Uploads uploads;

  struct Mesh {
    std::array<Buffer, 4> vertices;
    Buffer index;
    std::array<Image, 3> maps;
    uint32_t count, leaf;
  };
  std::vector<Mesh> meshes;
};

Baker::Baker(Device& device, Jobs& jobs) : device_(device), jobs_(jobs), thread_([this] { run(); }) {}

Baker::~Baker() {
  {
    std::lock_guard lock(mutex_);
    ends_ = true;
  }
  wake_.notify_all();
  thread_.join();
  for (auto& job : waiting_)
    if (job->ready.valid()) job->ready.wait();
}

void Baker::add(uint32_t number, SpeciesSource source) {
  auto job = std::make_shared<Job>();
  job->number = number;
  job->source = std::move(source);
  job->ready = jobs_.later([this, job] { prepare(job); });
  {
    std::lock_guard lock(mutex_);
    waiting_.push_back(std::move(job));
  }
  wake_.notify_all();
}

std::vector<Prepared> Baker::collect() {
  std::lock_guard lock(mutex_);
  return std::exchange(done_, {});
}

// The share of the processor.
void Baker::prepare(const std::shared_ptr<Job>& job) {
  auto& parts = job->source.parts;
  for (Part& part : parts) {
    if (part.albedo.texels.empty()) part.albedo = white;
    if (part.normal.texels.empty()) part.normal = flat;
    if (part.orm.texels.empty()) part.orm = plain;
  }
  job->bounds = cardBounds(parts);
  if (!job->source.light || job->source.perspective_only) {
    if (device_.has_rays) job->outline = outlineOf(parts);
    else job->brick = voxelize(parts);
  }
  for (Part& part : parts)
    for (const auto map : maps_of_part) completeMips(part.*map);
}

void Baker::run() {
  std::unique_ptr<Workshop> workshop;
  for (;;) {
    std::shared_ptr<Job> job;
    {
      std::unique_lock lock(mutex_);
      // After a while without work the workshop is given back.
      const auto isWanted = [this] { return ends_ || !waiting_.empty(); };
      if (workshop && !wake_.wait_for(lock, std::chrono::seconds(2), isWanted)) {
        workshop.reset();
        continue;
      }
      wake_.wait(lock, isWanted);
      if (ends_) return;
      // Whoever is ready first goes first.
      auto next = std::ranges::find_if(waiting_, [](const auto& item) {
        return item->ready.wait_for(std::chrono::seconds(0)) == std::future_status::ready;
      });
      if (next == waiting_.end()) next = waiting_.begin();
      job = *next;
      waiting_.erase(next);
    }
    Prepared result;
    result.number = job->number;
    result.name = job->source.name;
    result.follows_ground = job->source.follows_ground;
    result.perspective_only = job->source.perspective_only;
    try {
      job->ready.get();
      if (!workshop) workshop = std::make_unique<Workshop>(device_);
      result.card = bake(*workshop, *job, texels_per_metre);
      if (job->source.close_density > 0) result.close = bake(*workshop, *job, job->source.close_density);
      result.brick = std::move(job->brick);
      if (job->outline) result.body = buildBody(device_, workshop->packing, workshop->uploads, *job->outline);
      for (const Part& part : job->source.parts)
        for (const Float3& p : part.positions) {
          result.reach = std::max(result.reach, std::hypot(p.x, p.z));
          result.height = std::max(result.height, p.y);
        }
    } catch (const std::exception& error) {
      result.error = error.what();
    }
    if (workshop) workshop->meshes.clear();
    std::lock_guard lock(mutex_);
    done_.push_back(std::move(result));
  }
}

Card Baker::bake(Workshop& shop, const Job& job, double density) {
  if (shop.meshes.empty()) {
    shop.uploads.reset();
    shop.drawing.run([&](Commands& commands) {
      for (const Part& part : job.source.parts) {
        auto& mesh = shop.meshes.emplace_back();
        const auto send = [&](const auto& list) {
          Buffer buffer = own(device_.buffer(std::span(list).size_bytes()));
          shop.uploads.write(commands, buffer, 0, std::span(list));
          return buffer;
        };
        mesh.vertices = {send(part.positions), send(part.normals), send(part.uvs), send(part.colours)};
        mesh.index = send(part.index);
        mesh.count = uint32_t(part.index.size());
        mesh.leaf = part.leaf;
        for (size_t m = 0; m < 3; m++) {
          const Picture& picture = part.*maps_of_part[m];
          mesh.maps[m] = own(device_.image({.format = map_formats[m],
                                            .width = picture.width,
                                            .height = picture.height,
                                            .mips = uint32_t(picture.smaller.size() + 1)}));
          commands.ready({&mesh.maps[m]});
          for (uint32_t mip = 0; mip <= picture.smaller.size(); mip++) {
            const Picture& level = mip ? picture.smaller[mip - 1] : picture;
            const Region region{.width = level.width, .height = level.height, .mip = mip};
            shop.uploads.write(commands, mesh.maps[m], region, level.texels.data(), level.texels.size());
          }
        }
      }
    });
  }

  const CardBounds& bounds = job.bounds;
  const double width = bounds.right - bounds.left, height = bounds.top - bounds.bottom;
  density = std::min(density, most_texels / std::max(width, height));
  // Whole tiles, and rounding must not add one that has no room.
  const auto tilesOf = [&](double metres) {
    return std::clamp(uint32_t(std::ceil(metres * density / TILE)), 1u, most_texels / TILE);
  };
  const uint2 across{tilesOf(width), tilesOf(height)};
  const Float4 rect{float(bounds.left), float(bounds.bottom), float(bounds.left + across.x * TILE / density),
                    float(bounds.bottom + across.y * TILE / density)};
  const uint32_t directory_words = across.x * across.y * ISO_HEADINGS;

  for (uint32_t heading = 0; heading < ISO_HEADINGS; heading++) {
    const Basis basis = viewBasis(int(heading));
    const CardFrame frame{{float(basis.right.x), float(basis.right.y), float(basis.right.z)},
                          float(bounds.depth_radius),
                          {float(basis.up.x), float(basis.up.y), float(basis.up.z)},
                          0,
                          {float(basis.to_eye.x), float(basis.to_eye.y), float(basis.to_eye.z)},
                          0,
                          rect};
    const Buffer view = own(device_.buffer(sizeof frame, Place::shared));
    view.map<CardFrame>()[0] = frame;
    shop.drawing.run([&](Commands& commands) {
      commands.beginDrawing({{shop.colour.view}, {shop.surface.view}}, shop.depth.view,
                            across.x * TILE * SUPERSAMPLE, across.y * TILE * SUPERSAMPLE);
      for (const auto& mesh : shop.meshes) {
        commands.use(shop.capture, {view, nullptr, device_.samplers.capture, mesh.maps[0], mesh.maps[1], mesh.maps[2]});
        commands.push(mesh.leaf);
        std::array<VkBuffer, 4> buffers;
        for (size_t i = 0; i < 4; i++) buffers[i] = mesh.vertices[i].handle;
        const VkDeviceSize offsets[4] = {};
        vkCmdBindVertexBuffers(commands.handle, 0, 4, buffers.data(), offsets);
        vkCmdBindIndexBuffer(commands.handle, mesh.index.handle, 0, VK_INDEX_TYPE_UINT32);
        vkCmdDrawIndexed(commands.handle, mesh.count, 1, 0, 0, 0);
      }
      commands.endDrawing();
    });
    for (uint32_t row = 0, rows; row < across.y; row += rows) {
      rows = std::min(alignUp(tiles_at_once / across.x, 4u), across.y - row);
      const CardJob card{across, heading, directory_words, float(bounds.depth_radius * density), row, {}};
      const Buffer info = own(device_.buffer(sizeof card, Place::shared));
      info.map<CardJob>()[0] = card;
      shop.packing.run([&](Commands& commands) {
        if (heading == 0 && row == 0) {
          commands.fill(shop.directory, 0, 0, VkDeviceSize(directory_words) * 4);
          commands.fill(shop.tiles, 0, 0, 4);
          commands.sync();
        }
        commands.use(shop.encode, {info, shop.colour, shop.surface, shop.directory, shop.tiles});
        commands.dispatch((across.x + 7) / 8, (rows + 3) / 4);
      });
    }
  }

  // Only now is it known how much was written.
  shop.packing.run([&](Commands& commands) { commands.copy(shop.tiles, 0, shop.used, 0, 4); });
  const VkDeviceSize directory_bytes = VkDeviceSize(directory_words) * 4;
  const VkDeviceSize tile_bytes = VkDeviceSize(shop.used.map<uint32_t>()[0]) * 4;
  Card card{device_.buffer(directory_bytes + tile_bytes), rect, float(bounds.depth_radius), float(density)};
  shop.packing.run([&](Commands& commands) {
    commands.copy(shop.directory, 0, card.tiles, 0, directory_bytes);
    if (tile_bytes) commands.copy(shop.tiles, 4, card.tiles, directory_bytes, tile_bytes);
  });
  return card;
}

}  // namespace iso
