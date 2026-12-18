//! Water on and under the land: what the rain leaves after evaporation, how it splits between
//! running off and soaking in, the streams it gathers into month by month, the groundwater that
//! comes back up as springs where it meets rock it cannot pass, ponds in hollows, and marsh
//! where the ground stays wet.
//!
//! Worked out once from the rock, relief and climate. Same rule as the rest of the land:
//! `+ - * / sqrt` only, fixed order, integers stored.

use super::Land;
use super::grid::{Drainage, Grid, drain};
use super::rock::Rock;
use we_core::hash::StateHasher;

/// What water a cell holds. Bit flags.
pub mod kind {
    /// A stream runs here.
    pub const STREAM: u8 = 1 << 0;
    /// The stream stops in the dry months.
    pub const SEASONAL: u8 = 1 << 1;
    /// Standing water in a hollow.
    pub const POND: u8 = 1 << 2;
    /// Water with no way out: a salt lake, or the salt flat around it.
    pub const SALT: u8 = 1 << 3;
    /// Groundwater comes up here.
    pub const SPRING: u8 = 1 << 4;
    /// Waterlogged ground: reeds, sedge, peat.
    pub const MARSH: u8 = 1 << 5;
}

/// Share of the groundwater coming from beyond the map that one fresh crack brings up.
const CRACK_SHARE: f64 = 0.02;

/// Seconds in an average month.
const MONTH_S: f64 = 30.4375 * 86_400.0;

/// The water of the land, per cell.
#[derive(Clone, Debug, Default)]
pub struct Water {
    /// Mean flow through the cell in each month, litres per second.
    pub flow: Vec<[u32; 12]>,
    /// Groundwater coming up at the cell, millilitres per second, year-round.
    pub spring: Vec<u32>,
    /// Depth of standing water, cm.
    pub depth: Vec<u16>,
    /// How high water stands over the cell's ground in each month, cm: a pond's standing depth,
    /// or, in a stream or pond, the flow depth (about 30 cm x flow in m3/s ^ 0.4, Leopold and Maddock's
    /// at-a-station rule, from 2 L/s up), whichever is more. Views draw the water's surface at
    /// ground + this, so still water lies level and ground above it stands out as islands.
    pub level: Vec<[u16; 12]>,
    /// Depth down to the water table, cm (0 where the ground is wet at the surface).
    pub table: Vec<u16>,
    /// Height above the nearest stream downhill, cm: how high a flood must rise to reach it.
    pub rise: Vec<u16>,
    /// [`kind`] flags.
    pub kind: Vec<u8>,
}

impl Water {
    pub fn is(&self, i: usize, k: u8) -> bool {
        self.kind[i] & k != 0
    }

    /// Mean flow over the year, litres per second.
    pub fn mean_flow(&self, i: usize) -> u32 {
        self.flow[i].iter().sum::<u32>() / 12
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        for i in 0..self.kind.len() {
            for f in self.flow[i] {
                h.u32(f);
            }
            h.u32(self.spring[i]);
            h.write(&self.depth[i].to_le_bytes());
            for l in self.level[i] {
                h.write(&l.to_le_bytes());
            }
            h.write(&self.table[i].to_le_bytes());
            h.write(&self.rise[i].to_le_bytes());
            h.write(&[self.kind[i]]);
        }
    }
}

/// Share of a month's rain that evaporation and plants take back (Turc-Pike: actual
/// evaporation is `P / sqrt(1 + (P / PET)^2)`, so it never exceeds either rain or demand).
fn evaporated(p: f64, pet: f64) -> f64 {
    if p <= 0.0 {
        return 0.0;
    }
    if pet <= 0.0 {
        return 0.0;
    }
    let r = p / pet;
    p / (1.0 + r * r).sqrt()
}

/// Potential evaporation for each month, mm: the year's total shared out by warmth.
fn month_pet(land: &Land, i: usize) -> [f64; 12] {
    let c = &land.climate;
    let mut w = [0.0; 12];
    let mut sum = 0.0;
    for (m, v) in w.iter_mut().enumerate() {
        *v = (c.month_temp(i, m).max(0) as f64) / 10.0 + 3.0;
        sum += *v;
    }
    let pet = c.pet[i] as f64;
    w.map(|v| pet * v / sum)
}

