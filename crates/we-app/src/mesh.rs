//! Turns one recorded day of the land into triangles: the ground, standing water and the
//! trees and bushes on it. Plain data, no GPU, so it is tested without a graphics card.
//!
//! This is a debug look: flat colours from the sim's own numbers, lit by one sun. How the
//! world finally looks is the renderer's business and is not decided here.

use bytemuck::{Pod, Zeroable};
use we_scene::{Day, Scene, water_class};
use we_world::land::soil::SoilKind;
use we_world::life::plants::{ALL, Kind, Layer};

/// One corner of a triangle, in metres: x east, y up, z south.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    /// Linear RGB, 0..1.
    pub colour: [f32; 3],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl Mesh {
    fn push_tri(&mut self, a: Vertex, b: Vertex, c: Vertex) {
        let n = self.vertices.len() as u32;
        self.vertices.extend([a, b, c]);
        self.indices.extend([n, n + 1, n + 2]);
    }

    /// The box the mesh fills: lowest and highest corner.
    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for v in &self.vertices {
            for a in 0..3 {
                lo[a] = lo[a].min(v.pos[a]);
                hi[a] = hi[a].max(v.pos[a]);
            }
        }
        (lo, hi)
    }
}

fn linear(c: [f32; 3]) -> [f32; 3] {
    c.map(|v| {
        let s = v / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    })
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(a: [f32; 3]) -> [f32; 3] {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    if l == 0.0 {
        [0.0, 1.0, 0.0]
    } else {
        a.map(|v| v / l)
    }
}

/// Colour a ground-layer kind lends the cell it covers, sRGB 0..255, given how green the
/// season leaves it (0..1); `None` for the grasses, which take the meadow's green and straw.
fn ground_kind_colour(kind: Kind, green: f32) -> Option<[f32; 3]> {
    match kind {
        // Sedge and cotton grass: olive in summer, tawny after the frost.
        Kind::BogSedge => Some(mix([178.0, 140.0, 84.0], [138.0, 150.0, 76.0], green)),
        // Peat moss: rust red and ochre.
        Kind::PeatMoss => Some([172.0, 104.0, 64.0]),
        Kind::Moss => Some([96.0, 108.0, 58.0]),
        Kind::Reed => Some(mix([176.0, 156.0, 92.0], [124.0, 140.0, 70.0], green)),
        _ => None,
    }
}

/// Each cell's ground-layer colour mixed by the cover of each kind on it (sRGB, with the
/// share of that cover the grasses hold in the last channel), or `None` with no plants.
fn ground_tints(scene: &Scene, day: &Day, frame: &[u8]) -> Option<Vec<[f32; 4]>> {
    let p = day.plants.as_ref()?;
    let cells = scene.size * scene.size;
    let mut sum = vec![[0.0f32; 5]; cells];
    for kind in Layer::Ground.kinds() {
        for (i, v) in p.cover[*kind as usize].iter().enumerate().take(cells) {
            if v == 0 {
                continue;
            }
            let w = v as f32;
            let green = frame[i * 4 + 3] as f32 / 255.0;
            match ground_kind_colour(*kind, green) {
                Some(c) => (0..3).for_each(|j| sum[i][j] += c[j] * w),
                None => sum[i][3] += w,
            }
            sum[i][4] += w;
        }
    }
    Some(
        sum.into_iter()
            .map(|s| {
                let other = s[4] - s[3];
                if other <= 0.0 {
                    [0.0, 0.0, 0.0, 1.0]
                } else {
                    [s[0] / other, s[1] / other, s[2] / other, s[3] / s[4]]
                }
            })
            .collect(),
    )
}

/// Colour of a cell's ground on the day, sRGB 0..255, before lighting. `tint` is the cell's
/// entry from [`ground_tints`].
fn ground_colour(
    scene: &Scene,
    frame: &[u8],
    snow: u8,
    i: usize,
    tint: Option<[f32; 4]>,
) -> [f32; 3] {
    let bare = scene.top[i].map(|v| v as f32);
    let cover = frame[i * 4] as f32 / 255.0;
    let green = frame[i * 4 + 3] as f32 / 255.0;
    // Summer meadow green to late-summer straw.
    let mut leaf = mix([214.0, 176.0, 88.0], [118.0, 156.0, 62.0], green);
    if let Some([r, g, b, grass]) = tint {
        leaf = mix([r, g, b], leaf, grass);
    }
    // Forest floor and moss show through where little grass grows; clean sand shows as sand.
    let sand = scene.soil[i] == SoilKind::Sand as u8;
    let floor = mix(bare, [96.0, 108.0, 58.0], if sand { 0.0 } else { 0.55 });
    let mut c = mix(floor, leaf, cover);
    let water = frame[i * 4 + 1];
    if tint.is_none() && (water_class::MARSH..water_class::SALT).contains(&water) {
        c = mix(c, [86.0, 120.0, 70.0], 0.6);
    }
    if snow > 0 {
        c = mix(c, [240.0, 242.0, 248.0], 0.4 + 0.6 * snow as f32 / 255.0);
    }
    c
}

fn stand_colour(kind: Kind, layer: Layer) -> [f32; 3] {
    match kind {
        Kind::Birch => [150.0, 176.0, 64.0],
        Kind::ScotsPine => [70.0, 112.0, 72.0],
        Kind::NorwaySpruce => [36.0, 78.0, 58.0],
        Kind::Oak => [96.0, 130.0, 44.0],
        Kind::Willow => [148.0, 170.0, 110.0],
        _ if layer == Layer::Canopy => [86.0, 124.0, 52.0],
        _ => [120.0, 128.0, 60.0],
    }
}

/// Plants taller than this get their own stems; lower ones only colour the ground.
const STEM_MIN_M: f64 = 1.0;

/// A small fixed hash (SplitMix64) for scattering stems inside a cell. Drawing only: the
/// same world always scatters the same way, and nothing here feeds back into the sim.
fn scatter(mut z: u64) -> f32 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}

