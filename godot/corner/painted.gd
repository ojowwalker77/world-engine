## Local-space geometry for the shoreline study. The corner owns placement,
## species and dimensions. A private random stream keeps the stand unchanged.
extends RefCounted

var rng := RandomNumberGenerator.new()
var pale_bark := false
var points := PackedVector3Array()
var normals := PackedVector3Array()
var colours := PackedColorArray()
var tags := PackedVector2Array()
var indices := PackedInt32Array()

func _point(p: Vector3, n: Vector3, c: Color, leaf := false) -> void:
	points.append(p)
	tags.append(Vector2(1.0 if leaf else 0.0, n.y))
	normals.append(n)
	colours.append(Color(c.r, c.g, c.b))

func _quad(a: int, b: int, c: int, d: int) -> void:
	indices.append_array(PackedInt32Array([a, b, c, a, c, d]))

func _finish() -> ArrayMesh:
	var a := []
	a.resize(Mesh.ARRAY_MAX)
	a[Mesh.ARRAY_VERTEX] = points
	a[Mesh.ARRAY_NORMAL] = normals
	a[Mesh.ARRAY_COLOR] = colours
	a[Mesh.ARRAY_TEX_UV] = tags
	a[Mesh.ARRAY_INDEX] = indices
	var m := ArrayMesh.new()
	m.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, a)
	return m

func _radial(a: float) -> Vector3:
	return Vector3(cos(a), 0, sin(a))

# Taper twisted rings along the grain. Each ridge keeps its colour down the limb.
func _wood(path: Array, radii: Array, sides: int) -> void:
	# Round tight bends before carrying the bark rings along each limb.
	if sides >= 7:
		var smooth_path := [path[0]]
		var smooth_radii := [radii[0]]
		for j in range(1, path.size() - 1):
			var centre: Vector3 = path[j]
			for neighbour in [j-1, j+1]:
				smooth_path.append(centre.lerp(path[neighbour], 0.22))
				smooth_radii.append(lerpf(radii[j], radii[neighbour], 0.22))
		smooth_path.append(path[-1])
		smooth_radii.append(radii[-1])
		path = smooth_path
		radii = smooth_radii
	var base := points.size()
	var axis: Vector3 = (path[1] - path[0]).normalized()
	var u := axis.cross(Vector3.FORWARD if absf(axis.z) < 0.9 else Vector3.UP).normalized()
	for j in path.size():
		# Follow the tangent and carry the previous ring around each bend.
		var tangent: Vector3 = (path[mini(j+1, path.size()-1)] - path[maxi(0, j-1)]).normalized()
		u = Quaternion(axis, tangent) * u
		axis = tangent
		for i in sides:
			var n := u.rotated(axis, TAU * i / sides + j * 0.24)
			var ridge := 0.5 + 0.5 * cos(i * 2.6)
			var bark := Color("342532").lerp(Color("a86b3d"), ridge)
			if pale_bark:
				bark = Color("503729").lerp(Color("b59658"), ridge)
			_point(path[j] + n * radii[j] * (0.87 + 0.21 * ridge), n, bark)
			if j > 0:
				var a := base + j * sides + i
				var b := base + j * sides + (i + 1) % sides
				_quad(a - sides, b - sides, b, a)

