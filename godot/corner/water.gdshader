// The brook: clear teal over a pebble bed, darker where deeper from the bank, a foam rim, slow
// rippling light and sun sparkles that blink in whole pixels.
shader_type spatial;
render_mode cull_back, specular_disabled, unshaded, blend_mix, depth_draw_opaque;

uniform vec3 shallow : source_color = vec3(0.30, 0.80, 0.66);
uniform vec3 deep : source_color = vec3(0.03, 0.42, 0.42);
uniform vec3 foam : source_color = vec3(0.90, 0.97, 0.92);
uniform float light_k = 1.0;

varying vec3 wp;

float hash(vec2 p) {
	return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

void vertex() {
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	// COLOR.r: distance from the bank, 0..1. COLOR.g: churn (near a fall), 0..1.
	float d = COLOR.r;
	float churn = COLOR.g;
	vec2 t = floor(wp.xz / 0.06);
	float n = hash(t);
	vec3 col = mix(shallow, deep, smoothstep(0.0, 0.9, d));
	// Ripple bands of lighter water drifting downstream-ish.
	float rip = sin(wp.x * 5.0 + wp.z * 3.0 + TIME * 1.5 + n * 1.2) * sin(wp.z * 4.0 - wp.x * 2.0 - TIME * 1.1);
	col += step(0.55, rip) * vec3(0.06, 0.09, 0.07);
	// Sparkles.
	float s = hash(t + floor(TIME * 5.0 + n * 7.0) * 13.0);
	col = mix(col, vec3(1.0, 0.98, 0.88), step(0.985 - churn * 0.12, s));
	// Foam at the bank and in the churn below a fall.
	float rim = step(d + (n - 0.5) * 0.12, 0.1);
	col = mix(col, foam, max(rim * 0.8, step(1.0 - churn * 0.9, n) * churn));
	ALBEDO = col * light_k;
	ALPHA = mix(0.72, 0.93, smoothstep(0.0, 0.8, d));
}
