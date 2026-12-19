// The corner's ground: grass tops speckled in a few tones, cut-stone ledge faces with moss on
// their lips, a pebbly brook bed, and soil on the cut sides of the block.
shader_type spatial;
uniform bool painted = false;
uniform bool outer_bank = false;
uniform sampler2D root_shade : hint_default_black, filter_linear, repeat_disable;
uniform float root_span = 0.0;
uniform bool scarp_surface = false;
uniform sampler2D strata : filter_nearest, repeat_disable;
uniform vec3 rock_palette[8];
uniform sampler2D stand_field : filter_linear, repeat_disable;
uniform vec2 map_origin;
uniform float bed_zero;
uniform vec2 strike;
render_mode cull_back, specular_disabled;
#define PAINTED_TURF
#include "res://corner/look.gdshaderinc"
#include "res://corner/pixel.gdshaderinc"

uniform vec3 dry_grass : source_color = vec3(0.86, 0.68, 0.22);
uniform vec3 lush_grass : source_color = vec3(0.46, 0.66, 0.17);
uniform vec3 deep_grass : source_color = vec3(0.20, 0.50, 0.17);
uniform vec3 gold : source_color = vec3(0.98, 0.78, 0.20);
uniform vec3 dirt : source_color = vec3(0.72, 0.40, 0.20);
uniform vec3 stone : source_color = vec3(0.98, 0.86, 0.74);
uniform vec3 stone_dark : source_color = vec3(0.74, 0.56, 0.44);
uniform vec3 moss : source_color = vec3(0.52, 0.72, 0.16);
uniform vec3 bed : source_color = vec3(0.50, 0.55, 0.42);
uniform vec3 soil : source_color = vec3(0.52, 0.28, 0.16);
// The sim's bare-ground colour per cell (soil, or rock where it is thin), over the window.
uniform sampler2D soil_tex : source_color, filter_linear, repeat_disable;
// The sim's soil kind per cell (R = kind / 255: 3 red earth, 4 black clay, 5 river silt,
// 6 salt crust, 7 soda crust, 8 calcrete), over the same window.
uniform sampler2D soil_kind_tex : filter_nearest, repeat_disable;
// 1 draws the bare soil everywhere, as if every plant were lifted off (the --soil view).
uniform float soil_only = 0.0;
uniform vec2 origin = vec2(-28.0);
uniform float span = 56.0;
// 0 draws stone faces bare, for looking at a rock on its own.
uniform float moss_on = 1.0;
// Snow lying per sim cell (R, mm of water / 255), over the same window as soil_tex.
uniform sampler2D snow_tex : filter_linear, repeat_disable;
uniform vec3 snow_lit : source_color = vec3(0.95, 0.96, 1.0);
uniform vec3 snow_shade : source_color = vec3(0.70, 0.76, 0.92);
// Volcanic ash lying per sim cell (R, mm / 255), over the same window.
uniform sampler2D ash_tex : filter_linear, repeat_disable;
uniform vec3 tephra : source_color = vec3(0.66, 0.64, 0.60);
uniform vec3 tephra_dark : source_color = vec3(0.42, 0.41, 0.40);
uniform vec3 rust : source_color = vec3(0.55, 0.34, 0.20);

varying vec3 wp;
varying vec3 wn;
varying flat float kind;

float hash(vec2 p) {
	return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

float vnoise(vec2 p) {
	vec2 i = floor(p);
	vec2 f = fract(p);
	f = f * f * (3.0 - 2.0 * f);
	return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y);
}

void vertex() {
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	wn = NORMAL;
	kind = COLOR.a;
}


vec2 hash2(vec2 p) {
	return vec2(hash(p), hash(p + vec2(17.3, 41.9)));
}

