//! The balance report: run the whole world for some years with nothing watching, keep a
//! month-by-month record of what lives on it and what happens to it, then say plainly where the
//! numbers look wrong.
//!
//! Every plant kind and animal species comes from the traits tables (`plants::ALL`,
//! `animals::ALL_SPECIES`), and every count of arrivals, departures, births and deaths from the
//! events' [`Tally`], so new kinds and species show up here with no change.
//!
//! Writes into a folder:
//! - `index.html`: charts and the warnings, one page, nothing to install;
//! - `report.md`: the same in plain text;
//! - `data.json`: every monthly number, for other tools;
//! - `plants-start.png`, `plants-end.png`: the cover map on the first and last day.
//!
//! Movement is measured the way GPS collars measure it: one fix an hour per animal, and the
//! straight line between fixes. Field numbers from collars and watching are listed beside it
//! as yardsticks for animals driven by learned brains; they are not checks while plain group
//! rules move the animals.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::time::Instant;

use we_core::prelude::*;
use we_world::land::Land;
use we_world::land::climate::MONTH_NAMES;
use we_world::life::animals::fields::NO_MOUND;
use we_world::life::animals::{self, Animals, fish};
use we_world::life::plants::{self, FULL, Layer, Mouth, Plants};
use we_world::life::tally::What;
use we_world::weather::{Calendar, DAYS_PER_MONTH, DAYS_PER_YEAR, Weather};

use crate::emergence::{self, Finding, Watch};
use crate::health::{self, Check};
use crate::map;

/// One month of the world.
#[derive(Clone, Debug, Default)]
pub struct Month {
    /// Rain over the land, mm.
    pub rain_mm: f64,
    /// Mean of the days' temperatures, °C.
    pub temp_c: f64,
    /// Days of drought.
    pub drought_days: u32,
    /// Ground that caught fire, ha.
    pub burned_ha: f64,
    /// Share of the land's cells with water fit to drink, percent.
    pub water_pct: f64,
    /// Cover of each plant kind on the last day, percent of the land (in `plants::ALL` order).
    pub cover: Vec<f64>,
    /// Woody cover on the last day, percent of the land: on each cell, the ground under trees
    /// or bushes or both (bushes grow under trees as well as between them, so the layers are
    /// not added).
    pub woody_pct: f64,
    /// The same, only on rain-fed ground: no standing or running water, and the water table
    /// deeper than any woody kind that grows wild here can root. Where roots reach groundwater
    /// the rain does not set what grows (Sankaran et al. 2005 left such sites out).
    pub rainfed_woody_pct: f64,
    /// Nutrients given back to the soil (dung, carcasses, ash) and not yet taken up, on the
    /// last day: mean over the land, and the richest cell, g of nitrogen per m².
    pub given_back_g: f64,
    pub given_back_most_g: f64,
    /// Dead wood lying on the land on the last day, kg of dry matter per m²: mean, and the
    /// cell with most.
    pub deadwood_kg_m2: f64,
    pub deadwood_most_kg_m2: f64,
    /// Termite mounds against the ground their colonies forage around them, on the last day:
    /// nutrients given back (g N per m²), grass (kg of dry matter per m²) and its protein (%).
    pub mound: MoundSide,
    pub around_mound: MoundSide,
    /// Ground within 20 m of drinking water against ground over 100 m from any, on the last
    /// day: ground-layer cover (%) and times each bit of ground was stepped on, over about the
    /// last year.
    pub by_water: (f64, f64),
    pub away_from_water: (f64, f64),
    /// Food standing on the last day, tonnes of dry matter: grass, and leaves within reach.
    pub grass_t: f64,
    pub browse_t: f64,
    /// Grass standing on rain-fed ground on the last day, kg of dry matter per m², every kind
    /// weighed whether animals like it or not: what the rain alone grows (field studies of
    /// grass and rain clip and weigh such ground).
    pub rainfed_grass_kg_m2: f64,
    /// Animals of each species on the land, mean over the month's days.
    pub animals: Vec<f64>,
    /// Food the animals on the land ate over the month, tonnes.
    pub eaten_t: f64,
    /// Fish of each kind on the land on the last day, kg (in `fish::ALL_FISH` order).
    pub fish_kg: Vec<f64>,
    /// Water on the land on the last day (any cell with water standing or running), ha.
    pub water_ha: f64,
    /// Weather and herd events, by name.
    pub events: BTreeMap<&'static str, u32>,
}

/// One side of a termite mound comparison, averaged over its cells.
#[derive(Clone, Debug, Default)]
pub struct MoundSide {
    /// Nutrients given back to the soil, g of nitrogen per m².
    pub rich_g: f64,
    /// Grass a grazer would eat, kg of dry matter per m².
    pub grass_kg: f64,
    /// Its crude protein, %.
    pub protein: f64,
    /// Woody cover (trees or bushes over the ground), %.
    pub woody_pct: f64,
    /// Protein in the leaves of bushes and trees within 2 m of the ground, %.
    pub browse_protein: f64,
}

impl MoundSide {
    fn of(p: &Plants, cells: &[usize]) -> Self {
        let n = cells.len().max(1) as f64;
        let mut s = Self::default();
        let (mut protein_kg, mut browse_kg, mut browse_protein_kg) = (0.0, 0.0, 0.0);
        for &i in cells {
            let f = p.food(i, Mouth::Graze, 0.0);
            s.rich_g += p.rich[i] as f64;
            s.grass_kg += f.kg_m2;
            protein_kg += f.kg_m2 * f.protein;
            let b = p.food(i, Mouth::Browse, 2.0);
            browse_kg += b.kg_m2;
            browse_protein_kg += b.kg_m2 * b.protein;
            let tree = p.layer(Layer::Canopy, i) as f64 / FULL as f64;
            let bush = p.layer(Layer::Shrub, i) as f64 / FULL as f64;
            s.woody_pct += (1.0 - (1.0 - tree) * (1.0 - bush)) * 100.0;
        }
        s.protein = protein_kg / s.grass_kg.max(1e-9);
        s.rich_g /= n;
        s.grass_kg /= n;
        s.woody_pct /= n;
        s.browse_protein = browse_protein_kg / browse_kg.max(1e-9);
        s
    }
}

/// A warning about the numbers.
#[derive(Clone, Debug)]
pub struct Warning {
    /// What it is about: a kind, a species, "fire", "water".
    pub about: String,
    pub text: String,
}

