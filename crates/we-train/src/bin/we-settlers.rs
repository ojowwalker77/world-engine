//! Train the settlers' brain in the sandbox valley and report what came of it.
//!
//!   we-settlers [--seed 5] [--plants 60] [--people 11] [--life-days 6] [--landing 140]
//!               [--days 360] [--from FILE] [--first-gen 0] [--gens 100] [--pairs 24]
//!               [--lives 6] [--sigma 0.1] [--lr 0.005] [--judge 6] [--focus ask|go|out|ask,go] [--out DIR]
//!
//! Grows the sandbox (`--seed`, plants grown `--plants` years) and records a year of it. A band
//! of `--people` founders (drawn by the genes engine), each person with their own copy of one
//! brain, lives short lives of `--life-days` days from any day of the year, the camp in any
//! state and the band asked something or not (`settlers::everyday`). Each generation tries
//! `--pairs` pairs of small changes to the brain, each on the same `--lives` lives.
//!
//! The report judges everyday living on held-out short lives, then a whole year (landing on day
//! `--landing`, `--days` days) twice: the band left alone, and the band asked by a sensible
//! asker looking ahead to winter.
//!
//! `--focus ask` trains only the part of the brain an ask reaches (`mind::ask_part`): what
//! people do when nothing is asked stays exactly as it was. `--focus go` trains only where people
//! head and whether they tend a fire (`mind::go_part`); `--focus out` trains the whole output side (`mind::out_part`); a list such as `--focus
//! ask,go` trains each part named.
//!
//! `--from FILE` starts from a saved brain (an untrained one otherwise), even one saved before
//! inputs or outputs were added (they start at nought). To go on from an earlier run, pass its
//! brain and `--first-gen` past its last generation, so the bands are new. Writes into `--out`
//! (default `settlers`): `curve.csv`, `people.bin` (the brain) and `report.md`, which sets the
//! band standing still, the starting brain and the trained brain side by side on `--judge`
//! bands none of them trained on. `--gens 0` only judges.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use rayon::prelude::*;
use we_train::es::Es;
use we_train::settlers::{self, Driver, Outcome, Setup, Valley};
use we_train::{Rng, mix};
use we_world::life::people::mind::{self, TASKS, WEIGHTS};

struct Args {
    seed: u64,
    plants: u32,
    setup: Setup,
    life_days: u32,
    from: Option<PathBuf>,
    gens: u64,
    first_gen: u64,
    pairs: usize,
    lives: u64,
    sigma: f32,
    lr: f32,
    judge: u64,
    focus: Option<String>,
    out: PathBuf,
}

fn parse() -> Result<Args, String> {
    let mut a = Args {
        seed: 5,
        plants: 60,
        setup: Setup::default(),
        life_days: settlers::LIFE_DAYS,
        from: None,
        gens: 100,
        first_gen: 0,
        pairs: 24,
        lives: 6,
        sigma: 0.1,
        lr: 0.005,
        judge: 6,
        focus: None,
        out: PathBuf::from("settlers"),
    };
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let mut v = || it.next().ok_or(format!("{k} needs a value"));
        let num = |s: String| s.parse::<f64>().map_err(|e| format!("{s}: {e}"));
        match k.as_str() {
            "--seed" => a.seed = num(v()?)? as u64,
            "--plants" => a.plants = num(v()?)? as u32,
            "--people" => a.setup.people = num(v()?)? as usize,
            "--landing" => a.setup.landing_day = num(v()?)? as u32,
            "--days" => a.setup.days = num(v()?)? as u32,
            "--life-days" => a.life_days = num(v()?)? as u32,
            "--from" => a.from = Some(PathBuf::from(v()?)),
            "--gens" => a.gens = num(v()?)? as u64,
            "--first-gen" => a.first_gen = num(v()?)? as u64,
            "--pairs" => a.pairs = num(v()?)? as usize,
            "--lives" => a.lives = num(v()?)? as u64,
            "--sigma" => a.sigma = num(v()?)? as f32,
            "--lr" => a.lr = num(v()?)? as f32,
            "--judge" => a.judge = num(v()?)? as u64,
            "--out" => a.out = PathBuf::from(v()?),
            "--focus" => {
                let f = v()?;
                if f.split(',').any(|x| !["ask", "go", "out"].contains(&x)) {
                    return Err(format!(
                        "--focus {f}: ask, go, out, or a list such as ask,go"
                    ));
                }
                a.focus = Some(f);
            }
            _ => return Err(format!("unknown argument {k}")),
        }
    }
    Ok(a)
}

