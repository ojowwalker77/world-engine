//! The animals on the land, as small solid figures at their true size, standing where the sim
//! had them at the hour drawn and doing what it says they were doing.
//!
//! A figure is built in code from a few rounded shapes: a body, legs, neck, head, ears, tail,
//! and antlers on males in the months they carry them. Its size comes from the species' height
//! at the shoulder and from how far the animal has grown; its pose from what it was doing
//! (lying up, feeding, walking, running); its heading from where it went next. Nothing is
//! placed by hand: no animal is drawn that the sim did not have on the land at that hour.

use std::collections::{BTreeMap, HashMap};
use std::f32::consts::PI;

use we_iso::{FIGURE_PARTS, FigureVertex, Figures, Piece};
use we_scene::{Day, Scene, water_class};
use we_world::life::animals::{Doing, Species, Spot};

/// How a figure stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Pose {
    Stand,
    /// Head down to the grass, or up into the browse.
    Feed,
    Lie,
    Run,
}

impl Pose {
    pub fn of(doing: Doing) -> Pose {
        match doing {
            Doing::Resting => Pose::Lie,
            Doing::Feeding | Doing::Drinking | Doing::Eating => Pose::Feed,
            Doing::Fleeing | Doing::Chasing => Pose::Run,
            _ => Pose::Stand,
        }
    }
}

/// One mesh part: a species in a pose, with or without antlers, in its summer or winter coat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Form {
    pub species: Species,
    pub pose: Pose,
    pub antlers: bool,
    pub winter: bool,
}

