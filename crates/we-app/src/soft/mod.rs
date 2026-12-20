//! The soft view: the land seen from above at a slant, the ground painted smooth from the sim's
//! cells and everything standing on it (trees, bushes, rocks, reeds) drawn in code as upright
//! sprites. Simple, warm and readable; light enough for a small laptop.

pub mod ground;
pub mod paint;
pub mod render;
pub mod sprites;

use std::collections::BTreeMap;

use we_scene::{Day, Scene};
use we_world::life::plants::{ALL, Kind, Layer};

use crate::look;
use crate::mesh;
use crate::world::Grown;
use ground::Ground;
use paint::hash;
use render::{Instance, Uniform};
use sprites::{Atlas, Dress, Look, VARIANTS};

/// How much shorter the ground looks than it is wide: the view looks down at a slant.
pub const TILT: f32 = 0.8;

/// Something standing on the land.
#[derive(Clone, Copy, Debug)]
pub struct Thing {
    /// Metres from the north-west corner: east, south.
    pub x: f32,
    pub z: f32,
    pub look: Look,
    pub variant: u32,
    /// Drawn size, metres.
    pub w: f32,
    pub h: f32,
    pub mirror: bool,
}

/// How tall a plant is drawn: trees shorter than life so people and the land between them
/// still read, smaller plants as they are.
fn drawn_height(look: Look, tall: f32) -> f32 {
    match look {
        Look::Spruce | Look::Pine | Look::Birch | Look::Broadleaf | Look::Willow => {
            if tall < 2.5 {
                tall
            } else {
                2.5 + (tall - 2.5) * 0.45
            }
        }
        _ => tall,
    }
}

/// What a day's season does to each look.
fn dress(day: &Day) -> BTreeMap<Look, Dress> {
    let mut out = BTreeMap::new();
    let snow = day.snow.iter().filter(|&s| s > 20).count() > day.snow.iter().count() / 3;
    let p = day.plants.as_ref();
    let leaf = |k: Kind| p.map_or(1.0, |p| p.leafing[k as usize] as f32 / 255.0);
    let turn = |k: Kind| p.is_some_and(|p| p.turning[k as usize]);
    for look in [
        Look::Spruce,
        Look::Pine,
        Look::Birch,
        Look::Broadleaf,
        Look::Willow,
        Look::Bush,
        Look::Heather,
        Look::Rock,
        Look::Reeds,
    ] {
        let kind = match look {
            Look::Birch => Some(Kind::Birch),
            Look::Willow => Some(Kind::Willow),
            Look::Broadleaf => Some(Kind::Oak),
            Look::Bush => Some(Kind::Bilberry),
            Look::Reeds => Some(Kind::Reed),
            _ => None,
        };
        let month = day.month % 12;
        out.insert(
            look,
            Dress {
                leaves: kind.map_or(1.0, leaf),
                turning: kind.is_some_and(turn),
                snow,
                bloom: look == Look::Heather && (6..=8).contains(&month),
            },
        );
    }
    out
}