/// One plant standing on the land: where, what, and how big from its kind and age.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stem {
    pub kind: Kind,
    pub at: [f32; 3],
    pub tall_m: f32,
    pub wide_m: f32,
}

/// The stems of a day: on each cell, as many plants of each kind as its cover holds at the
/// crown width its age gives, scattered inside the cell.
pub fn stems(scene: &Scene, day: &Day) -> Vec<Stem> {
    let Some(p) = &day.plants else {
        return Vec::new();
    };
    let n = scene.size;
    let cell = scene.cell_m as f64;
    let mut out = Vec::new();
    for kind in ALL {
        let layer = kind.traits().layer;
        if layer == Layer::Ground || kind.traits().tall_m < STEM_MIN_M {
            continue;
        }
        let cover: Vec<u8> = p.cover[kind as usize].iter().collect();
        let age: Vec<u8> = p.age[kind as usize].iter().collect();
        for i in 0..n * n {
            let share = *cover.get(i).unwrap_or(&0) as f64 / 255.0;
            if share <= 0.0 {
                continue;
            }
            let (tall, wide) = kind.size_at(*age.get(i).unwrap_or(&0) as f64);
            if tall < STEM_MIN_M {
                continue;
            }
            // Crowns that fill `share` of the cell's ground.
            let crown = std::f64::consts::PI * (wide / 2.0).powi(2);
            let want = share * cell * cell / crown.max(0.05);
            let seed = (i as u64) << 8 | kind as u64;
            let count = want.floor() as u64 + u64::from((scatter(seed) as f64) < want.fract());
            let (r, c) = (i / n, i % n);
            for j in 0..count.min(64) {
                let k = seed << 8 | j;
                let x = (c as f64 + scatter(k * 3 + 1) as f64 - 0.5) * cell;
                let z = (r as f64 + scatter(k * 3 + 2) as f64 - 0.5) * cell;
                let vary = 0.85 + 0.3 * scatter(k * 3 + 3) as f64;
                out.push(Stem {
                    kind,
                    at: [x as f32, ground_at(scene, x as f32, z as f32), z as f32],
                    tall_m: (tall * vary) as f32,
                    wide_m: (wide * vary) as f32,
                });
            }
        }
    }
    out
}

