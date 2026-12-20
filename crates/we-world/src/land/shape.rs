//! Rock and relief: lay down a rock column, lift it along a coast-upland-fault-rift template,
//! and let rivers carve it. Valleys, ridges, cliffs and basins come out of the carving; none are
//! drawn.

use we_core::rng::Rng;

use super::grid::{Grid, drain, fbm};
use super::rock::Rock;
use super::{LandConfig, Template};

pub struct Shaped {
    /// Height in metres.
    pub h: Vec<f64>,
    pub rock: Vec<Rock>,
    /// Metres of sediment laid down on top of the rock.
    pub sediment: Vec<f64>,
    pub fault: Vec<bool>,
    pub volcanic: Vec<bool>,
    pub sea: Vec<bool>,
    /// Cells where water leaves the map.
    pub outlets: Vec<usize>,
    /// Where a brook from upstream comes in, if any.
    pub inlet: Option<usize>,
    /// The rock beds under each cell, top down: the height of each bed's base, metres, and
    /// its rock. Below the last lies the basement.
    pub beds: Vec<Vec<(f64, Rock)>>,
    pub basement: Rock,
}

/// The rock column, top down, in metres of thickness at each cell, over a basement rock.
struct Column {
    /// Height of the top of the column before any lifting.
    top: Vec<f64>,
    layers: Vec<(Vec<f64>, Rock)>,
    basement: Rock,
}

impl Column {
    fn rock_at(&self, i: usize, depth: f64) -> Rock {
        let mut d = depth;
        for (t, r) in &self.layers {
            if d < t[i] {
                return *r;
            }
            d -= t[i];
        }
        self.basement
    }
}

