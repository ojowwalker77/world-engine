//! Footfalls. Each landing is built from up to seven parts, and every part's size comes from
//! the [`Surface`] and the [`Walker`]; none is switched on by hand for a surface.

use crate::ground::Surface;
use crate::walker::{Gait, Walker};
use crate::{Noise, RATE};
use std::f64::consts::PI;

const SR: f64 = RATE as f64;

/// Adds one ringing mode: a sine that dies away by 60 dB over `t60` seconds, its pitch rising
/// by `chirp` per second (a bubble rises in pitch as it nears the surface).
fn mode(buf: &mut [f32], t0: f64, f: f64, amp: f64, t60: f64, chirp: f64) {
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
fn burst(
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

/// One foot landing at `t` seconds, coming down at relative speed `v` with loudness `amp`.
pub fn footfall(
    buf: &mut [f32],
    t: f64,
    s: &Surface,
    w: &Walker,
    v: f64,
    amp: f64,
    rnd: &mut Noise,
) {
    let m = (w.kg / 500.0).sqrt();
    let e = amp * m * v;
    // Snow and water swallow the blow before it reaches the ground.
    let muffle = (1.0 - 0.85 * s.snow) * (1.0 - 0.8 * s.water);

    // 1. Thud. Contact lasts longer the softer both sides are (Hertz contact), and a longer
    //    contact is a lower, duller thump.
    let tau = 0.002 + 0.03 * (1.0 - s.hard) * (1.0 - 0.4 * w.striker) + 0.02 * s.mud;
    let f0 = (1.0 / (2.0 * tau)).clamp(45.0, 220.0) * (0.9 + 0.2 * rnd.unit());
    mode(
        buf,
        t,
        f0,
        0.9 * e * muffle * (0.5 + 0.5 * s.hard),
        0.04 + 0.06 * s.hard,
        0.0,
    );
    burst(
        buf,
        t,
        tau * 3.0 + 0.01,
        0.5 * e * muffle,
        40.0,
        (48.0 / tau).min(6000.0),
        0.1,
        rnd,
    );

    // 2. Ring. Only a hard striker on hard ground sets the ground's stiff modes going.
    let ring = e * s.hard.powf(2.5) * w.striker * (1.0 - 0.7 * s.loose) * (1.0 - s.mud) * muffle;
    if ring > 0.002 {
        let base = (1400.0 + 2600.0 * s.hard) * (0.92 + 0.16 * rnd.unit());
        for (r, g) in [(1.0, 1.0), (2.32, 0.6), (4.25, 0.35), (6.63, 0.2)] {
            mode(
                buf,
                t,
                base * r,
                0.35 * ring * g,
                0.012 + 0.07 * s.hard.powi(3) / r,
                0.0,
            );
        }
    }

    // 3. Grains. Loose stuff underfoot cracks and slides as many tiny clicks (Cook's PhISEM):
    //    how many comes from looseness, weight and footprint; their pitch from grain size.
    let n = ((s.loose * 260.0 + s.snow * 200.0) * m * w.area * (0.6 + 0.4 * v)).round() as usize;
    let spread = 0.05 + 0.08 * s.loose + 0.12 * s.snow;
    let fg = 2600.0 / (s.grain_mm + 0.15).sqrt();
    for _ in 0..n {
        let u = rnd.unit();
        let dt = spread * u.sqrt() * (0.3 + 0.7 * rnd.unit());
        let f = if s.snow > 0.3 {
            700.0 + 900.0 * rnd.unit()
        } else {
            fg * (0.6 + 0.8 * rnd.unit())
        };
        // Snow crystals crush loudly: a crunch carries even when the thud is swallowed.
        let a =
            e * 0.06 * (1.0 + 4.0 * s.snow) * rnd.unit() * (1.0 - 0.6 * s.water) * (1.0 - 0.6 * u);
        mode(
            buf,
            t + dt,
            f.min(12_000.0),
            a,
            0.002 + 0.004 * rnd.unit() + 0.004 * s.snow,
            0.0,
        );
    }

    // 4. Cold snow squeaks: below about −5 °C the crystals grind instead of gliding on melt.
    if s.snow > 0.2 && s.cold > 0.0 {
        for _ in 0..3 {
            let dt = 0.02 + 0.05 * rnd.unit();
            mode(
                buf,
                t + dt,
                1100.0 + 900.0 * rnd.unit(),
                e * 0.12 * s.cold * s.snow,
                0.03,
                0.6,
            );
        }
    }

    // 5. Mud. Suction as the foot sinks, then air bubbles; a bubble of radius r rings at
    //    about 3.26 / r Hz (Minnaert).
    if s.mud > 0.05 {
        burst(buf, t, 0.18, e * 0.5 * s.mud, 80.0, 700.0, 0.3, rnd);
        for _ in 0..(1.0 + 5.0 * s.mud).round() as usize {
            let r = 0.002 + 0.006 * rnd.unit();
            mode(
                buf,
                t + 0.08 + 0.25 * rnd.unit(),
                3.26 / r,
                e * 0.12 * s.mud,
                0.03,
                1.5,
            );
        }
    }

    // 6. Water. A splash and a cloud of small bubbles; deep water adds a low plunge.
    if s.water_cm > 0.5 {
        burst(
            buf,
            t,
            0.12 + 0.2 * s.water,
            e * 0.6 * s.water.sqrt(),
            700.0,
            5000.0,
            0.08,
            rnd,
        );
        for _ in 0..(6.0 + 40.0 * s.water * v).round() as usize {
            let r = 0.0008 + 0.004 * rnd.unit().powi(2);
            let dt = 0.03 + 0.3 * rnd.unit().powf(1.5);
            mode(
                buf,
                t + dt,
                3.26 / r,
                e * 0.05 * rnd.unit(),
                0.015 + 0.02 * rnd.unit(),
                0.8,
            );
        }
        if s.water_cm > 15.0 {
            mode(
                buf,
                t + 0.01,
                120.0 + 60.0 * rnd.unit(),
                e * 0.4 * s.water,
                0.12,
                0.0,
            );
        }
    }

    // 7. Stems brush the leg just before and as it lands.
    if s.stems > 0.05 {
        burst(
            buf,
            t - 0.05,
            0.16,
            e * 0.35 * s.stems,
            1800.0,
            9000.0,
            0.4,
            rnd,
        );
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

/// `seconds` of `walker` crossing a ground at `gait`, heard from `meters` away.
pub fn render(s: &Surface, w: &Walker, g: &Gait, meters: f64, seconds: f64, seed: u64) -> Vec<f32> {
    let mut buf = vec![0f32; (SR * seconds) as usize];
    let mut rnd = Noise::new(seed);
    let mut t0 = 0.05;
    while t0 < seconds - 0.5 {
        for (k, b) in g.beats.iter().enumerate() {
            let t = t0 + b * g.stride + (rnd.unit() - 0.5) * 0.012;
            // On four feet the forelegs carry more of the weight.
            let front = if g.beats.len() == 4 && k % 2 == 1 {
                1.15
            } else {
                1.0
            };
            let amp = front * (0.85 + 0.3 * rnd.unit());
            footfall(&mut buf, t, s, w, g.impact, amp, &mut rnd);
            if g.heel_toe {
                footfall(&mut buf, t + 0.07, s, w, g.impact * 0.5, 0.4, &mut rnd);
            }
        }
        t0 += g.stride;
    }
    through_air(&mut buf, meters);
    for s in buf.iter_mut() {
        *s = (*s * 0.9).tanh();
    }
    buf
}