// Dry-stacked stones: a cellular pattern on the face, stretched so stones lie flat, each stone
// its own tone and size, rounded (lit along its top, shaded along its foot), with dark gaps
// between stones where moss creeps in. Snapped to 5 cm so it stays pixel art.
vec3 stone_face(vec3 rockc, out float gap) {
	float along = abs(wn.x) > 0.5 ? wp.z : wp.x;
	vec2 q = px_snap(vec2(along, wp.y), 0.05);
	vec2 p = q / vec2(0.62, 0.38);
	vec2 cell = floor(p);
	float f1 = 9.0;
	float f2 = 9.0;
	vec2 id = vec2(0.0);
	vec2 centre = vec2(0.0);
	for (int j = -1; j <= 1; j++) {
		for (int i = -1; i <= 1; i++) {
			vec2 c = cell + vec2(float(i), float(j));
			vec2 o = c + 0.15 + 0.7 * hash2(c);
			float d = length((p - o) * vec2(1.0, 1.25));
			if (d < f1) {
				f2 = f1;
				f1 = d;
				id = c;
				centre = o;
			} else if (d < f2) {
				f2 = d;
			}
		}
	}
	float edge = f2 - f1;
	gap = 1.0 - smoothstep(0.05, 0.12, edge);
	float h = hash(id);
	// Tones of the sim's rock here: lighter and darker stones of the same kind.
	vec3 col = mix(rockc * 1.1, rockc * 0.78, h * 0.9);
	col = mix(col, rockc * vec3(1.05, 0.95, 0.9), step(0.8, hash(id + 3.1)) * 0.6);
	// Rounded: brighter toward the stone's top, darker toward its foot and in toward the gaps.
	float up = clamp((p.y - centre.y) * 1.6, -1.0, 1.0);
	col *= 1.0 + 0.16 * up;
	col *= mix(0.78, 1.0, smoothstep(0.08, 0.3, edge));
	// A few pits and cracks inside each stone.
	col *= hash(floor(q / 0.1)) > 0.9 ? 0.85 : 1.0;
	col = mix(col, col * 0.5, gap);
	return col;
}

// A lava flow's face: the cooled flow split into upright columns about half a metre across,
// each its own tone, lit on one side and shaded on the other, with dark joints between and a
// few cross-cracks; iron weathers out of it in rusty streaks. Snapped to 5 cm.
vec3 basalt_face(vec3 rockc, out float gap) {
	float along = abs(wn.x) > 0.5 ? wp.z : wp.x;
	vec2 q = floor(vec2(along, wp.y) / 0.05) * 0.05 + 0.025;
	float w = 0.45 + 0.2 * hash(vec2(floor(q.x / 0.55), 3.0));
	float col_id = floor(q.x / w);
	float u = fract(q.x / w);
	float h = hash(vec2(col_id, 7.0));
	// Cross-cracks every metre or so, staggered between columns.
	float rows = fract((q.y + h * 0.9) / (0.8 + 0.5 * h));
	gap = max(1.0 - smoothstep(0.05, 0.12, u), 1.0 - smoothstep(0.0, 0.05, rows));
	vec3 c = mix(rockc * 1.18, rockc * 0.82, h);
	// Rounded edges: lit on one side, shaded on the other.
	c *= 0.86 + 0.3 * smoothstep(0.0, 1.0, u) * (1.0 - smoothstep(0.75, 1.0, u));
	// Rust streaks run down from some joints.
	float streak = step(0.75, hash(vec2(col_id, floor(q.y / 1.2)))) * (1.0 - smoothstep(0.1, 0.4, u));
	c = mix(c, rust * 0.9, streak * 0.45);
	c = mix(c, c * 0.45, gap);
	return c;
}

// An ash bed's face: soft, pale and finely layered, each fall its own band, worn back a little
// between harder bands. Snapped to 5 cm.
vec3 tuff_face(vec3 rockc) {
	float along = abs(wn.x) > 0.5 ? wp.z : wp.x;
	vec2 q = floor(vec2(along, wp.y) / 0.05) * 0.05 + 0.025;
	float layer = floor(q.y / 0.15);
	float t = hash(vec2(layer, 11.0));
	vec3 c = rockc * (0.9 + 0.2 * t);
	c = mix(c, c * vec3(1.04, 0.98, 0.9), step(0.7, t) * 0.5);
	// The thin partings between falls.
	c *= fract(q.y / 0.15) < 0.2 ? 0.84 : 1.0;
	c *= 0.95 + 0.1 * hash(floor(q / 0.1));
	return c;
}

