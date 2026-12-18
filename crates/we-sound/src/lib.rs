//! Sound worked out from the world. Nothing here is recorded and nothing is picked per surface:
//! a sound is a contact between two things, carried through air to an ear, and every number
//! that shapes it comes from the sim.
//!
//! - [`ground`]: what a foot meets on a cell, read from the land, the weather and the plants.
//! - [`walker`]: what is stepping: weight, how hard its feet are, how its gait falls.
//! - [`step`]: footfalls built from those two, then the air between source and ear.
//! - [`stream`], [`rain`], [`thunder`]: water running, rain landing, lightning heard far off.
//! - [`wav`]: plain 16-bit WAV files, for listening outside the game.
//!
//! Sound only reads the world. It never writes back, so it cannot change a run or its replay.
//! Every render takes a seed, so the same seed gives the same samples.

pub mod dsp;
pub mod ground;
pub mod rain;
pub mod rules;
pub mod step;
pub mod stream;
pub mod thunder;
pub mod walker;
pub mod wav;

/// Samples per second.
pub const RATE: u32 = 44_100;

/// Small fast random numbers for grains and timing. Not the sim's generator: sound must never
/// draw from the world's stream.
#[derive(Clone, Debug)]
pub struct Noise(u32);

impl Noise {
    pub fn new(seed: u64) -> Self {
        let s = (seed ^ (seed >> 32)) as u32;
        Self(if s == 0 { 0x9e37_79b9 } else { s })
    }

    /// Uniform in 0..1.
    pub fn unit(&mut self) -> f64 {
        let mut s = self.0;
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        self.0 = s;
        s as f64 / 4_294_967_296.0
    }
}
