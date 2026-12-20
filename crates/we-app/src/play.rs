//! What the window adds for the player: everything laid over the picture (`hud`) and how the
//! player asks. Hold the right button on the land for the ask wheel (`orders`); rest the pointer
//! on a person for the words on the ground in front of them (follow, listen). The window hands
//! this its pointer, buttons and scrolls; whatever runs the band hands it the clock and the
//! chronicle and takes the asks.

#[cfg(target_os = "macos")]
use std::ffi::c_void;
#[cfg(target_os = "macos")]
use std::ptr::NonNull;
use std::time::{Duration, Instant};

use we_scene::people::{ASKS_MAX, AskSpot};
use winit::window::Window;

use crate::gesture::{self, CLICK_POINTS, Press};
use crate::hud::{self, Hud, HudState};
use crate::iso;
use crate::live::Live;
use crate::orders::{Hover, Outcome, Said, Wheel, word_at};
#[cfg(target_os = "macos")]
use crate::overlay_mac::Overlay;
use crate::panel::PanelState;
use crate::pick::View;
use crate::words;

/// How long what a person says stays over their head.
const SAID_FOR: Duration = Duration::from_secs(5);
/// The words laid in front of a person.
const WORDS: [&str; 2] = ["Follow", "Listen"];
/// How far round a person's feet the pointer may wander (metres on the ground) before their
/// words go.
const HOVER_REACH_M: f64 = 2.4;

/// The wheel's place pointed at (when open), and the person and word pointed at.
type Pointed = (Option<Option<usize>>, Option<(u32, Option<usize>)>);

pub struct Play {
    /// What the panel shows. Whoever runs the band keeps the clock and chronicle here up to date.
    pub state: PanelState,
    /// The person the camera follows.
    pub follow: Option<u32>,
    hud: Hud,
    press: Press,
    cursor: (f64, f64),
    wheel: Option<Wheel>,
    /// When the right button went down, and whether the scroll wheel has turned the ring since.
    wheel_down: Option<Instant>,
    scrolled: bool,
    scroll: f64,
    hover: Option<Hover>,
    said: Option<(u32, String, Instant)>,
    /// The player has asked something: the hint goes.
    asked_once: bool,
    on_ask: Box<dyn FnMut(Option<AskSpot>)>,
    #[cfg(target_os = "macos")]
    overlay: Option<Overlay>,
}

/// The camera as the picture in the window sees it.
pub fn view_of(scene: &iso::Scene, window: &Window) -> View {
    let size = window.inner_size();
    let c = &scene.frame.camera;
    View {
        target: c.target,
        heading: c.heading,
        view_height: c.view_height as f64,
        width: size.width as f64,
        height: size.height as f64,
    }
}

impl Play {
    pub fn new(state: PanelState) -> Play {
        Play {
            state,
            follow: None,
            hud: Hud::default(),
            press: Press::default(),
            cursor: (0.0, 0.0),
            wheel: None,
            wheel_down: None,
            scrolled: false,
            scroll: 0.0,
            hover: None,
            said: None,
            asked_once: false,
            on_ask: Box::new(|a| match a {
                Some(a) => eprintln!(
                    "asked to {} at {:.1} m, {:.1} m",
                    a.kind.words(),
                    a.x_dm as f32 / 10.0,
                    a.y_dm as f32 / 10.0
                ),
                None => eprintln!("called the ask back"),
            }),
            #[cfg(target_os = "macos")]
            overlay: None,
        }
    }

    /// Where each ask the player gives goes, `None` calling it back (without a band on the
    /// land, they are only written to the log).
    pub fn on_ask(&mut self, f: impl FnMut(Option<AskSpot>) + 'static) {
        self.on_ask = Box::new(f);
    }

    /// Lay the panel over the renderer's layer.
    ///
    /// # Safety
    /// `metal` must be the window's live CAMetalLayer, on the main thread.
    #[cfg(target_os = "macos")]
    pub unsafe fn attach(&mut self, metal: NonNull<c_void>) {
        self.overlay = Some(unsafe { Overlay::new(metal) });
    }

    /// Esc: close the wheel or the words. True when it did (the window should leave Esc be).
    pub fn escape(&mut self) -> bool {
        let open = self.wheel.is_some() || self.hover.is_some();
        self.wheel = None;
        self.wheel_down = None;
        self.hover = None;
        open
    }

    /// True while the wheel is open: the window should neither pan nor zoom.
    pub fn busy(&self) -> bool {
        self.wheel.is_some()
    }

    /// The pointer moved, in the window's pixels. True when what is laid over the picture
    /// changed.
    pub fn cursor(
        &mut self,
        x: f64,
        y: f64,
        live: &Live,
        open: Option<(&iso::Scene, &Window)>,
    ) -> bool {
        let before = self.pointed();
        self.cursor = (x, y);
        let slop = CLICK_POINTS * open.map_or(1.0, |(_, w)| w.scale_factor());
        self.press.moved(x, y, slop);
        if let Some(w) = &mut self.wheel {
            if !self.scrolled {
                w.aim(x, y);
            }
        } else if let Some((scene, window)) = open {
            let view = view_of(scene, window);
            self.hover_at(&view, live, x, y);
        }
        self.pointed() != before
    }

    /// What the pointer picks out: the wheel's place, the person and their word.
    fn pointed(&self) -> Pointed {
        (
            self.wheel.map(|w| w.sel),
            self.hover.as_ref().map(|h| (h.id, h.sel)),
        )
    }

