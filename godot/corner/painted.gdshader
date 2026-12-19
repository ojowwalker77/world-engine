// Local colour follows the bark ridges and individual sprays. Round the
// light across their normals and soften the terminator in the shade.
shader_type spatial;
render_mode cull_disabled, specular_disabled;
varying vec3 local_pos;
varying vec3 outward;
varying float foliage;
void vertex() {
	local_pos = VERTEX;
	outward = MODELVIEW_NORMAL_MATRIX * NORMAL;
	foliage = UV.x;
}
void fragment() {
	vec3 p = floor(local_pos * 28.0) / 28.0;
	float stroke = sin(p.x * 31.0 + p.z * 43.0 + 2.5*sin(p.y * 5.0));
	// Short, overlapping flecks catch the lit side of the leaf masses.
	float fleck = sin(p.z * 28.0 - p.x * 13.0 + p.y * 43.0) + stroke;
	float brush = smoothstep(0.55, 1.7, fleck);
	ALBEDO = COLOR.rgb * mix(0.94 + 0.12 * step(0.1, stroke), 0.92 + 0.31 * brush, foliage);
	NORMAL = normalize(outward);
	ROUGHNESS = 1.0;
}
void light() {
	float w = clamp((dot(NORMAL,LIGHT)+0.48)/1.48, 0.0, 1.0);
	float sun = mix(w, floor(w*6.0+0.5)/6.0, 0.45) * ATTENUATION;
	// Sky-facing leaves transmit sunlight from behind the crown.
	float up = (mat3(INV_VIEW_MATRIX) * NORMAL).y;
	float through = foliage * smoothstep(-0.1,0.85,up) * (0.21 + 0.79 * ATTENUATION);
	DIFFUSE_LIGHT += (vec3(1.08,1.06,1.0)*sun + vec3(0.08,0.055,0.04)
		+ vec3(0.43,0.39,0.17)*through) * LIGHT_COLOR / PI;
}
