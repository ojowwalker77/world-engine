//! The player's one gesture: press W, F, R or S to pick what to ask of the band (bring wood,
//! bring food, build a roof, sow), then click the land where it should be done. Esc stops
//! choosing. A click is a press and release that hardly moves; anything more is a drag, which
//! pans the view as before and places nothing. Clicking with no ask picked does nothing.

use we_scene::people::{AskKind, AskSpot};
use we_scene::{Day, Scene};
use winit::keyboard::{Key, NamedKey};

use crate::figures;
use crate::look::Ground;
use crate::pick::{self, View};

/// How far, in points, a press may wander and still count as a click.
pub const CLICK_POINTS: f64 = 4.0;

/// The ask a key picks.
pub fn ask_for_key(c: &str) -> Option<AskKind> {
    match c.to_ascii_lowercase().as_str() {
        "w" => Some(AskKind::Wood),
        "f" => Some(AskKind::Food),
        "r" => Some(AskKind::Build),
        "s" => Some(AskKind::Sow),
        _ => None,
    }
}

/// Where the gesture stands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gesture {
    /// The ask picked and waiting for a spot.
    pub choosing: Option<AskKind>,
    down: Option<(f64, f64)>,
    dragged: bool,
}

impl Gesture {
    /// A key went down. True when the gesture took it (the window should not act on it too).
    pub fn key(&mut self, key: &Key) -> bool {
        match key.as_ref() {
            Key::Named(NamedKey::Escape) if self.choosing.is_some() => {
                self.choosing = None;
                true
            }
            Key::Character(c) => match ask_for_key(c) {
                Some(kind) => {
                    self.choosing = Some(kind);
                    true
                }
                None => false,
            },
            _ => false,
        }
    }

    /// The button went down at a point of the window.
    pub fn press(&mut self, x: f64, y: f64) {
        self.down = Some((x, y));
        self.dragged = false;
    }

    /// The pointer moved; `slop` is how far it may go from the press, in the same units.
    pub fn moved(&mut self, x: f64, y: f64, slop: f64) {
        if let Some((x0, y0)) = self.down
            && (x - x0).hypot(y - y0) > slop
        {
            self.dragged = true;
        }
    }

    /// The button came up. When this was a click while an ask is picked, the ask and the point.
    pub fn release(&mut self, x: f64, y: f64, slop: f64) -> Option<(AskKind, f64, f64)> {
        self.moved(x, y, slop);
        self.down.take()?;
        if self.dragged {
            return None;
        }
        Some((self.choosing?, x, y))
    }

    /// The ask found its spot: choosing is over.
    pub fn placed(&mut self) {
        self.choosing = None;
    }
}

