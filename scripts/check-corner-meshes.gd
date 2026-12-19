extends SceneTree
## Run with godot --headless --path godot --script ../scripts/check-corner-meshes.gd
## after building the view. No world generation or graphics device required.

const Corner = preload("res://corner/corner.gd")
const Painted = preload("res://corner/painted.gd")


func _initialize() -> void:
	# A shallow water cell can have four dry corners. The measured centre
	# must survive and every triangle must use the same winding as the bank.
	var surface := Corner.Quads.new()
	surface.add(Vector3.ZERO, Vector3.RIGHT, Vector3(1, 0, 1), Vector3.BACK,
		Vector3.UP, Color.WHITE, Vector2(-0.2, 0))
	surface.split_top(Vector3(0.5, 0.08, 0.5), Color.WHITE, Vector2(0.08, 0))
	assert(surface.idx.size() == 12 and surface.v.size() == 5)
	assert(surface.col.size() == 5 and surface.uv.size() == 5 and surface.nrm.size() == 5)
	for k in range(0, 12, 3):
		var a := surface.v[surface.idx[k]]
		var b := surface.v[surface.idx[k+1]]
		assert((b - a).cross(surface.v[4] - a).y < 0.0)
		assert(surface.idx[k+2] == 4 and surface.uv[4].x > 0.0)

	# Every crown cap closes with real triangles at every detail level.
	for detail in [0, 16, 58]:
		var crown := Painted.new()
		crown.rng.seed = 85
		crown._spray(Vector3.ZERO, Vector3.ONE, Color.WHITE, detail)
		for k in range(0, crown.indices.size(), 3):
			var a := crown.points[crown.indices[k]]
			var b := crown.points[crown.indices[k+1]]
			var c := crown.points[crown.indices[k+2]]
			assert((b - a).cross(c - a).length_squared() > 0.000000001)
	for kind in ["fever_tree", "acacia", "oak", "willow"]:
		var full := Painted.new().plant(kind, Vector2.ONE, Vector2.RIGHT, 85)
		var middle := Painted.new().plant(kind, Vector2.ONE, Vector2.RIGHT, 85, false, true)
		var far := Painted.new().distant(kind, Vector2.RIGHT, 85, false)
		assert(far.surface_get_array_index_len(0) < middle.surface_get_array_index_len(0))
		assert(middle.surface_get_array_index_len(0) < full.surface_get_array_index_len(0))
	print("Corner mesh checks passed")
	quit()
