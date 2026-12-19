//! Train brains in the arena and report what came of it.
//!
//!   we-train [--seed 85] [--cells 136] [--plants 60] [--month M]
//!            [--species zebra] [--count 20] [--from FILE]
//!            [--hunter lion] [--hunters 4] [--hunter-from FILE]
//!            [--days 3] [--step 20] [--gens 200] [--pairs 24] [--lives 1]
//!            [--sigma 0.1] [--lr 0.02] [--out DIR]
//!
//! Grows the world of `--seed` (the game's rift floor, `--cells` across, plants grown for
//! `--plants` years) and holds it in the middle of `--month` (default: the driest). Then it
//! trains a brain for `--species` there: each generation tries `--pairs` pairs of small
//! changes, each on the same `--lives` arena lives of `--count` animals for `--days` days,
//! choosing every `--step` seconds (every 2 s for a hunter and prey near each other).
//!
//! With `--hunter`, `--hunters` of that kind live in the arena too, with their own brain, and
//! the two train in turn each generation: the prey against the hunters' current brain, then the
//! hunters against the prey's.
//!
//! Writes into `--out` (default `brains`): `curve.csv` (scores by generation), `<kind>.bin`
//! (the trained weights of each kind) and `report.md`, which sets the trained brains against
//! untrained ones and one that never moves, on lives none of them trained on, with the measures
//! a field biologist would take.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use rayon::prelude::*;
use we_train::arena::{self, Driver, Outcome, Setup};
use we_train::es::Es;
use we_train::world::{Frozen, Ground, grow};
use we_train::{Rng, mix};
use we_world::life::animals::brain::{self, WEIGHTS};
use we_world::life::animals::{ALL_SPECIES, Species};

struct Args {
    ground: Ground,
    prey: Species,
    count: usize,
    from: Option<PathBuf>,
    hunter: Option<Species>,
    hunters: usize,
    hunter_from: Option<PathBuf>,
    days: f32,
    step_s: f32,
    gens: u64,
    pairs: usize,
    lives: u64,
    sigma: f32,
    lr: f32,
    out: PathBuf,
}

fn kind(name: &str) -> Result<Species, String> {
    ALL_SPECIES
        .into_iter()
        .find(|s| s.traits().name == name)
        .ok_or(format!("no kind called {name}"))
}

fn parse() -> Result<Args, String> {
    let mut a = Args {
        ground: Ground::default(),
        prey: Species::Zebra,
        count: 20,
        from: None,
        hunter: None,
        hunters: 4,
        hunter_from: None,
        days: 3.0,
        step_s: 20.0,
        gens: 200,
        pairs: 24,
        lives: 1,
        sigma: 0.1,
        lr: 0.02,
        out: PathBuf::from("brains"),
    };
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let mut v = || it.next().ok_or(format!("{k} needs a value"));
        let num = |s: String| s.parse::<f64>().map_err(|e| format!("{s}: {e}"));
        match k.as_str() {
            "--seed" => a.ground.seed = num(v()?)? as u64,
            "--cells" => a.ground.cells = num(v()?)? as u32,
            "--plants" => a.ground.plant_years = num(v()?)? as u32,
            "--month" => a.ground.month = Some(num(v()?)? as u32),
            "--species" => a.prey = kind(&v()?)?,
            "--count" => a.count = num(v()?)? as usize,
            "--from" => a.from = Some(PathBuf::from(v()?)),
            "--hunter" => a.hunter = Some(kind(&v()?)?),
            "--hunters" => a.hunters = num(v()?)? as usize,
            "--hunter-from" => a.hunter_from = Some(PathBuf::from(v()?)),
            "--days" => a.days = num(v()?)? as f32,
            "--step" => a.step_s = num(v()?)? as f32,
            "--gens" => a.gens = num(v()?)? as u64,
            "--pairs" => a.pairs = num(v()?)? as usize,
            "--lives" => a.lives = num(v()?)? as u64,
            "--sigma" => a.sigma = num(v()?)? as f32,
            "--lr" => a.lr = num(v()?)? as f32,
            "--out" => a.out = PathBuf::from(v()?),
            _ => return Err(format!("unknown argument {k}")),
        }
    }
    Ok(a)
}

fn load(path: &Option<PathBuf>, seed: u64) -> Result<Vec<f32>, String> {
    match path {
        Some(p) => std::fs::read(p)
            .ok()
            .and_then(|b| brain::from_bytes(&b))
            .ok_or(format!("{}: not a brain of {WEIGHTS} weights", p.display())),
        None => {
            let mut r = Rng::new(seed);
            Ok((0..WEIGHTS).map(|_| 0.1 * r.normal()).collect())
        }
    }
}

/// Lives no try ever trained on, to judge brains fairly.
const HELD_OUT: u64 = 1_000_000;
const JUDGE_LIVES: u64 = 8;

