//! Bodies built in code for the renderer's actors: a skeleton, skinned meshes for skin and
//! clothes, and the motions (walk, run, stand) worked out from the body's own leg length. The
//! result is a .glb file in memory, which the renderer reads like any other model; nothing is
//! loaded from disk.
//!
//! The skeleton follows the joint names the renderer knows (hips, spine, chest, neck, head,
//! shoulder, upperarm, forearm, hand, thigh, shin, foot, toe, with .L and .R), so its cloth,
//! wading and body proportions work on it. In the bind pose every joint is turned as the world
//! is, and every bone hangs or rises along y, so the renderer can stretch bones along y.

use std::f32::consts::PI;

/// The joints, each with its parent and its place relative to the parent in the bind pose.
pub struct Skeleton {
    pub names: Vec<&'static str>,
    pub parents: Vec<Option<usize>>,
    pub offsets: Vec<[f32; 3]>,
}

impl Skeleton {
    fn add(&mut self, name: &'static str, parent: Option<&str>, offset: [f32; 3]) {
        let parent = parent.map(|p| self.find(p));
        self.names.push(name);
        self.parents.push(parent);
        self.offsets.push(offset);
    }

    pub fn find(&self, name: &str) -> usize {
        self.names
            .iter()
            .position(|n| *n == name)
            .unwrap_or_else(|| panic!("no joint {name}"))
    }

    /// Where each joint is in the bind pose.
    pub fn bind(&self) -> Vec<[f32; 3]> {
        let mut out: Vec<[f32; 3]> = Vec::with_capacity(self.names.len());
        for (i, o) in self.offsets.iter().enumerate() {
            let base = self.parents[i].map_or([0.0; 3], |p| out[p]);
            out.push(add(base, *o));
        }
        out
    }

    /// A grown person, about 1.75 m, standing with the arms hanging.
    pub fn human() -> Skeleton {
        let mut s = Skeleton {
            names: vec![],
            parents: vec![],
            offsets: vec![],
        };
        s.add("hips", None, [0.0, 0.98, 0.0]);
        s.add("spine", Some("hips"), [0.0, 0.12, 0.0]);
        s.add("chest", Some("spine"), [0.0, 0.20, 0.0]);
        s.add("neck", Some("chest"), [0.0, 0.19, -0.01]);
        s.add("head", Some("neck"), [0.0, 0.11, 0.01]);
        for (side, x) in [("L", 1.0f32), ("R", -1.0)] {
            let n = |b: &str| -> &'static str { Box::leak(format!("{b}.{side}").into_boxed_str()) };
            s.add(n("shoulder"), Some("chest"), [0.05 * x, 0.15, -0.01]);
            s.add(n("upperarm"), Some(n("shoulder")), [0.135 * x, -0.02, 0.0]);
            s.add(n("forearm"), Some(n("upperarm")), [0.02 * x, -0.29, -0.01]);
            s.add(n("hand"), Some(n("forearm")), [0.005 * x, -0.25, 0.02]);
            s.add(n("thigh"), Some("hips"), [0.095 * x, -0.05, 0.0]);
            s.add(n("shin"), Some(n("thigh")), [0.0, -0.44, 0.01]);
            s.add(n("foot"), Some(n("shin")), [0.0, -0.42, -0.02]);
            s.add(n("toe"), Some(n("foot")), [0.0, -0.045, 0.13]);
        }
        s
    }
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm(a: [f32; 3]) -> [f32; 3] {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-9);
    scale(a, 1.0 / l)
}

/// One vertex of a skinned mesh.
#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    pub p: [f32; 3],
    pub n: [f32; 3],
    /// Linear colour, and roughness.
    pub c: [f32; 4],
    pub j: [u8; 4],
    pub w: [f32; 4],
}

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub name: String,
    pub v: Vec<Vertex>,
    pub i: Vec<u32>,
}

/// A cross-section of a tube: its centre, two half-widths along `u` and `v`, and which joints
/// carry it.
#[derive(Clone, Debug)]
pub struct Ring {
    pub at: [f32; 3],
    pub u: [f32; 3],
    pub v: [f32; 3],
    pub ru: f32,
    pub rv: f32,
    pub weights: Vec<(usize, f32)>,
    pub colour: [f32; 4],
}

impl Ring {
    /// A level ring around a vertical tube.
    pub fn level(
        at: [f32; 3],
        rx: f32,
        rz: f32,
        weights: Vec<(usize, f32)>,
        colour: [f32; 4],
    ) -> Ring {
        Ring {
            at,
            u: [1.0, 0.0, 0.0],
            v: [0.0, 0.0, 1.0],
            ru: rx,
            rv: rz,
            weights,
            colour,
        }
    }
}

const SIDES: usize = 14;

impl Mesh {
    pub fn new(name: &str) -> Mesh {
        Mesh {
            name: name.into(),
            ..Default::default()
        }
    }

    /// A tube through `rings`, closed at both ends when `caps`. The rings' `u` x `v` should point
    /// along the tube.
    pub fn tube(&mut self, rings: &[Ring], caps: bool) {
        let first = self.v.len() as u32;
        for r in rings {
            for k in 0..SIDES {
                let a = k as f32 / SIDES as f32 * 2.0 * PI;
                let (c, s) = (a.cos(), a.sin());
                let off = add(scale(r.u, c * r.ru), scale(r.v, s * r.rv));
                self.v.push(vertex(add(r.at, off), r));
            }
        }
        let n = SIDES as u32;
        for i in 0..rings.len() as u32 - 1 {
            for k in 0..n {
                let a = first + i * n + k;
                let b = first + i * n + (k + 1) % n;
                let c = a + n;
                let d = b + n;
                self.i.extend([a, c, b, b, c, d]);
            }
        }
        if caps {
            for (ring, at_end) in [(&rings[0], false), (&rings[rings.len() - 1], true)] {
                let centre = self.v.len() as u32;
                self.v.push(vertex(ring.at, ring));
                let base = if at_end {
                    first + (rings.len() as u32 - 1) * n
                } else {
                    first
                };
                for k in 0..n {
                    let (a, b) = (base + k, base + (k + 1) % n);
                    if at_end {
                        self.i.extend([centre, a, b]);
                    } else {
                        self.i.extend([centre, b, a]);
                    }
                }
            }
        }
    }

    /// An open sheet bent round like a tube, from angle `a0` to `a1` (radians, 0 along `u`,
    /// pi/2 along `v`), for capes and hoods.
    pub fn sheet(&mut self, rings: &[Ring], a0: f32, a1: f32) {
        let first = self.v.len() as u32;
        let n = SIDES as u32 + 1;
        for r in rings {
            for k in 0..n {
                let a = a0 + (a1 - a0) * k as f32 / (n - 1) as f32;
                let off = add(scale(r.u, a.cos() * r.ru), scale(r.v, a.sin() * r.rv));
                self.v.push(vertex(add(r.at, off), r));
            }
        }
        for i in 0..rings.len() as u32 - 1 {
            for k in 0..n - 1 {
                let a = first + i * n + k;
                let (b, c) = (a + 1, a + n);
                self.i.extend([a, c, b, b, c, c + 1]);
            }
        }
    }

