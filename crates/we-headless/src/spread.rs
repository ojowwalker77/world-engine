//! How different the worlds turn out: the same land lived again and again with other dice.
//!
//! `--spread DIR --runs N --years Y` builds the land once from the world seed, then lives it N
//! times, each with its own dice (0, 1, .. N-1; dice 0 is the seed's own world, the one the
//! balance report shows), and measures each run. Then, for every measure, two numbers:
//!
//! - **year to year**: how much a run wobbles from one year to the next (its yearly values'
//!   coefficient of variation, CV), held against what real dry savannas do where a source says;
//! - **run to run**: how far apart the runs end up. The yardstick is chance itself: if every
//!   year were a fresh roll with no memory, the spread of Y-year means across runs would be the
//!   yearly spread over the square root of Y. The ratio of what we see to that is the
//!   world's *memory*: about 1, each bad year is forgotten; 1 to 3, a dry year or a big fire
//!   carries on for years, as in real savannas; far below 1, something holds the world still
//!   whatever the dice say; far above, the runs lock into different worlds.
//!
//! The verdict: **too tame** when the world ignores its dice (it barely wobbles, or the runs
//! come out the same), **too chaotic** when runs fly apart past anything a real dry savanna
//! does, **healthy** in between. Writes `spread.md` and `spread.json`.

use std::fmt::Write as _;

use we_core::prelude::*;
use we_world::land::Land;
use we_world::life::animals;
use we_world::life::plants::{self, FULL, Layer, Plants};

use crate::report::{self, Report};

