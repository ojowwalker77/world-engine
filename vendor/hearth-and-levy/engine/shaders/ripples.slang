// Moving water, drawn over the finished image.
//
// Nothing is traced here. The waves come from waves.slang. Each ripple tilts the water a little, and the
// tilt says where in the finished mirror image and bed to look. That keeps moving water as free of noise
// as the rest.
#pragma once
#include "view.slang"
#include "terrain.slang"

static const float2 WIND = float2(0.8, 0.6);
static const int MIRROR_TAPS = 6; // 6 golden-angle taps keep ripple reflections smooth at half the cost
static const float MOSTLY_WATER = 0.3; // share of samples from which a pixel may be looked up
static const float USUAL_DISTANCE = 6.0; // metres to whatever is mirrored, where the sky hides the answer
static const float EYE_DISTANCE = 70.0; // metres, for glints only
static const float BRIGHTEST_GLINT = 16.0;
static const float SPARK = 0.018; // metres, the size of a facet that flashes
static const float GLITTER = 0.3; // strength of sun and lantern in the waves. All of it would hide the water
static const float GLOW = 0.05; // share of the glitter that is an even shine, the rest is sparks
static const float FOCUSING = 0.25; // sideways shift of light per metre of depth and unit of slope: 1 - 1/1.333
static const float2x2 WAVE_TURN = float2x2(0.82, 0.57, -0.57, 0.82); // of the second tile against the first
static const float2x2 FINE_TURN = float2x2(0.28, -0.96, 0.96, 0.28); // of its small copy, which makes the finest ripples
static const float FINE = 3.3; // how much smaller that is
static const float CLOUD_HEIGHT = 130.0; // metres. Low, so that their mirror images keep a shape between the waves
static const float CLOUD_TILE = 210.0; // metres after which they repeat

struct Ripples {
  float2 slope;
  float hidden; // variance of the slopes that no tile shows
};

// How strong the wind is over a spot. Gusts wander over open water as darker, rougher patches, and
// between them it lies almost smooth.
float windAt(float2 p) {
  let drift = p - WIND * view.time * 1.1;
  let broad = waves.SampleLevel(linearRepeat, float3(drift / 97.0, 2), 2.0).y;
  let fine = waves.SampleLevel(linearRepeat, float3(drift.yx / 41.0 + 0.3, 2), 1.0).x;
  return 0.25 + 0.55 * broad + 0.35 * fine;
}

// What wake.slang knows about a spot.
float4 wakeAt(float2 p) {
  let inside = min(p - view.wake.xy, view.wake.xy + view.wake.z - p);
  let edge = min(inside.x, inside.y);
  if (view.wake.w == 0.0 || edge <= 0.0) { return float4(0.0); }
  return wakeMap.SampleLevel(linearRepeat, p / view.wake.z, 0.0) * smoothstep(0.0, 1.5, edge);
}

float2 wakeSlope(float2 p) {
  if (view.wake.w == 0.0) { return float2(0.0); }
  let e = float2(WAKE_CELL, 0.0);
  return float2(wakeAt(p + e).r - wakeAt(p - e).r, wakeAt(p + e.yx).r - wakeAt(p - e.yx).r) / (2.0 * WAKE_CELL);
}

// One tile of waves: slope, height, and square of the slope. Far zoom reads its smaller copies.
float4 waveTile(float2 p, uint layer, float smaller) {
  let metres = WAVE_TILES[layer] / smaller;
  let lod = max(0.0, log2(float(WAVE_TEXELS) / (metres * view.pixelsPerMetre)));
  return waves.SampleLevel(linearRepeat, float3(p / metres, layer), lod);
}

