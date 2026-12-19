// Grass tufts, flowers and pebbles: lit as if they were the ground they stand on (so shadows
// fall across them cleanly instead of breaking into per-box noise), darker at the root and
// lighter at the tip, like painted blades.
shader_type spatial;
uniform bool painted = false;
render_mode cull_back, specular_disabled;
#define PAINTED_TURF
#include "res://corner/look.gdshaderinc"
#include "res://corner/wind.gdshaderinc"
#include "res://corner/pixel.gdshaderinc"

varying float tip;
varying float clump;

void vertex() {
	if (painted && UV.x < -0.5) {
		VERTEX.y *= INSTANCE_CUSTOM.x / max(0.001, length(MODEL_MATRIX[1].xyz));
		COLOR.rgb = vec3(0.28, 0.40, 0.105);
	}
	tip = VERTEX.y + 0.5;
	// The clump this blade grows in, the same clumps the ground under it is drawn with.
	vec3 root = (MODEL_MATRIX * vec4(0.0, 0.0, 0.0, 1.0)).xyz;
	clump = painted ? mix(0.98, grass_clump(root.xz, 1.1), 0.25) : grass_clump(root.xz, 0.45);
	VERTEX = wind_bend(VERTEX, MODEL_MATRIX, INSTANCE_CUSTOM);
}

void fragment() {
	NORMAL = normalize((VIEW_MATRIX * vec4(0.0, 1.0, 0.0, 0.0)).xyz);
	// A lit tip over a darker root, only once a blade is tall enough on screen to show both
	// without flickering.
	float tips = resolves(0.6);
	ALBEDO = COLOR.rgb * clump * mix(1.0 - 0.16 * tips, 1.0 + 0.06 * tips, step(0.6, tip));
	ROUGHNESS = 1.0;
}
