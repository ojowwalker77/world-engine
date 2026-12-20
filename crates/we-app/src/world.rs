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

/// A world being grown one day at a time: the sim, and the days it has recorded that are not
/// yet complete. A day is recorded as it begins; where the animals were through it is only known
/// once the next day begins, so a day is handed out one day late.
pub struct Growing {
    pub sim: Sim<NoGame>,
    hist: History,
    per_day: u64,
    /// Index of the oldest day still held (day 0 is the first day recorded).
    first: u32,
}

impl Growing {
    /// Build the sim and record its first day.
    pub fn new(spec: WorldSpec) -> (Scene, Self) {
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
        let sim: Sim<NoGame> = builder.build();
        let per_day = sim.world().resource::<Calendar>().ticks_per_day.max(1) as u64;
        let scene = Scene::new(sim.world().resource::<Land>());
        let mut g = Self {
            sim,
            hist: History::default(),
            per_day,
            first: 0,
        };
        g.sim.run(1);
        g.record();
        (scene, g)
    }

    fn record(&mut self) {
        self.hist.record(
            self.sim.world().resource::<Weather>(),
            self.sim.world().get_resource::<Plants>(),
        );
        if let Some(a) = self.sim.world().get_resource::<Animals>() {
            self.hist.record_animals(a);
        }
    }

    /// Index of the day the sim is in now (its record still lacks most of its animals).
    pub fn today(&self) -> u32 {
        self.first + self.hist.days.len() as u32 - 1
    }

    /// Run the sim one more day. Returns the day that is now complete (yesterday) and its index.
    pub fn next_day(&mut self) -> (u32, Day) {
        self.sim.run(self.per_day);
        self.record();
        // Keep only today: yesterday is complete and goes out.
        let done = self.hist.days.remove(0);
        let index = self.first;
        self.first += 1;
        (index, done)
    }

    /// Run the sim on to the start of day `index`, dropping the days before it unrecorded.
    pub fn skip_to(&mut self, index: u32) {
        while self.today() < index {
            self.next_day();
        }
    }
}

/// Grow the north shore and run it `days` days, keeping the last one. With animals, one more
/// day is run so the day kept holds where each animal was at every hour of it.
pub fn grow(spec: WorldSpec) -> Grown {
    let (scene, mut g) = Growing::new(spec);
    g.skip_to(spec.days);
    let hash = g.sim.state_hash();
    let day = if spec.animals {
        g.next_day().1
    } else {
        // Without animals there is nothing more to wait for.
        g.hist.days.pop().expect("today is recorded")
    };
    Grown { scene, day, hash }
}