// `wind` is world.ripple times windAt(), which hardly changes from one pixel to the next.
Ripples ripplesAt(float2 p, float depth, float wind) {
  // Long waves die out first where it gets shallow. Ripples gather on the crests.
  let long = waveTile(p, 0u, 1.0);
  let short = waveTile(mul(p, WAVE_TURN), 1u, 1.0);
  let fine = waveTile(mul(p, FINE_TURN), 1u, FINE);
  let crest = clamp(0.75 + 0.9 * long.b, 0.35, 1.5);
  let strength = wind * float3(smoothstep(0.0, 0.9, depth), smoothstep(0.0, 0.2, depth), 0.85 * crest * smoothstep(0.0, 0.1, depth));
  let unseen = max(float3(0.0), float3(long.a - dot(long.xy, long.xy), short.a - dot(short.xy, short.xy), fine.a - dot(fine.xy, fine.xy)));
  // Small waves ride on those of the wake and break up the light on them.
  let wake = wakeSlope(p);
  let slope = long.xy * strength.x + mul(WAVE_TURN, short.xy) * strength.y + mul(FINE_TURN, fine.xy) * strength.z + wake;
  return Ripples(slope, dot(unseen, strength * strength) + 0.12 * dot(wake, wake));
}

// How high the water stands at this moment, waves included.
float surfaceOf(float2 p) {
  let level = waterLevel(p);
  let strength = world.ripple * windAt(p) * smoothstep(0.0, 0.9, level - groundHeight(p));
  return level + waveTile(p, 0u, 1.0).b * strength + wakeAt(p).r;
}

static const float CAUSTICS_END = 1.5; // metres of depth from where on the bed is too dim for them

// Ripples act as lenses. The brightness of the bed is how much they squeeze the light together.
float caustic(float2 bed, float depth, float wind) {
  let shown = smoothstep(CAUSTICS_END, 0.6 * CAUSTICS_END, depth);
  if (shown == 0.0) { return 1.0; }
  let across = view.sunDirection.xz / REFRACTION;
  let above = bed + across / sqrt(1.0 - dot(across, across)) * depth;
  let reach = depth * FOCUSING;
  let e = max(0.035, 0.8 / view.pixelsPerMetre);
  let middle = ripplesAt(above, depth, wind).slope;
  let dx = (ripplesAt(above + float2(e, 0.0), depth, wind).slope - middle) / e;
  let dz = (ripplesAt(above + float2(0.0, e), depth, wind).slope - middle) / e;
  let squeeze = (1.0 - dx.x * reach) * (1.0 - dz.y * reach) - dx.y * dz.x * reach * reach;
  return lerp(1.0, min(1.0 / max(abs(squeeze), 0.14), 5.0), shown);
}

// The sky as water mirrors it, with clouds that drift over the land. `spread` is the range of slopes
// that a pixel sees, which blurs them.
float3 cloudySky(float2 spot, float3 direction, float spread) {
  let clear = sky(direction);
  let rise = max(direction.y, 0.12);
  let place = spot + direction.xz / rise * CLOUD_HEIGHT - WIND * view.time * 2.3;
  let lod = log2(1.0 + spread * 2.0 * CLOUD_HEIGHT / rise * float(WAVE_TEXELS) / CLOUD_TILE);
  let cloud = waves.SampleLevel(linearRepeat, float3(place / CLOUD_TILE, 2), clamp(lod, 2.5, 5.0));
  let white = lerp(view.sunColour, float3(luminance(view.sunColour)), 0.7);
  let lit = white * (0.12 + 0.1 * pow(max(dot(direction, view.sunDirection), 0.0), 3.0)) + view.zenith * 0.6;
  return lerp(clear, lit, cloud.x * 0.45);
}

float3 waterNormal(float2 slope) { return normalize(float3(-slope.x, 1.0, -slope.y)); }

float fresnel(float cosine) { return 0.02 + 0.98 * pow(1.0 - cosine, 5.0); }

// The slopes within one pixel: those too fine to see, and a little for what the tiles leave out.
float slopeVariance(Ripples ripples) { return ripples.hidden + 2e-4; }

