//! Volcanic ash: what an eruption beyond the map leaves on it.
//!
//! A rift floor lies in a volcanic province: its own rock is lava flows with ash beds between
//! them, each bed one old fall. So ash still falls, now and then, from volcanoes too far off to
//! see. How often follows from the land's rock: the more of it is lava and ash, the busier the
//! province; land with no volcanic rock gets none.
//!
//! One fall plays out over years:
//! - the day it falls, the air fills with ash and the sun dims, then clears over days (rain
//!   brings it down faster);
//! - it lies on the ground as a grey layer; rain washes it off slopes into hollows, and running
//!   streams carry it away;
//! - roots, worms and feet work it into the soil, a couple of centimetres a year; there the
//!   glass weathers over a few years into nutrients, which the rain slowly leaches;
//! - where it lies too thick to be worked in (a heavy fall, or a hollow it washed into), it
//!   packs down within a year into a new bed of tuff.
//!
//! Amounts are integers: ash in hundredths of a millimetre, nutrients in thousandths of a
//! fertility point. Same determinism rule as the rest of the world.

use crate::land::grid::Grid;
use crate::land::water::kind;
use crate::land::{Land, Rock, flag};
use we_core::prelude::*;

/// Hundredths of a millimetre in a millimetre.
pub const MM: u32 = 100;

/// Ash lying deeper than this a year after it fell becomes a tuff bed, mm.
const BED_MM: u32 = 50;
/// Ash soil life works into the ground per day, hundredths of mm (about 2 cm a year).
const MIXED_PER_DAY: u32 = 5;
/// Fresh ash in the soil weathers at about this share a year (glass breaks down in a few years
/// in a warm wet climate).
const WEATHERS_PER_YEAR: f64 = 0.35;
/// Nutrients one millimetre of weathered ash gives the soil, fertility points.
const RICH_PER_MM: f64 = 6.0;
/// Share of the released nutrients the rain leaches out a year.
const LEACHED_PER_YEAR: f64 = 0.15;
/// Most nutrients ash can add to a cell, thousandths of a fertility point.
const RICH_MAX: u32 = 120_000;

/// The ash on and in the land.
#[derive(Clone, Debug, Default)]
pub struct Ash {
    /// How busy the volcanic province around the map is, 0..1 (from the land's rock).
    pub province: f64,
    /// Per cell: ash lying on the ground, hundredths of mm.
    pub lying: Vec<u32>,
    /// Per cell: days since ash last fell or washed onto it.
    pub age: Vec<u16>,
    /// Per cell: ash worked into the soil and not yet weathered, hundredths of mm.
    pub in_soil: Vec<u32>,
    /// Per cell: nutrients the weathered ash has given the soil and the rain has not yet
    /// leached, thousandths of a fertility point.
    pub rich: Vec<u32>,
    /// Sunlight the ash in the air takes, permille (0 a clear sky).
    pub sky: u32,
}

impl Ash {
    pub fn new(land: &Land) -> Self {
        let n = land.size() * land.size();
        Self {
            province: province(land),
            lying: vec![0; n],
            age: vec![0; n],
            in_soil: vec![0; n],
            rich: vec![0; n],
            sky: 0,
        }
    }

    /// Ash lying on cell `i`, mm.
    pub fn lying_mm(&self, i: usize) -> f64 {
        self.lying[i] as f64 / MM as f64
    }

    /// Fertility points the weathered ash adds on cell `i`.
    pub fn rich_points(&self, i: usize) -> f64 {
        self.rich[i] as f64 / 1000.0
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        h.u64(self.province.to_bits());
        h.u32(self.sky);
        for i in 0..self.lying.len() {
            h.u32(self.lying[i]);
            h.u32(self.age[i] as u32);
            h.u32(self.in_soil[i]);
            h.u32(self.rich[i]);
        }
    }
}

/// How busy the volcanic province is, 0..1: the share of the land whose rock came out of
/// volcanoes (lava, ash beds, the volcano itself), doubled, so a land that is half lava and ash
/// is as busy as a province gets.
pub fn province(land: &Land) -> f64 {
    let n = land.rock.len().max(1);
    let volcanic = (0..land.rock.len())
        .filter(|&i| {
            matches!(land.rock[i], Rock::Basalt | Rock::Tuff) || land.has(i, flag::VOLCANIC)
        })
        .count();
    (2.0 * volcanic as f64 / n as f64).min(1.0)
}

