## Local-space geometry for the shoreline study. The corner owns placement,
## species and dimensions. A private random stream keeps the stand unchanged.
extends RefCounted

var rng := RandomNumberGenerator.new()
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
			var bark := Color("492835").lerp(Color("b77240"), ridge)
			_point(path[j] + n * radii[j] * (0.87 + 0.21 * ridge), n, bark)
			if j > 0:
				var a := base + j * sides + i
				var b := base + j * sides + (i + 1) % sides
				_quad(a - sides, b - sides, b, a)

# Irregular rings form a solid shadow core. Small folded sprays catch light
# beyond its silhouette, with normals following the whole crown.
func _spray(c: Vector3, extent: Vector3, tint: Color, detail: int) -> void:
	var start := points.size()
	var sides := 8
	for j in 5:
		var y := j * 0.49 - 0.98
		for i in sides:
			var n := _radial(TAU * i / sides + 0.37 * j) * sqrt(1.0 - y*y) + Vector3.UP * y
			var col := Color("163c34").lerp(tint, clampf(0.32 + y * 0.53, 0, 1))
			_point(c + n * extent * rng.randf_range(0.81, 1.06), n, col, true)
			if j > 0:
				var a := start + j * sides + i
				var b := start + j * sides + (i + 1) % sides
				_quad(a - sides, b - sides, b, a)
	for i in detail:
		var y := rng.randf_range(-0.65, 1.0)
		var d := _radial(i * 2.4)
		var n := d * sqrt(1.0 - y*y) + Vector3.UP * y
		var p := c + n * extent * rng.randf_range(0.88, 1.19)
		var w := extent.x * rng.randf_range(0.10, 0.23)
		var side := d.cross(Vector3.UP) * w
		var tip := (d + Vector3.UP * rng.randf_range(-0.46, 0.62)) * w
		var col := Color("164838").lerp(tint, clampf(0.49 + y * 0.67, 0, 1))
		var normal := (n + Vector3.UP * 0.55).normalized()
		var k := points.size()
		_point(p - tip, normal, col * 0.74, true)
		_point(p + side, normal, col, true)
		_point(p + tip + Vector3.UP*w*0.24, normal, col * 1.2, true)
		_point(p - side, normal, col, true)
		_quad(k, k+1, k+2, k+3)

func plant(kind: String, size: Vector2, leaf: Vector2, key: int) -> ArrayMesh:
	rng.seed = key
	var h := size.x
	var r := size.y * 0.5
	var bush := kind == "shrub"
	var willow := kind == "willow"
	var tint := Color("f3d442") if not willow else Color("91bd54")
	if leaf.y > 0.5:
		tint = Color("e38632")
	var lean := _radial(rng.randf() * TAU) * r
	var fork := lean * 0.22 + Vector3.UP * h * (0.16 if bush else 0.38)
	var girth := h * 0.039
	if not bush:
		var bend := lean.cross(Vector3.UP) * 0.11
		_wood([Vector3.DOWN * 0.08, Vector3.UP*h*0.09 + lean*0.06,
			Vector3.UP*h*0.19 + lean*0.17 + bend*0.45,
			Vector3.UP*h*0.29 + lean*0.19 + bend, fork],
			[girth*1.8, girth, girth*0.91, girth*0.78, girth*0.7], 11)
		for i in 6:
			var d := _radial(i * 1.047 + rng.randf() * 0.45) * girth
			_wood([Vector3.UP*girth*2.2, d*1.4+Vector3.UP*girth*0.46, d*3.8-Vector3.UP*0.07],
				[girth*0.61, girth*0.48, girth*0.06], 6)
	var arms := 4 if bush else 6
	for i in arms:
		var d := _radial(i * 2.4 + rng.randf_range(-0.32, 0.32))
		var side := d.cross(Vector3.UP)
		var reach := 0.16 if i == 0 else rng.randf_range(0.65, 0.85)
		var top := 0.85 if i == 0 else rng.randf_range(0.66, 0.80)
		var end := d * r * reach + Vector3.UP * h * top
		var elbow := fork.lerp(end, 0.61) + side * r * 0.11 - Vector3.UP * h * 0.078
		_wood([fork, elbow, end], [girth*0.72, girth*0.45, girth*0.10], 6)
		for j in (2 if bush else 3):
			var tip := end + side * r * (j - 1) * 0.22 + Vector3.UP * h * rng.randf_range(-0.07, 0.055)
			if j == 1:
				tip = tip.lerp(elbow, 0.28) + Vector3.UP * h * 0.09
			_wood([elbow, tip], [girth*0.22, girth*0.04], 4)
			if rng.randf() < leaf.x:
				var extent := Vector3(r*0.26, h*(0.26 if bush else 0.071), r*0.245)
				if willow:
					extent.y *= 1.65
					tip.y -= h*0.06
				_spray(tip, extent, tint * rng.randf_range(0.66, 1.09), 12 if bush else 64)
	return _finish()

# Unequal bevels keep the bank stones broad at the waterline.
func stone() -> ArrayMesh:
	rng.seed = 47
	for j in 4:
		for i in 8:
			var d := _radial(TAU * i / 8.0)
			var w: float = [0.72, 1.0, 0.81, 0.03][j]
			var y: float = [-0.68, 0.06, 0.67, 0.93][j]
			var p := d * w * (0.92 + sin(34.0*i)*0.14)
			p.y = y + rng.randf_range(-0.1, 0.1)*w
			var n := (d * w + Vector3.UP * y).normalized()
			_point(p, n, Color.WHITE * (0.71 + 0.11*j))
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
