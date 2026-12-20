#define HARDWARE_RAYS
#include "rays.slang"
#include "grade.slang"
[[vk::binding(32)]] RaytracingAccelerationStructure moving;
[[vk::binding(33)]] StructuredBuffer<float> geometryData;
[[vk::binding(34)]] StructuredBuffer<uint> triangles;
[[vk::binding(35)]] StructuredBuffer<float4> colours;
#ifdef ISO_PERSPECTIVE
[[vk::binding(36)]] Texture2DArray<float4> groundDetail;
#include "ground.slang"
#else
[[vk::binding(36)]] Texture2D<float> landDepth;
#endif
[[vk::binding(37)]] RWTexture2D<float4> result;
[[vk::binding(38)]] RWTexture2D<float4> guide;
[[vk::binding(39)]] RWTexture2D<float4> bounce;
[[vk::binding(40)]] RWTexture2D<float4> response;
[[vk::push_constant]] ConstantBuffer<uint4> settings;

struct Surface {
  float3 p;
  float3 n;
  float3 baseNormal;
  float3 colour;
  float metal;
  float roughness;
  bool glass;
  uint lightingMask;
};

float3 triple(uint i) {return float3(geometryData[i],geometryData[i+1],geometryData[i+2]);}
float grit(float3 p){
  let q=uint3(int3(floor(p)));
  return float(scramble(q.x*9377u+q.y*87311u+q.z*443u)>>8u)*(1.0/16777216.0);
}

float noise3(float3 p){
  let b=floor(p);
  let t=frac(p);
  let f=t*t*(3.0-2.0*t);
  let x=float3(1,0,0);
  let y=x.zxy;
  let z=x.yzx;
  return lerp(lerp(lerp(grit(b),grit(b+x),f.x),lerp(grit(b+y),grit(b+y+x),f.x),f.y),
              lerp(lerp(grit(b+z),grit(b+x+z),f.x),lerp(grit(b+z+y),grit(b+1.0),f.x),f.y),f.z);
}