/// The whole run.
pub struct Report {
    pub seed: u64,
    pub land: String,
    pub years: u32,
    pub land_ha: f64,
    /// Share of the land that is rain-fed (see [`Month::rainfed_woody_pct`]), percent.
    pub rainfed_pct: f64,
    /// Termite mounds per hectare.
    pub mounds_ha: f64,
    pub latitude: i32,
    /// Mean yearly rain the land's climate gives, mm.
    pub climate_rain: f64,
    pub seconds: f64,
    pub kinds: Vec<&'static str>,
    /// Whether each kind grows wild on this land: its latitude belt, and a climate warm or cool
    /// enough for it somewhere on the map.
    pub wild: Vec<bool>,
    pub species: Vec<&'static str>,
    /// Animals of each species the country around carries over an area the size of the map.
    pub regional: Vec<f64>,
    pub months: Vec<Month>,
    /// Totals by year, species, what happened and why.
    pub tallies: BTreeMap<(u32, &'static str, What, &'static str), u32>,
    pub warnings: Vec<Warning>,
    /// Animals of each species on the land on the last day.
    pub final_animals: Vec<u32>,
    /// For each plant kind animals carry the seed of: its name, the seed in animals' dung on
    /// the last day (mean over the land, as a share of a fully seeded cell), and against it the
    /// seed its own plants spread around them (the same, mean over the land).
    pub seed_carried: Vec<(&'static str, f64, f64)>,
    /// Links taken out of the world for this run (`--cut`), to compare with a whole run.
    pub cut: Vec<String>,
    /// Things nobody wrote: patterns real savannas show, and whether this run made them.
    pub emergence: Vec<Finding>,
    /// How each species moved over the whole run (in `animals::ALL_SPECIES` order).
    pub moves: Vec<Moves>,
}

/// How the animals of one species moved, from hourly fixes.
#[derive(Clone, Debug, Default)]
pub struct Moves {
    /// Straight-line distance between hourly fixes, summed, km.
    pub km: f64,
    /// Animal-hours with a fix before and after.
    pub hours: f64,
    /// Of those, hours it moved at least [`MOVING_M`].
    pub moving_hours: f64,
}

impl Moves {
    /// Km an animal covers in a day.
    pub fn km_day(&self) -> f64 {
        if self.hours > 0.0 {
            self.km / self.hours * 24.0
        } else {
            0.0
        }
    }

