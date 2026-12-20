//! How the player asks, drawn over the picture: the ask wheel and the words on the ground.
//!
//! The wheel: hold the right button on the land and a ring of five pictures opens under the
//! pointer; move towards one and let go to ask the band for it there. Each thing asked keeps its
//! place on the ring wherever it opens (food at the top, then wood, a roof, sowing, and calling
//! the ask back), so the hand learns it and a quick flick asks without waiting for the ring to be
//! read. What can't be asked there stays in its place, dim, and says why in a few words. A quick
//! right click leaves the ring open: point or scroll to turn it, then click.
//!
//! The words on the ground: rest the pointer on a person and a few words lie on the ground in
//! front of them, seen at the camera's slant (follow them, listen to them); click one.
//!
//! Everything here is drawn on the CPU into a premultiplied picture the size of the window.

// The window drives the wheel; stills only draw it.
#![cfg_attr(
    not(any(target_os = "macos", target_os = "windows", test)),
    allow(dead_code)
)]

use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap,
    PixmapPaint, Point, RadialGradient, SpreadMode, Stroke, Transform,
};
use we_scene::people::AskKind;

use crate::pick::View;
use crate::words::{self, Face, Style};

pub const INK: [u8; 3] = [246, 240, 228];
pub const DIM: [u8; 3] = [196, 186, 170];
pub const AMBER: [u8; 3] = [236, 170, 92];

/// The things the wheel asks, in their places round the ring, clockwise from the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Food,
    Wood,
    Build,
    Sow,
    Back,
}

#[cfg(test)]
pub const VERBS: [Verb; 5] = [Verb::Food, Verb::Wood, Verb::Build, Verb::Sow, Verb::Back];

/// Where the year stands for the fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Sow,
    Reap,
    Rest,
}

/// What the wheel needs to know of the spot it opened on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// Standing water there.
    pub water: bool,
    /// A whole roof stands there already.
    pub roof: bool,
    pub field: Field,
    /// Something is asked of the band now.
    pub asked: bool,
}

/// One place on the wheel: what it asks, its picture, its few words, and why it can't be asked
/// here, if it can't.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub verb: Verb,
    pub label: &'static str,
    pub why: Option<&'static str>,
}

impl Choice {
    pub fn open(&self) -> bool {
        self.why.is_none()
    }
    /// The ask it gives, if it is one (calling back is not).
    pub fn ask(&self) -> Option<AskKind> {
        match self.verb {
            Verb::Food => Some(AskKind::Food),
            Verb::Wood => Some(AskKind::Wood),
            Verb::Build => Some(AskKind::Build),
            Verb::Sow => Some(AskKind::Sow),
            Verb::Back => None,
        }
    }
}

/// The wheel's places for a spot.
pub fn choices(p: &Place) -> [Choice; 5] {
    let wet = p.water.then_some("on the water");
    let c = |verb, label, why| Choice { verb, label, why };
    [
        c(Verb::Food, "Bring food", wet),
        c(Verb::Wood, "Bring wood", wet),
        c(
            Verb::Build,
            "Build a roof",
            wet.or(p.roof.then_some("a roof stands")),
        ),
        c(
            Verb::Sow,
            if p.field == Field::Reap {
                "Reap"
            } else {
                "Sow"
            },
            wet.or((p.field == Field::Rest).then_some("not the season")),
        ),
        c(
            Verb::Back,
            "Call back",
            (!p.asked).then_some("nothing asked"),
        ),
    ]
}

/// What letting go of the wheel does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing: let go in the middle, or on something that can't be asked.
    Nothing,
    /// The ring stays open (a quick click): point or scroll, then click.
    Stays,
    Ask(AskKind, (u16, u16)),
    CallBack,
}

/// A press this short that hardly moves is a click: the ring stays open.
pub const CLICK_SECONDS: f64 = 0.25;

/// The wheel, open on the land.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    /// Where it opened, in the window's pixels.
    pub centre: (f64, f64),
    /// The spot on the land it asks for, decimetres.
    pub spot: (u16, u16),
    pub choices: [Choice; 5],
    /// The place pointed at.
    pub sel: Option<usize>,
    /// Open after a quick click.
    pub sticky: bool,
    /// The inner and outer radius of the ring, pixels.
    pub inner: f64,
    pub outer: f64,
}

