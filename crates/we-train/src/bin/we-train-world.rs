//! Train the northern plant-eaters' brains in the world itself, not in an arena.
//!
//!   we-train-world [--from DIR] [--out DIR] [--gens 40] [--pairs 12] [--lives 2]
//!                  [--days 60] [--push 4000] [--plants 10] [--leave 0.5]
//!                  [--ahead 1] [--sigma 0.1] [--lr 0.02]
//!
//! Each life is a fresh sandbox world (its own seed, weather and plants), run under the group
//! rules up to a start day spread over the year, then for `--days` days with moose, roe deer
//! and mountain hares on brains while wolves keep the rules. Animals come in over the edges as
//! the world sends them (`--push` permille more often, for more lives per run) and go on out
//! over them, so the brains meet everything the world has: food eaten bare, snow, ice, crowds,
//! wolves, the open edge.
//!
//! Each kind has its own brain (`DIR/<kind>.bin`, from `DIR/herd_prey.bin` when it has none),
//! and all three train together: every try changes all three, and each kind's change is judged
//! by its own animals' score. An animal scores each day it lived on the land, half for being
//! alive and half for how fed and watered it was; each day it had left counts at `--leave`
//! times how full it was if it walked off; and up to `--ahead` days more for the food and
//! water it carries at the end. Nothing scores where it went or what it did.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use we_core::prelude::{NoGame, Sim, SimBuilder};
use we_train::es::Es;
use we_train::{Rng, mix};
use we_world::land::{LandConfig, LandPlugin};
use we_world::life::animals::brain::{self, WEIGHTS};
use we_world::life::animals::minds::Minds;
use we_world::life::animals::{Animal, AnimalBias, AnimalEvent, Animals, AnimalsPlugin, Species};
use we_world::life::plants::{PlantsConfig, PlantsPlugin};
use we_world::weather::WeatherPlugin;

const KINDS: [Species; 3] = [Species::Moose, Species::RoeDeer, Species::MountainHare];
const DAYS_PER_YEAR: u32 = 360;
/// Animals on the land past which a life ends early.
const CROWD: usize = 300;

struct Args {
    from: Option<PathBuf>,
    out: PathBuf,
    gens: u64,
    pairs: usize,
    lives: u64,
    days: u32,
    push: i32,
    plants: u32,
    leave: f64,
    ahead: f64,
    sigma: f32,
    lr: f32,
}

fn parse() -> Result<Args, String> {
    let mut a = Args {
        from: None,
        out: PathBuf::from("brains"),
        gens: 40,
        pairs: 12,
        lives: 2,
        days: 60,
        push: 4000,
        plants: 10,
        leave: 0.5,
        ahead: 1.0,
        sigma: 0.1,
        lr: 0.02,
    };
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let mut v = || it.next().ok_or(format!("{k} needs a value"));
        let num = |s: String| s.parse::<f64>().map_err(|e| format!("{k}: {e}"));
        match k.as_str() {
            "--from" => a.from = Some(PathBuf::from(v()?)),
            "--out" => a.out = PathBuf::from(v()?),
            "--gens" => a.gens = num(v()?)? as u64,
            "--pairs" => a.pairs = num(v()?)? as usize,
            "--lives" => a.lives = num(v()?)? as u64,
            "--days" => a.days = num(v()?)? as u32,
            "--push" => a.push = num(v()?)? as i32,
            "--plants" => a.plants = num(v()?)? as u32,
            "--leave" => a.leave = num(v()?)?,
            "--ahead" => a.ahead = num(v()?)?,
            "--sigma" => a.sigma = num(v()?)? as f32,
            "--lr" => a.lr = num(v()?)? as f32,
            _ => return Err(format!("unknown argument {k}")),
        }
    }
    Ok(a)
}

fn file(s: Species) -> String {
    s.traits().name.replace(' ', "_")
}

fn load(dir: &Option<PathBuf>, s: Species, seed: u64) -> Result<Vec<f32>, String> {
    if let Some(d) = dir {
        for f in [file(s), "herd_prey".to_string()] {
            let p = d.join(format!("{f}.bin"));
            if p.exists() {
                return std::fs::read(&p)
                    .ok()
                    .and_then(|b| brain::read(&b))
                    .ok_or(format!("{}: not a brain of {WEIGHTS} weights", p.display()));
            }
        }
    }
    let mut r = Rng::new(seed);
    Ok((0..WEIGHTS).map(|_| 0.1 * r.normal()).collect())
}

