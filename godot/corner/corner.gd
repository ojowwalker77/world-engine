extends Control
## The MVP opens on the southern shore of the Rift floor lake in Seed 85.
## The simulation supplies the land, water and plant stands. A 48 m patch
## draws detailed ledges, foliage, gravel and water over the wider map.
## Use --classic for the voxel renderer and --patch for the earlier world.
##
## Around the corner the rest of the land is drawn too, out to the map's edge (see `_build_far`):
## the sim's ground cell by cell, its water and its trees, plainer than the corner. The widest zoom
## stops at about 80 m across; pan off the corner and it is built again where the view stopped.
##
## Keys: Q/E turn, mouse wheel, pinch or +/- zoom (a quick glide between stops), drag or WASD to pan, G toggle the grade and blur,
## F toggle the frame-rate readout, [ and ] step a day (with shift, a month), N jump to the next
## weather event, T step an hour (with shift, back), V look at the fault scarp (and back), H show
## settings (land inputs with --land-tools). On a touch screen (touch.gd): drag, pinch to zoom,
## twist to turn, double tap for the next weather event, and nothing drawn over the land;
## quakes, strikes and floods are felt as vibration.
##
## Command line (after `--`): `--seed N`, `--day N`, `--capture DIR` saves stills and quits,
## `--bench SECONDS` pans the camera for that long with vsync off and prints frame times.
## `--hour H` looks at that hour of the day (local solar time; default two and a half hours
## before sunset), `--hours 6,18.5,..` with --capture also saves the corner at each of those hours.
## `--scarp` opens on the fault scarp, looking at its wall. `--ash-push N` / `--quake-push N` push
## the odds of ash falls and quakes as a card would (permille); `--after-event KEY` opens a few
## days (`--plus N`, default 3) after the first event of that key, e.g. `ash_fall`.
## `--zoom N` starts at zoom stop N (0 the widest, about 80 m across; pan to see the rest of the land).
## Herds walk in and out over the land's edges (see the sim's herds): `--find-herd zebra` (or
## `gazelle`, `any`) opens on the first corner with such a herd in it at the shown hour, from
## `--day` on; `--herd-push N` makes herds come N permille more often, as a card would.
## `--touch` adds the phone's touch controls on a computer (to try them, or in a test).

var CELLS := 12            ## corner side, in sim cells (4 m); a specimen uses a smaller block
const SUB := 16            ## fine columns per sim cell: 0.25 m columns
const LEDGE_MIN := 1.9     ## metres of fall per ledge, at least
const EXAG_MAX := 1.0      ## gentle relief is drawn up to this many times its true height (1: true to scale)
const DRAWN_MAX := 12.0    ## exaggeration stops once the corner's drawn relief reaches this, metres
const LEDGES_MAX := 6      ## steeper corners get taller ledges rather than more of them
const BLOCK := 4           ## ledge tiers are chosen on blocks of this many fine columns (1 m), then blended
const FALL_SLOPE := 0.25  ## the sim's ground must be this steep (rise over run) for the brook to fall
const BANK := 0.45         ## how far the brook bed sits below its banks
const WATER_DEPTH := 0.3   ## water surface above the bed
const STRIKE_EVERY := 4.0  ## a live strike shows again this often, seconds
const FLOOD_RISE_S := 3.0  ## live flood water takes this long to rise to its level
const VOX := 0.18          ## voxel size for trees, bushes and boulders, metres
const LOW_RES := Vector2i(640, 360)
const ZOOMS := [8.0, 12.0, 16.0, 22.0, 30.0, 44.0]  ## low-res pixels per metre
const PITCH_DEG := 38.0   ## specimens; the corner's pitch goes with the zoom (PITCH_FAR..PITCH_NEAR)
const PITCH_FAR := 56.0   ## the widest view looks down steeply, like a map
const PITCH_NEAR := 34.0  ## the closest leans over, so trunks and slopes stand up
const PPU_WIDEST := 8.0   ## low-res pixels per metre at the widest stop allowed: about 80 m across the screen
const PPU_NEAR := 44.0    ## low-res pixels per metre at the closest stop
const EDGE_M := 1.0       ## the view stops this far inside the block's cut edges, metres
const LENS_DEG := 15.0     ## the long lens the eye's height is worked out for (_eye_m)
const AIR_SCALE_KM := 1.2  ## how fast the haze in the air thins with height
const CLOUD_EYE_M := 900.0 ## the eye's height below which clouds are not drawn
## The most of the screen clouds may take: a full rain deck seen from above would hide the land,
## so it shows with gaps (the shadows still darken the ground under the whole deck).
const CLOUD_SHOWN := 0.35
const ZOOM_RATE := 14.0   ## how fast the view glides to a new zoom stop, per second
const Framing := preload("res://shared/framing.gd")
const SCARP_PITCH_DEG := 22.0  ## lower, so a scarp's wall faces the camera
const FAR_CHUNK := 32      ## the land around the corner is drawn in square pieces this many sim cells across, so off-screen pieces are skipped
const FAR_VOX := [3, 5, 8] ## trees away from the corner are built from voxels this many times larger: close in, at 4 px/m, and wider
const FAR_SHAPES := 3      ## shapes per kind of tree or bush away from the corner
const FAR_PLANT_CHUNK := 64  ## trees away from the corner are instanced in square pieces this many sim cells across
const RECENTRE_S := 0.35   ## after panning off the corner stops for this long, the corner is built again where the view is
const EDGE_BLUR := 2.5

const Painted := preload("res://corner/painted.gd")
const PAINT_MAT := "res://corner/painted.gdshader"

const MVP_SEED := 85
# Camera bookmark at the south end of the lake on the surveyed 136-cell map.
const LAKE_WINDOW := Vector2i(67, 105)

var view: Node
var painted := true
var seed := MVP_SEED
var day := 540
var capture_dir := ""
var clip_on := false  ## the clip is being saved: clouds drift in it, as they do live
var clip_frames := 0  ## with --capture: also save this many frames of the close view, 1/12 s apart
var bench_s := 0.0
var zoom_arg := -1  ## --zoom N: start at this zoom (0 widest, over the whole land; 3 the corner whole)
var bare := false  ## debug: ground only, no scatter
var soil_only := false  ## --soil: ground only, plants lifted off so the bare soil shows
## "rock:sandstone", "plant:oak"...: draw one element alone on a small plinth, with the same
## code that draws it in the corner, and nothing else from the world.
var specimen := ""
var feet_max := 30
var mound_m := 3.0  ## a rock specimen's height before drawing, metres
var moss := false   ## a rock specimen weathered as it stands in the world
var flat_plinth := false  ## a specimen on level ground: no ledges that are not its own
var env: Environment
## Land inputs passed to the sim (see ValleyView); missing ones keep the default patch's.
var land_inputs := {}
## Which land the sim starts from: "patch" or "rift_floor".
var land_name := "rift_floor"
var chan := PackedByteArray()          ## 1 where a stream bed runs, wet or dry
var scarp_beds: ImageTexture
var scarp_cover: ImageTexture
var scarp_vertices := PackedFloat32Array()
var rocky_s := PackedFloat32Array()   ## bare bedrock per sim cell (margin included); empty for specimens
var level_s := PackedFloat32Array()   ## water over ground per sim cell, metres; empty for specimens
var surf := PackedFloat32Array()      ## water surface per fine column, where the land's level puts one
const SkyLight := preload("res://corner/sky.gd")
const HerdShapes := preload("res://corner/herds.gd")
const STEP := 0.25                     ## soft ground is drawn in steps this tall (the voxel look)
var spring_cols := {}                  ## fine columns under a spring's pool or trickle: no grass
var marsh := PackedFloat32Array()
var rock_img: Image
var emerged := {}
var soil_img: Image
var soil_kind_img: Image  ## the sim's soil kind per cell, R = kind / 255
var ice_img: Image  ## ice on water per sim cell, R = cm / 100
var brine_img: Image  ## salt in the water per sim cell, R = sqrt(g/L / 300), G = 1 where it is soda
var wind_tex: ImageTexture  ## the sim's wind near the ground per cell, R = m/s
var wind_to := Vector2(1, 0)  ## the way today's wind blows, world xz
var leaves := {}  ## per kind: Vector2(share of leaves on, 1 while turning), from the sim
var ice_cm := 20.0  ## an ice specimen's thickness, cm
var reed_img: Image  ## reed cover per sim cell, R = share of the cell (sim's reed cover)
var snow_img: Image  ## snow lying per sim cell, R = mm of water / 255
var snow_mm := 40.0  ## a snow specimen's depth, mm of water
var shake_t := 0.0
var quake_mag := 55  ## a quake specimen's magnitude times ten (the sim's Quake.magnitude)
var flood_cm := 150  ## a flood specimen's rise over the stream, cm (the sim's flood_cm)
var burn_code := 255  ## a fire specimen's cell, in the sim's code: 255 burning, else days since it burned

var F := CELLS * SUB
var C := 4.0 / SUB
var L := CELLS * 4.0
var H := PackedFloat32Array()        ## top of each fine column (bed for water columns)
var wet := PackedByteArray()          ## 1 where the brook runs
var cover := PackedFloat32Array()
var green := PackedFloat32Array()
var bank_d := PackedFloat32Array()    ## distance from the bank for water columns, 0..1
var churn := PackedFloat32Array()
var falls: Array = []                 ## [position, normal] at the foot of each fall face
var window := Vector2i.ZERO
var EXAG := EXAG_MAX
var LEDGE := LEDGE_MIN
var uphill := Vector2.ZERO

var sub: SubViewport
var screen: TextureRect
var post: ShaderMaterial
var cam: Camera3D
var sun: DirectionalLight3D           ## the key light: the sun, or the moon at night
var hour := -1.0                      ## local solar time looked at; below 0: before sunset
var capture_hours := PackedFloat32Array()
var dust_rgb := Color(0.80, 0.68, 0.50)  ## the colour of the dust in the air, from the soil it came off
var haze_now := 0.0                   ## the sim's dust haze today, 0..1
var light := {}                       ## the light rig's answer for the shown moment
## The sim's clouds (corner/cloud.gdshader): a layer at the cloud base, seen once the eye stands
## above it, and the shadows it casts (cloud_shadow.gdshader).
var clouds: MeshInstance3D
var cloud_shadows: MeshInstance3D
var cloud_cover := 0.0                ## the sim's share of the sky under cloud today, 0..1
var cloud_base := 1500.0              ## the sim's cloud base above the valley floor today, m
var cloud_wind := Vector2.ZERO        ## where the wind carries the clouds, m/s across the ground (x, z)
var cloud_drift := Vector2.ZERO       ## metres carried so far
var air_tau := 0.0                    ## the air's haze per km near the ground (clear air plus the sim's dust)
var drift_mat: ShaderMaterial         ## today's drifting dust, lit with the rest
var yaw_deg := 45.0
var zoom_i := 3
## Pixels per metre at each zoom stop. Specimens keep ZOOMS; the corner works its stops out from
## its own size and relief (see shared/framing.gd), so the screen is always full of land.
var stops: Array = ZOOMS.duplicate()
var framed := false
var ppu_glide := -1.0               ## the zoom shown while gliding to stops[zoom_i]; -1 when there
var h_lo := 0.0                     ## lowest and highest ground in the block, metres
var h_hi := 0.0
var tilt_on := true
var frame_half := 0.0               ## half the side of what the zoom stops frame: the corner, or the whole land around it
var frame_c := Vector3.ZERO         ## its middle, in the corner's coordinates
var focus := Vector3.ZERO
var dragging := false
## Trackpad and wheel feel. pan_speed scales two-finger and drag panning; zoom steps need this
## much wheel or pinch before they move a level, and never faster than ZOOM_GAP_MS apart.
var pan_speed := 0.35
var zoom_need := 1.0
const ZOOM_GAP_MS := 160
var zoom_acc := 0.0
var zoom_last_ms := 0
var built := false
var corner_root: Node3D            ## everything the corner built for the shown day
var ground_lo := 0.0               ## the sim height the corner's ground is drawn up from (its lowest cell), metres
var map_n := 0                     ## sim cells per side of the whole land
var far_tris := 0
var land_relief := 0.0             ## the whole land's highest ground over its lowest, metres
var map_h := PackedFloat32Array()  ## the whole land's heights, metres, for the corner's cut edges
var far_lods: Array = []           ## [multimesh instance, its mesh at each grain in FAR_VOX] for the trees around the corner
var pan_idle := 0.0                ## seconds since the last pan, for moving the corner where the view went
var at_cell := Vector2i(-1, -1)    ## --at X,Z: show the corner whose north-west cell is this
var keep_window := false           ## stepping through days keeps the same corner and camera
var hud: Label                     ## the date, weather and what lies in this corner
var panel: PanelContainer          ## land inputs, to rebuild the land from them
var busy := false
## The day's weather events, played live in the corner (a capture holds them until its clip).
var events_on := false
var event_t := 0.0                 ## seconds since the day's events started playing
var live_bolt: Node3D              ## today's lightning bolt in this corner, if one landed here
var live_flash: OmniLight3D
var live_flood: Node3D             ## today's flood water, risen from below its level
var live_flood_rise := 0.0         ## how far it rises, metres as drawn
var live_flood_at := Vector3.ZERO  ## the middle of the flooded ground
var lake_material: ShaderMaterial
var outer_water: ShaderMaterial
var turf_material: ShaderMaterial
var root_shade := PackedByteArray()
var live_plants: Array = []        ## [plant node, spring stiffness] for every tree and bush drawn
var fps_label: Label
var ui_scale := 1.0                  ## screen points to pixels, for the text and controls
var stats := {}
var ruler := false                 ## --ruler: stand a 1.7 m figure and a banded pole by each kind
var measured := {}                 ## kind -> [[where, height m, width m], ..] of what was drawn
var ruler_at := {}                 ## kind -> where its ruler stands
var rng := RandomNumberGenerator.new()
var touch: Node                    ## touch controls (touch.gd), only where there is a touch screen
var force_touch := false           ## --touch: add the touch controls on a computer too, to try them
var strike_was := 0.0              ## where the live strike's flicker cycle stood last frame
var quake_buzz_t := 0.0            ## seconds until the next shake is felt in the hand
var scarp := false                 ## the window sits on the fault scarp and the camera faces its wall
var ash_push := 0
var quake_push := 0
var after_event := ""
var herd_push := 0                 ## --herd-push N: herds come this many permille more often (as a card would push)
var find_herd := ""                ## --find-herd SPECIES (or any): from the given day on, show the first corner with such a herd in it
var herd_root: Node3D              ## the herd animals drawn for the shown hour
var herd_meshes := {}              ## "species:pose" -> voxel mesh
var far_h := PackedFloat32Array()  ## the whole land's ground at cell corners, as drawn around the corner
var herd_marks: Array = []         ## per herd at the shown hour: [its middle in corner coordinates, species, count, doing]
var marks_layer: Control           ## a marker over each herd on screen, or at the screen's edge pointing to it
var herd_next := 0                 ## which herd B jumps to next
var after_plus := 3
var beds := PackedFloat32Array()   ## the sim's rock beds, 8 (base m, rock) pairs per cell
var bed_cols: Array = []           ## rock colour by rock index
var ash_img: Image                 ## volcanic ash lying per sim cell, R = mm / 255
var ash_sky := 0.0                 ## sunlight the ash in the air takes today, 0..1
const TEPHRA := Color(0.66, 0.64, 0.60)
const ROCK_KEYS := ["granite", "sandstone", "shale", "limestone", "basalt", "alluvium", "evaporite", "tuff"]


func _ready() -> void:
	var args := OS.get_cmdline_user_args()
	# Keep the patch and specimen tools reproducible outside the MVP.
	if args.has("--patch") or args.has("--specimen"):
		land_name = "patch"
		seed = 3
		painted = false
	for i in args.size():
		match args[i]:
			"--seed": seed = int(args[i + 1])
			"--rift-floor": land_name = "rift_floor"
			"--relief": land_inputs["relief_m"] = int(args[i + 1])
			"--rain": land_inputs["rain_mm"] = int(args[i + 1])
			"--latitude": land_inputs["latitude"] = int(args[i + 1])
			"--coast": land_inputs["coast_km"] = int(args[i + 1])
			"--upstream": land_inputs["upstream_ha"] = int(args[i + 1])
			"--erodibility": land_inputs["erodibility_pct"] = int(args[i + 1])
			"--day": day = int(args[i + 1])
			"--hour": hour = float(args[i + 1])
			"--hours":
				for h in args[i + 1].split(","):
					capture_hours.append(float(h))
			"--at":
				var xz: PackedStringArray = args[i + 1].split(",")
				at_cell = Vector2i(int(xz[0]), int(xz[1]))
			"--capture": capture_dir = args[i + 1]
			"--clip": clip_frames = int(args[i + 1])
			"--bench": bench_s = float(args[i + 1])
			"--zoom": zoom_arg = int(args[i + 1])
			"--painted": painted = true
			"--classic": painted = false
			"--bare": bare = true
			"--soil":
				bare = true
				soil_only = true
			"--specimen": specimen = args[i + 1]
			"--mound": mound_m = float(args[i + 1])
			"--moss": moss = true
			"--snow": snow_mm = float(args[i + 1])
			"--ice": ice_cm = float(args[i + 1])
			"--leafing": leaves["oak"] = Vector2(float(args[i + 1]), leaves.get("oak", Vector2.ZERO).y); leaves["willow"] = leaves["oak"]
			"--turning": leaves["oak"] = Vector2(leaves.get("oak", Vector2.ONE).x, 1.0); leaves["willow"] = leaves["oak"]
			"--burn": burn_code = int(args[i + 1])
			"--flood": flood_cm = int(args[i + 1])
			"--mag": quake_mag = int(args[i + 1])
			"--ruler": ruler = true
			"--touch": force_touch = true
			"--scarp": scarp = true
			"--ash-push": ash_push = int(args[i + 1])
			"--quake-push": quake_push = int(args[i + 1])
			"--after-event": after_event = args[i + 1]
			"--herd-push": herd_push = int(args[i + 1])
			"--find-herd": find_herd = args[i + 1]
			"--plus": after_plus = int(args[i + 1])
	if not ClassDB.class_exists("ValleyView"):
		var l := Label.new()
		l.text = "The world-engine library is not built yet.\n\nFrom the repo root run:\n  ./scripts/valley.sh\n\nthen open this project again."
		l.set_anchors_preset(Control.PRESET_CENTER)
		add_child(l)
		return
	# Let mouse drags fall through to _unhandled_input; the panel's own controls still take theirs.
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	view = ClassDB.instantiate("ValleyView")
	_load_plant_kinds()
	if specimen != "":
		CELLS = 4
		F = CELLS * SUB
		L = CELLS * 4.0
		feet_max = 6
		add_child(view)
		_build_render()
		get_viewport().size_changed.connect(_fit)
		_build_specimen.call_deferred()
		return
	view.set("seed", seed)
	view.set("land", land_name)
	view.set("ash_push", ash_push)
	view.set("quake_push", quake_push)
	view.set("herd_push", herd_push)
	for k in land_inputs:
		view.set(k, land_inputs[k])
	add_child(view)
	view.start_valley()
	view.want_day(day)
	_build_render()
	get_viewport().size_changed.connect(_fit)
	if capture_dir == "" and bench_s <= 0.0:
		_build_controls()
		if DisplayServer.is_touchscreen_available() or force_touch:
			touch = load("res://corner/touch.gd").new()
			touch.set("corner", self)
			add_child(touch)


func _process(delta: float) -> void:
	if view == null:
		return
	if not built and specimen != "":
		return
	if not built:
		# Wait for the land and the day to show, without holding up the frame: the sim works
		# them out on its own thread.
		if view.is_ready() and (after_event != "" or view.has_day(day + 1)):
			built = true
			_build_corner()
			if capture_dir != "":
				_capture.call_deferred()
			elif bench_s > 0.0:
				_bench.call_deferred()
		return
	_glide(delta)
	if cloud_shadows.visible and (capture_dir == "" or clip_on):
		cloud_drift += cloud_wind * delta
		var dm := Vector2(cloud_drift.x, cloud_drift.y)
		(clouds.material_override as ShaderMaterial).set_shader_parameter("drift", dm)
		(cloud_shadows.material_override as ShaderMaterial).set_shader_parameter("drift", dm)
	var mv := Vector2.ZERO
	if Input.is_key_pressed(KEY_A) or Input.is_key_pressed(KEY_LEFT): mv.x -= 1
	if Input.is_key_pressed(KEY_D) or Input.is_key_pressed(KEY_RIGHT): mv.x += 1
	if Input.is_key_pressed(KEY_W) or Input.is_key_pressed(KEY_UP): mv.y -= 1
	if Input.is_key_pressed(KEY_S) or Input.is_key_pressed(KEY_DOWN): mv.y += 1
	if mv != Vector2.ZERO:
		_pan(mv * delta * 12.0)
	if events_on:
		_play_live_events(delta)
	pan_idle += delta
	if pan_idle > RECENTRE_S and not busy and map_n > 0 and specimen == "" and capture_dir == "" and (absf(focus.x) > L * 0.4 or absf(focus.z) > L * 0.4):
		_recentre()
	_update_marks()
	if fps_label.visible:
		fps_label.text = "%d fps  ·  %.1f ms  ·  %dk triangles  ·  %d draw calls" % [
			Engine.get_frames_per_second(), 1000.0 / maxf(Engine.get_frames_per_second(), 1.0),
			Performance.get_monitor(Performance.RENDER_TOTAL_PRIMITIVES_IN_FRAME) / 1000,
			Performance.get_monitor(Performance.RENDER_TOTAL_DRAW_CALLS_IN_FRAME)]


# ---------------------------------------------------------------------------------------------
# Render setup


func _build_render() -> void:
	sub = SubViewport.new()
	sub.size = LOW_RES * 2 if painted else LOW_RES
	sub.msaa_3d = Viewport.MSAA_2X if painted else Viewport.MSAA_DISABLED
	sub.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	add_child(sub)

	screen = TextureRect.new()
	screen.texture = sub.get_texture()
	screen.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	screen.stretch_mode = TextureRect.STRETCH_SCALE
	screen.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	screen.mouse_filter = Control.MOUSE_FILTER_IGNORE
	post = ShaderMaterial.new()
	post.shader = load("res://corner/post.gdshader")
	post.set_shader_parameter("low_res", Vector2(sub.size))
	post.set_shader_parameter("blur_px", EDGE_BLUR)
	screen.material = post
	add_child(screen)

	env = Environment.new()
	env.background_mode = Environment.BG_COLOR
	env.background_color = Color(0.93, 0.80, 0.55)
	env.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	env.ambient_light_color = Color(0.53, 0.50, 0.77)
	env.ambient_light_energy = 0.60
	env.tonemap_mode = Environment.TONE_MAPPER_LINEAR
	var we := WorldEnvironment.new()
	we.environment = env
	sub.add_child(we)

	sun = DirectionalLight3D.new()
	sun.light_color = Color(1.0, 0.80, 0.54)
	sun.light_energy = 1.0
	sun.shadow_enabled = true
	sun.shadow_blur = 1.15
	sun.shadow_bias = 0.03
	sun.shadow_normal_bias = 1.0
	sun.directional_shadow_mode = DirectionalLight3D.SHADOW_ORTHOGONAL
	sun.directional_shadow_max_distance = 160.0
	sub.add_child(sun)
	RenderingServer.directional_soft_shadow_filter_set_quality(RenderingServer.SHADOW_QUALITY_SOFT_MEDIUM)

	cam = Camera3D.new()
	cam.projection = Camera3D.PROJECTION_ORTHOGONAL
	cam.near = 1.0
	cam.far = 600.0
	sub.add_child(cam)

	var sheet := PlaneMesh.new()
	sheet.size = Vector2.ONE
	clouds = MeshInstance3D.new()
	clouds.mesh = sheet
	clouds.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	clouds.material_override = _mat("res://corner/cloud.gdshader")
	clouds.visible = false
	sub.add_child(clouds)
	cloud_shadows = MeshInstance3D.new()
	cloud_shadows.mesh = sheet
	cloud_shadows.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_SHADOWS_ONLY
	cloud_shadows.material_override = _mat("res://corner/cloud_shadow.gdshader")
	cloud_shadows.visible = false
	sub.add_child(cloud_shadows)

	# Outlines: a full-screen quad drawn last, from the render's depth (corner/outline.gdshader).
	var quad := QuadMesh.new()
	var outline := MeshInstance3D.new()
	outline.mesh = quad
	outline.extra_cull_margin = 16384.0
	outline.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	var om := _mat("res://corner/outline.gdshader")
	om.render_priority = Material.RENDER_PRIORITY_MAX
	outline.material_override = om
	outline.position = Vector3(0, 0, -5)
	cam.add_child(outline)
	outline.visible = not painted

	fps_label = Label.new()
	fps_label.position = Vector2(16, 12)
	fps_label.add_theme_color_override("font_shadow_color", Color(0, 0, 0, 0.8))
	fps_label.visible = capture_dir == "" and specimen == "" and not painted
	add_child(fps_label)
	marks_layer = Control.new()
	marks_layer.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(marks_layer)
	_fit()


func _fit() -> void:
	if screen == null:
		return
	screen.position = Vector2.ZERO
	screen.size = get_viewport_rect().size


## Pixels per metre on screen now.
func _ppu() -> float:
	return ppu_glide if ppu_glide > 0.0 else float(stops[zoom_i])


## The pitch now, in degrees.
func _pitch() -> float:
	if scarp:
		return SCARP_PITCH_DEG
	if not framed:
		return PITCH_DEG
	return Framing.pitch_at(_ppu(), stops[0], stops[-1], PITCH_FAR, PITCH_NEAR)


## A zoom stop by its place on the old six-stop scale (0 widest, 5 closest).
## (The stop nearest that scale's pixels per metre: with the land around the corner, the stops
## reach much wider than the old scale did.)
func _zi(old: int) -> int:
	return _stop_near(ZOOMS[clampi(old, 0, ZOOMS.size() - 1)])


## The zoom stop nearest `ppu` pixels per metre.
func _stop_near(ppu: float) -> int:
	var best := 0
	for k in stops.size():
		if absf(log(float(stops[k]) / ppu)) < absf(log(float(stops[best]) / ppu)):
			best = k
	return best


## Work out the zoom stops from the block's size and relief.
func _frame_block() -> void:
	framed = specimen == ""
	if not framed:
		return
	h_lo = INF
	h_hi = -INF
	frame_half = L * 0.5
	frame_c = Vector3.ZERO
	if map_n > 0:
		# The land is drawn all around the corner: frame the whole land instead, so the widest
		# stop looks over all of it and panning reaches its edges.
		frame_half = map_n * 2.0
		frame_c = Vector3(-window.x * 4.0 - L * 0.5 + frame_half, 0.0, -window.y * 4.0 - L * 0.5 + frame_half)
		for h in map_h:
			h_lo = minf(h_lo, h - ground_lo)
			h_hi = maxf(h_hi, h - ground_lo)
	else:
		for h in H:
			h_lo = minf(h_lo, h)
			h_hi = maxf(h_hi, h)
	# The scarp view looks across a wall taller than the block is wide, so it keeps the fixed
	# stops instead of framing the block to fill the screen.
	stops = ZOOMS.duplicate() if scarp else Framing.stops(frame_half, h_hi - h_lo, Vector2(LOW_RES), yaw_deg, PPU_NEAR, PITCH_FAR, EDGE_M)
	# Never wider than PPU_WIDEST: past it the land turns into a flat sheet with its detail
	# under a pixel, so the view stops while the corner's detail still holds up.
	var kept: Array = stops.filter(func(k): return k >= PPU_WIDEST * 0.999)
	stops = kept if not kept.is_empty() else [stops[-1]]
	# The widest stop sits at PPU_WIDEST itself (in place of a stop just past it).
	if not scarp and stops[0] > PPU_WIDEST * 1.05:
		if stops[0] < PPU_WIDEST * 1.25:
			stops[0] = PPU_WIDEST
		else:
			stops.push_front(PPU_WIDEST)
	zoom_i = clampi(zoom_i, 0, stops.size() - 1)
	print("corner: zoom stops ", stops)


func _place_camera() -> void:
	var ppu := _ppu()
	cam.size = LOW_RES.y / ppu
	var yaw := deg_to_rad(yaw_deg)
	var pitch := deg_to_rad(_pitch())
	if framed and not scarp:
		focus = Framing.clamp_focus(focus - frame_c, frame_half, h_lo, h_hi, Vector2(LOW_RES), ppu, yaw_deg, _pitch(), EDGE_M) + frame_c
		# Tilt-shift: the wider the view, the narrower the sharp band, so the far view reads
		# as a miniature.
		var t := inverse_lerp(float(stops[0]), float(stops[-1]), ppu) if stops.size() > 1 else 1.0
		post.set_shader_parameter("blur_px", lerpf(3.4, EDGE_BLUR, t) if tilt_on else 0.0)
		post.set_shader_parameter("focus_band", lerpf(0.15, 0.2, t))
	var back := Vector3(sin(yaw) * cos(pitch), sin(pitch), cos(yaw) * cos(pitch))
	var basis := Basis.looking_at(-back, Vector3.UP)
	# Snap the focus to whole low-res pixels across the screen, so edges never crawl when panning.
	var tx := focus.dot(basis.x)
	var ty := focus.dot(basis.y)
	var snapped := focus + basis.x * (snappedf(tx, 1.0 / ppu) - tx) + basis.y * (snappedf(ty, 1.0 / ppu) - ty)
	# Trees around the corner: coarser voxels once a voxel would be under a pixel anyway, and
	# their shadows only close in, where a tree's shadow is more than a pixel or two.
	var wide := ppu < 8.0
	var grain := 0 if not wide else (1 if ppu >= 4.0 else 2)
	for lod in far_lods:
		var mmi: MultiMeshInstance3D = lod[0]
		var want: Mesh = lod[1][grain]
		if mmi.multimesh.mesh != want:
			mmi.multimesh.mesh = want
			mmi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_ON if grain == 0 else GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	# Close in, the camera stands 70 m back (plus the land's relief, so hills in front of the
	# focus stay past the near plane); zoomed out over the land it stands back further still.
	var stand := cam.size * 1.2 + 200.0 if wide else 70.0 + land_relief
	var sky_k := _sky_at(ppu)
	if sky_k > 0.0:
		# The camera is orthographic, so standing further back changes nothing on screen; it
		# only has to stand above the clouds to see them.
		stand = maxf(stand, (cloud_base + 400.0) / maxf(sin(pitch), 0.2))
	cam.far = stand * 2.0 + cam.size * 2.0 if wide else 600.0 + land_relief * 2.0
	sun.directional_shadow_max_distance = stand + cam.size if wide else stand + 90.0
	cam.transform = Transform3D(basis, snapped + back * stand)
	_place_clouds(sky_k, snapped, back, ppu)
	# Shaders keep their patterns at least a pixel wide (corner/pixel.gdshaderinc).
	RenderingServer.global_shader_parameter_set("px_m", 1.0 / ppu)
	if specimen != "":
		# A specimen has no calendar. Keep its original display light.
		sun.rotation_degrees = Vector3(-32.0, yaw_deg - 65.0, 0.0)


