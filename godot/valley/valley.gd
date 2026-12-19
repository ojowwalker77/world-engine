extends Control
## The valley in 3D: a small low-resolution render (about 640 x 360) blown up with hard pixels,
## an orthographic camera snapped to whole pixels, stepped zoom, toon light, pixel outlines on
## ledges and a tilt-shift blur. The sim runs on its own thread in `ValleyView` and records every
## day, so the timeline can be scrubbed back and forth.
##
## Keys: Space play/pause, Q/E turn the view, mouse wheel or +/- zoom, drag or WASD/arrows to
## pan, Home to recentre, 1-4 pick a speed, End jump to the newest day.
##
## Command line (after `--`): `--seed N`, `--capture DIR` saves stills of notable days and quits,
## `--movie` plays a few years at a fixed pace (use with Godot's `--write-movie`).

const LOW_RES_HEIGHT := 360
## Height drawn per metre of ground, relative to a cell's width. Above 1 exaggerates relief.
const EXAGGERATION := 1.6
## Neighbouring cells further apart than this (world units) part with a rock wall between
## them; closer ones share a smooth slope.
const CLIFF := 0.7
## Depth of the ground layer on the side of a drop, world units; rock shows below it.
const SOIL_DEPTH := 0.3
## How far bare rock stands above the ground around it, world units.
const OUTCROP := 0.35
## Pixels per world unit at each zoom stop.
const ZOOMS := [2.0, 3.0, 4.0, 6.0, 8.0, 12.0]
const SPEEDS := [1.0, 5.0, 20.0, 60.0]
const SPEED_NAMES := ["1 day/s", "5 days/s", "20 days/s", "60 days/s"]
const PITCH_FAR := 56.0   ## the widest view looks down steeply, like a map
const PITCH_NEAR := 34.0  ## the closest leans over, so slopes and stands rise up
const EDGE_U := 1.0       ## the view stops this far inside the patch's cut edges, world units
const ZOOM_RATE := 14.0   ## how fast the view glides to a new zoom stop, per second
const Framing := preload("res://shared/framing.gd")
const WIND_NAMES := ["N", "NE", "E", "SE", "S", "SW", "W", "NW"]

var view: Node
var n := 0
var heights := PackedFloat32Array()
var ground_h := PackedFloat32Array()

var sub: SubViewport
var screen: TextureRect
var screen_mat: ShaderMaterial
var cam: Camera3D
var sun: DirectionalLight3D
var env: Environment
var terrain_mat: ShaderMaterial
var cell_tex: ImageTexture
var rain: CPUParticles3D
var bolt: MeshInstance3D
var bolt_mesh: ImmediateMesh
## Scrub and trees, one MultiMesh per kind, rebuilt when the plants change.
var stands := {}
var shown_plants := -1

var hud_date: Label
var hud_weather: Label
var hud_log: Label
var slider: HSlider
var play_btn: Button
var speed_btns: Array[Button] = []
var live_btn: Button

var yaw_step := 0
var zoom_i := 1
## Pixels per world unit at each zoom stop, worked out from the patch's size and relief and the
## window (see shared/framing.gd), so the screen is always full of land.
var stops: Array = ZOOMS.duplicate()
const ZOOM_GAP_MS := 160
var zoom_acc := 0.0
var zoom_last_ms := 0
var ppu_glide := -1.0  ## the zoom shown while gliding to stops[zoom_i]; -1 when there
var h_lo := 0.0
var h_hi := 0.0
var focus := Vector3.ZERO
var playing := true
var speed_i := 1
var view_day := 0.0
var shown_day := -1
var follow_live := true
var dragging_slider := false
var setting_slider := false
var dragging_view := false
var log_lines: Array[String] = []
var flash := 0.0
var shake := 0.0
var bolt_time := 0.0
var world_time := 0.0
var ready_built := false

var capture_dir := ""
var movie := false
var seed := 85
var debug_view := 0


func _ready() -> void:
	var args := OS.get_cmdline_user_args()
	if args.has("--patch"):
		seed = 3
	for i in args.size():
		match args[i]:
			"--capture":
				capture_dir = args[i + 1]
			"--movie":
				movie = true
			"--debug":
				debug_view = int(args[i + 1])
			"--seed":
				seed = int(args[i + 1])
	if not ClassDB.class_exists("ValleyView"):
		_show_missing_library()
		return
	view = ClassDB.instantiate("ValleyView")
	view.set("seed", seed)
	view.set("land", "patch" if args.has("--patch") else "rift_floor")
	add_child(view)
	view.start_valley()
	_build_render()
	_build_hud()
	get_viewport().size_changed.connect(_fit)


func _show_missing_library() -> void:
	var l := Label.new()
	l.text = "The world-engine library is not built yet.\n\nFrom the repo root run:\n  ./scripts/valley.sh\n\nthen open this project again."
	l.set_anchors_preset(Control.PRESET_CENTER)
	l.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	add_child(l)