    /// Darkens or tints vertices by a rule on their place.
    pub fn paint(&mut self, f: impl Fn([f32; 3]) -> Option<[f32; 4]>) {
        for v in &mut self.v {
            if let Some(c) = f(v.p) {
                v.c = c;
            }
        }
    }

    /// An egg: a stack of rings from bottom to top along y around `at`, radii `r` (x, y, z),
    /// shaped by `shape(t, angle) -> (radius scale, z push)` with t from 0 (bottom) to 1.
    pub fn blob(
        &mut self,
        at: [f32; 3],
        r: [f32; 3],
        weights: Vec<(usize, f32)>,
        colour: [f32; 4],
        shape: impl Fn(f32, f32) -> (f32, f32),
    ) {
        let first = self.v.len() as u32;
        let stacks = 10;
        let n = SIDES as u32;
        let ring = Ring::level(at, 0.0, 0.0, weights, colour);
        for s in 0..=stacks {
            let t = s as f32 / stacks as f32;
            let phi = PI * (1.0 - t);
            let y = at[1] + r[1] * phi.cos();
            let rad = phi.sin();
            for k in 0..SIDES {
                let a = k as f32 / SIDES as f32 * 2.0 * PI;
                let (sc, push) = shape(t, a);
                let p = [
                    at[0] + r[0] * rad * a.cos() * sc,
                    y,
                    at[2] + r[2] * rad * a.sin() * sc + push * rad,
                ];
                self.v.push(vertex(p, &ring));
            }
        }
        for s in 0..stacks {
            for k in 0..n {
                let a = first + s * n + k;
                let b = first + s * n + (k + 1) % n;
                self.i.extend([a, a + n, b, b, a + n, b + n]);
            }
        }
    }

    /// Normals from the faces around each vertex. Vertices at the same place share a normal,
    /// so seams do not show.
    pub fn smooth(&mut self) {
        let mut acc = vec![[0.0f32; 3]; self.v.len()];
        for t in self.i.chunks(3) {
            let (a, b, c) = (
                self.v[t[0] as usize].p,
                self.v[t[1] as usize].p,
                self.v[t[2] as usize].p,
            );
            let f = cross(sub(b, a), sub(c, a));
            for &k in t {
                acc[k as usize] = add(acc[k as usize], f);
            }
        }
        let key = |p: [f32; 3]| p.map(|x| (x * 2000.0).round() as i64);
        let mut by: std::collections::HashMap<[i64; 3], [f32; 3]> = Default::default();
        for (v, a) in self.v.iter().zip(&acc) {
            let e = by.entry(key(v.p)).or_insert([0.0; 3]);
            *e = add(*e, *a);
        }
        for v in &mut self.v {
            v.n = norm(by[&key(v.p)]);
        }
    }
}

fn vertex(p: [f32; 3], r: &Ring) -> Vertex {
    let mut j = [0u8; 4];
    let mut w = [0.0f32; 4];
    for (k, &(joint, weight)) in r.weights.iter().take(4).enumerate() {
        j[k] = joint as u8;
        w[k] = weight;
    }
    let total: f32 = w.iter().sum();
    let w = w.map(|x| x / total.max(1e-6));
    Vertex {
        p,
        n: [0.0, 1.0, 0.0],
        c: r.colour,
        j,
        w,
    }
}

// --- Motion ------------------------------------------------------------------------------------

/// A quaternion (x, y, z, w) turning `a` radians about an axis.
fn quat(axis: [f32; 3], a: f32) -> [f32; 4] {
    let s = (a / 2.0).sin();
    [axis[0] * s, axis[1] * s, axis[2] * s, (a / 2.0).cos()]
}
fn qmul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}
/// Pitch (x), then yaw (y) and roll (z), all in degrees.
fn turn(pitch: f32, yaw: f32, roll: f32) -> [f32; 4] {
    let r = PI / 180.0;
    qmul(
        quat([0.0, 1.0, 0.0], yaw * r),
        qmul(
            quat([0.0, 0.0, 1.0], roll * r),
            quat([1.0, 0.0, 0.0], pitch * r),
        ),
    )
}

/// A bump that peaks at `at` (cycle phase, wrapping) with a width.
fn bump(phase: f32, at: f32, width: f32) -> f32 {
    let mut d = (phase - at).rem_euclid(1.0);
    if d > 0.5 {
        d -= 1.0;
    }
    (-(d / width).powi(2)).exp()
}

/// One motion: keys of local turns for some joints, and of the hips' place, over one second.
pub struct Clip {
    pub name: &'static str,
    pub keys: usize,
    /// For each joint that moves, its turn at each key.
    pub turns: Vec<(usize, Vec<[f32; 4]>)>,
    pub hips: Vec<[f32; 3]>,
}

/// How a gait swings the body, in degrees and metres. Walk and run differ only in these numbers.
#[derive(Clone, Copy)]
pub struct Gait {
    /// Hip forward at heel strike and back at push-off.
    pub hip_front: f32,
    pub hip_back: f32,
    /// Knee bend as the leg swings through, and while it carries the body.
    pub knee_swing: f32,
    pub knee_load: f32,
    /// When the swing knee bends most.
    pub knee_peak: f32,
    /// How far the hips rise and sink each step, and sway to the side.
    pub bob: f32,
    pub sway: f32,
    pub pelvis_turn: f32,
    /// Lean of the trunk forward.
    pub lean: f32,
    pub arm_swing: f32,
    pub elbow: f32,
    /// In the air between steps (running): the hips are highest there, not over the foot.
    pub flight: bool,
}

pub const WALK: Gait = Gait {
    hip_front: 24.0,
    hip_back: 12.0,
    knee_swing: 62.0,
    knee_load: 14.0,
    knee_peak: 0.72,
    bob: 0.025,
    sway: 0.022,
    pelvis_turn: 5.0,
    lean: 3.0,
    arm_swing: 16.0,
    elbow: 18.0,
    flight: false,
};

pub const RUN: Gait = Gait {
    hip_front: 38.0,
    hip_back: 14.0,
    knee_swing: 105.0,
    knee_load: 38.0,
    knee_peak: 0.68,
    bob: 0.045,
    sway: 0.012,
    pelvis_turn: 8.0,
    lean: 10.0,
    arm_swing: 34.0,
    elbow: 85.0,
    flight: true,
};