/// How one kind lived in one life.
#[derive(Clone, Copy, Debug, Default)]
struct Tally {
    score: f64,
    animals: u32,
    died: u32,
    left: u32,
    metres: f64,
    hours: f64,
}

impl Tally {
    fn mean(&self) -> f64 {
        self.score / self.animals.max(1) as f64
    }
}

/// One life: a fresh world of `seed`, run under the rules to its start day, then `days` days
/// with the kinds on `brains`. Returns each kind's tally.
fn life(a: &Args, seed: u64, brains: &[Vec<f32>]) -> [Tally; 3] {
    let mut sim: Sim<NoGame> = SimBuilder::new(seed)
        .add_plugin(LandPlugin {
            config: LandConfig::sandbox(),
        })
        .add_plugin(WeatherPlugin::default())
        .add_plugin(PlantsPlugin {
            config: PlantsConfig {
                spin_up_years: a.plants,
            },
        })
        .add_plugin(AnimalsPlugin)
        .build();
    sim.world_mut().resource_mut::<AnimalBias>().arrivals = a.push;
    // A start day anywhere in the year, under the rules.
    let start = (mix(seed, 1) % DAYS_PER_YEAR as u64) as u32;
    sim.run(start as u64 * 24);
    let mut m = Minds::none();
    for (s, w) in KINDS.iter().zip(brains) {
        m = m.own(*s, w.clone());
    }
    sim.world_mut().resource_mut::<Animals>().minds = m;

    let hours = a.days as u64 * 24;
    let mut t = [Tally::default(); 3];
    let slot = |s: Species| KINDS.iter().position(|&k| k == s);
    // Per animal on the land last hour: its kind, where it stood and how full it was.
    let mut last: HashMap<u32, (usize, f32, f32, f64)> = HashMap::new();
    let mut seen_events = 0usize;
    for h in 0..hours {
        sim.run(1);
        let an = sim.world().resource::<Animals>();
        // A land crowded past all sense (young born and kept, nobody leaving) ends the life
        // early: what was lived counts, and the run stays quick.
        if an.list.len() > CROWD {
            break;
        }
        if an.events.len() < seen_events {
            seen_events = 0;
        }
        let (mut died, mut left) = ([0u32; 3], [0u32; 3]);
        for e in &an.events[seen_events..] {
            match *e {
                AnimalEvent::Died { species, .. } => {
                    if let Some(k) = slot(species) {
                        died[k] += 1;
                    }
                }
                AnimalEvent::Left { species, count, .. } => {
                    if let Some(k) = slot(species) {
                        left[k] += count as u32;
                    }
                }
                _ => {}
            }
        }
        seen_events = an.events.len();
        let mut now: HashMap<u32, (usize, f32, f32, f64)> = HashMap::with_capacity(last.len());
        for x in &an.list {
            let Some(k) = slot(x.species) else { continue };
            let full = fullness(x);
            if let Some(&(_, px, py, _)) = last.get(&x.id) {
                t[k].metres += (((x.x - px).powi(2) + (x.y - py).powi(2)) as f64).sqrt();
            } else {
                t[k].animals += 1;
            }
            t[k].hours += 1.0;
            // A day lived counts half for being alive and half for being fed and watered.
            t[k].score += (0.5 + 0.5 * full) / 24.0;
            now.insert(x.id, (k, x.x, x.y, full));
        }
        // Those gone this hour went off the land or died; the counts say how many of each.
        let rest = (hours - h - 1) as f64 / 24.0;
        // Each day left to one that walked off counts at `leave`, times how full it went.
        for k in 0..3 {
            let mut gone: Vec<f64> = last
                .iter()
                .filter(|(id, v)| v.0 == k && !now.contains_key(id))
                .map(|(_, v)| v.3)
                .collect();
            let off = left[k].min(gone.len() as u32);
            // Which of the gone walked off is not told apart from who died: count the fullest.
            gone.sort_by(|x, y| y.total_cmp(x));
            t[k].left += off;
            t[k].died += died[k];
            for f in gone.iter().take(off as usize) {
                t[k].score += a.leave * rest * f;
            }
        }
        last = now;
    }
    // The days ahead of those still on the land at the end, `--ahead` of them, count by how
    // full they are: a life that ends starving on a bare spot is worth little more.
    let an = sim.world().resource::<Animals>();
    for x in &an.list {
        if let Some(k) = slot(x.species) {
            t[k].score += a.ahead * fullness(x);
        }
    }
    t
}

