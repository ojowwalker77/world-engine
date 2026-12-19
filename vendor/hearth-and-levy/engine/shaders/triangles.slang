// Lets ray tracing hardware find what a ray hits: the real triangles of every plant and of the ground.
// Leaves are cut out of their triangles by the hardware too, so no hit has to be looked at twice.
// Expects rays.slang.
#pragma once

[[vk::binding(6)]] RaytracingAccelerationStructure scene;
[[vk::binding(8)]] StructuredBuffer<RayThing> things;

struct Hit {
  float distance; // negative on a miss
  uint triangle;
  uint source; // the number of a thing, or GROUND_HIT
};

static const Hit MISS = Hit(-1.0, 0, 0);
static const float SELF_SKIP = 0.03; // metres. Pictures of plants are not quite as exact as their triangles

float3 unpackDirection(uint bits) {
  let p = float2(int2(int(bits << 16) >> 16, int(bits) >> 16)) / 32767.0;
  var n = float3(p, 1.0 - abs(p.x) - abs(p.y));
  let fold = max(-n.z, 0.0);
  n.xy -= select(n.xy >= 0.0, float2(fold), float2(-fold));
  return normalize(n);
}

Matter matterAt(Hit hit, float3 p) {
  if (hit.source == GROUND_HIT) { return groundMatter(p.xz); }
  let thing = things[hit.source];
  let triangle = ((RayTriangle*)thing.triangles)[hit.triangle];
  let colour = float3((uint3(triangle.colour) >> uint3(0, 8, 16)) & 255) / 255.0;
  if (triangle.colour >> 24 == 0) { return Matter(colour * colour, float3(0.0)); }
  let n = unpackDirection(triangle.normal);
  let turned = float3(thing.cosine * n.x + thing.sine * n.z, n.y, thing.cosine * n.z - thing.sine * n.x);
  return Matter(colour * colour, turned);
}

Hit traceRay(float3 origin, float3 along, float limit, bool anyHit) {
  let ray = RayDesc(origin, SELF_SKIP, along, limit);
  RayQuery<RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES> query;
  query.TraceRayInline(scene, anyHit ? RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH : RAY_FLAG_NONE, 0xff, ray);
  query.Proceed();
  if (query.CommittedStatus() != COMMITTED_TRIANGLE_HIT) { return MISS; }
  return Hit(query.CommittedRayT(), query.CommittedPrimitiveIndex(), query.CommittedInstanceID());
}