# Irregular rings form a solid shadow core. Small folded sprays catch light
# beyond its silhouette, with normals following the whole crown.
func _spray(c: Vector3, extent: Vector3, tint: Color, detail: int) -> void:
	var start := points.size()
	# One cap triangle per side. Shared poles avoid both collapsed faces
	# and duplicate vertices on the thousands of distant crowns.
	var sides := 5 if detail == 0 else 8
	var rings := 2 if detail == 0 else 3
	_point(c - Vector3.UP * extent.y * 0.74, Vector3.DOWN, Color("163c34"), true)
	for j in rings:
		var y := 2.0 * (j + 1) / (rings + 1) - 1.0
		for i in sides:
			var n := _radial(TAU * i / sides + 0.37 * j) * sqrt(1.0 - y*y) + Vector3.UP * y
			var col := Color("163c34").lerp(tint, clampf(0.18 + y * 0.48, 0, 1))
			_point(c + n * extent * rng.randf_range(0.54, 0.87), n, col, true)
			var a := start + 1 + j * sides + i
			var b := start + 1 + j * sides + (i + 1) % sides
			if j == 0:
				indices.append_array(PackedInt32Array([start, b, a]))
			else:
				_quad(a - sides, b - sides, b, a)
	var cap := points.size()
	_point(c + Vector3.UP * extent.y * 0.77, Vector3.UP, tint * 0.78, true)
	for i in sides:
		indices.append_array(PackedInt32Array([cap - sides + i, cap - sides + (i + 1) % sides, cap]))
	for i in detail:
		# Space sprays around the crown with a golden-angle spiral. A little
		# jitter keeps neighbouring fans from lining up in rows.
		var y := lerpf(-0.78, 1.0, (i + rng.randf()) / detail)
		var d := _radial(i * 2.4)
		var n := d * sqrt(1.0 - y*y) + Vector3.UP * y
		var p := c + n * extent * rng.randf_range(0.77, 1.12)
		var w := extent.x * rng.randf_range(0.14, 0.25)
		var side := d.cross(Vector3.UP) * w
		var tip := (d + Vector3.UP * rng.randf_range(-0.46, 0.62)) * w
		var col := Color("164838").lerp(tint, clampf(0.48 + y * 0.72, 0, 1))
		var normal := (n + Vector3.UP * 0.32).normalized()
		var k := points.size()
		_point(p - tip, normal, col * 0.74, true)
		_point(p + side, normal, col, true)
		_point(p + tip + Vector3.UP*w*0.24, normal, col * 1.2, true)
		_point(p - side, normal, col, true)
		_quad(k, k+1, k+2, k+3)

