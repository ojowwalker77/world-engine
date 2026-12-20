//! Draws a recorded day with the path-traced iso renderer: paints the soils, grows one model per
//! plant look, sets the land down chunk by chunk and lets the picture settle.

use std::time::Instant;

use we_iso::{Camera, Engine, Frame, Grown as TreeModel, Opening, Soil, Water};
use we_world::life::plants::Layer;

use crate::figures;
use crate::look::{self, SoilPaint, TURF_DRYNESS};
use crate::people_figures;
use crate::print::Look;
use crate::world::Grown;

/// How to look at the land.
#[derive(Clone, Copy, Debug)]
pub struct Shot {
    pub width: u32,
    pub height: u32,
    /// Internal render resolution (0 means match `width`/`height`).
    pub render_width: u32,
    pub render_height: u32,
    /// Local sun time.
    pub hour: f64,
    /// One of the renderer's eight headings.
    pub heading: i32,
    pub zoom: f32,
    /// Most frames to spend settling one picture.
    pub frames: u32,
    /// Centre the view on the animals on the land at this hour, if there are any.
    pub follow: bool,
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

/// Paint the eight soils of a day (TreeGen ground, snow or ice), each on its own thread.
pub fn paint_soils(soils: &[SoilPaint; we_iso::SOILS]) -> Result<Vec<Soil>, String> {
    std::thread::scope(|s| {
        let handles: Vec<_> = soils
            .iter()
            .copied()
            .map(|p| {
                s.spawn(move || match p {
                    SoilPaint::Ground(preset, earth) => Soil::paint(preset, earth, SOIL_TEXELS),
                    SoilPaint::Snow => Ok(snow(SOIL_TEXELS)),
                    SoilPaint::Ice => Ok(ice(SOIL_TEXELS)),
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("soil thread panicked"))
            .collect::<Result<Vec<_>, _>>()
    })
    .map_err(|e| e.to_string())
}

/// One model the renderer is given as a species: a plant look, or one of the turfs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Model {
    Look(look::Look),
    Turf(u8),
}

impl Model {
    /// Every model a view plants.
    pub fn all(view: &look::View) -> Vec<Model> {
        view.looks
            .iter()
            .map(|&l| Model::Look(l))
            .chain(view.turfs.iter().map(|&t| Model::Turf(t)))
            .collect()
    }

    /// Grow it with TreeGen (on any thread).
    pub fn grow(self) -> Result<TreeModel, String> {
        match self {
            Model::Look(l) => {
                let name =
                    look::treegen_species(l.kind).expect("looks only for kinds with a model");
                TreeModel::plant(name, &look::recipe(l))
            }
            Model::Turf(t) => TreeModel::turf("meadow", t as f64, TURF_DRYNESS[t as usize]),
        }
        .map_err(|e| e.to_string())
    }

    /// Hand the grown model to the renderer, which prepares it in the background; the number
    /// it gets is ready to plant once `species_ready` says so.
    pub fn add(self, engine: &mut Engine, model: &TreeModel) -> Result<u32, String> {
        match self {
            Model::Look(l) => {
                let name =
                    look::treegen_species(l.kind).expect("looks only for kinds with a model");
                let small = l.kind.traits().layer != Layer::Canopy;
                engine.species(name, model, false, small)
            }
            Model::Turf(_) => engine.species("turf", model, true, true),
        }
        .map_err(|e| e.to_string())
    }
}

/// Grow these models across up to four threads, one TreeGen thread each, handing each to
/// `take` on this thread as it is done.
pub fn grow_models(
    keys: &[Model],
    mut take: impl FnMut(Model, TreeModel) -> Result<(), String>,
) -> Result<(), String> {
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 4);
    let queue = std::sync::Mutex::new(keys.to_vec());
    let (tx, rx) = std::sync::mpsc::sync_channel::<Result<(Model, TreeModel), String>>(workers);
    std::thread::scope(|s| -> Result<(), String> {
        for _ in 0..workers {
            let queue = &queue;
            let tx = tx.clone();
            s.spawn(move || {
                loop {
                    let key = queue.lock().unwrap().pop();
                    let Some(key) = key else { break };
                    if tx.send(key.grow().map(|m| (key, m))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);
        for item in rx {
            let (key, model) = item?;
            take(key, model)?;
        }
        Ok(())
    })
}

/// The species numbers of a view's looks and turfs, in its order.
pub fn numbers(view: &look::View, id: impl Fn(Model) -> Option<u32>) -> (Vec<u32>, Vec<u32>) {
    let get = |k: Model| id(k).expect("every model of the view is in the renderer");
    (
        view.looks.iter().map(|&l| get(Model::Look(l))).collect(),
        view.turfs.iter().map(|&t| get(Model::Turf(t))).collect(),
    )
}

/// The middle of the busiest group on the land: the one with the most others near it, and
/// those others.
pub fn busiest(spots: &[[f32; 3]]) -> Option<[f64; 3]> {
    spots
        .iter()
        .map(|a| {
            let near: Vec<_> = spots
                .iter()
                .filter(|b| (a[0] - b[0]).hypot(a[2] - b[2]) < 15.0)
                .collect();
            let k = near.len() as f64;
            let mean = |i: usize| near.iter().map(|b| b[i] as f64).sum::<f64>() / k;
            (near.len(), [mean(0), mean(1), mean(2)])
        })
        .max_by_key(|(n, _)| *n)
        .map(|(_, c)| c)
}

/// Where to look for the busiest group: the people if there are any on the land, else the
/// animals.
pub fn spots(people: &[people_figures::Person], animals: &[figures::Placed]) -> Vec<[f32; 3]> {
    if people.is_empty() {
        animals.iter().map(|a| [a.x, a.y, a.z]).collect()
    } else {
        people.iter().map(|p| [p.x, p.y, p.z]).collect()
    }
}

/// Where the camera looks from at first: the whole land at zoom 1, or the busiest animals.
/// `centre` and `span` are the view's.
pub fn camera_at(centre: [f64; 3], span: f64, shot: &Shot, busiest: Option<[f64; 3]>) -> Camera {
    Camera {
        target: match busiest {
            Some(c) if shot.follow => c,
            _ => centre,
        },
        heading: shot.heading.rem_euclid(we_iso::HEADINGS as i32),
        view_height: (span * 0.8 / shot.zoom.max(0.1) as f64) as f32,
    }
}

/// Open the renderer at the shot's sizes, into `window` or off screen when null.
///
/// # Safety
/// `window`, when not null, must be a live CAMetalLayer that outlives the engine.
pub unsafe fn new_engine(shot: &Shot, window: *mut std::ffi::c_void) -> Result<Engine, String> {
    let (render_w, render_h) = if shot.render_width > 0 && shot.render_height > 0 {
        (shot.render_width, shot.render_height)
    } else {
        (shot.width, shot.height)
    };
    let engine = unsafe { Engine::new_scaled(window, shot.width, shot.height, render_w, render_h) }
        .map_err(|e| e.to_string())?;
    eprintln!(
        "renderer on {} (hardware rays {}, render {}x{}, output {}x{})",
        engine.device, engine.hardware_rays, render_w, render_h, shot.width, shot.height
    );
    Ok(engine)
}

/// The renderer with this day's land, plants and soils set down.
pub struct Scene {
    pub engine: Engine,
    pub frame: Frame,
    /// Where the sim's land is drawn in the renderer's metres.
    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    pub ground: look::Ground,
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
    style: Option<Look>,
    grown: &Grown,
    shot: &Shot,
    window: *mut std::ffi::c_void,
) -> Result<Scene, String> {
    let start = Instant::now();
    let err = |e: we_iso::Error| e.to_string();
    let mut engine = unsafe { new_engine(shot, window) }?;

    // Build the view and paint its 8 soils (TreeGen ground, snow or ice) in parallel.
    we_iso::set_threads_per_plant(1);
    let mut view = look::build(&grown.scene, &grown.day, grown.hash);
    let mut soils = paint_soils(&view.soils)?;
    let mut water = Water::default();
    if style.is_some() {
        crate::print::prepare(&mut view, &mut soils, &mut water);
    }
    engine.world(&soils, &water).map_err(err)?;
    drop(soils);
    timed("soils painted", start, ());

    // Grow plant looks and turfs across worker threads and hand each finished model to the
    // renderer right away so Baker runs concurrently and models are dropped immediately (low RAM).
    let keys = Model::all(&view);
    let mut ids = Vec::with_capacity(keys.len());
    grow_models(&keys, |key, model| {
        ids.push((key, key.add(&mut engine, &model)?));
        // `engine.species` copied the mesh/maps; drop `model` now to keep peak RAM low.
        drop(model);
        Ok(())
    })?;
    we_iso::set_threads_per_plant(0);
    for &(_, s) in &ids {
        while !engine.species_ready(s).map_err(err)? {
            std::thread::sleep(std::time::Duration::from_millis(10));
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

    let (look_species, turf_species) = numbers(&view, |k| {
        ids.iter().find(|(key, _)| *key == k).map(|&(_, s)| s)
    });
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

    // The people, their camp and the animals on the land at this hour, and the camp's fires.
    let land = people_figures::on_land(&grown.scene, &grown.day, shot.hour, &view.ground);
    engine.set_figures(Some(land.figures)).map_err(err)?;
    engine.set_lights(land.folk.fires, land.folk.lamps);
    timed(
        &format!(
            "{} people, {} camp things, {} animals set down",
            land.folk.people.len(),
            land.folk.camp.len(),
            land.animals.len()
        ),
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
    let busiest = busiest(&spots(&land.folk.people, &land.animals));
    let mut camera = camera_at(view.centre, view.span, shot, busiest);
    if style.is_some() && shot.zoom <= 1.0 {
        camera.view_height *= 1.56;
        camera.target[1] = crate::print::foot(&grown.scene) + view.span * 0.06;
    }
    let camera = engine.snap(&camera);
    Ok(Scene {
        engine,
        ground: view.ground,
        frame: Frame {
            camera,
            time: 0.0,
            sun_elevation,
            sun_azimuth,
            // Following someone, the crowns over them open up so they can be seen.
            opening: busiest.filter(|_| shot.follow).map(|c| Opening {
                feet: [c[0] as f32, c[1] as f32, c[2] as f32],
                radius: 9.0,
            }),
        },
    })
}

/// Render until the picture settles (or `shot.frames` run out) and return it as RGBA rows,
/// reporting frame times.
pub fn still(grown: &Grown, shot: &Shot, style: Option<Look>) -> Result<Vec<u8>, String> {
    // SAFETY: off screen, no window.
    let mut s = unsafe { open(style, grown, shot, std::ptr::null_mut()) }?;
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
    // The figure pass and the step that draws figures into the picture, last frame.
    let steps: Vec<String> = s
        .engine
        .timings()
        .into_iter()
        .filter(|(name, _)| name == "crowd" || name == "present")
        .map(|(name, ms)| format!("{name} {ms:.2} ms"))
        .collect();
    if !steps.is_empty() {
        eprintln!("last frame: {}", steps.join(", "));
    }
    let mut rgba = rgba;
    if let Some(style) = style {
        crate::print::finish(style, &mut rgba, shot, &s, &grown.scene);
    }
    Ok(rgba)
}
