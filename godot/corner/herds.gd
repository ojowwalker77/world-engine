## Herd animals as voxel shapes, drawn in code: a plains zebra and a Grant's gazelle, each
## standing with its head up (walking, drinking, watching), head down (feeding) or lying
## (resting). Sizes are a grown animal's: zebra 1.3 m at the shoulder, gazelle 0.85 m.
## The shape faces +z. Keys are voxel cells of `VOX` metres.
extends RefCounted

const VOX := 0.09  ## half the plants' voxel: legs a few voxels thick

const HEAD_UP := 0
const HEAD_DOWN := 1
const LYING := 2

const ZEBRA_DARK := Color(0.11, 0.10, 0.10)
const ZEBRA_LIGHT := Color(0.84, 0.85, 0.86)
const GAZELLE_BACK := Color(0.80, 0.58, 0.34)
const GAZELLE_BELLY := Color(0.95, 0.92, 0.85)
const GAZELLE_STRIPE := Color(0.36, 0.24, 0.15)
const HORN := Color(0.22, 0.19, 0.16)


## Fill the box from `a` to `b` (metres) with the colour `paint` gives each voxel centre.
static func _box(vox: Dictionary, a: Vector3, b: Vector3, paint: Callable) -> void:
	var lo := Vector3i((a / VOX).round())
	var hi := Vector3i((b / VOX).round())
	for z in range(mini(lo.z, hi.z), maxi(lo.z, hi.z) + 1):
		for y in range(mini(lo.y, hi.y), maxi(lo.y, hi.y) + 1):
			for x in range(mini(lo.x, hi.x), maxi(lo.x, hi.x) + 1):
				vox[Vector3i(x, y, z)] = paint.call(Vector3(x, y, z) * VOX)


## A line of boxes from `a` to `b`, `w` metres thick (a neck, a leg, a horn).
static func _bar(vox: Dictionary, a: Vector3, b: Vector3, w: float, paint: Callable) -> void:
	var steps := maxi(1, ceili(a.distance_to(b) / VOX))
	var h := Vector3(w, w, w) * 0.5
	for k in steps + 1:
		var p := a.lerp(b, float(k) / steps)
		_box(vox, p - h, p + h, paint)


static func animal(species: String, pose: int) -> Dictionary:
	return _gazelle(pose) if species == "gazelle" else _zebra(pose)


static func _zebra(pose: int) -> Dictionary:
	var vox := {}
	# Stripes run round the body and neck (by length) and across the legs (by height); the
	# belly is pale, the muzzle and mane dark.
	var body := func(p: Vector3) -> Color:
		if p.y < 0.82 and absf(p.x) < 0.12:
			return ZEBRA_LIGHT
		return ZEBRA_DARK if posmod(int(round(p.z / VOX)), 3) == 0 else ZEBRA_LIGHT
	var leg := func(p: Vector3) -> Color:
		if p.y < 0.1:
			return ZEBRA_DARK
		return ZEBRA_DARK if posmod(int(round(p.y / VOX)), 3) == 0 else ZEBRA_LIGHT
	var dark := func(_p: Vector3) -> Color: return ZEBRA_DARK
	var lift := 0.0 if pose != LYING else -0.62
	_box(vox, Vector3(-0.22, 0.78 + lift, -0.72), Vector3(0.22, 1.28 + lift, 0.72), body)
	if pose != LYING:
		for x in [-0.13, 0.13]:
			for z in [-0.58, 0.58]:
				_box(vox, Vector3(x - 0.05, 0.0, z - 0.05), Vector3(x + 0.05, 0.8, z + 0.05), leg)
	# Neck and head: up, or down to the grass.
	var shoulder := Vector3(0, 1.2 + lift, 0.62)
	var poll := Vector3(0, 1.62 + lift, 1.0) if pose != HEAD_DOWN else Vector3(0, 0.45, 1.15)
	_bar(vox, shoulder, poll, 0.16, body)
	_bar(vox, shoulder + Vector3(0, 0.1, 0), poll + Vector3(0, 0.09, 0), 0.05, dark)
	var nose := poll + (Vector3(0, -0.16, 0.42) if pose != HEAD_DOWN else Vector3(0, -0.38, 0.12))
	_bar(vox, poll, nose, 0.14, body)
	_box(vox, nose - Vector3(0.06, 0.06, 0.04), nose + Vector3(0.06, 0.04, 0.04), dark)
	# Ears.
	for x in [-0.07, 0.07]:
		_bar(vox, poll + Vector3(x, 0.08, -0.05), poll + Vector3(x * 1.3, 0.24, -0.08), 0.05, body)
	# Tail, with a dark tuft.
	_bar(vox, Vector3(0, 1.2 + lift, -0.74), Vector3(0, 0.75 + lift * 0.5, -0.82), 0.06, dark)
	return vox


static func _gazelle(pose: int) -> Dictionary:
	var vox := {}
	# Fawn back, a dark band along the flank, white belly and rump.
	var body := func(p: Vector3) -> Color:
		if p.y < 0.62:
			return GAZELLE_BELLY
		if p.y < 0.66 and absf(p.x) > 0.1:
			return GAZELLE_STRIPE
		if p.z < -0.38:
			return GAZELLE_BELLY
		return GAZELLE_BACK
	var leg := func(p: Vector3) -> Color: return GAZELLE_BACK if p.y > 0.3 else GAZELLE_BELLY
	var horn := func(_p: Vector3) -> Color: return HORN
	var lift := 0.0 if pose != LYING else -0.44
	_box(vox, Vector3(-0.13, 0.55 + lift, -0.45), Vector3(0.13, 0.86 + lift, 0.45), body)
	if pose != LYING:
		for x in [-0.08, 0.08]:
			for z in [-0.36, 0.36]:
				_box(vox, Vector3(x - 0.03, 0.0, z - 0.03), Vector3(x + 0.03, 0.56, z + 0.03), leg)
	var shoulder := Vector3(0, 0.82 + lift, 0.38)
	var poll := Vector3(0, 1.14 + lift, 0.62) if pose != HEAD_DOWN else Vector3(0, 0.3, 0.72)
	_bar(vox, shoulder, poll, 0.12, func(_p: Vector3) -> Color: return GAZELLE_BACK)
	var nose := poll + (Vector3(0, -0.08, 0.26) if pose != HEAD_DOWN else Vector3(0, -0.24, 0.08))
	_bar(vox, poll, nose, 0.1, func(_p: Vector3) -> Color: return GAZELLE_BACK)
	# Lyre horns, back and up; ears beside them.
	for x in [-0.05, 0.05]:
		var base := poll + Vector3(x, 0.06, -0.02)
		var tip := base + (Vector3(x * 2.0, 0.34, -0.18) if pose != HEAD_DOWN else Vector3(x * 2.0, 0.1, 0.36))
		_bar(vox, base, tip, 0.04, horn)
		_bar(vox, poll + Vector3(x * 2.2, 0.04, -0.04), poll + Vector3(x * 3.4, 0.1, -0.08), 0.04, func(_p: Vector3) -> Color: return GAZELLE_BACK)
	_bar(vox, Vector3(0, 0.82 + lift, -0.47), Vector3(0, 0.66 + lift, -0.52), 0.04, func(_p: Vector3) -> Color: return ZEBRA_DARK)
	return vox