func plant(kind: String, size: Vector2, leaf: Vector2, key: int, bush := false, middle := false) -> ArrayMesh:
	rng.seed = key
	var h := size.x
	var r := size.y * 0.5
	var willow := kind == "willow"
	var thorn := kind in ["acacia", "whistling_thorn"]
	var fever := kind == "fever_tree"
	pale_bark = fever
	var tint := Color("ffda39") if not willow else Color("91bd54")
	if thorn:
		tint = Color("9caa37")
	elif fever:
		tint = Color("bfbd37")
	elif bush:
		tint = Color("9eb45a")
	if leaf.y > 0.5:
		tint = Color("e38632")
	var lean := _radial(rng.randf() * TAU) * r
	if fever:
		lean *= 0.68
	var fork_height := 0.16 if bush else (0.39 if fever else 0.34)
	if not bush:
		fork_height += rng.randf_range(-0.04, 0.08)
	var fork := lean * 0.33 + Vector3.UP * h * fork_height
	var girth := h * (0.033 if fever else 0.045)
	var shoulder := fork
	if not bush:
		var bend := lean.cross(Vector3.UP) * rng.randf_range(0.10, 0.29)
		shoulder = Vector3.UP*h*(fork_height*0.72) + lean*0.18 + bend
		_wood([Vector3.DOWN * 0.08, Vector3.UP*h*0.09 + lean*0.06,
			Vector3.UP*h*0.19 + lean*0.11 + bend*0.63,
			shoulder, fork],
			[girth*1.8, girth, girth*0.91, girth*0.78, girth*0.7], 11)
		for i in 6:
			var d := _radial(i * 1.047 + rng.randf() * 0.45) * girth
			var root := d * (3.8 + 1.35 * sin(i * 4.1 + lean.x))
			var knuckle := root * 0.60 + d.cross(Vector3.UP) * 0.57
			_wood([Vector3.UP*girth*2.2, d*1.4+Vector3.UP*girth*0.46,
				knuckle+Vector3.UP*girth*0.21, root-Vector3.UP*0.09],
				[girth*0.71, girth*0.51, girth*0.24, girth*0.06], 6)
	# Stretch the crown along its lean. Vary the height of each fork with
	# its reach so the longest limbs sweep out below the crown.
	var arms := 4 if bush else (5 if middle else 7)
	var phase := rng.randf() * TAU
	var leader := fork
	if not bush:
		leader += Vector3.UP * h * 0.15 + _radial(phase) * r * 0.27
		_wood([fork, fork.lerp(leader, 0.48) + lean*0.12, leader],
			[girth*0.72, girth*0.58, girth*0.39], 9)
	for i in arms:
		var d := _radial(phase + i * 2.4 + rng.randf_range(-0.25, 0.25))
		var side := d.cross(Vector3.UP)
		var reach := sqrt(float(i) / arms) * rng.randf_range(0.78, 1.03)
		var top := 0.88 - reach * 0.16 + rng.randf_range(-0.04, 0.04)
		if thorn:
			top = 0.91 - reach * 0.044 + rng.randf_range(-0.02, 0.02)
		var along := lean.normalized()
		var sweep := d + along * d.dot(along) * (0.0 if bush else 0.32)
		var end := sweep * r * reach + Vector3.UP * h * top + lean * 0.19
		# The highest branches share a leader. Longer, lower arms split
		# off the trunk between the shoulder and the first fork.
		var joint := fork
		if not bush:
			joint = leader if i < 2 else shoulder.lerp(fork, float(arms-i) / (arms-2))
		var elbow := joint.lerp(end, 0.59) + side * r * 0.18 - Vector3.UP * h * 0.074
		var crook := joint.lerp(elbow, 0.46) - side * r * rng.randf_range(0.02, 0.10)
		# Short lateral twigs branch from the actual bend of the limb.
		if not bush and reach > 0.55:
			var spur := crook.lerp(elbow, 0.72) - side * r * 0.20
			_wood([crook, spur, spur + d*r*0.14 + Vector3.UP*h*0.055],
				[girth*0.25, girth*0.12, girth*0.012], 5)
		var limb := girth * (0.66 + reach * 0.36)
		_wood([joint, crook, elbow, end], [limb*0.59, limb*0.48, limb*0.29, limb*0.08], 7)
		for j in (2 if bush else (3 if middle else 4)):
			var tip := end + side * r * (j - (1.0 if middle else 1.5)) * 0.17 + Vector3.UP * h * rng.randf_range(-0.048, 0.04)
			if j == 1:
				tip = end.lerp(elbow, 0.45) + Vector3.UP * h * 0.11
			if j == 3:
				tip = tip.lerp(elbow, 0.42)
			if willow:
				tip.y -= h * 0.08
			_wood([elbow, elbow.lerp(tip, 0.57) - d*r*0.055, tip], [girth*0.23, girth*0.14, girth*0.035], 4)
			if rng.randf() < leaf.x:
				var extent := Vector3(r*0.27, h*(0.27 if bush else 0.064), r*0.23)
				extent *= Vector3(rng.randf_range(0.86,1.22), rng.randf_range(0.65,1.1), rng.randf_range(0.84,1.14))
				if middle:
					extent *= 1.22
				if thorn:
					extent.y *= 0.63
				if willow:
					extent.y *= 2.4
				var sun := clampf((tip.y / maxf(h, 0.01) - 0.60) * 3.3, 0.0, 1.0)
				var colour := Color("387333").lerp(tint, sun) * rng.randf_range(0.85, 1.09)
				_spray(tip, extent, colour, (5 if bush else 16) if middle else (12 if bush else 58))
	return _finish()

