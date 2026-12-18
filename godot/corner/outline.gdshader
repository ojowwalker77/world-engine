// A one-pixel outline where something stands in front of ground farther behind it: tree crowns,
// trunks, boulders, ledges and the block's edges. The line darkens what is behind it by 60%
// toward a warm near-black, so it reads like a painted edge rather than a hard black stroke. Drawn on a full-screen
// quad after everything else, from the depth of the low-res render.
shader_type spatial;
render_mode unshaded, cull_disabled, depth_test_disabled, depth_draw_never, blend_mix;

global uniform float px_m;
uniform sampler2D depth_tex : hint_depth_texture, filter_nearest;
uniform float strength = 0.6;

void vertex() {
	POSITION = vec4(VERTEX.xy * 2.0, 1.0, 1.0);
}

float view_z(vec2 uv, mat4 inv_proj) {
	float d = texture(depth_tex, uv).r;
	vec4 v = inv_proj * vec4(uv * 2.0 - 1.0, d * 2.0 - 1.0, 1.0);
	return v.z / v.w;
}

void fragment() {
	vec2 px = 1.0 / VIEWPORT_SIZE;
	float z = view_z(SCREEN_UV, INV_PROJECTION_MATRIX);
	// Ground drops away by about px_m per pixel at this pitch, and grass or reeds stand at most a
	// metre or so in front of it; a step well past both is an edge.
	float gap = max(2.0, 6.0 * px_m);
	// The thing in front must be at least two pixels thick, so single-pixel stems (reeds, grass)
	// don't each get a line beside them.
	float nearer = 0.0;
	for (int i = 0; i < 4; i++) {
		vec2 d = i == 0 ? vec2(px.x, 0.0) : (i == 1 ? vec2(-px.x, 0.0) : (i == 2 ? vec2(0.0, px.y) : vec2(0.0, -px.y)));
		float a = view_z(SCREEN_UV + d, INV_PROJECTION_MATRIX) - z;
		float b = view_z(SCREEN_UV + 2.0 * d, INV_PROJECTION_MATRIX) - z;
		nearer = max(nearer, min(a, b));
	}
	float edge = step(gap, nearer);
	ALBEDO = vec3(0.10, 0.06, 0.08);
	ALPHA = strength * edge;
}
