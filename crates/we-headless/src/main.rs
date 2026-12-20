//! Zero-player run: world-engine alone, headless, no game loaded.
//!
//!   we-headless [--seed N] [--ticks N] [--drifters N] [--land N] [--valley | --rift | --rift-floor] [--map DIR]
//!               [--plants YEARS] [--latitude DEG] [--upstream HA] [--record FILE] [--replay FILE] [--sound DIR]
//!
//! `--land N` makes an N x N cell land (0 for none): a patch of 4 m cells (128 is about 500 m
//! across; larger is a bigger stretch of the same country, as steep; the game plays on 136), or
//! with `--valley` a valley 2.5 km across (20 m cells), or with `--rift` a region with sea,
//! upland, fault and rift, with day-by-day weather on it (24 ticks a day). `--map DIR`
//! writes pictures of it, with the water month by month (`water-01-jan.png` ...). `--upstream HA`
//! sets the land upstream of the map that drains into it. Plants grow on it, first for `--plants YEARS` (default 60) on the
//! average year from bare ground, then day by day under the weather (`--plants 0`: start bare).
//!
//! `--windows DIR` scores every square of `--window-m` metres (default 100) by how many separate
//! things the sim made in it and writes the best three; see `windows.rs`.
//!
//! `--sound DIR` lives one more year after the run and writes `footsteps.json`: how footstep
//! recordings would mix on the grounds this world has (bare rock, loose dry soil, mud, grass,
//! snow, stream), with the cell and day each came from.
//!
//! `--report DIR --years N` runs the world for N years and writes a balance report (charts,
//! warnings, checks against real-world ranges) into DIR; `--check` makes a failed check fail
//! the run. See `report.rs` and `health.rs`.
//!
//! `--chronicle DIR --years N` lives the land for N years and writes its chronicle: the things
//! that stood out, each with what led to it (`chronicle.txt`), and every entry
//! (`chronicle.jsonl`); see `we_world::chronicle`.
//!
//! `--seeds A..B --survey DIR` grows every seed from A to B with the same inputs, runs each for
//! `--years N`, measures what the sim made and ranks the seeds (`--jobs N` at a time, default 2);
//! see `seeds.rs`.
//!
//! `--people DIR` lives human bodies through a year of the land's weather and checks what it
//! costs them against real people (`--check` fails the run on a miss); see `people.rs`.
//!
//! `--dice N` rolls other dice on the same land: the land stays as `--seed` made it, the
//! weather, plants and animals take another course. `--spread DIR --runs N` lives the land N
//! times with dice 0 to N-1 for `--years` and measures how different the worlds turn out
//! (`--jobs N` at a time); see `spread.rs`.
//!
//! Prints the final tick, the world hash and one hash per plugin. Two runs with the same seed
//! (or a run and the replay of its log) must print the same hashes on every machine.

use std::process::ExitCode;
use std::time::Instant;

use we_core::prelude::*;
use we_world::drift::Drift;
use we_world::land::{Land, LandConfig, LandPlugin};
use we_world::life::animals::minds::Minds;
use we_world::life::animals::{self, AnimalBias, Animals, AnimalsPlugin};
use we_world::life::plants::{self, Plants, PlantsConfig, PlantsPlugin};
use we_world::weather::{Weather, WeatherBias, WeatherPlugin};

mod chronicle;
mod emergence;
mod health;
mod map;
mod people;
mod report;
mod seeds;
mod sound;
mod spread;
mod windows;

struct Args {
    seed: u64,
    dice: u64,
    spread: Option<String>,
    runs: u64,
    ticks: u64,
    drifters: u32,
    land: u32,
    rift: bool,
    rift_floor: bool,
    rift_shore: bool,
    north_shore: bool,
    sandbox: bool,
    valley: bool,
    plants: u32,
    latitude: Option<i32>,
    upstream: Option<u32>,
    map: Option<String>,
    record: Option<String>,
    replay: Option<String>,
    sound: Option<String>,
    report: Option<String>,
    people: Option<String>,
    chronicle: Option<String>,
    years: u32,
    cut: Vec<String>,
    /// `None`: as the world comes; `Some(None)`: no brains (group rules for every kind);
    /// `Some(Some(dir))`: the brains in `dir` for the northern kinds.
    brains: Option<Option<std::path::PathBuf>>,
    check: bool,
    seeds: Option<(u64, u64)>,
    survey: Option<String>,
    jobs: usize,
    windows: Option<String>,
    window_m: usize,
    mark: Option<(usize, usize)>,
}

