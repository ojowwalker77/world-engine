//! The words laid over the picture: the day and the time of day at the top left, the latest lines
//! of the chronicle low on the left, and under them the four things the player can ask of the
//! band, with their keys. Plain pixel type in warm, earthy tones; a soft dark shade behind each
//! block of words so it reads over bright snow as well as dark woods, and nothing else.
//!
//! The panel is drawn on the CPU into premultiplied RGBA the size of the picture, and only drawn
//! again when what it shows changes.

use we_scene::people::AskKind;
use we_world::weather::{DAYS_PER_MONTH, DAYS_PER_YEAR};

use crate::font::{self, LINE, ROWS};

/// What the clock says, as handed to the panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clock {
    /// Days since the band came ashore, counting the landing day as day 1.
    pub day: u32,
    /// Day of the year, 0 = the first of January.
    pub day_of_year: u32,
    /// Local sun time, 0..24.
    pub hour: f64,
    /// How much faster than the usual pace time runs (1 = usual).
    pub speed: f32,
    pub paused: bool,
}

impl Default for Clock {
    fn default() -> Self {
        Clock {
            day: 1,
            day_of_year: 140,
            hour: 9.0,
            speed: 1.0,
            paused: false,
        }
    }
}

/// Everything the panel shows. The panel keeps nothing else.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PanelState {
    pub clock: Clock,
    /// Lines of the chronicle, oldest first; the panel shows the last few.
    pub chronicle: Vec<String>,
    /// The ask standing now, if any.
    pub standing: Option<AskKind>,
    /// The ask the player has picked and is placing, if any.
    pub choosing: Option<AskKind>,
}

/// The key that picks each ask.
pub fn ask_key(kind: AskKind) -> char {
    match kind {
        AskKind::Wood => 'W',
        AskKind::Food => 'F',
        AskKind::Build => 'R',
        AskKind::Sow => 'S',
    }
}

/// The part of the year, in words: early, mid or late in a season.
pub fn season_words(day_of_year: u32) -> &'static str {
    const WORDS: [&str; 12] = [
        "midwinter",
        "late winter",
        "early spring",
        "mid spring",
        "late spring",
        "early summer",
        "midsummer",
        "late summer",
        "early autumn",
        "mid autumn",
        "late autumn",
        "early winter",
    ];
    WORDS[((day_of_year % DAYS_PER_YEAR) / DAYS_PER_MONTH) as usize % 12]
}

/// The time of day, in words.
pub fn hour_words(hour: f64) -> &'static str {
    match hour.rem_euclid(24.0) {
        h if h < 4.5 => "night",
        h if h < 7.0 => "dawn",
        h if h < 11.0 => "morning",
        h if h < 14.0 => "midday",
        h if h < 18.0 => "afternoon",
        h if h < 21.0 => "evening",
        _ => "night",
    }
}

/// The date line: day, part of the year, time of day.
pub fn date_words(c: &Clock) -> String {
    format!(
        "Day {} · {} · {}",
        c.day,
        season_words(c.day_of_year),
        hour_words(c.hour)
    )
}

/// The quiet mark after the date when time is stopped or hurried, if any.
pub fn pace_words(c: &Clock) -> Option<String> {
    if c.paused {
        Some("paused".into())
    } else if c.speed > 1.01 {
        Some(format!("{}x", (c.speed * 10.0).round() / 10.0))
    } else {
        None
    }
}

impl PanelState {
    /// A state written out as plain lines, for laying the panel over a still: `day 3`,
    /// `of-year 140`, `hour 9.5`, `speed 4`, `paused`, `standing wood`, `choosing sow`, and
    /// `line <words>` for each chronicle line, oldest first. `day_of_year` is used unless the
    /// lines give one.
    pub fn from_lines(text: &str, day_of_year: u32) -> Result<PanelState, String> {
        let mut s = PanelState {
            clock: Clock {
                day_of_year,
                ..Clock::default()
            },
            ..Default::default()
        };
        let kind = |v: &str| {
            AskKind::ALL
                .into_iter()
                .find(|k| k.words().contains(v) || format!("{k:?}").eq_ignore_ascii_case(v))
                .ok_or(format!("no ask called {v}"))
        };
        for raw in text.lines() {
            let line = raw.trim();
            let (key, value) = line.split_once(' ').unwrap_or((line, ""));
            let value = value.trim();
            let num = |what: &str| format!("{what}: {value:?} is not a number");
            match key {
                "" => {}
                k if k.starts_with('#') => {}
                "day" => s.clock.day = value.parse().map_err(|_| num("day"))?,
                "of-year" => s.clock.day_of_year = value.parse().map_err(|_| num("of-year"))?,
                "hour" => s.clock.hour = value.parse().map_err(|_| num("hour"))?,
                "speed" => s.clock.speed = value.parse().map_err(|_| num("speed"))?,
                "paused" => s.clock.paused = true,
                "standing" => s.standing = Some(kind(value)?),
                "choosing" => s.choosing = Some(kind(value)?),
                "line" => s.chronicle.push(value.to_string()),
                other => return Err(format!("panel: unknown line {other:?}")),
            }
        }
        Ok(s)
    }
}

