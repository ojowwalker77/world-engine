//! Rock and relief: lay down a rock column, lift it along a coast-upland-fault-rift template,
//! and let rivers carve it. Valleys, ridges, cliffs and basins come out of the carving; none are
//! drawn.

use we_core::rng::Rng;

use super::LandConfig;
use super::grid::{Grid, drain, fbm};
use super::rock::Rock;

pub struct Shaped {
    /// Height in metres.
    pub h: Vec<f64>,
    pub rock: Vec<Rock>,
    /// Metres of sediment laid down on top of the rock.
    pub sediment: Vec<f64>,
    pub fault: Vec<bool>,
    pub volcanic: Vec<bool>,
    pub sea: Vec<bool>,
}

/// The rock column, top down, in metres of thickness at each cell.
struct Column {
    /// Height of the top of the column before any lifting.
    top: Vec<f64>,
    limestone: Vec<f64>,
    shale: Vec<f64>,
    sandstone: Vec<f64>,
}

impl Column {
    fn rock_at(&self, i: usize, depth: f64) -> Rock {
        let mut d = depth;
        for (t, r) in [
            (self.limestone[i], Rock::Limestone),
            (self.shale[i], Rock::Shale),
            (self.sandstone[i], Rock::Sandstone),
        ] {
            if d < t {
                return r;
            }
            d -= t;
        }
        Rock::Granite
    }
}