    /// Share of hours it moved, percent.
    pub fn moving_pct(&self) -> f64 {
        if self.hours > 0.0 {
            self.moving_hours / self.hours * 100.0
        } else {
            0.0
        }
    }
}

/// An hour's fix counts as moving past this, m: about the error of a collar's fix.
pub const MOVING_M: f64 = 25.0;

/// What real animals do, measured in the field: species, measure, low, high, source.
pub const YARDSTICKS: &[(&str, &str, f64, f64, &str)] = &[
    (
        "elephant",
        "km a day",
        8.7,
        11.2,
        "median daily displacement from hourly GPS fixes, Etosha (Polansky et al. 2013)",
    ),
    (
        "baboon",
        "km a day",
        5.0,
        6.0,
        "troop day range, Mpala, GPS on every member (Strandburg-Peshkin et al. 2017)",
    ),
    (
        "giraffe",
        "% of hours moving",
        20.0,
        22.0,
        "share of time walking, watched (Gitau et al. 2024)",
    ),
];

/// Run `sim` for `years` years and record it. The sim must have land, weather, plants and animals.
pub fn run(sim: &mut Sim<NoGame>, years: u32, land_name: &str) -> (Report, Vec<u8>, Vec<u8>) {
    let started = Instant::now();
    let per_day = sim.world().resource::<Calendar>().ticks_per_day.max(1) as u64;
    let (cells, cell_m2, latitude, climate_rain) = {
        let land = sim.world().resource::<Land>();
        let n = land.size() * land.size();
        let cells: Vec<usize> = (0..n).filter(|&i| !land.is_sea(i)).collect();
        let cm = land.config.cell_m as f64;
        let rain = cells
            .iter()
            .map(|&i| land.climate.rain[i] as f64)
            .sum::<f64>()
            / cells.len().max(1) as f64;
        (cells, cm * cm, land.config.latitude, rain)
    };
    let cell_ha = cell_m2 / 10_000.0;
    let land_ha = cells.len() as f64 * cell_ha;
    let reach = animals::TRAITS
        .iter()
        .map(|t| t.reach_m)
        .fold(0.0, f64::max);
    let wild = {
        let land = sim.world().resource::<Land>();
        plants::ALL.iter().map(|k| k.grows_wild_on(land)).collect()
    };
    let rainfed: Vec<usize> = {
        let land = sim.world().resource::<Land>();
        let deepest = plants::ALL
            .iter()
            .filter(|k| k.traits().layer != Layer::Ground && k.grows_wild_on(land))
            .map(|k| k.traits().roots_cm)
            .fold(0.0, f64::max);
        cells
            .iter()
            .copied()
            .filter(|&i| land.water.kind[i] == 0 && land.water.table[i] as f64 > deepest)
            .collect()
    };
    let start_map = plants_map(sim);
    let regional = sim.world().resource::<Animals>().regional.to_vec();
    let fields = sim.world().resource::<Animals>().fields.clone();
    // Ground by drinking water and far from it (water in the driest month counts).
    let (by_water, away_from_water) = {
        let land = sim.world().resource::<Land>();
        let n = land.size();
        let dry_month = (0..12)
            .min_by_key(|&m| {
                cells
                    .iter()
                    .filter(|&&i| animals::drinkable(land, i, m))
                    .count()
            })
            .unwrap_or(0);
        let drink: Vec<bool> = (0..n * n)
            .map(|i| animals::drinkable(land, i, dry_month))
            .collect();
        let cell_m = land.config.cell_m as f64;
        let near = |i: usize, m: f64| {
            let r = (m / cell_m).ceil() as i64;
            let (x, y) = ((i % n) as i64, (i / n) as i64);
            let ys = (y - r).max(0)..=(y + r).min(n as i64 - 1);
            ys.flat_map(|yy| {
                let xs = (x - r).max(0)..=(x + r).min(n as i64 - 1);
                xs.map(move |xx| yy as usize * n + xx as usize)
            })
            .any(|j| drink[j])
        };
        let land_cells: Vec<usize> = cells.iter().copied().filter(|&i| !drink[i]).collect();
        let by: Vec<usize> = land_cells
            .iter()
            .copied()
            .filter(|&i| near(i, 20.0))
            .collect();
        let away: Vec<usize> = land_cells
            .iter()
            .copied()
            .filter(|&i| !near(i, 100.0))
            .collect();
        (by, away)
    };
    let (on_mound, around_mound): (Vec<usize>, Vec<usize>) = cells
        .iter()
        .copied()
        .filter(|&i| fields.home[i] != NO_MOUND)
        .partition(|&i| fields.on_mound(i));

    let mut report = Report {
        seed: sim.seed(),
        land: land_name.to_string(),
        years,
        land_ha,
        rainfed_pct: rainfed.len() as f64 / cells.len().max(1) as f64 * 100.0,
        mounds_ha: fields.mounds.len() as f64 / land_ha.max(1e-9),
        latitude,
        climate_rain,
        seconds: 0.0,
        kinds: plants::ALL.iter().map(|k| k.traits().name).collect(),
        wild,
        species: animals::ALL_SPECIES.iter().map(|s| s.name()).collect(),
        regional,
        months: Vec::new(),
        tallies: BTreeMap::new(),
        warnings: Vec::new(),
        final_animals: Vec::new(),
        cut: Vec::new(),
        seed_carried: Vec::new(),
        emergence: Vec::new(),
        moves: Vec::new(),
    };
    let mut watch = {
        let world = sim.world();
        Watch::new(
            world.resource::<Land>(),
            world.resource::<Plants>(),
            &cells,
            &rainfed,
            &on_mound,
            &around_mound,
        )
    };

    let mut month = Month::default();
    let mut animal_days = [0.0; animals::SPECIES];
    let mut moves = vec![Moves::default(); animals::SPECIES];
    let mut fixes: HashMap<u32, (f32, f32)> = HashMap::new();
    for day in 0..years * DAYS_PER_YEAR {
        for _ in 0..per_day {
            sim.run(1);
            let a = sim.world().resource::<Animals>();
            watch.hour(a);
            let mut now = HashMap::with_capacity(a.list.len());
            for x in &a.list {
                let m = &mut moves[x.species as usize];
                if let Some(&(px, py)) = fixes.get(&x.id) {
                    let d = (((x.x - px) as f64).powi(2) + ((x.y - py) as f64).powi(2)).sqrt();
                    m.km += d / 1000.0;
                    m.hours += 1.0;
                    if d >= MOVING_M {
                        m.moving_hours += 1.0;
                    }
                }
                now.insert(x.id, (x.x, x.y));
            }
            fixes = now;
        }
        let world = sim.world();
        let w = world.resource::<Weather>();
        let h = world.resource::<Animals>();
        watch.day(w, h, w.month as usize % 12);
        month.rain_mm += w.rain as f64 / 10.0;
        month.temp_c += w.temperature as f64 / 10.0 / DAYS_PER_MONTH as f64;
        month.drought_days += w.drought as u32;
        month.burned_ha += cells.iter().filter(|&&i| w.burn[i] == 1).count() as f64 * cell_ha;
        for e in &w.events {
            *month.events.entry(e.key()).or_default() += 1;
        }
        for e in &h.events {
            *month.events.entry(e.key()).or_default() += 1;
            if let Some(t) = e.tally() {
                *report
                    .tallies
                    .entry((day / DAYS_PER_YEAR, t.who, t.what, t.cause))
                    .or_default() += t.n;
            }
        }
        for s in animals::ALL_SPECIES {
            let n = h.animals(s) as f64;
            animal_days[s as usize] += n;
            // Plants only: what meat-eaters take is not grazing.
            let t = s.traits();
            month.eaten_t += n * t.kg * t.eats_share * t.plant_share() / 1000.0;
        }

        if (day + 1) % DAYS_PER_MONTH == 0 {
            let land = world.resource::<Land>();
            let p = world.resource::<Plants>();
            let m = w.month as usize % 12;
            month.water_pct = cells
                .iter()
                .filter(|&&i| animals::drinkable(land, i, m))
                .count() as f64
                / cells.len().max(1) as f64
                * 100.0;
            month.cover = plants::ALL
                .iter()
                .map(|&k| {
                    cells.iter().map(|&i| p.get(k, i) as f64).sum::<f64>()
                        / (cells.len().max(1) as f64 * FULL as f64)
                        * 100.0
                })
                .collect();
            let woody = |cells: &[usize]| {
                cells
                    .iter()
                    .map(|&i| {
                        let tree = p.layer(Layer::Canopy, i) as f64 / FULL as f64;
                        let bush = p.layer(Layer::Shrub, i) as f64 / FULL as f64;
                        1.0 - (1.0 - tree) * (1.0 - bush)
                    })
                    .sum::<f64>()
                    / cells.len().max(1) as f64
                    * 100.0
            };
            month.woody_pct = woody(&cells);
            month.rainfed_grass_kg_m2 = rainfed.iter().map(|&i| p.grass_kg_m2(i)).sum::<f64>()
                / rainfed.len().max(1) as f64;
            month.rainfed_woody_pct = woody(&rainfed);
            month.given_back_g =
                cells.iter().map(|&i| p.rich[i] as f64).sum::<f64>() / cells.len().max(1) as f64;
            month.given_back_most_g = cells.iter().map(|&i| p.rich[i] as f64).fold(0.0, f64::max);
            month.deadwood_kg_m2 =
                cells.iter().map(|&i| p.wood[i] as f64).sum::<f64>() / cells.len().max(1) as f64;
            month.deadwood_most_kg_m2 = cells.iter().map(|&i| p.wood[i] as f64).fold(0.0, f64::max);
            let ground = |cells: &[usize]| {
                let n = cells.len().max(1) as f64;
                (
                    cells
                        .iter()
                        .map(|&i| p.layer(Layer::Ground, i) as f64)
                        .sum::<f64>()
                        / n
                        / FULL as f64
                        * 100.0,
                    cells.iter().map(|&i| p.trodden[i] as f64).sum::<f64>() / n
                        * plants::TRODDEN_FADES_PER_YEAR,
                )
            };
            month.by_water = ground(&by_water);
            month.away_from_water = ground(&away_from_water);
            month.mound = MoundSide::of(p, &on_mound);
            month.around_mound = MoundSide::of(p, &around_mound);
            for &i in &cells {
                let (g, b) = animals::forage_kg_m2(p, i, reach);
                month.grass_t += g * cell_m2 / 1000.0;
                month.browse_t += b * cell_m2 / 1000.0;
            }
            let f = &world.resource::<Animals>().fields;
            month.fish_kg = fish::ALL_FISH
                .iter()
                .map(|&k| f.kind_kg(k, cell_m2 as f32) as f64)
                .collect();
            month.water_ha = cells
                .iter()
                .filter(|&&i| land.water.level[i][m] > 0)
                .count() as f64
                * cell_ha;
            month.animals = animal_days
                .iter()
                .map(|d| d / DAYS_PER_MONTH as f64)
                .collect();
            animal_days.iter_mut().for_each(|d| *d = 0.0);
            // Dry months: under a third of the month's share of the year's rain.
            let dry = month.rain_mm < climate_rain / 12.0 / 3.0;
            watch.month(p, m, dry);
            if (day + 1) % DAYS_PER_YEAR == 0 {
                watch.year(p);
            }
            report.months.push(std::mem::take(&mut month));
        }
    }
    report.seconds = started.elapsed().as_secs_f64();
    {
        let h = sim.world().resource::<Animals>();
        report.final_animals = animals::ALL_SPECIES.iter().map(|&s| h.animals(s)).collect();
        let p = sim.world().resource::<Plants>();
        let n = cells.len().max(1) as f64;
        report.seed_carried = plants::CARRIED
            .iter()
            .enumerate()
            .map(|(c, &(k, _))| {
                let dung = cells.iter().map(|&i| p.dropped[c][i] as f64).sum::<f64>() / n;
                let own = cells.iter().map(|&i| p.get(k, i) as f64).sum::<f64>() / n / FULL as f64;
                (k.traits().name, dung, own)
            })
            .collect();
    }
    report.warnings = warnings(&report);
    report.moves = moves;
    report.emergence = watch.findings(sim.world().resource::<Plants>());
    let end_map = plants_map(sim);
    (report, start_map, end_map)
}

fn plants_map(sim: &Sim<NoGame>) -> Vec<u8> {
    let world = sim.world();
    let land = world.resource::<Land>();
    let p = world.resource::<Plants>();
    let burn = world.get_resource::<Weather>().map(|w| &w.burn[..]);
    map::plants(land, p, burn)
}

/// Yearly means of a monthly series.
fn yearly(months: &[Month], f: impl Fn(&Month) -> f64) -> Vec<f64> {
    months
        .chunks(12)
        .map(|c| c.iter().map(&f).sum::<f64>() / c.len() as f64)
        .collect()
}

fn mean(v: &[f64]) -> f64 {
    if v.is_empty() {
        0.0
    } else {
        v.iter().sum::<f64>() / v.len() as f64
    }
}

/// Where the numbers look wrong, in plain words.
pub fn warnings(r: &Report) -> Vec<Warning> {
    let mut out = Vec::new();
    let mut warn = |about: &str, text: String| {
        out.push(Warning {
            about: about.to_string(),
            text,
        })
    };
    let years = r.months.len() / 12;
    if years == 0 {
        return out;
    }
    // Compare the last stretch of the run with the one before it.
    let span = (years / 3).clamp(1, 10);

    for (k, _) in plants::ALL.iter().enumerate() {
        let name = r.kinds[k];
        let y = yearly(&r.months, |m| m.cover[k]);
        let max = y.iter().cloned().fold(0.0, f64::max);
        let first = y[0];
        let last = mean(&y[years - span..]);
        let wild = r.wild[k];
        if wild && max < 0.1 {
            warn(
                name,
                format!(
                    "{name} never takes hold: it grows wild here but never covers more than {max:.2}% of the land"
                ),
            );
        } else if first >= 1.0 && last < 0.1 {
            warn(
                name,
                format!(
                    "{name} dies out: {first:.1}% of the land in year 1, {last:.2}% at the end"
                ),
            );
        }
        if max > 70.0 {
            warn(
                name,
                format!(
                    "{name} covers most of the land ({max:.0}% at its peak); nothing else gets room"
                ),
            );
        }
        if years >= 2 * span && last >= 1.0 {
            let before = mean(&y[years - 2 * span..years - span]);
            let ratio = last / before.max(1e-9);
            if !(0.67..=1.5).contains(&ratio) {
                warn(
                    name,
                    format!(
                        "{name} has not settled: {before:.1}% then {last:.1}% over the last {} years ({})",
                        2 * span,
                        if ratio > 1.0 {
                            "still spreading"
                        } else {
                            "still shrinking"
                        }
                    ),
                );
            }
        }
        if years >= 4 && last >= 1.0 {
            let tail = &y[years.saturating_sub(10)..];
            let m = mean(tail);
            let sd =
                (tail.iter().map(|v| (v - m) * (v - m)).sum::<f64>() / tail.len() as f64).sqrt();
            if sd / m > 0.5 {
                warn(
                    name,
                    format!("{name} swings wildly from year to year (cover {m:.1}% ± {sd:.1})"),
                );
            }
        }
    }

    for (s, species) in animals::ALL_SPECIES.iter().enumerate() {
        let name = r.species[s];
        let t = species.traits();
        let y = yearly(&r.months, |m| m.animals[s]);
        let seen: u32 = r
            .tallies
            .iter()
            .filter(|((_, who, what, _), _)| *who == name && *what == What::Arrived)
            .map(|(_, n)| n)
            .sum();
        let born: u32 = sum_tally(r, name, What::Born);
        let present = y.iter().any(|&v| v > 0.0) || seen > 0 || born > 0;
        // Crocodiles and flamingos live only where the land's own water holds their food:
        // where it feeds less than their smallest group, none are expected.
        let needs_water = t.aquatic || t.algae > 0.0;
        if t.belt.holds(r.latitude)
            && !present
            && (!needs_water || r.regional[s] >= t.group.0 as f64)
        {
            warn(
                name,
                format!(
                    "{name} is never seen: it lives here wild but no animal ever came onto the land"
                ),
            );
        }
        let regional = r.regional[s];
        let on_land = mean(&y);
        if present && regional > 0.0 {
            let ratio = on_land / regional;
            if ratio > 3.0 {
                warn(
                    name,
                    format!(
                        "{name} crowds the land: {on_land:.1} on it on average, {ratio:.1} times what the country around carries on ground this size ({regional:.1})"
                    ),
                );
            } else if ratio < 0.2 {
                warn(
                    name,
                    format!(
                        "{name} is scarce: {on_land:.1} on the land on average, a fifth or less of what the country around carries on ground this size ({regional:.1})"
                    ),
                );
            }
        }
        // Kinds the country carries less than one of on ground this size come by now and then;
        // two years without one says nothing.
        if years >= 3
            && present
            && regional >= 0.1
            && mean(&y[..years - 2]) > 0.0
            && y[years - 2..].iter().all(|&v| v == 0.0)
        {
            warn(
                name,
                format!("{name} is gone: none on the land in the last two years"),
            );
        }
        // Most animals here are passing through, so births are not held against deaths on the
        // land; they are held against what mothers of the kind can bear: a litter of the most
        // young every spacing of births for every animal-year on the land (half of them
        // female, so this is twice the most there could be).
        // Under an animal-year on the land, one litter born on a short visit says nothing; and a
        // mother may come in already carrying, so one litter more is allowed.
        let animal_years = on_land * years as f64;
        if born > 0 && animal_years >= 1.0 {
            let most = t.litter.1 as f64 * (animal_years / t.interbirth_years + 1.0);
            if born as f64 > most {
                warn(
                    name,
                    format!(
                        "{name} breeds too fast: {born} born in {animal_years:.1} animal-years on the land, more than mothers could bear ({most:.0})"
                    ),
                );
            }
        }
    }

    // Food: animals eating more than the land grows back.
    let worst = r
        .months
        .iter()
        .enumerate()
        .map(|(i, m)| (m.eaten_t / (m.grass_t + m.browse_t).max(1e-9), i))
        .fold((0.0, 0), |a, b| if b.0 > a.0 { b } else { a });
    if worst.0 > 0.5 {
        warn(
            "food",
            format!(
                "overgrazed: in {} of year {} the animals ate {:.0}% of the food standing on the land",
                MONTH_NAMES[worst.1 % 12],
                worst.1 / 12 + 1,
                worst.0 * 100.0
            ),
        );
    }

    // Fire.
    let burned: Vec<f64> = r
        .months
        .chunks(12)
        .map(|c| c.iter().map(|m| m.burned_ha).sum::<f64>() / r.land_ha * 100.0)
        .collect();
    let fire = mean(&burned);
    let ground: Vec<usize> = plants::ALL
        .iter()
        .enumerate()
        .filter(|(_, k)| k.traits().layer == Layer::Ground)
        .map(|(g, _)| g)
        .collect();
    let grassy = mean(&yearly(&r.months, |m| {
        ground.iter().map(|&g| m.cover[g]).sum()
    })) > 10.0;
    if years >= 5 && fire == 0.0 && grassy {
        warn("fire", format!("no fire in {years} years on grassy land"));
    } else if fire > 60.0 {
        warn(
            "fire",
            format!("fire burns {fire:.0}% of the land in an average year"),
        );
    }

    // Water.
    let dry: Vec<&str> = (0..12)
        .filter(|&m| {
            r.months
                .iter()
                .skip(m)
                .step_by(12)
                .all(|x| x.water_pct == 0.0)
        })
        .map(|m| MONTH_NAMES[m])
        .collect();
    if !dry.is_empty() {
        warn(
            "water",
            format!(
                "no water fit to drink anywhere on the land in {}",
                dry.join(", ")
            ),
        );
    }
    out
}

/// Each species that was on the land, how it moved, and what the field says, if known.
fn movement_rows(r: &Report) -> Vec<(&'static str, &Moves, String)> {
    r.species
        .iter()
        .zip(&r.moves)
        .filter(|(_, m)| m.hours > 0.0)
        .map(|(&name, m)| {
            let field = YARDSTICKS
                .iter()
                .filter(|y| y.0 == name)
                .map(|y| format!("{} to {} {} ({})", y.2, y.3, y.1, y.4))
                .collect::<Vec<_>>()
                .join("; ");
            (name, m, field)
        })
        .collect()
}

fn sum_tally(r: &Report, who: &str, what: What) -> u32 {
    r.tallies
        .iter()
        .filter(|((_, w, t, _), _)| *w == who && *t == what)
        .map(|(_, n)| n)
        .sum()
}

// ---------------------------------------------------------------------------------------------
// Writing it out.

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn json_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// Every monthly number, as JSON.
pub fn json(r: &Report) -> String {
    let mut s = String::new();
    let list = |v: &[&str]| v.iter().map(|x| json_str(x)).collect::<Vec<_>>().join(",");
    let nums = |v: &[f64]| {
        v.iter()
            .map(|x| format!("{:.3}", x))
            .collect::<Vec<_>>()
            .join(",")
    };
    let _ = write!(
        s,
        "{{\"seed\":{},\"land\":{},\"years\":{},\"land_ha\":{:.1},\"latitude\":{},\"seconds\":{:.2},\"kinds\":[{}],\"species\":[{}],\"regional\":[{}],\"months\":[",
        r.seed,
        json_str(&r.land),
        r.years,
        r.land_ha,
        r.latitude,
        r.seconds,
        list(&r.kinds),
        list(&r.species),
        nums(&r.regional)
    );
    for (i, m) in r.months.iter().enumerate() {
        let events = m
            .events
            .iter()
            .map(|(k, v)| format!("{}:{v}", json_str(k)))
            .collect::<Vec<_>>()
            .join(",");
        let _ = write!(
            s,
            "{}{{\"rain_mm\":{:.1},\"temp_c\":{:.2},\"drought_days\":{},\"burned_ha\":{:.2},\"water_pct\":{:.2},\"cover\":[{}],\"grass_t\":{:.2},\"browse_t\":{:.2},\"animals\":[{}],\"eaten_t\":{:.3},\"fish_kg\":[{}],\"water_ha\":{:.3},\"events\":{{{}}}}}",
            if i > 0 { "," } else { "" },
            m.rain_mm,
            m.temp_c,
            m.drought_days,
            m.burned_ha,
            m.water_pct,
            nums(&m.cover),
            m.grass_t,
            m.browse_t,
            nums(&m.animals),
            m.eaten_t,
            nums(&m.fish_kg),
            m.water_ha,
            events
        );
    }
    s.push_str("],\"tallies\":[");
    for (i, ((y, who, what, cause), n)) in r.tallies.iter().enumerate() {
        let _ = write!(
            s,
            "{}{{\"year\":{},\"who\":{},\"what\":{},\"cause\":{},\"n\":{n}}}",
            if i > 0 { "," } else { "" },
            y + 1,
            json_str(who),
            json_str(what.name()),
            json_str(cause)
        );
    }
    s.push_str("],\"warnings\":[");
    for (i, w) in r.warnings.iter().enumerate() {
        let _ = write!(
            s,
            "{}{{\"about\":{},\"text\":{}}}",
            if i > 0 { "," } else { "" },
            json_str(&w.about),
            json_str(&w.text)
        );
    }
    let _ = write!(s, "],\"emergence\":{}", emergence::json(&r.emergence));
    s.push_str("}\n");
    s
}

/// Totals over the run, by species, what and why.
fn totals(r: &Report) -> BTreeMap<(&'static str, What, &'static str), u32> {
    let mut t = BTreeMap::new();
    for ((_, who, what, cause), n) in &r.tallies {
        *t.entry((*who, *what, *cause)).or_default() += n;
    }
    t
}

fn event_totals(r: &Report) -> BTreeMap<&'static str, u32> {
    let mut t = BTreeMap::new();
    for m in &r.months {
        for (k, v) in &m.events {
            *t.entry(*k).or_default() += v;
        }
    }
    t
}

