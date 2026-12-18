//! Plants: a few kinds that sprout, grow, spread, crowd and shade each other, dry out, burn and
//! die, each on what the land gives it.
//!
//! Every cell holds how much of it each kind covers. Nothing is placed by hand: a kind grows
//! where its needs are met, from seed blown or dropped from its neighbours (plus a thin rain of
//! seed from beyond the map), and stops where they are not. What it needs comes from the layers
//! below:
//!
//! - water: a root-zone bucket per cell, filled by the day's rain, drawn down by the plants on it
//!   and the sun, topped up from below where the water table is shallow. Deep roots reach the
//!   water table itself.
//! - warmth: the day's temperature; nothing grows in the cold, heat stalls growth.
//! - soil: depth to rock, fertility and salt; waterlogged and flooded ground drowns most kinds.
//! - light: three layers, canopy over shrubs over the ground; each layer shades the ones below,
//!   and the kinds in one layer share its room.
//!
//! The kinds are a small table of traits ([`TRAITS`]); adding one is adding a row. Fire (from the
//! weather) burns them back by kind, storms throw trees, and their leaves and dry grass are the
//! [`Fuel`] the next fire burns. A new world starts bare and is grown for
//! [`PlantsConfig::spin_up_years`] on the climate's average year before the first day, so it
//! opens on plants that belong there.
//!
//! Same determinism rule as the land: `+ - * / sqrt`, one seeded stream, fixed order, integers
//! stored.

use crate::ash::Ash;
use crate::land::Land;
use crate::land::soil::{Drainage, SoilKind};
use crate::land::water::kind as water;
use crate::weather::{Calendar, DAYS_PER_MONTH, DAYS_PER_YEAR, Fuel, Weather, front_odds};
use rayon::prelude::*;
use we_core::prelude::*;

/// Full cover of a cell by one layer.
pub const FULL: u16 = 10_000;
/// Plants grow every this many days (the water bucket fills and empties every day).
pub const STEP_DAYS: u32 = 6;
/// Seed falling on every cell from beyond the map, as a share of a fully seeded cell.
const SEED_RAIN: f64 = 0.0005;
/// Cells worked on together, one band per job when the day is shared out over the cores. Fixed,
/// not set by the core count, so every machine cuts the map the same way.
const BAND: usize = 4096;

/// One band of the per-cell fields, borrowed to grow on its own.
struct Band<'a> {
    start: usize,
    water_sum: &'a mut [u32],
    cover: Vec<&'a mut [u16]>,
    age: Vec<&'a mut [u32]>,
    dry: &'a mut [u8],
    leaf: &'a mut [u16],
}

impl Band<'_> {
    fn layer(&self, l: Layer, j: usize) -> u16 {
        ALL.iter()
            .filter(|k| k.traits().layer == l)
            .map(|&k| self.cover[k as usize][j])
            .sum()
    }
}

/// The kinds of plant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// Grasses and herbs: quick, need light, go gold in a dry summer and green again with rain,
    /// burn readily and come back from the roots.
    Grass,
    /// Reeds and sedge: only where the ground stays wet; spread by runners.
    Reed,
    /// Scrub: tough, thrives on thin dry soil, burns hot, resprouts.
    Shrub,
    /// A slow, deep-rooted, drought-hardy tree whose seedlings take shade; thick bark.
    Oak,
    /// A fast, short-lived tree of wet ground; seed carried far on the wind.
    Willow,
    /// The umbrella thorn (Acacia tortilis) of dry tropical grassland: a flat crown on a short
    /// trunk, roots down to deep water, a thin-barked sapling that fire kills and a tree that
    /// lives through it once grown.
    Acacia,
    /// The fever tree (Acacia xanthophloea): tall, yellow-barked, only where the water table
    /// is shallow, by lakes, springs and flood flats; it takes some salt.
    FeverTree,
}

pub const KINDS: usize = 7;
pub const ALL: [Kind; KINDS] = [
    Kind::Grass,
    Kind::Reed,
    Kind::Shrub,
    Kind::Oak,
    Kind::Willow,
    Kind::Acacia,
    Kind::FeverTree,
];

/// Where on Earth a kind lives wild, by latitude. Seed from beyond the map only brings the
/// kinds of the belt the land lies in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Belt {
    /// Everywhere warm enough for it.
    Any,
    /// Between the tropics (within 23.5° of the equator).
    Tropics,
    /// Outside them.
    Temperate,
}

impl Belt {
    /// Whether a kind of this belt grows wild at a latitude, degrees.
    pub fn holds(self, latitude: i32) -> bool {
        let tropical = latitude.unsigned_abs() as f64 <= 23.5;
        match self {
            Belt::Any => true,
            Belt::Tropics => tropical,
            Belt::Temperate => !tropical,
        }
    }
}

/// Which storey a kind fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Ground,
    Shrub,
    Canopy,
}

impl Layer {
    /// Ash this deep buries the layer outright, mm: grass and reeds under a few centimetres,
    /// scrub under tens; trees stand above any fall.
    pub fn buried_by_mm(self) -> f64 {
        match self {
            Layer::Ground => 50.0,
            Layer::Shrub => 400.0,
            Layer::Canopy => f64::INFINITY,
        }
    }
}

/// What a kind needs and how it lives.
#[derive(Clone, Copy, Debug)]
pub struct Traits {
    pub name: &'static str,
    pub layer: Layer,
    /// How fast it fills free room in a year when nothing holds it back (relative growth).
    pub growth: f64,
    /// How far its seed or runners reach, cells.
    pub reach: usize,
    /// New cover a year from full seed on open, ideal ground, as a share of the cell.
    pub sprout: f64,
    /// How deep its roots go, cm: below the water table they drink as they please.
    pub roots_cm: f64,
    /// Water (0..1 of the root zone's capacity) at which it stops growing...
    pub wilts_at: f64,
    /// ...and at which it grows at full speed.
    pub thrives_at: f64,
    /// Lives on waterlogged ground.
    pub wet_feet: bool,
    /// Only grows where the water table is within this many cm (0: no need).
    pub needs_table_cm: u16,
    /// Light (0..1) it needs to grow at full speed and for its seedlings to take.
    pub light: f64,
    /// Soil (cm) it needs to grow at full speed.
    pub soil_cm: f64,
    /// How long one plant lives, years.
    pub lifespan: f64,
    /// How fast it dies when it cannot live where it is, per year at worst.
    pub die_back: f64,
    /// Share of its cover that survives a fire (bark, roots, runners).
    pub survives_fire: f64,
    /// How well it burns, 0..1, when dry.
    pub burns: f64,
    /// Drops its leaves in the cold and leafs out again in the warmth.
    pub deciduous: bool,
    /// How tall a full-grown plant stands, metres (for grass and reeds: one season's shoots).
    pub tall_m: f64,
    /// How wide a full-grown plant's crown spreads, metres.
    pub wide_m: f64,
    /// Years a plant takes to reach half its full size.
    pub half_grown_years: f64,
    /// Where it lives wild.
    pub belt: Belt,
    /// Share of the harm salt does to others that it shrugs off, 0..1.
    pub salt_ok: f64,
    /// Years a tree takes to grow out of a grass fire's reach: younger, fire kills it back
    /// (0: its age makes no difference).
    pub fire_escape_years: f64,
}

