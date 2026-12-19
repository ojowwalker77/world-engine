//! Train brains in the arena and report what came of it.
//!
//!   we-train [--seed 85] [--cells 136] [--plants 60] [--month M]
//!            [--kinds zebra:20,lion:4] [--from DIR]
//!            [--days 3] [--step 20] [--gens 200] [--pairs 24] [--lives 1]
//!            [--sigma 0.1] [--lr 0.02] [--out DIR]
//!
//! Grows the world of `--seed` (the game's rift floor, `--cells` across, plants grown for
//! `--plants` years) and starts each life in the middle of `--month` (default: the driest).
//! Plants keep growing, and being eaten, through the life. `--kinds` says which animals live in
//! the arena and how many of each. Kinds that share a brain group (all herd prey, all hunters,
//! ...) share one brain, and every animal carries its own copy of it.
//!
//! Each generation trains every group in turn against the others' current brains: `--pairs`
//! pairs of small changes, each tried on the same `--lives` arena lives of `--days` days,
//! choosing every `--step` seconds (every 2 s for a hunter and prey near each other). A group's
//! score is the mean score of its animals.
//!
//! `--from DIR` starts each group from `DIR/<group>.bin` where that file exists (an untrained
//! brain otherwise). Writes into `--out` (default `brains`): `curve.csv` (scores by generation),
//! `<group>.bin` (the trained weights) and `report.md`, which sets the trained brains against
//! the start, on lives none of them trained on, with the measures a field biologist would take.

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
use we_world::life::animals::{ALL_SPECIES, Brain, Species};