// A salt flat: a white crust cracked into polygons whose rims push up as ridges, the plates
// between them a little grey with dust, snapped to 5 cm like the rest.
// Fire, in the sim's own code (snow_tex B): 255 burning now, else days since it burned.
uniform vec3 char_black : source_color = vec3(0.13, 0.11, 0.10);
uniform vec3 ash_grey : source_color = vec3(0.55, 0.53, 0.50);
uniform vec3 ember : source_color = vec3(1.0, 0.42, 0.08);
uniform float drought = 0.0;
uniform vec3 salt_white : source_color = vec3(0.97, 0.96, 0.92);
uniform vec3 salt_dust : source_color = vec3(0.72, 0.68, 0.62);
vec3 salt_crust() {
	vec2 q = px_snap(wp.xz, 0.05);
	vec2 p = q / 0.9;
	vec2 cell = floor(p);
	float f1 = 9.0;
	float f2 = 9.0;
	vec2 id = vec2(0.0);
	for (int j = -1; j <= 1; j++) {
		for (int i = -1; i <= 1; i++) {
			vec2 cc = cell + vec2(float(i), float(j));
			vec2 o = cc + 0.2 + 0.6 * hash2(cc);
			float d = length(p - o);
			if (d < f1) { f2 = f1; f1 = d; id = cc; }
			else if (d < f2) { f2 = d; }
		}
	}
	float rim = 1.0 - smoothstep(0.04, 0.11, f2 - f1);
	float foot = smoothstep(0.11, 0.16, f2 - f1) * (1.0 - smoothstep(0.16, 0.24, f2 - f1));
	vec3 plate = mix(salt_dust, salt_white, 0.25 + 0.35 * hash(id) + 0.25 * f1);
	plate *= 0.95 + 0.08 * hash(floor(q / 0.1));
	plate *= 1.0 - 0.12 * foot;
	return mix(plate, salt_white * 1.06, rim);
}

// The soil kind under a point. Looked up a little off, by smooth noise, so the borders between
// kinds wander like real ones instead of following the 4 m sim cells.
float soil_kind() {
	vec2 j = vec2(vnoise(wp.xz * 0.6), vnoise(wp.xz * 0.6 + 19.1)) - 0.5;
	return floor(texture(soil_kind_tex, (wp.xz + j * 3.0 - origin) / span).r * 255.0 + 0.5);
}

// Distance to the nearest crack in a net of polygons `size` m across (cellular noise).
float cracks(float size, out vec2 id) {
	vec2 p = (px_snap(wp.xz, 0.05)) / size;
	vec2 cell = floor(p);
	float f1 = 9.0;
	float f2 = 9.0;
	for (int j = -1; j <= 1; j++) {
		for (int i = -1; i <= 1; i++) {
			vec2 cc = cell + vec2(float(i), float(j));
			vec2 o = cc + 0.15 + 0.7 * hash2(cc);
			float d = length(p - o);
			if (d < f1) { f2 = f1; f1 = d; id = cc; }
			else if (d < f2) { f2 = d; }
		}
	}
	return f2 - f1;
}

// Bare soil in the grain of its kind. `wet` is how wet the top is (0..1), `n` a 5 cm speckle.
vec3 soil_face(vec3 ground, float wet, float n) {
	float k = soil_kind();
	vec3 col = ground * (0.88 + 0.24 * n);
	if (abs(k - 3.0) < 0.5) {
		// Red earth: loose crumbs, a few darker clods.
		float clod = step(0.82, hash(floor(px_snap(wp.xz, 0.15) / 0.15)));
		col = ground * (0.84 + 0.3 * n) * (1.0 - 0.18 * clod);
	} else if (abs(k - 4.0) < 0.5) {
		// Black clay: dry, it splits into plates with deep dark cracks; wet, it swells shut
		// into a smooth dark sheen.
		vec2 id;
		float e = cracks(0.55, id);
		float gap = 1.0 - smoothstep(0.03, 0.08, e);
		vec3 plate = ground * (0.9 + 0.2 * hash(id)) * (0.95 + 0.1 * n);
		vec3 dry = mix(plate * 1.12, ground * 0.25, gap);
		vec3 sticky = ground * 0.72 * (0.96 + 0.06 * n);
		col = mix(dry, sticky, smoothstep(0.45, 0.75, wet));
	} else if (abs(k - 5.0) < 0.5) {
		// River silt: fine and even, in faint bands where floods laid it down.
		float band = vnoise(vec2(wp.x * 0.4, wp.z * 3.0));
		col = ground * (0.92 + 0.08 * n) * (0.94 + 0.12 * band);
	} else if (abs(k - 6.0) < 0.5) {
		col = salt_crust();
	} else if (abs(k - 7.0) < 0.5) {
		// Soda: the same crust, greyer, the plates stained with the ground's own colour.
		col = mix(salt_crust(), ground, 0.35);
	} else if (abs(k - 8.0) < 0.5) {
		// Calcrete: chalky ground with pale lumps of the hard pan breaking through.
		float lump = hash(floor(px_snap(wp.xz, 0.1) / 0.1));
		float sides = hash(floor(px_snap(wp.xz, 0.1) / 0.1) + vec2(0.0, 1.0));
		col = ground * (0.9 + 0.16 * n);
		if (lump > 0.86) col = vec3(0.95, 0.93, 0.86) * (0.92 + 0.1 * n);
		else if (sides > 0.86) col *= 0.82;
	}
	return col;
}