/// A gait cycle: phase 0 is the left heel coming down, 0.5 the right.
pub fn gait(s: &Skeleton, name: &'static str, g: Gait, hips_y: f32) -> Clip {
    let keys = 32;
    let mut turns: Vec<(usize, Vec<[f32; 4]>)> = Vec::new();
    let mut put = |joint: &str, q: [f32; 4]| {
        let j = s.find(joint);
        match turns.iter_mut().find(|t| t.0 == j) {
            Some(t) => t.1.push(q),
            None => turns.push((j, vec![q])),
        }
    };
    let mut hips = Vec::new();
    for k in 0..=keys {
        let ph = k as f32 / keys as f32;
        let mut pelvis_yaw = 0.0;
        for (side, off, x) in [("L", 0.0f32, 1.0f32), ("R", 0.5, -1.0)] {
            let p = (ph + off).rem_euclid(1.0);
            // The thigh swings forward and back; a little past the strike it is furthest forward.
            let mid = (g.hip_front - g.hip_back) / 2.0;
            let amp = (g.hip_front + g.hip_back) / 2.0;
            let hip = mid + amp * (2.0 * PI * (p - 0.03)).cos();
            // The knee takes the body's weight just after strike, then folds in the swing.
            let knee = g.knee_load * bump(p, 0.14, 0.08)
                + g.knee_swing * bump(p, g.knee_peak, 0.11)
                + if g.flight { 12.0 } else { 3.0 };
            // The foot flexes up through stance and pushes off.
            let ankle =
                8.0 * bump(p, 0.42, 0.1) - 18.0 * bump(p, 0.6, 0.06) + 6.0 * bump(p, 0.85, 0.1);
            let toe = -25.0 * bump(p, 0.58, 0.06);
            put(&format!("thigh.{side}"), turn(-hip, 0.0, 2.0 * x));
            put(&format!("shin.{side}"), turn(knee, 0.0, 0.0));
            put(&format!("foot.{side}"), turn(-ankle, 0.0, 0.0));
            put(&format!("toe.{side}"), turn(toe, 0.0, 0.0));
            // The arm swings against the leg on its side; the elbow bends more going forward.
            let arm = -g.arm_swing * (2.0 * PI * (p - 0.05)).cos();
            let fwd = (-(2.0 * PI * p).cos()).max(0.0);
            put(&format!("upperarm.{side}"), turn(-arm, 0.0, -4.0 * x));
            put(
                &format!("forearm.{side}"),
                turn(-(g.elbow + 14.0 * fwd), 0.0, 0.0),
            );
            put(&format!("hand.{side}"), turn(-6.0, 0.0, 0.0));
            put(&format!("shoulder.{side}"), turn(0.0, 0.0, 0.0));
            if side == "L" {
                pelvis_yaw = g.pelvis_turn * (2.0 * PI * p).cos();
            }
        }
        // Hips: lowest when both feet are down, highest over one foot; running, highest in the air.
        let bob = if g.flight {
            g.bob * (4.0 * PI * (ph - 0.1)).cos()
        } else {
            -g.bob * (4.0 * PI * ph).cos()
        };
        let sway = g.sway * (2.0 * PI * (ph - 0.25)).sin();
        hips.push([sway, hips_y + bob - if g.flight { 0.03 } else { 0.0 }, 0.0]);
        let drop = 3.0 * (2.0 * PI * (ph - 0.25)).sin();
        put("hips", turn(g.lean * 0.3, pelvis_yaw, drop));
        put("spine", turn(g.lean * 0.4, -pelvis_yaw * 0.6, -drop * 0.6));
        put("chest", turn(g.lean * 0.3, -pelvis_yaw * 0.9, -drop * 0.3));
        // The head keeps looking ahead.
        put("neck", turn(-g.lean * 0.5, pelvis_yaw * 0.25, 0.0));
        put("head", turn(-g.lean * 0.4, pelvis_yaw * 0.25, 0.0));
    }
    Clip {
        name,
        keys,
        turns,
        hips,
    }
}

/// Standing, breathing, shifting the weight now and then: four seconds.
pub fn stand(s: &Skeleton, hips_y: f32) -> Clip {
    let keys = 32;
    let mut turns: Vec<(usize, Vec<[f32; 4]>)> = Vec::new();
    let mut hips = Vec::new();
    let mut put = |joint: &str, q: [f32; 4]| {
        let j = s.find(joint);
        match turns.iter_mut().find(|t| t.0 == j) {
            Some(t) => t.1.push(q),
            None => turns.push((j, vec![q])),
        }
    };
    for k in 0..=keys {
        let ph = k as f32 / keys as f32 * 2.0 * PI;
        let breath = (ph * 2.0).sin();
        let shift = ph.sin();
        hips.push([0.012 * shift, hips_y - 0.004, 0.0]);
        put("hips", turn(0.0, 0.0, 1.5 * shift));
        put("spine", turn(0.5 * breath, 0.0, -0.8 * shift));
        put("chest", turn(-0.8 * breath, 0.0, -0.6 * shift));
        put("neck", turn(1.0, 0.0, 0.0));
        put(
            "head",
            turn(2.0 + 0.6 * breath, 3.0 * (ph * 0.5).sin(), 0.0),
        );
        for (side, x) in [("L", 1.0f32), ("R", -1.0)] {
            // The leg that takes the weight straightens; the other bends a little.
            let load = if x > 0.0 { shift } else { -shift };
            put(
                &format!("thigh.{side}"),
                turn(-2.0 - 2.0 * load.min(0.0), 0.0, 2.5 * x - 1.5 * shift),
            );
            put(
                &format!("shin.{side}"),
                turn(3.0 - 4.0 * load.min(0.0), 0.0, 0.0),
            );
            put(&format!("foot.{side}"), turn(-1.0, 0.0, 0.0));
            put(
                &format!("upperarm.{side}"),
                turn(-3.0 - 1.0 * breath, 0.0, -4.0 * x),
            );
            put(&format!("forearm.{side}"), turn(-12.0, 0.0, 0.0));
            put(&format!("hand.{side}"), turn(-5.0, 0.0, 0.0));
        }
    }
    Clip {
        name: "stand",
        keys,
        turns,
        hips,
    }
}

/// Bent at the hips to the ground, picking: two seconds of reaching.
pub fn stoop(s: &Skeleton, hips_y: f32) -> Clip {
    let keys = 16;
    let mut turns: Vec<(usize, Vec<[f32; 4]>)> = Vec::new();
    let mut hips = Vec::new();
    let mut put = |joint: &str, q: [f32; 4]| {
        let j = s.find(joint);
        match turns.iter_mut().find(|t| t.0 == j) {
            Some(t) => t.1.push(q),
            None => turns.push((j, vec![q])),
        }
    };
    for k in 0..=keys {
        let ph = k as f32 / keys as f32 * 2.0 * PI;
        let reach = ph.sin();
        hips.push([0.0, hips_y - 0.06, -0.05]);
        put("hips", turn(28.0, 0.0, 0.0));
        put("spine", turn(26.0, 4.0 * reach, 0.0));
        put("chest", turn(18.0, 4.0 * reach, 0.0));
        put("neck", turn(-18.0, 0.0, 0.0));
        put("head", turn(-12.0, 0.0, 0.0));
        for (side, x) in [("L", 1.0f32), ("R", -1.0)] {
            put(&format!("thigh.{side}"), turn(-12.0, 0.0, 3.0 * x));
            put(&format!("shin.{side}"), turn(18.0, 0.0, 0.0));
            put(&format!("foot.{side}"), turn(-8.0, 0.0, 0.0));
            let r = if x > 0.0 { reach } else { -reach };
            put(
                &format!("upperarm.{side}"),
                turn(-25.0 - 15.0 * r, 0.0, -6.0 * x),
            );
            put(&format!("forearm.{side}"), turn(-20.0 + 10.0 * r, 0.0, 0.0));
        }
    }
    Clip {
        name: "stoop",
        keys,
        turns,
        hips,
    }
}