/// Ground height anywhere, metres, read smoothly between cell centres.
fn ground_at(scene: &Scene, x: f32, z: f32) -> f32 {
    let n = scene.size;
    let cell = scene.cell_m as f32;
    let fx = (x / cell).clamp(0.0, (n - 1) as f32);
    let fz = (z / cell).clamp(0.0, (n - 1) as f32);
    let (c0, r0) = (fx.floor() as usize, fz.floor() as usize);
    let (c1, r1) = ((c0 + 1).min(n - 1), (r0 + 1).min(n - 1));
    let (tx, tz) = (fx - c0 as f32, fz - r0 as f32);
    let h = |r: usize, c: usize| scene.height[r * n + c];
    let top = h(r0, c0) + (h(r0, c1) - h(r0, c0)) * tx;
    let bot = h(r1, c0) + (h(r1, c1) - h(r1, c0)) * tx;
    top + (bot - top) * tz
}

/// Each cell's ground colour on the day, sRGB 0..255 before lighting: soil, the ground layer's
/// plants, heather and bilberry, and snow. `snow` is the day's snow per cell.
pub fn day_colours(scene: &Scene, day: &Day, frame: &[u8], snow: &[u8]) -> Vec<[f32; 3]> {
    let heath = low_shrub_cover(scene, day);
    let tints = ground_tints(scene, day, frame);
    (0..scene.size * scene.size)
        .map(|i| {
            let tint = tints.as_ref().map(|t| t[i]);
            let c = ground_colour(scene, frame, snow.get(i).copied().unwrap_or(0), i, tint);
            mix(c, [138.0, 86.0, 112.0], heath[i] as f32 / 255.0 * 0.55)
        })
        .collect()
}

/// How much of each cell the tree canopy covers, 0..1.
pub fn canopy_cover(scene: &Scene, day: &Day) -> Vec<f32> {
    let cells = scene.size * scene.size;
    let mut out = vec![0f32; cells];
    let Some(p) = &day.plants else { return out };
    for kind in Layer::Canopy.kinds() {
        for (o, v) in out.iter_mut().zip(p.cover[*kind as usize].iter()) {
            *o = (*o + v as f32 / 255.0).min(1.0);
        }
    }
    out
}

/// Build the triangles for one day.
pub fn build(scene: &Scene, day: &Day) -> Mesh {
    let n = scene.size;
    let cell = scene.cell_m as f32;
    let frame = scene.frame(day);
    let snow: Vec<u8> = {
        let mut s: Vec<u8> = day.snow.iter().collect();
        s.resize(n * n, 0);
        s
    };
    let heath: Vec<u8> = low_shrub_cover(scene, day);
    let tints = ground_tints(scene, day, &frame);
    let month = day.month as usize % 12;
    let mut mesh = Mesh::default();

    // Ground: one shared vertex on each cell centre, normals from the slope around it, so the
    // land reads as one smooth surface.
    let h = |r: usize, c: usize| scene.height[r.min(n - 1) * n + c.min(n - 1)];
    for r in 0..n {
        for c in 0..n {
            let i = r * n + c;
            let dx = h(r, c + 1) - h(r, c.saturating_sub(1));
            let dz = h(r + 1, c) - h(r.saturating_sub(1), c);
            let span = 2.0 * cell;
            let tint = tints.as_ref().map(|t| t[i]);
            let mut colour = ground_colour(scene, &frame, snow[i], i, tint);
            colour = mix(colour, [138.0, 86.0, 112.0], heath[i] as f32 / 255.0 * 0.55);
            mesh.vertices.push(Vertex {
                pos: [c as f32 * cell, scene.height[i], r as f32 * cell],
                normal: unit([-dx / span, 1.0, -dz / span]),
                colour: linear(colour),
            });
        }
    }
    for r in 0..n.saturating_sub(1) {
        for c in 0..n.saturating_sub(1) {
            let a = (r * n + c) as u32;
            let b = a + n as u32;
            mesh.indices.extend([a, b, b + 1, a, b + 1, a + 1]);
        }
    }

    // Standing water: a flat square over each wet cell at the water's own level.
    for r in 0..n {
        for c in 0..n {
            let i = r * n + c;
            let class = frame[i * 4 + 1];
            let depth = scene.level[i][month] as f32 / 100.0;
            if class < water_class::OPEN || depth <= 0.0 {
                continue;
            }
            let y = scene.height[i] + depth;
            let (x, z, h) = (c as f32 * cell, r as f32 * cell, cell / 2.0);
            let deep = (class - water_class::OPEN) as f32 / 127.0;
            let colour = linear(mix(
                [70.0, 128.0, 138.0],
                [22.0, 62.0, 92.0],
                deep.max(depth / 6.0).min(1.0),
            ));
            let v = |dx: f32, dz: f32| Vertex {
                pos: [x + dx, y, z + dz],
                normal: [0.0, 1.0, 0.0],
                colour,
            };
            mesh.push_tri(v(-h, -h), v(-h, h), v(h, h));
            mesh.push_tri(v(-h, -h), v(h, h), v(h, -h));
        }
    }

    push_skirt(&mut mesh, scene);
    push_rocks(&mut mesh, scene);
    push_reeds(&mut mesh, scene, day);
    push_sedge(&mut mesh, scene, day);
    for s in stems(scene, day) {
        push_stem(&mut mesh, s);
    }
    mesh
}

