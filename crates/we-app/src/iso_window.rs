//! The path-traced view in a window: the iso renderer draws straight into it (a CAMetalLayer on
//! macOS, the window itself on Windows). The picture keeps getting better while it holds still;
//! once it no longer changes, no more frames are drawn until something moves.
//!
//! The world runs while the window is open (see `live`): time moves the sun and the animals,
//! and the days turn. While time runs the picture changes every frame.
//!
//! Drag to pan, scroll to zoom, Q/E to turn by an eighth, Space to stop or start time, 1 / 2 / 3
//! for 1x, 4x, 16x, Esc to quit. Hold the right button on the land to ask the band for something
//! there; rest the pointer on a person to follow them or listen to them (`play.rs`). Esc closes
//! those first.

use std::cell::RefCell;
#[cfg(not(target_os = "macos"))]
use std::ffi::c_void;
use std::rc::Rc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowId};

use crate::iso::{self, Shot};
use crate::live::Live;
use crate::panel::PanelState;
use crate::play::Play;

/// The farthest the window's camera goes out: metres of land from the top of the window to the
/// bottom. About the shore with the boat, the band and the reeds in one view, people still
/// readable. Stills and clips (`--shot`, `--clip`) are not held to it.
pub const FARTHEST_M: f32 = 20.0;
/// The closest the window's camera comes in.
pub const NEAREST_M: f32 = 8.0;

/// A wheel turn of `steps` from `view_height`, held between [`NEAREST_M`] and [`FARTHEST_M`].
fn zoomed(view_height: f32, steps: f32) -> f32 {
    (view_height * 0.9f32.powf(steps)).clamp(NEAREST_M, FARTHEST_M)
}

struct Open {
    // Dropped first: the renderer lets go of the surface before the layer and window go.
    scene: iso::Scene,
    #[cfg(target_os = "macos")]
    _layer: raw_window_metal::Layer,
    window: Window,
}

struct App {
    live: Live,
    /// When the clock was last moved on.
    last: Instant,
    shot: Shot,
    open: Option<Open>,
    error: Option<String>,
    dragging: bool,
    last_cursor: Option<(f64, f64)>,
    drag_target: [f64; 3],
    started: Instant,
    frames: u32,
    since: Instant,
    gpu_ms: f32,
    play: Play,
    /// Asks given on the wheel (`None` calls the ask back), waiting to go to the band.
    asks: Rc<RefCell<Vec<Option<we_scene::people::AskSpot>>>>,
}

/// Output (TSR) and internal (path-traced) sizes for a window of physical size `phys` at
/// `scale_factor`. Tracing at 2/3 of logical points (e.g. 960x600 for a 1440x900 Retina window)
/// and temporally upscaling into a logical-resolution buffer (hardware-blitted to Retina) keeps
/// frame times at ~100 fps while preserving sharpness and smooth edges.
fn window_sizes(phys_w: u32, phys_h: u32, scale_factor: f64) -> ((u32, u32), (u32, u32)) {
    let scale = scale_factor.max(1.0);
    let lw = (((phys_w as f64 / scale).round() as u32).max(2) & !1).min(phys_w.max(2));
    let lh = (((phys_h as f64 / scale).round() as u32).max(2) & !1).min(phys_h.max(2));
    let (rw, rh) = if u64::from(lw) * u64::from(lh) > 800 * 600 {
        let w = (((lw as f64 * 2.0 / 3.0).round() as u32).max(2) & !1).min(lw);
        let h = (((lh as f64 * 2.0 / 3.0).round() as u32).max(2) & !1).min(lh);
        (w.max(2), h.max(2))
    } else {
        (lw.max(2), lh.max(2))
    };
    ((lw.max(2), lh.max(2)), (rw, rh))
}

impl App {
    fn start(&mut self, el: &ActiveEventLoop) -> Result<Open, String> {
        let attrs = Window::default_attributes()
            .with_title("world")
            .with_inner_size(winit::dpi::LogicalSize::new(
                self.shot.width,
                self.shot.height,
            ));
        let window = el.create_window(attrs).map_err(|e| e.to_string())?;
        let size = window.inner_size();
        let (pw, ph) = (size.width.max(2), size.height.max(2));
        let ((ow, oh), (rw, rh)) = window_sizes(pw, ph, window.scale_factor());
        let shot = Shot {
            width: ow,
            height: oh,
            render_width: rw,
            render_height: rh,
            ..self.shot
        };
        let handle = window.window_handle().map_err(|e| e.to_string())?.as_raw();
        #[cfg(target_os = "macos")]
        let (layer, surface) = match handle {
            // SAFETY: the view comes from the live window, which outlives the layer.
            RawWindowHandle::AppKit(h) => {
                let layer = unsafe { raw_window_metal::Layer::from_ns_view(h.ns_view) };
                let p = layer.as_ptr().as_ptr();
                // SAFETY: the layer lives in `Open` for as long as the window.
                unsafe { self.play.attach(layer.as_ptr()) };
                (layer, p)
            }
            _ => return Err("not an AppKit window".into()),
        };
        #[cfg(not(target_os = "macos"))]
        let surface = match handle {
            RawWindowHandle::Win32(h) => h.hwnd.get() as *mut c_void,
            _ => return Err("not a Win32 window".into()),
        };
        // SAFETY: the surface is held in `Open` next to the scene, which drops first.
        let mut scene = unsafe { self.live.open(&shot, surface) }?;
        self.live.hold_within(&mut scene, FARTHEST_M)?;
        Ok(Open {
            scene,
            #[cfg(target_os = "macos")]
            _layer: layer,
            window,
        })
    }