/// Everything that stands on the land on a day, back to front.
pub fn things(scene: &Scene, day: &Day, ground: &Ground) -> Vec<Thing> {
    let cell = scene.cell_m as f32;
    let n = scene.size;
    let mut out = Vec::new();
    // Trees and tall bushes where the sim grew them (the same stems the other views draw).
    for (k, s) in mesh::stems(scene, day).into_iter().enumerate() {
        let Some(look) = sprites::Look::of(s.kind) else {
            continue;
        };
        let seed = k as u64 * 7919 + s.kind as u64;
        let h = drawn_height(look, s.tall_m);
        let x = s.at[0] + cell / 2.0;
        let z = s.at[2] + cell / 2.0;
        if ground.depth_at(x, z) > 0.05 {
            continue;
        }
        out.push(Thing {
            x,
            z,
            look,
            variant: (hash(seed) * VARIANTS as f32) as u32,
            w: h * look.aspect() * (0.85 + 0.3 * hash(seed + 1)),
            h,
            mirror: hash(seed + 2) > 0.5,
        });
    }
    // Low bushes and reeds by how much of each cell they cover.
    if let Some(p) = &day.plants {
        for kind in ALL {
            let look = match Look::of(kind) {
                Some(l @ (Look::Bush | Look::Heather | Look::Reeds)) => l,
                _ => continue,
            };
            if kind.traits().layer == Layer::Canopy {
                continue;
            }
            for (i, v) in p.cover[kind as usize].iter().enumerate().take(n * n) {
                let share = v as f32 / 255.0;
                let want = share
                    * match look {
                        Look::Reeds => 5.0,
                        Look::Heather => 1.0,
                        _ => 2.0,
                    };
                let seed = (i as u64) << 10 | kind as u64;
                let count = want.floor() as u64 + u64::from(hash(seed) < want.fract());
                let (r, c) = (i / n, i % n);
                for j in 0..count {
                    let s = seed << 6 | j;
                    let x = (c as f32 + hash(s * 3 + 1)) * cell;
                    let z = (r as f32 + hash(s * 3 + 2)) * cell;
                    let d = ground.depth_at(x, z);
                    if look != Look::Reeds && d > -0.05 {
                        continue;
                    }
                    if look == Look::Reeds && !(-0.3..0.6).contains(&d) {
                        continue;
                    }
                    let h = match look {
                        Look::Reeds => 1.6,
                        Look::Heather => 0.9,
                        _ => kind.traits().tall_m.min(1.0) as f32,
                    } * (0.75 + 0.5 * hash(s * 3 + 3));
                    out.push(Thing {
                        x,
                        z,
                        look,
                        variant: (hash(s * 5) * VARIANTS as f32) as u32,
                        w: h * look.aspect(),
                        h,
                        mirror: hash(s * 7) > 0.5,
                    });
                }
            }
        }
    }
    // Rocks on bare bedrock.
    for i in 0..n * n {
        if !scene.outcrop[i] {
            continue;
        }
        let (r, c) = (i / n, i % n);
        for j in 0..2u64 {
            let s = (i as u64) << 4 | j | 1 << 40;
            if hash(s) < 0.3 {
                continue;
            }
            let x = (c as f32 + hash(s * 3 + 1)) * cell;
            let z = (r as f32 + hash(s * 3 + 2)) * cell;
            if ground.depth_at(x, z) > -0.02 {
                continue;
            }
            let h = 0.5 + 1.1 * hash(s * 3 + 3);
            out.push(Thing {
                x,
                z,
                look: Look::Rock,
                variant: (hash(s * 5) * VARIANTS as f32) as u32,
                w: h * Look::Rock.aspect(),
                h,
                mirror: hash(s * 7) > 0.5,
            });
        }
    }
    out.sort_by(|a, b| a.z.total_cmp(&b.z));
    out
}

/// Where the camera is and when it is.
#[derive(Clone, Copy, Debug)]
pub struct View {
    /// Metres from the north-west corner at the middle of the picture.
    pub centre: [f32; 2],
    /// Screen pixels per metre.
    pub ppm: f32,
    pub width: u32,
    pub height: u32,
    /// Local sun time.
    pub hour: f64,
    /// Seconds of animation (water, swaying).
    pub time: f32,
}

/// Colour the whole picture takes with the sun's height (radians): white-warm by day, gold
/// low, pink and violet at dusk, blue at night.
fn grade(elev: f32) -> [f32; 3] {
    let keys: [(f32, [f32; 3]); 5] = [
        (-0.2, [0.3, 0.34, 0.52]),
        (-0.04, [0.62, 0.52, 0.62]),
        (0.06, [1.04, 0.78, 0.6]),
        (0.3, [1.06, 0.95, 0.82]),
        (0.7, [1.04, 1.01, 0.95]),
    ];
    if elev <= keys[0].0 {
        return keys[0].1;
    }
    for w in keys.windows(2) {
        let ((a, ca), (b, cb)) = (w[0], w[1]);
        if elev <= b {
            let t = (elev - a) / (b - a);
            return std::array::from_fn(|i| ca[i] + (cb[i] - ca[i]) * t);
        }
    }
    keys[4].1
}