/// The kinds, in [`Kind`] order.
pub const TRAITS: [Traits; KINDS] = [
    Traits {
        name: "grass",
        layer: Layer::Ground,
        growth: 3.0,
        reach: 3,
        sprout: 2.0,
        roots_cm: 40.0,
        wilts_at: 0.12,
        thrives_at: 0.45,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.55,
        soil_cm: 4.0,
        lifespan: 8.0,
        die_back: 0.6,
        survives_fire: 0.6,
        burns: 1.0,
        deciduous: false,
        tall_m: 0.6,
        wide_m: 0.3,
        half_grown_years: 0.5,
        belt: Belt::Any,
        salt_ok: 0.0,
        fire_escape_years: 0.0,
    },
    Traits {
        name: "reed",
        layer: Layer::Ground,
        growth: 2.5,
        reach: 2,
        sprout: 1.0,
        roots_cm: 60.0,
        wilts_at: 0.55,
        thrives_at: 0.9,
        wet_feet: true,
        needs_table_cm: 40,
        light: 0.6,
        soil_cm: 5.0,
        lifespan: 10.0,
        die_back: 2.0,
        survives_fire: 0.5,
        burns: 0.6,
        deciduous: false,
        tall_m: 1.8,
        wide_m: 0.6,
        half_grown_years: 1.0,
        belt: Belt::Any,
        salt_ok: 0.0,
        fire_escape_years: 0.0,
    },
    Traits {
        name: "shrub",
        layer: Layer::Shrub,
        growth: 1.0,
        reach: 2,
        sprout: 1.0,
        roots_cm: 120.0,
        wilts_at: 0.06,
        thrives_at: 0.32,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.4,
        soil_cm: 10.0,
        lifespan: 30.0,
        die_back: 0.8,
        survives_fire: 0.35,
        burns: 1.0,
        deciduous: false,
        tall_m: 2.0,
        wide_m: 3.0,
        half_grown_years: 5.0,
        belt: Belt::Any,
        salt_ok: 0.0,
        fire_escape_years: 0.0,
    },
    Traits {
        name: "oak",
        layer: Layer::Canopy,
        growth: 0.25,
        reach: 4,
        sprout: 1.0,
        roots_cm: 300.0,
        wilts_at: 0.06,
        thrives_at: 0.3,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.15,
        soil_cm: 30.0,
        lifespan: 200.0,
        die_back: 0.5,
        survives_fire: 0.6,
        burns: 0.35,
        deciduous: true,
        tall_m: 18.0,
        wide_m: 16.0,
        half_grown_years: 30.0,
        belt: Belt::Temperate,
        salt_ok: 0.0,
        fire_escape_years: 0.0,
    },
    Traits {
        name: "willow",
        layer: Layer::Canopy,
        growth: 0.5,
        reach: 8,
        sprout: 0.6,
        roots_cm: 250.0,
        wilts_at: 0.5,
        thrives_at: 0.8,
        wet_feet: true,
        needs_table_cm: 100,
        light: 0.6,
        soil_cm: 15.0,
        lifespan: 60.0,
        die_back: 2.0,
        survives_fire: 0.15,
        burns: 0.3,
        deciduous: true,
        tall_m: 12.0,
        wide_m: 9.0,
        half_grown_years: 8.0,
        belt: Belt::Temperate,
        salt_ok: 0.0,
        fire_escape_years: 0.0,
    },
    Traits {
        name: "acacia",
        layer: Layer::Canopy,
        growth: 0.35,
        reach: 5,
        sprout: 1.0,
        roots_cm: 600.0,
        wilts_at: 0.03,
        thrives_at: 0.22,
        wet_feet: false,
        needs_table_cm: 0,
        light: 0.5,
        soil_cm: 20.0,
        lifespan: 150.0,
        die_back: 0.4,
        survives_fire: 0.8,
        burns: 0.25,
        deciduous: false,
        tall_m: 8.0,
        wide_m: 10.0,
        half_grown_years: 15.0,
        belt: Belt::Tropics,
        salt_ok: 0.4,
        fire_escape_years: 8.0,
    },
    Traits {
        name: "fever_tree",
        layer: Layer::Canopy,
        growth: 0.6,
        reach: 4,
        sprout: 0.8,
        roots_cm: 400.0,
        wilts_at: 0.3,
        thrives_at: 0.65,
        wet_feet: true,
        needs_table_cm: 250,
        light: 0.55,
        soil_cm: 30.0,
        lifespan: 80.0,
        die_back: 1.0,
        survives_fire: 0.5,
        burns: 0.25,
        deciduous: false,
        tall_m: 18.0,
        wide_m: 10.0,
        half_grown_years: 10.0,
        belt: Belt::Tropics,
        salt_ok: 0.5,
        fire_escape_years: 4.0,
    },
];

impl Kind {
    pub fn traits(self) -> &'static Traits {
        &TRAITS[self as usize]
    }

    /// Height and crown width of one plant of this kind at an age, metres. It grows fast while
    /// young and slows as it nears its full size (half of it after `half_grown_years`); a
    /// seedling starts at a twentieth of it.
    pub fn size_at(self, age_years: f64) -> (f64, f64) {
        let t = self.traits();
        let a = age_years.max(0.0) + t.half_grown_years / 19.0;
        let share = a / (a + t.half_grown_years);
        (t.tall_m * share, t.wide_m * share)
    }
}

/// The plants on the land, per cell.
#[derive(Resource, Clone, Debug)]
pub struct Plants {
    /// Cover of each kind, in [`Kind`] order, 0..=[`FULL`]. Kinds in one [`Layer`] never add
    /// up to more than `FULL`.
    pub cover: [Vec<u16>; KINDS],
    /// Water in the root zone, tenths of mm.
    pub water: Vec<u16>,
    /// What the root zone can hold, tenths of mm.
    pub holds: Vec<u16>,
    /// Share of the grass standing dry and gold, 0..=255.
    pub dry: Vec<u8>,
    /// Days lived since the world started.
    pub days: u32,
    /// Green leaf over each cell, all layers, 0..=1000 (what draws water up), as of the last
    /// growth step.
    leaf: Vec<u16>,
    /// Sum of each cell's water share (permille) since the last growth step.
    water_sum: Vec<u32>,
    /// Mean age of each kind's plants on each cell, days, in [`Kind`] order: they age every
    /// day, seedlings come in at nought, and a fire that burns a kind back to its roots starts
    /// the shoots over.
    pub age: [Vec<u32>; KINDS],
    /// Share of each kind's leaves on, 0..=255: deciduous kinds drop them in the cold.
    pub leafing: [u8; KINDS],
    /// Whether each kind's leaves are turning and falling now (autumn).
    pub turning: [bool; KINDS],
}

