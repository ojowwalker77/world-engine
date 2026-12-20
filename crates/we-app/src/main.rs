//! `world`: the north-shore sandbox in its own window, drawn straight from the sim with wgpu.
//!
//! ```text
//! world                              open a window (drag to pan, scroll to zoom, Q/E to turn)
//! world --shot out.png               draw one still off screen and quit (no window needed)
//! world --seed 7 --days 200 --size 1280x720 --shot out.png
//! world --hour 9 --heading 3 --shot out.png  morning light, seen from another side
//! world --plain --shot out.png       the flat debug look (wgpu) instead
//! world --no-animals --shot out.png  the land and plants alone, with nothing grazing them
//! world --zoom 8 --follow --shot out.png  close in on the people, or the busiest group of animals
//! world --people-fixture --follow --zoom 8 --shot out.png  a made-up band of settlers, only to
//!                                    review how people are drawn (works with --clip too)
//! world --people-lineup --follow --zoom 20 --shot out.png  every pose of every body, in rows
//! world --panel state.txt --shot out.png    lay the player's panel over the still
//! world --sandbox --days 140 --hour 6 --size 640x360 --frames 12 --clip shots --every 3 --hours 24
//!                                    a still every 3 game hours for a day, as the window runs
//!                                    (with --panel, the panel over each, on the running clock)
//! world --brain people.bin           eleven settlers land on the sandbox and live, run by the
//!                                    brain; the panel shows their chronicle; hold the right
//!                                    button on the land to ask, rest the pointer on a person
//! world --brain people.bin --clip shots --hours 0 --follow --zoom 13 --wheel 0.6 0.5 1
//!                                    a still with the ask wheel open at that point of the picture
//!                                    (fractions across and down), pointing at its second place
//!                                    (-1 none); --hover X Y [WORD] lays the words on the ground
//!                                    by the person nearest that point; --listen X Y shows what
//!                                    they say
//! world --brain people.bin --ask wood 1 8 --clip shots --every 2 --hours 48 --follow --zoom 12
//!                                    the same as stills, asking for wood at the camp on day 1, 8:00
//! ```
//!
//! The window keeps the world running: one game day takes 4 minutes, its dark hours four times
//! quicker, and the light changes no faster than a slow dawn. Space stops and starts time,
//! 1 / 2 / 3 run it at 1x, 4x and 16x; at 4x and 16x the light holds still at early afternoon.
//!
//! The window (on macOS and Windows) and the stills are path traced by the iso renderer
//! (`we-iso`): soft sun shadows, sky and bounce light. `--plain`, and the window on Linux, use
//! the flat debug look: flat colours and one sun.

mod camera;
mod figures;
mod font;
mod game;
mod gesture;
mod gpu;
mod hud;
mod iso;
#[cfg(any(target_os = "macos", target_os = "windows"))]
mod iso_window;
mod live;
mod look;
mod mesh;
mod orders;
#[cfg(target_os = "macos")]
mod overlay_mac;
mod panel;
mod people_figures;
mod people_fixture;
mod pick;
#[cfg(any(target_os = "macos", target_os = "windows"))]
mod play;
mod window;
mod words;
mod world;

use std::path::PathBuf;
use std::process::ExitCode;