pub fn shape(cfg: &LandConfig, rng: &mut Rng) -> Shaped {
    let n = cfg.size as usize;
    let g = Grid { n };
    let nf = n as f64;
    let cell = cfg.cell_m as f64;

    let rough = fbm(n, rng, &[(n / 6, 0.5), (n / 16, 0.3), (n / 40, 0.2)]);
    // Rock layer thicknesses scale with the relief, so a small valley still cuts through
    // several layers.
    let scale = cfg.relief_m as f64 / 1500.0
        * match cfg.template {
            Template::Valley => 2.0,
            Template::RiftCoast => 1.0,
            // A rift's lavas and ashes are thin beds: a 40 m scarp shows several of them.
            Template::RiftFloor => 4.0,
            // On the shore the beds are the same, and a few metres of rise cut through them.
            Template::RiftShore => 10.0,
            Template::NorthShore | Template::Sandbox => 10.0,
        };

    // The rock column: limestone caprock over a shale band over sandstone over granite.
    // Thicknesses vary, and the layers dip gently east.
    let thick = |lo: f64, span: f64, rng: &mut Rng| {
        fbm(n, rng, &[(n / 5, 0.8), (n / 20, 0.2)])
            .into_iter()
            .map(|v| (lo + span * v) * scale)
            .collect::<Vec<_>>()
    };
    let top: Vec<f64> = (0..g.len())
        .map(|i| (30.0 - 120.0 * (g.xy(i).0 as f64 / nf)) * scale)
        .collect();
    let mut col = match cfg.template {
        // Limestone caprock over a shale band over sandstone over granite.
        Template::Valley | Template::RiftCoast => Column {
            top,
            layers: vec![
                (thick(140.0, 200.0, rng), Rock::Limestone),
                (thick(40.0, 70.0, rng), Rock::Shale),
                (thick(150.0, 200.0, rng), Rock::Sandstone),
            ],
            basement: Rock::Granite,
        },
        // Lava flows with ash beds between them, laid on old granite as the rift opened:
        // an ash fall on top, then flow, ash, flow, ash, a thick flow.
        // Old granite and gneiss under a thin skin of slate (phyllite), as in southern Norway.
        Template::NorthShore | Template::Sandbox => Column {
            top,
            layers: vec![(thick(20.0, 60.0, rng), Rock::Shale)],
            basement: Rock::Granite,
        },
        Template::RiftFloor | Template::RiftShore => Column {
            top,
            layers: vec![
                (thick(30.0, 40.0, rng), Rock::Tuff),
                (thick(50.0, 60.0, rng), Rock::Basalt),
                (thick(25.0, 40.0, rng), Rock::Tuff),
                (thick(40.0, 60.0, rng), Rock::Basalt),
                (thick(20.0, 30.0, rng), Rock::Tuff),
                (thick(90.0, 80.0, rng), Rock::Basalt),
            ],
            basement: Rock::Granite,
        },
    };

    let relief = cfg.relief_m as f64;
    // Uplift per step, in metres, from the template.
    let lift_max = cfg.relief_m as f64 / cfg.erosion_steps as f64 * 1.6;
    let plan = match cfg.template {
        Template::Valley => valley(g, lift_max, relief, cfg.upstream_ha > 0, &rough, rng),
        Template::RiftCoast => rift_coast(g, lift_max, &rough, rng),
        Template::RiftFloor => rift_floor(g, lift_max, relief, cfg.upstream_ha > 0, &rough, rng),
        Template::RiftShore | Template::NorthShore => {
            rift_shore(g, lift_max, relief, cfg.upstream_ha > 0, &rough, rng)
        }
        Template::Sandbox => sandbox(g, cfg.upstream_ha > 0, &rough),
    };
    let Plan {
        start,
        uplift,
        fault,
        volcanic,
        sea,
        outlets,
        base,
        carries_rock,
        inlet,
    } = plan;
    // A rift's lavas were laid down before the fault broke them: the shoulder and the floor
    // carry the whole pile with them, so the scarp and the gullies cut into it show the beds.
    if matches!(
        cfg.template,
        Template::RiftFloor | Template::RiftShore | Template::NorthShore | Template::Sandbox
    ) {
        for (t, s) in col.top.iter_mut().zip(&start) {
            *t += s;
        }
    }
    // Drainage area each cell stands for: the inlet carries the land upstream of the map.
    let cell_ha = cell * cell / 10_000.0;
    let catch: Vec<f64> = (0..g.len())
        .map(|i| {
            if Some(i) == inlet {
                1.0 + cfg.upstream_ha as f64 / cell_ha
            } else {
                1.0
            }
        })
        .collect();
    // Where the top of the rock column sits now: carried up with the ground, or (for a broad
    // warp) level with the highest ground, so ridges keep the caprock and valleys cut below it.
    let column_top = |i: usize, lifted: &[f64]| {
        col.top[i] + carries_rock * lifted[i] + (1.0 - carries_rock) * relief * 0.85
    };

    // A designed map keeps its drawn shapes; the others start a little rough.
    let drawn = cfg.template == Template::Sandbox;
    let mut h: Vec<f64> = (0..g.len())
        .map(|i| {
            if drawn {
                start[i]
            } else {
                start[i] + uplift[i].signum() * 2.0 + rough[i] * 4.0
            }
        })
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
        for (&o, &b) in outlets.iter().zip(&base) {
            h[o] = b;
            lifted[o] = 0.0;
        }
        // Which rock is at the surface now: hard layers make cliffs as they are uncovered.
        for i in 0..g.len() {
            rock[i] = if volcanic[i] {
                Rock::Basalt
            } else if sediment[i] > 2.0 {
                Rock::Alluvium
            } else {
                col.rock_at(i, (column_top(i, &lifted) - h[i]).max(0.0))
            };
        }
        let d = drain(g, &h, &outlets);
        let area = d.accumulate(&catch);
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
            // Above a few thousand square metres water gathers into a channel and cuts; below
            // that, sheet wash and creep round the slope off instead (`creep`).
            if area[i] * cell * cell < CHANNEL_M2 {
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
        creep(g, &mut h, &outlets, cell);
    }

    if cfg.template == Template::NorthShore {
        scour(g, &mut h, &mut sediment, &outlets);
    }
    floodplain(g, &h, &outlets, &catch, &mut sediment, cell);
    if matches!(cfg.template, Template::NorthShore | Template::Sandbox) {
        // The ice dropped its load unevenly: thick banks of till here, thin cover there.
        let patch = fbm(g.n, rng, &[(g.n / 6, 0.7), (g.n / 12, 0.3)]);
        till(&h, &mut sediment, relief, &patch);
    }
    for i in 0..g.len() {
        rock[i] = if volcanic[i] {
            Rock::Basalt
        } else if sediment[i] > 2.0 {
            Rock::Alluvium
        } else {
            col.rock_at(i, (column_top(i, &lifted) - h[i]).max(0.0))
        };
    }
    let beds = (0..g.len())
        .map(|i| {
            let mut base = column_top(i, &lifted);
            col.layers
                .iter()
                .map(|(t, r)| {
                    base -= t[i];
                    (base, *r)
                })
                .collect()
        })
        .collect();
    Shaped {
        h,
        rock,
        sediment,
        fault,
        volcanic,
        sea,
        outlets,
        inlet,
        beds,
        basement: col.basement,
    }
}

