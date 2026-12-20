/* iso - a native engine for realistic isometric worlds, path traced in real time.
 *
 * This header is the whole interface. It is plain C, so every language that can call a C library can
 * use it. The rules are the same everywhere:
 *
 *   - Functions return ISO_OK or an error. iso_last_error() says in words what went wrong, for the
 *     calling thread.
 *   - Structures start with `size`. Set it to sizeof the structure, or use the ISO_INIT macro. New
 *     versions of the library then know which fields a program was built with.
 *   - Nothing that is passed in is kept. Arrays may be freed as soon as a function returns.
 *   - Things are known by numbers, never by pointers into the library. Zero is never a valid one.
 *   - Lengths are metres, angles radians, times seconds. x points east, y up, z south.
 *   - One engine is used from one thread at a time, but for iso_species_add. It spreads its own work over
 *     all cores.
 */
#ifndef ISO_H
#define ISO_H

#include <stddef.h>
#include <stdint.h>

#if defined(_WIN32)
#if defined(ISO_BUILD)
#define ISO_API __declspec(dllexport)
#else
#define ISO_API __declspec(dllimport)
#endif
#else
#define ISO_API __attribute__((visibility("default")))
#endif

#ifdef __cplusplus
extern "C" {
#endif

#define ISO_VERSION_MAJOR 0
#define ISO_VERSION_MINOR 1
#define ISO_VERSION ((ISO_VERSION_MAJOR << 16) | ISO_VERSION_MINOR)

/* Sets a structure to zero and fills in its size: iso_frame frame = ISO_INIT(iso_frame); */
#ifdef __cplusplus
#define ISO_INIT(type) type{sizeof(type)}
#else
#define ISO_INIT(type) {sizeof(type)}
#endif

typedef enum iso_result {
  ISO_OK = 0,
  ISO_ERROR_ARGUMENT = 1,    /* something passed in makes no sense */
  ISO_ERROR_DEVICE = 2,      /* no graphics card can do what is needed, or it was lost */
  ISO_ERROR_MEMORY = 3,      /* out of memory, here or on the graphics card */
  ISO_ERROR_FULL = 4,        /* a fixed table has no room left, see ISO_MAX_... */
  ISO_ERROR_NOT_FOUND = 5,   /* no such species, mesh or actor */
  ISO_ERROR_NOT_READY = 6,   /* ask again later */
  ISO_ERROR_INTERNAL = 7
} iso_result;

/* What went wrong last on this thread. Never NULL. */
ISO_API const char* iso_last_error(void);

/* The version of the library that was loaded, to compare with ISO_VERSION. */
ISO_API uint32_t iso_version(void);

/* --- Sizes that callers have to know ------------------------------------------------------------ */

#define ISO_CHUNK_METRES 32       /* the world is a grid of square chunks */
#define ISO_WINDOW_CHUNKS 8       /* that many on each side are loaded at once */
#define ISO_CHUNK_TEXELS 96       /* heights and soils per side of a chunk */
#define ISO_SOILS 8
#define ISO_MAX_SPECIES 256
#define ISO_MAX_PLANTS 4096       /* per chunk */
#define ISO_HEADINGS 8            /* camera and plants turn in steps of 45 degrees */
#define ISO_MAX_FIRES 8
#define ISO_MAX_LAMPS 16
#define ISO_MAX_LAYERS 8          /* clips that are blended into one pose */

/* --- Engine ------------------------------------------------------------------------------------- */

typedef struct iso_engine iso_engine;

typedef enum iso_log_level { ISO_LOG_INFO = 0, ISO_LOG_WARNING = 1, ISO_LOG_ERROR = 2 } iso_log_level;
typedef void (*iso_log_function)(void* user, iso_log_level level, const char* message);

enum {
  ISO_ENGINE_VALIDATE = 1,    /* lets the driver check every call. Slow, for development */
  ISO_ENGINE_SOFTWARE_RAYS = 2, /* walks voxels instead of using ray tracing hardware */
  ISO_ENGINE_NO_VSYNC = 4,
  ISO_ENGINE_PERSPECTIVE_PLANTS = 8 /* include light species in hardware perspective rays */
};

typedef struct iso_engine_desc {
  uint32_t size;
  uint32_t flags;
  void* window;          /* HWND (Windows) or CAMetalLayer (macOS) to draw into, or NULL to draw only for iso_read_pixels */
  uint32_t width, height; /* of the image in pixels */
  iso_log_function log;  /* may be NULL. Called from any thread */
  void* log_user;
  /* Optional internal render resolution; 0 means match width/height. When smaller, final.slang
   * temporally upscales to width x height. */
  uint32_t render_width, render_height;
} iso_engine_desc;

ISO_API iso_result iso_engine_create(const iso_engine_desc* desc, iso_engine** out);
ISO_API void iso_engine_destroy(iso_engine* engine);
ISO_API iso_result iso_engine_resize(iso_engine* engine, uint32_t width, uint32_t height);
ISO_API iso_result iso_engine_resize_scaled(iso_engine* engine, uint32_t width, uint32_t height,
                                            uint32_t render_width, uint32_t render_height);

typedef struct iso_engine_info {
  uint32_t size;
  char device[256];            /* name of the graphics card */
  uint32_t hardware_rays;      /* 1 if rays are traced by the hardware */
  uint32_t threads;            /* that the engine spreads work over */
  uint64_t memory;             /* bytes of the graphics card */
  uint64_t memory_used;        /* bytes that this engine has taken of it */
} iso_engine_info;

ISO_API iso_result iso_engine_get_info(iso_engine* engine, iso_engine_info* info);

/* --- World: soils and water --------------------------------------------------------------------- */

typedef struct iso_image {
  const uint8_t* texels;   /* red, green, blue, alpha, row by row from the top */
  uint32_t width, height;  /* powers of two */
  uint32_t levels;         /* smaller copies that follow right after the texels, each half as wide as the
                              one before. Those that are missing are made by averaging */
} iso_image;

typedef struct iso_soil {
  iso_image albedo;        /* sRGB. Alpha holds relief, which sharpens the border between two soils */
  iso_image normal;
} iso_soil;

typedef struct iso_world_desc {
  uint32_t size;
  uint32_t soil_count;     /* up to ISO_SOILS, all images of one size */
  const iso_soil* soils;
  float absorption[3];     /* of water, per metre, for red, green and blue */
  float tint[3];           /* colour of what floats in the water */
  float reflectivity;      /* 1 is physical */
  float ripple;            /* steepness of the waves in a fresh breeze. All water fields zero: no water */
} iso_world_desc;

ISO_API iso_result iso_world_create(iso_engine* engine, const iso_world_desc* desc);

/* --- Species: everything that stands in the world many times ------------------------------------ */

typedef uint32_t iso_species;

typedef struct iso_part {
  const float* positions;  /* three per vertex */
  const float* normals;    /* three per vertex */
  const float* uvs;        /* two per vertex */
  const float* colours;    /* three per vertex, linear. NULL for white */
  uint32_t vertex_count;
  uint32_t index_count;
  const uint32_t* indices; /* three per triangle */
  iso_image albedo;        /* sRGB, alpha cuts out leaves. Without texels: white */
  iso_image normal;        /* without texels: flat */
  iso_image orm;           /* occlusion, roughness, metal. Without texels: plain */
  uint32_t leaf;           /* 1 for thin parts that light shines through */
} iso_part;

enum {
  ISO_SPECIES_FOLLOWS_GROUND = 1, /* bends along the slope, for grass */
  ISO_SPECIES_LIGHT = 2           /* rays pass through it, for plants too small to miss their shadow */
};

typedef struct iso_species_desc {
  uint32_t size;
  uint32_t flags;
  const char* name;        /* for messages only */
  const iso_part* parts;
  uint32_t part_count;
  float close_density;     /* texels per metre of a second, finer picture for a near camera, or 0 */
} iso_species_desc;

/* Takes in a plant and starts to prepare it in the background. The call itself only copies. It is the one
 * function that other threads may call while the engine is at work, so that nobody has to wait for it. */
ISO_API iso_result iso_species_add(iso_engine* engine, const iso_species_desc* desc, iso_species* out);

/* ISO_OK once chunks can be planted with it, ISO_ERROR_NOT_READY before that. */
ISO_API iso_result iso_species_state(iso_engine* engine, iso_species species);

/* --- Chunks: the land around the camera --------------------------------------------------------- */

typedef struct iso_plant {
  float x, y, z;
  float scale;
  iso_species species;
  uint32_t heading;        /* 0 to ISO_HEADINGS - 1 */
  float tint;              /* 0 to 1, shifts the colour of leaves a little */
} iso_plant;

typedef struct iso_chunk {
  int32_t i, j;            /* counted in chunks: covers x from 32 i to 32 (i + 1), z likewise with j */
  const float* heights;    /* 96 x 96 pairs: the ground, and the level of water there. Texel centres */
  const uint8_t* soil;     /* 2 x 96 x 96 x 4 shares of the eight soils, adding up to 255 */
  const iso_plant* plants; /* that stand in this chunk */
  uint32_t plant_count;
  const iso_plant* around; /* of the eight chunks around it, whose crowns may reach over */
  uint32_t around_count;
} iso_chunk;

/* Moves the window so that its first chunk is (i, j), and brings in chunks. Chunks that were shown
 * before and are still inside stay. Takes effect with the next frame, all at once. */
ISO_API iso_result iso_window_show(iso_engine* engine, int32_t i, int32_t j, const iso_chunk* chunks,
                                   uint32_t chunk_count);

/* Whether the chunk is loaded. */
ISO_API int32_t iso_window_holds(iso_engine* engine, int32_t i, int32_t j);

/* Height of the ground and of the water at a place, exactly as it is drawn. */
ISO_API iso_result iso_ground_at(iso_engine* engine, double x, double z, float* ground, float* water);

/* Leans a plant over, for trees that fall. `angle` is measured from upright. */
ISO_API iso_result iso_plant_tilt(iso_engine* engine, int32_t i, int32_t j, uint32_t plant, float angle,
                                  float heading);

/* --- Frames ------------------------------------------------------------------------------------- */

typedef struct iso_camera {
  double target[3];        /* what is in the middle of the picture */
  int32_t heading;         /* 0 to ISO_HEADINGS - 1 */
  float view_height;       /* metres shown from top to bottom */
} iso_camera;

typedef struct iso_lantern {
  float position[3];
  float radius;
  float colour[3];
} iso_lantern;

typedef struct iso_fire {
  float position[3];       /* on the ground */
  float strength;          /* 0 to 1 */
} iso_fire;

/* Many articulated copies of one mesh on dry land. Each vertex follows one joint.
 * Metalness below zero dyes the surface with the instance tint. */
#define ISO_CROWD_JOINTS 24
/* Mesh parts beyond the per-actor joints can be placed independently, without
 * allocating an entire skeleton for each rigid object. */
#define ISO_MESH_PARTS 256
typedef enum iso_finish {
  ISO_SMOOTH, ISO_BRUSHED, ISO_GRAIN, ISO_WOVEN, ISO_LINKS, ISO_PAINTED, ISO_HIDE, ISO_MASONRY, ISO_PLASTER, ISO_LEAF, ISO_TILES, ISO_LAMP_GLASS, ISO_SKIN
} iso_finish;
typedef struct iso_crowd_vertex {
  float position[3], normal[3], albedo[3], metalness;
  uint32_t joint;
  float roughness; /* perceptual roughness, zero selects a material default */
  iso_finish finish;
} iso_crowd_vertex;

typedef struct iso_crowd_instance {
  float foot[3], selection;
  float tint[3], seed;
  float weather_colour[3], weather_amount; /* optional irregular surface staining */
  float joints[ISO_CROWD_JOINTS][12];  /* three rows of four, local to world */
} iso_crowd_instance;

/* One independently posed rigid part, indexed in [0, ISO_MESH_PARTS). */
typedef struct iso_crowd_piece {
  float transform[12], tint[3];
  uint32_t joint;
} iso_crowd_piece;

typedef struct iso_crowd {
  uint32_t size;
  const iso_crowd_vertex* vertices;
  uint32_t vertex_count;
  const uint32_t* indices;
  uint32_t index_count;
  const iso_crowd_instance* instances;
  uint32_t count;
  uint32_t path_samples; /* 1..64 for hardware path tracing, 0 for supersampled raster */
  const iso_crowd_piece* pieces;
  uint32_t piece_count;
  uint32_t vertex_stride; /* sizeof(iso_crowd_vertex) */
  uint64_t geometry_id; /* nonzero immutable mesh revision, unique for the engine lifetime. Zero checks each frame. */
} iso_crowd;

/* Screen-space quads in drawing order. Rectangles and atlas coordinates are x,y,width,height
 * in pixels from the top left. A zero atlas width gives a solid colour. A negative
 * atlas width uses the optional RGBA sheet, with its magnitude giving the width. */
typedef struct iso_sprite {
  float rect[4], atlas[4], rgba[4];
} iso_sprite;

typedef struct iso_overlay {
  uint32_t size;
  const iso_sprite* sprites;
  uint32_t count;
  const uint8_t* coverage; /* alpha atlas, one byte per pixel, row-major */
  uint32_t width, height; /* width is a multiple of four */
  const uint8_t* colour_sheet; /* optional RGBA8 pixels */
  uint32_t sheet_width,sheet_height;
  uint64_t sheet_id; /* nonzero to cache immutable sheet data between frames */
} iso_overlay;

/* A foreground surface with changing shape. Positions and normals are
 * already in world space. Each source addresses the immutable crowd vertex
 * that supplies rest coordinates and material. Indices are local to this
 * surface. The caller owns these arrays until iso_render returns. */
typedef struct iso_deformed_vertex {
  float position[3], normal[3];
  uint32_t source;
} iso_deformed_vertex;
typedef struct iso_deformed_mesh {
  const iso_deformed_vertex* vertices;
  uint32_t vertex_count;
  const uint32_t* indices;
  uint32_t index_count;
} iso_deformed_mesh;

/* A pinhole camera for a fully hardware-traced world and articulated mesh pass.
 * Angles in radians. Yaw zero faces +Z, positive yaw turns towards +X, pitch
 * is positive upwards. The caller supplies the real world-space eye position. */
enum { ISO_PRIMARY = 1, ISO_INDIRECT = 2, ISO_FOREGROUND = 4 };
typedef struct iso_perspective {
  double eye[3];
  float yaw, pitch, vertical_fov;
  /* Optional bit mask per instance / piece. NULL or PRIMARY | INDIRECT
   * includes normal scenery in all rays. INDIRECT alone casts shadows on
   * the world. PRIMARY | FOREGROUND receives light from the scenery and
   * other foreground pieces, excluding the alternate world silhouette. */
  const uint8_t* instance_visibility;
  const uint8_t* piece_visibility;
  const iso_deformed_mesh* foreground; /* optional, PRIMARY | FOREGROUND */
} iso_perspective;

/* Everything about one picture. The engine keeps no state of its own between frames that a caller
 * could set, so the same structure always gives the same picture. */
typedef struct iso_frame {
  uint32_t size;
  iso_camera camera;
  double time;             /* moves water, cloth and drops */
  float sun_elevation, sun_azimuth;
  const iso_lantern* lantern; /* or NULL */
  const iso_fire* fires;
  uint32_t fire_count;
  float cut_position[3];   /* feet of someone in front of whom plants open up in a circle */
  float cut_radius;
  float cut_strength;      /* 0 for no circle, 1 for fully open */
  float marker_position[2]; /* x and z of a ring on the ground */
  float marker_radius;
  float marker_strength;   /* 0 for no ring */
  float softness;          /* blurs all but the actors, as a share of the image height */
  uint32_t debug_view;     /* 0 finished picture, 6 overhead crowd depth (+/-2.5 m) or perspective inverse depth */
  const iso_crowd* crowd;     /* or NULL */
  const iso_overlay* overlay; /* or NULL */
  const iso_perspective* perspective; /* NULL for overhead. Requires hardware_rays and a traced crowd. */
  /* Local lights in linear RGB. Radius bounds the luminous mesh and is
   * excluded from shadow tests. Applied after overhead history resolves. */
  const iso_lantern* lamps;
  uint32_t lamp_count; /* 0 to ISO_MAX_LAMPS */
} iso_frame;

/* Draws one frame. `still` may be NULL. It is set to 1 once the picture no longer gets any better. */
ISO_API iso_result iso_render(iso_engine* engine, const iso_frame* frame, uint32_t* still);

/* Copies the last picture as 8-bit red, green, blue, alpha. `bytes` must be width * height * 4. */
ISO_API iso_result iso_read_pixels(iso_engine* engine, uint8_t* pixels, size_t bytes);

/* The place in the world under a point of the picture, in pixels from its top left corner. */
ISO_API iso_result iso_pick(iso_engine* engine, const iso_camera* camera, double x, double y, double out[3]);

/* The nearest place to look at from which the picture is as sharp as it can be. */
ISO_API iso_result iso_camera_snap(iso_engine* engine, const iso_camera* camera, double out[3]);

/* Whether a tall plant stands between the camera and someone whose feet are at this place. */
ISO_API int32_t iso_is_hidden(iso_engine* engine, const iso_camera* camera, const double feet[3]);

typedef struct iso_stats {
  uint32_t size;
  float gpu_milliseconds;  /* of the last frame that was measured */
  float cpu_milliseconds;  /* that iso_render took */
  uint32_t samples;        /* per pixel, up to 256 */
  uint32_t plants;         /* on screen */
  uint32_t species;
  uint32_t water_in_view;
  uint64_t picture_bytes;  /* of all plant pictures */
  uint64_t ray_bytes;      /* of everything that rays meet */
} iso_stats;

ISO_API iso_result iso_get_stats(iso_engine* engine, iso_stats* stats);

/* How long each step of a frame took on the graphics card. The names live as long as the library. */
typedef struct iso_timing {
  const char* name;
  float milliseconds;
} iso_timing;

/* Writes up to `capacity` of them, in the order in which they ran, and how many there are. */
ISO_API iso_result iso_get_timings(iso_engine* engine, iso_timing* timings, uint32_t capacity, uint32_t* count);

/* --- Models and actors -------------------------------------------------------------------------- */

typedef uint32_t iso_model;  /* what a .glb file holds: meshes, a skeleton and clips */
typedef uint32_t iso_actor;  /* someone with a skeleton who stands in the world */

/* Reads a .glb file from memory. With `skeleton_of`, its meshes are bound to the joints of that model,
 * so that clothes move with their wearer. */
ISO_API iso_result iso_model_load(iso_engine* engine, const void* glb, size_t bytes, iso_model skeleton_of,
                                  iso_model* out);
ISO_API void iso_model_release(iso_engine* engine, iso_model model);

typedef enum iso_material {
  ISO_MATERIAL_PLAIN = 0, ISO_MATERIAL_SKIN = 1, ISO_MATERIAL_CLOTH = 2, ISO_MATERIAL_LEATHER = 3,
  ISO_MATERIAL_WOOD = 4
} iso_material;

typedef struct iso_actor_part {
  iso_model model;
  const char* mesh;        /* by name, or NULL for the first one */
  float tint[3];
  iso_material material;
  uint32_t hair;           /* 0 no, 1 single hairs on cards, 2 the same under a hood */
  float drape_pin, drape_edge; /* heights between which cloth swings, both 0 for none */
  uint32_t drape_train;    /* 1 for a cloak */
  uint32_t rigid;          /* 1 for a part that does not bend, see iso_actor_mount */
} iso_actor_part;

typedef struct iso_layer {
  const char* clip;
  float phase;             /* 0 to 1 */
  float weight;
} iso_layer;

/* Proportions relative to the model. All 1 for the usual ones. */
typedef struct iso_build {
  float legs, torso, arms, head, shoulders, girth, limbs;
} iso_build;

/* `skeleton` may be 0 for a thing that lies around. All of its parts are rigid. */
ISO_API iso_result iso_actor_create(iso_engine* engine, iso_model skeleton, iso_actor* out);
ISO_API void iso_actor_destroy(iso_engine* engine, iso_actor actor);
ISO_API iso_result iso_actor_dress(iso_engine* engine, iso_actor actor, const iso_actor_part* parts,
                                   uint32_t part_count);
ISO_API iso_result iso_actor_shape(iso_engine* engine, iso_actor actor, const iso_build* build);
ISO_API iso_result iso_actor_move(iso_engine* engine, iso_actor actor, const double position[3], float heading,
                                  const iso_layer* layers, uint32_t layer_count);

/* Where a joint is in the world, as it was moved last: a 4 x 4 matrix, column by column. */
ISO_API iso_result iso_actor_joint(iso_engine* engine, iso_actor actor, const char* joint, float out[16]);

/* Puts a joint somewhere else until the actor moves again, so that a hand can reach for something. The
 * joints that hang on it stay where they are. */
ISO_API iso_result iso_actor_set_joint(iso_engine* engine, iso_actor actor, const char* joint,
                                       const float matrix[16]);

/* Places a rigid part, such as a tool in a hand. Parts are counted from 0 as they were dressed. */
ISO_API iso_result iso_actor_mount(iso_engine* engine, iso_actor actor, uint32_t part, const float matrix[16]);

/* How an actor touches the world beyond standing upright on dry land. All zero for that. */
typedef struct iso_stance {
  uint32_t size;
  uint32_t hidden;         /* 1 to leave the actor out */
  uint32_t grounded;       /* 1 while sitting or lying: the ground carries more than the feet */
  float ground_slope[2];   /* rise of the ground along x and z, for someone grounded */
  float afloat;            /* share of the way from standing to swimming */
  float bed_offset;        /* height of the bed relative to the position of a swimmer */
  float bank_slope[2];     /* rise of the bed along x and z, for someone in the water */
} iso_stance;

ISO_API iso_result iso_actor_stance(iso_engine* engine, iso_actor actor, const iso_stance* stance);

/* Puts copies of a rigid mesh into the world, in place of those that were there before: 16 numbers for
 * each, column by column. They may be turned and moved but not scaled. `mesh` may be NULL for the first. */
ISO_API iso_result iso_props_place(iso_engine* engine, iso_model model, const char* mesh, const float* matrices,
                                   uint32_t count);

/* How far a ray travels until it meets a mesh that stands at a place. Infinity if it misses. */
ISO_API iso_result iso_mesh_distance(iso_engine* engine, iso_model model, const char* mesh, const float matrix[16],
                                     const double origin[3], const double direction[3], double* distance);

/* How wet someone is at a height above the soles, 0 to 1, and how deep they stand in water. */
ISO_API iso_result iso_actor_wetness(iso_engine* engine, iso_actor actor, float height, float* wetness,
                                     float* depth);

#ifdef __cplusplus
}
#endif
#endif