vec3 grass_top(vec3 c) {
	// c: r cover, g greenness, b wet.
	// A 5 cm speckle, snapped to whole pixels; it only shows once it is big enough not to
	// flicker. From farther off the grass reads by its clumps instead.
	vec2 t = floor(px_snap(wp.xz, 0.05) / max(0.05, px_m));
	float n = hash(t);
	if (scarp_surface) {
		vec2 field_size = vec2(textureSize(stand_field, 0)) * 4.0;
		vec4 stand = texture(stand_field, (wp.xz - map_origin) / field_size);
		c.rg = stand.ra;
		n = mix(0.5, n, 0.28);
	}
	float speck = (painted ? 0.035 : 0.14) * resolves(0.1);
	float patch = vnoise(wp.xz * 0.45) * 0.65 + vnoise(wp.xz * 1.7) * 0.35;
	vec3 base = mix(dry_grass, lush_grass, clamp(c.g * 1.1 - 0.05, 0.0, 1.0));
	base = mix(base, gold, smoothstep(0.55, 0.8, patch) * 0.55);
	base = mix(base, deep_grass, smoothstep(0.42, 0.2, patch) * 0.5 + c.b * 0.35);
	// The same clumps the blades standing here are drawn with (corner/tuft.gdshader).
	if (painted) base = mix(base, mix(vec3(0.85,0.65,0.26),vec3(0.57,0.63,0.23),c.g),0.52);
	vec3 col = base * (painted ? mix(0.86, 1.09, patch) : grass_clump(wp.xz, 0.45));
	col *= n < 0.33 ? 1.0 - speck : (n < 0.8 ? 1.0 : 1.0 + speck * 0.85);
	// Bare ground where the grass is thin: the sim's soil, or its rock where soil is thin,
	// in the grain of its soil kind.
	vec3 ground = soil_face(texture(soil_tex, (wp.xz - origin) / span).rgb, c.b, n);
	float cover_noise = scarp_surface ? (patch - 0.5) * 0.38 : (n - 0.5) * 0.15;
	float bare = soil_only > 0.5 ? 1.0 : 1.0 - smoothstep(0.05, 0.35, c.r + cover_noise);
	col = mix(col, ground, bare);
	if (root_span > 0.0) {
		float occlusion = texture(root_shade, wp.xz / root_span + 0.5).r;
		col *= mix(vec3(1.0), vec3(0.42, 0.54, 0.67), occlusion);
	}
	return col;
}