impl Plants {
    pub fn get(&self, k: Kind, i: usize) -> u16 {
        self.cover[k as usize][i]
    }

    /// Cover of a whole layer on a cell, 0..=[`FULL`].
    pub fn layer(&self, l: Layer, i: usize) -> u16 {
        ALL.iter()
            .filter(|k| k.traits().layer == l)
            .map(|&k| self.get(k, i))
            .sum()
    }

    /// Water in the root zone as a share of what it holds, 0..=1.
    pub fn wetness(&self, i: usize) -> f64 {
        self.water[i] as f64 / self.holds[i].max(1) as f64
    }

    /// Mean age of a kind's plants on a cell, years.
    pub fn age_years(&self, k: Kind, i: usize) -> f64 {
        self.age[k as usize][i] as f64 / DAYS_PER_YEAR as f64
    }

    /// Cells where a kind covers at least `min`.
    pub fn count(&self, k: Kind, min: u16) -> usize {
        self.cover[k as usize].iter().filter(|&&c| c >= min).count()
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        for c in &self.cover {
            for v in c {
                h.write(&v.to_le_bytes());
            }
        }
        for v in &self.water {
            h.write(&v.to_le_bytes());
        }
        for v in &self.water_sum {
            h.u32(*v);
        }
        h.write(&self.dry);
        for v in &self.leaf {
            h.write(&v.to_le_bytes());
        }
        for a in &self.age {
            for v in a {
                h.u32(*v);
            }
        }
        h.write(&self.leafing);
        for t in self.turning {
            h.u8(t as u8);
        }
        h.u32(self.days);
    }
}

/// What the land offers each cell, worked out once.
#[derive(Resource, Clone, Debug)]
pub(crate) struct Site {
    /// Each cell's rain against the map's mean.
    rain_share: Vec<f64>,
    /// Potential evaporation in a year, tenths of mm.
    pet: Vec<f64>,
    /// Share of the year's evaporation in each month (from the warmth).
    pet_month: [f64; 12],
    /// Mean temperature of each month over the map, tenths of °C (for the spin-up).
    temp_month: [f64; 12],
    /// Mean rain of each month over the map, tenths of mm (for the spin-up).
    rain_month: [f64; 12],
    /// Depth to the water table, cm.
    table: Vec<u16>,
    /// Ground always wet at the surface: stream, pond, marsh, spring.
    soaked: Vec<bool>,
    /// Per kind and cell, how well it can live there leaving out water, light and warmth
    /// (soil, salt, drowning), 0..1.
    ground: [Vec<f32>; KINDS],
    /// Per kind and cell, the water its roots get from the water table, 0..1.
    reach: [Vec<f32>; KINDS],
    /// What the soil could feed plants, 0..=255.
    fertility: Vec<u8>,
    /// The land's [`Land::reshaped`] count this was worked out for.
    shape: u32,
    /// How each cell's soil takes in and lets go of water.
    drainage: Vec<Drainage>,
    /// The soil splits open as it dries (black clay), so the first rain pours in.
    cracks: Vec<bool>,
    /// Kinds that grow wild in the land's belt: only their seed blows in from beyond the map.
    wild: [bool; KINDS],
}

/// Water that gets into the soil out of `arrives`, given how full the root zone is (0..1).
fn soil_intake(soil: Drainage, cracks: bool, full: f64, arrives: f64) -> f64 {
    let mut got = Stat::new(arrives).with("soil", Op::Times(soil.intake));
    if cracks && full < 0.5 {
        // Open cracks swallow the first rain whole, until the clay swells shut.
        got.push("cracks", Op::Set(arrives));
    }
    got.value()
}

fn site(land: &Land) -> Site {
    let n = land.size() * land.size();
    let c = &land.climate;
    let cells: Vec<usize> = (0..n).filter(|&i| !land.is_sea(i)).collect();
    let k = cells.len().max(1) as f64;
    let mut temp_month = [0.0; 12];
    let mut rain_month = [0.0; 12];
    for m in 0..12 {
        temp_month[m] = cells
            .iter()
            .map(|&i| c.month_temp(i, m) as f64)
            .sum::<f64>()
            / k;
        rain_month[m] = cells
            .iter()
            .map(|&i| c.month_rain(i, m) as f64)
            .sum::<f64>()
            * 10.0
            / k;
    }
    // Evaporation follows the warmth (Thornthwaite's idea, without the powers).
    let warm: Vec<f64> = temp_month.iter().map(|t| (t / 10.0).max(0.5)).collect();
    let total: f64 = warm.iter().sum();
    let mut pet_month = [0.0; 12];
    for m in 0..12 {
        pet_month[m] = warm[m] / total;
    }
    let mean_rain = cells.iter().map(|&i| c.rain[i] as f64).sum::<f64>() / k;
    let w = &land.water;
    let s = &land.soil;
    Site {
        rain_share: (0..n)
            .map(|i| c.rain[i] as f64 / mean_rain.max(1.0))
            .collect(),
        pet: (0..n).map(|i| c.pet[i] as f64 * 10.0).collect(),
        pet_month,
        temp_month,
        rain_month,
        table: w.table.clone(),
        soaked: (0..n).map(|i| crate::cell::soaked(land, i)).collect(),
        ground: std::array::from_fn(|k| {
            let t = &TRAITS[k];
            (0..n)
                .map(|i| {
                    if t.needs_table_cm > 0 && w.table[i] > t.needs_table_cm {
                        return 0.0;
                    }
                    let standing = w.depth[i];
                    if standing > 5 && !(t.wet_feet && t.layer == Layer::Ground && standing <= 100)
                    {
                        return 0.0;
                    }
                    let soaked = w.is(i, water::STREAM | water::POND | water::MARSH)
                        && !w.is(i, water::SEASONAL);
                    let drowned = if !t.wet_feet && (soaked || w.table[i] < 20) {
                        0.15
                    } else {
                        1.0
                    };
                    let soil = (s.depth[i] as f64 / t.soil_cm).min(1.0);
                    let rich = (0.3 + 0.7 * s.fertility[i] as f64 / 255.0)
                        * (1.0 - s.salt[i] as f64 / 255.0 * (1.0 - t.salt_ok));
                    (drowned * soil * rich) as f32
                })
                .collect()
        }),
        fertility: s.fertility.clone(),
        shape: land.reshaped,
        drainage: (0..n).map(|i| s.kind[i].drainage()).collect(),
        cracks: (0..n).map(|i| s.kind[i] == SoilKind::BlackClay).collect(),
        wild: std::array::from_fn(|k| TRAITS[k].belt.holds(land.config.latitude)),
        reach: std::array::from_fn(|k| {
            let t = &TRAITS[k];
            (0..n)
                .map(|i| {
                    // Roots below the water table drink as they please.
                    let table = w.table[i] as f64;
                    if table < t.roots_cm {
                        (1.0 - table / t.roots_cm) as f32
                    } else {
                        0.0
                    }
                })
                .collect()
        }),
    }
}

