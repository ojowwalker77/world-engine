// Shows the low-resolution render with hard pixels, then: a light tilt-shift blur toward the
// top and bottom (a miniature seen up close), a soft glow off bright parts, the grade for the
// moment's light (a colour lookup table the light rig builds: exposure, colour cast, saturation)
// and a vignette.
shader_type canvas_item;

uniform vec2 low_res = vec2(640.0, 360.0);
uniform float blur_px = 2.5;      // most blur, in low-res pixels, at the very edge
uniform float focus_center = 0.52;
uniform float focus_band = 0.2;   // half-height of the sharp band, 0..0.5
uniform float glow = 0.18;
uniform float saturation = 0.94;
uniform float contrast = 1.04;
uniform bool grade = true;
uniform float night_adaptation = 0.0;
// Dust hanging in the valley's air (the sim's haze, 0..1) and the colour of the ground it came
// off. Thicker toward the far edge, where there is more air between the eye and the ground.
uniform float dust_haze = 0.0;
uniform vec3 dust_colour = vec3(0.80, 0.68, 0.50);
// The grade: 16 slices of 16x16 side by side (see SkyLight.lut). Glow colour follows the light.
uniform sampler2D lut : filter_linear, repeat_disable;
uniform bool has_lut = false;
uniform vec3 glow_colour = vec3(1.0, 0.85, 0.55);
uniform vec3 air_colour = vec3(0.88, 0.80, 0.85);  // the far air, the sky low over the horizon
// The air between the eye and the ground (aerial perspective): how much of the ground's light it
// replaces with light it scatters itself, which grows as the eye stands higher (zoomed out), and
// the colour of that light. The far edge looks through a little more air.
uniform float air_veil = 0.0;
uniform vec3 veil_colour = vec3(0.70, 0.78, 0.92);

const vec2 DISK[12] = vec2[](
	vec2(-0.326, -0.406), vec2(-0.840, -0.074), vec2(-0.696, 0.457), vec2(-0.203, 0.621),
	vec2(0.962, -0.195), vec2(0.473, -0.480), vec2(0.519, 0.767), vec2(0.185, -0.893),
	vec2(0.507, 0.064), vec2(0.896, 0.412), vec2(-0.322, -0.933), vec2(-0.792, -0.598));

vec3 tap(sampler2D t, vec2 uv) {
	return texture(t, uv).rgb;
}

vec3 graded(vec3 c) {
	float b = c.b * 15.0;
	float b0 = floor(b);
	float b1 = min(b0 + 1.0, 15.0);
	float x = c.r * 15.0 + 0.5;
	float y = (c.g * 15.0 + 0.5) / 16.0;
	vec3 s0 = texture(lut, vec2((b0 * 16.0 + x) / 256.0, y)).rgb;
	vec3 s1 = texture(lut, vec2((b1 * 16.0 + x) / 256.0, y)).rgb;
	return mix(s0, s1, b - b0);
}

void fragment() {
	vec2 uv = UV;
	float off = max(abs(uv.y - focus_center) - focus_band, 0.0) / (0.5 - focus_band);
	float r = blur_px * min(off * off * 1.6, 1.0);
	vec3 col = tap(TEXTURE, uv);
	if (r > 0.3) {
		vec2 px = r / low_res;
		vec3 acc = col;
		for (int i = 0; i < 12; i++) acc += tap(TEXTURE, uv + DISK[i] * px);
		col = acc / 13.0;
	}
	if (dust_haze > 0.0) {
		float far = floor(4.0 * (1.0 - uv.y) + 0.5) / 4.0;
		col = mix(col, dust_colour, dust_haze * (0.18 + 0.32 * far));
	}
	if (air_veil > 0.0) {
		float far = floor(3.0 * (1.0 - uv.y) + 0.5) / 3.0;
		col = mix(col, veil_colour, min(air_veil * (0.85 + 0.3 * far), 1.0));
	}
	if (grade) {
		// Glow: bright neighbours bleed a little warm light.
		vec3 g = vec3(0.0);
		for (int i = 0; i < 12; i += 2) {
			vec3 s = tap(TEXTURE, uv + DISK[i] * 3.0 / low_res);
			g += max(s - 0.62, 0.0);
		}
		col += g / 6.0 * glow * glow_colour;
		if (has_lut) {
			vec3 scene = clamp(col, 0.0, 1.0);
			col = graded(scene);
			// Keep edges readable by skylight when the moon is below the
			// horizon. Lift the dim midtones before they vanish into black.
			if (night_adaptation > 0.0) {
				float value = dot(scene, vec3(0.24, 0.62, 0.14));
				vec3 cool = vec3(0.36, 0.51, 0.74) * value + scene * 0.27;
				col += night_adaptation * cool * (1.0 - col);
			}
		} else {
			float lum = dot(col, vec3(0.299, 0.587, 0.114));
			col = mix(vec3(lum), col, saturation);
			col = (col - 0.5) * contrast + 0.5;
			col -= max(col - 0.78, 0.0) * 0.36;
			col += vec3(0.035, 0.016, -0.019) * smoothstep(0.4, 0.9, lum);
			col += vec3(0.048, 0.024, 0.092) * (1.0 - smoothstep(0.12, 0.44, lum));
		}
		// A few narrow bands of pale air over the far edge.
		float haze = floor(5.0 * (1.0 - smoothstep(0.0, 0.33, uv.y)));
		col = mix(col, air_colour, blur_px > 0.0 ? haze * 0.028 : 0.0);
		vec2 v = uv - 0.5;
		col *= 1.0 - dot(v, v) * 0.55;
	}
	COLOR = vec4(clamp(col, 0.0, 1.0), 1.0);
}