// Exposed beds on a continuous slope. Keep fractures aligned across
// changes in the normal, including where a shelf turns into its top.
vec3 scarp_rock(vec3 turf) {
	vec2 xz = px_snap(wp.xz, 0.055);
	float y = floor(wp.y * 18.0) / 18.0;
	float wear = vnoise(xz * 1.6 + y * 0.27);
	float flakes = vnoise(xz * 6.8 + vec2(y * 2.1, -y * 4.3));
	float bare = 1.0 - smoothstep(0.34, 0.87, wn.y + (wear - 0.5) * 0.19 + (flakes - 0.5) * 0.067);
	if (bare <= 0.0) return turf;

	ivec2 cell = ivec2(floor((wp.xz - map_origin) * 0.25));
	int rock_id = -1;
	for (int i = 0; i < 8; i++) {
		vec2 layer = texelFetch(strata, ivec2(cell.x * 8 + i, cell.y), 0).rg;
		if (wp.y + bed_zero > layer.x) {
			rock_id = int(round(layer.y));
			break;
		}
	}
	if (rock_id < 0 || rock_id >= 8) return turf;
	vec3 base = rock_palette[rock_id];
	float broad = vnoise(xz * 0.36);
	vec3 c = base * mix(0.84, 1.18, broad) * mix(0.87, 1.12, wear);
	// Staggered cross fractures interrupt the long cooling joints in lava.
	// The softer ash beds split into shallow steps along the bedding.
	bool lava = rock_id == 4;
	bool ash = rock_id == 7;
	float along = dot(xz - map_origin, strike);
	float bend = vnoise(vec2(along * 0.48, y * 0.31));
	float u = along + 0.42 * bend + 0.11 * wear + 0.035 * flakes;
	// Let the spacing widen and narrow across each run of columns.
	u += 0.42 * vnoise(vec2(along * 0.81, 3.0));
	float v = y + 0.46 * broad + 0.18 * wear + 0.045 * flakes;
	vec2 q = vec2(u, v) / (lava ? vec2(0.76, 1.98) : vec2(1.12, 0.57));
	if (lava) {
		float offset = hash(vec2(floor(q.x), 7.0));
		q.y = q.y * (0.72 + 0.63 * offset) + offset;
	}
	else q.x += hash(vec2(floor(q.y), 3.0));
	vec2 f = fract(q);
	float slab_tone = hash(floor(q));
	float split = 1.0 - smoothstep(0.0, 0.085, min(f.x, 1.0 - f.x));
	float seam = 1.0 - smoothstep(0.0, 0.065, f.y);
	float lip = smoothstep(0.75, 0.98, f.y);
	float joint = max(split * (ash ? 0.41 : 0.92), seam);
	joint *= smoothstep(0.06, 0.42, flakes + 0.23 * wear);
	float facets = floor(4.0 * flakes + 1.4 * wear) * 0.25;
	c *= 0.91 + 0.15 * facets;
	float bevel = (1.0 - smoothstep(0.06, 0.25, f.x)) * (1.0 - split);
	c += vec3(0.17, 0.12, 0.075) * bevel * (0.28 + 0.72 * bend);
	c *= mix(0.90, 1.06, smoothstep(0.0, 0.45, f.y));
	c *= 0.82 + slab_tone * 0.32 + lip * 0.16 - joint * (0.25 + 0.24 * wear);
	c += vec3(0.11,0.077,0.042) * (1.0 - joint) * (lip + 0.64 * wn.y) * wear;
	if (ash) c *= 0.95 + 0.10 * smoothstep(0.0, 0.37, fract(v * 4.5));
	// Broken slivers of the lip catch sun above a darker recess.
	float rim = 4.0 * bare * (1.0 - bare);
	c += vec3(0.13, 0.09, 0.054) * rim * smoothstep(0.4, 0.78, flakes);
	return mix(turf, c, bare);
}

