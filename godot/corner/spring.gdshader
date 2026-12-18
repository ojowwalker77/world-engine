// A spring: groundwater welling up into a small clear pool (mode 0) or the trickle that runs
// off it (mode 1). Unshaded like the brook. UV: pool = -1..1 across the disc; run = (across, along).
shader_type spatial;
render_mode cull_disabled, specular_disabled, unshaded, blend_mix, depth_draw_opaque;

uniform int mode = 0;
uniform vec3 shallow : source_color = vec3(0.40, 0.82, 0.70);
uniform vec3 deep : source_color = vec3(0.06, 0.34, 0.38);
uniform vec3 sand : source_color = vec3(0.86, 0.80, 0.62);
uniform vec3 foam : source_color = vec3(0.92, 0.98, 0.91);
uniform float light_k = 1.0;

float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }

void fragment() {
	vec3 col;
	float a = 1.0;
	if (mode == 0) {
		vec2 q = floor((UV * 2.0 - 1.0) * 10.0) / 10.0;
		float r = length(q);
		if (r > 1.0) discard;
		// Clear water: the pale sand the spring keeps washed shows through in the middle.
		col = mix(sand, shallow, smoothstep(0.15, 0.55, r));
		col = mix(col, deep, smoothstep(0.6, 1.0, r) * 0.7);
		// Sand boils: little spots that bulge and settle where the water comes up.
		for (int k = 0; k < 4; k++) {
			vec2 c = vec2(hash(vec2(float(k), 1.0)), hash(vec2(float(k), 7.0))) * 0.5 - 0.25;
			float t = fract(TIME * 0.35 + float(k) * 0.27);
			float boil = 1.0 - smoothstep(0.04, 0.10 + 0.06 * t, length(q - c));
			col = mix(col, sand * 1.08, boil * (1.0 - t));
		}
		// Rings spreading from the boil.
		float ring = fract(r * 2.2 - TIME * 0.45);
		col = mix(col, foam, step(0.9, ring) * (1.0 - r) * 0.7);
	} else {
		float across = abs(UV.x);
		if (across > 1.0) discard;
		col = mix(shallow, deep, 0.25 + 0.3 * across);
		float s = fract(UV.y * 1.6 - TIME * 1.2 + hash(vec2(floor(UV.x * 3.0), 0.0)));
		col = mix(col, foam, step(0.86, s) * (1.0 - across) * 0.8);
	}
	ALBEDO = col * light_k;
	ALPHA = a;
}