## Light the corner for the shown day and hour: sun or moon, sky, clouds, dust and the grade,
## all from the sim's day (see SkyLight). Cheap: no rebuild, so hours can be stepped live.
func _relight() -> void:
	var date: Dictionary = view.get_day(day)
	var h: float = hour if hour >= 0.0 else SkyLight.sunset_hour(date) - 2.5
	# Ash in the air: the sim says how much sunlight it takes.
	ash_sky = float(date.get("ash_sky", 0.0))
	light = SkyLight.at(date, h, haze_now, dust_rgb, ash_sky)
	_light_clouds(date)
	light["hour"] = h
	var dir: Vector3 = light.key_dir
	sun.basis = Basis.looking_at(-dir, Vector3.UP if absf(dir.y) < 0.999 else Vector3.FORWARD)
	sun.light_color = light.key_colour
	sun.light_energy = light.key_energy * (1.10 if painted else 1.0)
	sun.visible = light.key_energy > 0.005
	sun.shadow_blur = light.shadow_blur * (1.6 if painted else 1.0)
	sun.shadow_opacity = light.shadow_opacity * (0.83 if painted else 1.0)
	env.ambient_light_color = light.sky_colour
	env.ambient_light_energy = light.sky_energy * (1.15 if painted else 1.0)
	env.background_color = light.horizon
	if painted:
		# The lake reflects the same sky and key light as the banks, even
		# when stepping the hour without rebuilding the terrain.
		var daylight := smoothstep(-8.0, 16.0, light.elevation)
		var dark := 1.0 - smoothstep(-10.0, 0.0, light.elevation)
		post.set_shader_parameter("night_adaptation", dark * (1.0 - 0.65 * float(light.key_energy)))
		var intensity := lerpf(0.22, 0.75, daylight) + 0.25 * float(light.key_energy)
		var colour: Color = light.key_colour
		var sky: Color = light.horizon
		for mat in [lake_material, outer_water]:
			if mat != null:
				mat.set_shader_parameter("light_k", intensity)
				mat.set_shader_parameter("sky_tint", Vector3(sky.r, sky.g, sky.b))
				mat.set_shader_parameter("glint_tint", Vector3(colour.r, colour.g, colour.b))
				mat.set_shader_parameter("glint_energy", light.key_energy)
	var g: Dictionary = light.grade
	post.set_shader_parameter("lut", SkyLight.lut(g))
	post.set_shader_parameter("has_lut", true)
	var kc: Color = light.key_colour
	post.set_shader_parameter("glow_colour", Vector3(kc.r, kc.g * 0.92, kc.b * 0.8))
	var hz: Color = light.horizon
	post.set_shader_parameter("air_colour", Vector3(hz.r, hz.g, hz.b))
	var dc: Color = light.haze_colour
	post.set_shader_parameter("dust_colour", Vector3(dc.r, dc.g, dc.b))
	if drift_mat != null:
		drift_mat.set_shader_parameter("dust_colour", dc)
	stats["light"] = {"hour": snappedf(h, 0.01), "sun_elevation": snappedf(light.elevation, 0.1),
		"moon_elevation": snappedf(light.moon_elevation, 0.1), "moon_lit": snappedf(light.moon_lit, 0.01),
		"cloud": snappedf(light.cloud, 0.01), "sky_cloud": snappedf(cloud_cover, 0.01), "cloud_base_m": int(cloud_base), "storm": light.storm, "haze": snappedf(haze_now, 0.001), "ash": snappedf(ash_sky, 0.01)}
	print("corner: light ", stats["light"])
	_update_hud()


func _step_hour(d: float) -> void:
	if not built or specimen != "":
		return
	var date: Dictionary = view.get_day(day)
	var h: float = hour if hour >= 0.0 else SkyLight.sunset_hour(date) - 2.5
	hour = fposmod(roundf(h + d), 24.0)
	_relight()
	_build_herds()


func _unhandled_input(e: InputEvent) -> void:
	# Mouse events made up from touches: touch.gd reads the touches themselves.
	if touch != null and e is InputEventMouse and e.device == InputEvent.DEVICE_ID_EMULATION:
		return
	if e is InputEventMouseButton:
		var mb := e as InputEventMouseButton
		if mb.pressed and mb.button_index == MOUSE_BUTTON_WHEEL_UP:
			_zoom_by(maxf(mb.factor, 0.2))
		elif mb.pressed and mb.button_index == MOUSE_BUTTON_WHEEL_DOWN:
			_zoom_by(-maxf(mb.factor, 0.2))
		elif mb.button_index == MOUSE_BUTTON_LEFT or mb.button_index == MOUSE_BUTTON_RIGHT or mb.button_index == MOUSE_BUTTON_MIDDLE:
			dragging = mb.pressed
	elif e is InputEventMouseMotion and (dragging or (e as InputEventMouseMotion).button_mask != 0):
		# The ground follows the pointer, one to one.
		var k: float = _ppu() * get_viewport_rect().size.y / LOW_RES.y
		_pan(-(e as InputEventMouseMotion).relative / k)
	elif e is InputEventMagnifyGesture:
		_zoom_by(((e as InputEventMagnifyGesture).factor - 1.0) * 6.0)
	elif e is InputEventPanGesture:
		_pan((e as InputEventPanGesture).delta * 4.0 * pan_speed / _ppu())
	elif e is InputEventKey and e.pressed and not e.echo:
		match e.keycode:
			KEY_Q:
				yaw_deg -= 90.0
				_place_camera()
			KEY_E:
				yaw_deg += 90.0
				_place_camera()
			KEY_EQUAL, KEY_KP_ADD:
				_zoom(1)
			KEY_MINUS, KEY_KP_SUBTRACT:
				_zoom(-1)
			KEY_G:
				var on: bool = post.get_shader_parameter("grade")
				post.set_shader_parameter("grade", not on)
				post.set_shader_parameter("blur_px", 0.0 if on else EDGE_BLUR)
				tilt_on = not on
				_place_camera()
			KEY_F:
				fps_label.visible = not fps_label.visible
				_update_hud()
			KEY_BRACKETRIGHT, KEY_PERIOD:
				_go_to_day(day + (30 if e.shift_pressed else 1))
			KEY_BRACKETLEFT, KEY_COMMA:
				_go_to_day(day - (30 if e.shift_pressed else 1))
			KEY_B:
				_go_to_herd()
			KEY_N:
				_next_event()
			KEY_T:
				_step_hour(-1.0 if e.shift_pressed else 1.0)
			KEY_V:
				if not busy and built and specimen == "":
					scarp = not scarp
					_rebuild_corner(false)
			KEY_H, KEY_TAB:
				if panel != null:
					panel.visible = not panel.visible


## Wheel and pinch add up; a zoom level moves once enough has gathered, and not too often.
func _zoom_by(amount: float) -> void:
	zoom_acc += amount
	var now := Time.get_ticks_msec()
	if absf(zoom_acc) < zoom_need or now - zoom_last_ms < ZOOM_GAP_MS:
		return
	_zoom(1 if zoom_acc > 0.0 else -1)
	zoom_acc = 0.0
	zoom_last_ms = now


func _zoom(d: int) -> void:
	var from := _ppu()
	zoom_i = clampi(zoom_i + d, 0, stops.size() - 1)
	# Glide there: a quick ease between stops reads as a smooth zoom and settles on a clean stop.
	ppu_glide = from if framed and capture_dir == "" else -1.0
	_place_camera()


func _glide(delta: float) -> void:
	if ppu_glide <= 0.0:
		return
	var to: float = stops[zoom_i]
	ppu_glide = lerpf(ppu_glide, to, 1.0 - exp(-ZOOM_RATE * delta))
	if absf(ppu_glide - to) < to * 0.004:
		ppu_glide = -1.0
	_place_camera()


## Move the focus by a screen-space amount in metres (x right, y down).
func _pan(d: Vector2) -> void:
	var yaw := deg_to_rad(yaw_deg)
	var right := Vector3(cos(yaw), 0, -sin(yaw))
	var fwd := Vector3(-sin(yaw), 0, -cos(yaw))
	focus += right * d.x - fwd * d.y / sin(deg_to_rad(_pitch()))
	if map_n > 0 and specimen == "":
		# Anywhere over the land (the framing keeps the map's edges off screen); off the
		# corner, the corner follows once panning stops.
		pan_idle = 0.0
	else:
		focus.x = clampf(focus.x, -L * 0.6, L * 0.6)
		focus.z = clampf(focus.z, -L * 0.6, L * 0.6)
	_place_camera()


# ---------------------------------------------------------------------------------------------
# Reading the sim and choosing the corner


func _mvp_land(n: int) -> bool:
	return seed == MVP_SEED and land_name == "rift_floor" and n == 136 and land_inputs.is_empty()


func _build_corner() -> void:
	var t0 := Time.get_ticks_msec()
	if after_event != "":
		# Run the sim on until the event first happens (up to 60 years), then a few days on.
		var found := -1
		while found < 0 and view.get_days_recorded() < 360 * 60 and Time.get_ticks_msec() - t0 < 600000:
			view.request_days(400)
			OS.delay_msec(20)
			found = view.find_event(after_event, 0)
		if found >= 0:
			day = found + after_plus
			print("corner: first ", after_event, " on day ", found)
		else:
			print("corner: no ", after_event, " in 60 years")
		after_event = ""
	# One day past the shown one: a day's herds are known in full once the next has begun.
	while view.get_days_recorded() <= day + 1 and Time.get_ticks_msec() - t0 < 120000:
		view.request_days(mini(400, day + 2 - view.get_days_recorded()))
		OS.delay_msec(10)
	if find_herd != "" and specimen == "":
		_find_herd(t0)
	var t_sim := Time.get_ticks_msec() - t0
	var n: int = view.get_size()
	var heights: PackedFloat32Array = view.get_heights()
	var frame: PackedByteArray = view.get_frame(day)
	view.set_ground(heights)
	var stands := {}
	for kind in STAND_KINDS:
		stands[kind] = _stand_cover(n, kind)
	var outcrop: PackedByteArray = view.get_outcrops()
	var springs: PackedByteArray = view.get_springs()
	print("corner: springs on the map ", springs.count(1), ", bare rock cells ", outcrop.count(1))

	var trees := PackedFloat32Array()
	trees.resize(n * n)
	for kind in TREE_KINDS:
		var f: PackedFloat32Array = stands[kind]
		for i in n * n:
			trees[i] += f[i]
	beds = view.get_beds()
	var colours: Dictionary = view.get_rock_colours()
	bed_cols = []
	for k in ROCK_KEYS:
		bed_cols.append(colours.get(k, Color.GRAY))
	if at_cell.x >= 0:
		window = at_cell
	elif not keep_window and not scarp and _mvp_land(n):
		window = LAKE_WINDOW
	elif not keep_window:
		window = _choose_scarp_window(n, heights) if scarp else _choose_window(n, heights, frame, trees, springs)
	print("corner: cells ", window, " to ", window + Vector2i(CELLS, CELLS), ", day ", day, " ", view.get_day(day).get("month_name"))

	# Sample the sim fields over the window, one sim cell of margin for the fine grid's blending.
	var hs := _sample(n, func(i): return heights[i])
	var ws := _sample(n, func(i): return 1.0 if frame[i * 4 + 1] >= 128 else 0.0)
	# Stream beds, wet or dry this month (salt flats excluded), and marsh.
	var bs := _sample(n, func(i): var w: int = frame[i * 4 + 1]; return 1.0 if (w >= 128 or (w >= 16 and w < 48)) else 0.0)
	var ms := _sample(n, func(i): return 1.0 if frame[i * 4 + 1] == 48 else 0.0)
	rock_img = _colour_image(n, view.get_side_colors())
	soil_img = _colour_image(n, view.get_top_colors())
	soil_kind_img = _soil_kind_image(n, view.get_soil_kinds())
	var snow_cells: PackedByteArray = view.get_snow(day)
	var m := CELLS + 2
	snow_img = Image.create(m, m, false, Image.FORMAT_RGB8)
	for z in m:
		for x in m:
			var si := clampi(window.y - 1 + z, 0, n - 1) * n + clampi(window.x - 1 + x, 0, n - 1)
			var v := snow_cells[si] / 255.0 if si < snow_cells.size() else 0.0
			# G: a salt flat (the sim's salt water class).
			var salt := 1.0 if frame[si * 4 + 1] == 80 else 0.0
			# B: fire, the frame's own code (255 burning, else days since it burned).
			snow_img.set_pixel(x, z, Color(v, salt, frame[si * 4 + 2] / 255.0))
	var ash_cells: PackedByteArray = view.get_ash(day)
	ash_img = Image.create(m, m, false, Image.FORMAT_RGB8)
	for z in m:
		for x in m:
			var ai := clampi(window.y - 1 + z, 0, n - 1) * n + clampi(window.x - 1 + x, 0, n - 1)
			ash_img.set_pixel(x, z, Color(ash_cells[ai] / 255.0 if ai < ash_cells.size() else 0.0, 0, 0))
	leaves = view.get_leaves(day)
	var ice_cells: PackedByteArray = view.get_ice(day)
	ice_img = Image.create(m, m, false, Image.FORMAT_RGB8)
	for z in m:
		for x in m:
			var ii := clampi(window.y - 1 + z, 0, n - 1) * n + clampi(window.x - 1 + x, 0, n - 1)
			ice_img.set_pixel(x, z, Color(minf(ice_cells[ii] / 100.0, 1.0) if ii < ice_cells.size() else 0.0, 0, 0))
	var salt_cells: PackedFloat32Array = view.get_salinity(day)
	brine_img = Image.create(m, m, false, Image.FORMAT_RGB8)
	for z in m:
		for x in m:
			var bi := clampi(window.y - 1 + z, 0, n - 1) * n + clampi(window.x - 1 + x, 0, n - 1)
			var g: float = salt_cells[bi] if bi < salt_cells.size() else 0.0
			brine_img.set_pixel(x, z, Color(sqrt(minf(absf(g) / 300.0, 1.0)), 1.0 if g < 0.0 else 0.0, 0))
	var wind_cells: PackedFloat32Array = view.get_wind(day)
	var wind_img := Image.create(m, m, false, Image.FORMAT_RF)
	for z in m:
		for x in m:
			var wi := clampi(window.y - 1 + z, 0, n - 1) * n + clampi(window.x - 1 + x, 0, n - 1)
			wind_img.set_pixel(x, z, Color(wind_cells[wi] if wi < wind_cells.size() else 0.0, 0, 0))
	wind_tex = ImageTexture.create_from_image(wind_img)
	# Compass steps toward where the wind comes from (0 north, y south); it blows the other way.
	var from_step := [Vector2(0, -1), Vector2(1, -1), Vector2(1, 0), Vector2(1, 1), Vector2(0, 1), Vector2(-1, 1), Vector2(-1, 0), Vector2(-1, -1)]
	wind_to = -(from_step[int(view.get_day(day).get("wind_from", 6)) % 8] as Vector2).normalized()
	var reed_cells: PackedByteArray = view.get_reed(day)
	var reed_age: PackedByteArray = view.get_age(day, "reed")
	var grass_age: PackedByteArray = view.get_age(day, "grass")
	reed_img = Image.create(m, m, false, Image.FORMAT_RGB8)
	for z in m:
		for x in m:
			var ri := clampi(window.y - 1 + z, 0, n - 1) * n + clampi(window.x - 1 + x, 0, n - 1)
			# R: the share of the cell reeds hold; G: their stand's mean age, years / 255;
			# B: the grass's mean age, years / 255.
			reed_img.set_pixel(x, z, Color(reed_cells[ri] / 255.0 if ri < reed_cells.size() else 0.0, reed_age[ri] / 255.0 if ri < reed_age.size() else 0.0, grass_age[ri] / 255.0 if ri < grass_age.size() else 0.0))
	var cs := _sample(n, func(i): return frame[i * 4] / 255.0)
	var gs := _sample(n, func(i): return frame[i * 4 + 3] / 255.0)
	rocky_s = _sample(n, func(i): return float(outcrop[i]))
	var levels: PackedFloat32Array = view.get_water_level(day)
	level_s = _sample(n, func(i): return levels[i] if i < levels.size() else 0.0)
	map_n = n if specimen == "" else 0
	map_h = heights
	var lo_all := 1e9
	var hi_all := -1e9
	for v in heights:
		lo_all = minf(lo_all, v)
		hi_all = maxf(hi_all, v)
	land_relief = hi_all - lo_all
	var t1 := Time.get_ticks_msec()
	_make_fine_grid(hs, ws, cs, gs, bs, ms)
	scarp_cover = null
	if not scarp_vertices.is_empty():
		scarp_cover = ImageTexture.create_from_image(Image.create_from_data(n, n, false, Image.FORMAT_RGBA8, frame))
	var t2 := Time.get_ticks_msec()

	# On a quake day the whole corner is a body the ground's shaking moves, stones rolling off it.
	var root: Node3D = AnimatableBody3D.new() if float(view.get_day(day).get("quake", 0.0)) > 0.0 else Node3D.new()
	sub.add_child(root)
	corner_root = root
	root_shade.clear()
	_build_ground(root)
	var current: PackedByteArray = view.get_current(day)
	var speeds := _sample(n, func(i): return current[i] / 255.0)
	# On standing water the frame encodes pond depth in steps of four cm.
	var depths := _sample(n, func(i):
		return maxf(0.0, (frame[i * 4 + 1] - 128) * 0.04) if current[i] == 0 else 0.0)
	_build_water(root, hs, speeds, depths)
	var t3 := Time.get_ticks_msec()
	rng.seed = seed * 7919 + window.x * 131 + window.y
	if not soil_only:
		_build_trees(root, n, stands)
		if painted and wet.has(1):
			_reflect_trees()
	_build_boulders(root, n, outcrop)
	_build_springs(root, n, springs)
	if not bare:
		_build_scatter(root, cs, _sample(n, func(i): return float(outcrop[i])))
	_build_live_events(root, n, frame)
	_build_dust(root, n, wind_cells)
	var t_far := Time.get_ticks_msec()
	_build_far(root, n, heights, frame, levels, snow_cells, stands)
	if painted and not bare and not soil_only:
		_meadow_fringe(root, frame, outcrop, snow_cells, grass_age, wind_cells)
	t_far = Time.get_ticks_msec() - t_far
	_relight()
	_build_herds()
	_report_sizes()
	if ruler:
		_build_rulers(root)
	var t4 := Time.get_ticks_msec()
	print("corner: sim %d ms, fields %d ms, ground+water %d ms, plants+scatter %d ms (land around it %d ms)" % [t_sim, t2 - t1, t3 - t2, t4 - t3 - t_far, t_far])
	# What emerged, map-wide and in this corner, for labelling stills.
	var rock_names := ["granite", "sandstone", "shale", "limestone", "basalt", "alluvium", "evaporite", "tuff"]
	var rocks: PackedByteArray = view.get_rocks()
	var here := {}
	var water_here := {"open": 0, "dry_bed": 0, "marsh": 0, "salt": 0, "spring": 0}
	for z in CELLS:
		for x in CELLS:
			var i := (window.y + z) * n + window.x + x
			var r: String = rock_names[rocks[i]]
			if springs.size() > i and springs[i] == 1: water_here["spring"] += 1
			here[r] = here.get(r, 0.0) + 1.0 / (CELLS * CELLS)
			var w: int = frame[i * 4 + 1]
			if w >= 128: water_here["open"] += 1
			elif w == 80: water_here["salt"] += 1
			elif w == 112: water_here["flooded"] = water_here.get("flooded", 0) + 1
			elif w == 48: water_here["marsh"] += 1
			elif w >= 16: water_here["dry_bed"] += 1
	var cov := 0.0
	for z in CELLS:
		for x in CELLS:
			cov += frame[((window.y + z) * n + window.x + x) * 4] / 255.0
	emerged = {
		"inputs": land_inputs, "seed": seed, "day": day,
		"map": view.get_summary(), "corner_rock": here, "corner_water_cells": water_here,
		"corner_ground_cover": cov / (CELLS * CELLS), "drawn": stats.duplicate(),
	}
	print("corner: ", stats)
	print("corner emerged: ", JSON.stringify(emerged))

	_update_hud()
	if capture_dir == "":
		_start_events()
	_frame_block()
	if keep_window:
		_place_camera()
		return
	# Look up the slope: the camera stands downhill, so ledge faces turn toward it.
	var a := rad_to_deg(atan2(uphill.x, uphill.y))
	if scarp:
		# Square on to the wall: the camera stands on the low block and faces the high one.
		yaw_deg = a + 180.0
		# Aim at the upper part of the wall, where the bare rock stands, a little toward the high
		# block: the talus at its foot is ground like any other.
		if painted:
			zoom_i = _zi(2)
		var up2 := uphill * L * 0.12
		focus = Vector3(up2.x, float(stats.get("corner_relief_m", 0.0)) * EXAG * 0.62, up2.y)
		_place_camera()
		return
	yaw_deg = 45.0 + 90.0 * round((a + 180.0 - 45.0) / 90.0)
	focus = _water_centre()
	if map_n > 0:
		# With land all around: look at the corner's middle, leaning toward its water, from
		# the quarter turn no hill hides.
		focus = focus * 0.35 + Vector3(0, _height_at(Vector3.ZERO), 0) * 0.65
		if _mvp_land(n) and window == LAKE_WINDOW:
			yaw_deg = 260.0 if painted else 225.0
			if painted:
				# Keep some meadow in front of the lake as the water recedes.
				var water := _water_centre()
				focus -= Vector3(water.x, 0, water.z) * 0.19
		yaw_deg = _clear_yaw(yaw_deg)
	_frame_block()
	# Open on the corner whole, over the water if there is some (on a lone block, its widest
	# view); zoom out from there over the land.
	zoom_i = _zi(3 if painted else 0)
	if zoom_arg >= 0:
		zoom_i = clampi(zoom_arg, 0, stops.size() - 1)
	_place_camera()


## Per-cell cover of a kind of scrub or tree on the chosen day, 0..1, from the stand buffer.
func _stand_cover(n: int, kind: String) -> PackedFloat32Array:
	var out := PackedFloat32Array()
	out.resize(n * n)
	var s: PackedFloat32Array = view.get_stands(day, kind)
	for q in s.size() / 16:
		var x := int(round(s[q * 16 + 3] + n * 0.5 - 0.5))
		var z := int(round(s[q * 16 + 11] + n * 0.5 - 0.5))
		if x >= 0 and x < n and z >= 0 and z < n:
			# The buffer's scale is sqrt(cover) times a little variety; undo the root.
			out[z * n + x] = clampf(s[q * 16 + 5] * s[q * 16 + 5], 0.0, 1.0)
	return out


## The window with the most fall along the brook: it must hold some open water but not be all
## water, so the corner shows a brook crossing ledges rather than a pond.
func _choose_window(n: int, h: PackedFloat32Array, f: PackedByteArray, trees: PackedFloat32Array, springs := PackedByteArray()) -> Vector2i:
	var best := Vector2i(n / 2 - CELLS / 2, n / 2 - CELLS / 2)
	var best_score := -1e9
	# If no window holds a stream (a dry land), fall back to the one with the most fall.
	var fallback := best
	var fallback_score := -1e9
	# On a big land, try every few cells: the corner only needs a good spot, not the best one.
	var stride := maxi(1, n / 64)
	for z0 in range(1, n - CELLS - 1, stride):
		for x0 in range(1, n - CELLS - 1, stride):
			var wat := 0
			var canopy := 0.0
			var lo := 1e9
			var hi := -1e9
			for z in range(z0, z0 + CELLS):
				for x in range(x0, x0 + CELLS):
					var i := z * n + x
					var wc: int = f[i * 4 + 1]
					if wc >= 128 or (wc >= 16 and wc < 48):
						wat += 1
					lo = minf(lo, h[i])
					hi = maxf(hi, h[i])
					canopy += trees[i]
			# The brook should run through the middle, not along an edge.
			var mid := 0
			var wells := 0
			for z in range(z0 + 3, z0 + CELLS - 3):
				for x in range(x0 + 3, x0 + CELLS - 3):
					if springs.size() > z * n + x and springs[z * n + x] == 1:
						wells += 1
					var wm: int = f[(z * n + x) * 4 + 1]
					if wm >= 128 or (wm >= 16 and wm < 48):
						mid += 1
			if hi - lo > fallback_score:
				fallback_score = hi - lo
				fallback = Vector2i(x0, z0)
			if wat < 8 or wat > CELLS * CELLS * 2 / 3 or mid < 4:
				continue
			# Most fall (up to a few ledges' worth: past that it is a gorge the land around hides),
			# but open ground with a few trees reads better than closed wood, and near the middle
			# of a big land there is land to look at on every side.
			var off := Vector2(x0 + CELLS / 2 - n / 2, z0 + CELLS / 2 - n / 2).length() / n
			var score := minf(hi - lo, 14.0) - 10.0 * canopy / (CELLS * CELLS) - 12.0 * off
			# A brook through land, not the shore of a lake filling the corner.
			score -= 40.0 * maxf(0.0, float(wat) / (CELLS * CELLS) - 0.2)
			# Where the land has springs, show one: they are rare.
			score += 20.0 * mini(wells, 1)
			if score > best_score:
				best_score = score
				best = Vector2i(x0, z0)
	return best if best_score > -1e9 else fallback


## The window on the fault where its scarp stands tallest: fault cells through the middle, the
## most fall across it.
func _choose_scarp_window(n: int, h: PackedFloat32Array) -> Vector2i:
	var faults: PackedByteArray = view.get_faults()
	var best := Vector2i(n / 2 - CELLS / 2, n / 2 - CELLS / 2)
	var best_score := -1e9
	for z0 in range(1, n - CELLS - 1):
		for x0 in range(1, n - CELLS - 1):
			var mid := 0
			for z in range(z0 + 3, z0 + CELLS - 3):
				for x in range(x0 + 3, x0 + CELLS - 3):
					if faults.size() > z * n + x and faults[z * n + x] == 1:
						mid += 1
			if mid < 3:
				continue
			var lo := 1e9
			var hi := -1e9
			for z in range(z0, z0 + CELLS):
				for x in range(x0, x0 + CELLS):
					lo = minf(lo, h[z * n + x])
					hi = maxf(hi, h[z * n + x])
			if hi - lo > best_score:
				best_score = hi - lo
				best = Vector2i(x0, z0)
	return best


## The rock beds a face from drawn height `top` down to `foot` crosses at `p`, as
## [upper, lower, colour, rock index] bands, top down. Without the sim's beds (a specimen) the face
## is one band of the rock image's colour.
func _bands(p: Vector3, top: float, foot: float) -> Array:
	var rc := _img_at(rock_img, p)
	if beds.is_empty() or specimen != "":
		return [[top, foot, rc, -1]]
	var n: int = view.get_size()
	var cx := clampi(window.x + int(floor((p.x + L * 0.5) / 4.0)), 0, n - 1)
	var cz := clampi(window.y + int(floor((p.z + L * 0.5) / 4.0)), 0, n - 1)
	var base := (cz * n + cx) * 16
	var out := []
	var upper := top
	for k in 8:
		var bed_foot := (beds[base + k * 2] - ground_lo) * EXAG
		var rock := int(beds[base + k * 2 + 1])
		if bed_foot >= upper:
			continue
		var lower := maxf(bed_foot, foot)
		out.append([upper, lower, bed_cols[rock], rock])
		upper = lower
		if upper <= foot:
			break
	if out.is_empty():
		out.append([top, foot, rc, -1])
	return out


## A field over the window plus one cell of margin, (CELLS + 2)^2 values, clamped at the map edge.
func _sample(n: int, get: Callable) -> PackedFloat32Array:
	var out := PackedFloat32Array()
	var m := CELLS + 2
	out.resize(m * m)
	for z in m:
		for x in m:
			var sx := clampi(window.x - 1 + x, 0, n - 1)
			var sz := clampi(window.y - 1 + z, 0, n - 1)
			out[z * m + x] = get.call(sz * n + sx)
	return out


## Bilinear read of a margin field at fine column (fx, fz).
func _bilerp(f: PackedFloat32Array, fx: float, fz: float) -> float:
	var m := CELLS + 2
	# Fine column centre in sim-cell units, where cell centres sit on whole numbers + 0.5.
	var u := (fx + 0.5) / SUB + 1.0 - 0.5
	var v := (fz + 0.5) / SUB + 1.0 - 0.5
	var x0 := clampi(int(floor(u)), 0, m - 2)
	var z0 := clampi(int(floor(v)), 0, m - 2)
	var tx := clampf(u - x0, 0.0, 1.0)
	var tz := clampf(v - z0, 0.0, 1.0)
	var a := lerpf(f[z0 * m + x0], f[z0 * m + x0 + 1], tx)
	var b := lerpf(f[(z0 + 1) * m + x0], f[(z0 + 1) * m + x0 + 1], tx)
	return lerpf(a, b, tz)


# ---------------------------------------------------------------------------------------------
# The fine grid: ledges, the brook, pools under the falls


## The window's colours (plus margin) as a small image, one texel per sim cell.
## The sim's soil kind per cell over the window (R = kind / 255), for the ground's grain.
func _soil_kind_image(n: int, kinds: PackedByteArray) -> Image:
	var m := CELLS + 2
	var img := Image.create(m, m, false, Image.FORMAT_R8)
	for z in m:
		for x in m:
			var i := clampi(window.y - 1 + z, 0, n - 1) * n + clampi(window.x - 1 + x, 0, n - 1)
			img.set_pixel(x, z, Color(kinds[i] / 255.0 if i < kinds.size() else 1.0 / 255.0, 0, 0))
	return img


func _colour_image(n: int, rgb: PackedByteArray) -> Image:
	var m := CELLS + 2
	var img := Image.create(m, m, false, Image.FORMAT_RGB8)
	for z in m:
		for x in m:
			var i := clampi(window.y - 1 + z, 0, n - 1) * n + clampi(window.x - 1 + x, 0, n - 1)
			img.set_pixel(x, z, Color8(rgb[i * 3], rgb[i * 3 + 1], rgb[i * 3 + 2]))
	return img


## Snow lying at a world position, mm of water.
func _burn_at(p: Vector3) -> int:
	return roundi(_img_at(snow_img, p).b * 255.0) if snow_img != null else 0


func _snow_at(p: Vector3) -> float:
	return _img_at(snow_img, p).r * 255.0 if snow_img != null else 0.0


## The sim's colour at a world position (bilinear over cells).
## The value of the sim cell that holds `p`, no blending with its neighbours.
func _cell_at(img: Image, p: Vector3) -> Color:
	var x := clampi(int(floor((p.x + L * 0.5) / 4.0)) + 1, 0, img.get_width() - 1)
	var z := clampi(int(floor((p.z + L * 0.5) / 4.0)) + 1, 0, img.get_height() - 1)
	return img.get_pixel(x, z)


func _img_at(img: Image, p: Vector3) -> Color:
	var u := (p.x + L * 0.5) / 4.0 + 1.0 - 0.5
	var v := (p.z + L * 0.5) / 4.0 + 1.0 - 0.5
	var x0 := clampi(int(floor(u)), 0, CELLS)
	var z0 := clampi(int(floor(v)), 0, CELLS)
	var tx := clampf(u - x0, 0.0, 1.0)
	var tz := clampf(v - z0, 0.0, 1.0)
	var a := img.get_pixel(x0, z0).lerp(img.get_pixel(x0 + 1, z0), tx)
	var b := img.get_pixel(x0, z0 + 1).lerp(img.get_pixel(x0 + 1, z0 + 1), tx)
	return a.lerp(b, tz)


