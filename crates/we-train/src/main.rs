//! Train a kind's brain in the arena and report what came of it.
//!
//!   we-train [--seed 85] [--cells 136] [--plants 60] [--month M] [--species zebra]
//!            [--count 20] [--days 3] [--step 10] [--gens 200] [--pairs 32] [--lives 1]
//!            [--sigma 0.05] [--lr 0.02] [--from FILE] [--out DIR]
//!
//! Grows the world of `--seed` (the game's rift floor, `--cells` across, plants grown for
//! `--plants` years), holds it in the middle of `--month` (default: the driest), and trains one
//! brain for `--species` there: each generation tries `--pairs` pairs of small changes, each on
//! the same `--lives` arena lives of `--count` animals for `--days` days, choosing every
//! `--step` seconds.
//!
//! Writes into `--out` (default `brains`): `curve.csv` (score by generation), `<species>.bin`
//! (the trained weights) and `report.md`, which sets the trained brain against one that never
//! moves and against the untrained one, on lives none of them trained on, with the measures a
//! field biologist would take (share of daylight feeding, drinks a day, km a day, midday spent
//! lying, distance to the nearest other).

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use we_train::arena::{self, Driver, Outcome, Setup};
use we_train::es::Es;
use we_train::world::{Ground, grow};
use we_train::{Rng, mix};
use we_world::life::animals::brain::{self, WEIGHTS};
use we_world::life::animals::{ALL_SPECIES, Species};

struct Args {
    ground: Ground,
    setup: Setup,
    gens: u64,
    pairs: usize,
    lives: u64,
    sigma: f32,
    lr: f32,
    from: Option<PathBuf>,
    out: PathBuf,
}

fn parse() -> Result<Args, String> {
    let mut a = Args {
        ground: Ground::default(),
        setup: Setup::default(),
        gens: 200,
        pairs: 32,
        lives: 1,
        sigma: 0.05,
        lr: 0.02,
        from: None,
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
            "--species" => {
                let name = v()?;
                a.setup.species = ALL_SPECIES
                    .into_iter()
                    .find(|s| s.traits().name == name)
                    .ok_or(format!("no kind called {name}"))?;
            }
            "--count" => a.setup.count = num(v()?)? as usize,
            "--days" => a.setup.days = num(v()?)? as f32,
            "--step" => a.setup.step_s = num(v()?)? as f32,
            "--gens" => a.gens = num(v()?)? as u64,
            "--pairs" => a.pairs = num(v()?)? as usize,
            "--lives" => a.lives = num(v()?)? as u64,
            "--sigma" => a.sigma = num(v()?)? as f32,
            "--lr" => a.lr = num(v()?)? as f32,
            "--from" => a.from = Some(PathBuf::from(v()?)),
            "--out" => a.out = PathBuf::from(v()?),
            _ => return Err(format!("unknown argument {k}")),
        }
    }
    Ok(a)
}

/// Lives no try ever trained on, to judge brains fairly.
const HELD_OUT: u64 = 1_000_000;
const JUDGE_LIVES: u64 = 8;

fn judge(world: &we_train::world::Frozen, setup: &Setup, d: Driver) -> Outcome {
    use rayon::prelude::*;
    let runs: Vec<Outcome> = (0..JUDGE_LIVES)
        .into_par_iter()
        .map(|k| arena::run(world, setup, d, HELD_OUT + k))
        .collect();
    let mut o = Outcome::default();
    for r in &runs {
        o.score += r.score / JUDGE_LIVES as f64;
        o.alive_end += r.alive_end;
        o.died_thirst += r.died_thirst;
        o.died_hunger += r.died_hunger;
        o.alive_s += r.alive_s;
        o.day_s += r.day_s;
        o.day_feed_s += r.day_feed_s;
        o.midday_s += r.midday_s;
        o.midday_lie_s += r.midday_lie_s;
        o.drinks += r.drinks;
        o.metres += r.metres;
        o.nn_m += r.nn_m;
        o.nn_n += r.nn_n;
        for g in 0..4 {
            o.gait_s[g] += r.gait_s[g];
        }
    }
    o
}

