//! What a quake does to the ground along the fault.
//!
//! A fault cuts the land into two blocks. On a rift's border fault the floor block keeps
//! dropping against the shoulder; each big enough quake moves it a step. The step follows the
//! quake's size (Wells and Coppersmith's average slip for normal faults: about 5 cm at
//! magnitude 5, 20 cm at 6, a metre at 7), and only quakes of 5 and up break the surface.
//!
//! The break also opens fresh cracks in the dropped block along the fault near where it
//! started. Groundwater coming down the valley from beyond the map rises through them: a quake
//! can open new springs, which dry again once the cracks seal over a few years. The land's
//! water is worked out again on the new ground each time.
//!
//! The blocks are found from the land itself, not from the template: the ground the fault
//! line cuts off from the rest, and which side stands lower.

use crate::land::grid::Grid;
use crate::land::water::kind;
use crate::land::{Land, flag};

/// Which block each cell belongs to: `-1` the dropped (lower) side, `1` the raised side, `0`
/// on the fault or where the fault does not cut the land in two.
pub fn sides(land: &Land) -> Vec<i8> {
    let g = Grid { n: land.size() };
    let n = g.n;
    let fault = |i: usize| land.has(i, flag::FAULT);
    // Blocks: cells joined side by side (not corner to corner) without crossing the fault.
    let mut block = vec![usize::MAX; g.len()];
    let mut blocks = 0;
    for start in 0..g.len() {
        if fault(start) || block[start] != usize::MAX {
            continue;
        }
        block[start] = blocks;
        let mut stack = vec![start];
        while let Some(i) = stack.pop() {
            let (x, y) = g.xy(i);
            let mut step = |j: usize| {
                if !fault(j) && block[j] == usize::MAX {
                    block[j] = blocks;
                    stack.push(j);
                }
            };
            if x > 0 {
                step(i - 1);
            }
            if x + 1 < n {
                step(i + 1);
            }
            if y > 0 {
                step(i - n);
            }
            if y + 1 < n {
                step(i + n);
            }
        }
        blocks += 1;
    }
    let mut out = vec![0i8; g.len()];
    if blocks < 2 {
        return out;
    }
    // Each block's mean height close to the fault (within three cells of it).
    let near = near_fault(land, 3);
    let mut sum = vec![(0.0f64, 0usize); blocks];
    for i in 0..g.len() {
        if block[i] != usize::MAX && near[i] {
            sum[block[i]].0 += land.height_m(i);
            sum[block[i]].1 += 1;
        }
    }
    // Only blocks that touch the fault count; tiny ones (a corner cut off) go with the
    // block they lean on, so the two big ones decide.
    let big: Vec<usize> = (0..blocks).filter(|&b| sum[b].1 >= n / 4).collect();
    if big.len() < 2 {
        return out;
    }
    let mean = |b: usize| sum[b].0 / sum[b].1 as f64;
    let low = *big
        .iter()
        .min_by(|&&a, &&b| mean(a).total_cmp(&mean(b)).then(a.cmp(&b)))
        .unwrap();
    for i in 0..g.len() {
        if block[i] != usize::MAX {
            out[i] = if block[i] == low { -1 } else { 1 };
        }
    }
    out
}

/// Cells within `r` cells (either way) of a fault cell.
fn near_fault(land: &Land, r: usize) -> Vec<bool> {
    let g = Grid { n: land.size() };
    let n = g.n;
    let mut out = vec![false; g.len()];
    for i in 0..g.len() {
        if !land.has(i, flag::FAULT) {
            continue;
        }
        let (x, y) = g.xy(i);
        for yy in y.saturating_sub(r)..(y + r + 1).min(n) {
            for xx in x.saturating_sub(r)..(x + r + 1).min(n) {
                out[yy * n + xx] = true;
            }
        }
    }
    out
}

/// How far the fault has already thrown the ground: the height between the two blocks next
/// to it, metres (0 if it does not cut the land in two).
pub fn throw_m(land: &Land) -> f64 {
    let side = sides(land);
    let near = near_fault(land, 3);
    let mean = |s: i8| {
        let (sum, k) = (0..side.len())
            .filter(|&i| side[i] == s && near[i])
            .fold((0.0, 0usize), |(a, k), i| (a + land.height_m(i), k + 1));
        if k == 0 { 0.0 } else { sum / k as f64 }
    };
    (mean(1) - mean(-1)).max(0.0)
}

/// Average slip on a normal fault for a quake of magnitude `mag`, metres (Wells and
/// Coppersmith 1994: log10 slip = 0.69 M - 4.80). Under magnitude 5 the break stays
/// underground.
pub fn slip_m(mag: f64) -> f64 {
    if mag < 5.0 {
        return 0.0;
    }
    10f64.powf(0.69 * mag - 4.80)
}

/// How long fresh cracks stay open before minerals and silt seal them, days (about three
/// years; the extra flow from springs after a quake fades over months to years).
pub const CRACKS_STAY_OPEN_DAYS: u32 = 3 * crate::weather::DAYS_PER_YEAR;

/// One day passes for the cracks: when their time is up they seal and their springs dry.
pub fn seal(land: &mut Land) {
    if land.cracks_open_days == 0 {
        return;
    }
    land.cracks_open_days -= 1;
    if land.cracks_open_days == 0 {
        for f in land.flags.iter_mut() {
            *f &= !flag::CRACKED;
        }
        land.reshaped();
    }
}

