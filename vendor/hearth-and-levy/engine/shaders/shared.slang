// What the library and its shaders have to agree on, written once. This file is read twice: by the shader
// compiler as Slang and by src/render/shared.hpp as C++. So it only holds what means the same in both:
// plain constants, and structures that fill up every sixteen bytes.
#pragma once

struct CrowdPose {
  float4 foot;
  float4 tint;
  float4 weather;
  float4 rows[72];
};
struct Sprite {
  float4 rect;
  float4 atlas;
  float4 rgba;
};

// --- The world, see src/world/chunk.hpp ---------------------------------------------------------

static const float CHUNK = 32.0; // metres
static const uint WINDOW_CHUNKS = 8; // per side of what is in memory
static const float WINDOW = 256.0; // metres
static const uint CHUNK_TEXELS = 96; // of the terrain, along one side
static const float CELL = 4.0; // metres
static const int CHUNK_CELLS = 8; // along one side
static const int WINDOW_CELLS = 64; // a power of two, so that wrapping is a single mask
static const uint MAX_SPECIES = 256;
static const uint MAX_PLANTS = 4096; // per chunk
static const uint MAX_PARTS = 6144; // of bricks, per chunk
static const uint GROUND_LAYERS = 8;

// The part of the world that is in memory. A square window of it follows the camera, and everything
// stored per place wraps around: a spot always lives at its position modulo the window, so moving the
// window only touches the strip that comes into it.
struct World {
  float2 corner; // of the window, in metres
  float top; float steepest; // highest point of any tree, and the slope of the land
  float3 waterAbsorption; float ripple; // absorption is per metre, ripple is how steep the waves are in a fresh wind
  float3 waterTint; float reflectivity;
};

struct Instance {
  float3 position; float scale;
  uint kind; // the species, and the heading in the upper half
  float tint;
  float tilt; float tiltHeading; // angle from upright, and where it leans to
};

struct Species {
  float4 rect; // card bounds in metres: right, up
  float depthRadius; float texelsPerMetre; uint followsGround; uint pad0;
  uint64_t tiles; // address of its card, see tile.slang
  uint64_t pad1;
};

// Something that ray tracing hardware can meet.
struct RayThing {
  uint64_t triangles; // address of what each of them reflects
  float sine; float cosine; // of the way it is turned
};

// What a ray learns from the triangle that it hits.
struct RayTriangle {
  uint colour; // square-root encoded, and 255 in alpha for solid things or 0 for leaves
  uint normal; // unfolded onto a square, two numbers of 16 bits
};

static const uint GROUND_HIT = 0xffffff; // as the number of a thing

// A square of the flat grid that rays step through.
struct Cell {
  uint first; uint count; // of the brick parts that lie in it
  float roof; float ground; // heights below which a ray may meet something, and the ground
};

// The piece of one plant's voxel brick that lies inside one cell.
struct BrickPart {
  float3 corner; float cosine; // the turn is scaled, so it converts metres to voxels
  float sine; float voxelMetres;
  uint low; // occupied bounds in blocks, 3 x 5 bits. Then the start of the directory
  uint high; // the upper bounds. Then the width and height of the brick in blocks, 5 bits each
};

// --- Bricks, see src/world/voxelize.hpp ---------------------------------------------------------

static const int BLOCK = 8; // voxels
static const uint PLANK = 32; // blocks side by side in the texture that holds them
static const uint DIRECTORY_STEP = 8; // entries. Directories start at multiples of it
static const uint FILLED = 0x80000000u; // marks a block that is kept

// --- Cards, see tile.slang ----------------------------------------------------------------------

static const uint TILE = 8; // texels

// One side of a model, to be drawn onto a card.
struct CardFrame {
  float3 right; float depthRadius;
  float3 up; float pad0;
  float3 toEye; float pad1;
  float4 rect;
};

// The same side, to be turned into tiles.
struct CardJob {
  uint2 tiles; uint heading;
  uint directoryWords; // tiles come after the directory
  float depthRadius; // in texels
  uint firstRow; // of tiles that this dispatch works on
  uint2 pad;
};

// --- Light --------------------------------------------------------------------------------------

static const float STILL_FRAMES = 256.0; // samples after which a pixel rests
static const float CACHE_CELL = 1.5; // metres
static const int CACHE_SIDE = 128; // cells, a power of two
static const int CACHE_LAYERS = 24;
static const uint CACHE_SLICES = 24; // frames needed to refresh the whole cache (1 layer/frame of CACHE_LAYERS=24)

// The light at one place, see radiance.slang.
struct CacheCell {
  float3 mean; float sun;
  // Mean of radiance times direction, one vector per colour channel.
  float3 red; uint place; // zero when empty
  float3 green; float age; // refreshes
  float3 blue; float pad;
};

