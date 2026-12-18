extends Node
## Touch controls for the corner on a phone or tablet. The corner adds this node only where
## there is a touch screen; desktop mouse, trackpad and keys stay as they are.
##
## One finger drags the ground. Two fingers pinch to zoom and twist to turn the view a quarter
## at a time (the same steps as Q and E). Three fingers tapped together show or hide the
## frame-rate readout. A row of buttons stands in for the keys: a day back, a day on, the next
## weather event, and the land settings.

## Twist this far, degrees, to turn the view a quarter.
const TWIST_DEG := 35.0
## Pinch this much (natural log of the spread) to move one zoom level; the levels are about
## a third apart.
const PINCH_STEP := 0.28

var corner: Control
var fingers := {}          ## touch index -> where it is now
var spread := 0.0          ## distance between two fingers at the last event
var angle := 0.0           ## their angle at the last event
var twist := 0.0           ## twist gathered since the last quarter turn, degrees
var three_at := 0          ## when a third finger came down, msec
var bar: HBoxContainer


func _ready() -> void:
	var ui: Theme = corner._ui_theme()
	bar = HBoxContainer.new()
	bar.theme = ui
	bar.add_theme_constant_override("separation", int(10 * corner.ui_scale))
	for b in [["< day", func(): corner._go_to_day(corner.day - 1)],
			["day >", func(): corner._go_to_day(corner.day + 1)],
			["month >", func(): corner._go_to_day(corner.day + 30)],
			["hour >", func(): corner._step_hour(1.0)],
			["next event", func(): corner._next_event()],
			["land", func(): corner.panel.visible = not corner.panel.visible]]:
		var btn := Button.new()
		btn.text = b[0]
		btn.focus_mode = Control.FOCUS_NONE
		btn.pressed.connect(b[1])
		bar.add_child(btn)
	corner.add_child(bar)
	corner.get_viewport().size_changed.connect(_place)
	bar.resized.connect(_place)
	_place.call_deferred()


## Keep the text and buttons clear of the notch and the rounded corners.
func _place() -> void:
	var win := corner.get_viewport_rect().size
	var safe := Rect2(Vector2.ZERO, win)
	var screen := Vector2(DisplayServer.screen_get_size())
	if screen.x > 0.0:
		var s := DisplayServer.get_display_safe_area()
		var k := win / screen
		safe = Rect2(Vector2(s.position) * k, Vector2(s.size) * k)
	var pad: float = 12.0 * corner.ui_scale
	corner.fps_label.position = safe.position + Vector2(pad, pad)
	if corner.hud != null:
		corner.hud.position = safe.position + Vector2(pad, pad + 40.0 * corner.ui_scale)
	bar.position = Vector2(safe.position.x + pad, safe.end.y - bar.size.y - pad)


func _unhandled_input(e: InputEvent) -> void:
	if e is InputEventScreenTouch:
		var t := e as InputEventScreenTouch
		if t.pressed:
			fingers[t.index] = t.position
		else:
			fingers.erase(t.index)
		if fingers.size() == 3 and t.pressed:
			three_at = Time.get_ticks_msec()
		elif fingers.is_empty() and three_at > 0 and Time.get_ticks_msec() - three_at < 350:
			corner.fps_label.visible = not corner.fps_label.visible
			three_at = 0
		_reset_pair()
	elif e is InputEventScreenDrag:
		var d := e as InputEventScreenDrag
		if not fingers.has(d.index):
			return
		var before := _middle()
		fingers[d.index] = d.position
		if fingers.size() == 1:
			_pan_screen(d.relative)
		elif fingers.size() == 2:
			_pan_screen(_middle() - before)
			_pinch_and_twist()


func _middle() -> Vector2:
	var m := Vector2.ZERO
	for p in fingers.values():
		m += p
	return m / maxf(1.0, fingers.size())


func _pair() -> Array:
	var ps: Array = fingers.values()
	return [ps[0], ps[1]]


func _reset_pair() -> void:
	twist = 0.0
	if fingers.size() == 2:
		var p := _pair()
		spread = (p[1] - p[0]).length()
		angle = (p[1] - p[0]).angle()


## The ground follows the fingers one to one, as it follows the mouse.
func _pan_screen(rel: Vector2) -> void:
	if rel == Vector2.ZERO or not corner.built:
		return
	var k: float = corner._ppu() * corner.get_viewport_rect().size.y / corner.LOW_RES.y
	corner._pan(-rel / k)


func _pinch_and_twist() -> void:
	if not corner.built:
		return
	var p := _pair()
	var v: Vector2 = p[1] - p[0]
	var now_spread := v.length()
	if spread > 1.0 and now_spread > 1.0:
		var before: int = corner.zoom_i
		corner._zoom_by(log(now_spread / spread) / PINCH_STEP)
		if corner.zoom_i != before:
			corner._buzz(8, 0.3)
	spread = now_spread
	var a := v.angle()
	twist += rad_to_deg(wrapf(a - angle, -PI, PI))
	angle = a
	if absf(twist) > TWIST_DEG:
		# Fingers turning clockwise on screen turn the ground clockwise under them.
		corner.yaw_deg += 90.0 * signf(twist)
		corner._place_camera()
		corner._buzz(12, 0.5)
		twist = 0.0