/// The last ice sheet scraped the knolls down to bare rock and left its ground-up load, till
/// (stony clay and sand), lying in the hollows and on the lower slopes as it melted: up to a
/// couple of metres in the lows, thinning to nothing on the tops. Most of Norway's forest soil
/// is formed in it.
fn till(h: &[f64], sediment: &mut [f64], relief: f64, patch: &[f64]) {
    let lo = h.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = h.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span = (hi - lo).max(relief * 0.1);
    for (i, (s, &z)) in sediment.iter_mut().zip(h).enumerate() {
        let up = ((z - lo) / span).clamp(0.0, 1.0);
        // Below 2 m, so the rock under it still reads as the rock, not river silt.
        let till = TILL_M * (1.0 - up / 0.8).max(0.0) * ((patch[i] - 0.4) / 0.25).clamp(0.05, 1.0);
        if *s < 0.2 {
            *s += till;
        }
    }
}

/// The ice sheets of the last glaciations ground the land down hardest where the ice lay
/// thickest and moved fastest: in the broad low ground, where flow from the slopes around
/// gathered. Ice can dig below its own outlet (it flows uphill under its own weight), so it
/// hollowed the valley floors into rock basins, closed by a lip of rock that the thinning ice
/// rode over: overdeepenings, which hold most of Norway's lakes (Cook and Swift 2012,
/// Earth-Science Reviews 115:332; Kessler, Anderson and Briner 2008, Nature Geoscience 1:365,
/// on why the cut follows the troughs). Ice hundreds of metres thick does not feel a stream's
/// gully, only the broad form of the ground: its thickness over each cell is taken as how far
/// that broad form (ground smoothed over ~16 m) lies below the ice top (ground smoothed over
/// the whole map). Erosion grows with sliding speed, which grows faster than thickness, so
/// the cut goes with thickness squared, up to `SCOUR_M` under the thickest ice. It clears away
/// what loose ground lay there. Rock lips at the outlets are kept.
fn scour(g: Grid, h: &mut [f64], sediment: &mut [f64], outlets: &[usize]) {
    let n = g.n;
    let top = box_mean(g, h, n);
    let bed = box_mean(g, h, (n / 12).max(1));
    let thick: Vec<f64> = (0..g.len()).map(|i| (top[i] - bed[i]).max(0.0)).collect();
    let most = thick.iter().copied().fold(0.0, f64::max);
    if most <= 0.0 {
        return;
    }
    for i in 0..g.len() {
        if outlets.contains(&i) {
            continue;
        }
        let cut = SCOUR_M * (thick[i] / most).powi(2);
        if cut > 0.0 {
            h[i] -= cut;
            sediment[i] = 0.0;
        }
    }
}

/// The mean of `v` over the square of cells within `r` of each cell (edges clamped).
fn box_mean(g: Grid, v: &[f64], r: usize) -> Vec<f64> {
    let n = g.n;
    let r = r as isize;
    (0..g.len())
        .map(|i| {
            let (x, y) = g.xy(i);
            let (mut sum, mut k) = (0.0, 0.0);
            for yy in (y as isize - r).max(0)..=(y as isize + r).min(n as isize - 1) {
                for xx in (x as isize - r).max(0)..=(x as isize + r).min(n as isize - 1) {
                    sum += v[yy as usize * n + xx as usize];
                    k += 1.0;
                }
            }
            sum / k
        })
        .collect()
}