    /// Find the person under the pointer, or keep the one whose words it is on.
    fn hover_at(&mut self, view: &View, live: &Live, x: f64, y: f64) {
        let face = words::face();
        // Still on the words laid out, or near the feet: keep them, pointing at a word.
        if let Some(h) = &mut self.hover
            && let Some(p) = live.seen().iter().find(|p| p.id == h.id)
        {
            h.feet = p.feet;
            h.sel = face.and_then(|f| word_at(view, h, f, x, y));
            let (fx, fy) = view.project(p.feet);
            let reach = HOVER_REACH_M * view.height / view.view_height;
            if h.sel.is_some() || (x - fx).hypot((y - fy) * 1.6) < reach {
                return;
            }
        }
        self.hover = None;
        let per_m = view.height / view.view_height;
        let under = live.seen().iter().copied().find(|p| {
            let (fx, fy) = view.project(p.feet);
            let top = fy - p.height * per_m * 0.82;
            (x - fx).abs() < 0.35 * per_m && y > top && y < fy + 0.15 * per_m
        });
        if let Some(p) = under {
            self.hover = Some(Hover {
                id: p.id,
                feet: p.feet,
                words: WORDS.to_vec(),
                sel: None,
            });
        }
    }

    /// The right button went down or up: open the wheel on the land under the pointer, or ask
    /// what it points at.
    pub fn right(&mut self, pressed: bool, live: &Live, open: Option<(&iso::Scene, &Window)>) {
        let (x, y) = self.cursor;
        if pressed {
            let (Some((scene, window)), Some(day)) = (open, live.day()) else {
                return;
            };
            let view = view_of(scene, window);
            let Some(spot) = gesture::spot_at(&live.scene, day, &scene.ground, &view, x, y) else {
                return;
            };
            let unit = hud::unit_for(window.inner_size().height);
            self.hover = None;
            self.wheel = Some(Wheel::new(
                (x, y),
                spot,
                &live.place_at(spot.0, spot.1),
                unit,
            ));
            self.wheel_down = Some(Instant::now());
            self.scrolled = false;
            return;
        }
        let (Some(w), Some(down)) = (&mut self.wheel, self.wheel_down.take()) else {
            return;
        };
        let held = down.elapsed().as_secs_f64();
        let outcome = w.release(x, y, held, self.scrolled);
        self.finish(outcome);
    }

    /// What letting go of the wheel does.
    fn finish(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Stays => return,
            Outcome::Ask(kind, (x_dm, y_dm)) => {
                self.asked_once = true;
                (self.on_ask)(Some(AskSpot { kind, x_dm, y_dm }));
            }
            Outcome::CallBack => (self.on_ask)(None),
            Outcome::Nothing => {}
        }
        self.wheel = None;
    }

    /// The left button went down or up. True when it was the player's (the window should not
    /// pan): a click on the open wheel or on a word on the ground.
    pub fn left(&mut self, pressed: bool, live: &Live, window: Option<&Window>) -> bool {
        let (x, y) = self.cursor;
        if pressed {
            self.press.press(x, y);
            return self.wheel.is_some() || self.hover.as_ref().is_some_and(|h| h.sel.is_some());
        }
        let slop = CLICK_POINTS * window.map_or(1.0, |w| w.scale_factor());
        let click = self.press.release(x, y, slop);
        if let Some(w) = &mut self.wheel {
            if !self.scrolled {
                w.aim(x, y);
            }
            let outcome = w.choose();
            self.finish(outcome);
            return true;
        }
        let Some(h) = &self.hover else { return false };
        let Some(i) = h.sel.filter(|_| click) else {
            return false;
        };
        match h.words[i] {
            "Follow" => self.follow = Some(h.id),
            _ => {
                if let Some(text) = live.listen(h.id) {
                    self.said = Some((h.id, text, Instant::now()));
                }
            }
        }
        self.hover = None;
        true
    }

    /// The scroll wheel turned. True when the ask wheel took it (it turns the ring instead of
    /// zooming).
    pub fn scroll(&mut self, steps: f64) -> bool {
        let Some(w) = &mut self.wheel else {
            return false;
        };
        self.scroll += steps;
        while self.scroll.abs() >= 1.0 {
            let dir = -self.scroll.signum() as i32;
            w.turn(dir);
            self.scroll -= self.scroll.signum();
            self.scrolled = true;
        }
        true
    }

    /// Bring what is laid over the picture up to date, drawing it again only if that changed.
    pub fn show(&mut self, live: &Live, scene: &iso::Scene, window: &Window) {
        if self
            .said
            .as_ref()
            .is_some_and(|(_, _, at)| at.elapsed() > SAID_FOR)
        {
            self.said = None;
        }
        let view = view_of(scene, window);
        let asked_at = live.band_panel().map_or([None; ASKS_MAX], |(_, s)| {
            s.map(|a| a.and_then(|a| live.spot_point(a.x_dm, a.y_dm)))
        });
        let said = self.said.as_ref().and_then(|(id, text, _)| {
            let p = live.seen().iter().find(|p| p.id == *id)?;
            Some(Said {
                text: text.clone(),
                at: [p.feet[0], p.feet[1] + p.height + 0.45, p.feet[2]],
            })
        });
        // The camera only matters while something lies on the land.
        let on_land =
            asked_at.iter().any(|a| a.is_some()) || self.hover.is_some() || said.is_some();
        let state = HudState {
            panel: self.state.clone(),
            view: on_land.then_some(view),
            asked_at,
            wheel: self.wheel,
            hover: self.hover.clone(),
            said,
            hint: !self.asked_once && live.band_panel().is_some(),
        };
        let size = window.inner_size();
        let changed = self
            .hud
            .update(&state, size.width, size.height, window.scale_factor());
        // Only macOS lays the hud over the picture so far.
        #[cfg(target_os = "macos")]
        if changed && let Some(o) = &self.overlay {
            o.show(self.hud.rgba(), size.width, size.height);
        }
        #[cfg(not(target_os = "macos"))]
        let _ = changed;
    }
}
