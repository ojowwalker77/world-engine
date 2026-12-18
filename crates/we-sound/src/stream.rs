//! Running water. A stream is heard as a cloud of small air bubbles caught and burst by the
//! flow (van den Doel, "Physically based models for liquid sounds"): each bubble rings at about
//! 3.26 / radius Hz and rises in pitch as it surfaces. More water and a steeper bed trap more
//! air, and bigger bubbles; a big flow adds a low roar. In a dry month the same river goes
//! quiet because its flow does, not because anyone turned it down.

use crate::Noise;
use crate::dsp::{burst, mode, through_air};
use we_world::land::Land;

/// Water moving through a cell in one month.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flow {
    /// Litres per second.
    pub litres_s: f64,
    /// Steepest drop of the bed, rise over run.
    pub slope: f64,
}

impl Flow {
    pub fn at(land: &Land, month: usize, i: usize) -> Self {
        Flow {
            litres_s: land.water.flow[i][month % 12] as f64,
            slope: land.slope(i),
        }
    }

    /// Bubbles a second within earshot of a point on the bank.
    pub fn bubbles_per_s(&self) -> f64 {
        let turb = 0.25 + (self.slope * 6.0).min(3.0);
        (60.0 * self.litres_s.powf(0.55) * turb).min(5000.0)
    }
}

/// `seconds` of a stream heard from `meters` away. Silent when nothing flows.
pub fn render(f: &Flow, meters: f64, seconds: f64, seed: u64) -> Vec<f32> {
    let rate = crate::RATE as f64;
    let mut buf = vec![0f32; (rate * seconds) as usize];
    let mut rnd = Noise::new(seed);
    let n = (f.bubbles_per_s() * seconds) as usize;
    // Largest bubble a flow can trap, metres: a trickle makes 1-3 mm bubbles, a torrent 1-2 cm.
    let r_max = (0.002 + 0.0008 * f.litres_s.powf(0.4) * (0.5 + f.slope * 4.0)).min(0.02);
    let r_min = 0.0008;
    for _ in 0..n {
        // Small bubbles far outnumber big ones (a power law, about r^-2).
        let u = rnd.unit();
        let r = 1.0 / (1.0 / r_min - u * (1.0 / r_min - 1.0 / r_max));
        let f0 = 3.26 / r;
        let t = rnd.unit() * seconds;
        let amp = 0.1 * (r / 0.003).sqrt() * (0.3 + 0.7 * rnd.unit());
        // Bigger bubbles ring longer; rising in pitch by up to about a tenth while they ring.
        let t60 = (0.004 + 4.0 * r).min(0.06);
        mode(
            &mut buf,
            t,
            f0.min(16_000.0),
            amp,
            t60,
            1.5 + 4.0 * rnd.unit(),
        );
    }
    // Roar: a big or steep flow churns too many bubbles to hear one by one.
    let roar = (f.litres_s / 2000.0).sqrt().min(1.0) * (0.3 + f.slope * 3.0).min(1.5);
    if roar > 0.01 {
        let chunk = 0.25;
        let mut t = 0.0;
        while t < seconds {
            burst(
                &mut buf,
                t,
                chunk * 2.0,
                0.25 * roar,
                60.0,
                1800.0,
                0.5,
                &mut rnd,
            );
            t += chunk;
        }
    }
    through_air(&mut buf, meters);
    for s in buf.iter_mut() {
        *s = (*s * 0.9).tanh();
    }
    buf
}