/// How deep the ice cut under its thickest part, metres. Small Norwegian valley lakes a few
/// hundred metres across are mostly 5 to 30 m deep.
const SCOUR_M: f64 = 15.0;

/// Till lying in the lowest ground, metres.
const TILL_M: f64 = 1.8;

/// Streams spread gravel and silt across the flat ground beside them: any cell standing only a
/// little above its nearest stream (more for bigger streams) is covered with alluvium.
fn floodplain(
    g: Grid,
    h: &[f64],
    outlets: &[usize],
    catch: &[f64],
    sediment: &mut [f64],
    cell: f64,
) {
    let d = drain(g, h, outlets);
    let area = d.accumulate(catch);
    // A stream starts where about four hectares drain to one spot.
    let start = (40_000.0 / (cell * cell)).max(8.0);
    let mut near = vec![0usize; g.len()];
    for &i in &d.order {
        let r = d.to[i];
        near[i] = if area[i] >= start || r == i {
            i
        } else {
            near[r]
        };
    }
    for i in 0..g.len() {
        let s = near[i];
        let above = h[i] - h[s];
        let reach = 1.0 + 0.6 * (area[s] * cell * cell / 1.0e6).sqrt();
        if area[s] >= start && above < reach {
            sediment[i] = sediment[i].max(2.5 + (reach - above));
        }
    }
}

/// What a template asks of the land: where it rises, where water leaves.
struct Plan {
    /// The ground before the rivers start work, in metres.
    start: Vec<f64>,
    uplift: Vec<f64>,
    fault: Vec<bool>,
    volcanic: Vec<bool>,
    sea: Vec<bool>,
    /// Cells where water leaves the map, and the height each is held at.
    outlets: Vec<usize>,
    base: Vec<f64>,
    /// How much of the lifting carries the rock layers with it (1) rather than being a broad
    /// warp the layers sit flat through (0). Decides which layer each depth exposes.
    carries_rock: f64,
    inlet: Option<usize>,
}

/// A small valley a few people can walk across in an hour: two ridges, a winding valley floor
/// tilting south, the stream leaving at the south edge, and a small fault crossing it.
/// The valley's broad shape is old (an older, bigger river cut it); the present stream and
/// its side gullies are carved into it by the erosion steps, with slow uplift keeping pace.
#[allow(clippy::needless_range_loop)]
fn valley(
    g: Grid,
    lift_max: f64,
    relief: f64,
    upstream: bool,
    rough: &[f64],
    rng: &mut Rng,
) -> Plan {
    let n = g.n;
    let nf = n as f64;
    let wob = fbm(n, rng, &[(n / 3, 0.7), (n / 8, 0.3)]);
    let axis = |y: usize| nf * (0.5 + 0.3 * (wob[y * n] - 0.5));
    // A fault line crossing the valley at a slant.
    let (fy0, fy1) = (
        nf * (0.25 + 0.5 * rng.unit_f32() as f64),
        nf * (0.25 + 0.5 * rng.unit_f32() as f64),
    );
    let fault_y = |x: usize| fy0 + (fy1 - fy0) * x as f64 / nf;
    let mut plan = Plan {
        start: vec![0.0; g.len()],
        uplift: vec![0.0; g.len()],
        fault: vec![false; g.len()],
        volcanic: vec![false; g.len()],
        sea: vec![false; g.len()],
        outlets: Vec::new(),
        base: Vec::new(),
        carries_rock: 0.0,
        inlet: upstream.then(|| axis(0).round().clamp(1.0, nf - 2.0) as usize),
    };
    for i in 0..g.len() {
        let (x, y) = g.xy(i);
        let side = ((x as f64 - axis(y)).abs() / (nf * 0.5)).min(1.0);
        let north = 1.0 - y as f64 / nf;
        let r = 0.8 + 0.4 * rough[i];
        let fy = fault_y(x);
        let block = if (y as f64) < fy { 1.08 } else { 1.0 };
        let form = block * (r * (0.04 + 0.96 * side * side.sqrt()) + 0.2 * north);
        plan.start[i] = relief * 0.8 * form;
        plan.uplift[i] = lift_max * 0.3 * form;
        plan.fault[i] = (y as f64 - fy).abs() < 0.75;
        if y == n - 1 && (x as f64 - axis(y)).abs() < nf * 0.08 {
            plan.outlets.push(i);
            plan.base.push(0.0);
        }
    }
    plan
}

