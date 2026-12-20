//! What a brain is told: the one place that turns what an animal can sense into the numbers
//! its brain reads ([`brain::INPUTS`]). The training arena and the world both fill a brain's
//! senses here, so a brain trained in one lives by the same senses in the other.
//!
//! Only what the animal itself could know: the nearest others it can see (behind cover, over a
//! rise or below the grass they are not seen), meat lying in sight for a meat-eater, food at
//! its feet and around it above the snow, water in sight, the slope ahead and the cover around,
//! its own body, the light and warmth of the hour, the snow and the time of year.

use super::body::Locomotion;
use super::brain::{self, BODY, DAY, GROUND, INPUTS, KIND, NEIGHBOURS, PER_NEIGHBOUR, SEASON};
use super::senses;
use super::{Animal, Doing, Traits, drinkable, forage_kg_m2, heat_load, snow_depth_m};
use crate::land::Land;
use crate::life::plants::{FULL, Layer, Plants};
use crate::weather::Weather;
use std::cell::RefCell;
use std::collections::HashMap;

/// How many of the nearest others an animal looks for in one choice.
const LOOKS: usize = 2 * NEIGHBOURS;

/// How close it must stand to meat to eat it, m.
pub const EAT_M: f32 = 4.0;

/// Another animal as a brain may see it.
#[derive(Clone, Copy, Debug)]
pub struct Other<'a> {
    pub a: &'a Animal,
    /// Lying down: shows a third of its height.
    pub lying: bool,
}

/// Meat lying on the ground.
#[derive(Clone, Copy, Debug)]
pub struct Meat {
    pub x: f32,
    pub y: f32,
    pub kg: f32,
}

/// Food found on cells this hour, kept so that many animals sensing the same cells over many
/// steps work it out once: per cell, by reach, (grass, leaves) kg per m². A cell is forgotten
/// when something eats there ([`FoodSeen::eaten`]), so what is read is always what stands.
#[derive(Default)]
pub struct FoodSeen(RefCell<HashMap<usize, Vec<Seen>>>);

/// Food seen on a cell for one reach: the reach's bits, and (grass, leaves) kg per m².
type Seen = (u64, (f64, f64));

impl FoodSeen {
    /// Something ate on cell `i`.
    pub fn eaten(&self, i: usize) {
        self.0.borrow_mut().remove(&i);
    }

    fn get(&self, p: &Plants, i: usize, reach_m: f64) -> (f64, f64) {
        let key = reach_m.to_bits();
        let mut m = self.0.borrow_mut();
        let at = m.entry(i).or_default();
        if let Some(&(_, v)) = at.iter().find(|(k, _)| *k == key) {
            return v;
        }
        let v = forage_kg_m2(p, i, reach_m);
        at.push((key, v));
        v
    }
}

/// The place and hour an animal senses in.
pub struct Around<'a> {
    pub land: &'a Land,
    pub plants: &'a Plants,
    pub weather: &'a Weather,
    /// Per cell, the nearest cell with water to drink ([`nearest_water`]).
    pub nearest_water: &'a [usize],
    /// 0 = January.
    pub month: usize,
    /// Share of the month gone, 0..1.
    pub month_share: f32,
    pub hour: u32,
    /// Air temperature, °C.
    pub temp: f32,
    /// Food already worked out this hour, if kept.
    pub food: Option<&'a FoodSeen>,
}

impl Around<'_> {
    fn cell(&self, x: f32, y: f32) -> usize {
        let n = self.land.size();
        let c = self.land.config.cell_m as f32;
        let cx = ((x.max(0.0) / c) as usize).min(n - 1);
        let cy = ((y.max(0.0) / c) as usize).min(n - 1);
        cy * n + cx
    }

    fn snow_m(&self, i: usize) -> f32 {
        self.weather.snow.get(i).map_or(0.0, |&mm| snow_depth_m(mm))
    }

    /// Food on a cell for this animal as a number about 0..1: plants it can reach above the
    /// snow (grass under deep snow is out of reach, as in [`super::feed`]).
    fn food_at(&self, i: usize, t: &Traits) -> f32 {
        if t.plant_share() <= 0.0 {
            return 0.0;
        }
        let (graze, browse) = match self.food {
            Some(f) => f.get(self.plants, i, t.reach_m),
            None => forage_kg_m2(self.plants, i, t.reach_m),
        };
        let open = (1.0 - self.snow_m(i) as f64 / super::SNOW_HIDES_GRASS_M).clamp(0.0, 1.0);
        brain::squash(((graze * open + browse) / 0.2) as f32)
    }
}

