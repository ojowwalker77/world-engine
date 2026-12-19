//! The kinds of fish, kept as amounts per cell in [`super::fields::Fields`]: what water each
//! lives in, how warm it grows best, where it spawns and what it eats.
//!
//! A kind is here only where it lives wild (by latitude), and on a cell only while the water
//! suits it: deep enough, not too salt, not too warm, and in winter with enough water left
//! under the ice. Water that stops suiting a kind drives its fish into the next water that
//! does; with none left, they die there.
//!
//! - **Tilapia**: warm-water fish of tropical lakes, grazing algae.
//! - **Brown trout**: cold, clear water. Grows between about 4 and 19 °C, best near 13 °C
//!   (Elliott 1975, J. Anim. Ecol. 44:805; Elliott 1994, *Quantitative Ecology and the Brown
//!   Trout*). Spawns in autumn on stream gravel, where running water keeps the eggs in oxygen
//!   through the winter; lives in brooks and lakes, eating insects.
//! - **Arctic char**: the coldest of them, best near 15 °C, dying above about 22 °C (Larsson
//!   2005, J. Fish Biol. 66:1). Spawns in autumn on the lake bottom; its eggs lie there all
//!   winter, so it needs water deeper than the ice gets. Eats plankton and bottom animals.
//! - **Perch**: warm-summer lakes of the boreal lowlands, growing best near 20-23 °C (Karås and
//!   Thoresson 1992, Env. Biol. Fish. 35:177). Spawns in spring in shallow water once it warms past
//!   about 8 °C, eats plankton and insects, the big ones fish.
//! - **Pike**: the hunter. Best near 20 °C (Casselman 1978, Am. Fish. Soc. Spec. Publ. 11:114).
//!   Spawns right after the ice goes, in flooded grass and marsh under a metre of water, and
//!   eats other fish: it holds about a fifth of their weight at most, and puts on about a fifth
//!   of what it eats (Diana 1979, Can. J. Zool. 57:2121).
//!
//! In shallow ice-covered water the oxygen runs out before spring and fish die (winterkill,
//! Greenbank 1945, Ecol. Monogr. 15:343; Barica and Mathias 1979, J. Fish. Res. Board Can.
//! 36:980). Each kind's least water under the ice below is a rough line, not one field number:
//! trout and char need well-oxygenated water and go first; perch and pike hold out longer.
//! Running water keeps its oxygen.

/// How many kinds of fish.
pub const FISH: usize = 5;

/// A kind of fish.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Fish {
    Tilapia,
    BrownTrout,
    ArcticChar,
    Perch,
    Pike,
}

pub const ALL_FISH: [Fish; FISH] = [
    Fish::Tilapia,
    Fish::BrownTrout,
    Fish::ArcticChar,
    Fish::Perch,
    Fish::Pike,
];

/// Where a kind lays its eggs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spawns {
    /// Any warm water, many times a year (mouth-brooders).
    WarmWater,
    /// Gravel of running water (a brook).
    Stream,
    /// The lake bottom, deeper than the ice gets.
    LakeBottom,
    /// Shallow standing water (under 1.5 m), once it is warm enough.
    Shallows,
    /// Weedy edges, flooded grass and marsh under a metre of water.
    FloodedMarsh,
}

/// What sets a kind of fish apart.
#[derive(Clone, Copy, Debug)]
pub struct FishTraits {
    pub name: &'static str,
    /// Latitudes it lives wild between, degrees from the equator.
    pub lat: (i32, i32),
    /// Water it grows in, °C: from (no growth), best, to (no growth).
    pub grows_c: (f32, f32, f32),
    /// Dies in water warmer than this, °C, or colder than `cold_c`.
    pub dies_c: f32,
    pub cold_c: f32,
    /// Least water it lives in, cm.
    pub depth_cm: u16,
    /// Least water left under the ice it lives through a winter in (standing water), cm.
    pub under_ice_cm: u16,
    /// Most of it a m² of well-fed water holds, kg.
    pub most_kg_m2: f32,
    /// Share of its weight it adds a day at its best, with young of the year.
    pub grows: f32,
    /// Share that dies a day of other causes (age, disease, birds), whatever the water.
    pub dies: f32,
    /// Eats other fish, not algae and small water life.
    pub eats_fish: bool,
    pub spawns: Spawns,
    /// Months it spawns in (northern-hemisphere months, 0 = January), first and last.
    pub spawn_months: (u8, u8),
    /// Comes up streams from beyond the land, kg per m² a day: in its spawning months, or all
    /// year if it lives in running water.
    pub runs_in: f32,
}

/// Pike hold at most this share of the weight of the other fish around them.
pub const PIKE_OF_PREY: f32 = 0.2;
/// Share of what a pike eats that it puts on as its own weight (Diana 1979).
pub const PIKE_CONVERTS: f32 = 0.2;
/// Share of its weight a pike eats a day just to keep itself, at its best warmth.
pub const PIKE_UPKEEP: f32 = 0.004;

