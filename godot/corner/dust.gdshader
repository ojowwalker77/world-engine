// Dust and fine smoke: flat colour, see-through, no shadows of its own.
shader_type spatial;
render_mode unshaded, cull_back, blend_mix, depth_draw_never;

uniform float opacity = 0.6;

void fragment() {
	ALBEDO = COLOR.rgb;
	ALPHA = opacity;
}
