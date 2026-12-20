//! The generation pass in the real valley: a band lands, lives a year, then the elders pick
//! and the world lives 15 more years hour by hour, children born with bodies built from their
//! parents' genes. Compares the band left to itself, the band whose camp is laid in each
//! autumn (a stand-in for the player), and the same with the elders raising the children bold
//! and diligent. Writes `report.md` to DIR.
//!
//!   cargo run --release -p we-train --example generation_pass -- BRAIN.bin DIR [SEEDS]
use std::fmt::Write;

use rayon::prelude::*;
use we_genes::band::PASS_YEARS;
use we_genes::traits::{GIFTS, Trait};
use we_train::kin::{Census, Pass};
use we_train::settlers::{self, Driver, Outcome, Setup, Valley, YEAR_DAYS};
use we_world::life::people::mind;

struct Case {
    name: &'static str,
    stock: bool,
    picks: Vec<Trait>,
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let w = mind::from_file(&std::fs::read(&a[0]).expect("brain")).expect("a brain");
    let dir = std::path::PathBuf::from(&a[1]);
    let seeds: u64 = a.get(2).map_or(6, |s| s.parse().expect("seeds"));
    std::fs::create_dir_all(&dir).expect("dir");
    let v = Valley::grow(5, 60);
    let cases = [
        Case {
            name: "Left to itself",
            stock: false,
            picks: vec![],
        },
        Case {
            name: "Camp laid in each autumn",
            stock: true,
            picks: vec![],
        },
        Case {
            name: "Camp laid in each autumn, elders raise the children bold and diligent",
            stock: true,
            picks: vec![Trait::Boldness, Trait::Diligence],
        },
    ];
    let day = YEAR_DAYS;
    let jobs: Vec<(usize, u64)> = (0..cases.len())
        .flat_map(|c| (1..=seeds).map(move |s| (c, s)))
        .collect();
    let t = std::time::Instant::now();
    let runs: Vec<(usize, u64, Outcome)> = jobs
        .par_iter()
        .map(|&(c, seed)| {
            let s = Setup {
                days: day + PASS_YEARS * YEAR_DAYS,
                autumn_stock: cases[c].stock,
                pass: Some(Pass {
                    day,
                    picks: cases[c].picks.clone(),
                }),
                ..Setup::default()
            };
            (c, seed, settlers::live(&v, &s, Driver::Brain(&w), seed))
        })
        .collect();
    let mut r = String::new();
    writeln!(r, "# The generation pass in the real valley\n").unwrap();
    writeln!(
        r,
        "11 founders land on day 140 and live a year; then the pass: the elders (40 and over) pick, and the world lives {PASS_YEARS} years hour by hour. {seeds} seeds per case, brain `{}`. {:.0} s.\n",
        a[0],
        t.elapsed().as_secs_f32()
    )
    .unwrap();
    for (ci, c) in cases.iter().enumerate() {
        let os: Vec<(u64, &Outcome)> = runs
            .iter()
            .filter(|r| r.0 == ci)
            .map(|r| (r.1, &r.2))
            .collect();
        let n = os.len() as f32;
        let pairs: Vec<(&Census, &Census)> = os
            .iter()
            .filter_map(|(_, o)| o.pass.as_ref().map(|(b, e)| (b, e)))
            .collect();
        let m = |f: &dyn Fn(&Census) -> f32, after: bool| {
            pairs
                .iter()
                .map(|(b, e)| f(if after { e } else { b }))
                .sum::<f32>()
                / pairs.len().max(1) as f32
        };
        let lives = pairs.iter().filter(|(_, e)| e.alive > 0).count();
        writeln!(r, "## {}\n", c.name).unwrap();
        writeln!(
            r,
            "- Band still alive at the end of the pass: {lives} of {}",
            os.len()
        )
        .unwrap();
        writeln!(
            r,
            "- People: {:.1} at the pass ({:.1} grown, {:.1} elders) -> {:.1} after it ({:.1} grown, {:.1} children, {:.1} elders)",
            m(&|c| c.alive as f32, false), m(&|c| c.grown as f32, false), m(&|c| c.elders as f32, false),
            m(&|c| c.alive as f32, true), m(&|c| c.grown as f32, true), m(&|c| c.children as f32, true), m(&|c| c.elders as f32, true)
        )
        .unwrap();
        let births: f32 = os.iter().map(|(_, o)| o.births as f32).sum::<f32>() / n;
        writeln!(
            r,
            "- Children born alive over the whole run: {births:.1} per band"
        )
        .unwrap();
        let mut deaths: Vec<(&str, u32)> = Vec::new();
        for (_, o) in &os {
            for &(k, x) in &o.deaths {
                match deaths.iter_mut().find(|d| d.0 == k) {
                    Some(d) => d.1 += x,
                    None => deaths.push((k, x)),
                }
            }
        }
        let dl: Vec<String> = deaths
            .iter()
            .map(|(k, x)| format!("{k} {:.1}", *x as f32 / n))
            .collect();
        writeln!(r, "- Deaths per band: {}", dl.join(", ")).unwrap();
        let asked = c.picks.len();
        let picked = m(&|c| c.elders.min(asked) as f32, false);
        writeln!(
            r,
            "- Picks taken (one per elder, at most the {} asked): {picked:.1}",
            c.picks.len()
        )
        .unwrap();
        writeln!(
            r,
            "- Children at the end: boldness {:+.2}, diligence {:+.2} (0 is the usual, -1 to 1); everyone alive: boldness {:+.2}, diligence {:+.2}",
            m(&|c| c.children_temperament_of(Trait::Boldness), true),
            m(&|c| c.children_temperament_of(Trait::Diligence), true),
            m(&|c| if c.alive > 0 { c.temperament_of(Trait::Boldness) } else { 0.0 }, true),
            m(&|c| if c.alive > 0 { c.temperament_of(Trait::Diligence) } else { 0.0 }, true),
        )
        .unwrap();
        writeln!(
            r,
            "- Gene variety (heterozygosity): {:.2} -> {:.2}; inbreeding {:.3} -> {:.3}",
            m(&|c| c.heterozygosity, false),
            m(&|c| c.heterozygosity, true),
            m(&|c| c.inbreeding, false),
            m(&|c| c.inbreeding, true)
        )
        .unwrap();
        let carriers: Vec<String> = GIFTS
            .iter()
            .enumerate()
            .map(|(i, g)| {
                format!(
                    "{} {:.1}->{:.1}",
                    g.name(),
                    m(&|c| c.gift_carriers[i] as f32, false),
                    m(&|c| c.gift_carriers[i] as f32, true)
                )
            })
            .collect();
        writeln!(r, "- Carriers of each inclination: {}", carriers.join(", ")).unwrap();
        writeln!(r, "\n| seed | at pass | after | born | founders left | deaths |\n|---|---|---|---|---|---|").unwrap();
        for (seed, o) in &os {
            let (b, e) = o.pass.clone().unwrap_or_default();
            let d: Vec<String> = o.deaths.iter().map(|(k, x)| format!("{k} {x}")).collect();
            writeln!(
                r,
                "| {seed} | {} | {} ({} children) | {} | {} | {} |",
                b.alive,
                e.alive,
                e.children,
                o.births,
                o.alive_end,
                d.join(", ")
            )
            .unwrap();
        }
        writeln!(r).unwrap();
    }
    std::fs::write(dir.join("report.md"), &r).expect("write");
    print!("{r}");
}
