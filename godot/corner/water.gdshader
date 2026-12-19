// Open water over the pebble bed. UV is the downhill current for this month.
// COLOR.r measures distance from the bank, COLOR.g churn, COLOR.b pond depth up to 1 m.
// brine_tex holds the sim's salt per cell: R = sqrt(g/L / 300), G = 1 where the salt is soda.
shader_type spatial;
uniform bool painted = false;
uniform bool outer_bank = false;
render_mode cull_back, specular_disabled, ambient_light_disabled, blend_mix, depth_draw_opaque;
#include "res://corner/pixel.gdshaderinc"

uniform vec3 shallow : source_color = vec3(0.32, 0.78, 0.65);
uniform vec3 deep : source_color = vec3(0.035, 0.28, 0.33);
uniform vec3 foam : source_color = vec3(0.92, 0.98, 0.91);
uniform float light_k = 1.0;
uniform vec3 sky_tint = vec3(0.93, 0.8, 0.55);
uniform vec3 glint_tint = vec3(1.0);
uniform float glint_energy = 1.0;
uniform sampler2D brine_tex : filter_linear, repeat_disable;
uniform vec2 origin = vec2(0.0);
uniform float span = 0.0;
// Salt water's own colours. Soda water from a few g/L up turns jade with the algae that thrive
// in it (Turkana's "jade sea"); brine past about 100 g/L reddens with salt-loving microbes
// (Natron, Magadi, salt pans), and its shore crusts white instead of foaming.
uniform vec3 jade_shallow : source_color = vec3(0.45, 0.66, 0.46);
uniform vec3 jade_deep : source_color = vec3(0.16, 0.38, 0.30);
uniform vec3 brine_shallow : source_color = vec3(0.86, 0.52, 0.46);
uniform vec3 brine_deep : source_color = vec3(0.62, 0.22, 0.20);
uniform vec3 crust : source_color = vec3(0.97, 0.95, 0.90);

uniform vec4 crowns[32];
uniform int crown_count = 0;
varying float canopy;
varying vec2 world_xz;

void vertex() {
	vec3 surface = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	world_xz = surface.xz;
	canopy = 0.0;
	// Distance of the reflected view ray to the nearest crown. Do this
	// on the water grid, then break the soft silhouette with ripples.
	vec3 ray = reflect(-INV_VIEW_MATRIX[2].xyz, vec3(0.0,1.0,0.0));
	for (int i = 0; i < crown_count; i++) {
		vec3 offset = crowns[i].xyz - surface;
		float t = max(0.0, dot(offset, ray));
		vec3 miss = offset - t * ray;
		float radius = max(crowns[i].w, 0.01);
		canopy = max(canopy, 1.0 - dot(miss,miss)/(radius*radius));
	}
}

// Uneven crests about a metre apart. Bending the phase breaks the bands
// into small overlapping arcs, without a texture or a random flash per pixel.
float crest(vec2 p) {
	float bend = sin(3.3 * p.x + 2.1 * p.y);
	return sin(6.7 * p.y + 1.7 * bend) * 0.6
		+ sin(7.3 * p.x - 3.5 * p.y - bend) * 0.4;
}