/// Where a click lands: the land under point (`x`, `y`) of a picture seen through `view`, as an
/// ask of this kind at that spot. `land` says where the renderer drew the sim's land (moved by
/// its shift, without edge cells it leaves out). `None` when the click misses the land drawn.
#[allow(clippy::too_many_arguments)]
pub fn ask_at(
    scene: &Scene,
    day: &Day,
    land: &Ground,
    view: &View,
    kind: AskKind,
    x: f64,
    y: f64,
) -> Option<AskSpot> {
    let frame = scene.frame(day);
    let cell = scene.cell_m as f64;
    let shift = land.shift;
    // The land's edge as drawn, in sim metres (cell middles sit at c * cell).
    let (lo, hi) = land.shown;
    let ground = |wx: f64, wz: f64| {
        let (x, z) = (wx - shift, wz - shift);
        ((lo..hi).contains(&x) && (lo..hi).contains(&z))
            .then(|| figures::ground_y(scene, day, &frame, x as f32, z as f32) as f64)
    };
    let (low, high) = scene
        .height
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), &h| (a.min(h), b.max(h)));
    // Ice can stand a little above the ground under it.
    let p = view.pick(x, y, low as f64 - 1.0, high as f64 + 3.0, ground)?;
    let (x_dm, y_dm) = pick::to_spot(p, shift, cell, scene.size)?;
    Some(AskSpot { kind, x_dm, y_dm })
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::keyboard::SmolStr;

    fn ch(c: &str) -> Key {
        Key::Character(SmolStr::new(c))
    }

    #[test]
    fn keys_pick_an_ask_and_escape_lets_it_go() {
        let mut g = Gesture::default();
        assert!(
            !g.key(&Key::Named(NamedKey::Escape)),
            "Esc is the window's when idle"
        );
        assert!(!g.key(&ch("q")));
        assert!(g.key(&ch("w")));
        assert_eq!(g.choosing, Some(AskKind::Wood));
        assert!(g.key(&ch("S")));
        assert_eq!(g.choosing, Some(AskKind::Sow));
        assert!(g.key(&ch("r")));
        assert_eq!(g.choosing, Some(AskKind::Build));
        assert!(g.key(&Key::Named(NamedKey::Escape)));
        assert_eq!(g.choosing, None);
    }

    #[test]
    fn a_click_places_and_a_drag_does_not() {
        let mut g = Gesture::default();
        // No ask picked: a click does nothing.
        g.press(10.0, 10.0);
        assert_eq!(g.release(10.0, 10.0, 4.0), None);
        g.key(&ch("f"));
        // A drag pans and places nothing, even if it comes back to where it began.
        g.press(10.0, 10.0);
        g.moved(40.0, 10.0, 4.0);
        assert_eq!(g.release(11.0, 10.0, 4.0), None);
        assert_eq!(g.choosing, Some(AskKind::Food));
        // A click that wobbles a little still counts.
        g.press(100.0, 50.0);
        g.moved(102.0, 51.0, CLICK_POINTS);
        assert_eq!(
            g.release(102.0, 52.0, CLICK_POINTS),
            Some((AskKind::Food, 102.0, 52.0))
        );
        g.placed();
        assert_eq!(g.choosing, None);
        // A release with no press seen (the press went to something else) does nothing.
        g.key(&ch("w"));
        assert_eq!(g.release(5.0, 5.0, 4.0), None);
    }

    #[test]
    fn a_click_on_the_grown_land_asks_at_the_spot_under_it() {
        let grown = crate::world::grow(crate::world::WorldSpec {
            days: 0,
            animals: false,
            ..Default::default()
        });
        let scene = &grown.scene;
        let frame = scene.frame(&grown.day);
        let cell = scene.cell_m as f64;
        let shift = 37.5;
        let land = Ground {
            shown: (-cell / 2.0, (scene.size as f64 - 0.5) * cell),
            shift,
        };
        for &(c, r, heading) in &[(10usize, 20usize, 0), (30, 7, 3), (24, 24, 5)] {
            let (x, z) = (c as f64 * cell + 0.7, r as f64 * cell + 1.3);
            let y = figures::ground_y(scene, &grown.day, &frame, x as f32, z as f32) as f64;
            let p = [x + shift, y, z + shift];
            let view = View {
                target: p,
                heading,
                view_height: 30.0,
                width: 1440.0,
                height: 900.0,
            };
            let (px, py) = view.project(p);
            let ask =
                ask_at(scene, &grown.day, &land, &view, AskKind::Sow, px, py).expect("on the land");
            let want = |v: f64| (v + cell / 2.0) * 10.0;
            assert_eq!(ask.kind, AskKind::Sow);
            assert!((ask.x_dm as f64 - want(x)).abs() <= 1.0, "{ask:?} {x}");
            assert!((ask.y_dm as f64 - want(z)).abs() <= 1.0, "{ask:?} {z}");
        }
        // Far off the land, nothing.
        let view = View {
            target: [-500.0, 0.0, -500.0],
            heading: 0,
            view_height: 30.0,
            width: 1440.0,
            height: 900.0,
        };
        assert_eq!(
            ask_at(scene, &grown.day, &land, &view, AskKind::Wood, 720.0, 450.0),
            None
        );
    }
}