fn judge(world: &Frozen, setup: &Setup, d: &[Driver]) -> Vec<Outcome> {
    let runs: Vec<Vec<Outcome>> = (0..JUDGE_LIVES)
        .into_par_iter()
        .map(|k| arena::run(world, setup, d, HELD_OUT + k))
        .collect();
    let mut total = vec![Outcome::default(); setup.kinds.len()];
    for r in &runs {
        for (t, o) in total.iter_mut().zip(r) {
            t.add(o, JUDGE_LIVES as f64);
        }
    }
    total
}

fn pct(a: u32, n: u32) -> f64 {
    100.0 * a as f64 / n.max(1) as f64
}

const PREY_HEAD: &str = "| brains | score | alive at end | thirst | hunger | killed | daylight feeding | drinks a day | km a day | midday lying | nearest of its kind, m | to water by day / night, m | % stand / walk / trot / gallop |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|\n";

fn prey_row(name: &str, o: &Outcome) -> String {
    let (wd, wn) = o.water_m();
    format!(
        "| {name} | {:.3} | {:.0}% | {:.0}% | {:.0}% | {:.0}% | {:.0}% | {:.2} | {:.2} | {:.0}% | {:.0} | {:.0} / {:.0} | {:.0} / {:.0} / {:.0} / {:.0} |\n",
        o.score,
        pct(o.alive_end, o.count),
        pct(o.died_thirst, o.count),
        pct(o.died_hunger, o.count),
        pct(o.died_killed, o.count),
        100.0 * o.feeding_share(),
        o.drinks_per_day(),
        o.km_per_day(),
        100.0 * o.midday_lying_share(),
        o.nearest_m(),
        wd,
        wn,
        100.0 * o.gait_share(0),
        100.0 * o.gait_share(1),
        100.0 * o.gait_share(2),
        100.0 * o.gait_share(3),
    )
}

const HUNTER_HEAD: &str = "| brains | score | alive at end | tries | kills | kills a day each | tries that worked | meat eaten, kg each | km a day | % stand / walk / trot / gallop |\n|---|---|---|---|---|---|---|---|---|---|\n";

fn hunter_row(name: &str, o: &Outcome) -> String {
    format!(
        "| {name} | {:.3} | {:.0}% | {} | {} | {:.2} | {:.0}% | {:.0} | {:.2} | {:.0} / {:.0} / {:.0} / {:.0} |\n",
        o.score,
        pct(o.alive_end, o.count),
        o.tries,
        o.kills,
        o.kills_per_day(),
        pct(o.kills, o.tries),
        o.meat_kg / o.count.max(1) as f64,
        o.km_per_day(),
        100.0 * o.gait_share(0),
        100.0 * o.gait_share(1),
        100.0 * o.gait_share(2),
        100.0 * o.gait_share(3),
    )
}

