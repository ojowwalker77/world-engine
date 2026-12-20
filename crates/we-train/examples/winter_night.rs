//! A night in each winter month of a year asked by the sensible asker: how the band feels,
//! what the camp holds, and what people do at 2 in the night.
//!
//!   cargo run --release -p we-train --example winter_night -- BRAIN.bin [alone]
use we_train::settlers::{self, Asks, Driver, Setup, Valley, Watch};
use we_world::life::people::mind::{self, TASK_LIST};

struct N {
    at: usize,
    n: usize,
}
impl Watch for N {
    fn step(&mut self, s: &settlers::Step) {
        if s.hour != 2.0 || !matches!(s.day_of_year, 300 | 330 | 350 | 10 | 40 | 70) {
            return;
        }
        let alive: Vec<usize> = (0..s.people.len())
            .filter(|&k| s.did[k].is_some())
            .collect();
        let n = alive.len().max(1) as f32;
        let mut hunger = 0.0;
        let mut cold = 0.0;
        let mut fat = 0.0;
        let mut tasks: Vec<(String, u32)> = Vec::new();
        let mut at_camp = 0;
        let mut far = 0.0;
        for &k in &alive {
            let p = &s.people[k];
            let f = p.body.feel(&p.build);
            hunger += f.hunger;
            cold += f.cold;
            fat += p.body.fat_kg;
            let dx = (p.cell % self.n) as f32 - (self.at % self.n) as f32;
            let dy = (p.cell / self.n) as f32 - (self.at / self.n) as f32;
            far += (dx * dx + dy * dy).sqrt();
            if p.cell == self.at {
                at_camp += 1;
            }
            let t = s.did[k].unwrap().choice.task;
            let name = t.name().to_string();
            match tasks.iter_mut().find(|(x, _)| *x == name) {
                Some((_, c)) => *c += 1,
                None => tasks.push((name, 1)),
            }
        }
        let _ = TASK_LIST;
        let fires = s.camp.burning.iter().filter(|b| **b).count();
        println!(
            "day {:3}: {} alive, {} at camp, {:.0} cells away on average; hunger {:.2} cold {:.2} fat {:.1} kg; camp pile {:.0} kg, fire at camp {}, fires {}, store {:.0} kcal, roof {:.2}; doing {:?}",
            s.day_of_year,
            alive.len(),
            at_camp,
            far / n,
            hunger / n,
            cold / n,
            fat / n,
            s.camp.pile_kg[self.at],
            s.camp.burning[self.at],
            fires,
            s.camp.store[self.at],
            s.camp.roof(self.at),
            tasks
        );
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let w = mind::from_file(&std::fs::read(&a[0]).unwrap()).unwrap();
    let v = Valley::grow(5, 60);
    let asks = if a.get(1).is_some_and(|x| x == "alone") {
        Asks::None
    } else {
        Asks::Player
    };
    let mut n = N {
        at: v.landing,
        n: v.n,
    };
    let setup = Setup {
        asks,
        ..Setup::default()
    };
    let o = settlers::live_watched(&v, &setup, Driver::Brain(&w), 9000, &mut n);
    println!(
        "sown {:.0} m2, grain {:.0} kcal, fish {:.0} kcal, eaten {:.0} kcal, answered {:.0} h",
        o.sown_m2, o.grain_kcal, o.fish_kcal, o.eaten_kcal, o.answered_h
    );
}
