// The sizes and structures that shaders know too, see shaders/shared.slang.
#pragma once
#include "base/maths.hpp"
#include "iso/iso.h"

namespace iso::gpu {

using uint = uint32_t;
using float2 = Float2;
using float3 = Float3;
using float4 = Float4;
using int2 = Int2;
struct uint2 { uint x = 0, y = 0; };
struct float4x4 { float4 rows[4]; };

#ifdef _MSC_VER
#pragma warning(push)
#pragma warning(disable : 4305)  // 0.04 is meant to become a float
#endif
#define const constexpr  // plain C++ only takes constexpr in constant expressions
#include "../../shaders/shared.slang"
#undef const
#ifdef _MSC_VER
#pragma warning(pop)
#endif

static_assert(CHUNK == ISO_CHUNK_METRES && WINDOW_CHUNKS == ISO_WINDOW_CHUNKS && CHUNK_TEXELS == ISO_CHUNK_TEXELS);
static_assert(MAX_SPECIES == ISO_MAX_SPECIES && MAX_PLANTS == ISO_MAX_PLANTS && GROUND_LAYERS == ISO_SOILS);
static_assert(MAX_LAMPS == ISO_MAX_LAMPS && LAMP_GLASS == ISO_LAMP_GLASS && SKIN_FINISH == ISO_SKIN);
static_assert(MAX_FIRES == ISO_MAX_FIRES && WINDOW == CHUNK * WINDOW_CHUNKS && CELL * CHUNK_CELLS == CHUNK);
static_assert(sizeof(Instance) == 32 && sizeof(Species) == 48 && sizeof(BrickPart) == 32 && sizeof(RayThing) == 16 && sizeof(CacheCell) == 64);
static_assert(sizeof(ActorTile) == 128 && sizeof(Look) == 96 && sizeof(Mark) == 32 && sizeof(CardFrame) == 64);

}  // namespace iso::gpu
