//! Soil: the skin of weathered rock, dead plants and river silt over the land, worked out from
//! what lies below it. Rock sets what the soil is made of and what nutrients it starts with;
//! warmth and rain set how fast rock breaks down and how much gets washed out; slope sets how
//! much stays put; water sets what is waterlogged, peaty or salty; floods bring fresh silt.
//!
//! On top of those numbers every cell gets a [`SoilKind`]: what a soil scientist would call it
//! from its parent rock and history. The same volcanic rock weathers red where water drains away
//! and black where it gathers (the red-black catena of the East African rift); a river lays
//! silt along its banks; lakes with no great outflow leave salt, or soda where the rock around is
//! volcanic; dry ground cements lime into a hard pan. Each kind drains water its own way, so it
//! decides how wet the ground stays after rain, and how it looks.
//!
//! No life yet, so "humus" here is what plants of this climate would leave: the layer above
//! will grow the actual plants. Same rule as the rest of the land: `+ - * / sqrt`, integers
//! stored.

use super::Land;
use super::grid::{Grid, drain, fbm};
use super::rock::{Rock, deposit};
use super::water::kind;
use std::collections::VecDeque;
use we_core::hash::StateHasher;
use we_core::prelude::Rng;
use we_core::stat::{Op, Stat};

/// The soil of the land, per cell.
#[derive(Clone, Debug, Default)]
pub struct Soil {
    /// Depth down to solid rock, cm. 0 is bare rock.
    pub depth: Vec<u16>,
    /// Clay share, percent. Holds water and nutrients, heavy to dig.
    pub clay: Vec<u8>,
    /// Sand share, percent. Drains fast, easy to dig, poor.
    pub sand: Vec<u8>,
    /// Organic matter, tenths of a percent. Over 200 (20 %) is peat.
    pub humus: Vec<u16>,
    /// Acidity as pH times ten: 45 is sour peat, 80 is chalky.
    pub ph: Vec<u8>,
    /// Salt, 0 (none) to 255 (a crust nothing grows on).
    pub salt: Vec<u8>,
    /// How much it could feed plants, 0..=255, all of the above taken together.
    pub fertility: Vec<u8>,
    /// What kind of soil it is, from its parent rock and history.
    pub kind: Vec<SoilKind>,
}

/// A soil by its parent rock and history. Each kind drains water in its own way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SoilKind {
    /// Bare rock, or a skin too thin to name.
    Thin,
    /// Ordinary brown earth: what most rock weathers into.
    #[default]
    Loam,
    /// Peat: dead plants piled up where the ground never dries.
    Peat,
    /// Red earth on volcanic rock where water drains away: iron rusted red, crumbly, quick to
    /// soak up rain and quick to dry.
    RedEarth,
    /// Black cracking clay on volcanic ground where water gathers ("black cotton soil"): swells
    /// shut when wet, so rain lies on it; splits into deep cracks when it dries.
    BlackClay,
    /// River silt laid by floods along the banks: deep, layered, rich.
    RiverSilt,
    /// A white salt crust near still water in dry ground: groundwater rises and leaves its salt.
    SaltCrust,
    /// A grey-white soda crust near lakes in volcanic country: the same, but the salt is soda
    /// washed out of lava and ash, so the ground is caustic.
    SodaCrust,
    /// Calcrete: in dry ground, lime carried down by rain cements into a pale hard pan under a
    /// thin soil. Roots stop at the pan and water perches on it.
    Calcrete,
    /// Sand on a gently sloping lake shore: the waves wash the finer stuff away and leave it
    /// clean, pale and loose. Water runs straight through it.
    Sand,
}

/// Below this yearly mean warmth (°C), waterlogged ground builds peat (the plants' cold
/// country, see `life::plants`) ...
const COLD_BOG_C: f64 = 8.0;
/// ... where the water table is nearer than this, cm.
const COLD_BOG_TABLE_CM: u16 = 50;

/// Open water deeper than this, cm, raises waves enough to wash a beach.
const WAVE_LAKE_CM: u16 = 200;

/// A shore steeper than this (rise over run) is stony: the waves take the sand off it.
const SAND_SLOPE: f64 = 0.08;

impl SoilKind {
    pub const ALL: [SoilKind; 10] = [
        SoilKind::Thin,
        SoilKind::Loam,
        SoilKind::Peat,
        SoilKind::RedEarth,
        SoilKind::BlackClay,
        SoilKind::RiverSilt,
        SoilKind::SaltCrust,
        SoilKind::SodaCrust,
        SoilKind::Calcrete,
        SoilKind::Sand,
    ];