func _make_fine_grid(hs: PackedFloat32Array, ws: PackedFloat32Array, cs: PackedFloat32Array, gs: PackedFloat32Array, bs: PackedFloat32Array, ms: PackedFloat32Array) -> void:
	var noise := FastNoiseLite.new()
	noise.seed = seed
	noise.frequency = 0.06
	noise.fractal_octaves = 3
	var lo := 1e9
	var hi := -1e9
	for v in hs:
		lo = minf(lo, v)
		hi = maxf(hi, v)
	# Gentle ground is drawn taller so its ledges read; steep ground is drawn true to height,
	# with ledges as tall as it takes to keep their number small.
	var relief := hi - lo
	ground_lo = lo
	EXAG = clampf(DRAWN_MAX / maxf(relief, 0.1), 1.0, EXAG_MAX)
	LEDGE = maxf(LEDGE_MIN, relief * EXAG / (LEDGES_MAX * (2.0 if painted else 1.0)))
	stats["corner_relief_m"] = snappedf(relief, 0.1)
	stats["drawn_x"] = snappedf(EXAG, 0.01)
	stats["ledge_m"] = snappedf(LEDGE, 0.01)
	var raw := PackedFloat32Array()
	var tier := PackedInt32Array()
	raw.resize(F * F)
	tier.resize(F * F)
	wet.resize(F * F)
	chan.resize(F * F)
	marsh.resize(F * F)
	cover.resize(F * F)
	green.resize(F * F)
	var gx := 0.0
	var gz := 0.0
	for z in F:
		for x in F:
			var i := z * F + x
			var p := _pos(x, z)
			var h := (_bilerp(hs, x, z) - lo) * EXAG
			# The sim's cells are 4 m; inside one, ground has small rises and dips of its own,
			# so shores and slopes don't come out as straight lines between cell centres.
			if not level_s.is_empty():
				# Keep sub-cell texture from lifting the lake bed out of the water.
				var amplitude := 0.45
				if painted:
					amplitude *= 1.0 - smoothstep(0.12, 0.92, _bilerp(ws, x, z))
				h += noise.get_noise_2d(p.x * 4.0 + 13.0, p.z * 4.0) * amplitude
			raw[i] = h
			var wn := noise.get_noise_2d(p.x * 2.3 + 40.0, p.z * 2.3) * 0.22
			wet[i] = 1 if _bilerp(ws, x, z) + wn > 0.42 else 0
			chan[i] = 1 if _bilerp(bs, x, z) + wn > 0.42 else 0
			marsh[i] = clampf(_bilerp(ms, x, z) * 1.5 + wn, 0.0, 1.0)
			cover[i] = clampf(_bilerp(cs, x, z) + noise.get_noise_2d(p.x * 3.0, p.z * 3.0 + 9.0) * 0.25, 0.0, 1.0)
			green[i] = clampf(_bilerp(gs, x, z), 0.0, 1.0)
			if x > 0:
				gx += raw[i] - raw[i - 1]
			if z > 0:
				gz += raw[i] - raw[i - F]
	uphill = Vector2(gx, gz).normalized()
	# Ledges: heights stepped on a grid of BLOCK x BLOCK columns, so faces run in courses of
	# whole blocks instead of zig-zagging column by column. Ledge lines wander with
	# the noise so they are not contour-straight, and two passes of a majority filter clear lone
	# pillars and pits.
	var nb := F / BLOCK
	var bt := PackedInt32Array()
	bt.resize(nb * nb)
	for bz in nb:
		for bx in nb:
			var cx := bx * BLOCK + BLOCK / 2
			var cz := bz * BLOCK + BLOCK / 2
			var bp := _pos(cx, cz)
			var bh := (_bilerp(hs, cx, cz) - lo) * EXAG
			# A plant's plinth stays flat: no ledges that are not the plant's.
			var wander := 0.0 if flat_plinth else noise.get_noise_2d(bp.x, bp.z) * 1.2
			bt[bz * nb + bx] = int(floor((bh + wander) / LEDGE))
	for _pass in 2:
		var nt := bt.duplicate()
		for bz in range(1, nb - 1):
			for bx in range(1, nb - 1):
				var counts := {}
				for dz in [-1, 0, 1]:
					for dx in [-1, 0, 1]:
						var t := bt[(bz + dz) * nb + bx + dx]
						counts[t] = counts.get(t, 0) + 1
				var best := bt[bz * nb + bx]
				for t in counts:
					if counts[t] > counts.get(best, 0):
						best = t
				nt[bz * nb + bx] = best
		bt = nt
	# Each column's tier is blended from the block tiers around it, so a ledge's outline runs in
	# soft curves and cut corners between block centres instead of square steps.
	for z in F:
		for x in F:
			var fx := clampf((x + 0.5) / BLOCK - 0.5, 0.0, nb - 1.0)
			var fz := clampf((z + 0.5) / BLOCK - 0.5, 0.0, nb - 1.0)
			var x0 := mini(int(fx), nb - 2)
			var z0 := mini(int(fz), nb - 2)
			var tx := fx - x0
			var tz := fz - z0
			var t := lerpf(lerpf(bt[z0 * nb + x0], bt[z0 * nb + x0 + 1], tx), lerpf(bt[(z0 + 1) * nb + x0], bt[(z0 + 1) * nb + x0 + 1], tx), tz)
			tier[z * F + x] = roundi(t)
	# Thin specks of water go; the brook keeps its body.
	var nw := wet.duplicate()
	for z in range(1, F - 1):
		for x in range(1, F - 1):
			var s := 0
			for dz in [-1, 0, 1]:
				for dx in [-1, 0, 1]:
					s += wet[(z + dz) * F + x + dx]
			nw[z * F + x] = 1 if s >= 5 else 0
	wet = nw
	var nc := chan.duplicate()
	for z in range(1, F - 1):
		for x in range(1, F - 1):
			var s := 0
			for dz in [-1, 0, 1]:
				for dx in [-1, 0, 1]:
					s += chan[(z + dz) * F + x + dx]
			nc[z * F + x] = 1 if s >= 5 or wet[z * F + x] == 1 else 0
	chan = nc

	H.resize(F * F)
	for i in F * F:
		H[i] = tier[i] * LEDGE
		if chan[i] == 0:
			continue
		# A stream bed follows the sim's own smooth fall, not the drawn ledges: it runs a full
		# ledge below the smooth height, so it is never above the ground of the ledge it is on
		# and cuts a notch through each ledge it crosses instead of spilling over it. Only where
		# the sim's ground itself is steep does the bed keep the ledge's step, and fall.
		var x := i % F
		var z := i / F
		var ddx := raw[z * F + mini(x + 2, F - 1)] - raw[z * F + maxi(x - 2, 0)]
		var ddz := raw[mini(z + 2, F - 1) * F + x] - raw[maxi(z - 2, 0) * F + x]
		var true_slope := Vector2(ddx, ddz).length() / (4.0 * C) / EXAG
		var ground := tier[i] * LEDGE
		var bed := ground if true_slope > FALL_SLOPE else minf(raw[i] - LEDGE, ground)
		H[i] = bed - BANK

	# Falls: where the brook steps down a ledge, widen it into a plunge pool below.
	var feet: Array[Vector2i] = []
	for z in range(1, F - 1):
		for x in range(1, F - 1):
			var i := z * F + x
			if wet[i] == 0:
				continue
			for d in [Vector2i(1, 0), Vector2i(-1, 0), Vector2i(0, 1), Vector2i(0, -1)]:
				var j: int = (z + d.y) * F + x + d.x
				if wet[j] == 1 and H[j] < H[i] - 0.5:
					feet.append(Vector2i(x + d.x, z + d.y))
	var pool_r := int(1.6 / C)
	for f in feet:
		var top := tier[f.y * F + f.x]
		for dz in range(-pool_r, pool_r + 1):
			for dx in range(-pool_r, pool_r + 1):
				var x: int = f.x + dx
				var z: int = f.y + dz
				if x < 1 or z < 1 or x >= F - 1 or z >= F - 1:
					continue
				var j := z * F + x
				if wet[j] == 1 or absf(raw[j] - raw[f.y * F + f.x]) > LEDGE * 0.5:
					continue
				var r := sqrt(dx * dx + dz * dz) / pool_r
				if r + noise.get_noise_2d(x * 3.1, z * 3.1) * 0.3 < 0.85:
					wet[j] = 1
					H[j] = H[f.y * F + f.x]
	if not level_s.is_empty():
		feet = _ground_and_water_from_levels(raw, tier, lo, hs)
	scarp_vertices.clear()
	scarp_beds = null
	var has_beds := map_n > 0 and beds.size() == map_n * map_n * 16
	if painted and has_beds and relief > DRAWN_MAX and not wet.has(1) and not chan.has(1) and not rocky_s.is_empty():
		_scarp_surface(hs, raw, noise)
	# Distance from the bank and churn below falls, for the water's colour.
	bank_d.resize(F * F)
	churn.resize(F * F)
	var dist := PackedInt32Array()
	dist.resize(F * F)
	var q: Array[int] = []
	for i in F * F:
		dist[i] = 0 if wet[i] == 0 else 999
		if wet[i] == 0:
			q.append(i)
	var head := 0
	while head < q.size():
		var i: int = q[head]
		head += 1
		var x := i % F
		var z := i / F
		for d in [Vector2i(1, 0), Vector2i(-1, 0), Vector2i(0, 1), Vector2i(0, -1)]:
			var nx: int = x + d.x
			var nz: int = z + d.y
			if nx < 0 or nz < 0 or nx >= F or nz >= F:
				continue
			var j := nz * F + nx
			if dist[j] > dist[i] + 1:
				dist[j] = dist[i] + 1
				q.append(j)
	for i in F * F:
		bank_d[i] = clampf((dist[i] - 1) / 7.0, 0.0, 1.0)
	for f in feet:
		for dz in range(-pool_r, pool_r + 1):
			for dx in range(-pool_r, pool_r + 1):
				var x: int = f.x + dx
				var z: int = f.y + dz
				if x < 0 or z < 0 or x >= F or z >= F:
					continue
				var r := sqrt(dx * dx + dz * dz) / pool_r
				churn[z * F + x] = maxf(churn[z * F + x], clampf(1.0 - r, 0.0, 1.0))
	stats["falls"] = feet.size()


## The water's surface over fine column i: the land's level where there is one, else the old
## fixed depth over the bed (specimens).
func _surface(i: int) -> float:
	return surf[i] if not surf.is_empty() else H[i] + WATER_DEPTH


func _pos(x: int, z: int) -> Vector3:
	return Vector3((x + 0.5) * C - L * 0.5, 0.0, (z + 0.5) * C - L * 0.5)


## The middle of the brook (falls count extra), where the camera looks first.
func _water_centre() -> Vector3:
	var s := Vector3.ZERO
	var k := 0.0
	for z in F:
		for x in F:
			var i := z * F + x
			if wet[i] == 1:
				var w := 1.0 + churn[i] * 4.0
				s += (_pos(x, z) + Vector3(0, H[i], 0)) * w
				k += w
	return s / k if k > 0.0 else Vector3.ZERO


func _height_at(p: Vector3) -> float:
	var x := clampi(int((p.x + L * 0.5) / C), 0, F - 1)
	var z := clampi(int((p.z + L * 0.5) / C), 0, F - 1)
	if not scarp_vertices.is_empty():
		var u := clampf((p.x + L * 0.5) / C - x, 0.0, 1.0)
		var v := clampf((p.z + L * 0.5) / C - z, 0.0, 1.0)
		var stride := F + 1
		var i := z * stride + x
		# Barycentric weights on either side of the a-c diagonal.
		var side := i + (1 if u > v else stride)
		return (scarp_vertices[i] * (1.0 - maxf(u, v))
			+ scarp_vertices[side] * absf(u - v)
			+ scarp_vertices[i + stride + 1] * minf(u, v))
	return H[z * F + x]


func _chan_at(p: Vector3) -> bool:
	var x := clampi(int((p.x + L * 0.5) / C), 0, F - 1)
	var z := clampi(int((p.z + L * 0.5) / C), 0, F - 1)
	return chan[z * F + x] == 1


func _wet_at(p: Vector3) -> bool:
	var x := clampi(int((p.x + L * 0.5) / C), 0, F - 1)
	var z := clampi(int((p.z + L * 0.5) / C), 0, F - 1)
	return wet[z * F + x] == 1


# ---------------------------------------------------------------------------------------------
# The land around the corner


## Everything outside the corner, out to the map's edge: the sim's ground cell by cell as 4 m
## columns at their true height, drawn with the corner's own ground shader so grass, soil, salt,
## snow and fire read the same; open water as flat sheets at the sim's level; trees and bushes
## where the sim has them, built like the corner's but from coarser voxels. Cut into square
## pieces so the renderer skips what is off screen. The corner's own cells are left as a hole
## its detailed ground fills.
func _build_far(root: Node3D, n: int, heights: PackedFloat32Array, frame: PackedByteArray, levels: PackedFloat32Array, snow_cells: PackedByteArray, stands: Dictionary) -> void:
	var far := Node3D.new()
	far.name = "far"
	far_lods = []
	root.add_child(far)
	far_tris = 0
	# Corner-local position of the map's north-west corner.
	var ox := -window.x * 4.0 - L * 0.5
	var oz := -window.y * 4.0 - L * 0.5
	var hole := Rect2i(window, Vector2i(CELLS, CELLS))
	var lowest := 1e9
	for v in heights:
		lowest = minf(lowest, v)
	var base := minf(lowest - ground_lo, 0.0) - LEDGE * 2.0
	var top_rgb: PackedByteArray = view.get_top_colors()
	var side_rgb: PackedByteArray = view.get_side_colors()
	var kinds: PackedByteArray = view.get_soil_kinds()
	# Whole-map images for the ground shader, one texel per sim cell.
	var soil_full := Image.create_from_data(n, n, false, Image.FORMAT_RGB8, top_rgb)
	var kind_full := Image.create(n, n, false, Image.FORMAT_R8)
	var snow_full := Image.create(n, n, false, Image.FORMAT_RGB8)
	for i in n * n:
		kind_full.set_pixel(i % n, i / n, Color(kinds[i] / 255.0 if i < kinds.size() else 0.0, 0, 0))
		var sv := snow_cells[i] / 255.0 if i < snow_cells.size() else 0.0
		snow_full.set_pixel(i % n, i / n, Color(sv, 1.0 if frame[i * 4 + 1] == 80 else 0.0, frame[i * 4 + 2] / 255.0))
	var gm := _mat("res://corner/ground.gdshader")
	_bind_scarp(gm)
	gm.set_shader_parameter("soil_tex", ImageTexture.create_from_image(soil_full))
	gm.set_shader_parameter("soil_kind_tex", ImageTexture.create_from_image(kind_full))
	gm.set_shader_parameter("snow_tex", ImageTexture.create_from_image(snow_full))
	var ash_cells: PackedByteArray = view.get_ash(day)
	var ash_full := Image.create(n, n, false, Image.FORMAT_RGB8)
	for i in mini(n * n, ash_cells.size()):
		ash_full.set_pixel(i % n, i / n, Color(ash_cells[i] / 255.0, 0, 0))
	gm.set_shader_parameter("ash_tex", ImageTexture.create_from_image(ash_full))
	gm.set_shader_parameter("origin", Vector2(ox, oz))
	gm.set_shader_parameter("span", n * 4.0)
	gm.set_shader_parameter("drought", 1.0 if bool(view.get_day(day).get("drought", false)) else 0.0)
	var wm := _mat("res://corner/water.gdshader")
	outer_water = wm
	# Each cell's ground, as drawn, from where the corner's ground starts.
	var top := PackedFloat32Array()
	top.resize(n * n)
	for i in n * n:
		top[i] = heights[i] - ground_lo
	# A shared water vertex is the mean surface of the wet cells around it.
	# The shader follows the same interpolated wet fraction as the close bank.
	var shore := painted and levels.size() == n * n
	gm.set_shader_parameter("outer_bank", shore)
	var lake := PackedFloat32Array()
	var lake_weight := PackedFloat32Array()
	if shore:
		lake.resize((n + 1) * (n + 1))
		lake_weight.resize(lake.size())
		for i in n * n:
			if frame[i * 4 + 1] < 128 or levels[i] <= 0.0:
				continue
			var vertex := (i / n) * (n + 1) + i % n
			for j in [vertex, vertex + 1, vertex + n + 1, vertex + n + 2]:
				lake[j] += top[i] + levels[i]
				lake_weight[j] += 0.25
		for i in lake.size():
			if lake_weight[i] > 0.0:
				lake[i] /= lake_weight[i] * 4.0
		wm.set_shader_parameter("outer_bank", true)
	# Heights at cell corners, the mean of the cells meeting there, so slopes run smooth from
	# cell to cell (as the corner's soft ground does) instead of stepping in 4 m columns.
	var m := n + 1
	var corner_h := PackedFloat32Array()
	corner_h.resize(m * m)
	for vz in m:
		for vx in m:
			var sum := 0.0
			var k := 0
			for dz in [-1, 0]:
				for dx in [-1, 0]:
					var cx: int = vx + dx
					var cz: int = vz + dz
					if cx >= 0 and cz >= 0 and cx < n and cz < n:
						sum += top[cz * n + cx]
						k += 1
			corner_h[vz * m + vx] = sum / k
	far_h = corner_h
	# Central slopes at shared corners carry light across the coarse cells.
	var slopes := PackedVector3Array()
	if not scarp_vertices.is_empty():
		slopes.resize(m * m)
		for z in m:
			for x in m:
				var j := z * m + x
				var dx := corner_h[j + mini(1, n - x)] - corner_h[j - mini(1, x)]
				var dz := corner_h[j + m * mini(1, n - z)] - corner_h[j - m * mini(1, z)]
				slopes[j] = Vector3(-dx, 8.0, -dz).normalized()
	var dirs := [Vector2i(1, 0), Vector2i(-1, 0), Vector2i(0, 1), Vector2i(0, -1)]
	for cz0 in range(0, n, FAR_CHUNK):
		for cx0 in range(0, n, FAR_CHUNK):
			var q := Quads.new()
			var wq := Quads.new()
			for cz in range(cz0, mini(cz0 + FAR_CHUNK, n)):
				for cx in range(cx0, mini(cx0 + FAR_CHUNK, n)):
					if hole.has_point(Vector2i(cx, cz)):
						continue
					var i := cz * n + cx
					var x0 := ox + cx * 4.0
					var z0 := oz + cz * 4.0
					var hs := [corner_h[cz * m + cx], corner_h[cz * m + cx + 1], corner_h[(cz + 1) * m + cx + 1], corner_h[(cz + 1) * m + cx]]
					var pa := Vector3(x0, hs[0], z0)
					var pb := Vector3(x0 + 4.0, hs[1], z0)
					var pc := Vector3(x0 + 4.0, hs[2], z0 + 4.0)
					var pd := Vector3(x0, hs[3], z0 + 4.0)
					var nrm := (pd - pa).cross(pb - pa).normalized()
					if not scarp_vertices.is_empty():
						nrm = (pd - pb).cross(pc - pa).normalized()
					var w: int = frame[i * 4 + 1]
					var open := w >= 128
					var rc := Color(side_rgb[i * 3] / 255.0, side_rgb[i * 3 + 1] / 255.0, side_rgb[i * 3 + 2] / 255.0)
					# Bare rock shows through where cover is thin: the ground colour is the rock's there.
					var kind := 0.4 if open else (0.5 if (w >= 16 and w < 48) else 0.0)
					var damp := 1.0 if w == 48 else 0.0
					var vertex := cz * m + cx
					var corners := [vertex, vertex + 1, vertex + m + 1, vertex + m]
					var margin := false
					if shore:
						for j in corners:
							if lake_weight[j] > 0.0 and lake_weight[j] < 1.0:
								margin = true
								break
					var bank := margin and (kind == 0.0 or open)
					q.add(pa, pb, pc, pd, nrm, Color(frame[i * 4] / 255.0, frame[i * 4 + 3] / 255.0, damp, kind))
					if bank:
						var height_sum := 0.0
						var samples := 0
						for j in corners:
							if lake_weight[j] > 0.0:
								height_sum += lake[j]
								samples += 1
						wq.add(pa, pb, pc, pd, Vector3.UP, Color.WHITE)
						for k in 4:
							var j: int = corners[k]
							var level := lake[j] if lake_weight[j] > 0.0 else height_sum / samples
							var depth := level - corner_h[j]
							# A full wet neighbourhood is open water even in a shallow lake.
							var distance := lake_weight[j] - 0.43
							if lake_weight[j] < 1.0:
								distance = minf(distance, depth - 0.02 - 0.45 * (1.0 - lake_weight[j]))
							wq.v[k - 4].y = level
							wq.uv[k - 4] = Vector2(distance, 0.0)
							wq.col[k - 4] = Color(clampf(distance * 3.1, 0, 1), 0, clampf(depth, 0, 1), 1)
							q.uv[k - 4] = Vector2(distance, -2.0)
					if not slopes.is_empty() and kind == 0.0:
						var j := cz * m + cx
						q.nrm[-4] = slopes[j].slerp(nrm, 0.16)
						q.nrm[-3] = slopes[j + 1].slerp(nrm, 0.16)
						q.nrm[-2] = slopes[j + m + 1].slerp(nrm, 0.16)
						q.nrm[-1] = slopes[j + m].slerp(nrm, 0.16)
					if bank and open and levels[i] > 0.0:
						# Preserve a wet centre even when all four corners of a small
						# pool or a narrow stream are dry. No added depth.
						var mid := Vector3(x0 + 2.0, top[i], z0 + 2.0)
						var depth := levels[i]
						var reach := clampf(depth, 0.07, 0.58)
						q.split_top(mid, q.col[-1], Vector2(reach, -2.0))
						wq.split_top(mid + Vector3.UP * depth,
							Color(minf(reach * 3.1, 1.0), 0.0, minf(depth, 1.0), 1.0), Vector2(reach, 0.0))
					if open and not bank:
						var lv: float = levels[i] if i < levels.size() else 0.0
						var y := top[i] + maxf(lv, WATER_DEPTH)
						wq.add(Vector3(x0, y, z0), Vector3(x0 + 4.0, y, z0), Vector3(x0 + 4.0, y, z0 + 4.0), Vector3(x0, y, z0 + 4.0),
							Vector3.UP, Color(1.0, 0.0, clampf(lv, 0.0, 1.0), 1.0))
						if shore:
							for k in 4:
								var j: int = corners[k]
								if lake_weight[j] > 0.0:
									wq.v[k - 4].y = lake[j]
								wq.uv[k - 4] = Vector2.ONE
					# Skirts: down to the foot of the block at the map's edge, and into the hole the
					# corner fills, so no gap shows between the two.
					for d in dirs:
						var nx: int = cx + d.x
						var nz: int = cz + d.y
						var edge := nx < 0 or nz < 0 or nx >= n or nz >= n
						if not edge and not hole.has_point(Vector2i(nx, nz)):
							continue
						var ea: Vector3
						var eb: Vector3
						if d.x == 1:
							ea = pb; eb = pc
						elif d.x == -1:
							ea = pd; eb = pa
						elif d.y == 1:
							ea = pc; eb = pd
						else:
							ea = pa; eb = pb
						q.add(ea, eb, Vector3(eb.x, base, eb.z), Vector3(ea.x, base, ea.z), Vector3(d.x, 0, d.y),
							Color(rc.r, rc.g, rc.b, 0.95 if edge else 0.75), Vector2(maxf(ea.y, eb.y), base))
			if not q.v.is_empty():
				var mi := MeshInstance3D.new()
				mi.mesh = q.mesh()
				mi.material_override = gm
				far.add_child(mi)
				far_tris += q.idx.size() / 3
			if not wq.v.is_empty():
				var wi := MeshInstance3D.new()
				wi.mesh = wq.mesh()
				wi.material_override = wm
				wi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
				far.add_child(wi)
				far_tris += wq.idx.size() / 3
	_build_far_plants(far, n, corner_h, frame, ox, oz, hole, stands)
	stats["far_tris"] = far_tris


# Continue drifts of flowers and grass beyond the detailed ground.
# Density falls away over six cells. Use a private stream so this band
# never changes the placement of trees, animals or other ground cover.
func _meadow_fringe(root: Node3D, frame: PackedByteArray, outcrop: PackedByteArray,
		snow: PackedByteArray, age: PackedByteArray, wind: PackedFloat32Array) -> void:
	var inner := Rect2i(window, Vector2i(CELLS, CELLS))
	var fringe := inner.grow(6).intersection(Rect2i(0, 0, map_n, map_n))
	var drift := FastNoiseLite.new()
	drift.seed = seed + 5
	drift.frequency = 0.25
	var random := RandomNumberGenerator.new()
	var tufts := []
	var paints := []
	var stems := []
	var flowers := []
	var petals := []
	var heights := []
	var m := map_n + 1
	for z in range(fringe.position.y, fringe.end.y):
		for x in range(fringe.position.x, fringe.end.x):
			var cell := Vector2i(x, z)
			var i := z * map_n + x
			if inner.has_point(cell) or outcrop[i] != 0 or frame[i*4+1] != 0 or frame[i*4+2] != 0:
				continue
			var cover_here := frame[i*4] / 255.0
			if cover_here < 0.08 or (i < snow.size() and snow[i] >= 2):
				continue
			var j := z * m + x
			var a := far_h[j]
			var b := far_h[j + 1]
			var c := far_h[j + m + 1]
			var d := far_h[j + m]
			if maxf(maxf(a,b),maxf(c,d)) - minf(minf(a,b),minf(c,d)) > 2.8:
				continue
			var offset := (cell - cell.clamp(inner.position, inner.end - Vector2i.ONE)).abs()
			var density := 1.0 - smoothstep(0.0, 7.0, float(maxi(offset.x, offset.y)))
			var green_here := frame[i*4+3] / 255.0
			var size: Vector2 = view.get_plant_size("grass", age[i] if i < age.size() else 0)
			var tall := size.x * (0.3 + 0.7 * cover_here * (0.55 + green_here * 0.45))
			var tint := Color("dab767").lerp(Color("adba4b"), green_here)
			random.seed = hash([seed, cell])
			for k in int(104 * density * cover_here):
				var u := random.randf()
				var v := random.randf()
				# Same diagonal as the two triangles in the map cell.
				var h := a*(1.0-maxf(u,v)) + c*minf(u,v) + (b if u > v else d)*absf(u-v)
				var p := Vector3((x-window.x+u)*4.0-L*0.5, h, (z-window.y+v)*4.0-L*0.5)
				var patch := drift.get_noise_2d(p.x * 1.7 + 100.0, p.z * 1.7)
				var blade := tall * random.randf_range(0.82, 1.08)
				if blade > 0.01:
					tufts.append(Transform3D(Basis.from_scale(Vector3(0.18, blade, 0.18)), p + Vector3.UP*blade*0.5))
					paints.append(tint)
					stems.append(Color(blade*0.5, blade, 0.7, 1.0))
				if patch <= 0.18 or cover_here < 0.2 or random.randf() > (patch - 0.18)*3.0:
					continue
				var y := 0.2 + 0.28 * cover_here
				flowers.append(Transform3D(Basis.IDENTITY.scaled(Vector3.ONE * 0.145), p + Vector3.UP*y))
				petals.append(_petal(drift, p, patch))
				heights.append(Color(y, y, 0.8, 1.0))
	var batches := []
	if not tufts.is_empty():
		batches.append(_multimesh(root, Painted.new().blades(), tufts, paints, false, "res://corner/tuft.gdshader", stems))
	if not flowers.is_empty():
		batches.append(_multimesh(root, Painted.new().bloom(), flowers, petals, false, "res://corner/tuft.gdshader", heights))
	if not batches.is_empty() and wind.size() == map_n * map_n:
		var field := Image.create_from_data(map_n, map_n, false, Image.FORMAT_RF, wind.to_byte_array())
		var tex := ImageTexture.create_from_image(field)
		for batch in batches:
			var mat: ShaderMaterial = batch.material_override
			mat.set_shader_parameter("wind_tex", tex)
			mat.set_shader_parameter("wind_origin", -Vector2(window) * 4.0 - Vector2.ONE * L * 0.5)
			mat.set_shader_parameter("wind_span", 4.0 * map_n)
	far_tris += tufts.size() * 6 + flowers.size() * 28
	stats["far_tris"] = far_tris
	stats["fringe_tufts"] = tufts.size()
	stats["fringe_flowers"] = flowers.size()


## Trees and bushes outside the corner: as many as each cell's cover holds crowns of the size
## the sim's age gives them, from a few shapes per kind turned and scaled, instanced per shape.
func _build_far_plants(far: Node3D, n: int, corner_h: PackedFloat32Array, frame: PackedByteArray, ox: float, oz: float, hole: Rect2i, stands: Dictionary) -> void:
	var prng := RandomNumberGenerator.new()
	prng.seed = seed * 104729 + 17
	var count := 0
	for kind in STAND_KINDS:
		var field: PackedFloat32Array = stands[kind]
		var ages: PackedByteArray = view.get_age(day, kind)
		var unit: float = _drawn_m(kind)
		# Draw the band around the camera with forked limbs and leaf sprays.
		# Share each shape across the stand to keep the number of draws low.
		var nearby := hole.grow(8)
		var near_xfs: Array = []
		for _k in FAR_SHAPES:
			near_xfs.append([])
		var shapes: Array = []
		for _k in FAR_SHAPES:
			var grains: Array[Mesh] = []
			if painted:
				var mesh := Painted.new().distant(kind, leaves.get(kind, Vector2(1, 0)), hash([seed, kind, _k]), not TREE_KINDS.has(kind))
				for k in FAR_VOX:
					grains.append(mesh)
			else:
				var vox := _plant_vox(kind, 1.0)
				for k in FAR_VOX:
					grains.append(_voxel_mesh(_coarse(vox, k), VOX * k))
			shapes.append(grains)
		# Instances by piece of land and shape: a multimesh is skipped only when all of it is
		# off screen, so each covers one piece.
		var per := ceili(float(n) / FAR_PLANT_CHUNK)
		var xfs: Array = []
		var cols: Array = []
		for _k in per * per * FAR_SHAPES:
			xfs.append([])
			cols.append([])
		for i in n * n:
			var c := field[i]
			if c <= 0.0 or frame[i * 4 + 1] >= 128:
				continue
			var cx := i % n
			var cz := i / n
			if hole.has_point(Vector2i(cx, cz)):
				continue
			var age := float(ages[i]) if i < ages.size() else 0.0
			var size: Vector2 = view.get_plant_size(kind, maxf(age, 1.0))
			var r := maxf(size.y * 0.5, 0.3)
			# Crowns the cell's cover holds, the fraction left by chance.
			var crowns := c * 16.0 / (PI * r * r)
			var k := int(crowns) + (1 if prng.randf() < crowns - floor(crowns) else 0)
			for _j in mini(k, 4):
				var variation := prng.randf_range(0.85, 1.15)
				var dimensions := Vector3(size.y, size.x, size.y) if painted else Vector3.ONE * size.x / unit
				var fx := prng.randf()
				var fz := prng.randf()
				# On the ground's smooth surface, between the cell's corners.
				var m := n + 1
				var j := cz * m + cx
				var y := lerpf(lerpf(corner_h[j], corner_h[j+1], fx), lerpf(corner_h[j+m], corner_h[j+m+1], fx), fz)
				if painted:
					# Place the trunk on the actual triangle beneath its roots.
					y = corner_h[j]*(1.0-maxf(fx,fz)) + corner_h[j+m+1]*minf(fx,fz)
					y += corner_h[j + (1 if fx > fz else m)] * absf(fx-fz)
				var p := Vector3(ox + (cx + fx) * 4.0, y, oz + (cz + fz) * 4.0)
				var shape := (cz / FAR_PLANT_CHUNK * per + cx / FAR_PLANT_CHUNK) * FAR_SHAPES + prng.randi() % FAR_SHAPES
				var xf := Transform3D(Basis(Vector3.UP, prng.randi_range(0, 3) * PI * 0.5).scaled(dimensions * variation), p)
				if painted and TREE_KINDS.has(kind) and nearby.has_point(Vector2i(cx, cz)):
					near_xfs[shape % FAR_SHAPES].append(xf)
				else:
					xfs[shape].append(xf)
					cols[shape].append(Color.WHITE)
				count += 1
		for k in FAR_SHAPES:
			var group: Array = near_xfs[k]
			if group.is_empty():
				continue
			var mesh := Painted.new().plant(kind, Vector2.ONE, leaves.get(kind, Vector2(1, 0)),
				hash([seed, kind, k]), not TREE_KINDS.has(kind), true)
			var white := []
			white.resize(group.size())
			white.fill(Color.WHITE)
			_multimesh(far, mesh, group, white, true, PAINT_MAT)
			far_tris += mesh.surface_get_array_index_len(0) / 3 * group.size()
		for k in xfs.size():
			if xfs[k].is_empty():
				continue
			var sh: Array = shapes[k % FAR_SHAPES]
			var mmi := _multimesh(far, sh[0], xfs[k], cols[k], true, PAINT_MAT if painted else "res://corner/voxel.gdshader")
			far_lods.append([mmi, sh])
			far_tris += (sh[0] as ArrayMesh).surface_get_array_index_len(0) / 3 * xfs[k].size()
	stats["far_plants"] = count


