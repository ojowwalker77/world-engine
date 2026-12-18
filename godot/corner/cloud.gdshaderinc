// The sim's clouds as a field over the land: how much of the sky is covered (cover, 0..1) and
// how big the cloud cells are, which follows the cloud base (a convection cell is about as wide
// as the air it rises through is deep). Shared by the clouds you see and the shadows they cast,
// so a shadow always matches its cloud. Nothing is placed by hand: the cells are noise, the
// share they cover is the sim's.

float cloud_hash(vec2 p) {
	return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

float cloud_noise(vec2 p) {
	vec2 i = floor(p);
	vec2 f = fract(p);
	vec2 u = f * f * (3.0 - 2.0 * f);
	float a = cloud_hash(i);
	float b = cloud_hash(i + vec2(1.0, 0.0));
	float c = cloud_hash(i + vec2(0.0, 1.0));
	float d = cloud_hash(i + vec2(1.0, 1.0));
	return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// 0 clear air, rising to 1 in a cloud's thick middle. `p` is ground metres (x, z), already
// carried by the wind; `cell_m` the cells' size; `seed` picks the day's pattern.
float cloud_density(vec2 p, float cell_m, float cover, float seed) {
	vec2 q = p / cell_m + vec2(seed * 17.31, seed * 5.77);
	float f = 0.0;
	float amp = 0.5;
	for (int k = 0; k < 4; k++) {
		f += amp * cloud_noise(q);
		q = mat2(vec2(1.6, 1.2), vec2(-1.2, 1.6)) * q + 3.1;
		amp *= 0.5;
	}
	f /= 0.9375;
	// The noise spread out to an even share (it is near normal, mean 0.5, spread 0.134; measured),
	// so the share covered is `cover`.
	float z = (f - 0.5) / 0.134;
	float even = 0.5 + 0.5 * tanh(0.7978 * (z + 0.0447 * z * z * z));
	return clamp((even - (1.0 - cover)) / 0.14, 0.0, 1.0);
}