// Light of a small bright source, mirrored by the slopes within the pixel that happen to face it.
// Parallel view rays would make the whole lake flash at once, so glints see an eye at a distance.
float glint(float3 spot, Ripples ripples, float3 toLight, float size) {
  let toEye = normalize(view.focus + view.toEye * EYE_DISTANCE - spot);
  let h = normalize(toLight + toEye);
  let miss = -h.xz / h.y - ripples.slope;
  // The facets lean every way around the slope that can be seen.
  let variance = slopeVariance(ripples) + 0.0012 + 0.5 * size * size;
  let upright = h.y * h.y;
  let facing = exp(-dot(miss, miss) / variance) / (PI * variance * upright * upright);
  return facing * fresnel(dot(toEye, h)) / (4.0 * toEye.y);
}

// Glitter is thousands of small facets that each flash for a moment when they tilt just right. This
// field of flashes is one on average and belongs to the water, not to the screen.
float sparks(float2 p) {
  let size = SPARK * exp2(ceil(log2(max(1.0, 1.1 / (view.pixelsPerMetre * SPARK)))));
  let cell = int2(floor(p / size));
  let bits = scramble(asuint(cell.x) + scramble(asuint(cell.y)));
  let lots = float2(float(bits & 0xffffu), float(bits >> 16u)) / 65535.0;
  let away = frac(p / size) - 0.5 - (float2(lots.x, frac(lots.y * 7.3)) - 0.5) * 0.45;
  let turn = frac(view.time * (0.7 + 0.9 * lots.x) + lots.y);
  let flash = smoothstep(0.0, 0.07, turn) * smoothstep(0.24, 0.1, turn);
  let isBright = step(0.6, frac(lots.x * 13.7));
  return 60.0 * isBright * flash * smoothstep(0.48, 0.08, length(away));
}

// The pixel that shows a point, or the nearest one toward `pixel` that looks into water.
int2 waterPixel(int2 pixel, float3 point) {
  var shift = screenPosition(point) - float2(pixel) - 0.5;
  for (var i = 0; i < 2; i++) {
    let q = int2(floor(float2(pixel) + 0.5 + shift));
    if (onScreen(q) && bedBuffer[q].a > MOSTLY_WATER) { return q; }
    shift *= 0.5;
  }
  return pixel;
}

// Finds what a tilted mirror shows. A tilted ray that travels `distance` ends where a straight
// one from another spot on the water would, so the answer is already in the mirror image.
int2 mirrorPixel(int2 pixel, float3 spot, float3 direction, float distance) {
  let straight = reflect(-view.toEye, float3(0.0, 1.0, 0.0));
  return waterPixel(pixel, spot + (direction - straight * direction.y / straight.y) * distance);
}

float3 tiltedMirror(float2 slope) { return reflect(-view.toEye, waterNormal(slope)); }

float3 mirrorLight(int2 pixel, float3 spot, Ripples ripples) {
  let direction = tiltedMirror(ripples.slope);
  var distance = USUAL_DISTANCE;
  for (var i = 0; i < 3; i++) {
    let at = mirrorPixel(pixel, spot, direction, distance);
    if (mirrorBuffer[at].a > 0.1) { distance = waterBuffer[at].x; }
  }
  // The range of slopes within a pixel blurs the image. The taps never sit closer than a pixel.
  let sharpest = 0.5 / (view.pixelsPerMetre * distance);
  let spread = sqrt(slopeVariance(ripples) + sharpest * sharpest);
  let above = cloudySky(spot.xz, direction, spread);
  var sum = float3(0.0);
  for (var i = 0; i < MIRROR_TAPS; i++) {
    let angle = float(i) * 2.3999632;
    let radius = spread * sqrt((float(i) + 0.5) / float(MIRROR_TAPS)) * 1.4;
    let tap = tiltedMirror(ripples.slope + float2(cos(angle), sin(angle)) * radius);
    let mirror = mirrorBuffer[mirrorPixel(pixel, spot, tap, distance)];
    sum += mirror.rgb + (1.0 - mirror.a) * above;
  }
  return sum / float(MIRROR_TAPS);
}

