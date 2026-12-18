extends SceneTree
## Draws the app icon in code: a 64 x 64 pixel stepped knoll with a brook and an oak against the
## corner's warm evening sky, blown up with hard pixels to 1024 x 1024. Writes
## godot/ios/icon.png (not kept in git), which the iOS export preset points at.
##
##   godot --headless --path godot -s ../scripts/ios-icon.gd

const N := 64

const SKY_TOP := Color(0.98, 0.88, 0.64)
const SKY_LOW := Color(0.93, 0.74, 0.47)
const GRASS := Color(0.55, 0.66, 0.24)
const GRASS_LIT := Color(0.76, 0.80, 0.32)
const ROCK := Color(0.72, 0.56, 0.38)
const ROCK_DARK := Color(0.52, 0.38, 0.27)
const WATER := Color(0.36, 0.62, 0.66)
const WATER_LIT := Color(0.62, 0.82, 0.78)
const BARK := Color(0.40, 0.24, 0.17)
const LEAF := Color(0.63, 0.72, 0.22)
const LEAF_LIT := Color(0.95, 0.80, 0.27)
const LEAF_DARK := Color(0.38, 0.50, 0.18)


func _initialize() -> void:
	var img := Image.create(N, N, false, Image.FORMAT_RGB8)
	for y in N:
		for x in N:
			img.set_pixel(x, y, SKY_TOP.lerp(SKY_LOW, float(y) / N))
	# Three ledges stepping down to the right, each a grass lip over a rock face.
	var tops := [30, 38, 46]
	var starts := [0, 26, 44, N]
	for k in 3:
		for x in range(starts[k], starts[k + 1]):
			for y in range(tops[k], N):
				var c := ROCK if (x + y) % 7 != 0 else ROCK_DARK
				if y < tops[k] + 2:
					c = GRASS_LIT if x % 5 != 0 else GRASS
				elif y < tops[k] + 3:
					c = GRASS
				img.set_pixel(x, y, c)
	# A brook along the middle ledge, falling over its edge onto the lowest.
	for x in range(30, 44):
		for y in range(38, 41):
			img.set_pixel(x, y, WATER_LIT if (x + y * 3) % 9 == 0 else WATER)
	for y in range(38, 50):
		for x in range(42, 45):
			img.set_pixel(x, y, WATER_LIT if (y + x) % 3 == 0 else WATER)
	for x in range(42, N):
		for y in range(46, 50):
			img.set_pixel(x, y, WATER_LIT if (x + y * 3) % 9 == 0 else WATER)
	# The oak on the top ledge: a trunk and a crown of overlapping round clumps, lit from the
	# upper right, every pixel chosen from where it sits.
	for y in range(18, 31):
		for x in range(13, 16):
			img.set_pixel(x, y, BARK)
	var clumps := [Vector3(14, 14, 8), Vector3(8, 17, 5), Vector3(21, 16, 6), Vector3(15, 8, 5)]
	for cl in clumps:
		for y in range(int(cl.y - cl.z), int(cl.y + cl.z) + 1):
			for x in range(int(cl.x - cl.z), int(cl.x + cl.z) + 1):
				var d := Vector2(x - cl.x, y - cl.y)
				if d.length() > cl.z or x < 0 or y < 0:
					continue
				var lit: float = (d.x - d.y) / cl.z
				var c := LEAF
				if lit > 0.55:
					c = LEAF_LIT
				elif lit < -0.6:
					c = LEAF_DARK
				if (x * 7 + y * 13) % 11 == 0:
					c = LEAF_DARK
				img.set_pixel(x, y, c)
	img.resize(1024, 1024, Image.INTERPOLATE_NEAREST)
	DirAccess.make_dir_recursive_absolute(ProjectSettings.globalize_path("res://ios"))
	# Keep the editor from importing the generated files.
	FileAccess.open("res://ios/.gdignore", FileAccess.WRITE).store_string("")
	var err := img.save_png("res://ios/icon.png")
	print("ios icon: ", "saved godot/ios/icon.png" if err == OK else "failed %d" % err)
	quit(err)