    pub fn key(self) -> &'static str {
        match self {
            SoilKind::Thin => "thin",
            SoilKind::Loam => "loam",
            SoilKind::Peat => "peat",
            SoilKind::RedEarth => "red earth",
            SoilKind::BlackClay => "black clay",
            SoilKind::RiverSilt => "river silt",
            SoilKind::SaltCrust => "salt crust",
            SoilKind::SodaCrust => "soda crust",
            SoilKind::Calcrete => "calcrete",
            SoilKind::Sand => "sand",
        }
    }

    /// How water moves through it. See [`Drainage`].
    pub fn drainage(self) -> Drainage {
        let d = |intake, hold_share, drain, roots_cm| Drainage {
            intake,
            hold_share,
            drain,
            roots_cm,
        };
        match self {
            // Thin skins hold little anyway; loam and peat are the plain bucket.
            SoilKind::Thin | SoilKind::Loam | SoilKind::Peat => d(1.0, 1.0, 0.0, 150.0),
            // Crumbly and full of pores: takes all the rain and lets the extra through fast.
            SoilKind::RedEarth => d(1.0, 0.6, 0.5, 150.0),
            // Swollen shut it takes a third of the rain; the rest lies on top. What gets in
            // barely moves (the cracks are handled in the plants' water day).
            SoilKind::BlackClay => d(0.35, 1.0, 0.03, 150.0),
            SoilKind::RiverSilt => d(1.0, 0.85, 0.2, 150.0),
            // A crust seals the top: most rain runs off.
            SoilKind::SaltCrust | SoilKind::SodaCrust => d(0.45, 1.0, 0.05, 150.0),
            // A thin soil over the pan: roots stop at it and water perches on it.
            SoilKind::Calcrete => d(0.8, 1.0, 0.08, 45.0),
            // Loose sand holds little and lets the rest straight through.
            SoilKind::Sand => d(1.0, 0.4, 0.8, 150.0),
        }
    }

    /// Nutrients the kind adds or takes away, 0..=255 scale, applied as a [`Stat`] modifier.
    fn feeds(self) -> f64 {
        match self {
            SoilKind::BlackClay => 30.0,
            SoilKind::RiverSilt => 30.0,
            SoilKind::RedEarth => 10.0,
            SoilKind::Calcrete => -35.0,
            SoilKind::Sand => -30.0,
            _ => 0.0,
        }
    }
}

/// How a [`SoilKind`] takes in and lets go of water.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drainage {
    /// Share of the rain reaching the ground that soaks in once the top is wet; the rest runs
    /// off.
    pub intake: f64,
    /// Share of the root zone's full hold it keeps against gravity (field capacity).
    pub hold_share: f64,
    /// Share of the water above `hold_share` that drains away in a day.
    pub drain: f64,
    /// Deepest roots go, cm (a hard pan stops them).
    pub roots_cm: f64,
}

impl Soil {
    /// Silt share, percent: what is neither clay nor sand.
    pub fn silt(&self, i: usize) -> u8 {
        100 - self.clay[i] - self.sand[i]
    }

    /// Peat: soil that is mostly dead plants, from ground that never dries.
    pub fn is_peat(&self, i: usize) -> bool {
        self.humus[i] >= 200
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        for i in 0..self.depth.len() {
            h.write(&self.depth[i].to_le_bytes());
            h.write(&self.humus[i].to_le_bytes());
            h.write(&[
                self.clay[i],
                self.sand[i],
                self.ph[i],
                self.salt[i],
                self.fertility[i],
                self.kind[i] as u8,
            ]);
        }
    }
}

/// Sand share of the soil a rock makes, percent.
fn sand_of(rock: Rock) -> f64 {
    match rock {
        Rock::Granite => 65.0,
        Rock::Sandstone => 80.0,
        Rock::Shale => 15.0,
        Rock::Limestone => 25.0,
        Rock::Basalt => 20.0,
        Rock::Alluvium => 35.0,
        Rock::Evaporite => 30.0,
        Rock::Tuff => 40.0,
    }
}

/// pH times ten of fresh soil on a rock, before rain leaches it.
fn ph_of(rock: Rock) -> f64 {
    match rock {
        Rock::Limestone => 80.0,
        Rock::Basalt => 70.0,
        Rock::Shale => 66.0,
        Rock::Alluvium => 70.0,
        Rock::Evaporite => 82.0,
        Rock::Granite => 58.0,
        Rock::Sandstone => 58.0,
        Rock::Tuff => 72.0,
    }
}