## A voxel shape at a coarser grain: each block of k x k x k voxels becomes one voxel, coloured by
## the first voxel found in it (leaves and bark keep their places, only blockier).
func _coarse(vox: Dictionary, k: int) -> Dictionary:
	var out := {}
	for key in vox:
		var c := Vector3i(floori(key.x / float(k)), floori(key.y / float(k)), floori(key.z / float(k)))
		if not out.has(c):
			out[c] = vox[key]
	return out


## Of the four quarter turns, the one nearest `pref` from which no hill of the land around stands
## between the camera and the corner (the least hidden, if every one is).
func _clear_yaw(pref: float) -> float:
	if map_n == 0:
		return pref
	var best := pref
	var best_hidden := 1e9
	for k in 4:
		var yaw: float = pref + 90.0 * [0, 1, -1, 2][k]
		var y := deg_to_rad(yaw)
		var back := Vector2(sin(y), cos(y))
		var hidden := 0.0
		var t := L * 0.5
		while t < 400.0:
			var p := Vector2(focus.x, focus.z) + back * t
			var cx := window.x + int(floor((p.x + L * 0.5) / 4.0))
			var cz := window.y + int(floor((p.y + L * 0.5) / 4.0))
			if cx < 0 or cz < 0 or cx >= map_n or cz >= map_n:
				break
			# The line of sight climbs at the camera's pitch toward the camera.
			var ray := focus.y + t * tan(deg_to_rad(PITCH_DEG))
			hidden += maxf(0.0, map_h[cz * map_n + cx] - ground_lo - ray)
			t += 4.0
		if hidden < best_hidden - 0.5:
			best_hidden = hidden
			best = yaw
	return best


## Panning left the corner: build it again centred where the view is now, keeping the camera
## where it looks.
func _recentre() -> void:
	var shift := Vector2i(roundi(focus.x / 4.0), roundi(focus.z / 4.0))
	var nw := Vector2i(clampi(window.x + shift.x, 0, map_n - CELLS), clampi(window.y + shift.y, 0, map_n - CELLS))
	if nw == window:
		pan_idle = -1e9  # at the map's edge: nowhere further to go until the next pan
		return
	var moved := Vector3((nw.x - window.x) * 4.0, 0.0, (nw.y - window.y) * 4.0)
	var old_lo := ground_lo
	window = nw
	if at_cell.x >= 0:
		at_cell = nw
	_rebuild_corner(true)
	focus -= moved
	focus.y -= ground_lo - old_lo
	_place_camera()


# ---------------------------------------------------------------------------------------------
# Meshes


class Quads:
	var v := PackedVector3Array()
	var nrm := PackedVector3Array()
	var col := PackedColorArray()
	var uv := PackedVector2Array()
	var idx := PackedInt32Array()

	## A quad a-b-c-d facing `n`, wound so its front faces `n`.
	func add(a: Vector3, b: Vector3, c: Vector3, d: Vector3, n: Vector3, k: Color, t := Vector2.ZERO) -> void:
		var base := v.size()
		v.append_array([a, b, c, d])
		nrm.append_array([n, n, n, n])
		col.append_array([k, k, k, k])
		uv.append_array([t, t, t, t])
		if (b - a).cross(c - a).dot(n) > 0.0:
			idx.append_array([base, base + 2, base + 1, base, base + 3, base + 2])
		else:
			idx.append_array([base, base + 1, base + 2, base, base + 2, base + 3])

	## Replace the last upward-facing quad's diagonal with four triangles
	## meeting at a measured centre. Adjacent edges stay untouched.
	func split_top(centre: Vector3, tint: Color, data: Vector2) -> void:
		var k := v.size()
		v.append(centre)
		nrm.append(nrm[-1])
		col.append(tint)
		uv.append(data)
		idx.resize(idx.size() - 6)
		for j in 4:
			idx.append_array([k - 4 + j, k - 4 + (j + 1) % 4, k])

	func mesh(m: Mesh = null) -> ArrayMesh:
		var am: ArrayMesh = m if m != null else ArrayMesh.new()
		if v.is_empty():
			return am
		var arr := []
		arr.resize(Mesh.ARRAY_MAX)
		arr[Mesh.ARRAY_VERTEX] = v
		arr[Mesh.ARRAY_NORMAL] = nrm
		arr[Mesh.ARRAY_COLOR] = col
		arr[Mesh.ARRAY_TEX_UV] = uv
		arr[Mesh.ARRAY_INDEX] = idx
		am.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arr)
		return am


func _mat(path: String) -> ShaderMaterial:
	var m := ShaderMaterial.new()
	m.shader = load(path)
	if painted and path.get_file() in ["water.gdshader", "ground.gdshader", "tuft.gdshader"]:
		m.set_shader_parameter("painted", true)
	return m


# The wider map joins the four surrounding cell centres at each corner.
# Match that surface at the perimeter, fading to the fine relief over one cell.
func _scarp_surface(hs: PackedFloat32Array, raw: PackedFloat32Array, noise: FastNoiseLite) -> void:
	var talus: Dictionary = view.get_rock_talus()
	var stability := PackedFloat32Array()
	for key in ROCK_KEYS:
		stability.append(talus[key])
	var corners := PackedFloat32Array()
	var m := CELLS + 1
	corners.resize(m * m)
	for z in m:
		for x in m:
			corners[z * m + x] = _bilerp(hs, x * SUB - 0.5, z * SUB - 0.5) - ground_lo
	var stride := F + 1
	scarp_vertices.resize(stride * stride)
	for z in stride:
		for x in stride:
			var sx := mini(x / SUB, CELLS - 1)
			var sz := mini(z / SUB, CELLS - 1)
			var j := sz * m + sx
			var tx := float(x - sx * SUB) / SUB
			var tz := float(z - sz * SUB) / SUB
			var coarse := lerpf(lerpf(corners[j], corners[j + 1], tx), lerpf(corners[j + m], corners[j + m + 1], tx), tz)
			var edge := mini(mini(x, F - x), mini(z, F - z))
			var blend := smoothstep(0.0, float(SUB), float(edge))
			var i := clampi(z, 1, F - 1) * F + clampi(x, 1, F - 1)
			var bed := (raw[i] + raw[i - 1] + raw[i - F] + raw[i - F - 1]) * 0.25
			var exposure := smoothstep(0.25, 0.85, _bilerp(rocky_s, x - 0.5, z - 0.5))
			var p := Vector2(x * C, z * C) + Vector2(window) * 4.0
			# The rock cut by this slope sets how strongly a shelf holds.
			# Keep soft sediment close to the underlying slope.
			var first := ((window.y + sz) * map_n + window.x + sx) * 16
			var hold := 0.0
			for k in range(first, first + 16, 2):
				if bed + ground_lo > beds[k]:
					hold = smoothstep(0.12, 1.2, stability[int(beds[k + 1])])
					break
			var along := p.dot(Vector2(uphill.y, -uphill.x))
			var wash := noise.get_noise_2d(along * 3.0, bed * 0.95)
			var chip := noise.get_noise_2d(p.x * 12.0, p.y * 12.0)
			var buttress := noise.get_noise_2d(along * 8.0, bed * 0.60)
			var cut := bed + exposure * LEDGE * (wash * 0.29 + chip * 0.064 + buttress * hold * 0.095)
			var spacing := LEDGE * 0.62
			var height := (cut + ground_lo) / spacing
			var shelf := floorf(height) + smoothstep(0.24, 0.76, height - floorf(height))
			var relief := lerpf(cut, shelf * spacing - ground_lo, exposure * hold * 0.76)
			scarp_vertices[z * stride + x] = lerpf(coarse, relief, blend)
	# The centre lies on the diagonal shared by the two triangles. Use that
	# same height for the roots, loose stones and ground cover.
	for z in F:
		for x in F:
			var i := z * stride + x
			H[z * F + x] = (scarp_vertices[i] + scarp_vertices[i + stride + 1]) * 0.5


# Both levels of detail read the same eight (base elevation, rock type)
# pairs per cell. Upload the original field once when the slope is built.
func _bind_scarp(mat: ShaderMaterial) -> void:
	if scarp_vertices.is_empty():
		return
	if scarp_beds == null:
		var field := Image.create_from_data(map_n * 8, map_n, false, Image.FORMAT_RGF, beds.to_byte_array())
		scarp_beds = ImageTexture.create_from_image(field)
	var palette := PackedVector3Array()
	for col in bed_cols:
		palette.append(Vector3(col.r, col.g, col.b))
	mat.set_shader_parameter("scarp_surface", true)
	mat.set_shader_parameter("strata", scarp_beds)
	mat.set_shader_parameter("stand_field", scarp_cover)
	mat.set_shader_parameter("rock_palette", palette)
	mat.set_shader_parameter("map_origin", Vector2(window) * -4.0 - Vector2.ONE * L * 0.5)
	mat.set_shader_parameter("bed_zero", ground_lo)
	mat.set_shader_parameter("strike", Vector2(uphill.y, -uphill.x))


func _scarp_mesh(q: Quads) -> void:
	var stride := F + 1
	var normals := PackedVector3Array()
	for z in stride:
		for x in stride:
			var j := z * stride + x
			var dx := scarp_vertices[j + mini(1, F - x)] - scarp_vertices[j - mini(1, x)]
			var dz := scarp_vertices[j + stride * mini(1, F - z)] - scarp_vertices[j - stride * mini(1, z)]
			normals.append(Vector3(-dx, 2.0 * C, -dz).normalized())
	for z in F:
		for x in F:
			var i := z * stride + x
			var k := z * F + x
			var a := Vector3(x * C - L * 0.5, scarp_vertices[i], z * C - L * 0.5)
			var b := Vector3(a.x + C, scarp_vertices[i + 1], a.z)
			var c := Vector3(a.x + C, scarp_vertices[i + stride + 1], a.z + C)
			var d := Vector3(a.x, scarp_vertices[i + stride], a.z + C)
			var n := (d - b).cross(c - a).normalized()
			var start := q.col.size()
			q.add(a, b, c, d, n, Color(cover[k], green[k], marsh[k], 0.0))
			# Keep a little of each facet while rounding the shoulders.
			q.nrm[start] = normals[i].slerp(n, 0.18)
			q.nrm[start + 1] = normals[i + 1].slerp(n, 0.18)
			q.nrm[start + 2] = normals[i + stride + 1].slerp(n, 0.18)
			q.nrm[start + 3] = normals[i + stride].slerp(n, 0.18)


# Dry turf shares its corners. Keep the original column edges wherever
# the four samples include a channel, an open bank or a ledge.
func _turf_corners() -> PackedFloat32Array:
	var corners := PackedFloat32Array()
	if not painted or specimen != "" or not scarp_vertices.is_empty():
		return corners
	corners.resize((F + 1) * (F + 1))
	corners.fill(NAN)
	for z in range(1, F):
		for x in range(1, F):
			var i := z * F + x
			if wet[i] | wet[i-1] | wet[i-F] | wet[i-F-1] | chan[i] | chan[i-1] | chan[i-F] | chan[i-F-1]:
				continue
			var lo := minf(minf(H[i], H[i-1]), minf(H[i-F], H[i-F-1]))
			var hi := maxf(maxf(H[i], H[i-1]), maxf(H[i-F], H[i-F-1]))
			if hi - lo < 0.3:
				corners[z * (F + 1) + x] = (H[i] + H[i-1] + H[i-F] + H[i-F-1]) * 0.25
	return corners


func _build_ground(root: Node3D) -> void:
	var q := Quads.new()
	var falls_q := Quads.new()
	var turf := _turf_corners()
	var base := -LEDGE * 2.0 if not flat_plinth else -0.6
	var dirs := [Vector2i(1, 0), Vector2i(-1, 0), Vector2i(0, 1), Vector2i(0, -1)]
	var hc := C * 0.5
	var stone_xf: Array = []
	var stone_c: Array = []
	var srng := RandomNumberGenerator.new()
	srng.seed = seed * 31 + 7
	if not scarp_vertices.is_empty():
		_scarp_mesh(q)
	for z in (F if scarp_vertices.is_empty() else 0):
		for x in F:
			var i := z * F + x
			var h := H[i]
			var p := _pos(x, z)
			var near_water := 0.0
			if wet[i] == 0:
				for d in dirs:
					var nx: int = x + d.x * 2
					var nz: int = z + d.y * 2
					if nx >= 0 and nz >= 0 and nx < F and nz < F and wet[nz * F + nx] == 1:
						near_water = 1.0
			# 0.4: bed under water; 0.5: a dry stream bed.
			var top_kind := 0.4 if wet[i] == 1 else (0.5 if chan[i] == 1 else 0.0)
			var damp := maxf(near_water, marsh[i])
			q.add(Vector3(p.x - hc, h, p.z - hc), Vector3(p.x + hc, h, p.z - hc), Vector3(p.x + hc, h, p.z + hc), Vector3(p.x - hc, h, p.z + hc),
				Vector3.UP, Color(cover[i], green[i], damp, top_kind))
			if not turf.is_empty() and top_kind == 0.0:
				var j := z * (F + 1) + x
				var start := q.v.size() - 4
				var corner := 0
				for idx in [j, j + 1, j + F + 2, j + F + 1]:
					if not is_nan(turf[idx]):
						q.v[start + corner].y = turf[idx]
					corner += 1
			for d in dirs:
				var nx: int = x + d.x
				var nz: int = z + d.y
				var edge := nx < 0 or nz < 0 or nx >= F or nz >= F
				var hn := base if edge else H[nz * F + nx]
				# With the land drawn around it, the corner's edge drops only to the ground
				# outside, as a ledge, not as the cut side of a lone block.
				var outside := edge and map_n > 0
				if outside:
					var sx := clampi(window.x + int(floor((p.x + L * 0.5 + d.x * 2.0 * hc) / 4.0)), 0, map_n - 1)
					var sz := clampi(window.y + int(floor((p.z + L * 0.5 + d.y * 2.0 * hc) / 4.0)), 0, map_n - 1)
					hn = map_h[sz * map_n + sx] - ground_lo
				if hn >= h - 0.001:
					continue
				var nrm := Vector3(d.x, 0, d.y)
				var cx: float = p.x + d.x * hc
				var cz: float = p.z + d.y * hc
				var side := Vector3(-d.y, 0, d.x) * hc
				var a := Vector3(cx, h, cz) - side
				var b := Vector3(cx, h, cz) + side
				# The face shows the sim's rock beds at their heights: lava flows as dark columns,
				# ash beds as pale layers, the rest as stacked stone. The alpha tells the shader which.
				var rc := _img_at(rock_img, p)
				# A low step in soft ground (where no stones stand out) is the grass's own turf
				# edge, not a rock face: it takes the top's cover, greenness and damp.
				if (not edge or outside) and top_kind == 0.0 and h - hn <= 0.6:
					var lower_a := Vector3(a.x, hn, a.z)
					var lower_b := Vector3(b.x, hn, b.z)
					if not turf.is_empty() and not edge:
						var ax: int = x + (1 + d.x + d.y) / 2
						var az: int = z + (1 + d.y - d.x) / 2
						var ta := turf[az * (F + 1) + ax]
						var tb := turf[(az + d.x) * (F + 1) + ax - d.y]
						if not is_nan(ta) and not is_nan(tb):
							continue
						if not is_nan(ta):
							a.y = ta
							lower_a.y = ta
						if not is_nan(tb):
							b.y = tb
							lower_b.y = tb
					# Use the non-degenerate triangle to choose the winding at a shared tip.
					var face := Color(cover[i], green[i], damp, 0.15)
					if b == lower_b:
						q.add(lower_a, a, b, lower_b, nrm, face, Vector2(h, hn))
					else:
						q.add(a, b, lower_b, lower_a, nrm, face, Vector2(h, hn))
				else:
					for band in _bands(p, h, hn):
						var bc: Color = band[2]
						var style := 0.75
						if edge and specimen == "" and not outside:
							style = 0.95
						elif band[3] == 4:
							style = 0.80
						elif band[3] == 7:
							style = 0.70
						var ya: float = band[0]
						var yb: float = band[1]
						q.add(Vector3(a.x, ya, a.z), Vector3(b.x, ya, b.z), Vector3(b.x, yb, b.z), Vector3(a.x, yb, a.z), nrm, Color(bc.r, bc.g, bc.b, style), Vector2(h, hn))
				# Stones standing proud of the face, so a ledge reads as stacked rock with a
				# ragged outline rather than a flat built wall.
				# Not on lava: its columns stand flush, they are not stacked stones.
				var columns: bool = not beds.is_empty() and specimen == "" and _bands(p, h - 0.3, h - 0.31)[0][3] == 4
				if not edge and h - hn > 0.6 and not columns and not (wet[i] == 1 and wet[nz * F + nx] == 1):
					var count := int((h - hn) * 0.9 + srng.randf())
					for _k in count:
						var sw := srng.randf_range(0.3, 0.75)
						var sh := srng.randf_range(0.2, 0.45)
						var sd := srng.randf_range(0.12, 0.32)
						# Some sit on the lip and break its straight line.
						var y := srng.randf_range(hn + sh * 0.3, h + sh * 0.25)
						var along := Vector3(-d.y, 0, d.x) * srng.randf_range(-hc, hc)
						var c := Vector3(cx, y, cz) + along + nrm * (sd * 0.5 - 0.06)
						stone_xf.append(Transform3D(Basis(Vector3(-d.y, 0, d.x) * sw, Vector3(0, sh, 0), Vector3(d.x, 0, d.y) * sd), c))
						var bands := _bands(p, y, y - 0.01)
						var sc: Color = bands[0][2] if not bands.is_empty() else rc
						var col: Color = sc * (0.85 + 0.3 * srng.randf())
						if y > h - 0.35 and srng.randf() < 0.55 and (specimen == "" or moss):
							col = MOSS * (0.85 + 0.3 * srng.randf())
						if y > h - 0.3 and srng.randf() < clampf(_snow_at(p) / 20.0, 0.0, 0.9):
							col = SNOW * (0.92 + 0.08 * srng.randf())
						col.a = 1.0
						stone_c.append(col)
				if not edge and wet[i] == 1 and wet[nz * F + nx] == 1 and _surface(i) - _surface(nz * F + nx) > 0.4:
					# White water down the ledge, from surface to surface, just proud of the stone.
					var out := nrm * 0.03
					var top := _surface(i)
					var bot := _surface(nz * F + nx)
					falls_q.add(a + out + Vector3(0, top - h, 0), b + out + Vector3(0, top - h, 0),
						Vector3(b.x, bot, b.z) + out, Vector3(a.x, bot, a.z) + out, nrm, Color.WHITE, Vector2(top, bot))
					falls.append([Vector3(cx, bot, cz), nrm])
	var mi := MeshInstance3D.new()
	mi.mesh = q.mesh()
	var gm := _mat("res://corner/ground.gdshader")
	turf_material = gm
	_bind_scarp(gm)
	gm.set_shader_parameter("soil_tex", ImageTexture.create_from_image(soil_img))
	gm.set_shader_parameter("origin", Vector2(-L * 0.5 - 4.0, -L * 0.5 - 4.0))
	gm.set_shader_parameter("span", 4.0 * (CELLS + 2))
	gm.set_shader_parameter("snow_tex", ImageTexture.create_from_image(snow_img))
	gm.set_shader_parameter("soil_only", 1.0 if soil_only else 0.0)
	if soil_only:
		gm.set_shader_parameter("moss_on", 0.0)
	if soil_kind_img != null:
		gm.set_shader_parameter("soil_kind_tex", ImageTexture.create_from_image(soil_kind_img))
	if ash_img != null and specimen == "":
		gm.set_shader_parameter("ash_tex", ImageTexture.create_from_image(ash_img))
	var dry_now: bool = specimen == "weather:drought_began" or (specimen == "" and bool(view.get_day(day).get("drought", false)))
	gm.set_shader_parameter("drought", 1.0 if dry_now else 0.0)
	if specimen != "" and not moss:
		gm.set_shader_parameter("moss_on", 0.0)
	mi.material_override = gm
	root.add_child(mi)
	_multimesh(root, _pebble_mesh(), stone_xf, stone_c, true, "res://corner/voxel.gdshader")
	stats["ledge_stones"] = stone_xf.size()
	var fm := MeshInstance3D.new()
	fm.mesh = falls_q.mesh()
	fm.material_override = _mat("res://corner/fall.gdshader")
	fm.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	root.add_child(fm)
	stats["ground_tris"] = q.idx.size() / 3


## Follow the brook around bends. Each wet neighbour contributes its fall along
## the channel, so the banks don't pull the ripples sideways. A level reach
## borrows the fall of the whole corner. Ponds have no current.
func _current_field(hs: PackedFloat32Array, speeds: PackedFloat32Array) -> Array[PackedFloat32Array]:
	var vx := PackedFloat32Array()
	var vz := PackedFloat32Array()
	var m := CELLS + 2
	vx.resize(m * m)
	vz.resize(m * m)
	for i in speeds.size():
		if speeds[i] <= 0.0:
			continue
		var downhill := Vector2.ZERO
		for z in range(maxi(0, i / m - 1), mini(m, i / m + 2)):
			for x in range(maxi(0, i % m - 1), mini(m, i % m + 2)):
				var j := z * m + x
				if speeds[j] > 0.0 and i != j:
					var step := Vector2(x - i % m, z - i / m)
					downhill += step * (hs[i] - hs[j]) / step.length_squared()
		var velocity := (-uphill if downhill.is_zero_approx() else downhill.normalized()) * speeds[i]
		vx[i] = velocity.x
		vz[i] = velocity.y
	return [vx, vz]


# Average the four neighbouring bed samples at a shared water vertex.
func _shore_distance(x: int, z: int) -> float:
	var i := clampi(z, 1, F - 1) * F + clampi(x, 1, F - 1)
	return (bank_d[i] + bank_d[i - 1] + bank_d[i - F] + bank_d[i - F - 1]) * 0.25


# Use the nearest stands as a low-cost reflection of the canopy. The
# orthographic camera supplies the reflected ray when the player turns.
func _reflect_trees() -> void:
	var candidates := []
	for pair in live_plants:
		var plant: MeshInstance3D = pair[0]
		var bounds := plant.mesh.get_aabb()
		var radius := maxf(bounds.size.x, bounds.size.z) * 0.44
		var centre := plant.transform * Vector3(bounds.get_center().x, bounds.end.y * 0.79, bounds.get_center().z)
		var reach := bounds.size.y * 1.6 + radius
		for j in range(1, 5):
			var distance := reach * j * 0.25
			var near_water := false
			for k in 8:
				var angle := TAU * k / 8
				var sample := centre + Vector3(cos(angle), 0, sin(angle)) * distance
				if absf(sample.x) < L * 0.5 and absf(sample.z) < L * 0.5 and _wet_at(sample):
					near_water = true
					break
			if near_water:
				candidates.append([distance / reach, Vector4(centre.x, centre.y, centre.z, radius)])
				break
	candidates.sort_custom(func(a, b): return a[0] < b[0])
	var crowns := PackedVector4Array()
	crowns.resize(32)
	var count := mini(candidates.size(), crowns.size())
	for i in count:
		crowns[i] = candidates[i][1]
	lake_material.set_shader_parameter("crowns", crowns)
	lake_material.set_shader_parameter("crown_count", count)


func _build_water(root: Node3D, hs := PackedFloat32Array(), speeds := PackedFloat32Array(),
		depths := PackedFloat32Array()) -> void:
	var field := _current_field(hs, speeds)
	var q := Quads.new()
	var hc := C * 0.5
	# Still water (the sim's ponds: no current) lies level: each connected pool takes one
	# surface, at its highest bed plus the usual depth.
	var level := PackedFloat32Array()
	level.resize(F * F)
	level.fill(-1e9)
	if not speeds.is_empty():
		var still := PackedByteArray()
		still.resize(F * F)
		for i in F * F:
			if wet[i] == 1 and _bilerp(speeds, i % F, i / F) < 0.02:
				still[i] = 1
		var seen := PackedByteArray()
		seen.resize(F * F)
		for i0 in F * F:
			if still[i0] == 0 or seen[i0] == 1:
				continue
			var region: Array[int] = [i0]
			seen[i0] = 1
			var top := -1e9
			var k := 0
			while k < region.size():
				var i: int = region[k]
				k += 1
				top = maxf(top, H[i])
				for d in [1, -1, F, -F]:
					var j: int = i + d
					if j < 0 or j >= F * F or (absi(d) == 1 and j / F != i / F):
						continue
					if still[j] == 1 and seen[j] == 0:
						seen[j] = 1
						region.append(j)
			for i in region:
				level[i] = top + WATER_DEPTH
	for z in F:
		for x in F:
			var i := z * F + x
			if wet[i] == 0:
				continue
			var p := _pos(x, z)
			var y := _surface(i) if not surf.is_empty() else maxf(H[i] + WATER_DEPTH, level[i])
			var velocity := Vector2(_bilerp(field[0], x, z), _bilerp(field[1], x, z))
			var depth := 0.0 if depths.is_empty() else minf(1.0, _bilerp(depths, x, z))
			q.add(Vector3(p.x - hc, y, p.z - hc), Vector3(p.x + hc, y, p.z - hc), Vector3(p.x + hc, y, p.z + hc), Vector3(p.x - hc, y, p.z + hc),
				Vector3.UP, Color(bank_d[i], churn[i], depth, 1.0 - (_img_at(ice_img, p).r if ice_img != null else 0.0)), velocity)
			if painted:
				q.col[-4].r = _shore_distance(x, z)
				q.col[-3].r = _shore_distance(x + 1, z)
				q.col[-2].r = _shore_distance(x + 1, z + 1)
				q.col[-1].r = _shore_distance(x, z + 1)
	var mi := MeshInstance3D.new()
	mi.mesh = q.mesh()
	mi.material_override = _mat("res://corner/water.gdshader")
	lake_material = mi.material_override
	if brine_img != null:
		# The salt the sim worked out for this water, per cell: fresh, jade soda water, red brine.
		var wm: ShaderMaterial = mi.material_override
		wm.set_shader_parameter("brine_tex", ImageTexture.create_from_image(brine_img))
		wm.set_shader_parameter("origin", Vector2(-L * 0.5 - 4.0, -L * 0.5 - 4.0))
		wm.set_shader_parameter("span", 4.0 * (CELLS + 2))
	if specimen == "" and int(view.get_day(day).get("flood_cm", 0)) > 0:
		# In flood the brook carries the soil it tore up.
		_muddy(mi.material_override)
	mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	root.add_child(mi)
	# One cloud and a handful of sunlit drops per metre of falling water.
	var spray_mesh := BoxMesh.new()
	spray_mesh.size = Vector3(0.06, 0.08, 0.06)
	var sm := StandardMaterial3D.new()
	sm.albedo_color = Color(0.95, 1.0, 0.98)
	sm.emission_enabled = true
	sm.emission = Color(0.32, 0.48, 0.56)
	spray_mesh.material = sm
	var seen := {}
	for f in falls:
		var key := Vector3i((f[0] as Vector3).round())
		if seen.has(key):
			continue
		var normal: Vector3 = f[1]
		var impact: Vector3 = f[0] + normal * 0.18
		seen[key] = impact
		var sp := CPUParticles3D.new()
		sp.mesh = spray_mesh
		sp.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		sp.amount = 9
		sp.lifetime = 0.55
		sp.preprocess = sp.lifetime
		sp.position = impact
		sp.emission_shape = CPUParticles3D.EMISSION_SHAPE_BOX
		sp.emission_box_extents = Vector3(0.08, 0.04, 0.08) + normal.cross(Vector3.UP).abs() * 0.35
		sp.direction = Vector3.UP + normal * 0.46
		sp.spread = 25.0
		sp.initial_velocity_min = 1.6
		sp.initial_velocity_max = 2.9
		sp.gravity = Vector3(0, -9.81, 0)
		sp.local_coords = false
		root.add_child(sp)
	if not seen.is_empty():
		# Batch the mist into one draw, just above the lower water surface.
		var cloud := QuadMesh.new()
		cloud.size = Vector2(1.6, 1.0)
		var veil := _mat("res://corner/fall.gdshader")
		veil.set_shader_parameter("mist", true)
		veil.render_priority = 1
		cloud.material = veil
		var clouds := MultiMesh.new()
		clouds.transform_format = MultiMesh.TRANSFORM_3D
		clouds.mesh = cloud
		clouds.instance_count = seen.size()
		var i := 0
		for impact in seen.values():
			clouds.set_instance_transform(i, Transform3D(Basis.IDENTITY, impact + Vector3.UP * 0.16))
			i += 1
		var mist := MultiMeshInstance3D.new()
		mist.multimesh = clouds
		mist.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		root.add_child(mist)
	stats["water_tris"] = q.idx.size() / 3
	stats["spray_emitters"] = seen.size()


# ---------------------------------------------------------------------------------------------
# Voxel things: trees, bushes, boulders


## Mesh a set of voxels (Vector3i -> Color), drawing only faces open to the air.
## A rounded stone one unit across: a low ball with a few flat facets, so loose stones and the
## stones on a ledge read as smooth river-worn lumps rather than cut bricks.
func _pebble_mesh() -> Mesh:
	var m := SphereMesh.new()
	m.radius = 0.5
	m.height = 1.0
	m.radial_segments = 7
	m.rings = 3
	return m


func _voxel_mesh(vox: Dictionary, size: float) -> ArrayMesh:
	var q := Quads.new()
	var dirs := [Vector3i(1, 0, 0), Vector3i(-1, 0, 0), Vector3i(0, 1, 0), Vector3i(0, -1, 0), Vector3i(0, 0, 1), Vector3i(0, 0, -1)]
	var h := size * 0.5
	for k in vox:
		var c: Color = vox[k]
		var p := Vector3(k) * size
		for d in dirs:
			if vox.has(k + d):
				continue
			var n := Vector3(d)
			# Two axes across the face.
			var u := Vector3(n.y, n.z, n.x) * h
			var w := n.cross(u.normalized()) * h
			var cc := p + n * h
			q.add(cc - u - w, cc + u - w, cc + u + w, cc - u + w, n, c)
	return q.mesh()


func _sphere(vox: Dictionary, c: Vector3, r: float, col: Color) -> void:
	var ri := int(ceil(r))
	for dz in range(-ri, ri + 1):
		for dy in range(-ri, ri + 1):
			for dx in range(-ri, ri + 1):
				if dx * dx + dy * dy + dz * dz <= r * r + 0.3:
					vox[Vector3i(roundi(c.x) + dx, roundi(c.y) + dy, roundi(c.z) + dz)] = col


## A limb from a to b (voxel units), tapering from radius ra to rb.
func _limb(vox: Dictionary, a: Vector3, b: Vector3, ra: float, rb: float, col: Color) -> void:
	var steps := int(ceil(a.distance_to(b) * 2.0)) + 1
	for s in steps + 1:
		var t := float(s) / steps
		_bark(vox, a.lerp(b, t), lerpf(ra, rb, t), col)