/// What the plants see of one day (or of a few days at once, in the spin-up).
#[derive(Clone, Copy, Debug)]
struct Day {
    /// How many days this stands for.
    days: u32,
    /// Grow after the days lived reach a multiple of this.
    grow_every: u32,
    month: usize,
    /// Tenths of °C.
    temperature: f64,
    /// Tenths of mm over the map in all of `days` (each cell gets its share).
    rain: f64,
    /// Storm wind, tenths of m/s (0: no storm).
    gale: u32,
}

/// How much better a kind grows on soil of fertility `fertility` (0..=255) once weathered ash
/// adds `points` to it: the same rule the site uses for fertility, (0.3 + 0.7 f), before and
/// after.
fn richer(fertility: u8, points: f64) -> f64 {
    let f = fertility as f64;
    let after = (f + points).min(255.0);
    (0.3 + 0.7 * after / 255.0) / (0.3 + 0.7 * f / 255.0)
}

fn smooth(lo: f64, hi: f64, x: f64) -> f64 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Growth allowed by the warmth, 0..1: nothing below 5 °C, full from 17 °C, stalling past 34.
fn warmth(t: f64) -> f64 {
    let c = t / 10.0;
    ((c - 5.0) / 12.0).clamp(0.0, 1.0) * ((42.0 - c) / 8.0).clamp(0.0, 1.0)
}

/// How well kind `k` can live on cell `i` with the root zone this wet (0..1), leaving out light
/// and warmth.
fn habitat(k: usize, s: &Site, i: usize, wetness: f64) -> f64 {
    let ground = s.ground[k][i] as f64;
    if ground == 0.0 {
        return 0.0;
    }
    let t = &TRAITS[k];
    ground * smooth(t.wilts_at, t.thrives_at, wetness.max(s.reach[k][i] as f64))
}

/// Mean of `v` over the square of side `2r + 1` around each cell (cells off the map left out),
/// from a summed-area table.
fn blur(v: &[u16], n: usize, r: usize) -> Vec<f64> {
    let m = n + 1;
    let mut sat = vec![0u32; m * m];
    for y in 0..n {
        let mut row = 0u32;
        for x in 0..n {
            row += v[y * n + x] as u32;
            sat[(y + 1) * m + x + 1] = sat[y * m + x + 1] + row;
        }
    }
    let mut out = Vec::with_capacity(n * n);
    for y in 0..n {
        let (y0, y1) = (y.saturating_sub(r), (y + r + 1).min(n));
        for x in 0..n {
            let (x0, x1) = (x.saturating_sub(r), (x + r + 1).min(n));
            let sum = sat[y1 * m + x1] + sat[y0 * m + x0] - sat[y0 * m + x1] - sat[y1 * m + x0];
            out.push(sum as f64 / ((y1 - y0) * (x1 - x0)) as f64);
        }
    }
    out
}

/// Adds `x` (which may be fractional) to `c`, rounding up or down at random in proportion, so
/// slow growth still adds up.
fn add(c: u16, x: f64, rng: &mut Rng) -> u16 {
    let fl = x.floor();
    let step = fl as i32 + ((rng.unit_f32() as f64) < x - fl) as i32;
    (c as i32 + step).clamp(0, FULL as i32) as u16
}

impl Plants {
    fn new(n: usize, land: &Land) -> Self {
        let s = &land.soil;
        // Clay and silt hold water; sand lets it through. Roots work the top metre and a half.
        let holds = (0..n)
            .map(|i| {
                let depth = (s.depth[i] as f64).min(s.kind[i].drainage().roots_cm);
                let per_cm = 0.6 + 0.012 * s.clay[i] as f64 + 0.010 * s.silt(i) as f64;
                // Tenths of mm: mm of water per cm of soil, times ten.
                (depth * per_cm * 10.0).max(30.0) as u16
            })
            .collect::<Vec<_>>();
        Self {
            cover: std::array::from_fn(|_| vec![0; n]),
            water: holds.iter().map(|h| h / 2).collect(),
            holds,
            dry: vec![0; n],
            days: 0,
            leaf: vec![0; n],
            age: std::array::from_fn(|_| vec![0; n]),
            leafing: [255; KINDS],
            turning: [false; KINDS],
            water_sum: vec![0; n],
        }
    }

    /// One day: rain into the bucket, plants and sun draw it down, groundwater tops it up; fire
    /// and storms take their share. Every [`STEP_DAYS`], the plants grow.
    /// Returns whether anything grew or burned.
    /// `water_in`: the water reaching each cell today, tenths of mm (rain as rain plus
    /// snowmelt); without it, the day's rain falls on each cell by its share.
    fn live_day(
        &mut self,
        s: &Site,
        day: Day,
        burnt: Option<&[u8]>,
        water_in: Option<&[u16]>,
        ash: Option<&Ash>,
        rng: &mut Rng,
    ) -> bool {
        // Leaves: deciduous kinds lose them over about three weeks once days stay under 5 °C
        // and leaf out again once they pass 10 °C.
        for k in ALL {
            if !k.traits().deciduous {
                continue;
            }
            let i = k as usize;
            let step = (12 * day.days).min(255) as u8;
            if day.temperature <= 50.0 {
                self.turning[i] = self.leafing[i] > 0;
                self.leafing[i] = self.leafing[i].saturating_sub(step);
            } else if day.temperature >= 100.0 {
                self.turning[i] = false;
                self.leafing[i] = self.leafing[i].saturating_add(step);
            }
        }
        let pet_day = s.pet_month[day.month] * day.days as f64 / DAYS_PER_MONTH as f64;
        // Each cell's bucket fills and drains on its own, so the bands go side by side.
        self.water
            .par_chunks_mut(BAND)
            .zip(self.water_sum.par_chunks_mut(BAND))
            .zip(self.holds.par_chunks(BAND))
            .zip(self.leaf.par_chunks(BAND))
            .enumerate()
            .for_each(|(band, (((water, water_sum), holds_cm), leaf))| {
                for j in 0..water.len() {
                    let i = band * BAND + j;
                    let holds = holds_cm[j] as f64;
                    if s.soaked[i] {
                        water[j] = holds_cm[j];
                        water_sum[j] += 1000 * day.days;
                        continue;
                    }
                    let arrives = match water_in {
                        Some(v) => v[i] as f64,
                        None => day.rain * s.rain_share[i],
                    };
                    // The soil decides how much of it gets in; the rest runs off.
                    let soil = s.drainage[i];
                    let mut w = water[j] as f64
                        + soil_intake(soil, s.cracks[i], water[j] as f64 / holds.max(1.0), arrives);
                    let pet = s.pet[i] * pet_day;
                    // Leaves pull water up; bare ground only loses the top.
                    let green = leaf[j] as f64 / 1000.0;
                    let draw = pet * (0.25 + 0.75 * green) * (w / (0.5 * holds)).min(1.0);
                    w -= draw;
                    // A shallow water table wicks up.
                    let table = s.table[i] as f64;
                    if table < 150.0 {
                        w += pet * (150.0 - table) / 150.0 * 0.8;
                    }
                    // What the soil cannot hold against gravity drains away, fast or slow by kind.
                    let keep = holds * soil.hold_share;
                    if w > keep {
                        w -= (w - keep) * soil.drain;
                    }
                    let w = w.clamp(0.0, holds);
                    water[j] = w as u16;
                    water_sum[j] += (w * 1000.0 / holds.max(1.0)) as u32 * day.days;
                }
            });

        let mut changed = false;
        if let Some(burn) = burnt {
            changed |= self.burn(burn);
        }
        if day.gale > 0 {
            self.storm(day.gale, rng);
        }

        self.days += day.days;
        if self.days.is_multiple_of(day.grow_every) {
            self.grow(s, day, ash, rng);
            changed = true;
        }
        changed
    }

