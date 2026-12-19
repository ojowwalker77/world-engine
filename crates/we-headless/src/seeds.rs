//! Seed survey: grow many worlds from different seeds with the same inputs, measure each one
//! from what the sim made, and rank them.
//!
//!   we-headless --rift-floor --land 136 --seeds 1..200 --years 3 --survey DIR
//!
//! Every number comes from the land, water, soil, plants and animals the sim produced; nothing
//! is placed or guessed. The numbers fall under six headings:
//!
//! - **lie of the land**: height range, how varied the slopes are, how many kinds of rock show;
//! - **life**: how evenly plant kinds share the cover, how many soil kinds, how many animal
//!   species came onto the land;
//! - **landmarks**: separate lakes, the biggest lake, spring groups, islands, the tallest drop
//!   over a short distance, marsh;
//! - **hardship**: how much drinkable water shrinks in the dry season, drought days, burned
//!   ground, animals that died of anything but old age;
//! - **places to camp**: flat dry ground near water that lasts all year, how many separate
//!   such places, kinds of useful stone and earth, grass standing per hectare;
//! - **variety to find**: how many kinds of place (rock, soil, water, main plant) the land has,
//!   kinds of useful stone, separate landmarks.
//!
//! Each number is ranked against the whole batch (0 = lowest seed, 100 = highest), a heading's
//! score is the mean of its ranks, and the total is the mean of the six. So a score says how a
//! seed stands among the seeds tried, not how good it is in itself.
//!
//! Writes `survey.md` (the top five, then every seed), `survey.json` (every number) and, for the
//! top five, the usual maps into `DIR/seed-N/`.

use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write as _;

use we_core::prelude::*;
use we_world::land::rock::deposit;
use we_world::land::water::kind;
use we_world::land::{Land, flag};
use we_world::life::animals;
use we_world::life::plants::{self, FULL, Plants};
use we_world::life::tally::What;
use we_world::weather::Weather;

use crate::map;
use crate::report::{self, Report};

/// One measured number.
#[derive(Clone, Copy)]
pub struct Measure {
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
}

/// A heading and the numbers under it.
pub struct Heading {
    pub key: &'static str,
    pub name: &'static str,
    pub measures: &'static [Measure],
}

const fn m(key: &'static str, label: &'static str, unit: &'static str) -> Measure {
    Measure { key, label, unit }
}

pub const HEADINGS: [Heading; 6] = [
    Heading {
        key: "land",
        name: "lie of the land",
        measures: &[
            m("relief_m", "height range", "m"),
            m("slope_sd", "slope variety (sd of slope)", "%"),
            m("rocks", "rock kinds at the surface (effective)", ""),
        ],
    },
    Heading {
        key: "life",
        name: "life",
        measures: &[
            m("plants", "plant kinds sharing the cover (effective)", ""),
            m("soils", "soil kinds (effective)", ""),
            m("species", "animal species that came onto the land", ""),
        ],
    },
    Heading {
        key: "landmarks",
        name: "landmarks",
        measures: &[
            m("lakes", "separate lakes and ponds (0.1 ha or more)", ""),
            m("lake_ha", "biggest lake", "ha"),
            m("springs", "spring groups", ""),
            m("islands_ha", "islands", "ha"),
            m("drop_m", "tallest drop within 12 m", "m"),
            m("marsh_ha", "marsh", "ha"),
        ],
    },
    Heading {
        key: "hardship",
        name: "hardship",
        measures: &[
            m(
                "water_swing",
                "drinkable water lost in the dry season",
                "% of wet-season",
            ),
            m("drought_days", "drought days a year", "d"),
            m("burned_ha", "ground burned a year", "ha"),
            m("hard_deaths", "animal deaths a year, not old age", ""),
        ],
    },
    Heading {
        key: "camp",
        name: "places to camp",
        measures: &[
            m(
                "camp_ha",
                "flat dry ground within 150 m of all-year water",
                "ha",
            ),
            m("camp_sites", "separate camp places (0.5 ha or more)", ""),
            m("stones", "kinds of useful stone and earth", ""),
            m("grass_t_ha", "grass standing, yearly mean", "t/ha"),
        ],
    },
    Heading {
        key: "discovery",
        name: "variety to find",
        measures: &[
            m("places", "kinds of place (effective)", ""),
            m("stones", "kinds of useful stone and earth", ""),
            m(
                "features",
                "separate landmarks (lakes, spring groups, islands)",
                "",
            ),
        ],
    },
];