// A microscopic finish is evaluated in the part's rest frame. This keeps scratches,
// grain and links in the same place through a turn, impact or fall.
bool figure(float3 o,float3 d,float limit,out Surface hit,uint mask=2u){
  RayQuery<RAY_FLAG_FORCE_OPAQUE> q;
  q.TraceRayInline(moving,RAY_FLAG_NONE,mask,RayDesc(o,.001,d,limit));
  q.Proceed();
  hit=(Surface)0;
  if(q.CommittedStatus()!=COMMITTED_TRIANGLE_HIT)return false;
  let tag=q.CommittedInstanceID();
  hit.lightingMask=mask==1u?((tag&0x800000u)!=0?4u:2u):mask;
  let uv=q.CommittedTriangleBarycentrics();
  let w=float3(1-uv.x-uv.y,uv);
  uint a,b,c;
  float3 normal,face;
#ifdef ISO_PERSPECTIVE
  if(tag==0xffffffu){
    let i=q.CommittedPrimitiveIndex()*3u;
    let u=7u*deformedIndices[i];
    let v=7u*deformedIndices[i+1];
    let k=7u*deformedIndices[i+2];
    a=13u*asuint(deformed[u+6]);
    b=13u*asuint(deformed[v+6]);
    c=13u*asuint(deformed[k+6]);
    normal=posedXYZ(u+3)*w.x+posedXYZ(v+3)*w.y+posedXYZ(k+3)*w.z;
    face=cross(posedXYZ(v)-posedXYZ(u),posedXYZ(k)-posedXYZ(u));
  }else
#endif
  {
    let i=((tag&0x7fffffu)+q.CommittedPrimitiveIndex())*3u;
    a=13u*triangles[i]; b=13u*triangles[i+1]; c=13u*triangles[i+2];
    normal=triple(a+3)*w.x+triple(b+3)*w.y+triple(c+3)*w.z;
    face=cross(triple(b)-triple(a),triple(c)-triple(a));
  }
  let local=triple(a)*w.x+triple(b)*w.y+triple(c)*w.z;
  var n=normalize(mul(select(dot(normal,normal)>.00001,normal,face),(float3x3)q.CommittedWorldToObject3x4()));
  if(dot(n,d)>0)n=-n;
  let tint=colours[2*q.CommittedInstanceIndex()];
  let wear=colours[2*q.CommittedInstanceIndex()+1];
  let metal=geometryData[a+9];
  let p=local+tint.w*3.71;
  let tex=asuint(geometryData[a+12]);
  hit.glass=tex==LAMP_GLASS;
  let requested=geometryData[a+11];
  // Estimate the visible footprint of the finish in its own rest frame.
  // When several texels share a pixel, random grain variance shrinks
  // with its covered area. Keep long scratches directional and average
  // periodic threads separately to avoid moire during movement.
  let localAxes=(float3x3)q.CommittedWorldToObject3x4();
  let area=length(cross(mul(localAxes,view.right),mul(localAxes,view.up)));
#ifdef ISO_PERSPECTIVE
  let pixelsPerMetre=view.pixelsPerMetre/max(.05,dot(view.focus-o-d*q.CommittedRayT(),view.toEye));
#else
  let pixelsPerMetre=view.pixelsPerMetre;
#endif
  let density=pixelsPerMetre*sqrt(max(.08,abs(dot(n,d)))/max(.001,area));
  let scale=saturate(density*.009);
  let grain=lerp(.5,grit(p*630.),saturate(density/630.));
  let broad=lerp(.5,noise3(p*15),saturate(density/13.));
  let chip=lerp(.5,noise3(p*113.),saturate(density/113.));
  let aged=.32*broad+.28*chip+.13*grain+.27*lerp(.5,grit(p*38),saturate(density/38.));
  let stain=smoothstep(.855,.94,aged+.36*wear.w+.09*sin(p.x*45+p.z*32)*cos(p.y*38))*saturate(wear.w*8);
  var albedo=triple(a+6)*select(metal<0,tint.rgb,float3(.76+tint.w*.35));
  var rough=requested>0.0?requested:lerp(.7,.31,saturate(metal));
  var metallic=saturate(metal);
  let tn=abs(normal);
  let u=tn.x>tn.z?local.z:local.x;
  let v=tn.y>max(tn.x,tn.z)?local.z:local.y;
  let st=float2(u,v)+tint.w;
  float2 perturb=float2(0);
  if(tex==1){
    // Broad hammer marks, directional polishing and short, crossing scratches.
    let polished=saturate(density/860.);
    let lines=lerp(.5,grit(float3(st*float2(14,860),0)),polished);
    let nick=grit(float3((st.x+st.y*.76)*760,(st.y-st.x*.76)*23,11));
    let scuff=lerp(.0275,smoothstep(.952,.993,nick),polished);
    let dents=float2(noise3(p*43),noise3(p.zxy*31+12.7))-.5;
    perturb=dents*.083*saturate(density/43.)+float2(grain-.5,lines-.5)*.055*scale;
    rough+=.18*(broad-.48)+scale*(.07*(lines-.5)+.11*scuff)+.066*(chip-.5);
    albedo*=lerp(.58,1.04,smoothstep(.07,.62,broad))*(.92+grain*.16+scale*(lines*.12+scuff*.42));
    albedo=lerp(albedo,float3(.125,.059,.027),.59*(1-smoothstep(.12,.28,aged)));
  }else if(tex==4){
    // Alternating courses of overlapping oxidised rings.
    let row=floor(st.y*165.0);
    float2 r=frac(st*float2(99,165)+float2(row*.5,0))-.5;
    r.x+=.30*r.y*select(frac(row*.5)<.4,1.,-1.);
    let radius=length(r*float2(1,1.08));
    let ridge=saturate(1-abs(radius-.35)*8.);
    let detail=smoothstep(124.,421.,density);
    perturb=detail*r*clamp((radius-.35)*18.,-1.,1.)*1.8;
    albedo*=lerp(.48,.06+1.6*ridge,detail);
    rough+=.17*lerp(.73,1-ridge,detail);
  }else if(tex==3){
    let warp=sin(st.x*2130.)*sin(st.y*1970.)*smoothstep(270.,836.,density);
    albedo*=(.6+.55*broad+.22*grain+.11*warp*scale);
    perturb=float2(grain-.5,chip-.5)*.19*scale;
  }else if(tex==2 || tex==5){
    let fibre=lerp(.5,noise3(float3(st.x*300+1.3*sin(st.y*27),st.y*12,0)),sqrt(saturate(density/300.)));
    let split=1.-smoothstep(.001,.003,abs(frac((u+.012)*10.2)-.5)*.098);
    let peel=smoothstep(.62,.74,.49*fibre+.34*broad+.17*grain);
    let oak=float3(.149,.075,.028)*(.55+fibre*.73);
    albedo=lerp(albedo*(.66+.3*broad+.23*chip),oak,tex==2?1.:peel)*(1.-split*.66);
    perturb=float2(fibre-.5,grain-.5)*float2(.2,.068);
  }else if(tex==6){
    albedo*=.5+.62*chip+.32*broad+.13*grain;
    perturb=float2(chip-.5,grain-.5)*.14;
  }else if(tex==7 || tex==10){
    // Offset courses, chipped edges, and variation at the scale of one block.
    let tile=tex==10;
    let pitch=select(tile,float2(.228,.199),float2(.68,.312));
    let uv0=float2(u,v)/pitch;
    let uv=uv0+float2(.5*floor(uv0.y),0)+.023*(broad-.5);
    let centre=frac(uv)-.5;
    let dist=(.5-abs(centre))*pitch;
    let ridge=smoothstep(.003,.017,min(dist.x,dist.y));
    let block=grit(float3(floor(uv),tint.w));
    albedo*= (.65+.48*block)*(.75+.36*broad+.21*grain);
    albedo*= lerp(.39,1.,ridge);
    perturb=sign(centre)*(1.-smoothstep(.003,.019,dist))*.24+.125*(float2(chip,grain)-.5);
    if(tile) perturb.x+=sin(centre.x*6.283)*.205;
  }else if(tex==8){
    let blotch=noise3(p*1.53);
    let foot=saturate(1.-local.y*.47);
    albedo*= (.76+.39*blotch+.16*(chip-.5)+.14*(grain-.5))*(1-.38*foot);
    perturb=float2(chip-.5,grain-.5)*.12;
  }else if(tex==SKIN_FINISH){
    // Colour variation and pores stay on the surface as it moves.
    // No world-height staining on skin or at an articulated joint.
    let pore=lerp(.5,noise3(p*944.),smoothstep(210.,1010.,density));
    albedo*=float3(1.01,.99,.978)+float3(.045,.059,.072)*(chip-.5)+.042*(grain-.5)+.035*(pore-.5);
    perturb=float2(pore-.5,.6*(grain-.5))*.054*scale;
    rough+=.069*(grain-.5);
  }else if(tex==9){
    albedo*=.68+.68*noise3(p*2.3)+.21*(grain-.5);
  }
  let objectNormal=normalize(normal+float3(1e-6,0,0));
  let tangent=normalize(cross(objectNormal,select(abs(objectNormal.y)<.96,float3(0,1,0),float3(0,0,1))));
  let bump=tangent*perturb.x+cross(tangent,objectNormal)*perturb.y;
  hit.baseNormal=n;
  n=normalize(n+mul(bump,(float3x3)q.CommittedWorldToObject3x4()));
  hit.p=o+d*q.CommittedRayT();
  hit.n=n;
  hit.colour=lerp(albedo,wear.rgb,stain);
  hit.metal=metallic*(1-stain);
  hit.roughness=clamp(lerp(rough,.28,stain),.16,.94);
  return true;
}