    /// Cells burnt today lose what does not survive fire.
    fn burn(&mut self, burn: &[u8]) -> bool {
        let mut any = false;
        for (i, &b) in burn.iter().enumerate() {
            if b != 1 && b != 255 {
                continue;
            }
            any = true;
            for k in ALL {
                let t = k.traits();
                // Saplings still in the grass's reach die back; grown trees live through it.
                let grown = if t.fire_escape_years > 0.0 {
                    smooth(0.0, t.fire_escape_years, self.age_years(k, i))
                } else {
                    1.0
                };
                let c = &mut self.cover[k as usize][i];
                *c = (*c as f64 * t.survives_fire * grown) as u16;
                // Trees live through it in their bark; the rest come back from the roots.
                if k.traits().layer != Layer::Canopy {
                    self.age[k as usize][i] = 0;
                }
            }
            self.dry[i] = 0;
        }
        any
    }

    /// A gale throws some of the big trees, opening gaps.
    fn storm(&mut self, gale: u32, rng: &mut Rng) {
        let n = self.water.len();
        // At 10 m/s, one tall stand in 400 goes down.
        let odds = gale * gale / 400;
        for i in 0..n {
            if self.layer(Layer::Canopy, i) < FULL / 2 {
                continue;
            }
            if rng.below(40_000) < odds {
                for k in ALL.iter().filter(|k| k.traits().layer == Layer::Canopy) {
                    let k = *k;
                    let c = &mut self.cover[k as usize][i];
                    *c = (*c as u32 * 3 / 10) as u16;
                    // The tall old ones go down; the younger stand.
                    let a = &mut self.age[k as usize][i];
                    *a = *a * 6 / 10;
                }
            }
        }
    }

