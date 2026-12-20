//! Telling a click from a drag, and finding the land under a point. A click is a press and
//! release that hardly moves; anything more is a drag, which pans the view.

// The window takes clicks; stills only find the land.
#![cfg_attr(
    not(any(target_os = "macos", target_os = "windows", test)),
    allow(dead_code)
)]

use we_scene::{Day, Scene};

use crate::figures;
use crate::look::Ground;
use crate::pick::{self, View};

/// How far, in points, a press may wander and still count as a click.
pub const CLICK_POINTS: f64 = 4.0;

/// A press of the left button, followed until it comes up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Press {
    down: Option<(f64, f64)>,
    dragged: bool,
}

impl Press {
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

    /// The button came up. True when it was a click.
    pub fn release(&mut self, x: f64, y: f64, slop: f64) -> bool {
        self.moved(x, y, slop);
        self.down.take().is_some() && !self.dragged
    }
}

/// Where a click lands: the land under point (`x`, `y`) of a picture seen through `view`, as a
/// spot in decimetres the way the sim counts. `land` says where the renderer drew the sim's land (moved by
/// its shift, without edge cells it leaves out). `None` when the click misses the land drawn.
#[allow(clippy::too_many_arguments)]
pub fn spot_at(
    scene: &Scene,
    day: &Day,
    land: &Ground,
    view: &View,
    x: f64,
    y: f64,
) -> Option<(u16, u16)> {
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
    pick::to_spot(p, shift, cell, scene.size)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_click_counts_and_a_drag_does_not() {
        let mut g = Press::default();
        g.press(10.0, 10.0);
        g.moved(40.0, 10.0, 4.0);
        assert!(!g.release(11.0, 10.0, 4.0));
        g.press(100.0, 50.0);
        g.moved(102.0, 51.0, CLICK_POINTS);
        assert!(g.release(102.0, 52.0, CLICK_POINTS));
        // A release with no press seen (the press went to something else) is no click.
        assert!(!g.release(5.0, 5.0, 4.0));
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
            let (sx, sy) = spot_at(scene, &grown.day, &land, &view, px, py).expect("on the land");
            let want = |v: f64| (v + cell / 2.0) * 10.0;
            assert!((sx as f64 - want(x)).abs() <= 1.0, "{sx} {x}");
            assert!((sy as f64 - want(z)).abs() <= 1.0, "{sy} {z}");
        }
        // Far off the land, nothing.
        let view = View {
            target: [-500.0, 0.0, -500.0],
            heading: 0,
            view_height: 30.0,
            width: 1440.0,
            height: 900.0,
        };
        assert_eq!(spot_at(scene, &grown.day, &land, &view, 720.0, 450.0), None);
    }
}
