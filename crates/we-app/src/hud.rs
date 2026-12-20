//! Everything laid over the picture, together: the date and the chronicle in the book face, a
//! ring of light where the band is asked to work, and while the player asks, the wheel or the
//! words on the ground (`orders`). Drawn on the CPU into one premultiplied picture the size of
//! the window, again only when what it shows changes.
//!
//! Without a serif on the computer the date and chronicle fall back to the old pixel panel.

use tiny_skia::Pixmap;
use we_scene::people::ASKS_MAX;

use crate::orders::{self, AMBER, DIM, Hover, INK, Said, Wheel};
use crate::panel::{self, Panel, PanelState};
use crate::pick::View;
use crate::words::{self, Style};

/// What is laid over the picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HudState {
    pub panel: PanelState,
    /// The camera, when something is laid on the land (it moves with it).
    pub view: Option<View>,
    /// Where the band is asked to work, in the renderer's metres.
    /// Where each standing ask is, on the ground.
    pub asked_at: [Option<[f64; 3]>; ASKS_MAX],
    pub wheel: Option<Wheel>,
    pub hover: Option<Hover>,
    pub said: Option<Said>,
    /// The one line that says how to ask, until the player first does.
    pub hint: bool,
}

/// The size of things for a picture this tall: 1 at 1000 pixels.
pub fn unit_for(height: u32) -> f64 {
    height as f64 / 1000.0
}

/// What was last drawn: the state without its running clock, the date and pace in words, and
/// the size.
type Drawn = (HudState, (String, Option<String>), u32, u32);

/// What is laid over the picture, as pixels.
#[derive(Default)]
pub struct Hud {
    /// What was drawn: the state without its running clock, the clock in words, and the size.
    drawn: Option<Drawn>,
    pixmap: Option<Pixmap>,
    old: Panel,
}

impl Hud {
    /// Draw for this state, if it differs from what was last drawn. True when the pixels
    /// changed.
    pub fn update(
        &mut self,
        state: &HudState,
        width: u32,
        height: u32,
        pixels_per_point: f64,
    ) -> bool {
        // The clock runs every frame; only its words matter.
        let mut key = state.clone();
        key.panel.clock = panel::Clock::default();
        let said = (
            panel::date_words(&state.panel.clock),
            panel::pace_words(&state.panel.clock),
        );
        if self
            .drawn
            .as_ref()
            .is_some_and(|(s, c, w, h)| *s == key && *c == said && *w == width && *h == height)
        {
            return false;
        }
        let Some(mut pix) = Pixmap::new(width.max(1), height.max(1)) else {
            return false;
        };
        let unit = unit_for(height) as f32;
        match words::face() {
            Some(face) => {
                if let Some(view) = &state.view {
                    for at in state.asked_at.iter().flatten() {
                        orders::ground_ring(&mut pix, view, *at, 0.7, AMBER, unit);
                    }
                }
                if let (Some(view), Some(h)) = (&state.view, &state.hover) {
                    orders::draw_hover(&mut pix, view, h, face, unit);
                }
                if let (Some(view), Some(s)) = (&state.view, &state.said) {
                    orders::draw_said(&mut pix, view, s, face, unit);
                }
                text(&mut pix, &state.panel, state.hint, face, unit);
                if let Some(w) = &state.wheel {
                    orders::draw_wheel(&mut pix, w, Some(face), unit);
                }
            }
            None => {
                // The old pixel panel, and the wheel's pictures without their words.
                let scale = panel::scale_for(height, pixels_per_point);
                self.old.update(&state.panel, width, height, scale);
                pix.data_mut().copy_from_slice(&self.old.rgba);
                if let Some(w) = &state.wheel {
                    orders::draw_wheel(&mut pix, w, None, unit);
                }
            }
        }
        self.pixmap = Some(pix);
        self.drawn = Some((key, said, width, height));
        true
    }

    /// Premultiplied RGBA rows, the size last drawn.
    pub fn rgba(&self) -> &[u8] {
        self.pixmap.as_ref().map_or(&[], |p| p.data())
    }

    /// Lay it over an opaque picture of the same size (straight RGBA rows).
    pub fn over(&self, picture: &mut [u8]) {
        for (dst, src) in picture
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(self.rgba().as_chunks::<4>().0)
        {
            let a = src[3] as u32;
            if a == 0 {
                continue;
            }
            for c in 0..3 {
                dst[c] = (src[c] as u32 + dst[c] as u32 * (255 - a) / 255).min(255) as u8;
            }
        }
    }
}

/// How many chronicle lines show, newest last.
const LINES: usize = 3;

/// The date top left; the last lines of the chronicle low on the left, the newest brightest.
fn text(pix: &mut Pixmap, state: &PanelState, hint: bool, face: &words::Face, unit: f32) {
    let margin = 30.0 * unit;
    let date_px = 30.0 * unit;
    let date = panel::date_words(&state.clock);
    let s = Style::new(date_px, INK);
    orders::words_at(pix, face, &date, &s, margin, margin + date_px * 0.8, 0.0);
    if let Some(pace) = panel::pace_words(&state.clock) {
        let x = margin + words::width(face, &date, &s) + 16.0 * unit;
        let p = Style::new(date_px * 0.8, DIM).italic();
        orders::words_at(pix, face, &pace, &p, x, margin + date_px * 0.8, 0.0);
    }
    let line_px = 25.0 * unit;
    let lines: Vec<&String> = state.chronicle.iter().rev().take(LINES).collect();
    let height = pix.height() as f32;
    for (k, line) in lines.iter().enumerate() {
        let y = height - margin - k as f32 * line_px * 1.45;
        let alpha = [1.0, 0.78, 0.55][k.min(2)];
        let st = Style::new(line_px, INK).italic().alpha(alpha);
        orders::words_at(pix, face, line, &st, margin, y, 0.0);
    }
    if hint {
        let st = Style::new(22.0 * unit, DIM).italic();
        let x = pix.width() as f32 - margin;
        orders::words_at(
            pix,
            face,
            "hold right-click to ask",
            &st,
            x,
            height - margin,
            1.0,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_draws_only_when_what_it_shows_changes_and_leaves_the_picture_mostly_clear() {
        let mut hud = Hud::default();
        let mut s = HudState::default();
        s.panel.chronicle = vec!["They lit the first fire.".into()];
        assert!(hud.update(&s, 640, 360, 1.0));
        assert!(!hud.update(&s, 640, 360, 1.0));
        let clear = hud
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] == 0)
            .count();
        assert!(clear > 640 * 360 * 8 / 10);
        s.hint = true;
        assert!(hud.update(&s, 640, 360, 1.0));
    }
}