# ---------------------------------------------------------------------------------------------
# Building the scene


func _build_render() -> void:
	sub = SubViewport.new()
	sub.size = Vector2i(640, 360)
	sub.msaa_3d = Viewport.MSAA_DISABLED
	sub.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	add_child(sub)

	screen = TextureRect.new()
	screen.texture = sub.get_texture()
	screen.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	screen.stretch_mode = TextureRect.STRETCH_SCALE
	screen.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	screen.mouse_filter = Control.MOUSE_FILTER_IGNORE
	screen_mat = ShaderMaterial.new()
	screen_mat.shader = load("res://valley/tiltshift.gdshader")
	screen.material = screen_mat
	add_child(screen)

	env = Environment.new()
	env.background_mode = Environment.BG_COLOR
	env.background_color = Color(0.84, 0.78, 0.66)
	env.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	env.ambient_light_color = Color(0.58, 0.58, 0.68)
	env.ambient_light_energy = 0.75
	env.tonemap_mode = Environment.TONE_MAPPER_LINEAR
	env.glow_enabled = false
	var we := WorldEnvironment.new()
	we.environment = env
	sub.add_child(we)

	sun = DirectionalLight3D.new()
	sun.light_color = Color(1.0, 0.93, 0.82)
	sun.light_energy = 1.25
	sun.shadow_enabled = true
	sun.directional_shadow_mode = DirectionalLight3D.SHADOW_ORTHOGONAL
	sun.directional_shadow_max_distance = 400.0
	sub.add_child(sun)

	cam = Camera3D.new()
	cam.projection = Camera3D.PROJECTION_ORTHOGONAL
	cam.near = 1.0
	cam.far = 800.0
	sub.add_child(cam)

	rain = CPUParticles3D.new()
	rain.amount = 900
	rain.lifetime = 0.7
	rain.emitting = false
	rain.local_coords = false
	rain.emission_shape = CPUParticles3D.EMISSION_SHAPE_BOX
	rain.direction = Vector3(0, -1, 0)
	rain.spread = 2.0
	rain.gravity = Vector3(0, -40, 0)
	rain.initial_velocity_min = 45.0
	rain.initial_velocity_max = 55.0
	var drop := QuadMesh.new()
	drop.size = Vector2(0.12, 1.6)
	var drop_mat := StandardMaterial3D.new()
	drop_mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	drop_mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	drop_mat.albedo_color = Color(0.82, 0.88, 0.95, 0.55)
	drop_mat.billboard_mode = BaseMaterial3D.BILLBOARD_FIXED_Y
	drop_mat.billboard_keep_scale = true
	drop.material = drop_mat
	rain.mesh = drop
	sub.add_child(rain)

	bolt_mesh = ImmediateMesh.new()
	bolt = MeshInstance3D.new()
	bolt.mesh = bolt_mesh
	var bolt_mat := StandardMaterial3D.new()
	bolt_mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	bolt_mat.albedo_color = Color(1.0, 1.0, 0.92)
	bolt_mat.emission_enabled = true
	bolt_mat.emission = Color(1.0, 1.0, 0.9)
	bolt_mat.emission_energy_multiplier = 3.0
	bolt.material_override = bolt_mat
	bolt.visible = false
	sub.add_child(bolt)

	_fit()