## A slice of bark: a sphere of voxels whose colour runs in twisting grooves.
func _bark(vox: Dictionary, c: Vector3, r: float, col: Color) -> void:
	var ri := int(ceil(r))
	for dz in range(-ri, ri + 1):
		for dy in range(-ri, ri + 1):
			for dx in range(-ri, ri + 1):
				if dx * dx + dy * dy + dz * dz > r * r + 0.3:
					continue
				var k := Vector3i(roundi(c.x) + dx, roundi(c.y) + dy, roundi(c.z) + dz)
				var ang := atan2(float(dz), float(dx)) + k.y * 0.35
				var groove := sin(ang * 3.0) > 0.45
				var shade: Color = col * ((0.68 if groove else 1.0) * (0.9 + 0.2 * rng.randf()))
				shade.a = 1.0
				vox[k] = shade


## A clump of leaves. Neighbouring sprays rise and dip together, with gold
## on exposed tips and cooler greens in the hollows.
## `sq` squashes it flatter (a thorn tree's crown is a thin pad).
func _clump(vox: Dictionary, c: Vector3, r: float, palette: Array, sq := 0.86, underside := 1.0) -> void:
	var ri := int(ceil(r))
	for dz in range(-ri, ri + 1):
		for dy in range(-ri, ri + 1):
			for dx in range(-ri, ri + 1):
				var d := Vector3(dx, dy / sq, dz).length() / r
				if d > 0.94 + rng.randf() * 0.08:
					continue
				var yn := clampf(dy / (r * sq), -1.0, 1.0)
				var k := Vector3i(roundi(c.x) + dx, roundi(c.y) + dy, roundi(c.z) + dz)
				# Stagger pairs of voxels so the sprays don't line up in rows.
				var row := floori(k.z * 0.5)
				var spray := _spray_lift(Vector3i(floori((k.x + (row & 1)) * 0.5), roundi(c.y), row))
				var tone := yn * 0.78 + spray * 0.94 + (rng.randf() - 0.5) * 0.32
				var col: Color
				if tone > 0.68:
					col = palette[0]
				elif tone > 0.24:
					col = palette[1]
				elif tone > -0.24:
					col = palette[2]
				else:
					col = palette[3]
				col = col * (0.97 + 0.06 * rng.randf())
				col.a = 1.0
				# Trim recessed sprays at the rim after sampling the colour so the
				# next clump still draws the same random numbers.
				if d > 0.9 + 0.32 * spray or yn < -underside:
					continue
				vox[k] = col


## A fixed lift in -0.5..0.5 for a spray of leaves, the same wherever crowns overlap.
func _spray_lift(k: Vector3i) -> float:
	var h := (k.x * 73856093) ^ (k.y * 19349663) ^ (k.z * 83492791)
	return float(posmod(h, 1000)) / 1000.0 - 0.5


const LEAVES := [Color(1.0, 0.94, 0.31), Color(0.65, 0.80, 0.13), Color(0.25, 0.49, 0.11), Color(0.07, 0.28, 0.15)]
const WILLOW_LEAVES := [Color(0.84, 0.94, 0.42), Color(0.46, 0.80, 0.32), Color(0.20, 0.58, 0.30), Color(0.08, 0.36, 0.24)]
const BARK := Color(0.58, 0.34, 0.22)
const THORN_LEAVES := [Color(0.80, 0.84, 0.36), Color(0.48, 0.66, 0.22), Color(0.22, 0.46, 0.16), Color(0.10, 0.28, 0.12)]
const THORN_BARK := Color(0.40, 0.28, 0.22)
const FEVER_LEAVES := [Color(0.90, 0.96, 0.46), Color(0.62, 0.84, 0.30), Color(0.30, 0.58, 0.22), Color(0.12, 0.36, 0.16)]
const FEVER_BARK := Color(0.82, 0.84, 0.36)
## Bushes and trees the sim grows, by its kind names (from the view's get_plant_kinds): the
## trees are the canopy kinds. Filled in once the view exists.
var TREE_KINDS: Array = []
var STAND_KINDS: Array = []
## Drawn height of each kind's model at scale 1, metres (measured with --ruler). Kinds with no
## model of their own are drawn with the plain tree or bush and take its height.
const DRAWN_M := {"oak": 4.3, "willow": 4.5, "acacia": 3.7, "fever_tree": 5.0, "shrub": 0.81}


## The bush and tree kinds from the sim, canopy first.
func _load_plant_kinds() -> void:
	var kinds: Dictionary = view.get_plant_kinds()
	TREE_KINDS.clear()
	STAND_KINDS.clear()
	var bushes: Array = []
	for kname in kinds:
		match kinds[kname]["layer"]:
			"canopy":
				TREE_KINDS.append(kname)
			"shrub":
				bushes.append(kname)
	STAND_KINDS = TREE_KINDS + bushes


func _drawn_m(kind: String) -> float:
	if DRAWN_M.has(kind):
		return DRAWN_M[kind]
	return DRAWN_M["oak"] if TREE_KINDS.has(kind) else DRAWN_M["shrub"]


## One plant of a kind (a sim kind name), at a scale.
func _plant_vox(kind: String, scale: float) -> Dictionary:
	match kind:
		"oak": return _season(_tree(scale, LEAVES), "oak")
		"willow": return _season(_tree(scale, WILLOW_LEAVES), "willow")
		"acacia": return _thorn_tree(scale)
		"fever_tree": return _fever_tree(scale)
	if TREE_KINDS.has(kind):
		return _tree(scale, LEAVES)
	return _bush(scale)


## An umbrella thorn: a short trunk that forks low into a few limbs leaning out, under one wide,
## flat, thin crown.
func _thorn_tree(scale: float) -> Dictionary:
	var vox := {}
	var lean := Vector3(rng.randf_range(-0.35, 0.35), 1.0, rng.randf_range(-0.35, 0.35)).normalized()
	var fork := lean * rng.randf_range(4.0, 6.0) * scale
	_limb(vox, Vector3.ZERO, fork, 1.1 * scale, 0.9 * scale, THORN_BARK)
	var top := rng.randf_range(15.0, 18.0) * scale
	var reach := rng.randf_range(7.0, 9.0) * scale
	var limbs := rng.randi_range(3, 4)
	var a0 := rng.randf() * TAU
	var tips: Array[Vector3] = []
	for b in limbs:
		var a := a0 + TAU * (float(b) + rng.randf_range(-0.2, 0.2)) / limbs
		var out := Vector3(cos(a), 0, sin(a))
		var end := Vector3(fork.x, top + rng.randf_range(-1.0, 0.5) * scale, fork.z) + out * reach * rng.randf_range(0.5, 0.8)
		var mid := fork.lerp(end, 0.5) + out * reach * 0.12
		_limb(vox, fork, mid, 0.8 * scale, 0.6 * scale, THORN_BARK)
		_limb(vox, mid, end, 0.6 * scale, 0.5, THORN_BARK)
		tips.append(end)
	# The crown: flat pads over the limb tips and between them, all at about one height.
	var centre := Vector3(fork.x, top + 1.5 * scale, fork.z)
	_clump(vox, centre, reach * 0.55, THORN_LEAVES, 0.28)
	for t in tips:
		_clump(vox, Vector3(t.x, centre.y + rng.randf_range(-0.6, 0.4) * scale, t.z), rng.randf_range(3.5, 4.5) * scale, THORN_LEAVES, 0.3)
	return vox


## A fever tree: a tall, straight, yellow-green trunk, steep limbs and a light, open crown of
## small sprays.
func _fever_tree(scale: float) -> Dictionary:
	var vox := {}
	var lean := Vector3(rng.randf_range(-0.15, 0.15), 1.0, rng.randf_range(-0.15, 0.15)).normalized()
	var p := lean * rng.randf_range(14.0, 17.0) * scale
	_limb(vox, Vector3.ZERO, p, 1.3 * scale, 0.9 * scale, FEVER_BARK)
	var a0 := rng.randf() * TAU
	var limbs := rng.randi_range(4, 5)
	for b in limbs:
		var a := a0 + TAU * (float(b) + rng.randf_range(-0.2, 0.2)) / limbs
		var out := Vector3(cos(a), rng.randf_range(1.0, 1.6), sin(a)).normalized()
		var from := p - lean * rng.randf_range(0.0, 4.0) * scale
		var end := from + out * rng.randf_range(7.0, 10.0) * scale
		_limb(vox, from, end, 0.7 * scale, 0.5, FEVER_BARK)
		# Thin, flat sprays in tiers, with sky between them.
		_clump(vox, end + Vector3(0, 0.5, 0), rng.randf_range(2.4, 3.2) * scale, FEVER_LEAVES, 0.35)
		if rng.randf() < 0.5:
			_clump(vox, from.lerp(end, 0.55), rng.randf_range(1.8, 2.4) * scale, FEVER_LEAVES, 0.35)
	return vox


## An old tree: flared roots, a leaning, twisting trunk, limbs that fork, and leafy clumps at
## their tips held up off the trunk, so the limbs show under the canopy.
func _tree(scale: float, leaves: Array) -> Dictionary:
	var vox := {}
	var trunk_r := 1.5 * scale
	for _r in rng.randi_range(3, 5):
		var a := rng.randf() * TAU
		var l := rng.randf_range(3.0, 5.5) * scale
		_limb(vox, Vector3(0, 2.5, 0), Vector3(cos(a) * l, -0.5, sin(a) * l), trunk_r * 0.75, 0.7, BARK * 0.85)
	var p := Vector3.ZERO
	var lean := Vector3(rng.randf_range(-0.6, 0.6), 1.0, rng.randf_range(-0.6, 0.6)).normalized()
	var trunk_len := rng.randf_range(12.0, 17.0) * scale
	var r := trunk_r
	for s in 4:
		var turn := Vector3(rng.randf_range(-0.5, 0.5), 0, rng.randf_range(-0.5, 0.5))
		var np := p + (lean + turn).normalized() * trunk_len / 4.0
		_limb(vox, p, np, r, r * 0.88, BARK)
		p = np
		r *= 0.88
	var tips: Array[Vector3] = []
	var limbs := rng.randi_range(3, 4)
	var a0 := rng.randf() * TAU
	for b in limbs:
		var a := a0 + TAU * (float(b) + rng.randf_range(-0.2, 0.2)) / limbs
		var out := Vector3(cos(a), rng.randf_range(0.35, 0.75), sin(a)).normalized()
		var len := rng.randf_range(6.0, 9.0) * scale
		var mid := p + out * len * 0.5 + Vector3(0, rng.randf_range(-0.5, 1.0), 0)
		var end := p + out * len + Vector3(0, rng.randf_range(0.5, 2.5), 0)
		_limb(vox, p, mid, r * 0.8, r * 0.55, BARK)
		_limb(vox, mid, end, r * 0.55, 0.7, BARK)
		tips.append(end)
		# A fork off the middle of the limb.
		var side := out.cross(Vector3.UP).normalized() * (1.0 if rng.randf() < 0.5 else -1.0)
		var fork := mid + (side + Vector3(0, 0.9, 0)).normalized() * rng.randf_range(3.0, 5.0) * scale
		_limb(vox, mid, fork, r * 0.45, 0.6, BARK)
		tips.append(fork)
	tips.append(p + Vector3(0, 4.0 * scale, 0))
	for t in tips:
		_clump(vox, t + Vector3(0, 2.0, 0), rng.randf_range(3.6, 5.0) * scale, leaves, 0.86, 0.57)
	# Keep the middle shallow so the forks show below the leaves.
	var mid_c := Vector3.ZERO
	for t in tips:
		mid_c += t
	mid_c /= tips.size()
	_clump(vox, mid_c + Vector3(0, 2.0, 0), 5.0 * scale, leaves, 0.86, 0.38)
	return vox


## A tree's leaves for the season the sim is in: only the share still on stays, and while they
## are turning they go yellow, orange and russet; bare branches show the rest of the year.
func _season(vox: Dictionary, kind: String) -> Dictionary:
	var lf: Vector2 = leaves.get(kind, Vector2(1, 0))
	if lf.x >= 0.999 and lf.y < 0.5:
		return vox
	var out := {}
	for k in vox:
		var c: Color = vox[k]
		var leaf := c.g >= c.r * 0.85 or c.r > 0.85
		if not leaf:
			out[k] = c
			continue
		if rng.randf() > lf.x:
			continue
		if lf.y > 0.5:
			var t: Color = AUTUMN[clampi(int((1.0 - c.v) * 3.0 + rng.randf() * 1.2), 0, 3)] * (0.9 + 0.2 * rng.randf())
			t.a = 1.0
			out[k] = t
		else:
			out[k] = c
	return out


const AUTUMN := [Color(1.0, 0.82, 0.26), Color(0.98, 0.56, 0.14), Color(0.84, 0.32, 0.12), Color(0.56, 0.20, 0.12)]


func _bush(scale: float) -> Dictionary:
	var vox := {}
	for _k in rng.randi_range(2, 3):
		var c := Vector3(rng.randf_range(-2.0, 2.0) * scale, 2.0 * scale, rng.randf_range(-2.0, 2.0) * scale)
		_clump(vox, c, rng.randf_range(2.5, 3.6) * scale, LEAVES)
	return vox


const STONES := [Color(0.98, 0.86, 0.70), Color(0.90, 0.74, 0.62), Color(0.78, 0.64, 0.58)]
const MOSS := Color(0.54, 0.74, 0.18)
const SNOW := Color(0.93, 0.95, 1.0)
const REED := Color(0.40, 0.64, 0.20)
const PLUME := Color(0.46, 0.34, 0.30)
const CHAR := Color(0.09, 0.085, 0.085)
const SCORCH := [Color(0.52, 0.32, 0.14), Color(0.40, 0.24, 0.11), Color(0.28, 0.18, 0.10), Color(0.18, 0.12, 0.08)]
const FLAME := [Color(1.0, 0.95, 0.55), Color(1.0, 0.74, 0.22), Color(0.98, 0.45, 0.10), Color(0.78, 0.20, 0.06)]
const SMOKE := Color(0.52, 0.50, 0.50)


func _boulder(r: float, tint := Color(-1, 0, 0), snow := 0.0) -> Dictionary:
	var vox := {}
	var ri := int(ceil(r))
	var squash := rng.randf_range(0.7, 0.9)
	var lumps := []
	for _k in 3:
		lumps.append(Vector3(rng.randf_range(-r, r) * 0.35, 0, rng.randf_range(-r, r) * 0.35))
	for dz in range(-ri - 2, ri + 3):
		for dy in range(0, ri + 1):
			for dx in range(-ri - 2, ri + 3):
				var best := 9.0
				for l in lumps:
					best = minf(best, Vector3(dx - l.x, dy / squash, dz - l.z).length() / r)
				if best > 0.95 + rng.randf() * 0.04:
					continue
				var col: Color = STONES[rng.randi() % 3] * (0.95 + 0.1 * rng.randf())
				if tint.r >= 0.0:
					col = tint * ([1.08, 0.95, 0.82][rng.randi() % 3] * (0.95 + 0.1 * rng.randf()))
				if dy / (r * squash) > 0.55 and rng.randf() < 0.6 and (specimen == "" or moss):
					col = MOSS * (0.85 + 0.3 * rng.randf())
				# Snow settles on the top, more of the stone the deeper it lies.
				if snow > 2.0 and dy / (r * squash) > 0.75 - clampf(snow / 60.0, 0.0, 0.45):
					col = SNOW * (0.92 + 0.08 * rng.randf())
				col.a = 1.0
				vox[Vector3i(dx, dy, dz)] = col
	return vox


func _place_voxels(root: Node3D, vox: Dictionary, at: Vector3, yaw: float) -> MeshInstance3D:
	var mi := MeshInstance3D.new()
	mi.mesh = _voxel_mesh(vox, VOX)
	mi.material_override = _mat("res://corner/voxel.gdshader")
	# Turn in quarter steps only, so voxel faces stay on the grid like the ground.
	mi.transform = Transform3D(Basis(Vector3.UP, snappedf(yaw, PI * 0.5)), at)
	root.add_child(mi)
	stats["voxel_tris"] = stats.get("voxel_tris", 0) + (mi.mesh as ArrayMesh).surface_get_array_index_len(0) / 3
	return mi


## Trees and bushes where the sim has canopy. Each one's age comes from its cell's stand (the
## sim's mean age there, each plant a little older or younger than the mean), and its height and
## crown from the sim's growth curve for that age. As many stand as the cell's cover holds crowns
## of that size, kept apart so canopies do not merge into one mass.
func _build_trees(root: Node3D, n: int, stands: Dictionary) -> void:
	var placed: Array = []  # [where, crown radius]
	for kind in STAND_KINDS:
		var field: PackedFloat32Array = stands[kind]
		var ages: PackedByteArray = view.get_age(day, kind)
		# Drawn height of the model at scale 1, metres (measured with --ruler).
		var unit: float = _drawn_m(kind)
		var cells: Array = []
		var total := 0.0
		for z in CELLS:
			for x in CELLS:
				var ci := (window.y + z) * n + window.x + x
				var c := field[ci]
				if c > 0.0:
					total += c * 16.0
					cells.append([x, z, c, float(ages[ci]) if ci < ages.size() else 0.0])
		var count := 0
		var tries := 0
		while total > 0.0 and tries < 3000 and not cells.is_empty():
			tries += 1
			var pick: Array = cells[rng.randi() % cells.size()]
			if rng.randf() > pick[2]:
				continue
			# Plants in one stand differ in age around its mean.
			var age: float = pick[3] * rng.randf_range(0.5, 1.5)
			var size: Vector2 = view.get_plant_size(kind, age)
			var r := size.y * 0.5
			var p := Vector3((pick[0] + rng.randf()) * 4.0 - L * 0.5, 0, (pick[1] + rng.randf()) * 4.0 - L * 0.5)
			if absf(p.x) > L * 0.5 - 1.0 or absf(p.z) > L * 0.5 - 1.0 or _wet_at(p) or _chan_at(p):
				continue
			# Keep off the very edge of a ledge, and apart from other crowns.
			var ok := true
			for o in placed:
				if Vector2(o[0].x - p.x, o[0].z - p.z).length() < (o[1] + r) * 0.8:
					ok = false
					break
			for d in [Vector3(1, 0, 0), Vector3(-1, 0, 0), Vector3(0, 0, 1), Vector3(0, 0, -1)]:
				if absf(_height_at(p + d * 0.8) - _height_at(p)) > 0.3:
					ok = false
			if not ok:
				continue
			p.y = _height_at(p)
			placed.append([p, r])
			total -= PI * r * r
			var use_mesh := painted and _burn_at(p) == 0
			var vox := {} if use_mesh else _plant_vox(kind, size.x / unit)
			# Trees sway slower on their springs than bushes when the ground shakes.
			var yaw := rng.randf() * TAU
			var plant: MeshInstance3D
			if use_mesh:
				plant = MeshInstance3D.new()
				plant.mesh = Painted.new().plant(kind, size, leaves.get(kind, Vector2(1, 0)), hash([seed, kind, p]), not TREE_KINDS.has(kind))
				plant.material_override = _mat(PAINT_MAT)
				plant.transform = Transform3D(Basis(Vector3.UP, yaw), p)
				root.add_child(plant)
			else:
				plant = _place_voxels(root, vox, p, yaw)
			live_plants.append([plant, 6.0 if TREE_KINDS.has(kind) else 14.0])
			if use_mesh:
				var bounds := plant.mesh.get_aabb()
				_measure(kind, p, bounds.end.y, maxf(bounds.size.x, bounds.size.z))
			else:
				_measure_voxels(kind, vox, p)
			count += 1
		stats[kind] = "%d, %.0f m2 of cover left unplaced" % [count, maxf(total, 0.0)]

	if painted and not placed.is_empty():
		# Sky occlusion near roots is strongest at the foot of the trunk.
		# Use each plant's actual position and crown radius on the fine grid.
		root_shade.resize(F * F)
		root_shade.fill(0)
		for plant in placed:
			var p: Vector3 = plant[0]
			var r: float = plant[1]
			var reach := maxf(C, r * 0.86)
			var centre := Vector2i((p.x + L*0.5) / C, (p.z + L*0.5) / C)
			var steps := ceili(reach / C)
			for z in range(maxi(centre.y-steps, 0), mini(centre.y+steps+1, F)):
				for x in range(maxi(centre.x-steps, 0), mini(centre.x+steps+1, F)):
					var i := z*F+x
					if wet[i]:
						continue
					var delta := _pos(x,z) + Vector3.UP * H[i] - p
					var t := clampf(delta.length_squared() / (reach * reach), 0.0, 1.0)
					root_shade[i] = maxi(root_shade[i], roundi(255.0 * (1.0-t) / (1.0+7.0*t)))
		var shade := Image.create_from_data(F, F, false, Image.FORMAT_R8, root_shade)
		turf_material.set_shader_parameter("root_shade", ImageTexture.create_from_image(shade))
		turf_material.set_shader_parameter("root_span", L)


func _place_stone(root: Node3D, vox: Dictionary, p: Vector3) -> void:
	if not painted:
		_place_voxels(root, vox, p, 0.0)
		return
	var bounds := AABB()
	for k in vox:
		bounds = bounds.expand(Vector3(k) * VOX)
	var scale := bounds.size * 0.5 + Vector3.ONE * VOX * 0.5
	var centre := p + bounds.get_center()
	if not scarp_vertices.is_empty():
		# The contact point lies under the centre of the irregular stone.
		centre.y = _height_at(centre) + 0.18 * scale.y
	if _wet_at(p):
		# Seat the stone in the lake bed and darken its wet surface.
		centre.y -= scale.y * 0.46
	var xf := Transform3D(Basis(Vector3.UP, p.x + p.z) * Basis.from_scale(scale), centre)
	var tint := _img_at(rock_img, p).lerp(Color("52645a") if _wet_at(p) else Color("93887a"), 0.64)
	var shape := Painted.new()
	if not scarp_vertices.is_empty():
		var layer: Array = _bands(p, p.y, p.y - 0.01)[0]
		tint = layer[2]
	_multimesh(root, shape.stone(47 if scarp_vertices.is_empty() else hash([seed, p])), [xf], [tint], true, PAINT_MAT)


# Loose rock collects on a shelf, not halfway down an uninterrupted face.
func _has_footing(x: int, z: int) -> bool:
	if scarp_vertices.is_empty():
		return true
	var i := z * F + x
	var low := minf(H[i], H[i - 1]) if x > 0 else H[i]
	if x < F - 1:
		low = minf(low, H[i + 1])
	if z > 0:
		low = minf(low, H[i - F])
	if z < F - 1:
		low = minf(low, H[i + F])
	return H[i] - low < C * 0.72


## Boulders on bare rock, below ledges and in the water.
func _build_boulders(root: Node3D, n: int, outcrop: PackedByteArray) -> void:
	var spots: Array[Vector3] = []
	for z in CELLS:
		for x in CELLS:
			if outcrop[(window.y + z) * n + window.x + x] == 1:
				if not _has_footing(x * SUB + SUB / 2, z * SUB + SUB / 2):
					continue
				spots.append(Vector3((x + 0.5) * 4.0 - L * 0.5, 0, (z + 0.5) * 4.0 - L * 0.5))
	var feet := 0
	var tries := 0
	while feet < feet_max and tries < 6000:
		tries += 1
		var x := rng.randi_range(2, F - 3)
		var z := rng.randi_range(2, F - 3)
		var i := z * F + x
		if wet[i] == 1 or not _has_footing(x, z):
			continue
		# At the foot of a ledge: a neighbour two columns away stands a ledge higher.
		for d in [Vector2i(2, 0), Vector2i(-2, 0), Vector2i(0, 2), Vector2i(0, -2)]:
			if H[(z + d.y) * F + x + d.x] > H[i] + LEDGE * 0.6:
				spots.append(_pos(x, z))
				feet += 1
				break
	var stones := 0
	tries = 0
	while stones < 5 and tries < 4000:
		tries += 1
		var x := rng.randi_range(2, F - 3)
		var z := rng.randi_range(2, F - 3)
		if wet[z * F + x] == 1 and bank_d[z * F + x] > 0.2 and churn[z * F + x] < 0.3:
			var p := _pos(x, z)
			p.y = H[z * F + x] - 0.05
			var mi := _boulder(rng.randf_range(2.0, 3.0), _img_at(rock_img, p), _snow_at(p))
			_place_stone(root, mi, p)
			stones += 1
	for s in spots:
		s.y = _height_at(s) - 0.05
		var bv := _boulder(rng.randf_range(3.0, 6.0), _img_at(rock_img, s), _snow_at(s))
		_place_stone(root, bv, s)
		_measure_voxels("boulder", bv, s)
	stats["boulders"] = spots.size() + stones


## Springs, where the sim has them: groundwater that ran into rock it cannot pass (or a fault)
## comes up here. A small clear pool on the flattest spot of the cell, sand boiling at its eye,
## mossy stones round the rim, and a trickle running downhill until it meets the brook.
func _build_springs(root: Node3D, n: int, springs: PackedByteArray) -> void:
	var found := 0
	for zc in CELLS:
		for xc in CELLS:
			if springs.size() <= (window.y + zc) * n + window.x + xc or springs[(window.y + zc) * n + window.x + xc] == 0:
				continue
			# The flattest dry fine column in the cell's middle.
			var best := Vector2i(-1, -1)
			var best_v := 1e9
			for z in range(zc * SUB + 3, zc * SUB + SUB - 3):
				for x in range(xc * SUB + 3, xc * SUB + SUB - 3):
					if x < 2 or z < 2 or x > F - 3 or z > F - 3 or wet[z * F + x] == 1:
						continue
					var lo := 1e9
					var hi := -1e9
					for dz in range(-2, 3):
						for dx in range(-2, 3):
							var h := H[(z + dz) * F + x + dx]
							lo = minf(lo, h)
							hi = maxf(hi, h)
					if hi - lo < best_v:
						best_v = hi - lo
						best = Vector2i(x, z)
			if best.x < 0:
				continue
			var top := -1e9
			for dz in range(-2, 3):
				for dx in range(-2, 3):
					top = maxf(top, H[(best.y + dz) * F + best.x + dx])
			var p := _pos(best.x, best.y)
			p.y = top + 0.02
			var r := 4.6 * C
			for dz in range(-6, 7):
				for dx in range(-6, 7):
					if Vector2(dx, dz).length() <= 5.4:
						spring_cols[(best.y + dz) * F + best.x + dx] = true
			var pool := MeshInstance3D.new()
			var pm := PlaneMesh.new()
			pm.size = Vector2(2 * r, 2 * r)
			pool.mesh = pm
			var mat := _mat("res://corner/spring.gdshader")
			mat.set_shader_parameter("mode", 0)
			pool.material_override = mat
			pool.position = p
			# PlaneMesh UV runs 0..1; the shader wants -1..1.
			root.add_child(pool)
			# Stones round the rim.
			for k in 9:
				var ang := TAU * k / 9.0 + rng.randf() * 0.4
				var sp := p + Vector3(cos(ang), 0, sin(ang)) * (r + 0.08)
				sp.y = _height_at(sp) - 0.04
				_place_voxels(root, _boulder(rng.randf_range(1.6, 2.6), _img_at(rock_img, sp) * Color(0.55, 0.66, 0.45)), sp, rng.randf() * TAU)
			_trickle(root, best, p.y)
			found += 1
	stats["springs"] = found


## The run-off from a spring: down the steepest fine column, step by step, until the brook.
func _trickle(root: Node3D, from: Vector2i, y0: float) -> void:
	var pts: Array[Vector3] = []
	var at := from
	var y := y0
	for step in 40:
		var p := _pos(at.x, at.y)
		p.y = maxf(_height_at(p), y - 0.6) + 0.03
		y = p.y
		pts.append(p)
		spring_cols[at.y * F + at.x] = true
		if wet[at.y * F + at.x] == 1 and step > 0:
			break
		var nxt := at
		var lo := H[at.y * F + at.x] + 0.001
		for d in [Vector2i(1, 0), Vector2i(-1, 0), Vector2i(0, 1), Vector2i(0, -1), Vector2i(1, 1), Vector2i(-1, -1), Vector2i(1, -1), Vector2i(-1, 1)]:
			var q: Vector2i = at + d
			if q.x < 0 or q.y < 0 or q.x >= F or q.y >= F:
				continue
			if H[q.y * F + q.x] < lo:
				lo = H[q.y * F + q.x]
				nxt = q
		if nxt == at:
			break
		at = nxt
	if pts.size() < 2:
		return
	var st := SurfaceTool.new()
	st.begin(Mesh.PRIMITIVE_TRIANGLES)
	var w := 0.16
	var along := 0.0
	for k in pts.size() - 1:
		var a := pts[k]
		var b := pts[k + 1]
		var dir := (b - a)
		var side := Vector3(-dir.z, 0, dir.x).normalized() * w
		var l2 := along + dir.length()
		var quad := [[a - side, Vector2(-1, along)], [a + side, Vector2(1, along)], [b + side, Vector2(1, l2)], [b - side, Vector2(-1, l2)]]
		for idx in [0, 1, 2, 0, 2, 3]:
			st.set_uv(quad[idx][1])
			st.add_vertex(quad[idx][0])
		along = l2
	var run := MeshInstance3D.new()
	run.mesh = st.commit()
	var mat := _mat("res://corner/spring.gdshader")
	mat.set_shader_parameter("mode", 1)
	run.material_override = mat
	root.add_child(run)


# ---------------------------------------------------------------------------------------------
# Scatter: grass tufts, flowers, pebbles


## `sway`, if given, holds per instance (origin height above ground, stem height, stiffness, 1):
## those bend in the sim's wind.
func _multimesh(root: Node3D, mesh: Mesh, xf: Array, cols: Array, shadows: bool, shader := "res://corner/tuft.gdshader", sway: Array = []) -> MultiMeshInstance3D:
	var mm := MultiMesh.new()
	mm.transform_format = MultiMesh.TRANSFORM_3D
	mm.use_colors = true
	mm.use_custom_data = not sway.is_empty()
	mm.mesh = mesh
	mm.instance_count = xf.size()
	for k in xf.size():
		mm.set_instance_transform(k, xf[k])
		mm.set_instance_color(k, cols[k])
		if mm.use_custom_data:
			mm.set_instance_custom_data(k, sway[k])
	var mi := MultiMeshInstance3D.new()
	mi.multimesh = mm
	var mat := _mat(shader)
	if mm.use_custom_data and wind_tex != null:
		mat.set_shader_parameter("wind_tex", wind_tex)
		mat.set_shader_parameter("wind_origin", Vector2(-L * 0.5 - 4.0, -L * 0.5 - 4.0))
		mat.set_shader_parameter("wind_span", 4.0 * (CELLS + 2))
		mat.set_shader_parameter("wind_to", wind_to)
	mi.material_override = mat
	mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_ON if shadows else GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	root.add_child(mi)
	return mi


func _petal(noise: FastNoiseLite, p: Vector3, drift: float) -> Color:
	var petals := [Color(0.80, 0.42, 0.94), Color(0.98, 0.56, 0.80), Color(1.0, 0.97, 0.86), Color(1.0, 0.86, 0.22)]
	if noise.get_noise_2d(p.x * 0.6, p.z * 0.6 + 50.0) > 0.25:
		return petals[3]
	return petals[0 if drift > 0.42 else (2 if drift < 0.28 else 1)]