pub const FISH_TRAITS: [FishTraits; FISH] = [
    // Nile tilapia, the fish of the rift's fresh lakes: a productive tropical pond holds about
    // 300 kg a hectare and doubles its fish in a few months.
    FishTraits {
        name: "tilapia",
        lat: (0, 32),
        grows_c: (10.0, 30.0, 42.0),
        dies_c: 42.0,
        cold_c: -99.0,
        depth_cm: 30,
        under_ice_cm: 20,
        most_kg_m2: 0.03,
        grows: 0.006,
        dies: 0.0,
        eats_fish: false,
        spawns: Spawns::WarmWater,
        spawn_months: (0, 11),
        runs_in: 0.0003,
    },
    // Brown trout. A brook or small lake in Norway holds a few tens of kg a hectare: stream
    // trout 5-15 g/m² in productive brooks (Elliott 1994), lakes less.
    FishTraits {
        name: "brown_trout",
        lat: (35, 71),
        grows_c: (3.8, 13.0, 19.5),
        dies_c: 25.0,
        cold_c: -99.0,
        depth_cm: 10,
        under_ice_cm: 100,
        most_kg_m2: 0.008,
        grows: 0.004,
        dies: 0.0005,
        eats_fish: false,
        spawns: Spawns::Stream,
        spawn_months: (9, 10),
        runs_in: 0.0001,
    },
    // Arctic char.
    FishTraits {
        name: "arctic_char",
        lat: (55, 80),
        grows_c: (0.5, 15.0, 21.0),
        dies_c: 22.0,
        cold_c: -99.0,
        depth_cm: 50,
        under_ice_cm: 100,
        most_kg_m2: 0.006,
        grows: 0.003,
        dies: 0.0005,
        eats_fish: false,
        spawns: Spawns::LakeBottom,
        spawn_months: (8, 10),
        runs_in: 0.0,
    },
    // Perch.
    FishTraits {
        name: "perch",
        lat: (40, 70),
        grows_c: (5.0, 20.0, 31.0),
        dies_c: 31.0,
        cold_c: -99.0,
        depth_cm: 20,
        under_ice_cm: 60,
        most_kg_m2: 0.008,
        grows: 0.006,
        dies: 0.0005,
        eats_fish: false,
        spawns: Spawns::Shallows,
        spawn_months: (3, 5),
        runs_in: 0.0001,
    },
    // Pike.
    FishTraits {
        name: "pike",
        lat: (40, 70),
        grows_c: (4.0, 20.0, 28.0),
        dies_c: 29.0,
        cold_c: -99.0,
        depth_cm: 20,
        under_ice_cm: 60,
        most_kg_m2: 0.003,
        grows: 0.004,
        dies: 0.0005,
        eats_fish: true,
        spawns: Spawns::FloodedMarsh,
        spawn_months: (2, 4),
        runs_in: 0.00005,
    },
];

impl Fish {
    pub fn traits(self) -> &'static FishTraits {
        &FISH_TRAITS[self as usize]
    }

    pub fn name(self) -> &'static str {
        self.traits().name
    }

    /// Whether it lives wild at this latitude.
    pub fn lives_at(self, latitude: i32) -> bool {
        let (lo, hi) = self.traits().lat;
        (lo..=hi).contains(&(latitude.unsigned_abs() as i32))
    }

    /// How well it grows in water this warm, 0..1.
    pub fn growth_at(self, water_c: f32) -> f32 {
        let (lo, best, hi) = self.traits().grows_c;
        if water_c <= lo || water_c >= hi {
            0.0
        } else if water_c <= best {
            (water_c - lo) / (best - lo)
        } else {
            (hi - water_c) / (hi - best)
        }
    }

    /// Whether `month` (0 = January, in the land's own hemisphere) is one it spawns in.
    pub fn spawns_in(self, month: usize, latitude: i32) -> bool {
        let m = if latitude < 0 {
            (month + 6) % 12
        } else {
            month
        } as u8;
        let (a, b) = self.traits().spawn_months;
        (a..=b).contains(&m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_in_order() {
        for (k, f) in ALL_FISH.iter().enumerate() {
            assert_eq!(*f as usize, k);
            let t = f.traits();
            assert!(
                t.grows_c.0 < t.grows_c.1 && t.grows_c.1 < t.grows_c.2,
                "{}",
                t.name
            );
            assert!(t.dies_c >= t.grows_c.2, "{}", t.name);
        }
    }

    #[test]
    fn trout_grows_best_in_cool_water_and_tilapia_in_warm() {
        assert!(Fish::BrownTrout.growth_at(13.0) > Fish::BrownTrout.growth_at(18.0));
        assert_eq!(Fish::BrownTrout.growth_at(22.0), 0.0);
        assert!(Fish::Tilapia.growth_at(28.0) > Fish::Tilapia.growth_at(15.0));
    }

    #[test]
    fn only_the_tilapia_lives_on_the_equator_and_only_the_north_fish_at_61() {
        let at = |lat| ALL_FISH.iter().filter(|f| f.lives_at(lat)).count();
        assert_eq!(at(3), 1);
        assert!(Fish::Pike.lives_at(61) && !Fish::Tilapia.lives_at(61));
        assert_eq!(at(61), 4);
    }
}