    fn draw(&mut self, el: &ActiveEventLoop) {
        let Some(o) = &mut self.open else { return };
        // A long rest (paused, nothing moving) counts as no time.
        let seconds = self.last.elapsed().as_secs_f64().min(0.1);
        self.last = Instant::now();
        for ask in self.asks.borrow_mut().drain(..) {
            self.live.ask(ask);
        }
        // Following someone: the camera eases after them and the crowns over them open.
        if let Some(id) = self.play.follow {
            match self.live.seen().iter().find(|p| p.id == id) {
                Some(p) => {
                    let c = &mut o.scene.frame.camera;
                    for k in 0..3 {
                        c.target[k] += (p.feet[k] - c.target[k]) * 0.15;
                    }
                    o.scene.frame.camera = o.scene.engine.snap(&o.scene.frame.camera);
                    o.scene.frame.opening = Some(we_iso::Opening {
                        feet: p.feet.map(|v| v as f32),
                        radius: 9.0,
                    });
                }
                None => self.play.follow = None,
            }
        }
        if let Err(e) = self.live.update(&mut o.scene, seconds) {
            self.error = Some(e);
            el.exit();
            return;
        }
        // The panel draws again only when its words change.
        self.play.state.clock = self.live.panel_clock();
        if let Some((lines, standing)) = self.live.band_panel() {
            if self.play.state.chronicle != lines {
                self.play.state.chronicle = lines.to_vec();
            }
            self.play.state.standing = standing.iter().rev().flatten().next().map(|a| a.kind);
        }
        self.play.show(&self.live, &o.scene, &o.window);
        o.scene.frame.time = self.started.elapsed().as_secs_f64();
        o.window.pre_present_notify();
        match o.scene.engine.render(&o.scene.frame) {
            Ok(still) => {
                // Keep drawing while time runs or until the light has settled; then rest until
                // something moves.
                if !still || !self.live.clock.paused {
                    o.window.request_redraw();
                }
            }
            Err(e) => {
                self.error = Some(e.to_string());
                el.exit();
                return;
            }
        }
        self.frames += 1;
        self.gpu_ms += o.scene.engine.stats().gpu_ms;
        if self.since.elapsed() >= Duration::from_secs(2) {
            eprintln!(
                "{} frames, gpu {:.1} ms each",
                self.frames,
                self.gpu_ms / self.frames.max(1) as f32
            );
            self.frames = 0;
            self.gpu_ms = 0.0;
            self.since = Instant::now();
        }
    }

    /// Something laid over the picture changed: draw again.
    fn redraw(&self) {
        if let Some(o) = &self.open {
            o.window.request_redraw();
        }
    }

