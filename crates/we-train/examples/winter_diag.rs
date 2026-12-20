//! Where people sleep in winter, and whether a whole roof and a burning fire are there.
//!
//! First short lives in a camp laid in for the cold (a whole roof, a ton of wood, a fire going,
//! people spread out from it), landing on several winter days; then three whole years alone
//! and three asked by the sensible asker (winter: days 300 to 90).
//!
//!   cargo run --release -p we-train --example winter_diag -- BRAIN.bin
use we_train::settlers::{self, Asks, Driver, Setup, Start, Valley, Watch};
use we_world::life::people::body::Act;
use we_world::life::people::mind;

#[derive(Default)]
struct W {
    sleep: f64,
    roof: f64,
    fire: f64,
    both: f64,
    pile: f64,
    burning_h: f64,
    n: f64,
    winter_only: bool,
}

impl Watch for W {
    fn step(&mut self, s: &settlers::Step) {
        let winter = s.day_of_year >= 300 || s.day_of_year < 90;
        if self.winter_only && !winter {
            return;
        }
        if s.hour == 0.0 {
            self.pile += s.camp.pile_kg.iter().sum::<f32>() as f64;
            self.n += 1.0;
        }
        self.burning_h += s.camp.burning.iter().filter(|b| **b).count() as f64 * s.step_h as f64;
        for (k, d) in s.did.iter().enumerate() {
            let Some(d) = d else { continue };
            if !matches!(d.act, Act::Sleep) {
                continue;
            }
            let c = s.people[k].cell;
            self.sleep += 1.0;
            let r = s.camp.roof(c) >= 0.99;
            let f = s.camp.burning[c];
            self.roof += r as u8 as f64;
            self.fire += f as u8 as f64;
            self.both += (r && f) as u8 as f64;
        }
    }
}

impl W {
    fn line(&self) -> String {
        let pct = |x: f64| 100.0 * x / self.sleep.max(1.0);
        format!(
            "sleep under a whole roof {:.0}%, by a fire {:.0}%, both {:.0}%; wood laid {:.0} kg/day; fire-hours/day {:.1}",
            pct(self.roof),
            pct(self.fire),
            pct(self.both),
            self.pile / self.n.max(1.0),
            self.burning_h / self.n.max(1.0)
        )
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let w = mind::from_file(&std::fs::read(&a[0]).expect("brain")).expect("a brain");
    let v = Valley::grow(5, 60);
    for (landing_day, days) in [(300, 10), (330, 10), (10, 10), (40, 10), (330, 30)] {
        let camp = Setup {
            landing_day,
            days,
            start: Start {
                roof: true,
                pile_kg: 1000.0,
                fire: true,
                spread: settlers::SPREAD_CELLS,
                ..Start::default()
            },
            ..Setup::default()
        };
        for (name, d) in [
            ("brain", Driver::Brain(&w)),
            ("lab routine", Driver::Routine),
        ] {
            let mut x = W::default();
            let mut alive = 0.0;
            for b in 0..6u64 {
                alive += settlers::live_watched(&v, &camp, d, 9100 + b, &mut x).alive_end as f64;
            }
            println!(
                "camp, day {landing_day} for {days} days, {name}: alive {:.1} of 11; {}",
                alive / 6.0,
                x.line()
            );
        }
    }
    for asks in [Asks::None, Asks::Player] {
        let mut x = W {
            winter_only: true,
            ..W::default()
        };
        let mut alive = 0.0;
        for b in 0..3u64 {
            let setup = Setup {
                asks,
                ..Setup::default()
            };
            alive += settlers::live_watched(&v, &setup, Driver::Brain(&w), 9000 + b, &mut x)
                .alive_end as f64;
        }
        println!(
            "year, {asks:?}: alive at the end {:.1} of 11; winter {}",
            alive / 3.0,
            x.line()
        );
    }
}
