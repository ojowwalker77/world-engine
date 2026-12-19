#include "view.slang"
#include "grade.slang"
[[vk::binding(0)]] ConstantBuffer<View> view;
[[vk::binding(1)]] Texture2D<float4> traced;
[[vk::binding(2)]] Texture2D<float4> guide;
[[vk::binding(3)]] Texture2D<float4> bounce;
[[vk::binding(4)]] Texture2D<float4> response;
[[vk::push_constant]] ConstantBuffer<uint4> settings;

// Current frame only. A sword crossing a face cannot leave a history trail.
// Depth is measured along the eye axis. Compare distance from the local
// tangent plane, not depth alone, to follow foreshortened surfaces.
float3 lighting(int2 p,float4 base,float3 albedo){
  let g=guide[p];
  float4 sum=bounce[p];
  float2 weights=1;
  let certainty=saturate((float(settings.z)-2.)/30.);
  let pinhole=settings.w!=0u;
  let density=view.pixelsPerMetre/(pinhole?max(.02,-g.w):1.);
  let close=smoothstep(8.,127.,density);
  let falloff=.105+certainty*.93;
  let normalGuard=lerp(1.4,6.1,close);
  float3 directSum=base.rgb;
  float directWeight=base.a;
  [unroll]
  for(int y=-3;y<=3;y++)[unroll]for(int x=-3;x<=3;x++){
    let d=x*x+y*y;
    if(d>10 || d==0)continue;
    let q=p+int2(x,y);
    if(any(q<0)||any(q>=int2(settings.xy)))continue;
    let source=traced[q];
    let coverage=source.a;
    if(coverage==0)continue;
    let near=guide[q];
    let diff=near.xyz-g.xyz;
    // A depth difference on a perspective ray also shifts the two lateral
    // coordinates. Reconstruct both samples on the centre pixel's plane.
    var step=float3(x,y,(near.w-g.w)*density);
    if(pinhole){
      let origin=float2(q)+.5-.5*float2(settings.xy);
      step.xy-=origin*(step.z/view.pixelsPerMetre);
    }
    let plane=dot(step,g.xyz);
    // Fine links and ridges can have few neighbours with matching
    // normals. Keep gentle support within the same depth layer while
    // rejecting disconnected surfaces and opposite-facing normals.
    let angular=dot(diff,diff);
    let geometry=min(normalGuard*angular,1.7+angular*1.05+step.z*step.z*.32)+.26*plane*plane/(1.+.18*d);
    let w=coverage*exp2(-falloff*d-geometry);
    let direct=luminance(source.rgb)>.00001?w*exp2(-.49*d):0.;
    // A moving half-vector can make a single brushed-metal sample dominate
    // a highlight. Integrate the central lobe over nearby samples of the same
    // material. The light itself does not decide which samples to keep.
    if(d<=2){
      let other=response[q].rgb;
      let delta=other*base.a-albedo*coverage;
      let contrast=dot(delta,delta)/max(.001,dot(other,other)+dot(albedo,albedo));
      let area=exp2(-1.14*d-1.58*geometry-36.*contrast)*(1.-certainty);
      directSum+=area*source.rgb;
      directWeight+=area*coverage;
    }
    float4 b=bounce[q];
    sum+=b*float4(w,w,w,direct);
    weights+=float2(w,direct);
  }
  let b=sum/weights.xxxy;
  return albedo*b.rgb+directSum*(b.a*base.a/directWeight);
}

// A small unit-area filter integrates the penumbra over the receiving
// ground. Exclude geometric coverage, including partially covered pixels.
float groundShadow(int2 p,float4 base,float shadow){
  if(base.a>=1.||settings.z>=16u)return shadow;
  float2 sum=float2(shadow,1.-base.a)*4.;
  [unroll]
  for(int y=-1;y<=1;y++)[unroll]for(int x=-1;x<=1;x++){
    if(x==0&&y==0)continue;
    let q=clamp(p+int2(x,y),int2(0),int2(settings.xy)-1);
    let s=response[q].a;
    sum+=float2(s,1.-traced[q].a)*float(3-x*x-y*y);
  }
  return lerp(shadow,sum.x/max(sum.y,.001)*(1.-base.a),.94);
}

// entry: showPaths fragment
[shader("fragment")]
float4 showPaths(float4 pos:SV_Position):SV_Target {
  let p=int2(pos.xy);
  let base=traced[p];
  if(view.debugView==6u)return base;
  let m=response[p];
  if(settings.w!=0u){
    // Sky pixels store radiance directly. There is no raster background.
    if(base.a==0.)return float4(agx(base.rgb*view.exposure),1.);
    let lit=lighting(p,base,m.rgb);
    let ray=normalize(-view.toEye*view.pixelsPerMetre+
      view.right*(pos.x-.5*settings.x)-view.up*(pos.y-.5*settings.y));
    let distanceToEye=-guide[p].w/max(.1,dot(-view.toEye,ray));
    let haze=1.-exp(-.0045*distanceToEye);
    let colour=lerp(lit,sky(ray)*base.a,haze)+sky(ray)*(1.-base.a);
    return float4(agx(colour*view.exposure),1.);
  }
  let shade=groundShadow(p,base,m.a);
  float alpha=base.a+shade;
  if(alpha==0)return float4(0);
  float3 sum=float3(.011,.016,.022)*(shade/.57);
  if(base.a>0){
    sum+=lighting(p,base,m.rgb);
  }
  return float4(agx(sum*(view.exposure/max(alpha,.01))),alpha);
}