/// Warm, earthy tones: linen, ochre, a dim clay for quiet words, and the shade of the backing.
const LINEN: [u8; 3] = [238, 224, 194];
const OCHRE: [u8; 3] = [230, 170, 88];
const CLAY: [u8; 3] = [184, 156, 118];
const SHADE: [u8; 3] = [22, 15, 10];
/// How dark the backing gets at its middle.
const SHADE_ALPHA: f32 = 0.55;
/// Most chronicle entries shown.
const CHRONICLE_LINES: usize = 5;
/// Dots of space around the edge of the picture.
const MARGIN: i32 = 7;

/// One run of text at a place, in dots from the top left (before scaling).
#[derive(Clone, Debug, PartialEq)]
struct Run {
    x: i32,
    y: i32,
    text: String,
    rgb: [u8; 3],
    alpha: f32,
    underline: bool,
}

/// A soft dark patch behind a block of text, in dots.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shade {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Layout {
    width: u32,
    height: u32,
    scale: u32,
    shades: Vec<Shade>,
    runs: Vec<Run>,
}

/// Where everything goes for a picture `width` x `height` pixels, each font dot `scale` pixels.
fn layout(state: &PanelState, width: u32, height: u32, scale: u32) -> Layout {
    let scale = scale.max(1);
    let (w, h) = (width as i32 / scale as i32, height as i32 / scale as i32);
    let mut out = Layout {
        width,
        height,
        scale,
        ..Default::default()
    };
    let run = |x, y, text: &str, rgb, alpha| Run {
        x,
        y,
        text: text.to_string(),
        rgb,
        alpha,
        underline: false,
    };
    let block = |runs: &[Run]| -> Option<Shade> {
        let x0 = runs.iter().map(|r| r.x).min()?;
        let y0 = runs.iter().map(|r| r.y).min()?;
        let x1 = runs.iter().map(|r| r.x + font::width(&r.text)).max()?;
        let y1 = runs.iter().map(|r| r.y + ROWS as i32).max()?;
        Some(Shade { x0, y0, x1, y1 })
    };

    // The date, and how time runs.
    let date = date_words(&state.clock);
    let mut top = vec![run(MARGIN, MARGIN, &date, LINEN, 1.0)];
    if let Some(pace) = pace_words(&state.clock) {
        let x = MARGIN + font::width(&date) + 1;
        top.push(run(x, MARGIN, &format!(" · {pace}"), CLAY, 0.9));
    }

    // From the bottom up: the asks, the hint while placing one, then the chronicle.
    let mut bottom = Vec::new();
    let mut y = h - MARGIN - ROWS as i32 - 1;
    let mut x = MARGIN;
    for kind in AskKind::ALL {
        let picked = state.choosing == Some(kind);
        let dim = state.choosing.is_some() && !picked;
        let alpha = if dim { 0.55 } else { 1.0 };
        let key = ask_key(kind).to_string();
        bottom.push(run(x, y, &key, OCHRE, alpha));
        x += font::width(&key) + font::advance(' ') + 1;
        let words = kind.words();
        let mut r = run(x, y, words, if picked { OCHRE } else { LINEN }, alpha);
        r.underline = state.standing == Some(kind);
        bottom.push(r);
        x += font::width(words) + 4 * font::advance(' ');
    }
    if let Some(kind) = state.choosing {
        y -= LINE + 2;
        let hint = format!(
            "Click the land where they should {}. Esc to let it be.",
            kind.words()
        );
        bottom.push(run(MARGIN, y, &hint, CLAY, 1.0));
    }
    let wrap_at = (w * 11 / 20).clamp(120, 330);
    let mut lines: Vec<(String, f32)> = Vec::new();
    for (age, entry) in state
        .chronicle
        .iter()
        .rev()
        .take(CHRONICLE_LINES)
        .enumerate()
    {
        let alpha = 0.8f32.powi(age as i32);
        for line in font::wrap(entry, wrap_at).into_iter().rev() {
            lines.push((line, alpha));
        }
    }
    y -= 4;
    for (line, alpha) in lines.iter().take(CHRONICLE_LINES + 2) {
        y -= LINE;
        if y < MARGIN + 2 * LINE {
            break;
        }
        bottom.push(run(MARGIN, y, line, LINEN, *alpha));
    }

    // Each shade runs off the picture's nearest edges, so it reads as the corner of the picture
    // darkening rather than as a box.
    let off = 10_000;
    if let Some(s) = block(&top) {
        out.shades.push(Shade {
            x0: -off,
            y0: -off,
            ..s
        });
    }
    if let Some(s) = block(&bottom) {
        out.shades.push(Shade {
            x0: -off,
            y1: off,
            ..s
        });
    }
    out.runs = top;
    out.runs.extend(bottom);
    out
}