fn save(dir: &Path, name: &str, w: &[f32]) {
    let _ = std::fs::write(dir.join(format!("{name}.bin")), brain::to_bytes(w));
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
    let started = Instant::now();
    let world = grow(&a.ground);
    let grown_s = started.elapsed().as_secs_f64();
    println!(
        "world     seed {} grown in {:.1} s, month {}",
        a.ground.seed,
        grown_s,
        world.month + 1
    );
    let mut kinds = vec![(a.prey, a.count)];
    if let Some(h) = a.hunter {
        kinds.push((h, a.hunters));
    }
    let setup = Setup {
        kinds,
        days: a.days,
        step_s: a.step_s,
        ..Setup::default()
    };
    let prey_name = a.prey.traits().name;
    let hunter_name = a.hunter.map(|h| h.traits().name);

    let prey_start = match load(&a.from, mix(a.ground.seed, 7)) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let hunter_start = match load(&a.hunter_from, mix(a.ground.seed, 11)) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let mut prey_es = Es::new(prey_start.clone(), a.pairs, a.sigma, a.lr);
    let mut hunter_es = Es::new(hunter_start.clone(), a.pairs, a.sigma, a.lr);
    let mut curve =
        String::from("generation,prey_mean,prey_best,hunter_mean,hunter_best,seconds\n");
    let t0 = Instant::now();
    for g in 0..a.gens {
        let lives: Vec<u64> = (0..a.lives).map(|k| mix(g, k)).collect();
        let world = &world;
        let setup = &setup;
        let score = |w: &[f32], hunters: &[f32], who: usize| -> f64 {
            lives
                .iter()
                .map(|&s| {
                    let d: Vec<Driver> = if who == 0 {
                        vec![Driver::Brain(w), Driver::Brain(hunters)]
                    } else {
                        vec![Driver::Brain(hunters), Driver::Brain(w)]
                    };
                    arena::run(world, setup, &d[..setup.kinds.len()], s)[who].score
                })
                .sum::<f64>()
                / lives.len() as f64
        };
        let other = hunter_es.theta.clone();
        let p = prey_es.step(2 * g, |w| score(w, &other, 0));
        let (hm, hb) = if a.hunter.is_some() {
            let prey_now = prey_es.theta.clone();
            let h = hunter_es.step(2 * g + 1, |w| score(w, &prey_now, 1));
            (h.mean, h.best)
        } else {
            (0.0, 0.0)
        };
        let secs = t0.elapsed().as_secs_f64();
        let _ = writeln!(
            curve,
            "{g},{:.4},{:.4},{hm:.4},{hb:.4},{secs:.1}",
            p.mean, p.best
        );
        if g % 5 == 0 || g + 1 == a.gens {
            println!(
                "gen {g:>4}  {prey_name} mean {:.3} best {:.3}  hunters mean {hm:.3} best {hb:.3}  {secs:.0} s",
                p.mean, p.best
            );
            let _ = std::fs::write(a.out.join("curve.csv"), &curve);
            save(&a.out, prey_name, &prey_es.theta);
            if let Some(h) = hunter_name {
                save(&a.out, h, &hunter_es.theta);
            }
        }
    }
    let train_s = t0.elapsed().as_secs_f64();

    // Judge.
    let pairs: Vec<(&str, Vec<Driver>)> = if a.hunter.is_some() {
        vec![
            (
                "start vs untrained hunters",
                vec![Driver::Brain(&prey_start), Driver::Brain(&hunter_start)],
            ),
            (
                "start vs trained hunters",
                vec![Driver::Brain(&prey_start), Driver::Brain(&hunter_es.theta)],
            ),
            (
                "trained vs untrained hunters",
                vec![Driver::Brain(&prey_es.theta), Driver::Brain(&hunter_start)],
            ),
            (
                "trained vs trained",
                vec![
                    Driver::Brain(&prey_es.theta),
                    Driver::Brain(&hunter_es.theta),
                ],
            ),
        ]
    } else {
        vec![
            ("never moves", vec![Driver::Still]),
            ("start", vec![Driver::Brain(&prey_start)]),
            ("trained", vec![Driver::Brain(&prey_es.theta)]),
        ]
    };
    let results: Vec<(&str, Vec<Outcome>)> = pairs
        .iter()
        .map(|(n, d)| (*n, judge(&world, &setup, d)))
        .collect();

    let mut r = String::new();
    let _ = writeln!(
        r,
        "# Brain training: {prey_name}{}\n",
        hunter_name.map_or(String::new(), |h| format!(" and {h}"))
    );
    let _ = writeln!(
        r,
        "World seed {}, {} cells across, month {} (held still). {} {prey_name}{} per life, {} days, a choice every {} s \
         (every 2 s for a hunter and prey within 80 m of each other). {} generations of {} pairs of tries, {} life each, \
         sigma {}, step {}. {} weights a brain. World grown in {:.0} s, training took {:.0} s.\n",
        a.ground.seed,
        a.ground.cells,
        world.month + 1,
        a.count,
        hunter_name.map_or(String::new(), |h| format!(" and {} {h}", a.hunters)),
        a.days,
        a.step_s,
        a.gens,
        a.pairs,
        a.lives,
        a.sigma,
        a.lr,
        WEIGHTS,
        grown_s,
        train_s
    );
    let _ = writeln!(
        r,
        "Judged on {JUDGE_LIVES} lives none of them trained on. Score = days alive, plus up to half a day for the food and water carried at the end. \"Start\" is the brain training began from.\n"
    );
    let _ = writeln!(r, "## {prey_name}\n");
    r.push_str(PREY_HEAD);
    for (n, o) in &results {
        r.push_str(&prey_row(n, &o[0]));
    }
    if let Some(h) = hunter_name {
        let _ = writeln!(r, "\n## {h}\n");
        r.push_str(HUNTER_HEAD);
        for (n, o) in &results {
            r.push_str(&hunter_row(n, &o[1]));
        }
    }
    if a.prey == Species::Zebra {
        r.push_str(
            "\nField yardsticks. Zebra: about 50% of daylight feeding (up to 80% on poor grass); drinks daily; \
             goes to water by day and moves away at dusk, 0.5 km round trip in the dry season, which cuts lion \
             encounters 64-72% (Courbin et al. 2019). Lion: about 25% of hunts succeed (Hayward and Kerley 2005).\n",
        );
    }
    if let Err(e) = std::fs::write(a.out.join("report.md"), &r) {
        eprintln!("{e}");
        return ExitCode::FAILURE;
    }
    let _ = std::fs::write(a.out.join("curve.csv"), &curve);
    save(&a.out, prey_name, &prey_es.theta);
    if let Some(h) = hunter_name {
        save(&a.out, h, &hunter_es.theta);
    }
    print!("{r}");
    ExitCode::SUCCESS
}
