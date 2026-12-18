// The shadows the sim's clouds cast on the land: the same field as cloud.gdshader, drawn only
// into the sun's shadow map (the mesh casts shadows only). Where the cloud is thick enough to
// block the sun it is solid; the thin edge lets light through. Under a cloud the ground has
// only the sky's light, like any shade.
shader_type spatial;
render_mode unshaded, cull_disabled;

#include "res://corner/cloud.gdshaderinc"

uniform float cover = 0.0;
uniform float cell_m = 600.0;
uniform float seed = 0.0;
uniform vec2 drift = vec2(0.0);
// The sheet is drawn low, just over the land, where the sun's shadow map reaches at every zoom;
// a directional shadow is the same wherever along the sun's ray its caster stands, so each point
// reads the cloud field where that ray meets the cloud base: `lift` metres toward the sun.
uniform vec2 lift = vec2(0.0);

varying vec3 world;

void vertex() {
	world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	if (cloud_density(world.xz + lift - drift, cell_m, cover, seed) < 0.25) discard;
	ALBEDO = vec3(1.0);
}