pub fn shape(cfg: &LandConfig, rng: &mut Rng) -> Shaped {
    let n = cfg.size as usize;
    let g = Grid { n };
    let nf = n as f64;
    let cell = cfg.cell_m as f64;

    // Wobbly lines down the map (north to south): the coast and the main fault.
    let wob_a = fbm(n, rng, &[(n / 4, 0.7), (n / 12, 0.3)]);
    let wob_b = fbm(n, rng, &[(n / 3, 0.7), (n / 10, 0.3)]);
    let rough = fbm(n, rng, &[(n / 6, 0.5), (n / 16, 0.3), (n / 40, 0.2)]);
    let coast_x = |y: usize| nf * (0.10 + 0.10 * wob_a[y * n]);
    let fault_x = |y: usize| nf * (0.56 + 0.14 * wob_b[y * n]);

    // The rock column: limestone caprock over a shale band over sandstone over granite.
    // Thicknesses vary, and the layers dip gently east.
    let thick = |lo: f64, span: f64, rng: &mut Rng| {
        fbm(n, rng, &[(n / 5, 0.8), (n / 20, 0.2)])
            .into_iter()
            .map(|v| lo + span * v)
            .collect::<Vec<_>>()
    };
    let limestone = thick(140.0, 200.0, rng);
    let shale = thick(40.0, 70.0, rng);
    let sandstone = thick(150.0, 200.0, rng);
    let top: Vec<f64> = (0..g.len())
        .map(|i| 30.0 - 120.0 * (g.xy(i).0 as f64 / nf))
        .collect();
    let col = Column {
        top,
        limestone,
        shale,
        sandstone,
    };

    // A volcano somewhere on the upland or the far rift shoulder.
    let vy = n / 6 + rng.below((n * 2 / 3) as u32) as usize;
    let vx = if rng.below(2) == 0 {
        (coast_x(vy) + (fault_x(vy) - coast_x(vy)) * 0.6) as usize
    } else {
        (fault_x(vy) + (nf - fault_x(vy)) * 0.7) as usize
    };
    let vr = nf * 0.06;

    // Uplift per step, in metres. Sea floor sinks, the upland rises toward the fault, the rift
    // floor sinks, the far shoulder rises again: the Rift Coast.
    let lift_max = cfg.relief_m as f64 / cfg.erosion_steps as f64 * 1.6;
    let mut uplift = vec![0.0; g.len()];
    let mut fault = vec![false; g.len()];
    let mut volcanic = vec![false; g.len()];
    for i in 0..g.len() {
        let (x, y) = g.xy(i);
        let (xf, cx, fx) = (x as f64, coast_x(y), fault_x(y));
        let r = 0.6 + 0.8 * rough[i];
        uplift[i] = if xf < cx {
            0.0
        } else if xf < fx {
            let t = (xf - cx) / (fx - cx);
            lift_max * r * (0.08 + 0.92 * t * t.sqrt())
        } else {
            let t = (xf - fx) / (nf - fx);
            lift_max * (-0.25 + 0.75 * t * t * r)
        };
        fault[i] = (xf - fx).abs() < 1.0;
        let (dx, dy) = (xf - vx as f64, y as f64 - vy as f64);
        let d2 = (dx * dx + dy * dy) / (vr * vr);
        if d2 < 1.0 {
            uplift[i] += lift_max * 0.5 * (1.0 - d2);
            volcanic[i] = d2 < 0.55;
        }
    }

    // The sea is the base level: every sea cell is an outlet, so rivers end at the coast.
    let sea: Vec<bool> = (0..g.len())
        .map(|i| (g.xy(i).0 as f64) < coast_x(g.xy(i).1))
        .collect();
    let outlets: Vec<usize> = (0..g.len()).filter(|&i| sea[i]).collect();
    let mut h: Vec<f64> = (0..g.len())
        .map(|i| uplift[i].signum() * 2.0 + rough[i] * 4.0)
        .collect();
    let mut lifted = vec![0.0; g.len()];
    let mut sediment = vec![0.0; g.len()];
    let mut rock = vec![Rock::Limestone; g.len()];
    let k0 = cfg.erodibility;

    for step in 0..cfg.erosion_steps {
        for i in 0..g.len() {
            h[i] += uplift[i];
            lifted[i] += uplift[i];
        }
        for &o in &outlets {
            let depth = 5.0 + 2.0 * (coast_x(g.xy(o).1) - g.xy(o).0 as f64);
            h[o] = -depth;
            lifted[o] = 0.0;
        }
        // Which rock is at the surface now: hard layers make cliffs as they are uncovered.
        for i in 0..g.len() {
            rock[i] = if volcanic[i] {
                Rock::Basalt
            } else if sediment[i] > 2.0 {
                Rock::Alluvium
            } else {
                col.rock_at(i, (col.top[i] + lifted[i] - h[i]).max(0.0))
            };
        }
        let d = drain(g, &h, &outlets);
        let area = d.accumulate(&vec![1.0; g.len()]);
        // Hollows slowly fill with what the rivers bring.
        for i in 0..g.len() {
            let depth = d.filled[i] - h[i];
            if depth > 0.01 {
                let add = depth * 0.008;
                h[i] += add;
                sediment[i] += add;
            }
        }
        // Rivers cut down: implicit stream power (Braun and Willett 2013), receivers first.
        for &i in &d.order {
            let r = d.to[i];
            if r == i || h[i] <= h[r] {
                continue;
            }
            let k = k0 * rock[i].erodibility();
            let f = k * area[i].sqrt() / (d.dist[i] * cell);
            let new = (h[i] + f * h[r]) / (1.0 + f);
            let cut = h[i] - new;
            h[i] = new;
            sediment[i] = (sediment[i] - cut).max(0.0);
        }
        // Slopes steeper than the rock holds slump downhill.
        if step % 2 == 0 {
            slump(g, &mut h, &rock, &mut sediment, cell);
        }
    }

    for i in 0..g.len() {
        rock[i] = if volcanic[i] {
            Rock::Basalt
        } else if sediment[i] > 2.0 {
            Rock::Alluvium
        } else {
            col.rock_at(i, (col.top[i] + lifted[i] - h[i]).max(0.0))
        };
    }
    Shaped {
        h,
        rock,
        sediment,
        fault,
        volcanic,
        sea,
    }
}

/// One pass of thermal erosion, all cells read before any is written.
fn slump(g: Grid, h: &mut [f64], rock: &[Rock], sediment: &mut [f64], cell: f64) {
    let mut delta = vec![0.0; g.len()];
    for i in 0..g.len() {
        let talus = rock[i].talus();
        for (j, d) in g.around(i) {
            let excess = (h[i] - h[j]) - talus * d * cell;
            if excess > 0.0 {
                let m = excess * 0.1;
                delta[i] -= m;
                delta[j] += m;
            }
        }
    }
    for i in 0..g.len() {
        h[i] += delta[i];
        if delta[i] > 0.0 {
            sediment[i] += delta[i];
        }
    }
}