/// Cover of bushes too low to stand up on their own (heather, bilberry), 0..=255 per cell.
fn low_shrub_cover(scene: &Scene, day: &Day) -> Vec<u8> {
    let cells = scene.size * scene.size;
    let mut out = vec![0u8; cells];
    let Some(p) = &day.plants else { return out };
    for kind in ALL {
        let t = kind.traits();
        if t.layer == Layer::Ground || t.tall_m >= STEM_MIN_M {
            continue;
        }
        for (o, v) in out.iter_mut().zip(p.cover[kind as usize].iter()) {
            *o = o.saturating_add(v);
        }
    }
    out
}

/// The outline of a kind's crown: radius (as a share of half its crown width) at heights (as
/// shares of its height), from the crown's foot to its top. Below the foot is bare trunk.
fn profile(kind: Kind) -> &'static [(f32, f32)] {
    match kind {
        // A narrow, rounded crown over a long white trunk.
        Kind::Birch => &[
            (0.3, 0.2),
            (0.45, 0.75),
            (0.7, 0.8),
            (0.9, 0.45),
            (1.0, 0.0),
        ],
        // A bare trunk and a flat, spreading crown high up.
        Kind::ScotsPine => &[(0.62, 0.3), (0.72, 1.0), (0.88, 0.85), (1.0, 0.0)],
        // A dark cone from near the ground to a sharp top.
        Kind::NorwaySpruce => &[
            (0.05, 0.0),
            (0.1, 1.0),
            (0.45, 0.62),
            (0.8, 0.25),
            (1.0, 0.0),
        ],
        // A broad round crown on a short trunk.
        Kind::Oak => &[
            (0.3, 0.3),
            (0.45, 1.0),
            (0.75, 0.95),
            (0.95, 0.4),
            (1.0, 0.0),
        ],
        // A wide, low dome hanging down.
        Kind::Willow => &[(0.2, 0.7), (0.45, 1.0), (0.8, 0.85), (1.0, 0.0)],
        k if k.traits().layer == Layer::Canopy => {
            &[(0.3, 0.3), (0.5, 1.0), (0.85, 0.6), (1.0, 0.0)]
        }
        // Bushes: a low mound from the ground.
        _ => &[(0.0, 0.6), (0.4, 1.0), (1.0, 0.0)],
    }
}

