## Loaded by corner.gd with preload (no class_name: the project is never imported by the editor).
extends RefCounted
## The light over the land at one moment: where the sun (or the moon) stands, what colour its
## light is after the air it came through, how much the sky and the clouds give, and the grade
## that frames it all. Everything follows from the sim's own day: the date and latitude set the
## sun's path, the day's rain and storm set the clouds, the dust hanging in the air (haze) dims
## and reddens the sun and tints the sky. The hour is where the viewer looks in the day.
##
## How the work is split: the 3D lights carry the colour, direction and the balance between
## direct light and sky light; the grade (a colour lookup table built here) carries how bright
## the moment is overall, like a camera's exposure. Unlit parts of the scene (water, dust) are
## brought down to night through the same grade.

const MOON_MONTH := 29.53  ## days from new moon to new moon

## Light for `hour` (local solar time, 0..24) on a day from ValleyView.get_day(), with the air's
## dust (`haze`, 0..1, the sim's), the colour of that dust, and the share of sunlight volcanic
## ash in the air takes (`ash`, 0..1, the sim's ash_sky).
static func at(date: Dictionary, hour: float, haze: float, dust_rgb: Color, ash := 0.0) -> Dictionary:
	var lat := deg_to_rad(float(date.get("latitude", 0)))
	var dec := -deg_to_rad(23.44) * cos(TAU * float(date.get("year_phase", 0.0)))
	var sun_dir := _direction(lat, dec, deg_to_rad(15.0 * (hour - 12.0)))
	var e := rad_to_deg(asin(clampf(sun_dir.y, -1.0, 1.0)))

	# Clouds from the day's rain: a dry day is clear, a wet one grey, a storm darkest.
	var rain := float(date.get("rain", 0.0))
	var storm := bool(date.get("storm", false)) or (date.get("lightning", []) as Array).size() > 0
	var cloud := clampf(rain / 10.0, 0.0, 1.0) * 0.8
	if storm:
		cloud = 1.0
	haze = clampf(haze, 0.0, 1.0)

	# Sunlight through the air: Rayleigh scattering takes the blue first, dust takes all colours
	# (a little more blue). A longer path near the horizon leaves the warm end.
	var m := _air_mass(e)
	var dust_tau := 0.08 + 1.4 * haze
	var tau := Vector3(0.050, 0.098, 0.215) + Vector3(0.92, 1.0, 1.10) * dust_tau
	var t := Vector3(exp(-tau.x * m), exp(-tau.y * m), exp(-tau.z * m))
	var bright := _lum(t)
	var hue := t / maxf(t.x, 1e-4)
	# The view's own warm cast on the sun: the look this light was approved with.
	var sun_col := Color(hue.x, hue.y * 0.86, hue.z * 0.73)
	# The eye adapts: compare to a clear afternoon sun, softened.
	var t_ref := Vector3(exp(-0.230 * 1.8), exp(-0.278 * 1.8), exp(-0.403 * 1.8))
	var sun_energy := minf(1.04 * pow(clampf(bright / _lum(t_ref), 0.0, 1.6), 0.45), 1.08)
	sun_energy *= smoothstep(-0.8, 3.0, e)
	# A storm's cloud deck does not reach the horizon: a low sun shines in under it.
	var under := 1.0 - smoothstep(3.0, 14.0, e) if storm else 0.0
	sun_energy *= 1.0 - 0.88 * cloud * (1.0 - 0.75 * under)
	# Ash takes the share of the sunlight the sim says, and dulls what is left.
	ash = clampf(ash, 0.0, 1.0)
	sun_energy *= 1.0 - 0.75 * ash
	sun_col = sun_col.lerp(Color(0.86, 0.78, 0.68), ash)

	# Sky light by the sun's height: the day's violet shade, warmer at golden hour, pink at
	# sunset, deep blue after it, dim blue-grey at night.
	var sky := _sky_key(e)
	var sky_col: Color = sky[0]
	var sky_energy: float = sky[1]
	sky_col = sky_col.lerp(dust_rgb * Color(1.0, 0.92, 0.85), haze * 0.45 * smoothstep(-6.0, 4.0, e))
	var grey := Color(0.44, 0.49, 0.56) if storm else Color(0.64, 0.66, 0.70)
	sky_col = sky_col.lerp(grey * (1.0 if e > -4.0 else 0.55), cloud * 0.8)
	sky_energy += 0.32 * cloud * smoothstep(-6.0, 10.0, e)
	sky_col = sky_col.lerp(Color(0.62, 0.60, 0.58) * (1.0 if e > -4.0 else 0.5), ash)

	# The moon carries the night: its phase from the day count, its place from the phase.
	var phase := fposmod(float(date.get("day", 0)) / MOON_MONTH + 0.37, 1.0)
	var lit := 0.5 * (1.0 - cos(TAU * phase))
	var moon_dir := _direction(lat, dec * cos(TAU * phase), deg_to_rad(15.0 * (hour - 12.0) - 360.0 * phase))
	var me := rad_to_deg(asin(clampf(moon_dir.y, -1.0, 1.0)))
	var night := 1.0 - smoothstep(-9.0, -1.0, e)
	var moon_energy := 0.75 * lit * smoothstep(0.0, 12.0, me) * night * (1.0 - 0.9 * cloud)

	var key_dir := sun_dir
	var key_col := sun_col
	var key_energy := sun_energy
	if moon_energy > sun_energy:
		key_dir = moon_dir
		key_col = Color(0.66, 0.76, 1.0)
		key_energy = moon_energy

	# The grade: how bright the moment is, and its colour cast.
	var day_k := smoothstep(-2.0, 25.0, e)
	var exposure := lerpf(0.52, 1.0, smoothstep(-12.0, 6.0, e)) * lerpf(0.94, 1.0, day_k)
	exposure += 0.12 * lit * night
	exposure *= 1.0 - 0.10 * cloud - (0.14 if storm else 0.0)
	var golden := smoothstep(-3.0, 3.0, e) * (1.0 - smoothstep(6.0, 18.0, e)) * (1.0 - cloud)
	var blue := smoothstep(-10.0, -3.0, e) * (1.0 - smoothstep(-1.0, 2.0, e))
	var grade := {
		"exposure": exposure,
		"saturation": lerpf(0.94, 1.04, golden) * lerpf(1.0, 0.82, blue) * lerpf(1.0, 0.62, night * (1.0 - blue)) * lerpf(1.0, 0.82, cloud),
		"contrast": lerpf(1.04, 0.97, cloud),
		"hi": Vector3(0.035, 0.016, -0.019).lerp(Vector3(0.060, 0.020, -0.040), golden).lerp(Vector3(-0.010, 0.005, 0.040), maxf(blue, night)).lerp(Vector3(0.0, 0.006, 0.010), cloud),
		"lo": Vector3(0.048, 0.024, 0.092).lerp(Vector3(0.020, 0.034, 0.110), maxf(blue, night)).lerp(Vector3(0.030, 0.036, 0.050), cloud * 0.7),
	}

	# What shows past the land's edge: the sky low over the horizon.
	var horizon := Color(0.93, 0.80, 0.55).lerp(Color(0.98, 0.62, 0.38), golden).lerp(Color(0.30, 0.36, 0.60), blue).lerp(Color(0.07, 0.09, 0.17), night * (1.0 - blue * 0.5))
	horizon = horizon.lerp(dust_rgb * horizon.get_luminance() * 1.3, haze * 0.5).lerp(grey * (0.7 if e > -3.0 else 0.25), cloud * 0.85)
	horizon = horizon.lerp(Color(0.56, 0.53, 0.49) * (1.0 if e > -3.0 else 0.3), ash)

	# Dust in the air lit by what lights the land.
	var air := Color(sun_col.r * sun_energy, sun_col.g * sun_energy, sun_col.b * sun_energy) * 0.55 + sky_col * sky_energy * 0.6
	var haze_col := dust_rgb * air

	return {
		"elevation": e,
		"moon_elevation": me,
		"moon_lit": lit,
		"cloud": cloud,
		"storm": storm,
		"key_dir": key_dir,
		"key_colour": key_col,
		"key_energy": key_energy,
		# Shadow edges soften with cloud and dust and stretch with a low sun; a moonlit night
		# keeps faint shadows.
		"shadow_blur": 1.15 * (1.0 + 0.6 * (1.0 - smoothstep(4.0, 30.0, e))) + 1.6 * cloud + 0.8 * haze,
		"shadow_opacity": clampf(1.0 - 0.85 * cloud, 0.0, 1.0) * (0.7 if key_dir == moon_dir else 1.0),
		"sky_colour": sky_col,
		"sky_energy": sky_energy,
		"horizon": horizon,
		"haze_colour": haze_col,
		"grade": grade,
	}


