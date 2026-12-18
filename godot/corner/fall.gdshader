// A small waterfall: streaks of white water sliding down a ledge, in whole pixels.
shader_type spatial;
render_mode cull_disabled, specular_disabled, unshaded, blend_mix, depth_draw_opaque;

uniform float light_k = 1.0;
varying vec3 wp;
varying vec3 wn;

float hash(vec2 p) {
	return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

void vertex() {
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	wn = NORMAL;
}

void fragment() {
	float along = abs(wn.x) > 0.5 ? wp.z : wp.x;
	float lane = floor(along / 0.07);
	float h = hash(vec2(lane, 3.0));
	float v = fract(wp.y * 1.6 + TIME * (1.6 + h * 1.4) + h * 5.0);
	vec3 col = mix(vec3(0.55, 0.85, 0.86), vec3(0.97, 1.0, 0.98), step(0.35, v));
	col = mix(col, vec3(0.80, 0.94, 0.95), step(0.88, h) * 0.6);
	ALBEDO = col * light_k;
	ALPHA = h < 0.08 ? 0.55 : 0.94;
}
