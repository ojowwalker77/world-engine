//! `--sound DIR`: footsteps on grounds found in this world, written as WAV files.
//!
//! Nothing is set by hand. The run lives one more year, and every few days each kind of
//! ground below keeps the cell that shows it best. Whatever this world never grows (no snow
//! in a warm valley, say) is left out. Each ground gets a horse galloping and a person
//! walking, close by, and the gallop again from across a field.

use std::fmt::Write as _;
use std::path::Path;

use we_core::prelude::*;
use we_sound::ground::{Ground, Surface};
use we_sound::step::render;
use we_sound::walker::{HORSE, PERSON, Walker};
use we_sound::{RATE, wav};
use we_world::land::Land;
use we_world::life::plants::Plants;
use we_world::weather::Weather;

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

struct Found {
    score: f64,
    cell: usize,
    day: u32,
    ground: Ground,
}

/// Lives one more year and renders what it found into `dir`. Returns what it wrote.
pub fn write(sim: &mut Sim<NoGame>, dir: &str) -> Result<Vec<String>, String> {
    let mut best: Vec<Option<Found>> = KINDS.iter().map(|_| None).collect();
    let ticks_per_day = 24;
    for day in 0..360 {
        sim.run(ticks_per_day);
        if day % 5 != 0 {
            continue;
        }
        let w = sim.world();
        let land = w
            .get_resource::<Land>()
            .ok_or("--sound needs a land (--land N)")?;
        let weather = w.get_resource::<Weather>();
        let plants = w.get_resource::<Plants>();
        for i in 0..land.rock.len() {
            if land.is_sea(i) {
                continue;
            }
            let g = Ground::at(land, weather, plants, i);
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

    std::fs::create_dir_all(dir).map_err(|e| format!("{dir}: {e}"))?;
    let size = sim.world().get_resource::<Land>().map_or(1, |l| l.size());
    let takes: [(&Walker, &str, f64); 3] = [
        (&HORSE, "gallop", 2.0),
        (&PERSON, "walk", 2.0),
        (&HORSE, "gallop", 40.0),
    ];
    let mut written = Vec::new();
    let mut json = String::from("[\n");
    for (n, (k, f)) in KINDS.iter().zip(&best).enumerate() {
        let Some(f) = f else { continue };
        let s = Surface::of(&f.ground);
        for (seed, (w, gait, m)) in takes.iter().enumerate() {
            let samples = render(
                &s,
                w,
                w.gait(gait).expect("gait"),
                *m,
                4.0,
                11 + seed as u64,
            );
            let name = format!("{}-{}-{}-{}-{}m.wav", n + 1, k.key, w.name, gait, m);
            std::fs::write(Path::new(dir).join(&name), wav::encode(&samples, RATE))
                .map_err(|e| format!("{name}: {e}"))?;
            written.push(name);
        }
        let g = &f.ground;
        let _ = writeln!(
            json,
            "  {{\"ground\": \"{}\", \"cell\": [{}, {}], \"day\": {}, \"rock\": \"{}\", \"soil_cm\": {:.0}, \"sand\": {:.0}, \"clay\": {:.0}, \"humus\": {:.1}, \"wet\": {:.2}, \"snow_mm\": {:.0}, \"temp_c\": {:.1}, \"water_cm\": {:.1}, \"stems\": {:.2}, \
             \"hard\": {:.2}, \"loose\": {:.2}, \"grain_mm\": {:.2}, \"mud\": {:.2}, \"snow\": {:.2}, \"cold\": {:.2}}},",
            k.key,
            f.cell % size,
            f.cell / size,
            f.day,
            g.rock.key(),
            g.soil_cm,
            g.sand,
            g.clay,
            g.humus,
            g.wet,
            g.snow_mm,
            g.temp_c,
            g.water_cm,
            g.stems,
            s.hard,
            s.loose,
            s.grain_mm,
            s.mud,
            s.snow,
            s.cold
        );
    }
    if json.ends_with(",\n") {
        json.truncate(json.len() - 2);
        json.push('\n');
    }
    json.push_str("]\n");
    std::fs::write(Path::new(dir).join("grounds.json"), json)
        .map_err(|e| format!("grounds.json: {e}"))?;
    written.push("grounds.json".into());
    Ok(written)
}