func _build_terrain() -> void:
	n = view.get_size()
	var cell_m: float = view.get_cell_m()
	heights = view.get_heights()
	var top: PackedByteArray = view.get_top_colors()
	var side: PackedByteArray = view.get_side_colors()
	var lo := INF
	for h in heights:
		lo = minf(lo, h)
	ground_h.resize(n * n)
	# Bare bedrock stands a little proud
	# of the ground around it, as outcrops and ledges do.
	var bare: PackedByteArray = view.get_outcrops()
	for i in n * n:
		ground_h[i] = (heights[i] - lo) / cell_m * EXAGGERATION + 1.0
		if bare[i] == 1:
			ground_h[i] += OUTCROP + 0.15 * float((i * 7919) % 3)
	var base := -2.0

	# Each cell's four corner heights (NW, NE, SE, SW): the mean of the cells sharing the corner,
	# leaving out any that sit more than CLIFF above or below this one. Gentle ground comes out
	# as one smooth sheet; where cells differ by more, the corners part and a rock wall fills the
	# gap.
	var cor := PackedFloat32Array()
	cor.resize(n * n * 4)
	var offs := [Vector2i(0, 0), Vector2i(1, 0), Vector2i(1, 1), Vector2i(0, 1)]
	for y in n:
		for x in n:
			var i := y * n + x
			var h := ground_h[i]
			for k in 4:
				var cx: int = x + offs[k].x
				var cy: int = y + offs[k].y
				var sum := 0.0
				var cnt := 0
				for dy in [-1, 0]:
					for dx in [-1, 0]:
						var jx: int = cx + dx
						var jy: int = cy + dy
						if jx < 0 or jy < 0 or jx >= n or jy >= n:
							continue
						var hj := ground_h[jy * n + jx]
						if absf(hj - h) <= CLIFF:
							sum += hj
							cnt += 1
				cor[i * 4 + k] = sum / cnt if cnt > 0 else h

	var verts := PackedVector3Array()
	var normals := PackedVector3Array()
	var colors := PackedColorArray()
	var uvs := PackedVector2Array()
	var uv2s := PackedVector2Array()
	var idx := PackedInt32Array()
	var half := n * 0.5
	var dirs := [Vector2i(0, -1), Vector2i(1, 0), Vector2i(0, 1), Vector2i(-1, 0)]
	# For edge k, my two corners (in wall order) and the neighbour's matching corners.
	var edge_mine := [[1, 0], [2, 1], [3, 2], [0, 3]]
	var edge_theirs := [[2, 3], [3, 0], [0, 1], [1, 2]]
	var wall_nrm := [Vector3.FORWARD, Vector3.RIGHT, Vector3.BACK, Vector3.LEFT]
	for y in n:
		for x in n:
			var i := y * n + x
			var x0 := x - half
			var z0 := y - half
			var uv := Vector2((x + 0.5) / n, (y + 0.5) / n)
			var tc := Color8(top[i * 3], top[i * 3 + 1], top[i * 3 + 2])
			var sc := Color8(side[i * 3], side[i * 3 + 1], side[i * 3 + 2])
			var p := [
				Vector3(x0, cor[i * 4], z0),
				Vector3(x0 + 1, cor[i * 4 + 1], z0),
				Vector3(x0 + 1, cor[i * 4 + 2], z0 + 1),
				Vector3(x0, cor[i * 4 + 3], z0 + 1),
			]
			var mask := 0
			var walls := []
			for k in 4:
				var nx: int = x + dirs[k].x
				var ny: int = y + dirs[k].y
				var m: Array = edge_mine[k]
				var a: Vector3 = p[m[0]]
				var b: Vector3 = p[m[1]]
				var ta := base
				var tb := base
				if nx >= 0 and ny >= 0 and nx < n and ny < n:
					var j := ny * n + nx
					var t: Array = edge_theirs[k]
					ta = cor[j * 4 + t[0]]
					tb = cor[j * 4 + t[1]]
				if a.y > ta + 0.001 or b.y > tb + 0.001:
					walls.append([a, b, minf(ta, a.y), minf(tb, b.y), wall_nrm[k]])
					if a.y - ta > 0.3 or b.y - tb > 0.3:
						mask |= 1 << k
			if bare[i] == 1:
				mask |= 16
			tc.a = mask / 32.0
			# One normal per cell from its corners: soft slopes get soft light bands.
			var ddx: float = ((p[1].y + p[2].y) - (p[0].y + p[3].y)) * 0.5
			var ddz: float = ((p[2].y + p[3].y) - (p[0].y + p[1].y)) * 0.5
			var nrm := Vector3(-ddx, 1.0, -ddz).normalized()
			var v := verts.size()
			verts.append_array(p)
			for j in 4:
				normals.append(nrm)
				colors.append(tc)
				uvs.append(uv)
			uv2s.append_array([Vector2(0, 0), Vector2(1, 0), Vector2(1, 1), Vector2(0, 1)])
			idx.append_array([v, v + 1, v + 2, v, v + 2, v + 3])
			sc.a = 1.0
			var soil_col := tc
			soil_col.a = 0.985
			for w in walls:
				var a: Vector3 = w[0]
				var b: Vector3 = w[1]
				var ba: float = w[2]
				var bb: float = w[3]
				# A skin of soil at the top of the wall, rock below it.
				var ma := maxf(a.y - SOIL_DEPTH, ba)
				var mb := maxf(b.y - SOIL_DEPTH, bb)
				for band in [[a.y, b.y, ma, mb, soil_col], [ma, mb, ba, bb, sc]]:
					if band[0] - band[2] < 0.001 and band[1] - band[3] < 0.001:
						continue
					v = verts.size()
					verts.append_array([Vector3(a.x, band[0], a.z), Vector3(b.x, band[1], b.z), Vector3(b.x, band[3], b.z), Vector3(a.x, band[2], a.z)])
					for j in 4:
						normals.append(w[4])
						colors.append(band[4])
						uvs.append(uv)
					uv2s.append_array([Vector2(0, band[0]), Vector2(1, band[1]), Vector2(1, band[3]), Vector2(0, band[2])])
					idx.append_array([v, v + 1, v + 2, v, v + 2, v + 3])

	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = verts
	arrays[Mesh.ARRAY_NORMAL] = normals
	arrays[Mesh.ARRAY_COLOR] = colors
	arrays[Mesh.ARRAY_TEX_UV] = uvs
	arrays[Mesh.ARRAY_TEX_UV2] = uv2s
	arrays[Mesh.ARRAY_INDEX] = idx
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)

	terrain_mat = ShaderMaterial.new()
	terrain_mat.shader = load("res://valley/terrain.gdshader")
	terrain_mat.set_shader_parameter("cells", float(n))
	terrain_mat.set_shader_parameter("debug_view", debug_view)
	var img := Image.create(n, n, false, Image.FORMAT_RGBA8)
	cell_tex = ImageTexture.create_from_image(img)
	terrain_mat.set_shader_parameter("cell_data", cell_tex)
	var mi := MeshInstance3D.new()
	mi.mesh = mesh
	mi.material_override = terrain_mat
	sub.add_child(mi)
	_build_stands()

	var top_h := 0.0
	for h in ground_h:
		top_h = maxf(top_h, h)
	rain.position = Vector3(0, top_h + 30.0, 0)
	rain.emission_box_extents = Vector3(half, 2.0, half)
	focus = Vector3(0, top_h * 0.3, 0)
	ready_built = true
	_frame_patch()
	zoom_i = 0
	_place_camera()


