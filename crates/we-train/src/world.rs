//! The ground an arena runs on: a real world grown by the normal sim, then held at one day's
//! weather while brains are tried on it. Plants still grow back, day by day, by the world's
//! own rule. One world can be held at several days of its year (deep winter, spring, summer,
//! autumn), so the same brains live through every season.

use we_core::prelude::*;
use we_world::land::{Land, LandConfig, LandPlugin};
use we_world::life::animals::fields::Fields;
use we_world::life::animals::{Animals, AnimalsPlugin};
use we_world::life::plants::{Growth, Plants, PlantsConfig, PlantsPlugin};
use we_world::weather::{Calendar, DAYS_PER_MONTH, Weather, WeatherPlugin};

/// Which land.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Map {
    /// The rift floor, `cells` across.
    RiftFloor,
    /// The north shore, `cells` across.
    NorthShore,
    /// The drawn northern sandbox (its own size).
    Sandbox,
}

impl Map {
    pub fn parse(name: &str) -> Option<Map> {
        Some(match name {
            "rift-floor" => Map::RiftFloor,
            "north-shore" => Map::NorthShore,
            "sandbox" => Map::Sandbox,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Map::RiftFloor => "rift floor",
            Map::NorthShore => "north shore",
            Map::Sandbox => "sandbox",
        }
    }

    fn config(self, cells: u32) -> LandConfig {
        match self {
            Map::RiftFloor => LandConfig::rift_floor().grown_to(cells),
            Map::NorthShore => LandConfig::north_shore().grown_to(cells),
            Map::Sandbox => LandConfig::sandbox(),
        }
    }
}

/// Which world to grow.
#[derive(Clone, Debug)]
pub struct Ground {
    pub map: Map,
    pub seed: u64,
    /// Cells across (the game plays on 136, about 544 m).
    pub cells: u32,
    /// Years plants grow before the run (the normal spin-up).
    pub plant_years: u32,
    /// Months to hold the world in (0 = January); empty for the driest one.
    pub months: Vec<u32>,
}

impl Default for Ground {
    fn default() -> Self {
        Ground {
            map: Map::RiftFloor,
            seed: 85,
            cells: 136,
            plant_years: 60,
            months: Vec::new(),
        }
    }
}

/// A grown world held at one day: everything an arena reads, and the plants and fields it
/// starts each run from.
#[derive(Clone)]
pub struct Frozen {
    pub land: Land,
    pub weather: Weather,
    pub plants: Plants,
    pub fields: Fields,
    /// 0 = January.
    pub month: usize,
    /// Per cell: the nearest cell with water to drink, or `usize::MAX` if none.
    pub nearest_water: Vec<usize>,
    /// How plants grow back day by day on this land.
    pub growth: Growth,
}

/// The month with the least rain over the land.
pub fn driest_month(land: &Land) -> u32 {
    let n = land.size() * land.size();
    let mut best = (u64::MAX, 0);
    for m in 0..12 {
        let rain: u64 = (0..n)
            .filter(|&i| !land.is_sea(i))
            .map(|i| land.climate.month_rain(i, m) as u64)
            .sum();
        if rain < best.0 {
            best = (rain, m as u32);
        }
    }
    best.1
}

/// Grow the world of `g` the way the game does (its land, weather, plants, the animals of the
/// country) and hold it in the middle of each of its months, in the order given (each month
/// in the world's second year, or third when it comes before the one held last). With no
/// months, the driest.
pub fn grow(g: &Ground) -> Vec<Frozen> {
    let mut sim: Sim<NoGame> = SimBuilder::new(g.seed)
        .add_plugin(LandPlugin {
            config: g.map.config(g.cells),
        })
        .add_plugin(WeatherPlugin::default())
        .add_plugin(PlantsPlugin {
            config: PlantsConfig {
                spin_up_years: g.plant_years,
            },
        })
        .add_plugin(AnimalsPlugin)
        .build();
    let months = if g.months.is_empty() {
        vec![driest_month(sim.world().resource::<Land>())]
    } else {
        g.months.clone()
    };
    let per_day = sim.world().resource::<Calendar>().ticks_per_day.max(1) as u64;
    let mut out = Vec::new();
    // Into the second year, so the world has lived a full year under its own weather.
    let mut day = 0u64;
    let mut year = 1u64;
    for &month in &months {
        let mut at = year * 360 + month as u64 * DAYS_PER_MONTH as u64 + DAYS_PER_MONTH as u64 / 2;
        if at <= day {
            year += 1;
            at += 360;
        }
        sim.run((at - day) * per_day);
        day = at;
        out.push(freeze(&sim));
    }
    out
}

fn freeze(sim: &Sim<NoGame>) -> Frozen {
    let land = sim.world().resource::<Land>().clone();
    let weather = sim.world().resource::<Weather>().clone();
    let plants = sim.world().resource::<Plants>().clone();
    let fields = sim.world().resource::<Animals>().fields.clone();
    let m = weather.month as usize;
    let nearest_water = we_world::life::animals::think::nearest_water(&land, m);
    let growth = Growth::new(&land);
    Frozen {
        land,
        weather,
        plants,
        fields,
        month: m,
        nearest_water,
        growth,
    }
}
