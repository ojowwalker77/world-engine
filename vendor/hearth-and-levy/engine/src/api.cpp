// The functions of iso.h. Each one checks what it is given, calls the engine, and turns errors into codes.
#include <new>

#include "engine.hpp"

struct iso_engine : iso::Engine {
  using Engine::Engine;
};

namespace {

thread_local std::string last_error;

template <typename Work>
iso_result guard(Work&& work) noexcept {
  try {
    work();
    last_error.clear();
    return ISO_OK;
  } catch (const iso::Error& error) {
    last_error = error.what();
    return error.code;
  } catch (const std::bad_alloc&) {
    last_error = "Out of memory";
    return ISO_ERROR_MEMORY;
  } catch (const std::exception& error) {
    last_error = error.what();
    return ISO_ERROR_INTERNAL;
  }
}

// The same for functions that need an engine and some pointers.
template <typename Work, typename... Pointers>
iso_result with(iso_engine* engine, Work&& work, Pointers... pointers) noexcept {
  return guard([&] {
    iso::expect(engine != nullptr, "The engine is missing");
    iso::expect((... && (pointers != nullptr)), "A pointer is missing");
    work();
  });
}

// Programs built with another version of the header may know fewer fields, or more. Those they do not
// know are zero.
template <typename T>
T read(const T* from) {
  iso::expect(from && from->size >= sizeof(uint32_t), "A structure is missing or does not say its size");
  T whole{};
  std::memcpy(&whole, from, std::min<size_t>(from->size, sizeof(T)));
  whole.size = sizeof(T);
  return whole;
}

template <typename T>
void write(T* to, const T& from) {
  const uint32_t size = to->size;
  std::memcpy(to, &from, std::min<size_t>(size, sizeof(T)));
  to->size = size;
}

iso::Vec3 vector(const double* v) { return {v[0], v[1], v[2]}; }

void store(double* to, iso::Vec3 from) {
  for (int i = 0; i < 3; i++) to[i] = from[i];
}

size_t jointOf(const iso::Actor& actor, const char* name) {
  const int joint = actor.skeleton ? actor.skeleton->find(name) : -1;
  if (joint < 0) iso::fail(ISO_ERROR_NOT_FOUND, "There is no joint {}", name);
  return size_t(joint);
}

}  // namespace