/// Share of a step from `from` to `to`, 0..=1, an animal walks before ground it cannot stand on
/// (`blocked`) stops it: it stops at the water's edge or the foot of a cliff instead of
/// not moving at all, and never crosses what it cannot stand on in one long stride.
pub fn stride(
    from: (f32, f32),
    to: (f32, f32),
    cell_m: f32,
    blocked: impl Fn(f32, f32) -> bool,
) -> f32 {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let d = (dx * dx + dy * dy).sqrt();
    let n = (d / (cell_m * 0.5)).ceil().max(1.0) as u32;
    for k in 1..=n {
        let f = k as f32 / n as f32;
        if blocked(from.0 + dx * f, from.1 + dy * f) {
            return (k - 1) as f32 / n as f32;
        }
    }
    1.0
}

/// Water to drink on cell `i` or one touching it, in month `m`.
pub fn by_water(land: &Land, i: usize, m: usize) -> bool {
    let n = land.size();
    let (x, y) = ((i % n) as i64, (i / n) as i64);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (cx, cy) = (x + dx, y + dy);
            if cx >= 0
                && cy >= 0
                && (cx as usize) < n
                && (cy as usize) < n
                && drinkable(land, cy as usize * n + cx as usize, m)
            {
                return true;
            }
        }
    }
    false
}

/// For every cell, the nearest cell (straight line) with water to drink in month `m`, or
/// `usize::MAX` if there is none.
pub fn nearest_water(land: &Land, m: usize) -> Vec<usize> {
    let n = land.size();
    let found: Vec<usize> = (0..n * n).filter(|&i| drinkable(land, i, m)).collect();
    (0..n * n)
        .map(|i| {
            let (x, y) = ((i % n) as i64, (i / n) as i64);
            found
                .iter()
                .copied()
                .min_by_key(|&j| {
                    let (dx, dy) = ((j % n) as i64 - x, (j / n) as i64 - y);
                    (dx * dx + dy * dy, j)
                })
                .unwrap_or(usize::MAX)
        })
        .collect()
}

/// Turn a map offset into the animal's own frame: (ahead, to the right).
pub fn frame(facing: (f32, f32), dx: f32, dy: f32) -> (f32, f32) {
    (
        dx * facing.0 + dy * facing.1,
        -dx * facing.1 + dy * facing.0,
    )
}

fn dist(a: &Animal, b: &Animal) -> f32 {
    ((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)).sqrt()
}

