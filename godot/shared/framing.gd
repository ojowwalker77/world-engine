extends RefCounted
## How the views frame a square block of land with a texel-snapped orthographic camera.
##
## The block runs from -half to +half on x and z. The camera looks down at it from one of four
## diagonal turns. Every zoom stop keeps the screen filled with land: the farthest stop is the
## widest view whose whole footprint still lies inside the block, and panning stops before a cut
## edge of the block can come on screen. All of it follows from the block's size and relief, so a
## bigger block simply gets more and wider stops.
##
## The pitch goes with the zoom: the far view looks down steeply, like a map, and the near view
## leans over toward the side, so trees and slopes stand up.

## Zoom stops grow by this factor, one per wheel or pinch step.
const STEP := 1.4


## Pixels per world unit at each stop, from the widest view that stays inside the block to `ppu_max`.
static func stops(half: float, relief: float, low: Vector2, yaw_deg: float, ppu_max: float, pitch_far_deg: float, margin: float) -> Array:
	var p := deg_to_rad(pitch_far_deg)
	var y := deg_to_rad(yaw_deg)
	var c := absf(cos(y))
	var s := absf(sin(y))
	# Half the footprint along each world axis, per unit of 1/ppu, and the part relief adds.
	var a := maxf(low.x * 0.5 * c + low.y * 0.5 / sin(p) * s, low.x * 0.5 * s + low.y * 0.5 / sin(p) * c)
	var room := half - margin - relief / tan(p) * maxf(c, s)
	var ppu_min := a / maxf(room, half * 0.05)
	var out: Array = []
	var k := ppu_min
	while k < ppu_max * 0.999 and out.size() < 12:
		out.append(k)
		k *= STEP
	out.append(maxf(ppu_max, ppu_min))
	return out


## The pitch at a zoom, in degrees: steep when far, leaning when near.
static func pitch_at(ppu: float, ppu_min: float, ppu_max: float, pitch_far_deg: float, pitch_near_deg: float) -> float:
	var t := 0.0
	if ppu_max > ppu_min * 1.001:
		t = clampf(log(ppu / ppu_min) / log(ppu_max / ppu_min), 0.0, 1.0)
	t = t * t * (3.0 - 2.0 * t)
	return lerpf(pitch_far_deg, pitch_near_deg, t)


## Move `focus` (only on x and z) just enough that the screen's footprint stays inside the block.
## `lo` and `hi` are the lowest and highest ground; the footprint reaches further on the far side
## over low ground and on the near side under high ground.
static func clamp_focus(focus: Vector3, half: float, lo: float, hi: float, low: Vector2, ppu: float, yaw_deg: float, pitch_deg: float, margin: float) -> Vector3:
	var p := deg_to_rad(pitch_deg)
	var y := deg_to_rad(yaw_deg)
	var right := Vector2(cos(y), -sin(y))
	var fwd := Vector2(-sin(y), -cos(y))
	var w := low.x * 0.5 / ppu
	var d := low.y * 0.5 / ppu / sin(p)
	var far := d + maxf(focus.y - lo, 0.0) / tan(p)
	var near := d + maxf(hi - focus.y, 0.0) / tan(p)
	var mn := Vector2(INF, INF)
	var mx := Vector2(-INF, -INF)
	for sx in [-1.0, 1.0]:
		for f in [far, -near]:
			var q: Vector2 = right * w * sx + fwd * f
			mn = mn.min(q)
			mx = mx.max(q)
	var lim := half - margin
	var out := focus
	out.x = _fit_axis(focus.x, mn.x, mx.x, lim)
	out.z = _fit_axis(focus.z, mn.y, mx.y, lim)
	return out


static func _fit_axis(v: float, mn: float, mx: float, lim: float) -> float:
	var a := -lim - mn
	var b := lim - mx
	if a > b:
		return (a + b) * 0.5
	return clampf(v, a, b)