/// A trunk and a crown turned from the kind's profile, eight-sided.
fn push_stem(mesh: &mut Mesh, s: Stem) {
    let [x, y, z] = s.at;
    let prof = profile(s.kind);
    let r = s.wide_m / 2.0;
    // No two trees quite alike: each stem's own shade and warmth, from where it stands.
    let seed = (s.at[0].to_bits() as u64) << 32 | s.at[2].to_bits() as u64;
    let shade = 0.8 + 0.4 * scatter(seed);
    let warm = scatter(seed ^ 0x5bd1) - 0.5;
    let base = stand_colour(s.kind, s.kind.traits().layer);
    let colour = linear([
        (base[0] * shade * (1.0 + 0.25 * warm)).min(255.0),
        (base[1] * shade).min(255.0),
        (base[2] * shade * (1.0 - 0.3 * warm)).min(255.0),
    ]);
    // Each kind's crown is a little lighter on top, so the sun reads on it.
    let crown_top = colour.map(|c| (c * 1.25).min(1.0));
    let sides = 8;
    let ring = |h: f32, w: f32| -> Vec<[f32; 3]> {
        (0..sides)
            .map(|k| {
                let a =
                    (k as f32 + 0.5 * (s.at[0] * 7.0).sin()) * std::f32::consts::TAU / sides as f32;
                [x + r * w * a.cos(), y + s.tall_m * h, z + r * w * a.sin()]
            })
            .collect()
    };
    let rings: Vec<Vec<[f32; 3]>> = prof.iter().map(|&(h, w)| ring(h, w)).collect();
    for (j, pair) in rings.windows(2).enumerate() {
        let shade = mix(colour, crown_top, (j as f32 + 1.0) / rings.len() as f32);
        for k in 0..sides {
            let (a, b) = (pair[0][k], pair[0][(k + 1) % sides]);
            let (c, d) = (pair[1][(k + 1) % sides], pair[1][k]);
            let centre = [x, (a[1] + c[1]) / 2.0, z];
            let mid = [
                (a[0] + b[0] + c[0] + d[0]) / 4.0,
                0.0,
                (a[2] + b[2] + c[2] + d[2]) / 4.0,
            ];
            let mut normal = unit(cross(sub(b, a), sub(d, a)));
            let out = sub([mid[0], centre[1], mid[2]], centre);
            if normal[0] * out[0] + normal[2] * out[2] < 0.0 {
                normal = normal.map(|v| -v);
            }
            let v = |p: [f32; 3]| Vertex {
                pos: p,
                normal,
                colour: shade,
            };
            mesh.push_tri(v(a), v(b), v(c));
            mesh.push_tri(v(a), v(c), v(d));
        }
    }
    // Close the crown's foot from below.
    let foot = &rings[0];
    let base = [x, foot[0][1], z];
    for k in 0..sides {
        let v = |p: [f32; 3]| Vertex {
            pos: p,
            normal: [0.0, -1.0, 0.0],
            colour,
        };
        mesh.push_tri(v(foot[(k + 1) % sides]), v(foot[k]), v(base));
    }
    // The trunk under the crown.
    let low = foot[0][1];
    if low - y > 0.3 {
        let t = (s.wide_m * 0.035).clamp(0.08, 0.35);
        let bark = linear(match s.kind {
            Kind::Birch => [236.0, 232.0, 220.0],
            Kind::ScotsPine => [176.0, 96.0, 56.0],
            _ => [96.0, 74.0, 56.0],
        });
        let corners = [[-t, -t], [t, -t], [t, t], [-t, t]];
        for k in 0..4 {
            let (p, q) = (corners[k], corners[(k + 1) % 4]);
            let normal = unit([(p[0] + q[0]) / 2.0, 0.0, (p[1] + q[1]) / 2.0]);
            let v = |px: f32, pz: f32, py: f32| Vertex {
                pos: [x + px, py, z + pz],
                normal,
                colour: bark,
            };
            mesh.push_tri(v(p[0], p[1], y), v(q[0], q[1], y), v(q[0], q[1], low));
            mesh.push_tri(v(p[0], p[1], y), v(q[0], q[1], low), v(p[0], p[1], low));
        }
    }
}