func _build_scatter(root: Node3D, grass: PackedFloat32Array, rock := PackedFloat32Array()) -> void:
	var noise := FastNoiseLite.new()
	noise.seed = seed + 5
	noise.frequency = 0.25
	var box := BoxMesh.new()
	box.size = Vector3.ONE
	var tuft_xf: Array = []
	var tuft_s: Array = []
	var flower_s: Array = []
	var reed_s: Array = []
	var plume_s: Array = []
	var tuft_c: Array = []
	var flower_xf: Array = []
	var flower_c: Array = []
	var pebble_xf: Array = []
	var pebble_c: Array = []
	var reed_xf: Array = []
	var reed_c: Array = []
	var plume_xf: Array = []
	var plume_c: Array = []
	var dry := Color(0.90, 0.72, 0.24)
	var lush := Color(0.50, 0.72, 0.18)
	var gold := Color(1.0, 0.80, 0.22)
	var deep := Color(0.22, 0.54, 0.18)
	if painted:
		dry = Color("dab767")
		lush = Color("c7bf58")
		deep = Color("9aab47")
	for z in F:
		for x in F:
			var i := z * F + x
			var p := _pos(x, z)
			var h := H[i]
			if spring_cols.has(i) or not _has_footing(x, z):
				continue
			# Reeds: tall stems with a plume, where the sim grows them, standing in water too.
			# The sim's reed cover is the share of its cell that reeds hold: they stand in their own
			# cell (edges wobbled so cells don't show as squares), in patches covering that share,
			# dense inside a patch, with grass between.
			var wob := Vector3(noise.get_noise_2d(p.x * 0.9, p.z * 0.9 + 70.0), 0, noise.get_noise_2d(p.x * 0.9 + 70.0, p.z * 0.9)) * 1.2
			var rd := _cell_at(reed_img, p + wob).r if reed_img != null else 0.0
			var reed_patch := clampf(noise.get_noise_2d(p.x * 1.3 + 40.0, p.z * 1.3) * 1.4 + 0.5, 0.0, 1.0)
			# In water they keep to the shallows near the bank.
			var shallow := wet[i] == 0 or bank_d[i] < 0.3
			if shallow and reed_patch < rd and _snow_at(p) < 25.0 and rng.randf() < 0.45:
				for _k in rng.randi_range(1, 2):
					# The stand's age sets how tall its shoots grow (the sim's growth curve);
					# stems in a stand differ.
					var tall: float = view.get_plant_size("reed", _cell_at(reed_img, p + wob).g * 255.0).x * rng.randf_range(0.55, 1.05)
					var base := h + (WATER_DEPTH if wet[i] == 1 else 0.0) * 0.0
					var q := p + Vector3(rng.randf_range(-0.12, 0.12), base + tall * 0.5, rng.randf_range(-0.12, 0.12))
					var lean := Basis(Vector3(rng.randf_range(-1, 1), 0, rng.randf_range(-1, 1)).normalized(), rng.randf_range(0.0, 0.18))
					reed_xf.append(Transform3D(lean * Basis.from_scale(Vector3(0.035, tall, 0.035)), q))
					_measure("reed", Vector3(q.x, base, q.z), tall, 0.035)
					reed_s.append(Color(tall * 0.5, tall, 1.0, 1.0))
					var rc := REED.lerp(Color(0.66, 0.62, 0.36), rng.randf() * 0.5) * (0.85 + 0.3 * rng.randf())
					if painted:
						var meadow := Color("c9b858").lerp(Color("8da442"), green[i])
						rc = rc.lerp(meadow, 0.78 * (1.0 - marsh[i]) if wet[i] == 0 else 0.0)
					rc.a = 1.0
					reed_c.append(rc)
					if rng.randf() < 0.3:
						plume_xf.append(Transform3D(lean * Basis.from_scale(Vector3(0.07, 0.2, 0.07)), q + lean * Vector3(0, tall * 0.5 + 0.08, 0)))
						plume_s.append(Color(tall + 0.08, tall, 1.0, 1.0))
						var pc := PLUME * (0.85 + 0.3 * rng.randf())
						if painted:
							pc = pc.lerp(rc.lerp(Color("f6d381"), 0.45), 0.82)
						pc.a = 1.0
						plume_c.append(pc)
			if wet[i] == 1:
				continue
			# Pebbles along banks and at the feet of ledges.
			var by_drop := false
			var bank := false
			for d in [Vector2i(1, 0), Vector2i(-1, 0), Vector2i(0, 1), Vector2i(0, -1)]:
				var nx: int = x + d.x
				var nz: int = z + d.y
				if nx >= 0 and nz >= 0 and nx < F and nz < F and (H[nz * F + nx] > h + 0.3 or wet[nz * F + nx] == 1):
					by_drop = true
					bank = bank or wet[nz * F + nx] == 1
			if by_drop and rng.randf() < 0.35 and specimen == "":
				var s := rng.randf_range(0.07, 0.16)
				pebble_xf.append(Transform3D(Basis.from_scale(Vector3(s, s * 0.6, s * rng.randf_range(0.8, 1.3))), p + Vector3(rng.randf_range(-0.1, 0.1), h + s * 0.25, rng.randf_range(-0.1, 0.1))))
				var c: Color = STONES[rng.randi() % 3]
				if painted:
					var t: Transform3D = pebble_xf[-1]
					t.basis = Basis(Vector3.UP, 6.28 * s * 10.0) * t.basis.scaled(Vector3(2.5, 2.1, 2.3))
					pebble_xf[-1] = t
					c = c.lerp(_img_at(rock_img, p), 0.24)
				pebble_c.append(c)
			# Follow the plants' response to fertile soil (cover), root moisture and
			# seasonal warmth (greenness). Sample before the ground's pixel speckle.
			var cv := _bilerp(grass, x, z)
			var soil := 1.0 - _bilerp(rock, x, z) if not rock.is_empty() else 1.0
			var sn := _snow_at(p)
			var exposed := clampf(1.0 - sn / 25.0, 0.0, 1.0)
			var room := soil * (0.25 if bank or chan[i] == 1 else 1.0)
			# A single soft-edged drift across several metres. It modulates the
			# stand, never adds blades to empty ground.
			var patch := smoothstep(0.35, 0.95, cv * soil * (0.75 + 0.25 * green[i]))
			var density := cv * room * exposed * lerpf(1.2, 2.9, patch)
			var per := int(density + rng.randf())
			if per > 0:
				var growth := cv * room * (0.55 + 0.45 * green[i])
				# Full height for the grass's age (the sim's growth curve), as much of it as
				# this spot's soil, water and season let it reach.
				var full: float = view.get_plant_size("grass", _cell_at(reed_img, p).b * 255.0).x if reed_img != null else 0.6
				var height := full * (0.3 + 0.7 * growth) * (0.8 + 0.2 * patch) * exposed
				var blade := dry.lerp(lush, green[i])
				blade = blade.lerp(gold, (1.0 - patch) * (1.0 - growth) * 0.48)
				blade = blade.lerp(deep, patch * growth * 0.68)
				if painted and root_shade.size() == F * F:
					blade = blade.lerp(blade * Color("789497"), root_shade[i] / 255.0)
				blade = blade.lerp(SNOW, 1.0 - exposed)
				# Ash settles on the blades: a few mm greys them, a couple of cm buries their colour.
				if ash_img != null and specimen == "":
					blade = blade.lerp(TEPHRA, clampf(_cell_at(ash_img, p).r * 255.0 / 20.0, 0.0, 0.85))
				# Burnt: black stubble, browning back toward the grass as the scar ages.
				var bc := _burn_at(p)
				if bc > 0:
					blade = blade.lerp(CHAR, 0.92 if bc == 255 else 0.92 * (1.0 - bc / 240.0))
				for _k in per:
					var w := rng.randf_range(0.07, 0.1) * (1.6 if painted else 1.0)
					var tall := height * rng.randf_range(0.93, 1.07)
					var q := p + Vector3(rng.randf_range(-0.12, 0.12), h + tall * 0.5, rng.randf_range(-0.12, 0.12))
					tuft_xf.append(Transform3D(Basis.from_scale(Vector3(w, tall, w)), q))
					_measure("grass", Vector3(q.x, h, q.z), tall, w)
					tuft_s.append(Color(tall * 0.5, tall, 0.7, 1.0))
					tuft_c.append(blade)
			# Flowers in drifts.
			var drift := noise.get_noise_2d(p.x * 1.7 + 100.0, p.z * 1.7)
			if drift > 0.18 and rng.randf() < (drift - 0.18) * 3.0 and cv > 0.2 and specimen == "" and sn < 2.0:
				var s := rng.randf_range(0.07, 0.11)
				var petal := _petal(noise, p, drift)
				var fy := rng.randf_range(0.14, 0.26)
				if painted:
					fy += 0.28 * cv * exposed
					s *= 1.42
				flower_xf.append(Transform3D(Basis.from_scale(Vector3(s, s, s)), p + Vector3(rng.randf_range(-0.1, 0.1), h + fy, rng.randf_range(-0.1, 0.1))))
				flower_s.append(Color(fy, fy, 0.8, 1.0))
				flower_c.append(petal * (0.9 + 0.2 * rng.randf()))
				if painted and drift > 0.34 and room > 0.5:
					# A smaller flower on the same tuft, leaning out of its shade.
					var head: Transform3D = flower_xf[-1]
					head.basis = head.basis.scaled(Vector3.ONE * 0.67)
					head.origin += Vector3(cos(i), -0.32, sin(i)) * s * 1.25
					flower_xf.append(head)
					flower_s.append(Color(fy - s * 0.4, fy, 0.8, 1.0))
					flower_c.append(petal.lerp(Color("fff6d4"), 0.40))
	var reed_shader := "res://corner/tuft.gdshader" if painted else "res://corner/voxel.gdshader"
	var blades: Mesh = Painted.new().blades() if painted else box
	_multimesh(root, blades, tuft_xf, tuft_c, false, "res://corner/tuft.gdshader", tuft_s)
	_multimesh(root, Painted.new().bloom() if painted else box, flower_xf, flower_c, false, "res://corner/tuft.gdshader", flower_s)
	_multimesh(root, Painted.new().stone() if painted else _pebble_mesh(), pebble_xf, pebble_c, true, PAINT_MAT if painted else "res://corner/voxel.gdshader")
	_multimesh(root, Painted.new().blades(true) if painted else box, reed_xf, reed_c, not painted, reed_shader, reed_s)
	_multimesh(root, box, plume_xf, plume_c, not painted, reed_shader, plume_s)
	stats["reeds"] = reed_xf.size()
	stats["tufts"] = tuft_xf.size()
	stats["flowers"] = flower_xf.size()
	stats["pebbles"] = pebble_xf.size()


# ---------------------------------------------------------------------------------------------
# Stills and frame times


func _capture() -> void:
	DirAccess.make_dir_recursive_absolute(capture_dir)
	var shots := [
		["corner", _zi(3), 0.0, Vector2.ZERO],
		["corner-turned", _zi(3), 90.0, Vector2.ZERO],
		["close", _zi(5), 0.0, Vector2.ZERO],
		["whole", _zi(1), 0.0, Vector2.ZERO],
		["far", 0, 0.0, Vector2.ZERO],
	]
	if specimen == "":
		# Wider: the land around the corner, out to most of the map.
		shots.append(["around", _stop_near(4.0), 0.0, Vector2.ZERO])
		shots.append(["land", _stop_near(2.0), 0.0, Vector2.ZERO])
	for kind in ruler_at:
		shots.append(["ruler-" + kind, _zi(4), 0.0, Vector2.ZERO])
	if specimen != "":
		shots = [["specimen", zoom_i, 0.0, Vector2.ZERO], ["turned", zoom_i, 90.0, Vector2.ZERO], ["close", 5, 0.0, Vector2.ZERO]]
	elif scarp:
		shots = [["scarp", _zi(0), 0.0, Vector2.ZERO], ["scarp-wall", _zi(2), 0.0, Vector2.ZERO], ["scarp-close", _zi(4), 0.0, Vector2.ZERO], ["scarp-turned", _zi(0), 45.0, Vector2.ZERO]]
	# Close-up on a fall if there is one.
	var fall_at := Vector3.ZERO
	if not falls.is_empty():
		fall_at = falls[falls.size() / 2][0]
	var base_yaw := yaw_deg
	var base_focus := focus
	for s in shots:
		zoom_i = s[1]
		yaw_deg = base_yaw + s[2]
		focus = base_focus
		if s[0] == "close" and not falls.is_empty():
			focus = fall_at
		if s[0].begins_with("ruler-"):
			focus = ruler_at[s[0].trim_prefix("ruler-")]
		_place_camera()
		for _f in 8:
			await RenderingServer.frame_post_draw
		var img := get_viewport().get_texture().get_image()
		img.save_png(capture_dir.path_join(s[0] + ".png"))
		post.set_shader_parameter("grade", false)
		post.set_shader_parameter("blur_px", 0.0)
		for _f in 3:
			await RenderingServer.frame_post_draw
		if s[0] == "corner" or s[0] == "specimen":
			get_viewport().get_texture().get_image().save_png(capture_dir.path_join("corner-raw.png"))
		post.set_shader_parameter("grade", true)
		post.set_shader_parameter("blur_px", EDGE_BLUR if specimen == "" else 0.0)
	for h in capture_hours:
		hour = h
		_relight()
		zoom_i = _zi(3)
		yaw_deg = base_yaw
		focus = base_focus
		_place_camera()
		for _f in 8:
			await RenderingServer.frame_post_draw
		get_viewport().get_texture().get_image().save_png(capture_dir.path_join("hour-%05.2f.png" % h))
	if clip_frames > 0:
		clip_on = true
		zoom_i = _zi(5)
		yaw_deg = base_yaw
		focus = base_focus
		# On a day with weather in this corner, the clip watches it happen from the start.
		if specimen == "" and (live_bolt != null or live_flood != null or quake_body != null):
			zoom_i = _zi(2)
			if live_bolt != null:
				focus = live_flash.position - Vector3(0, 1.5, 0)
			elif live_flood != null:
				zoom_i = _zi(3)
				focus = live_flood_at
			elif not quake_stones.is_empty():
				# Watch the bare rock, where the stones come loose.
				zoom_i = _zi(3)
				focus = Vector3.ZERO
				for st in quake_stones:
					focus += (st[0] as Node3D).position
				focus /= quake_stones.size()
			_start_events()
		_place_camera()
		DirAccess.make_dir_recursive_absolute(capture_dir.path_join("clip"))
		for k in clip_frames:
			await get_tree().create_timer(1.0 / 12.0).timeout
			await RenderingServer.frame_post_draw
			get_viewport().get_texture().get_image().save_png(capture_dir.path_join("clip/%03d.png" % k))
	var fj := FileAccess.open(capture_dir.path_join("specimen.json" if specimen != "" else "emerged.json"), FileAccess.WRITE)
	fj.store_string(JSON.stringify(emerged, "  "))
	fj.close()
	print("corner: stills saved to ", capture_dir)
	get_tree().quit()


func _bench() -> void:
	DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_DISABLED)
	Engine.max_fps = 0
	fps_label.visible = false
	for _f in 30:
		await get_tree().process_frame
	var times := PackedFloat32Array()
	var prims := 0
	var calls := 0
	var t0 := Time.get_ticks_usec()
	var last := t0
	var start_focus := focus
	while (Time.get_ticks_usec() - t0) < bench_s * 1e6:
		await get_tree().process_frame
		var now := Time.get_ticks_usec()
		times.append((now - last) / 1000.0)
		last = now
		var t := (now - t0) / 1e6
		focus = start_focus + Vector3(sin(t * 0.5) * 6.0, 0, cos(t * 0.35) * 6.0)
		_place_camera()
		prims = maxi(prims, int(Performance.get_monitor(Performance.RENDER_TOTAL_PRIMITIVES_IN_FRAME)))
		calls = maxi(calls, int(Performance.get_monitor(Performance.RENDER_TOTAL_DRAW_CALLS_IN_FRAME)))
	var sorted := times.duplicate()
	sorted.sort()
	var avg := 0.0
	for v in times:
		avg += v
	avg /= maxf(times.size(), 1)
	var p99: float = sorted[int(sorted.size() * 0.99)]
	print("corner bench: %d frames in %.1f s, window %s, render %s" % [times.size(), bench_s, get_window().size, LOW_RES])
	print("corner bench: average %.2f ms (%.0f fps), median %.2f ms, slowest 1%% %.2f ms (%.0f fps)" % [avg, 1000.0 / avg, sorted[sorted.size() / 2], p99, 1000.0 / p99])
	print("corner bench: up to %d triangles and %d draw calls a frame" % [prims, calls])
	print("corner bench: video memory %.0f MB, engine memory %.0f MB" % [Performance.get_monitor(Performance.RENDER_VIDEO_MEM_USED) / 1048576.0, Performance.get_monitor(Performance.MEMORY_STATIC) / 1048576.0])
	print("corner bench: video adapter ", RenderingServer.get_video_adapter_name(), " / ", RenderingServer.get_video_adapter_vendor())
	get_tree().quit()


# ---------------------------------------------------------------------------------------------
# Specimens: one element alone


## One rock or plant on a small plinth, nothing else from the world. Drawn by the same code
## the corner uses, so what shows here is all the art the code has for it.
## A tree or bush after (or in) a fire: each leaf block lives with the kind's survive share and
## is scorched brown; bark goes black up the trunk. While burning, some leaf blocks are flame,
## more the better the kind burns. Returns [kept voxels, flame voxels].
func _scorch(vox: Dictionary, survive: float, burns: float, burning: bool) -> Array:
	var kept := {}
	var flames := {}
	for k in vox:
		var c: Color = vox[k]
		var leaf := c.g >= c.r * 0.85 or c.r > 0.85
		if leaf:
			if burning and rng.randf() < burns * 0.35:
				flames[k] = FLAME[rng.randi() % 4]
			if rng.randf() < survive:
				var sc: Color = SCORCH[clampi(int((1.0 - c.v) * 4.0), 0, 3)] * (0.9 + 0.2 * rng.randf())
				sc.a = 1.0
				kept[k] = sc
		else:
			var up := clampf(float(k.y) / 40.0, 0.0, 1.0)
			var b: Color = c.lerp(CHAR, 0.85 - 0.6 * up)
			b.a = 1.0
			kept[k] = b
	return [kept, flames]


## Fire on a burning or burnt specimen cell: the cell's oak and shrub scorched by the sim's own
## survive shares; while it burns, tongues of flame in the grass, in the crowns, smoke and glow.
func _build_fire(root: Node3D) -> void:
	var fire: Dictionary = view.get_plant_fire()
	var burning := burn_code == 255
	var flames := {}
	var plants := [["oak", _tree(1.0, LEAVES), Vector3(-2.5, 0, 1.0)], ["shrub", _bush(1.1), Vector3(3.0, 0, -1.5)], ["shrub", _bush(0.9), Vector3(0.5, 0, -4.0)]]
	for pl in plants:
		var v: Dictionary = pl[1]
		var at: Vector3 = pl[2]
		if burn_code > 0:
			var f: Vector2 = fire[pl[0]]
			var r := _scorch(v, f.x, f.y, burning)
			v = r[0]
			for k in r[1]:
				flames[k + Vector3i(roundi(at.x / VOX), 0, roundi(at.z / VOX))] = r[1][k]
		_place_voxels(root, v, at, 0.0)
	if not burning:
		return
	# Tongues in the grass: where the cover is, more where it is thicker.
	var grass: float = fire["grass"].y
	var fn := FastNoiseLite.new()
	fn.seed = seed + 11
	fn.frequency = 0.22
	var g := -L * 0.5 + 0.3
	while g < L * 0.5:
		var h := -L * 0.5 + 0.3
		while h < L * 0.5:
			var front := fn.get_noise_2d(g, h)
			if front > -0.15 and rng.randf() < (front + 0.15) * 1.6 * grass:
				var p := Vector3(g + rng.randf_range(-0.2, 0.2), 0, h + rng.randf_range(-0.2, 0.2))
				var base := Vector3i(roundi(p.x / VOX), roundi(_height_at(p) / VOX), roundi(p.z / VOX))
				var tall := rng.randi_range(3, 4 + int(front * 10.0))
				var lean := Vector2(rng.randf_range(0.0, 0.4), rng.randf_range(-0.2, 0.1))
				for y in tall:
					var t := float(y) / tall
					var c: Color = FLAME[clampi(int(t * 3.4 + rng.randf() * 0.9), 0, 3)]
					var off := Vector3i(roundi(lean.x * y), y, roundi(lean.y * y))
					var wd := 1 if t < 0.45 else 0
					for dx in range(-wd, wd + 1):
						for dz in range(-wd, wd + 1):
							if wd == 0 or rng.randf() < 0.7:
								flames[base + off + Vector3i(dx, 0, dz)] = c
			h += 0.45
		g += 0.45
	var mi := MeshInstance3D.new()
	mi.mesh = _voxel_mesh(flames, VOX)
	mi.material_override = _mat("res://corner/flame.gdshader")
	mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	root.add_child(mi)
	# Smoke: puffs rising and drifting downwind, thinning as they go.
	var smoke := {}
	for _k in 60:
		var t := pow(rng.randf(), 0.8)
		var c := Vector3(rng.randf_range(-1.5, 1.5) + t * 9.0, 2.5 + t * 10.0, rng.randf_range(-1.5, 1.5) - t * 3.0) / VOX
		if rng.randf() < t * 0.5:
			continue
		var col := Color(0.20, 0.20, 0.21).lerp(Color(0.52, 0.53, 0.56), t) * (0.92 + 0.1 * rng.randf())
		col.a = 1.0
		_sphere(smoke, c, lerpf(2.0, 5.0, t) * (0.6 + 0.5 * rng.randf()), col)
	_place_voxels(root, smoke, Vector3.ZERO, 0.0)
	var glow := OmniLight3D.new()
	glow.light_color = Color(1.0, 0.55, 0.2)
	glow.light_energy = 2.5
	glow.omni_range = 14.0
	glow.position = Vector3(0, 1.2, 0)
	root.add_child(glow)
	stats["flame_voxels"] = flames.size()


## A quake with real physics: the ground itself (the specimen's root, an animatable body)
## heaves back and forth, harder the bigger the sim's magnitude; loose stones on every ledge lip
## are rigid bodies that get thrown off and tumble; trees and bushes sway on springs; dust
## puffs up where a stone lands.
var quake_body: AnimatableBody3D
var quake_home := Vector3.ZERO
var quake_prev := Vector3.ZERO
var quake_vel := Vector3.ZERO
var quake_stones: Array = []
var quake_sway: Array = []   ## [node, angle velocity Vector2, angle Vector2, stiffness]
var quake_dust: ShaderMaterial
var quake_floor := 0.0  ## a stone that falls this far below the lowest ground has left the corner


func _quake_strength() -> float:
	return clampf((quake_mag / 10.0 - 3.5) / 2.5, 0.1, 1.0)


func _build_quake(root: Node3D, live := false) -> void:
	quake_body = root as AnimatableBody3D
	quake_body.sync_to_physics = false
	shake_t = 0.0
	# The ground collides as it is drawn.
	for ch in root.get_children():
		if ch is MeshInstance3D and (ch as MeshInstance3D).mesh != null:
			var cs := CollisionShape3D.new()
			cs.shape = (ch as MeshInstance3D).mesh.create_trimesh_shape()
			root.add_child(cs)
			break
	var strength := _quake_strength()
	# Loose stones on ledge lips.
	for z in range(1, F - 1, 3):
		for x in range(1, F - 1, 3):
			var i := z * F + x
			var drop := 0.0
			for d in [Vector2i(1, 0), Vector2i(-1, 0), Vector2i(0, 1), Vector2i(0, -1)]:
				var nx: int = x + d.x * 3
				var nz: int = z + d.y * 3
				if nx >= 0 and nz >= 0 and nx < F and nz < F:
					drop = maxf(drop, H[i] - H[nz * F + nx])
			if drop < 1.0 or rng.randf() > 0.5:
				continue
			# In the world, loose stones lie only where the sim has bare rock.
			if live and _bilerp(rocky_s, x, z) < 0.5:
				continue
			var r := rng.randf_range(1.2, 2.6)
			var body := RigidBody3D.new()
			var mi := MeshInstance3D.new()
			mi.mesh = _voxel_mesh(_boulder(r), VOX)
			mi.material_override = _mat("res://corner/voxel.gdshader")
			mi.position = Vector3(0, -r * VOX * 0.35, 0)
			body.add_child(mi)
			var col := CollisionShape3D.new()
			var sph := SphereShape3D.new()
			sph.radius = r * VOX * 0.75
			col.shape = sph
			body.add_child(col)
			body.mass = pow(r * VOX, 3.0) * 2600.0
			var pm := PhysicsMaterial.new()
			pm.bounce = 0.25
			pm.friction = 0.8
			body.physics_material_override = pm
			body.position = _pos(x, z) + Vector3(0, H[i] + r * VOX * 0.8, 0)
			body.rotation.y = rng.randf() * TAU
			sub.add_child(body)
			quake_stones.append([body, Vector3.ZERO, false])
	# Trees and bushes, swaying on springs as the ground moves under them: in the world the
	# ones the corner drew, on the specimen's knoll three of its own.
	if live:
		for pl in live_plants:
			quake_sway.append([pl[0], Vector2.ZERO, Vector2.ZERO, pl[1]])
	var plants := [] if live else [[_tree(0.8, LEAVES), Vector3(-2.0, 0, 2.5), 6.0], [_bush(1.0), Vector3(3.0, 0, -2.0), 14.0], [_bush(0.8), Vector3(-4.0, 0, -3.5), 14.0]]
	for pl in plants:
		var at: Vector3 = pl[1]
		var pivot := Node3D.new()
		pivot.position = Vector3(at.x, _height_at(at), at.z)
		root.add_child(pivot)
		_place_voxels(pivot, pl[0], Vector3.ZERO, rng.randf() * TAU)
		quake_sway.append([pivot, Vector2.ZERO, Vector2.ZERO, pl[2]])
	quake_dust = _mat("res://corner/dust.gdshader")
	quake_home = root.position
	quake_prev = root.position
	stats["loose_stones"] = quake_stones.size()
	quake_floor = 0.0
	if live:
		quake_floor = 1e9
		for h in H:
			quake_floor = minf(quake_floor, h)


func _physics_process(delta: float) -> void:
	if quake_body == null or not built or (specimen == "" and not events_on):
		return
	shake_t += delta
	var strength := _quake_strength()
	# Shaking builds over a second, holds, then dies away: two frequencies so it never settles
	# into a plain swing, a little vertical.
	var env := smoothstep(0.3, 1.3, shake_t) * (1.0 - smoothstep(5.0, 8.0, shake_t))
	var a := 0.09 * strength * env
	var off := Vector3(sin(shake_t * TAU * 2.3) + 0.5 * sin(shake_t * TAU * 3.7 + 1.0),
		0.3 * sin(shake_t * TAU * 4.1),
		0.7 * cos(shake_t * TAU * 1.9) + 0.4 * sin(shake_t * TAU * 3.1)) * a
	var pos := quake_home + off
	# The hand feels the ground's shaking in short pulses as strong as it is.
	quake_buzz_t -= delta
	if env > 0.05 and quake_buzz_t <= 0.0:
		_buzz(110, strength * env)
		quake_buzz_t = 0.1
	var vel := (pos - quake_prev) / delta
	var acc := (vel - quake_vel) / delta
	quake_prev = pos
	quake_vel = vel
	quake_body.position = pos
	# Plants: a damped spring whose root is dragged by the ground; the crown lags behind.
	for s in quake_sway:
		var k: float = s[3]
		var av: Vector2 = s[1]
		var ang: Vector2 = s[2]
		av += (-Vector2(acc.z, -acc.x) * 0.004 - ang * k * k * 0.04 - av * 1.5) * delta * 10.0
		ang += av * delta
		ang = ang.clampf(-0.3, 0.3)
		s[1] = av
		s[2] = ang
		(s[0] as Node3D).rotation = Vector3(ang.x, (s[0] as Node3D).rotation.y, ang.y)
	# Dust where a falling stone lands.
	for st in quake_stones:
		if not is_instance_valid(st[0]):
			continue
		var b: RigidBody3D = st[0]
		# Off the edge of the plinth or the corner: gone.
		if b.global_position.y < quake_floor - 6.0:
			b.queue_free()
			continue
		var was: Vector3 = st[1]
		if was.y < -2.0 and b.linear_velocity.y > -0.6:
			_puff(b.global_position)
		st[1] = b.linear_velocity


func _puff(at: Vector3) -> void:
	var vox := {}
	for _k in 5:
		var c := Color(0.86, 0.80, 0.70) * (0.9 + 0.15 * rng.randf())
		c.a = 1.0
		_sphere(vox, (at + Vector3(rng.randf_range(-0.3, 0.3), rng.randf_range(0.0, 0.3), rng.randf_range(-0.3, 0.3))) / VOX, rng.randf_range(1.5, 2.8), c)
	var mi := MeshInstance3D.new()
	mi.mesh = _voxel_mesh(vox, VOX)
	var m := quake_dust.duplicate() as ShaderMaterial
	mi.material_override = m
	mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	sub.add_child(mi)
	var tw := create_tween()
	tw.set_parallel(true)
	tw.tween_property(mi, "position", Vector3(0, 0.6, 0), 1.6)
	tw.tween_method(func(v: float): m.set_shader_parameter("opacity", v), 0.6, 0.0, 1.6)
	tw.chain().tween_callback(mi.queue_free)


## The slid soil: clods of earth and torn turf heaped at the foot, a few stones, a bush on its side.
func _build_slide(root: Node3D) -> void:
	var vox := {}
	var c := 0.0
	var foot := Vector3(0, 0, 1.6 * 4.0 * 0.5 + 1.0)
	var earth := [Color(0.42, 0.28, 0.18), Color(0.50, 0.34, 0.22), Color(0.34, 0.23, 0.15)]
	for _k in 160:
		var p := foot + Vector3(rng.randf_range(-4.0, 4.0), 0, rng.randf_range(-3.0, 3.0))
		p.z -= absf(p.x) * 0.3
		var y := _height_at(p)
		var r := rng.randf_range(0.6, 2.2)
		var col: Color = earth[rng.randi() % 3]
		var cc := Vector3(p.x / VOX, y / VOX + r * 0.4, p.z / VOX)
		_sphere(vox, cc, r, col)
		# Some clods land turf side up.
		if rng.randf() < 0.35:
			var ri := int(r)
			for dx in range(-ri, ri + 1):
				for dz in range(-ri, ri + 1):
					var k := Vector3i(roundi(cc.x) + dx, roundi(cc.y + r), roundi(cc.z) + dz)
					if dx * dx + dz * dz <= r * r:
						vox[k] = LEAVES[1] * (0.85 + 0.3 * rng.randf())
	_place_voxels(root, vox, Vector3.ZERO, 0.0)
	for _k in 4:
		var p := foot + Vector3(rng.randf_range(-3.0, 3.0), 0, rng.randf_range(-2.0, 2.0))
		_place_voxels(root, _boulder(rng.randf_range(2.0, 3.5)), Vector3(p.x, _height_at(p), p.z), 0.0)
	# A bush carried down, lying on its side.
	var b := _bush(0.8)
	var turned := {}
	for k in b:
		turned[Vector3i(k.y, -k.x, k.z)] = b[k]
	var bp := foot + Vector3(1.5, 0, -0.5)
	_place_voxels(root, turned, Vector3(bp.x, _height_at(bp) + 0.5, bp.z), 0.0)


