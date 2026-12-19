//! Draws a recorded day with the path-traced iso renderer: paints the soils, grows one model per
//! plant look, sets the land down chunk by chunk and lets the picture settle.

use std::time::Instant;

use we_iso::{Camera, Engine, Frame, Grown as Model, Soil, Water};
use we_world::life::plants::Layer;

use crate::look::{self, SOIL_RECIPES, TURF_DRYNESS};
use crate::world::Grown;

/// How to look at the land.
#[derive(Clone, Copy, Debug)]
pub struct Shot {
    pub width: u32,
    pub height: u32,
    /// Local sun time.
    pub hour: f64,
    /// One of the renderer's eight headings.
    pub heading: i32,
    pub zoom: f32,
    /// Most frames to spend settling one picture.
    pub frames: u32,
}

/// Texels per side of each painted soil.
const SOIL_TEXELS: u32 = 512;

/// The renderer with this day's land, plants and soils set down.
pub struct Scene {
    pub engine: Engine,
    pub frame: Frame,
}

fn timed<T>(what: &str, start: Instant, r: T) -> T {
    eprintln!("{what} at {:.1} s", start.elapsed().as_secs_f32());
    r
}

/// Open the renderer (into `window`, or off screen when null) and set down this day.
///
/// # Safety
/// `window`, when not null, must be a live CAMetalLayer that outlives the returned scene.
pub unsafe fn open(
    grown: &Grown,
    shot: &Shot,
    window: *mut std::ffi::c_void,
) -> Result<Scene, String> {
    let start = Instant::now();
    let err = |e: we_iso::Error| e.to_string();
    let mut engine = unsafe { Engine::new(window, shot.width, shot.height) }.map_err(err)?;
    eprintln!(
        "renderer on {} (hardware rays {})",
        engine.device, engine.hardware_rays
    );

    let soils = SOIL_RECIPES
        .iter()
        .map(|(preset, earth)| Soil::paint(preset, *earth, SOIL_TEXELS))
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    engine.world(&soils, &Water::default()).map_err(err)?;
    timed("soils painted", start, ());

    let mut view = look::build(&grown.scene, &grown.day, grown.hash);
    let mut models = Vec::new();
    let mut look_species = Vec::new();
    for &l in &view.looks {
        let name = look::treegen_species(l.kind).expect("looks only for kinds with a model");
        let model = Model::plant(name, &look::recipe(l)).map_err(err)?;
        let small = l.kind.traits().layer != Layer::Canopy;
        look_species.push(engine.species(name, &model, false, small).map_err(err)?);
        models.push(model);
    }
    let mut turf_species = Vec::new();
    for &t in &view.turfs {
        let model = Model::turf("meadow", t as f64, TURF_DRYNESS[t as usize]).map_err(err)?;
        turf_species.push(engine.species("turf", &model, true, true).map_err(err)?);
        models.push(model);
    }
    for &s in look_species.iter().chain(&turf_species) {
        while !engine.species_ready(s).map_err(err)? {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    timed(
        &format!(
            "{} plant looks + {} turfs grown",
            view.looks.len(),
            view.turfs.len()
        ),
        start,
        (),
    );
    drop(models);

    view.plant(&look_species, &turf_species);
    let plants: usize = view.chunks.iter().map(|c| c.plants.len()).sum();
    engine
        .show(view.origin.0, view.origin.1, &view.chunks)
        .map_err(err)?;
    timed(
        &format!("{plants} plants in {} chunks set down", view.chunks.len()),
        start,
        (),
    );

    let (sun_elevation, sun_azimuth) =
        look::sun(grown.scene.latitude as f64, grown.day.day, shot.hour);
    eprintln!(
        "day {}, {:.1} h: sun {:.1} deg up, azimuth {:.1} deg",
        grown.day.day,
        shot.hour,
        sun_elevation.to_degrees(),
        sun_azimuth.to_degrees()
    );
    let camera = Camera {
        target: view.centre,
        heading: shot.heading.rem_euclid(we_iso::HEADINGS as i32),
        // The whole land fills the frame at zoom 1.
        view_height: (view.span * 0.8 / shot.zoom.max(0.1) as f64) as f32,
    };
    let camera = engine.snap(&camera);
    Ok(Scene {
        engine,
        frame: Frame {
            camera,
            time: 0.0,
            sun_elevation,
            sun_azimuth,
        },
    })
}

/// Render until the picture settles (or `shot.frames` run out) and return it as RGBA rows,
/// reporting frame times.
pub fn still(grown: &Grown, shot: &Shot) -> Result<Vec<u8>, String> {
    // SAFETY: off screen, no window.
    let mut s = unsafe { open(grown, shot, std::ptr::null_mut()) }?;
    let start = Instant::now();
    let mut gpu = Vec::new();
    let mut frames = 0;
    while frames < shot.frames.max(1) {
        s.frame.time = frames as f64 / 60.0;
        let done = s.engine.render(&s.frame).map_err(|e| e.to_string())?;
        frames += 1;
        gpu.push(s.engine.stats().gpu_ms);
        if done {
            break;
        }
    }
    let rgba = s
        .engine
        .pixels(shot.width, shot.height)
        .map_err(|e| e.to_string())?;
    let wall = start.elapsed().as_secs_f32() * 1000.0 / frames as f32;
    gpu.sort_by(f32::total_cmp);
    eprintln!(
        "{frames} frames, {wall:.1} ms each on the clock; gpu median {:.1} ms, worst {:.1} ms",
        gpu[gpu.len() / 2],
        gpu[gpu.len() - 1]
    );
    Ok(rgba)
}
