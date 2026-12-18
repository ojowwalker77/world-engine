//! Soil: the skin of weathered rock, dead plants and river silt over the land, worked out from
//! what lies below it. Rock sets what the soil is made of and what nutrients it starts with;
//! warmth and rain set how fast rock breaks down and how much gets washed out; slope sets how
//! much stays put; water sets what is waterlogged, peaty or salty; floods bring fresh silt.
//!
//! No life yet, so "humus" here is what plants of this climate would leave: the layer above
//! will grow the actual plants. Same rule as the rest of the land: `+ - * / sqrt`, integers
//! stored.

use super::Land;
use super::grid::{Grid, drain, fbm};
use super::rock::{Rock, deposit};
use super::water::kind;
use we_core::hash::StateHasher;
use we_core::prelude::Rng;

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
    s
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
