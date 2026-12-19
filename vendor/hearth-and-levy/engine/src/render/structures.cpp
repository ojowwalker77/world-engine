#include "render/structures.hpp"

namespace iso {

using namespace gpu;

namespace {

constexpr auto build_input = VK_BUFFER_USAGE_ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_BIT_KHR;
constexpr auto bottom = VK_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL_KHR;

VkAccelerationStructureBuildGeometryInfoKHR buildOf(const VkAccelerationStructureGeometryKHR& geometry,
                                                    VkAccelerationStructureTypeKHR type,
                                                    VkBuildAccelerationStructureFlagsKHR flags) {
  VkAccelerationStructureBuildGeometryInfoKHR build{VK_STRUCTURE_TYPE_ACCELERATION_STRUCTURE_BUILD_GEOMETRY_INFO_KHR};
  build.type = type;
  build.flags = flags;
  build.mode = VK_BUILD_ACCELERATION_STRUCTURE_MODE_BUILD_KHR;
  build.geometryCount = 1;
  build.pGeometries = &geometry;
  return build;
}

VkAccelerationStructureBuildSizesInfoKHR sizesOf(Device& device, const VkAccelerationStructureBuildGeometryInfoKHR& build,
                                                 uint32_t count) {
  VkAccelerationStructureBuildSizesInfoKHR sizes{VK_STRUCTURE_TYPE_ACCELERATION_STRUCTURE_BUILD_SIZES_INFO_KHR};
  vkGetAccelerationStructureBuildSizesKHR(device.handle, VK_ACCELERATION_STRUCTURE_BUILD_TYPE_DEVICE_KHR, &build, &count,
                                          &sizes);
  return sizes;
}

// Memory that a build works in, aligned as the card wants it.
struct Scratch {
  Scratch(Device& device, VkDeviceSize bytes) : buffer(device.buffer(bytes + device.scratch_alignment)) {
    address = alignUp<VkDeviceAddress>(buffer.address, device.scratch_alignment);
  }
  Buffer buffer;
  VkDeviceAddress address;
};

void build(Commands& commands, VkAccelerationStructureBuildGeometryInfoKHR& info, const Structure& into,
           const Scratch& scratch, uint32_t count) {
  info.dstAccelerationStructure = into.handle;
  info.scratchData.deviceAddress = scratch.address;
  const VkAccelerationStructureBuildRangeInfoKHR range{count, 0, 0, 0};
  const auto* ranges = &range;
  vkCmdBuildAccelerationStructuresKHR(commands.handle, 1, &info, &ranges);
}

VkAccelerationStructureGeometryKHR trianglesOf(const Buffer& corners, uint32_t count, const Buffer& index) {
  VkAccelerationStructureGeometryKHR geometry{VK_STRUCTURE_TYPE_ACCELERATION_STRUCTURE_GEOMETRY_KHR};
  geometry.geometryType = VK_GEOMETRY_TYPE_TRIANGLES_KHR;
  auto& triangles = geometry.geometry.triangles;
  triangles = {VK_STRUCTURE_TYPE_ACCELERATION_STRUCTURE_GEOMETRY_TRIANGLES_DATA_KHR};
  triangles.vertexFormat = VK_FORMAT_R32G32B32_SFLOAT;
  triangles.vertexData.deviceAddress = corners.address;
  triangles.vertexStride = sizeof(Float3);
  triangles.maxVertex = count - 1;
  triangles.indexType = VK_INDEX_TYPE_UINT32;
  triangles.indexData.deviceAddress = index.address;
  return geometry;
}

}  // namespace

// --- Structures -------------------------------------------------------------

Structure::Structure(Device& device, VkAccelerationStructureTypeKHR type, VkDeviceSize bytes)
    : memory(device.buffer(bytes, Place::card, VK_BUFFER_USAGE_ACCELERATION_STRUCTURE_STORAGE_BIT_KHR)),
      device_(&device) {
  VkAccelerationStructureCreateInfoKHR info{VK_STRUCTURE_TYPE_ACCELERATION_STRUCTURE_CREATE_INFO_KHR};
  info.buffer = memory.handle;
  info.size = bytes;
  info.type = type;
  check(vkCreateAccelerationStructureKHR(device.handle, &info, nullptr, &handle), "Making a structure for rays");
  VkAccelerationStructureDeviceAddressInfoKHR where{VK_STRUCTURE_TYPE_ACCELERATION_STRUCTURE_DEVICE_ADDRESS_INFO_KHR};
  where.accelerationStructure = handle;
  address = vkGetAccelerationStructureDeviceAddressKHR(device.handle, &where);
}

Structure::~Structure() {
  if (!handle) return;
  const auto free = [device = device_->handle, handle = handle] {
    vkDestroyAccelerationStructureKHR(device, handle, nullptr);
  };
  if (memory.at_once) free();
  else device_->afterUse(free);
}

void Structure::swap(Structure& other) noexcept {
  std::swap(handle, other.handle);
  std::swap(address, other.address);
  std::swap(memory, other.memory);
  std::swap(device_, other.device_);
}

Micromap::Micromap(Device& device, VkDeviceSize bytes)
    : memory(device.buffer(bytes, Place::card, VK_BUFFER_USAGE_MICROMAP_STORAGE_BIT_EXT)), device_(&device) {
  VkMicromapCreateInfoEXT info{VK_STRUCTURE_TYPE_MICROMAP_CREATE_INFO_EXT};
  info.buffer = memory.handle;
  info.size = bytes;
  info.type = VK_MICROMAP_TYPE_OPACITY_MICROMAP_EXT;
  check(vkCreateMicromapEXT(device.handle, &info, nullptr, &handle), "Making the outlines of leaves");
}

Micromap::~Micromap() {
  if (handle) device_->afterUse([device = device_->handle, handle = handle] { vkDestroyMicromapEXT(device, handle, nullptr); });
}

void Micromap::swap(Micromap& other) noexcept {
  std::swap(handle, other.handle);
  std::swap(memory, other.memory);
  std::swap(device_, other.device_);
}

Structure buildPart(Device& device, Commands& commands, const Buffer& positions, uint32_t points,
                    const Buffer& index, uint32_t start, uint32_t count) {
  auto geometry = trianglesOf(positions, points, index);
  geometry.geometry.triangles.indexData.deviceAddress += start * sizeof(uint32_t);
  geometry.flags = VK_GEOMETRY_OPAQUE_BIT_KHR;
  auto info = buildOf(geometry, bottom, VK_BUILD_ACCELERATION_STRUCTURE_PREFER_FAST_TRACE_BIT_KHR);
  const auto sizes = sizesOf(device, info, count);
  Structure part(device, bottom, sizes.accelerationStructureSize);
  Scratch scratch(device, sizes.buildScratchSize);
  build(commands, info, part, scratch, count);
  return part;
}

// Dynamic geometry can change topology. Keep device memory across frames,
// using a fast rebuild for both the posed triangles and their instance list.
static void rebuild(Device& device, Commands& commands, Structure& target, Buffer& scratch,
                    const VkAccelerationStructureGeometryKHR& geometry, VkAccelerationStructureTypeKHR type,
                    uint32_t count) {
  auto info = buildOf(geometry, type, VK_BUILD_ACCELERATION_STRUCTURE_PREFER_FAST_BUILD_BIT_KHR);
  const auto sizes = sizesOf(device, info, count);
  if (target.memory.size < sizes.accelerationStructureSize)
    target = Structure(device, type, sizes.accelerationStructureSize);
  if (scratch.size < sizes.buildScratchSize + device.scratch_alignment)
    scratch = device.buffer(sizes.buildScratchSize + device.scratch_alignment);
  info.dstAccelerationStructure = target.handle;
  info.scratchData.deviceAddress = alignUp<VkDeviceAddress>(scratch.address, device.scratch_alignment);
  const VkAccelerationStructureBuildRangeInfoKHR range{count, 0, 0, 0};
  const auto* ranges = &range;
  vkCmdBuildAccelerationStructuresKHR(commands.handle, 1, &info, &ranges);
  commands.sync();
}

void rebuildPart(Device& device, Commands& commands, Structure& part, Buffer& scratch,
                 const Buffer& vertices, uint32_t points, uint32_t stride, const Buffer& indices, uint32_t count) {
  auto geometry = trianglesOf(vertices, points, indices);
  geometry.geometry.triangles.vertexStride = stride;
  geometry.flags = VK_GEOMETRY_OPAQUE_BIT_KHR;
  rebuild(device, commands, part, scratch, geometry, bottom, count);
}

void rebuildTop(Device& device, Commands& commands, Structure& top, Buffer& scratch,
                const Buffer& list, uint32_t count) {
  VkAccelerationStructureGeometryKHR geometry{VK_STRUCTURE_TYPE_ACCELERATION_STRUCTURE_GEOMETRY_KHR};
  geometry.geometryType = VK_GEOMETRY_TYPE_INSTANCES_KHR;
  geometry.geometry.instances = {VK_STRUCTURE_TYPE_ACCELERATION_STRUCTURE_GEOMETRY_INSTANCES_DATA_KHR};
  geometry.geometry.instances.data.deviceAddress = list.address;
  rebuild(device, commands, top, scratch, geometry, VK_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL_KHR, count);
}

// --- Species ----------------------------------------------------------------

RayBody buildBody(Device& device, Bench& bench, Uploads& uploads, const Outline& outline) {
  RayBody body;
  const auto input = [&](const auto& list, VkBufferUsageFlags usage) {
    return own(device.buffer(std::span(list).size_bytes(), Place::card, usage));
  };
  const Buffer corners = input(outline.positions, build_input), index = input(outline.index, build_input);
  const Buffer cut_of = input(outline.cut_of, build_input);
  const Buffer bits = input(outline.bits, VK_BUFFER_USAGE_MICROMAP_BUILD_INPUT_READ_ONLY_BIT_EXT);
  body.triangles = device.buffer(std::span(outline.triangles).size_bytes());

  // How many outlines there are of each level of detail, and by how many triangles they are used.
  std::vector<VkMicromapTriangleEXT> cuts;
  std::vector<VkMicromapUsageEXT> made, used;
  const auto count = [](std::vector<VkMicromapUsageEXT>& usages, uint32_t level) {
    auto found = std::ranges::find(usages, level, &VkMicromapUsageEXT::subdivisionLevel);
    if (found == usages.end()) found = usages.insert(found, {0, level, VK_OPACITY_MICROMAP_FORMAT_2_STATE_EXT});
    found->count++;
  };
  for (const auto& [offset, level] : outline.cuts) {
    cuts.push_back({offset, level, VK_OPACITY_MICROMAP_FORMAT_2_STATE_EXT});
    count(made, level);
  }
  for (const int32_t cut : outline.cut_of)
    if (cut >= 0) count(used, outline.cuts[size_t(cut)].level);
  const Buffer cut_list = input(cuts, VK_BUFFER_USAGE_MICROMAP_BUILD_INPUT_READ_ONLY_BIT_EXT);

  uploads.reset();
  bench.run([&](Commands& commands) {
    uploads.write(commands, corners, 0, std::span<const Float3>(outline.positions));
    uploads.write(commands, index, 0, std::span<const uint32_t>(outline.index));
    uploads.write(commands, cut_of, 0, std::span<const int32_t>(outline.cut_of));
    uploads.write(commands, bits, 0, std::span<const uint8_t>(outline.bits));
    uploads.write(commands, cut_list, 0, std::span<const VkMicromapTriangleEXT>(cuts));
    uploads.write(commands, body.triangles, 0, std::span<const RayTriangle>(outline.triangles));
  });

  const bool has_cuts = std::ranges::any_of(outline.cut_of, [](int32_t cut) { return cut != Outline::solid; });
  if (!cuts.empty()) {
    VkMicromapBuildInfoEXT info{VK_STRUCTURE_TYPE_MICROMAP_BUILD_INFO_EXT};
    info.type = VK_MICROMAP_TYPE_OPACITY_MICROMAP_EXT;
    info.flags = VK_BUILD_MICROMAP_PREFER_FAST_TRACE_BIT_EXT;
    info.mode = VK_BUILD_MICROMAP_MODE_BUILD_EXT;
    info.usageCountsCount = uint32_t(made.size());
    info.pUsageCounts = made.data();
    info.data.deviceAddress = bits.address;
    info.triangleArray.deviceAddress = cut_list.address;
    info.triangleArrayStride = sizeof(VkMicromapTriangleEXT);
    VkMicromapBuildSizesInfoEXT sizes{VK_STRUCTURE_TYPE_MICROMAP_BUILD_SIZES_INFO_EXT};
    vkGetMicromapBuildSizesEXT(device.handle, VK_ACCELERATION_STRUCTURE_BUILD_TYPE_DEVICE_KHR, &info, &sizes);
    body.micromap = Micromap(device, sizes.micromapSize);
    Scratch scratch(device, sizes.buildScratchSize);
    scratch.buffer.at_once = true;
    info.dstMicromap = body.micromap.handle;
    info.scratchData.deviceAddress = scratch.address;
    bench.run([&](Commands& commands) { vkCmdBuildMicromapsEXT(commands.handle, 1, &info); });
  }

  VkAccelerationStructureGeometryKHR geometry = trianglesOf(corners, uint32_t(outline.positions.size()), index);
  VkAccelerationStructureTrianglesOpacityMicromapEXT leaves{
      VK_STRUCTURE_TYPE_ACCELERATION_STRUCTURE_TRIANGLES_OPACITY_MICROMAP_EXT};
  if (has_cuts) {
    leaves.indexType = VK_INDEX_TYPE_UINT32;
    leaves.indexBuffer.deviceAddress = cut_of.address;
    leaves.indexStride = sizeof(int32_t);
    leaves.usageCountsCount = uint32_t(used.size());
    leaves.pUsageCounts = used.data();
    leaves.micromap = body.micromap.handle;
    geometry.geometry.triangles.pNext = &leaves;
  } else {
    geometry.flags = VK_GEOMETRY_OPAQUE_BIT_KHR;
  }
  auto info = buildOf(geometry, bottom,
                      VK_BUILD_ACCELERATION_STRUCTURE_PREFER_FAST_TRACE_BIT_KHR |
                          VK_BUILD_ACCELERATION_STRUCTURE_ALLOW_COMPACTION_BIT_KHR);
  const auto count_of_triangles = uint32_t(outline.index.size() / 3);
  const auto sizes = sizesOf(device, info, count_of_triangles);
  Structure rough(device, bottom, sizes.accelerationStructureSize);
  rough.memory.at_once = true;
  Scratch scratch(device, sizes.buildScratchSize);
  scratch.buffer.at_once = true;

  // Built in a generous space first. How little it really needs is only known afterwards.
  VkQueryPoolCreateInfo asking{VK_STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO};
  asking.queryType = VK_QUERY_TYPE_ACCELERATION_STRUCTURE_COMPACTED_SIZE_KHR;
  asking.queryCount = 1;
  VkQueryPool query = nullptr;
  check(vkCreateQueryPool(device.handle, &asking, nullptr, &query), "Making a structure for rays");
  bench.run([&](Commands& commands) {
    vkCmdResetQueryPool(commands.handle, query, 0, 1);
    build(commands, info, rough, scratch, count_of_triangles);
    commands.sync();
    vkCmdWriteAccelerationStructuresPropertiesKHR(commands.handle, 1, &rough.handle, asking.queryType, query, 0);
  });
  VkDeviceSize needed = 0;
  const VkResult result =
      vkGetQueryPoolResults(device.handle, query, 0, 1, 8, &needed, 8, VK_QUERY_RESULT_64_BIT | VK_QUERY_RESULT_WAIT_BIT);
  vkDestroyQueryPool(device.handle, query, nullptr);
  check(result, "Making a structure for rays");
  body.structure = Structure(device, bottom, needed);
  bench.run([&](Commands& commands) {
    VkCopyAccelerationStructureInfoKHR copy{VK_STRUCTURE_TYPE_COPY_ACCELERATION_STRUCTURE_INFO_KHR};
    copy.src = rough.handle;
    copy.dst = body.structure.handle;
    copy.mode = VK_COPY_ACCELERATION_STRUCTURE_MODE_COMPACT_KHR;
    vkCmdCopyAccelerationStructureKHR(commands.handle, &copy);
  });
  return body;
}

// --- The world --------------------------------------------------------------

RayScene::RayScene(Device& device, Frames& frames) : device_(device), frames_(frames) {
  std::vector<uint32_t> index;
  for (uint32_t z = 0; z < CHUNK_TEXELS; z++)
    for (uint32_t x = 0; x < CHUNK_TEXELS; x++) {
      const uint32_t a = z * side + x;  // in the same halves as terrainVertex in gbuffer.slang
      for (const uint32_t corner : {a, a + side, a + 1, a + 1, a + side, a + side + 1}) index.push_back(corner);
    }
  ground_index_ = device.buffer(std::span(index).size_bytes(), Place::card, build_input);
  frames.uploads().write(frames.commands(), ground_index_, 0, std::span<const uint32_t>(index));
  frames.commands().sync();
  place({});
}

void RayScene::setGround(uint32_t slot, std::span<const Float3> corners) {
  Commands& commands = frames_.commands();
  const Buffer points = device_.buffer(corners.size_bytes(), Place::card, build_input);
  frames_.uploads().write(commands, points, 0, corners);
  commands.sync();
  VkAccelerationStructureGeometryKHR geometry = trianglesOf(points, uint32_t(corners.size()), ground_index_);
  geometry.flags = VK_GEOMETRY_OPAQUE_BIT_KHR;
  auto info = buildOf(geometry, bottom, VK_BUILD_ACCELERATION_STRUCTURE_PREFER_FAST_TRACE_BIT_KHR);
  constexpr uint32_t count = CHUNK_TEXELS * CHUNK_TEXELS * 2;
  const auto sizes = sizesOf(device_, info, count);
  ground_[slot] = Structure(device_, bottom, sizes.accelerationStructureSize);
  const Scratch scratch(device_, sizes.buildScratchSize);
  build(commands, info, ground_[slot], scratch, count);
}

void RayScene::place(std::span<const Standing> standing) {
  std::vector<VkAccelerationStructureInstanceKHR> all;
  all.reserve(standing.size() + ground_.size());
  const auto add = [&](const Structure& structure, const VkTransformMatrixKHR& place, uint32_t number) {
    VkAccelerationStructureInstanceKHR item{};
    item.transform = place;
    item.instanceCustomIndex = number;
    item.mask = 0xff;
    item.flags = VK_GEOMETRY_INSTANCE_TRIANGLE_FACING_CULL_DISABLE_BIT_KHR;
    item.accelerationStructureReference = structure.address;
    all.push_back(item);
  };
  constexpr VkTransformMatrixKHR here{{{1, 0, 0, 0}, {0, 1, 0, 0}, {0, 0, 1, 0}}};
  for (const Structure& ground : ground_)
    if (ground) add(ground, here, GROUND_HIT);
  std::vector<RayThing> things;
  for (const auto& [body, place] : standing) {
    add(body->structure, place, uint32_t(things.size()));
    const double s = place.matrix[0][2], c = place.matrix[0][0], size = std::max(1e-9, std::hypot(s, c));
    things.push_back({body->triangles.address, float(s / size), float(c / size)});
  }

  Commands& commands = frames_.commands();
  commands.sync();
  const std::span items(all);
  things_ = device_.buffer(std::span(things).size_bytes());
  frames_.uploads().write(commands, things_, 0, std::span<const RayThing>(things));
  const Buffer list = device_.buffer(items.size_bytes(), Place::card, build_input);
  frames_.uploads().write(commands, list, 0, std::span<const VkAccelerationStructureInstanceKHR>(items));
  commands.sync();
  VkAccelerationStructureGeometryKHR geometry{VK_STRUCTURE_TYPE_ACCELERATION_STRUCTURE_GEOMETRY_KHR};
  geometry.geometryType = VK_GEOMETRY_TYPE_INSTANCES_KHR;
  geometry.geometry.instances = {VK_STRUCTURE_TYPE_ACCELERATION_STRUCTURE_GEOMETRY_INSTANCES_DATA_KHR};
  geometry.geometry.instances.data.deviceAddress = list.address;
  constexpr auto type = VK_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL_KHR;
  auto info = buildOf(geometry, type, VK_BUILD_ACCELERATION_STRUCTURE_PREFER_FAST_TRACE_BIT_KHR);
  const auto count = uint32_t(all.size());
  const auto sizes = sizesOf(device_, info, count);
  top_ = Structure(device_, type, sizes.accelerationStructureSize);
  const Scratch scratch(device_, sizes.buildScratchSize);
  build(commands, info, top_, scratch, count);
  commands.sync();
}

uint64_t RayScene::bytes() const {
  uint64_t bytes = top_.memory.size;
  for (const Structure& ground : ground_) bytes += ground.memory.size;
  return bytes;
}

}  // namespace iso