void fragment() {
	vec3 c = COLOR.rgb;
	vec3 col;
	// The outer bank carries signed distance to the water in UV.x.
	float material = kind;
	if (outer_bank && UV.y < -1.99 && kind < 0.45) {
		material = UV.x > -0.055 ? 0.4 : 0.0;
	}
	float salt = texture(snow_tex, (wp.xz - origin) / span).g;
	if (material < 0.25 && salt > 0.5) {
		col = salt_crust();
	} else if (material < 0.25) {
		col = grass_top(c);
		if (scarp_surface) {
			col = scarp_rock(col);
		} else if (wn.y < 0.5) {
			// The turf edge of a low step: lit like the ground above it, so a gentle slope of
			// many small steps reads as one slope from far off. Close up, where a step is several
			// pixels tall, it shows as a slightly darker band.
			float steps = smoothstep(3.0, 5.0, 0.2 / px_m);
			NORMAL = normalize((VIEW_MATRIX * vec4(0.0, 1.0, 0.0, 0.0)).xyz);
			col *= 1.0 - 0.12 * steps;
		}
	} else if (material < 0.45) {
		// Brook bed: pebbles under the water.
		vec2 t = floor(px_snap(wp.xz, 0.12) / 0.12);
		float n = hash(t);
		col = bed * (0.8 + 0.4 * n);
		if (painted) {
			// Gravel settles in irregular pockets. The two nearest centres give
			// each pebble a different outline and a dark seam with its neighbours.
			vec2 q = px_snap(wp.xz, 0.035) * 3.4;
			q += 0.62 * vec2(vnoise(q*0.54), vnoise(q*0.47+8.9));
			float nearest = 9.0;
			float second = 9.0;
			float grain = 0.0;
			vec2 delta = vec2(0.0);
			for (int j = -1; j <= 1; j++) {
				for (int i = -1; i <= 1; i++) {
					vec2 cell = floor(q) + vec2(float(i),float(j));
					vec2 d = q - cell - (0.08 + 0.84 * hash2(cell));
					float dist = dot(d,d);
					if (dist < nearest) {
						second = nearest;
						nearest = dist;
						delta = d;
						grain = hash(cell + 31.0);
					} else {
						second = min(second, dist);
					}
				}
			}
			float rim = smoothstep(0.018,0.17,second-nearest);
			vec3 gravel = mix(bed,vec3(0.86,0.76,0.46),grain);
			float shoulder = 0.86 - 0.38*delta.y - 0.28*nearest;
			col = mix(bed*0.56,gravel*shoulder,rim*resolves(0.24));
		}
	} else if (material < 0.6) {
		// A dry stream bed: pale gravel and cobbles of the ground around.
		vec2 t = floor(px_snap(wp.xz, 0.1) / 0.1);
		float n = hash(t);
		vec3 ground = texture(soil_tex, (wp.xz - origin) / span).rgb;
		col = mix(ground, vec3(0.82, 0.78, 0.70), 0.45) * (0.78 + 0.4 * n);
		// In a drought the last pools dry to mud that shrinks into plates with dark cracks.
		if (drought > 0.5) {
			vec3 plate = salt_crust();
			float lum = dot(plate, vec3(0.333));
			// The crust's bright rims are the cracks here: dark gaps between pale plates.
			col = mix(vec3(0.62, 0.50, 0.37) * (0.9 + 0.15 * n), vec3(0.24, 0.17, 0.11), step(0.97, lum));
		}
	} else if (material < 0.9) {
		// Stone ledge face. UV.x is the height of the top it hangs from, UV.y its foot.
		// The vertex alpha says which bed it cuts: 0.7 ash, 0.8 lava, else stacked stone.
		float gap;
		if (material > 0.77 && material < 0.85) {
			col = basalt_face(c, gap);
		} else if (material < 0.72) {
			col = tuff_face(c);
			gap = 0.0;
		} else {
			col = stone_face(c, gap);
		}
		float run = abs(wn.x) > 0.5 ? wp.z : wp.x;
		float below_top = UV.x - wp.y;
		float lip = 0.08 + 0.25 * vnoise(vec2(run * 3.0, 1.0));
		float spot = hash(floor(vec2(run, wp.y) / 0.1));
		// Moss: a ragged lip hanging from the top, and in the gaps near it.
		if (moss_on > 0.5 && below_top < lip) col = moss * (0.85 + 0.3 * spot);
		else if (moss_on > 0.5 && gap > 0.5 && below_top < lip + 0.7 && spot > 0.45) col = moss * 0.7;
		// Darker toward the foot.
		col *= mix(0.72, 1.0, smoothstep(0.0, 0.5, wp.y - UV.y));
		// The low steps of a salt flat are crusted mud, not stone.
		if (salt > 0.5 && UV.x - UV.y < 0.5) col = mix(salt_dust, salt_white, 0.35) * mix(0.8, 1.0, smoothstep(0.0, 0.2, wp.y - UV.y));
	} else {
		// The cut sides of the block: soil over rock.
		float below_top = UV.x - wp.y;
		float n = hash(floor(px_snap(vec2((abs(wn.x) > 0.5 ? wp.z : wp.x), wp.y), 0.12) / 0.12)) * resolves(0.12) + 0.5 * (1.0 - resolves(0.12));
		vec3 earth = texture(soil_tex, (wp.xz - origin) / span).rgb * vec3(0.92, 0.76, 0.62);
		vec3 turf = soil_only > 0.5 ? earth : lush_grass;
		col = below_top < 0.12 ? turf : (below_top < 1.0 ? earth : stone_dark * 0.8);
		// On a salt flat the crust caps the step, over the grey mud it formed on.
		if (salt > 0.5) col = below_top < 0.12 ? salt_white * 0.92 : salt_dust * 0.85;
		col *= 0.85 + 0.2 * n;
	}
	// Snow: on level ground it covers once a few mm lie and hides everything past ~30 mm; on a
	// ledge face it only caps the lip and fills the gaps near the top.
	float snow_mm = texture(snow_tex, (wp.xz - origin) / span).r * 255.0;
	if (snow_mm > 1.0 && material < 0.9) {
		vec2 st = floor(px_snap(wp.xz, 0.05) / 0.05);
		float sn = hash(st + 7.0);
		vec3 white = mix(snow_shade, snow_lit, 0.55 + 0.45 * sn);
		if (wn.y > 0.5 && material < 0.45 && material >= 0.25) {
			// Under water: no snow on the brook bed.
		} else if (wn.y > 0.5) {
			float cover_s = smoothstep(0.0, 14.0, snow_mm + (sn - 0.5) * 8.0 + (vnoise(wp.xz * 0.8) - 0.5) * 10.0);
			col = mix(col, white, cover_s);
		} else {
			float below = scarp_surface ? 1.0 : UV.x - wp.y;
			float cap = 0.04 + snow_mm / 400.0 + 0.1 * vnoise(vec2((abs(wn.x) > 0.5 ? wp.z : wp.x) * 4.0, 3.0));
			if (below < cap) col = white;
		}
	}
	// Volcanic ash: a grey layer over the ground that hides it once a couple of centimetres lie,
	// speckled with darker grains; on a ledge face only its lip, and none under the brook.
	float ash_mm = texture(ash_tex, (wp.xz - origin) / span).r * 255.0;
	if (ash_mm > 0.3 && material < 0.9 && !(material >= 0.25 && material < 0.45)) {
		vec2 at = floor(wp.xz / 0.05);
		float an = hash(at + 31.0);
		vec3 grey = mix(tephra, tephra_dark, step(0.85, an) * 0.7) * (0.92 + 0.12 * an);
		if (wn.y > 0.5) {
			float cover_a = smoothstep(0.3, 20.0, ash_mm + (an - 0.5) * 3.0 + (vnoise(wp.xz * 0.6) - 0.5) * 6.0);
			col = mix(col, grey, cover_a);
		} else {
			float below = scarp_surface ? 1.0 : UV.x - wp.y;
			if (below < 0.03 + ash_mm / 300.0) col = grey;
		}
	}
	// Fire: a burning cell is black stubble with embers; a burnt one goes from char to grey ash,
	// fading over the 240 days the sim keeps the scar.
	int burn = int(round(texture(snow_tex, (wp.xz - origin) / span).b * 255.0));
	if (burn > 0 && material < 0.9 && !(material >= 0.25 && material < 0.45)) {
		vec2 bt = floor(px_snap(wp.xz, 0.06) / 0.06);
		float bn = hash(bt + 13.0);
		float patch = vnoise(wp.xz * 0.9);
		if (burn == 255) {
			vec3 burnt = mix(char_black, char_black * 1.6, bn);
			col = wn.y > 0.5 ? burnt : mix(col, burnt, 0.6);
			if (wn.y > 0.5 && bn > 0.86 - 0.25 * patch) EMISSION = ember * (1.5 + 2.0 * bn);
		} else {
			float fresh = 1.0 - float(burn) / 240.0;
			// Char first; within weeks the wind leaves pale ash in patches, then the scar fades.
			vec3 scar = mix(char_black, ash_grey, smoothstep(0.0, 0.25, 1.0 - fresh) * (0.4 + 0.6 * patch));
			scar *= 0.9 + 0.2 * bn;
			float k = wn.y > 0.5 ? fresh : fresh * 0.4;
			col = mix(col, scar, clamp(k * 1.15, 0.0, 1.0));
		}
	}
	ALBEDO = col;
	ROUGHNESS = 1.0;
}
