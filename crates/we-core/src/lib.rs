//! World-engine core: time and ticks, stable ids, seeded randomness, the command queue and log,
//! replays, state hashes, and [`stat::Stat`]: a number that conditions push on. Knows nothing about people or
//! about anything built on top of it.
//!
//! The one rule: dependencies point down only. Games import the engine; the engine never imports
//! a game.

pub mod command;
pub mod hash;
pub mod log;
pub mod rng;
pub mod sim;
pub mod stat;
pub mod time;

pub use bevy_ecs;

pub mod prelude {
    pub use crate::command::{Body, Command, EngineCmd, GameCommand, Inbox, NoGame, Source};
    pub use crate::hash::StateHasher;
    pub use crate::log::CommandLog;
    pub use crate::rng::{Dice, Rng, WorldSeed};
    pub use crate::sim::{IdAllocator, Phase, Plugin, Sim, SimApp, SimBuilder, StableId, Stream};
    pub use crate::stat::{Op, Stat};
    pub use crate::time::{FixedClock, Tick};
    pub use bevy_ecs::prelude::*;
}