/// Work out the soil of `land` (rock, relief, climate and water must be done).
pub fn soil(land: &Land) -> Soil {
    let n = land.size * land.size;
    let w = &land.water;
    let c = &land.climate;
    let mut s = Soil {
        depth: vec![0; n],
        clay: vec![0; n],
        sand: vec![0; n],
        humus: vec![0; n],
        ph: vec![0; n],
        salt: vec![0; n],
        fertility: vec![0; n],
        kind: vec![SoilKind::Thin; n],
    };
    for i in 0..n {
        if land.is_sea(i) {
            continue;
        }
        let rock = land.rock[i];
        let rain = c.rain[i] as f64;
        let warm = (c.temp[i] as f64 / 10.0).max(0.0);
        let aridity = c.aridity(i) as f64 / 1000.0;
        let slope = land.slope(i);
        let wet = w.table[i] < 30 || w.is(i, kind::MARSH | kind::POND);
        let flooded = w.is(i, kind::STREAM)
            || (land.rock[i] == Rock::Alluvium && w.table[i] < 150 && slope < 0.03);

        // Depth: rock breaks down faster where it is warm and wet; slopes carry it away.
        // Cliffs too steep to hold anything are bare.
        let make = rock.weathering() * (rain / 600.0).min(2.0) * (0.4 + warm / 25.0);
        let keep = 0.02 + slope * slope * 4.0;
        let mut depth = 8.0 * make / keep;
        if slope > rock_hold(rock) {
            depth = 0.0;
        }
        // Silt laid by water is soil already.
        depth += land.sediment[i] as f64;
        let depth = depth.min(400.0);

        // Texture: what the rock weathers into; water sorts it, leaving clay in still water
        // and sand where it runs fast.
        let mut clay = rock.clay() as f64;
        let mut sand = sand_of(rock);
        if wet {
            clay += 15.0;
            sand -= 15.0;
        }
        if w.is(i, kind::STREAM) {
            clay -= 10.0;
            sand += 20.0;
        }
        // Long weathering in warm wet places turns more of it to clay.
        clay += (make - 1.0).max(0.0) * 8.0;
        let clay = clay.clamp(3.0, 70.0);
        let sand = sand.clamp(3.0, 95.0 - clay);

        // Organic matter: what this climate grows, kept longer where it is cool and wet,
        // most of all where the ground never dries.
        let grow = aridity.min(1.2) * (0.3 + warm / 20.0).min(1.3);
        let rot = 0.4 + warm / 15.0;
        let mut humus = 25.0 * grow / rot;
        if wet {
            humus = humus * 4.0 + 60.0;
        }
        if w.is(i, kind::MARSH) && warm < 14.0 {
            humus += 200.0;
        }
        // In cold country, ground waterlogged to near the surface builds peat even without
        // standing water: the bog moss keeps it sour and cold, and nothing rots.
        if warm < COLD_BOG_C
            && w.table[i] < COLD_BOG_TABLE_CM
            && !w.is(i, kind::STREAM | kind::POND)
        {
            humus += 200.0;
        }
        if depth < 5.0 {
            humus *= 0.2;
        }
        let humus = humus.min(600.0);

        // Acidity: rain washes the bases out; peat is sour.
        let mut ph = ph_of(rock) - (rain - 500.0).max(0.0) / 60.0;
        if humus >= 200.0 {
            ph -= 12.0;
        }
        if aridity < 0.5 {
            ph += 5.0;
        }
        let ph = ph.clamp(40.0, 90.0);

        // Salt: where water has no way out, and where a dry sun pulls groundwater up and
        // leaves its salt behind.
        let mut salt = 0.0;
        if w.is(i, kind::SALT) {
            salt += 200.0;
        }
        if aridity < 0.6 && w.table[i] < 150 {
            salt += (0.6 - aridity) * 300.0 * (1.0 - w.table[i] as f64 / 150.0);
        }
        if rock == Rock::Evaporite {
            salt += 120.0;
        }
        let salt = salt.min(255.0);

        // Fertility: nutrients from the rock, refreshed by floods, held by clay and humus,
        // washed out by heavy rain, spoiled by salt, sourness, waterlogging or thin soil.
        let mut fert = rock.nutrients() * 120.0;
        if flooded {
            fert += 70.0;
        }
        fert += clay.min(35.0) * 1.2 + humus.min(150.0) * 0.4;
        fert -= (rain - 900.0).max(0.0) / 20.0;
        fert -= salt * 0.8;
        fert -= (55.0 - ph).max(0.0) * 3.0;
        if wet {
            fert *= 0.6;
        }
        fert *= (depth / 60.0).min(1.0);
        let fert = fert.clamp(0.0, 255.0);

        s.depth[i] = depth.round() as u16;
        s.clay[i] = clay.round() as u8;
        s.sand[i] = sand.round() as u8;
        s.humus[i] = humus.round() as u16;
        s.ph[i] = ph.round() as u8;
        s.salt[i] = salt.round() as u8;
        s.fertility[i] = fert.round() as u8;
    }
    kinds(land, &mut s);
    s
}