/// The report in plain text.
pub fn markdown(r: &Report) -> String {
    let mut s = String::new();
    let years = r.months.len() / 12;
    let _ = writeln!(s, "# Balance report\n");
    let _ = writeln!(
        s,
        "Seed {}, {} land, {:.0} ha, latitude {}. {} years in {:.1} s ({:.1} years a second).\n",
        r.seed,
        r.land,
        r.land_ha,
        r.latitude,
        years,
        r.seconds,
        years as f64 / r.seconds.max(1e-9)
    );
    if !r.cut.is_empty() {
        let _ = writeln!(s, "Cut: {} (the world without them).\n", r.cut.join(", "));
    }
    let _ = writeln!(s, "## Warnings\n");
    if r.warnings.is_empty() {
        let _ = writeln!(s, "None.");
    }
    for w in &r.warnings {
        let _ = writeln!(s, "- {}", w.text);
    }
    let _ = writeln!(s, "\n## Checks against the real world\n");
    for c in health::checks(r) {
        let _ = writeln!(s, "- {}", check_line(&c));
    }
    s.push_str(&emergence::markdown(&r.emergence));
    let _ = writeln!(
        s,
        "\n## Plants (cover, % of the land: year 1, middle, last year)\n"
    );
    for (k, name) in r.kinds.iter().enumerate() {
        let y = yearly(&r.months, |m| m.cover[k]);
        let _ = writeln!(
            s,
            "- {name}: {:.1}, {:.1}, {:.1}",
            y[0],
            y[years / 2],
            y[years - 1]
        );
    }
    if !r.months.is_empty() {
        // Over the last year, month by month.
        let last = &r.months[r.months.len().saturating_sub(12)..];
        let mean = |f: &dyn Fn(&Month) -> f64| last.iter().map(f).sum::<f64>() / last.len() as f64;
        let _ = writeln!(
            s,
            "\nTermite mounds: {:.2} per ha. On the mounds against the ground their colonies \
             forage, over the last year: nutrients given back {:.2} / {:.2} g N per m², grass \
             {:.3} / {:.3} kg per m², its protein {:.1} / {:.1}%, woody cover {:.0} / {:.0}%, protein in leaves within \
             browsing reach {:.1} / {:.1}%",
            r.mounds_ha,
            mean(&|m| m.mound.rich_g),
            mean(&|m| m.around_mound.rich_g),
            mean(&|m| m.mound.grass_kg),
            mean(&|m| m.around_mound.grass_kg),
            mean(&|m| m.mound.protein),
            mean(&|m| m.around_mound.protein),
            mean(&|m| m.mound.woody_pct),
            mean(&|m| m.around_mound.woody_pct),
            mean(&|m| m.mound.browse_protein),
            mean(&|m| m.around_mound.browse_protein),
        );
    }
    if !r.seed_carried.is_empty() {
        let _ = writeln!(
            s,
            "\nSeed carried by animals, on the last day: seed in dung against the seed the kind's \
             own plants spread around them, share of a fully seeded cell, mean over the land (x \
             1000):"
        );
        for (name, dung, own) in &r.seed_carried {
            let _ = writeln!(s, "- {name}: {:.3} / {:.3}", dung * 1000.0, own * 1000.0);
        }
    }
    if !r.months.is_empty() {
        let last = &r.months[r.months.len().saturating_sub(12)..];
        let mean = |f: &dyn Fn(&Month) -> f64| last.iter().map(f).sum::<f64>() / last.len() as f64;
        let _ = writeln!(
            s,
            "\nHooves by water: within 20 m of drinking water against over 100 m from any, over \
             the last year: ground-layer cover {:.0} / {:.0}%, times each bit of ground was \
             stepped on in a year {:.1} / {:.1}",
            mean(&|m| m.by_water.0),
            mean(&|m| m.away_from_water.0),
            mean(&|m| m.by_water.1),
            mean(&|m| m.away_from_water.1),
        );
    }
    let wood = yearly(&r.months, |m| m.deadwood_kg_m2);
    let most = yearly(&r.months, |m| m.deadwood_most_kg_m2);
    let _ = writeln!(
        s,
        "\nDead wood lying on the land, kg per m² (t/ha is ten times that), mean and the cell \
         with most: {:.2} / {:.1}, {:.2} / {:.1}, {:.2} / {:.1}",
        wood[0],
        most[0],
        wood[years / 2],
        most[years / 2],
        wood[years - 1],
        most[years - 1]
    );
    let back = yearly(&r.months, |m| m.given_back_g);
    let most = yearly(&r.months, |m| m.given_back_most_g);
    let _ = writeln!(
        s,
        "\nNutrients given back to the soil (dung, carcasses, ash), g N per m², mean and richest \
         cell: {:.2} / {:.1}, {:.2} / {:.1}, {:.2} / {:.1}",
        back[0],
        most[0],
        back[years / 2],
        most[years / 2],
        back[years - 1],
        most[years - 1]
    );
    let _ = writeln!(
        s,
        "\n## Animals (on the land, mean; what the country around carries on ground this size)\n"
    );
    for (i, name) in r.species.iter().enumerate() {
        let y = yearly(&r.months, |m| m.animals[i]);
        let _ = writeln!(s, "- {name}: {:.1}; {:.1}", mean(&y), r.regional[i]);
    }
    let _ = writeln!(
        s,
        "\n## Fish (kg on the land: mean, summer high, winter low; kg per ha of water at the high)\n"
    );
    for k in fish::ALL_FISH {
        let kg: Vec<f64> = r.months.iter().map(|m| m.fish_kg[k as usize]).collect();
        if kg.iter().all(|&v| v <= 0.0) {
            continue;
        }
        let (hi, at) = kg
            .iter()
            .enumerate()
            .fold((0.0, 0), |b, (i, &v)| if v > b.0 { (v, i) } else { b });
        let lo = kg.iter().copied().fold(f64::MAX, f64::min);
        let ha = r.months[at].water_ha.max(1e-9);
        let _ = writeln!(
            s,
            "- {}: {:.1}; {hi:.1}; {lo:.1}; {:.1} kg/ha",
            k.name(),
            kg.iter().sum::<f64>() / kg.len().max(1) as f64,
            hi / ha
        );
    }
    let _ = writeln!(
        s,
        "\n## Arrivals, departures, births and deaths (whole run)\n"
    );
    for ((who, what, cause), n) in totals(r) {
        let why = if cause.is_empty() {
            String::new()
        } else {
            format!(" ({cause})")
        };
        let _ = writeln!(s, "- {who} {}{why}: {n}", what.name());
    }
    let _ = writeln!(
        s,
        "\n## Movement (hourly fixes, as collars take them; yardsticks for learned brains, not checks)\n\n| species | km a day | hours moving | field |\n|---|---|---|---|"
    );
    for (name, m, field) in movement_rows(r) {
        let _ = writeln!(
            s,
            "| {name} | {:.1} | {:.0}% | {field} |",
            m.km_day(),
            m.moving_pct(),
        );
    }
    let _ = writeln!(s, "\n## Events (whole run)\n");
    for (k, n) in event_totals(r) {
        let _ = writeln!(s, "- {k}: {n}");
    }
    let fire = r.months.iter().map(|m| m.burned_ha).sum::<f64>() / years as f64;
    let rain = r.months.iter().map(|m| m.rain_mm).sum::<f64>() / years as f64;
    let _ = writeln!(
        s,
        "\n## Weather\n\n- rain {rain:.0} mm a year\n- fire {fire:.1} ha a year ({:.1}% of the land)",
        fire / r.land_ha * 100.0
    );
    s
}