/// A region tens of kilometres across: sea on the west, an upland rising to a wobbly fault, a
/// sinking rift floor beyond it, a far shoulder, and a volcano.
#[allow(clippy::needless_range_loop)]
fn rift_coast(g: Grid, lift_max: f64, rough: &[f64], rng: &mut Rng) -> Plan {
    let n = g.n;
    let nf = n as f64;
    let wob_a = fbm(n, rng, &[(n / 4, 0.7), (n / 12, 0.3)]);
    let wob_b = fbm(n, rng, &[(n / 3, 0.7), (n / 10, 0.3)]);
    let coast_x = |y: usize| nf * (0.10 + 0.10 * wob_a[y * n]);
    let fault_x = |y: usize| nf * (0.56 + 0.14 * wob_b[y * n]);
    let vy = n / 6 + rng.below((n * 2 / 3) as u32) as usize;
    let vx = if rng.below(2) == 0 {
        coast_x(vy) + (fault_x(vy) - coast_x(vy)) * 0.6
    } else {
        fault_x(vy) + (nf - fault_x(vy)) * 0.7
    };
    let vr = nf * 0.06;
    let mut plan = Plan {
        start: vec![0.0; g.len()],
        uplift: vec![0.0; g.len()],
        fault: vec![false; g.len()],
        volcanic: vec![false; g.len()],
        sea: vec![false; g.len()],
        outlets: Vec::new(),
        base: Vec::new(),
        carries_rock: 1.0,
        inlet: None,
    };
    for i in 0..g.len() {
        let (x, y) = g.xy(i);
        let (xf, cx, fx) = (x as f64, coast_x(y), fault_x(y));
        let r = 0.6 + 0.8 * rough[i];
        plan.uplift[i] = if xf < cx {
            0.0
        } else if xf < fx {
            let t = (xf - cx) / (fx - cx);
            lift_max * r * (0.08 + 0.92 * t * t.sqrt())
        } else {
            let t = (xf - fx) / (nf - fx);
            lift_max * (-0.25 + 0.75 * t * t * r)
        };
        plan.fault[i] = (xf - fx).abs() < 1.0;
        let (dx, dy) = (xf - vx, y as f64 - vy as f64);
        let d2 = (dx * dx + dy * dy) / (vr * vr);
        if d2 < 1.0 {
            plan.uplift[i] += lift_max * 0.5 * (1.0 - d2);
            plan.volcanic[i] = d2 < 0.55;
        }
        // The sea is the base level: every sea cell is an outlet, so rivers end at the coast.
        if xf < cx {
            plan.sea[i] = true;
            plan.outlets.push(i);
            plan.base.push(-(5.0 + 2.0 * (cx - xf)));
        }
    }
    plan
}

