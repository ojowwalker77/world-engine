// The corner's ground: grass tops speckled in a few tones, cut-stone ledge faces with moss on
// their lips, a pebbly brook bed, and soil on the cut sides of the block.
shader_type spatial;
render_mode cull_back, specular_disabled;
#include "res://corner/look.gdshaderinc"

uniform vec3 dry_grass : source_color = vec3(0.74, 0.62, 0.24);
uniform vec3 lush_grass : source_color = vec3(0.48, 0.54, 0.17);
uniform vec3 deep_grass : source_color = vec3(0.30, 0.44, 0.13);
uniform vec3 gold : source_color = vec3(0.88, 0.76, 0.26);
uniform vec3 dirt : source_color = vec3(0.62, 0.40, 0.22);
uniform vec3 stone : source_color = vec3(0.92, 0.78, 0.66);
uniform vec3 stone_dark : source_color = vec3(0.62, 0.53, 0.50);
uniform vec3 moss : source_color = vec3(0.56, 0.64, 0.16);
uniform vec3 bed : source_color = vec3(0.50, 0.55, 0.42);
uniform vec3 soil : source_color = vec3(0.40, 0.27, 0.18);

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

vec3 grass_top(vec3 c) {
	// c: r cover, g greenness, b wet.
	vec2 t = floor(wp.xz / 0.05);
	float n = hash(t);
	float patch = vnoise(wp.xz * 0.45) * 0.65 + vnoise(wp.xz * 1.7) * 0.35;
	vec3 base = mix(dry_grass, lush_grass, clamp(c.g * 1.1 - 0.05, 0.0, 1.0));
	base = mix(base, gold, smoothstep(0.55, 0.8, patch) * 0.55);
	base = mix(base, deep_grass, smoothstep(0.42, 0.2, patch) * 0.5 + c.b * 0.35);
	vec3 col = base * (n < 0.33 ? 0.86 : (n < 0.8 ? 1.0 : 1.12));
	// Bare earth where the grass is thin.
	float bare = smoothstep(0.35, 0.05, c.r + (n - 0.5) * 0.15);
	col = mix(col, dirt * (0.9 + 0.2 * n), bare);
	return col;
}

vec3 stone_face() {
	// Coursed blocks along the face; which horizontal axis runs along it depends on the normal.
	float along = abs(wn.x) > 0.5 ? wp.z : wp.x;
	float course = 0.5;
	float row = floor(wp.y / course);
	float y = fract(wp.y / course);
	float len = 0.85;
	float a = along / len + hash(vec2(row, 7.0)) * 3.0;
	float idx = floor(a);
	float x = fract(a);
	float h = hash(vec2(row, idx));
	vec3 col = mix(stone, stone_dark, h * h * 0.8);
	col *= 0.92 + 0.12 * hash(vec2(idx, row) + floor(vec2(x * 6.0, y * 4.0)));
	// Bevel: lit top edge, dark bottom, dark mortar gaps.
	// Each block is a little rounded: lit top and left, shaded foot and right, dark joints.
	if (y > 0.82) col *= 1.12;
	if (x < 0.12) col *= 1.06;
	if (y < 0.22) col *= 0.84;
	if (x > 0.9) col *= 0.88;
	if (x < 0.04 || y < 0.06) col *= 0.5;
	return col;
}

void fragment() {
	vec3 c = COLOR.rgb;
	vec3 col;
	if (kind < 0.25) {
		col = grass_top(c);
	} else if (kind < 0.6) {
		// Brook bed: pebbles under the water.
		vec2 t = floor(wp.xz / 0.12);
		float n = hash(t);
		col = bed * (0.8 + 0.4 * n);
	} else if (kind < 0.9) {
		// Stone ledge face. UV.x is the height of the top it hangs from, UV.y its foot.
		col = stone_face();
		float below_top = UV.x - wp.y;
		float lip = 0.1 + 0.22 * vnoise(vec2((abs(wn.x) > 0.5 ? wp.z : wp.x) * 3.0, 1.0));
		float spot = hash(floor(vec2((abs(wn.x) > 0.5 ? wp.z : wp.x), wp.y) / 0.1));
		if (below_top < lip) col = moss * (0.85 + 0.3 * spot);
		else if (below_top < lip + 0.4 && spot > 0.7) col = mix(col, moss, 0.7);
		// Darker toward the foot.
		col *= mix(0.72, 1.0, smoothstep(0.0, 0.5, wp.y - UV.y));
	} else {
		// The cut sides of the block: soil over rock.
		float below_top = UV.x - wp.y;
		float n = hash(floor(vec2((abs(wn.x) > 0.5 ? wp.z : wp.x), wp.y) / 0.12));
		col = below_top < 0.12 ? lush_grass : (below_top < 1.0 ? soil : stone_dark * 0.8);
		col *= 0.85 + 0.2 * n;
	}
	ALBEDO = col;
	ROUGHNESS = 1.0;
}