/// The panel as pixels, kept until what it shows changes.
#[derive(Default)]
pub struct Panel {
    drawn: Option<Layout>,
    /// Premultiplied RGBA, `width * height * 4`.
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Font dots per pixel for a picture this tall, with this many pixels per point.
pub fn scale_for(height: u32, pixels_per_point: f64) -> u32 {
    let by_density = (2.0 * pixels_per_point.max(1.0)).round() as u32;
    // A short window gets smaller type, never below one pixel a dot.
    by_density.min((height / 200).max(1)).max(1)
}

impl Panel {
    /// Draw the panel for this state, if it differs from what was last drawn. True when the
    /// pixels changed.
    pub fn update(&mut self, state: &PanelState, width: u32, height: u32, scale: u32) -> bool {
        let l = layout(state, width, height, scale);
        if self.drawn.as_ref() == Some(&l) {
            return false;
        }
        self.width = width;
        self.height = height;
        self.rgba.clear();
        self.rgba.resize(width as usize * height as usize * 4, 0);
        let mut canvas = Canvas {
            rgba: &mut self.rgba,
            width: width as i32,
            height: height as i32,
            scale: l.scale as i32,
        };
        for s in &l.shades {
            canvas.shade(s);
        }
        for r in &l.runs {
            canvas.text(r);
        }
        self.drawn = Some(l);
        true
    }