/// How easily water soaks into the surface: the rock's, or the alluvium's where sediment is
/// deep enough to matter.
fn soak(land: &Land, i: usize) -> f64 {
    let rock = land.rock[i].permeability();
    let cover = (land.sediment[i] as f64 / 100.0).min(1.0);
    rock + (Rock::Alluvium.permeability() - rock) * cover
}

/// Height above the nearest stream cell downhill, metres, and which cell that is.
fn above_stream(d: &Drainage, h: &[f64], stream: &[bool]) -> (Vec<f64>, Vec<usize>) {
    let mut near = vec![0usize; h.len()];
    for &i in &d.order {
        let r = d.to[i];
        near[i] = if stream[i] || r == i { i } else { near[r] };
    }
    let above = (0..h.len()).map(|i| (h[i] - h[near[i]]).max(0.0)).collect();
    (above, near)
}

/// Work out the water of `land` (rock, relief and climate must be done).
pub fn water(land: &Land) -> Water {
    let g = Grid { n: land.size };
    let cell = land.config.cell_m as f64;
    let litres_per_mm = cell * cell; // 1 mm over a cell, in litres
    let h: Vec<f64> = (0..g.len()).map(|i| land.height_m(i)).collect();
    let d = drain(g, &h, &land.outlets());

    // 1. What each cell sheds each month, and what soaks down to groundwater over the year.
    let mut quick = vec![[0.0f64; 12]; g.len()];
    let mut recharge = vec![0.0f64; g.len()];
    for i in 0..g.len() {
        if land.is_sea(i) {
            continue;
        }
        let pet = month_pet(land, i);
        let f = soak(land, i);
        for (m, q) in quick[i].iter_mut().enumerate() {
            let p = land.climate.month_rain(i, m) as f64;
            let surplus = p - evaporated(p, pet[m]);
            *q = surplus * (1.0 - f) * litres_per_mm / MONTH_S;
            recharge[i] += surplus * f * litres_per_mm / (12.0 * MONTH_S);
        }
    }

    // The brook from upstream: the land above the map behaves like the inlet cell, many times
    // over. Its runoff comes in month by month and its groundwater as the brook's base flow.
    let catch = land.catchment();
    let mut inflow_base = vec![0.0f64; g.len()];
    for i in 0..g.len() {
        if catch[i] > 1.0 {
            let k = catch[i] - 1.0;
            for q in quick[i].iter_mut() {
                *q *= 1.0 + k;
            }
            inflow_base[i] = recharge[i] * k;
        }
    }

    // 2. Groundwater follows the slope through rock that lets it pass. Where it runs into
    //    rock that does not (or a fault), it comes up as a spring. Where it reaches a stream it
    //    feeds it from below. Upstream first.
    let channel_start = (40_000.0 / (cell * cell)).max(8.0);
    let area = d.accumulate(&catch);
    let channel: Vec<bool> = (0..g.len()).map(|i| area[i] >= channel_start).collect();
    let fault = |i: usize| land.has(i, super::flag::FAULT);
    let mut ground = recharge.clone();
    // Groundwater from beyond the map comes down the valley's floor. Fresh cracks a quake
    // opened tap it: each takes a share and brings it up as a spring, at most half of it all
    // between them; the rest still reaches the brook where it comes in.
    let cracks: Vec<usize> = (0..g.len())
        .filter(|&i| land.has(i, super::flag::CRACKED) && !land.is_sea(i))
        .collect();
    let mut spring = vec![0.0f64; g.len()];
    if !cracks.is_empty() {
        let regional: f64 = inflow_base.iter().sum();
        let tapped = (regional * CRACK_SHARE * cracks.len() as f64).min(regional * 0.5);
        for &c in &cracks {
            spring[c] += tapped / cracks.len() as f64;
        }
        if regional > 0.0 {
            for b in inflow_base.iter_mut() {
                *b *= 1.0 - tapped / regional;
            }
        }
    }
    let mut emerge: Vec<f64> = (0..g.len()).map(|i| inflow_base[i] + spring[i]).collect();
    for &i in d.order.iter().rev() {
        let r = d.to[i];
        let carried = ground[i];
        if r == i {
            emerge[i] += carried;
            continue;
        }
        let blocked = land.rock[i].aquifer() && !land.rock[r].aquifer();
        if blocked || (fault(r) && !fault(i)) {
            spring[r] += carried;
            emerge[r] += carried;
        } else if channel[r] {
            emerge[r] += carried;
        } else {
            ground[r] += carried;
        }
    }

    // 3. Everything that runs off or comes up, gathered downstream, as a yearly mean first.
    let local: Vec<f64> = (0..g.len())
        .map(|i| quick[i].iter().sum::<f64>() / 12.0 + emerge[i])
        .collect();
    let annual = d.accumulate(&local);

    // 4. Ponds: hollows the drainage had to fill. Water rises in a hollow until what its
    //    surface loses to evaporation matches what flows in. If that happens below the brim,
    //    nothing flows out and the water turns salty; the ground it floods in wet years is a
    //    salt flat. What evaporates is taken out of the flow at the hollow's spill point.
    let lake: Vec<f64> = (0..g.len()).map(|i| d.filled[i] - h[i]).collect();
    let net_loss = |i: usize| {
        let net = land.climate.pet[i] as f64 - land.climate.rain[i] as f64;
        net.max(0.0) * litres_per_mm / (12.0 * MONTH_S)
    };
    let mut kind = vec![0u8; g.len()];
    let mut depth = vec![0u16; g.len()];
    let mut taken = vec![0.0f64; g.len()];
    let mut seen = vec![false; g.len()];
    for start in 0..g.len() {
        if seen[start] || lake[start] < 0.2 || land.is_sea(start) {
            continue;
        }
        let mut cells = vec![start];
        seen[start] = true;
        let mut k = 0;
        while k < cells.len() {
            let i = cells[k];
            k += 1;
            for (j, _) in g.around(i) {
                if !seen[j] && lake[j] >= 0.2 && !land.is_sea(j) {
                    seen[j] = true;
                    cells.push(j);
                }
            }
        }
        let spill = cells
            .iter()
            .copied()
            .max_by(|&a, &b| annual[a].total_cmp(&annual[b]).then(b.cmp(&a)))
            .unwrap_or(start);
        let inflow = annual[spill];
        // Fill from the bottom up until evaporation matches the inflow.
        cells.sort_by(|&a, &b| h[a].total_cmp(&h[b]).then(a.cmp(&b)));
        let mut loss = 0.0;
        let mut wet = 0;
        for &i in &cells {
            if loss + net_loss(i) > inflow {
                break;
            }
            loss += net_loss(i);
            wet += 1;
        }
        let brim = wet == cells.len();
        let level = if brim {
            d.filled[cells[0]]
        } else if wet > 0 {
            h[cells[wet - 1]]
        } else {
            h[cells[0]]
        };
        for (n, &i) in cells.iter().enumerate() {
            let dep = level - h[i];
            if n < wet && dep >= 0.2 {
                kind[i] |= kind::POND;
                depth[i] = (dep * 100.0).round().min(u16::MAX as f64) as u16;
            }
            if !brim && (n < wet || h[i] < level + 1.0) {
                kind[i] |= kind::SALT;
            }
        }
        taken[spill] = loss.min(inflow);
    }

    // 5. Streams month by month, less what the ponds give back to the air.
    let mut flow = vec![[0u32; 12]; g.len()];
    let mut mean = vec![0.0f64; g.len()];
    for m in 0..12 {
        let local: Vec<f64> = (0..g.len())
            .map(|i| quick[i][m] + emerge[i] - taken[i])
            .collect();
        let acc = d.accumulate(&local);
        for i in 0..g.len() {
            let f = acc[i].max(0.0);
            flow[i][m] = f.round() as u32;
            mean[i] += f / 12.0;
        }
    }
    for i in 0..g.len() {
        if land.is_sea(i) {
            continue;
        }
        // Across the flat floor of a filled hollow water spreads in sheets, not a channel.
        if channel[i] && mean[i] >= 1.0 && lake[i] < 0.05 && kind[i] & kind::POND == 0 {
            kind[i] |= kind::STREAM;
            let low = flow[i].iter().copied().min().unwrap_or(0) as f64;
            if low < 0.1 * mean[i] || low < 0.5 {
                kind[i] |= kind::SEASONAL;
            }
        }
        if spring[i] >= 0.05 {
            kind[i] |= kind::SPRING;
        }
    }

    // 6. The water table, and marsh where it sits at the surface on flat ground.
    let stream: Vec<bool> = (0..g.len()).map(|i| kind[i] & kind::STREAM != 0).collect();
    let (above, _) = above_stream(&d, &h, &stream);
    let mut table = vec![0u16; g.len()];
    for i in 0..g.len() {
        if land.is_sea(i) || kind[i] & (kind::STREAM | kind::POND | kind::SPRING) != 0 {
            continue;
        }
        // Water tables follow the ground but flatter: deep under ridges, shallow by streams,
        // deeper in rock that drains quickly.
        let soak_depth = 0.3 + soak(land, i);
        let wet_from_below = (ground[i] + recharge[i] * 4.0) / (cell * 0.002);
        let m = (above[i] * soak_depth - wet_from_below).max(0.0);
        table[i] = (m * 100.0).round().min(u16::MAX as f64) as u16;
    }
    for i in 0..g.len() {
        if land.is_sea(i) || kind[i] & (kind::STREAM | kind::POND) != 0 {
            continue;
        }
        let near_spring =
            kind[i] & kind::SPRING != 0 || g.around(i).any(|(j, _)| kind[j] & kind::SPRING != 0);
        let flat = land.slope(i) < 0.03;
        let dry = land.climate.aridity(i) < 350;
        if flat && !dry && (table[i] < 30 || (near_spring && table[i] < 100)) {
            kind[i] |= kind::MARSH;
            table[i] = 0;
        }
    }

    let level = (0..g.len())
        .map(|i| {
            std::array::from_fn(|m| {
                let channel = kind[i] & (kind::STREAM | kind::POND) != 0;
                let stream = if channel {
                    crate::cell::stream_depth_cm(flow[i][m])
                } else {
                    0.0
                };
                (stream.round() as u16).max(depth[i])
            })
        })
        .collect();
    Water {
        flow,
        level,
        spring: spring
            .iter()
            .map(|&s| (s * 1000.0).round() as u32)
            .collect(),
        depth,
        table,
        rise: above
            .iter()
            .map(|&a| (a * 100.0).round().min(u16::MAX as f64) as u16)
            .collect(),
        kind,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::land::{LandConfig, flag};
    use we_core::prelude::Rng;

    fn valley() -> Land {
        let cfg = LandConfig {
            size: 64,
            erosion_steps: 60,
            ..LandConfig::default()
        };
        Land::generate(cfg, &mut Rng::from_seed(5))
    }

    #[test]
    fn water_stands_in_streams_and_ponds_only() {
        let land = valley();
        let w = &land.water;
        let mut streams = 0;
        for i in 0..w.kind.len() {
            for m in 0..12 {
                if w.level[i][m] > 0 {
                    assert!(
                        w.is(i, kind::STREAM | kind::POND),
                        "water standing on dry ground at {i}"
                    );
                }
                assert!(w.level[i][m] >= w.depth[i], "a pond keeps its depth");
            }
            if w.is(i, kind::STREAM) && w.level[i].iter().any(|&l| l > 0) {
                streams += 1;
            }
        }
        assert!(streams > 0, "streams carry water");
    }

    #[test]
    fn evaporation_never_exceeds_rain_or_demand() {
        for (p, pet) in [(10.0, 200.0), (200.0, 10.0), (80.0, 80.0), (0.0, 50.0)] {
            let e = evaporated(p, pet);
            assert!(e <= p + 1e-9 && e <= pet + 1e-9, "{p} {pet} {e}");
        }
    }

    #[test]
    fn the_valley_stream_leaves_by_the_outlet() {
        let land = valley();
        let w = &land.water;
        let out: u32 = (0..land.flags.len())
            .filter(|&i| land.has(i, flag::OUTLET))
            .map(|i| w.mean_flow(i))
            .sum();
        assert!(out > 0, "no water leaves the valley");
        assert!(
            (0..land.flags.len()).any(|i| land.has(i, flag::OUTLET) && w.is(i, kind::STREAM)),
            "no stream reaches the outlet"
        );
    }

    #[test]
    fn flow_only_grows_downstream_apart_from_rounding() {
        let land = valley();
        let g = Grid { n: land.size };
        let h: Vec<f64> = (0..g.len()).map(|i| land.height_m(i)).collect();
        let d = drain(g, &h, &land.outlets());
        for i in 0..g.len() {
            let r = d.to[i];
            if r != i {
                for m in 0..12 {
                    assert!(land.water.flow[r][m] + 1 >= land.water.flow[i][m]);
                }
            }
        }
    }
}