impl Wheel {
    pub fn new(centre: (f64, f64), spot: (u16, u16), place: &Place, unit: f64) -> Wheel {
        Wheel {
            centre,
            spot,
            choices: choices(place),
            sel: None,
            sticky: false,
            inner: 42.0 * unit,
            outer: 112.0 * unit,
        }
    }

    /// The place under a point: by its direction from the middle, none inside the hole.
    pub fn at(&self, x: f64, y: f64) -> Option<usize> {
        let (dx, dy) = (x - self.centre.0, y - self.centre.1);
        if dx.hypot(dy) < self.inner * 0.75 {
            return None;
        }
        let a = dx.atan2(-dy).to_degrees().rem_euclid(360.0);
        Some(((a / 72.0).round() as usize) % 5)
    }

    /// The pointer moved.
    pub fn aim(&mut self, x: f64, y: f64) {
        self.sel = self.at(x, y);
    }

    /// The scroll wheel turned it: on to the next place that can be asked, `dir` 1 clockwise.
    pub fn turn(&mut self, dir: i32) {
        let mut i = self.sel.map_or(if dir > 0 { 4 } else { 0 }, |s| s as i32);
        for _ in 0..5 {
            i = (i + dir.signum()).rem_euclid(5);
            if self.choices[i as usize].open() {
                break;
            }
        }
        self.sel = Some(i as usize);
    }

    /// What the chosen place does now.
    pub fn choose(&self) -> Outcome {
        match self.sel.map(|i| self.choices[i]) {
            Some(c) if c.open() => match c.ask() {
                Some(kind) => Outcome::Ask(kind, self.spot),
                None => Outcome::CallBack,
            },
            _ => Outcome::Nothing,
        }
    }

    /// The button came up, `held` seconds after it went down, at a point. A quick click in the
    /// middle leaves the ring open.
    pub fn release(&mut self, x: f64, y: f64, held: f64, scrolled: bool) -> Outcome {
        if !scrolled {
            self.aim(x, y);
        }
        if self.sel.is_none() && held < CLICK_SECONDS && !self.sticky {
            self.sticky = true;
            return Outcome::Stays;
        }
        self.choose()
    }
}

/// A person the pointer rests on, and the words laid in front of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Hover {
    pub id: u32,
    /// Their feet, in the renderer's metres.
    pub feet: [f64; 3],
    pub words: Vec<&'static str>,
    pub sel: Option<usize>,
}

/// Something said over a person's head for a while: who and how they are.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub text: String,
    /// Over their head, in the renderer's metres.
    pub at: [f64; 3],
}

/// Ground metres to the picture near a point: where the point shows, and how one metre east
/// (+x) and one metre south (+z) on the ground move in the picture.
fn ground_map(view: &View, at: [f64; 3]) -> ((f64, f64), (f64, f64), (f64, f64)) {
    let o = view.project(at);
    let ex = view.project([at[0] + 1.0, at[1], at[2]]);
    let ez = view.project([at[0], at[1], at[2] + 1.0]);
    (o, (ex.0 - o.0, ex.1 - o.1), (ez.0 - o.0, ez.1 - o.1))
}

/// The ground's own directions as the camera sees them: towards the eye along the ground.
fn towards_eye(view: &View) -> (f64, f64) {
    let turn = view.heading as f64 / we_iso::HEADINGS as f64 * std::f64::consts::TAU;
    turn.sin_cos()
}

/// How big type is on the ground: metres of the em, and the em in pixels it is drawn at first.
const GROUND_EM_M: f64 = 0.62;
const GROUND_PX: f32 = 56.0;
/// How far in front of the person the words lie, metres.
const GROUND_R_M: f64 = 1.7;

/// The ground directions of the words: out from the person towards the eye, and across,
/// whichever way runs right in the picture.
fn ground_axes(view: &View, at: [f64; 3]) -> ((f64, f64), (f64, f64)) {
    let out = towards_eye(view);
    let (_, jx, jz) = ground_map(view, at);
    let mut right = (out.1, -out.0);
    if jx.0 * right.0 + jz.0 * right.1 < 0.0 {
        right = (-right.0, -right.1);
    }
    (out, right)
}

