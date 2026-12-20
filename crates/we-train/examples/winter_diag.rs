//! Where a band sleeps through winter (days 300 to 90), and whether a whole roof and a burning
//! fire are there: three years alone and three asked by the sensible asker.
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
}
impl Watch for W {
    fn step(&mut self, s: &settlers::Step) {
        let winter = s.day_of_year >= 300 || s.day_of_year < 90;
        if !winter {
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
            if r {
                self.roof += 1.0
            }
            if f {
                self.fire += 1.0
            }
            if r && f {
                self.both += 1.0
            }
        }
    }
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let w = mind::from_file(&std::fs::read(&a[0]).unwrap()).unwrap();
    let v = Valley::grow(5, 60);
    // Ten winter days in a camp laid in for it: a whole roof, a ton of wood, a fire going.
    let camp = Setup {
        landing_day: 330,
        days: 10,
        start: Start {
            roof: true,
            pile_kg: 1000.0,
            fire: true,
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
            "winter camp, {name}: alive {:.1} of 11; sleep under roof {:.0}%, by fire {:.0}%, both {:.0}%; fire-hours/day {:.1}",
            alive / 6.0,
            100.0 * x.roof / x.sleep.max(1.0),
            100.0 * x.fire / x.sleep.max(1.0),
            100.0 * x.both / x.sleep.max(1.0),
            x.burning_h / x.n.max(1.0)
        );
    }
    for asks in [Asks::None, Asks::Player] {
        let mut x = W::default();
        let mut alive = 0.0;
        for b in 0..3u64 {
            let o = settlers::live_watched(
                &v,
                &Setup {
                    asks,
                    ..Setup::default()
                },
                Driver::Brain(&w),
                9000 + b,
                &mut x,
            );
            alive += o.alive_end as f64;
        }
        println!(
            "{asks:?}: alive end {:.1}; winter sleep steps {:.0}: under whole roof {:.0}%, by a fire {:.0}%, both {:.0}%; camp wood laid {:.0} kg/day mean; fire-hours/day {:.1}",
            alive / 3.0,
            x.sleep,
            100.0 * x.roof / x.sleep.max(1.0),
            100.0 * x.fire / x.sleep.max(1.0),
            100.0 * x.both / x.sleep.max(1.0),
            x.pile / x.n.max(1.0),
            x.burning_h / x.n.max(1.0)
        );
    }
}