/// A stretch of a rift valley's floor at the foot of its main fault: to the west the
/// shoulder, lifted and tilted away; the fault scarp; and the floor, a block that sank and
/// tilts down toward the fault (a half-graben), so its lowest ground lies at the scarp's foot.
/// A river comes in from the north along the floor. Water leaves over a low sill at the south
/// end, so the floor holds a lake if the river brings more than the sun takes, and a salt pan
/// if it does not.
#[allow(clippy::needless_range_loop)]
fn rift_floor(
    g: Grid,
    lift_max: f64,
    relief: f64,
    upstream: bool,
    rough: &[f64],
    rng: &mut Rng,
) -> Plan {
    let n = g.n;
    let nf = n as f64;
    let wob = fbm(n, rng, &[(n / 3, 0.7), (n / 10, 0.3)]);
    let fault_x = |y: usize| nf * (0.28 + 0.10 * (wob[y * n] - 0.5));
    let river_x = nf * (0.55 + 0.2 * rng.unit_f32() as f64);
    let mut plan = Plan {
        start: vec![0.0; g.len()],
        uplift: vec![0.0; g.len()],
        fault: vec![false; g.len()],
        volcanic: vec![false; g.len()],
        sea: vec![false; g.len()],
        outlets: Vec::new(),
        base: Vec::new(),
        carries_rock: 1.0,
        inlet: upstream.then(|| river_x.round() as usize),
    };
    for i in 0..g.len() {
        let (x, y) = g.xy(i);
        let xf = x as f64;
        let fx = fault_x(y);
        let r = 0.85 + 0.3 * rough[i];
        let form = if xf < fx {
            // The shoulder: highest at the fault, falling gently away west.
            1.0 - 0.35 * (fx - xf) / fx
        } else {
            // The floor: lowest at the fault's foot, rising slowly east and a little north.
            0.06 + 0.16 * (xf - fx) / (nf - fx) + 0.04 * (1.0 - y as f64 / nf)
        };
        plan.start[i] = relief * form * r;
        plan.uplift[i] = if xf < fx {
            lift_max * 0.25 * form * r
        } else {
            // The floor keeps sinking, fastest against the fault, so its hollow stays open.
            -lift_max * 0.05 * (1.0 - (xf - fx) / (nf - fx)).powi(2)
        };
        plan.fault[i] = (xf - fx).abs() < 1.0;
        if y == n - 1 && (xf - river_x).abs() < nf * 0.04 {
            plan.outlets.push(i);
            // The sill: a little above the floor's lowest ground.
            plan.base.push(relief * 0.04);
        }
    }
    plan
}

/// A small lake shore (the rift floor's, far from the fault, or a northern one): the floor
/// still tilts down toward the lake, which fills one low corner, with low swells of the lava
/// and ash beds between. A brook comes in from the north and runs down to the lake; water
/// leaves over a low sill on the south edge. No fault crosses it.
#[allow(clippy::needless_range_loop)]
fn rift_shore(
    g: Grid,
    lift_max: f64,
    relief: f64,
    upstream: bool,
    rough: &[f64],
    rng: &mut Rng,
) -> Plan {
    let n = g.n;
    let nf = n as f64;
    // Low swells of the beds, a few cells to a third of the map across.
    let swell = fbm(n, rng, &[(n / 3, 0.6), (n / 7, 0.4)]);
    // Which way the lake lies: the south-west or the south-east corner.
    let west = rng.unit_f32() < 0.5;
    let inlet_x = nf * (0.35 + 0.3 * rng.unit_f32() as f64);
    let lake_x = if west { 0.0 } else { nf - 1.0 };
    let lake_y = nf - 1.0;
    let mut plan = Plan {
        start: vec![0.0; g.len()],
        uplift: vec![0.0; g.len()],
        fault: vec![false; g.len()],
        volcanic: vec![false; g.len()],
        sea: vec![false; g.len()],
        outlets: Vec::new(),
        base: Vec::new(),
        carries_rock: 1.0,
        inlet: upstream.then(|| inlet_x.round() as usize),
    };
    for i in 0..g.len() {
        let (x, y) = g.xy(i);
        let (xf, yf) = (x as f64, y as f64);
        // Distance from the lake's corner, 0 there and 1 across the map.
        let d = ((xf - lake_x).hypot(yf - lake_y) / (nf * 1.2)).min(1.0);
        let r = 0.85 + 0.3 * rough[i];
        let form = (0.9 * d.sqrt() + 0.3 * swell[i]) * r;
        plan.start[i] = relief * form;
        // The floor still sinks a little, fastest by the lake, so its hollow stays open.
        plan.uplift[i] = lift_max * 0.3 * (d - 0.4);
        // The sill: on the south edge, a third of the way from the lake corner.
        let sill_x = if west { nf * 0.35 } else { nf * 0.65 };
        if y == n - 1 && (xf - sill_x).abs() < 1.0 {
            plan.outlets.push(i);
            plan.base.push(relief * 0.35);
        }
    }
    plan
}