use camera::Camera;
use we_scene::people::{ASKS_MAX, AskKind};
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
    clip: Option<PathBuf>,
    every: f64,
    hours: f64,
    speed: u32,
    /// Lay the panel over the still, showing the state written in this file.
    panel: Option<PathBuf>,
    people_fixture: bool,
    people_lineup: bool,
    /// A settlers' brain: the band lands and lives on the sandbox.
    brain: Option<PathBuf>,
    /// Asks given at the camp in a clip: run day, hour, what.
    asks: Vec<(u32, f64, AskKind)>,
    /// For stills: the ask wheel open at a point (fractions of the picture), pointing at a place.
    wheel: Option<(f64, f64, i32)>,
    /// For stills: the words on the ground by the person nearest a point, one of them pointed at.
    hover: Option<(f64, f64, i32)>,
    /// For stills: what the person nearest a point says.
    listen: Option<(f64, f64)>,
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
        clip: None,
        every: 3.0,
        hours: 24.0,
        speed: 1,
        panel: None,
        people_fixture: false,
        people_lineup: false,
        brain: None,
        asks: Vec::new(),
        wheel: None,
        hover: None,
        listen: None,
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
            "--every" => {
                a.every = value("--every")?
                    .parse()
                    .map_err(|e| format!("--every: {e}"))?
            }
            "--hours" => {
                a.hours = value("--hours")?
                    .parse()
                    .map_err(|e| format!("--hours: {e}"))?
            }
            "--speed" => {
                a.speed = value("--speed")?
                    .parse()
                    .map_err(|e| format!("--speed: {e}"))?
            }
            "--clip" => a.clip = Some(PathBuf::from(value("--clip")?)),
            "--plain" => a.plain = true,
            "--follow" => a.follow = true,
            "--people-fixture" => a.people_fixture = true,
            "--people-lineup" => a.people_lineup = true,
            "--brain" => a.brain = Some(PathBuf::from(value("--brain")?)),
            "--ask" => {
                let kind = value("--ask")?;
                let day = value("--ask")?;
                let hour = value("--ask")?;
                a.asks.push(parse_ask(&kind, &day, &hour)?);
            }
            "--panel" => a.panel = Some(PathBuf::from(value("--panel")?)),
            "--wheel" => {
                let n = |v: String| v.parse::<f64>().map_err(|e| format!("--wheel: {e}"));
                let (x, y) = (n(value("--wheel")?)?, n(value("--wheel")?)?);
                a.wheel = Some((x, y, n(value("--wheel")?)? as i32));
            }
            "--hover" => {
                let n = |v: String| v.parse::<f64>().map_err(|e| format!("--hover: {e}"));
                let (x, y) = (n(value("--hover")?)?, n(value("--hover")?)?);
                a.hover = Some((x, y, n(value("--hover")?)? as i32));
            }
            "--listen" => {
                let n = |v: String| v.parse::<f64>().map_err(|e| format!("--listen: {e}"));
                a.listen = Some((n(value("--listen")?)?, n(value("--listen")?)?));
            }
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
                    "world [--seed N] [--land CELLS] [--sandbox] [--no-animals] [--days N] [--size WxH] [--zoom X] [--hour H] [--heading 0-7] [--frames N] [--plain] [--follow] [--people-fixture] [--people-lineup] [--brain people.bin [--ask wood|food|roof|sow DAY HOUR] [--wheel X Y PLACE] [--hover X Y WORD] [--listen X Y]] [--panel state.txt] [--shot out.png] [--clip DIR [--every HOURS] [--hours HOURS] [--speed 1|4|16]]"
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

/// The panel's state from the `--panel` file, if one was given. `day` is the sim's day shown,
/// for the day of the year when the file does not say.
fn panel_state(args: &Args, day: u32) -> Result<Option<panel::PanelState>, String> {
    let Some(file) = &args.panel else {
        return Ok(None);
    };
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let year = we_world::weather::DAYS_PER_YEAR;
    panel::PanelState::from_lines(&text, day % year).map(Some)
}

/// Lay what goes over the picture on a still, its old pixel type (without a serif) sized as on
/// a screen of 720 points.
fn lay_hud(args: &Args, state: &hud::HudState, rgba: &mut [u8]) {
    let per_point = args.height as f64 / 720.0;
    let mut h = hud::Hud::default();
    h.update(state, args.width, args.height, per_point);
    h.over(rgba);
}