// Where things are in the list of pixels that need a sun ray. It starts with the size of a dispatch.
static const uint QUEUE_COUNT = 3;
static const uint QUEUE_PIXELS = 4;

// --- Water --------------------------------------------------------------------------------------

static const uint WAVE_TEXELS = 256; // per side of a tile of waves, see waves.slang
static const uint WAVES = 56; // per tile
static const float WAVE_TILES[2] = { 21.0, 5.3 }; // metres. They share no common size, so the repeat does not show

struct Wave { float2 fits; float steepness; float speed; };

static const float WAKE_CELL = 0.04; // metres, of the water and ground around the hero, see wake.slang
static const int WAKE_CELLS = 512; // per side, a power of two
static const uint WAKE_MARKS = 32; // things that can happen to them per frame

struct Mark {
  float2 place; float2 before;
  float radius; float push; float splash; float wet;
};

struct WakeStep {
  int2 corner; int2 cornerBefore; // in cells
  float seconds; uint marks;
  uint2 pad;
  Mark list[WAKE_MARKS];
};

static const uint MAX_DROPS = 384;

struct Drop { float3 place; float start; float3 speed; float size; };

// --- Characters ---------------------------------------------------------------------------------

static const uint MAX_ACTORS = 8;
static const uint MAX_JOINTS = 32;
static const float TILE_METRES = 3.0; // shown by the tile of a character in each direction
static const int SUPERSAMPLE = 2;
static const uint SUN_TEXELS = 1024; // per side of the tile that the sun sees
static const float WET_BAND = 0.22; // metres of the standing body that each of eight bands of wetness covers

struct ActorTile {
  float3 middle; uint layer;
  float4 cloak; // upper and lower bend (sideways, back)
  float2 hem; // sway and flare
  float2 hair; // lateral swing and trailing ends
  float4 mantle; // left and right sleeve displacement in chest space (out, forward)
  float4 wet[2]; // wetness of eight bands, from the soles up, see src/actors/wading.hpp
  // Depth, pose (-1 afloat, 0 standing, 1 entering rest, 2 grounded),
  // then the ground slope in x and z or the bed offset and zero when afloat.
  float4 water;
  float2 bankSlope; float2 pad;
};

struct Look {
  float3 tint; float hair; float pin; float inverseLength; float train; uint material;
  float4x4 mount; // rigid attachment to world, zero for skinned parts
};

static const uint PLAIN = 0;
static const uint SKIN = 1;
static const uint CLOTH = 2;
static const uint LEATHER = 3;
static const uint WOOD = 4; // shares the ordinary lighting model

// --- The picture --------------------------------------------------------------------------------

static const uint MAX_FIRES = 8;
static const uint MAX_LAMPS = 16;
static const uint LAMP_GLASS = 11;
static const uint SKIN_FINISH = 12;

static const uint WATER_NONE = 0; // no water on screen
static const uint WATER_NEW = 1; // water came into view, so nothing is known about it yet
static const uint WATER_FOLLOWED = 2;

struct View {
  float3 right; float pixelsPerMetre;
  float3 up; float previousPixelsPerMetre;
  float3 toEye; uint heading;
  float3 focus; uint frame;
  float2 origin; float2 previousOrigin; // screen centre in whole world-pixels
  float2 size; float2 jitter;
  float3 sunDirection; float sunRadius;
  float3 sunColour; float historyLimit;
  float3 zenith; float cacheRefreshes; // since the light last changed
  float3 horizon; float exposure;
  float4 lantern; // position and radius
  float3 lanternColour; uint debugView;
  float time; uint water; // seconds, and one of the states above
  float cutFeet; uint cutMoved; // ground height of who stands behind the cut, and whether it moves
  float4 cut; // a see-through circle: middle and radius in pixels, and how open it is
  float2 cacheCorner; // of the light cache, in whole cells
  float softness; // radius in pixels by which everything but the characters is blurred
  uint fireCount;
  float4 marker; // a ring on the ground: its middle, radius and strength
  float2 shift; // the part of a pixel by which final.slang moves the image, right and up
  uint actorCount; float tilePixels; // characters on screen, and screen pixels across the tile of one
  float4 wake; // the grid of wake.slang: its corner and width in metres, and whether anything is on it
  float4 changed; // bounds of moving world objects in pixels
  float4 fires[MAX_FIRES]; // centre and strength
  uint lampCount; float lampPad0, lampPad1, lampPad2;
  float4 lampPosition[MAX_LAMPS]; // centre, radius in metres
  float4 lampColour[MAX_LAMPS];
  // Temporal upscaling parameters (final.slang).
  float2 previousShift; float2 renderSize;
  float2 outputSize; uint taauReset; float taauPad;
};
