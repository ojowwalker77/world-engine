//! Turns one recorded day of the land into triangles: the ground, standing water and the
//! trees and bushes on it. Plain data, no GPU, so it is tested without a graphics card.
//!
//! This is a debug look: flat colours from the sim's own numbers, lit by one sun. How the
//! world finally looks is the renderer's business and is not decided here.

use bytemuck::{Pod, Zeroable};
use we_scene::{Day, Scene, Stand, water_class};
use we_world::life::plants::{Kind, Layer};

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

/// Colour of a cell's ground on the day, sRGB 0..255, before lighting.
fn ground_colour(scene: &Scene, frame: &[u8], snow: u8, i: usize) -> [f32; 3] {
    let bare = scene.top[i].map(|v| v as f32);
    let cover = frame[i * 4] as f32 / 255.0;
    let green = frame[i * 4 + 3] as f32 / 255.0;
    let leaf = mix([196.0, 164.0, 92.0], [92.0, 128.0, 60.0], green);
    let mut c = mix(bare, leaf, cover * 0.9);
    let water = frame[i * 4 + 1];
    if (water_class::MARSH..water_class::SALT).contains(&water) {
        c = mix(c, [70.0, 96.0, 70.0], 0.6);
    }
    if snow > 0 {
        c = mix(c, [236.0, 240.0, 244.0], 0.4 + 0.6 * snow as f32 / 255.0);
    }
    c
}

fn stand_colour(kind: Kind, layer: Layer) -> [f32; 3] {
    match kind {
        Kind::Birch => [128.0, 150.0, 70.0],
        Kind::ScotsPine => [52.0, 78.0, 48.0],
        Kind::NorwaySpruce => [34.0, 60.0, 42.0],
        _ if layer == Layer::Canopy => [62.0, 92.0, 50.0],
        _ => [104.0, 112.0, 62.0],
    }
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
    let month = day.month as usize % 12;
    let at = |r: usize, c: usize| -> [f32; 3] {
        [c as f32 * cell, scene.height[r * n + c], r as f32 * cell]
    };
    let mut mesh = Mesh::default();

    // Ground: a vertex on each cell centre, two triangles between each four.
    for r in 0..n.saturating_sub(1) {
        for c in 0..n.saturating_sub(1) {
            let quad = [(r, c), (r + 1, c), (r + 1, c + 1), (r, c + 1)];
            for tri in [[0, 1, 2], [0, 2, 3]] {
                let p = tri.map(|k| at(quad[k].0, quad[k].1));
                let normal = unit(cross(sub(p[1], p[0]), sub(p[2], p[0])));
                let v = |k: usize| {
                    let (rr, cc) = quad[tri[k]];
                    let i = rr * n + cc;
                    Vertex {
                        pos: p[k],
                        normal,
                        colour: linear(ground_colour(scene, &frame, snow[i], i)),
                    }
                };
                mesh.push_tri(v(0), v(1), v(2));
            }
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
            let colour = linear(mix([86.0, 120.0, 138.0], [40.0, 70.0, 96.0], deep));
            let v = |dx: f32, dz: f32| Vertex {
                pos: [x + dx, y, z + dz],
                normal: [0.0, 1.0, 0.0],
                colour,
            };
            mesh.push_tri(v(-h, -h), v(-h, h), v(h, h));
            mesh.push_tri(v(-h, -h), v(h, h), v(h, -h));
        }
    }

    // Bushes and trees: a four-sided cone per stand, as tall as its kind grows times its cover.
    for s in scene.stands(day) {
        push_stand(&mut mesh, scene, s);
    }
    mesh
}

fn push_stand(mesh: &mut Mesh, scene: &Scene, s: Stand) {
    let n = scene.size;
    let cell = scene.cell_m as f32;
    let i = s.cell as usize;
    let (r, c) = (i / n, i % n);
    let traits = s.kind.traits();
    let grown = 0.4 + 0.6 * s.size as f32 / 255.0;
    let tall = (traits.tall_m as f32 * grown).max(0.1);
    let ground = scene.height[i];
    let (x, z) = (c as f32 * cell, r as f32 * cell);
    let colour = linear(stand_colour(s.kind, traits.layer));
    // A crown: a four-sided double pyramid. Trees carry it on a bare trunk (the lower third
    // left open); low bushes sit on the ground.
    let tree = traits.layer == Layer::Canopy;
    let (low, high) = if tree {
        (ground + tall * 0.35, ground + tall)
    } else {
        (ground, ground + tall)
    };
    let widest = low + (high - low) * if tree { 0.35 } else { 0.25 };
    let half = cell * 0.55 * grown;
    let ring = [
        [x - half, widest, z],
        [x, widest, z + half],
        [x + half, widest, z],
        [x, widest, z - half],
    ];
    for tip in [[x, high, z], [x, low, z]] {
        for k in 0..4 {
            let (a, b) = (ring[k], ring[(k + 1) % 4]);
            let mut normal = unit(cross(sub(b, a), sub(tip, a)));
            if tip[1] < widest {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{WorldSpec, grow};

    fn small() -> crate::world::Grown {
        grow(WorldSpec {
            seed: 5,
            land: 48,
            days: 3,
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
        // Ground triangles come first and none of them faces down.
        let n = g.scene.size;
        let ground = (n - 1) * (n - 1) * 6;
        assert!(m.vertices[..ground].iter().all(|v| v.normal[1] > 0.0));
    }
}
