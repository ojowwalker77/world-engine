// Detail that holds still at every zoom. The camera says how many metres one low-res pixel
// covers (px_m). A pattern finer than a pixel would flicker between its tones as the view moves,
// so patterns are snapped to texels at least a pixel wide and fade to their average once they
// shrink below about two pixels. Grass and canopy get their structure from clumps, which stay
// several pixels wide even zoomed all the way out.
global uniform float px_m;

float px_hash(vec2 p) {
	return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

// 1 when a detail `s` metres across covers two pixels or more, 0 when it is half a pixel or less.
float resolves(float s) {
	return smoothstep(0.5, 2.0, s / px_m);
}

// The middle of the texel `s` metres wide (never under a pixel) that holds p.
vec2 px_snap(vec2 p, float s) {
	float t = max(s, px_m);
	return (floor(p / t) + 0.5) * t;
}

// Grass grows in clumps about `size` m across. Returns a tone multiplier for the clump holding
// p: each clump its own shade, the ground between clumps a step darker. The lookup is snapped so
// clump edges fall on whole pixels.
float grass_clump(vec2 p, float size) {
	vec2 q = px_snap(p, 0.05) / size;
	vec2 cell = floor(q);
	float f1 = 9.0;
	float f2 = 9.0;
	vec2 id = vec2(0.0);
	for (int j = -1; j <= 1; j++) {
		for (int i = -1; i <= 1; i++) {
			vec2 c = cell + vec2(float(i), float(j));
			vec2 o = c + 0.2 + 0.6 * vec2(px_hash(c), px_hash(c + 31.7));
			float d = length(q - o);
			if (d < f1) { f2 = f1; f1 = d; id = c; }
			else if (d < f2) { f2 = d; }
		}
	}
	float h = px_hash(id + 5.3);
	float tone = h < 0.3 ? 0.9 : (h < 0.8 ? 1.0 : 1.08);
	// Lit toward the clump's middle, darker in the gaps between clumps.
	float gap = 1.0 - step(0.12, f2 - f1);
	tone *= 1.0 - 0.1 * gap;
	tone *= f1 < 0.22 ? 1.04 : 1.0;
	return tone;
}