## One mesh per kind of standing plant, in units of one cell, standing on y = 0: a crown (and a
## trunk for trees). Low-poly on purpose; this is the plain view.
func _build_stands() -> void:
	view.set_ground(ground_h)
	# kind: [crown radius, crown height, crown centre, trunk height, crown colour, trunk colour]
	var kinds := {
		"shrub": [0.5, 0.55, 0.22, 0.0, Color(0.42, 0.45, 0.22), Color()],
		"oak": [0.75, 1.1, 1.35, 0.85, Color(0.17, 0.33, 0.15), Color(0.36, 0.27, 0.2)],
		"willow": [0.5, 1.7, 1.45, 0.65, Color(0.55, 0.68, 0.45), Color(0.5, 0.45, 0.38)],
		"acacia": [0.85, 0.35, 1.0, 0.85, Color(0.36, 0.42, 0.18), Color(0.3, 0.25, 0.21)],
		"fever_tree": [0.5, 1.1, 1.6, 1.1, Color(0.6, 0.68, 0.3), Color(0.74, 0.76, 0.38)],
	}
	for k in kinds:
		var spec: Array = kinds[k]
		var am := ArrayMesh.new()
		var crown := SphereMesh.new()
		crown.radius = spec[0]
		crown.height = spec[1]
		crown.radial_segments = 7
		crown.rings = 3
		var st := SurfaceTool.new()
		st.begin(Mesh.PRIMITIVE_TRIANGLES)
		st.append_from(crown, 0, Transform3D(Basis(), Vector3(0, spec[2], 0)))
		st.commit(am)
		am.surface_set_material(0, _plant_mat(spec[4]))
		if spec[3] > 0.0:
			var trunk := CylinderMesh.new()
			trunk.top_radius = 0.07
			trunk.bottom_radius = 0.1
			trunk.height = spec[3]
			trunk.radial_segments = 5
			trunk.rings = 0
			st = SurfaceTool.new()
			st.begin(Mesh.PRIMITIVE_TRIANGLES)
			st.append_from(trunk, 0, Transform3D(Basis(), Vector3(0, spec[3] * 0.5, 0)))
			st.commit(am)
			am.surface_set_material(1, _plant_mat(spec[5]))
		var mm := MultiMesh.new()
		mm.transform_format = MultiMesh.TRANSFORM_3D
		mm.use_colors = true
		mm.mesh = am
		var inst := MultiMeshInstance3D.new()
		inst.multimesh = mm
		sub.add_child(inst)
		stands[k] = mm


func _plant_mat(c: Color) -> ShaderMaterial:
	var m := ShaderMaterial.new()
	m.shader = load("res://valley/plant.gdshader")
	m.set_shader_parameter("albedo", c)
	return m


func _show_stands(d: int) -> void:
	var id: int = view.get_plants_id(d)
	if id == shown_plants:
		return
	shown_plants = id
	for k in stands:
		var buf: PackedFloat32Array = view.get_stands(d, k)
		var mm: MultiMesh = stands[k]
		mm.instance_count = 0
		mm.instance_count = buf.size() / 16
		if buf.size() > 0:
			mm.buffer = buf


