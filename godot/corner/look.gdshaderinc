// Shared light for the corner: a soft wrap with a few hard steps, so shading reads as pixel art
// (clear lit, half and shade tones) while keeping the light's colour and soft shadows. Shadow
// edges are stepped too: lit, a one-pixel half tone where the soft edge falls, and shade.
void light() {
	float ndl = dot(NORMAL, LIGHT);
	float w = clamp((ndl + 0.3) / 1.3, 0.0, 1.0);
	w = floor(w * 4.0 + 0.5) / 4.0;
	float shade = floor(ATTENUATION * 2.0 + 0.5) / 2.0;
#ifdef PAINTED_TURF
	// Preserve the penumbra on the meadow. A three-tone shadow jumps
	// from black to half light as cloud cover changes.
	if (painted) shade = ATTENUATION;
#endif
	// Upright faces catch warm light reflected up from the ground.
	float upright = 1.0 - abs((mat3(INV_VIEW_MATRIX) * NORMAL).y);
	vec3 bounce = vec3(0.14, 0.10, 0.07) * upright * (1.0 - w * shade);
	DIFFUSE_LIGHT += (w * shade + bounce) * LIGHT_COLOR / PI;
}