/// Bare rock at the surface as a few boulders per cell, grey from the rock itself.
fn push_rocks(mesh: &mut Mesh, scene: &Scene) {
    let n = scene.size;
    let cell = scene.cell_m as f32;
    for i in 0..n * n {
        if !scene.outcrop[i] {
            continue;
        }
        let (r, c) = (i / n, i % n);
        let colour = linear(mix(
            scene.side[i].map(|v| v as f32),
            [128.0, 126.0, 120.0],
            0.5,
        ));
        for j in 0..3u64 {
            let k = (i as u64) << 4 | j;
            let size = 0.5 + 1.3 * scatter(k * 5 + 1);
            let x = (c as f32 + scatter(k * 5 + 2) - 0.5) * cell;
            let z = (r as f32 + scatter(k * 5 + 3) - 0.5) * cell;
            let y = ground_at(scene, x, z) - size * 0.3;
            let tilt = scatter(k * 5 + 4) * 6.0;
            // A squat, faceted lump: a ring of six around a low top.
            let ring: Vec<[f32; 3]> = (0..6)
                .map(|m| {
                    let a = m as f32 * std::f32::consts::TAU / 6.0 + tilt;
                    let w = size * (0.8 + 0.4 * scatter(k * 31 + m as u64));
                    [x + w * a.cos(), y + size * 0.35, z + w * a.sin()]
                })
                .collect();
            let top = [x, y + size * 0.9, z];
            for m in 0..6 {
                let (a, b) = (ring[m], ring[(m + 1) % 6]);
                for (tip, up) in [(top, true), ([x, y - size * 0.2, z], false)] {
                    let mut normal = unit(cross(sub(b, a), sub(tip, a)));
                    if up != (normal[1] > 0.0) {
                        normal = normal.map(|v| -v);
                    }
                    let v = |p: [f32; 3]| Vertex {
                        pos: p,
                        normal,
                        colour,
                    };
                    mesh.push_tri(v(a), v(b), v(tip));
                }
            }
        }
    }
}

/// Reeds in shallow water and wet ground: tufts of thin blades, as many as their cover.
fn push_reeds(mesh: &mut Mesh, scene: &Scene, day: &Day) {
    let Some(p) = &day.plants else { return };
    let n = scene.size;
    let cell = scene.cell_m as f32;
    let colour = linear([178.0, 164.0, 74.0]);
    let month = day.month as usize % 12;
    for (i, v) in p.reed.iter().enumerate().take(n * n) {
        // Reeds stand in the shallows; where the water is deeper than they are tall, none show.
        let depth = scene.level[i][month] as f32 / 100.0;
        if depth > 1.2 {
            continue;
        }
        let tufts = (v as f32 / 255.0 * 10.0) as u64;
        let (r, c) = (i / n, i % n);
        for j in 0..tufts {
            let k = (i as u64) << 5 | j;
            let x = (c as f32 + scatter(k * 3 + 1) - 0.5) * cell;
            let z = (r as f32 + scatter(k * 3 + 2) - 0.5) * cell;
            let y = ground_at(scene, x, z);
            let tall = depth.max(0.0) + 0.9 + scatter(k * 3 + 3) * 0.8;
            let lean = scatter(k * 7) - 0.5;
            for a in [0.0f32, 2.1, 4.2] {
                let (dx, dz) = (a.cos() * 0.25, a.sin() * 0.25);
                let v = |p: [f32; 3]| Vertex {
                    pos: p,
                    normal: unit([dz, 0.6, -dx]),
                    colour,
                };
                mesh.push_tri(
                    v([x - dx, y, z - dz]),
                    v([x + dx, y, z + dz]),
                    v([x + lean, y + tall, z]),
                );
            }
        }
    }
}

/// Sedge and cotton grass on wet ground: short tufts, as many as their cover, tipped white
/// with cotton in early summer and tawny once the frost has turned them.
fn push_sedge(mesh: &mut Mesh, scene: &Scene, day: &Day) {
    let Some(p) = &day.plants else { return };
    let n = scene.size;
    let cell = scene.cell_m as f32;
    let month = day.month as usize % 12;
    let leafing = p.leafing[Kind::BogSedge as usize] as f32 / 255.0;
    let foot = linear(mix([170.0, 136.0, 80.0], [104.0, 124.0, 58.0], leafing));
    // Cotton grass heads stand white from June into August.
    let tip = if (5..=7).contains(&month) {
        linear([236.0, 232.0, 220.0])
    } else {
        linear(mix([196.0, 160.0, 100.0], [150.0, 160.0, 84.0], leafing))
    };
    for (i, v) in p.cover[Kind::BogSedge as usize]
        .iter()
        .enumerate()
        .take(n * n)
    {
        let tufts = (v as f32 / 255.0 * 6.0) as u64;
        let (r, c) = (i / n, i % n);
        for j in 0..tufts {
            let k = (i as u64) << 5 | j | 1 << 40;
            let x = (c as f32 + scatter(k * 3 + 1) - 0.5) * cell;
            let z = (r as f32 + scatter(k * 3 + 2) - 0.5) * cell;
            let y = ground_at(scene, x, z);
            let tall = 0.5 + scatter(k * 3 + 3) * 0.4;
            let lean = (scatter(k * 7) - 0.5) * 0.3;
            for a in [0.0f32, 2.1, 4.2] {
                let (dx, dz) = (a.cos() * 0.25, a.sin() * 0.25);
                let normal = unit([dz, 0.6, -dx]);
                let v = |pos: [f32; 3], colour: [f32; 3]| Vertex {
                    pos,
                    normal,
                    colour,
                };
                mesh.push_tri(
                    v([x - dx, y, z - dz], foot),
                    v([x + dx, y, z + dz], foot),
                    v([x + lean, y + tall, z], tip),
                );
            }
        }
    }
}

