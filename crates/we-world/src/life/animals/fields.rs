//! Life too small and too many to follow one by one, kept as an amount per cell: the algae in
//! the water, the fish that live on them, and the termites under the ground. Each grows toward
//! what its cell can hold, spreads only to cells next to it (or in from beyond the edge where
//! the water or the ground runs on), and is eaten by the animals that live on it.
//!
//! - **Algae** bloom in any standing or running water, more in salt and soda water (the
//!   blue-green blooms of the rift's soda lakes, Vareschi 1982: tens of g/m²), up to about
//!   100 g/L of salt; past twice that nothing lives. They grow fast in warmth and light and
//!   vanish with the water.
//! - **Fish** (tilapia) live in water 30 cm deep or more and no saltier than 40 g/L, feeding on
//!   algae: a productive tropical pond holds about 300 kg a hectare and doubles its fish in a
//!   few months. They come only along water: down a stream from beyond the edge, or from the
//!   next pool. When a pool dries or turns too salty they die stranded.
//! - **Termites** (Macrotermes) build in deep, well-drained soil that is neither sand nor heavy
//!   clay, and never under standing water; floods drown colonies. New colonies start from the
//!   flying swarms of neighbouring ones, or from beyond the edge. In the dry months they take
//!   a share of the dead grass, which is food other grazers cannot use, and eat the dead wood.
//!   Jackals and baboons dig them out.
//! - **Termite mounds**: a big colony lives under one low, wide mound, 10-20 m across, and
//!   forages tens of metres around it. Colonies hold their ground against each other, so the
//!   mounds stand evenly spaced (Pringle et al. 2010, Mpala, Kenya). What the termites eat
//!   around a mound, they carry home: its nitrogen ends up in the mound's soil, which grows
//!   richer than the ground around it (Pringle found 70% more nitrogen on mounds), and the
//!   plants on it greener. The mounds are where the ground best suits colonies; they last
//!   longer than any world's run, so they are placed once, when the land is settled.
//!
//! Same rules as the rest: fixed order, one seeded stream, only `+ - * /`.

use crate::land::Land;
use crate::land::grid::Grid;
use crate::land::water::kind as water;
use crate::life::plants::{Mouth, PLANT_N, Plants, WOOD_N};
use crate::weather::{DAYS_PER_YEAR, Weather};
use we_core::prelude::*;

/// Most algae a square metre of water holds, kg of dry matter: fresh water, and the richest
/// salt or soda water.
const ALGAE_FRESH: f32 = 0.005;
const ALGAE_SODA: f32 = 0.05;
/// Algae grow this much a day at their best, share of what there is.
const ALGAE_GROWS: f32 = 0.4;
/// Most fish a square metre holds when fed, kg.
const FISH_MOST: f32 = 0.03;
/// Fish grow this much a day at their best (doubling in about four months).
const FISH_GROWS: f32 = 0.006;
/// Share of a cell's fish that swims into each neighbouring water with fewer, a day.
const FISH_SWIM: f32 = 0.02;
/// Fish carried in by a stream from beyond the edge, kg per m² a day.
const FISH_INFLOW: f32 = 0.0003;
/// Water fish need: at least this deep, cm, and no saltier, tenths of g/L.
pub const FISH_DEPTH_CM: u16 = 30;
const FISH_SALT: u16 = 400;
/// Termite colonies grow this much a day toward what the ground holds.
const TERMITES_GROW: f32 = 0.002;
/// Share of the dead grass on a cell a full cover of colonies takes in a dry day.
const TERMITES_EAT: f64 = 0.001;
/// Share of the dead wood on a cell a full cover of colonies eats in a year. Wood near active
/// mounds lost 26% a year in Uganda against 12.6% away from them (Lake Mburo, 2019), and
/// termites did two thirds of the work (Bunney et al. 2024): with the rot's 4%, colonies at
/// their best take about 17%, and at half that, as away from a mound, about 8%.
pub const TERMITES_EAT_WOOD_PER_YEAR: f64 = 0.17;
/// A mound's radius, m: Macrotermes mounds at Mpala are 10-20 m across (Pringle et al. 2010).
const MOUND_RADIUS_M: f32 = 7.5;
/// How far apart neighbouring mounds stand at least, m: colonies keep each other off, so mounds
/// are spread more evenly than chance below 100 m (Pringle et al. 2010).
const MOUND_SPACING_M: f32 = 60.0;
/// How far a colony forages from its mound, m.
const FORAGE_M: f32 = 50.0;
/// Least the ground must suit colonies (all year) to hold a mound.
const MOUND_GROUND: f32 = 0.5;

