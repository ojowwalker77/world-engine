//! Draws a recorded day with the path-traced iso renderer: paints the soils, grows one model per
//! plant look, sets the land down chunk by chunk and lets the picture settle.

use std::time::Instant;

use we_iso::{Camera, Engine, Frame, Grown as Model, Soil, Water};
use we_world::life::plants::Layer;

use crate::look::{self, SoilPaint, TURF_DRYNESS};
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

/// A number in 0..1 that repeats every `n` texels, smooth over `cell` texels.
fn noise(x: u32, y: u32, n: u32, cell: u32, seed: u32) -> f32 {
    let h = |i: u32, j: u32| {
        let mut v = (i % (n / cell)).wrapping_mul(0x9e37_79b9)
            ^ (j % (n / cell)).wrapping_mul(0x85eb_ca6b)
            ^ seed.wrapping_mul(0xc2b2_ae35);
        v ^= v >> 15;
        v = v.wrapping_mul(0x2c1b_3c6d);
        v ^= v >> 12;
        (v & 0xffff) as f32 / 65535.0
    };
    let (u, v) = (x as f32 / cell as f32, y as f32 / cell as f32);
    let (i, j) = (u.floor() as u32, v.floor() as u32);
    let (fu, fv) = (u.fract(), v.fract());
    let (su, sv) = (fu * fu * (3.0 - 2.0 * fu), fv * fv * (3.0 - 2.0 * fv));
    let a = h(i, j) + (h(i + 1, j) - h(i, j)) * su;
    let b = h(i, j + 1) + (h(i + 1, j + 1) - h(i, j + 1)) * su;
    a + (b - a) * sv
}

/// A soil painted in code: colour from `paint(x, y)` as (rgb, raised 0..1), and a gently
/// rippled surface whose bumps follow how raised each texel is.
fn painted(texels: u32, bump: f32, paint: impl Fn(u32, u32) -> ([f32; 3], f32)) -> Soil {
    let n = texels as usize;
    let mut albedo = vec![0u8; n * n * 4];
    let mut raised = vec![0f32; n * n];
    for y in 0..texels {
        for x in 0..texels {
            let (rgb, r) = paint(x, y);
            let k = (y as usize * n + x as usize) * 4;
            for c in 0..3 {
                albedo[k + c] = (rgb[c].clamp(0.0, 1.0) * 255.0).round() as u8;
            }
            albedo[k + 3] = (r.clamp(0.0, 1.0) * 255.0).round() as u8;
            raised[y as usize * n + x as usize] = r;
        }
    }
    let mut normal = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let at = |dx: usize, dy: usize| raised[((y + dy) % n) * n + (x + dx) % n];
            let (sx, sy) = (
                (at(1, 0) - at(n - 1, 0)) * bump,
                (at(0, 1) - at(0, n - 1)) * bump,
            );
            let len = (sx * sx + sy * sy + 1.0).sqrt();
            let k = (y * n + x) * 4;
            normal[k] = ((-sx / len * 0.5 + 0.5) * 255.0) as u8;
            normal[k + 1] = ((-sy / len * 0.5 + 0.5) * 255.0) as u8;
            normal[k + 2] = ((1.0 / len * 0.5 + 0.5) * 255.0) as u8;
            normal[k + 3] = 255;
        }
    }
    Soil {
        texels,
        albedo,
        normal,
    }
}

/// Lying snow: near white with a cold blue in its hollows, softly drifted. Raised, so it
/// covers the edges of the soils it lies over.
fn snow(texels: u32) -> Soil {
    painted(texels, 6.0, |x, y| {
        let drift =
            0.6 * noise(x, y, texels, texels / 4, 1) + 0.4 * noise(x, y, texels, texels / 16, 2);
        let grain = noise(x, y, texels, 2, 3);
        let v = 0.86 + 0.08 * drift + 0.03 * grain;
        (
            [v - 0.03 * (1.0 - drift), v - 0.01 * (1.0 - drift), v + 0.02],
            0.75 + 0.25 * drift,
        )
    })
}

/// Ice on a lake: dark and glassy grey-green with pale cracks and frost patches. Low, so
/// snow and shore soils cover its edges.
fn ice(texels: u32) -> Soil {
    painted(texels, 1.5, |x, y| {
        let frost = noise(x, y, texels, texels / 8, 4);
        let crack = 1.0 - (noise(x, y, texels, texels / 4, 5) - 0.5).abs() * 2.0;
        let line = ((crack - 0.97) / 0.03).clamp(0.0, 1.0);
        let pale = (frost - 0.55).max(0.0) * 1.6 + line * 0.5;
        let base = [0.20, 0.27, 0.29];
        let rgb = [0, 1, 2].map(|c| base[c] + (0.80 - base[c]) * pale.min(1.0));
        (rgb, 0.15 + 0.2 * frost)
    })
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

    let mut view = look::build(&grown.scene, &grown.day, grown.hash);
    let soils = view
        .soils
        .iter()
        .map(|p| match *p {
            SoilPaint::Ground(preset, earth) => Soil::paint(preset, earth, SOIL_TEXELS),
            SoilPaint::Snow => Ok(snow(SOIL_TEXELS)),
            SoilPaint::Ice => Ok(ice(SOIL_TEXELS)),
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    engine.world(&soils, &Water::default()).map_err(err)?;
    timed("soils painted", start, ());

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