/// Falls of ash (any that leave a trace) per year in the busiest province: about one every
/// twenty years.
pub const FALLS_PER_YEAR: f64 = 0.05;

/// How thick a fall is, mm, from an exponential draw `e` with mean 1. Most are a dusting of a
/// millimetre or two; one in twenty leaves five centimetres or more; the rare great one buries
/// the ground (capped at 40 cm).
pub fn fall_mm(e: f64) -> f64 {
    // 0.5 mm x e^(1.6 e), with e^x from the square-and-multiply of e^(x/16).
    let x = 1.6 * e / 16.0;
    // e^x for small x by its series, then squared four times.
    let mut y = 1.0 + x + x * x / 2.0 + x * x * x / 6.0 + x * x * x * x / 24.0;
    for _ in 0..4 {
        y *= y;
    }
    (0.5 * y).min(400.0)
}

/// Ash falls on the whole map: the same depth everywhere (the map is small beside the cloud),
/// and the air fills with it.
pub fn fall(ash: &mut Ash, land: &Land, mm: f64) {
    let add = (mm * MM as f64).round() as u32;
    for i in 0..ash.lying.len() {
        if land.is_sea(i) {
            continue;
        }
        ash.lying[i] = ash.lying[i].saturating_add(add);
        ash.age[i] = 0;
    }
    ash.sky = (ash.sky + 300 + (mm * 25.0) as u32).min(1000);
}

/// What changed on the land today that others must know: cells that became tuff.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settled {
    pub new_tuff: u32,
}

