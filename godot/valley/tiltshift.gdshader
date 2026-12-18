// Shows the low-resolution render with hard pixels, a tilt-shift blur at the top and bottom
// (a miniature seen up close), a warm grade and a faint vignette.
shader_type canvas_item;

uniform float blur_px = 2.5;      // most blur, in low-res pixels, at the very edge
uniform float focus_band = 0.28;  // half-height of the sharp band, 0..0.5
uniform float warmth = 0.03;
uniform float flash = 0.0;        // lightning
uniform vec2 low_res = vec2(640.0, 360.0);

void fragment() {
	vec2 uv = UV;
	float off = max(abs(uv.y - 0.5) - focus_band, 0.0) / (0.5 - focus_band);
	float r = blur_px * off * off;
	vec4 c;
	if (r < 0.2) {
		c = texture(TEXTURE, uv);
	} else {
		vec2 px = r / low_res;
		c = texture(TEXTURE, uv) * 0.2;
		c += texture(TEXTURE, uv + vec2(px.x, 0.0)) * 0.1;
		c += texture(TEXTURE, uv - vec2(px.x, 0.0)) * 0.1;
		c += texture(TEXTURE, uv + vec2(0.0, px.y)) * 0.1;
		c += texture(TEXTURE, uv - vec2(0.0, px.y)) * 0.1;
		c += texture(TEXTURE, uv + px) * 0.1;
		c += texture(TEXTURE, uv - px) * 0.1;
		c += texture(TEXTURE, uv + vec2(px.x, -px.y)) * 0.1;
		c += texture(TEXTURE, uv + vec2(-px.x, px.y)) * 0.1;
	}
	vec3 col = c.rgb;
	// Warm highlights, slightly cool shadows.
	float lum = dot(col, vec3(0.299, 0.587, 0.114));
	col += vec3(warmth, warmth * 0.5, -warmth * 0.4) * lum;
	col += vec3(-0.01, 0.0, 0.03) * (1.0 - lum);
	col = mix(vec3(lum), col, 0.96);
	vec2 v = uv - 0.5;
	col *= 1.0 - dot(v, v) * 0.35;
	col = mix(col, vec3(0.92, 0.95, 1.0), flash);
	COLOR = vec4(col, 1.0);
}