// Light from the bed, bent at the surface and filtered by the water on its way.
float3 bedLight(int2 pixel, float3 spot, Ripples ripples, float wind) {
  let direction = refract(-view.toEye, waterNormal(ripples.slope), 1.0 / REFRACTION);
  var depth = waterBuffer[pixel].y;
  var at = pixel;
  for (var i = 0; i < 2; i++) {
    at = waterPixel(pixel, spot + direction * (depth / -direction.y));
    depth = waterBuffer[at].y;
  }
  let bed = bedBuffer[at];
  let share = bed.rgb / max(lightBuffer[at].rgb, float3(1e-5));
  let arriving = irradiance[at].rgb;

  // Only direct sunlight gathers into bright lines.
  let direct = carried[at].x * luminance(view.sunColour) * max(view.sunDirection.y, 0.0) / PI;
  let sunShare = min(direct / max(luminance(arriving), 1e-4), 1.0);
  let lines = lerp(1.0, caustic(spot.xz + direction.xz * (depth / -direction.y), depth, wind), sunShare);

  let clear = exp(-world.waterAbsorption * depth * (1.0 - 1.0 / direction.y));
  let shown = finishedColour(at) * min(share, float3(1.0)) / max(bed.a, 0.01);
  return shown * lines * clear + world.waterTint * arriving * (1.0 - clear);
}

// Where the view ray of a pixel meets the water. The bed below says which water that is. Streams
// slope a little, so the first guess is made once more from where it landed.
float3 waterPoint(int2 pixel) {
  let depth = toDepth(normalBuffer[pixel].a);
  let bed = worldPosition(float2(pixel) + 0.5 + view.jitter, depth);
  var spot = bed;
  for (var i = 0; i < 2; i++) {
    let level = waterLevel(spot.xz);
    if (level > bed.y - 1.0) { spot = bed + view.toEye * ((level - bed.y) / view.toEye.y); }
  }
  return spot;
}

// The part of a character that is under water, seen through the moving surface. The view ray is bent,
// so it looks for the body a little away from where it would be in air.
float3 withSunkActors(int2 pixel, float3 spot, Ripples ripples, float3 bed) {
  var colour = bed;
  let direction = refract(-view.toEye, waterNormal(ripples.slope), 1.0 / REFRACTION);
  let arriving = irradiance[pixel].rgb;
  for (var i = 0u; i < view.actorCount; i++) {
    let tile = actors[i];
    let depth = tile.water.x;
    let corner = tileCorner(tile);
    let place = float2(pixel) - corner;
    if (depth <= 0.0 || any(place < float2(0.0)) || any(place >= view.tilePixels)) { continue; }
    // First to where the ray passes closest to the middle of the body, then to its skin.
    // A deep tread can reach below the waist-relative origin.
    let kick = select(tile.water.y < 0.0, min(-tile.water.z, 0.6), 0.0);
    let deepest = (depth + kick + 0.1) / -direction.y;
    var t = clamp(dot(tile.middle.xz - spot.xz, direction.xz) / dot(direction.xz, direction.xz), 0.0, deepest);
    var seen = float4(0.0);
    var body = float3(0.0);
    var height = 0.0;
    var at = int2(0);
    for (var round = 0; round < 3; round++) {
      at = int2(floor(screenPosition(spot + direction * t)));
      let q = at - int2(corner);
      if (any(q < int2(0)) || any(float2(q) >= view.tilePixels)) { seen = float4(0.0); break; }
      seen = actorColour[uint3(q, int(i))];
      if (seen.a == 0.0) { break; }
      height = actorHeight[uint3(q, int(i))].x;
      body = worldPosition(float2(at) + 0.5 + view.jitter, toDepth(height));
      t = clamp((spot.y - body.y) / -direction.y, 0.0, deepest);
    }
    let under = spot.y - body.y;
    if (seen.a == 0.0 || under < 0.0) { continue; }
    let clear = exp(-world.waterAbsorption * under * (1.0 - 1.0 / direction.y));
    let sunk = seen.rgb / seen.a * clear + world.waterTint * arriving * (1.0 - clear);
    colour = lerp(colour, sunk, seen.a * (1.0 - inFront(at, height)));
  }
  return colour;
}