/// Bands no try ever trained on.
const HELD_OUT: u64 = 1_000_000;

fn judge(v: &Valley, s: &Setup, d: Driver, bands: u64) -> Vec<Outcome> {
    (0..bands)
        .into_par_iter()
        .map(|k| settlers::live(v, s, d, mix(HELD_OUT, k)))
        .collect()
}

/// Held-out short lives, each in its own drawn setup.
fn judge_everyday(v: &Valley, life: &Setup, d: Driver, lives: u64) -> Vec<(Setup, Outcome)> {
    (0..lives)
        .into_par_iter()
        .map(|k| {
            let s = Setup {
                whim: mind::WHIM,
                ..settlers::everyday(life, v, mix(HELD_OUT + 1, k))
            };
            let o = settlers::live(v, &s, d, mix(HELD_OUT, k));
            (s, o)
        })
        .collect()
}

fn everyday_row(name: &str, os: &[(Setup, Outcome)]) -> String {
    let only: Vec<Outcome> = os.iter().map(|(_, o)| o.clone()).collect();
    let alive = mean(&only, |o| o.alive_end as f64 / o.people.max(1) as f64);
    let pd = |f: &dyn Fn(&Outcome) -> f64| mean(&only, |o| o.per_person_day(f(o)));
    let asked: Vec<&Outcome> = os
        .iter()
        .filter(|(s, _)| s.asks != settlers::Asks::None)
        .map(|(_, o)| o)
        .collect();
    let asked_days = asked.iter().map(|o| o.asked_days).sum::<f64>().max(1e-6);
    let answered = asked.iter().map(|o| o.answered_h).sum::<f64>() / asked_days;
    let answering = asked.iter().map(|o| o.answering_h).sum::<f64>() / asked_days;
    format!(
        "| {name} | {:.3} | {:.0}% | {:.0} | {:.0} | {:.0} | {:.1} | {:.1} | {answering:.1} | {answered:.2} |",
        mean(&only, |o| o.score),
        100.0 * alive,
        pd(&|o| o.eaten_kcal),
        pd(&|o| o.berries_kcal),
        pd(&|o| o.fish_kcal),
        pd(&|o| o.wood_kg),
        mean(&only, |o| o.fires as f64),
    )
}

fn everyday_deaths(os: &[(Setup, Outcome)]) -> String {
    let only: Vec<Outcome> = os.iter().map(|(_, o)| o.clone()).collect();
    deaths(&only)
}

fn mean(os: &[Outcome], f: impl Fn(&Outcome) -> f64) -> f64 {
    os.iter().map(f).sum::<f64>() / os.len().max(1) as f64
}

fn row(name: &str, os: &[Outcome]) -> String {
    let people = mean(os, |o| o.people as f64);
    let alive = mean(os, |o| o.alive_end as f64);
    let mid = mean(os, |o| o.alive_midwinter.unwrap_or(0) as f64);
    let died: Vec<f64> = os
        .iter()
        .filter_map(|o| o.first_death.map(|d| d as f64))
        .collect();
    let first = if died.is_empty() {
        "none".to_string()
    } else {
        format!("{:.0}", died.iter().sum::<f64>() / died.len() as f64)
    };
    let pd = |f: &dyn Fn(&Outcome) -> f64| mean(os, |o| o.per_person_day(f(o)));
    format!(
        "| {name} | {:.3} | {alive:.1} of {people:.0} | {mid:.1} | {first} | {:.0} | {:.0} | {:.0} | {:.0} | {:.0} | {:.1} | {:.1} | {:.2} | {:.1} | {:.0} |",
        mean(os, |o| o.score),
        pd(&|o| o.eaten_kcal),
        pd(&|o| o.berries_kcal),
        pd(&|o| o.fish_kcal),
        pd(&|o| o.grain_kcal),
        mean(os, |o| o.sown_m2),
        pd(&|o| o.wood_kg),
        mean(os, |o| o.fires as f64),
        mean(os, |o| o.roof as f64),
        mean(os, |o| o.births as f64),
        mean(os, |o| o.nearest_m()),
    )
}

