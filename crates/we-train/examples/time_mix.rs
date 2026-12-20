//! How long one mixed arena life takes: `cargo run --release -p we-train --example time_mix`.
use std::time::Instant;

use we_train::arena::{self, Driver, Setup};
use we_train::world::{Ground, grow};
use we_world::life::animals::Species;
use we_world::life::animals::brain::WEIGHTS;

fn main() {
    let w = grow(&Ground::default()).remove(0);
    let z: Vec<f32> = (0..WEIGHTS)
        .map(|k| ((k * 7919) % 200) as f32 / 1000.0 - 0.1)
        .collect();
    let kinds = vec![
        (Species::Zebra, 10),
        (Species::Wildebeest, 10),
        (Species::Gazelle, 6),
        (Species::Impala, 6),
        (Species::Buffalo, 6),
        (Species::Giraffe, 3),
        (Species::Warthog, 4),
        (Species::Lion, 3),
        (Species::Hyena, 3),
        (Species::Cheetah, 2),
        (Species::Elephant, 3),
        (Species::Baboon, 6),
    ];
    let setup = Setup {
        kinds: kinds.clone(),
        days: 1.0,
        ..Setup::default()
    };
    let d: Vec<Driver> = kinds.iter().map(|_| Driver::Brain(&z)).collect();
    let t = Instant::now();
    let o = arena::run(&w, &setup, &d, 5);
    let alive: u32 = o.iter().map(|o| o.alive_end).sum();
    println!(
        "mixed day: {:.1} s, alive {alive}",
        t.elapsed().as_secs_f64()
    );
}
