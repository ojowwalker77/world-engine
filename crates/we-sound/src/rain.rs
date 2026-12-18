//! Rain landing near the ear. Each drop's sound comes from what it hits on the cell, in the
//! shares the cell has: water (a click and often a small bubble, the "plink"), leaves of trees
//! (a short knock, then drips), grass (a soft hiss), bare hard ground (a tick) or soft soil (a
//! dull pat), and snow (almost nothing). Heavier rain falls as more and bigger drops
//! (Marshall and Palmer), so a storm is louder and deeper than a drizzle on the same cell.

use crate::Noise;
use crate::dsp::{burst, mode, through_air};
use crate::ground::{Ground, Surface};
use we_world::weather::Weather;

/// How hard it is raining, mm per hour.
pub fn mm_per_hour(w: &Weather) -> f64 {
    let day_mm = w.rain as f64 / 10.0;
    // A storm drops its rain in about two hours, an ordinary wet day over about eight.
    day_mm / if w.storm { 2.0 } else { 8.0 }
}

/// What the drops land on, as shares that add up to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Targets {
    pub water: f64,
    pub leaves: f64,
    pub grass: f64,
    pub snow: f64,
    pub ground: f64,
    /// Hardness of the bare ground, 0..1.
    pub hard: f64,
}

impl Targets {
    pub fn of(g: &Ground) -> Self {
        let s = Surface::of(g);
        let water = (g.water_cm / 2.0).clamp(0.0, 1.0);
        let leaves = g.canopy.clamp(0.0, 1.0) * (1.0 - water);
        let left = 1.0 - water - leaves;
        let snow = s.snow * left;
        let grass = s.stems * (left - snow);
        Targets {
            water,
            leaves,
            grass,
            snow,
            ground: (left - snow - grass).max(0.0),
            hard: s.hard,
        }
    }
}

/// `seconds` of rain at `mm_h` on a patch of `t`, heard from `meters` away from its middle.
pub fn render(t: &Targets, mm_h: f64, meters: f64, seconds: f64, seed: u64) -> Vec<f32> {
    let rate = crate::RATE as f64;
    let mut buf = vec![0f32; (rate * seconds) as usize];
    if mm_h <= 0.0 {
        return buf;
    }
    let mut rnd = Noise::new(seed);
    // Median drop diameter grows slowly with intensity (about 0.9 * I^0.21 mm).
    let d0 = 0.9 * mm_h.powf(0.21);
    // Drops heard one by one in the few square metres around the ear.
    let n = ((300.0 * mm_h.powf(0.8)).min(3000.0) * seconds) as usize;
    for _ in 0..n {
        let tt = rnd.unit() * seconds;
        let d = d0 * (0.4 + 1.2 * rnd.unit()); // mm
        let e = 0.02 * (d / 1.5).powf(1.5) * (0.4 + 0.6 * rnd.unit());
        let pick = rnd.unit();
        let mut acc = t.water;
        if pick < acc {
            // A click as it hits, and for drops of about 1 mm a bubble near 14 kHz (Pumphrey).
            mode(
                &mut buf,
                tt,
                4000.0 + 4000.0 * rnd.unit(),
                e * 0.6,
                0.002,
                0.0,
            );
            if d < 1.3 && rnd.unit() < 0.6 {
                mode(
                    &mut buf,
                    tt + 0.002,
                    12_500.0 + 2500.0 * rnd.unit(),
                    e * 0.8,
                    0.012,
                    2.0,
                );
            } else if rnd.unit() < 0.15 {
                let r = 0.0008 + 0.003 * rnd.unit();
                mode(&mut buf, tt + 0.004, 3.26 / r, e, 0.03, 1.5);
            }
            continue;
        }
        acc += t.leaves;
        if pick < acc {
            mode(
                &mut buf,
                tt,
                900.0 + 2600.0 * rnd.unit(),
                e * 1.2,
                0.012 + 0.02 * rnd.unit(),
                0.0,
            );
            // Leaves gather water and let it go as fat drips a moment later.
            if rnd.unit() < 0.25 {
                mode(
                    &mut buf,
                    tt + 0.1 + 0.6 * rnd.unit(),
                    600.0 + 900.0 * rnd.unit(),
                    e * 1.5,
                    0.02,
                    0.0,
                );
            }
            continue;
        }
        acc += t.grass;
        if pick < acc {
            burst(
                &mut buf,
                tt,
                0.012,
                e * 0.8,
                3000.0,
                10_000.0,
                0.2,
                &mut rnd,
            );
            continue;
        }
        acc += t.snow;
        if pick < acc {
            burst(&mut buf, tt, 0.006, e * 0.1, 1500.0, 5000.0, 0.2, &mut rnd);
            continue;
        }
        // Bare ground: a tick on hard rock, a dull pat on soft soil.
        let f = 400.0 + 6000.0 * t.hard.powi(2) * (0.7 + 0.6 * rnd.unit());
        mode(
            &mut buf,
            tt,
            f,
            e * (0.5 + 0.7 * t.hard),
            0.002 + 0.006 * (1.0 - t.hard),
            0.0,
        );
    }
    // The hiss of all the drops too far off to pick out.
    let bed = 0.02 * mm_h.sqrt().min(5.0);
    let mut tt = 0.0;
    while tt < seconds {
        burst(&mut buf, tt, 0.5, bed, 800.0, 9000.0, 0.5, &mut rnd);
        tt += 0.25;
    }
    through_air(&mut buf, meters);
    for s in buf.iter_mut() {
        *s = (*s * 0.9).tanh();
    }
    buf
}