// White water: what the wake churned up, torn into flecks.
float3 withFoam(int2 pixel, float3 spot, float3 water) {
  let foam = wakeAt(spot.xz).a;
  if (foam < 0.01) { return water; }
  let drift = view.time * 0.05;
  let broad = waves.SampleLevel(linearRepeat, float3(spot.xz / 1.7 + drift, 2), 0.0).y;
  let fine = waves.SampleLevel(linearRepeat, float3(spot.zx / 0.61 - drift, 2), 0.0).y;
  let cover = smoothstep(0.0, 0.3, foam * 1.1 - 1.0 + broad * 0.55 + fine * 0.5);
  return lerp(water, irradiance[pixel].rgb * 0.6, cover * 0.75);
}

static const float SWASH = 0.035; // metres above the level that small waves run up the shore

// Waves that lap at the shore: a film of water that comes and goes, with a thin white edge.
float3 withSwash(int2 pixel, float3 land) {
  let depth = depthBuffer[pixel];
  let p = worldPosition(float2(pixel) + 0.5 + view.jitter, depth);
  let above = p.y - waterLevel(p.xz);
  if (above < 0.0 || above > 1.5 * SWASH) { return land; }
  // Every stretch of shore has a rhythm of its own.
  let place = waves.SampleLevel(linearRepeat, float3(p.xz / 19.0, 2), 1.0).xy;
  let beat = view.time * (0.75 + 0.3 * place.x) + 14.0 * place.y;
  let reach = SWASH * (0.5 + 0.35 * sin(beat) + 0.15 * sin(beat * 2.3 + 1.0)) * (0.6 + 0.8 * windAt(p.xz));
  let film = smoothstep(0.0, 0.006, reach - above);
  let damp = smoothstep(0.0, 0.012, SWASH * 0.95 - above);
  let edge = smoothstep(0.0045, 0.0, abs(above - reach)) * smoothstep(0.25, 0.8, cos(beat) * 0.5 + 0.7);
  let shine = film * 0.12 * sky(reflect(-view.toEye, float3(0.0, 1.0, 0.0)));
  return lerp(land * (1.0 - 0.3 * damp) * (1.0 - 0.2 * film) + shine, irradiance[pixel].rgb * 0.5, edge * 0.5);
}

float3 drawWater(int2 pixel) {
  let spot = waterPoint(pixel);
  let water = waterBuffer[pixel];
  let wind = world.ripple * windAt(spot.xz);
  let ripples = ripplesAt(spot.xz, water.y, wind);
  let reflected = min(fresnel(dot(waterNormal(ripples.slope), view.toEye)) * world.reflectivity, 1.0);

  let flashes = GLITTER * (GLOW + (1.0 - GLOW) * sparks(spot.xz));
  var sparkle = flashes * view.sunColour * glint(spot, ripples, view.sunDirection, 2.0 * view.sunRadius)
    * carried[pixel].x;
  let toLantern = view.lantern.xyz - spot;
  let distance = length(toLantern);
  let hidden = select(water.x < distance, mirrorBuffer[pixel].a, 0.0);
  sparkle += flashes * view.lanternColour / (distance * distance) * (1.0 - hidden)
    * glint(spot, ripples, toLantern / distance, view.lantern.w / distance);

  let below = withSunkActors(pixel, spot, ripples, bedLight(pixel, spot, ripples, wind));
  let whole = below * (1.0 - reflected) + mirrorLight(pixel, spot, ripples) * reflected + min(sparkle, float3(BRIGHTEST_GLINT));
  return withFoam(pixel, spot, whole);
}