/// The fields, one value per cell.
#[derive(Resource, Clone, Debug, Default)]
pub struct Fields {
    /// Algae in the water, kg of dry matter per m².
    pub algae: Vec<f32>,
    /// Fish, kg per m².
    pub fish: Vec<f32>,
    /// Termite colonies, 0 (none) to 1 (as many as the ground holds at its best).
    pub termites: Vec<f32>,
    /// The cells under each termite mound (its centre first).
    pub mounds: Vec<Vec<u32>>,
    /// For each cell, the mound whose termites forage it ([`NO_MOUND`] if none reach).
    pub home: Vec<u32>,
    /// Fish that died stranded today, kg.
    pub stranded_kg: f32,
}

impl Fields {
    pub fn new(cells: usize) -> Self {
        Self {
            algae: vec![0.0; cells],
            fish: vec![0.0; cells],
            termites: vec![0.0; cells],
            mounds: Vec::new(),
            home: vec![NO_MOUND; cells],
            stranded_kg: 0.0,
        }
    }

    /// The fields as a long-settled land has them: colonies wherever the ground suits them,
    /// fish in every water that never dries or turns too salty.
    pub fn settled(land: &Land) -> Self {
        let n = land.size() * land.size();
        let mut f = Self::new(n);
        for i in 0..n {
            f.termites[i] = (0..12)
                .map(|m| termite_ground(land, i, m))
                .fold(1.0, f32::min)
                * 0.8;
            let always = !land.is_sea(i)
                && (0..12).all(|m| {
                    land.water.level[i][m] >= FISH_DEPTH_CM
                        && land.water.salinity[i][m] <= FISH_SALT
                });
            if always {
                f.fish[i] = FISH_MOST * 0.3;
            }
        }
        f.raise_mounds(land);
        f
    }

    /// Raise the termite mounds where the ground best suits colonies, each at least
    /// [`MOUND_SPACING_M`] from the next, and mark the ground each one forages.
    pub fn raise_mounds(&mut self, land: &Land) {
        let n = land.size();
        let cell_m = land.config.cell_m as f32;
        let suits = |i: usize| {
            (0..12)
                .map(|m| termite_ground(land, i, m))
                .fold(1.0, f32::min)
        };
        // Best ground first; among equals, in an order fixed by the cell (no dice: the mounds
        // are as old as the land).
        let mut spots: Vec<(f32, u64, usize)> = (0..n * n)
            .map(|i| (suits(i), mix(i as u64), i))
            .filter(|s| s.0 >= MOUND_GROUND)
            .collect();
        spots.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let d2 = |a: usize, b: usize| {
            let (dx, dy) = (
                (a % n) as f32 - (b % n) as f32,
                (a / n) as f32 - (b / n) as f32,
            );
            (dx * dx + dy * dy) * cell_m * cell_m
        };
        let mut centres: Vec<usize> = Vec::new();
        for (_, _, i) in spots {
            if centres
                .iter()
                .all(|&c| d2(c, i) >= MOUND_SPACING_M * MOUND_SPACING_M)
            {
                centres.push(i);
            }
        }
        self.mounds = centres
            .iter()
            .map(|&c| {
                let mut cells = vec![c as u32];
                let r = (MOUND_RADIUS_M / cell_m).ceil() as i64;
                let (cx, cy) = ((c % n) as i64, (c / n) as i64);
                for y in (cy - r).max(0)..=(cy + r).min(n as i64 - 1) {
                    for x in (cx - r).max(0)..=(cx + r).min(n as i64 - 1) {
                        let j = y as usize * n + x as usize;
                        if j != c && d2(c, j) <= MOUND_RADIUS_M * MOUND_RADIUS_M {
                            cells.push(j as u32);
                        }
                    }
                }
                cells
            })
            .collect();
        for (i, home) in self.home.iter_mut().enumerate() {
            *home = centres
                .iter()
                .enumerate()
                .map(|(k, &c)| (d2(c, i), k))
                .filter(|&(d, _)| d <= FORAGE_M * FORAGE_M)
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map_or(NO_MOUND, |(_, k)| k as u32);
        }
    }

    /// Whether cell `i` lies under a termite mound.
    pub fn on_mound(&self, i: usize) -> bool {
        let h = self.home[i];
        h != NO_MOUND && self.mounds[h as usize].contains(&(i as u32))
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        for v in self.algae.iter().chain(&self.fish).chain(&self.termites) {
            h.f32(*v);
        }
    }

    /// Fish in the water on the land, kg.
    pub fn fish_kg(&self, cell_m2: f32) -> f32 {
        self.fish.iter().sum::<f32>() * cell_m2
    }
}