/// Where each word's middle lies across the row in front of the person, metres from the row's
/// middle.
fn row(face: &Face, words: &[&str]) -> Vec<f64> {
    let m = GROUND_EM_M / GROUND_PX as f64;
    let style = Style::new(GROUND_PX, INK);
    let widths: Vec<f64> = words
        .iter()
        .map(|w| words::width(face, w, &style) as f64 * m)
        .collect();
    let gap = GROUND_EM_M * 1.1;
    let total = widths.iter().sum::<f64>() + gap * (widths.len().max(1) - 1) as f64;
    let mut x = -total / 2.0;
    widths
        .iter()
        .map(|w| {
            let mid = x + w / 2.0;
            x += w + gap;
            mid
        })
        .collect()
}

/// Where a word lies on the ground, `along` metres across from the middle of the row in front
/// of the person: the map from the word's own pixels (`w` by `h`, drawn at [`GROUND_PX`]) to
/// the picture. The word lies flat, its top towards the person, so it reads upright at the
/// camera's slant.
fn word_map(view: &View, feet: [f64; 3], along: f64, w: f64, h: f64) -> Transform {
    let (out, right) = ground_axes(view, feet);
    let centre = [
        feet[0] + out.0 * GROUND_R_M + right.0 * along,
        feet[1],
        feet[2] + out.1 * GROUND_R_M + right.1 * along,
    ];
    let (o, jx, jz) = ground_map(view, centre);
    let on_screen = |v: (f64, f64)| (jx.0 * v.0 + jz.0 * v.1, jx.1 * v.0 + jz.1 * v.1);
    let m = GROUND_EM_M / GROUND_PX as f64;
    // Down the word's pixels is out towards the eye.
    let ci = on_screen((right.0 * m, right.1 * m));
    let cj = on_screen((out.0 * m, out.1 * m));
    let tx = o.0 - ci.0 * w / 2.0 - cj.0 * h / 2.0;
    let ty = o.1 - ci.1 * w / 2.0 - cj.1 * h / 2.0;
    Transform::from_row(
        ci.0 as f32,
        ci.1 as f32,
        cj.0 as f32,
        cj.1 as f32,
        tx as f32,
        ty as f32,
    )
}

/// The word under a point of the picture, if any.
pub fn word_at(view: &View, hover: &Hover, face: &Face, x: f64, y: f64) -> Option<usize> {
    let along = row(face, &hover.words);
    (0..hover.words.len()).find(|&i| {
        let style = Style::new(GROUND_PX, INK);
        let w = words::width(face, hover.words[i], &style) as f64 + GROUND_PX as f64 * 0.9;
        let h = GROUND_PX as f64 * 1.9;
        let Some(inv) = word_map(view, hover.feet, along[i], w, h).invert() else {
            return false;
        };
        let mut p = [Point::from_xy(x as f32, y as f32)];
        inv.map_points(&mut p);
        let (u, v) = (p[0].x as f64, p[0].y as f64);
        (0.0..w).contains(&u) && (h * 0.1..h * 0.9).contains(&v)
    })
}

fn paint(rgb: [u8; 3], alpha: f32) -> Paint<'static> {
    let mut p = Paint {
        anti_alias: true,
        ..Default::default()
    };
    p.set_color_rgba8(
        rgb[0],
        rgb[1],
        rgb[2],
        (alpha.clamp(0.0, 1.0) * 255.0) as u8,
    );
    p
}

fn stroke(width: f32) -> Stroke {
    Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    }
}

