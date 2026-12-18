// The valley's ground: one flat-topped column per cell, coloured by its soil and rock, with the
// day's cover, water, fire and greenness read from a small per-cell texture (see we-scene).
shader_type spatial;
render_mode cull_back, specular_disabled;

// One texel per cell: R cover, G water class, B fire, A greenness.
uniform sampler2D cell_data : filter_nearest, repeat_disable;
uniform float time_of_world = 0.0;
uniform float cells = 128.0;
uniform int debug_view = 0;
uniform vec3 dry_grass : source_color = vec3(0.74, 0.66, 0.46);
uniform vec3 lush_grass : source_color = vec3(0.42, 0.55, 0.31);
uniform vec3 shallow_water : source_color = vec3(0.40, 0.68, 0.80);
uniform vec3 deep_water : source_color = vec3(0.15, 0.36, 0.58);
uniform vec3 flood_water : source_color = vec3(0.50, 0.47, 0.36);
uniform vec3 ash : source_color = vec3(0.17, 0.14, 0.12);
// Light bands: lit, half, shade.
uniform vec3 bands = vec3(1.0, 0.8, 0.62);

varying flat int v_mask;
varying flat float v_side;
varying vec2 v_local;

float hash(vec2 p) {
	return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

void vertex() {
	// Vertex colours arrive as sRGB; light in linear.
	COLOR.rgb = pow(COLOR.rgb, vec3(2.2));
	v_side = COLOR.a > 0.995 ? 1.0 : (COLOR.a > 0.975 ? 0.5 : 0.0);
	v_mask = int(round(COLOR.a * 32.0));
	v_local = UV2;
}

void fragment() {
	vec4 d = texture(cell_data, UV);
	float cover = d.r;
	int water = int(round(d.g * 255.0));
	int burn = int(round(d.b * 255.0));
	float green = d.a;
	vec3 col = COLOR.rgb;
	vec3 emit = vec3(0.0);
	vec2 cell = floor(UV * cells);

	if (v_side > 0.75) {
		// Rock face: bedding lines every couple of steps.
		float band = mod(floor(v_local.y * 4.0), 2.0);
		col *= 0.92 + 0.1 * band;
		float chip = hash(cell + floor(v_local * vec2(3.0, 6.0)));
		col *= chip > 0.85 ? 0.85 : 1.0;
		if (burn > 0 && burn < 255) {
			col = mix(col, ash, 0.25 * (1.0 - float(burn) / 240.0));
		}
	} else {
		// A little speckle so flat ground is not one flat colour.
		vec2 px = floor(v_local * 2.0);
		float n = hash(cell * 2.0 + px);
		bool rock = (v_mask & 16) != 0;
		vec3 veg = mix(dry_grass, lush_grass, green);
		veg *= 0.95 + 0.08 * n;
		col = mix(col * (0.97 + 0.06 * n), veg, clamp(cover * 1.8, 0.0, 0.95));

		if (rock) {
			// Weathered stone: pale tops, dark cracks.
			col = COLOR.rgb * (1.08 + 0.1 * n);
			float crack = hash(cell * 3.0 + floor(v_local * 3.0));
			col *= crack > 0.82 ? 0.72 : 1.0;
		}
		if (water >= 128) {
			float depth = float(water - 128) / 127.0;
			col = mix(shallow_water, deep_water, clamp(depth * 1.6, 0.0, 1.0));
			// Glints that drift with time.
			float g = hash(cell * 4.0 + px + floor(time_of_world * 3.0));
			col += step(0.94, g) * 0.18;
		} else if (water >= 112) {
			col = mix(flood_water, shallow_water, 0.35 + 0.1 * n);
		} else if (water >= 80) {
			col = vec3(0.93, 0.91, 0.86) * (0.95 + 0.05 * n);
		} else if (water >= 48) {
			col = mix(col, vec3(0.30, 0.42, 0.30), 0.55);
			col = mix(col, vec3(0.36, 0.56, 0.62), step(0.7, n) * 0.6);
		} else if (water >= 16) {
			col = mix(vec3(0.64, 0.60, 0.53), vec3(0.75, 0.71, 0.64), n);
		}

		if (burn == 255) {
			float f = hash(cell + floor(time_of_world * 10.0));
			col = mix(ash, vec3(1.0, 0.45, 0.1), 0.5 + 0.5 * f);
			emit = vec3(1.0, 0.38, 0.06) * (1.2 + 1.4 * f);
		} else if (burn > 0) {
			float t = 1.0 - float(burn) / 240.0;
			col = mix(col, ash, t * t * 0.9);
		}

		if (v_side > 0.25) {
			col *= 0.9;
		} else {
		// Pixel outline where the ground drops away on a side (mask bits N, E, S, W).
		vec2 w = fwidth(v_local) * 1.2;
		float edge = 0.0;
		if ((v_mask & 1) != 0 && v_local.y < w.y) edge = 1.0;
		if ((v_mask & 2) != 0 && v_local.x > 1.0 - w.x) edge = 1.0;
		if ((v_mask & 4) != 0 && v_local.y > 1.0 - w.y) edge = 1.0;
		if ((v_mask & 8) != 0 && v_local.x < w.x) edge = 1.0;
		col = mix(col, col * vec3(1.12, 1.08, 0.98), edge);
		}
	}
	if (debug_view == 1) col = vec3(cover);
	if (debug_view == 2) col = vec3(green);
	ALBEDO = col;
	EMISSION = emit;
	ROUGHNESS = 1.0;
}

void light() {
	float ndl = clamp(dot(NORMAL, LIGHT), 0.0, 1.0) * ATTENUATION;
	float b = ndl > 0.45 ? bands.x : (ndl > 0.12 ? bands.y : bands.z);
	DIFFUSE_LIGHT += b * LIGHT_COLOR / PI;
}
