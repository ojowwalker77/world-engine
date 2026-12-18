// Shows the low-resolution render with hard pixels, then: a strong tilt-shift blur toward the
// top and bottom (a miniature seen up close), a soft glow off bright parts, a warm golden grade
// and a vignette.
shader_type canvas_item;

uniform vec2 low_res = vec2(640.0, 360.0);
uniform float blur_px = 4.0;      // most blur, in low-res pixels, at the very edge
uniform float focus_center = 0.52;
uniform float focus_band = 0.2;   // half-height of the sharp band, 0..0.5
uniform float glow = 0.35;
uniform float saturation = 1.02;
uniform float contrast = 1.08;
uniform bool grade = true;

const vec2 DISK[12] = vec2[](
	vec2(-0.326, -0.406), vec2(-0.840, -0.074), vec2(-0.696, 0.457), vec2(-0.203, 0.621),
	vec2(0.962, -0.195), vec2(0.473, -0.480), vec2(0.519, 0.767), vec2(0.185, -0.893),
	vec2(0.507, 0.064), vec2(0.896, 0.412), vec2(-0.322, -0.933), vec2(-0.792, -0.598));

vec3 tap(sampler2D t, vec2 uv) {
	return texture(t, uv).rgb;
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
	if (grade) {
		// Glow: bright neighbours bleed a little warm light.
		vec3 g = vec3(0.0);
		for (int i = 0; i < 12; i += 2) {
			vec3 s = tap(TEXTURE, uv + DISK[i] * 3.0 / low_res);
			g += max(s - 0.62, 0.0);
		}
		col += g / 6.0 * glow * vec3(1.0, 0.85, 0.55);
		float lum = dot(col, vec3(0.299, 0.587, 0.114));
		col = mix(vec3(lum), col, saturation);
		col = (col - 0.5) * contrast + 0.5;
		// Golden highlights, warm brown-violet shadows.
		col += vec3(0.05, 0.03, -0.03) * smoothstep(0.4, 1.0, lum);
		col += vec3(0.03, 0.0, 0.03) * smoothstep(0.35, 0.0, lum);
		vec2 v = uv - 0.5;
		col *= 1.0 - dot(v, v) * 0.55;
	}
	COLOR = vec4(clamp(col, 0.0, 1.0), 1.0);
}