/// Fill the senses `me`'s brain reads. `others` are the living animals around (`me` among
/// them or not: it is left out by id), `meat` what lies on the ground.
pub fn encode(
    input: &mut [f32; INPUTS],
    at: &Around,
    me: &Animal,
    legs: &Locomotion,
    others: &[Other],
    meat: &[Meat],
) {
    input.fill(0.0);
    let t = me.traits();
    let land = at.land;
    let cell_m = land.config.cell_m as f32;
    let n = land.size();
    let facing = me.dir;
    let share = me.mass_share();
    let light = senses::daylight(at.hour);
    let eye = senses::profile_m(me.species, share, Doing::Walking) * 1.15;
    let sight = t.sight_m as f32
        * (light + (1.0 - light) * t.night_sight as f32)
        * (1.0 - 0.5 * at.weather.haze.min(1000) as f32 / 1000.0);
    let view =
        |bx: f32, by: f32, tall: f32| senses::view(land, at.plants, me.x, me.y, eye, bx, by, tall);

    // Others it can see, nearest first, of any kind: candidates in range by distance, then
    // line of sight checked in that order until enough are seen.
    let mut near: Vec<(f32, usize)> = others
        .iter()
        .enumerate()
        .filter(|(_, o)| o.a.id != me.id)
        .map(|(j, o)| (dist(me, o.a), j))
        .filter(|&(d, _)| d <= sight)
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut seen: Vec<(f32, usize)> = Vec::with_capacity(NEIGHBOURS);
    // It looks at no more than the nearest few: what is hidden behind them goes unnoticed.
    for (d, j) in near.into_iter().take(LOOKS) {
        if seen.len() == NEIGHBOURS {
            break;
        }
        let o = &others[j];
        let doing = if o.lying {
            Doing::Resting
        } else {
            Doing::Walking
        };
        let tall = senses::profile_m(o.a.species, o.a.mass_share(), doing);
        if view(o.a.x, o.a.y, tall) >= 0.3 {
            seen.push((d, j));
        }
    }
    for (slot, &(d, j)) in seen.iter().enumerate() {
        let o = others[j].a;
        let v = &mut input[slot * PER_NEIGHBOUR..(slot + 1) * PER_NEIGHBOUR];
        let (ahead, right) = frame(facing, o.x - me.x, o.y - me.y);
        let dd = d.max(0.01);
        let (h_ahead, h_right) = frame(facing, o.dir.0, o.dir.1);
        let ot = o.traits();
        v[0] = 1.0;
        v[1] = ahead / dd;
        v[2] = right / dd;
        v[3] = d / sight.max(1.0);
        v[4] = if o.species == me.species { 1.0 } else { 0.0 };
        v[5] = ot.flesh() as f32;
        v[6] = (o.mass() / (o.mass() + me.mass())) as f32;
        v[7] = brain::squash(o.speed / 5.0);
        v[8] = h_ahead;
        v[9] = h_right;
        v[10] = 1.0;
    }

    // Ground.
    let g0 = NEIGHBOURS * PER_NEIGHBOUR;
    let g = &mut input[g0..g0 + GROUND];
    let here = at.cell(me.x, me.y);
    // A meat-eater reads meat lying in sight as its food.
    let meat = if t.flesh() > 0.0 {
        meat.iter()
            .filter(|c| c.kg > 0.0)
            .map(|c| (((c.x - me.x).powi(2) + (c.y - me.y).powi(2)).sqrt(), c))
            .filter(|(d, c)| *d <= sight && view(c.x, c.y, 0.5) > 0.3)
            .min_by(|a, b| a.0.total_cmp(&b.0))
    } else {
        None
    };
    g[0] = match meat {
        Some((d, _)) if d <= EAT_M => 1.0,
        _ => at.food_at(here, t),
    };
    let r = 20.0;
    let around = [
        (facing.0, facing.1),
        (facing.1, -facing.0),
        (-facing.1, facing.0),
        (-facing.0, -facing.1),
    ];
    for (q, (dx, dy)) in around.iter().enumerate() {
        g[1 + q] = at.food_at(at.cell(me.x + dx * r, me.y + dy * r), t);
    }
    if let Some((d, c)) = meat {
        // Meat in sight shows on the side it lies.
        let (ahead, right) = frame(facing, c.x - me.x, c.y - me.y);
        let near = 1.0 - (d / sight.max(1.0)).min(1.0);
        let q = if ahead.abs() >= right.abs() {
            if ahead >= 0.0 { 0 } else { 3 }
        } else if right < 0.0 {
            1
        } else {
            2
        };
        g[1 + q] = g[1 + q].max(near);
    }
    let w = at.nearest_water.get(here).copied().unwrap_or(usize::MAX);
    if w != usize::MAX {
        let (wx, wy) = (
            (w % n) as f32 * cell_m + cell_m * 0.5,
            (w / n) as f32 * cell_m + cell_m * 0.5,
        );
        let d = ((wx - me.x) * (wx - me.x) + (wy - me.y) * (wy - me.y)).sqrt();
        if d <= sight && (d < cell_m * 2.0 || view(wx, wy, 0.2) > 0.3) {
            let (ahead, right) = frame(facing, wx - me.x, wy - me.y);
            let dd = d.max(0.01);
            g[5] = 1.0;
            g[6] = ahead / dd;
            g[7] = right / dd;
            g[8] = d / sight.max(1.0);
        }
    }
    g[9] = if by_water(land, here, at.month) {
        1.0
    } else {
        0.0
    };
    let ahead_cell = at.cell(me.x + facing.0 * 8.0, me.y + facing.1 * 8.0);
    let rise = (land.height_m(ahead_cell) - land.height_m(here)) as f32 / 8.0;
    g[10] = brain::squash(rise * 5.0);
    let cover = (at.plants.layer(Layer::Shrub, here) as f32
        + at.plants.layer(Layer::Canopy, here) as f32)
        / FULL as f32;
    g[11] = cover.min(1.0);

    // Body.
    let b0 = g0 + GROUND;
    let b = &mut input[b0..b0 + BODY];
    b[0] = me.hunger();
    b[1] = me.thirst();
    b[2] = me.sleepy().min(2.0) * 0.5;
    b[3] = heat_load(t, at.temp);
    b[4] = me.condition();
    b[5] = me.speed / legs.top().max(0.1);
    b[6] = me.breath();
    b[7] = if me.grown() { 0.0 } else { 1.0 };
    b[8] = if me.grown() { 1.0 } else { 0.0 };

    // The hour as felt.
    let d0 = b0 + BODY;
    input[d0] = light;
    input[d0 + 1] = brain::squash((at.temp - 25.0) / 10.0);

    // Its kind.
    let k0 = d0 + DAY;
    let kind = &mut input[k0..k0 + KIND];
    kind[0] = (t.kg / 1000.0) as f32;
    kind[1] = t.flesh() as f32;
    kind[2] = legs.top() / 30.0;

    // The season: snow under it and ahead, and the time of year.
    let s0 = k0 + KIND;
    let season = &mut input[s0..s0 + SEASON];
    let deep = at.snow_m(here);
    season[0] = brain::squash(deep / 0.3);
    season[1] = brain::squash((at.snow_m(ahead_cell) - deep) / 0.3);
    let (c, s) = brain::year_point(at.month, at.month_share);
    season[2] = c;
    season[3] = s;
}
