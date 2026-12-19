//! Grows a world and records it day by day, the same way the Godot bridge does, so the window
//! and the stills draw exactly what the sim produced.

use we_core::prelude::*;
use we_scene::{Day, History, Scene};
use we_world::land::{Land, LandConfig, LandPlugin};
use we_world::life::plants::{Plants, PlantsPlugin};
use we_world::weather::{Calendar, Weather, WeatherPlugin};

/// Which land to grow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldSpec {
    pub seed: u64,
    /// Cells per side of the north-shore sandbox (48 is its own size).
    pub land: u32,
    /// Days to run before drawing.
    pub days: u32,
    /// Grow the designed sandbox instead of the north shore (`land` is then ignored).
    pub sandbox: bool,
}

impl Default for WorldSpec {
    fn default() -> Self {
        Self {
            seed: 5,
            land: 48,
            days: 180,
            sandbox: false,
        }
    }
}

/// What the view draws: the land, the day it is showing, and the sim's hash at that day.
pub struct Grown {
    pub scene: Scene,
    pub day: Day,
    pub hash: u64,
}

/// Grow the north shore and run it `days` days, keeping the last one.
pub fn grow(spec: WorldSpec) -> Grown {
    let mut sim: Sim<NoGame> = SimBuilder::new(spec.seed)
        .add_plugin(LandPlugin {
            config: if spec.sandbox {
                LandConfig::sandbox()
            } else {
                LandConfig::north_shore().grown_to(spec.land)
            },
        })
        .add_plugin(WeatherPlugin::default())
        .add_plugin(PlantsPlugin::default())
        .build();
    let per_day = sim.world().resource::<Calendar>().ticks_per_day.max(1) as u64;
    let scene = Scene::new(sim.world().resource::<Land>());
    sim.run(1);
    let mut hist = History::default();
    hist.record(
        sim.world().resource::<Weather>(),
        sim.world().get_resource::<Plants>(),
    );
    for _ in 0..spec.days {
        sim.run(per_day);
        hist.record(
            sim.world().resource::<Weather>(),
            sim.world().get_resource::<Plants>(),
        );
    }
    let hash = sim.state_hash();
    let day = hist.days.pop().expect("at least day 0 is recorded");
    Grown { scene, day, hash }
}