/// How full an animal is, 0 to 1: half its body condition, half its water.
fn fullness(x: &Animal) -> f64 {
    let tr = x.traits();
    (0.5 * x.condition() + 0.5 * (x.water / tr.dies_dry_days as f32).clamp(0.0, 1.0)) as f64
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
    let mut es = Vec::new();
    for (i, &s) in KINDS.iter().enumerate() {
        match load(&a.from, s, 7 + i as u64) {
            Ok(w) => es.push(Es::new(w, a.pairs, a.sigma, a.lr)),
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::FAILURE;
            }
        }
    }
    let mut curve = String::from("generation");
    for s in KINDS {
        let _ = write!(curve, ",{}_mean,{}_best", file(s), file(s));
    }
    curve.push_str(",seconds\n");
    let t0 = Instant::now();
    for g in 0..a.gens {
        let seeds = es[0].seeds(g);
        let lives: Vec<u64> = (0..a.lives).map(|l| mix(g + 1000, l)).collect();
        // Every try of every pair on every life, in parallel.
        let jobs: Vec<(usize, bool, u64)> = (0..seeds.len())
            .flat_map(|p| [true, false].map(|up| (p, up)))
            .flat_map(|(p, up)| lives.iter().map(move |&l| (p, up, l)))
            .collect();
        // Lives run on plain threads, not rayon's: a world's own steps share rayon's pool, and
        // a life waiting inside a rayon job on work queued behind it can stall the pool.
        let next = std::sync::atomic::AtomicUsize::new(0);
        let done = std::sync::Mutex::new(Vec::with_capacity(jobs.len()));
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        std::thread::scope(|sc| {
            for _ in 0..threads {
                sc.spawn(|| {
                    loop {
                        let j = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(&(p, up, l)) = jobs.get(j) else {
                            break;
                        };
                        let brains: Vec<Vec<f32>> = es
                            .iter()
                            .enumerate()
                            .map(|(k, e)| e.tried(mix(seeds[p], k as u64), up))
                            .collect();
                        let t = life(&a, l, &brains);
                        done.lock().unwrap().push((j, (p, up), t));
                    }
                });
            }
        });
        let mut done = done.into_inner().unwrap();
        done.sort_by_key(|d| d.0);
        let results: Vec<((usize, bool), [Tally; 3])> =
            done.into_iter().map(|(_, k, t)| (k, t)).collect();
        let mut line = format!("{g}");
        let mut shown = String::new();
        let mut moved = String::new();
        for (k, e) in es.iter_mut().enumerate() {
            let mut tries = vec![(0.0, 0.0); seeds.len()];
            let mut sum = Tally::default();
            for ((p, up), t) in &results {
                let v = t[k].mean() / lives.len() as f64;
                if *up {
                    tries[*p].0 += v;
                } else {
                    tries[*p].1 += v;
                }
                sum.animals += t[k].animals;
                sum.died += t[k].died;
                sum.left += t[k].left;
                sum.metres += t[k].metres;
                sum.hours += t[k].hours;
            }
            let kseeds: Vec<u64> = seeds.iter().map(|&s| mix(s, k as u64)).collect();
            let r = e.learn(&kseeds, &tries);
            let _ = write!(line, ",{:.4},{:.4}", r.mean, r.best);
            let _ = write!(
                shown,
                "  {} {:.2}/{:.2}",
                KINDS[k].traits().name,
                r.mean,
                r.best
            );
            let _ = write!(
                moved,
                "  {}: {} came, {:.0}% died, {:.0}% left, {:.2} km a day",
                KINDS[k].traits().name,
                sum.animals,
                100.0 * sum.died as f64 / sum.animals.max(1) as f64,
                100.0 * sum.left as f64 / sum.animals.max(1) as f64,
                sum.metres / 1000.0 / (sum.hours / 24.0).max(1e-9),
            );
        }
        let secs = t0.elapsed().as_secs_f64();
        let _ = writeln!(curve, "{line},{secs:.1}");
        println!("gen {g:>4}{shown}  {secs:.0} s\n         {moved}");
        let _ = std::fs::write(a.out.join("curve.csv"), &curve);
        for (s, e) in KINDS.iter().zip(&es) {
            let _ = std::fs::write(
                a.out.join(format!("{}.bin", file(*s))),
                brain::to_bytes(&e.theta),
            );
        }
    }
    ExitCode::SUCCESS
}