/// sRGB 0..255 to the linear albedo the renderer wants.
pub(crate) fn lin(r: u8, g: u8, b: u8) -> [f32; 3] {
    [r, g, b].map(|c| {
        let c = c as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// How a species is built, as shares of its height at the shoulder.
#[derive(Clone, Copy, Debug)]
struct Build {
    /// Height of the belly above the ground.
    legs: f32,
    /// Length of the trunk, shoulder to rump.
    trunk: f32,
    /// Width of the trunk against its depth.
    wide: f32,
    /// Neck length, and how far above level it is held when standing (radians).
    neck: f32,
    neck_up: f32,
    /// Head length and depth.
    head: f32,
    head_deep: f32,
    ears: f32,
    tail: f32,
    /// Hump over the shoulders, a bell under the throat (moose).
    hump: bool,
    bell: bool,
    /// Long ears held up, short front legs, sits on its haunches (hare).
    hare: bool,
    coat: [f32; 3],
    winter_coat: [f32; 3],
    belly: [f32; 3],
    legs_colour: [f32; 3],
    /// A pale patch on the rump, and the colour of the nose and ear tips.
    rump: Option<[f32; 3]>,
    nose: [f32; 3],
    antler: AntlerKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AntlerKind {
    None,
    /// Broad flat palms reaching out to the sides.
    Palms,
    /// Short upright spikes.
    Spikes,
}

fn build_of(species: Species) -> Build {
    use Species::*;
    let deer = Build {
        legs: 0.55,
        trunk: 0.95,
        wide: 0.8,
        neck: 0.42,
        neck_up: 0.75,
        head: 0.32,
        head_deep: 0.13,
        ears: 0.11,
        tail: 0.08,
        hump: false,
        bell: false,
        hare: false,
        coat: lin(140, 82, 46),
        winter_coat: lin(112, 98, 84),
        belly: lin(190, 165, 130),
        legs_colour: lin(120, 80, 52),
        rump: None,
        nose: lin(30, 24, 20),
        antler: AntlerKind::None,
    };
    let dog = Build {
        legs: 0.5,
        trunk: 1.05,
        wide: 0.75,
        neck: 0.3,
        neck_up: 0.45,
        head: 0.34,
        head_deep: 0.14,
        ears: 0.1,
        tail: 0.55,
        coat: lin(118, 112, 104),
        winter_coat: lin(132, 126, 118),
        belly: lin(196, 188, 172),
        legs_colour: lin(150, 140, 126),
        ..deer
    };
    match species {
        Moose => Build {
            legs: 0.58,
            trunk: 0.9,
            neck: 0.3,
            neck_up: 0.35,
            head: 0.34,
            head_deep: 0.14,
            ears: 0.1,
            tail: 0.04,
            hump: true,
            bell: true,
            coat: lin(62, 44, 32),
            winter_coat: lin(70, 54, 42),
            belly: lin(48, 36, 28),
            legs_colour: lin(150, 136, 118),
            antler: AntlerKind::Palms,
            ..deer
        },
        RoeDeer => Build {
            rump: Some(lin(236, 228, 214)),
            antler: AntlerKind::Spikes,
            ..deer
        },
        MountainHare => Build {
            legs: 0.25,
            trunk: 1.35,
            wide: 0.85,
            neck: 0.1,
            neck_up: 0.9,
            head: 0.42,
            head_deep: 0.22,
            ears: 0.45,
            tail: 0.08,
            hare: true,
            coat: lin(128, 112, 92),
            winter_coat: lin(238, 238, 234),
            belly: lin(214, 206, 192),
            legs_colour: lin(150, 132, 110),
            nose: lin(36, 30, 28),
            ..deer
        },
        Wolf | WildDog | Hyena | Jackal | Lion | Leopard | Cheetah => dog,
        _ => deer,
    }
}

/// Months (0 = January) in which grown males carry antlers.
fn carries_antlers(species: Species, month: u32) -> bool {
    match species {
        // Grown in spring and summer, shed in early winter.
        Species::Moose => (4..=11).contains(&month),
        // Cast in late autumn, regrown in velvet over winter.
        Species::RoeDeer => !(10..=11).contains(&month),
        _ => false,
    }
}

/// Months with the winter coat.
fn winter_coat(month: u32) -> bool {
    month <= 3 || month >= 10
}

pub(crate) type M3 = [[f32; 3]; 3];

pub(crate) fn mul(a: &M3, v: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|r| a[r][0] * v[0] + a[r][1] * v[1] + a[r][2] * v[2])
}

pub(crate) fn mm(a: &M3, b: &M3) -> M3 {
    let mut o = [[0.0; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            o[r][c] = (0..3).map(|k| a[r][k] * b[k][c]).sum();
        }
    }
    o
}

/// Turn in the x-y plane: +x towards +y (nose up).
pub(crate) fn pitch(a: f32) -> M3 {
    let (s, c) = a.sin_cos();
    [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
}

/// Turn about the up axis: +x towards +z.
pub(crate) fn yaw(a: f32) -> M3 {
    let (s, c) = a.sin_cos();
    [[c, 0.0, -s], [0.0, 1.0, 0.0], [s, 0.0, c]]
}

/// Turn about the long axis: +y towards +z.
pub(crate) fn roll(a: f32) -> M3 {
    let (s, c) = a.sin_cos();
    [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
}

pub(crate) fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub(crate) fn scale(a: [f32; 3], k: f32) -> [f32; 3] {
    a.map(|v| v * k)
}

pub(crate) fn norm(a: [f32; 3]) -> [f32; 3] {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-9);
    scale(a, 1.0 / l)
}

/// Builds one part's triangles.
pub(crate) struct Kit<'a> {
    pub out: &'a mut Figures,
    pub part: u32,
}

impl Kit<'_> {
    pub(crate) fn vertex(&mut self, p: [f32; 3], n: [f32; 3], colour: [f32; 3], dyed: bool) -> u32 {
        self.out.vertices.push(FigureVertex {
            position: p,
            normal: norm(n),
            albedo: colour,
            // Below zero: each animal's own tint shades its coat a little.
            metalness: if dyed { -0.001 } else { 0.0 },
            joint: self.part,
            roughness: 0.0,
            finish: we_iso::ffi::ISO_HIDE,
        });
        (self.out.vertices.len() - 1) as u32
    }

    /// A rounded lump: an ellipsoid with half-widths `r` along its own axes, turned by `rot`.
    pub(crate) fn blob(
        &mut self,
        at: [f32; 3],
        r: [f32; 3],
        rot: M3,
        colour: [f32; 3],
        dyed: bool,
    ) {
        const SEG: usize = 10;
        const RINGS: usize = 6;
        let first = self.out.vertices.len() as u32;
        for i in 0..=RINGS {
            let th = PI * i as f32 / RINGS as f32;
            for j in 0..SEG {
                let ph = 2.0 * PI * j as f32 / SEG as f32;
                // Long axis along x.
                let u = [th.cos(), th.sin() * ph.cos(), th.sin() * ph.sin()];
                let p = [u[0] * r[0], u[1] * r[1], u[2] * r[2]];
                let n = [u[0] / r[0], u[1] / r[1], u[2] / r[2]];
                self.vertex(add(at, mul(&rot, p)), mul(&rot, n), colour, dyed);
            }
        }
        for i in 0..RINGS as u32 {
            for j in 0..SEG as u32 {
                let a = first + i * SEG as u32 + j;
                let b = first + i * SEG as u32 + (j + 1) % SEG as u32;
                let (c, d) = (a + SEG as u32, b + SEG as u32);
                self.out.indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
    }

    /// A limb from `a` to `b`, `ra` thick at `a` and `rb` at `b`, rounded at both ends.
    pub(crate) fn limb(
        &mut self,
        a: [f32; 3],
        b: [f32; 3],
        ra: f32,
        rb: f32,
        colour: [f32; 3],
        dyed: bool,
    ) {
        const SIDES: usize = 7;
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-6);
        let t = scale(d, 1.0 / len);
        let helper = if t[1].abs() < 0.9 {
            [0.0, 1.0, 0.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let cross = |u: [f32; 3], v: [f32; 3]| {
            [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ]
        };
        let s = norm(cross(t, helper));
        let q = cross(t, s);
        let first = self.out.vertices.len() as u32;
        for (end, r) in [(a, ra), (b, rb)] {
            for k in 0..SIDES {
                let ang = 2.0 * PI * k as f32 / SIDES as f32;
                let n = add(scale(s, ang.cos()), scale(q, ang.sin()));
                self.vertex(add(end, scale(n, r)), n, colour, dyed);
            }
        }
        for k in 0..SIDES as u32 {
            let (i, j) = (first + k, first + (k + 1) % SIDES as u32);
            self.out.indices.extend_from_slice(&[
                i,
                j,
                i + SIDES as u32,
                j,
                j + SIDES as u32,
                i + SIDES as u32,
            ]);
        }
        // Round ends: small blobs where the limb starts and stops.
        self.blob(a, [ra; 3], pitch(0.0), colour, dyed);
        self.blob(b, [rb; 3], pitch(0.0), colour, dyed);
    }
}

/// Add the mesh of one form as part `part`, one metre at the shoulder; nose towards +x, feet
/// on y = 0.
fn shape(out: &mut Figures, part: u32, form: Form) {
    let b = build_of(form.species);
    let mut k = Kit { out, part };
    let coat = if form.winter { b.winter_coat } else { b.coat };
    if b.hare {
        hare(&mut k, &b, form, coat);
        return;
    }
    let lying = form.pose == Pose::Lie;
    let run = form.pose == Pose::Run;
    let half = b.trunk / 2.0;
    let deep = (1.0 - b.legs) / 2.0 * 1.05;
    // Lying, the belly rests on the ground; running, the body stretches and drops a little.
    let belly = if lying {
        0.04
    } else if run {
        b.legs * 0.9
    } else {
        b.legs
    };
    let mid_y = belly + deep;
    let wide = deep * b.wide;
    k.blob(
        [0.0, mid_y, 0.0],
        [half * 1.08, deep, wide],
        pitch(0.0),
        coat,
        true,
    );
    // A paler underside.
    k.blob(
        [0.0, mid_y - deep * 0.45, 0.0],
        [half * 0.8, deep * 0.55, wide * 0.85],
        pitch(0.0),
        b.belly,
        true,
    );
    if b.hump {
        k.blob(
            [half * 0.45, mid_y + deep * 0.55, 0.0],
            [half * 0.45, deep * 0.6, wide * 0.7],
            pitch(-0.2),
            coat,
            true,
        );
    }
    if let Some(rump) = b.rump {
        k.blob(
            [-half * 0.98, mid_y + deep * 0.1, 0.0],
            [deep * 0.35, deep * 0.6, wide * 0.8],
            pitch(0.0),
            rump,
            false,
        );
    }
    // Legs: hips and shoulders a little in from the trunk's ends.
    let leg_r = 0.032 + 0.016 * (1.0 - b.legs);
    for (fore, side) in [(1.0f32, 1.0f32), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        let top = [fore * half * 0.72, mid_y - deep * 0.2, side * wide * 0.55];
        if lying {
            // Folded under: a short stub forward along the ground.
            let knee = [top[0] + 0.08 * fore + 0.06, 0.05, top[2] * 1.15];
            k.limb(top, knee, leg_r * 1.3, leg_r, b.legs_colour, false);
            continue;
        }
        let reach = if run {
            // Fore legs reach ahead, hind legs push back.
            fore * 0.35 * b.legs
        } else {
            0.0
        };
        let foot = [top[0] + reach, 0.02, top[2] * 0.9];
        let knee = [
            (top[0] + foot[0]) / 2.0 - fore * 0.02,
            (top[1] + foot[1]) / 2.0,
            (top[2] + foot[2]) / 2.0,
        ];
        k.limb(top, knee, leg_r * 1.5, leg_r, coat, true);
        k.limb(knee, foot, leg_r, leg_r * 0.7, b.legs_colour, false);
    }
    // Neck and head. Feeding grazers put their head to the ground; browsers keep it high.
    let browser = matches!(
        form.species,
        Species::Moose | Species::RoeDeer | Species::Giraffe
    );
    let neck_up = match form.pose {
        Pose::Feed if browser => b.neck_up + 0.25,
        Pose::Feed => -1.1,
        Pose::Run => b.neck_up * 0.3,
        Pose::Lie => b.neck_up + 0.15,
        Pose::Stand => b.neck_up,
    };
    let base = [half * 0.85, mid_y + deep * 0.35, 0.0];
    let dir = [neck_up.cos(), neck_up.sin(), 0.0];
    // The head hangs off the neck nose down: more so when the neck is held high.
    let head_tilt = (neck_up - 0.4).max(-1.4) - 1.0 * (neck_up > 0.0) as u8 as f32;
    let head_tilt = head_tilt.clamp(-1.5, 0.2);
    let hd = [head_tilt.cos(), head_tilt.sin(), 0.0];
    let mut neck_len = b.neck;
    if form.pose == Pose::Feed && !browser {
        // Just long enough to bring the nose to the grass.
        let nose_y = b.head_deep * 0.7;
        neck_len = ((base[1] + head_tilt.sin() * b.head * 0.92 - nose_y) / (-neck_up).sin())
            .clamp(0.1, 1.5);
    }
    let top = add(base, scale(dir, neck_len));
    k.limb(base, top, deep * 0.55, deep * 0.38, coat, true);
    let head_mid = add(top, scale(hd, b.head * 0.45));
    k.blob(
        head_mid,
        [b.head / 2.0, b.head_deep, b.head_deep * 0.8],
        pitch(head_tilt),
        coat,
        true,
    );
    let nose = add(top, scale(hd, b.head * 0.92));
    k.blob(
        nose,
        [b.head_deep * 0.55; 3],
        pitch(head_tilt),
        b.nose,
        false,
    );
    if b.bell {
        k.blob(
            add(top, [0.02, -b.head_deep * 1.6, 0.0]),
            [0.05, b.head_deep * 1.3, 0.04],
            pitch(0.0),
            b.belly,
            true,
        );
    }
    // Ears, up and out from the back of the head.
    let poll = add(top, scale(hd, b.head * 0.05));
    for side in [1.0f32, -1.0] {
        let tip = add(poll, [-b.ears * 0.3, b.ears, side * b.ears * 0.6]);
        k.limb(poll, tip, b.ears * 0.25, b.ears * 0.08, coat, true);
    }
    if form.antlers {
        match b.antler {
            AntlerKind::Palms => {
                for side in [1.0f32, -1.0] {
                    let root = add(poll, [0.0, b.head_deep * 0.6, side * b.head_deep * 0.5]);
                    let palm = add(root, [-0.03, 0.08, side * 0.2]);
                    k.limb(root, palm, 0.025, 0.025, lin(120, 100, 74), false);
                    // A broad palm cupped up and out, its rim a little paler.
                    k.blob(
                        add(palm, [0.0, 0.05, side * 0.08]),
                        [0.13, 0.02, 0.15],
                        mm(&roll(side * 0.7), &yaw(side * 0.25)),
                        lin(132, 112, 84),
                        false,
                    );
                }
            }
            AntlerKind::Spikes => {
                for side in [1.0f32, -1.0] {
                    let root = add(poll, [0.0, b.head_deep * 0.5, side * b.head_deep * 0.4]);
                    let tip = add(root, [0.03, 0.26, side * 0.06]);
                    k.limb(root, tip, 0.022, 0.008, lin(110, 92, 70), false);
                    let tine = add(root, [0.09, 0.15, side * 0.03]);
                    k.limb(
                        add(root, [0.0, 0.1, side * 0.02]),
                        tine,
                        0.012,
                        0.006,
                        lin(110, 92, 70),
                        false,
                    );
                }
            }
            AntlerKind::None => {}
        }
    }
    // Tail: a stub on deer, a long brush on dogs, held low behind.
    if b.tail > 0.0 {
        let root = [-half * 1.02, mid_y + deep * 0.4, 0.0];
        let droop: f32 = if run { -0.3 } else { -1.0 };
        let tip = add(
            root,
            [-b.tail * droop.cos().abs(), b.tail * droop.sin() * 0.9, 0.0],
        );
        k.limb(root, tip, deep * 0.18, deep * 0.14, coat, true);
    }
}

/// A hare: a round body sitting on its haunches, long ears up.
fn hare(k: &mut Kit, b: &Build, form: Form, coat: [f32; 3]) {
    let (body_r, lift, ears_up): (f32, f32, f32) = match form.pose {
        // Pressed flat in its form, ears laid back.
        Pose::Lie => (0.42, 0.0, 0.25),
        Pose::Run => (0.4, 0.25, 0.55),
        Pose::Feed => (0.48, 0.0, 1.1),
        Pose::Stand => (0.5, 0.05, 1.35),
    };
    let stretch = if form.pose == Pose::Run { 1.6 } else { 1.0 };
    let len = b.trunk * 0.5 * stretch;
    let mid = [0.0, body_r + lift, 0.0];
    let back_up = if form.pose == Pose::Stand { 0.35 } else { 0.1 };
    k.blob(
        mid,
        [len, body_r, body_r * b.wide],
        pitch(back_up),
        coat,
        true,
    );
    // Haunches.
    for side in [1.0f32, -1.0] {
        k.blob(
            [-len * 0.45, body_r * 0.7 + lift, side * body_r * 0.55],
            [len * 0.45, body_r * 0.6, body_r * 0.35],
            pitch(0.0),
            coat,
            true,
        );
    }
    // Front legs.
    if form.pose != Pose::Lie {
        for side in [1.0f32, -1.0] {
            let top = [len * 0.55, body_r * 0.9 + lift, side * body_r * 0.35];
            let foot = [
                len * 0.75 + if form.pose == Pose::Run { 0.3 } else { 0.0 },
                0.02,
                side * body_r * 0.35,
            ];
            k.limb(top, foot, 0.06, 0.04, b.legs_colour, false);
        }
    }
    let head_at = add(
        mid,
        [
            len * 0.95,
            body_r * (0.55 + back_up) - if form.pose == Pose::Feed { 0.4 } else { 0.0 },
            0.0,
        ],
    );
    k.blob(
        head_at,
        [b.head / 2.0, b.head_deep, b.head_deep * 0.85],
        pitch(-0.3),
        coat,
        true,
    );
    k.blob(
        add(head_at, [b.head * 0.45, -0.04, 0.0]),
        [0.06; 3],
        pitch(0.0),
        b.nose,
        false,
    );
    for side in [1.0f32, -1.0] {
        let root = add(head_at, [-b.head * 0.25, b.head_deep * 0.6, side * 0.07]);
        let tip = add(
            root,
            [-b.ears * ears_up.cos(), b.ears * ears_up.sin(), side * 0.05],
        );
        k.limb(root, tip, 0.06, 0.04, coat, true);
        // Black ear tips, summer and winter alike.
        k.blob(tip, [0.05; 3], pitch(0.0), lin(28, 26, 24), false);
    }
    // White scut.
    k.blob(
        [-len * 1.02, body_r + lift, 0.0],
        [0.09; 3],
        pitch(0.0),
        lin(240, 238, 232),
        false,
    );
}

/// Where an animal stood on the drawn land at one hour, and how.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub form: Form,
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// Radians, +x towards +z.
    pub heading: f32,
    /// Metres at the shoulder.
    pub height: f32,
}

pub(crate) fn hash(mut h: u64) -> u64 {
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51afd7ed558ccd);
    h ^= h >> 33;
    h = h.wrapping_mul(0xc4ceb9fe1a85ec53);
    h ^ (h >> 33)
}

/// The height of the drawn ground at a spot: the land between cell centres, or the ice on
/// frozen water, as the land itself is drawn. `frame` is `scene.frame(day)`.
pub fn ground_y(scene: &Scene, day: &Day, frame: &[u8], x: f32, z: f32) -> f32 {
    let cell = scene.cell_m as f32;
    let n = scene.size;
    let (u, v) = (x / cell, z / cell);
    let (c, r) = (u.floor() as i64, v.floor() as i64);
    let (fu, fv) = (u - c as f32, v - r as f32);
    let h = |r: i64, c: i64| {
        let (r, c) = (r.clamp(0, n as i64 - 1), c.clamp(0, n as i64 - 1));
        scene.height[r as usize * n + c as usize]
    };
    let a = h(r, c) * (1.0 - fu) + h(r, c + 1) * fu;
    let b = h(r + 1, c) * (1.0 - fu) + h(r + 1, c + 1) * fu;
    let g = a * (1.0 - fv) + b * fv;
    // On frozen water the ice is the ground.
    let i = (v.round().clamp(0.0, n as f32 - 1.0) as usize) * n
        + u.round().clamp(0.0, n as f32 - 1.0) as usize;
    let depth = scene.level[i][day.month as usize % 12] as f32 / 100.0;
    let ice = day.ice.iter().nth(i).unwrap_or(0);
    if frame[i * 4 + 1] >= water_class::OPEN && ice >= 3 && depth > 0.0 {
        g.max(scene.height[i] + depth)
    } else {
        g
    }
}

/// Where each animal the sim had on the land at `hour` stood, facing where it went next (or
/// came from).
pub fn place(scene: &Scene, day: &Day, hour: u8) -> Vec<Placed> {
    let cell = scene.cell_m as f32;
    let month = day.month % 12;
    let frame = scene.frame(day);
    // Spots of one animal by hour.
    let mut by_id: HashMap<u32, BTreeMap<u8, &Spot>> = HashMap::new();
    for s in &day.animals {
        by_id.entry(s.id).or_default().insert(s.hour, s);
    }
    // The sim counts from the north-west corner of the first cell; the view from its centre.
    let at = |s: &Spot| {
        (
            s.x_dm as f32 / 10.0 - cell / 2.0,
            s.y_dm as f32 / 10.0 - cell / 2.0,
        )
    };
    let ground = |x: f32, z: f32| ground_y(scene, day, &frame, x, z);
    // The sim keeps an animal that is still coming in, or already going, pinned to the rim
    // of the land: it is not on the land yet, so it is not drawn.
    let far = (scene.size as f32 * cell * 10.0) as u16;
    let on_land = |s: &Spot| s.x_dm > 0 && s.y_dm > 0 && s.x_dm < far && s.y_dm < far;
    let mut out: Vec<Placed> = day
        .animals
        .iter()
        .filter(|s| s.hour == hour && on_land(s))
        .map(|s| {
            let (x, z) = at(s);
            let hours = &by_id[&s.id];
            let step = |a: &Spot, b: &Spot| {
                let (p, q) = (at(a), at(b));
                (q.0 - p.0, q.1 - p.1)
            };
            let moved = |d: (f32, f32)| d.0.hypot(d.1) > 0.3;
            let next = hours.range(hour + 1..).next().map(|(_, b)| step(s, b));
            let prev = hours.range(..hour).next_back().map(|(_, a)| step(a, s));
            let heading = match (next, prev) {
                (Some(d), _) if moved(d) => d.1.atan2(d.0),
                (_, Some(d)) if moved(d) => d.1.atan2(d.0),
                _ => (hash(s.id as u64) % 360) as f32 / 180.0 * PI,
            };
            let tr = s.species.traits();
            // Linear size goes as the cube root of weight.
            let grown = (s.size as f32 / 255.0).clamp(0.0, 1.0);
            let birth = (tr.birth_kg / tr.kg) as f32;
            let grown = grown.max(birth).cbrt();
            Placed {
                form: Form {
                    species: s.species,
                    pose: Pose::of(s.doing),
                    antlers: !s.female && grown > 0.85 && carries_antlers(s.species, month),
                    winter: winter_coat(month),
                },
                id: s.id,
                x,
                y: ground(x, z),
                z,
                heading,
                height: tr.shoulder_m as f32 * grown,
            }
        })
        .collect();
    out.sort_by_key(|p| p.id);
    out
}

/// These animals as the view draws them: in the window's metres, without those standing on
/// edge cells the view leaves out.
pub fn onto(placed: &[Placed], ground: &crate::look::Ground) -> Vec<Placed> {
    placed
        .iter()
        .filter_map(|p| {
            let (x, z) = ground.onto(p.x, p.z)?;
            Some(Placed { x, z, ..*p })
        })
        .collect()
}

/// The figures for these animals: one mesh part per form they take, one piece per animal.
pub fn figures(placed: &[Placed]) -> Figures {
    let mut forms: Vec<Form> = placed.iter().map(|p| p.form).collect();
    forms.sort();
    forms.dedup();
    let mut out = mesh(&mut forms);
    for p in placed {
        if let Ok(part) = forms.binary_search(&p.form) {
            out.pieces.push(piece(p, part as u32));
        }
    }
    out
}

/// One mesh part for each of these forms (sorted, without repeats), as many as the renderer
/// holds; the rest are dropped from `forms`. No pieces yet.
pub fn mesh(forms: &mut Vec<Form>) -> Figures {
    let mut out = Figures::default();
    forms.truncate(FIGURE_PARTS as usize);
    for (i, &f) in forms.iter().enumerate() {
        shape(&mut out, i as u32, f);
    }
    out
}

/// One animal set down as mesh part `part`.
pub fn piece(p: &Placed, part: u32) -> Piece {
    let r = yaw(p.heading);
    let s = p.height;
    // Each animal's coat a shade lighter or darker than the next.
    let shade = 0.9 + 0.2 * (hash(p.id as u64 ^ 0x5eed) % 1000) as f32 / 1000.0;
    Piece {
        transform: [
            r[0][0] * s,
            r[0][1] * s,
            r[0][2] * s,
            p.x,
            r[1][0] * s,
            r[1][1] * s,
            r[1][2] * s,
            p.y,
            r[2][0] * s,
            r[2][1] * s,
            r[2][2] * s,
            p.z,
        ],
        tint: [shade; 3],
        joint: part,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use we_world::life::animals::ALL_SPECIES;

    #[test]
    fn every_form_is_a_closed_mesh_of_one_part() {
        for &species in ALL_SPECIES.iter() {
            for pose in [Pose::Stand, Pose::Feed, Pose::Lie, Pose::Run] {
                for antlers in [false, true] {
                    let mut f = Figures::default();
                    shape(
                        &mut f,
                        3,
                        Form {
                            species,
                            pose,
                            antlers,
                            winter: antlers,
                        },
                    );
                    assert!(!f.indices.is_empty());
                    assert_eq!(f.indices.len() % 3, 0);
                    assert!(f.vertices.iter().all(|v| v.joint == 3));
                    assert!(f.indices.iter().all(|&i| (i as usize) < f.vertices.len()));
                    // Feet on the ground, nothing below it, nothing far above a shoulder.
                    let lo = f
                        .vertices
                        .iter()
                        .map(|v| v.position[1])
                        .fold(f32::MAX, f32::min);
                    let hi = f
                        .vertices
                        .iter()
                        .map(|v| v.position[1])
                        .fold(f32::MIN, f32::max);
                    assert!(lo > -0.1 && lo < 0.15, "{species:?} {pose:?} lowest {lo}");
                    assert!(hi < 2.2, "{species:?} {pose:?} highest {hi}");
                }
            }
        }
    }

    #[test]
    fn same_day_same_figures_and_one_piece_per_animal() {
        let g = crate::world::grow(crate::world::WorldSpec {
            sandbox: true,
            days: 10,
            ..Default::default()
        });
        let mut total = 0;
        for hour in 0..24u8 {
            let a = place(&g.scene, &g.day, hour);
            let b = place(&g.scene, &g.day, hour);
            assert_eq!(a, b);
            let on_land = g
                .day
                .animals
                .iter()
                .filter(|s| s.hour == hour && s.x_dm > 0 && s.y_dm > 0)
                .count();
            assert_eq!(a.len(), on_land);
            let f = figures(&a);
            assert_eq!(f.pieces.len(), on_land);
            for p in &a {
                assert!(p.height > 0.05 && p.height < 4.0);
                assert!(p.y.is_finite());
            }
            total += on_land;
        }
        assert!(total > 0, "the sandbox has animals on day 10");
    }

    #[test]
    fn antlers_only_on_grown_males_in_season() {
        assert!(carries_antlers(Species::Moose, 8));
        assert!(!carries_antlers(Species::Moose, 1));
        assert!(!carries_antlers(Species::Wolf, 8));
    }
}
