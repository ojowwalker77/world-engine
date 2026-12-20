//! How long one arena life takes, with and without hunters: `cargo run --release -p we-train
//! --example time_life -- BRAIN.bin` (any brain file; random weights when none is given).
use std::time::Instant;

use we_train::arena::{self, Driver, Setup};
use we_train::world::{Ground, grow};
use we_world::life::animals::Species;
use we_world::life::animals::brain::{self, WEIGHTS};

fn main() {
    let w = grow(&Ground::default()).remove(0);
    let z = std::env::args()
        .nth(1)
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| brain::from_bytes(&b))
        .unwrap_or_else(|| {
            (0..WEIGHTS)
                .map(|k| ((k * 7919) % 200) as f32 / 1000.0 - 0.1)
                .collect()
        });
    for (name, kinds) in [
        ("zebras alone", vec![(Species::Zebra, 20)]),
        (
            "zebras and lions",
            vec![(Species::Zebra, 20), (Species::Lion, 4)],
        ),
    ] {
        let setup = Setup {
            kinds: kinds.clone(),
            ..Setup::default()
        };
        let d: Vec<Driver> = kinds.iter().map(|_| Driver::Brain(&z)).collect();
        let t = Instant::now();
        let o = arena::run(&w, &setup, &d, 5);
        println!(
            "{name}: {:.1} s, zebras alive {} killed {}",
            t.elapsed().as_secs_f64(),
            o[0].alive_end,
            o[0].died_killed
        );
    }
}
