//! `world`: the north-shore sandbox in its own window, drawn straight from the sim with wgpu.
//!
//! ```text
//! world                              open a window (drag to pan, scroll to zoom, Q/E to turn)
//! world --shot out.png               draw one still off screen and quit (no window needed)
//! world --seed 7 --days 200 --size 1280x720 --shot out.png
//! world --hour 9 --heading 3 --shot out.png  morning light, seen from another side
//! world --plain --shot out.png       the flat debug look (wgpu) instead
//! world --no-animals --shot out.png  the land and plants alone, with nothing grazing them
//! world --zoom 8 --follow --shot out.png  close in on the busiest group of animals
//! world --panel state.txt --shot out.png    lay the player's panel over the still
//! ```
//!
//! The window (on macOS and Windows) and the stills are path traced by the iso renderer
//! (`we-iso`): soft sun shadows, sky and bounce light. `--plain`, and the window on Linux, use
//! the flat debug look: flat colours and one sun.

mod camera;
mod figures;
mod font;
// The gesture and the ground pick serve the window; Linux has no path-traced window yet.
#[cfg(any(target_os = "macos", target_os = "windows", test))]
mod gesture;
mod gpu;
mod iso;
#[cfg(any(target_os = "macos", target_os = "windows"))]
mod iso_window;
mod look;
mod mesh;
#[cfg(target_os = "macos")]
mod overlay_mac;
mod panel;
#[cfg(any(target_os = "macos", target_os = "windows", test))]
mod pick;
#[cfg(any(target_os = "macos", target_os = "windows"))]
mod play;
mod window;
mod world;

use std::path::PathBuf;
use std::process::ExitCode;

use camera::Camera;
use world::WorldSpec;

struct Args {
    world: WorldSpec,
    shot: Option<PathBuf>,
    width: u32,
    height: u32,
    zoom: f32,
    hour: f64,
    heading: i32,
    frames: u32,
    plain: bool,
    follow: bool,
    /// Lay the panel over the still, showing the state written in this file.
    panel: Option<PathBuf>,
}

