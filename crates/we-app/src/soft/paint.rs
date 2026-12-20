//! A tiny painter for shapes drawn in code: smooth-edged fills of ellipses, polygons and strokes
//! into a premultiplied RGBA canvas. The soft view's trees, rocks, people and buildings are made
//! with it once, into an atlas, and the GPU only places them.

/// A colour, straight (not premultiplied) sRGB 0..1 with alpha.
pub type Rgba = [f32; 4];

pub fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
}

/// Lighter (`f` > 1) or darker (`f` < 1).
pub fn shade(c: Rgba, f: f32) -> Rgba {
    [
        (c[0] * f).min(1.0),
        (c[1] * f).min(1.0),
        (c[2] * f).min(1.0),
        c[3],
    ]
}

pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

pub fn alpha(c: Rgba, a: f32) -> Rgba {
    [c[0], c[1], c[2], c[3] * a]
}

/// Premultiplied RGBA pixels, row by row from the top.
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[f32; 4]>,
}

/// Samples per pixel side for smooth edges.
const SS: usize = 4;

impl Canvas {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            px: vec![[0.0; 4]; w * h],
        }
    }

    /// Lay `c` over the pixel at (x, y) with `cover` of it covered.
    fn put(&mut self, x: usize, y: usize, c: Rgba, cover: f32) {
        let a = c[3] * cover;
        if a <= 0.0 {
            return;
        }
        let p = &mut self.px[y * self.w + x];
        for i in 0..3 {
            p[i] = c[i] * a + p[i] * (1.0 - a);
        }
        p[3] = a + p[3] * (1.0 - a);
    }

    /// Fill every pixel of the box (x0, y0)-(x1, y1) by how much of it `inside` covers, with
    /// the colour `colour(x, y)` gives at its centre.
    pub fn fill_with(
        &mut self,
        bounds: [f32; 4],
        inside: impl Fn(f32, f32) -> bool,
        colour: impl Fn(f32, f32) -> Rgba,
    ) {
        let x0 = (bounds[0].floor().max(0.0)) as usize;
        let y0 = (bounds[1].floor().max(0.0)) as usize;
        let x1 = (bounds[2].ceil().max(0.0) as usize).min(self.w);
        let y1 = (bounds[3].ceil().max(0.0) as usize).min(self.h);
        for y in y0..y1 {
            for x in x0..x1 {
                let mut n = 0;
                for sy in 0..SS {
                    for sx in 0..SS {
                        let px = x as f32 + (sx as f32 + 0.5) / SS as f32;
                        let py = y as f32 + (sy as f32 + 0.5) / SS as f32;
                        if inside(px, py) {
                            n += 1;
                        }
                    }
                }
                if n > 0 {
                    let c = colour(x as f32 + 0.5, y as f32 + 0.5);
                    self.put(x, y, c, n as f32 / (SS * SS) as f32);
                }
            }
        }
    }

    pub fn fill(&mut self, bounds: [f32; 4], inside: impl Fn(f32, f32) -> bool, c: Rgba) {
        self.fill_with(bounds, inside, |_, _| c);
    }

    pub fn ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, c: Rgba) {
        self.ellipse_with(cx, cy, rx, ry, |_, _| c);
    }

    pub fn ellipse_with(
        &mut self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        colour: impl Fn(f32, f32) -> Rgba,
    ) {
        if rx <= 0.0 || ry <= 0.0 {
            return;
        }
        self.fill_with(
            [cx - rx, cy - ry, cx + rx, cy + ry],
            |x, y| {
                let (u, v) = ((x - cx) / rx, (y - cy) / ry);
                u * u + v * v <= 1.0
            },
            colour,
        );
    }

    pub fn poly(&mut self, pts: &[[f32; 2]], c: Rgba) {
        self.poly_with(pts, |_, _| c);
    }

    pub fn poly_with(&mut self, pts: &[[f32; 2]], colour: impl Fn(f32, f32) -> Rgba) {
        if pts.len() < 3 {
            return;
        }
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for p in pts {
            b[0] = b[0].min(p[0]);
            b[1] = b[1].min(p[1]);
            b[2] = b[2].max(p[0]);
            b[3] = b[3].max(p[1]);
        }
        self.fill_with(b, |x, y| inside_poly(pts, x, y), colour);
    }

    /// A round-ended stroke from `a` to `b`, `w` wide.
    pub fn line(&mut self, a: [f32; 2], b: [f32; 2], w: f32, c: Rgba) {
        let r = w / 2.0;
        let bounds = [
            a[0].min(b[0]) - r,
            a[1].min(b[1]) - r,
            a[0].max(b[0]) + r,
            a[1].max(b[1]) + r,
        ];
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len2 = (dx * dx + dy * dy).max(1e-6);
        self.fill(
            bounds,
            |x, y| {
                let t = (((x - a[0]) * dx + (y - a[1]) * dy) / len2).clamp(0.0, 1.0);
                let (px, py) = (a[0] + dx * t - x, a[1] + dy * t - y);
                px * px + py * py <= r * r
            },
            c,
        );
    }

    /// A stroke that tapers from `wa` wide at `a` to `wb` at `b`.
    pub fn taper(&mut self, a: [f32; 2], b: [f32; 2], wa: f32, wb: f32, c: Rgba) {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt().max(1e-6);
        let (nx, ny) = (-dy / len, dx / len);
        let (ra, rb) = (wa / 2.0, wb / 2.0);
        self.poly(
            &[
                [a[0] + nx * ra, a[1] + ny * ra],
                [b[0] + nx * rb, b[1] + ny * rb],
                [b[0] - nx * rb, b[1] - ny * rb],
                [a[0] - nx * ra, a[1] - ny * ra],
            ],
            c,
        );
    }

    /// Copy `src` into this canvas with its top-left at (x, y).
    pub fn blit(&mut self, src: &Canvas, x: usize, y: usize) {
        for row in 0..src.h {
            let to = (y + row) * self.w + x;
            self.px[to..to + src.w].copy_from_slice(&src.px[row * src.w..(row + 1) * src.w]);
        }
    }

    /// Premultiplied RGBA bytes.
    pub fn bytes(&self) -> Vec<u8> {
        self.px
            .iter()
            .flat_map(|p| p.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8))
            .collect()
    }
}

fn inside_poly(pts: &[[f32; 2]], x: f32, y: f32) -> bool {
    let mut inside = false;
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[j]);
        if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// A small fixed hash to 0..1, for the wobble in shapes drawn in code.
pub fn hash(mut z: u64) -> f32 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_circle_covers_about_pi_r_squared_with_soft_edges() {
        let mut c = Canvas::new(40, 40);
        c.ellipse(20.0, 20.0, 10.0, 10.0, [1.0, 0.0, 0.0, 1.0]);
        let area: f32 = c.px.iter().map(|p| p[3]).sum();
        assert!((area - std::f32::consts::PI * 100.0).abs() < 3.0, "{area}");
        assert!(c.px.iter().any(|p| p[3] > 0.0 && p[3] < 1.0));
    }
}