func _build_hud() -> void:
	var pad := 14
	var panel := PanelContainer.new()
	panel.position = Vector2(pad, pad)
	panel.add_theme_stylebox_override("panel", _box())
	var vb := VBoxContainer.new()
	panel.add_child(vb)
	hud_date = Label.new()
	hud_date.text = "Building the valley..."
	hud_date.add_theme_font_size_override("font_size", 18)
	vb.add_child(hud_date)
	hud_weather = Label.new()
	vb.add_child(hud_weather)
	add_child(panel)

	var logp := PanelContainer.new()
	logp.add_theme_stylebox_override("panel", _box())
	logp.set_anchors_preset(Control.PRESET_TOP_RIGHT)
	logp.position = Vector2(-pad, pad)
	logp.grow_horizontal = Control.GROW_DIRECTION_BEGIN
	hud_log = Label.new()
	hud_log.custom_minimum_size = Vector2(330, 0)
	hud_log.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	hud_log.add_theme_font_size_override("font_size", 13)
	logp.add_child(hud_log)
	add_child(logp)

	var bar := PanelContainer.new()
	bar.add_theme_stylebox_override("panel", _box())
	bar.set_anchors_preset(Control.PRESET_BOTTOM_WIDE)
	bar.offset_left = pad
	bar.offset_right = -pad
	bar.offset_top = -56
	bar.offset_bottom = -pad
	var hb := HBoxContainer.new()
	hb.add_theme_constant_override("separation", 8)
	bar.add_child(hb)
	play_btn = Button.new()
	play_btn.text = "Pause"
	play_btn.custom_minimum_size = Vector2(70, 0)
	play_btn.pressed.connect(_toggle_play)
	hb.add_child(play_btn)
	for k in SPEEDS.size():
		var b := Button.new()
		b.text = SPEED_NAMES[k]
		b.toggle_mode = true
		b.pressed.connect(_set_speed.bind(k))
		hb.add_child(b)
		speed_btns.append(b)
	slider = HSlider.new()
	slider.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	slider.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	slider.step = 1.0
	slider.value_changed.connect(_on_slider)
	slider.drag_started.connect(func(): dragging_slider = true)
	slider.drag_ended.connect(func(_c): dragging_slider = false)
	hb.add_child(slider)
	live_btn = Button.new()
	live_btn.text = "Newest day"
	live_btn.pressed.connect(func(): follow_live = true; playing = true; _sync_buttons())
	hb.add_child(live_btn)
	add_child(bar)

	var keys := Label.new()
	keys.text = "Space play/pause · Q/E turn · wheel zoom · drag pan · 1-4 speed"
	keys.add_theme_font_size_override("font_size", 12)
	keys.modulate = Color(1, 1, 1, 0.75)
	keys.set_anchors_preset(Control.PRESET_BOTTOM_LEFT)
	keys.position = Vector2(pad + 6, -76)
	add_child(keys)
	_sync_buttons()


func _box() -> StyleBoxFlat:
	var s := StyleBoxFlat.new()
	s.bg_color = Color(0.13, 0.11, 0.10, 0.72)
	s.set_corner_radius_all(4)
	s.set_content_margin_all(8)
	return s


# ---------------------------------------------------------------------------------------------
# Fitting the low-res render to the window, and the camera


func _fit() -> void:
	if sub == null:
		return
	var win := get_viewport_rect().size
	var phys := Vector2(get_window().size)
	var dpi := phys.y / maxf(win.y, 1.0)
	var scale_px := maxi(1, roundi(phys.y / LOW_RES_HEIGHT))
	var low := Vector2i(ceili(phys.x / scale_px), ceili(phys.y / scale_px))
	sub.size = low
	screen.position = Vector2.ZERO
	screen.size = Vector2(low) * scale_px / dpi
	screen_mat.set_shader_parameter("low_res", Vector2(low))
	_frame_patch()
	_place_camera()


func _ppu() -> float:
	return ppu_glide if ppu_glide > 0.0 else float(stops[zoom_i])


func _pitch() -> float:
	return Framing.pitch_at(_ppu(), stops[0], stops[-1], PITCH_FAR, PITCH_NEAR)


## A zoom stop by its place on the old six-stop scale (0 widest, 5 closest).
func _zi(old: int) -> int:
	return roundi(old * (stops.size() - 1) / 5.0)


## Work out the zoom stops from the patch's size and relief and the low-res screen.
func _frame_patch() -> void:
	if ground_h.is_empty() or sub == null:
		return
	h_lo = INF
	h_hi = -INF
	for h in ground_h:
		h_lo = minf(h_lo, h)
		h_hi = maxf(h_hi, h)
	stops = Framing.stops(n * 0.5, h_hi - h_lo, Vector2(sub.size), 45.0, ZOOMS[-1], PITCH_FAR, EDGE_U)
	zoom_i = clampi(zoom_i, 0, stops.size() - 1)


func _place_camera() -> void:
	if cam == null or sub == null:
		return
	var ppu := _ppu()
	cam.size = sub.size.y / ppu
	var yaw := deg_to_rad(45.0 + 90.0 * yaw_step)
	var pitch := deg_to_rad(_pitch())
	if not ground_h.is_empty():
		focus = Framing.clamp_focus(focus, n * 0.5, h_lo, h_hi, Vector2(sub.size), ppu, 45.0 + 90.0 * yaw_step, _pitch(), EDGE_U)
	var back := Vector3(sin(yaw) * cos(pitch), sin(pitch), cos(yaw) * cos(pitch))
	var basis := Basis.looking_at(-back, Vector3.UP)
	# Snap the focus to whole low-res pixels across the screen, so the ground never shimmers.
	var right := basis.x
	var up := basis.y
	var tx := focus.dot(right)
	var ty := focus.dot(up)
	var snapped := focus + right * (snappedf(tx, 1.0 / ppu) - tx) + up * (snappedf(ty, 1.0 / ppu) - ty)
	var jitter := Vector3.ZERO
	if shake > 0.0:
		jitter = right * (randf() - 0.5) * shake * 2.0 + up * (randf() - 0.5) * shake
	cam.transform = Transform3D(basis, snapped + back * 300.0 + jitter)