## Sunrise and sunset in local solar time from the sim's daylight length.
static func sunset_hour(date: Dictionary) -> float:
	return 12.0 + float(date.get("daylight_minutes", 720)) / 120.0


## The direction toward a body in the sky, world space (x east, y up, z south).
static func _direction(lat: float, dec: float, hour_angle: float) -> Vector3:
	var west := cos(dec) * sin(hour_angle)
	var meridian := cos(dec) * cos(hour_angle)
	var up := sin(lat) * sin(dec) + cos(lat) * meridian
	var south := sin(lat) * meridian - cos(lat) * sin(dec)
	return Vector3(-west, up, south).normalized()


## How much air the sunlight crosses, against straight overhead (Kasten and Young).
static func _air_mass(e_deg: float) -> float:
	var e := maxf(e_deg, -0.5)
	return minf(1.0 / (sin(deg_to_rad(e)) + 0.50572 * pow(e + 6.07995, -1.6364)), 38.0)


static func _lum(v: Vector3) -> float:
	return v.x * 0.299 + v.y * 0.587 + v.z * 0.114


## Sky light colour and strength by the sun's height, degrees.
static func _sky_key(e: float) -> Array:
	var keys := [
		[-18.0, Color(0.26, 0.34, 0.62), 0.80],
		[-8.0, Color(0.30, 0.38, 0.70), 0.82],
		[-3.0, Color(0.40, 0.47, 0.82), 0.84],
		[2.0, Color(0.66, 0.53, 0.70), 0.78],
		[10.0, Color(0.64, 0.54, 0.74), 0.70],
		[30.0, Color(0.53, 0.50, 0.77), 0.60],
	]
	if e <= keys[0][0]:
		return [keys[0][1], keys[0][2]]
	for i in range(1, keys.size()):
		if e <= keys[i][0]:
			var k := smoothstep(keys[i - 1][0], keys[i][0], e)
			return [(keys[i - 1][1] as Color).lerp(keys[i][1], k), lerpf(keys[i - 1][2], keys[i][2], k)]
	return [keys[-1][1], keys[-1][2]]