bool blocked(float3 o,float3 d,float t,uint mask=2u){
  RayQuery<RAY_FLAG_FORCE_OPAQUE|RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH> q;
  q.TraceRayInline(moving,RAY_FLAG_NONE,mask,RayDesc(o,.002,d,t));
  q.Proceed();
  return q.CommittedStatus()==COMMITTED_TRIANGLE_HIT;
}

float3 surfaceResponse(Surface h,float3 eye,float3 l,float cosine,float3 colour){
  let halfVector=normalize(eye+l);
  let nh=saturate(dot(h.n,halfVector));
  let nv=max(.025,dot(h.n,eye));
  let a=h.roughness*h.roughness;
  let a2=a*a;
  let denom=nh*nh*(a2-1.)+1.;
  let D=a2/(PI*denom*denom);
  let V=.5/max(.001,cosine*sqrt(nv*nv*(1.-a2)+a2)+nv*sqrt(cosine*cosine*(1.-a2)+a2));
  let f0=lerp(float3(.037),h.colour,h.metal);
  let F=f0+(1.-f0)*pow(1.-saturate(dot(eye,halfVector)),5.);
  return (h.colour*(1.-h.metal*.95)/PI+F*(D*V))*colour*cosine;
}

float3 sunResponse(Surface h,float3 eye,float3 l,out float visible){
  let cosine=saturate(dot(h.n,l));
  let origin=h.p+h.n*.003;
  visible=0;
  if(cosine<=0||view.sunColour.x<=0.)return float3(0);
  visible=blocked(origin,l,36.0,h.lightingMask)||visibility(origin,l,40.0)==0 ? 0. : 1.;
  return surfaceResponse(h,eye,l,cosine,view.sunColour);
}

