//! The ground an arena runs on: a real world grown by the normal sim, then held at one day's
//! weather while brains are tried on it. Plants still grow back, day by day, by the world's
//! own rule.

use we_core::prelude::*;
use we_world::land::{Land, LandConfig, LandPlugin};
use we_world::life::animals::fields::Fields;
use we_world::life::animals::{Animals, AnimalsPlugin, drinkable};
use we_world::life::plants::{Growth, Plants, PlantsConfig, PlantsPlugin};
use we_world::weather::{Calendar, DAYS_PER_MONTH, Weather, WeatherPlugin};

/// Which world to grow.
#[derive(Clone, Debug)]
pub struct Ground {
    pub seed: u64,
    /// Cells across (the game plays on 136, about 544 m).
    pub cells: u32,
    /// Years plants grow before the run (the normal spin-up).
    pub plant_years: u32,
    /// Month to stop in (0 = January), or `None` for the driest one.
    pub month: Option<u32>,
}

impl Default for Ground {
    fn default() -> Self {
        Ground {
            seed: 85,
            cells: 136,
            plant_years: 60,
            month: None,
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

/// Grow the world of `g` the way the game does (rift floor, weather, plants, the animals of
/// the country) and run it to the middle of its chosen month.
pub fn grow(g: &Ground) -> Frozen {
    let mut sim: Sim<NoGame> = SimBuilder::new(g.seed)
        .add_plugin(LandPlugin {
            config: LandConfig::rift_floor().grown_to(g.cells),
        })
        .add_plugin(WeatherPlugin::default())
        .add_plugin(PlantsPlugin {
            config: PlantsConfig {
                spin_up_years: g.plant_years,
            },
        })
        .add_plugin(AnimalsPlugin)
        .build();
    let month = g
        .month
        .unwrap_or_else(|| driest_month(sim.world().resource::<Land>()));
    let per_day = sim.world().resource::<Calendar>().ticks_per_day.max(1) as u64;
    // Into the second year, so the world has lived a full year under its own weather.
    let days = 360 + month as u64 * DAYS_PER_MONTH as u64 + DAYS_PER_MONTH as u64 / 2;
    sim.run(days * per_day);
    let land = sim.world().resource::<Land>().clone();
    let weather = sim.world().resource::<Weather>().clone();
    let plants = sim.world().resource::<Plants>().clone();
    let fields = sim.world().resource::<Animals>().fields.clone();
    let m = weather.month as usize;
    let nearest_water = nearest(&land, |i| drinkable(&land, i, m));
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

/// For every cell, the nearest cell (straight line) where `is` holds.
fn nearest(land: &Land, is: impl Fn(usize) -> bool) -> Vec<usize> {
    let n = land.size();
    let found: Vec<usize> = (0..n * n).filter(|&i| is(i)).collect();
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
