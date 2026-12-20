//! The ground of a recorded day as two textures the soft view's shader paints from: its colour,
//! and its height, water depth and snow, both at a few texels per cell so slopes and shores come
//! out smooth instead of in 4 m squares.

use we_scene::{Day, Scene, water_class};

use crate::mesh;

/// Texels per cell side.
pub const PER_CELL: usize = 4;

/// The ground, `side` texels a side, `texel_m` metres each, row 0 on the north edge.
pub struct Ground {
    pub side: usize,
    pub texel_m: f32,
    /// Colour, sRGB bytes, and in alpha how much of the ground the canopy shades.
    pub colour: Vec<[u8; 4]>,
    /// Height (m), water depth (m, below zero on dry land: how far above the water), snow
    /// (0..1), how wet the ground is (0..1, marsh and bog).
    pub field: Vec<[f32; 4]>,
}

/// Catmull-Rom through four values.
fn cubic(p: [f32; 4], t: f32) -> f32 {
    let (t2, t3) = (t * t, t * t * t);
    0.5 * (2.0 * p[1]
        + (-p[0] + p[2]) * t
        + (2.0 * p[0] - 5.0 * p[1] + 4.0 * p[2] - p[3]) * t2
        + (-p[0] + 3.0 * p[1] - 3.0 * p[2] + p[3]) * t3)
}

/// Sample a per-cell value at texel centre (tx, ty): smooth (`cubic`) or straight between cell
/// centres.
fn sample(n: usize, at: impl Fn(usize) -> f32, tx: usize, ty: usize, smooth: bool) -> f32 {
    let f = |t: usize| (t as f32 + 0.5) / PER_CELL as f32 - 0.5;
    let (fx, fy) = (f(tx), f(ty));
    let (cx, cy) = (fx.floor() as i64, fy.floor() as i64);
    let (u, v) = (fx - cx as f32, fy - cy as f32);
    let get = |c: i64, r: i64| {
        let c = c.clamp(0, n as i64 - 1) as usize;
        let r = r.clamp(0, n as i64 - 1) as usize;
        at(r * n + c)
    };
    if smooth {
        let row = |r: i64| {
            cubic(
                [get(cx - 1, r), get(cx, r), get(cx + 1, r), get(cx + 2, r)],
                u,
            )
        };
        cubic([row(cy - 1), row(cy), row(cy + 1), row(cy + 2)], v)
    } else {
        let a = get(cx, cy) + (get(cx + 1, cy) - get(cx, cy)) * u;
        let b = get(cx, cy + 1) + (get(cx + 1, cy + 1) - get(cx, cy + 1)) * u;
        a + (b - a) * v
    }
}

