//! Training animal brains headless.
//!
//! - [`world`] grows a real world (the game's rift floor on a chosen seed) and holds it at one
//!   day of its driest month.
//! - [`arena`] lets a few animals of one kind live on it for days, each driven by its own copy
//!   of a brain, under the world's own rules for senses, bodies, food and water, and scores
//!   only how well they lived.
//! - [`es`] improves a kind's brain by evolution strategies: try many small random changes,
//!   move toward the ones that lived better.
//!
//! - [`settlers`] lets a band of people live a year in the sandbox valley, each driven by their
//!   own copy of one people's brain, and scores how well they lived.
//! - [`kin`] gives the band families: partners, children born with bodies built from their
//!   parents' genes, small children kept by a carer, and the generation pass (15 years lived
//!   in the valley, the children raised toward the elders' picks).
//!
//! The `we-train` binary runs it all for animals and writes a report; `we-settlers` does the
//! same for the settlers.
//! `we-train-world` trains the northern plant-eaters in the world itself: fresh sandbox worlds
//! where they walk in and out over the edges, under every rule the world has.

pub mod arena;
pub mod es;
pub mod kin;
pub mod settlers;
pub mod world;

/// A small seeded random stream (SplitMix64): the same numbers on every machine.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed ^ 0x9E37_79B9_7F4A_7C15)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// 0..1.
    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// 0..n.
    pub fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n.max(1)
    }

    /// About normal, mean 0, spread 1: twelve uniforms less six (no `ln` or `cos`).
    pub fn normal(&mut self) -> f32 {
        let mut s = 0.0;
        for _ in 0..12 {
            s += self.unit();
        }
        s - 6.0
    }
}

/// Mix two numbers into one seed.
pub fn mix(a: u64, b: u64) -> u64 {
    Rng::new(a.wrapping_mul(0x1000_0000_01B3) ^ b).next_u64()
}
