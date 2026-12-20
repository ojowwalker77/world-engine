#include "view.slang"
#include "grade.slang"

[[vk::binding(0)]] ConstantBuffer<View> view;
// Raster draws group rigid parts so a mesh variant has no cost for actors that
// don't use it. The same slot holds only ground positions for the foot pass.
[[vk::binding(1)]] StructuredBuffer<float4> poses;
[[vk::binding(2)]] Texture2D<float> shadows;
[[vk::binding(3)]] Texture2D<float> terrainDepth;
[[vk::binding(4)]] Texture2D<float4> sunlight;
[[vk::binding(5)]] Texture2D<float4> figures;

// guard - edge, as in present: 16 - 2. It must follow `guard` and `edge` in renderer.cpp, or
// figures are drawn off their shadows and small ones sink behind the ground (we-iso has a test).
static const float margin = 14.0;
float4 projectFigure(float3 p) {
  let d = p - view.focus;
  return float4(float2(dot(d,view.right),dot(d,view.up)) * (2.0*view.pixelsPerMetre) / (view.size - 2.0*margin),
                toDepth(dot(d,view.toEye)), 1.0);
}

// An orthographic sun camera fitted to the visible ground, independent of the image jitter.
float3 sunPoint(float3 p) {
  let l = view.sunDirection;
  let centre = view.focus - view.toEye * (view.focus.y / view.toEye.y);
  let d = p - centre;
  let span = length(float2(view.size.x, view.size.y / view.toEye.y)) / view.pixelsPerMetre + 9.0;
  let a = basisAround(l);
  return float3(dot(d,a[0])/span, -dot(d,a[1])/span, toDepth(dot(d,l)));
}

float visibility(float3 p, float bias) {
  let point = sunPoint(p);
  uint w,h;
  shadows.GetDimensions(w,h);
  let xy = (point.xy + 0.5) * float(w) - 0.5;
  let base = int2(floor(xy));
  if (any(base < 0) || any(base >= int(w)-1)) return 1.0;
  let f = frac(xy);
  let z = point.z - bias / DEPTH_RANGE;
  let a = float(shadows[base] >= z);
  let b = float(shadows[base+int2(1,0)] >= z);
  let c = float(shadows[base+int2(0,1)] >= z);
  let d = float(shadows[base+1] >= z);
  return lerp(lerp(a,b,f.x), lerp(c,d,f.x), f.y);
}

float3 transformJoint(uint id, uint joint, float4 p) {
  let start = id*5u;
  return float3(dot(poses[start],p),dot(poses[start+1],p),dot(poses[start+2],p));
}

// entry: crowdSun vertex
[shader("vertex")]
float4 crowdSun(uint id : SV_VulkanInstanceID, [[vk::location(0)]] float3 pos : POSITION,
                [[vk::location(3)]] uint joint : JOINT) : SV_Position {
  let s = sunPoint(transformJoint(id,joint,float4(pos,1.0)));
  return float4(s.xy*float2(2.0,-2.0),s.z,1.0);
}

// entry: crowdDepth fragment
[shader("fragment")]
void crowdDepth() {}

struct Figure {
  float4 clip : SV_Position;
  float3 point : L0;
  float3 normal : L1;
  float4 surface : L2;
  float3 local : L3;
  float height : L4;
};

// entry: crowdVertex vertex
[shader("vertex")]
Figure crowdVertex(uint id : SV_VulkanInstanceID, [[vk::location(0)]] float3 pos : POSITION,
                   [[vk::location(1)]] float3 normal : NORMAL, [[vk::location(2)]] float4 mat : COLOR,
                   [[vk::location(3)]] uint joint : JOINT) {
  let p = transformJoint(id,joint,float4(pos,1.0));
  let n = transformJoint(id,joint,float4(normal,0.0));
  let tint = poses[id*5u+3u];
  let dye = select(mat.a < 0.0, tint.rgb, float3(1.0));
  let rgb = mat.rgb * dye * (0.85 + 0.3*tint.w);
  return Figure(projectFigure(p),p,n,float4(rgb,max(0.0,mat.a)),pos,p.y-poses[id*5u+4u].x);
}