func _unhandled_input(e: InputEvent) -> void:
	if e is InputEventMouseButton:
		var mb := e as InputEventMouseButton
		if mb.pressed and mb.button_index == MOUSE_BUTTON_WHEEL_UP:
			_zoom_by(maxf(mb.factor, 0.2))
		elif mb.pressed and mb.button_index == MOUSE_BUTTON_WHEEL_DOWN:
			_zoom_by(-maxf(mb.factor, 0.2))
		elif mb.button_index == MOUSE_BUTTON_LEFT or mb.button_index == MOUSE_BUTTON_RIGHT:
			dragging_view = mb.pressed
	elif e is InputEventMouseMotion and dragging_view:
		var mm := e as InputEventMouseMotion
		_pan(-mm.relative / (_ppu() * (Vector2(get_window().size).y / maxf(sub.size.y, 1) / (Vector2(get_window().size).y / get_viewport_rect().size.y))))
	elif e is InputEventMagnifyGesture:
		_zoom_by(((e as InputEventMagnifyGesture).factor - 1.0) * 6.0)
	elif e is InputEventPanGesture:
		var p := e as InputEventPanGesture
		_pan(p.delta * 4.0 / _ppu())
	elif e is InputEventKey and e.pressed and not e.echo:
		match e.keycode:
			KEY_SPACE:
				_toggle_play()
			KEY_Q:
				yaw_step = (yaw_step + 3) % 4
				_place_camera()
			KEY_E:
				yaw_step = (yaw_step + 1) % 4
				_place_camera()
			KEY_EQUAL, KEY_KP_ADD:
				_zoom(1)
			KEY_MINUS, KEY_KP_SUBTRACT:
				_zoom(-1)
			KEY_HOME:
				focus = Vector3(0, focus.y, 0)
				_place_camera()
			KEY_END:
				follow_live = true
			KEY_1, KEY_2, KEY_3, KEY_4:
				_set_speed(e.keycode - KEY_1)


## Wheel and pinch add up; a zoom stop moves once enough has gathered, and not too often, so a
## trackpad does not race through every stop at once (the same feel as the corner).
func _zoom_by(amount: float) -> void:
	zoom_acc += amount
	var now := Time.get_ticks_msec()
	if absf(zoom_acc) < 1.0 or now - zoom_last_ms < ZOOM_GAP_MS:
		return
	_zoom(1 if zoom_acc > 0.0 else -1)
	zoom_acc = 0.0
	zoom_last_ms = now


func _zoom(d: int) -> void:
	var from := _ppu()
	zoom_i = clampi(zoom_i + d, 0, stops.size() - 1)
	# Glide there: a quick ease between stops reads as a smooth zoom and settles on a clean stop.
	ppu_glide = from if capture_dir == "" else -1.0
	_place_camera()


func _glide(delta: float) -> void:
	if ppu_glide <= 0.0:
		return
	var to: float = stops[zoom_i]
	ppu_glide = lerpf(ppu_glide, to, 1.0 - exp(-ZOOM_RATE * delta))
	if absf(ppu_glide - to) < to * 0.004:
		ppu_glide = -1.0
	_place_camera()


## Move the focus by a screen-space amount in world units (x right, y down).
func _pan(d: Vector2) -> void:
	var yaw := deg_to_rad(45.0 + 90.0 * yaw_step)
	var right := Vector3(cos(yaw), 0, -sin(yaw))
	var fwd := Vector3(-sin(yaw), 0, -cos(yaw))
	var pitch_k := 1.0 / sin(deg_to_rad(_pitch()))
	focus += right * d.x - fwd * d.y * pitch_k
	var lim := n * 0.6
	focus.x = clampf(focus.x, -lim, lim)
	focus.z = clampf(focus.z, -lim, lim)
	_place_camera()


func _toggle_play() -> void:
	playing = not playing
	_sync_buttons()


func _set_speed(k: int) -> void:
	speed_i = clampi(k, 0, SPEEDS.size() - 1)
	playing = true
	_sync_buttons()


func _sync_buttons() -> void:
	if play_btn == null:
		return
	play_btn.text = "Pause" if playing else "Play"
	for k in speed_btns.size():
		speed_btns[k].button_pressed = k == speed_i


func _on_slider(v: float) -> void:
	if setting_slider:
		return
	view_day = v
	follow_live = false