impl Ground {
    pub fn new(scene: &Scene, day: &Day) -> Self {
        let n = scene.size;
        let cells = n * n;
        let month = day.month as usize % 12;
        let frame = scene.frame(day);
        let snow: Vec<u8> = day.snow.iter().collect();
        let raw = mesh::day_colours(scene, day, &frame, &snow);
        // Soften each cell's colour with its neighbours' so the ground blends, not tiles.
        let colours: Vec<[f32; 3]> = (0..cells)
            .map(|i| {
                let (r, c) = ((i / n) as i64, (i % n) as i64);
                let mut sum = [0f32; 3];
                let mut wsum = 0.0;
                for dr in -1..=1i64 {
                    for dc in -1..=1i64 {
                        let (rr, cc) = (r + dr, c + dc);
                        if rr < 0 || cc < 0 || rr >= n as i64 || cc >= n as i64 {
                            continue;
                        }
                        let wgt = if dr == 0 && dc == 0 {
                            4.0
                        } else if dr == 0 || dc == 0 {
                            2.0
                        } else {
                            1.0
                        };
                        let j = rr as usize * n + cc as usize;
                        (0..3).for_each(|k| sum[k] += raw[j][k] * wgt);
                        wsum += wgt;
                    }
                }
                sum.map(|v| v / wsum)
            })
            .collect();
        let water = |i: usize| frame[i * 4 + 1] >= water_class::OPEN && scene.level[i][month] > 0;
        // The water's surface on wet cells, and on dry ones next to them the highest
        // neighbouring surface, so a shore falls where the ground rises out of the water.
        let surface: Vec<f32> = (0..cells)
            .map(|i| {
                if water(i) {
                    return scene.height[i] + scene.level[i][month] as f32 / 100.0;
                }
                let (r, c) = ((i / n) as i64, (i % n) as i64);
                let mut best = f32::MIN;
                for dr in -1..=1 {
                    for dc in -1..=1 {
                        let (rr, cc) = (r + dr, c + dc);
                        if rr < 0 || cc < 0 || rr >= n as i64 || cc >= n as i64 {
                            continue;
                        }
                        let j = rr as usize * n + cc as usize;
                        if water(j) {
                            best = best.max(scene.height[j] + scene.level[j][month] as f32 / 100.0);
                        }
                    }
                }
                if best > f32::MIN {
                    // Never above this cell's own ground by more than the water could reach.
                    best.min(scene.height[i] + 0.3)
                } else {
                    scene.height[i] - 3.0
                }
            })
            .collect();
        let canopy = mesh::canopy_cover(scene, day);
        let marsh: Vec<f32> = (0..cells)
            .map(|i| {
                let w = frame[i * 4 + 1];
                let peat = scene.soil[i] == we_world::land::soil::SoilKind::Peat as u8;
                if (water_class::MARSH..water_class::SALT).contains(&w) || peat {
                    1.0
                } else if scene.wet[i] {
                    0.4
                } else {
                    0.0
                }
            })
            .collect();

        let side = n * PER_CELL;
        let mut colour = vec![[0u8; 4]; side * side];
        let mut field = vec![[0f32; 4]; side * side];
        for ty in 0..side {
            for tx in 0..side {
                let k = ty * side + tx;
                let h_smooth = sample(n, |i| scene.height[i], tx, ty, true);
                let h_lin = sample(n, |i| scene.height[i], tx, ty, false);
                let surf = sample(n, |i| surface[i], tx, ty, false);
                let rgb: [f32; 3] =
                    std::array::from_fn(|ch| sample(n, |i| colours[i][ch], tx, ty, false));
                let shade = sample(n, |i| canopy[i], tx, ty, false);
                let s = sample(n, |i| snow[i] as f32 / 255.0, tx, ty, false);
                let wet = sample(n, |i| marsh[i], tx, ty, false);
                colour[k] = [
                    rgb[0].round().clamp(0.0, 255.0) as u8,
                    rgb[1].round().clamp(0.0, 255.0) as u8,
                    rgb[2].round().clamp(0.0, 255.0) as u8,
                    (shade * 255.0).round().clamp(0.0, 255.0) as u8,
                ];
                field[k] = [
                    h_smooth,
                    surf - h_lin,
                    s.clamp(0.0, 1.0),
                    wet.clamp(0.0, 1.0),
                ];
            }
        }
        Self {
            side,
            texel_m: scene.cell_m as f32 / PER_CELL as f32,
            colour,
            field,
        }
    }

    /// Ground height anywhere, metres from the north-west corner, read from the texels.
    pub fn height_at(&self, x: f32, z: f32) -> f32 {
        let fx = (x / self.texel_m - 0.5).clamp(0.0, (self.side - 1) as f32);
        let fz = (z / self.texel_m - 0.5).clamp(0.0, (self.side - 1) as f32);
        let (c, r) = (fx as usize, fz as usize);
        let (c1, r1) = ((c + 1).min(self.side - 1), (r + 1).min(self.side - 1));
        let (u, v) = (fx - c as f32, fz - r as f32);
        let h = |r: usize, c: usize| self.field[r * self.side + c][0];
        let a = h(r, c) + (h(r, c1) - h(r, c)) * u;
        let b = h(r1, c) + (h(r1, c1) - h(r1, c)) * u;
        a + (b - a) * v
    }

    /// Water depth anywhere (below zero on dry land).
    pub fn depth_at(&self, x: f32, z: f32) -> f32 {
        let c = ((x / self.texel_m) as usize).min(self.side - 1);
        let r = ((z / self.texel_m) as usize).min(self.side - 1);
        self.field[r * self.side + c][1]
    }
}
