//! A test bench for people drawn as the renderer's actors: bodies built in code (see `body`),
//! set on the sandbox where the made-up band stands, walking, running, standing and picking,
//! written out as a still and a short run of frames.

use std::f64::consts::PI;
use std::path::Path;

use we_iso::Wear;
use we_iso::ffi::{self, iso_build};

use crate::body::{self, Cut};
use crate::figures;
use crate::iso::{self, Shot};
use crate::people_figures::{self, Body};
use crate::world::Grown;

#[derive(Clone, Copy)]
enum Doing {
    /// Round a ring of this radius, metres.
    Walk(f64),
    Run(f64),
    Stand,
    Stoop,
}

pub fn run(grown: &Grown, shot: &Shot, dir: &Path, seconds: f64, fps: f64) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let err = |e: we_iso::Error| e.to_string();
    // SAFETY: off screen, no window.
    let mut s = unsafe { iso::open(grown, shot, std::ptr::null_mut()) }?;
    // ACTOR_OLD: the figures as drawn today, walked along by the clock, for comparison.
    let old = std::env::var_os("ACTOR_OLD").is_some();
    let land = people_figures::on_land_with(&grown.scene, &grown.day, shot.hour, &s.ground, old);
    s.engine.set_figures(Some(land.figures)).map_err(err)?;

    // ACTOR_BOLD: bigger heads and hands, stronger dyes and value contrast, pushed motion.
    let bold = std::env::var_os("ACTOR_BOLD").is_some();
    let rich = |c: [f32; 3]| -> [f32; 3] {
        if !bold {
            return c;
        }
        let l = (c[0] + c[1] + c[2]) / 3.0;
        c.map(|x| ((l + (x - l) * 1.9) * 0.9).clamp(0.005, 1.0))
    };
    let mut models = Vec::new();
    for cut in [Cut::Man, Cut::Woman] {
        let (sk, meshes, clips) = body::person(cut, bold);
        let glb = body::glb(&sk, &meshes, &clips);
        if std::env::var_os("BODY_GLB").is_some() {
            std::fs::write(dir.join(format!("{cut:?}.glb")), &glb).map_err(|e| e.to_string())?;
        }
        models.push(s.engine.load_model(&glb, 0).map_err(err)?);
    }

    let target = s.frame.camera.target;
    let mut folk: Vec<_> = land
        .folk
        .people
        .iter()
        .filter(|p| matches!(p.body, Body::Man | Body::Woman))
        .copied()
        .collect();
    let d = |p: &people_figures::Person| (p.x as f64 - target[0]).hypot(p.z as f64 - target[2]);
    folk.sort_by(|a, b| d(a).total_cmp(&d(b)));
    folk.truncate(if std::env::var_os("ACTOR_MOOSE").is_some() {
        6
    } else {
        8
    });
    let plan = [
        Doing::Walk(2.6),
        Doing::Walk(3.2),
        Doing::Run(4.0),
        Doing::Stand,
        Doing::Walk(2.2),
        Doing::Stoop,
        Doing::Stand,
        Doing::Walk(3.6),
    ];
    let leather = figures::lin(92, 64, 42);
    let mut actors = Vec::new();
    for (k, p) in folk.iter().enumerate() {
        let female = p.body == Body::Woman;
        let model = models[female as usize];
        let size = p.stature / 1.75;
        let mut wear = vec![
            Wear {
                model,
                mesh: "skin",
                tint: [1.0; 3],
                material: ffi::ISO_MATERIAL_SKIN,
                drape: None,
                train: false,
            },
            Wear {
                model,
                mesh: "legs",
                tint: if bold {
                    p.dress.legs.map(|x| x * 0.45)
                } else {
                    p.dress.legs
                },
                material: ffi::ISO_MATERIAL_CLOTH,
                drape: None,
                train: false,
            },
            Wear {
                model,
                mesh: "shoes",
                tint: leather,
                material: ffi::ISO_MATERIAL_LEATHER,
                drape: None,
                train: false,
            },
            Wear {
                model,
                mesh: "garment",
                tint: rich(if female {
                    figures::lin(196, 186, 160)
                } else {
                    p.dress.garment
                }),
                material: ffi::ISO_MATERIAL_CLOTH,
                drape: Some(if female { (0.9, 0.07) } else { (0.9, 0.5) }),
                train: false,
            },
            Wear {
                model,
                mesh: "over",
                tint: if female {
                    rich(p.dress.garment)
                } else {
                    leather
                },
                material: if female {
                    ffi::ISO_MATERIAL_CLOTH
                } else {
                    ffi::ISO_MATERIAL_LEATHER
                },
                drape: female.then_some((0.9, 0.18)),
                train: false,
            },
            Wear {
                model,
                mesh: "hair",
                tint: p.dress.hair,
                material: ffi::ISO_MATERIAL_PLAIN,
                drape: None,
                train: false,
            },
        ];
        if k % 3 == 1 {
            wear.push(Wear {
                model,
                mesh: "cloak",
                tint: rich(p.dress.cloak),
                material: ffi::ISO_MATERIAL_CLOTH,
                drape: Some((1.4, 0.55)),
                train: true,
            });
        }
        let build = iso_build {
            legs: size,
            torso: size,
            arms: size * if bold { 1.04 } else { 1.0 },
            head: size.powf(0.5) * if bold { 1.14 } else { 1.0 },
            shoulders: size * if female { 0.92 } else { 1.0 },
            girth: size,
            limbs: size,
        };
        if old {
            continue;
        }
        let a = s.engine.new_actor(model, &wear, build).map_err(err)?;
        actors.push((a, *p, plan[k % plan.len()], size as f64));
    }
    eprintln!("{} actors", actors.len());
    // ACTOR_MOOSE: a bull walking round and a cow grazing near the people.
    let mut beasts = Vec::new();
    if std::env::var_os("ACTOR_MOOSE").is_some() {
        for bull in [true, false] {
            let (sk, meshes, clips) = body::moose(bull);
            let glb = body::glb(&sk, &meshes, &clips);
            let model = s.engine.load_model(&glb, 0).map_err(err)?;
            let wear = [Wear {
                model,
                mesh: "body",
                tint: [1.0; 3],
                material: ffi::ISO_MATERIAL_PLAIN,
                drape: None,
                train: false,
            }];
            let one = iso_build {
                legs: 1.0,
                torso: 1.0,
                arms: 1.0,
                head: 1.0,
                shoulders: 1.0,
                girth: 1.0,
                limbs: 1.0,
            };
            beasts.push((s.engine.new_actor(model, &wear, one).map_err(err)?, bull));
        }
    }

    let shift = s.ground.shift;
    let frame_bytes = grown.scene.frame(&grown.day);
    let ground = |x: f64, z: f64| {
        figures::ground_y(
            &grown.scene,
            &grown.day,
            &frame_bytes,
            (x - shift) as f32,
            (z - shift) as f32,
        ) as f64
    };
    let mut place = |engine: &mut we_iso::Engine, t: f64| -> Result<(), String> {
        for (i, &(a, p, doing, size)) in actors.iter().enumerate() {
            let (cx, cz) = (p.x as f64, p.z as f64);
            let (pos, heading, layers): ([f64; 2], f64, Vec<(&str, f32, f32)>) = match doing {
                Doing::Walk(r) | Doing::Run(r) => {
                    let run = matches!(doing, Doing::Run(_));
                    let speed = if run { 3.6 } else { 1.35 } * size;
                    let stride = if run { 2.5 } else { 1.38 } * size;
                    let dir = if i % 2 == 0 { 1.0 } else { -1.0 };
                    let a0 = p.heading as f64 + i as f64;
                    let ang = a0 + dir * speed * t / r;
                    // Round the ring: start on it where the person stands.
                    let (ox, oz) = (cx - r * a0.cos(), cz - r * a0.sin());
                    let at = [ox + r * ang.cos(), oz + r * ang.sin()];
                    let (vx, vz) = (-ang.sin() * dir, ang.cos() * dir);
                    let phase = ((speed * t / stride) + i as f64 * 0.37).fract() as f32;
                    (
                        at,
                        vx.atan2(vz),
                        vec![(if run { "run" } else { "walk" }, phase, 1.0)],
                    )
                }
                Doing::Stand => {
                    let ph = ((t / 4.0) + i as f64 * 0.21).fract() as f32;
                    ([cx, cz], p.heading as f64, vec![("stand", ph, 1.0)])
                }
                Doing::Stoop => {
                    let ph = ((t / 2.0) + i as f64 * 0.13).fract() as f32;
                    ([cx, cz], p.heading as f64, vec![("stoop", ph, 1.0)])
                }
            };
            let y = ground(pos[0], pos[1]);
            engine
                .move_actor(
                    a,
                    [pos[0], y, pos[1]],
                    heading.rem_euclid(2.0 * PI) as f32,
                    &layers,
                )
                .map_err(|e| e.to_string())?;
        }
        for &(a, bull) in &beasts {
            let (cx, cz) = (target[0] + 1.0, target[2] - 1.0);
            let (pos, heading, layers) = if bull {
                let (r, speed, stride) = (4.0, 1.3, 2.7);
                let ang = speed * t / r;
                let at = [cx + r * ang.cos(), cz + r * ang.sin()];
                let (vx, vz) = (-ang.sin(), ang.cos());
                (
                    at,
                    vx.atan2(vz),
                    ("walk", (speed * t / stride).fract() as f32),
                )
            } else {
                (
                    [cx - 2.5, cz + 4.0],
                    2.2,
                    ("graze", (t / 6.0).fract() as f32),
                )
            };
            let y = ground(pos[0], pos[1]);
            engine
                .move_actor(
                    a,
                    [pos[0], y, pos[1]],
                    heading.rem_euclid(2.0 * PI) as f32,
                    &[(layers.0, layers.1, 1.0)],
                )
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    };

    // Settle the land with everyone in their first place, then step the clock.
    place(&mut s.engine, 0.0)?;
    let mut n = 0;
    while n < shot.frames.max(1) {
        s.frame.time = n as f64 / 60.0;
        let done = s.engine.render(&s.frame).map_err(err)?;
        n += 1;
        if done {
            break;
        }
    }
    eprintln!("settled after {n} frames");
    let px = s.engine.pixels(shot.width, shot.height).map_err(err)?;
    crate::write_png(&dir.join("still.png"), shot.width, shot.height, &px)?;
    let count = (seconds * fps).round() as usize;
    let start = std::time::Instant::now();
    for k in 0..count {
        let t = k as f64 / fps;
        if old {
            // The window's clock: 240 s a day, so 10 s an hour.
            let l = people_figures::on_land_with(
                &grown.scene,
                &grown.day,
                shot.hour + t / 10.0,
                &s.ground,
                true,
            );
            s.engine.set_figures(Some(l.figures)).map_err(err)?;
        } else {
            place(&mut s.engine, t)?;
        }
        s.frame.time = n as f64 / 60.0 + t;
        s.engine.render(&s.frame).map_err(err)?;
        let px = s.engine.pixels(shot.width, shot.height).map_err(err)?;
        crate::write_png(
            &dir.join(format!("f{k:03}.png")),
            shot.width,
            shot.height,
            &px,
        )?;
    }
    eprintln!("{count} frames in {:.1} s", start.elapsed().as_secs_f32());
    Ok(())
}