/// One seed's numbers, by measure key.
pub struct Seed {
    pub seed: u64,
    pub values: BTreeMap<&'static str, f64>,
    /// Plain facts for the summary that are not ranked.
    pub notes: Vec<String>,
    pub seconds: f64,
}

/// One seed's place in the batch.
pub struct Ranked<'a> {
    pub seed: &'a Seed,
    pub scores: Vec<f64>,
    pub total: f64,
}

/// Measure a world that has run for some years. `r` is its balance report.
pub fn measure(sim: &Sim<NoGame>, r: &Report) -> Seed {
    let world = sim.world();
    let land = world.resource::<Land>();
    let p = world.resource::<Plants>();
    let n = land.size();
    let cells: Vec<usize> = (0..n * n).filter(|&i| !land.is_sea(i)).collect();
    let cm = land.config.cell_m as f64;
    let cell_ha = cm * cm / 10_000.0;
    let mut v = BTreeMap::new();
    let mut notes = Vec::new();

    // Lie of the land.
    let mut h: Vec<f64> = cells.iter().map(|&i| land.height_m(i)).collect();
    h.sort_by(f64::total_cmp);
    let pct = |s: &[f64], q: f64| s[((s.len() - 1) as f64 * q).round() as usize];
    v.insert("relief_m", pct(&h, 0.98) - pct(&h, 0.02));
    let slopes: Vec<f64> = cells.iter().map(|&i| land.slope(i) * 100.0).collect();
    v.insert("slope_sd", sd(&slopes));
    let rocks = effective(cells.iter().map(|&i| land.rock[i] as usize));
    v.insert("rocks", rocks);

    // Life.
    let last_year = &r.months[r.months.len().saturating_sub(12)..];
    let cover: Vec<f64> = (0..plants::ALL.len())
        .map(|k| last_year.iter().map(|m| m.cover[k]).sum::<f64>() / last_year.len() as f64)
        .collect();
    v.insert("plants", effective_weights(&cover));
    v.insert(
        "soils",
        effective(cells.iter().map(|&i| land.soil.kind[i] as usize)),
    );
    let seen: Vec<&str> = r
        .species
        .iter()
        .copied()
        .filter(|&s| {
            r.tallies.iter().any(|((_, who, what, _), &c)| {
                *who == s && matches!(what, What::Arrived | What::Born) && c > 0
            })
        })
        .collect();
    v.insert("species", seen.len() as f64);

    // Landmarks.
    let w = &land.water;
    let pond = |i: usize| w.is(i, kind::POND) && !land.is_sea(i);
    let lakes: Vec<usize> = groups(n, &pond)
        .into_iter()
        .filter(|&c| c as f64 * cell_ha >= 0.1)
        .collect();
    let lake_ha = lakes.iter().copied().max().unwrap_or(0) as f64 * cell_ha;
    v.insert("lakes", lakes.len() as f64);
    v.insert("lake_ha", lake_ha);
    let springs = groups(n, &|i| w.is(i, kind::SPRING)).len();
    v.insert("springs", springs as f64);
    let islands = islands(n, &|i| w.depth[i] > 0 || land.is_sea(i));
    v.insert("islands_ha", islands as f64 * cell_ha);
    v.insert("drop_m", tallest_drop(land, 3));
    let marsh = cells.iter().filter(|&&i| w.is(i, kind::MARSH)).count();
    v.insert("marsh_ha", marsh as f64 * cell_ha);
    let soda = cells.iter().any(|&i| w.is(i, kind::SODA));
    let salt = cells.iter().any(|&i| w.is(i, kind::SALT));
    if soda {
        notes.push("soda lake".into());
    } else if salt {
        notes.push("salt lake".into());
    }
    if land.flags.iter().any(|&f| f & flag::FAULT != 0) {
        notes.push("fault line".into());
    }

    // Hardship.
    let years = (r.months.len() / 12).max(1) as f64;
    let swing: Vec<f64> = r
        .months
        .chunks(12)
        .map(|y| {
            let hi = y.iter().map(|m| m.water_pct).fold(0.0, f64::max);
            let lo = y.iter().map(|m| m.water_pct).fold(f64::MAX, f64::min);
            if hi > 0.0 {
                (hi - lo) / hi * 100.0
            } else {
                100.0
            }
        })
        .collect();
    v.insert("water_swing", mean(&swing));
    let drought: u32 = r.months.iter().map(|m| m.drought_days).sum();
    v.insert("drought_days", drought as f64 / years);
    let burned: f64 = r.months.iter().map(|m| m.burned_ha).sum();
    v.insert("burned_ha", burned / years);
    let hard: u32 = r
        .tallies
        .iter()
        .filter(|((_, _, what, cause), _)| *what == What::Died && *cause != "old age")
        .map(|(_, &c)| c)
        .sum();
    v.insert("hard_deaths", hard as f64 / years);
    let driest = r
        .months
        .iter()
        .map(|m| m.water_pct)
        .fold(f64::MAX, f64::min);
    if driest <= 0.0 {
        notes.push("no drinkable water in some month".into());
    }

    // Places to camp: flat, never under water, not marsh or crust, near water every month.
    let all_year = |i: usize| (0..12).all(|m| animals::drinkable(land, i, m));
    let near = distance_cells(n, &all_year);
    let reach = (150.0 / cm).round() as u32;
    let camp = |i: usize| {
        !land.is_sea(i)
            && land.slope(i) < 0.05
            && w.level[i].iter().all(|&l| l == 0)
            && !w.is(i, kind::MARSH | kind::SALT)
            && near[i] <= reach
    };
    let camp_cells = cells.iter().filter(|&&i| camp(i)).count();
    v.insert("camp_ha", camp_cells as f64 * cell_ha);
    let sites = groups(n, &camp)
        .into_iter()
        .filter(|&c| c as f64 * cell_ha >= 0.5)
        .count();
    v.insert("camp_sites", sites as f64);
    let stones: Vec<&str> = deposit::ALL
        .iter()
        .filter(|(bit, _)| cells.iter().any(|&i| land.deposits[i] & bit != 0))
        .map(|(_, name)| *name)
        .collect();
    v.insert("stones", stones.len() as f64);
    if !stones.is_empty() {
        notes.push(format!("stone and earth: {}", stones.join(", ")));
    }
    let land_ha = cells.len() as f64 * cell_ha;
    let grass = last_year.iter().map(|m| m.grass_t).sum::<f64>() / last_year.len() as f64;
    v.insert("grass_t_ha", grass / land_ha);

    // Variety to find: kinds of place by rock, soil, water and the plant that covers most.
    let place = |i: usize| {
        let water = if w.is(i, kind::SALT) {
            1
        } else if w.is(i, kind::POND) {
            2
        } else if w.is(i, kind::MARSH) {
            3
        } else if w.is(i, kind::STREAM) {
            4
        } else if w.is(i, kind::SPRING) {
            5
        } else {
            0
        };
        let top = plants::ALL
            .iter()
            .enumerate()
            .max_by_key(|(_, k)| p.get(**k, i))
            .filter(|(_, k)| p.get(**k, i) as u32 * 10 >= FULL as u32)
            .map_or(0, |(j, _)| j + 1);
        ((land.rock[i] as usize * 16 + land.soil.kind[i] as usize) * 8 + water) * 16 + top
    };
    v.insert("places", effective(cells.iter().map(|&i| place(i))));
    v.insert(
        "features",
        (lakes.len() + springs) as f64 + (islands > 0) as u8 as f64,
    );

    notes.push(format!(
        "{} of {} animal species seen",
        seen.len(),
        r.species.len()
    ));
    Seed {
        seed: r.seed,
        values: v,
        notes,
        seconds: r.seconds,
    }
}