fn parse() -> Result<Args, String> {
    let mut a = Args {
        seed: 1,
        dice: 0,
        spread: None,
        runs: 10,
        ticks: 1_000,
        drifters: 64,
        land: 128,
        rift: false,
        rift_floor: false,
        rift_shore: false,
        north_shore: false,
        sandbox: false,
        valley: false,
        plants: PlantsConfig::default().spin_up_years,
        latitude: None,
        upstream: None,
        map: None,
        record: None,
        replay: None,
        sound: None,
        report: None,
        people: None,
        chronicle: None,
        years: 30,
        cut: Vec::new(),
        brains: None,
        check: false,
        seeds: None,
        survey: None,
        jobs: 2,
        windows: None,
        window_m: 100,
        mark: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut val = || it.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--seed" => a.seed = val()?.parse().map_err(|e| format!("--seed: {e}"))?,
            "--dice" => a.dice = val()?.parse().map_err(|e| format!("--dice: {e}"))?,
            "--spread" => a.spread = Some(val()?),
            "--runs" => a.runs = val()?.parse().map_err(|e| format!("--runs: {e}"))?,
            "--ticks" => a.ticks = val()?.parse().map_err(|e| format!("--ticks: {e}"))?,
            "--drifters" => a.drifters = val()?.parse().map_err(|e| format!("--drifters: {e}"))?,
            "--land" => a.land = val()?.parse().map_err(|e| format!("--land: {e}"))?,
            "--rift" => a.rift = true,
            "--rift-floor" => a.rift_floor = true,
            "--rift-shore" => a.rift_shore = true,
            "--north-shore" => a.north_shore = true,
            "--sandbox" => a.sandbox = true,
            "--rules" => a.brains = Some(None),
            "--brains" => a.brains = Some(Some(std::path::PathBuf::from(val()?))),
            "--valley" => a.valley = true,
            "--plants" => a.plants = val()?.parse().map_err(|e| format!("--plants: {e}"))?,
            "--latitude" => {
                a.latitude = Some(val()?.parse().map_err(|e| format!("--latitude: {e}"))?)
            }
            "--upstream" => {
                a.upstream = Some(val()?.parse().map_err(|e| format!("--upstream: {e}"))?)
            }
            "--map" => a.map = Some(val()?),
            "--record" => a.record = Some(val()?),
            "--replay" => a.replay = Some(val()?),
            "--sound" => a.sound = Some(val()?),
            "--report" => a.report = Some(val()?),
            "--people" => a.people = Some(val()?),
            "--chronicle" => a.chronicle = Some(val()?),
            "--check" => a.check = true,
            "--bodies" => {
                print!("{}", we_world::life::animals::body::table());
                std::process::exit(0);
            }
            "--seeds" => {
                let v = val()?;
                let (lo, hi) = v.split_once("..").ok_or("--seeds: write it A..B")?;
                let p = |s: &str| s.parse::<u64>().map_err(|e| format!("--seeds: {e}"));
                a.seeds = Some((p(lo)?, p(hi)?));
            }
            "--survey" => a.survey = Some(val()?),
            "--windows" => a.windows = Some(val()?),
            "--window-m" => a.window_m = val()?.parse().map_err(|e| format!("--window-m: {e}"))?,
            "--mark" => {
                let v = val()?;
                let (x, y) = v.split_once(',').ok_or("--mark: X,Y")?;
                let p = |s: &str| {
                    s.trim()
                        .parse::<usize>()
                        .map_err(|e| format!("--mark: {e}"))
                };
                a.mark = Some((p(x)?, p(y)?));
            }
            "--jobs" => a.jobs = val()?.parse().map_err(|e| format!("--jobs: {e}"))?,
            "--cut" => {
                let c = val()?;
                if !CUTS.contains(&c.as_str()) {
                    return Err(format!("--cut: one of {}", CUTS.join(", ")));
                }
                a.cut.push(c)
            }
            "--years" => a.years = val()?.parse().map_err(|e| format!("--years: {e}"))?,
            "-h" | "--help" => {
                return Err("usage: we-headless [--seed N] [--ticks N] [--drifters N] \
                            [--land N] [--valley] [--rift] [--rift-floor] [--rift-shore] [--north-shore] [--sandbox] [--rules | --brains DIR] [--plants YEARS] [--latitude DEG] [--upstream HA] [--map DIR] [--windows DIR [--window-m M] [--mark X,Y]] [--record FILE] [--replay FILE] [--sound DIR] [--report DIR [--years N] [--check] [--cut animals|fire|nutrients|deadwood|seeds]..] [--chronicle DIR [--years N]] [--seeds A..B --survey DIR [--jobs N]] [--dice N] [--spread DIR [--runs N] [--years N] [--jobs N]] [--bodies] [--people DIR [--check]]"
                    .into());
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if a.check && !a.cut.is_empty() {
        return Err("--check judges the whole world; leave out --cut".into());
    }
    Ok(a)
}

/// Links that `--cut` can take out of the world, to see what the world does without them: run
/// the same seed with and without, and the difference is what that link does.
const CUTS: [&str; 5] = ["animals", "fire", "nutrients", "deadwood", "seeds"];

/// Take the `cuts` out of `sim` from its first day on (the plants' spin-up keeps them).
/// - animals: no group comes in over the edge, so nothing grazes, browses or hunts.
/// - fire: fire never spreads, and no front comes in from beyond the map.
/// - nutrients: dung, carcasses and ash give nothing back to the soil.
/// - deadwood: dead trees and bushes vanish instead of lying to rot, burn and feed termites.
/// - seeds: the seed animals swallow with fruit never comes out alive.
fn cut(sim: &mut Sim<NoGame>, cuts: &[String]) {
    let w = sim.world_mut();
    for c in cuts {
        match c.as_str() {
            "animals" => {
                if let Some(mut b) = w.get_resource_mut::<AnimalBias>() {
                    b.arrivals = -1000;
                }
            }
            "fire" => {
                if let Some(mut b) = w.get_resource_mut::<WeatherBias>() {
                    b.fire_spread = -1000;
                }
            }
            "nutrients" => {
                if let Some(mut p) = w.get_resource_mut::<Plants>() {
                    p.returns = 0.0;
                }
            }
            "seeds" => {
                if let Some(mut p) = w.get_resource_mut::<Plants>() {
                    p.seed_lives = 0.0;
                    p.dropped.iter_mut().flatten().for_each(|v| *v = 0.0);
                }
            }
            "deadwood" => {
                if let Some(mut p) = w.get_resource_mut::<Plants>() {
                    p.wood_falls = 0.0;
                    p.wood.iter_mut().for_each(|w| *w = 0.0);
                }
            }
            _ => unreachable!("checked in parse"),
        }
    }
}

fn build(seed: u64, a: &Args) -> Sim<NoGame> {
    build_rolled(seed, a.dice, a)
}

fn build_rolled(seed: u64, dice: u64, a: &Args) -> Sim<NoGame> {
    let mut b = SimBuilder::new(seed).dice(dice);
    if a.land > 0 {
        let mut config = if a.rift {
            LandConfig {
                size: a.land,
                ..LandConfig::rift_coast()
            }
        } else if a.valley {
            LandConfig {
                size: a.land,
                ..LandConfig::valley()
            }
        } else if a.rift_shore {
            LandConfig::rift_shore().grown_to(a.land)
        } else if a.north_shore {
            LandConfig::north_shore().grown_to(a.land)
        } else if a.sandbox {
            LandConfig::sandbox()
        } else if a.rift_floor {
            // A bigger rift floor or patch is a larger stretch of the same country, as steep.
            LandConfig::rift_floor().grown_to(a.land)
        } else {
            LandConfig::default().grown_to(a.land)
        };
        if let Some(lat) = a.latitude {
            config.latitude = lat;
        }
        if let Some(ha) = a.upstream {
            config.upstream_ha = ha;
        }
        b = b
            .add_plugin(LandPlugin { config })
            .add_plugin(WeatherPlugin::default())
            .add_plugin(PlantsPlugin {
                config: PlantsConfig {
                    spin_up_years: a.plants,
                },
            })
            .add_plugin(AnimalsPlugin);
    }
    let mut sim = b
        .add_plugin(Drift {
            initial: a.drifters,
            ..Default::default()
        })
        .build();
    cut(&mut sim, &a.cut);
    if let Some(choice) = &a.brains
        && let Some(mut an) = sim.world_mut().get_resource_mut::<Animals>()
    {
        an.minds = match choice {
            None => Minds::none(),
            Some(dir) => {
                let read = |name: &str| {
                    let path = dir.join(name);
                    std::fs::read(&path)
                        .ok()
                        .and_then(|b| animals::brain::read(&b))
                        .unwrap_or_else(|| panic!("{}: not a brain", path.display()))
                };
                // A kind with a brain of its own (DIR/<kind>.bin) lives by it.
                let mut m = Minds::north(read("herd_prey.bin"), read("hunter.bin"));
                for s in animals::minds::NORTH {
                    let f = format!("{}.bin", s.traits().name.replace(' ', "_"));
                    if dir.join(&f).exists() {
                        m = m.own(s, read(&f));
                    }
                }
                m
            }
        };
    }
    sim
}

fn main() -> ExitCode {
    let args = match parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };

    if let Some(dir) = &args.survey {
        return survey(dir, &args);
    }
    if let Some(dir) = &args.spread {
        return spread(dir, &args);
    }
    if let Some(dir) = &args.chronicle {
        if args.land == 0 {
            eprintln!("--chronicle needs a land (--land N)");
            return ExitCode::from(2);
        }
        let mut sim = build(args.seed, &args);
        let title = format!(
            "Chronicle of the {}, seed {}, dice {}",
            land_name(&args),
            args.seed,
            args.dice
        );
        return match chronicle::run(&mut sim, args.years, dir, &title) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{dir}: {e}");
                ExitCode::FAILURE
            }
        };
    }

    let started = Instant::now();
    let mut sim = if let Some(path) = &args.replay {
        let log = match CommandLog::<NoGame>::load(path) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("{path}: {e}");
                return ExitCode::FAILURE;
            }
        };
        let mut sim = build_rolled(log.header.seed, log.header.dice, &args);
        if let Err(e) = sim.replay(&log) {
            eprintln!("replay failed: {e}");
            return ExitCode::FAILURE;
        }
        sim
    } else if let Some(dir) = &args.people {
        if args.land == 0 {
            eprintln!("--people needs a land (--land N)");
            return ExitCode::from(2);
        }
        let mut sim = build(args.seed, &args);
        let b = people::bench(&mut sim, land_name(&args));
        let checks = people::checks(&b);
        if let Err(e) = people::write(dir, &b, &checks) {
            eprintln!("{dir}: {e}");
            return ExitCode::FAILURE;
        }
        println!("people    {dir}/report.md");
        for c in &checks {
            let mark = if c.skipped.is_some() {
                "skip"
            } else if c.pass() {
                "ok"
            } else {
                "FAIL"
            };
            println!(
                "  {mark:<5} {:<28} {:.2} {} ({} to {})",
                c.name, c.value, c.unit, c.low, c.high
            );
        }
        let (failed, _) = health::verdict(&checks);
        if args.check && !failed.is_empty() {
            for c in failed {
                eprintln!("people: {} is out of its real range", c.name);
            }
            return ExitCode::FAILURE;
        }
        sim
    } else if let Some(dir) = &args.report {
        if args.land == 0 {
            eprintln!("--report needs a land (--land N)");
            return ExitCode::from(2);
        }
        let mut sim = build(args.seed, &args);
        let name = land_name(&args);
        let (mut r, start, end) = report::run(&mut sim, args.years, name);
        r.cut = args.cut.clone();
        if let Err(e) = report::write(dir, &r, &start, &end) {
            eprintln!("{dir}: {e}");
            return ExitCode::FAILURE;
        }
        println!("report    {dir}/index.html ({} warnings)", r.warnings.len());
        for w in &r.warnings {
            println!("  ! {}", w.text);
        }
        let checks = health::checks(&r);
        let (failed, fixed) = health::verdict(&checks);
        if let Err(e) = std::fs::write(
            std::path::Path::new(dir).join("checks.json"),
            health::json(&checks),
        ) {
            eprintln!("{dir}: {e}");
            return ExitCode::FAILURE;
        }
        for c in &checks {
            let mark = if c.skipped.is_some() {
                "skip"
            } else if c.pass() {
                "ok"
            } else if c.known().is_some() {
                "known"
            } else {
                "FAIL"
            };
            println!(
                "  {mark:<5} {:<14} {:.2} {} ({} to {})",
                c.name, c.value, c.unit, c.low, c.high
            );
        }
        if args.check && (!failed.is_empty() || !fixed.is_empty()) {
            for c in failed {
                eprintln!("sim health: {} is out of its real range", c.name);
            }
            for c in fixed {
                eprintln!(
                    "sim health: {} passes now; take it off health::KNOWN",
                    c.name
                );
            }
            return ExitCode::FAILURE;
        }
        sim
    } else {
        let mut sim = build(args.seed, &args);
        sim.run(args.ticks);
        sim
    };
    let elapsed = started.elapsed();

    if let Some(path) = &args.record
        && let Err(e) = sim.log().save(path)
    {
        eprintln!("{path}: {e}");
        return ExitCode::FAILURE;
    }

    if let Some(dir) = &args.map {
        let Some(land) = sim.world().get_resource::<Land>() else {
            eprintln!("--map needs a land (--land N)");
            return ExitCode::FAILURE;
        };
        let write = |name: &str, bytes: Vec<u8>| {
            let path = std::path::Path::new(dir).join(name);
            std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&path, bytes))
        };
        let all = [
            ("relief.png", map::relief(land)),
            ("rock.png", map::rock(land)),
            ("rain.png", map::rain(land)),
            ("heat.png", map::heat(land)),
            ("water.png", map::water(land)),
            ("soil.png", map::soil(land)),
            ("soil-kinds.png", map::soil_kinds(land)),
        ];
        let mut all = all.to_vec();
        const MONTHS: [&str; 12] = [
            "01-jan", "02-feb", "03-mar", "04-apr", "05-may", "06-jun", "07-jul", "08-aug",
            "09-sep", "10-oct", "11-nov", "12-dec",
        ];
        let monthly: Vec<(String, Vec<u8>)> = (0..12)
            .map(|m| {
                (
                    format!("water-{}.png", MONTHS[m]),
                    map::water_month(land, m),
                )
            })
            .collect();
        if let Some(e) = monthly
            .into_iter()
            .find_map(|(name, png)| write(&name, png).err())
        {
            eprintln!("{dir}: {e}");
            return ExitCode::FAILURE;
        }
        if let Some(p) = sim.world().get_resource::<Plants>() {
            let burn = sim.world().get_resource::<Weather>().map(|w| &w.burn[..]);
            all.push(("plants.png", map::plants(land, p, burn)));
        }
        if let Some(w) = sim.world().get_resource::<Weather>() {
            all.push(("snow.png", map::snow(land, &w.snow)));
        }
        if let Err(e) = all.into_iter().try_for_each(|(name, png)| write(name, png)) {
            eprintln!("{dir}: {e}");
            return ExitCode::FAILURE;
        }
    }

    if let Some(dir) = &args.windows {
        let world = sim.world();
        let (Some(land), Some(p)) = (world.get_resource::<Land>(), world.get_resource::<Plants>())
        else {
            eprintln!("--windows needs a land (--land N)");
            return ExitCode::FAILURE;
        };
        let burn = world.get_resource::<Weather>().map(|w| &w.burn[..]);
        match windows::write(dir, land, p, burn, args.window_m, args.mark) {
            Ok(top) => println!("windows   {dir}/windows.md: {}", top.join(", ")),
            Err(e) => {
                eprintln!("{dir}: {e}");
                return ExitCode::FAILURE;
            }
        }
    }

    if let Some(dir) = &args.sound {
        match sound::write(&mut sim, dir) {
            Ok(files) => println!("sound     {} files in {dir}", files.len()),
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::FAILURE;
            }
        }
    }

    let ticks = sim.tick().0;
    println!("seed      {}", sim.seed());
    if sim.dice() != 0 {
        println!("dice      {}", sim.dice());
    }
    println!("tick      {ticks}");
    println!("hash      {:016x}", sim.state_hash());
    if let Some(w) = sim.world().get_resource::<Weather>() {
        println!(
            "weather   day {} ({}), {:.1} C, rain {:.1} mm, wind {:.1} m/s from {}{}{}",
            w.day,
            we_world::land::climate::MONTH_NAMES[w.month as usize],
            w.temperature as f64 / 10.0,
            w.rain as f64 / 10.0,
            w.wind as f64 / 10.0,
            ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][w.wind_from as usize],
            if w.storm { ", storm" } else { "" },
            if w.drought { ", drought" } else { "" },
        );
    }
    if let Some(p) = sim.world().get_resource::<Plants>() {
        let n = p.water.len();
        let line: Vec<String> = plants::ALL
            .iter()
            .map(|&k| {
                let mean = (0..n).map(|i| p.get(k, i) as u64).sum::<u64>() as f64
                    / (n as f64 * plants::FULL as f64);
                let cells = (0..n).filter(|&i| p.get(k, i) >= plants::FULL / 10).count();
                format!(
                    "{} {:.1}% ({:.0}% of cells)",
                    k.traits().name,
                    mean * 100.0,
                    cells as f64 * 100.0 / n as f64
                )
            })
            .collect();
        println!("plants    {}", line.join(", "));
        if let Some(land) = sim.world().get_resource::<we_world::land::Land>() {
            let c = &land.climate;
            let t = c.temp.iter().map(|&v| v as f64).sum::<f64>() / c.temp.len() as f64 / 10.0;
            println!(
                "climate   mean {t:.1} C, rain {} mm",
                c.rain[c.rain.len() / 2]
            );
            // Standing water at its deepest month: still water deeper than half a metre.
            let deep: Vec<f64> = land
                .water
                .depth
                .iter()
                .filter(|&&d| d >= 50)
                .map(|&d| d as f64 / 100.0)
                .collect();
            if !deep.is_empty() {
                let max = deep.iter().copied().fold(0.0, f64::max);
                let mean = deep.iter().sum::<f64>() / deep.len() as f64;
                println!(
                    "lakes     {} cells over 0.5 m deep, deepest {max:.1} m, mean {mean:.1} m",
                    deep.len()
                );
            }
        }
    }
    if let Some(h) = sim.world().get_resource::<Animals>() {
        println!(
            "animals   {} groups came in all; plant-eaters carried {} kg/km²",
            h.arrived(),
            h.prey_kg_km2
        );
        for s in animals::ALL_SPECIES {
            let k = s as usize;
            println!(
                "  {:<11} {:>3} now  came {:>4}  went {:>4}  born {:>3}  died {:>3}  ({:.2} in the country around)",
                s.name(),
                h.animals(s),
                h.came[k],
                h.went[k],
                h.born[k],
                h.died[k],
                h.regional[k]
            );
        }
        let f = &h.fields;
        let cell_m2 = sim.world().resource::<Land>().config.cell_m.pow(2) as f32;
        let algae: f32 = f.algae.iter().sum::<f32>() * cell_m2;
        let mounds = f.termites.iter().filter(|&&t| t > 0.0).count();
        println!(
            "fields    fish {:.0} kg, algae {:.0} kg, termites on {:.1}% of cells",
            f.fish_kg(cell_m2),
            algae,
            100.0 * mounds as f64 / f.termites.len().max(1) as f64
        );
        for k in we_world::life::animals::fish::ALL_FISH {
            let kg = f.kind_kg(k, cell_m2);
            if kg > 0.0 {
                println!("  {:<12} {kg:.1} kg", k.name());
            }
        }
    }
    for (name, h) in sim.plugin_hashes() {
        println!("  {name:<12} {h:016x}");
    }
    let secs = elapsed.as_secs_f64().max(1e-9);
    println!(
        "time      {:.3}s ({:.0} ticks/s)",
        secs,
        ticks as f64 / secs
    );
    ExitCode::SUCCESS
}

