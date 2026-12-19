#include "shared.slang"
[[vk::binding(0)]] StructuredBuffer<Sprite> sprites;
[[vk::binding(1)]] StructuredBuffer<uint> atlas;
[[vk::binding(2)]] StructuredBuffer<uint> sheet;
struct AtlasInfo { uint4 meta; uint4 image; };
[[vk::push_constant]] ConstantBuffer<AtlasInfo> info;

struct Quad {
  float4 clip : SV_Position;
  float4 colour : L0;
  float2 uv : L1;
  nointerpolation int kind : L2;
};

// entry: spriteVertex vertex
[shader("vertex")]
Quad spriteVertex(uint id : SV_VulkanInstanceID, uint vertex : SV_VertexID) {
  let corner = float2(vertex & 1u, vertex >> 1u);
  let q = sprites[id];
  let pos = (q.rect.xy+corner*q.rect.zw)/float2(info.meta.xy);
  let uv = q.atlas.xy+float2(abs(q.atlas.z),q.atlas.w)*corner;
  return Quad(float4(pos*float2(2.0,-2.0)+float2(-1.0,1.0),0.0,1.0),q.rgba,uv,int(sign(q.atlas.z)));
}
float4 texel(int2 coord,int kind) {
  if(kind==1){
    let p=uint2(clamp(coord,0,int2(info.meta.zw)-1));
    let offset=p.x+info.meta.z*p.y;
    let v=(atlas[offset>>2u]>>((offset&3u)*8u))&255u;
    return float4(1,1,1,float(v)/255.);
  }
  let p=uint2(clamp(coord,0,int2(info.image.xy)-1));
  let v=sheet[p.x+info.image.x*p.y];
  return float4(v&255u,(v>>8u)&255u,(v>>16u)&255u,v>>24u)/255.;
}

// entry: spriteColour fragment
[shader("fragment")]
float4 spriteColour(Quad q) : SV_Target {
  if(q.kind==0) return q.colour;
  let uv=q.uv-.5;
  let origin=int2(floor(uv));
  let t=frac(uv);
  return q.colour*lerp(lerp(texel(origin,q.kind),texel(origin+int2(1,0),q.kind),t.x),
                       lerp(texel(origin+int2(0,1),q.kind),texel(origin+1,q.kind),t.x),t.y);
}