/// One day of the ash after it has fallen: the sky clears, rain washes it downhill, soil life
/// works it in, it weathers into nutrients, the nutrients leach, and thick ash a year old packs
/// into tuff.
pub fn day(ash: &mut Ash, land: &mut Land, rain_tenths_mm: u32) -> Settled {
    // The air clears by about a third each day; rain brings it down twice as fast.
    ash.sky = if rain_tenths_mm >= 20 {
        ash.sky * 4 / 10
    } else {
        ash.sky * 7 / 10
    };
    let mut out = Settled::default();
    let any = ash
        .lying
        .iter()
        .chain(&ash.in_soil)
        .chain(&ash.rich)
        .any(|&v| v > 0);
    if !any {
        return out;
    }
    let g = Grid { n: land.size() };
    let rain_mm = rain_tenths_mm as f64 / 10.0;

    // Rain washes loose ash off slopes to the lowest neighbour; running water takes it away.
    if rain_mm >= 10.0 {
        let before = ash.lying.clone();
        for (i, &here) in before.iter().enumerate() {
            if here == 0 || land.is_sea(i) {
                continue;
            }
            let slope = land.slope(i);
            if slope < 0.05 {
                continue;
            }
            let share = Stat::new(slope * rain_mm / 40.0)
                .with("at most half a day", Op::Clamp(0.0, 0.5))
                .value();
            let moved = (here as f64 * share) as u32;
            if moved == 0 {
                continue;
            }
            let to = g
                .around(i)
                .min_by_key(|&(j, _)| (land.elevation[j], j))
                .map(|(j, _)| j)
                .unwrap_or(i);
            if to == i || land.elevation[to] >= land.elevation[i] {
                continue;
            }
            ash.lying[i] -= moved;
            let carried_off = land.is_sea(to)
                || land.water.is(to, kind::STREAM) && !land.water.is(to, kind::POND);
            if !carried_off {
                ash.lying[to] = ash.lying[to].saturating_add(moved);
                ash.age[to] = 0;
            }
        }
    }

    let weathers = WEATHERS_PER_YEAR / crate::weather::DAYS_PER_YEAR as f64;
    let leaches = LEACHED_PER_YEAR / crate::weather::DAYS_PER_YEAR as f64;
    for i in 0..ash.lying.len() {
        // Worked into the soil, a little each day, except under standing water.
        let under_water = land.water.is(i, kind::POND);
        let mixed = if under_water {
            0
        } else {
            ash.lying[i].min(MIXED_PER_DAY)
        };
        ash.lying[i] -= mixed;
        ash.in_soil[i] += mixed;
        // Weathered: what was ash becomes nutrients.
        let w = ((ash.in_soil[i] as f64 * weathers).ceil() as u32).min(ash.in_soil[i]);
        ash.in_soil[i] -= w;
        let gained = w as f64 / MM as f64 * RICH_PER_MM * 1000.0;
        let lost = ash.rich[i] as f64 * leaches;
        ash.rich[i] = Stat::new(ash.rich[i] as f64)
            .with("weathered ash", Op::Add(gained))
            .with("leached", Op::Add(-lost.max(1.0)))
            .with("most ash adds", Op::Clamp(0.0, RICH_MAX as f64))
            .value() as u32;
        // A year on, ash still lying too thick to be worked in packs down into tuff.
        if ash.lying[i] > 0 {
            ash.age[i] = ash.age[i].saturating_add(1);
            if ash.age[i] as u32 >= crate::weather::DAYS_PER_YEAR {
                if ash.lying[i] >= BED_MM * MM {
                    // Ash packs to about half its loose thickness.
                    let cm = ash.lying[i] / MM / 10 / 2;
                    land.elevation[i] += cm as i32;
                    land.rock[i] = Rock::Tuff;
                    ash.in_soil[i] += ash.lying[i] / 4;
                    ash.lying[i] = 0;
                    out.new_tuff += 1;
                }
                ash.age[i] = 0;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::land::LandConfig;

    #[test]
    fn falls_are_mostly_a_dusting_and_rarely_deep() {
        assert!((0.49..0.51).contains(&fall_mm(0.0)));
        let median = fall_mm(std::f64::consts::LN_2);
        assert!((1.2..2.0).contains(&median), "{median}");
        let one_in_twenty = fall_mm(3.0);
        assert!((40.0..80.0).contains(&one_in_twenty), "{one_in_twenty}");
        assert_eq!(fall_mm(10.0), 400.0);
    }

    #[test]
    fn the_rift_is_a_volcanic_province_and_the_patch_is_not() {
        let rift = Land::generate(LandConfig::rift_floor(), &mut Rng::from_seed(2));
        let patch = Land::generate(
            LandConfig {
                size: 48,
                erosion_steps: 30,
                ..LandConfig::default()
            },
            &mut Rng::from_seed(2),
        );
        assert!(province(&rift) > 0.5, "{}", province(&rift));
        assert_eq!(province(&patch), 0.0);
    }

    #[test]
    fn ash_clears_from_the_sky_washes_downhill_and_feeds_the_soil() {
        let mut land = Land::generate(LandConfig::rift_floor(), &mut Rng::from_seed(2));
        let mut ash = Ash::new(&land);
        fall(&mut ash, &land, 10.0);
        assert!(ash.sky >= 500);
        let total = |a: &Ash| a.lying.iter().map(|&v| v as u64).sum::<u64>();
        let fell = total(&ash);
        // A dry week clears the sky.
        for _ in 0..7 {
            day(&mut ash, &mut land, 0);
        }
        assert!(ash.sky < 50, "{}", ash.sky);
        // A heavy rain moves ash off the scarp: some cell ends up with more than fell on it,
        // and some was carried off by the river.
        day(&mut ash, &mut land, 400);
        assert!(ash.lying.iter().any(|&v| v > 10 * MM));
        assert!(total(&ash) < fell);
        // Years later the ash on open ground is worked in and has made the soil richer.
        for _ in 0..crate::weather::DAYS_PER_YEAR * 2 {
            day(&mut ash, &mut land, 0);
        }
        let flat = (0..land.rock.len())
            .find(|&i| land.slope(i) < 0.02 && !land.water.is(i, kind::POND | kind::STREAM))
            .unwrap();
        assert_eq!(ash.lying[flat], 0);
        assert!(ash.rich_points(flat) > 5.0, "{}", ash.rich_points(flat));
    }

    #[test]
    fn a_deep_fall_becomes_a_bed_of_tuff() {
        let mut land = Land::generate(LandConfig::rift_floor(), &mut Rng::from_seed(2));
        let mut ash = Ash::new(&land);
        let before = land.elevation.clone();
        let granite_or_basalt = (0..land.rock.len())
            .filter(|&i| land.rock[i] != Rock::Tuff)
            .count();
        fall(&mut ash, &land, 300.0);
        let mut new_tuff = 0;
        for _ in 0..crate::weather::DAYS_PER_YEAR + 1 {
            new_tuff += day(&mut ash, &mut land, 0).new_tuff;
        }
        assert!(new_tuff as usize > granite_or_basalt / 2, "{new_tuff}");
        let i = (0..land.rock.len())
            .find(|&i| land.elevation[i] > before[i])
            .expect("the bed raised the ground");
        assert_eq!(land.rock[i], Rock::Tuff);
    }
}
