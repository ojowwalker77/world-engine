//! `--sound DIR`: the world's sound rules played on what this world actually has, as WAV files,
//! one folder per rule.
//!
//! Nothing is set by hand. The run lives one more year and keeps what shows each rule best:
//! - footstep: for each kind of ground, the cell that shows it best (every few days). Whatever
//!   this world never grows (no snow in a warm valley, say) is left out. A horse galloping and
//!   a person walking close by, and the gallop again from across a field.
//! - stream: the biggest river, a small creek and the steepest running water, each in its
//!   wettest and its driest month (a seasonal river goes silent), and the river from afar.
//! - rain: the day it rained hardest, heard over open water, under trees, in grass and on the
//!   barest ground.
//! - thunder: the first lightning strike of the year, heard from cells about 300 m, 2 km and
//!   8 km away (only those the map is big enough for).

use std::fmt::Write as _;
use std::path::Path;

use we_core::prelude::*;
use we_sound::ground::{Ground, Surface, Valley};
use we_sound::step;
use we_sound::walker::{HORSE, PERSON, Walker};
use we_sound::{RATE, rain, stream, thunder, wav};
use we_world::land::Land;
use we_world::life::plants::Plants;
use we_world::weather::{Weather, WeatherEvent};

/// A kind of ground and how well a cell shows it (None: not at all).
struct Kind {
    key: &'static str,
    score: fn(&Ground, &Surface) -> Option<f64>,
}

fn dry_land(g: &Ground, s: &Surface) -> bool {
    g.water_cm < 1.0 && s.snow < 0.05
}

const KINDS: [Kind; 6] = [
    Kind {
        key: "bare-rock",
        score: |g, s| (dry_land(g, s) && g.soil_cm < 5.0).then_some(s.hard - g.soil_cm / 100.0),
    },
    Kind {
        key: "loose-dry",
        score: |g, s| (dry_land(g, s) && g.soil_cm >= 25.0).then_some(s.loose * (1.0 - s.stems)),
    },
    Kind {
        key: "mud",
        score: |g, s| (dry_land(g, s) && s.mud > 0.2).then_some(s.mud),
    },
    Kind {
        key: "grass",
        score: |g, s| (dry_land(g, s) && s.stems > 0.3).then_some(s.stems * (1.0 - g.wet)),
    },
    Kind {
        key: "snow",
        score: |g, s| (g.water_cm < 1.0 && s.snow > 0.2).then_some(s.snow + s.cold),
    },
    Kind {
        key: "stream",
        score: |g, _| (g.water_cm >= 3.0).then_some(-(g.water_cm - 15.0).abs()),
    },
];

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

struct Found {
    score: f64,
    cell: usize,
    day: u32,
    ground: Ground,
}

/// The hardest rain of the year and, that day, the cells most under water, most under trees,
/// most in grass, and the barest.
struct Downpour {
    day: u32,
    mm_h: f64,
    storm: bool,
    cells: Vec<(&'static str, Option<(usize, Ground)>)>,
}

impl Downpour {
    fn find(land: &Land, valley: &Valley, w: &Weather, plants: Option<&Plants>, mm_h: f64) -> Self {
        let grounds: Vec<(usize, Ground)> = (0..land.rock.len())
            .filter(|&i| !land.is_sea(i))
            .map(|i| (i, Ground::at(land, valley, Some(w), plants, i)))
            .collect();
        let pick = |score: &dyn Fn(&Ground) -> f64| {
            grounds
                .iter()
                .filter(|(_, g)| score(g) > 0.0)
                .max_by(|a, b| score(&a.1).total_cmp(&score(&b.1)))
                .copied()
        };
        let dry = |g: &Ground| g.water_cm < 1.0;
        Downpour {
            day: w.day,
            mm_h,
            storm: w.storm,
            cells: vec![
                ("open-water", pick(&|g| g.water_cm.min(50.0))),
                (
                    "under-trees",
                    pick(&|g| if dry(g) { g.canopy } else { 0.0 }),
                ),
                (
                    "grass",
                    pick(&|g| {
                        if dry(g) && g.canopy < 0.1 {
                            g.stems
                        } else {
                            0.0
                        }
                    }),
                ),
                (
                    "bare-ground",
                    pick(&|g| {
                        if dry(g) {
                            1.0 / (1.0 + g.soil_cm + 100.0 * (g.stems + g.canopy))
                        } else {
                            0.0
                        }
                    }),
                ),
            ],
        }
    }
}

/// Writes files under `dir/<rule>/`, remembering their names.
struct Out<'a> {
    dir: &'a str,
    written: Vec<String>,
}

