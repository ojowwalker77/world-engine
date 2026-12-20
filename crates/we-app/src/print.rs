//! Two finishes for stills, applied before the panel is drawn.
use crate::{iso, look, pick};
use we_iso::{Soil, Water};

#[derive(Clone, Copy, Debug)]
pub enum Look {
    Diorama,
    Atlas,
}

pub fn foot(scene: &we_scene::Scene) -> f64 {
    scene.height.iter().copied().fold(f32::MAX, f32::min) as f64 - look::FOOT_BELOW_M
}

pub fn prepare(view: &mut look::View, soils: &mut [Soil], water: &mut Water) {
    // Use blue to separate the flat apron from the cut. Heath shares the
    // woodland floor for these prints, leaving its paint slot for the apron.
    for px in soils[3].albedo.chunks_exact_mut(4) {
        px.copy_from_slice(&[0, 0, 255, 128]);
    }
    let bottom = view
        .chunks
        .iter()
        .flat_map(|c| c.heights.iter().step_by(2))
        .copied()
        .fold(f32::MAX, f32::min);
    for chunk in &mut view.chunks {
        let n = chunk.heights.len() / 2;
        for i in 0..n {
            let p = i * 4;
            if chunk.heights[i * 2] == bottom {
                chunk.soil[p..p + 4].copy_from_slice(&[0, 0, 0, 255]);
                chunk.soil[p + n * 4..p + n * 4 + 4].fill(0);
            } else {
                chunk.soil[p + 2] += chunk.soil[p + 3];
                chunk.soil[p + 3] = 0;
            }
        }
    }
    water.tint = [0.003, 0.047, 0.061];
    water.reflectivity = 1.45;
    water.ripple = 0.065;
}

type Color = [f32; 3];
fn mix(a: Color, b: Color, t: f32) -> Color {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0., 1.))
}
fn light([r, g, b]: Color) -> f32 {
    r * 0.26 + g * 0.62 + b * 0.12
}

fn miniature([r, g, b]: Color) -> Color {
    let l = light([r, g, b]);
    let fill = (l / 255.).sqrt() * 60.0;
    [
        21. + r * 0.91 + fill + (g - r) * 0.17,
        24. + g * 0.87 + fill,
        29. + b * 0.83 + fill * 0.8,
    ]
}

// The darkest impressions hold the drawing together. Separate the inks
// by hue before choosing the tone, so water stays blue even in shade.
fn ink([r, g, b]: Color, edge: f32) -> Color {
    let l = light([r, g, b]);
    let dark = [21., 48., 57.];
    let leaf = mix([49., 105., 89.], [185., 192., 102.], (l - 50.) / 95.);
    let clay = mix([171., 89., 61.], [245., 190., 115.], (l - 65.) / 100.);
    let blue = mix([41., 112., 136.], [127., 205., 192.], (l - 65.) / 75.);
    // Cool skylight falls on dry ground too. Reserve turquoise for
    // the stronger cyan of the water and print cool shadows in slate.
    let earth = mix(clay, leaf, (g - r - 2.) / 15.);
    let slate = mix([88., 87., 105.], [207., 180., 152.], (l - 65.) / 85.);
    let cool = mix(earth, slate, (b - g - 2.) / 9.);
    let pigment = mix(cool, blue, ((b - r - 14.).min(g - r - 13.)) / 19.);
    let value = (l / 23.).round() * 23.;
    let wash = mix(dark, pigment, (value - 8.) / 80.);
    let wash = mix(wash, [255., 244., 207.], (value - 130.) / 83.);
    mix(wash, dark, (edge - 8.) / 32.)
}