// --- People ------------------------------------------------------------------------------------

/// sRGB to linear, with roughness.
fn col(r: u8, g: u8, b: u8, rough: f32) -> [f32; 4] {
    let l = |c: u8| {
        let c = c as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    [l(r), l(g), l(b), rough]
}

pub const WHITE_CLOTH: [f32; 4] = [0.8, 0.8, 0.8, 0.8];

/// The cut of a person, for meshes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cut {
    Man,
    Woman,
}

/// Everything a person of one cut can wear, built on the human skeleton: skin (head, neck,
/// hands), legs, shoes, a tunic or a dress and apron, a belt, a cloak, hair.
pub fn person(cut: Cut, bold: bool) -> (Skeleton, Vec<Mesh>, Vec<Clip>) {
    let s = Skeleton::human();
    let b = s.bind();
    let at = |n: &str| b[s.find(n)];
    let j = |n: &str| s.find(n);
    let skin = col(214, 170, 140, 0.55);
    let cloth = WHITE_CLOTH;
    let leather = [0.85, 0.85, 0.85, 0.55];
    let female = cut == Cut::Woman;
    let mut meshes = Vec::new();

    // Head: an egg a little deeper than wide, the jaw narrower, a nose.
    let mut m = Mesh::new("skin");
    let head = add(at("head"), [0.0, 0.05, 0.015]);
    m.blob(
        head,
        [0.073, 0.112, 0.092],
        vec![(j("head"), 1.0)],
        skin,
        |t, a| {
            let jaw = if t < 0.4 { 0.78 + 0.55 * t } else { 1.0 };
            let front = a.sin().max(0.0);
            let nose = if (0.38..0.55).contains(&t) {
                0.022 * front.powi(12)
            } else {
                0.0
            };
            (jaw, nose + 0.01 * front * (t < 0.35) as i32 as f32)
        },
    );
    // Neck.
    let neck = at("neck");
    m.tube(
        &[
            Ring::level(
                add(neck, [0.0, -0.04, 0.0]),
                0.05,
                0.05,
                vec![(j("chest"), 0.6), (j("neck"), 0.4)],
                skin,
            ),
            Ring::level(
                add(neck, [0.0, 0.08, 0.005]),
                0.045,
                0.048,
                vec![(j("neck"), 0.5), (j("head"), 0.5)],
                skin,
            ),
        ],
        false,
    );
    // Hands, a little mitten each.
    for side in ["L", "R"] {
        let h = at(&format!("hand.{side}"));
        m.blob(
            add(h, [0.0, -0.07, 0.0]),
            [0.035, 0.08, 0.022],
            vec![(j(&format!("hand.{side}")), 1.0)],
            skin,
            |_, _| (1.0, 0.0),
        );
    }
    // The face: shadowed eyes under the brow, warmer cheeks, nose and lips.
    let eye = col(120, 84, 70, 0.5);
    let warm = col(206, 140, 116, 0.55);
    let lips = col(170, 100, 90, 0.5);
    m.paint(|p| {
        let d = sub(p, head);
        if d[2] < 0.04 {
            return None;
        }
        let (x, y) = (d[0].abs(), d[1]);
        if (0.012..0.034).contains(&y) && (0.012..0.05).contains(&x) {
            Some(eye)
        } else if (-0.05..-0.035).contains(&y) && x < 0.025 {
            Some(lips)
        } else if (-0.03..0.01).contains(&y) && (0.025..0.06).contains(&x) {
            Some(warm)
        } else {
            None
        }
    });
    m.smooth();
    meshes.push(m);

    // Legs: trousers on men, stockings under the dress on women, to the ankle.
    let mut m = Mesh::new("legs");
    for side in ["L", "R"] {
        let (th, sh, ft) = (
            at(&format!("thigh.{side}")),
            at(&format!("shin.{side}")),
            at(&format!("foot.{side}")),
        );
        let (jt, js, jf) = (
            j(&format!("thigh.{side}")),
            j(&format!("shin.{side}")),
            j(&format!("foot.{side}")),
        );
        let lean = |p: [f32; 3], dx: f32| add(p, [dx * th[0].signum(), 0.0, 0.0]);
        m.tube(
            &[
                Ring::level(
                    lean(add(th, [0.0, 0.08, 0.0]), -0.015),
                    0.10,
                    0.11,
                    vec![(j("hips"), 0.7), (jt, 0.3)],
                    cloth,
                ),
                Ring::level(
                    add(th, [0.0, -0.06, 0.0]),
                    0.085,
                    0.09,
                    vec![(jt, 1.0)],
                    cloth,
                ),
                Ring::level(
                    add(th, [0.0, -0.28, 0.0]),
                    0.068,
                    0.072,
                    vec![(jt, 1.0)],
                    cloth,
                ),
                Ring::level(
                    add(sh, [0.0, 0.03, 0.0]),
                    0.055,
                    0.058,
                    vec![(jt, 0.5), (js, 0.5)],
                    cloth,
                ),
                Ring::level(
                    add(sh, [0.0, -0.12, -0.01]),
                    0.054,
                    0.062,
                    vec![(js, 1.0)],
                    cloth,
                ),
                Ring::level(
                    add(sh, [0.0, -0.30, 0.0]),
                    0.04,
                    0.042,
                    vec![(js, 1.0)],
                    cloth,
                ),
                Ring::level(
                    add(ft, [0.0, 0.04, 0.0]),
                    0.04,
                    0.042,
                    vec![(js, 0.6), (jf, 0.4)],
                    cloth,
                ),
            ],
            false,
        );
    }
    m.smooth();
    meshes.push(m);

    // Shoes: turnshoes along the foot.
    let mut m = Mesh::new("shoes");
    for side in ["L", "R"] {
        let ft = at(&format!("foot.{side}"));
        let (jf, jt) = (j(&format!("foot.{side}")), j(&format!("toe.{side}")));
        let ring = |z: f32, y: f32, rx: f32, ry: f32, w: Vec<(usize, f32)>| Ring {
            at: [ft[0], y, ft[2] + z],
            u: [1.0, 0.0, 0.0],
            v: [0.0, 1.0, 0.0],
            ru: rx,
            rv: ry,
            weights: w,
            colour: leather,
        };
        m.tube(
            &[
                ring(-0.06, 0.045, 0.03, 0.035, vec![(jf, 1.0)]),
                ring(-0.035, 0.06, 0.045, 0.058, vec![(jf, 1.0)]),
                ring(0.04, 0.045, 0.048, 0.042, vec![(jf, 1.0)]),
                ring(0.11, 0.032, 0.045, 0.03, vec![(jf, 0.4), (jt, 0.6)]),
                ring(0.17, 0.025, 0.03, 0.02, vec![(jt, 1.0)]),
            ],
            true,
        );
    }
    m.smooth();
    meshes.push(m);

    // The main garment: a tunic to mid-thigh, or a dress to the ankle; long sleeves either way.
    let mut m = Mesh::new("garment");
    let hips = at("hips");
    let (jh, jsp, jc) = (j("hips"), j("spine"), j("chest"));
    let hem_y = if female { 0.07 } else { 0.50 };
    let mut rings = vec![];
    // Skirt from hem to waist: wide enough to clear the legs as they swing.
    let skirt = |y: f32| -> (f32, f32) {
        let t = ((0.95 - y) / (0.95 - hem_y)).clamp(0.0, 1.0);
        let base = if female { (0.19, 0.15) } else { (0.185, 0.14) };
        (
            base.0 + 0.09 * t + if female { 0.05 * t * t } else { 0.0 },
            base.1 + 0.08 * t,
        )
    };
    let steps = if female { 6 } else { 3 };
    for k in 0..=steps {
        let y = hem_y + (0.92 - hem_y) * k as f32 / steps as f32;
        let (rx, rz) = skirt(y);
        rings.push(Ring::level([0.0, y, 0.0], rx, rz, vec![(jh, 1.0)], cloth));
    }
    let chest_r = if female { (0.17, 0.12) } else { (0.185, 0.122) };
    for (y, rx, rz, w) in [
        (1.04, 0.165, 0.112, vec![(jh, 0.5), (jsp, 0.5)]),
        (1.18, 0.168, 0.115, vec![(jsp, 1.0)]),
        (1.30, chest_r.0, chest_r.1, vec![(jsp, 0.4), (jc, 0.6)]),
        (1.42, 0.17, 0.11, vec![(jc, 1.0)]),
        (1.47, 0.11, 0.08, vec![(jc, 1.0)]),
        (1.50, 0.062, 0.058, vec![(jc, 0.7), (j("neck"), 0.3)]),
    ] {
        rings.push(Ring::level([0.0, y, -0.01 + hips[2]], rx, rz, w, cloth));
    }
    m.tube(&rings, false);
    // Sleeves from the shoulder to the wrist.
    for side in ["L", "R"] {
        let (ua, fa, ha) = (
            at(&format!("upperarm.{side}")),
            at(&format!("forearm.{side}")),
            at(&format!("hand.{side}")),
        );
        let (ju, jf, jsh) = (
            j(&format!("upperarm.{side}")),
            j(&format!("forearm.{side}")),
            j(&format!("shoulder.{side}")),
        );
        let x = ua[0].signum();
        m.tube(
            &[
                Ring::level(
                    add(ua, [-0.03 * x, 0.05, 0.0]),
                    0.06,
                    0.065,
                    vec![(jsh, 0.5), (jc, 0.5)],
                    cloth,
                ),
                Ring::level(
                    add(ua, [0.0, -0.02, 0.0]),
                    0.058,
                    0.06,
                    vec![(ju, 0.8), (jsh, 0.2)],
                    cloth,
                ),
                Ring::level(
                    add(ua, [0.005 * x, -0.16, 0.0]),
                    0.05,
                    0.052,
                    vec![(ju, 1.0)],
                    cloth,
                ),
                Ring::level(fa, 0.045, 0.048, vec![(ju, 0.5), (jf, 0.5)], cloth),
                Ring::level(
                    add(fa, [0.0, -0.12, 0.005]),
                    0.042,
                    0.042,
                    vec![(jf, 1.0)],
                    cloth,
                ),
                Ring::level(
                    add(ha, [0.0, 0.03, 0.0]),
                    0.036,
                    0.034,
                    vec![(jf, 1.0)],
                    cloth,
                ),
            ],
            false,
        );
    }
    m.smooth();
    meshes.push(m);

    // A belt, or the apron dress over the dress on women.
    let mut m = Mesh::new("over");
    if female {
        let mut rings = vec![];
        for k in 0..=5 {
            let y = 0.18 + (1.36 - 0.18) * k as f32 / 5.0;
            let (rx, rz) = if y < 0.95 { skirt(y) } else { (0.172, 0.122) };
            let w = if y < 1.0 {
                vec![(jh, 1.0)]
            } else {
                vec![(jsp, 0.5), (jc, 0.5)]
            };
            rings.push(Ring::level(
                [0.0, y, -0.01],
                rx + 0.008,
                rz + 0.008,
                w,
                cloth,
            ));
        }
        m.tube(&rings, false);
    } else {
        m.tube(
            &[
                Ring::level([0.0, 0.93, -0.01], 0.172, 0.127, vec![(jh, 1.0)], leather),
                Ring::level(
                    [0.0, 0.98, -0.01],
                    0.170,
                    0.125,
                    vec![(jh, 0.7), (jsp, 0.3)],
                    leather,
                ),
            ],
            false,
        );
    }
    m.smooth();
    meshes.push(m);

    // Hair: a full cap over the crown, back and sides to the ears, a fringe; women wear it
    // long down the back, men cut at the neck and a beard.
    let mut m = Mesh::new("hair");
    let hc = [1.0, 1.0, 1.0, 0.7];
    m.blob(
        add(head, [0.0, 0.016, -0.006]),
        [0.082, 0.112, 0.099],
        vec![(j("head"), 1.0)],
        hc,
        |t, a| {
            let front = a.sin();
            // Over the face it stays inside the head, so only the hairline shows.
            let face = if front > 0.35 && t < 0.78 { 0.82 } else { 1.0 };
            let nape = if front < -0.2 {
                1.0
            } else if t < 0.42 {
                0.85
            } else {
                1.0
            };
            (face * nape, 0.0)
        },
    );
    if female {
        // Long hair gathered down the back.
        m.tube(
            &[
                Ring::level(
                    add(head, [0.0, -0.02, -0.065]),
                    0.07,
                    0.04,
                    vec![(j("head"), 1.0)],
                    hc,
                ),
                Ring::level(
                    add(head, [0.0, -0.13, -0.09]),
                    0.06,
                    0.035,
                    vec![(j("neck"), 0.5), (jc, 0.5)],
                    hc,
                ),
                Ring::level([0.0, 1.32, -0.135], 0.045, 0.025, vec![(jc, 1.0)], hc),
                Ring::level([0.0, 1.22, -0.14], 0.02, 0.012, vec![(jc, 1.0)], hc),
            ],
            true,
        );
    } else {
        // Beard: a wedge under the jaw and on the cheeks.
        m.blob(
            add(head, [0.0, -0.075, 0.035]),
            [0.062, 0.06, 0.058],
            vec![(j("head"), 1.0)],
            hc,
            |t, a| {
                let front = a.sin();
                (
                    if front < -0.1 { 0.5 } else { 1.0 } * (0.55 + 0.45 * t),
                    0.0,
                )
            },
        );
    }
    m.smooth();
    meshes.push(m);

    // A wool cloak pinned at the right shoulder, falling down the back and sides to the knee,
    // open in front.
    let mut m = Mesh::new("cloak");
    let mut rings = vec![];
    for (y, rx, rz) in [
        (0.52, 0.31, 0.24),
        (0.8, 0.27, 0.205),
        (1.1, 0.245, 0.18),
        (1.32, 0.235, 0.16),
        (1.45, 0.17, 0.115),
        (1.5, 0.09, 0.075),
    ] {
        let w = if y > 1.1 {
            vec![(jc, 1.0)]
        } else {
            vec![(jsp, 0.5), (jh, 0.5)]
        };
        rings.push(Ring::level([0.0, y, -0.025], rx, rz, w, cloth));
    }
    // From the left front round the back to the right front (front is +z = pi/2).
    m.sheet(&rings, PI * 0.5 + 0.55, PI * 2.5 - 0.55);
    m.smooth();
    meshes.push(m);

    let hips_y = s.offsets[0][1];
    // Bold: the same motion pushed so it reads from far away, as animators do: more swing,
    // more bob, the body turning into each step.
    let push = |g: Gait, k: f32| Gait {
        arm_swing: g.arm_swing * k,
        bob: g.bob * k,
        pelvis_turn: g.pelvis_turn * k,
        sway: g.sway * k,
        lean: g.lean * k,
        hip_front: g.hip_front * (1.0 + (k - 1.0) * 0.4),
        ..g
    };
    let k = if bold { 1.5 } else { 1.0 };
    let clips = vec![
        gait(&s, "walk", push(WALK, k), hips_y),
        gait(&s, "run", push(RUN, k), hips_y),
        stand(&s, hips_y),
        stoop(&s, hips_y),
    ];
    (s, meshes, clips)
}