    /// The camera changed: snap it to whole pixels and draw again.
    fn moved(&mut self) {
        if let Some(o) = &mut self.open {
            o.scene.frame.camera = o.scene.engine.snap(&o.scene.frame.camera);
            o.window.request_redraw();
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.open.is_some() {
            return;
        }
        match self.start(el) {
            Ok(o) => {
                o.window.request_redraw();
                self.open = Some(o);
            }
            Err(e) => {
                self.error = Some(e);
                el.exit();
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let turn = match event.logical_key.as_ref() {
                    Key::Named(NamedKey::Escape) => {
                        if self.play.escape() {
                            self.redraw();
                        } else {
                            el.exit();
                        }
                        return;
                    }
                    Key::Character("q") => 1,
                    Key::Character("e") => -1,
                    Key::Named(NamedKey::Space) => {
                        self.live.clock.key(" ");
                        self.moved();
                        return;
                    }
                    Key::Character(k) => {
                        if self.live.clock.key(k) {
                            self.moved();
                        }
                        return;
                    }
                    _ => return,
                };
                if let Some(o) = &mut self.open {
                    let c = &mut o.scene.frame.camera;
                    c.heading = (c.heading + turn).rem_euclid(we_iso::HEADINGS as i32);
                }
                self.moved();
            }
            WindowEvent::Resized(size) => {
                if let Some(o) = &mut self.open {
                    let (pw, ph) = (size.width.max(2), size.height.max(2));
                    let ((ow, oh), (rw, rh)) = window_sizes(pw, ph, o.window.scale_factor());
                    if let Err(e) = o.scene.engine.resize_scaled(ow, oh, rw, rh) {
                        self.error = Some(e.to_string());
                        el.exit();
                        return;
                    }
                }
                self.moved();
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state == ElementState::Pressed;
                let open = self.open.as_ref().map(|o| (&o.scene, &o.window));
                match button {
                    MouseButton::Right => {
                        self.play.right(pressed, &self.live, open);
                        self.redraw();
                    }
                    MouseButton::Left => {
                        if self.play.left(pressed, &self.live, open.map(|(_, w)| w)) {
                            self.dragging = false;
                            self.redraw();
                            return;
                        }
                        self.dragging = pressed;
                        self.last_cursor = None;
                        if pressed && let Some(o) = &self.open {
                            // Taking the view in hand lets go of whoever it followed.
                            self.play.follow = None;
                            self.drag_target = o.scene.frame.camera.target;
                        }
                    }
                    _ => {}
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let open = self.open.as_ref().map(|o| (&o.scene, &o.window));
                if self.play.cursor(position.x, position.y, &self.live, open) {
                    self.redraw();
                }
                if !self.dragging || self.play.busy() {
                    return;
                }
                if let (Some((x, y)), Some(o)) = (self.last_cursor, &mut self.open) {
                    let height = o.window.inner_size().height.max(1) as f64;
                    let c = &mut o.scene.frame.camera;
                    let k = c.view_height as f64 / height;
                    let (dx, dy) = ((position.x - x) * k, (position.y - y) * k);
                    // The renderer's view basis: right is (cos, 0, -sin) of the heading's
                    // turn; the ground runs away from the eye along (-sin, 0, -cos), seen
                    // foreshortened by the true-isometric rise.
                    let turn = c.heading as f64 / we_iso::HEADINGS as f64 * std::f64::consts::TAU;
                    let (s, co) = turn.sin_cos();
                    let rise = (std::f64::consts::SQRT_2 / 2.0).atan().sin();
                    let away = dy / rise;
                    // Accumulate unsnapped drag so slow sub-pixel moves don't get swallowed by snap().
                    self.drag_target[0] += -dx * co - away * s;
                    self.drag_target[2] += dx * s - away * co;
                    c.target = self.drag_target;
                }
                self.last_cursor = Some((position.x, position.y));
                self.moved();
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                // While the ask wheel is open the scroll turns it.
                if self.play.scroll(steps as f64) {
                    self.redraw();
                    return;
                }
                if let Some(o) = &mut self.open {
                    let c = &mut o.scene.frame.camera;
                    c.view_height = zoomed(c.view_height, steps);
                }
                self.moved();
            }
            WindowEvent::RedrawRequested => self.draw(el),
            _ => {}
        }
    }
}

/// Open the window and run until it is closed.
pub fn run(live: Live, shot: Shot) -> Result<(), String> {
    let el = EventLoop::new().map_err(|e| e.to_string())?;
    let mut app = App {
        live,
        last: Instant::now(),
        shot,
        open: None,
        error: None,
        dragging: false,
        last_cursor: None,
        drag_target: [0.0; 3],
        started: Instant::now(),
        frames: 0,
        since: Instant::now(),
        gpu_ms: 0.0,
        play: Play::new(PanelState::default()),
        asks: Rc::new(RefCell::new(Vec::new())),
    };
    if app.live.band_panel().is_some() {
        let asks = app.asks.clone();
        app.play.on_ask(move |a| asks.borrow_mut().push(a));
    }
    el.run_app(&mut app).map_err(|e| e.to_string())?;
    match app.error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::{FARTHEST_M, NEAREST_M, window_sizes, zoomed};

    #[test]
    fn the_wheel_stops_at_the_farthest_and_nearest_views() {
        let mut h = 15.0;
        for _ in 0..50 {
            h = zoomed(h, -1.0);
        }
        assert_eq!(h, FARTHEST_M);
        for _ in 0..50 {
            h = zoomed(h, 1.0);
        }
        assert_eq!(h, NEAREST_M);
        assert!((zoomed(12.0, 1.0) - 10.8).abs() < 1e-4);
    }

    #[test]
    fn window_sizes_scales_for_tsr_on_large_and_retina_windows() {
        assert_eq!(window_sizes(2880, 1800, 2.0), ((1440, 900), (960, 600)));
        assert_eq!(window_sizes(1440, 900, 1.0), ((1440, 900), (960, 600)));
        assert_eq!(window_sizes(2560, 1440, 2.0), ((1280, 720), (852, 480)));
        assert_eq!(window_sizes(640, 360, 1.0), ((640, 360), (640, 360)));
    }
}