# ---------------------------------------------------------------------------------------------
# Time


func _process(delta: float) -> void:
	if view == null:
		return
	if not ready_built:
		if view.is_ready():
			_build_terrain()
			if movie or capture_dir != "":
				_presimulate(360 * 3)
			if capture_dir != "":
				_capture.call_deferred()
		return
	world_time += delta
	_glide(delta)
	terrain_mat.set_shader_parameter("time_of_world", world_time)

	var recorded: int = view.get_days_recorded()
	var speed: float = SPEEDS[speed_i]
	if movie:
		view_day = minf(view_day + 6.0 * delta, recorded - 1)
	elif playing and not dragging_slider:
		view_day += speed * delta
		if follow_live or view_day > recorded - 1:
			# Keep the sim a couple of seconds ahead of what is shown.
			if recorded - view_day < speed * 2.0 + 2.0:
				view.request_days(int(speed * 3.0) + 5)
			view_day = minf(view_day, recorded - 1)
	view_day = clampf(view_day, 0.0, maxf(recorded - 1, 0))

	setting_slider = true
	slider.max_value = maxi(recorded - 1, 1)
	if not dragging_slider:
		slider.value = view_day
	setting_slider = false

	var d := int(view_day)
	if d != shown_day:
		var forward := d == shown_day + 1 or (d > shown_day and d - shown_day < 30)
		_show_day(d, forward)

	# Lightning, shake.
	flash = maxf(flash - delta * 4.0, 0.0)
	screen_mat.set_shader_parameter("flash", flash * 0.55)
	bolt_time -= delta
	bolt.visible = bolt_time > 0.0
	if shake > 0.0:
		shake = maxf(shake - delta * 0.8, 0.0)
		_place_camera()


func _presimulate(days: int) -> void:
	var t0 := Time.get_ticks_msec()
	while view.get_days_recorded() < days and Time.get_ticks_msec() - t0 < 120000:
		view.request_days(mini(400, days - view.get_days_recorded()))
		OS.delay_msec(20)


func _show_day(d: int, forward: bool) -> void:
	var frame: PackedByteArray = view.get_frame(d)
	if frame.size() != n * n * 4:
		return
	cell_tex.update(Image.create_from_data(n, n, false, Image.FORMAT_RGBA8, frame))
	_show_stands(d)
	var info: Dictionary = view.get_day(d)
	shown_day = d
	var month: int = info["month"]
	hud_date.text = "Year %d · %s %d" % [info["year"], info["month_name"], info["day_of_month"]]
	var bits := ["%.1f °C" % info["temperature"]]
	var rain_mm: float = info["rain"]
	bits.append("rain %.1f mm" % rain_mm if rain_mm > 0.05 else "dry (%d days)" % info["dry_days"])
	bits.append("wind %.0f m/s from %s" % [info["wind"], WIND_NAMES[int(info["wind_from"]) % 8]])
	var flags := []
	if info["storm"]:
		flags.append("storm")
	if info["drought"]:
		flags.append("drought")
	if int(info["burning"]) > 0:
		flags.append("%d cells burning" % info["burning"])
	if int(info["flood_cm"]) > 0:
		flags.append("flood water %d cm" % info["flood_cm"])
	hud_weather.text = "  ·  ".join(bits) + ("\n" + ", ".join(flags) if flags.size() > 0 else "")

	# Sun: higher and warmer in summer, low and paler in winter.
	var summer := 0.5 - 0.5 * cos((month + 0.5 - 0.5) / 12.0 * TAU)
	var elev := lerpf(24.0, 52.0, summer)
	sun.rotation_degrees = Vector3(-elev, -35.0 + 90.0 * yaw_step * 0.0, 0.0)
	var storm: bool = info["storm"]
	var wet := rain_mm > 0.5
	var energy := lerpf(1.05, 1.3, summer)
	if wet:
		energy *= 0.7
	if storm:
		energy *= 0.6
	sun.light_energy = energy
	sun.light_color = Color(1.0, lerpf(0.92, 0.94, summer), lerpf(0.84, 0.78, summer))
	env.background_color = Color(0.84, 0.78, 0.66).lerp(Color(0.55, 0.58, 0.62), 0.5 if storm else (0.25 if wet else 0.0))
	env.ambient_light_energy = 0.75 if not storm else 0.6

	# Rain: on when it rains, heavier in storms, slanted by the wind.
	var level := 0
	if rain_mm > 0.3:
		level = 1 if rain_mm < 5.0 else (2 if rain_mm < 20.0 and not storm else 3)
	if level > 0:
		var amount: int = [0, 300, 900, 2000][level]
		if rain.amount != amount:
			rain.amount = amount
	rain.emitting = level > 0
	var wf := float(int(info["wind_from"]) % 8) / 8.0 * TAU
	var wind_to := Vector3(-sin(wf), 0, cos(wf)) * float(info["wind"]) * 0.04
	rain.direction = (Vector3(0, -1, 0) + wind_to).normalized()

	var lightning: PackedInt32Array = info["lightning"]
	if lightning.size() > 0:
		_strike(lightning[0])
	if float(info["quake"]) > 0.0:
		shake = 1.5

	var events: PackedStringArray = info["events"]
	if forward:
		for t in events:
			log_lines.append("Y%d %s %d  %s" % [info["year"], info["month_name"], info["day_of_month"], t])
		while log_lines.size() > 9:
			log_lines.pop_front()
	else:
		log_lines.clear()
		for t in events:
			log_lines.append(t)
	hud_log.text = "\n".join(log_lines) if log_lines.size() > 0 else "Nothing has happened yet."