    /// Lay the panel over an opaque picture of the same size (straight RGBA rows).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn over(&self, picture: &mut [u8]) {
        for (dst, src) in picture
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(self.rgba.as_chunks::<4>().0)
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

struct Canvas<'a> {
    rgba: &'a mut [u8],
    width: i32,
    height: i32,
    scale: i32,
}

impl Canvas<'_> {
    /// Lay `rgb` at `alpha` over one pixel.
    fn blend(&mut self, x: i32, y: i32, rgb: [u8; 3], alpha: f32) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height || alpha <= 0.0 {
            return;
        }
        let i = (y as usize * self.width as usize + x as usize) * 4;
        let a = alpha.min(1.0);
        let p = &mut self.rgba[i..i + 4];
        for c in 0..3 {
            p[c] = (rgb[c] as f32 * a + p[c] as f32 * (1.0 - a)).round() as u8;
        }
        p[3] = (255.0 * a + p[3] as f32 * (1.0 - a)).round() as u8;
    }

    /// Fill one font dot at dot coordinates, plus a pixel offset.
    fn dot(&mut self, x: i32, y: i32, dx: i32, dy: i32, rgb: [u8; 3], alpha: f32) {
        let s = self.scale;
        for py in 0..s {
            for px in 0..s {
                self.blend(x * s + px + dx, y * s + py + dy, rgb, alpha);
            }
        }
    }

    /// A dark patch that fades out softly past the block's edges.
    fn shade(&mut self, b: &Shade) {
        let s = self.scale as f32;
        let feather = 26.0 * s;
        let pad = 2.0 * s;
        let (x0, y0) = (b.x0 as f32 * s - pad, b.y0 as f32 * s - pad);
        let (x1, y1) = (b.x1 as f32 * s + pad, b.y1 as f32 * s + pad);
        let lo_x = (x0 - feather).floor().max(0.0) as i32;
        let hi_x = (x1 + feather).ceil().min(self.width as f32) as i32;
        let lo_y = (y0 - feather).floor().max(0.0) as i32;
        let hi_y = (y1 + feather).ceil().min(self.height as f32) as i32;
        for y in lo_y..hi_y {
            for x in lo_x..hi_x {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let dx = (x0 - fx).max(fx - x1).max(0.0);
                let dy = (y0 - fy).max(fy - y1).max(0.0);
                let d = (dx.hypot(dy) / feather).min(1.0);
                let t = 1.0 - d * d * (3.0 - 2.0 * d);
                self.blend(x, y, SHADE, SHADE_ALPHA * t);
            }
        }
    }

    /// A run of text with a dark shadow a little below it.
    fn text(&mut self, r: &Run) {
        let drop = (self.scale / 2).max(1);
        for pass in 0..2 {
            let (rgb, alpha, dy) = if pass == 0 {
                (SHADE, 0.75 * r.alpha, drop)
            } else {
                (r.rgb, r.alpha, 0)
            };
            let mut pen = r.x;
            for c in r.text.chars() {
                if let Some(g) = font::glyph(c) {
                    for gy in 0..ROWS {
                        for gx in 0..g.width as usize {
                            if g.dot(gx, gy) {
                                self.dot(pen + gx as i32, r.y + gy as i32, 0, dy, rgb, alpha);
                            }
                        }
                    }
                }
                pen += font::advance(c);
            }
            if r.underline {
                for x in r.x..r.x + font::width(&r.text) {
                    self.dot(x, r.y + ROWS as i32 + 1, 0, dy, rgb, alpha * 0.8);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> PanelState {
        PanelState {
            clock: Clock {
                day: 3,
                day_of_year: 150,
                hour: 9.5,
                speed: 1.0,
                paused: false,
            },
            chronicle: vec!["The band came ashore.".into(), "They lit a fire.".into()],
            standing: Some(AskKind::Wood),
            choosing: None,
        }
    }

    #[test]
    fn the_date_reads_in_words() {
        let s = state();
        assert_eq!(date_words(&s.clock), "Day 3 · early summer · morning");
        assert_eq!(season_words(140), "late spring");
        assert_eq!(season_words(0), "midwinter");
        assert_eq!(season_words(359), "early winter");
        assert_eq!(hour_words(23.5), "night");
        assert_eq!(pace_words(&s.clock), None);
        let fast = Clock {
            speed: 4.0,
            ..s.clock
        };
        assert_eq!(pace_words(&fast).as_deref(), Some("4x"));
        let held = Clock {
            paused: true,
            ..s.clock
        };
        assert_eq!(pace_words(&held).as_deref(), Some("paused"));
    }

    #[test]
    fn it_draws_only_when_what_it_shows_changes() {
        let mut p = Panel::default();
        let mut s = state();
        assert!(p.update(&s, 640, 360, 2));
        assert!(p.rgba.iter().skip(3).step_by(4).any(|&a| a > 0));
        // The hour moves but the words do not.
        s.clock.hour = 9.9;
        assert!(!p.update(&s, 640, 360, 2));
        s.choosing = Some(AskKind::Sow);
        assert!(p.update(&s, 640, 360, 2));
        assert!(!p.update(&s, 640, 360, 2));
        assert!(p.update(&s, 800, 360, 2));
    }

    #[test]
    fn it_leaves_most_of_the_picture_clear_and_is_premultiplied() {
        let mut p = Panel::default();
        p.update(&state(), 1280, 720, 2);
        let px: Vec<&[u8; 4]> = p.rgba.as_chunks::<4>().0.iter().collect();
        let clear = px.iter().filter(|q| q[3] == 0).count();
        assert!(clear * 10 > px.len() * 6, "{clear} of {} clear", px.len());
        assert!(
            px.iter()
                .all(|q| q[0] <= q[3] && q[1] <= q[3] && q[2] <= q[3])
        );
    }

    #[test]
    fn laid_over_a_picture_it_darkens_behind_and_lights_the_words() {
        let mut p = Panel::default();
        p.update(&state(), 320, 200, 1);
        let mut pic = vec![128u8; 320 * 200 * 4];
        p.over(&mut pic);
        let lum: Vec<u8> = pic.as_chunks::<4>().0.iter().map(|q| q[1]).collect();
        assert!(lum.iter().any(|&v| v > 200));
        assert!(lum.iter().any(|&v| v < 100));
        // Far from any words the picture is untouched.
        assert_eq!(lum[100 * 320 + 300], 128);
    }

    #[test]
    fn a_state_reads_from_plain_lines() {
        let s = PanelState::from_lines(
            "# for a still\nday 3\nhour 9.5\npaused\nstanding wood\nchoosing Build\nline The band came ashore.\nline They lit a fire.\n",
            150,
        )
        .unwrap();
        assert_eq!(s.clock.day, 3);
        assert_eq!(s.clock.day_of_year, 150);
        assert!(s.clock.paused);
        assert_eq!(s.standing, Some(AskKind::Wood));
        assert_eq!(s.choosing, Some(AskKind::Build));
        assert_eq!(s.chronicle.len(), 2);
        assert!(PanelState::from_lines("weather fine", 0).is_err());
    }

    #[test]
    fn type_scales_with_the_screen() {
        assert_eq!(scale_for(720, 1.0), 2);
        assert_eq!(scale_for(1800, 2.0), 4);
        assert_eq!(scale_for(300, 2.0), 1);
    }
}
