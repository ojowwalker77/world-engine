// Open water over the pebble bed. UV is the downhill current for this month.
// COLOR.r measures distance from the bank, COLOR.g churn, COLOR.b pond depth up to 1 m.
shader_type spatial;
render_mode cull_back, specular_disabled, unshaded, blend_mix, depth_draw_opaque;

uniform vec3 shallow : source_color = vec3(0.32, 0.78, 0.65);
uniform vec3 deep : source_color = vec3(0.035, 0.28, 0.33);
uniform vec3 foam : source_color = vec3(0.92, 0.98, 0.91);
uniform float light_k = 1.0;

varying vec2 world_xz;

void vertex() {
	world_xz = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xz;
}

// Uneven crests about a metre apart. Bending the phase breaks the bands
// into small overlapping arcs, without a texture or a random flash per pixel.
float crest(vec2 p) {
	float bend = sin(3.3 * p.x + 2.1 * p.y);
	return sin(6.7 * p.y + 1.7 * bend) * 0.6
		+ sin(7.3 * p.x - 3.5 * p.y - bend) * 0.4;
}

void fragment() {
	vec2 p = floor(world_xz * 16.0) / 16.0;
	float depth = floor(smoothstep(0.0, 0.92, max(COLOR.r, COLOR.b)) * 5.0 + 0.5) / 5.0;
	float churn = COLOR.g;
	float running = smoothstep(0.0, 0.32, length(UV));

	// Crossfade two short drifts. Reset each only while hidden so adjacent
	// currents can turn at different speeds without stretching over time.
	float a = fract(TIME * 0.5);
	float b = fract(a + 0.5);
	vec2 drift = 2.0 * UV;
	float wave = mix(crest(p - drift * a), crest(p - drift * b), abs(2.0 * a - 1.0));
	float lip = step(0.52, wave) * running;
	float glint = step(0.86, wave) * running;
	vec3 col = mix(shallow, deep, depth);
	col += vec3(0.08, 0.15, 0.12) * lip;
	col = mix(col, vec3(1.0, 0.94, 0.74), glint * 0.83);

	// A broken line at the shore, broad curling white patches under the falls.
	float bubbles = sin(p.x * 23.0 + wave * 4.0) * sin(p.y * 19.0 - wave * 3.0);
	float edge = step(COLOR.r, 0.055 + 0.09 * wave);
	float froth = step(0.58, churn + 0.32 * wave + 0.18 * bubbles);
	col = mix(col, vec3(0.54, 0.84, 0.79), step(0.25, churn + 0.22 * wave) * 0.6);
	col = mix(col, foam, max(edge * 0.69, froth));
	ALBEDO = col * light_k;
	ALPHA = mix(mix(0.40, 0.87, depth), 0.98, max(max(froth, glint), max(edge, lip * 0.55)));
}
