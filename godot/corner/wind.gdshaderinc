// The sim's wind near the ground bends what grows: grass, reeds, their plumes, flowers.
// The wind per cell comes from the sim (slower in the lee of higher ground, faster on crests);
// this only draws it. Each instance says, in its custom data, how high its origin stands above
// the ground (x), how tall the stem it rides on is (y), how stiff it is (z), and w > 0 to sway.
// A stem bends like a cantilever: the offset grows with the square of the height up it.

uniform sampler2D wind_tex : hint_default_black, filter_linear, repeat_disable;  // R: wind, m/s
uniform vec2 wind_origin = vec2(-28.0);
uniform float wind_span = 56.0;
uniform vec2 wind_to = vec2(1.0, 0.0);                       // the way it blows, world xz

vec3 wind_bend(vec3 v, mat4 model, vec4 custom) {
	if (custom.w <= 0.0) {
		return v;
	}
	vec3 root = (model * vec4(0.0, 0.0, 0.0, 1.0)).xyz;
	float ms = texture(wind_tex, (root.xz - wind_origin) / wind_span).r;
	// Height of this vertex above the ground, and how far up its stem that is.
	float tall = length(model[1].xyz);
	float up = max(custom.x + v.y * tall, 0.0);
	float stem = max(custom.y, 0.05);
	float f = min(up / stem, 1.4);
	// Gusts roll downwind as waves; stepped in time like the rest of the pixel art.
	float t = floor(TIME * 12.0) / 12.0;
	float phase = dot(root.xz, wind_to) * 0.45 - t * (0.6 + ms * 0.15);
	float gust = 0.5 + 0.5 * sin(phase * 6.2831853);
	float lean = clamp(ms / 14.0, 0.0, 0.8) * (0.55 + 0.45 * gust) / max(custom.z, 0.2);
	vec3 d = vec3(wind_to.x, 0.0, wind_to.y) * lean * stem * f * f;
	// Bending also lowers the tip a little.
	d.y = -0.35 * lean * lean * stem * f * f;
	// Back into the instance's own axes: its basis is a turn times a scale, so each axis takes
	// its share of the offset over its length squared (no matrix inverse per vertex).
	vec3 ax = model[0].xyz;
	vec3 ay = model[1].xyz;
	vec3 az = model[2].xyz;
	return v + vec3(dot(ax, d) / dot(ax, ax), dot(ay, d) / dot(ay, ay), dot(az, d) / dot(az, az));
}