/// What a still of the running band shows over the picture: the panel, the ring where the band
/// is asked, and the wheel or the words on the ground when asked for.
fn band_hud(
    args: &Args,
    live: &live::Live,
    scene: &iso::Scene,
    panel: panel::PanelState,
) -> hud::HudState {
    let c = &scene.frame.camera;
    let (w, h) = (args.width as f64, args.height as f64);
    let view = pick::View {
        target: c.target,
        heading: c.heading,
        view_height: c.view_height as f64,
        width: w,
        height: h,
    };
    let asked_at = live.band_panel().map_or([None; ASKS_MAX], |(_, s)| {
        s.map(|a| a.and_then(|a| live.spot_point(a.x_dm, a.y_dm)))
    });
    let unit = hud::unit_for(args.height);
    let wheel = args.wheel.and_then(|(fx, fy, sel)| {
        let (x, y) = (fx * w, fy * h);
        let day = live.day()?;
        let spot = gesture::spot_at(&live.scene, day, &scene.ground, &view, x, y)?;
        let mut wh = orders::Wheel::new((x, y), spot, &live.place_at(spot.0, spot.1), unit);
        wh.sel = usize::try_from(sel).ok().filter(|&i| i < 5);
        Some(wh)
    });
    // The person whose feet show nearest a point of the picture.
    let nearest = |fx: f64, fy: f64| {
        live.seen().iter().copied().min_by(|a, b| {
            let d = |p: &live::Seen| {
                let (px, py) = view.project(p.feet);
                (px - fx * w).hypot(py - fy * h)
            };
            d(a).total_cmp(&d(b))
        })
    };
    let hover = args.hover.and_then(|(fx, fy, sel)| {
        let p = nearest(fx, fy)?;
        Some(orders::Hover {
            id: p.id,
            feet: p.feet,
            words: vec!["Follow", "Listen"],
            sel: usize::try_from(sel).ok().filter(|&i| i < 2),
        })
    });
    let said = args.listen.and_then(|(fx, fy)| {
        let p = nearest(fx, fy)?;
        Some(orders::Said {
            text: live.listen(p.id)?,
            at: [p.feet[0], p.feet[1] + p.height + 0.45, p.feet[2]],
        })
    });
    hud::HudState {
        panel,
        view: Some(view),
        asked_at,
        wheel,
        hover,
        said,
        hint: false,
    }
}

/// The settings of the path-traced view.
fn shot(args: &Args) -> iso::Shot {
    iso::Shot {
        width: args.width,
        height: args.height,
        render_width: 0,
        render_height: 0,
        hour: args.hour,
        heading: args.heading,
        zoom: args.zoom,
        frames: args.frames,
        follow: args.follow,
    }
}

/// The settlers' game, when a brain is given: eleven people land on the sandbox's beach.
fn band(args: &Args) -> Result<Option<we_play::Config>, String> {
    let Some(file) = &args.brain else {
        return Ok(None);
    };
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let brain = we_world::life::people::mind::from_file(&bytes)
        .ok_or(format!("{}: not a settlers' brain", file.display()))?;
    Ok(Some(we_play::Config::new(args.world.seed, brain)))
}

/// The world the band lives in: the sandbox, grown to their landing day.
fn world_for(args: &Args, band: &we_play::Config) -> WorldSpec {
    WorldSpec {
        sandbox: true,
        days: band.world_day(0),
        ..args.world
    }
}

/// An ask for a still or clip: `wood|food|roof|sow DAY HOUR`, given at the camp.
fn parse_ask(kind: &str, day: &str, hour: &str) -> Result<(u32, f64, AskKind), String> {
    let kind = match kind {
        "wood" => AskKind::Wood,
        "food" => AskKind::Food,
        "roof" => AskKind::Build,
        "sow" => AskKind::Sow,
        other => return Err(format!("--ask: no ask {other} (wood, food, roof or sow)")),
    };
    let day = day.parse().map_err(|e| format!("--ask day: {e}"))?;
    let hour = hour.parse().map_err(|e| format!("--ask hour: {e}"))?;
    Ok((day, hour, kind))
}

