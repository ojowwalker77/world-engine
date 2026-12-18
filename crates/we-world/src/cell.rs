//! One cell as everything outside the sim sees it, worked out in one place.
//!
//! The sim keeps its facts in separate stores (land, water, soil, weather, plants). Views, sound
//! and other plugins need the same few answers about a cell: is it wet, how much water stands on
//! it, is there snow, did it burn. Each answer is written once here, and every reader calls it,
//! so a rule cannot drift apart between the view, the sound and the sim. When a new condition
//! changes a cell (wind, ice, a new kind of water), it joins [`Cell`] and every reader sees it.
//!
//! Rules here only read. A rule that changes the world lives in its own plugin and writes its
//! own store; this module just answers what that store means for a cell.

use crate::land::Land;
use crate::land::rock::Rock;
use crate::land::soil::SoilKind;
use crate::land::water::kind;
use crate::life::plants::{self, Layer, Plants};
use crate::weather::Weather;
use we_core::stat::{Op, Stat};

/// Ground wet at the surface the year round: in or beside water that never dries up (the sea,
/// a stream, pond, marsh or spring that is not seasonal).
pub fn soaked(land: &Land, i: usize) -> bool {
    land.is_sea(i)
        || land
            .water
            .is(i, kind::STREAM | kind::POND | kind::MARSH | kind::SPRING)
            && !land.water.is(i, kind::SEASONAL)
}

/// Ground that stays green through the dry months: the water table within reach of roots
/// (under 1.2 m), a marsh or a spring.
pub fn stays_green(land: &Land, i: usize) -> bool {
    land.water.table[i] < 120 || land.water.is(i, kind::MARSH | kind::SPRING)
}

/// Bedrock shows at the surface: no soil to speak of (under 5 cm), or a thin skin of it (under
/// 25 cm) on ground steeper than one in two, where it lies only in pockets between the rock.
/// River sediment and ground under water never count.
pub fn bare_rock(land: &Land, i: usize) -> bool {
    let depth = land.soil.depth[i];
    let thin = depth < 5 || (depth < 25 && land.slope(i) > 0.5);
    thin && land.rock[i] != Rock::Alluvium
        && !land
            .water
            .is(i, kind::STREAM | kind::POND | kind::MARSH | kind::SALT)
}

/// How deep running water is for a flow, cm. Depth grows as about flow^0.4, as rivers do
/// (Leopold and Maddock's hydraulic geometry): about 10 cm at 50 l/s. Under 2 l/s it is a
/// trickle that does not cover the bed.
pub fn stream_depth_cm(flow_l_s: u32) -> f64 {
    let m3 = flow_l_s as f64 / 1000.0;
    if m3 >= 0.002 {
        30.0 * m3.powf(0.4)
    } else {
        0.0
    }
}

/// What the soil of cell `i` could feed plants, 0..=255: the soil's own fertility, plus the
/// nutrients weathered ash has added.
pub fn fertility(land: &Land, weather: Option<&Weather>, i: usize) -> f64 {
    let mut f = Stat::new(land.soil.fertility[i] as f64);
    if let Some(w) = weather {
        f.push("weathered ash", Op::Add(w.ash.rich_points(i)));
    }
    f.with("fertility scale", Op::Clamp(0.0, 255.0)).value()
}

/// What a cell is on a given day, in plain terms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub rock: Rock,
    /// What kind of soil it is (red earth, black clay, river silt, a salt crust...).
    pub soil: SoilKind,
    /// Soil over the rock, cm.
    pub soil_cm: f64,
    /// Sand and clay shares of the soil, percent.
    pub sand: f64,
    pub clay: f64,
    /// Organic matter, percent.
    pub humus: f64,
    /// Depth down to the water table, cm.
    pub table_cm: f64,
    /// Water [`kind`] flags.
    pub kind: u8,
    /// Water standing or running over the ground this month, cm: the land's water level
    /// (a pond's depth or the stream's), before any flood.
    pub water_cm: f64,
    /// Flood water on top of that today, cm.
    pub flood_cm: f64,
    /// Snow lying, mm of water.
    pub snow_mm: f64,
    /// Ice on the water today, cm. Only means something where there is water: see
    /// [`Cell::ice_on_water_cm`].
    pub ice_cm: f64,
    /// Wind near the ground on this cell today, m/s.
    pub wind_ms: f64,
    /// Air temperature today, °C.
    pub temp_c: f64,
    /// Fire: 0 unburnt, 255 burning now, otherwise days since it burned.
    pub burn: u8,
    /// Water in the root zone as a share of what it holds, 0..1 (none without plants).
    pub roots_wet: Option<f64>,
    /// Ground-layer plant cover (grass, reed), 0..1.
    pub stems: f64,
    /// Dust the wind lifts off this cell today, 0..1.
    pub dust: f64,
    /// Volcanic ash lying on the ground, mm.
    pub ash_mm: f64,
    /// Sunlight the ash in the air takes today, 0..1.
    pub ash_sky: f64,
    /// What the soil could feed plants, 0..=255: the soil's own, plus what weathered ash has
    /// added and the rain not yet leached.
    pub fertility: f64,
}

