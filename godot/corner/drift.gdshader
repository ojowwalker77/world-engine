// Dust the wind lifts off dry, bare ground, drawn as low sheets that drift downwind. The sim
// says how much each cell gives (dust_tex) and how hard the wind blows there (wind_tex); this
// only draws it. Dust lifted upwind is carried over the cells downwind of it, thinning out.
// Each sheet sits a little higher (COLOR.a = its layer, 0 lowest); higher sheets are thinner.
shader_type spatial;
render_mode unshaded, cull_disabled, blend_mix, depth_draw_never, shadows_disabled;

uniform sampler2D dust_tex : hint_default_black, filter_linear, repeat_disable;  // R: 0..1
uniform sampler2D wind_tex : hint_default_black, filter_linear, repeat_disable;  // R: m/s
uniform vec2 field_origin = vec2(-28.0);
uniform float field_span = 56.0;
uniform vec2 wind_to = vec2(1.0, 0.0);
uniform vec3 dust_colour : source_color = vec3(0.85, 0.75, 0.6);
uniform float cell = 0.25;
// Dust lifted elsewhere in the valley and hanging in the air (the sim's haze, 0..1): it blows
// through here too, mostly in the higher sheets.
uniform float haze = 0.0;  // the corner's fine column, so the dust keeps the same pixels

varying vec3 world;
varying float layer;

void vertex() {
	world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	layer = COLOR.a;
}

float hash(vec2 p) {
	return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

float vnoise(vec2 p) {
	vec2 i = floor(p);
	vec2 f = fract(p);
	f = f * f * (3.0 - 2.0 * f);
	return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y);
}

float field(sampler2D t, vec2 p) {
	return texture(t, (p - field_origin) / field_span).r;
}

void fragment() {
	// Snap to the fine columns and step time: the dust moves in whole pixels like the rest.
	vec2 p = (floor(world.xz / cell) + 0.5) * cell;
	float t = floor(TIME * 12.0) / 12.0;
	float ms = field(wind_tex, p);
	// What is lifted here, plus what blows in from upwind, thinning with distance.
	float d = field(dust_tex, p);
	d = max(d, 0.75 * field(dust_tex, p - wind_to * 4.0));
	d = max(d, 0.5 * field(dust_tex, p - wind_to * 8.0));
	d = max(d, 0.3 * field(dust_tex, p - wind_to * 12.0));
	// A little dust already shows; the sim's 0..1 is how much is lifted, not how opaque.
	d = sqrt(d);
	d = max(d, haze * (0.35 + 0.25 * layer));
	// Gusts: billows that ride the cell's wind, stretched along it.
	vec2 side = vec2(-wind_to.y, wind_to.x);
	vec2 q = vec2(dot(p, wind_to) - t * ms, dot(p, side) * 1.8 + layer * 7.0);
	float n = vnoise(q * 0.45) * 0.65 + vnoise(q * 1.1 + 3.1) * 0.35;
	float a = d * smoothstep(0.35, 0.8, n) * (1.0 - layer * 0.45);
	ALBEDO = dust_colour * (0.94 + 0.1 * n);
	ALPHA = floor(clamp(a * 1.3, 0.0, 0.75) * 5.0) / 5.0;
}
