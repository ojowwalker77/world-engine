// The sim's clouds seen from above: a layer at the cloud base, drawn only once the eye stands
// higher than the clouds (fade). Seen from above a cloud's top is sunlit whatever the weather
// below it: bright on the side toward the sun, a cool sky-lit grey on the far side, the
// thickest middle piled highest. Flat tones in hard pixel steps, dithered between steps and at
// the thin edges.
shader_type spatial;
render_mode unshaded, cull_disabled, blend_mix, depth_draw_never, shadows_disabled, fog_disabled;

#include "res://corner/pixel.gdshaderinc"
#include "res://corner/cloud.gdshaderinc"

uniform float cover = 0.0;
uniform float cell_m = 300.0;
uniform float seed = 0.0;
uniform vec2 drift = vec2(0.0);        // metres the wind has carried the clouds
uniform vec2 to_sun = vec2(0.0, -1.0); // the sun's way across the ground, unit
uniform float fade = 0.0;              // 0 hidden (the eye is below the clouds), 1 fully seen
uniform vec3 lit_colour : source_color = vec3(1.0, 0.96, 0.9);
uniform vec3 shade_colour : source_color = vec3(0.62, 0.64, 0.75);

varying vec3 world;

void vertex() {
	world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

// Height of the cloud's top: the thick middle piled up, with billows on it.
float top(vec2 p, float d) {
	float b = cloud_noise(p / (cell_m * 0.16) + seed) * 0.65 + cloud_noise(p / (cell_m * 0.07) - seed) * 0.35;
	return sqrt(d) * (0.45 + 0.9 * b);
}

const float BAYER[16] = float[](0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0);

void fragment() {
	vec2 p = px_snap(world.xz, 0.0) - drift;
	float d = cloud_density(p, cell_m, cover, seed);
	if (d <= 0.0 || fade <= 0.0) discard;
	ivec2 fc = ivec2(FRAGCOORD.xy) & ivec2(3);
	float t = (BAYER[fc.y * 4 + fc.x] + 0.5) / 16.0;
	// Thin edges and the fade-in go in dithered steps, never smooth gradients.
	if (smoothstep(0.0, 0.3, d) * fade < t) discard;
	// The cloud's top as a height: piled up where it is thick, in billows a fraction of a cell
	// across. Its slope toward the sun lights it.
	float e = cell_m * 0.015;
	float h = top(p, d);
	float toward = top(p + to_sun * e, cloud_density(p + to_sun * e, cell_m, cover, seed));
	float slope = (h - toward) / 0.05;
	float lit = clamp(0.5 - slope + 0.3 * h, 0.0, 1.0);
	// Four flat tones, dithered between neighbours.
	lit = floor(lit * 3.0 + t) / 3.0;
	ALBEDO = mix(shade_colour, lit_colour, lit);
	ALPHA = 1.0;
}