/// What one run gave, year by year where it changes by the year.
#[derive(Clone, Debug)]
pub struct Run {
    pub dice: u64,
    pub seconds: f64,
    /// Rain, mm a year.
    pub rain: Vec<f64>,
    /// Days of drought a year.
    pub drought_days: Vec<f64>,
    /// Land burned a year, percent.
    pub burned: Vec<f64>,
    /// Grass standing on rain-fed ground at its peak in each year, tonnes of dry matter per
    /// hectare, every kind weighed whether animals like it or not: the year's growth (peak
    /// standing crop), on ground where only the rain waters it, which is what field studies of
    /// grass and rain clip and weigh. Grass on ground the water
    /// table or a stream keeps wet grows the same in any year.
    pub grass: Vec<f64>,
    /// Woody cover at the end of each year, percent of the land; and of the rain-fed land.
    pub woody: Vec<f64>,
    pub rainfed_woody: Vec<f64>,
    /// Plant-eater weight on the land, yearly mean, kg per km².
    pub grazers_kg_km2: Vec<f64>,
    /// Mean number on the land over the run, per species (`animals::ALL_SPECIES` order).
    pub animals: Vec<f64>,
    /// Years with rain under three quarters of the climate's mean.
    pub drought_years: u32,
    /// Plant kinds that grow wild here and were on the land at the start but under 0.01% at
    /// the end.
    pub lost_kinds: Vec<&'static str>,
    /// Species the country carries that never set foot on the land in the last five years.
    pub absent_species: Vec<&'static str>,
    /// Per cell, the plant kind with most cover at the end (index in `plants::ALL`), or
    /// `BARE` where nothing covers a tenth of it.
    pub dominant: Vec<u8>,
    /// Per layer (ground, shrub, canopy), the kind with most cover over the whole land at the
    /// end.
    pub top: [&'static str; 3],
}

pub const BARE: u8 = u8::MAX;

/// Measure one run from its report and the world it left.
pub fn measure(sim: &Sim<NoGame>, r: &Report) -> Run {
    let yearly = |f: &dyn Fn(&report::Month) -> f64, sum: bool| -> Vec<f64> {
        r.months
            .chunks(12)
            .map(|c| {
                let s = c.iter().map(f).sum::<f64>();
                if sum { s } else { s / c.len() as f64 }
            })
            .collect()
    };
    let rain = yearly(&|m| m.rain_mm, true);
    let km2 = r.land_ha / 100.0;
    let grazers: Vec<(usize, f64)> = animals::ALL_SPECIES
        .iter()
        .map(|&s| (s as usize, s.traits().kg * s.plant_share()))
        .filter(|&(_, kg)| kg > 0.0)
        .collect();
    let world = sim.world();
    let land = world.resource::<Land>();
    let p = world.resource::<Plants>();
    let n = land.size() * land.size();
    let cells: Vec<usize> = (0..n).filter(|&i| !land.is_sea(i)).collect();
    let dominant = cells
        .iter()
        .map(|&i| {
            let (k, c) = plants::ALL
                .iter()
                .enumerate()
                .map(|(k, &kind)| (k, p.get(kind, i)))
                .max_by_key(|&(k, c)| (c, std::cmp::Reverse(k)))
                .unwrap_or((0, 0));
            if c < FULL / 10 { BARE } else { k as u8 }
        })
        .collect();
    let first = r
        .months
        .first()
        .map(|m| m.cover.clone())
        .unwrap_or_default();
    let last = r.months.last().map(|m| m.cover.clone()).unwrap_or_default();
    let lost_kinds = (0..r.kinds.len())
        .filter(|&k| r.wild[k] && first.get(k) > Some(&0.01) && last.get(k) < Some(&0.01))
        .map(|k| r.kinds[k])
        .collect();
    let tail = r.months.len().saturating_sub(60);
    let absent_species = (0..r.species.len())
        .filter(|&s| r.regional[s] > 0.01 && r.months[tail..].iter().all(|m| m.animals[s] == 0.0))
        .map(|s| r.species[s])
        .collect();
    let layers = [Layer::Ground, Layer::Shrub, Layer::Canopy];
    let top = layers.map(|layer| {
        plants::ALL
            .iter()
            .enumerate()
            .filter(|(_, k)| k.traits().layer == layer)
            .max_by(|a, b| last[a.0].total_cmp(&last[b.0]).then(b.0.cmp(&a.0)))
            .map(|(_, k)| k.traits().name)
            .unwrap_or("-")
    });
    let months = r.months.len().max(1) as f64;
    Run {
        dice: sim.dice(),
        seconds: r.seconds,
        drought_years: rain.iter().filter(|&&y| y < 0.75 * r.climate_rain).count() as u32,
        rain,
        drought_days: yearly(&|m| m.drought_days as f64, true),
        burned: yearly(&|m| m.burned_ha / r.land_ha.max(1e-9) * 100.0, true),
        grass: r
            .months
            .chunks(12)
            .map(|c| c.iter().map(|m| m.rainfed_grass_kg_m2).fold(0.0, f64::max) * 10.0)
            .collect(),
        woody: r
            .months
            .chunks(12)
            .map(|c| c[c.len() - 1].woody_pct)
            .collect(),
        rainfed_woody: r
            .months
            .chunks(12)
            .map(|c| c[c.len() - 1].rainfed_woody_pct)
            .collect(),
        grazers_kg_km2: yearly(
            &|m| {
                grazers
                    .iter()
                    .map(|&(s, kg)| m.animals[s] * kg)
                    .sum::<f64>()
                    / km2.max(1e-9)
            },
            false,
        ),
        animals: (0..r.species.len())
            .map(|s| r.months.iter().map(|m| m.animals[s]).sum::<f64>() / months)
            .collect(),
        lost_kinds,
        absent_species,
        dominant,
        top,
    }
}

/// Live the same land `runs` times with dice 0..runs, `jobs` at a time.
pub fn run_all(
    runs: u64,
    years: u32,
    land_name: &str,
    make: &(dyn Fn(u64) -> Sim<NoGame> + Sync),
    jobs: usize,
) -> (Vec<Run>, Report) {
    let next = std::sync::atomic::AtomicU64::new(0);
    let out = std::sync::Mutex::new(Vec::new());
    let first = std::sync::Mutex::new(None);
    std::thread::scope(|s| {
        for _ in 0..jobs.max(1) {
            s.spawn(|| {
                loop {
                    let dice = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if dice >= runs {
                        break;
                    }
                    let mut sim = make(dice);
                    let (r, _, _) = report::run(&mut sim, years, land_name);
                    let m = measure(&sim, &r);
                    eprintln!("dice {dice:>3}  {:.0}s  ({}/{runs})", m.seconds, dice + 1);
                    out.lock().unwrap().push(m);
                    if dice == 0 {
                        *first.lock().unwrap() = Some(r);
                    }
                }
            });
        }
    });
    let mut v = out.into_inner().unwrap();
    v.sort_by_key(|r| r.dice);
    let r = first.into_inner().unwrap().expect("dice 0 always runs");
    (v, r)
}

fn mean(v: &[f64]) -> f64 {
    if v.is_empty() {
        0.0
    } else {
        v.iter().sum::<f64>() / v.len() as f64
    }
}

fn sd(v: &[f64]) -> f64 {
    if v.len() < 2 {
        return 0.0;
    }
    let m = mean(v);
    (v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (v.len() - 1) as f64).sqrt()
}

/// Coefficient of variation, percent.
fn cv(v: &[f64]) -> f64 {
    let m = mean(v);
    if m.abs() < 1e-9 {
        0.0
    } else {
        sd(v) / m.abs() * 100.0
    }
}

/// Where one measure lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    Tame,
    Healthy,
    Chaotic,
    /// Some measures too tame, others too chaotic (only for the whole world).
    Mixed,
}