fn land_name(a: &Args) -> &'static str {
    if a.rift {
        "rift coast"
    } else if a.valley {
        "valley"
    } else if a.rift_floor {
        "rift floor"
    } else if a.rift_shore {
        "rift shore"
    } else if a.north_shore {
        "north shore"
    } else if a.sandbox {
        "sandbox"
    } else {
        "patch"
    }
}

/// `--seeds A..B --survey DIR`: grow, measure and rank many seeds. See `seeds.rs`.
fn survey(dir: &str, args: &Args) -> ExitCode {
    let Some((lo, hi)) = args.seeds else {
        eprintln!("--survey needs --seeds A..B");
        return ExitCode::from(2);
    };
    if args.land == 0 || hi < lo {
        eprintln!("--survey needs a land (--land N) and A <= B");
        return ExitCode::from(2);
    }
    let started = Instant::now();
    let name = land_name(args);
    let make = |seed| build(seed, args);
    let measured = seeds::survey(lo..=hi, args.years, name, &make, args.jobs);
    let ranked = seeds::rank(&measured);
    let maps: Vec<_> = ranked
        .iter()
        .take(5)
        .map(|r| {
            let mut sim = build(r.seed.seed, args);
            // Same run as the survey's, so the maps show the world that was measured.
            let _ = report::run(&mut sim, args.years, name);
            (r.seed.seed, seeds::maps(&sim))
        })
        .collect();
    let setup = format!(
        "{name}, {} x {} cells, seeds {lo} to {hi}, each grown then run {} years.",
        args.land, args.land, args.years
    );
    if let Err(e) = seeds::write(dir, &ranked, &setup, &maps) {
        eprintln!("{dir}: {e}");
        return ExitCode::FAILURE;
    }
    println!(
        "survey    {dir}/survey.md ({} seeds, {:.0}s)",
        ranked.len(),
        started.elapsed().as_secs_f64()
    );
    for (k, r) in ranked.iter().take(5).enumerate() {
        println!("  {}. seed {:<6} total {:.0}", k + 1, r.seed.seed, r.total);
    }
    ExitCode::SUCCESS
}

