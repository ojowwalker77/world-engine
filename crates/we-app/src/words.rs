//! Words in a book face, for what is laid over the picture: one serif for every line the player
//! reads (the date, the chronicle, the asks), light letters with a soft dark shade around them so
//! they read over snow and over dark woods alike.
//!
//! The face is the computer's own: Charter where it is installed (every Mac has it), else another
//! serif the system has, or a font file named by `WE_FONT` (and `WE_FONT_ITALIC`). Nothing is
//! shipped with the game. Without any serif, [`face`] is `None` and the panel keeps its old
//! pixel type.

use std::sync::OnceLock;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};
use tiny_skia::{Pixmap, PremultipliedColorU8};

/// The serif, upright and slanted.
pub struct Face {
    pub roman: FontVec,
    pub italic: Option<FontVec>,
}

/// Where a serif may be, best first: a file and the full names of the faces wanted in it
/// (upright, slanted). An empty name takes the file's first face.
const PLACES: &[(&str, &str, &str)] = &[
    (
        "/System/Library/Fonts/Supplemental/Charter.ttc",
        "Charter Roman",
        "Charter Italic",
    ),
    (
        "/Library/Fonts/Charter.ttc",
        "Charter Roman",
        "Charter Italic",
    ),
    (
        "/usr/share/fonts/truetype/crosextra/Caladea-Regular.ttf",
        "",
        "",
    ),
    ("/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf", "", ""),
    (
        "/usr/share/fonts/truetype/liberation/LiberationSerif-Regular.ttf",
        "",
        "",
    ),
    ("C:\\Windows\\Fonts\\georgia.ttf", "", ""),
];

/// The face in `data` with this full name, or the first one.
fn pick(data: Vec<u8>, name: &str) -> Option<FontVec> {
    let count = ttf_parser::fonts_in_collection(&data).unwrap_or(1);
    let index = (0..count)
        .find(|&i| {
            !name.is_empty()
                && ttf_parser::Face::parse(&data, i).is_ok_and(|f| {
                    f.names().into_iter().any(|n| {
                        n.name_id == ttf_parser::name_id::FULL_NAME
                            && n.to_string().is_some_and(|s| s == name)
                    })
                })
        })
        .unwrap_or(0);
    FontVec::try_from_vec_and_index(data, index).ok()
}

fn load() -> Option<Face> {
    if let Ok(file) = std::env::var("WE_FONT") {
        let roman = pick(std::fs::read(&file).ok()?, "")?;
        let italic = std::env::var("WE_FONT_ITALIC")
            .ok()
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|d| pick(d, ""));
        return Some(Face { roman, italic });
    }
    PLACES.iter().find_map(|&(file, roman, italic)| {
        let data = std::fs::read(file).ok()?;
        let slanted = (!italic.is_empty())
            .then(|| pick(data.clone(), italic))
            .flatten();
        Some(Face {
            roman: pick(data, roman)?,
            italic: slanted,
        })
    })
}

/// The serif, loaded once; `None` when the system has none.
pub fn face() -> Option<&'static Face> {
    static FACE: OnceLock<Option<Face>> = OnceLock::new();
    FACE.get_or_init(load).as_ref()
}

/// How a run of words looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// Height of the type, pixels (the em).
    pub px: f32,
    pub rgb: [u8; 3],
    /// 0..1.
    pub alpha: f32,
    pub italic: bool,
    /// How dark the shade around the letters is, 0..1.
    pub shade: f32,
}

impl Style {
    pub fn new(px: f32, rgb: [u8; 3]) -> Style {
        Style {
            px,
            rgb,
            alpha: 1.0,
            italic: false,
            shade: 0.75,
        }
    }
    pub fn italic(self) -> Style {
        Style {
            italic: true,
            ..self
        }
    }
    pub fn alpha(self, alpha: f32) -> Style {
        Style { alpha, ..self }
    }
}

/// How wide a run of words is, pixels.
pub fn width(face: &Face, text: &str, style: &Style) -> f32 {
    let font = font_of(face, style);
    let f = font.as_scaled(PxScale::from(style.px));
    let mut x = 0.0;
    let mut last = None;
    for c in text.chars() {
        let id = f.glyph_id(c);
        if let Some(p) = last {
            x += f.kern(p, id);
        }
        x += f.h_advance(id);
        last = Some(id);
    }
    x
}

fn font_of<'a>(face: &'a Face, style: &Style) -> &'a FontVec {
    match (&face.italic, style.italic) {
        (Some(i), true) => i,
        _ => &face.roman,
    }
}