struct Args {
    ground: Ground,
    kinds: Vec<(Species, usize)>,
    from: Option<PathBuf>,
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

fn kinds(list: &str) -> Result<Vec<(Species, usize)>, String> {
    list.split(',')
        .map(|item| {
            let (name, n) = item.split_once(':').unwrap_or((item, "10"));
            let n = n.parse::<usize>().map_err(|e| format!("{item}: {e}"))?;
            Ok((kind(name.trim())?, n))
        })
        .collect()
}

fn parse() -> Result<Args, String> {
    let mut a = Args {
        ground: Ground::default(),
        kinds: vec![(Species::Zebra, 20)],
        from: None,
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
            "--kinds" => a.kinds = kinds(&v()?)?,
            "--from" => a.from = Some(PathBuf::from(v()?)),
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

fn group_file(g: Brain) -> String {
    g.name().replace(' ', "_")
}

/// The group's brain from `dir`, or an untrained one when the file is not there.
fn load(dir: &Option<PathBuf>, g: Brain, seed: u64) -> Result<Vec<f32>, String> {
    if let Some(d) = dir {
        let p = d.join(format!("{}.bin", group_file(g)));
        if p.exists() {
            return std::fs::read(&p)
                .ok()
                .and_then(|b| brain::from_bytes(&b))
                .ok_or(format!("{}: not a brain of {WEIGHTS} weights", p.display()));
        }
    }
    let mut r = Rng::new(seed);
    Ok((0..WEIGHTS).map(|_| 0.1 * r.normal()).collect())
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

const PREY_HEAD: &str = "| kind | brains | score | alive at end | thirst | hunger | killed | daylight feeding | drinks a day | km a day | midday lying | nearest of its kind, m | to water by day / night, m | % stand / walk / trot / gallop |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n";

fn prey_row(kind: &str, name: &str, o: &Outcome) -> String {
    let (wd, wn) = o.water_m();
    format!(
        "| {kind} | {name} | {:.3} | {:.0}% | {:.0}% | {:.0}% | {:.0}% | {:.0}% | {:.2} | {:.2} | {:.0}% | {:.0} | {:.0} / {:.0} | {:.0} / {:.0} / {:.0} / {:.0} |\n",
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

const HUNTER_HEAD: &str = "| kind | brains | score | alive at end | thirst | hunger | tries | kills | kills a day each | tries that worked | meat eaten, kg each | km a day | % stand / walk / trot / gallop |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|\n";

fn hunter_row(kind: &str, name: &str, o: &Outcome) -> String {
    format!(
        "| {kind} | {name} | {:.3} | {:.0}% | {:.0}% | {:.0}% | {} | {} | {:.2} | {:.0}% | {:.0} | {:.2} | {:.0} / {:.0} / {:.0} / {:.0} |\n",
        o.score,
        pct(o.alive_end, o.count),
        pct(o.died_thirst, o.count),
        pct(o.died_hunger, o.count),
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

fn save(dir: &Path, g: Brain, w: &[f32]) {
    let _ = std::fs::write(
        dir.join(format!("{}.bin", group_file(g))),
        brain::to_bytes(w),
    );
}

/// Field yardsticks for the kinds that have them (from the behaviour research).
fn yardstick(s: Species) -> Option<&'static str> {
    Some(match s {
        Species::Zebra => {
            "Zebra: about 50% of daylight feeding (up to 80% on poor grass); drinks daily; goes to water by day and \
             moves away at dusk, 0.5 km round trip in the dry season, which cuts lion encounters 64-72% (Courbin et al. 2019)."
        }
        Species::Wildebeest => {
            "Wildebeest: drinks daily, rarely further than 15-20 km from water; dense herds, nearest neighbour a few metres."
        }
        Species::Buffalo => {
            "Buffalo: water-bound, drinks daily; herds of hundreds; bulls stand against lions."
        }
        Species::Gazelle | Species::Impala => {
            "Gazelle and impala: can go days without drinking on green browse; feed 50-60% of daylight; flee short and fast."
        }
        Species::Giraffe => {
            "Giraffe: browses about half the day; drinks every few days; loose groups, nearest tens of metres."
        }
        Species::Lion => {
            "Lion: rests 18-20 h a day; about 25% of hunts succeed (Hayward and Kerley 2005); a kill every few days per pride."
        }
        Species::Cheetah => {
            "Cheetah: hunts by day; about half of chases end in a kill; loses many kills to lions and hyenas."
        }
        Species::Elephant => {
            "Elephant: feeds 12-18 h a day, drinks daily, walks 10-20 km a day in the dry season."
        }
        Species::Baboon => {
            "Baboon: troops walk 4-6 km a day, feed about half the day, sleep in trees or on cliffs."
        }
        _ => return None,
    })
}

fn drive<'a>(of_kind: &[usize], set: &'a [Vec<f32>]) -> Vec<Driver<'a>> {
    of_kind.iter().map(|&k| Driver::Brain(&set[k])).collect()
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
    let setup = Setup {
        kinds: a.kinds.clone(),
        days: a.days,
        step_s: a.step_s,
        ..Setup::default()
    };
    // The brain groups in the arena, in the order they first appear, and each kind's group.
    let mut groups: Vec<Brain> = Vec::new();
    let of_kind: Vec<usize> = a
        .kinds
        .iter()
        .map(|(s, _)| {
            let g = s.traits().brain;
            groups.iter().position(|&x| x == g).unwrap_or_else(|| {
                groups.push(g);
                groups.len() - 1
            })
        })
        .collect();

    let mut starts = Vec::new();
    for (i, &g) in groups.iter().enumerate() {
        match load(&a.from, g, mix(a.ground.seed, 7 + i as u64)) {
            Ok(w) => starts.push(w),
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::FAILURE;
            }
        }
    }
    let mut es: Vec<Es> = starts
        .iter()
        .map(|w| Es::new(w.clone(), a.pairs, a.sigma, a.lr))
        .collect();

    let mut curve = String::from("generation");
    for g in &groups {
        let n = group_file(*g);
        let _ = write!(curve, ",{n}_mean,{n}_best");
    }
    curve.push_str(",seconds\n");
    let t0 = Instant::now();
    for gen_no in 0..a.gens {
        let lives: Vec<u64> = (0..a.lives).map(|k| mix(gen_no, k)).collect();
        let mut line = format!("{gen_no}");
        let mut shown = String::new();
        for gi in 0..groups.len() {
            let others: Vec<Vec<f32>> = es.iter().map(|e| e.theta.clone()).collect();
            let world = &world;
            let setup = &setup;
            let of_kind = &of_kind;
            let lives = &lives;
            let score = move |w: &[f32]| -> f64 {
                let d: Vec<Driver> = of_kind
                    .iter()
                    .map(|&k| {
                        if k == gi {
                            Driver::Brain(w)
                        } else {
                            Driver::Brain(&others[k])
                        }
                    })
                    .collect();
                lives
                    .iter()
                    .map(|&s| {
                        let out = arena::run(world, setup, &d, s);
                        let (mut sum, mut n) = (0.0, 0.0);
                        for (o, &k) in out.iter().zip(of_kind) {
                            if k == gi {
                                sum += o.score * o.count as f64;
                                n += o.count as f64;
                            }
                        }
                        sum / n.max(1.0)
                    })
                    .sum::<f64>()
                    / lives.len() as f64
            };
            let step_no = gen_no * groups.len() as u64 + gi as u64;
            let r = es[gi].step(step_no, score);
            let _ = write!(line, ",{:.4},{:.4}", r.mean, r.best);
            let _ = write!(shown, "  {} {:.3}/{:.3}", groups[gi].name(), r.mean, r.best);
        }
        let secs = t0.elapsed().as_secs_f64();
        let _ = writeln!(curve, "{line},{secs:.1}");
        if gen_no % 5 == 0 || gen_no + 1 == a.gens {
            println!("gen {gen_no:>4}{shown}  {secs:.0} s");
            let _ = std::fs::write(a.out.join("curve.csv"), &curve);
            for (g, e) in groups.iter().zip(&es) {
                save(&a.out, *g, &e.theta);
            }
        }
    }
    let train_s = t0.elapsed().as_secs_f64();

    // Judge: everyone at the start, everyone trained, and with a single kind, one that never moves.

    let trained: Vec<Vec<f32>> = es.iter().map(|e| e.theta.clone()).collect();
    let mut tries: Vec<(&str, Vec<Driver>)> = Vec::new();
    if a.kinds.len() == 1 {
        tries.push(("never moves", vec![Driver::Still]));
    }
    tries.push(("start", drive(&of_kind, &starts)));
    tries.push(("trained", drive(&of_kind, &trained)));
    let results: Vec<(&str, Vec<Outcome>)> = tries
        .iter()
        .map(|(n, d)| (*n, judge(&world, &setup, d)))
        .collect();

    let names: Vec<String> = a
        .kinds
        .iter()
        .map(|(s, n)| format!("{n} {}", s.traits().name))
        .collect();
    let mut r = String::new();
    let _ = writeln!(
        r,
        "# Brain training: {}\n",
        groups
            .iter()
            .map(|g| g.name())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let _ = writeln!(
        r,
        "World seed {}, {} cells across, lives start mid month {} and plants keep growing. {} per life, {} days, \
         a choice every {} s (every 2 s for a hunter and prey within 80 m of each other). {} generations; each group \
         tries {} pairs of changes a generation, {} life each, sigma {}, step {}. {} weights a brain. World grown in \
         {:.0} s, training took {:.0} s.\n",
        a.ground.seed,
        a.ground.cells,
        world.month + 1,
        names.join(", "),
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
        "Judged on {JUDGE_LIVES} lives none of them trained on. Score = days alive, plus up to half a day for the food \
         and water carried at the end. \"Start\" is the brains training began from.\n"
    );
    let is_hunter = |s: Species| s.traits().brain == Brain::Hunter;
    if a.kinds.iter().any(|(s, _)| !is_hunter(*s)) {
        r.push_str("## Plant-eaters\n\n");
        r.push_str(PREY_HEAD);
        for (ki, (s, _)) in a.kinds.iter().enumerate() {
            if !is_hunter(*s) {
                for (n, o) in &results {
                    r.push_str(&prey_row(s.traits().name, n, &o[ki]));
                }
            }
        }
    }
    if a.kinds.iter().any(|(s, _)| is_hunter(*s)) {
        r.push_str("\n## Hunters\n\n");
        r.push_str(HUNTER_HEAD);
        for (ki, (s, _)) in a.kinds.iter().enumerate() {
            if is_hunter(*s) {
                for (n, o) in &results {
                    r.push_str(&hunter_row(s.traits().name, n, &o[ki]));
                }
            }
        }
    }
    let sticks: Vec<&str> = a.kinds.iter().filter_map(|(s, _)| yardstick(*s)).collect();
    if !sticks.is_empty() {
        r.push_str("\n## Field yardsticks\n\n");
        for s in sticks {
            let _ = writeln!(r, "- {s}");
        }
    }
    if let Err(e) = std::fs::write(a.out.join("report.md"), &r) {
        eprintln!("{e}");
        return ExitCode::FAILURE;
    }
    let _ = std::fs::write(a.out.join("curve.csv"), &curve);
    for (g, e) in groups.iter().zip(&es) {
        save(&a.out, *g, &e.theta);
    }
    print!("{r}");
    ExitCode::SUCCESS
}