# A few solid leaf masses share the silhouette and seasonal cover of the
# stand outside the detailed patch. No individual leaf geometry at this scale.
func distant(kind: String, leaf: Vector2, key: int, bush: bool) -> ArrayMesh:
	rng.seed = key
	# Instances supply their own height and crown diameter from the stand.
	pale_bark = kind == "fever_tree"
	var h := 1.0
	var r := 0.5
	var thorn := kind in ["acacia", "whistling_thorn"]
	var centre := Vector3.UP * h * (0.48 if bush else (0.88 if thorn else 0.72))
	var tint := Color("afbe3a") if kind == "oak" else Color("87ae45")
	if pale_bark:
		tint = Color("bfbd37")
	elif thorn:
		tint = Color("9caa37")
	if leaf.y > 0.5:
		tint = Color("dc833c")
	if not bush:
		_wood([Vector3.ZERO, centre*0.52 + Vector3.RIGHT*r*0.17, centre],
			[h*0.066, h*0.041, h*0.023], 5)
	for i in (2 if bush else 5):
		var d := _radial(i * 2.4 + 0.32)
		var tip := centre + d * r * (0.32 if bush else 0.53)
		tip.y += rng.randf_range(-0.09, 0.09) * (0.28 if thorn else 1.0)
		if not bush:
			_wood([centre*0.85, tip], [h*0.023, h*0.011], 3)
		if bush or rng.randf() < leaf.x:
			var extent := Vector3(r*0.62, h*(0.48 if bush else (0.09 if thorn else 0.19)), r*0.57)
			_spray(tip, extent, tint * rng.randf_range(0.8, 1.08), 0)
	return _finish()

# Unequal bevels keep the bank stones broad at the waterline.
func stone(key := 47) -> ArrayMesh:
	rng.seed = key
	for j in 4:
		for i in 8:
			var d := _radial(TAU * i / 8.0)
			var w: float = [0.81, 1.0, 0.84, 0.48][j]
			var y: float = [-0.68, 0.06, 0.62, 0.77][j]
			var p := d * w * (0.97 + sin(34.0*i)*0.21)
			if key != 47:
				p *= rng.randf_range(0.77, 1.14)
			p.y = y + rng.randf_range(-0.1, 0.1)*w + d.z*0.13
			var n := (d * w + Vector3.UP * y).normalized()
			_point(p, n, Color.WHITE * (0.48 + 0.18*j))
			if j > 0:
				var a := j*8+i
				var b := j*8+(i+1)%8
				_quad(a-8, b-8, b, a)
	for i in range(25, 31):
		indices.append_array(PackedInt32Array([24, i, i+1]))
	return _finish()

func blades(reed := false) -> ArrayMesh:
	for i in 3:
		var d := _radial(i * 2.4)
		var w := d.cross(Vector3.UP) * (0.47 if reed else 0.28)
		var p := Vector3.DOWN * 0.5 + d * 0.18
		var k := points.size()
		_point(p - w, Vector3.UP, Color.WHITE)
		_point(p + w, Vector3.UP, Color.WHITE)
		_point(p + d*0.78 + Vector3.UP*(1.0-0.13*i), Vector3.UP, Color.WHITE)
		indices.append_array(PackedInt32Array([k,k+1,k+2,k+2,k+1,k]))
	return _finish()

# A cluster of petals with a pale centre, seen from above or from the side.
func bloom() -> ArrayMesh:
	# Two narrow crossing stems. The tuft shader stretches the bottom
	# vertices to the ground using the measured head height.
	for side in [Vector3.RIGHT, Vector3.FORWARD]:
		var k := points.size()
		for corner in [Vector2(-1,-1), Vector2(1,-1), Vector2(1,0), Vector2(-1,0)]:
			_point(side * corner.x * 0.052 + Vector3.UP * corner.y, Vector3.UP, Color.WHITE)
			tags[-1] = Vector2(-1, 0)
		_quad(k, k+1, k+2, k+3)
		_quad(k+3, k+2, k+1, k)
	for i in 5:
		var d := _radial(TAU * i / 5.0)
		var side := d.cross(Vector3.UP) * 0.33
		var k := points.size()
		_point(Vector3.ZERO, Vector3.UP, Color.WHITE * 0.78)
		_point(d * 0.47 + side, Vector3.UP, Color.WHITE)
		_point(d * 0.84 + Vector3.UP * 0.35, Vector3.UP, Color.WHITE)
		_point(d * 0.47 - side, Vector3.UP, Color.WHITE)
		_quad(k, k+1, k+2, k+3)
		_quad(k+3, k+2, k+1, k)
	return _finish()