void fragment() {
	// Ripples on a 6 cm grid, never finer than a pixel, so they don't shimmer from far off.
	vec2 p = px_snap(world_xz, 1.0 / 16.0);
	float depth = floor(smoothstep(0.0, 0.92, max(COLOR.r, COLOR.b)) * 5.0 + 0.5) / 5.0;
	float churn = COLOR.g;
	vec2 flow = outer_bank ? vec2(0.0) : UV;
	float running = smoothstep(0.0, 0.32, length(flow));

	// Crossfade two short drifts. Reset each only while hidden so adjacent
	// currents can turn at different speeds without stretching over time.
	float a = fract(TIME * 0.5);
	float b = fract(a + 0.5);
	vec2 drift = 2.0 * flow;
	float wave = mix(crest(p - drift * a), crest(p - drift * b), abs(2.0 * a - 1.0));
	float lip = step(0.52, wave) * running;
	float glint = step(0.86, wave) * running;
	float salt_g_l = 0.0;
	float soda = 0.0;
	if (span > 0.0) {
		vec4 b = texture(brine_tex, (world_xz - origin) / span);
		salt_g_l = b.r * b.r * 300.0;
		soda = b.g;
	}
	float jade = smoothstep(3.0, 40.0, salt_g_l) * mix(0.55, 1.0, soda);
	float red = smoothstep(80.0, 250.0, salt_g_l);
	vec3 lo = mix(mix(shallow, jade_shallow, jade), brine_shallow, red);
	vec3 hi = mix(mix(deep, jade_deep, jade), brine_deep, red);
	vec3 col = mix(lo, hi, depth);
	col += vec3(0.08, 0.15, 0.12) * lip;
	col = mix(col, vec3(1.0, 0.94, 0.74), glint * 0.83);

	// A broken line at the shore, broad curling white patches under the falls.
	float bubbles = sin(p.x * 23.0 + wave * 4.0) * sin(p.y * 19.0 - wave * 3.0);
	float edge = step(COLOR.r, 0.055 + 0.09 * wave);
	float froth = step(0.58, churn + 0.32 * wave + 0.18 * bubbles);
	col = mix(col, vec3(0.54, 0.84, 0.79), step(0.25, churn + 0.22 * wave) * 0.6);
	col = mix(col, mix(foam, crust, red), max(edge * mix(0.69, 1.0, red), froth));
	// Algae-thick and salt-thick water hides its bed.
	float murk = max(jade * 0.6, red * 0.8);
	float alpha = mix(mix(mix(0.40, 0.87, depth), 0.95, murk), 0.98, max(max(froth, glint), max(edge, lip * 0.55)));
	// Still fresh water. Overlapping wavelets pick out broken streaks of sky
	// above the bed. Let more of the bed show through at the bank.
	if (painted) {
		float still = (1.0 - running) * (1.0 - murk) * (1.0 - churn);
		float swell = crest(p * 0.44 + TIME * vec2(0.024, -0.037));
		// Short glints collect on the high parts of broad, slowly moving swells.
		float ripple = crest(vec2(p.x * 0.57, p.y * 2.5 + swell) + vec2(0.0,TIME*0.14));
		float waterline = clamp(0.75 * COLOR.r + 0.13*COLOR.b + 0.1*swell, 0.0, 1.0);
		float bands = floor(5.0 * swell + ripple) * 0.2;
		vec3 pool = mix(vec3(0.19,0.79,0.49), vec3(0.01,0.25,0.28), waterline);
		pool += vec3(0.014,0.045,0.031)*bands;
		float reflection = smoothstep(0.03,0.76,canopy * (1.0 + 0.29*ripple + 0.15*swell));
		pool = mix(pool,vec3(0.02,0.135,0.15) + vec3(0.065,0.10,0.04)*max(0.0,ripple),reflection*0.54);
		float arc = smoothstep(0.69, 0.98, ripple);
		float broken = smoothstep(-0.4,0.5,crest(p*1.59 - TIME*0.06));
		float sparkle = arc * smoothstep(0.32,0.78,swell) * broken;
		// Long wave faces carry the horizon. The small crests catch
		// sunlight or moonlight, fading when neither reaches the lake.
		float sheen = smoothstep(0.25, 0.89, swell) * (1.0 - reflection) * waterline;
		pool = mix(pool, sky_tint, 0.085 * sheen);
		vec3 shine = mix(vec3(0.98,1.0,0.95), glint_tint, 0.58);
		pool = mix(pool, shine, sparkle * clamp(glint_energy, 0.0, 1.0));
		pool += vec3(0.04,0.07,0.06) * arc;
		// Broken highlights where short waves touch the bank.
		float rim = 1.0 - smoothstep(0.012,0.065,COLOR.r);
		pool = mix(pool,vec3(0.77,0.94,0.85),rim*broken*smoothstep(0.0,0.62,ripple)*0.72);
		col = mix(col, pool, still);
		alpha = mix(alpha, mix(0.44,0.97,smoothstep(0.08,0.82,waterline)) + 0.035*sparkle, still);
	}
	// Ice (COLOR.a = 1 - cm/100): thin new ice is dark and clear with white bubbles; thicker
	// ice goes milky blue-white, crazed with cracks, and stops the water moving.
	float ice_cm = (1.0 - COLOR.a) * 100.0;
	if (ice_cm > 1.0) {
		vec2 q = px_snap(world_xz, 0.06);
		vec2 cell = floor(q / 0.7);
		float f1 = 9.0;
		float f2 = 9.0;
		for (int j = -1; j <= 1; j++) {
			for (int i = -1; i <= 1; i++) {
				vec2 cc = cell + vec2(float(i), float(j));
				vec2 o = (cc + 0.2 + 0.6 * fract(sin(vec2(dot(cc, vec2(127.1, 311.7)), dot(cc, vec2(269.5, 183.3)))) * 43758.5453)) * 0.7;
				float d = length(q - o);
				if (d < f1) { f2 = f1; f1 = d; } else if (d < f2) { f2 = d; }
			}
		}
		float crack = 1.0 - step(0.05, f2 - f1);
		float thick = smoothstep(2.0, 25.0, ice_cm);
		vec3 black_ice = mix(deep * 0.8, vec3(0.30, 0.40, 0.46), 0.35);
		vec3 white_ice = vec3(0.80, 0.88, 0.94);
		vec3 ic = mix(black_ice, white_ice, thick);
		float bub = step(0.93, fract(sin(dot(q, vec2(12.9898, 78.233))) * 43758.5453));
		ic = mix(ic, vec3(0.95, 0.97, 1.0), bub * (1.0 - thick) * 0.8);
		ic = mix(ic, mix(vec3(0.92, 0.96, 1.0), vec3(0.52, 0.62, 0.72), thick), crack * mix(0.25, 0.7, thick));
		ic = mix(ic, vec3(0.94, 0.97, 1.0), edge * 0.6);
		float k = smoothstep(1.0, 3.0, ice_cm);
		col = mix(col, ic, k);
		alpha = mix(alpha, 0.97, k);
	}
	// Keep the original unlit colour outside the study. In the study,
	// skylight fills the shade and the sun casts the real bank silhouette.
	vec3 direct = painted ? vec3(0.74,0.55,0.39) : vec3(0.0);
	EMISSION = col * light_k * (1.0 - direct);
	ALBEDO = col * light_k * direct;
	if (outer_bank) {
		float shoreline = UV.x + 0.047 * crest(p * 0.72);
		alpha *= smoothstep(-0.03, 0.025, shoreline);
	}
	ALPHA = alpha;
}

void light() {
	if (LIGHT_IS_DIRECTIONAL) {
		DIFFUSE_LIGHT += vec3(1.26,1.18,1.02) * ATTENUATION;
	}
}
