//! Thunder from a lightning strike. The channel is a crooked line kilometres long; every bit of
//! it cracks at once, but the ear hears each bit when its sound arrives, at 343 m/s. Near the
//! strike the closest bit gives a sharp crack; the rest arrive over many seconds as rumble.
//! Far off, the air has eaten the highs and only the low roll is left; past about 15 km it is
//! not heard at all. How long, how sharp and how loud all follow from the distance.

use crate::Noise;
use crate::dsp::burst;

const SPEED: f64 = 343.0;

/// `seconds` of thunder from a strike `meters` away along the ground. The recording starts at
/// the flash, so it begins with silence while the sound travels.
pub fn render(meters: f64, seconds: f64, seed: u64) -> Vec<f32> {
    let rate = crate::RATE as f64;
    let mut buf = vec![0f32; (rate * seconds) as usize];
    let mut rnd = Noise::new(seed);
    // The channel: a random walk from the ground up to about 4 km, in 120 pieces.
    let (mut x, mut y, mut z) = (0.0f64, 0.0f64, 0.0f64);
    for k in 0..120 {
        let step = 4000.0 / 120.0;
        z += step * (0.6 + 0.4 * rnd.unit());
        x += step * (rnd.unit() - 0.5) * 2.0;
        y += step * (rnd.unit() - 0.5) * 2.0;
        let dist = ((meters + x).powi(2) + y.powi(2) + z.powi(2)).sqrt();
        let arrive = dist / SPEED;
        if arrive >= seconds {
            continue;
        }
        // Loudness falls as 1/r, and air soaks up the highs more with every kilometre.
        let amp = (300.0 / dist).min(1.5) * (0.5 + 0.5 * rnd.unit());
        let hi = (12_000.0 / (1.0 + dist / 400.0)).max(80.0);
        // The shock stretches as it travels: a few milliseconds close in, a long boom far off.
        let len = 0.01 + 0.06 * (dist / 1000.0).sqrt();
        let first = if k == 0 { 1.5 } else { 1.0 };
        burst(&mut buf, arrive, len, amp * first, 25.0, hi, 0.05, &mut rnd);
        // Each piece also sets the air rolling for a while after it passes.
        burst(
            &mut buf,
            arrive,
            len * 6.0,
            amp * 0.5,
            20.0,
            (hi * 0.3).max(60.0),
            0.3,
            &mut rnd,
        );
    }
    for s in buf.iter_mut() {
        *s = (*s * 0.9).tanh();
    }
    buf
}