/// Cells to the nearest cell where `at` holds, counting a step to any of the 8 neighbours as
/// one. `u16::MAX` where there is none.
fn steps_to(g: Grid, at: impl Fn(usize) -> bool) -> Vec<u16> {
    let mut d = vec![u16::MAX; g.len()];
    let mut q = VecDeque::new();
    for (i, v) in d.iter_mut().enumerate() {
        if at(i) {
            *v = 0;
            q.push_back(i);
        }
    }
    while let Some(i) = q.pop_front() {
        let next = d[i] + 1;
        for (j, _) in g.around(i) {
            if d[j] > next {
                d[j] = next;
                q.push_back(j);
            }
        }
    }
    d
}

/// Names each cell's soil from its parent rock and history, then lets the kind push on its
/// texture, salt, acidity and fertility.
fn kinds(land: &Land, s: &mut Soil) {
    let n = land.size();
    let g = Grid { n };
    let w = &land.water;
    let c = &land.climate;
    let cell_m = land.config.cell_m as f64;
    // How far, in metres, each cell is from running water and from still water.
    let metres = |d: u16| {
        if d == u16::MAX {
            f64::INFINITY
        } else {
            d as f64 * cell_m
        }
    };
    let river = steps_to(g, |i| w.is(i, kind::STREAM));
    let lake = steps_to(g, |i| w.is(i, kind::POND | kind::SALT) && w.depth[i] > 20);
    // Only open water deep and wide enough to raise waves washes a sandy shore; a bog pool
    // does not.
    let wave_lake = steps_to(g, |i| {
        w.is(i, kind::POND | kind::SALT) && w.depth[i] > WAVE_LAKE_CM
    });
    // The basin's rock: the share of solid rock that is lava or ash. Lakes and river silt in
    // volcanic country carry what weathered out of it.
    let solid: Vec<Rock> = (0..g.len())
        .filter(|&i| !land.is_sea(i) && !matches!(land.rock[i], Rock::Alluvium | Rock::Evaporite))
        .map(|i| land.rock[i])
        .collect();
    let volcanic = solid.iter().filter(|r| r.volcanic()).count() as f64 / solid.len().max(1) as f64;

    for i in 0..g.len() {
        if land.is_sea(i) {
            continue;
        }
        let rock = land.rock[i];
        let aridity = c.aridity(i) as f64 / 1000.0;
        let slope = land.slope(i);
        let table = w.table[i] as f64;
        let open_water = w.is(i, kind::STREAM | kind::POND);
        // Volcanic parent: lava or ash in place, or silt washed off a volcanic basin.
        let from_lava = rock.volcanic() || (rock == Rock::Alluvium && volcanic > 0.5);
        // Lime: what basalt, ash and limestone give up as they weather.
        let limey = from_lava || matches!(rock, Rock::Limestone | Rock::Shale);
        // Rain gathers rather than runs off: flat ground, or a hollow.
        let gathers = slope < 0.035;

        let beach =
            !open_water && metres(wave_lake[i]) <= 16.0 && slope < SAND_SLOPE && table < 100.0;
        let k = if s.depth[i] < 8 {
            SoilKind::Thin
        } else if beach && aridity >= 0.4 && rock != Rock::Evaporite && s.salt[i] < 150 {
            // Within the waves' reach of a lake, on a gentle shore: the waves wash it to sand
            // before peat can build.
            SoilKind::Sand
        } else if s.is_peat(i) {
            SoilKind::Peat
        } else if rock == Rock::Evaporite || s.salt[i] >= 150 {
            // A salt flat; in volcanic country its salt is soda.
            if volcanic > 0.5 {
                SoilKind::SodaCrust
            } else {
                SoilKind::SaltCrust
            }
        } else if !open_water && aridity < 0.4 && metres(lake[i]) <= 28.0 && table < 120.0 {
            // Groundwater pulled up by the sun at a lake's edge leaves its salts.
            if volcanic > 0.5 {
                SoilKind::SodaCrust
            } else {
                SoilKind::SaltCrust
            }
        } else if beach {
            // Within the waves' reach of a lake, on a gentle shore.
            SoilKind::Sand
        } else if rock == Rock::Alluvium && metres(river[i]) <= 24.0 {
            SoilKind::RiverSilt
        } else if from_lava && gathers && table < 250.0 {
            SoilKind::BlackClay
        } else if limey && aridity < 0.45 && gathers && table >= 250.0 {
            SoilKind::Calcrete
        } else if rock.volcanic() {
            SoilKind::RedEarth
        } else if from_lava && gathers {
            SoilKind::BlackClay
        } else {
            SoilKind::Loam
        };
        s.kind[i] = k;

        // The kind pushes on the numbers worked out above.
        let (mut clay, mut sand) = (s.clay[i] as f64, s.sand[i] as f64);
        let mut ph = s.ph[i] as f64;
        let mut salt = s.salt[i] as f64;
        match k {
            SoilKind::BlackClay => {
                clay = clay.max(55.0);
                sand = sand.min(15.0);
                ph = ph.max(75.0);
            }
            SoilKind::RedEarth => {
                clay += 10.0;
                ph -= 4.0;
            }
            SoilKind::RiverSilt => {
                clay = clay.min(22.0);
                sand = sand.clamp(20.0, 35.0);
            }
            SoilKind::SaltCrust => salt = salt.max(180.0),
            SoilKind::SodaCrust => {
                salt = salt.max(150.0);
                ph = 98.0;
            }
            SoilKind::Calcrete => ph = ph.max(82.0),
            SoilKind::Sand => {
                clay = clay.min(5.0);
                sand = sand.max(88.0);
            }
            _ => {}
        }
        let clay = clay.clamp(3.0, 70.0);
        let sand = sand.clamp(3.0, 97.0 - clay);
        let fert = Stat::new(s.fertility[i] as f64)
            .with(k.key(), Op::Add(k.feeds()))
            .with("salt", Op::Add(-(salt - s.salt[i] as f64).max(0.0) * 0.8))
            .with("range", Op::Clamp(0.0, 255.0))
            .value();
        s.clay[i] = clay.round() as u8;
        s.sand[i] = sand.round() as u8;
        s.ph[i] = ph.round().clamp(40.0, 100.0) as u8;
        s.salt[i] = salt.round().min(255.0) as u8;
        s.fertility[i] = fert.round() as u8;
    }
}