/// A run of words drawn on its own, with its shade: premultiplied, the baseline at
/// [`Run::baseline`] pixels from the top and the first letter at [`Run::left`] from the left.
pub struct Run {
    pub pixmap: Pixmap,
    pub left: f32,
    pub baseline: f32,
}

/// Draw a run of words. Lines are not broken.
pub fn run(face: &Face, text: &str, style: &Style) -> Option<Run> {
    let font = font_of(face, style);
    let f = font.as_scaled(PxScale::from(style.px));
    let pad = (style.px * 0.45).ceil();
    let w = (width(face, text, style) + 2.0 * pad).ceil().max(1.0) as usize;
    let h = (f.ascent() - f.descent() + 2.0 * pad).ceil().max(1.0) as usize;
    let baseline = pad + f.ascent();
    let mut ink = vec![0f32; w * h];
    let mut x = pad;
    let mut last = None;
    for c in text.chars() {
        let id = f.glyph_id(c);
        if let Some(p) = last {
            x += f.kern(p, id);
        }
        let glyph = id.with_scale_and_position(style.px, point(x, baseline));
        if let Some(o) = font.outline_glyph(glyph) {
            let b = o.px_bounds();
            o.draw(|gx, gy, cov| {
                let (px, py) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                    let k = py as usize * w + px as usize;
                    ink[k] = (ink[k] + cov).min(1.0);
                }
            });
        }
        x += f.h_advance(id);
        last = Some(id);
    }
    // The shade: the letters spread and softened, three box blurs (close to a Gaussian).
    let r = (style.px * 0.14).round().max(1.0) as usize;
    let mut shade = ink.clone();
    for _ in 0..3 {
        shade = blur(&shade, w, h, r);
    }
    let mut pixmap = Pixmap::new(w as u32, h as u32)?;
    let [cr, cg, cb] = style.rgb.map(|v| v as f32 / 255.0);
    for (k, px) in pixmap.pixels_mut().iter_mut().enumerate() {
        let a_ink = ink[k] * style.alpha;
        let a_shade = (shade[k] * 1.8).min(1.0) * style.shade * style.alpha;
        // Light letters over their dark shade (the shade is near black, warm).
        let a = a_ink + a_shade * (1.0 - a_ink);
        let (sr, sg, sb) = (0.04, 0.03, 0.02);
        let pr = cr * a_ink + sr * a_shade * (1.0 - a_ink);
        let pg = cg * a_ink + sg * a_shade * (1.0 - a_ink);
        let pb = cb * a_ink + sb * a_shade * (1.0 - a_ink);
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let a8 = q(a);
        *px = PremultipliedColorU8::from_rgba(q(pr).min(a8), q(pg).min(a8), q(pb).min(a8), a8)
            .unwrap_or(PremultipliedColorU8::TRANSPARENT);
    }
    Some(Run {
        pixmap,
        left: pad,
        baseline,
    })
}

/// One box blur of radius `r`, across then down.
fn blur(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let n = (2 * r + 1) as f32;
    let mut across = vec![0f32; w * h];
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        let mut sum: f32 = row[..r.min(w)].iter().sum();
        for x in 0..w {
            if x + r < w {
                sum += row[x + r];
            }
            if x > r {
                sum -= row[x - r - 1];
            }
            across[y * w + x] = sum / n;
        }
    }
    let mut out = vec![0f32; w * h];
    for x in 0..w {
        let mut sum: f32 = (0..r.min(h)).map(|y| across[y * w + x]).sum();
        for y in 0..h {
            if y + r < h {
                sum += across[(y + r) * w + x];
            }
            if y > r {
                sum -= across[(y - r - 1) * w + x];
            }
            out[y * w + x] = sum / n;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_has_light_letters_inside_a_dark_shade() {
        let Some(face) = face() else {
            eprintln!("no serif on this computer; nothing to check");
            return;
        };
        let s = Style::new(32.0, [246, 240, 228]);
        let r = run(face, "Fish", &s).expect("a run");
        let px = r.pixmap.pixels();
        let lightest = px.iter().map(|p| p.red()).max().unwrap();
        let darkest_opaque = px
            .iter()
            .filter(|p| p.alpha() > 100)
            .map(|p| p.red())
            .min()
            .unwrap();
        assert!(lightest > 200 && darkest_opaque < 40);
        assert!(width(face, "Fish here", &s) > width(face, "Fish", &s));
    }
}
