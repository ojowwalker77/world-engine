// Scrub and trees: flat colour per part, tinted per plant (instance colour), lit in the same
// three bands as the ground.
shader_type spatial;
render_mode cull_back, specular_disabled;

uniform vec3 albedo : source_color = vec3(0.3, 0.45, 0.25);
uniform vec3 bands = vec3(1.0, 0.8, 0.62);

void fragment() {
	ALBEDO = albedo * COLOR.rgb;
	ROUGHNESS = 1.0;
}

void light() {
	float ndl = clamp(dot(NORMAL, LIGHT), 0.0, 1.0) * ATTENUATION;
	float b = ndl > 0.45 ? bands.x : (ndl > 0.12 ? bands.y : bands.z);
	DIFFUSE_LIGHT += b * LIGHT_COLOR / PI;
}