impl Out<'_> {
    fn put(&mut self, rule: &str, name: String, bytes: Vec<u8>) -> Result<(), String> {
        let d = Path::new(self.dir).join(rule);
        std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
        std::fs::write(d.join(&name), bytes).map_err(|e| format!("{name}: {e}"))?;
        self.written.push(format!("{rule}/{name}"));
        Ok(())
    }

    fn wav(&mut self, rule: &str, name: String, samples: &[f32]) -> Result<(), String> {
        self.put(rule, name, wav::encode(samples, RATE))
    }
}

/// Lives one more year and renders what it found into `dir`. Returns what it wrote.
pub fn write(sim: &mut Sim<NoGame>, dir: &str) -> Result<Vec<String>, String> {
    let mut best: Vec<Option<Found>> = KINDS.iter().map(|_| None).collect();
    let mut wettest: Option<Downpour> = None;
    let mut strike: Option<(usize, u32)> = None;
    let valley = Valley::of(
        sim.world()
            .get_resource::<Land>()
            .ok_or("--sound needs a land (--land N)")?,
    );
    for day in 0..360 {
        sim.run(24);
        let w = sim.world();
        let land = w
            .get_resource::<Land>()
            .ok_or("--sound needs a land (--land N)")?;
        let weather = w.get_resource::<Weather>();
        let plants = w.get_resource::<Plants>();
        if let Some(wx) = weather {
            if strike.is_none() {
                strike = wx.events.iter().find_map(|e| match e {
                    WeatherEvent::LightningStrike { cell } => Some((*cell as usize, wx.day)),
                    _ => None,
                });
            }
            let mm_h = rain::mm_per_hour(wx);
            if mm_h > 0.0 && wettest.as_ref().is_none_or(|d| mm_h > d.mm_h) {
                wettest = Some(Downpour::find(land, &valley, wx, plants, mm_h));
            }
        }
        if day % 5 != 0 {
            continue;
        }
        for i in 0..land.rock.len() {
            if land.is_sea(i) {
                continue;
            }
            let g = Ground::at(land, &valley, weather, plants, i);
            let s = Surface::of(&g);
            for (k, slot) in KINDS.iter().zip(best.iter_mut()) {
                if let Some(score) = (k.score)(&g, &s)
                    && slot.as_ref().is_none_or(|f| score > f.score)
                {
                    let day = weather.map_or(0, |w| w.day);
                    *slot = Some(Found {
                        score,
                        cell: i,
                        day,
                        ground: g,
                    });
                }
            }
        }
    }

    let land = sim
        .world()
        .get_resource::<Land>()
        .ok_or("--sound needs a land")?;
    let size = land.size();
    let n = land.rock.len();
    let at = |i: usize| format!("[{}, {}]", i % size, i / size);
    let mut out = Out {
        dir,
        written: Vec::new(),
    };

    // Footsteps on each kind of ground.
    let takes: [(&Walker, &str, f64); 3] = [
        (&HORSE, "gallop", 2.0),
        (&PERSON, "walk", 2.0),
        (&HORSE, "gallop", 40.0),
    ];
    let mut notes = String::new();
    for (k_n, (k, f)) in KINDS.iter().zip(&best).enumerate() {
        let Some(f) = f else { continue };
        let s = Surface::of(&f.ground);
        for (seed, (w, gait, m)) in takes.iter().enumerate() {
            let samples = step::render(
                &s,
                w,
                w.gait(gait).expect("gait"),
                *m,
                4.0,
                11 + seed as u64,
            );
            out.wav(
                "footstep",
                format!("{}-{}-{}-{}-{}m.wav", k_n + 1, k.key, w.name, gait, m),
                &samples,
            )?;
        }
        let _ = writeln!(
            notes,
            "{} cell {} day {}: {:?}\n  -> {s:?}",
            k.key,
            at(f.cell),
            f.day,
            f.ground
        );
    }
    out.put("footstep", "cells.txt".into(), notes.into_bytes())?;

    // Streams: the biggest river, a small creek, the steepest running water.
    let peak = |i: usize| land.water.flow[i].iter().copied().max().unwrap_or(0);
    let flowing: Vec<usize> = (0..n)
        .filter(|&i| !land.is_sea(i) && peak(i) >= 2)
        .collect();
    let river = flowing
        .iter()
        .copied()
        .max_by_key(|&i| land.water.mean_flow(i));
    let creek = flowing
        .iter()
        .copied()
        .min_by_key(|&i| peak(i).abs_diff(10));
    let rapids = flowing
        .iter()
        .copied()
        .filter(|&i| peak(i) >= 20)
        .max_by(|&a, &b| land.slope(a).total_cmp(&land.slope(b)));
    let mut notes = String::new();
    for (key, cell) in [("river", river), ("creek", creek), ("rapids", rapids)] {
        let Some(i) = cell else { continue };
        let f = &land.water.flow[i];
        let wet_m = (0..12).max_by_key(|&m| f[m]).unwrap_or(0);
        let dry_m = (0..12).min_by_key(|&m| f[m]).unwrap_or(0);
        for (when, m) in [("wettest", wet_m), ("driest", dry_m)] {
            let flow = stream::Flow::at(land, m, i);
            out.wav(
                "stream",
                format!("{key}-{when}-{}-3m.wav", MONTHS[m]),
                &stream::render(&flow, 3.0, 4.0, 21),
            )?;
            let _ = writeln!(
                notes,
                "{key} cell {} {}: {:.0} l/s, slope {:.2}",
                at(i),
                MONTHS[m],
                flow.litres_s,
                flow.slope
            );
        }
        if key == "river" {
            let flow = stream::Flow::at(land, wet_m, i);
            out.wav(
                "stream",
                format!("river-wettest-{}-60m.wav", MONTHS[wet_m]),
                &stream::render(&flow, 60.0, 4.0, 22),
            )?;
        }
    }
    out.put("stream", "cells.txt".into(), notes.into_bytes())?;

    // Rain: the hardest rain of the year, over each kind of cover it fell on.
    if let Some(d) = &wettest {
        let mut notes = format!(
            "day {}, {:.1} mm/h{}\n",
            d.day,
            d.mm_h,
            if d.storm { ", storm" } else { "" }
        );
        for (key, cell) in &d.cells {
            let Some((i, g)) = cell else { continue };
            let t = rain::Targets::of(g);
            out.wav(
                "rain",
                format!("{key}-{:.0}mm-h-2m.wav", d.mm_h),
                &rain::render(&t, d.mm_h, 2.0, 5.0, 31),
            )?;
            let _ = writeln!(notes, "{key} cell {}: {t:?}", at(*i));
        }
        out.put("rain", "cells.txt".into(), notes.into_bytes())?;
    }

    // Thunder: the first strike of the year, from cells about 300 m, 2 km and 8 km away.
    if let Some((cell, day)) = strike {
        let cm = land.config.cell_m as f64;
        let (sx, sy) = ((cell % size) as f64, (cell / size) as f64);
        let dist = |i: usize| ((i % size) as f64 - sx).hypot((i / size) as f64 - sy) * cm;
        let mut notes = format!("strike day {day} at cell {}\n", at(cell));
        for want in [300.0, 2000.0, 8000.0] {
            let Some(i) =
                (0..n).min_by(|&a, &b| (dist(a) - want).abs().total_cmp(&(dist(b) - want).abs()))
            else {
                continue;
            };
            let m = dist(i);
            if (m - want).abs() > want * 0.3 {
                continue; // the map is too small to stand that far off
            }
            out.wav(
                "thunder",
                format!("strike-heard-at-{:.1}km.wav", m / 1000.0),
                &thunder::render(m, m / 343.0 + 14.0, 41),
            )?;
            let _ = writeln!(notes, "heard from cell {}, {m:.0} m", at(i));
        }
        out.put("thunder", "cells.txt".into(), notes.into_bytes())?;
    }
    Ok(out.written)
}