/// Where things worth digging up lie, from the geology. Each kind has its own rule; a patchy
/// noise field decides which of the places the rule allows actually have it.
pub fn deposits(land: &Land, rng: &mut Rng) -> Vec<u8> {
    let n = land.size;
    let g = Grid { n };
    let w = &land.water;
    let s = &land.soil;
    let patch = |rng: &mut Rng| fbm(n, rng, &[(n / 10 + 1, 0.7), (n / 30 + 1, 0.3)]);
    let (p_flint, p_copper, p_obsidian, p_tin) = (patch(rng), patch(rng), patch(rng), patch(rng));
    // How much of each stream's catchment is granite: tin washes down from it.
    let h: Vec<f64> = (0..g.len()).map(|i| land.height_m(i)).collect();
    let d = drain(g, &h, &land.outlets());
    let granite: Vec<f64> = (0..g.len())
        .map(|i| (land.rock[i] == Rock::Granite) as u8 as f64)
        .collect();
    let up_granite = d.accumulate(&granite);
    let area = d.accumulate(&vec![1.0; g.len()]);
    let fault = |i: usize| land.has(i, super::flag::FAULT);

    let mut out = vec![0u8; g.len()];
    for (i, o) in out.iter_mut().enumerate() {
        if land.is_sea(i) {
            continue;
        }
        let rock = land.rock[i];
        if rock == Rock::Limestone && p_flint[i] > 0.55 {
            *o |= deposit::FLINT;
        }
        if s.clay[i] >= 40 && (rock == Rock::Shale || w.table[i] < 50) && s.depth[i] > 30 {
            *o |= deposit::CLAY;
        }
        if s.salt[i] >= 150 {
            *o |= deposit::SALT;
        }
        let old_crust = |j: usize| matches!(land.rock[j], Rock::Granite | Rock::Basalt);
        if fault(i) && (old_crust(i) || g.around(i).any(|(j, _)| old_crust(j))) && p_copper[i] > 0.6
        {
            *o |= deposit::COPPER;
        }
        if land.has(i, super::flag::VOLCANIC) && p_obsidian[i] > 0.65 {
            *o |= deposit::OBSIDIAN;
        }
        if w.is(i, kind::STREAM) && up_granite[i] > 0.3 * area[i] && p_tin[i] > 0.7 {
            *o |= deposit::TIN;
        }
    }
    out
}