/// Algae beyond what any fresh water holds, kg per m²: the bloom of salt and soda water that
/// flamingos filter.
pub fn bloom(algae: f32) -> f32 {
    (algae - ALGAE_FRESH).max(0.0)
}

/// Most algae a m² of this water holds, by its salt (tenths of g/L).
pub fn algae_most(salt: u16) -> f32 {
    let g = salt as f32 / 10.0;
    if g < 5.0 {
        ALGAE_FRESH
    } else if g < 20.0 {
        ALGAE_FRESH + (ALGAE_SODA - ALGAE_FRESH) * (g - 5.0) / 15.0
    } else if g <= 100.0 {
        ALGAE_SODA
    } else if g < 200.0 {
        ALGAE_SODA * (200.0 - g) / 100.0
    } else {
        0.0
    }
}

/// Whether fish can live on cell `i` in month `m`.
pub fn fish_can_live(land: &Land, weather: &Weather, i: usize, m: usize) -> bool {
    !land.is_sea(i)
        && land.water.level[i][m] >= FISH_DEPTH_CM
        && land.water.salinity[i][m] <= FISH_SALT
        && weather.ice.get(i).is_none_or(|&c| c < 20)
}

/// How well the ground suits termite colonies, 0..1.
pub fn termite_ground(land: &Land, i: usize, m: usize) -> f32 {
    if land.is_sea(i)
        || land.water.level[i][m] > 0
        || land.water.is(i, water::MARSH | water::SALT)
        || land.slope(i) > 0.5
    {
        return 0.0;
    }
    let s = &land.soil;
    let deep = (s.depth[i] as f32 / 100.0).min(1.0);
    // Best with a fifth to a half clay: sand will not hold a mound, heavy clay drowns.
    let clay = s.clay[i] as f32;
    let fit = if clay < 10.0 {
        clay / 10.0
    } else if clay <= 50.0 {
        1.0
    } else {
        ((80.0 - clay) / 30.0).max(0.0)
    };
    deep * fit * (1.0 - s.salt[i] as f32 / 255.0)
}

/// No mound forages this cell.
pub const NO_MOUND: u32 = u32::MAX;

/// A fixed shuffle of a number (splitmix64), for an order that looks random but uses no dice.
fn mix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Nitrogen the termites are carrying home, g: per mound, and per cell for colonies no mound
/// reaches (they leave it where they ate).
pub struct Carried {
    mound: Vec<f64>,
}

impl Carried {
    pub fn new(f: &Fields) -> Self {
        Self {
            mound: vec![0.0; f.mounds.len()],
        }
    }

    /// The termites of cell `i` ate `g_m2` grams of nitrogen per m² there.
    fn add(&mut self, f: &Fields, p: &mut Plants, i: usize, g_m2: f64, cell_m2: f64) {
        match f.home[i] {
            NO_MOUND => p.enrich(i, g_m2),
            h => self.mound[h as usize] += g_m2 * cell_m2,
        }
    }

    /// Lay what was carried home into each mound's soil.
    pub fn unload(self, f: &Fields, p: &mut Plants, cell_m2: f64) {
        for (g, cells) in self.mound.into_iter().zip(&f.mounds) {
            if g > 0.0 {
                let g_m2 = g / (cells.len() as f64 * cell_m2);
                for &j in cells {
                    p.enrich(j as usize, g_m2);
                }
            }
        }
    }
}

/// Termites at `t` eat `days` days' worth of the dead wood on cell `i`, and carry what it held
/// home.
pub fn eat_wood(
    f: &Fields,
    t: f32,
    p: &mut Plants,
    i: usize,
    days: u32,
    cell_m2: f64,
    carried: &mut Carried,
) {
    if t > 0.0 && p.wood[i] > 0.0 {
        let share = TERMITES_EAT_WOOD_PER_YEAR * t as f64 * days as f64 / DAYS_PER_YEAR as f64;
        let kg = p.take_wood(i, share, 0.0);
        carried.add(f, p, i, kg * 1000.0 * WOOD_N, cell_m2);
    }
}

/// A month of the termites' feeding as the settled land has it (no growth, swarms or floods):
/// dead wood all month, dead grass when it stands dry, carried home to the mounds.
pub fn termites_month(f: &Fields, p: &mut Plants, cell_m2: f64, days: u32) {
    let mut carried = Carried::new(f);
    for (i, &t) in f.termites.iter().enumerate() {
        if t <= 0.0 {
            continue;
        }
        eat_wood(f, t, p, i, days, cell_m2, &mut carried);
        let dry = p.dry[i] as f64 / 255.0;
        if dry > 0.5 {
            let share = (TERMITES_EAT * t as f64 * dry * days as f64).min(1.0);
            let kg = p.food(i, Mouth::Graze, 0.0).kg_m2 * share;
            p.eat(i, Mouth::Graze, 0.0, share);
            carried.add(f, p, i, kg * 1000.0 * PLANT_N, cell_m2);
        }
    }
    carried.unload(f, p, cell_m2);
}

