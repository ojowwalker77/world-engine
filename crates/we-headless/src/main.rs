//! Zero-player run: world-engine alone, headless, no game loaded.
//!
//!   we-headless [--seed N] [--ticks N] [--drifters N] [--land N] [--valley | --rift] [--map DIR]
//!               [--record FILE] [--replay FILE]
//!
//! `--land N` makes an N x N cell land (0 for none): a patch about 500 m across (4 m cells), or
//! with `--valley` a valley 2.5 km across (20 m cells), or with `--rift` a region with sea,
//! upland, fault and rift, with day-by-day weather on it (24 ticks a day). `--map DIR`
//! writes pictures of it.
//!
//! Prints the final tick, the world hash and one hash per plugin. Two runs with the same seed
//! (or a run and the replay of its log) must print the same hashes on every machine.

use std::process::ExitCode;
use std::time::Instant;

use we_core::prelude::*;
use we_world::drift::Drift;
use we_world::land::{Land, LandConfig, LandPlugin};
use we_world::weather::{Weather, WeatherPlugin};

mod map;

struct Args {
    seed: u64,
    ticks: u64,
    drifters: u32,
    land: u32,
    rift: bool,
    valley: bool,
    map: Option<String>,
    record: Option<String>,
    replay: Option<String>,
}

fn parse() -> Result<Args, String> {
    let mut a = Args {
        seed: 1,
        ticks: 1_000,
        drifters: 64,
        land: 128,
        rift: false,
        valley: false,
        map: None,
        record: None,
        replay: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut val = || it.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--seed" => a.seed = val()?.parse().map_err(|e| format!("--seed: {e}"))?,
            "--ticks" => a.ticks = val()?.parse().map_err(|e| format!("--ticks: {e}"))?,
            "--drifters" => a.drifters = val()?.parse().map_err(|e| format!("--drifters: {e}"))?,
            "--land" => a.land = val()?.parse().map_err(|e| format!("--land: {e}"))?,
            "--rift" => a.rift = true,
            "--valley" => a.valley = true,
            "--map" => a.map = Some(val()?),
            "--record" => a.record = Some(val()?),
            "--replay" => a.replay = Some(val()?),
            "-h" | "--help" => {
                return Err("usage: we-headless [--seed N] [--ticks N] [--drifters N] \
                            [--land N] [--valley] [--rift] [--map DIR] [--record FILE] [--replay FILE]"
                    .into());
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(a)
}

fn build(seed: u64, a: &Args) -> Sim<NoGame> {
    let mut b = SimBuilder::new(seed);
    if a.land > 0 {
        b = b
            .add_plugin(LandPlugin {
                config: LandConfig {
                    size: a.land,
                    ..if a.rift {
                        LandConfig::rift_coast()
                    } else if a.valley {
                        LandConfig::valley()
                    } else {
                        LandConfig::default()
                    }
                },
            })
            .add_plugin(WeatherPlugin::default());
    }
    b.add_plugin(Drift {
        initial: a.drifters,
        ..Default::default()
    })
    .build()
}

fn main() -> ExitCode {
    let args = match parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };

    let started = Instant::now();
    let mut sim = if let Some(path) = &args.replay {
        let log = match CommandLog::<NoGame>::load(path) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("{path}: {e}");
                return ExitCode::FAILURE;
            }
        };
        let mut sim = build(log.header.seed, &args);
        if let Err(e) = sim.replay(&log) {
            eprintln!("replay failed: {e}");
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
        ];
        if let Err(e) = all.into_iter().try_for_each(|(name, png)| write(name, png)) {
            eprintln!("{dir}: {e}");
            return ExitCode::FAILURE;
        }
    }

    let ticks = sim.tick().0;
    println!("seed      {}", sim.seed());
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
