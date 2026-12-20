//! Live the band headless and print each day: who is alive, what they did, what happened.
//!
//! ```text
//! cargo run --release -p we-play --example band -- BRAIN.bin [DAYS] [ASK DAY HOUR]
//! cargo run --release -p we-play --example band -- people.bin 20 wood 1 8
//! ```
//! An ask is given at the landing spot.

use std::collections::BTreeMap;

use we_play::{Asked, Config, run};
use we_scene::people::{AskKind, AskSpot, PeopleWhat};
use we_train::settlers::Valley;
use we_world::life::people::mind;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let brain = mind::from_file(&std::fs::read(&a[0]).expect("read the brain")).expect("a brain");
    let days: u32 = a.get(1).map_or(10, |d| d.parse().unwrap());
    let mut c = Config::new(5, brain);
    c.days = days;
    let t = std::time::Instant::now();
    let valley = Valley::grow(c.seed, c.plant_years);
    eprintln!("valley grown in {:.1} s", t.elapsed().as_secs_f32());
    let mut asks = Vec::new();
    if a.len() >= 5 {
        let kind = match a[2].as_str() {
            "wood" => AskKind::Wood,
            "food" => AskKind::Food,
            "roof" => AskKind::Build,
            _ => AskKind::Sow,
        };
        let n = valley.n;
        let m = valley.cell_m * 10.0;
        asks.push(Asked {
            d: a[3].parse().unwrap(),
            hour: a[4].parse().unwrap(),
            ask: Some(AskSpot {
                kind,
                x_dm: (((valley.landing % n) as f32 + 0.5) * m) as u16,
                y_dm: (((valley.landing / n) as f32 + 0.5) * m) as u16,
            }),
        });
    }
    let t = std::time::Instant::now();
    let out = run(&c, &valley, &asks);
    eprintln!(
        "{} days lived in {:.2} s",
        out.len(),
        t.elapsed().as_secs_f32()
    );
    let world = we_play::world_days(&c, out.len() as u32);
    let mut chronicle = we_scene::chronicle::Chronicle::new(c.seed);
    for (d, day) in out.iter().enumerate() {
        for l in chronicle.push(&world[d], Some(day)) {
            println!(
                "  > {} {:02}h  {}",
                we_scene::chronicle::date(l.day),
                l.hour,
                l.text
            );
        }
        let mut tasks: BTreeMap<String, u32> = BTreeMap::new();
        for s in &day.spots {
            *tasks.entry(format!("{:?}", s.task)).or_default() += 1;
        }
        let walked = day.spots.iter().filter(|s| s.walking).count();
        let events: Vec<String> = day
            .events
            .iter()
            .filter(|e| !matches!(e.what, PeopleWhat::Cold | PeopleWhat::Hungry))
            .map(|e| format!("{:02}h {:?} {:?}", e.hour, e.who, e.what))
            .collect();
        let cold = day
            .events
            .iter()
            .filter(|e| e.what == PeopleWhat::Cold)
            .count();
        let hungry = day
            .events
            .iter()
            .filter(|e| e.what == PeopleWhat::Hungry)
            .count();
        println!(
            "day {d:>3} (year day {}): alive {:>2}, walked {walked:>3} person-hours, cold {cold}, hungry {hungry}, tasks {:?}",
            (c.landing_day + d as u32) % 360,
            day.alive,
            tasks
        );
        for e in events {
            println!("        {e}");
        }
    }
}
