use we_sound::rain::{self, Targets};
use we_sound::stream::{self, Flow};
use we_sound::thunder;

fn rms(b: &[f32]) -> f64 {
    (b.iter().map(|&x| (x as f64).powi(2)).sum::<f64>() / b.len() as f64).sqrt()
}

fn brightness(b: &[f32]) -> f64 {
    let d: f64 = b
        .windows(2)
        .map(|w| (w[1] - w[0]) as f64)
        .map(|x| x * x)
        .sum();
    let a: f64 = b
        .iter()
        .map(|&x| (x as f64).powi(2))
        .sum::<f64>()
        .max(1e-12);
    (d / a).sqrt() * 44_100.0 / (2.0 * std::f64::consts::PI)
}

fn first_sound(b: &[f32]) -> f64 {
    b.iter().position(|x| x.abs() > 0.01).unwrap_or(b.len()) as f64 / 44_100.0
}

#[test]
fn a_dry_river_is_silent_and_more_water_is_louder() {
    let dry = stream::render(
        &Flow {
            litres_s: 0.0,
            slope: 0.05,
        },
        3.0,
        2.0,
        1,
    );
    let brook = stream::render(
        &Flow {
            litres_s: 20.0,
            slope: 0.05,
        },
        3.0,
        2.0,
        1,
    );
    let river = stream::render(
        &Flow {
            litres_s: 3000.0,
            slope: 0.05,
        },
        3.0,
        2.0,
        1,
    );
    assert_eq!(rms(&dry), 0.0);
    assert!(rms(&river) > 1.5 * rms(&brook) && rms(&brook) > 0.005);
    let flat = Flow {
        litres_s: 50.0,
        slope: 0.01,
    };
    let steep = Flow {
        litres_s: 50.0,
        slope: 0.3,
    };
    assert!(
        steep.bubbles_per_s() > 2.0 * flat.bubbles_per_s(),
        "rapids trap more air"
    );
    assert!(
        stream::render(&flow_sane(), 3.0, 2.0, 2)
            .iter()
            .all(|x| x.is_finite() && x.abs() <= 1.0)
    );
}

fn flow_sane() -> Flow {
    Flow {
        litres_s: 50_000.0,
        slope: 1.0,
    }
}

fn targets(water: f64, leaves: f64, grass: f64, hard: f64) -> Targets {
    Targets {
        water,
        leaves,
        grass,
        snow: 0.0,
        ground: 1.0 - water - leaves - grass,
        hard,
    }
}

#[test]
fn rain_follows_how_hard_it_falls_and_what_it_hits() {
    let rock = targets(0.0, 0.0, 0.0, 0.95);
    assert_eq!(rms(&rain::render(&rock, 0.0, 2.0, 2.0, 1)), 0.0);
    let drizzle = rain::render(&rock, 0.5, 2.0, 2.0, 1);
    let storm = rain::render(&rock, 30.0, 2.0, 2.0, 1);
    assert!(rms(&storm) > 2.0 * rms(&drizzle));
    let soil = rain::render(&targets(0.0, 0.0, 0.0, 0.1), 5.0, 2.0, 2.0, 1);
    let on_rock = rain::render(&rock, 5.0, 2.0, 2.0, 1);
    assert!(
        brightness(&on_rock) > brightness(&soil),
        "rock ticks, soil pats"
    );
    let pond = rain::render(&targets(1.0, 0.0, 0.0, 0.1), 5.0, 2.0, 2.0, 1);
    let trees = rain::render(&targets(0.0, 1.0, 0.0, 0.1), 5.0, 2.0, 2.0, 1);
    assert!(
        (brightness(&pond) - brightness(&trees)).abs() > 500.0,
        "water and leaves differ"
    );
}

#[test]
fn thunder_is_late_dull_and_quiet_with_distance() {
    let near = thunder::render(300.0, 12.0, 4);
    let far = thunder::render(6000.0, 30.0, 4);
    assert!(first_sound(&near) < 1.5 && first_sound(&far) > 15.0);
    assert!(rms(&near) > 3.0 * rms(&far));
    let tail = |b: &[f32]| b[b.len() / 2..].to_vec();
    assert!(brightness(&near) > brightness(&tail(&far)));
    assert!(
        near.iter()
            .chain(&far)
            .all(|x| x.is_finite() && x.abs() <= 1.0)
    );
}
