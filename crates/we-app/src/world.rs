//! Grows a world and records it day by day, the same way the Godot bridge does, so the window
//! and the stills draw exactly what the sim produced.

use we_core::prelude::*;
use we_scene::{Day, History, Scene};
use we_world::land::{Land, LandConfig, LandPlugin};
use we_world::life::animals::{Animals, AnimalsPlugin};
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
    /// Let animals come onto the land (they graze and browse the plants, so the plants differ).
    pub animals: bool,
}

impl Default for WorldSpec {
    fn default() -> Self {
        Self {
            seed: 5,
            land: 48,
            days: 180,
            sandbox: false,
            animals: true,
        }
    }
}

/// What the view draws: the land, the day it is showing, and the sim's hash at that day.
pub struct Grown {
    pub scene: Scene,
    pub day: Day,
    pub hash: u64,
}

/// Grow the north shore and run it `days` days, keeping the last one. With animals, one more
/// day is run so the day kept holds where each animal was at every hour of it.
pub fn grow(spec: WorldSpec) -> Grown {
    let mut builder = SimBuilder::new(spec.seed)
        .add_plugin(LandPlugin {
            config: if spec.sandbox {
                LandConfig::sandbox()
            } else {
                LandConfig::north_shore().grown_to(spec.land)
            },
        })
        .add_plugin(WeatherPlugin::default())
        .add_plugin(PlantsPlugin::default());
    if spec.animals {
        builder = builder.add_plugin(AnimalsPlugin);
    }
    let mut sim: Sim<NoGame> = builder.build();
    let per_day = sim.world().resource::<Calendar>().ticks_per_day.max(1) as u64;
    let scene = Scene::new(sim.world().resource::<Land>());
    let mut hist = History::default();
    let record = |sim: &Sim<NoGame>, hist: &mut History| {
        hist.record(
            sim.world().resource::<Weather>(),
            sim.world().get_resource::<Plants>(),
        );
        if let Some(a) = sim.world().get_resource::<Animals>() {
            hist.record_animals(a);
        }
    };
    sim.run(1);
    record(&sim, &mut hist);
    let extra = spec.animals as u32;
    let mut hash = 0;
    for d in 0..spec.days + extra {
        sim.run(per_day);
        record(&sim, &mut hist);
        if d + 1 == spec.days {
            hash = sim.state_hash();
        }
    }
    if spec.days == 0 {
        hash = sim.state_hash();
    }
    hist.days.truncate(spec.days as usize + 1);
    let day = hist.days.pop().expect("at least day 0 is recorded");
    Grown { scene, day, hash }
}