/// Where the designed sandbox's lake spills out, metres: the lake's level.
const SANDBOX_LAKE_M: f64 = 2.0;

/// A rounded knoll: `h` metres at (cx, cy), falling smoothly to nothing `rx` and `ry` away
/// (map units 0..1).
fn knoll(u: f64, v: f64, (cx, cy): (f64, f64), (rx, ry): (f64, f64), h: f64) -> f64 {
    let d = ((u - cx) / rx).hypot((v - cy) / ry);
    if d >= 1.0 {
        0.0
    } else {
        let t = 1.0 - d;
        h * t * t * (3.0 - 2.0 * t)
    }
}

/// Distance from (u, v) to the polyline `path` (map units).
fn to_path(u: f64, v: f64, path: &[(f64, f64)]) -> f64 {
    let mut best = f64::INFINITY;
    for w in path.windows(2) {
        let ((ax, ay), (bx, by)) = (w[0], w[1]);
        let (dx, dy) = (bx - ax, by - ay);
        let t = (((u - ax) * dx + (v - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        best = best.min((u - ax - t * dx).hypot(v - ay - t * dy));
    }
    best
}

/// Blend `h` toward `to` by weight `w` (0..1).
fn toward(h: f64, to: f64, w: f64) -> f64 {
    h + (to - h) * w.clamp(0.0, 1.0)
}

/// The designed sandbox: see [`Template::Sandbox`]. North is up (v = 0), east right (u = 1).
/// Heights are drawn from a few shapes; the erosion steps then cut the brook's bed and the
/// gullies, and fill the hollows a little, as for any other land.
#[allow(clippy::needless_range_loop)]
fn sandbox(g: Grid, upstream: bool, rough: &[f64]) -> Plan {
    let n = g.n;
    let nf = (n - 1) as f64;
    let lake = SANDBOX_LAKE_M;
    // The brook: in at the north edge, down a ravine between the knolls, across the meadow,
    // into the lake's north-west bay.
    let brook = [
        (0.30, 0.0),
        (0.31, 0.12),
        (0.35, 0.26),
        (0.38, 0.40),
        (0.44, 0.52),
        (0.52, 0.60),
        (0.58, 0.66),
    ];
    // The outlet: out of the lake's east end over a rock lip to the map's east edge.
    let outlet_path = [(0.86, 0.74), (0.94, 0.77), (1.0, 0.78)];
    let mut plan = Plan {
        start: vec![0.0; g.len()],
        uplift: vec![0.0; g.len()],
        fault: vec![false; g.len()],
        volcanic: vec![false; g.len()],
        sea: vec![false; g.len()],
        outlets: Vec::new(),
        base: Vec::new(),
        carries_rock: 1.0,
        inlet: upstream.then(|| (0.30 * nf).round() as usize),
    };
    for i in 0..g.len() {
        let (x, y) = g.xy(i);
        let (u, v) = (x as f64 / nf, y as f64 / nf);
        // The lake: an oval in the south-east, deepest in its middle.
        let dl = ((u - 0.68) / 0.25).hypot((v - 0.72) / 0.18);
        // The west shore shelves gently (the beach); the rest drops faster.
        let beachy = knoll(u, v, (0.44, 0.78), (0.12, 0.10), 1.0);
        let mut h = if dl < 1.0 {
            let deep = 7.0 * (1.0 - beachy * 0.8);
            lake - 0.3 - deep * (1.0 - dl * dl)
        } else {
            // Ground rises away from the lake, slowly at the beach.
            let rise = (dl - 1.0).min(2.5) / 2.5;
            lake + 0.4 + (9.0 - 7.5 * beachy) * rise * rise.sqrt()
        };
        // The meadow: a broad, nearly flat terrace where the brook comes out of the ravine,
        // just above the lake: its ground stays wet, too wet for trees.
        let meadow = knoll(u, v, (0.42, 0.53), (0.16, 0.11), 1.0);
        h = toward(h, lake + 0.6 - 0.8 * (u - 0.42), meadow * 1.6);
        // The settlement shelf: a dry bench above the meadow's west side, sunny and flat.
        let shelf = knoll(u, v, (0.24, 0.50), (0.09, 0.08), 1.0);
        h = toward(h, lake + 3.5, shelf * 1.8);
        // The bog: a broad flat in the south-west sloping gently down to the beach, too flat
        // to drain well but with no rim to hold a pond.
        let bog = knoll(u, v, (0.25, 0.78), (0.19, 0.11), 1.0);
        h = toward(h, lake + 0.5 + 0.6 * (0.40 - u).max(0.0), bog * 1.8);
        // Granite knolls, scraped round by the ice. The big one in the north-west has a crag
        // on its south-east face; a long ridge holds the east side; a low rocky point
        // stands out into the lake from the south shore.
        h += knoll(u, v, (0.12, 0.20), (0.20, 0.20), 18.0);
        h += knoll(u, v, (0.58, 0.14), (0.16, 0.13), 14.0);
        h += knoll(u, v, (0.90, 0.36), (0.14, 0.30), 15.0);
        h += knoll(u, v, (0.66, 0.97), (0.10, 0.10), 6.0);
        // The crag: a step down the north-west knoll's south-east face.
        let crag = knoll(u, v, (0.22, 0.27), (0.10, 0.06), 1.0);
        h += 6.0 * crag * crag;
        // The island.
        let isle = knoll(u, v, (0.80, 0.70), (0.045, 0.04), 1.0);
        if isle > 0.0 {
            h = h.max(lake - 3.0 + 5.5 * isle.sqrt());
        }
        // The brook's ravine and bed: deep between the knolls, shallow over the meadow.
        let db = to_path(u, v, &brook);
        let cut = if v < 0.32 { 3.0 } else { 1.0 };
        h -= cut * (-(db / 0.03).powi(2)).exp();
        // The outlet channel over the rock lip.
        let dout = to_path(u, v, &outlet_path);
        h = toward(h, lake - 0.2, (-(dout / 0.025).powi(2)).exp() * 1.5);
        // A tarn: a small rock basin the ice left on top of the north-west knoll.
        h -= 2.5 * knoll(u, v, (0.10, 0.16), (0.06, 0.05), 1.0);
        // Small unevenness, so water on the flats finds its own way.
        h += 1.0 * (rough[i] - 0.5);
        plan.start[i] = h;
        if x == n - 1 && (v - 0.78).abs() < 0.6 / nf {
            plan.outlets.push(i);
            plan.base.push(lake - 0.3);
        }
    }
    plan
}

/// One pass of thermal erosion, all cells read before any is written.
/// Drainage area, square metres, where water starts to gather into a channel that cuts down.
const CHANNEL_M2: f64 = 2_000.0;

/// Soil creep: slopes round off as the ground slowly moves from high to low (linear diffusion,
/// rate over the cell width squared). Matters at a few metres a cell; vanishes at 20 m and up.
fn creep(g: Grid, h: &mut [f64], outlets: &[usize], cell: f64) {
    let k = (2.4 / (cell * cell)).min(0.2);
    if k < 0.001 {
        return;
    }
    let n = g.n;
    let mut next = h.to_vec();
    for i in 0..g.len() {
        let (x, y) = g.xy(i);
        let mut sum = 0.0;
        for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
            let (nx, ny) = (x as i32 + dx, y as i32 + dy);
            if nx >= 0 && ny >= 0 && (nx as usize) < n && (ny as usize) < n {
                sum += h[ny as usize * n + nx as usize] - h[i];
            }
        }
        next[i] = h[i] + k * sum;
    }
    for &o in outlets {
        next[o] = h[o];
    }
    h.copy_from_slice(&next);
}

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