// entry: crowdColour fragment
[shader("fragment")]
float4 crowdColour(Figure f) : SV_Target {
  let pixel = int2(f.clip.xy * 0.5 + margin);
  if (f.clip.z > terrainDepth[pixel] + 0.055/DEPTH_RANGE) discard;
  if(view.debugView==6u)return float4(float3(saturate(.5+dot(f.point-view.focus,view.toEye)/5.0)),1);
  var n = normalize(f.normal);
  if(dot(n, view.toEye)<0)n=-n;
  let l = view.sunDirection;
  let v = view.toEye;
  let h = normalize(l+v);
  let metal = f.surface.w;
  let distanceScale = saturate((view.pixelsPerMetre-55.0)/240.0);
  let grain = frac(sin(dot(floor(f.local*380.0),float3(4.123,15.31,18.83))) * 3241.48);
  let albedo = f.surface.rgb * (1.0 + distanceScale * 0.18 * (grain-0.5));
  let skyLight = lerp(float3(0.18,0.14,0.11),view.zenith*0.72+view.horizon*0.29,0.5+0.5*n.y);
  let vis = visibility(f.point,0.012+0.8/view.pixelsPerMetre) * lerp(0.28,1.0,saturate(sunlight[pixel].x));
  let diffuse = albedo * (1.0 - 0.74*metal);
  let direct = view.sunColour * (vis * saturate(dot(n,l)) / PI);
  let reflected = reflect(-v,n);
  let env = lerp(float3(0.095,0.08,0.055),sky(reflected),smoothstep(-0.18,0.24,reflected.y));
  let edge = pow(1.0-saturate(dot(n,v)),4.0);
  let fresnel = lerp(lerp(float3(0.034),albedo,metal),float3(0.94),edge);
  let gloss = lerp(12.0,84.0,metal);
  let highlight = (gloss+2.0)*0.5*pow(saturate(dot(n,h)),gloss);
  let occlusion = 0.48 + 0.52*smoothstep(0.0,0.78,f.height);
  let rgb = (diffuse*(skyLight+direct) + fresnel*(env*(0.25+metal*0.85)+direct*highlight))*occlusion;
  return float4(agx((rgb+diffuse*lampFill(f.point,n))*view.exposure),1.0);
}

struct Foot {
  float4 clip : SV_Position;
  float2 uv : L0;
  float selection : L1;
};

// entry: footVertex vertex
[shader("vertex")]
Foot footVertex(uint id : SV_VulkanInstanceID, uint vertex : SV_VertexID) {
  let uv = float2(vertex&1u,vertex>>1u)*2.0 - 1.0;
  let foot = poses[id];
  return Foot(projectFigure(foot.xyz+float3(uv.x,0.025,uv.y)*0.58),uv,foot.w);
}

// entry: footColour fragment
[shader("fragment")]
float4 footColour(Foot f) : SV_Target {
  if (f.clip.z > terrainDepth[int2(f.clip.xy+margin)] + 0.28/DEPTH_RANGE) discard;
  let r = length(f.uv);
  let line = 1.0-smoothstep(0.025,0.035+min(0.14,fwidth(r)),abs(r-0.83));
  let ring = saturate(f.selection * line);
  if(view.debugView==6u)discard;
  return float4(float3(0.48,1.0,0.87)*ring,max(0.54*saturate(1.0-r*r*1.6),ring));
}

// Composite over the graded landscape. Uncovered samples transmit the ground with
// the amount of direct light blocked by moving figures.
// entry: crowdResolve fragment
[shader("fragment")]
float4 crowdResolve(float4 pos : SV_Position) : SV_Target {
  let at = int2(pos.xy)*2;
  let fg = (figures[at]+figures[at+int2(1,0)]+figures[at+int2(0,1)]+figures[at+1])*0.25;
  if (fg.a == 1.0 || view.debugView==6u) return fg;
  let pixel = int2(pos.xy + margin);
  let point = worldPosition(float2(pixel)+0.5+view.jitter, terrainDepth[pixel]);
  let shade = 0.53*(1.0-visibility(point,0.016));
  let alpha = fg.a + (1.0-fg.a)*shade;
  return float4((fg.rgb + float3(0.064,0.085,0.12)*shade*(1.0-fg.a))/max(alpha,0.0001),alpha);
}