/// One day of the fields. Returns the cells whose plants the termites ate.
pub fn day(
    f: &mut Fields,
    land: &Land,
    weather: &Weather,
    p: &mut Plants,
    m: usize,
    rng: &mut Rng,
) -> Vec<usize> {
    let n = land.size();
    let g = Grid { n };
    let warm = ((weather.temperature as f32 / 10.0 - 10.0) / 20.0).clamp(0.0, 1.0);
    let light = 1.0 - weather.cloud.min(1000) as f32 / 2000.0;
    let edge = |i: usize| {
        let (x, y) = (i % n, i / n);
        x == 0 || y == 0 || x == n - 1 || y == n - 1
    };

    // Algae.
    for i in 0..n * n {
        let a = &mut f.algae[i];
        if land.is_sea(i) || land.water.level[i][m] == 0 {
            *a = 0.0;
            continue;
        }
        let most = algae_most(land.water.salinity[i][m]);
        if most <= 0.0 {
            *a = 0.0;
            continue;
        }
        // Algae drift in on the wind and with birds: any water soon has a little.
        if *a <= 0.0 {
            *a = most * 0.02;
        }
        *a += ALGAE_GROWS * warm * light * *a * (1.0 - *a / most);
        *a = a.clamp(0.0, most);
    }

    // Fish: grow, swim, strand.
    f.stranded_kg = 0.0;
    let cell_m2 = (land.config.cell_m * land.config.cell_m) as f32;
    let live: Vec<bool> = (0..n * n)
        .map(|i| fish_can_live(land, weather, i, m))
        .collect();
    let mut next = f.fish.clone();
    for i in 0..n * n {
        if !live[i] {
            if f.fish[i] > 0.0 {
                f.stranded_kg += f.fish[i] * cell_m2;
                next[i] = 0.0;
            }
            continue;
        }
        let fed = (f.algae[i] / ALGAE_FRESH).min(1.0);
        let most = FISH_MOST * fed.max(0.1);
        let fish = f.fish[i];
        next[i] += FISH_GROWS * warm * fish * (1.0 - fish / most);
        for (j, _) in g.around(i) {
            if live[j] && f.fish[j] < fish {
                let swim = fish * FISH_SWIM;
                next[i] -= swim;
                next[j] += swim;
            }
        }
        // Down a stream from beyond the edge.
        if edge(i) && land.water.is(i, water::STREAM) {
            next[i] = (next[i] + FISH_INFLOW).min(most.max(next[i]));
        }
    }
    for v in next.iter_mut() {
        *v = v.max(0.0);
    }
    f.fish = next;

    // Termites: grow toward what the ground holds, start from neighbours' swarms, drown in
    // floods, eat dead grass in the dry and dead wood all year, and carry it home.
    let mut eaten = Vec::new();
    let cell_m2 = (land.config.cell_m as f64).powi(2);
    let mut carried = Carried::new(f);
    for i in 0..n * n {
        let ground = termite_ground(land, i, m);
        let t = f.termites[i];
        if ground <= 0.0 {
            f.termites[i] = 0.0;
            continue;
        }
        if weather.flood.get(i).is_some_and(|&c| c > 20) {
            f.termites[i] = t * 0.5;
            continue;
        }
        if t <= 0.0 {
            let near = g.around(i).any(|(j, _)| f.termites[j] >= 0.3);
            let odds = if near {
                200
            } else if edge(i) {
                2000
            } else {
                0
            };
            if odds > 0 && rng.below(odds) == 0 {
                f.termites[i] = 0.01;
            }
            continue;
        }
        f.termites[i] = (t + TERMITES_GROW * t * (1.0 - t / ground)).min(ground);
        eat_wood(f, f.termites[i], p, i, 1, cell_m2, &mut carried);
        let dry = p.dry[i] as f64 / 255.0;
        if dry > 0.5 {
            let share = TERMITES_EAT * t as f64 * dry;
            let kg = p.food(i, Mouth::Graze, 0.0).kg_m2 * share;
            p.eat(i, Mouth::Graze, 0.0, share);
            carried.add(f, p, i, kg * 1000.0 * PLANT_N, cell_m2);
            eaten.push(i);
        }
    }
    carried.unload(f, p, cell_m2);
    eaten
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soda_water_holds_the_most_algae_and_brine_none() {
        assert!(algae_most(300) > algae_most(10) * 5.0);
        assert_eq!(algae_most(2500), 0.0);
    }
}