pub fn finish(
    style: Look,
    pixels: &mut [u8],
    shot: &iso::Shot,
    scene: &iso::Scene,
    land: &we_scene::Scene,
) {
    let (w, h) = (shot.width as usize, shot.height as usize);
    let camera = scene.frame.camera;
    let view = pick::View {
        target: camera.target,
        heading: camera.heading,
        view_height: camera.view_height as f64,
        width: w as f64,
        height: h as f64,
    };
    let (a, b) = scene.ground.shown;
    let mid = (a + b) * 0.5 + scene.ground.shift;
    let (cx, cy) = view.project([mid, foot(land), mid]);
    let scale = h as f32 / camera.view_height;
    let half = ((b - a) * 0.5 + look::SIDE_SLOPE_M) as f32 * scale;
    let (sin, cos) =
        (camera.heading as f32 * std::f32::consts::TAU / we_iso::HEADINGS as f32).sin_cos();
    let unit = h as f32 / 720.;
    let source: Vec<Color> = pixels
        .chunks_exact(4)
        .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
        .collect();
    let sample = |x: usize, y: usize| source[y.min(h - 1) * w + x.min(w - 1)];
    for (i, p) in pixels.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i % w, i / w);
        let dx = x as f32 + 0.5 - cx as f32;
        let dy = y as f32 + 0.5 - cy as f32;
        // Undo the projection at the foot to fit a moulding to all four sides.
        let distance = |x: f32, y: f32| {
            let z = y * 3f32.sqrt();
            ((cos * x + sin * z).abs().max((cos * z - sin * x).abs()) - half) / unit
        };
        let d = distance(dx, dy);
        let raw = source[i];
        let mut hash = (i as u32).wrapping_mul(0x9e3779b9);
        hash = (hash ^ (hash >> 16)).wrapping_mul(0x85ebca6b);
        let grain = (hash >> 24) as f32 / 255. - 0.5;
        // Off the renderer's window is solid black. Test the neighbourhood
        // so the deepest shadows in a crown do not punch holes in the trees.
        let blank = |c: Color| c.iter().all(|&v| v < 2.);
        let sky = blank(raw)
            && (y.saturating_sub(2)..=y + 2)
                .all(|yy| (x.saturating_sub(2)..=x + 2).all(|xx| blank(sample(xx, yy))));
        let apron = raw[2] > raw[1] * 1.7 + 42. && raw[2] > raw[0] * 1.5;
        let outside = if dy >= 0. {
            d > -4.
        } else {
            d > -1. && (apron || sky || blank(raw) && d > 25. * scale / unit)
        };
        let color = match style {
            Look::Diorama if outside => {
                let shadow = distance(dx - 6. * unit, dy - 17. * unit).max(0.);
                let corner = (dy / unit - 17.).abs();
                let shadow = shadow + (corner.hypot(26.) - corner) * 1.2;
                let falloff = (dx * dx + dy * dy) / (h * h) as f32;
                let table = mix([248., 228., 190.], [153., 126., 108.], falloff * 0.64);
                let table = mix(
                    table,
                    [51., 34., 33.],
                    0.58 * (-shadow / 42.).exp() + 0.32 * (-shadow / 8.).exp(),
                );
                let rim = distance(dx, (dy - 14. * unit).max(0.));
                let face = if dx < 0. {
                    [56., 78., 77.]
                } else {
                    [26., 48., 54.]
                };
                if d < 10. {
                    [219., 172., 102.]
                } else if dy >= 0. && rim < 10. {
                    if d < 12. || (6.0..9.).contains(&rim) {
                        [174., 117., 64.]
                    } else {
                        face
                    }
                } else {
                    table
                }
            }
            Look::Diorama => miniature(raw),
            Look::Atlas if outside => [246., 235., 209.],
            Look::Atlas => {
                let mut avg = [0.; 3];
                for yy in [y.saturating_sub(1), y, y + 1] {
                    for xx in [x.saturating_sub(1), x, x + 1] {
                        let c = sample(xx, yy);
                        for j in 0..3 {
                            avg[j] += c[j] / 9.;
                        }
                    }
                }
                ink(mix(raw, avg, 0.72), light(avg) - light(raw))
            }
        };
        let noise = match style {
            Look::Atlas => 10.,
            Look::Diorama => 3.,
        };
        for j in 0..3 {
            p[j] = (color[j] + grain * noise).round() as u8;
        }
    }
    if matches!(style, Look::Diorama) {
        // A strip of sharp focus across the middle of the model.
        for step in [1, w] {
            let src = pixels.to_vec();
            for (i, p) in pixels.chunks_exact_mut(4).enumerate() {
                let t = ((i / w) as f32 / h as f32 - 0.49).abs();
                let r = (((t - 0.11).max(0.) * 2.6).powi(2) * 6. * unit).round() as usize;
                if r == 0 {
                    continue;
                }
                let pos = if step == 1 { i % w } else { i / w };
                let end = if step == 1 { w } else { h };
                let lo = pos.min(r);
                let hi = (end - pos - 1).min(r);
                for j in 0..3 {
                    let sum: u32 = (0..=lo + hi)
                        .map(|k| src[(i - lo * step + k * step) * 4 + j] as u32)
                        .sum();
                    p[j] = (sum / (lo + hi + 1) as u32) as u8;
                }
            }
        }
    }
}