/// The frame's settings for the shader.
pub fn uniform(scene: &Scene, day: &Day, ground: &Ground, view: &View) -> Uniform {
    let (elev, az) = look::sun(scene.latitude as f64, day.day, view.hour);
    let dir = [az.sin() * elev.cos(), elev.sin(), az.cos() * elev.cos()];
    let strength = ((elev + 0.02) / 0.15).clamp(0.0, 1.0);
    let g = grade(elev);
    let warm = if elev < 0.3 {
        [1.08, 0.9, 0.7]
    } else {
        [1.04, 0.98, 0.9]
    };
    Uniform {
        cam: [view.centre[0], view.centre[1], view.ppm, TILT],
        screen: [
            view.width as f32,
            view.height as f32,
            view.time,
            ground.texel_m,
        ],
        sun: [dir[0], dir[1].max(0.05), dir[2], strength],
        grade: [g[0], g[1], g[2], ground.side as f32],
        light: [warm[0], warm[1], warm[2], 1.3],
    }
}

/// The sprites (and their shadows) for a list of things, in drawing order.
pub fn instances(things: &[Thing], atlas: &Atlas, ground: &Ground) -> Vec<Instance> {
    let (aw, ah) = (atlas.w as f32, atlas.h as f32);
    let mut out = Vec::with_capacity(things.len() * 2);
    for t in things {
        let shadow_size = if matches!(t.look, Look::Reeds) {
            t.w * 0.6
        } else {
            t.w * 0.75
        };
        out.push(Instance {
            foot: [t.x, t.z, 0.0, 0.0],
            size: [shadow_size, t.h, 0.0, 1.0],
            uv: [0.0; 4],
            tint: [1.0, 1.0, 1.0, 1.0],
        });
    }
    for (k, t) in things.iter().enumerate() {
        let s = atlas.slot(t.look, t.variant);
        let [x, y, w, h] = s.rect.map(|v| v as f32);
        // Things lower on the land sit a touch darker, as the light falls off into hollows.
        let hgt = ground.height_at(t.x, t.z);
        let dim = 0.94 + 0.06 * (hgt / 12.0).clamp(0.0, 1.0);
        let sway = matches!(t.look, Look::Rock)
            .then_some(0.0)
            .unwrap_or(hash(k as u64) * std::f32::consts::TAU);
        out.push(Instance {
            foot: [t.x, t.z, 0.0, sway],
            size: [t.w, t.h, if t.mirror { 1.0 } else { 0.0 }, 0.0],
            uv: [
                (x + 0.5) / aw,
                (y + 0.5) / ah,
                (x + w - 0.5) / aw,
                (y + h - 0.5) / ah,
            ],
            tint: [dim, dim, dim, 1.0],
        });
    }
    out
}

/// Draw one still and return it as RGBA rows.
pub fn still(grown: &Grown, view: &View) -> Result<Vec<u8>, String> {
    let t0 = std::time::Instant::now();
    let ground = Ground::new(&grown.scene, &grown.day);
    let things = things(&grown.scene, &grown.day, &ground);
    let atlas = Atlas::build(&dress(&grown.day));
    eprintln!(
        "soft view: ground {0}x{0}, {1} things, atlas {2}x{3}, made in {4:.2} s",
        ground.side,
        things.len(),
        atlas.w,
        atlas.h,
        t0.elapsed().as_secs_f32()
    );
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let (adapter, device, queue) = crate::gpu::open(&instance, None)?;
    eprintln!("drawing on {}", adapter.get_info().name);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let (width, height) = (view.width, view.height);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("still"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let target = texture.create_view(&Default::default());
    let mut renderer = render::Renderer::new(&device, &queue, format, &ground, &atlas);
    renderer.set_instances(&device, &queue, &instances(&things, &atlas, &ground));
    let u = uniform(&grown.scene, &grown.day, &ground, view);
    let row = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
        * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("still"),
        size: (row * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    renderer.draw(&queue, &mut encoder, &target, &u);
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |r| {
        r.expect("could not read the still back");
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| format!("waiting for the GPU: {e}"))?;
    let data = slice
        .get_mapped_range()
        .map_err(|e| format!("reading the still: {e}"))?;
    let mut out = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        let start = (y * row) as usize;
        out.extend_from_slice(&data[start..start + (width * 4) as usize]);
    }
    Ok(out)
}
