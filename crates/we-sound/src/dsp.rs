//! The few building blocks every sound rule is made of.

use crate::{Noise, RATE};
use std::f64::consts::PI;

const SR: f64 = RATE as f64;

/// Adds one ringing mode: a sine that dies away by 60 dB over `t60` seconds, its pitch rising
/// by `chirp` per second (a bubble rises in pitch as it nears the surface).
pub fn mode(buf: &mut [f32], t0: f64, f: f64, amp: f64, t60: f64, chirp: f64) {
    let i0 = (t0 * SR) as usize;
    if i0 >= buf.len() || amp == 0.0 {
        return;
    }
    let n = ((t60 * SR) as usize).min(buf.len() - i0);
    let k = 1000f64.ln() / (t60 * SR);
    let mut ph = 0.0;
    for (i, s) in buf[i0..i0 + n].iter_mut().enumerate() {
        ph += 2.0 * PI * f * (1.0 + chirp * i as f64 / SR) / SR;
        *s += (amp * (-k * i as f64).exp() * ph.sin()) as f32;
    }
}

/// Adds a burst of band-passed noise between `lo` and `hi` Hz, rising over the first `att`
/// share of it and then dying away.
#[allow(clippy::too_many_arguments)]
pub fn burst(
    buf: &mut [f32],
    t0: f64,
    dur: f64,
    amp: f64,
    lo: f64,
    hi: f64,
    att: f64,
    rnd: &mut Noise,
) {
    let i0 = (t0.max(0.0) * SR) as usize;
    if i0 >= buf.len() || amp == 0.0 {
        return;
    }
    let n = ((dur * SR) as usize).min(buf.len() - i0).max(1);
    let a = (-2.0 * PI * hi / SR).exp();
    let b = (-2.0 * PI * lo / SR).exp();
    let (mut lp, mut lp2) = (0.0, 0.0);
    for (i, s) in buf[i0..i0 + n].iter_mut().enumerate() {
        let x = i as f64 / n as f64;
        let env = if x < att {
            x / att
        } else {
            ((1.0 - x) / (1.0 - att)).powi(2)
        };
        lp = a * lp + (1.0 - a) * (rnd.unit() * 2.0 - 1.0);
        lp2 = b * lp2 + (1.0 - b) * lp;
        *s += (amp * env * (lp - lp2) * 2.0) as f32;
    }
}

/// The air between source and ear: about 6 dB quieter per doubling of distance (counted from
/// 2 m), and the highs go first.
pub fn through_air(buf: &mut [f32], meters: f64) {
    let g = (2.0 / meters.max(0.1)).min(1.0);
    let fc = 18_000.0 / (1.0 + meters / 12.0);
    let a = (-2.0 * PI * fc / SR).exp();
    let mut lp = 0.0;
    for s in buf.iter_mut() {
        lp = a * lp + (1.0 - a) * *s as f64;
        *s = (lp * g) as f32;
    }
}