extern "C" {

const char* iso_last_error(void) { return last_error.c_str(); }

uint32_t iso_version(void) { return ISO_VERSION; }

iso_result iso_engine_create(const iso_engine_desc* desc, iso_engine** out) {
  return guard([&] {
    iso::expect(out != nullptr, "A pointer is missing");
    *out = nullptr;
    *out = new iso_engine(read(desc));
  });
}

void iso_engine_destroy(iso_engine* engine) { delete engine; }

iso_result iso_engine_resize(iso_engine* engine, uint32_t width, uint32_t height) {
  return with(engine, [&] { engine->resize(width, height, width, height); });
}

iso_result iso_engine_resize_scaled(iso_engine* engine, uint32_t width, uint32_t height, uint32_t render_width,
                                    uint32_t render_height) {
  return with(engine, [&] { engine->resize(width, height, render_width ? render_width : width,
                                           render_height ? render_height : height); });
}

iso_result iso_engine_get_info(iso_engine* engine, iso_engine_info* info) {
  return with(engine, [&] {
    iso_engine_info all = read(info);
    engine->describe(all);
    write(info, all);
  }, info);
}

iso_result iso_world_create(iso_engine* engine, const iso_world_desc* desc) {
  return with(engine, [&] { engine->createWorld(read(desc)); });
}

iso_result iso_species_add(iso_engine* engine, const iso_species_desc* desc, iso_species* out) {
  return with(engine, [&] { *out = engine->addSpecies(read(desc)) + 1; }, out);
}

iso_result iso_species_state(iso_engine* engine, iso_species species) {
  return with(engine, [&] {
    const auto& kind = engine->species(species - 1);
    if (!kind.error.empty()) iso::fail(ISO_ERROR_INTERNAL, "{}: {}", kind.name, kind.error);
    if (!kind.is_ready) iso::fail(ISO_ERROR_NOT_READY, "{} is not ready yet", kind.name);
  });
}

iso_result iso_window_show(iso_engine* engine, int32_t i, int32_t j, const iso_chunk* chunks, uint32_t chunk_count) {
  return with(engine, [&] {
    iso::expect(chunks || !chunk_count, "The chunks are missing");
    engine->land().show(i, j, {chunks, chunk_count});
  });
}

int32_t iso_window_holds(iso_engine* engine, int32_t i, int32_t j) {
  bool holds = false;
  with(engine, [&] { holds = engine->land().holds(i, j); });
  return holds;
}

iso_result iso_ground_at(iso_engine* engine, double x, double z, float* ground, float* water) {
  return with(engine, [&] {
    const auto& land = engine->land();
    if (!land.covers(x, z)) iso::fail(ISO_ERROR_NOT_READY, "The land there is not loaded");
    if (ground) *ground = float(land.groundHeight(x, z));
    if (water) *water = float(land.waterLevel(x, z));
  });
}

iso_result iso_plant_tilt(iso_engine* engine, int32_t i, int32_t j, uint32_t plant, float angle, float heading) {
  return with(engine, [&] { engine->land().tilt(i, j, plant, angle, heading); });
}

iso_result iso_render(iso_engine* engine, const iso_frame* frame, uint32_t* still) {
  return with(engine, [&] {
    const bool is_still = engine->render(read(frame));
    if (still) *still = is_still;
  });
}

iso_result iso_read_pixels(iso_engine* engine, uint8_t* pixels, size_t bytes) {
  return with(engine, [&] {
    const auto all = engine->pixels();
    iso::expect(bytes == all.size(), "The picture has {} bytes, not {}", all.size(), bytes);
    std::memcpy(pixels, all.data(), bytes);
  }, pixels);
}

iso_result iso_pick(iso_engine* engine, const iso_camera* camera, double x, double y, double out[3]) {
  return with(engine, [&] { store(out, engine->pick(*camera, x, y)); }, camera, out);
}

iso_result iso_camera_snap(iso_engine* engine, const iso_camera* camera, double out[3]) {
  return with(engine, [&] { store(out, engine->snap(*camera)); }, camera, out);
}

int32_t iso_is_hidden(iso_engine* engine, const iso_camera* camera, const double feet[3]) {
  bool hidden = false;
  with(engine, [&] { hidden = engine->isHidden(*camera, vector(feet)); }, camera, feet);
  return hidden;
}

iso_result iso_get_stats(iso_engine* engine, iso_stats* stats) {
  return with(engine, [&] {
    iso_stats all = read(stats);
    engine->measure(all);
    write(stats, all);
  }, stats);
}

iso_result iso_get_timings(iso_engine* engine, iso_timing* timings, uint32_t capacity, uint32_t* count) {
  return with(engine, [&] {
    iso::expect(timings || !capacity, "The timings are missing");
    const auto& all = engine->timings();
    *count = uint32_t(all.size());
    std::copy_n(all.begin(), std::min<size_t>(capacity, all.size()), timings);
  }, count);
}

iso_result iso_model_load(iso_engine* engine, const void* glb, size_t bytes, iso_model skeleton_of, iso_model* out) {
  return with(engine, [&] {
    *out = engine->loadModel({static_cast<const std::byte*>(glb), bytes}, skeleton_of);
  }, glb, out);
}

void iso_model_release(iso_engine* engine, iso_model model) {
  with(engine, [&] { engine->releaseModel(model); });
}

iso_result iso_actor_create(iso_engine* engine, iso_model skeleton, iso_actor* out) {
  return with(engine, [&] { *out = engine->createActor(skeleton); }, out);
}

void iso_actor_destroy(iso_engine* engine, iso_actor actor) {
  with(engine, [&] { engine->destroyActor(actor); });
}

iso_result iso_actor_dress(iso_engine* engine, iso_actor actor, const iso_actor_part* parts, uint32_t part_count) {
  return with(engine, [&] {
    iso::expect(parts || !part_count, "The parts are missing");
    engine->dress(actor, {parts, part_count});
  });
}

iso_result iso_actor_shape(iso_engine* engine, iso_actor actor, const iso_build* build) {
  return with(engine, [&] {
    iso::Actor& who = engine->actor(actor);
    iso::expect(who.skeleton != nullptr, "Actor {} has no skeleton", actor);
    who.build = *build;
    who.sizes = who.skeleton->sizesFor(*build);
  }, build);
}

iso_result iso_actor_move(iso_engine* engine, iso_actor actor, const double position[3], float heading,
                          const iso_layer* layers, uint32_t layer_count) {
  return with(engine, [&] {
    iso::expect(layers || !layer_count, "The layers are missing");
    iso::expect(layer_count <= ISO_MAX_LAYERS, "No more than {} layers can be blended", ISO_MAX_LAYERS);
    engine->move(actor, vector(position), heading, {layers, layer_count});
  }, position);
}

iso_result iso_actor_joint(iso_engine* engine, iso_actor actor, const char* joint, float out[16]) {
  return with(engine, [&] {
    const iso::Actor& who = engine->actor(actor);
    std::ranges::copy(who.joints[jointOf(who, joint)].m, out);
  }, joint, out);
}

iso_result iso_actor_set_joint(iso_engine* engine, iso_actor actor, const char* joint, const float matrix[16]) {
  return with(engine, [&] {
    iso::Actor& who = engine->actor(actor);
    std::copy_n(matrix, 16, who.joints[jointOf(who, joint)].m.begin());
  }, joint, matrix);
}

iso_result iso_actor_mount(iso_engine* engine, iso_actor actor, uint32_t part, const float matrix[16]) {
  return with(engine, [&] {
    auto& outfits = engine->actor(actor).outfits;
    iso::expect(part < outfits.size(), "Actor {} has no part {}", actor, part);
    std::memcpy(&outfits[part].look.mount, matrix, sizeof(float) * 16);
  }, matrix);
}

iso_result iso_actor_stance(iso_engine* engine, iso_actor actor, const iso_stance* stance) {
  return with(engine, [&] {
    const iso_stance all = read(stance);
    iso::Actor& who = engine->actor(actor);
    who.is_hidden = all.hidden;
    who.ground_slope.reset();
    if (all.grounded) who.ground_slope = iso::Float2{all.ground_slope[0], all.ground_slope[1]};
    who.afloat = all.afloat;
    who.bed_offset = all.bed_offset;
    who.bank_slope = {all.bank_slope[0], all.bank_slope[1]};
  });
}

iso_result iso_props_place(iso_engine* engine, iso_model model, const char* mesh, const float* matrices, uint32_t count) {
  return with(engine, [&] {
    iso::expect(matrices || !count, "The matrices are missing");
    engine->placeProps(model, mesh, {reinterpret_cast<const iso::Matrix*>(matrices), count});
  });
}

iso_result iso_mesh_distance(iso_engine* engine, iso_model model, const char* mesh, const float matrix[16],
                             const double origin[3], const double direction[3], double* distance) {
  return with(engine, [&] {
    iso::Matrix place;
    std::copy_n(matrix, 16, place.m.begin());
    *distance = iso::distanceTo(engine->mesh(model, mesh), place, vector(origin), vector(direction));
  }, matrix, origin, direction, distance);
}

iso_result iso_actor_wetness(iso_engine* engine, iso_actor actor, float height, float* wetness, float* depth) {
  return with(engine, [&] {
    const iso::Actor& who = engine->actor(actor);
    if (wetness) *wetness = float(who.soak.at(height));
    if (depth) *depth = float(who.soak.depth);
  });
}

}  // extern "C"