/// The steepest slope a rock keeps any soil on.
fn rock_hold(rock: Rock) -> f64 {
    match rock {
        // Loose ground is soil already, however steep.
        Rock::Alluvium | Rock::Evaporite => f64::INFINITY,
        _ => (rock.talus() * 0.9).min(1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::land::LandConfig;
    use we_core::prelude::Rng;

    #[test]
    fn rift_soils_come_from_rock_and_history() {
        let land = Land::generate(LandConfig::rift_floor(), &mut Rng::from_seed(3));
        let s = &land.soil;
        let count = |k: SoilKind| s.kind.iter().filter(|&&x| x == k).count();
        // The volcanic catena, river silt, lake crust and dry-ground calcrete all appear.
        for k in [
            SoilKind::RedEarth,
            SoilKind::BlackClay,
            SoilKind::RiverSilt,
            SoilKind::Calcrete,
        ] {
            assert!(count(k) > 50, "{} only {}", k.key(), count(k));
        }
        assert!(count(SoilKind::SodaCrust) + count(SoilKind::SaltCrust) > 50);
        // Volcanic country: lake salts are soda, never common salt.
        assert_eq!(count(SoilKind::SaltCrust), 0);
        for i in 0..s.kind.len() {
            match s.kind[i] {
                SoilKind::RedEarth => assert!(land.rock[i].volcanic()),
                SoilKind::RiverSilt => assert_eq!(land.rock[i], Rock::Alluvium),
                SoilKind::BlackClay => assert!(s.clay[i] >= 55 && land.slope(i) < 0.035),
                SoilKind::SodaCrust => assert!(s.ph[i] > 90 && s.salt[i] >= 150),
                _ => {}
            }
        }
        // Red earth lets water through fast; black clay holds it and sheds rain.
        let (red, black) = (
            SoilKind::RedEarth.drainage(),
            SoilKind::BlackClay.drainage(),
        );
        assert!(red.drain > black.drain * 5.0 && black.intake < red.intake);
    }

    #[test]
    fn a_wet_valley_has_no_crusts_or_calcrete() {
        let cfg = LandConfig {
            rain_mm: 1100,
            ..LandConfig::patch()
        };
        let land = Land::generate(cfg, &mut Rng::from_seed(5));
        for &k in &land.soil.kind {
            assert!(!matches!(
                k,
                SoilKind::Calcrete | SoilKind::SodaCrust | SoilKind::RedEarth | SoilKind::BlackClay
            ));
        }
    }

    #[test]
    fn floodplains_are_deeper_and_richer_than_ridges() {
        let cfg = LandConfig {
            size: 64,
            erosion_steps: 60,
            ..LandConfig::valley()
        };
        let land = Land::generate(cfg, &mut Rng::from_seed(9));
        let s = &land.soil;
        let mean = |pick: &dyn Fn(usize) -> bool, of: &dyn Fn(usize) -> f64| {
            let cells: Vec<usize> = (0..s.depth.len()).filter(|&i| pick(i)).collect();
            assert!(!cells.is_empty());
            cells.iter().map(|&i| of(i)).sum::<f64>() / cells.len() as f64
        };
        let plain = |i: usize| land.rock[i] == Rock::Alluvium;
        let ridge = |i: usize| land.rock[i] == Rock::Limestone;
        let depth = |i: usize| s.depth[i] as f64;
        let fert = |i: usize| s.fertility[i] as f64;
        assert!(mean(&plain, &depth) > mean(&ridge, &depth));
        assert!(mean(&plain, &fert) > mean(&ridge, &fert));
        for i in 0..s.depth.len() {
            assert!(s.clay[i] as u32 + s.sand[i] as u32 <= 100);
        }
    }
}