// The radius encloses the cage. Stop the shadow ray on the near side so
// the fixture cannot occlude its own light. Walls, trees and figures can.
float3 lampResponse(Surface h,float3 eye){
  var light=float3(0.);
  for(uint i=0;i<view.lampCount;++i){
    let lamp=view.lampPosition[i];
    let delta=lamp.xyz-h.p;
    let d2=dot(delta,delta);
    if(d2>=36.)continue;
    let colour=view.lampColour[i].rgb;
    if(h.glass&&d2<lamp.w*lamp.w){
      light+=colour*1.7;
      continue;
    }
    let distance=sqrt(max(.000001,d2));
    let l=delta/distance;
    let cosine=saturate(dot(h.n,l));
    if(cosine<=0.)continue;
    let origin=h.p+h.n*.003;
    let limit=distance-lamp.w-.004;
    if(limit>.004){
      if(blocked(origin,l,limit,h.lightingMask)||visibility(origin,l,limit)==0.)continue;
    }
    let flux=colour*((1.-smoothstep(16.,36.,d2))/(.12+d2));
    light+=min(float3(8.),surfaceResponse(h,eye,l,cosine,flux));
  }
  return light;
}

// A sampled diffuse or glossy scattering event. Trace the secondary ray against both
// acceleration structures, and connect the closest hit to the sun.
float3 incoming(Surface a,float3 dir,float3 light){
  let o=a.p+a.n*.004;
  Surface b;
  let found=figure(o,dir,8.0,b,a.lightingMask);
  let w=traceRay(o,dir,found?distance(o,b.p):16.0,false);
  if(w.distance>0){
    let p=o+w.distance*dir;
    let m=matterAt(w,p);
    let n=select(dot(m.normal,m.normal)<.1,float3(0,1,0),m.normal);
#ifdef ISO_PERSPECTIVE
    let direct=blocked(p+n*.016,light,16.0,a.lightingMask)?0.0:saturate(dot(n,light))*visibility(p+n*.016,light,32.);
#else
    let direct=blocked(p+n*.016,light,9.0,a.lightingMask)?0.0:saturate(dot(n,light));
#endif
    return m.albedo*(.29*view.horizon+direct*view.sunColour/PI);
  }
  if(!found)return sky(dir);
  float visible;
  let reflected=sunResponse(b,-dir,light,visible);
  return min(float3(1.85),reflected*visible+lampResponse(b,-dir))+b.colour*view.horizon*.22;
}

// Lighting is averaged in linear space. Keep the unoccluded sun response,
// reflectance and coverage separate from the two noisy quantities, visibility
// and incident bounce light. showPaths reconstructs them before the display transform.
float3 scatter(Surface h,float3 eye,float3 l,float lobe,float2 xi,out float3 reflectance){
  let diffuse=h.colour*(1-.87*h.metal);
  let f0=lerp(float3(.035),h.colour,h.metal);
  let f=lerp(f0,float3(.97),pow(1-saturate(dot(h.n,eye)),5.0));
  reflectance=diffuse+f;
  let chance=clamp(luminance(f)/(luminance(reflectance)+.0001),.12,.88);
  if(lobe<chance){
    let r=reflect(-eye,h.n);
    let dir=normalize(r+cosineDirection(r,xi)*1.8*h.roughness*h.roughness);
    if(dot(dir,h.n)>0)return incoming(h,dir,l)*f/chance;
    return float3(0);
  }
  return incoming(h,cosineDirection(h.n,xi),l)*diffuse/(1.0-chance);
}