    /// Growth, spread, crowding and death since the last growth step.
    ///
    /// Cells grow in fixed bands, each with its own dice seeded from the plants' stream, so the
    /// bands can grow side by side on every core and still come out the same on any machine.
    fn grow(&mut self, s: &Site, day: Day, ash: Option<&Ash>, rng: &mut Rng) {
        let n = self.water.len();
        let side = (n as f64).sqrt() as usize;
        let span = day.grow_every as f64;
        let dt = span / DAYS_PER_YEAR as f64;
        let warm = warmth(day.temperature);
        let seed: Vec<Vec<f64>> = ALL
            .iter()
            .map(|&k| blur(&self.cover[k as usize], side, k.traits().reach))
            .collect();
        let full = FULL as f64;
        let leafing = self.leafing;
        let base = rng.next_u64();
        let cov = |b: &Band, k: Kind, j: usize| b.cover[k as usize][j] as f64 / full;
        self.bands().into_par_iter().for_each(|mut b| {
            let mut rng =
                Rng::from_seed(base ^ (b.start as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            for j in 0..b.dry.len() {
                let i = b.start + j;
                let wetness = b.water_sum[j] as f64 / (1000.0 * span);
                b.water_sum[j] = 0;
                let canopy = b.layer(Layer::Canopy, j) as f64 / full;
                let shrub = b.layer(Layer::Shrub, j) as f64 / full;
                let ground = b.layer(Layer::Ground, j) as f64 / full;
                let (ash_mm, ash_rich) =
                    ash.map_or((0.0, 0.0), |a| (a.lying_mm(i), a.rich_points(i)));
                for k in ALL {
                    let t = k.traits();
                    let (light, room) = match t.layer {
                        Layer::Canopy => (1.0, 1.0 - canopy),
                        Layer::Shrub => (1.0 - 0.75 * canopy, 1.0 - shrub),
                        Layer::Ground => {
                            ((1.0 - 0.75 * canopy) * (1.0 - 0.6 * shrub), 1.0 - ground)
                        }
                    };
                    let lit = (light / t.light).min(1.0);
                    let home = habitat(k as usize, s, i, wetness);
                    let mut vigor = Stat::new(home * lit * warm);
                    // Fresh ash smothers what is short enough to be buried; once it weathers, it
                    // feeds the soil.
                    let buried = (ash_mm / t.layer.buried_by_mm()).clamp(0.0, 1.0);
                    if buried > 0.0 {
                        vigor.push("buried by ash", Op::Times(1.0 - buried));
                    }
                    if ash_rich > 0.0 {
                        vigor.push("weathered ash", Op::Times(richer(s.fertility[i], ash_rich)));
                    }
                    let vigor = vigor.value();
                    let c = b.cover[k as usize][j] as f64;
                    let grow = t.growth * vigor * c * room.max(0.0);
                    // Dying: old age, plus fast when the place cannot keep it (dry spells only
                    // stall the grass, which waits as seed and roots for rain).
                    let failing = if k == Kind::Grass {
                        0.0
                    } else {
                        t.die_back * (1.0 - smooth(0.0, 0.25, home * lit))
                    };
                    let die = c * (1.0 / t.lifespan + failing + 3.0 * buried);
                    let mut dc = (grow - die) * dt;
                    // New plants from seed.
                    let rain = if s.wild[k as usize] { SEED_RAIN } else { 0.0 };
                    let seeded = (seed[k as usize][i] / full + rain).min(1.0);
                    let sprout = t.sprout * seeded * vigor * room.max(0.0) * full * dt;
                    let mut c = b.cover[k as usize][j];
                    let young = if t.layer == Layer::Canopy {
                        // Trees come one sapling at a time, so woods start patchy.
                        let sapling = full * 0.08;
                        if (rng.unit_f32() as f64) < sprout / sapling {
                            sapling.min(room.max(0.0) * full)
                        } else {
                            0.0
                        }
                    } else {
                        sprout
                    };
                    dc += young;
                    // Never past the layer's room.
                    dc = dc.min(room.max(0.0) * full);
                    c = add(c, dc, &mut rng);
                    b.cover[k as usize][j] = c;
                    // The plants there grew older; the new ones came in at nought, pulling the
                    // mean down by their share.
                    let a = &mut b.age[k as usize][j];
                    *a = if c == 0 {
                        0
                    } else {
                        let old = (c as f64 - young).max(0.0) / c as f64;
                        ((*a + day.grow_every) as f64 * old) as u32
                    };
                }
                // Keep each layer within the cell.
                for l in [Layer::Ground, Layer::Shrub, Layer::Canopy] {
                    let total = b.layer(l, j) as u32;
                    if total > FULL as u32 {
                        for k in ALL.iter().filter(|k| k.traits().layer == l) {
                            let c = &mut b.cover[*k as usize][j];
                            *c = (*c as u32 * FULL as u32 / total) as u16;
                        }
                    }
                }
                // Grass dries to gold when the water fails and greens when it comes back.
                let thirst =
                    1.0 - smooth(0.1, 0.35, wetness.max(if s.soaked[i] { 1.0 } else { 0.0 }));
                let target = thirst.max(if warm == 0.0 { 0.3 } else { 0.0 }) * 255.0;
                let d = b.dry[j] as f64;
                b.dry[j] = (d + (target - d) * 0.35) as u8;
                let green: f64 = ALL
                    .iter()
                    .map(|&k| {
                        let on = if k == Kind::Grass {
                            1.0 - b.dry[j] as f64 / 255.0
                        } else {
                            leafing[k as usize] as f64 / 255.0
                        };
                        cov(&b, k, j) * on
                    })
                    .sum();
                b.leaf[j] = (green.min(1.0) * 1000.0) as u16;
            }
        });
    }

    /// The per-cell fields cut into [`BAND`]-cell bands, to work on side by side.
    fn bands(&mut self) -> Vec<Band<'_>> {
        let mut cover: Vec<_> = self.cover.iter_mut().map(|c| c.chunks_mut(BAND)).collect();
        let mut age: Vec<_> = self.age.iter_mut().map(|c| c.chunks_mut(BAND)).collect();
        self.water_sum
            .chunks_mut(BAND)
            .zip(self.dry.chunks_mut(BAND))
            .zip(self.leaf.chunks_mut(BAND))
            .enumerate()
            .map(|(k, ((water_sum, dry), leaf))| Band {
                start: k * BAND,
                water_sum,
                cover: cover.iter_mut().map(|c| c.next().unwrap()).collect(),
                age: age.iter_mut().map(|c| c.next().unwrap()).collect(),
                dry,
                leaf,
            })
            .collect()
    }

    /// The spin-up's fires: the same fronts from beyond the map that the weather sends in play
    /// ([`front_odds`]), taken a month at a time. The average year has no day-by-day dry
    /// spells, so the month's danger is read from how much of the grass stands dry and gold.
    /// A front that comes sweeps the land, burning where the fuel is thick enough to carry it.
    fn spin_up_fire(&mut self, land: &Land, rng: &mut Rng) {
        let n = land.size();
        let border: Vec<usize> = (0..n * n)
            .filter(|&i| {
                let (x, y) = (i % n, i / n);
                (x == 0 || y == 0 || x == n - 1 || y == n - 1) && !land.is_sea(i)
            })
            .collect();
        if border.is_empty() {
            return;
        }
        let fuel: Vec<u8> = (0..n * n).map(|i| self.fuel(i)).collect();
        let edge_fuel =
            border.iter().map(|&i| fuel[i] as f64).sum::<f64>() / (255.0 * border.len() as f64);
        let dry = self.dry.iter().map(|&d| d as f64).sum::<f64>() / self.dry.len() as f64;
        let km = n as f64 * land.config.cell_m as f64 / 1000.0;
        let day = front_odds(dry, edge_fuel, km);
        let month = 1.0 - (1.0 - day).powi(DAYS_PER_MONTH as i32);
        if (rng.unit_f32() as f64) >= month {
            return;
        }
        let burnt: Vec<u8> = fuel
            .iter()
            .map(|&f| {
                let carries = smooth(30.0, 120.0, f as f64);
                if (rng.unit_f32() as f64) < carries {
                    255
                } else {
                    0
                }
            })
            .collect();
        self.burn(&burnt);
    }

    /// What there is to burn on each cell, 0..=255.
    pub fn fuel(&self, i: usize) -> u8 {
        let full = FULL as f64;
        let dry = self.dry[i] as f64 / 255.0;
        let damp = 1.0 - 0.6 * (self.wetness(i) - 0.3).max(0.0) / 0.7;
        let mut f = 0.0;
        for k in ALL {
            let c = self.get(k, i) as f64 / full;
            let t = k.traits();
            f += c
                * t.burns
                * match k {
                    Kind::Grass => 0.25 + 0.75 * dry,
                    _ => damp,
                };
        }
        (f * 255.0).clamp(0.0, 255.0) as u8
    }
}

/// Plant settings.
#[derive(Clone, Debug)]
pub struct PlantsConfig {
    /// Years grown on the climate's average year before the world starts, from bare ground.
    pub spin_up_years: u32,
}

impl Default for PlantsConfig {
    fn default() -> Self {
        Self { spin_up_years: 60 }
    }
}

/// Grows [`Plants`] on the [`Land`] under the [`Weather`].
#[derive(Clone, Debug, Default)]
pub struct PlantsPlugin {
    pub config: PlantsConfig,
}

impl PlantsPlugin {
    pub const NAME: &'static str = "we.plants";
}

/// Marker for the plants' random stream.
pub struct PlantsStream;

impl Plugin for PlantsPlugin {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn build(&self, app: &mut SimApp) {
        let mut rng = app.stream(Self::NAME);
        let world = app.world_mut();
        let land = world
            .get_resource::<Land>()
            .expect("PlantsPlugin needs LandPlugin added first");
        assert!(
            world.get_resource::<Weather>().is_some(),
            "PlantsPlugin needs WeatherPlugin added first"
        );
        let n = land.size() * land.size();
        let s = site(land);
        let mut p = Plants::new(n, land);
        // The average year, in three-day steps, growing once a month: the month's warmth, its
        // rain falling every other step.
        let span = 3;
        for d in (0..self.config.spin_up_years * DAYS_PER_YEAR).step_by(span as usize) {
            let month = ((d / DAYS_PER_MONTH) % 12) as usize;
            let rain = if (d / span).is_multiple_of(2) {
                s.rain_month[month] * (2 * span) as f64 / DAYS_PER_MONTH as f64
            } else {
                0.0
            };
            let day = Day {
                days: span,
                grow_every: DAYS_PER_MONTH,
                month,
                temperature: s.temp_month[month],
                rain,
                gale: 0,
            };
            p.live_day(&s, day, None, None, None, &mut rng);
            // At each month's end, a grass fire from the country around may sweep the land.
            if (d + span).is_multiple_of(DAYS_PER_MONTH) {
                p.spin_up_fire(land, &mut rng);
            }
        }
        p.days = 0;
        let fuel = Fuel((0..n).map(|i| p.fuel(i)).collect());
        app.insert_resource(Stream::<PlantsStream>::new(rng))
            .insert_resource(s)
            .insert_resource(p)
            .insert_resource(fuel)
            .add_systems(Phase::Life, live);
    }