/// A ring of light on the ground: `r` metres round `at`.
pub fn ground_ring(pix: &mut Pixmap, view: &View, at: [f64; 3], r: f64, rgb: [u8; 3], unit: f32) {
    let (o, jx, jz) = ground_map(view, at);
    let Some(circle) = PathBuilder::from_circle(0.0, 0.0, r as f32) else {
        return;
    };
    let to_screen = Transform::from_row(
        jx.0 as f32,
        jx.1 as f32,
        jz.0 as f32,
        jz.1 as f32,
        o.0 as f32,
        o.1 as f32,
    );
    let Some(ring) = circle.transform(to_screen) else {
        return;
    };
    for (w, a) in [(12.0, 0.10), (6.0, 0.22), (2.2, 0.95)] {
        pix.stroke_path(
            &ring,
            &paint(rgb, a),
            &stroke(w * unit),
            Transform::identity(),
            None,
        );
    }
}

/// Draw a run of words with its first letter's baseline at (`x`, `y`); `anchor` 0 puts the run
/// right of `x`, 0.5 centred on it, 1 left of it.
pub fn words_at(
    pix: &mut Pixmap,
    face: &Face,
    text: &str,
    style: &Style,
    x: f32,
    y: f32,
    anchor: f32,
) {
    let Some(r) = words::run(face, text, style) else {
        return;
    };
    let w = r.pixmap.width() as f32 - 2.0 * r.left;
    let left = x - r.left - w * anchor;
    pix.draw_pixmap(
        left.round() as i32,
        (y - r.baseline).round() as i32,
        r.pixmap.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
}

/// The words laid on the ground in front of a person, and a ring at their feet.
pub fn draw_hover(pix: &mut Pixmap, view: &View, hover: &Hover, face: &Face, unit: f32) {
    ground_ring(pix, view, hover.feet, 0.45, INK, unit);
    let along = row(face, &hover.words);
    for (i, word) in hover.words.iter().enumerate() {
        let on = hover.sel == Some(i);
        let style = Style {
            shade: 0.85,
            ..Style::new(GROUND_PX, if on { AMBER } else { INK })
        };
        let Some(r) = words::run(face, word, &style) else {
            continue;
        };
        let (w, h) = (r.pixmap.width() as f64, r.pixmap.height() as f64);
        let map = word_map(view, hover.feet, along[i], w, h);
        pix.draw_pixmap(
            0,
            0,
            r.pixmap.as_ref(),
            &PixmapPaint {
                quality: tiny_skia::FilterQuality::Bicubic,
                ..Default::default()
            },
            map,
            None,
        );
    }
}

/// What a person says when listened to, over their head.
pub fn draw_said(pix: &mut Pixmap, view: &View, said: &Said, face: &Face, unit: f32) {
    let (x, y) = view.project(said.at);
    let style = Style::new(30.0 * unit, INK).italic();
    words_at(pix, face, &said.text, &style, x as f32, y as f32, 0.5);
}

/// One wedge of the ring, `i` of five, as a path round `c`.
fn wedge(c: (f32, f32), i: usize, inner: f32, outer: f32) -> Option<Path> {
    let gap = 3.0f32;
    let (a0, a1) = (i as f32 * 72.0 - 36.0 + gap, i as f32 * 72.0 + 36.0 - gap);
    let at = |r: f32, deg: f32| {
        let t = deg.to_radians();
        (c.0 + r * t.sin(), c.1 - r * t.cos())
    };
    let mut pb = PathBuilder::new();
    let steps = 24;
    for k in 0..=steps {
        let (x, y) = at(outer, a0 + (a1 - a0) * k as f32 / steps as f32);
        if k == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    for k in (0..=steps).rev() {
        let (x, y) = at(inner, a0 + (a1 - a0) * k as f32 / steps as f32);
        pb.line_to(x, y);
    }
    pb.close();
    pb.finish()
}

/// The wheel, with the caption of the place pointed at.
pub fn draw_wheel(pix: &mut Pixmap, w: &Wheel, face: Option<&Face>, unit: f32) {
    let c = (w.centre.0 as f32, w.centre.1 as f32);
    let (inner, outer) = (w.inner as f32, w.outer as f32);
    // A soft dark pool behind it, so the ring reads over bright snow.
    if let Some(shader) = RadialGradient::new(
        Point::from_xy(c.0, c.1),
        Point::from_xy(c.0, c.1),
        outer * 1.9,
        vec![
            GradientStop::new(0.0, Color::from_rgba8(8, 6, 4, 110)),
            GradientStop::new(0.55, Color::from_rgba8(8, 6, 4, 70)),
            GradientStop::new(1.0, Color::from_rgba8(8, 6, 4, 0)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    ) && let Some(r) = tiny_skia::Rect::from_xywh(
        c.0 - outer * 2.0,
        c.1 - outer * 2.0,
        outer * 4.0,
        outer * 4.0,
    ) {
        let p = Paint {
            shader,
            anti_alias: true,
            ..Default::default()
        };
        pix.fill_rect(r, &p, Transform::identity(), None);
    }
    let picked = w.sel.map(|i| w.choices[i]);
    for (i, choice) in w.choices.iter().enumerate() {
        let on = w.sel == Some(i);
        let Some(path) = wedge(c, i, inner, outer) else {
            continue;
        };
        let fill = match (on, choice.open()) {
            (true, true) => paint(AMBER, 0.42),
            (true, false) => paint([140, 128, 116], 0.38),
            _ => paint([14, 12, 10], 0.58),
        };
        pix.fill_path(&path, &fill, FillRule::Winding, Transform::identity(), None);
        let edge = if on && choice.open() {
            paint(AMBER, 1.0)
        } else {
            paint(INK, 0.22)
        };
        pix.stroke_path(
            &path,
            &edge,
            &stroke(if on && choice.open() { 2.2 } else { 1.0 } * unit),
            Transform::identity(),
            None,
        );
        // The picture, in the middle of the wedge.
        let mid = (inner + outer) / 2.0;
        let t = (i as f32 * 72.0).to_radians();
        let (ix, iy) = (c.0 + mid * t.sin(), c.1 - mid * t.cos());
        let size = if on { 40.0 } else { 34.0 } * unit;
        let alpha = match (choice.open(), on) {
            (true, _) => 1.0,
            (false, true) => 0.55,
            (false, false) => 0.3,
        };
        icon(pix, choice.verb, ix, iy, size, INK, alpha, unit);
    }
    // The caption, outside the ring by the place pointed at.
    let (Some(face), Some(i), Some(choice)) = (face, w.sel, picked) else {
        return;
    };
    let t = (i as f32 * 72.0).to_radians();
    let r = outer + 18.0 * unit;
    let (x, y) = (c.0 + r * t.sin(), c.1 - r * t.cos());
    let anchor = if t.sin() > 0.3 {
        0.0
    } else if t.sin() < -0.3 {
        1.0
    } else {
        0.5
    };
    let label_px = 30.0 * unit;
    let sub_px = 21.0 * unit;
    let lines = if choice.open() { 1.0 } else { 2.0 };
    let block = label_px + (lines - 1.0) * sub_px * 1.2;
    // Above the ring the block sits on the point; below, it hangs from it; at the sides it is
    // centred on it.
    let top = if t.cos() > 0.5 {
        y - block
    } else if t.cos() < -0.5 {
        y + label_px * 0.2
    } else {
        y - block / 2.0
    };
    let label = Style::new(label_px, if choice.open() { AMBER } else { DIM });
    words_at(
        pix,
        face,
        choice.label,
        &label,
        x,
        top + label_px * 0.8,
        anchor,
    );
    if let Some(why) = choice.why {
        let s = Style::new(sub_px, DIM).italic();
        words_at(
            pix,
            face,
            why,
            &s,
            x,
            top + label_px * 0.8 + sub_px * 1.25,
            anchor,
        );
    }
}

/// One of the wheel's pictures: thin light strokes in a 24-unit box, centred on (`x`, `y`)
/// and `size` pixels across.
#[allow(clippy::too_many_arguments)]
pub fn icon(
    pix: &mut Pixmap,
    verb: Verb,
    x: f32,
    y: f32,
    size: f32,
    rgb: [u8; 3],
    alpha: f32,
    unit: f32,
) {
    let Some(path) = shape(verb) else { return };
    let k = size / 24.0;
    let t = Transform::from_row(k, 0.0, 0.0, k, x - 12.0 * k, y - 12.0 * k);
    let Some(path) = path.transform(t) else {
        return;
    };
    // A dark line under the light one, so it holds on snow.
    pix.stroke_path(
        &path,
        &paint([10, 8, 6], 0.45 * alpha),
        &stroke(4.6 * unit),
        Transform::identity(),
        None,
    );
    pix.stroke_path(
        &path,
        &paint(rgb, alpha),
        &stroke(2.2 * unit),
        Transform::identity(),
        None,
    );
}

/// The pictures, drawn in a 24-unit box.
fn shape(verb: Verb) -> Option<Path> {
    let mut p = PathBuilder::new();
    match verb {
        // A fish.
        Verb::Food => {
            p.move_to(2.5, 12.0);
            p.cubic_to(5.5, 7.5, 11.0, 6.5, 15.0, 9.5);
            p.line_to(20.0, 6.0);
            p.line_to(20.0, 18.0);
            p.line_to(15.0, 14.5);
            p.cubic_to(11.0, 17.5, 5.5, 16.5, 2.5, 12.0);
            p.close();
            p.push_circle(7.2, 11.2, 0.7);
        }
        // An axe.
        Verb::Wood => {
            p.move_to(5.0, 21.0);
            p.line_to(15.5, 10.5);
            p.move_to(12.0, 8.0);
            p.cubic_to(13.8, 5.6, 16.8, 4.4, 19.6, 5.6);
            p.cubic_to(20.8, 8.4, 19.6, 11.4, 17.2, 13.2);
            p.close();
        }
        // A house under its roof.
        Verb::Build => {
            p.move_to(3.0, 12.0);
            p.line_to(12.0, 4.0);
            p.line_to(21.0, 12.0);
            p.move_to(6.0, 10.0);
            p.line_to(6.0, 20.0);
            p.line_to(18.0, 20.0);
            p.line_to(18.0, 10.0);
            p.move_to(10.0, 20.0);
            p.line_to(10.0, 15.0);
            p.line_to(14.0, 15.0);
            p.line_to(14.0, 20.0);
        }
        // A sprout.
        Verb::Sow => {
            p.move_to(12.0, 21.0);
            p.line_to(12.0, 12.0);
            p.cubic_to(12.0, 8.0, 9.0, 5.5, 5.0, 5.5);
            p.cubic_to(5.0, 9.5, 8.0, 12.0, 12.0, 12.0);
            p.move_to(12.0, 14.5);
            p.cubic_to(12.0, 11.5, 14.2, 9.0, 18.0, 9.0);
            p.cubic_to(18.0, 12.0, 15.8, 14.5, 12.0, 14.5);
            p.move_to(7.0, 21.0);
            p.line_to(17.0, 21.0);
        }
        // An arrow turning back.
        Verb::Back => {
            p.move_to(9.0, 6.0);
            p.line_to(4.0, 10.5);
            p.line_to(9.0, 15.0);
            p.move_to(4.0, 10.5);
            p.line_to(14.0, 10.5);
            p.cubic_to(17.6, 10.5, 20.0, 13.0, 20.0, 16.5);
            p.cubic_to(20.0, 18.0, 19.6, 19.0, 19.0, 20.0);
        }
    }
    p.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place() -> Place {
        Place {
            water: false,
            roof: false,
            field: Field::Sow,
            asked: false,
        }
    }

    #[test]
    fn each_thing_keeps_its_place_and_says_why_it_cant_be_asked() {
        let land = choices(&place());
        assert_eq!(land.map(|c| c.verb), VERBS);
        assert!(land[..4].iter().all(Choice::open));
        assert_eq!(land[4].why, Some("nothing asked"));
        let water = choices(&Place {
            water: true,
            asked: true,
            ..place()
        });
        assert_eq!(water.map(|c| c.verb), VERBS);
        assert!(water[..4].iter().all(|c| c.why == Some("on the water")));
        assert!(water[4].open());
        let roofed = choices(&Place {
            roof: true,
            field: Field::Rest,
            ..place()
        });
        assert_eq!(roofed[2].why, Some("a roof stands"));
        assert_eq!(roofed[3].why, Some("not the season"));
        let reaping = choices(&Place {
            field: Field::Reap,
            ..place()
        });
        assert_eq!(
            (reaping[3].label, reaping[3].ask()),
            ("Reap", Some(AskKind::Sow))
        );
    }

    #[test]
    fn the_direction_picks_the_place_and_the_middle_picks_nothing() {
        let mut w = Wheel::new((500.0, 400.0), (120, 340), &place(), 1.0);
        assert_eq!(w.at(500.0, 400.0), None);
        assert_eq!(w.at(500.0, 300.0), Some(0));
        // Wood is up and to the right, sowing down and to the left.
        assert_eq!(w.at(590.0, 370.0), Some(1));
        assert_eq!(w.at(450.0, 480.0), Some(3));
        w.aim(500.0, 300.0);
        assert_eq!(w.choose(), Outcome::Ask(AskKind::Food, (120, 340)));
        // Calling back can't be asked with nothing asked: letting go there does nothing.
        w.aim(410.0, 370.0);
        assert_eq!(w.sel, Some(4));
        assert_eq!(w.choose(), Outcome::Nothing);
    }

    #[test]
    fn a_quick_click_leaves_it_open_and_a_hold_in_the_middle_lets_it_go() {
        let mut w = Wheel::new((500.0, 400.0), (1, 2), &place(), 1.0);
        assert_eq!(w.release(501.0, 400.0, 0.1, false), Outcome::Stays);
        assert!(w.sticky);
        // Open, a click in the middle closes it without asking.
        assert_eq!(w.release(500.0, 400.0, 0.1, false), Outcome::Nothing);
        let mut held = Wheel::new((500.0, 400.0), (1, 2), &place(), 1.0);
        assert_eq!(held.release(500.0, 402.0, 0.8, false), Outcome::Nothing);
        // A flick: down, out, up at once.
        let mut flick = Wheel::new((500.0, 400.0), (1, 2), &place(), 1.0);
        assert_eq!(
            flick.release(620.0, 360.0, 0.12, false),
            Outcome::Ask(AskKind::Wood, (1, 2))
        );
    }

    #[test]
    fn scrolling_turns_past_what_cant_be_asked() {
        let mut w = Wheel::new(
            (0.0, 0.0),
            (1, 2),
            &Place {
                roof: true,
                field: Field::Rest,
                ..place()
            },
            1.0,
        );
        w.turn(1);
        assert_eq!(w.sel, Some(0));
        w.turn(1);
        assert_eq!(w.sel, Some(1));
        // Build, sow and call back are shut: round to food again.
        w.turn(1);
        assert_eq!(w.sel, Some(0));
        w.turn(-1);
        assert_eq!(w.sel, Some(1));
        assert_eq!(
            w.release(0.0, 0.0, 2.0, true),
            Outcome::Ask(AskKind::Wood, (1, 2))
        );
    }

    #[test]
    fn words_on_the_ground_lie_in_front_of_the_person_and_are_found_under_the_pointer() {
        let Some(face) = crate::words::face() else {
            return;
        };
        for heading in [0, 3, 6] {
            let view = View {
                target: [50.0, 2.0, 50.0],
                heading,
                view_height: 14.0,
                width: 1440.0,
                height: 900.0,
            };
            let hover = Hover {
                id: 4,
                feet: [50.0, 2.0, 50.0],
                words: vec!["Follow", "Listen"],
                sel: None,
            };
            let feet = view.project(hover.feet);
            // The words lie below the feet in the picture (nearer the eye), one left, one right.
            let mut found = Vec::new();
            for y in (feet.1 as i32..feet.1 as i32 + 260).step_by(3) {
                for x in (feet.0 as i32 - 400..feet.0 as i32 + 400).step_by(3) {
                    if let Some(i) = word_at(&view, &hover, face, x as f64, y as f64) {
                        found.push((i, x));
                    }
                }
            }
            let left = found.iter().filter(|f| f.0 == 0).map(|f| f.1).min();
            let right = found.iter().filter(|f| f.0 == 1).map(|f| f.1).max();
            assert!(left.is_some() && right.is_some(), "heading {heading}");
            assert!(left < right);
            assert_eq!(word_at(&view, &hover, face, feet.0, feet.1 - 200.0), None);
        }
    }
}
