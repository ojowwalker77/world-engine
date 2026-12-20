//! How a settlers' brain answers each ask: ten-day lives in summer and in winter, one steady
//! ask at the camp, and what the band did with its hours.
//!
//!   cargo run --release -p we-train --example ask_probe -- BRAIN.bin [bands] [pull]
//!
//! `pull` sets by hand how strongly every ask draws people to answer it (the straight weights
//! from each kind of ask to answering), to see what answering is worth to the score.

use we_train::settlers::{self, Ask, Asks, Driver, Setup, Start, Valley, Watch};
use we_world::life::people::mind::{self, GO_COUNT, GOES, TASK_LIST, TASKS};

#[derive(Default)]
struct Count {
    go: [f64; GO_COUNT],
    task: [f64; TASKS],
    n: f64,
}

impl Watch for Count {
    fn step(&mut self, s: &settlers::Step) {
        for d in s.did.iter().flatten() {
            self.go[GOES.iter().position(|&g| g == d.choice.go).unwrap()] += 1.0;
            self.task[TASK_LIST.iter().position(|&t| t == d.choice.task).unwrap()] += 1.0;
            self.n += 1.0;
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut w = mind::from_file(&std::fs::read(&args[0]).expect("brain")).expect("a brain");
    if let Some(x) = args.get(2).and_then(|a| a.parse::<f32>().ok()) {
        // A hand-set pull toward answering, only to see what answering is worth to the score.
        let answer = GO_COUNT + TASKS - 1;
        for k in 0..mind::ASK_KINDS {
            let at = mind::WEIGHTS - mind::SKIP * mind::OUTPUTS + answer * mind::SKIP + k;
            w[at] = x;
        }
    }
    let bands: u64 = args.get(1).map_or(4, |s| s.parse().unwrap());
    let v = Valley::grow(5, 60);
    let names = settlers::task_names();
    let gos: [&str; GO_COUNT] = [
        "here", "water", "berries", "shore", "wood", "fire", "shelter", "store", "field", "person",
        "asked",
    ];
    for (season, day) in [("summer", 150u32), ("autumn", 250), ("winter", 330)] {
        for ask in [
            None,
            Some(Ask::Wood),
            Some(Ask::Food),
            Some(Ask::Build),
            Some(Ask::Sow),
        ] {
            if ask == Some(Ask::Sow) && day != 150 {
                continue;
            }
            let setup = Setup {
                landing_day: day,
                days: 10,
                start: Start {
                    roof: ask != Some(Ask::Build),
                    ..Start::default()
                },
                asks: ask.map_or(Asks::None, |a| Asks::Steady(a, None)),
                ..Setup::default()
            };
            let mut c = Count::default();
            let mut answered = 0.0;
            let mut score = 0.0;
            let mut answering = 0.0;
            let mut alive = 0.0;
            for b in 0..bands {
                let o = settlers::live_watched(&v, &setup, Driver::Brain(&w), 7_000 + b, &mut c);
                answered += o.answered_h / o.asked_days.max(1.0);
                answering += o.answering_h / o.alive_days.max(1.0);
                alive += o.alive_end as f64;
                score += o.score;
            }
            let pct = |x: f64| 100.0 * x / c.n.max(1.0);
            let top_go: Vec<String> = (0..GO_COUNT)
                .filter(|&k| pct(c.go[k]) >= 2.0)
                .map(|k| format!("{} {:.0}", gos[k], pct(c.go[k])))
                .collect();
            let top_task: Vec<String> = (0..TASKS)
                .filter(|&k| pct(c.task[k]) >= 2.0)
                .map(|k| format!("{} {:.0}", names[k], pct(c.task[k])))
                .collect();
            println!(
                "{season:6} {:11} score {:.3} answering {:4.1} h answered {:5.2} h/day  alive {:4.1}  go: {}  |  do: {}",
                ask.map_or("none", |a| a.name()),
                score / bands as f64,
                answering / bands as f64,
                answered / bands as f64,
                alive / bands as f64,
                top_go.join(", "),
                top_task.join(", ")
            );
        }
    }
}