fn deaths(os: &[Outcome]) -> String {
    let mut all: Vec<(&str, u32)> = Vec::new();
    for o in os {
        for &(k, c) in &o.deaths {
            match all.iter_mut().find(|(x, _)| *x == k) {
                Some((_, n)) => *n += c,
                None => all.push((k, c)),
            }
        }
    }
    if all.is_empty() {
        return "none".into();
    }
    all.iter()
        .map(|(k, c)| format!("{k} {:.1}", *c as f64 / os.len() as f64))
        .collect::<Vec<_>>()
        .join(", ")
}

fn hours(os: &[Outcome]) -> String {
    let names = settlers::task_names();
    let alive = mean(os, |o| o.alive_days).max(1e-6);
    let mut parts: Vec<String> = (0..TASKS)
        .map(|k| format!("{} {:.1}", names[k], mean(os, |o| o.task_h[k]) / alive))
        .collect();
    parts.push(format!("walking {:.1}", mean(os, |o| o.walk_h) / alive));
    parts.join(", ")
}

fn main() -> ExitCode {
    let a = match parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    if let Err(e) = std::fs::create_dir_all(&a.out) {
        eprintln!("{}: {e}", a.out.display());
        return ExitCode::FAILURE;
    }
    let t = Instant::now();
    let valley = Valley::grow(a.seed, a.plants);
    println!(
        "valley    seed {} grown and a year recorded in {:.1} s, landing cell {}",
        a.seed,
        t.elapsed().as_secs_f64(),
        valley.landing
    );
    let start: Vec<f32> = match &a.from {
        Some(p) => match std::fs::read(p).ok().and_then(|b| mind::from_file(&b)) {
            Some(w) => w,
            None => {
                eprintln!("{}: not a brain of {WEIGHTS} weights", p.display());
                return ExitCode::FAILURE;
            }
        },
        None => {
            let mut r = Rng::new(mix(a.seed, 7));
            (0..WEIGHTS).map(|_| 0.1 * r.normal()).collect()
        }
    };
    let mut es = Es::new(start.clone(), a.pairs, a.sigma, a.lr);
    if let Some(f) = &a.focus {
        let parts: Vec<Vec<bool>> = f
            .split(',')
            .map(|x| {
                if x == "ask" {
                    mind::ask_part()
                } else {
                    mind::go_part()
                }
            })
            .collect();
        es.mask = Some((0..WEIGHTS).map(|j| parts.iter().any(|p| p[j])).collect());
    }
    let life = Setup {
        days: a.life_days,
        ..a.setup.clone()
    };
    let mut curve = String::from("generation,mean,best,seconds\n");
    let t0 = Instant::now();
    for g in a.first_gen..a.first_gen + a.gens {
        let lives: Vec<u64> = (0..a.lives).map(|k| mix(g, k)).collect();
        let v = &valley;
        let setups: Vec<Setup> = lives
            .iter()
            .map(|&seed| settlers::everyday(&life, v, seed))
            .collect();
        let score = |w: &[f32]| -> f64 {
            lives
                .iter()
                .zip(&setups)
                .map(|(&seed, s)| settlers::live(v, s, Driver::Brain(w), seed).score)
                .sum::<f64>()
                / lives.len() as f64
        };
        let r = es.step(g, score);
        let secs = t0.elapsed().as_secs_f64();
        let _ = writeln!(curve, "{g},{:.4},{:.4},{secs:.1}", r.mean, r.best);
        if g % 5 == 0 || g + 1 == a.first_gen + a.gens {
            println!("gen {g:>4}  {:.3}/{:.3}  {secs:.0} s", r.mean, r.best);
            let _ = std::fs::write(a.out.join("curve.csv"), &curve);
            let _ = std::fs::write(a.out.join("people.bin"), mind::to_file(&es.theta));
        }
    }
    let train_s = t0.elapsed().as_secs_f64();

    let tj = Instant::now();
    let short = a.judge * 8;
    let e_still = judge_everyday(&valley, &life, Driver::Still, short);
    let e_first = judge_everyday(&valley, &life, Driver::Brain(&start), short);
    let e_trained = judge_everyday(&valley, &life, Driver::Brain(&es.theta), short);
    let alone = a.setup.clone();
    let asked = Setup {
        asks: settlers::Asks::Player,
        ..a.setup.clone()
    };
    let still = judge(&valley, &alone, Driver::Still, a.judge);
    let routine = judge(&valley, &alone, Driver::Routine, a.judge);
    let first_alone = judge(&valley, &alone, Driver::Brain(&start), a.judge);
    let first_asked = judge(&valley, &asked, Driver::Brain(&start), a.judge);
    let trained_alone = judge(&valley, &alone, Driver::Brain(&es.theta), a.judge);
    let trained_asked = judge(&valley, &asked, Driver::Brain(&es.theta), a.judge);
    let judge_s = tj.elapsed().as_secs_f64();

    let mut r = String::new();
    let _ = writeln!(r, "# Settlers in the sandbox valley\n");
    let _ = writeln!(
        r,
        "Sandbox seed {}, {} people. Trained {} generations ({} pairs, {} lives each) on lives of {} \
         days from any day of the year, in {:.0} s; judged on lives none of them trained on ({:.0} s).\n",
        a.seed, a.setup.people, a.gens, a.pairs, a.lives, a.life_days, train_s, judge_s
    );
    let _ = writeln!(
        r,
        "## Everyday living\n\n{short} short lives of {} days, each from a drawn day of the year, the camp \
         in a drawn state (roof or not, wood laid or not, food stored or not), asked something or not. \
         Alive: share of people alive at the end. Food and wood per person per day alive (kcal, kg). \
         Answering: hours a day spent answering, per person per day asked. Answered: hours' worth \
         of asked work that reached the asked spot, per person per day asked.\n",
        a.life_days
    );
    let _ = writeln!(
        r,
        "| brain | score | alive | eaten | berries | fish | wood | fires | answering | answered |"
    );
    let _ = writeln!(r, "|---|---|---|---|---|---|---|---|---|---|");
    let _ = writeln!(r, "{}", everyday_row("stand still", &e_still));
    let _ = writeln!(r, "{}", everyday_row("before", &e_first));
    let _ = writeln!(r, "{}", everyday_row("trained", &e_trained));
    let _ = writeln!(r, "\nDeaths per life by cause:\n");
    let _ = writeln!(r, "- stand still: {}", everyday_deaths(&e_still));
    let _ = writeln!(r, "- before: {}", everyday_deaths(&e_first));
    let _ = writeln!(r, "- trained: {}", everyday_deaths(&e_trained));
    let _ = writeln!(
        r,
        "\n## A whole year\n\nLanding on day {} with a few days' food each, living {} days; {} bands. \
         Alone: nobody asks anything. Asked: each morning an asker looking ahead to winter asks for \
         sowing in spring, then a roof at the camp, then wood and food laid in there. \
         Food and wood are per person per day alive (kcal, kg). Roof: the best roof built (1 = whole). \
         Apart: mean distance to the nearest other person, m.\n",
        a.setup.landing_day, a.setup.days, a.judge
    );
    let _ = writeln!(
        r,
        "| brain | score | alive at end | alive at midwinter | first death (day) | eaten | berries | fish | grain | sown m² | wood | fires | roof | births | apart |"
    );
    let _ = writeln!(
        r,
        "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|"
    );
    let _ = writeln!(r, "{}", row("stand still", &still));
    let _ = writeln!(r, "{}", row("lab routine", &routine));
    let _ = writeln!(r, "{}", row("before, alone", &first_alone));
    let _ = writeln!(r, "{}", row("before, asked", &first_asked));
    let _ = writeln!(r, "{}", row("trained, alone", &trained_alone));
    let _ = writeln!(r, "{}", row("trained, asked", &trained_asked));
    let _ = writeln!(r, "\nDeaths per band by cause:\n");
    for (name, os) in [
        ("stand still", &still),
        ("lab routine", &routine),
        ("before, alone", &first_alone),
        ("before, asked", &first_asked),
        ("trained, alone", &trained_alone),
        ("trained, asked", &trained_asked),
    ] {
        let _ = writeln!(r, "- {name}: {}", deaths(os));
    }
    let _ = writeln!(r, "\nHours a day per person alive:\n");
    for (name, os) in [
        ("lab routine", &routine),
        ("trained, alone", &trained_alone),
        ("trained, asked", &trained_asked),
    ] {
        let _ = writeln!(r, "- {name}: {}", hours(os));
    }
    let _ = std::fs::write(a.out.join("report.md"), &r);
    let _ = std::fs::write(a.out.join("people.bin"), mind::to_file(&es.theta));
    print!("{r}");
    ExitCode::SUCCESS
}