func _strike(cell: int) -> void:
	var x := cell % n
	var y := cell / n
	var h := ground_h[cell]
	var p := Vector3(x - n * 0.5 + 0.5, h, y - n * 0.5 + 0.5)
	bolt_mesh.clear_surfaces()
	bolt_mesh.surface_begin(Mesh.PRIMITIVE_LINES)
	var cur := p + Vector3(0, 45, 0)
	var rng := RandomNumberGenerator.new()
	rng.seed = cell
	for k in 9:
		var nxt := cur.lerp(p, 1.0 / (9 - k)) + Vector3(rng.randf_range(-1.5, 1.5), 0, rng.randf_range(-1.5, 1.5)) * (1.0 if k < 8 else 0.0)
		bolt_mesh.surface_add_vertex(cur)
		bolt_mesh.surface_add_vertex(nxt)
		cur = nxt
	bolt_mesh.surface_end()
	bolt_time = 0.15
	flash = 1.0


# ---------------------------------------------------------------------------------------------
# Stills for people who have not built it


func _capture() -> void:
	DirAccess.make_dir_recursive_absolute(capture_dir)
	var total: int = view.get_days_recorded()
	var picks := {}
	var best_fire := 0
	var best_flood := 0
	var greenest := -1.0
	var driest := 99999.0
	for d in total:
		var info: Dictionary = view.get_day(d)
		if int(info["burning"]) > best_fire:
			best_fire = int(info["burning"])
			picks["fire"] = d
		if int(info["flood_cm"]) > best_flood:
			best_flood = int(info["flood_cm"])
			picks["flood"] = d
		if info["storm"] and not picks.has("storm") and float(info["rain"]) > 10.0:
			picks["storm"] = d
		if info["drought"] and not picks.has("drought"):
			picks["drought"] = d + 40
	picks["spring"] = 360 + 3 * 30 + 10
	picks["summer"] = 360 + 7 * 30 + 15
	picks["autumn"] = 360 + 9 * 30 + 15
	picks["winter"] = 360 + 0 * 30 + 10
	print("capture picks: ", picks)
	playing = false
	var shots := [
		["01-spring", "spring", 1, 0],
		["02-summer", "summer", 1, 0],
		["03-autumn", "autumn", 1, 1],
		["04-winter", "winter", 1, 2],
		["05-storm", "storm", 2, 3],
		["06-fire", "fire", 3, 0],
		["07-flood", "flood", 3, 0],
		["08-drought", "drought", 1, 0],
		["09-close", "autumn", 3, 1],
	]
	for s in shots:
		if not picks.has(s[1]):
			continue
		view_day = clampf(picks[s[1]], 0, total - 1)
		zoom_i = _zi(s[2])
		yaw_step = s[3]
		follow_live = false
		focus = Vector3(0, focus.y, 0)
		if s[1] == "fire" or s[1] == "flood":
			focus = _focus_on(s[1], int(view_day))
		_place_camera()
		bolt_time = 0.0
		flash = 0.0
		shown_day = -1
		for k in 6:
			await get_tree().process_frame
		if s[1] == "storm":
			var info: Dictionary = view.get_day(int(view_day))
			var l: PackedInt32Array = info["lightning"]
			_strike(l[0] if l.size() > 0 else (n * n / 2 + n / 3))
			bolt_time = 10.0
			flash = 0.4
			for k in 2:
				await get_tree().process_frame
		var img := get_viewport().get_texture().get_image()
		img.save_png(capture_dir.path_join(s[0] + ".png"))
		print("saved ", s[0], " day ", int(view_day))
	get_tree().quit()


## Centre on where the fire or flood is.
func _focus_on(what: String, d: int) -> Vector3:
	var f: PackedByteArray = view.get_frame(d)
	var sx := 0.0
	var sy := 0.0
	var c := 0
	for i in n * n:
		var hit := false
		if what == "fire":
			hit = f[i * 4 + 2] == 255
		else:
			hit = f[i * 4 + 1] >= 112 and f[i * 4 + 1] < 128
		if hit:
			sx += i % n
			sy += i / n
			c += 1
	if c == 0:
		return Vector3(0, focus.y, 0)
	return Vector3(sx / c - n * 0.5, focus.y, sy / c - n * 0.5)
