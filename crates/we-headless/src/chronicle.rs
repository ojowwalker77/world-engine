//! `--chronicle DIR`: live the land for some years and write down what happened in it.

use std::time::Instant;

use we_core::prelude::*;
use we_world::chronicle::Chronicle;
use we_world::land::Land;
use we_world::life::animals::Animals;
use we_world::weather::{Calendar, DAYS_PER_YEAR, Weather};

/// Run `sim` for `years` years, feeding a chronicle once a day, and write it into `dir`.
pub fn run(sim: &mut Sim<NoGame>, years: u32, dir: &str, title: &str) -> std::io::Result<()> {
    let started = Instant::now();
    let per_day = sim.world().resource::<Calendar>().ticks_per_day.max(1) as u64;
    let mut c = Chronicle::new();
    for _ in 0..years * DAYS_PER_YEAR {
        sim.run(per_day);
        let world = sim.world();
        c.day(
            world.resource::<Land>(),
            world.resource::<Weather>(),
            world.get_resource::<Animals>(),
        );
    }
    c.finish();
    std::fs::create_dir_all(dir)?;
    let path = std::path::Path::new(dir);
    std::fs::write(path.join("chronicle.txt"), c.text(title))?;
    std::fs::write(path.join("chronicle.jsonl"), c.json_lines())?;
    println!(
        "chronicle {dir}/chronicle.txt ({} entries, {} stand out, {:.0} s)",
        c.entries.len(),
        c.notable().count(),
        started.elapsed().as_secs_f64()
    );
    Ok(())
}
