//! Seeded, portable randomness.
//!
//! The generators are written here instead of taken from a crate so their output can never
//! change under us with a dependency bump: a saved seed must replay the same world forever,
//! on Apple silicon and x86 alike. Everything is integer math.

use bevy_ecs::prelude::Resource;
use serde::{Deserialize, Serialize};

use crate::hash::fnv1a64;

/// SplitMix64 step. Used to expand seeds; also a fine small generator on its own.
#[inline]
pub fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The world's seed. Every stream is derived from it.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorldSeed(pub u64);

impl WorldSeed {
    /// One independent stream per plugin, derived from the world seed and the plugin's name.
    /// Adding a plugin never shifts another plugin's dice.
    pub fn stream(self, name: &str) -> Rng {
        Rng::from_seed(self.0 ^ fnv1a64(name.as_bytes()).rotate_left(17))
    }
}

/// The dice: which way chance falls in a world whose land is already set. The land (rock,
/// relief, streams, climate, soil) is grown from the world seed alone; every other stream (the
/// weather, the plants, the animals) is drawn from the world seed and the dice together. Dice 0
/// is the world seed's own dice, so a world built without dice is the one built before they
/// existed. The same land seed with other dice is the same valley living another history.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Dice(pub u64);

impl Dice {
    /// The seed the chance streams are drawn from: the world seed, moved by the dice.
    pub fn mix(self, world: WorldSeed) -> WorldSeed {
        if self.0 == 0 {
            return world;
        }
        let mut sm = self.0;
        WorldSeed(world.0 ^ splitmix64(&mut sm))
    }
}

/// xoshiro256** generator. Small, fast, and its state is plain data so it saves and hashes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rng {
    s: [u64; 4],
}

impl Rng {
    pub fn from_seed(seed: u64) -> Self {
        let mut sm = seed;
        let s = [
            splitmix64(&mut sm),
            splitmix64(&mut sm),
            splitmix64(&mut sm),
            splitmix64(&mut sm),
        ];
        Self { s }
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let result = self.s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);
        result
    }

    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    /// Uniform integer in `0..n` without modulo bias (Lemire's method). `n` must be > 0.
    pub fn below(&mut self, n: u32) -> u32 {
        assert!(n > 0, "Rng::below(0)");
        let mut m = (self.next_u32() as u64) * (n as u64);
        let mut low = m as u32;
        if low < n {
            let threshold = n.wrapping_neg() % n;
            while low < threshold {
                m = (self.next_u32() as u64) * (n as u64);
                low = m as u32;
            }
        }
        (m >> 32) as u32
    }

    /// Uniform integer in `lo..=hi`.
    pub fn range_i32(&mut self, lo: i32, hi: i32) -> i32 {
        assert!(lo <= hi);
        let span = (hi as i64 - lo as i64 + 1) as u64;
        if span > u32::MAX as u64 {
            return lo.wrapping_add(self.next_u64() as i32);
        }
        lo + self.below(span as u32) as i32
    }

    /// True with probability `num / den`, computed in integers.
    pub fn chance(&mut self, num: u32, den: u32) -> bool {
        self.below(den) < num
    }

    /// Uniform float in `[0, 1)`. Bit-identical on every IEEE-754 platform; keep floats out of
    /// state that must hash the same everywhere unless the math after it is also portable.
    pub fn unit_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / (1u32 << 24) as f32)
    }

    pub fn state(&self) -> [u64; 4] {
        self.s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_numbers() {
        let mut a = Rng::from_seed(7);
        let mut b = Rng::from_seed(7);
        for _ in 0..1000 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    #[test]
    fn known_values_never_change() {
        // Golden values: if these move, every saved seed in existence replays differently.
        let mut r = Rng::from_seed(42);
        let got: Vec<u64> = (0..3).map(|_| r.next_u64()).collect();
        assert_eq!(
            got, GOLDEN_42,
            "rng output changed; this breaks every saved replay"
        );
    }
    const GOLDEN_42: [u64; 3] = [
        1546998764402558742,
        6990951692964543102,
        12544586762248559009,
    ];

    #[test]
    fn dice_zero_is_the_world_seed_and_other_dice_differ() {
        let seed = WorldSeed(85);
        assert_eq!(Dice(0).mix(seed), seed);
        assert_ne!(Dice(1).mix(seed), seed);
        assert_ne!(Dice(1).mix(seed), Dice(2).mix(seed));
        assert_eq!(Dice(7).mix(seed), Dice(7).mix(seed));
    }

    #[test]
    fn streams_are_independent_of_each_other() {
        let seed = WorldSeed(99);
        let mut a1 = seed.stream("weather");
        let mut b = seed.stream("people");
        let _ = b.next_u64();
        let mut a2 = seed.stream("weather");
        assert_eq!(a1.next_u64(), a2.next_u64());
        assert_ne!(
            seed.stream("weather").state(),
            seed.stream("people").state()
        );
    }

    #[test]
    fn below_stays_in_range() {
        let mut r = Rng::from_seed(1);
        for n in [1u32, 2, 3, 7, 100, u32::MAX] {
            for _ in 0..200 {
                assert!(r.below(n) < n);
            }
        }
        for _ in 0..200 {
            let v = r.range_i32(-3, 3);
            assert!((-3..=3).contains(&v));
        }
    }
}