    fn hash_state(&self, world: &mut World, h: &mut StateHasher) {
        for s in world.resource::<Stream<PlantsStream>>().rng.state() {
            h.u64(s);
        }
        world.resource::<Plants>().hash_into(h);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn live(
    tick: Res<Tick>,
    calendar: Res<Calendar>,
    land: Res<Land>,
    weather: Res<Weather>,
    mut site: ResMut<Site>,
    mut stream: ResMut<Stream<PlantsStream>>,
    mut plants: ResMut<Plants>,
    mut fuel: ResMut<Fuel>,
) {
    if !tick.0.is_multiple_of(calendar.ticks_per_day.max(1) as u64) {
        return;
    }
    // The ground moved (a quake, a new ash bed): what each cell offers is worked out again.
    if site.shape != land.reshaped {
        *site = self::site(&land);
    }
    let day = Day {
        days: 1,
        grow_every: STEP_DAYS,
        month: weather.month as usize,
        temperature: weather.temperature as f64,
        rain: weather.rain as f64,
        gale: if weather.storm { weather.wind } else { 0 } / 10,
    };
    let p = &mut *plants;
    // Fuel changes when the plants grow or burn.
    if p.live_day(
        &site,
        day,
        Some(&weather.burn),
        Some(&weather.water_in),
        Some(&weather.ash),
        &mut stream.rng,
    ) {
        for (i, f) in fuel.0.iter_mut().enumerate() {
            *f = p.fuel(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::land::{LandConfig, LandPlugin};
    use crate::weather::WeatherPlugin;

    #[test]
    fn black_clay_drinks_through_its_cracks_then_sheds_rain() {
        let clay = SoilKind::BlackClay.drainage();
        // Dry and cracked: the first rain pours in whole.
        assert_eq!(soil_intake(clay, true, 0.2, 100.0), 100.0);
        // Swollen shut: most of it runs off.
        assert_eq!(soil_intake(clay, true, 0.8, 100.0), 35.0);
        // Plain loam takes it all.
        assert_eq!(
            soil_intake(SoilKind::Loam.drainage(), false, 0.8, 100.0),
            100.0
        );
    }

    fn sim(seed: u64, years: u32) -> Sim<NoGame> {
        SimBuilder::new(seed)
            .add_plugin(LandPlugin {
                config: LandConfig {
                    size: 64,
                    erosion_steps: 40,
                    ..LandConfig::default()
                },
            })
            .add_plugin(WeatherPlugin {
                calendar: Calendar { ticks_per_day: 1 },
            })
            .add_plugin(PlantsPlugin {
                config: PlantsConfig {
                    spin_up_years: years,
                },
            })
            .build()
    }

    #[test]
    fn oaks_drop_their_leaves_in_winter_and_shrubs_keep_theirs() {
        let mut s: Sim<NoGame> = SimBuilder::new(3)
            .add_plugin(LandPlugin {
                config: LandConfig {
                    size: 64,
                    erosion_steps: 40,
                    latitude: 55,
                    ..LandConfig::default()
                },
            })
            .add_plugin(WeatherPlugin {
                calendar: Calendar { ticks_per_day: 1 },
            })
            .add_plugin(PlantsPlugin {
                config: PlantsConfig { spin_up_years: 5 },
            })
            .build();
        let mut oak = [0u8; 12];
        let mut shrub = [0u8; 12];
        for _ in 0..DAYS_PER_YEAR {
            s.step();
            let m = s.world().resource::<Weather>().month as usize;
            let p = s.world().resource::<Plants>();
            oak[m] = oak[m].max(p.leafing[Kind::Oak as usize]);
            shrub[m] = shrub[m].max(p.leafing[Kind::Shrub as usize]);
        }
        assert_eq!(oak[0], 0, "oaks in leaf in January: {oak:?}");
        assert_eq!(oak[6], 255, "oaks bare in July: {oak:?}");
        assert!(shrub.iter().all(|&v| v == 255), "{shrub:?}");
    }

    #[test]
    fn blur_keeps_the_mean_of_a_flat_field() {
        let v = vec![500u16; 16 * 16];
        assert!(blur(&v, 16, 3).iter().all(|&x| (x - 500.0).abs() < 1e-9));
        let mut one = vec![0u16; 9 * 9];
        one[40] = 9 * 9 * 10;
        let b = blur(&one, 9, 1);
        assert_eq!(b[40], 90.0);
        assert_eq!(b[0], 0.0);
    }

    #[test]
    fn bare_ground_grows_over() {
        let s = sim(3, 0);
        let p = s.world().resource::<Plants>();
        assert_eq!(p.cover.iter().flatten().filter(|&&c| c > 0).count(), 0);
        let s = sim(3, 40);
        let p = s.world().resource::<Plants>();
        let n = p.water.len();
        let green = (0..n)
            .filter(|&i| p.layer(Layer::Ground, i) + p.layer(Layer::Shrub, i) > FULL / 4)
            .count();
        assert!(green > n / 2, "{green} of {n} cells green");
        assert!(p.count(Kind::Shrub, FULL / 10) > 0);
        assert!(p.count(Kind::Oak, FULL / 10) > 0);
    }

    #[test]
    fn wet_kinds_keep_to_wet_ground() {
        let s = sim(5, 40);
        let p = s.world().resource::<Plants>();
        let land = s.world().resource::<Land>();
        for k in [Kind::Reed, Kind::Willow] {
            let t = k.traits();
            for (i, &table) in land.water.table.iter().enumerate() {
                if p.get(k, i) > FULL / 5 {
                    assert!(table <= t.needs_table_cm, "{} on dry ground at {i}", t.name);
                }
            }
        }
        assert!(p.count(Kind::Reed, FULL / 5) > 0, "reeds by the brook");
    }

    #[test]
    fn fire_burns_plants_back() {
        let mut s = sim(7, 30);
        let n = s.world().resource::<Plants>().water.len();
        let before: u64 = {
            let p = s.world().resource::<Plants>();
            (0..n).map(|i| p.layer(Layer::Shrub, i) as u64).sum()
        };
        // Set the whole map burning, then let a day pass.
        s.world_mut().resource_mut::<Weather>().burn.fill(255);
        s.step();
        let p = s.world().resource::<Plants>();
        let after: u64 = (0..n).map(|i| p.layer(Layer::Shrub, i) as u64).sum();
        assert!(after * 2 < before, "{before} -> {after}");
    }

    #[test]
    fn plants_age_and_grow() {
        // A seedling is small, and a plant grows fast while young and slows near full size.
        for k in ALL {
            let (t0, _) = k.size_at(0.0);
            let (t1, _) = k.size_at(k.traits().half_grown_years);
            let (t9, w9) = k.size_at(1000.0);
            assert!(t0 < 0.1 * k.traits().tall_m, "{} seedling", k.traits().name);
            assert!((t1 / k.traits().tall_m - 0.5).abs() < 0.05);
            assert!(t9 > 0.95 * k.traits().tall_m && w9 <= k.traits().wide_m);
        }
        // Woods grown from bare ground for 40 years hold trees of many ages, none older than
        // the woods.
        let s = sim(3, 40);
        let p = s.world().resource::<Plants>();
        let oaks: Vec<f64> = (0..p.water.len())
            .filter(|&i| p.get(Kind::Oak, i) > FULL / 10)
            .map(|i| p.age_years(Kind::Oak, i))
            .collect();
        assert!(!oaks.is_empty());
        assert!(oaks.iter().all(|&a| a <= 40.0), "{oaks:?}");
        let (lo, hi) = oaks
            .iter()
            .fold((f64::MAX, 0.0f64), |(l, h), &a| (l.min(a), h.max(a)));
        assert!(hi - lo > 5.0, "ages {lo}..{hi}");
    }

    #[test]
    fn fire_starts_scrub_over_but_trees_keep_their_age() {
        let mut s = sim(7, 30);
        s.world_mut().resource_mut::<Weather>().burn.fill(255);
        let oak_before: u64 = {
            let p = s.world().resource::<Plants>();
            p.age[Kind::Oak as usize].iter().map(|&a| a as u64).sum()
        };
        s.step();
        let p = s.world().resource::<Plants>();
        assert!(p.age[Kind::Shrub as usize].iter().all(|&a| a == 0));
        let oak_after: u64 = p.age[Kind::Oak as usize].iter().map(|&a| a as u64).sum();
        assert!(oak_after * 2 > oak_before, "{oak_before} -> {oak_after}");
    }

    #[test]
    fn same_seed_same_plants() {
        let hash = |seed| {
            let mut s = sim(seed, 5);
            for _ in 0..120 {
                s.step();
            }
            s.state_hash()
        };
        assert_eq!(hash(2), hash(2));
        assert_ne!(hash(2), hash(3));
    }

    fn rift(seed: u64, years: u32) -> Sim<NoGame> {
        SimBuilder::new(seed)
            .add_plugin(LandPlugin {
                config: LandConfig {
                    size: 64,
                    erosion_steps: 40,
                    ..LandConfig::rift_floor()
                },
            })
            .add_plugin(WeatherPlugin {
                calendar: Calendar { ticks_per_day: 1 },
            })
            .add_plugin(PlantsPlugin {
                config: PlantsConfig {
                    spin_up_years: years,
                },
            })
            .build()
    }

    #[test]
    fn each_belt_grows_its_own_trees() {
        // On the rift floor near the equator: thorn trees and fever trees, never an oak.
        let s = rift(3, 60);
        let p = s.world().resource::<Plants>();
        assert!(p.count(Kind::Acacia, FULL / 10) > 0, "no thorn trees");
        assert_eq!(p.count(Kind::Oak, 1) + p.count(Kind::Willow, 1), 0);
        // Fever trees keep to a shallow water table.
        let land = s.world().resource::<Land>();
        for (i, &table) in land.water.table.iter().enumerate() {
            if p.get(Kind::FeverTree, i) > FULL / 5 {
                assert!(table <= 250, "fever tree on dry ground at {i}");
            }
        }
        // In the temperate patch: oaks, and no thorn trees.
        let s = sim(3, 40);
        let p = s.world().resource::<Plants>();
        assert!(p.count(Kind::Oak, FULL / 10) > 0);
        assert_eq!(p.count(Kind::Acacia, 1) + p.count(Kind::FeverTree, 1), 0);
    }

    #[test]
    fn grass_fire_kills_thorn_saplings_but_not_grown_trees() {
        let mut s = rift(3, 60);
        let n = s.world().resource::<Plants>().water.len();
        // One young stand and one old, side by side, then everything burns.
        let (young, old) = (n / 2, n / 2 + 1);
        {
            let mut p = s.world_mut().resource_mut::<Plants>();
            for (i, years) in [(young, 1), (old, 40)] {
                p.cover[Kind::Acacia as usize][i] = FULL / 2;
                p.age[Kind::Acacia as usize][i] = years * DAYS_PER_YEAR;
            }
        }
        s.world_mut().resource_mut::<Weather>().burn.fill(255);
        s.step();
        let p = s.world().resource::<Plants>();
        assert!(
            p.get(Kind::Acacia, young) < FULL / 20,
            "{}",
            p.get(Kind::Acacia, young)
        );
        assert!(
            p.get(Kind::Acacia, old) > FULL / 3,
            "{}",
            p.get(Kind::Acacia, old)
        );
    }

    #[test]
    fn deep_ash_buries_the_grass_and_its_soil_feeds_it_later() {
        let mut s = sim(3, 20);
        let grass = |s: &Sim<NoGame>| {
            let p = s.world().resource::<Plants>();
            (0..p.water.len())
                .map(|i| p.get(Kind::Grass, i) as u64)
                .sum::<u64>()
        };
        let before = grass(&s);
        {
            let world = s.world_mut();
            let land = world.resource::<Land>().clone();
            crate::ash::fall(&mut world.resource_mut::<Weather>().ash, &land, 150.0);
        }
        for _ in 0..90 {
            s.step();
        }
        let buried = grass(&s);
        assert!(buried * 10 < before * 8, "{before} -> {buried}");
        assert!(richer(100, 20.0) > 1.05 && richer(100, 0.0) == 1.0);
    }
}