## Flood water: a muddy sheet at the stream's level plus the day's rise (drawn with the
## corner's own height exaggeration), over everything lower; higher ground stands out of it.
func _build_flood(root: Node3D) -> void:
	var bed := 1e9
	for i in F * F:
		if wet[i] == 1:
			bed = minf(bed, H[i])
	var top := -1e9
	for i in F * F:
		top = maxf(top, H[i])
	# Past the top of the banks it runs out over the land: it cannot stand higher than them here.
	var level := minf(bed + WATER_DEPTH + flood_cm / 100.0 * EXAG, top - 0.25)
	var q := Quads.new()
	var hc := C * 0.5
	var under := 0
	for z in F:
		for x in F:
			var i := z * F + x
			if H[i] >= level:
				continue
			under += 1
			var p := _pos(x, z)
			var d := clampf((level - H[i]) / 1.5, 0.0, 1.0)
			q.add(Vector3(p.x - hc, level, p.z - hc), Vector3(p.x + hc, level, p.z - hc), Vector3(p.x + hc, level, p.z + hc), Vector3(p.x - hc, level, p.z + hc),
				Vector3.UP, Color(d, 0.0, 0, 1))
			# Where the water reaches the plinth's edge, a face down to the ground, so it reads as a body.
			var lo := H[i]
			if x == F - 1:
				q.add(Vector3(p.x + hc, level, p.z + hc), Vector3(p.x + hc, level, p.z - hc), Vector3(p.x + hc, lo, p.z - hc), Vector3(p.x + hc, lo, p.z + hc), Vector3.RIGHT, Color(1, 0, 0, 1))
			if z == F - 1:
				q.add(Vector3(p.x - hc, level, p.z + hc), Vector3(p.x + hc, level, p.z + hc), Vector3(p.x + hc, lo, p.z + hc), Vector3(p.x - hc, lo, p.z + hc), Vector3.BACK, Color(1, 0, 0, 1))
			if x == 0:
				q.add(Vector3(p.x - hc, level, p.z - hc), Vector3(p.x - hc, level, p.z + hc), Vector3(p.x - hc, lo, p.z + hc), Vector3(p.x - hc, lo, p.z - hc), Vector3.LEFT, Color(1, 0, 0, 1))
			if z == 0:
				q.add(Vector3(p.x + hc, level, p.z - hc), Vector3(p.x - hc, level, p.z - hc), Vector3(p.x - hc, lo, p.z - hc), Vector3(p.x + hc, lo, p.z - hc), Vector3.FORWARD, Color(1, 0, 0, 1))
	var mi := MeshInstance3D.new()
	mi.mesh = q.mesh()
	var mat := _mat("res://corner/water.gdshader")
	# Flood water carries the soil it tore up: brown, not the brook's clear teal.
	mat.set_shader_parameter("shallow", Color(0.62, 0.48, 0.30))
	mat.set_shader_parameter("deep", Color(0.40, 0.29, 0.17))
	mat.set_shader_parameter("foam", Color(0.80, 0.72, 0.58))
	mi.material_override = mat
	mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	root.add_child(mi)
	# Drift caught on the water: twigs and torn grass.
	var drift := {}
	for _k in 60:
		var p := Vector3(rng.randf_range(-L * 0.5, L * 0.5), 0, rng.randf_range(-L * 0.5, L * 0.5))
		if _height_at(p) >= level - 0.05:
			continue
		var a := Vector3i(roundi(p.x / VOX), roundi((level + 0.02) / VOX), roundi(p.z / VOX))
		var along := Vector3i(1, 0, 0) if rng.randf() < 0.5 else Vector3i(0, 0, 1)
		for j in rng.randi_range(2, 6):
			var col := Color(0.42, 0.30, 0.20) if rng.randf() < 0.6 else Color(0.62, 0.58, 0.30)
			drift[a + along * j] = col * (0.9 + 0.2 * rng.randf())
	_place_voxels(root, drift, Vector3.ZERO, 0.0)
	stats["flood_level_m"] = snappedf(level - bed, 0.01)
	stats["flooded_columns"] = under


## A lightning strike on the highest spot of the cell: a jagged bolt with side forks from the
## cloud base, a white flash, and the storm's dim light.
func _build_strike(root: Node3D, at := Vector3.ZERO) -> void:
	# In the corner the storm's dim light comes from the light rig (a strike falls on a storm
	# day); a specimen has no day, so it dims its own display light.
	if specimen != "":
		sun.light_energy *= 0.35
		sun.light_color = Color(0.78, 0.84, 1.0)
		env.background_color = Color(0.30, 0.31, 0.35)
	var top := Vector3(at.x, _height_at(at), at.z)
	var bolt := {}
	var core := Color(1.0, 1.0, 1.0)
	var halo := Color(0.78, 0.82, 1.0)
	var cur := top + Vector3(rng.randf_range(-3.0, 3.0), 26.0, rng.randf_range(-3.0, 3.0))
	var steps := 34
	var path: Array[Vector3] = []
	for k in steps + 1:
		var t := float(k) / steps
		var aim := cur.lerp(top, 1.0 / maxf(steps - k, 1))
		var jit := Vector3(rng.randf_range(-1.1, 1.1), 0, rng.randf_range(-1.1, 1.1)) * (1.0 - t * t)
		cur = aim + jit if k < steps else top
		path.append(cur)
	for k in path.size() - 1:
		_bolt_seg(bolt, path[k], path[k + 1], core, halo, 1)
		# Forks that die out in the air.
		if k > 3 and k < steps - 6 and rng.randf() < 0.16:
			var a := path[k]
			var dir := Vector3(rng.randf_range(-1.0, 1.0), -0.8, rng.randf_range(-1.0, 1.0)).normalized()
			for _j in rng.randi_range(3, 7):
				var b := a + (dir + Vector3(rng.randf_range(-0.4, 0.4), 0, rng.randf_range(-0.4, 0.4))).normalized() * 0.7
				_bolt_seg(bolt, a, b, halo, halo * 0.8, 0)
				a = b
	# Where it lands: a burst of light on the grass.
	for _j in 40:
		var o := Vector3(rng.randf_range(-1.0, 1.0), rng.randf_range(0.0, 0.5), rng.randf_range(-1.0, 1.0)) * 0.8
		bolt[Vector3i(roundi((top.x + o.x) / VOX), roundi((top.y + o.y) / VOX), roundi((top.z + o.z) / VOX))] = core if rng.randf() < 0.5 else halo
	var mi := MeshInstance3D.new()
	mi.mesh = _voxel_mesh(bolt, VOX)
	mi.material_override = _mat("res://corner/flame.gdshader")
	mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	root.add_child(mi)
	var flash := OmniLight3D.new()
	flash.light_color = Color(0.82, 0.86, 1.0)
	flash.light_energy = 1.2
	flash.omni_range = 9.0
	flash.position = top + Vector3(0, 1.5, 0)
	root.add_child(flash)
	live_bolt = mi
	live_flash = flash
	stats["bolt_voxels"] = bolt.size()


func _bolt_seg(vox: Dictionary, a: Vector3, b: Vector3, core: Color, halo: Color, r: int) -> void:
	var n := int(ceil(a.distance_to(b) / VOX)) + 1
	for i in n + 1:
		var p := a.lerp(b, float(i) / n) / VOX
		var k := Vector3i(roundi(p.x), roundi(p.y), roundi(p.z))
		vox[k] = core
		if r > 0:
			for d in [Vector3i(1, 0, 0), Vector3i(-1, 0, 0), Vector3i(0, 0, 1), Vector3i(0, 0, -1)]:
				if not vox.has(k + d):
					vox[k + d] = halo


func _build_specimen() -> void:
	var parts := specimen.split(":")
	var kind := parts[0]
	var key := parts[1] if parts.size() > 1 else ""
	env.background_color = Color(0.56, 0.56, 0.57)
	# No tilt-shift: a specimen is looked at whole, in focus.
	post.set_shader_parameter("blur_px", 0.0)
	rng.seed = seed
	var m := CELLS + 2
	var zero := PackedFloat32Array()
	zero.resize(m * m)
	var hs := zero.duplicate()
	var cs := zero.duplicate()
	var gs := zero.duplicate()
	var plinth := Color(0.62, 0.62, 0.62)
	var plants := {"oak": [0.85, 1.0, 1.15], "willow": [0.7, 0.8, 0.9], "shrub": [0.8, 1.0, 1.2], "acacia": [0.8, 1.0, 1.2], "fever_tree": [0.75, 0.9, 1.0]}
	var ws := zero.duplicate()
	var bs := zero.duplicate()
	var ms := zero.duplicate()
	var c := (m - 1) * 0.5
	flat_plinth = kind == "plant" or (kind == "weather" and key != "flood") or (kind == "water" and (key == "pond" or key == "marsh" or key == "ice" or key == "spring"))
	if kind == "rock":
		var cols: Dictionary = view.get_rock_colours()
		if not cols.has(key):
			push_error("specimen: no rock called %s; rocks are %s" % [key, cols.keys()])
			get_tree().quit(1)
			return
		plinth = cols[key]
		# A rock holds no steeper than its talus slope: soft salt or silt lies flat.
		var talus: float = view.get_rock_talus()[key]
		mound_m = minf(mound_m, talus * m * 4.0 * 0.5)
		# Too soft to stand in a face at all: it lies as a flat bed, no ledges.
		if talus < 0.2:
			mound_m = 0.0
			flat_plinth = true
		# A plain mound, so the ledges and boulders the corner code makes stand on their own.
		for z in m:
			for x in m:
				hs[z * m + x] = clampf(1.0 - Vector2(x - c, z - c).length() / (m * 0.5), 0.0, 1.0) * mound_m
	elif kind == "plant" and key == "grass":
		# Tufts at the sim's full cover, from dry (left) to lush (right).
		for z in m:
			for x in m:
				cs[z * m + x] = 1.0
				gs[z * m + x] = clampf(float(x - 1) / (m - 3), 0.0, 1.0)
	elif kind == "plant" and key == "reed":
		# Reeds at the sim's full cover on waterlogged ground with pools: they only grow wet-footed.
		for z in m:
			for x in m:
				var i := z * m + x
				ms[i] = 1.0
				cs[i] = 0.4
				gs[i] = 1.0
				var pool := 1.0 if Vector2(x - c - 0.6, z - c + 0.4).length() < 0.9 else 0.0
				ws[i] = pool
				bs[i] = pool
	elif kind == "plant" and plants.has(key):
		pass
	elif kind == "water" and (key == "stream" or key == "seasonal"):
		# A slope down the plinth with a stream bed in the middle: running, or dry this month.
		for z in m:
			for x in m:
				hs[z * m + x] = float(m - 1 - z) / (m - 1) * mound_m
				var bed := clampf(1.0 - absf(x - c) / 1.2, 0.0, 1.0)
				bs[z * m + x] = bed
				ws[z * m + x] = bed if key == "stream" else 0.0
	elif kind == "water" and (key == "pond" or key == "ice"):
		for z in m:
			for x in m:
				var w := 1.0 if Vector2(x - c, z - c).length() < 1.3 else 0.0
				ws[z * m + x] = w
				bs[z * m + x] = w
	elif kind == "water" and key == "snow":
		# Snow lying on a plain mound, as deep as --snow says.
		for z in m:
			for x in m:
				hs[z * m + x] = clampf(1.0 - Vector2(x - c, z - c).length() / (m * 0.5), 0.0, 1.0) * mound_m
	elif kind == "weather" and key == "fire_started":
		# Dry grass over the whole cell, burning (--burn 255) or burnt that many days ago. What is
		# left of each plant is the sim's own share that survives a fire.
		var fire: Dictionary = view.get_plant_fire()
		var left: float = fire["grass"].x if burn_code > 0 else 1.0
		for z in m:
			for x in m:
				cs[z * m + x] = left
				gs[z * m + x] = 0.15
	elif kind == "weather" and key == "lightning_strike":
		# A storm day on a grassy knoll: the sim sends each strike to the highest of a few spots.
		for z in m:
			for x in m:
				hs[z * m + x] = clampf(1.0 - Vector2(x - c, z - c).length() / (m * 0.5), 0.0, 1.0) * mound_m
				cs[z * m + x] = 0.8
				gs[z * m + x] = 0.75
	elif kind == "weather" and key == "quake":
		# A stepped grassy knoll; the sim's quake shakes the ground and looses what stands steep.
		for z in m:
			for x in m:
				hs[z * m + x] = clampf(1.0 - Vector2(x - c, z - c).length() / (m * 0.5), 0.0, 1.0) * mound_m
				cs[z * m + x] = 0.8
				gs[z * m + x] = 0.6
	elif kind == "weather" and key == "drought_began":
		# A drought: the stream bed dry, the grass the sim's driest gold and thinned.
		for z in m:
			for x in m:
				var i := z * m + x
				hs[i] = float(m - 1 - z) / (m - 1) * mound_m
				bs[i] = clampf(1.0 - absf(x - c) / 1.2, 0.0, 1.0)
				cs[i] = 0.35 * (1.0 - bs[i])
				gs[i] = 0.0
	elif kind == "weather" and key == "landslide":
		# A steep grassy slope. The sim moves a slid cell's whole soil to its lowest neighbour:
		# the upper cell is left bare, the soil heaps at the foot.
		for z in m:
			for x in m:
				var i := z * m + x
				hs[i] = float(m - 1 - z) / (m - 1) * mound_m
				cs[i] = 0.9
				gs[i] = 0.7
				var across := absf(x - c)
				if z <= c + 0.5 and across < 1.2:
					cs[i] = 0.0
					hs[i] -= 0.9
				var heap := clampf(1.0 - Vector2((x - c) * 0.8, (z - (c + 1.6)) * 1.2).length(), 0.0, 1.0)
				hs[i] += heap * 1.6
				if heap > 0.2:
					cs[i] = 0.15
	elif kind == "weather" and key == "flood":
		# A stream between banks that rise to both sides. The sim floods every cell standing less
		# than the day's rise above its stream; here the rise is drawn as a level over the bed.
		for z in m:
			for x in m:
				hs[z * m + x] = minf(absf(x - c) / (m * 0.5), 1.0) * mound_m
				var bed := clampf(1.0 - absf(x - c) / 1.2, 0.0, 1.0)
				bs[z * m + x] = bed
				ws[z * m + x] = bed
				cs[z * m + x] = 0.9
				gs[z * m + x] = 0.8
	elif kind == "water" and key == "spring":
		# A gentle grassy slope with one spring cell in the middle; the sim makes the ground
		# round a spring marsh, so it is damp there.
		for z in m:
			for x in m:
				var i := z * m + x
				hs[i] = float(m - 1 - z) / (m - 1) * 0.6
				cs[i] = 0.5
				gs[i] = 0.8
				ms[i] = clampf(1.6 - Vector2(x - c, z - c).length() * 0.6, 0.0, 1.0)
	elif kind == "water" and key == "marsh":
		# Waterlogged ground at the sim's marsh: half cover, green.
		for z in m:
			for x in m:
				ms[z * m + x] = 1.0
				cs[z * m + x] = 0.6
				gs[z * m + x] = 0.8
	else:
		push_error("specimen: nothing draws %s yet" % specimen)
		emerged = {"specimen": specimen, "ice_cm": ice_cm if key == "ice" else 0, "drawn": false}
		get_tree().quit(1)
		return
	rock_img = Image.create(m, m, false, Image.FORMAT_RGB8)
	rock_img.fill(plinth)
	soil_img = rock_img
	soil_kind_img = null
	if key == "landslide":
		# Torn ground shows raw wet earth, not the plinth's stone.
		soil_img = Image.create(m, m, false, Image.FORMAT_RGB8)
		soil_img.fill(Color(0.40, 0.27, 0.18))
	ice_img = Image.create(m, m, false, Image.FORMAT_RGB8)
	ice_img.fill(Color(minf(ice_cm / 100.0, 1.0) if key == "ice" else 0.0, 0, 0))
	reed_img = Image.create(m, m, false, Image.FORMAT_RGB8)
	reed_img.fill(Color(1.0 if key == "reed" else 0.0, 0, 0))
	snow_img = Image.create(m, m, false, Image.FORMAT_RGB8)
	var sv := snow_mm / 255.0 if key == "snow" else 0.0
	snow_img.fill(Color(sv, 1.0 if key == "evaporite" else 0.0, burn_code / 255.0 if key == "fire_started" else 0.0))
	window = Vector2i.ZERO
	_make_fine_grid(hs, ws, cs, gs, bs, ms)
	var root: Node3D = AnimatableBody3D.new() if key == "quake" else Node3D.new()
	sub.add_child(root)
	_build_ground(root)
	if kind == "rock" or key == "snow":
		var none := PackedByteArray()
		none.resize(CELLS * CELLS)
		_build_boulders(root, CELLS, none)
	elif key == "spring":
		var wells := PackedByteArray()
		wells.resize(CELLS * CELLS)
		wells[(CELLS / 2) * CELLS + CELLS / 2 - 1] = 1
		_build_springs(root, CELLS, wells)
		_build_scatter(root, cs)
	elif key == "grass" or key == "marsh" or key == "reed" or key == "fire_started" or key == "lightning_strike" or key == "flood" or key == "landslide" or key == "drought_began" or key == "quake":
		_build_scatter(root, cs)
	if key == "fire_started":
		_build_fire(root)
	elif key == "lightning_strike":
		_build_strike(root)
	elif key == "flood":
		_build_flood(root)
	elif key == "landslide":
		_build_slide(root)
	elif key == "quake":
		_build_quake(root)
	if kind == "water" or key == "flood" or key == "reed":
		_build_water(root)
	elif kind == "plant":
		var scales: Array = plants[key]
		for k in scales.size():
			var vox := _plant_vox(key, scales[k])
			_place_voxels(root, vox, Vector3((k - 1) * 5.0, 0.0, (k - 1) * -1.0), rng.randf() * TAU)
	emerged = {"specimen": specimen, "quake_mag": quake_mag if key == "quake" else 0, "flood_cm": flood_cm if key == "flood" else 0, "burn": burn_code if key == "fire_started" else 0, "seed": seed, "mound_m": mound_m, "moss": moss, "snow_mm": snow_mm if key == "snow" else 0.0, "drawn": stats.duplicate()}
	print("specimen: ", JSON.stringify(emerged))
	yaw_deg = 45.0
	zoom_i = 2 if mound_m > 5.0 else 3
	focus = Vector3(0, LEDGE if (kind == "rock" or key == "snow") else 1.5, 0)
	if key == "spring":
		zoom_i = 5
		focus = Vector3(-2.0, 0.8, 3.0)
	if key == "lightning_strike":
		zoom_i = 1
		focus = Vector3(0, 9.0, 0)
	_place_camera()
	built = true
	if capture_dir != "":
		_capture.call_deferred()


# ---------------------------------------------------------------------------------------------
# Controls: step through days, jump to the next weather event, rebuild the land from new inputs.


func _go_to_day(d: int) -> void:
	if busy or not built or specimen != "":
		return
	d = maxi(0, d)
	view.want_day(d)
	if not view.has_day(d + 1):
		# The sim works days out ahead of what is shown, so this is rare (a long jump): keep
		# showing the current day until it is ready, without holding up the frame.
		busy = true
		var t0 := Time.get_ticks_msec()
		while not view.has_day(d + 1) and Time.get_ticks_msec() - t0 < 20000:
			await get_tree().process_frame
		busy = false
		if not view.has_day(d + 1):
			return
	day = d
	_rebuild_corner(true)


## Days ahead until the sim's weather says something happened (fire, flood, storm, quake...).
## The sim looks ahead on its own thread; the frame never waits on it.
func _next_event() -> void:
	if busy or not built:
		return
	busy = true
	var t0 := Time.get_ticks_msec()
	var d: int = view.next_event_day(day)
	while (d < 0 or d >= day + 720) and view.get_days_recorded() < day + 720 and Time.get_ticks_msec() - t0 < 20000:
		await get_tree().process_frame
		d = view.next_event_day(day)
	busy = false
	_go_to_day(d if d >= 0 and d < day + 720 else day + 720)


func _rebuild_corner(same_place: bool) -> void:
	busy = true
	_clear_live()
	if corner_root != null:
		corner_root.queue_free()
		corner_root = null
	stats = {}
	spring_cols = {}
	keep_window = same_place
	_build_corner()
	keep_window = false
	busy = false


func _update_hud() -> void:
	if hud == null:
		return
	var d: Dictionary = view.get_day(day)
	var lines := []
	lines.append("Year %d, %s %d   (day %d)" % [d.get("year", 0), d.get("month_name", ""), d.get("day_of_month", 0), day])
	var w := "%.1f C, rain %.1f mm, wind %.0f km/h" % [d.get("temperature", 0.0), d.get("rain", 0.0), d.get("wind", 0.0)]
	if bool(d.get("drought", false)):
		w += ", drought (%d dry days)" % d.get("dry_days", 0)
	lines.append(w)
	var ev: Array = d.get("events", [])
	if ev.size() > 0:
		lines.append("Today: " + ", ".join(ev))
	var water: Dictionary = emerged.get("corner_water_cells", {})
	var here := []
	for k in ["open", "flooded", "marsh", "dry_bed", "salt", "spring"]:
		if int(water.get(k, 0)) > 0:
			here.append("%s %d" % [k.replace("_", " "), water[k]])
	if here.size() > 0:
		lines.append("Water cells here: " + ", ".join(here))
	for kind in TREE_KINDS:
		if measured.has(kind) and leaves.has(kind):
			var lv: Vector2 = leaves[kind]
			lines.append("%s leaves %d%%%s" % [kind.capitalize(), int(lv.x * 100.0), ", turning" if lv.y > 0.5 else ""])
			break
	if not light.is_empty():
		var hh: float = light.hour
		var sky := "sun %d° up" % roundi(light.elevation) if light.elevation > 0.0 else ("moon %d%% lit" % roundi(light.moon_lit * 100.0) if light.moon_elevation > 0.0 else "no moon")
		if light.storm:
			sky += ", storm"
		elif light.cloud > 0.3:
			sky += ", overcast"
		if haze_now > 0.05:
			sky += ", dust haze"
		lines.append("%02d:%02d   %s" % [int(hh), int(fposmod(hh, 1.0) * 60.0), sky])
	if ash_sky > 0.02:
		lines.append("Ash in the air: %d%% of the sunlight" % int(ash_sky * 100.0))
	if not herd_marks.is_empty():
		var hs := []
		for m in herd_marks:
			hs.append("%d %s %s" % [m[2], _herd_name(m[1], m[2]), DOING[m[3]]])
		lines.append("Herds on the land: " + ", ".join(hs))
	lines.append("[ ]  day    shift+[ ]  month    T  hour    N  next weather event    B  next herd    V  scarp    H  settings and land")
	if painted and not fps_label.visible:
		var place := "Rift floor" if land_name == "rift_floor" else "Patch"
		var hh: float = light.get("hour", 0.0)
		hud.text = "%s   ·   %s %d   ·   %02d:%02d   ·   %.0f°C" % [place, d.get("month_name", ""), d.get("day_of_month", 0), int(hh), int(fposmod(hh, 1.0) * 60.0), d.get("temperature", 0.0)]
		if not ev.is_empty():
			hud.text += "\n" + ", ".join(ev)
	else:
		hud.text = "\n".join(lines)


const INPUTS := [
	["seed", "Seed", 1, 150, MVP_SEED],
	["rain_mm", "Rain, mm a year", 100, 2000, 650],
	["relief_m", "Relief per 500 m, m", 5, 120, 14],
	["latitude", "Latitude", 0, 70, 32],
	["upstream_ha", "Water from upstream, ha", 0, 10000, 300],
	["erodibility_pct", "Erodibility, %", 10, 300, 100],
]
## The rift floor's own starting values (LandConfig::rift_floor).
const RIFT_DEFAULTS := {"rain_mm": 550, "relief_m": 40, "latitude": 3, "upstream_ha": 6000, "erodibility_pct": 100}


## How big the on-screen text and controls are: large enough to read and hit on a laptop,
## doubled on a high-density (Retina) screen where one point is two pixels.
func _ui_theme() -> Theme:
	var s := maxf(1.0, DisplayServer.screen_get_scale())
	ui_scale = s
	var t := Theme.new()
	t.default_font_size = int(20 * s)
	# Thick slider tracks and big grab handles.
	var track := StyleBoxFlat.new()
	track.bg_color = Color(0.25, 0.25, 0.28)
	track.set_corner_radius_all(int(4 * s))
	track.content_margin_top = 5 * s
	track.content_margin_bottom = 5 * s
	var filled := track.duplicate()
	filled.bg_color = Color(0.55, 0.7, 0.9)
	t.set_stylebox("slider", "HSlider", track)
	t.set_stylebox("grabber_area", "HSlider", filled)
	t.set_stylebox("grabber_area_highlight", "HSlider", filled)
	var knob := Image.create(int(26 * s), int(26 * s), false, Image.FORMAT_RGBA8)
	var r := 13.0 * s
	for y in knob.get_height():
		for x in knob.get_width():
			var d := Vector2(x + 0.5 - r, y + 0.5 - r).length()
			knob.set_pixel(x, y, Color(0.95, 0.95, 0.97, clampf(r - d, 0.0, 1.0)))
	var tex := ImageTexture.create_from_image(knob)
	t.set_icon("grabber", "HSlider", tex)
	t.set_icon("grabber_highlight", "HSlider", tex)
	var bg := StyleBoxFlat.new()
	bg.bg_color = Color(0.08, 0.08, 0.1, 0.88)
	bg.set_corner_radius_all(int(10 * s))
	bg.set_content_margin_all(18 * s)
	t.set_stylebox("panel", "PanelContainer", bg)
	var btn := StyleBoxFlat.new()
	btn.bg_color = Color(0.3, 0.45, 0.65)
	btn.set_corner_radius_all(int(6 * s))
	btn.set_content_margin_all(10 * s)
	var btn_hi := btn.duplicate()
	btn_hi.bg_color = Color(0.38, 0.55, 0.78)
	t.set_stylebox("normal", "Button", btn)
	t.set_stylebox("hover", "Button", btn_hi)
	t.set_stylebox("pressed", "Button", btn_hi)
	t.set_constant("separation", "VBoxContainer", int(8 * s))
	t.set_constant("shadow_offset_x", "Label", int(2 * s))
	t.set_constant("shadow_offset_y", "Label", int(2 * s))
	return t


func _build_controls() -> void:
	var ui := _ui_theme()
	var cf := ConfigFile.new()
	if cf.load("user://feel.cfg") == OK:
		pan_speed = cf.get_value("input", "pan_speed", pan_speed)
		zoom_need = cf.get_value("input", "zoom_need", zoom_need)
	fps_label.theme = ui
	fps_label.position = Vector2(16, 12) * ui_scale
	hud = Label.new()
	hud.theme = ui
	hud.position = Vector2(16, 52) * ui_scale
	hud.add_theme_color_override("font_color", Color(1, 1, 1))
	hud.add_theme_color_override("font_shadow_color", Color(0, 0, 0, 0.8))
	hud.text = "Growing the land..."
	add_child(hud)

	panel = PanelContainer.new()
	panel.theme = ui
	panel.visible = false
	panel.custom_minimum_size = Vector2(460, 0) * ui_scale
	add_child(panel)
	var box := VBoxContainer.new()
	panel.add_child(box)
	var feel := Label.new()
	feel.text = "Trackpad pan speed: %.2f" % pan_speed
	box.add_child(feel)
	var ps := HSlider.new()
	ps.min_value = 0.05
	ps.max_value = 1.5
	ps.step = 0.05
	ps.value = pan_speed
	ps.value_changed.connect(func(v): pan_speed = v; feel.text = "Trackpad pan speed: %.2f" % v; _save_feel())
	box.add_child(ps)
	var zl := Label.new()
	zl.text = "Zoom resistance: %.1f" % zoom_need
	box.add_child(zl)
	var zs := HSlider.new()
	zs.min_value = 0.2
	zs.max_value = 4.0
	zs.step = 0.1
	zs.value = zoom_need
	zs.value_changed.connect(func(v): zoom_need = v; zl.text = "Zoom resistance: %.1f" % v; _save_feel())
	box.add_child(zs)
	box.add_child(HSeparator.new())
	if OS.get_cmdline_user_args().has("--land-tools"):
		_land_tools(box)
	else:
		var world := Label.new()
		world.text = ("Rift floor" if land_name == "rift_floor" else "Patch") + " · Seed %d" % seed
		box.add_child(world)
	# Keep the panel pinned to the right edge.
	var pin := func(): panel.position = Vector2(get_viewport_rect().size.x - panel.size.x - 16 * ui_scale, 16 * ui_scale)
	get_viewport().size_changed.connect(pin)
	panel.resized.connect(pin)
	pin.call()


func _land_tools(box: VBoxContainer) -> void:
	var title := Label.new()
	title.text = "Land inputs (the sim grows the land from these)"
	title.autowrap_mode = TextServer.AUTOWRAP_WORD
	box.add_child(title)
	var sliders := {}
	for inp in INPUTS:
		var row := Label.new()
		box.add_child(row)
		var sl := HSlider.new()
		sl.min_value = inp[2]
		sl.max_value = maxi(seed, inp[3]) if inp[0] == "seed" else inp[3]
		sl.step = 1
		var dflt: int = RIFT_DEFAULTS.get(inp[0], inp[4]) if land_name == "rift_floor" else inp[4]
		var cur: int = seed if inp[0] == "seed" else int(land_inputs.get(inp[0], dflt))
		sl.value = cur
		row.text = "%s: %d" % [inp[1], cur]
		sl.value_changed.connect(func(v): row.text = "%s: %d" % [inp[1], int(v)])
		box.add_child(sl)
		sliders[inp[0]] = sl
	var rift := CheckBox.new()
	rift.text = "East African rift floor"
	rift.button_pressed = land_name == "rift_floor"
	rift.toggled.connect(func(on):
		land_name = "rift_floor" if on else "patch"
		for inp in INPUTS:
			if inp[0] != "seed":
				sliders[inp[0]].value = RIFT_DEFAULTS.get(inp[0], inp[4]) if on else inp[4])
	box.add_child(rift)
	var go := Button.new()
	go.text = "Grow this land"
	go.pressed.connect(func(): _regrow(sliders))
	box.add_child(go)


func _regrow(sliders: Dictionary) -> void:
	if busy:
		return
	seed = int(sliders["seed"].value)
	view.set("seed", seed)
	view.set("land", land_name)
	for k in sliders:
		if k != "seed":
			land_inputs[k] = int(sliders[k].value)
			view.set(k, land_inputs[k])
	_clear_live()
	if corner_root != null:
		corner_root.queue_free()
		corner_root = null
	stats = {}
	spring_cols = {}
	built = false
	hud.text = "Growing the land (a few seconds)..."
	view.start_valley()
	view.want_day(day)



## What the day's weather did inside this corner, drawn live from what the sim wrote for the day:
## a lightning strike that landed here, the flood water standing on each cell, a quake.
## Nothing here decides whether or where an event happens; it only draws what the sim says.
func _build_live_events(root: Node3D, n: int, _frame: PackedByteArray) -> void:
	var info: Dictionary = view.get_day(day)
	for cell in info.get("lightning", PackedInt32Array()):
		var cx: int = cell % n - window.x
		var cz: int = cell / n - window.y
		if cx < 0 or cz < 0 or cx >= CELLS or cz >= CELLS:
			continue
		# The sim sends a strike to the highest spot; here, the cell's highest fine column.
		var best := _pos(cx * SUB, cz * SUB)
		var hi := -1e9
		for z in range(cz * SUB, cz * SUB + SUB):
			for x in range(cx * SUB, cx * SUB + SUB):
				if H[z * F + x] > hi:
					hi = H[z * F + x]
					best = _pos(x, z)
		_build_strike(root, best)
		stats["live_strike"] = true
		break
	_build_live_flood(root, n)
	var mag: float = info.get("quake", 0.0)
	if mag > 0.0 and root is AnimatableBody3D:
		quake_mag = roundi(mag * 10.0)
		_build_quake(root, true)
		stats["live_quake"] = mag