/// `--spread DIR --runs N`: the same land lived N times with other dice. See `spread.rs`.
fn spread(dir: &str, args: &Args) -> ExitCode {
    if args.land == 0 || args.runs == 0 {
        eprintln!("--spread needs a land (--land N) and --runs of 1 or more");
        return ExitCode::from(2);
    }
    let started = Instant::now();
    let name = land_name(args);
    let make = |dice| build_rolled(args.seed, dice, args);
    let (runs, first) = spread::run_all(args.runs, args.years, name, &make, args.jobs);
    let s = spread::summarize(runs, &first);
    if let Err(e) = spread::write(dir, &s) {
        eprintln!("{dir}: {e}");
        return ExitCode::FAILURE;
    }
    println!(
        "spread    {dir}/spread.md ({} runs x {} years, {:.0}s): {}",
        s.runs.len(),
        args.years,
        started.elapsed().as_secs_f64(),
        s.verdict.name()
    );
    for m in &s.measures {
        println!(
            "  {:<14} yearly CV {:>5.1}%  memory {:>5.2}  {}: {}",
            m.key,
            m.yearly_cv,
            m.memory,
            m.verdict.name(),
            m.why
        );
    }
    println!(
        "  map            {:.1}% of the land has the same leading plant ({})",
        s.map_agreement,
        s.map_verdict.name()
    );
    ExitCode::SUCCESS
}
