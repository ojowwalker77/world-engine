// Grass tufts, flowers and pebbles: lit as if they were the ground they stand on (so shadows
// fall across them cleanly instead of breaking into per-box noise), darker at the root and
// lighter at the tip, like painted blades.
shader_type spatial;
render_mode cull_back, specular_disabled;
#include "res://corner/look.gdshaderinc"
#include "res://corner/wind.gdshaderinc"

varying float tip;

void vertex() {
	tip = VERTEX.y + 0.5;
	VERTEX = wind_bend(VERTEX, MODEL_MATRIX, INSTANCE_CUSTOM);
}

void fragment() {
	NORMAL = normalize((VIEW_MATRIX * vec4(0.0, 1.0, 0.0, 0.0)).xyz);
	ALBEDO = COLOR.rgb * mix(0.84, 1.06, step(0.6, tip));
	ROUGHNESS = 1.0;
}
