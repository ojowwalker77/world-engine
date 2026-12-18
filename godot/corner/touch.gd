extends Node
## Touch controls for the corner on a phone or tablet. The corner adds this node only where
## there is a touch screen; desktop mouse, trackpad and keys stay as they are.
##
## Nothing is drawn over the land on a phone: no text, no buttons (those stay on the desktop).
## One finger drags the ground. Two fingers pinch to zoom and twist to turn the view a quarter
## at a time (the same steps as Q and E). A double tap jumps to the next weather event (as N).
## Three fingers tapped together show or hide the frame-rate readout.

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
var tap_at := 0            ## when the last one-finger tap ended, msec
var tap_pos := Vector2.ZERO
var down_at := 0           ## when the single finger came down, msec
var down_pos := Vector2.ZERO
const DOUBLE_TAP_MS := 300
const TAP_MOVE_PX := 24.0


func _ready() -> void:
	if corner.hud != null:
		corner.hud.visible = false
	corner.fps_label.visible = false
	corner.get_viewport().size_changed.connect(_place)
	_place.call_deferred()


## Keep the frame-rate readout clear of the notch and the rounded corners.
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


## A short touch that barely moved; two of them close together jump to the next event.
func _tap(t: InputEventScreenTouch) -> void:
	if t.pressed:
		down_at = Time.get_ticks_msec()
		down_pos = t.position
		return
	var now := Time.get_ticks_msec()
	if now - down_at > 250 or t.position.distance_to(down_pos) > TAP_MOVE_PX * corner.ui_scale:
		tap_at = 0
		return
	if tap_at > 0 and now - tap_at < DOUBLE_TAP_MS and t.position.distance_to(tap_pos) < 3.0 * TAP_MOVE_PX * corner.ui_scale:
		tap_at = 0
		corner._buzz(15, 0.4)
		corner._next_event()
		return
	tap_at = now
	tap_pos = t.position


func _unhandled_input(e: InputEvent) -> void:
	if e is InputEventScreenTouch:
		var t := e as InputEventScreenTouch
		if t.pressed:
			fingers[t.index] = t.position
		else:
			fingers.erase(t.index)
		if fingers.size() <= 1 and (t.pressed and fingers.size() == 1 or not t.pressed and fingers.is_empty()):
			_tap(t)
		elif fingers.size() > 1:
			tap_at = 0
			down_at = 0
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
