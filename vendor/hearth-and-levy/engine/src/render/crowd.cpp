#include "render/crowd.hpp"

#include <bit>
#include <cstring>
#include "render/shared.hpp"
#include "all.hpp"
#include "base/error.hpp"

namespace iso {
namespace {
constexpr uint32_t side = 3072;
constexpr VkFormat rgba = VK_FORMAT_R8G8B8A8_UNORM;

Drawing mesh(bool sun) {
  Drawing d;
  d.depth = true;
  d.buffers = {{0, sizeof(iso_crowd_vertex), VK_VERTEX_INPUT_RATE_VERTEX}};
  d.attributes = {{0, 0, VK_FORMAT_R32G32B32_SFLOAT, offsetof(iso_crowd_vertex, position)},
                  {3, 0, VK_FORMAT_R32_UINT, offsetof(iso_crowd_vertex, joint)}};
  if (!sun) {
    d.attributes.push_back({1, 0, VK_FORMAT_R32G32B32_SFLOAT, offsetof(iso_crowd_vertex, normal)});
    d.attributes.push_back({2, 0, VK_FORMAT_R32G32B32A32_SFLOAT, offsetof(iso_crowd_vertex, albedo)});
    d.colours = {rgba};
  }
  return d;
}
}  // namespace

Crowd::Crowd(Device& device, Frames& frames, VkFormat shown, VkFormat output)
    : device_(device),
      frames_(frames),
      cast_(device, crowdSun_spirv, crowdDepth_spirv, mesh(true)),
      draw_(device, crowdVertex_spirv, crowdColour_spirv, mesh(false)),
      feet_(device, footVertex_spirv, footColour_spirv,
            {.topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP, .colours = {shown}, .blend = true}),
      resolve_(device, presentVertex_spirv, crowdResolve_spirv, {.colours = {shown}, .blend = true}),
      ui_(device, spriteVertex_spirv, spriteColour_spirv,
          {.topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP, .colours = {output}, .blend = true}),
      shown_(shown) {}

void Crowd::prepare(std::span<const Bound> rays, const Buffer& view, const Image& depth, const Image& light,
                    const iso_crowd* crowd, const iso_overlay* overlay, uint32_t width, uint32_t height,
                    const iso_perspective* lens, const Image* terrain_detail) {
  static_assert(sizeof(iso_crowd_instance) == sizeof(gpu::CrowdPose));
  static_assert(sizeof(iso_sprite) == sizeof(gpu::Sprite));
  Commands& cmd = frames_.commands();
  Batch& batch = batches_[frames_.turn()];
  const auto copy = [&](Buffer& to, const auto* data, size_t n) {
    const size_t bytes = n * sizeof(*data);
    expect(data && bytes && bytes <= (128u << 20), "Invalid crowd or overlay buffer");
    if (to.size < bytes) to = device_.buffer(std::bit_ceil(bytes), Place::shared);
    std::memcpy(to.map<uint8_t>().data(), data, bytes);
  };
  if (overlay) {
    expect(overlay->size >= sizeof(iso_overlay), "Invalid overlay");
    if (overlay->count) {
      expect(overlay->width % 4 == 0 && overlay->width <= 16384 && overlay->height <= 16384, "Invalid atlas");
      copy(batch.sprites, overlay->sprites, overlay->count);
      copy(batch.coverage, overlay->coverage, size_t(overlay->width) * overlay->height);
      if(overlay->colour_sheet){
        expect(overlay->sheet_width>0 && overlay->sheet_height>0 &&
               overlay->sheet_width<=8192 && overlay->sheet_height<=8192,"Invalid colour sheet");
        if(!overlay->sheet_id || batch.sheet_revision!=overlay->sheet_id){
          copy(batch.sheet,overlay->colour_sheet,size_t(overlay->sheet_width)*overlay->sheet_height*4);
          batch.sheet_revision=overlay->sheet_id;
        }
      }
    }
  }
  if (!crowd) return;
  expect(crowd->size >= sizeof(iso_crowd) && crowd->vertex_stride == sizeof(iso_crowd_vertex), "Invalid crowd layout");
  count_ = crowd->count;
  if (!count_ && !crowd->piece_count) return;
  expect((!count_ || crowd->instances) && (!crowd->piece_count || crowd->pieces), "Missing placements");
  expect(count_ <= 65536 && crowd->piece_count <= 1048576, "Too many placements");
  expect(crowd->index_count && crowd->index_count % 3 == 0 && crowd->index_count<=0xffffff && crowd->indices,
         "Invalid mesh indices");
  if (!crowd->geometry_id || batch.revision != crowd->geometry_id) {
    copy(batch.vertices, crowd->vertices, crowd->vertex_count);
    // Prefix sums give each part a contiguous index range for instanced raster draws.
    batch.first.fill(0);
    const auto input = std::span(crowd->indices, crowd->index_count);
    for (uint32_t i : input) expect(i < crowd->vertex_count, "Invalid mesh index");
    for (uint32_t i=0; i<input.size(); i+=3) {
      const auto part = crowd->vertices[input[i]].joint;
      expect(part < ISO_MESH_PARTS && crowd->vertices[input[i+1]].joint == part &&
             crowd->vertices[input[i+2]].joint == part, "Invalid rigid triangle");
      batch.first[part+1]+=3;
    }
    for (size_t i=1;i<batch.first.size();i++) batch.first[i]+=batch.first[i-1];
    auto next = batch.first;
    if(batch.indices.size<input.size_bytes()) batch.indices=device_.buffer(std::bit_ceil(input.size_bytes()),Place::shared);
    auto indices=batch.indices.map<uint32_t>();
    for(uint32_t i : input) indices[next[crowd->vertices[i].joint]++]=i;
    batch.revision=crowd->geometry_id;
  }
  // Perspective shadows come from ray intersections. Never read the overhead depth here.
  if (lens) count_ = 0;
  // The contact pass needs one float4 per figure, not a second copy of every joint.
  if (count_) {
    const size_t bytes = sizeof(Float4)*count_;
    if(batch.poses.size<bytes) batch.poses=device_.buffer(std::bit_ceil(bytes),Place::shared);
    auto feet=batch.poses.map<Float4>();
    for(uint32_t i=0;i<count_;++i){
      const auto& pose=crowd->instances[i];
      feet[i]={pose.foot[0],pose.foot[1],pose.foot[2],pose.selection};
    }
  }

  traced_ = crowd->path_samples > 0;
  if (traced_) {
    expect(device_.has_rays, "Crowd path tracing requires hardware ray queries");
    if (!paths_) paths_ = std::make_unique<Paths>(device_, frames_, shown_);
    paths_->draw(rays, terrain_detail ? *terrain_detail : depth, *crowd, batch.vertices, width, height,
                 lens);
    return;
  }

  struct Placement {
    float m[12];
    Float4 tint, base;
  };
  static_assert(sizeof(Placement)==5*sizeof(Float4));
  std::array<uint32_t, ISO_MESH_PARTS + 1> offsets{};
  // Count then scatter the active placements, skipping hidden joints and unused assets.
  const auto walk=[&](auto visit){
    for(const auto& actor : std::span(crowd->instances,count_)) {
      for(uint32_t j=0;j<ISO_CROWD_JOINTS;j++){
        const auto* m=actor.joints[j];
        if (m[0]!=0 || m[4]!=0 || m[8]!=0)
          visit(j,m,actor.tint,actor.seed,actor.foot[1]);
      }
    }
    for(const auto& piece : std::span(crowd->pieces,crowd->piece_count)){
      expect(piece.joint<ISO_MESH_PARTS, "Invalid rigid part");
      visit(piece.joint,piece.transform,piece.tint,.5f,piece.transform[7]);
    }
  };
  walk([&](uint32_t part,auto,auto,float,float){++offsets[part+1];});
  for(size_t j=1;j<offsets.size();j++) offsets[j]+=offsets[j-1];
  const size_t bytes=std::max(1u,offsets.back())*sizeof(Placement);
  expect(bytes <= (128u<<20), "Too many raster placements");
  if(batch.placements.size<bytes) batch.placements=device_.buffer(std::bit_ceil(bytes),Place::shared);
  auto packed=batch.placements.map<Placement>();
  auto cursor = offsets;
  walk([&](uint32_t part,const float* m,const float* tint,float seed,float base){
    auto& dst=packed[cursor[part]++];
    std::memcpy(dst.m,m,sizeof(dst.m));
    dst.tint={tint[0],tint[1],tint[2],seed};
    dst.base={base,0,0,0};
  });
  auto render=[&] {
    for(uint32_t j=0;j<ISO_MESH_PARTS;j++){
      auto length=batch.first[j+1]-batch.first[j];
      auto instances=offsets[j+1]-offsets[j];
      if(length && instances) vkCmdDrawIndexed(cmd.handle,length,instances,batch.first[j],0,offsets[j]);
    }
  };
  constexpr auto deep = VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT;
  if (!shadow_.view) {
    shadow_ = device_.image({.format = VK_FORMAT_D32_SFLOAT, .width = side, .height = side, .usage = deep});
    cmd.ready({&shadow_});
  }
  if (colour_.desc.width != width * 2 || colour_.desc.height != height * 2) {
    colour_ = device_.image(
        {.format = rgba, .width = width * 2, .height = height * 2, .usage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT});
    depth_ =
        device_.image({.format = VK_FORMAT_D32_SFLOAT, .width = width * 2, .height = height * 2, .usage = deep});
    cmd.ready({&colour_, &depth_});
  }
  const VkDeviceSize start = 0;
  vkCmdBindVertexBuffers(cmd.handle, 0, 1, &batch.vertices.handle, &start);
  vkCmdBindIndexBuffer(cmd.handle, batch.indices.handle, 0, VK_INDEX_TYPE_UINT32);
  cmd.beginDrawing({}, shadow_.view, side, side);
  cmd.use(cast_, {view, batch.placements});
  render();
  cmd.endDrawing();
  cmd.sync();
  cmd.beginDrawing({{colour_.view}}, depth_.view, width * 2, height * 2);
  cmd.use(draw_, {view, batch.placements, shadow_, depth, light});
  render();
  cmd.endDrawing();
  cmd.sync();
}

void Crowd::composite(const Buffer& view, const Image& depth) {
  Commands& cmd = frames_.commands();
  if(count_){
    cmd.use(feet_, {view, batches_[frames_.turn()].poses, nullptr, depth});
    vkCmdDraw(cmd.handle, 4, count_, 0, 0);
  }
  if (traced_) return paths_->composite();
  cmd.use(resolve_, {view, nullptr, shadow_, depth, nullptr, colour_});
  vkCmdDraw(cmd.handle, 3, 1, 0, 0);
}

void Crowd::overlay(const iso_overlay& overlay, uint32_t width, uint32_t height) {
  Commands& cmd = frames_.commands();
  const Batch& batch = batches_[frames_.turn()];
  cmd.use(ui_, {batch.sprites, batch.coverage,overlay.colour_sheet?batch.sheet:batch.coverage});
  cmd.push(std::array{width, height, overlay.width, overlay.height,overlay.colour_sheet?overlay.sheet_width:1u,
                        overlay.colour_sheet?overlay.sheet_height:1u,0u,0u});
  vkCmdDraw(cmd.handle, 4, overlay.count, 0, 0);
}
}  // namespace iso
