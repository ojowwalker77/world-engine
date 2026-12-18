// Voxel things (trees, bushes, boulders) and instanced tufts, flowers and pebbles: colour from
// the vertex or instance, the corner's light.
shader_type spatial;
render_mode cull_back, specular_disabled;
#include "res://corner/look.gdshaderinc"
#include "res://corner/wind.gdshaderinc"

void vertex() {
	VERTEX = wind_bend(VERTEX, MODEL_MATRIX, INSTANCE_CUSTOM);
}

void fragment() {
	ALBEDO = COLOR.rgb;
	ROUGHNESS = 1.0;
}