fn check_line(c: &Check) -> String {
    let mark = match (&c.skipped, c.pass(), c.known()) {
        (Some(_), _, _) => "skipped",
        (None, true, Some(_)) => "PASSES (remove from the known list)",
        (None, true, None) => "ok",
        (None, false, Some(_)) => "FAILS (known)",
        (None, false, None) => "FAILS",
    };
    let mut s = format!(
        "{mark}: {}: {} {} (real range {} to {}). Source: {}",
        c.name,
        fmt_num(c.value),
        c.unit,
        fmt_num(c.low),
        fmt_num(c.high),
        c.source
    );
    if let Some(why) = &c.skipped {
        s.push_str(&format!(". Skipped: {why}"));
    }
    if let Some(why) = c.known() {
        s.push_str(&format!(". Known: {why}"));
    }
    s
}

/// Series colours (categorical, fixed order) and the inks.
const SERIES: [&str; 8] = [
    "#257de0", "#f47230", "#00b894", "#f2a600", "#ee7fac", "#008a17", "#6a4ce2", "#ec4647",
];
const MUTED: &str = "#8a8a8a";

/// A rounded scale top and its tick step.
fn nice(max: f64) -> (f64, f64) {
    if max <= 0.0 {
        return (1.0, 0.5);
    }
    let raw = max / 4.0;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0]
        .iter()
        .map(|m| m * mag)
        .find(|&s| s >= raw)
        .unwrap_or(10.0 * mag);
    ((max / step).ceil() * step, step)
}