// --- glb ---------------------------------------------------------------------------------------

/// Writes a skinned .glb: the skeleton's joints as nodes, each mesh as a node bound to them, and
/// the clips as animations.
pub fn glb(s: &Skeleton, meshes: &[Mesh], clips: &[Clip]) -> Vec<u8> {
    let mut bin: Vec<u8> = Vec::new();
    let mut views = Vec::new();
    let mut accessors = Vec::new();
    let mut push = |bytes: &[u8], count: usize, kind: u32, ty: &str, extra: String| -> usize {
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        views.push(format!(
            r#"{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#,
            bin.len(),
            bytes.len()
        ));
        bin.extend_from_slice(bytes);
        accessors.push(format!(
            r#"{{"bufferView":{},"byteOffset":0,"componentType":{kind},"count":{count},"type":"{ty}"{extra}}}"#,
            views.len() - 1
        ));
        accessors.len() - 1
    };
    let f32s = |v: &[f32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
    let bind = s.bind();
    let joints = s.names.len();
    // Nodes: joints first, then meshes.
    let mut nodes = Vec::new();
    for i in 0..joints {
        let children: Vec<String> = (0..joints)
            .filter(|&c| s.parents[c] == Some(i))
            .map(|c| c.to_string())
            .collect();
        let o = s.offsets[i];
        let kids = if children.is_empty() {
            String::new()
        } else {
            format!(r#","children":[{}]"#, children.join(","))
        };
        nodes.push(format!(
            r#"{{"name":"{}","translation":[{},{},{}],"rotation":[0,0,0,1]{kids}}}"#,
            s.names[i], o[0], o[1], o[2]
        ));
    }
    let unbind: Vec<f32> = bind
        .iter()
        .flat_map(|p| {
            [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -p[0], -p[1], -p[2],
                1.0,
            ]
        })
        .collect();
    let ibm = push(&f32s(&unbind), joints, 5126, "MAT4", String::new());
    let mut mesh_json = Vec::new();
    for (k, m) in meshes.iter().enumerate() {
        let pos: Vec<f32> = m.v.iter().flat_map(|v| v.p).collect();
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for v in &m.v {
            for a in 0..3 {
                lo[a] = lo[a].min(v.p[a]);
                hi[a] = hi[a].max(v.p[a]);
            }
        }
        let p = push(
            &f32s(&pos),
            m.v.len(),
            5126,
            "VEC3",
            format!(
                r#","min":[{},{},{}],"max":[{},{},{}]"#,
                lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]
            ),
        );
        let n = push(
            &f32s(&m.v.iter().flat_map(|v| v.n).collect::<Vec<_>>()),
            m.v.len(),
            5126,
            "VEC3",
            String::new(),
        );
        let c = push(
            &f32s(&m.v.iter().flat_map(|v| v.c).collect::<Vec<_>>()),
            m.v.len(),
            5126,
            "VEC4",
            String::new(),
        );
        let jb: Vec<u8> = m.v.iter().flat_map(|v| v.j).collect();
        let jj = push(&jb, m.v.len(), 5121, "VEC4", String::new());
        let w = push(
            &f32s(&m.v.iter().flat_map(|v| v.w).collect::<Vec<_>>()),
            m.v.len(),
            5126,
            "VEC4",
            String::new(),
        );
        let ib: Vec<u8> = m.i.iter().flat_map(|x| x.to_le_bytes()).collect();
        let ii = push(&ib, m.i.len(), 5125, "SCALAR", String::new());
        mesh_json.push(format!(
            r#"{{"name":"{}","primitives":[{{"attributes":{{"POSITION":{p},"NORMAL":{n},"COLOR_0":{c},"JOINTS_0":{jj},"WEIGHTS_0":{w}}},"indices":{ii}}}]}}"#,
            m.name
        ));
        nodes.push(format!(r#"{{"name":"{}","mesh":{k},"skin":0}}"#, m.name));
    }
    let mut anims = Vec::new();
    for clip in clips {
        let times: Vec<f32> = (0..=clip.keys)
            .map(|k| k as f32 / clip.keys as f32)
            .collect();
        let t = push(
            &f32s(&times),
            times.len(),
            5126,
            "SCALAR",
            r#","min":[0],"max":[1]"#.into(),
        );
        let mut samplers = Vec::new();
        let mut channels = Vec::new();
        for (joint, qs) in &clip.turns {
            let out = push(
                &f32s(&qs.iter().flatten().copied().collect::<Vec<_>>()),
                qs.len(),
                5126,
                "VEC4",
                String::new(),
            );
            channels.push(format!(
                r#"{{"sampler":{},"target":{{"node":{joint},"path":"rotation"}}}}"#,
                samplers.len()
            ));
            samplers.push(format!(r#"{{"input":{t},"output":{out}}}"#));
        }
        let out = push(
            &f32s(&clip.hips.iter().flatten().copied().collect::<Vec<_>>()),
            clip.hips.len(),
            5126,
            "VEC3",
            String::new(),
        );
        channels.push(format!(
            r#"{{"sampler":{},"target":{{"node":0,"path":"translation"}}}}"#,
            samplers.len()
        ));
        samplers.push(format!(r#"{{"input":{t},"output":{out}}}"#));
        anims.push(format!(
            r#"{{"name":"{}","samplers":[{}],"channels":[{}]}}"#,
            clip.name,
            samplers.join(","),
            channels.join(",")
        ));
    }
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let all_joints: Vec<String> = (0..joints).map(|i| i.to_string()).collect();
    let scene_nodes: Vec<String> = std::iter::once("0".to_string())
        .chain((joints..nodes.len()).map(|i| i.to_string()))
        .collect();
    let json = format!(
        r#"{{"asset":{{"version":"2.0","generator":"we-app body"}},"scene":0,"scenes":[{{"nodes":[{}]}}],"nodes":[{}],"meshes":[{}],"skins":[{{"joints":[{}],"inverseBindMatrices":{ibm}}}],"animations":[{}],"accessors":[{}],"bufferViews":[{}],"buffers":[{{"byteLength":{}}}]}}"#,
        scene_nodes.join(","),
        nodes.join(","),
        mesh_json.join(","),
        all_joints.join(","),
        anims.join(","),
        accessors.join(","),
        views.join(","),
        bin.len()
    );
    let mut json = json.into_bytes();
    while json.len() % 4 != 0 {
        json.push(b' ');
    }
    let total = 12 + 8 + json.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend(0x4654_6c67u32.to_le_bytes());
    out.extend(2u32.to_le_bytes());
    out.extend((total as u32).to_le_bytes());
    out.extend((json.len() as u32).to_le_bytes());
    out.extend(0x4E4F_534Au32.to_le_bytes());
    out.extend(&json);
    out.extend((bin.len() as u32).to_le_bytes());
    out.extend(0x004E_4942u32.to_le_bytes());
    out.extend(&bin);
    out
}

// --- Animals -----------------------------------------------------------------------------------

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// A moose, about 1.9 m at the shoulder, facing +z, with antlers when `bull`. Clips: a walk
/// (feet in the order hind left, fore left, hind right, fore right) and grazing.
pub fn moose(bull: bool) -> (Skeleton, Vec<Mesh>, Vec<Clip>) {
    let mut s = Skeleton {
        names: vec![],
        parents: vec![],
        offsets: vec![],
    };
    s.add("pelvis", None, [0.0, 1.28, -0.62]);
    s.add("back", Some("pelvis"), [0.0, 0.12, 0.62]);
    s.add("withers", Some("back"), [0.0, 0.18, 0.5]);
    s.add("neck", Some("withers"), [0.0, 0.02, 0.22]);
    s.add("skull", Some("neck"), [0.0, 0.12, 0.42]);
    for (side, x) in [("L", 1.0f32), ("R", -1.0)] {
        let n = |b: &str| leak(format!("{b}.{side}"));
        s.add(n("hup"), Some("pelvis"), [0.17 * x, -0.12, -0.02]);
        s.add(n("hlow"), Some(n("hup")), [0.0, -0.5, -0.12]);
        s.add(n("hcan"), Some(n("hlow")), [0.0, -0.36, 0.08]);
        s.add(n("hhoof"), Some(n("hcan")), [0.0, -0.32, 0.04]);
        s.add(n("fup"), Some("withers"), [0.18 * x, -0.35, -0.05]);
        s.add(n("flow"), Some(n("fup")), [0.0, -0.45, 0.02]);
        s.add(n("fcan"), Some(n("flow")), [0.0, -0.36, 0.0]);
        s.add(n("fhoof"), Some(n("fcan")), [0.0, -0.32, 0.02]);
    }
    let b = s.bind();
    let at = |n: &str| b[s.find(n)];
    let j = |n: &str| s.find(n);
    let coat = col(62, 44, 32, 0.8);
    let dark = col(40, 30, 24, 0.8);
    let pale = col(150, 128, 104, 0.8);
    let horn = col(170, 150, 118, 0.6);
    let mut m = Mesh::new("body");
    // The barrel, rump to chest, along z: deep at the chest, the hump over the withers.
    let ring = |z: f32, y: f32, rx: f32, ry: f32, w: Vec<(usize, f32)>, c: [f32; 4]| Ring {
        at: [0.0, y, z],
        u: [1.0, 0.0, 0.0],
        v: [0.0, 1.0, 0.0],
        ru: rx,
        rv: ry,
        weights: w,
        colour: c,
    };
    let (jp, jb, jw, jn, js) = (j("pelvis"), j("back"), j("withers"), j("neck"), j("skull"));
    m.tube(
        &[
            ring(-0.82, 1.32, 0.12, 0.14, vec![(jp, 1.0)], coat),
            ring(-0.7, 1.3, 0.24, 0.26, vec![(jp, 1.0)], coat),
            ring(-0.35, 1.3, 0.31, 0.34, vec![(jp, 0.7), (jb, 0.3)], coat),
            ring(0.05, 1.32, 0.34, 0.4, vec![(jb, 1.0)], coat),
            ring(0.4, 1.4, 0.33, 0.48, vec![(jb, 0.5), (jw, 0.5)], coat),
            ring(0.62, 1.48, 0.27, 0.45, vec![(jw, 1.0)], dark),
            ring(0.8, 1.56, 0.14, 0.24, vec![(jw, 0.5), (jn, 0.5)], dark),
        ],
        true,
    );
    // Neck forward and up, then the long head hanging from it.
    let neck = at("neck");
    let skull = at("skull");
    m.tube(
        &[
            ring(
                neck[2] - 0.12,
                neck[1] - 0.02,
                0.13,
                0.22,
                vec![(jw, 0.6), (jn, 0.4)],
                dark,
            ),
            ring(
                neck[2] + 0.12,
                neck[1] + 0.04,
                0.11,
                0.17,
                vec![(jn, 1.0)],
                dark,
            ),
            ring(
                skull[2] - 0.08,
                skull[1] - 0.02,
                0.1,
                0.13,
                vec![(jn, 0.3), (js, 0.7)],
                dark,
            ),
        ],
        false,
    );
    // The head: a long box tilted down, the heavy muzzle overhanging, a bell under the throat.
    let hd = |dz: f32, dy: f32, rx: f32, ry: f32| Ring {
        at: add(skull, [0.0, dy, dz]),
        u: [1.0, 0.0, 0.0],
        v: [0.0, 0.88, -0.47],
        ru: rx,
        rv: ry,
        weights: vec![(js, 1.0)],
        colour: dark,
    };
    m.tube(
        &[
            hd(-0.1, 0.04, 0.1, 0.12),
            hd(0.08, -0.04, 0.09, 0.11),
            hd(0.28, -0.16, 0.075, 0.1),
            hd(0.42, -0.25, 0.085, 0.1),
            hd(0.5, -0.3, 0.06, 0.07),
        ],
        true,
    );
    m.blob(
        add(skull, [0.0, -0.24, -0.02]),
        [0.03, 0.09, 0.03],
        vec![(js, 1.0)],
        dark,
        |_, _| (1.0, 0.0),
    );
    for x in [1.0f32, -1.0] {
        m.blob(
            add(skull, [0.09 * x, 0.12, -0.08]),
            [0.03, 0.09, 0.02],
            vec![(js, 1.0)],
            dark,
            |_, _| (1.0, 0.0),
        );
        if bull {
            // Palmate antlers: a beam out to the side, a flat palm turned up and out.
            let base = add(skull, [0.07 * x, 0.12, -0.02]);
            m.tube(
                &[
                    Ring::level(base, 0.03, 0.03, vec![(js, 1.0)], horn),
                    Ring::level(
                        add(base, [0.2 * x, 0.07, 0.0]),
                        0.028,
                        0.028,
                        vec![(js, 1.0)],
                        horn,
                    ),
                ],
                true,
            );
            m.blob(
                add(base, [0.3 * x, 0.11, -0.02]),
                [0.16, 0.045, 0.13],
                vec![(js, 1.0)],
                horn,
                |t, a| {
                    let tines = 1.0 + 0.18 * (a * 6.0).cos().max(0.0);
                    (tines * (0.7 + 0.3 * t), 0.0)
                },
            );
        }
    }
    // Legs: long and pale below the hock and knee.
    for side in ["L", "R"] {
        for (up, low, can, hoof, top_r) in [
            ("hup", "hlow", "hcan", "hhoof", 0.13f32),
            ("fup", "flow", "fcan", "fhoof", 0.11),
        ] {
            let n = |b: &str| format!("{b}.{side}");
            let (a, bb, c, d) = (at(&n(up)), at(&n(low)), at(&n(can)), at(&n(hoof)));
            let (ja, jb2, jc, jd) = (j(&n(up)), j(&n(low)), j(&n(can)), j(&n(hoof)));
            let parent = if up == "hup" { jp } else { jw };
            m.tube(
                &[
                    Ring::level(
                        add(a, [0.0, 0.12, 0.0]),
                        top_r,
                        top_r * 1.3,
                        vec![(parent, 0.6), (ja, 0.4)],
                        coat,
                    ),
                    Ring::level(
                        lerp3(a, bb, 0.5),
                        top_r * 0.7,
                        top_r * 0.9,
                        vec![(ja, 1.0)],
                        coat,
                    ),
                    Ring::level(bb, 0.055, 0.07, vec![(ja, 0.5), (jb2, 0.5)], coat),
                    Ring::level(lerp3(bb, c, 0.6), 0.04, 0.05, vec![(jb2, 1.0)], pale),
                    Ring::level(c, 0.045, 0.05, vec![(jb2, 0.5), (jc, 0.5)], pale),
                    Ring::level(lerp3(c, d, 0.6), 0.032, 0.036, vec![(jc, 1.0)], pale),
                    Ring::level(
                        add(d, [0.0, 0.02, 0.0]),
                        0.04,
                        0.045,
                        vec![(jc, 0.5), (jd, 0.5)],
                        dark,
                    ),
                    Ring::level(
                        add(d, [0.0, -0.06, 0.03]),
                        0.05,
                        0.06,
                        vec![(jd, 1.0)],
                        dark,
                    ),
                ],
                true,
            );
        }
    }
    m.smooth();

    // Walk: each leg swings forward through a quarter of the cycle after the one before it.
    let keys = 32;
    let mut walk = Clip {
        name: "walk",
        keys,
        turns: vec![],
        hips: vec![],
    };
    let mut graze = Clip {
        name: "graze",
        keys,
        turns: vec![],
        hips: vec![],
    };
    let mut put = |c: &mut Clip, joint: &str, q: [f32; 4]| {
        let jj = s.find(joint);
        match c.turns.iter_mut().find(|t| t.0 == jj) {
            Some(t) => t.1.push(q),
            None => c.turns.push((jj, vec![q])),
        }
    };
    let rest = s.offsets[0];
    for k in 0..=keys {
        let ph = k as f32 / keys as f32;
        for (side, h_off, f_off) in [("L", 0.0f32, 0.25f32), ("R", 0.5, 0.75)] {
            for (hind, off) in [(true, h_off), (false, f_off)] {
                let p = (ph - off).rem_euclid(1.0);
                // Stance 0..0.62 sweeping back, swing after it carrying forward.
                let sweep = if p < 0.62 {
                    1.0 - 2.0 * p / 0.62
                } else {
                    -1.0 + 2.0 * ((p - 0.62) / 0.38)
                };
                let swing = if p >= 0.62 {
                    (PI * (p - 0.62) / 0.38).sin()
                } else {
                    0.0
                };
                let (up, low, can, hoof) = if hind {
                    ("hup", "hlow", "hcan", "hhoof")
                } else {
                    ("fup", "flow", "fcan", "fhoof")
                };
                let n = |b: &str| format!("{b}.{side}");
                put(
                    &mut walk,
                    &n(up),
                    turn(
                        -18.0 * sweep - if hind { 10.0 * swing } else { 0.0 },
                        0.0,
                        0.0,
                    ),
                );
                if hind {
                    put(&mut walk, &n(low), turn(-(8.0 + 30.0 * swing), 0.0, 0.0));
                    put(&mut walk, &n(can), turn(8.0 + 35.0 * swing, 0.0, 0.0));
                } else {
                    put(&mut walk, &n(low), turn(55.0 * swing, 0.0, 0.0));
                    put(&mut walk, &n(can), turn(-10.0 * swing, 0.0, 0.0));
                }
                put(
                    &mut walk,
                    &n(hoof),
                    turn(20.0 * swing - 10.0 * (sweep < -0.7) as i32 as f32, 0.0, 0.0),
                );
                // Grazing: front legs a little apart, hind legs set back.
                put(
                    &mut graze,
                    &n(up),
                    turn(if hind { 4.0 } else { -6.0 }, 0.0, 0.0),
                );
                put(
                    &mut graze,
                    &n(low),
                    turn(if hind { -6.0 } else { 4.0 }, 0.0, 0.0),
                );
            }
        }
        // The body rolls and the head nods twice a cycle, down as each fore foot lands.
        let nod = (4.0 * PI * (ph - 0.25)).cos();
        walk.hips
            .push([0.02 * (2.0 * PI * ph).sin(), rest[1] - 0.015 * nod, rest[2]]);
        put(
            &mut walk,
            "pelvis",
            turn(
                0.0,
                2.5 * (2.0 * PI * ph).cos(),
                2.0 * (2.0 * PI * ph).sin(),
            ),
        );
        put(
            &mut walk,
            "neck",
            turn(4.0 * nod, -2.0 * (2.0 * PI * ph).cos(), 0.0),
        );
        put(&mut walk, "skull", turn(-3.0 * nod, 0.0, 0.0));
        let chew = (2.0 * PI * ph * 4.0).sin();
        let look = (2.0 * PI * ph).sin();
        graze.hips.push([0.0, rest[1] - 0.04, rest[2]]);
        put(&mut graze, "withers", turn(10.0, 0.0, 0.0));
        put(&mut graze, "neck", turn(55.0 + 3.0 * chew, 8.0 * look, 0.0));
        put(&mut graze, "skull", turn(25.0, 0.0, 0.0));
    }
    (s, vec![m], vec![walk, graze])
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    add(a, scale(sub(b, a), t))
}
