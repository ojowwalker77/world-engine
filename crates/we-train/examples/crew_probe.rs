//! Who answers an ask: a band lands in late spring, and from the second morning the player
//! asks for wood at the camp (and, with `two`, for food there too). How much of the band drops
//! what it was doing to answer, and how much work each ask gets.
//!
//!   cargo run --release -p we-train --example crew_probe -- BRAIN.bin [bands] [two]

use we_train::settlers::{self, Ask, AskSet, Asks, Driver, Setup, Valley, Watch};
use we_world::life::people::mind;

struct Probe {
    asks: AskSet,
    /// Person-steps alive, and answering, in the first four hours of the ask.
    first: [f64; 2],
    /// Person-steps alive, and answering, in daylight hours while asks stand.
    day: [f64; 2],
    /// Who answered at least once.
    ever: Vec<bool>,
    /// The camp's spot, and the wood and food laid there at the last step.
    camp: usize,
    laid: (f32, f32),
}

impl Watch for Probe {
    fn asks(&mut self, d: u32, _hour: f32) -> AskSet {
        if d >= 1 { self.asks } else { [None, None] }
    }
    fn step(&mut self, s: &settlers::Step) {
        self.laid = (s.camp.pile_kg[self.camp], s.camp.store[self.camp]);
        if s.d < 1 || !(7.0..19.0).contains(&s.hour) {
            return;
        }
        self.ever.resize(s.people.len(), false);
        for (k, d) in s.did.iter().enumerate() {
            let Some(d) = d else { continue };
            let a = d.answering as u8 as f64;
            if s.d == 1 && (8.0..12.0).contains(&s.hour) {
                self.first[0] += 1.0;
                self.first[1] += a;
            }
            self.day[0] += 1.0;
            self.day[1] += a;
            self.ever[k] |= d.answering;
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let w = mind::from_file(&std::fs::read(&args[0]).expect("brain")).expect("a brain");
    let bands: u64 = args.get(1).map_or(8, |s| s.parse().unwrap());
    let two = args.get(2).is_some_and(|a| a == "two");
    let v = Valley::grow(5, 60);
    let camp = v.landing;
    let asks: AskSet = if two {
        [Some((Ask::Wood, camp)), Some((Ask::Food, camp))]
    } else {
        [Some((Ask::Wood, camp)), None]
    };
    let setup = Setup {
        days: 6,
        asks: Asks::Watched,
        ..Setup::default()
    };
    let (mut first, mut day, mut ever, mut people) = (0.0, 0.0, 0.0, 0.0);
    let (mut wood, mut food, mut alive) = (0.0, 0.0, 0.0);
    for b in 0..bands {
        let mut p = Probe {
            asks,
            first: [0.0; 2],
            day: [0.0; 2],
            ever: Vec::new(),
            camp,
            laid: (0.0, 0.0),
        };
        let o = settlers::live_watched(&v, &setup, Driver::Brain(&w), 9_000 + b, &mut p);
        first += p.first[1] / p.first[0].max(1.0);
        day += p.day[1] / p.day[0].max(1.0);
        ever += p.ever.iter().filter(|&&e| e).count() as f64;
        people += o.people as f64;
        wood += p.laid.0 as f64;
        food += p.laid.1 as f64;
        alive += o.alive_end as f64;
    }
    let b = bands as f64;
    println!(
        "{}: answering in the first 4 h {:.0}%, in daylight {:.0}%, ever answered {:.1} of {:.0}; \
         at the camp after 6 days: wood {:.0} kg, food {:.0} kcal; alive {:.1}",
        if two { "wood + food" } else { "wood" },
        100.0 * first / b,
        100.0 * day / b,
        ever / b,
        people / b,
        wood / b,
        food / b,
        alive / b
    );
}
