// Shared light for the corner: a soft wrap with a few hard steps, so shading reads as pixel art
// (clear lit, half and shade tones) while keeping the sun's warm colour and soft shadows.
void light() {
	float ndl = dot(NORMAL, LIGHT);
	float w = clamp((ndl + 0.3) / 1.3, 0.0, 1.0);
	w = floor(w * 4.0 + 0.5) / 4.0;
	float s = ATTENUATION;
	DIFFUSE_LIGHT += w * mix(0.1, 1.0, s) * LIGHT_COLOR / PI;
}
