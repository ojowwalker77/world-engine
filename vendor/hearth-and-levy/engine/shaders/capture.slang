// Renders a source mesh into one impostor card: colour + coverage, then view-space surface data.
#include "shared.slang"

[[vk::binding(0)]] ConstantBuffer<CardFrame> frame;
[[vk::push_constant]] ConstantBuffer<uint> isLeaf;
[[vk::binding(2)]] SamplerState mapSampler;
[[vk::binding(3)]] Texture2D<float4> albedoMap;
[[vk::binding(4)]] Texture2D<float4> normalMap;
[[vk::binding(5)]] Texture2D<float4> ormMap;

static const float ALPHA_CUTOFF = 0.43;
static const float CAVITY = 0.6; // crevices narrower than a ray can resolve

struct Vertex {
  float4 clip : SV_Position;
  float3 normal : L0;
  float2 uv : L1;
  float3 tint : L2;
  float3 point : L3;
};

// entry: captureVertex vertex
[shader("vertex")]
Vertex captureVertex(
  [[vk::location(0)]] float3 position, [[vk::location(1)]] float3 normal,
  [[vk::location(2)]] float2 uv, [[vk::location(3)]] float3 tint
) {
  // `point` uses card axes: right, up and toward the eye.
  let point = float3(dot(position, frame.right), dot(position, frame.up), dot(position, frame.toEye));
  let card = (point.xy - frame.rect.xy) / (frame.rect.zw - frame.rect.xy);
  let depth = 0.5 - 0.5 * point.z / frame.depthRadius;
  let viewNormal = float3(dot(normal, frame.right), dot(normal, frame.up), dot(normal, frame.toEye));
  return Vertex(float4(card * 2.0 - 1.0, depth, 1.0), viewNormal, uv, tint, point);
}

struct Surface {
  float4 colour : SV_Target0;
  float4 data : SV_Target1;
};

// The visible hemisphere unfolded onto a square.
float2 encodeNormal(float3 n) {
  let p = n.xy / (abs(n.x) + abs(n.y) + n.z);
  return float2(p.x + p.y, p.x - p.y) * 0.5 + 0.5;
}

// entry: captureFragment fragment
[shader("fragment")]
Surface captureFragment(Vertex input) {
  let albedo = albedoMap.Sample(mapSampler, input.uv);
  let detail = normalMap.Sample(mapSampler, input.uv).xyz * 2.0 - 1.0;
  let occlusion = ormMap.Sample(mapSampler, input.uv).r;

  let dx = ddx(input.point);
  let dy = ddy(input.point);
  let du = ddx(input.uv);
  let dv = ddy(input.uv);
  if (albedo.a < ALPHA_CUTOFF) { discard; }

  var n = normalize(input.normal);
  if (n.z < 0.0) { n = -n; }
  // Tangent frame from screen derivatives, so meshes need no tangents.
  let tx = cross(dy, n);
  let ty = cross(n, dx);
  let t = tx * du.x + ty * dv.x;
  let b = tx * du.y + ty * dv.y;
  let scale = rsqrt(max(1e-12, max(dot(t, t), dot(b, b))));
  n = normalize(n * max(detail.z, 0.01) + (t * detail.x + b * detail.y) * scale);
  n = normalize(float3(n.xy, max(n.z, 0.02)));

  // 15 bits of depth and one leaf bit share two channels.
  let height = 0.5 + 0.5 * input.point.z / frame.depthRadius;
  let bits = (uint(clamp(height, 0.0, 1.0) * 32767.0) << 1u) | isLeaf;
  let colour = clamp(albedo.rgb * input.tint * lerp(1.0, occlusion, CAVITY), float3(0.0), float3(1.0));
  return Surface(
    float4(sqrt(colour), 1.0),
    float4(encodeNormal(n), float(bits >> 8u) / 255.0, float(bits & 255u) / 255.0)
  );
}
