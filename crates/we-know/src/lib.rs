//! Know-how: what people know how to do, held only in their heads.
//!
//! Nobody's know-how is stored anywhere but in a living person. It grows by doing the work, by
//! watching someone who does it well, and by being taught as a child. It goes when the last
//! person who holds it dies, and comes back only if someone finds it again on their own, which
//! is rare. A craft held by the band for long enough becomes a tradition, and a master of a
//! tradition can be put forward to lead.
//!
//! - [`Craft`] and [`Know`]: the crafts and one person's level in each.
//! - [`band`]: know-how living on top of the stand-in band from `we-genes`, year by year.
//! - [`report`]: the know-how report (`cargo run -p we-know --release -- --report DIR`).

pub mod band;
pub mod report;

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};
use we_genes::traits::Trait;

/// A kind of know-how.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Craft {
    /// Making and keeping a fire.
    Fire,
    /// Felling, splitting and building with wood.
    Wood,
    /// Fishing: lines, nets, where and when.
    Fish,
    /// Sowing, keeping and reaping a field.
    Plant,
}

/// Every craft, in [`Know`] order.
pub const CRAFTS: [Craft; 4] = [Craft::Fire, Craft::Wood, Craft::Fish, Craft::Plant];
/// How many crafts there are.
pub const CRAFT_COUNT: usize = CRAFTS.len();

/// A level from which a person can do the craft at all.
pub const KNOWS: f32 = 0.2;
/// A level from which a person does it well, and can hold it for the band.
pub const SKILLED: f32 = 0.6;
/// A level of mastery.
pub const MASTER: f32 = 0.9;

impl Craft {
    pub fn name(self) -> &'static str {
        match self {
            Craft::Fire => "fire",
            Craft::Wood => "wood",
            Craft::Fish => "fishing",
            Craft::Plant => "planting",
        }
    }

    /// The inclination that gives a head start at learning it.
    pub fn gift(self) -> Trait {
        match self {
            Craft::Fire | Craft::Plant => Trait::Hearth,
            Craft::Wood => Trait::Craft,
            Craft::Fish => Trait::Sea,
        }
    }

    /// How easily a person who has never seen it finds it out alone: chance a year for a grown
    /// person of usual curiosity. Wood is there to be picked up; a field is not.
    pub fn found_alone(self) -> f32 {
        match self {
            Craft::Fire => 0.0004,
            Craft::Wood => 0.002,
            Craft::Fish => 0.001,
            Craft::Plant => 0.0002,
        }
    }
}

/// One person's level in each craft, 0 (never seen it) to 1 (as good as anyone gets), in
/// [`CRAFTS`] order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Know(pub [f32; CRAFT_COUNT]);

impl Know {
    pub fn level(&self, c: Craft) -> f32 {
        self.0[c as usize]
    }

    pub fn knows(&self, c: Craft) -> bool {
        self.level(c) >= KNOWS
    }
}