fn fmt_num(v: f64) -> String {
    if v.abs() >= 100.0 || v == v.round() {
        format!("{v:.0}")
    } else if v.abs() >= 10.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    }
}

/// One series of a chart.
struct Line<'a> {
    name: &'a str,
    color: &'a str,
    values: Vec<f64>,
    dashed: bool,
}

/// A small line chart over the months of the run, as SVG, with a hover readout.
fn chart(title: &str, unit: &str, lines: &[Line]) -> String {
    let (w, h) = (300.0, 150.0);
    let (left, right, top, bottom) = (40.0, 8.0, 8.0, 20.0);
    let n = lines
        .iter()
        .map(|l| l.values.len())
        .max()
        .unwrap_or(0)
        .max(2);
    let max = lines
        .iter()
        .flat_map(|l| l.values.iter().cloned())
        .fold(0.0, f64::max);
    let (top_v, step) = nice(max);
    let x = |i: usize| left + (w - left - right) * i as f64 / (n - 1) as f64;
    let y = |v: f64| top + (h - top - bottom) * (1.0 - v / top_v);
    let mut s = String::new();
    let data = lines
        .iter()
        .map(|l| {
            format!(
                "{{\"name\":{},\"color\":\"{}\",\"v\":[{}]}}",
                json_str(l.name),
                l.color,
                l.values
                    .iter()
                    .map(|v| format!("{v:.3}"))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let _ = write!(
        s,
        "<figure class=\"chart\"><figcaption>{}<span class=\"unit\">{}</span></figcaption>\
         <svg viewBox=\"0 0 {w} {h}\" data-n=\"{n}\" data-left=\"{left}\" data-right=\"{right}\" data-unit=\"{}\" data-lines='{}'>",
        esc(title),
        esc(unit),
        esc(unit),
        data.replace('\'', "&#39;")
    );
    let mut v = 0.0;
    while v <= top_v + 1e-9 {
        let _ = write!(
            s,
            "<line x1=\"{left}\" x2=\"{}\" y1=\"{:.1}\" y2=\"{:.1}\" class=\"grid\"/><text x=\"{}\" y=\"{:.1}\" class=\"tick\" text-anchor=\"end\">{}</text>",
            w - right,
            y(v),
            y(v),
            left - 4.0,
            y(v) + 3.0,
            fmt_num(v)
        );
        v += step;
    }
    let years = n.div_ceil(12);
    let every = years.div_ceil(6).max(1);
    for yr in (0..=years).step_by(every) {
        let i = (yr * 12).min(n - 1);
        let _ = write!(
            s,
            "<text x=\"{:.1}\" y=\"{}\" class=\"tick\" text-anchor=\"middle\">{}</text>",
            x(i),
            h - 6.0,
            if yr == 0 {
                "year 0".to_string()
            } else {
                yr.to_string()
            }
        );
    }
    for l in lines {
        let pts = l
            .values
            .iter()
            .enumerate()
            .map(|(i, &v)| format!("{:.1},{:.1}", x(i), y(v)))
            .collect::<Vec<_>>()
            .join(" ");
        let _ = write!(
            s,
            "<polyline points=\"{pts}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\"{} stroke-linejoin=\"round\"/>",
            l.color,
            if l.dashed { 1.5 } else { 2.0 },
            if l.dashed {
                " stroke-dasharray=\"4 3\""
            } else {
                ""
            }
        );
    }
    let _ = write!(
        s,
        "<line class=\"cross\" y1=\"{top}\" y2=\"{}\" x1=\"0\" x2=\"0\" visibility=\"hidden\"/></svg></figure>",
        h - bottom
    );
    s
}

fn legend(items: &[(&str, &str, bool)]) -> String {
    let mut s = String::from("<p class=\"legend\">");
    for (name, color, dashed) in items {
        let _ = write!(
            s,
            "<span><svg width=\"18\" height=\"8\"><line x1=\"0\" x2=\"18\" y1=\"4\" y2=\"4\" stroke=\"{color}\" stroke-width=\"2\"{}/></svg>{}</span>",
            if *dashed {
                " stroke-dasharray=\"4 3\""
            } else {
                ""
            },
            esc(name)
        );
    }
    s.push_str("</p>");
    s
}

/// The charts page.
pub fn html(r: &Report) -> String {
    let years = r.months.len() / 12;
    let mut s = String::new();
    let _ = write!(
        s,
        r#"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Balance report, seed {seed}</title>
<style>
:root {{ color-scheme: light; --bg:#fbfaf7; --ink:#191919; --ink2:#666; --rule:#e4e1da; --warn:#b5520f; }}
@media (prefers-color-scheme: dark) {{ :root {{ color-scheme: dark; --bg:#191919; --ink:#efefef; --ink2:#9c9c9c; --rule:#333; --warn:#f0a060; }} }}
body {{ margin:0; background:var(--bg); color:var(--ink); font:15px/1.5 -apple-system, system-ui, sans-serif; }}
main {{ max-width:1000px; margin:0 auto; padding:24px 20px 60px; }}
h1 {{ font-size:20px; margin:0 0 4px; }} h2 {{ font-size:16px; margin:32px 0 8px; border-top:1px solid var(--rule); padding-top:16px; }}
p {{ margin:4px 0; }} .meta, .note {{ color:var(--ink2); }}
ul.warn li {{ color:var(--warn); }}
.grid3 {{ display:grid; grid-template-columns:repeat(auto-fill, minmax(300px, 1fr)); gap:12px 20px; }}
figure.chart {{ margin:0; position:relative; }} figcaption {{ font-size:13px; }} .unit {{ color:var(--ink2); margin-left:6px; }}
svg {{ width:100%; height:auto; display:block; overflow:visible; }}
.grid {{ stroke:var(--rule); stroke-width:1; }} .tick {{ fill:var(--ink2); font-size:9px; }}
.cross {{ stroke:var(--ink2); stroke-width:1; }}
.legend {{ font-size:13px; color:var(--ink2); }} .legend span {{ margin-right:16px; white-space:nowrap; }} .legend svg {{ display:inline; width:18px; margin-right:4px; }}
#tip {{ position:fixed; pointer-events:none; background:var(--bg); border:1px solid var(--rule); padding:4px 8px; font-size:12px; display:none; }}
table {{ border-collapse:collapse; font-size:13px; }} td, th {{ padding:2px 12px 2px 0; text-align:left; }} td.n {{ text-align:right; font-variant-numeric:tabular-nums; white-space:nowrap; }} td {{ vertical-align:top; }} td.src {{ color:var(--ink2); font-size:12px; }} tr.fail td:first-child {{ color:var(--warn); font-weight:600; }}
.maps {{ display:flex; gap:16px; flex-wrap:wrap; }} .maps img {{ width:300px; image-rendering:pixelated; }}
</style></head><body><main>
<h1>Balance report</h1>
<p class="meta">Seed {seed}, {land} land of {ha:.0} ha at latitude {lat}. {years} years run in {secs:.1} s ({speed:.1} years a second).{cut}</p>
"#,
        seed = r.seed,
        cut = if r.cut.is_empty() {
            String::new()
        } else {
            format!(" Cut: {} (the world without them).", r.cut.join(", "))
        },
        land = esc(&r.land),
        ha = r.land_ha,
        lat = r.latitude,
        years = years,
        secs = r.seconds,
        speed = years as f64 / r.seconds.max(1e-9)
    );

    s.push_str("<h2>What looks wrong</h2>");
    let checks = health::checks(r);
    let failing: Vec<&Check> = checks.iter().filter(|c| !c.pass()).collect();
    if !failing.is_empty() {
        let names: Vec<&str> = failing.iter().map(|c| c.name).collect();
        let _ = write!(
            s,
            "<p>{} of {} checks against the real world fail: {}. See the table below.</p>",
            failing.len(),
            checks.len(),
            esc(&names.join(", "))
        );
    }
    if r.warnings.is_empty() {
        s.push_str("<p>No plant kind or animal species dies out, takes over or swings wildly.</p>");
    } else {
        s.push_str("<ul class=\"warn\">");
        for w in &r.warnings {
            let _ = write!(s, "<li>{}</li>", esc(&w.text));
        }
        s.push_str("</ul>");
    }

    s.push_str("<h2>Checks against the real world</h2><table><tr><th></th><th>check</th><th>this run</th><th>real range</th><th>source</th></tr>");
    for c in checks {
        let mark = match (&c.skipped, c.pass(), c.known()) {
            (Some(_), _, _) => "skipped",
            (None, true, Some(_)) => "fixed",
            (None, true, None) => "ok",
            (None, false, Some(_)) => "fails (known)",
            (None, false, None) => "FAILS",
        };
        let mut note = esc(c.source);
        if let Some(why) = &c.skipped {
            let _ = write!(
                note,
                "<br><span class=\"note\">Skipped: {}</span>",
                esc(why)
            );
        }
        if let Some(why) = c.known() {
            let _ = write!(note, "<br><span class=\"note\">Known: {}</span>", esc(why));
        }
        let _ = write!(
            s,
            "<tr class=\"{}\"><td>{mark}</td><td>{}</td><td class=\"n\">{} {}</td><td class=\"n\">{} to {}</td><td class=\"src\">{note}</td></tr>",
            if c.pass() { "pass" } else { "fail" },
            esc(&c.what),
            fmt_num(c.value),
            esc(c.unit),
            fmt_num(c.low),
            fmt_num(c.high),
        );
    }
    s.push_str("</table>");
    s.push_str(&emergence::html(&r.emergence, esc));
    s.push_str("<h2>Plants</h2><p class=\"note\">Cover of each kind, percent of the land, at the end of each month.</p><div class=\"grid3\">");
    for (k, kind) in plants::ALL.iter().enumerate() {
        let t = kind.traits();
        let title = format!(
            "{} ({:?}{})",
            t.name,
            t.layer,
            if r.wild[k] { "" } else { ", not wild here" }
        )
        .to_lowercase();
        s.push_str(&chart(
            &title,
            "% of land",
            &[Line {
                name: t.name,
                color: SERIES[0],
                values: r.months.iter().map(|m| m.cover[k]).collect(),
                dashed: false,
            }],
        ));
    }
    s.push_str("</div>");

    s.push_str("<h2>Animals</h2>");
    s.push_str(&legend(&[
        ("on the land, mean over the month", SERIES[1], false),
        (
            "what the country around carries on ground this size",
            MUTED,
            true,
        ),
    ]));
    s.push_str("<div class=\"grid3\">");
    for (i, name) in r.species.iter().enumerate() {
        s.push_str(&chart(
            name,
            "animals",
            &[
                Line {
                    name: "on the land",
                    color: SERIES[1],
                    values: r.months.iter().map(|m| m.animals[i]).collect(),
                    dashed: false,
                },
                Line {
                    name: "country around",
                    color: MUTED,
                    values: vec![r.regional[i]; r.months.len()],
                    dashed: true,
                },
            ],
        ));
    }
    s.push_str("</div>");

    s.push_str("<h2>Movement</h2><p class=\"note\">From one fix an hour per animal, as GPS collars take them. Field numbers are yardsticks for animals moved by learned brains; plain group rules move them for now, so these are not checks.</p><table><tr><th>species</th><th>km a day</th><th>hours moving</th><th>field</th></tr>");
    for (name, m, field) in movement_rows(r) {
        let _ = write!(
            s,
            "<tr><td>{}</td><td class=\"n\">{:.1}</td><td class=\"n\">{:.0}%</td><td>{}</td></tr>",
            esc(name),
            m.km_day(),
            m.moving_pct(),
            esc(&field)
        );
    }
    s.push_str("</table>");
    s.push_str("<h2>Food</h2>");
    s.push_str(&legend(&[
        ("grass standing", SERIES[0], false),
        ("leaves within reach", SERIES[2], false),
        ("eaten over the month", SERIES[1], false),
    ]));
    s.push_str("<div class=\"grid3\">");
    s.push_str(&chart(
        "food on the land and what was eaten",
        "tonnes dry matter",
        &[
            Line {
                name: "grass",
                color: SERIES[0],
                values: r.months.iter().map(|m| m.grass_t).collect(),
                dashed: false,
            },
            Line {
                name: "leaves",
                color: SERIES[2],
                values: r.months.iter().map(|m| m.browse_t).collect(),
                dashed: false,
            },
            Line {
                name: "eaten",
                color: SERIES[1],
                values: r.months.iter().map(|m| m.eaten_t).collect(),
                dashed: false,
            },
        ],
    ));
    s.push_str("</div>");

    s.push_str("<h2>Weather, fire and water</h2><div class=\"grid3\">");
    let one = |title: &str, unit: &str, f: &dyn Fn(&Month) -> f64| {
        chart(
            title,
            unit,
            &[Line {
                name: title,
                color: SERIES[0],
                values: r.months.iter().map(f).collect(),
                dashed: false,
            }],
        )
    };
    s.push_str(&one("rain", "mm a month", &|m| m.rain_mm));
    s.push_str(&one("temperature", "°C, month mean", &|m| m.temp_c));
    s.push_str(&one("drought", "days a month", &|m| m.drought_days as f64));
    s.push_str(&one("burned", "ha a month", &|m| m.burned_ha));
    s.push_str(&one("water fit to drink", "% of cells", &|m| m.water_pct));
    s.push_str("</div>");

    s.push_str("<h2>Arrivals, departures, births and deaths</h2>");
    let t = totals(r);
    if t.is_empty() {
        s.push_str("<p>None.</p>");
    } else {
        s.push_str("<table><tr><th>who</th><th>what</th><th>why</th><th>whole run</th><th>a year</th></tr>");
        for ((who, what, cause), n) in t {
            let _ = write!(
                s,
                "<tr><td>{}</td><td>{}</td><td>{}</td><td class=\"n\">{n}</td><td class=\"n\">{:.1}</td></tr>",
                esc(who),
                what.name(),
                esc(cause),
                n as f64 / years.max(1) as f64
            );
        }
        s.push_str("</table>");
    }
    s.push_str("<h2>Events</h2>");
    let e = event_totals(r);
    if e.is_empty() {
        s.push_str("<p>None.</p>");
    } else {
        s.push_str("<table><tr><th>event</th><th>whole run</th><th>a year</th></tr>");
        for (k, n) in e {
            let _ = write!(
                s,
                "<tr><td>{}</td><td class=\"n\">{n}</td><td class=\"n\">{:.1}</td></tr>",
                esc(k),
                n as f64 / years.max(1) as f64
            );
        }
        s.push_str("</table>");
    }
    s.push_str("<h2>Plant cover, first and last day</h2><div class=\"maps\"><figure><img src=\"plants-start.png\" alt=\"plant cover on the first day\"><figcaption>first day</figcaption></figure><figure><img src=\"plants-end.png\" alt=\"plant cover on the last day\"><figcaption>last day</figcaption></figure></div>");
    s.push_str(r#"<div id="tip"></div>
<script>
const tip = document.getElementById('tip');
const months = ['Jan','Feb','Mar','Apr','May','Jun','Jul','Aug','Sep','Oct','Nov','Dec'];
const fmt = v => Math.abs(v) >= 100 ? v.toFixed(0) : Math.abs(v) >= 10 ? v.toFixed(1) : v.toFixed(2);
for (const svg of document.querySelectorAll('svg[data-lines]')) {
  const lines = JSON.parse(svg.dataset.lines), n = +svg.dataset.n;
  const left = +svg.dataset.left, right = +svg.dataset.right, cross = svg.querySelector('.cross');
  svg.addEventListener('mousemove', ev => {
    const box = svg.getBoundingClientRect(), vb = svg.viewBox.baseVal;
    const px = (ev.clientX - box.left) * vb.width / box.width;
    const i = Math.max(0, Math.min(n - 1, Math.round((px - left) / (vb.width - left - right) * (n - 1))));
    const x = left + (vb.width - left - right) * i / (n - 1);
    cross.setAttribute('x1', x); cross.setAttribute('x2', x); cross.setAttribute('visibility', 'visible');
    tip.textContent = '';
    const head = document.createElement('div');
    head.textContent = months[i % 12] + ', year ' + (Math.floor(i / 12) + 1);
    tip.appendChild(head);
    for (const l of lines) {
      if (i >= l.v.length) continue;
      const row = document.createElement('div');
      row.textContent = l.name + ': ' + fmt(l.v[i]) + ' ' + svg.dataset.unit;
      tip.appendChild(row);
    }
    tip.style.display = 'block';
    tip.style.left = Math.min(ev.clientX + 12, innerWidth - 220) + 'px';
    tip.style.top = (ev.clientY + 12) + 'px';
  });
  svg.addEventListener('mouseleave', () => { tip.style.display = 'none'; cross.setAttribute('visibility', 'hidden'); });
}
</script>
</main></body></html>
"#);
    s
}

/// Write the folder.
pub fn write(dir: &str, r: &Report, start: &[u8], end: &[u8]) -> std::io::Result<()> {
    let d = std::path::Path::new(dir);
    std::fs::create_dir_all(d)?;
    std::fs::write(d.join("index.html"), html(r))?;
    std::fs::write(d.join("report.md"), markdown(r))?;
    std::fs::write(d.join("data.json"), json(r))?;
    std::fs::write(d.join("emergence.json"), emergence::json(&r.emergence))?;
    std::fs::write(d.join("plants-start.png"), start)?;
    std::fs::write(d.join("plants-end.png"), end)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_tops_are_round() {
        assert_eq!(nice(0.0), (1.0, 0.5));
        assert_eq!(nice(7.3).0, 8.0);
        assert_eq!(nice(42.0).0, 60.0);
        assert_eq!(nice(0.9).0, 1.0);
    }
}