/// The made-up people asked for, if any: they fill each day the sim's own people do not.
fn fill(args: &Args) -> Option<live::Fill> {
    if args.people_lineup {
        Some(people_fixture::lineup)
    } else if args.people_fixture {
        Some(people_fixture::band)
    } else {
        None
    }
}

fn run(args: Args) -> Result<(), String> {
    if let Some(dir) = &args.clip {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let shot = shot(&args);
        // The panel shows the file's chronicle and asks, on the running clock.
        let state = panel_state(&args, 0)?;
        let band = band(&args)?;
        let world = band.as_ref().map_or(args.world, |c| world_for(&args, c));
        let panel = state.is_some() || band.is_some();
        return live::clip(
            world,
            fill(&args),
            band,
            args.asks.clone(),
            &shot,
            args.every,
            args.hours,
            args.speed,
            |k, live, scene, now, rgba| {
                let clock = &live.clock;
                // The file's panel, or the band's own chronicle and ask.
                let state = match &state {
                    Some(file) => Some(panel::PanelState {
                        clock: now.clock,
                        ..file.clone()
                    }),
                    None => panel.then_some(now),
                };
                let minutes = (clock.hour * 60.0).round() as u32;
                let name = |what: &str| {
                    dir.join(format!(
                        "{k:03}-day{}-{:02}{:02}{what}.png",
                        clock.day,
                        minutes / 60,
                        minutes % 60
                    ))
                };
                let mut out = vec![(name(""), rgba.to_vec())];
                if let Some(state) = state {
                    let full = band_hud(&args, live, scene, state);
                    // The panel alone, then each thing asked for over it on a still of its own.
                    let bare = hud::HudState {
                        wheel: None,
                        hover: None,
                        said: None,
                        ..full.clone()
                    };
                    lay_hud(&args, &bare, &mut out[0].1);
                    let one = [
                        (
                            "-wheel",
                            hud::HudState {
                                wheel: full.wheel,
                                ..bare.clone()
                            },
                        ),
                        (
                            "-hover",
                            hud::HudState {
                                hover: full.hover.clone(),
                                ..bare.clone()
                            },
                        ),
                        (
                            "-listen",
                            hud::HudState {
                                said: full.said.clone(),
                                ..bare.clone()
                            },
                        ),
                    ];
                    for (what, hud) in one {
                        if hud != bare {
                            let mut pic = rgba.to_vec();
                            lay_hud(&args, &hud, &mut pic);
                            out.push((name(what), pic));
                        }
                    }
                }
                for (path, pic) in &out {
                    write_png(path, args.width, args.height, pic)?;
                    eprintln!("wrote {}", path.display());
                }
                Ok(())
            },
        );
    }
    // The window runs the world as it goes.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    if !args.plain && args.shot.is_none() {
        let band = band(&args)?;
        let world = band.as_ref().map_or(args.world, |c| world_for(&args, c));
        let mut live = live::Live::start(world, args.hour, None, fill(&args))?;
        if let Some(c) = band {
            live.with_band(c)?;
        }
        return iso_window::run(live, shot(&args));
    }
    let t = std::time::Instant::now();
    let mut grown = world::grow(args.world);
    if let Some(fill) = fill(&args) {
        let made_up = fill(&grown.scene, &grown.day);
        grown.day.people = Some(std::sync::Arc::new(made_up));
    }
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
        let shot = shot(&args);
        let path = args.shot.as_ref().expect("the window is handled above");
        let mut rgba = iso::still(&grown, &shot)?;
        if let Some(panel) = panel_state(&args, grown.day.day)? {
            let state = hud::HudState {
                panel,
                ..Default::default()
            };
            lay_hud(&args, &state, &mut rgba);
        }
        write_png(path, args.width, args.height, &rgba)?;
        eprintln!("wrote {}", path.display());
        return Ok(());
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