/// Rank every seed against the batch, best total first.
pub fn rank(seeds: &[Seed]) -> Vec<Ranked<'_>> {
    let mut out: Vec<Ranked> = seeds
        .iter()
        .map(|s| {
            let scores: Vec<f64> = HEADINGS
                .iter()
                .map(|h| {
                    mean(
                        &h.measures
                            .iter()
                            .map(|m| percentile(seeds, m.key, s.values[m.key]))
                            .collect::<Vec<_>>(),
                    )
                })
                .collect();
            let total = mean(&scores);
            Ranked {
                seed: s,
                scores,
                total,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.total
            .total_cmp(&a.total)
            .then(a.seed.seed.cmp(&b.seed.seed))
    });
    out
}

/// Where `x` stands among the batch's values of `key`: 0 lowest, 100 highest, ties share.
fn percentile(seeds: &[Seed], key: &str, x: f64) -> f64 {
    if seeds.len() < 2 {
        return 50.0;
    }
    let below = seeds.iter().filter(|s| s.values[key] < x).count() as f64;
    let same = seeds.iter().filter(|s| s.values[key] == x).count() as f64;
    (below + (same - 1.0) / 2.0) / (seeds.len() - 1) as f64 * 100.0
}

/// Write the survey into `dir`. `maps` gives the top seeds' worlds for their maps.
pub fn write(
    dir: &str,
    ranked: &[Ranked],
    setup: &str,
    maps: &[(u64, Maps)],
) -> std::io::Result<()> {
    let dir = std::path::Path::new(dir);
    std::fs::create_dir_all(dir)?;
    let mut md = String::new();
    let _ = writeln!(md, "# Seed survey\n\n{setup}\n");
    let _ = writeln!(
        md,
        "Each number is ranked against the {} seeds tried (0 lowest, 100 highest); a heading's score is the mean of its ranks, the total the mean of the six headings. Every number comes from what the sim grew.\n",
        ranked.len()
    );
    let _ = writeln!(md, "## Top five\n");
    for (place, r) in ranked.iter().take(5).enumerate() {
        let _ = writeln!(
            md,
            "### {}. Seed {} (total {:.0})\n",
            place + 1,
            r.seed.seed,
            r.total
        );
        for (h, score) in HEADINGS.iter().zip(&r.scores) {
            let nums: Vec<String> = h
                .measures
                .iter()
                .map(|m| {
                    format!(
                        "{} {}{}",
                        m.label,
                        fmt(r.seed.values[m.key]),
                        if m.unit.is_empty() {
                            String::new()
                        } else {
                            format!(" {}", m.unit)
                        }
                    )
                })
                .collect();
            let _ = writeln!(md, "- {} {:.0}: {}", h.name, score, nums.join("; "));
        }
        if !r.seed.notes.is_empty() {
            let _ = writeln!(md, "- also: {}", r.seed.notes.join("; "));
        }
        let _ = writeln!(md, "- strongest: {}\n", strongest(r));
    }
    let _ = writeln!(md, "## Every seed\n");
    let _ = write!(md, "| seed | total |");
    for h in &HEADINGS {
        let _ = write!(md, " {} |", h.name);
    }
    let _ = write!(md, "\n|---|---|");
    for _ in &HEADINGS {
        let _ = write!(md, "---|");
    }
    md.push('\n');
    for r in ranked {
        let _ = write!(md, "| {} | {:.0} |", r.seed.seed, r.total);
        for s in &r.scores {
            let _ = write!(md, " {s:.0} |");
        }
        md.push('\n');
    }
    std::fs::write(dir.join("survey.md"), md)?;

    let json = serde_json::json!({
        "setup": setup,
        "headings": HEADINGS.iter().map(|h| serde_json::json!({
            "key": h.key,
            "name": h.name,
            "measures": h.measures.iter().map(|m| serde_json::json!({
                "key": m.key, "label": m.label, "unit": m.unit,
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "seeds": ranked.iter().map(|r| serde_json::json!({
            "seed": r.seed.seed,
            "total": r.total,
            "scores": HEADINGS.iter().zip(&r.scores).map(|(h, s)| (h.key, *s)).collect::<BTreeMap<_, _>>(),
            "values": r.seed.values,
            "notes": r.seed.notes,
            "seconds": r.seed.seconds,
        })).collect::<Vec<_>>(),
    });
    std::fs::write(
        dir.join("survey.json"),
        serde_json::to_string_pretty(&json).map_err(std::io::Error::other)?,
    )?;

    for (seed, pngs) in maps {
        let sub = dir.join(format!("seed-{seed}"));
        std::fs::create_dir_all(&sub)?;
        for (name, png) in pngs {
            std::fs::write(sub.join(name), png)?;
        }
    }
    Ok(())
}

/// Named PNG maps of one world.
pub type Maps = Vec<(&'static str, Vec<u8>)>;

/// The maps of a world, for a look at a top seed.
pub fn maps(sim: &Sim<NoGame>) -> Maps {
    let world = sim.world();
    let land = world.resource::<Land>();
    let p = world.resource::<Plants>();
    let burn = world.get_resource::<Weather>().map(|w| &w.burn[..]);
    vec![
        ("relief.png", map::relief(land)),
        ("rock.png", map::rock(land)),
        ("water.png", map::water(land)),
        ("water-dry-season.png", map::water_month(land, 1)),
        ("soil-kinds.png", map::soil_kinds(land)),
        ("plants.png", map::plants(land, p, burn)),
    ]
}

/// The headings a seed ranks highest on, in words.
fn strongest(r: &Ranked) -> String {
    let mut by: Vec<(f64, &str)> = HEADINGS
        .iter()
        .zip(&r.scores)
        .map(|(h, &s)| (s, h.name))
        .collect();
    by.sort_by(|a, b| b.0.total_cmp(&a.0));
    by.iter()
        .take(2)
        .map(|(s, n)| format!("{n} ({s:.0})"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn fmt(x: f64) -> String {
    if x.abs() >= 100.0 || x == x.round() {
        format!("{x:.0}")
    } else if x.abs() >= 10.0 {
        format!("{x:.1}")
    } else {
        format!("{x:.2}")
    }
}

fn mean(v: &[f64]) -> f64 {
    if v.is_empty() {
        0.0
    } else {
        v.iter().sum::<f64>() / v.len() as f64
    }
}

fn sd(v: &[f64]) -> f64 {
    let m = mean(v);
    (v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / v.len().max(1) as f64).sqrt()
}

/// The effective number of kinds (exp of Shannon entropy): 1 when one kind fills everything,
/// k when k kinds share evenly.
fn effective(items: impl Iterator<Item = usize>) -> f64 {
    let mut counts: BTreeMap<usize, f64> = BTreeMap::new();
    for i in items {
        *counts.entry(i).or_default() += 1.0;
    }
    effective_weights(&counts.into_values().collect::<Vec<_>>())
}

fn effective_weights(w: &[f64]) -> f64 {
    let total: f64 = w.iter().filter(|&&x| x > 0.0).sum();
    if total <= 0.0 {
        return 0.0;
    }
    let h: f64 = w
        .iter()
        .filter(|&&x| x > 0.0)
        .map(|&x| {
            let p = x / total;
            -p * p.ln()
        })
        .sum();
    h.exp()
}

fn n4(n: usize, i: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (i % n, i / n);
    [
        (x > 0).then(|| i - 1),
        (x + 1 < n).then(|| i + 1),
        (y > 0).then(|| i - n),
        (y + 1 < n).then(|| i + n),
    ]
    .into_iter()
    .flatten()
}

/// Sizes in cells of the connected groups of cells where `is` holds.
fn groups(n: usize, is: &dyn Fn(usize) -> bool) -> Vec<usize> {
    let mut seen = vec![false; n * n];
    let mut out = Vec::new();
    for start in 0..n * n {
        if seen[start] || !is(start) {
            continue;
        }
        seen[start] = true;
        let mut q = VecDeque::from([start]);
        let mut size = 0;
        while let Some(i) = q.pop_front() {
            size += 1;
            for j in n4(n, i) {
                if !seen[j] && is(j) {
                    seen[j] = true;
                    q.push_back(j);
                }
            }
        }
        out.push(size);
    }
    out
}

/// Cells of dry ground that water cuts off from the map's edge.
fn islands(n: usize, wet: &dyn Fn(usize) -> bool) -> usize {
    let mut reached = vec![false; n * n];
    let mut q: VecDeque<usize> = (0..n * n)
        .filter(|&i| {
            let (x, y) = (i % n, i / n);
            (x == 0 || y == 0 || x + 1 == n || y + 1 == n) && !wet(i)
        })
        .collect();
    for &i in &q {
        reached[i] = true;
    }
    while let Some(i) = q.pop_front() {
        for j in n4(n, i) {
            if !reached[j] && !wet(j) {
                reached[j] = true;
                q.push_back(j);
            }
        }
    }
    (0..n * n).filter(|&i| !wet(i) && !reached[i]).count()
}

/// Steps (4-neighbour) from each cell to the nearest cell where `is` holds (u32::MAX: none).
fn distance_cells(n: usize, is: &dyn Fn(usize) -> bool) -> Vec<u32> {
    let mut d = vec![u32::MAX; n * n];
    let mut q = VecDeque::new();
    for (i, di) in d.iter_mut().enumerate() {
        if is(i) {
            *di = 0;
            q.push_back(i);
        }
    }
    while let Some(i) = q.pop_front() {
        for j in n4(n, i) {
            if d[j] == u32::MAX {
                d[j] = d[i] + 1;
                q.push_back(j);
            }
        }
    }
    d
}

/// The tallest fall in height within `r` cells of any land cell, metres: a cliff or scarp
/// shows up here, a long gentle slope does not.
fn tallest_drop(land: &Land, r: usize) -> f64 {
    let n = land.size();
    let mut best = 0i32;
    for y in 0..n {
        for x in 0..n {
            let i = y * n + x;
            if land.is_sea(i) {
                continue;
            }
            for dy in 0..=r {
                for dx in 0..=r {
                    let (nx, ny) = (x + dx, y + dy);
                    if (dx, dy) == (0, 0) || nx >= n || ny >= n {
                        continue;
                    }
                    let j = ny * n + nx;
                    best = best.max((land.elevation[i] - land.elevation[j]).abs());
                }
            }
        }
    }
    best as f64 / 100.0
}

/// Run the seeds and measure them, `jobs` at a time. `make` builds the world for a seed.
pub fn survey(
    seeds: impl Iterator<Item = u64>,
    years: u32,
    land_name: &str,
    make: &(dyn Fn(u64) -> Sim<NoGame> + Sync),
    jobs: usize,
) -> Vec<Seed> {
    let seeds: Vec<u64> = seeds.collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..jobs.max(1) {
            s.spawn(|| {
                loop {
                    let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(&seed) = seeds.get(k) else { break };
                    let mut sim = make(seed);
                    let (r, _, _) = report::run(&mut sim, years, land_name);
                    let m = measure(&sim, &r);
                    eprintln!(
                        "seed {seed:>5}  {:.0}s  ({}/{})",
                        m.seconds,
                        k + 1,
                        seeds.len()
                    );
                    out.lock().unwrap().push(m);
                }
            });
        }
    });
    let mut v = out.into_inner().unwrap();
    v.sort_by_key(|s| s.seed);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_counts_even_kinds() {
        assert!((effective_weights(&[1.0, 1.0, 1.0]) - 3.0).abs() < 1e-9);
        assert!((effective_weights(&[5.0, 0.0]) - 1.0).abs() < 1e-9);
        assert_eq!(effective_weights(&[]), 0.0);
    }

    #[test]
    fn groups_and_islands() {
        // 5 x 5: a ring of water around one dry cell, and a pond of two cells apart.
        let n = 5;
        let wet = |i: usize| matches!(i, 6 | 7 | 8 | 11 | 13 | 16 | 17 | 18);
        assert_eq!(groups(n, &wet), vec![8]);
        assert_eq!(islands(n, &wet), 1);
        let d = distance_cells(n, &|i| i == 0);
        assert_eq!(d[24], 8);
    }

    #[test]
    fn ranks_run_from_lowest_to_highest() {
        let seed = |s: u64, x: f64| Seed {
            seed: s,
            values: HEADINGS
                .iter()
                .flat_map(|h| h.measures.iter().map(move |m| (m.key, x)))
                .collect(),
            notes: vec![],
            seconds: 0.0,
        };
        let batch = [seed(1, 1.0), seed(2, 3.0), seed(3, 2.0)];
        let r = rank(&batch);
        assert_eq!(r[0].seed.seed, 2);
        assert_eq!(r[0].total, 100.0);
        assert_eq!(r[2].total, 0.0);
    }
}