## The grade as a 16x16x16 colour lookup table laid out as 16 slices side by side (blue picks
## the slice, red runs across it, green down). The post pass reads it with linear filtering.
static func lut(g: Dictionary) -> ImageTexture:
	const N := 16
	var img := Image.create(N * N, N, false, Image.FORMAT_RGB8)
	var ex: float = g.exposure
	var sat: float = g.saturation
	var con: float = g.contrast
	var hi: Vector3 = g.hi
	var lo: Vector3 = g.lo
	for b in N:
		for gr in N:
			for r in N:
				var c := Vector3(r, gr, b) / float(N - 1) * ex
				var lum := _lum(c)
				c = Vector3(lum, lum, lum).lerp(c, sat)
				c = (c - Vector3(0.5, 0.5, 0.5)) * con + Vector3(0.5, 0.5, 0.5)
				# Leave room for detail in the bright grass. Tint highlights and the darkest steps.
				c -= Vector3(maxf(c.x - 0.78, 0.0), maxf(c.y - 0.78, 0.0), maxf(c.z - 0.78, 0.0)) * 0.36
				c += hi * smoothstep(0.4 * ex, 0.9 * ex, lum)
				c += lo * (1.0 - smoothstep(0.12 * ex, 0.44 * ex, lum)) * ex
				img.set_pixel(b * N + r, gr, Color(clampf(c.x, 0, 1), clampf(c.y, 0, 1), clampf(c.z, 0, 1)))
	return ImageTexture.create_from_image(img)