fn parse(mut it: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut a = Args {
        world: WorldSpec::default(),
        shot: None,
        width: 1280,
        height: 720,
        zoom: 1.0,
        hour: 16.0,
        heading: 1,
        frames: 400,
        plain: false,
        follow: false,
        panel: None,
    };
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            "--seed" => {
                a.world.seed = value("--seed")?
                    .parse()
                    .map_err(|e| format!("--seed: {e}"))?
            }
            "--land" => {
                a.world.land = value("--land")?
                    .parse()
                    .map_err(|e| format!("--land: {e}"))?
            }
            "--days" => {
                a.world.days = value("--days")?
                    .parse()
                    .map_err(|e| format!("--days: {e}"))?
            }
            "--zoom" => {
                a.zoom = value("--zoom")?
                    .parse()
                    .map_err(|e| format!("--zoom: {e}"))?
            }
            "--hour" => {
                a.hour = value("--hour")?
                    .parse()
                    .map_err(|e| format!("--hour: {e}"))?
            }
            "--heading" => {
                a.heading = value("--heading")?
                    .parse()
                    .map_err(|e| format!("--heading: {e}"))?
            }
            "--frames" => {
                a.frames = value("--frames")?
                    .parse()
                    .map_err(|e| format!("--frames: {e}"))?
            }
            "--plain" => a.plain = true,
            "--follow" => a.follow = true,
            "--panel" => a.panel = Some(PathBuf::from(value("--panel")?)),
            "--shot" => a.shot = Some(PathBuf::from(value("--shot")?)),
            "--sandbox" => a.world.sandbox = true,
            "--no-animals" => a.world.animals = false,
            "--size" => {
                let v = value("--size")?;
                let (w, h) = v.split_once('x').ok_or("--size looks like 1280x720")?;
                a.width = w.parse().map_err(|e| format!("--size: {e}"))?;
                a.height = h.parse().map_err(|e| format!("--size: {e}"))?;
            }
            "-h" | "--help" => {
                return Err(
                    "world [--seed N] [--land CELLS] [--sandbox] [--no-animals] [--days N] [--size WxH] [--zoom X] [--hour H] [--heading 0-7] [--frames N] [--plain] [--follow] [--panel state.txt] [--shot out.png]"
                        .into(),
                );
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(a)
}

fn write_png(path: &PathBuf, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(rgba).map_err(|e| e.to_string())
}

fn run(args: Args) -> Result<(), String> {
    let t = std::time::Instant::now();
    let grown = world::grow(args.world);
    let use_iso = !args.plain
        && (args.shot.is_some() || cfg!(any(target_os = "macos", target_os = "windows")));
    // What the sim grew, in stems per hectare: the drawing places exactly these.
    let ha = (grown.scene.size as f64 * grown.scene.cell_m as f64).powi(2) / 10_000.0;
    let mut tally = std::collections::BTreeMap::new();
    for s in mesh::stems(&grown.scene, &grown.day) {
        *tally.entry(format!("{:?}", s.kind)).or_insert(0usize) += 1;
    }
    let per_ha: Vec<String> = tally
        .iter()
        .map(|(k, n)| format!("{k} {:.0}", *n as f64 / ha))
        .collect();
    // The animals on the land at the hour drawn, as the sim recorded them.
    let hour = (args.hour.floor() as i64).clamp(0, 23) as u8;
    let mut beasts = std::collections::BTreeMap::new();
    for s in grown.day.animals.iter().filter(|s| s.hour == hour) {
        *beasts.entry(format!("{:?}", s.species)).or_insert(0usize) += 1;
    }
    let beasts: Vec<String> = beasts.iter().map(|(k, n)| format!("{k} {n}")).collect();
    eprintln!(
        "animals at {hour}:00: {} ({} spots that day)",
        if beasts.is_empty() {
            "none".into()
        } else {
            beasts.join(", ")
        },
        grown.day.animals.len()
    );
    if use_iso {
        eprintln!(
            "seed {} day {}, grown in {:.1} s, hash {:016x}",
            args.world.seed,
            grown.day.day,
            t.elapsed().as_secs_f32(),
            grown.hash
        );
        eprintln!("stems per hectare: {}", per_ha.join(", "));
        let shot = iso::Shot {
            width: args.width,
            height: args.height,
            render_width: 0,
            render_height: 0,
            hour: args.hour,
            heading: args.heading,
            zoom: args.zoom,
            frames: args.frames,
            follow: args.follow,
        };
        return match args.shot {
            Some(path) => {
                let mut rgba = iso::still(&grown, &shot)?;
                if let Some(file) = &args.panel {
                    let text = std::fs::read_to_string(file)
                        .map_err(|e| format!("{}: {e}", file.display()))?;
                    let year = we_world::weather::DAYS_PER_YEAR;
                    let state = panel::PanelState::from_lines(&text, grown.day.day % year)?;
                    // Type sized as on a screen of 720 points.
                    let per_point = args.height as f64 / 720.0;
                    let scale = panel::scale_for(args.height, per_point);
                    let mut p = panel::Panel::default();
                    p.update(&state, args.width, args.height, scale);
                    p.over(&mut rgba);
                }
                write_png(&path, args.width, args.height, &rgba)?;
                eprintln!("wrote {}", path.display());
                Ok(())
            }
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            None => iso_window::run(grown, shot),
            #[cfg(not(any(target_os = "macos", target_os = "windows")))]
            None => unreachable!(),
        };
    }

    let mesh = mesh::build(&grown.scene, &grown.day);
    eprintln!(
        "seed {} day {} ({} triangles), grown in {:.1} s, hash {:016x}",
        args.world.seed,
        grown.day.day,
        mesh.indices.len() / 3,
        t.elapsed().as_secs_f32(),
        grown.hash
    );
    eprintln!("stems per hectare: {}", per_ha.join(", "));
    let (lo, hi) = mesh.bounds();
    let mut camera = Camera::framing(lo, hi);
    camera.half_height /= args.zoom.max(0.1);
    match args.shot {
        Some(path) => {
            let rgba = gpu::still(&mesh, &camera, args.width, args.height)?;
            write_png(&path, args.width, args.height, &rgba)?;
            eprintln!("wrote {}", path.display());
            Ok(())
        }
        None => window::run(mesh, camera, args.width, args.height),
    }
}

fn main() -> ExitCode {
    match parse(std::env::args().skip(1)).and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