impl Cell {
    /// Reads cell `i`. Weather and plants are optional so bare land can still be asked about;
    /// without weather it is a mild July day.
    pub fn at(land: &Land, weather: Option<&Weather>, plants: Option<&Plants>, i: usize) -> Self {
        let soil = &land.soil;
        let water = &land.water;
        let month = weather.map_or(6, |w| w.month as usize % 12);
        Cell {
            rock: land.rock[i],
            soil: soil.kind[i],
            soil_cm: soil.depth[i] as f64,
            sand: soil.sand[i] as f64,
            clay: soil.clay[i] as f64,
            humus: soil.humus[i] as f64 / 10.0,
            table_cm: water.table[i] as f64,
            kind: water.kind[i],
            water_cm: water.level[i][month] as f64,
            flood_cm: weather.map_or(0.0, |w| w.flood.get(i).copied().unwrap_or(0) as f64),
            snow_mm: weather.map_or(0.0, |w| w.snow[i] as f64),
            ice_cm: weather.map_or(0.0, |w| w.ice[i] as f64),
            wind_ms: weather.map_or(0.0, |w| w.wind_here[i] as f64 / 10.0),
            temp_c: weather.map_or(15.0, |w| w.temperature as f64 / 10.0),
            burn: weather.map_or(0, |w| w.burn[i]),
            roots_wet: plants.map(|p| p.wetness(i).clamp(0.0, 1.0)),
            stems: plants.map_or(0.0, |p| {
                p.layer(Layer::Ground, i) as f64 / plants::FULL as f64
            }),
            dust: weather.map_or(0.0, |w| w.dust[i] as f64 / 255.0),
            ash_mm: weather.map_or(0.0, |w| w.ash.lying_mm(i)),
            ash_sky: weather.map_or(0.0, |w| w.ash.sky as f64 / 1000.0),
            fertility: fertility(land, weather, i),
        }
    }

    pub fn is(&self, k: u8) -> bool {
        self.kind & k != 0
    }

    /// All the water over the ground today, cm.
    pub fn water_over_cm(&self) -> f64 {
        self.water_cm + self.flood_cm
    }

    /// How wet the top of the ground is, 0 (dust dry) to 1 (soaked): a near water table, a
    /// marsh, a full root zone after rain, or water over it.
    pub fn surface_wet(&self) -> f64 {
        let table = (1.0 - self.table_cm / 120.0).clamp(0.0, 1.0);
        let marsh = if self.is(kind::MARSH) { 0.9 } else { 0.0 };
        let roots = self.roots_wet.unwrap_or(0.0) * 0.8;
        let under = if self.flood_cm > 0.0 { 1.0 } else { 0.0 };
        table.max(marsh).max(roots).max(under)
    }

    /// Ice lying on water over the ground, cm (0 where there is no water to hold it).
    pub fn ice_on_water_cm(&self) -> f64 {
        if self.water_over_cm() > 0.0 {
            self.ice_cm
        } else {
            0.0
        }
    }

    pub fn is_burning(&self) -> bool {
        self.burn == 255
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_depth_follows_flow() {
        assert_eq!(stream_depth_cm(1), 0.0);
        let d = stream_depth_cm(50);
        assert!((9.0..12.0).contains(&d), "{d}");
        assert!(stream_depth_cm(500) > 2.0 * d);
    }

    #[test]
    fn reads_water_ice_and_wind_from_the_sim() {
        use crate::land::{LandConfig, LandPlugin};
        use crate::weather::{Calendar, WeatherPlugin};
        use we_core::prelude::*;
        let mut sim: Sim<NoGame> = SimBuilder::new(3)
            .add_plugin(LandPlugin {
                config: LandConfig {
                    size: 32,
                    erosion_steps: 20,
                    ..LandConfig::default()
                },
            })
            .add_plugin(WeatherPlugin {
                calendar: Calendar { ticks_per_day: 1 },
            })
            .build();
        for _ in 0..40 {
            sim.step();
        }
        let land = sim.world().resource::<Land>();
        let w = sim.world().resource::<Weather>();
        let m = w.month as usize % 12;
        for i in 0..land.rock.len() {
            let c = Cell::at(land, Some(w), None, i);
            assert_eq!(c.water_cm, land.water.level[i][m] as f64);
            assert_eq!(c.ice_cm, w.ice[i] as f64);
            assert_eq!(c.wind_ms, w.wind_here[i] as f64 / 10.0);
            if c.water_over_cm() == 0.0 {
                assert_eq!(c.ice_on_water_cm(), 0.0);
            }
        }
    }
}