fn row(name: &str, o: &Outcome, count: usize) -> String {
    let n = (count as u64 * JUDGE_LIVES) as f64;
    format!(
        "| {name} | {:.3} | {:.0}% | {:.0}% | {:.0}% | {:.0}% | {:.2} | {:.2} | {:.0}% | {:.0} | {:.0} / {:.0} / {:.0} / {:.0} |\n",
        o.score,
        100.0 * o.alive_end as f64 / n,
        100.0 * o.died_thirst as f64 / n,
        100.0 * o.died_hunger as f64 / n,
        100.0 * o.feeding_share(),
        o.drinks_per_day(),
        o.km_per_day(),
        100.0 * o.midday_lying_share(),
        o.nearest_m(),
        100.0 * o.gait_share(0),
        100.0 * o.gait_share(1),
        100.0 * o.gait_share(2),
        100.0 * o.gait_share(3),
    )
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

    let start: Vec<f32> = match &a.from {
        Some(p) => match std::fs::read(p).ok().and_then(|b| brain::from_bytes(&b)) {
            Some(w) => w,
            None => {
                eprintln!("{}: not a brain of {WEIGHTS} weights", p.display());
                return ExitCode::FAILURE;
            }
        },
        None => {
            let mut r = Rng::new(mix(a.ground.seed, 7));
            (0..WEIGHTS).map(|_| 0.1 * r.normal()).collect()
        }
    };
    let untrained = start.clone();
    let mut es = Es::new(start, a.pairs, a.sigma, a.lr);
    let mut curve = String::from("generation,mean,best,worst,seconds\n");
    let t0 = Instant::now();
    for g in 0..a.gens {
        let lives: Vec<u64> = (0..a.lives).map(|k| mix(g, k)).collect();
        let setup = &a.setup;
        let world = &world;
        let done = es.step(g, |w| {
            lives
                .iter()
                .map(|&s| arena::run(world, setup, Driver::Brain(w), s).score)
                .sum::<f64>()
                / lives.len() as f64
        });
        let secs = t0.elapsed().as_secs_f64();
        let _ = writeln!(
            curve,
            "{g},{:.4},{:.4},{:.4},{secs:.1}",
            done.mean, done.best, done.worst
        );
        if g % 5 == 0 || g + 1 == a.gens {
            println!(
                "gen {g:>4}  mean {:.3}  best {:.3}  worst {:.3}  {secs:.0} s",
                done.mean, done.best, done.worst
            );
            let _ = std::fs::write(a.out.join("curve.csv"), &curve);
            let name = a.setup.species.traits().name;
            let _ = std::fs::write(
                a.out.join(format!("{name}.bin")),
                brain::to_bytes(&es.theta),
            );
        }
    }
    let train_s = t0.elapsed().as_secs_f64();

    let still = judge(&world, &a.setup, Driver::Still);
    let raw = judge(&world, &a.setup, Driver::Brain(&untrained));
    let trained = judge(&world, &a.setup, Driver::Brain(&es.theta));
    let name = a.setup.species.traits().name;
    let mut r = String::new();
    let _ = writeln!(r, "# Brain training: {name}\n");
    let _ = writeln!(
        r,
        "World seed {}, {} cells across, month {} (held still). {} {name} per life, {} days, a choice every {} s. \
         {} generations of {} pairs of tries, {} life each, sigma {}, step {}. {} weights. \
         World grown in {:.0} s, training took {:.0} s.\n",
        a.ground.seed,
        a.ground.cells,
        world.month + 1,
        a.setup.count,
        a.setup.days,
        a.setup.step_s,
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
        "Judged on {JUDGE_LIVES} lives none of them trained on. Score = days alive, plus up to half a day for the food and water carried at the end.\n"
    );
    r.push_str("| brain | score | alive at end | died of thirst | died of hunger | daylight feeding | drinks a day | km a day | midday lying | nearest other, m | % standing / walking / trotting / galloping |\n|---|---|---|---|---|---|---|---|---|---|---|\n");
    r.push_str(&row("never moves", &still, a.setup.count));
    r.push_str(&row("untrained", &raw, a.setup.count));
    r.push_str(&row("trained", &trained, a.setup.count));
    if a.setup.species == Species::Zebra {
        r.push_str(
            "\nField yardsticks for zebra: about 50% of daylight feeding, up to 80% on poor grass \
             (San Diego Zoo fact sheet); drinks daily, a 0.5 km round trip to water in the dry \
             season (Courbin et al. 2019).\n",
        );
    }
    if let Err(e) = std::fs::write(a.out.join("report.md"), &r) {
        eprintln!("{e}");
        return ExitCode::FAILURE;
    }
    let _ = std::fs::write(a.out.join("curve.csv"), &curve);
    let _ = std::fs::write(
        a.out.join(format!("{name}.bin")),
        brain::to_bytes(&es.theta),
    );
    print!("{r}");
    ExitCode::SUCCESS
}