impl Verdict {
    pub fn name(self) -> &'static str {
        match self {
            Verdict::Tame => "too tame",
            Verdict::Healthy => "healthy",
            Verdict::Chaotic => "too chaotic",
            Verdict::Mixed => "mixed: some parts too tame, others too chaotic",
        }
    }
}

/// One measure across all runs.
#[derive(Clone, Debug)]
pub struct Spread {
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    /// Each run's mean over its years (or its end value for slow measures).
    pub per_run: Vec<f64>,
    /// Mean over runs of each run's year-to-year CV, percent.
    pub yearly_cv: f64,
    /// Run-to-run standard deviation of `per_run`.
    pub run_sd: f64,
    /// `run_sd` over what memoryless chance would give (yearly sd / sqrt(years)).
    pub memory: f64,
    /// The real year-to-year CV band this measure should sit in, and its source.
    pub real: Option<(f64, f64, &'static str)>,
    pub verdict: Verdict,
    pub why: String,
}

/// Rain in dry country varies about this much from year to year: Le Houérou, Bingham and
/// Skerbek (1988, J. Arid Environments 15: 1-18) fit CV against mean rain over arid and
/// semi-arid stations worldwide; at 400 to 700 mm a year it runs about 25 to 35%, with
/// single stations from 20 to 40%.
const RAIN_CV: (f64, f64, &str) = (
    20.0,
    40.0,
    "Le Houérou et al. 1988: yearly rain CV 20-40% at 400-700 mm",
);
/// Grass grown varies about 1.5 times as much as the rain that grows it (Le Houérou et al.
/// 1988, the same study). Taken here as 1.0 to 2.0 times the world's own rain CV.
const GRASS_PER_RAIN_CV: (f64, f64) = (1.0, 2.0);
/// Area burned is not held to a yearly band here. Real figures are for whole parks (Kruger,
/// about two million hectares: from under 2% to over 40% burned a year over five decades,
/// van Wilgen et al. 2004, Conservation Biology 18: 1533-1540), where many fires average out.
/// A land of a few dozen hectares burns all or nothing, so its yearly share swings far wider
/// by its size alone. Its mean is checked in the balance report; here only its spread.
/// Memory below this: the world forgets faster than chance allows, something holds it still.
const MEMORY_TAME: f64 = 0.5;
/// Memory above this: runs lock into different worlds. Real dry savannas (under about 650 mm)
/// have their woody cover capped by rain, not by history (Sankaran et al. 2005, Nature 438:
/// 846-849); a world that splits into lasting different states at this rain is past them.
const MEMORY_CHAOS: f64 = 4.0;
/// Woody cover runs ending further apart than this (points, highest less lowest) have become
/// different kinds of country: open savanna against thicket. Our own line, not a source's.
const WOODY_RANGE_CHAOS: f64 = 20.0;
/// Share of cells whose leading plant matches the runs' most common answer. Above this, every
/// run paints the same map; below the low line, the map is a different picture each time.
/// Our own lines.
const MAP_SAME: f64 = 97.0;
const MAP_SCRAMBLED: f64 = 60.0;

fn spread(
    key: &'static str,
    label: &'static str,
    unit: &'static str,
    runs: &[Run],
    series: impl Fn(&Run) -> &Vec<f64>,
    end_value: bool,
    real: Option<(f64, f64, &'static str)>,
) -> Spread {
    let per_run: Vec<f64> = runs
        .iter()
        .map(|r| {
            let s = series(r);
            if end_value {
                *s.last().unwrap_or(&0.0)
            } else {
                mean(s)
            }
        })
        .collect();
    // A slow measure (woody cover) is read at the end; its yearly steps are the wobble.
    let wobble = |s: &Vec<f64>| -> Vec<f64> {
        if end_value {
            s.windows(2).map(|w| w[1] - w[0]).collect()
        } else {
            s.clone()
        }
    };
    let yearly_cv = mean(&runs.iter().map(|r| cv(series(r))).collect::<Vec<_>>());
    let yearly_sd = mean(
        &runs
            .iter()
            .map(|r| sd(&wobble(series(r))))
            .collect::<Vec<_>>(),
    );
    let years = runs.first().map(|r| series(r).len()).unwrap_or(1).max(1) as f64;
    let run_sd = sd(&per_run);
    // For an end value, chance over Y years of independent steps spreads it by sd * sqrt(Y);
    // for a mean of Y years, by sd / sqrt(Y).
    let chance = if end_value {
        yearly_sd * years.sqrt()
    } else {
        yearly_sd / years.sqrt()
    };
    let memory = if chance > 1e-9 { run_sd / chance } else { 0.0 };
    let (verdict, why) = judge(&per_run, yearly_cv, memory, real, end_value, key);
    Spread {
        key,
        label,
        unit,
        per_run,
        yearly_cv,
        run_sd,
        memory,
        real,
        verdict,
        why,
    }
}

fn judge(
    per_run: &[f64],
    yearly_cv: f64,
    memory: f64,
    real: Option<(f64, f64, &'static str)>,
    end_value: bool,
    key: &str,
) -> (Verdict, String) {
    if let Some((lo, hi, _)) = real {
        if yearly_cv < lo {
            return (
                Verdict::Tame,
                format!(
                    "wobbles {yearly_cv:.0}% from year to year; real dry savannas {lo:.0}-{hi:.0}%"
                ),
            );
        }
        if yearly_cv > hi {
            return (
                Verdict::Chaotic,
                format!(
                    "wobbles {yearly_cv:.0}% from year to year; real dry savannas {lo:.0}-{hi:.0}%"
                ),
            );
        }
    }
    let range = per_run.iter().cloned().fold(f64::MIN, f64::max)
        - per_run.iter().cloned().fold(f64::MAX, f64::min);
    if key == "woody" && range > WOODY_RANGE_CHAOS {
        return (
            Verdict::Chaotic,
            format!("runs end {range:.0} points apart: open country in one, thicket in another"),
        );
    }
    // A slow measure read at the end (woody cover) is held back toward what the rain allows
    // (Sankaran et al. 2005), so runs ending closer than a random walk is right, not tame;
    // it is tame only if they end within a point of each other.
    if end_value && per_run.len() > 1 && range < 1.0 {
        return (
            Verdict::Tame,
            format!("every run ends within {range:.1} points"),
        );
    }
    if !end_value && per_run.len() > 1 && memory < MEMORY_TAME {
        return (
            Verdict::Tame,
            format!(
                "runs end closer together than chance alone would put them (memory {memory:.2})"
            ),
        );
    }
    if per_run.len() > 1 && range < 1e-9 {
        return (Verdict::Tame, "every run comes out exactly the same".into());
    }
    if memory > MEMORY_CHAOS {
        return (
            Verdict::Chaotic,
            format!(
                "runs drift apart {memory:.1} times further than chance: they lock into different worlds"
            ),
        );
    }
    let what = if memory < 1.5 {
        "bad and good years come and go"
    } else {
        "a hard year or a big fire carries on for years"
    };
    (Verdict::Healthy, format!("{what} (memory {memory:.1})"))
}

/// Everything the spread says.
pub struct Summary {
    pub seed: u64,
    pub land: String,
    pub years: u32,
    pub species: Vec<&'static str>,
    pub runs: Vec<Run>,
    pub measures: Vec<Spread>,
    /// Mean share of cells whose leading plant matches the most common answer, percent.
    pub map_agreement: f64,
    pub map_verdict: Verdict,
    pub verdict: Verdict,
}

pub fn summarize(runs: Vec<Run>, first: &Report) -> Summary {
    let rain_cv = mean(&runs.iter().map(|r| cv(&r.rain)).collect::<Vec<_>>());
    let grass_real = (
        GRASS_PER_RAIN_CV.0 * rain_cv,
        GRASS_PER_RAIN_CV.1 * rain_cv,
        "Le Houérou et al. 1988: grass varies ~1.5x its rain",
    );
    let drought_years: Vec<Vec<f64>> = runs.iter().map(|r| vec![r.drought_years as f64]).collect();
    let mut measures = vec![
        spread(
            "rain",
            "Rain",
            "mm/yr",
            &runs,
            |r| &r.rain,
            false,
            Some(RAIN_CV),
        ),
        spread(
            "drought_days",
            "Drought days",
            "days/yr",
            &runs,
            |r| &r.drought_days,
            false,
            None,
        ),
        spread(
            "burned",
            "Land burned",
            "%/yr",
            &runs,
            |r| &r.burned,
            false,
            None,
        ),
        spread(
            "grass",
            "Grass at its yearly peak, rain-fed ground",
            "t/ha",
            &runs,
            |r| &r.grass,
            false,
            Some(grass_real),
        ),
        spread(
            "woody",
            "Woody cover at the end",
            "%",
            &runs,
            |r| &r.woody,
            true,
            None,
        ),
        spread(
            "rainfed_woody",
            "Woody cover, rain-fed ground, at the end",
            "%",
            &runs,
            |r| &r.rainfed_woody,
            true,
            None,
        ),
        spread(
            "grazers",
            "Plant-eaters on the land",
            "kg/km²",
            &runs,
            |r| &r.grazers_kg_km2,
            false,
            None,
        ),
    ];
    // Drought years: one count per run; only the run-to-run spread is shown.
    let counts: Vec<f64> = drought_years.iter().map(|v| v[0]).collect();
    measures.push(Spread {
        key: "drought_years",
        label: "Drought years (rain under 3/4 of normal)",
        unit: "years",
        run_sd: sd(&counts),
        per_run: counts,
        yearly_cv: 0.0,
        memory: 0.0,
        real: None,
        verdict: Verdict::Healthy,
        why: "a count, shown for its spread".into(),
    });

    let cells = runs.first().map(|r| r.dominant.len()).unwrap_or(0);
    let mut agree = vec![0.0; runs.len()];
    for i in 0..cells {
        let mut counts = std::collections::BTreeMap::new();
        for r in &runs {
            *counts.entry(r.dominant[i]).or_insert(0u32) += 1;
        }
        let (&common, _) = counts
            .iter()
            .max_by_key(|&(k, n)| (*n, std::cmp::Reverse(*k)))
            .unwrap();
        for (k, r) in runs.iter().enumerate() {
            agree[k] += (r.dominant[i] == common) as u32 as f64;
        }
    }
    let map_agreement = mean(&agree) / cells.max(1) as f64 * 100.0;
    let map_verdict = if runs.len() < 2 {
        Verdict::Healthy
    } else if map_agreement > MAP_SAME {
        Verdict::Tame
    } else if map_agreement < MAP_SCRAMBLED {
        Verdict::Chaotic
    } else {
        Verdict::Healthy
    };

    // Rain is the input; its own verdict says whether the dice roll real weather, not whether
    // the world answers them. The world's verdict comes from the rest and the map.
    let judged: Vec<Verdict> = measures
        .iter()
        .filter(|m| m.key != "rain" && m.key != "drought_years")
        .map(|m| m.verdict)
        .chain([map_verdict])
        .collect();
    let tame = judged.iter().filter(|&&v| v == Verdict::Tame).count();
    let chaotic = judged.iter().filter(|&&v| v == Verdict::Chaotic).count();
    // The whole world is healthy only if every part is; one part off names the world after it.
    let verdict = match (tame > 0, chaotic > 0) {
        (true, true) => Verdict::Mixed,
        (true, false) => Verdict::Tame,
        (false, true) => Verdict::Chaotic,
        (false, false) => Verdict::Healthy,
    };
    Summary {
        seed: first.seed,
        land: first.land.clone(),
        years: first.years,
        species: first.species.clone(),
        runs,
        measures,
        map_agreement,
        map_verdict,
        verdict,
    }
}

fn fmt(x: f64) -> String {
    let a = x.abs();
    if a >= 100.0 {
        format!("{x:.0}")
    } else if a >= 10.0 {
        format!("{x:.1}")
    } else {
        format!("{x:.2}")
    }
}

/// The measures that are off, in a line.
fn off(s: &Summary) -> String {
    let v: Vec<String> = s
        .measures
        .iter()
        .filter(|m| m.verdict != Verdict::Healthy && m.key != "rain")
        .map(|m| format!("{} is {}", m.label.to_lowercase(), m.verdict.name()))
        .chain(
            (s.map_verdict != Verdict::Healthy)
                .then(|| format!("the plant map is {}", s.map_verdict.name())),
        )
        .collect();
    if v.is_empty() {
        String::new()
    } else {
        format!(" Off: {}.", v.join("; "))
    }
}

fn min_max(v: &[f64]) -> (f64, f64) {
    (
        v.iter().cloned().fold(f64::MAX, f64::min),
        v.iter().cloned().fold(f64::MIN, f64::max),
    )
}

pub fn markdown(s: &Summary) -> String {
    let mut o = String::new();
    let _ = writeln!(
        o,
        "# How different the worlds turn out\n\n{}, land seed {}, {} runs with other dice, {} years each.\n\n**Verdict: {}.**{}\n",
        s.land,
        s.seed,
        s.runs.len(),
        s.years,
        s.verdict.name(),
        off(s)
    );
    let _ = writeln!(
        o,
        "Year to year: how much one run wobbles (CV). Run to run: how far apart the runs end up. \
         Memory: that run-to-run spread over what chance alone would give with no memory \
         (about 1: years are forgotten; 1-4: hard years carry on, as in real savannas; under \
         {MEMORY_TAME}: the world ignores its dice; over {MEMORY_CHAOS}: runs lock into different worlds).\n"
    );
    let _ = writeln!(
        o,
        "| Measure | Mean | Lowest-highest run | Year to year | Real | Memory | Verdict |\n|---|---|---|---|---|---|---|"
    );
    for m in &s.measures {
        let (lo, hi) = min_max(&m.per_run);
        let real = m
            .real
            .map(|(a, b, _)| format!("{a:.0}-{b:.0}%"))
            .unwrap_or_else(|| "-".into());
        let yy = if m.key == "drought_years" {
            "-".into()
        } else {
            format!("{:.0}%", m.yearly_cv)
        };
        let mem = if m.key == "drought_years" {
            "-".into()
        } else {
            format!("{:.2}", m.memory)
        };
        let _ = writeln!(
            o,
            "| {} ({}) | {} | {} to {} | {} | {} | {} | {}: {} |",
            m.label,
            m.unit,
            fmt(mean(&m.per_run)),
            fmt(lo),
            fmt(hi),
            yy,
            real,
            mem,
            m.verdict.name(),
            m.why
        );
    }
    let _ = writeln!(
        o,
        "\n**Which plant leads where:** on average {:.0}% of the land has the same leading plant as most runs give it ({}; every run the same map above {MAP_SAME:.0}%, a different picture each time below {MAP_SCRAMBLED:.0}%).\n",
        s.map_agreement,
        s.map_verdict.name()
    );
    let _ = writeln!(o, "## Each run\n");
    let _ = writeln!(
        o,
        "| Dice | Rain mm | Drought yrs | Burned %/yr | Grass t/ha | Woody % end | Plant-eaters kg/km² | Leading grass / shrub / tree | Lost kinds | Absent species |\n|---|---|---|---|---|---|---|---|---|---|"
    );
    for r in &s.runs {
        let _ = writeln!(
            o,
            "| {} | {:.0} | {} | {:.1} | {:.2} | {:.1} | {:.0} | {} / {} / {} | {} | {} |",
            r.dice,
            mean(&r.rain),
            r.drought_years,
            mean(&r.burned),
            mean(&r.grass),
            r.woody.last().unwrap_or(&0.0),
            mean(&r.grazers_kg_km2),
            r.top[0],
            r.top[1],
            r.top[2],
            if r.lost_kinds.is_empty() {
                "-".into()
            } else {
                r.lost_kinds.join(", ")
            },
            if r.absent_species.is_empty() {
                "-".into()
            } else {
                r.absent_species.join(", ")
            },
        );
    }
    let _ = writeln!(o, "\n## Animals on the land, mean over each run\n");
    let _ = writeln!(
        o,
        "| Species | Mean | Lowest-highest run | Run-to-run CV |\n|---|---|---|---|"
    );
    for (k, name) in s.species.iter().enumerate() {
        let v: Vec<f64> = s.runs.iter().map(|r| r.animals[k]).collect();
        if v.iter().all(|&x| x == 0.0) {
            continue;
        }
        let (lo, hi) = min_max(&v);
        let _ = writeln!(
            o,
            "| {name} | {} | {} to {} | {:.0}% |",
            fmt(mean(&v)),
            fmt(lo),
            fmt(hi),
            cv(&v)
        );
    }
    let _ = writeln!(o, "\n## Sources\n");
    let _ = writeln!(o, "- {}", RAIN_CV.2);
    let _ = writeln!(
        o,
        "- van Wilgen et al. 2004 (Conservation Biology 18: 1533-1540): Kruger burned from under 2% to over 40% a year. That is a two-million-hectare park; a land this small burns all or nothing, so burned area gets no yearly band here."
    );
    let _ = writeln!(
        o,
        "- Le Houérou, Bingham and Skerbek 1988 (J. Arid Environments 15: 1-18): grass production varies about 1.5 times its rain.\n- Sankaran et al. 2005 (Nature 438: 846-849): under about 650 mm woody cover is capped by rain, so runs should not split into lasting different woody states.\n- Lines marked as our own (map agreement, woody range) are judgement, not a source."
    );
    o
}

fn json_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

pub fn json(s: &Summary) -> String {
    let nums = |v: &[f64]| {
        v.iter()
            .map(|x| format!("{x:.3}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    let mut o = format!(
        "{{\"seed\":{},\"land\":{},\"years\":{},\"runs\":{},\"verdict\":{},\"map_agreement\":{:.2},\"map_verdict\":{},\"measures\":[",
        s.seed,
        json_str(&s.land),
        s.years,
        s.runs.len(),
        json_str(s.verdict.name()),
        s.map_agreement,
        json_str(s.map_verdict.name())
    );
    for (i, m) in s.measures.iter().enumerate() {
        let _ = write!(
            o,
            "{}{{\"key\":{},\"label\":{},\"unit\":{},\"per_run\":[{}],\"yearly_cv\":{:.2},\"run_sd\":{:.4},\"memory\":{:.3},\"verdict\":{},\"why\":{}}}",
            if i > 0 { "," } else { "" },
            json_str(m.key),
            json_str(m.label),
            json_str(m.unit),
            nums(&m.per_run),
            m.yearly_cv,
            m.run_sd,
            m.memory,
            json_str(m.verdict.name()),
            json_str(&m.why)
        );
    }
    o.push_str("],\"species\":[");
    for (k, name) in s.species.iter().enumerate() {
        let v: Vec<f64> = s.runs.iter().map(|r| r.animals[k]).collect();
        let _ = write!(
            o,
            "{}{{\"name\":{},\"per_run\":[{}]}}",
            if k > 0 { "," } else { "" },
            json_str(name),
            nums(&v)
        );
    }
    o.push_str("],\"runs\":[");
    for (i, r) in s.runs.iter().enumerate() {
        let list = |v: &[&str]| v.iter().map(|x| json_str(x)).collect::<Vec<_>>().join(",");
        let _ = write!(
            o,
            "{}{{\"dice\":{},\"drought_years\":{},\"top\":[{}],\"lost_kinds\":[{}],\"absent_species\":[{}],\"seconds\":{:.1}}}",
            if i > 0 { "," } else { "" },
            r.dice,
            r.drought_years,
            list(&r.top),
            list(&r.lost_kinds),
            list(&r.absent_species),
            r.seconds
        );
    }
    o.push_str("]}\n");
    o
}

pub fn write(dir: &str, s: &Summary) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let dir = std::path::Path::new(dir);
    std::fs::write(dir.join("spread.md"), markdown(s))?;
    std::fs::write(dir.join("spread.json"), json(s))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_is_about_one_for_memoryless_chance() {
        // Ten runs of twenty independent yearly draws: the spread of their means should match
        // chance, so memory lands near 1.
        let mut rng = we_core::rng::Rng::from_seed(5);
        let runs: Vec<Run> = (0..10)
            .map(|d| {
                let v: Vec<f64> = (0..20)
                    .map(|_| 500.0 + (rng.next_u64() % 300) as f64)
                    .collect();
                Run {
                    dice: d,
                    seconds: 0.0,
                    rain: v.clone(),
                    drought_days: v.clone(),
                    burned: v.clone(),
                    grass: v.clone(),
                    woody: v.clone(),
                    rainfed_woody: v.clone(),
                    grazers_kg_km2: v,
                    animals: vec![],
                    drought_years: 0,
                    lost_kinds: vec![],
                    absent_species: vec![],
                    dominant: vec![],
                    top: ["-"; 3],
                }
            })
            .collect();
        let s = spread("rain", "Rain", "mm", &runs, |r| &r.rain, false, None);
        assert!(
            s.memory > 0.4 && s.memory < 2.0,
            "memory {} for memoryless draws",
            s.memory
        );
    }

    #[test]
    fn identical_runs_are_tame() {
        let v = vec![10.0, 12.0, 9.0, 11.0];
        let (verdict, _) = judge(&[5.0, 5.0, 5.0], 10.0, 0.0, None, false, "grass");
        assert_eq!(verdict, Verdict::Tame);
        assert!(cv(&v) > 0.0);
    }
}