/// What one break did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slip {
    /// How far the low block dropped against the high one, cm.
    pub offset_cm: u32,
    /// Cells that carry a spring now and did not before.
    pub new_springs: u32,
}

/// A quake of magnitude `mag` starting at fault cell `at` breaks the surface (if it is big
/// enough): the low block drops four fifths of the slip and the high block rises one fifth,
/// fresh cracks open in the low block along the fault near `at`, the step strips the soil off
/// the fault, and the water is worked out again.
pub fn slip(land: &mut Land, at: usize, mag: f64) -> Option<Slip> {
    let offset_cm = (slip_m(mag) * 100.0).round() as i32;
    if offset_cm < 1 {
        return None;
    }
    let side = sides(land);
    if side.iter().all(|&s| s == 0) {
        return None;
    }
    let g = Grid { n: land.size() };
    let n = g.n;
    let down = offset_cm * 4 / 5;
    let up = offset_cm - down;
    for (i, s) in side.iter().enumerate() {
        match s {
            -1 => land.shift(i, -down),
            1 => land.shift(i, up),
            _ => {}
        }
    }
    // Along the fault, as far as the break reaches from where it started: about 40 m for
    // each half magnitude over 4.5.
    let reach = ((mag - 4.5) * 80.0 / land.config.cell_m as f64).max(1.0);
    let (ax, ay) = g.xy(at);
    let close = |i: usize| {
        let (x, y) = g.xy(i);
        let (dx, dy) = (x as f64 - ax as f64, y as f64 - ay as f64);
        dx * dx + dy * dy <= reach * reach
    };
    let springs_before: Vec<bool> = (0..g.len())
        .map(|i| land.water.is(i, kind::SPRING))
        .collect();
    let mut cracked = Vec::new();
    for i in 0..g.len() {
        if !land.has(i, flag::FAULT) || !close(i) {
            continue;
        }
        land.soil.depth[i] = land.soil.depth[i].saturating_sub(offset_cm as u16);
        let (x, y) = g.xy(i);
        let mut beside = vec![];
        if x > 0 {
            beside.push(i - 1);
        }
        if x + 1 < n {
            beside.push(i + 1);
        }
        if y > 0 {
            beside.push(i - n);
        }
        if y + 1 < n {
            beside.push(i + n);
        }
        cracked.extend(beside.into_iter().filter(|&j| side[j] == -1));
    }
    for j in cracked {
        land.flags[j] |= flag::CRACKED;
    }
    land.cracks_open_days = CRACKS_STAY_OPEN_DAYS;
    land.reshaped();
    let new_springs = (0..g.len())
        .filter(|&i| land.water.is(i, kind::SPRING) && !springs_before[i])
        .count() as u32;
    Some(Slip {
        offset_cm: offset_cm as u32,
        new_springs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::land::LandConfig;
    use we_core::prelude::Rng;

    #[test]
    fn slip_grows_with_magnitude() {
        assert_eq!(slip_m(4.9), 0.0);
        assert!((0.03..0.06).contains(&slip_m(5.0)), "{}", slip_m(5.0));
        assert!((0.15..0.3).contains(&slip_m(6.0)));
        assert!((0.8..1.4).contains(&slip_m(7.0)));
    }

    #[test]
    fn the_rift_floor_is_the_dropped_block() {
        let land = Land::generate(LandConfig::rift_floor(), &mut Rng::from_seed(2));
        let n = land.size();
        let side = sides(&land);
        // Shoulder west, floor east.
        assert_eq!(side[land.index(2, n / 2)], 1);
        assert_eq!(side[land.index(n - 3, n / 2)], -1);
        let t = throw_m(&land);
        assert!((10.0..60.0).contains(&t), "throw {t} m");
    }

    #[test]
    fn a_big_quake_drops_the_floor_and_can_open_springs() {
        let mut land = Land::generate(LandConfig::rift_floor(), &mut Rng::from_seed(2));
        let n = land.size();
        let floor = land.index(n - 3, n / 2);
        let shoulder = land.index(2, n / 2);
        let (f0, s0) = (land.elevation[floor], land.elevation[shoulder]);
        let at = (0..n * n)
            .find(|&i| land.has(i, flag::FAULT) && i / n == n / 2)
            .unwrap();
        let s = slip(&mut land, at, 6.5).expect("a magnitude 6.5 breaks the surface");
        assert!((40..80).contains(&s.offset_cm), "{s:?}");
        assert_eq!(land.elevation[floor], f0 - s.offset_cm as i32 * 4 / 5);
        assert!(land.elevation[shoulder] > s0);
        assert!(
            (0..n * n).any(|i| land.has(i, flag::CRACKED)),
            "fresh cracks"
        );
        // Groundwater from up the valley comes up through them.
        assert!(s.new_springs > 0, "{s:?}");
        let springs = |l: &Land| (0..n * n).filter(|&i| l.water.is(i, kind::SPRING)).count();
        assert!(springs(&land) > 0);
        // Years later they have sealed and the springs are gone.
        for _ in 0..CRACKS_STAY_OPEN_DAYS {
            seal(&mut land);
        }
        assert!(!(0..n * n).any(|i| land.has(i, flag::CRACKED)));
        assert_eq!(springs(&land), 0);
        assert!(slip(&mut land, at, 4.5).is_none());
    }
}
