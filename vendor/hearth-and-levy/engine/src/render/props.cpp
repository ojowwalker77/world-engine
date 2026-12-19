#include "render/props.hpp"

#include <limits>

#include "all.hpp"

namespace iso {

namespace {

Vec3 wide(const Float3& v) { return {v.x, v.y, v.z}; }

Vec3 cross(Vec3 a, Vec3 b) { return {a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }

Drawing drawing() {
  Drawing drawing{.buffers = {{0, sizeof(SkinnedVertex), VK_VERTEX_INPUT_RATE_VERTEX},
                              {1, sizeof(Matrix), VK_VERTEX_INPUT_RATE_INSTANCE}},
                  .attributes = {{0, 0, VK_FORMAT_R32G32B32_SFLOAT, offsetof(SkinnedVertex, position)},
                                 {1, 0, VK_FORMAT_R8G8B8A8_SNORM, offsetof(SkinnedVertex, normal)},
                                 {2, 0, VK_FORMAT_R16G16B16A16_UNORM, offsetof(SkinnedVertex, colour)}},
                  .colours = {VK_FORMAT_R8G8B8A8_UNORM, VK_FORMAT_R16G16B16A16_SFLOAT},
                  .depth = true};
  for (uint32_t column = 0; column < 4; column++)
    drawing.attributes.push_back({6 + column, 1, VK_FORMAT_R32G32B32A32_SFLOAT, column * 16});
  return drawing;
}

// A painted mesh as a model without pictures.
Outline outlineOf(const SkinnedMesh& mesh) {
  Part part;
  part.albedo = {{255, 255, 255, 255}, 1, 1, {}};
  part.index = mesh.indices;
  for (const SkinnedVertex& vertex : mesh.vertices) {
    part.positions.push_back(vertex.position);
    part.uvs.push_back({});
    part.colours.push_back({vertex.colour[0] / 65535.0f, vertex.colour[1] / 65535.0f, vertex.colour[2] / 65535.0f});
  }
  return outlineOf(std::vector{std::move(part)});
}

}  // namespace

Props::Props(Device& device, Frames& frames)
    : device_(device), frames_(frames), program_(device, rigidVertex_spirv, rigidFragment_spirv, drawing()) {}

void Props::place(std::pair<uint32_t, uint32_t> key, const SkinnedMesh& mesh, std::span<const Matrix> places) {
  auto found = kinds_.find(key);
  if (found == kinds_.end()) {
    if (places.empty()) return;
    found = kinds_.emplace(key, Kind{}).first;
    Kind& kind = found->second;
    const std::span vertices(mesh.vertices);
    const std::span indices(mesh.indices);
    kind.vertices = device_.buffer(vertices.size_bytes());
    kind.indices = device_.buffer(indices.size_bytes());
    kind.index_count = uint32_t(indices.size());
    frames_.uploads().write(frames_.commands(), kind.vertices, 0, vertices);
    frames_.uploads().write(frames_.commands(), kind.indices, 0, indices);
    if (device_.has_rays) {
      Bench bench(device_, device_.compute);
      Uploads uploads(device_, 1 << 20);
      kind.body = buildBody(device_, bench, uploads, outlineOf(mesh));
    }
  }
  Kind& kind = found->second;
  if (std::ranges::equal(kind.places, places, {}, &Matrix::m, &Matrix::m)) return;
  kind.places.assign(places.begin(), places.end());
  if (!places.empty()) {
    kind.transforms = device_.buffer(places.size_bytes());
    frames_.uploads().write(frames_.commands(), kind.transforms, 0, places);
  }
  frames_.commands().sync();
  version++;
}

void Props::draw(Commands& commands, const Buffer& view) {
  bool is_bound = false;
  for (const auto& [key, kind] : kinds_) {
    if (kind.places.empty()) continue;
    if (!std::exchange(is_bound, true)) commands.use(program_, {view});
    const VkBuffer buffers[] = {kind.vertices.handle, kind.transforms.handle};
    const VkDeviceSize offsets[2] = {};
    vkCmdBindVertexBuffers(commands.handle, 0, 2, buffers, offsets);
    vkCmdBindIndexBuffer(commands.handle, kind.indices.handle, 0, VK_INDEX_TYPE_UINT32);
    vkCmdDrawIndexed(commands.handle, kind.index_count, uint32_t(kind.places.size()), 0, 0, 0);
  }
}

std::vector<Props::Thing> Props::things() const {
  std::vector<Thing> all;
  for (const auto& [key, kind] : kinds_)
    if (kind.body.structure)
      for (const Matrix& place : kind.places) all.push_back({&kind.body, place});
  return all;
}

// By Moller and Trumbore, in the frame of the mesh. Rigid places keep distances as they are.
double distanceTo(const SkinnedMesh& mesh, const Matrix& place, Vec3 origin, Vec3 direction) {
  const auto inward = [&](Vec3 v) {
    Vec3 out;
    for (int k = 0; k < 3; k++) {
      const size_t at = size_t(k) * 4;
      const Vec3 axis{place[at], place[at + 1], place[at + 2]};
      out[k] = dot(v, axis) / dot(axis, axis);
    }
    return out;
  };
  const Vec3 from = inward(origin - place.place()), along = inward(direction);
  double nearest = std::numeric_limits<double>::infinity();
  for (size_t i = 0; i + 2 < mesh.indices.size(); i += 3) {
    const Vec3 a = wide(mesh.vertices[mesh.indices[i]].position);
    const Vec3 ab = wide(mesh.vertices[mesh.indices[i + 1]].position) - a;
    const Vec3 ac = wide(mesh.vertices[mesh.indices[i + 2]].position) - a;
    const Vec3 p = cross(along, ac);
    const double area = dot(ab, p);
    if (std::abs(area) < 1e-12) continue;
    const Vec3 t = from - a, q = cross(t, ab);
    const double u = dot(t, p) / area, v = dot(along, q) / area, distance = dot(ac, q) / area;
    if (u >= 0 && v >= 0 && u + v <= 1 && distance >= 0) nearest = std::min(nearest, distance);
  }
  return nearest;
}

}  // namespace iso
