use we_sound::ground::{Ground, Surface};
use we_sound::mix::{Inputs, LayerMix, ground_inputs, rules};
use we_world::land::rock::Rock;

fn ground(rock: Rock, soil_cm: f64, sand: f64, clay: f64, wet: f64) -> Ground {
    Ground {
        rock,
        soil_cm,
        sand,
        clay,
        humus: 2.0,
        wet,
        snow_mm: 0.0,
        temp_c: 15.0,
        water_cm: 0.0,
        stems: 0.0,
    }
}

fn mix(g: &Ground, extra: &[(&str, f64)]) -> Vec<LayerMix> {
    let r = rules();
    let mut i: Inputs = ground_inputs(&Surface::of(g));
    for (k, v) in extra {
        i.insert(k.to_string(), *v);
    }
    r.sound("footstep").unwrap().mix(&r.air, &i).layers
}

fn gain(m: &[LayerMix], key: &str) -> f64 {
    m.iter().find(|l| l.key == key).unwrap().gain
}

fn loudest(m: &[LayerMix]) -> &str {
    &m.iter()
        .max_by(|a, b| a.gain.total_cmp(&b.gain))
        .unwrap()
        .key
}

#[test]
fn rules_name_only_known_inputs() {
    let r = rules();
    let known: Vec<&str> = r.inputs.iter().map(|i| i.key.as_str()).collect();
    let mut curves = vec![&r.air.cutoff_hz, &r.air.floor_db];
    for s in &r.sounds {
        curves.extend(&s.loud);
        curves.extend(&s.pitch);
        for l in &s.layers {
            curves.extend(&l.volume);
            curves.extend(&l.pitch);
        }
    }
    for c in curves {
        assert!(
            known.contains(&c.input.as_str()),
            "unknown input {}",
            c.input
        );
        assert!(
            c.points.windows(2).all(|w| w[0][0] <= w[1][0]),
            "{} not in order",
            c.input
        );
    }
}

#[test]
fn the_ground_picks_the_layer() {
    let rock = mix(&ground(Rock::Granite, 0.0, 30.0, 20.0, 0.1), &[]);
    assert_eq!(loudest(&rock), "hard");
    let sand = mix(&ground(Rock::Alluvium, 80.0, 90.0, 3.0, 0.05), &[]);
    assert_eq!(loudest(&sand), "sand");
    let mud = mix(&ground(Rock::Alluvium, 80.0, 10.0, 45.0, 0.95), &[]);
    assert!(gain(&mud, "mud") > 0.5);
    assert!(gain(&rock, "mud") == 0.0);
    let mut deep = ground(Rock::Alluvium, 60.0, 40.0, 20.0, 0.5);
    deep.snow_mm = 40.0;
    deep.temp_c = -12.0;
    let snow = mix(&deep, &[]);
    assert_eq!(loudest(&snow), "snow");
    assert!(gain(&snow, "squeak") > 0.3);
}

#[test]
fn distance_and_weight() {
    let g = ground(Rock::Granite, 0.0, 30.0, 20.0, 0.1);
    let near = gain(&mix(&g, &[("distance_m", 2.0)]), "hard");
    let far = gain(&mix(&g, &[("distance_m", 32.0)]), "hard");
    assert!((20.0 * (near / far).log10() - 24.0).abs() < 0.1);
    let horse = mix(&g, &[("kg", 500.0)]);
    let child = mix(&g, &[("kg", 20.0)]);
    assert!(horse[0].pitch < 1.0 && child[0].pitch > 1.0);
}

#[test]
fn zooming_out_drops_quiet_sounds() {
    let r = rules();
    let s = r.sound("footstep").unwrap();
    let at = |d: f64, z: f64| {
        let i: Inputs = [("distance_m".to_string(), d), ("zoom".to_string(), z)].into();
        s.mix(&r.air, &i).audible
    };
    assert!(at(10.0, 0.0));
    assert!(!at(10.0, 1.0));
    assert!(!at(400.0, 0.0));
}
