#include "render/paths.hpp"
#include <bit>
#include <cstring>
#include "all.hpp"

namespace iso {
namespace {
constexpr auto input = VK_BUFFER_USAGE_ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_BIT_KHR;
}

Paths::Paths(Device& device, Frames& frames, VkFormat format)
    : device_(device),
      frames_(frames),
      trace_(device, crowdPaths_spirv),
      perspective_(device, perspectivePaths_spirv),
      show_(device, presentVertex_spirv, showPaths_spirv, {.colours = {format}, .blend = true}) {}

void Paths::geometry(const iso_crowd& crowd) {
  const std::span vertices(crowd.vertices, crowd.vertex_count);
  const std::span indices(crowd.indices, crowd.index_count);
  if (crowd.geometry_id && revision_ == crowd.geometry_id) return;
  if (!revision_ && !crowd.geometry_id && old_vertices_.size() == vertices.size() && old_indices_.size() == indices.size() &&
      !std::memcmp(old_vertices_.data(), vertices.data(), vertices.size_bytes()) &&
      !std::memcmp(old_indices_.data(), indices.data(), indices.size_bytes()))
    return;
  std::array<std::vector<uint32_t>, ISO_MESH_PARTS> groups;
  for (uint32_t i = 0; i < indices.size(); i += 3) {
    const auto joint = vertices[indices[i]].joint;
    expect(joint == vertices[indices[i + 1]].joint && joint == vertices[indices[i + 2]].joint,
           "Every traced triangle must belong to one joint");
    { const auto& more_ = indices.subspan(i, 3); groups[joint].insert(groups[joint].end(), more_.begin(), more_.end()); }
  }
  auto positions = device_.buffer(vertices.size() * sizeof(Float3), Place::shared, input);
  auto xyz = positions.map<Float3>();
  for (size_t i = 0; i < vertices.size(); i++) {
    const float* p = vertices[i].position;
    xyz[i] = {p[0], p[1], p[2]};
  }
  indices_ = device_.buffer(indices.size_bytes(), Place::shared, input);
  auto dst = indices_.map<uint32_t>();
  uint32_t offset = 0;
  for (uint32_t j = 0; j < parts_.size(); j++) {
    start_[j] = offset;
    std::ranges::copy(groups[j], dst.begin() + offset);
    offset += uint32_t(groups[j].size());
  }
  Commands& cmd = frames_.commands();
  for (uint32_t j = 0; j < parts_.size(); j++) {
    const uint32_t n = uint32_t(groups[j].size() / 3);
    parts_[j] = n ? buildPart(device_, cmd, positions, crowd.vertex_count, indices_, start_[j], n) : Structure{};
  }
  cmd.sync();
  revision_ = crowd.geometry_id;
  if (!revision_) {
    old_vertices_.assign(vertices.begin(), vertices.end());
    old_indices_.assign(indices.begin(), indices.end());
  }
}

void Paths::draw(std::span<const Bound> rays, const Image& terrain, const iso_crowd& crowd, const Buffer& vertices,
                 uint32_t width, uint32_t height, const iso_perspective* lens) {
  expect(crowd.path_samples <= 64 && (!crowd.piece_count || crowd.pieces), "Invalid path samples or pieces");
  const auto* pose = lens ? lens->foreground : nullptr;
  const auto capacity = size_t(crowd.count) * ISO_CROWD_JOINTS + crowd.piece_count + (pose ? 1 : 0);
  expect(capacity <= 2097152 && crowd.index_count <= 0xffffff, "Too many traced parts");
  static_assert(sizeof(iso_crowd_vertex) == 52);
  geometry(crowd);
  auto& batch = batches_[frames_.turn()];
  if (batch.list.size < capacity * sizeof(VkAccelerationStructureInstanceKHR)) {
    const size_t n = std::bit_ceil(capacity);
    batch.list = device_.buffer(n * sizeof(VkAccelerationStructureInstanceKHR), Place::shared, input);
    batch.colours = device_.buffer(2 * n * sizeof(Float4), Place::shared);
  }
  const auto list = batch.list.map<VkAccelerationStructureInstanceKHR>();
  const auto colours = batch.colours.map<Float4>();
  uint32_t count = 0;
  uint8_t visibility = ISO_PRIMARY | ISO_INDIRECT;
  auto put = [&](uint32_t j, const float* m, Float4 tint, Float4 wear = Float4{}) {
    if (!parts_[j] || (m[0] == 0 && m[4] == 0 && m[8] == 0)) return;
    VkAccelerationStructureInstanceKHR item{};
    std::memcpy(item.transform.matrix, m, sizeof(item.transform.matrix));
    // A 24-bit index addresses triples. Store the triangle offset and
    // use the spare high bit to select the secondary rays of the receiver.
    const bool foreground = visibility == (ISO_PRIMARY | ISO_FOREGROUND);
    item.instanceCustomIndex = start_[j] / 3u | (foreground ? 0x800000u : 0u);
    item.mask = visibility == (ISO_PRIMARY | ISO_INDIRECT) ? visibility | ISO_FOREGROUND : visibility;
    item.accelerationStructureReference = parts_[j].address;
    list[count] = item;
    colours[2 * count] = tint;
    colours[2 * count + 1] = wear;
    count++;
  };
  for (const auto& actor : std::span(crowd.instances, crowd.count)) {
    if (lens && lens->instance_visibility) visibility = lens->instance_visibility[&actor - crowd.instances];
    const auto& c = actor.tint;
    const float s = .85f + .3f * actor.seed;
    const float* w = actor.weather_colour;
    for (uint32_t j = 0; j < ISO_CROWD_JOINTS; j++)
      put(j, actor.joints[j], {c[0] * s, c[1] * s, c[2] * s, actor.seed},
          {w[0], w[1], w[2], actor.weather_amount});
  }
  visibility = ISO_PRIMARY | ISO_INDIRECT;
  for (const auto& piece : std::span(crowd.pieces, crowd.piece_count)) {
    if (lens && lens->piece_visibility) visibility = lens->piece_visibility[&piece - crowd.pieces];
    expect(piece.joint < parts_.size(), "Invalid independent part");
    put(piece.joint, piece.transform, {piece.tint[0], piece.tint[1], piece.tint[2], .5f});
  }
  auto& cmd = frames_.commands();
  cmd.sync();
  if (pose) {
    static_assert(sizeof(iso_deformed_vertex) == 28);
    const auto upload = [&](Buffer& dst, const auto* data, size_t n) {
      const auto bytes = n * sizeof(*data);
      if (dst.size < bytes) dst = device_.buffer(std::bit_ceil(bytes), Place::shared, input);
      std::memcpy(dst.map<uint8_t>().data(), data, bytes);
    };
    upload(batch.posed_vertices, pose->vertices, pose->vertex_count);
    upload(batch.posed_indices, pose->indices, pose->index_count);
    rebuildPart(device_, cmd, batch.posed, scratch_, batch.posed_vertices, pose->vertex_count,
                sizeof(iso_deformed_vertex), batch.posed_indices, pose->index_count / 3);
    // Static parts have offsets below 0xffffff / 3. Reserve the last
    // index for this frame's deformed world-space geometry.
    VkAccelerationStructureInstanceKHR item{};
    for (int i = 0; i < 3; ++i) item.transform.matrix[i][i] = 1;
    item.instanceCustomIndex = 0xffffffu;
    item.mask = ISO_PRIMARY | ISO_FOREGROUND;
    item.accelerationStructureReference = batch.posed.address;
    list[count] = item;
    colours[2 * count] = {1, 1, 1, .5f};
    colours[2 * count + 1] = {};
    ++count;
  }
  rebuildTop(device_, cmd, top_, scratch_, batch.list, count);
  if (result_.desc.width != width || result_.desc.height != height) {
    const auto channel = [&] {
      return device_.image({.format = VK_FORMAT_R16G16B16A16_SFLOAT,
                            .width = width,
                            .height = height,
                            .usage = VK_IMAGE_USAGE_STORAGE_BIT});
    };
    result_ = channel();
    guide_ = channel();
    bounce_ = channel();
    response_ = channel();
    cmd.ready({&result_, &guide_, &bounce_, &response_});
  }
  view_ = rays[0];
  samples_ = crowd.path_samples;
  frames_.mark("moving geometry");
  pinhole_ = lens != nullptr;
  Bounds scene{top_.handle, vertices, indices_, batch.colours, terrain, result_, guide_, bounce_, response_};
  if (pinhole_) {
    scene.emplace_back(pose ? batch.posed_vertices : vertices);
    scene.emplace_back(pose ? batch.posed_indices : indices_);
  }
  cmd.use(pinhole_ ? perspective_ : trace_, rays, scene);
  cmd.push(std::array{width, height, crowd.path_samples, 0u});
  cmd.dispatch((width + 7) / 8, (height + 7) / 8);
  cmd.sync();
}

void Paths::composite() {
  auto& cmd = frames_.commands();
  cmd.use(show_, {view_, result_, guide_, bounce_, response_});
  cmd.push(std::array{result_.desc.width, result_.desc.height, samples_, uint32_t(pinhole_)});
  vkCmdDraw(cmd.handle, 3, 1, 0, 0);
}
}  // namespace iso
