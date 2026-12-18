// Falling water and the low cloud at each impact. No textures.
shader_type spatial;
render_mode cull_disabled, specular_disabled, unshaded, blend_mix, depth_draw_opaque;

uniform bool mist = false;
varying vec3 wp;
varying float along;

float hash(vec2 p) {
	return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

void vertex() {
	if (mist) {
		// Keep the small mist quads facing the camera when the view turns.
		wp = MODEL_MATRIX[3].xyz;
		MODELVIEW_MATRIX = mat4(vec4(1.0, 0.0, 0.0, 0.0), vec4(0.0, 1.0, 0.0, 0.0),
			vec4(0.0, 0.0, 1.0, 0.0), MODELVIEW_MATRIX[3]);
	} else {
		wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
		along = abs(NORMAL.x) > 0.5 ? wp.z : wp.x;
	}
}

void fragment() {
	float tick = floor(TIME * 24.0) / 24.0;
	if (mist) {
		vec2 p = (floor(UV * vec2(32.0, 20.0)) + 0.5) / vec2(16.0, 10.0) - 1.0;
		float phase = tick * 3.0 + hash(wp.xz) * 6.28;
		p.y += 0.12 * sin(phase + p.x * 5.0) + 0.06 * sin(p.x * 11.0 - phase);
		float veil = 1.0 - smoothstep(0.12, 0.96, length(p));
		ALBEDO = vec3(0.88, 0.98, 1.0);
		ALPHA = 0.46 * veil;
	} else {
		// UV stores the two water levels in metres. Space the dashed ribbons
		// by time in free fall, stretching them as they approach the pool.
		float lane = floor(along * 16.0);
		float h = hash(vec2(lane, UV.x));
		float drop = floor(max(UV.x - wp.y, 0.0) * 16.0) / 16.0;
		float flight = sqrt(0.02 + drop * (2.0 / 9.81));
		float streak = fract((flight - tick) * (2.7 + 1.4 * h) + h * 5.0);
		float foot = UV.y + 0.12 + 0.24 * h;
		float froth = max(step(wp.y, foot), step(drop, 0.09 * h));
		float white = max(froth, step(0.63 - 0.48 * h, streak));
		vec3 ribbon = mix(vec3(0.24, 0.61, 0.68), vec3(0.73, 0.91, 0.95), step(0.25, h));
		ALBEDO = mix(ribbon, vec3(0.99, 1.0, 0.97), white);
		ALPHA = mix(0.72, 0.98, white);
	}
}