// Jitter a different quarter of the sample interval in each 2x2 pixel
// neighbourhood. Independent permutations keep lobe and direction unbiased.
float stratified(uint pixel,uint tile){
  return (float(pixel^(scramble(tile)&3u))+random())*.25;
}

#ifndef ISO_PERSPECTIVE
// entry: crowdPaths compute
[shader("compute")]
[numthreads(8,8,1)]
void crowdPaths(uint3 tid:SV_DispatchThreadID){
  if(any(tid.xy>=settings.xy))return;
  let i=int2(tid.xy);
  let pixel=i+46;
  let ground=worldPosition(float2(pixel)+.5+view.jitter,landDepth[pixel]);
  let count=settings.z;
  float3 sun=0,indirect=0,colour=0,normal=0;
  float lit=0,height=0,hits=0,shadow=0,metal=0;
  seed=scramble(uint(i.x)*9161u+uint(i.y)*39133u);
  let tile=uint(i.x/2)*3119u+uint(i.y/2)*239177u;
  let quadrant=uint(i.x&1)+2u*uint(i.y&1);
  let rotation=random2();
  let spread=.25+(random2()-.5)*.18;
  // Exchange the two index bits for angle. Every 2x2 tile then
  // covers each equal-area annulus and half-turn combination once.
  let turn=(quadrant>>1u)|((quadrant&1u)<<1u);
  let offset=stratified(quadrant^(quadrant>>1u),tile);
  let sunTurn=float2(stratified(quadrant,tile+7),stratified(turn,tile+13));
  let bounceTurn=float2(stratified(quadrant,tile+23),stratified(turn,tile+39));
  for(uint k=0;k<count;k++){
    let t=float(k)/float(count);
    float2 j=frac(rotation+float2(t,float(k)*.61803399))-.5;
    // Keep one ray near the pixel centre, or pair two rays about it so
    // a narrow silhouette does not randomly drift by a whole pixel.
    if(count==1)j*=.25;
    if(count==2){
      let signX=rotation.x>.5?1.:-1.;
      j=spread*float2(signX,1.)*(k==0?1.:-1.);
    }
    let p=ground+(view.right*j.x+view.up*j.y)/view.pixelsPerMetre;
    let l=sunSample(frac(sunTurn+float2(t,count==2?t:float(k)*.41421356)));
    Surface h;
    if(figure(p+view.toEye*36.0,-view.toEye,36.075,h,1u)){
      hits+=1;
      let depth=dot(h.p-view.focus,view.toEye);
      if(view.debugView==6u){
        sun+=float3(saturate(.5+depth/5.0));
        continue;
      }
      float visible;
      let direct=min(float3(12),sunResponse(h,view.toEye,l,visible));
      let lamps=lampResponse(h,view.toEye);
      sun+=direct+lamps;
      lit+=luminance(direct)*visible+luminance(lamps);
      float3 material;
      let direction=frac(bounceTurn+float2(t,count==2?t:float(k)*.61803399));
      let lobe=frac(offset+(count>2?float(k)*.75487766:t));
      indirect+=scatter(h,view.toEye,l,lobe,direction,material);
      colour+=material;
      height+=depth;
      normal+=h.baseNormal;
      metal+=h.metal;
    }else if(view.debugView!=6u && view.sunDirection.y>0 && blocked(p+float3(0,.008,0),l,36.0)){
      shadow+=.57;
    }
  }
  let coverage=hits/count;
  if(view.debugView==6u){
    result[i]=float4(sun/max(hits,1.),coverage);
    return;
  }
  result[i]=float4(sun/count,coverage);
  response[i]=float4(colour/count,shadow/count);
  if(hits==0)return;
  let n=normal*rsqrt(max(dot(normal,normal),1e-10));
  let cameraNormal=float3(dot(n,view.right),-dot(n,view.up),dot(n,view.toEye));
  guide[i]=float4(cameraNormal*(1.+metal/hits),height/hits);
  bounce[i]=float4(indirect/max(colour,float3(.0001)),lit/max(luminance(sun),.0001));
}
#endif