/// The diorama's sides: the land cut down to a flat foot, showing the rock under each edge cell.
fn push_skirt(mesh: &mut Mesh, scene: &Scene) {
    let n = scene.size;
    let cell = scene.cell_m as f32;
    let floor = scene.height.iter().copied().fold(f32::MAX, f32::min) - 4.0;
    let edge = (n - 1) as f32 * cell;
    let mut side = |a: (usize, usize), b: (usize, usize), normal: [f32; 3]| {
        let (ia, ib) = (a.0 * n + a.1, b.0 * n + b.1);
        let colour = linear(mix(
            scene.side[ia].map(|v| v as f32),
            [70.0, 52.0, 40.0],
            0.55,
        ));
        let pa = [a.1 as f32 * cell, scene.height[ia], a.0 as f32 * cell];
        let pb = [b.1 as f32 * cell, scene.height[ib], b.0 as f32 * cell];
        let v = |p: [f32; 3]| Vertex {
            pos: p,
            normal,
            colour,
        };
        let (fa, fb) = ([pa[0], floor, pa[2]], [pb[0], floor, pb[2]]);
        mesh.push_tri(v(pa), v(pb), v(fb));
        mesh.push_tri(v(pa), v(fb), v(fa));
    };
    let _ = edge;
    for k in 0..n - 1 {
        side((0, k), (0, k + 1), [0.0, 0.0, -1.0]);
        side((n - 1, k), (n - 1, k + 1), [0.0, 0.0, 1.0]);
        side((k, 0), (k + 1, 0), [-1.0, 0.0, 0.0]);
        side((k, n - 1), (k + 1, n - 1), [1.0, 0.0, 0.0]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{WorldSpec, grow};

    fn small() -> crate::world::Grown {
        grow(WorldSpec {
            seed: 5,
            land: 48,
            days: 3,
            sandbox: false,
            animals: false,
        })
    }

    #[test]
    fn ground_covers_every_cell_once() {
        let g = small();
        let m = build(&g.scene, &g.day);
        let n = g.scene.size;
        // At least the ground: two triangles per square between cell centres.
        assert!(m.indices.len() >= (n - 1) * (n - 1) * 6);
        assert_eq!(m.indices.len() % 3, 0);
        let (lo, hi) = m.bounds();
        let edge = (n - 1) as f32 * g.scene.cell_m as f32;
        assert!(lo[0] <= 0.0 && hi[0] >= edge - 0.01);
        assert!(lo[2] <= 0.0 && hi[2] >= edge - 0.01);
    }

    #[test]
    fn same_world_same_mesh() {
        let a = small();
        let b = small();
        assert_eq!(a.hash, b.hash);
        assert_eq!(build(&a.scene, &a.day), build(&b.scene, &b.day));
    }

    #[test]
    fn ground_faces_up_and_colours_are_in_range() {
        let g = small();
        let m = build(&g.scene, &g.day);
        for v in &m.vertices {
            assert!(v.colour.iter().all(|c| (0.0..=1.0).contains(c)));
            let len: f32 = v.normal.iter().map(|x| x * x).sum::<f32>().sqrt();
            assert!((len - 1.0).abs() < 1e-3);
        }
        // Ground vertices come first, one per cell, and none of them faces down.
        let n = g.scene.size;
        assert!(m.vertices[..n * n].iter().all(|v| v.normal[1] > 0.0));
    }
}
