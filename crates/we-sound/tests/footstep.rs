use we_sound::ground::{Ground, Surface};
use we_sound::step::render;
use we_sound::walker::{HORSE, PERSON};
use we_world::land::rock::Rock;

fn base() -> Ground {
    Ground {
        rock: Rock::Granite,
        soil_cm: 0.0,
        sand: 30.0,
        clay: 20.0,
        humus: 2.0,
        wet: 0.1,
        snow_mm: 0.0,
        temp_c: 15.0,
        water_cm: 0.0,
        stems: 0.0,
        canopy: 0.0,
    }
}

fn sand(wet: f64) -> Ground {
    Ground {
        rock: Rock::Sandstone,
        soil_cm: 60.0,
        sand: 80.0,
        clay: 6.0,
        humus: 1.0,
        wet,
        ..base()
    }
}

fn rms(b: &[f32]) -> f64 {
    (b.iter().map(|&x| (x as f64).powi(2)).sum::<f64>() / b.len() as f64).sqrt()
}

/// Rough brightness: how fast the signal changes, as a frequency.
fn brightness(b: &[f32]) -> f64 {
    let d: f64 = b
        .windows(2)
        .map(|w| (w[1] - w[0]) as f64)
        .map(|x| x * x)
        .sum();
    let a: f64 = b.iter().map(|&x| (x as f64).powi(2)).sum();
    (d / a).sqrt() * 44_100.0 / (2.0 * std::f64::consts::PI)
}

#[test]
fn ground_follows_the_cell() {
    let rock = Surface::of(&base());
    let dry = Surface::of(&sand(0.05));
    let damp = Surface::of(&sand(0.55));
    assert!(rock.hard > dry.hard, "bare granite is harder than sand");
    assert!(dry.loose > damp.loose, "dry sand is looser than damp sand");
    assert!(damp.hard > dry.hard, "damp sand packs firmer than dry sand");
    let mud = Surface::of(&Ground {
        rock: Rock::Shale,
        soil_cm: 80.0,
        sand: 15.0,
        clay: 45.0,
        wet: 0.9,
        ..base()
    });
    assert!(
        mud.mud > 0.9 && damp.mud < 0.2,
        "wet clay is mud, wet sand is not"
    );
    let cold = Surface::of(&Ground {
        snow_mm: 40.0,
        temp_c: -12.0,
        ..base()
    });
    let mild = Surface::of(&Ground {
        snow_mm: 40.0,
        temp_c: 0.0,
        ..base()
    });
    assert!(
        cold.cold > 0.0 && mild.cold == 0.0,
        "only cold snow squeaks"
    );
    let clay = Ground {
        rock: Rock::Shale,
        soil_cm: 80.0,
        sand: 15.0,
        clay: 45.0,
        wet: 0.9,
        ..base()
    };
    let frozen = Surface::of(&Ground {
        temp_c: -8.0,
        ..clay
    });
    assert!(
        frozen.mud == 0.0 && frozen.hard > mud.hard,
        "frozen mud is hard ground"
    );
    let ford = Surface::of(&Ground {
        water_cm: 20.0,
        ..clay
    });
    assert!(
        ford.mud == 0.0 && ford.grain_mm > 4.0,
        "a stream bed is gravel, not mud"
    );
}

#[test]
fn same_seed_same_sound() {
    let s = Surface::of(&sand(0.3));
    let g = HORSE.gait("gallop").unwrap();
    assert_eq!(
        render(&s, &HORSE, g, 2.0, 1.5, 9),
        render(&s, &HORSE, g, 2.0, 1.5, 9)
    );
    assert_ne!(
        render(&s, &HORSE, g, 2.0, 1.5, 9),
        render(&s, &HORSE, g, 2.0, 1.5, 10)
    );
}

#[test]
fn every_ground_sounds_and_stays_in_range() {
    let grounds = [
        base(),
        sand(0.05),
        sand(0.55),
        Ground {
            snow_mm: 40.0,
            temp_c: -12.0,
            ..base()
        },
        Ground {
            water_cm: 25.0,
            ..base()
        },
        Ground {
            soil_cm: 100.0,
            stems: 0.9,
            ..base()
        },
    ];
    for g in grounds {
        for (w, gait) in [(&HORSE, "gallop"), (&PERSON, "walk")] {
            let b = render(&Surface::of(&g), w, w.gait(gait).unwrap(), 2.0, 2.0, 1);
            assert!(b.iter().all(|x| x.is_finite() && x.abs() <= 1.0));
            assert!(rms(&b) > 0.002, "{g:?} {} is silent: {}", w.name, rms(&b));
        }
    }
}

#[test]
fn heavier_is_louder_and_far_is_quieter_and_duller() {
    let s = Surface::of(&base());
    let near = render(&s, &HORSE, HORSE.gait("walk").unwrap(), 2.0, 2.0, 3);
    let far = render(&s, &HORSE, HORSE.gait("walk").unwrap(), 40.0, 2.0, 3);
    let person = render(&s, &PERSON, PERSON.gait("walk").unwrap(), 2.0, 2.0, 3);
    assert!(rms(&near) > 2.0 * rms(&person));
    assert!(rms(&near) > 8.0 * rms(&far));
    assert!(brightness(&near) > brightness(&far));
}
