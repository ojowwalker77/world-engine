// Flame: its own light, no shading; a slow flicker per block so stills catch varied tongues.
shader_type spatial;
render_mode unshaded, cull_back;

void fragment() {
	ALBEDO = COLOR.rgb * 1.15;
}