## Flood: the sim's flood water per cell (cm standing on the ground). Water finds its level, so
## each cell's water stands flat at its lowest ground plus that depth (drawn with the corner's
## height exaggeration), and higher ground in the cell stands out of it. The brook itself is not
## flood. Drift (twigs, torn grass) rides on it.
func _build_live_flood(root: Node3D, n: int) -> void:
	var flood: PackedByteArray = view.get_flood(day)
	if flood.is_empty():
		return
	var level := PackedFloat32Array()
	level.resize(CELLS * CELLS)
	var deepest := 0.0
	for cz in CELLS:
		for cx in CELLS:
			var cm := flood[(window.y + cz) * n + window.x + cx]
			if cm == 0:
				level[cz * CELLS + cx] = -1e9
				continue
			var lo := 1e9
			for z in range(cz * SUB, cz * SUB + SUB):
				for x in range(cx * SUB, cx * SUB + SUB):
					lo = minf(lo, H[z * F + x])
			var depth := cm / 100.0 * EXAG
			level[cz * CELLS + cx] = lo + depth
			deepest = maxf(deepest, depth)
	var q := Quads.new()
	var hc := C * 0.5
	var under: Array[Vector3] = []
	for z in F:
		for x in F:
			var i := z * F + x
			var lv := level[(z / SUB) * CELLS + x / SUB]
			if wet[i] == 1 or H[i] >= lv:
				continue
			var p := _pos(x, z)
			var d := clampf((lv - H[i]) / 1.5, 0.0, 1.0)
			# It runs off downhill, slowly: the crests drift that way.
			q.add(Vector3(p.x - hc, lv, p.z - hc), Vector3(p.x + hc, lv, p.z - hc), Vector3(p.x + hc, lv, p.z + hc), Vector3(p.x - hc, lv, p.z + hc), Vector3.UP, Color(d, 0.15, 0, 1), -uphill.normalized() * 0.35)
			under.append(Vector3(p.x, lv, p.z))
	if under.is_empty():
		return
	var holder := Node3D.new()
	root.add_child(holder)
	var mi := MeshInstance3D.new()
	mi.mesh = q.mesh()
	var mat := _mat("res://corner/water.gdshader")
	_muddy(mat)
	mi.material_override = mat
	mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	holder.add_child(mi)
	var drift := {}
	for _k in under.size() / 40:
		var a: Vector3 = under[rng.randi() % under.size()]
		var at := Vector3i(roundi(a.x / VOX), roundi((a.y + 0.02) / VOX), roundi(a.z / VOX))
		var along := Vector3i(1, 0, 0) if rng.randf() < 0.5 else Vector3i(0, 0, 1)
		for j in rng.randi_range(2, 6):
			var col := Color(0.42, 0.30, 0.20) if rng.randf() < 0.6 else Color(0.62, 0.58, 0.30)
			drift[at + along * j] = col * (0.9 + 0.2 * rng.randf())
	if not drift.is_empty():
		_place_voxels(holder, drift, Vector3.ZERO, 0.0)
	live_flood = holder
	live_flood_rise = deepest
	live_flood_at = Vector3.ZERO
	for a in under:
		live_flood_at += a
	live_flood_at /= under.size()
	stats["live_flooded_columns"] = under.size()
	stats["live_flood_deepest_m"] = snappedf(deepest / EXAG, 0.01)


## Start the day's events from their beginning.
func _start_events() -> void:
	events_on = true
	event_t = 0.0
	shake_t = 0.0
	strike_was = STRIKE_EVERY
	quake_buzz_t = 0.0
	if live_flood != null:
		# Water rising over the ground: a long low rumble while it comes up.
		_buzz(int(FLOOD_RISE_S * 1000.0), 0.2)


## Feel it in the hand: vibrate a phone or tablet for this long, this hard (0..1). Nothing
## happens on a computer.
func _buzz(ms: int, strength: float) -> void:
	if OS.has_feature("mobile"):
		Input.vibrate_handheld(ms, clampf(strength, 0.05, 1.0))


## Each frame of a live event. A strike flickers (a leader, a dark gap, the main stroke) and
## lights the ground, then comes again every few seconds so it is not missed; flood water rises
## to its level over a few seconds and stays; the quake runs in _physics_process.
func _play_live_events(delta: float) -> void:
	event_t += delta
	if live_bolt != null:
		var t := fmod(event_t, STRIKE_EVERY)
		# A sharp crack with the leader, a heavier one with the main stroke.
		if t < strike_was:
			_buzz(40, 0.7)
		if t >= 0.14 and strike_was < 0.14:
			_buzz(220, 1.0)
		strike_was = t
		var on := t < 0.07 or (t > 0.14 and t < 0.42)
		live_bolt.visible = on
		live_flash.light_energy = (6.0 if t < 0.07 else 9.0 * (1.0 - smoothstep(0.14, 0.42, t)) + 1.0) if on else 0.0
		live_flash.omni_range = 18.0 if on else 9.0
	if live_flood != null:
		live_flood.position.y = -live_flood_rise * (1.0 - smoothstep(0.0, FLOOD_RISE_S, event_t))


## Forget the shown day's events before another day is built.
func _clear_live() -> void:
	events_on = false
	event_t = 0.0
	live_bolt = null
	live_flash = null
	live_flood = null
	live_plants = []
	for st in quake_stones:
		if is_instance_valid(st[0]):
			(st[0] as Node).queue_free()
	quake_stones = []
	quake_sway = []
	quake_body = null


## Dust: the sim works out how much the wind lifts off each cell (dry, bare, fine ground and
## wind past the speed that starts grains moving) and how much hangs in the valley's air. Here
## low sheets over the ground show it drifting downwind on each cell's own wind, and the air's
## haze dims the far ground toward the colour of the soil it came off. Nothing is placed by hand.
func _build_dust(root: Node3D, n: int, wind_cells: PackedFloat32Array) -> void:
	var dust: PackedByteArray = view.get_dust(day)
	var haze: float = view.get_haze(day)
	post.set_shader_parameter("dust_haze", 0.0)
	haze_now = clampf(haze, 0.0, 1.0)
	drift_mat = null
	if dust.is_empty():
		return
	# The colour of the dust: the top soil of the cells it comes off, weighted by how much
	# each gives, paled (fine dry grains scatter light).
	var tops: PackedByteArray = view.get_top_colors()
	var sum := Vector3.ZERO
	var w := 0.0
	for i in n * n:
		if dust[i] > 0:
			sum += Vector3(tops[i * 3], tops[i * 3 + 1], tops[i * 3 + 2]) * float(dust[i])
			w += dust[i]
	if w <= 0.0:
		return
	var c := sum / (w * 255.0)
	var col := Color(c.x, c.y, c.z).lerp(Color(0.95, 0.88, 0.76), 0.5)
	dust_rgb = col  # lit by the light rig before it reaches the post pass
	post.set_shader_parameter("dust_haze", clampf(haze, 0.0, 1.0) * 0.5)
	# The dust over the window and its margin, as the sim gives it.
	var m := CELLS + 2
	var img := Image.create(m, m, false, Image.FORMAT_RF)
	var lifted := 0.0
	for z in m:
		for x in m:
			var i := clampi(window.y - 1 + z, 0, n - 1) * n + clampi(window.x - 1 + x, 0, n - 1)
			var d := dust[i] / 255.0
			img.set_pixel(x, z, Color(d, 0, 0))
			if x > 0 and z > 0 and x <= CELLS and z <= CELLS:
				lifted += d
	stats["dust_here"] = snappedf(lifted, 0.01)
	stats["haze"] = snappedf(haze, 0.001)
	if lifted <= 0.0 and haze < 0.05:
		return
	# Three sheets over the ground, 1 m blocks following its height.
	var q := Quads.new()
	var hb := BLOCK * C * 0.5
	for k in 3:
		var up: float = [0.45, 1.0, 1.8][k]
		for z in range(0, F, BLOCK):
			for x in range(0, F, BLOCK):
				var hi := -1e9
				for zz in range(z, z + BLOCK):
					for xx in range(x, x + BLOCK):
						hi = maxf(hi, H[zz * F + xx])
				var p := _pos(x, z) + Vector3(hb - C * 0.5, hi + up, hb - C * 0.5)
				q.add(p + Vector3(-hb, 0, -hb), p + Vector3(hb, 0, -hb), p + Vector3(hb, 0, hb), p + Vector3(-hb, 0, hb), Vector3.UP, Color(1, 1, 1, k / 2.0))
	var mi := MeshInstance3D.new()
	mi.mesh = q.mesh()
	var mat := _mat("res://corner/drift.gdshader")
	mat.set_shader_parameter("dust_tex", ImageTexture.create_from_image(img))
	mat.set_shader_parameter("wind_tex", wind_tex)
	mat.set_shader_parameter("field_origin", Vector2(-L * 0.5 - 4.0, -L * 0.5 - 4.0))
	mat.set_shader_parameter("field_span", 4.0 * m)
	mat.set_shader_parameter("wind_to", wind_to)
	mat.set_shader_parameter("dust_colour", col)
	mat.set_shader_parameter("cell", C)
	mat.set_shader_parameter("haze", clampf(haze, 0.0, 1.0))
	mi.material_override = mat
	drift_mat = mat
	mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	root.add_child(mi)
	stats["dust_sheets"] = q.v.size() / 4


func _muddy(mat: ShaderMaterial) -> void:
	mat.set_shader_parameter("shallow", Color(0.72, 0.58, 0.38))
	mat.set_shader_parameter("deep", Color(0.46, 0.34, 0.20))
	mat.set_shader_parameter("foam", Color(0.88, 0.80, 0.64))


func _save_feel() -> void:
	var cf := ConfigFile.new()
	cf.set_value("input", "pan_speed", pan_speed)
	cf.set_value("input", "zoom_need", zoom_need)
	cf.save("user://feel.cfg")


## The live corner's ground and water, from the sim alone. Soft ground follows the sim's smooth
## height in small steps; only bare bedrock (the sim's outcrops) stands in ledges. Water stands
## at the land's level over each cell's ground: one flat surface in a pond, a gently falling one
## down a stream, and whatever ground rises above it is dry (banks, islands). White water only
## where the surface itself drops, which happens where a stream crosses a rock ledge.
func _ground_and_water_from_levels(raw: PackedFloat32Array, tier: PackedInt32Array, lo: float, cell_h: PackedFloat32Array) -> Array[Vector2i]:
	var m := CELLS + 2
	surf.resize(F * F)
	surf.fill(-1e9)
	for z in F:
		for x in F:
			var i := z * F + x
			var rock := _bilerp(rocky_s, x, z) > 0.5
			H[i] = tier[i] * LEDGE if rock else snappedf(raw[i], 0.055 if painted else STEP)
			# The water surface: a blend of the neighbouring water cells' surfaces only.
			var fx := (x + 0.5) / SUB + 1.0 - 0.5
			var fz := (z + 0.5) / SUB + 1.0 - 0.5
			var x0 := clampi(int(floor(fx)), 0, m - 2)
			var z0 := clampi(int(floor(fz)), 0, m - 2)
			var tx := clampf(fx - x0, 0.0, 1.0)
			var tz := clampf(fz - z0, 0.0, 1.0)
			var sw := 0.0
			var sv := 0.0
			var wsum := 0.0
			for c in [[0, 0, (1 - tx) * (1 - tz)], [1, 0, tx * (1 - tz)], [0, 1, (1 - tx) * tz], [1, 1, tx * tz]]:
				var k: int = (z0 + c[1]) * m + x0 + c[0]
				wsum += c[2]
				if level_s[k] > 0.0:
					sw += c[2]
					sv += c[2] * (cell_h[k] + level_s[k] - lo) * EXAG
			if sw <= 0.0:
				continue
			var s := sv / sw
			# Mostly inside a water cell: the water covers its ground even where the drawn ground
			# steps up (a ledge), so the stream rides over the rock and falls off it.
			if rock and sw / wsum > 0.5:
				s = maxf(s, H[i] + 0.12)
			# Leaving the water cells, water needs ground ever further below it, so the shore
			# fades out with the ground instead of ending on the line where the cells stop.
			if painted and not rock and sw > 0.999 and raw[i] < s:
				# A shallow pond can be thinner than one drawn terrain step.
				H[i] = minf(H[i], raw[i])
			if s > H[i] + 0.02 + (1.0 - sw / wsum) * 0.6:
				surf[i] = s
	# Wet where water stands; a dry stream bed this month is a shallow trough.
	var out: Array[Vector2i] = []
	for i in F * F:
		wet[i] = 1 if surf[i] > -1e8 else 0
		if wet[i] == 0 and chan[i] == 1:
			H[i] -= 0.2
	for z in range(1, F - 1):
		for x in range(1, F - 1):
			var i := z * F + x
			if wet[i] == 0:
				continue
			for d in [Vector2i(1, 0), Vector2i(-1, 0), Vector2i(0, 1), Vector2i(0, -1)]:
				var j: int = (z + d.y) * F + x + d.x
				if wet[j] == 1 and surf[j] < surf[i] - 0.4:
					out.append(Vector2i(x + d.x, z + d.y))
	return out


# ---------------------------------------------------------------------------------------------
# Measuring: what size each kind was drawn at, and a figure and pole to check it by eye


func _measure(kind: String, at: Vector3, height: float, width: float) -> void:
	if not measured.has(kind):
		measured[kind] = []
	measured[kind].append([at, height, width])


## A voxel model's drawn height above its foot and its widest span, metres.
func _measure_voxels(kind: String, vox: Dictionary, at: Vector3) -> void:
	var lo := Vector3i(1 << 20, 1 << 20, 1 << 20)
	var hi := -lo
	for k in vox:
		lo = Vector3i(mini(lo.x, k.x), mini(lo.y, k.y), mini(lo.z, k.z))
		hi = Vector3i(maxi(hi.x, k.x), maxi(hi.y, k.y), maxi(hi.z, k.z))
	if vox.is_empty():
		return
	_measure(kind, at, (hi.y + 0.5) * VOX, (maxi(hi.x - lo.x, hi.z - lo.z) + 1) * VOX)


## Smallest, middle and largest height and width of each kind, metres, into the stats.
func _report_sizes() -> void:
	var out := {}
	for kind in measured:
		var hs: Array = measured[kind].map(func(m): return m[1])
		var ws: Array = measured[kind].map(func(m): return m[2])
		hs.sort()
		ws.sort()
		out[kind] = "n %d, tall %.2f / %.2f / %.2f m, wide %.2f / %.2f / %.2f m" % [hs.size(),
			hs[0], hs[hs.size() / 2], hs[-1], ws[0], ws[ws.size() / 2], ws[-1]]
	stats["sizes_m"] = out
	print("corner sizes (smallest / middle / largest): ", JSON.stringify(out, "  "))


## Beside the middle-sized one of each kind: a 1.7 m person and a pole banded every half metre
## (red and white, a dark band at each whole metre), as tall as the next whole metre above it.
func _build_rulers(root: Node3D) -> void:
	var box := BoxMesh.new()
	box.size = Vector3.ONE
	var parts: Array = []  # [centre, size, colour]
	for kind in ["reed", "grass"] + STAND_KINDS + ["boulder"]:
		if not measured.has(kind):
			continue
		var list: Array = measured[kind].duplicate()
		list.sort_custom(func(a, b): return a[1] < b[1])
		var m: Array = list[list.size() / 2]
		var at: Vector3 = m[0]
		var side: Vector3 = Vector3(1, 0, 1).normalized() * (float(m[2]) * 0.5 + 0.6)
		var foot: Vector3 = at + side
		foot.y = maxf(_height_at(foot), at.y)
		ruler_at[kind] = foot
		# The pole.
		var top: float = maxf(ceilf(float(m[1])), 1.0)
		var b := 0
		while b * 0.5 < top:
			var col := Color(0.85, 0.12, 0.1) if b % 2 == 0 else Color(0.97, 0.97, 0.95)
			parts.append([foot + Vector3(0, b * 0.5 + 0.25, 0), Vector3(0.08, 0.5, 0.08), col])
			if b % 2 == 1:
				parts.append([foot + Vector3(0, b * 0.5 + 0.5, 0), Vector3(0.14, 0.03, 0.14), Color(0.1, 0.1, 0.1)])
			b += 1
		# The person, 1.7 m: legs, body, head, arms; a step past the pole.
		var me: Vector3 = foot + Vector3(1, 0, -1).normalized() * 0.55
		me.y = maxf(_height_at(me), at.y)
		var blue := Color(0.15, 0.35, 0.95)
		parts.append([me + Vector3(-0.08, 0.43, 0), Vector3(0.12, 0.86, 0.14), Color(0.2, 0.2, 0.3)])
		parts.append([me + Vector3(0.08, 0.43, 0), Vector3(0.12, 0.86, 0.14), Color(0.2, 0.2, 0.3)])
		parts.append([me + Vector3(0, 1.18, 0), Vector3(0.36, 0.64, 0.2), blue])
		parts.append([me + Vector3(-0.23, 1.15, 0), Vector3(0.09, 0.6, 0.1), blue])
		parts.append([me + Vector3(0.23, 1.15, 0), Vector3(0.09, 0.6, 0.1), blue])
		parts.append([me + Vector3(0, 1.59, 0), Vector3(0.2, 0.22, 0.2), Color(0.8, 0.6, 0.45)])
	var xf: Array = []
	var cols: Array = []
	for p in parts:
		xf.append(Transform3D(Basis.from_scale(p[1]), p[0]))
		cols.append(p[2])
	_multimesh(root, box, xf, cols, true, "res://corner/voxel.gdshader")


## How high the eye stands at `ppu` pixels per metre: the height a long lens (LENS_DEG across)
## would need to frame what the screen shows. Close in that is a few hundred metres; a view
## kilometres wide stands above where clouds form.
func _eye_m(ppu: float) -> float:
	return (LOW_RES.x / ppu) / (2.0 * tan(deg_to_rad(LENS_DEG) * 0.5))


## How much of the cloud layer shows at `ppu`: none while the eye is below the cloud base,
## all once it stands well above it.
func _sky_at(ppu: float) -> float:
	if not framed or scarp or cloud_cover <= 0.0:
		return 0.0
	# Low rain clouds would cover the land at middle zooms too; they show only once the view is
	# wide (the eye above CLOUD_EYE_M), so the land stays what a closer view is about.
	var lo := maxf(cloud_base * 1.05, CLOUD_EYE_M)
	return smoothstep(lo, maxf(cloud_base * 1.45 + 200.0, lo * 1.4), _eye_m(ppu))


## The sim's clouds for the shown day: cover, base and the wind that carries them, lit by the
## moment's light, and the clear air's haze.
func _light_clouds(date: Dictionary) -> void:
	cloud_cover = clampf(float(date.get("cloud", 0.0)), 0.0, 1.0)
	cloud_base = float(date.get("cloud_base_m", 1500))
	# The wind higher up blows from the same side as at the ground, about twice as hard.
	var a := float(date.get("wind_from", 0)) * PI / 4.0
	cloud_wind = -Vector2(sin(a), -cos(a)) * float(date.get("wind", 3.0)) * 2.0
	var kc: Color = light.key_colour
	var ke: float = light.key_energy
	var sc: Color = light.sky_colour
	var se: float = light.sky_energy
	# Above the clouds the sun is not dimmed by them: the tops take its full light (and the
	# sky's), whatever the weather beneath. The far side takes only the sky's.
	var e: float = light.elevation
	var up := smoothstep(-3.0, 8.0, e)
	var night := 0.12 + 0.18 * float(light.get("moon_lit", 0.0)) * (1.0 - up)
	var lit := (Color(kc.r, kc.g, kc.b).lerp(Color.WHITE, 0.35) * 1.02 + sc * 0.12) * maxf(up, night)
	var shade := (sc.lerp(Color(0.66, 0.70, 0.78), 0.75) * 0.95) * maxf(up, night)
	if light.storm:
		shade = shade * 0.85
	var cm := clouds.material_override as ShaderMaterial
	var sm := cloud_shadows.material_override as ShaderMaterial
	# A convection cell is about as wide as the air it rises through is deep: higher clouds, bigger.
	# (Real cells are as wide as the air is deep, a kilometre or more; drawn that size one cloud
	# would fill the whole land, so they are drawn a quarter of it, keeping the rule's order.)
	var cell := clampf(cloud_base * 0.25, 90.0, 600.0)
	cm.set_shader_parameter("cover", minf(cloud_cover, CLOUD_SHOWN))
	sm.set_shader_parameter("cover", cloud_cover)
	for m in [cm, sm]:
		m.set_shader_parameter("cell_m", cell)
		m.set_shader_parameter("seed", float(day % 997))
		m.set_shader_parameter("drift", cloud_drift)
	cm.set_shader_parameter("lit_colour", Color(minf(lit.r, 1.0), minf(lit.g, 1.0), minf(lit.b, 1.0)))
	cm.set_shader_parameter("shade_colour", Color(minf(shade.r, 1.0), minf(shade.g, 1.0), minf(shade.b, 1.0)))
	var kd: Vector3 = light.key_dir
	var ts := Vector2(kd.x, kd.z)
	cm.set_shader_parameter("to_sun", ts.normalized() if ts.length() > 0.01 else Vector2(0, -1))
	# The air between the eye and the ground: Rayleigh scattering and fine aerosol in clear air,
	# per km at the ground, thinning with height (see _place_clouds). The sim's dust has its own
	# haze in the post pass (dust_haze), so it is not counted again here.
	air_tau = 0.10
	var air := Color(kc.r * ke, kc.g * ke, kc.b * ke) * 0.5 + sc * se * 0.75
	var veil := Color(0.70, 0.80, 0.98) * air
	post.set_shader_parameter("veil_colour", Vector3(minf(veil.r, 1.0), minf(veil.g, 1.0), minf(veil.b, 1.0)))
	if cam != null and framed:
		_place_camera()


## Put the cloud sheets at the cloud base over what the camera sees, and set the air's veil for
## how high the eye stands.
func _place_clouds(sky_k: float, at: Vector3, back: Vector3, ppu: float) -> void:
	var shows := sky_k > 0.0
	clouds.visible = shows
	var eye := _eye_m(ppu) if framed and not scarp else 0.0
	# Looking down through air that thins with height (aerosol scale height about 1.2 km).
	var tau := air_tau * AIR_SCALE_KM * (1.0 - exp(-eye / 1000.0 / AIR_SCALE_KM))
	post.set_shader_parameter("air_veil", 1.0 - exp(-tau))
	var y := cloud_base
	var span := maxf(LOW_RES.x, LOW_RES.y / maxf(back.y, 0.2)) / ppu * 1.6
	# The shadows fall on the land at every zoom. Their sheet hangs just over the tallest trees
	# above the ground the camera sees, and reads the clouds at the cloud base along the sun's ray.
	var kd: Vector3 = light.get("key_dir", Vector3.UP)
	var low := at.y + land_relief + 40.0
	var s := at + kd * ((low - at.y) / maxf(kd.y, 0.15))
	cloud_shadows.position = Vector3(s.x, low, s.z)
	cloud_shadows.scale = Vector3(span * 1.5, 1.0, span * 1.5)
	var up := (y - low) / maxf(kd.y, 0.15)
	(cloud_shadows.material_override as ShaderMaterial).set_shader_parameter("lift", Vector2(kd.x, kd.z) * up)
	cloud_shadows.visible = framed and not scarp and cloud_cover > 0.0 and light.get("key_energy", 0.0) > 0.05 and kd.y > 0.1
	if not shows:
		return
	# The point on the cloud layer the camera looks through at the screen's middle.
	var c := at + back * ((y - at.y) / maxf(back.y, 0.05))
	clouds.position = Vector3(c.x, y, c.z)
	clouds.scale = Vector3(span, 1.0, span)
	(clouds.material_override as ShaderMaterial).set_shader_parameter("fade", sky_k)
## The hour of the day the corner shows on `d`: --hour, or two and a half hours before sunset.
func _shown_hour(d: int) -> float:
	return hour if hour >= 0.0 else SkyLight.sunset_hour(view.get_day(d)) - 2.5


## --find-herd: run on from the given day until a herd is on the land at the shown hour (up to
## two years), and put the corner where it stands.
func _find_herd(t0: int) -> void:
	var want := find_herd
	find_herd = ""
	var names: PackedStringArray = view.herd_species()
	var n: int = view.get_size()
	view.set_ground(view.get_heights())
	for d in range(day, day + 720):
		while view.get_days_recorded() <= d + 1 and Time.get_ticks_msec() - t0 < 300000:
			view.request_days(200)
			OS.delay_msec(10)
		var a: PackedFloat32Array = view.get_herds(d, int(_shown_hour(d)))
		var k := 0
		while k < a.size() and want != "any" and names[int(a[k + 4])] != want:
			k += 8
		if k >= a.size():
			continue
		day = d
		var c := Vector2i(int(a[k] + n * 0.5), int(a[k + 2] + n * 0.5))
		at_cell = (c - Vector2i(CELLS / 2, CELLS / 2)).clamp(Vector2i.ZERO, Vector2i(n - CELLS, n - CELLS))
		print("corner: a herd on day ", d, " at ", c)
		return
	print("corner: no herd on the land in two years from day ", day)


## Ground height as drawn around the corner, at a point in sim cells.
func _far_height(gx: float, gz: float) -> float:
	var m := map_n + 1
	var x := clampf(gx, 0.0, map_n - 0.001)
	var z := clampf(gz, 0.0, map_n - 0.001)
	var cx := int(x)
	var cz := int(z)
	var fx := x - cx
	var fz := z - cz
	return lerpf(lerpf(far_h[cz * m + cx], far_h[cz * m + cx + 1], fx), lerpf(far_h[(cz + 1) * m + cx], far_h[(cz + 1) * m + cx + 1], fx), fz)


## The herds on the land at the shown hour, each animal where the sim's herd spreads it: lying
## at rest, heads down feeding (a few looking up), heads up walking. Rebuilt when the hour
## steps; cheap (a few multimeshes).
func _build_herds() -> void:
	if is_instance_valid(herd_root):
		herd_root.queue_free()
	herd_root = null
	herd_marks = []
	if specimen != "" or map_n == 0 or not is_instance_valid(corner_root) or far_h.is_empty():
		return
	var n := map_n
	var a: PackedFloat32Array = view.get_herds(day, int(float(light.get("hour", _shown_hour(day)))))
	var names: PackedStringArray = view.herd_species()
	herd_root = Node3D.new()
	herd_root.name = "herds"
	corner_root.add_child(herd_root)
	var xfs := {}
	var cols := {}
	var count := 0
	var here := 0
	var mids := {}  # herd id -> [sum of positions, animals, species, doing]
	for k in range(0, a.size(), 8):
		var gx := a[k] + n * 0.5
		var gz := a[k + 2] + n * 0.5
		var p := Vector3((gx - window.x) * 4.0 - L * 0.5, 0.0, (gz - window.y) * 4.0 - L * 0.5)
		var inside := absf(p.x) < L * 0.5 - 0.5 and absf(p.z) < L * 0.5 - 0.5
		var hid := int(a[k + 7])
		if not mids.has(hid):
			mids[hid] = [Vector3.ZERO, 0, names[int(a[k + 4])], int(a[k + 5])]
		mids[hid][0] += Vector3(p.x, _height_at(p) if inside else _far_height(gx, gz), p.z)
		mids[hid][1] += 1
		if inside and _wet_at(p):
			continue
		p.y = _height_at(p) if inside else _far_height(gx, gz)
		var doing := int(a[k + 5])
		var pose := HerdShapes.HEAD_UP
		if doing == 0:
			pose = HerdShapes.LYING
		elif (doing == 1 and a[k + 6] < 0.75) or doing == 3:
			pose = HerdShapes.HEAD_DOWN
		var key := "%s:%d" % [names[int(a[k + 4])], pose]
		if not xfs.has(key):
			xfs[key] = []
			cols[key] = []
		# Quarter turns only, like the trees, so voxel faces stay on the grid.
		xfs[key].append(Transform3D(Basis(Vector3.UP, snappedf(a[k + 3], PI * 0.5)), p))
		var v := 0.9 + 0.2 * a[k + 6]
		cols[key].append(Color(v, v, v))
		count += 1
		if inside:
			here += 1
	for key in xfs:
		if not herd_meshes.has(key):
			var parts: PackedStringArray = key.split(":")
			herd_meshes[key] = _voxel_mesh(HerdShapes.animal(parts[0], int(parts[1])), HerdShapes.VOX)
		_multimesh(herd_root, herd_meshes[key], xfs[key], cols[key], true, "res://corner/voxel.gdshader")
	stats["herd_animals"] = "%d on the land, %d in the corner" % [count, here]
	herd_marks = []
	var ids := mids.keys()
	ids.sort()
	for hid in ids:
		var e: Array = mids[hid]
		herd_marks.append([e[0] / e[1], e[2], e[1], e[3]])
	_update_hud()


const DOING := ["resting", "feeding", "walking", "drinking"]


func _herd_name(species: String, count: int) -> String:
	return species + ("s" if species == "gazelle" and count != 1 else "")


## B: glide the view to the next herd on the land (the corner follows once it gets there).
func _go_to_herd() -> void:
	if herd_marks.is_empty() or busy:
		return
	herd_next = herd_next % herd_marks.size()
	var p: Vector3 = herd_marks[herd_next][0]
	herd_next += 1
	focus = Vector3(p.x, p.y, p.z)
	pan_idle = 0.0
	_place_camera()


## Markers for the herds: over each one on screen, a small tag with what and how many; for one
## off screen, the tag sits at the screen's edge with an arrow toward it and how far it is.
func _update_marks() -> void:
	if marks_layer == null or cam == null:
		return
	var tags := marks_layer.get_children()
	while tags.size() < herd_marks.size():
		var tag := Control.new()
		tag.mouse_filter = Control.MOUSE_FILTER_IGNORE
		var arrow := Polygon2D.new()
		arrow.polygon = PackedVector2Array([Vector2(-9, -8), Vector2(9, -8), Vector2(0, 8)])
		arrow.color = Color(1, 0.97, 0.88)
		tag.add_child(arrow)
		var label := Label.new()
		label.add_theme_color_override("font_color", Color(1, 0.97, 0.88))
		label.add_theme_color_override("font_shadow_color", Color(0, 0, 0, 0.85))
		label.add_theme_constant_override("shadow_offset_x", 1)
		label.add_theme_constant_override("shadow_offset_y", 1)
		label.add_theme_font_size_override("font_size", roundi(18 * ui_scale))
		tag.add_child(label)
		marks_layer.add_child(tag)
		tags.append(tag)
	var scr := get_viewport_rect().size
	var k := scr / Vector2(LOW_RES)
	var margin := 34.0 * ui_scale
	var inner := Rect2(Vector2.ZERO, scr).grow(-margin)
	for j in tags.size():
		var tag: Control = tags[j]
		tag.visible = j < herd_marks.size() and is_instance_valid(herd_root)
		if not tag.visible:
			continue
		var m: Array = herd_marks[j]
		var at: Vector3 = m[0] + Vector3(0, 2.5, 0)
		var s := cam.unproject_position(at) * k
		var arrow: Polygon2D = tag.get_child(0)
		var label: Label = tag.get_child(1)
		arrow.scale = Vector2.ONE * ui_scale
		var what := "%d %s" % [m[2], _herd_name(m[1], m[2])]
		if inner.has_point(s) and not cam.is_position_behind(at):
			# Over the herd: the arrow points down at it, the tag above.
			tag.position = s
			arrow.rotation = 0.0
			label.text = what
			label.position = Vector2(-label.get_combined_minimum_size().x * 0.5, -label.get_combined_minimum_size().y - 8.0 * ui_scale)
		else:
			# Off screen: on the edge, toward it.
			var c := scr * 0.5
			var d := (s - c)
			if d.length() < 1.0:
				d = Vector2(0, 1)
			var t := minf(absf(inner.size.x * 0.5 / maxf(absf(d.x), 0.001)), absf(inner.size.y * 0.5 / maxf(absf(d.y), 0.001)))
			var e := c + d * t
			tag.position = e
			arrow.rotation = d.angle() - PI * 0.5
			var far_m := Vector2(at.x - focus.x, at.z - focus.z).length()
			label.text = "%s  %d m" % [what, roundi(far_m / 10.0) * 10]
			var ls := label.get_combined_minimum_size()
			# Text on the screen side of the arrow.
			var inward := -d.normalized()
			label.position = inward * (ls.length() * 0.5 + 10.0 * ui_scale) - ls * 0.5
