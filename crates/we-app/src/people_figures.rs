//! The people on the land and the camp they keep, as small solid figures at their true size.
//!
//! Each person is built in code from a few rounded shapes on a simple skeleton, posed from what
//! the sim says they were doing at the hour drawn (walking, sleeping, fishing, crouched at the
//! fire, bending for berries, working a roof or the ground), and dressed as early Norse
//! settlers: wool tunics and trousers on men and boys, a linen underdress and a wool apron dress
//! on women and girls, cloaks and hoods when it is cool or they are cold. The colours of each
//! person's clothes and hair come from their id, so they keep them from day to day.
//!
//! A person is several rigid pieces that share one place and heading: the body with its main
//! garment, the legs, the cloak, the hair, and whatever they hold. Each piece takes its dye from
//! the person, so many people share one mesh per pose.
//!
//! The camp is drawn from the sim's camp cells: a ring of stones and logs where a fire burned
//! (the renderer adds the flames and their light), a stacked wood pile as large as the wood
//! the sim says is piled, baskets for a store, a turf hut that grows with its roof, and the boat
//! drawn up on the shore. Nothing is placed that the sim did not record.

use std::collections::{BTreeMap, HashMap};
use std::f32::consts::PI;

use we_iso::{FIGURE_PARTS, Figures, Fire, Lamp, Piece};
use we_scene::people::{CampSpot, PeopleDay, PersonSpot};
use we_scene::{Day, Scene, water_class};
use we_world::life::people::mind::Task;

use crate::figures::{self, Kit, M3, add, ground_y, hash, lin, mm, mul, norm, pitch, roll, yaw};
use crate::look;

/// The cut of a person's body and clothes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Body {
    Man,
    Woman,
    Boy,
    Girl,
}

impl Body {
    fn of(female: bool, age: u8) -> Body {
        match (female, age <= 10) {
            (false, false) => Body::Man,
            (true, false) => Body::Woman,
            (false, true) => Body::Boy,
            (true, true) => Body::Girl,
        }
    }

    fn female(self) -> bool {
        matches!(self, Body::Woman | Body::Girl)
    }
}

/// How a person holds themselves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Pose {
    Stand,
    /// Mid-stride, one foot or the other forward.
    Walk(bool),
    Run(bool),
    /// On the ground, knees up.
    Sit,
    /// Sitting, a hand to the mouth.
    Eat,
    /// Kneeling at the water, hands cupped to the mouth.
    Drink,
    /// Squatting at a bush, one hand reaching into it.
    Pick,
    /// Bent over with both hands to the ground.
    Stoop,
    /// Standing at the shore with a rod held out.
    Fish,
    /// Squatting at the fire, hands held out to it.
    Crouch,
    /// Both arms up, a pole over the head.
    Reach,
    /// Bent forward over a hoe.
    Hoe,
    /// Bending to put something down or pick it up.
    Tend,
    /// Standing hunched with the arms folded, cold.
    Huddle,
    /// Asleep on one side, knees drawn up.
    Lie,
}

impl Pose {
    fn upright(self) -> bool {
        matches!(
            self,
            Pose::Stand | Pose::Walk(_) | Pose::Run(_) | Pose::Fish | Pose::Huddle | Pose::Reach
        )
    }
}

/// What someone has in their arms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Carry {
    None,
    Wood,
    Food,
}

/// How a cloak is worn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Wrap {
    None,
    /// Over the shoulders and down the back.
    Cape,
    /// Closed round the body, the hood up.
    Closed,
}

/// The colours one person wears, linear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dress {
    /// Tunic, or apron dress.
    pub garment: [f32; 3],
    pub legs: [f32; 3],
    pub cloak: [f32; 3],
    pub hair: [f32; 3],
}

/// One person, where and how they are drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Person {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// Radians, +x towards +z.
    pub heading: f32,
    /// Metres, standing.
    pub stature: f32,
    pub body: Body,
    pub pose: Pose,
    pub carry: Carry,
    pub wrap: Wrap,
    pub beard: bool,
    /// A linen headcloth (grown women).
    pub scarf: bool,
    pub dress: Dress,
}

/// Wool dyed with what grows in the north, and wool left as it came off the sheep.
const UNDYED: [[u8; 3]; 5] = [
    [118, 114, 106],
    [104, 86, 66],
    [168, 154, 126],
    [72, 60, 50],
    [138, 124, 104],
];
const DYED: [[u8; 3]; 7] = [
    // Madder.
    [146, 58, 40],
    [158, 88, 56],
    // Woad.
    [58, 76, 108],
    [90, 110, 136],
    // Weld.
    [180, 152, 70],
    // Weld over woad.
    [86, 100, 62],
    // Lichen.
    [112, 74, 80],
];
const HAIR: [[u8; 3]; 6] = [
    [196, 164, 108],
    [168, 128, 80],
    [122, 88, 56],
    [84, 60, 42],
    [52, 40, 32],
    [150, 80, 46],
];

/// A colour for a garment, from the person's id: `dyed` in a thousand are dyed, the rest undyed.
fn wool(id: u32, salt: u64, dyed: u64) -> [f32; 3] {
    let h = hash(id as u64 ^ salt.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    let c = if h % 1000 < dyed {
        DYED[((h >> 16) % DYED.len() as u64) as usize]
    } else {
        UNDYED[((h >> 16) % UNDYED.len() as u64) as usize]
    };
    lin(c[0], c[1], c[2])
}

fn dress_of(id: u32, age: u8) -> Dress {
    let h = hash(id as u64 ^ 0x4a12);
    let mut hair = HAIR[(h % HAIR.len() as u64) as usize];
    // Greying from fifty, white by seventy.
    if age > 50 {
        let g = ((age as f32 - 50.0) / 20.0).min(1.0);
        hair = hair.map(|c| (c as f32 + (205.0 - c as f32) * g) as u8);
    }
    Dress {
        garment: wool(id, 1, 450),
        legs: wool(id, 2, 200),
        cloak: wool(id, 3, 250),
        hair: lin(hair[0], hair[1], hair[2]),
    }
}

/// Standing height in metres at an age, for men; women are a little shorter once grown.
fn stature(id: u32, female: bool, age: u8) -> f32 {
    const AGES: [f32; 11] = [0.0, 1.0, 2.0, 4.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 18.0];
    const MEN: [f32; 11] = [
        0.5, 0.75, 0.87, 1.02, 1.15, 1.27, 1.38, 1.49, 1.6, 1.68, 1.72,
    ];
    const WOMEN: [f32; 11] = [
        0.5, 0.74, 0.86, 1.01, 1.14, 1.26, 1.37, 1.48, 1.55, 1.59, 1.6,
    ];
    let t = if female { &WOMEN } else { &MEN };
    let a = (age as f32).min(18.0);
    let i = AGES.iter().rposition(|&x| x <= a).unwrap_or(0).min(9);
    let f = (a - AGES[i]) / (AGES[i + 1] - AGES[i]);
    let h = t[i] + (t[i + 1] - t[i]) * f;
    // Some are taller, some shorter.
    h * (0.96 + 0.08 * (hash(id as u64 ^ 0x7a11) % 1000) as f32 / 1000.0)
}

/// How a body is built, in shares of its standing height.
#[derive(Clone, Copy, Debug)]
struct Frame {
    head: f32,
    hip_y: f32,
    thigh: f32,
    shin: f32,
    ankle: f32,
    torso: f32,
    neck: f32,
    shoulder: f32,
    hip: f32,
    upper: f32,
    fore: f32,
    chest_w: f32,
    chest_d: f32,
    limb: f32,
}

fn frame_of(body: Body) -> Frame {
    let f = match body {
        Body::Man => Frame {
            head: 0.064,
            hip_y: 0.52,
            thigh: 0.245,
            shin: 0.24,
            ankle: 0.035,
            torso: 0.3,
            neck: 0.035,
            shoulder: 0.125,
            hip: 0.058,
            upper: 0.18,
            fore: 0.15,
            chest_w: 0.112,
            chest_d: 0.068,
            limb: 1.0,
        },
        Body::Woman => Frame {
            shoulder: 0.112,
            hip: 0.066,
            chest_w: 0.1,
            chest_d: 0.064,
            limb: 0.92,
            ..frame_of(Body::Man)
        },
        Body::Boy | Body::Girl => Frame {
            head: 0.088,
            hip_y: 0.46,
            thigh: 0.215,
            shin: 0.21,
            ankle: 0.035,
            torso: 0.28,
            neck: 0.032,
            shoulder: 0.11,
            hip: 0.06,
            upper: 0.155,
            fore: 0.13,
            chest_w: 0.1,
            chest_d: 0.072,
            limb: 1.05,
        },
    };
    // Scale so the top of the head stands at 1.
    let top = f.hip_y + f.torso + f.neck + 2.0 * f.head;
    let k = 1.0 / top;
    Frame {
        head: f.head * k,
        hip_y: f.hip_y * k,
        thigh: f.thigh * k,
        shin: f.shin * k,
        ankle: f.ankle * k,
        torso: f.torso * k,
        neck: f.neck * k,
        shoulder: f.shoulder * k,
        hip: f.hip * k,
        upper: f.upper * k,
        fore: f.fore * k,
        chest_w: f.chest_w * k,
        chest_d: f.chest_d * k,
        limb: f.limb,
    }
}

/// Joint angles of a pose, radians. Legs and arms are measured from hanging straight down,
/// forward positive; the knee and elbow bend from there.
#[derive(Clone, Copy, Debug, Default)]
struct Angles {
    /// Torso forward from upright.
    bend: f32,
    /// Head forward (down) from the torso.
    nod: f32,
    /// Hip forward and knee bend, for the left (+z) and right leg.
    legs: [(f32, f32); 2],
    /// Upper arm forward, out to the side, elbow bend, and forearm in towards the middle.
    arms: [(f32, f32, f32, f32); 2],
    /// Feet apart, sideways.
    spread: f32,
}

fn angles(pose: Pose, carry: Carry) -> Angles {
    let hang = (0.06, 0.1, 0.12, 0.0);
    let mut a = match pose {
        Pose::Stand => Angles {
            bend: 0.02,
            legs: [(0.0, 0.02); 2],
            arms: [hang; 2],
            spread: 0.02,
            ..Default::default()
        },
        Pose::Walk(left) => {
            let s = if left { 1.0 } else { -1.0 };
            let fwd = (0.36, 0.06);
            let back = (-0.3, 0.3);
            Angles {
                bend: 0.05,
                nod: 0.05,
                legs: if left { [fwd, back] } else { [back, fwd] },
                arms: [(-0.32 * s, 0.08, 0.25, 0.0), (0.32 * s, 0.08, 0.25, 0.0)],
                ..Default::default()
            }
        }
        Pose::Run(left) => {
            let s = if left { 1.0 } else { -1.0 };
            let fwd = (0.75, 1.1);
            let back = (-0.45, 0.7);
            Angles {
                bend: 0.22,
                legs: if left { [fwd, back] } else { [back, fwd] },
                arms: [(-0.6 * s, 0.1, 1.4, 0.1), (0.6 * s, 0.1, 1.4, 0.1)],
                ..Default::default()
            }
        }
        Pose::Sit => Angles {
            bend: 0.12,
            nod: 0.1,
            legs: [(1.95, 2.35), (1.85, 2.2)],
            arms: [(1.0, 0.15, 0.5, 0.1), (1.0, 0.15, 0.5, 0.1)],
            spread: 0.06,
        },
        Pose::Eat => Angles {
            bend: 0.15,
            nod: 0.15,
            legs: [(1.95, 2.35), (1.85, 2.2)],
            arms: [(1.0, 0.15, 0.5, 0.1), (0.5, 0.05, 2.3, 0.35)],
            spread: 0.06,
        },
        Pose::Drink => Angles {
            bend: 0.55,
            nod: 0.2,
            legs: [(0.15, 1.65), (0.15, 1.65)],
            arms: [(0.9, 0.05, 1.5, 0.35); 2],
            spread: 0.05,
        },
        Pose::Pick => Angles {
            bend: 0.55,
            nod: 0.35,
            legs: [(1.35, 2.45), (1.2, 2.3)],
            arms: [(0.9, 0.2, 0.6, 0.0), (0.55, 0.12, 0.15, 0.0)],
            spread: 0.07,
        },
        Pose::Stoop => Angles {
            bend: 1.2,
            nod: -0.3,
            legs: [(0.18, 0.3), (0.12, 0.25)],
            arms: [(0.2, 0.12, 0.05, 0.05); 2],
            spread: 0.06,
        },
        Pose::Fish => Angles {
            bend: 0.04,
            nod: 0.1,
            legs: [(0.18, 0.05), (-0.12, 0.08)],
            arms: [(0.75, 0.05, 0.75, 0.25), (0.95, 0.12, 0.45, 0.15)],
            spread: 0.04,
        },
        Pose::Crouch => Angles {
            bend: 0.42,
            nod: 0.05,
            legs: [(1.4, 2.5), (1.3, 2.4)],
            arms: [(0.95, 0.15, 0.75, 0.1); 2],
            spread: 0.08,
        },
        Pose::Reach => Angles {
            bend: -0.06,
            nod: -0.35,
            legs: [(0.1, 0.05), (-0.08, 0.08)],
            arms: [(2.55, 0.15, 0.35, 0.0); 2],
            spread: 0.05,
        },
        Pose::Hoe => Angles {
            bend: 0.7,
            nod: 0.0,
            legs: [(0.32, 0.25), (-0.15, 0.15)],
            arms: [(0.75, 0.05, 0.45, 0.3), (0.55, 0.05, 0.3, 0.3)],
            spread: 0.05,
        },
        Pose::Tend => Angles {
            bend: 0.75,
            nod: 0.1,
            legs: [(0.45, 0.7), (0.3, 0.6)],
            arms: [(0.45, 0.1, 0.15, 0.05); 2],
            spread: 0.06,
        },
        Pose::Huddle => Angles {
            bend: 0.14,
            nod: 0.3,
            legs: [(0.02, 0.06); 2],
            arms: [(0.35, 0.02, 1.75, 0.7); 2],
            spread: 0.0,
        },
        Pose::Lie => Angles {
            bend: 0.3,
            nod: 0.25,
            legs: [(0.75, 1.1), (0.55, 0.9)],
            arms: [(1.1, 0.0, 1.3, 0.3), (0.8, 0.0, 1.5, 0.3)],
            spread: 0.02,
        },
    };
    // Something carried changes the arms: wood on the right shoulder, a basket on the left arm.
    if pose.upright() && !matches!(pose, Pose::Fish | Pose::Reach | Pose::Huddle) {
        match carry {
            Carry::Wood => a.arms[1] = (0.35, 0.25, 2.6, 0.2),
            Carry::Food => a.arms[0] = (0.15, 0.25, 1.45, 0.25),
            Carry::None => {}
        }
    }
    a
}

/// Where the joints are, standing on y = 0, facing +x, left at +z.
#[derive(Clone, Copy, Debug)]
struct Rig {
    pelvis: [f32; 3],
    chest: [f32; 3],
    neck: [f32; 3],
    head: [f32; 3],
    /// The body's own axes in the world: up the spine, forward out of the chest, to the left;
    /// and the head's forward.
    up: [f32; 3],
    fwd: [f32; 3],
    left: [f32; 3],
    face: [f32; 3],
    /// Turns body-space shapes (x forward, y up the spine) into place.
    turn: M3,
    head_turn: M3,
    hips: [[f32; 3]; 2],
    knees: [[f32; 3]; 2],
    ankles: [[f32; 3]; 2],
    toes: [[f32; 3]; 2],
    shoulders: [[f32; 3]; 2],
    elbows: [[f32; 3]; 2],
    hands: [[f32; 3]; 2],
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn lerp(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    add(a, figures::scale(sub(b, a), t))
}

fn len(a: [f32; 3]) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn sc(a: [f32; 3], k: f32) -> [f32; 3] {
    figures::scale(a, k)
}

fn rig(body: Body, pose: Pose, carry: Carry) -> Rig {
    let f = frame_of(body);
    let a = angles(pose, carry);
    let sit = matches!(pose, Pose::Sit | Pose::Eat);
    let pelvis = [0.0, 0.0, 0.0];
    let up = [a.bend.sin(), a.bend.cos(), 0.0];
    let chest = add(pelvis, sc(up, f.torso));
    let nod = a.bend + a.nod;
    let neck = add(
        chest,
        sc(
            [
                (a.bend + a.nod * 0.5).sin(),
                (a.bend + a.nod * 0.5).cos(),
                0.0,
            ],
            f.neck,
        ),
    );
    let head = add(neck, sc([nod.sin(), nod.cos(), 0.0], f.head * 0.92));
    let mut hips = [[0.0; 3]; 2];
    let mut knees = hips;
    let mut ankles = hips;
    let mut toes = hips;
    for (i, side) in [1.0f32, -1.0].into_iter().enumerate() {
        let (h, k) = a.legs[i];
        let hip = [0.0, -0.02, side * f.hip];
        let splay = side * a.spread;
        let d1 = norm([h.sin(), -h.cos(), splay]);
        let knee = add(hip, sc(d1, f.thigh));
        let b = h - k;
        let d2 = norm([b.sin(), -b.cos(), splay]);
        let ankle = add(knee, sc(d2, f.shin));
        // The foot lies along the ground, or along the shin's back when kneeling.
        let toe = if k > 1.4 && h < 0.6 {
            add(ankle, sc(norm(sub(ankle, knee)), f.ankle * 2.6))
        } else {
            add(ankle, [f.ankle * 3.6, -f.ankle * 0.8, 0.0])
        };
        hips[i] = hip;
        knees[i] = knee;
        ankles[i] = ankle;
        toes[i] = toe;
    }
    let mut shoulders = hips;
    let mut elbows = hips;
    let mut hands = hips;
    for (i, side) in [1.0f32, -1.0].into_iter().enumerate() {
        let (fl, out, el, inw) = a.arms[i];
        let sh = add(
            add(chest, sc(up, -f.neck * 0.6)),
            [0.0, 0.0, side * f.shoulder],
        );
        let d1 = [
            fl.sin() * out.cos(),
            -fl.cos() * out.cos(),
            side * out.sin(),
        ];
        let elbow = add(sh, sc(d1, f.upper));
        let g = fl + el;
        let d2 = norm([g.sin(), -g.cos(), side * (out * 0.5 - inw)]);
        let hand = add(elbow, sc(d2, f.fore));
        shoulders[i] = sh;
        elbows[i] = elbow;
        hands[i] = hand;
    }
    let mut r = Rig {
        pelvis,
        chest,
        neck,
        head,
        up,
        fwd: [a.bend.cos(), -a.bend.sin(), 0.0],
        left: [0.0, 0.0, 1.0],
        face: [nod.cos(), -nod.sin(), 0.0],
        turn: pitch(-a.bend),
        head_turn: pitch(-nod),
        hips,
        knees,
        ankles,
        toes,
        shoulders,
        elbows,
        hands,
    };
    if pose == Pose::Lie {
        // Asleep on the left side: the spine along +x, the face to the side.
        let t = mm(&roll(-PI / 2.0), &pitch(-PI / 2.0));
        r = r.turned(&t);
    }
    // Rest on whatever is lowest: the soles, the knees when kneeling, the seat when sitting,
    // the side when lying.
    let mut low = f32::MAX;
    for i in 0..2 {
        low = low
            .min(r.ankles[i][1] - f.ankle)
            .min(r.toes[i][1] - f.ankle * 0.4)
            .min(r.knees[i][1] - f.ankle * 1.2)
            .min(r.hands[i][1] - f.ankle * 0.8)
            .min(r.shoulders[i][1] - f.chest_d);
    }
    low = low.min(r.head[1] - f.head);
    if sit || pose == Pose::Lie {
        low = low.min(r.pelvis[1] - f.hip * 1.3);
    }
    r.lift(-low);
    r
}

impl Rig {
    fn points(&mut self) -> Vec<&mut [f32; 3]> {
        let mut v: Vec<&mut [f32; 3]> = vec![
            &mut self.pelvis,
            &mut self.chest,
            &mut self.neck,
            &mut self.head,
        ];
        for a in [
            &mut self.hips,
            &mut self.knees,
            &mut self.ankles,
            &mut self.toes,
            &mut self.shoulders,
            &mut self.elbows,
            &mut self.hands,
        ] {
            let [x, y] = a;
            v.push(x);
            v.push(y);
        }
        v
    }

    fn turned(mut self, t: &M3) -> Rig {
        for p in self.points() {
            *p = mul(t, *p);
        }
        self.up = mul(t, self.up);
        self.fwd = mul(t, self.fwd);
        self.left = mul(t, self.left);
        self.face = mul(t, self.face);
        self.turn = mm(t, &self.turn);
        self.head_turn = mm(t, &self.head_turn);
        self
    }

    fn lift(&mut self, dy: f32) {
        for p in self.points() {
            p[1] += dy;
        }
    }
}

/// A tube from `a` to `b` whose cross-section is an ellipse, `ra` = (half-width along `side`,
/// half-depth across it) at `a` and `rb` at `b`, closed at both ends.
#[allow(clippy::too_many_arguments)]
fn tube(
    k: &mut Kit,
    a: [f32; 3],
    b: [f32; 3],
    side: [f32; 3],
    ra: (f32, f32),
    rb: (f32, f32),
    colour: [f32; 3],
    dyed: bool,
) {
    const SIDES: usize = 10;
    let t = norm(sub(b, a));
    let dot = side[0] * t[0] + side[1] * t[1] + side[2] * t[2];
    let s = norm(sub(side, sc(t, dot)));
    let q = [
        t[1] * s[2] - t[2] * s[1],
        t[2] * s[0] - t[0] * s[2],
        t[0] * s[1] - t[1] * s[0],
    ];
    let first = k.out.vertices.len() as u32;
    for (end, (rs, rq)) in [(a, ra), (b, rb)] {
        for i in 0..SIDES {
            let ang = 2.0 * PI * i as f32 / SIDES as f32;
            let (c, sn) = (ang.cos(), ang.sin());
            let p = add(end, add(sc(s, c * rs), sc(q, sn * rq)));
            let n = add(sc(s, c / rs.max(1e-4)), sc(q, sn / rq.max(1e-4)));
            k.vertex(p, n, colour, dyed);
        }
    }
    let n = SIDES as u32;
    for i in 0..n {
        let (x, y) = (first + i, first + (i + 1) % n);
        k.out
            .indices
            .extend_from_slice(&[x, y, x + n, y, y + n, x + n]);
    }
    // Flat ends.
    for (end, base, normal) in [(a, first, sc(t, -1.0)), (b, first + n, t)] {
        let c = k.vertex(end, normal, colour, dyed);
        let ring: Vec<u32> = (0..n)
            .map(|i| {
                let v = k.out.vertices[(base + i) as usize];
                k.vertex(v.position, normal, colour, dyed)
            })
            .collect();
        for i in 0..n as usize {
            k.out
                .indices
                .extend_from_slice(&[c, ring[i], ring[(i + 1) % n as usize]]);
        }
    }
}

/// A straight round rod with flat ends: sticks, poles, logs. Cheaper than a limb.
fn rod(k: &mut Kit, a: [f32; 3], b: [f32; 3], ra: f32, rb: f32, colour: [f32; 3], dyed: bool) {
    let t = norm(sub(b, a));
    let side = if t[1].abs() < 0.9 {
        [0.0, 1.0, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    tube(k, a, b, side, (ra, ra), (rb, rb), colour, dyed);
}

/// A flat board: corner, two edges, and a thickness along their normal.
fn slab(k: &mut Kit, o: [f32; 3], u: [f32; 3], v: [f32; 3], thick: f32, colour: [f32; 3]) {
    let n = norm([
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ]);
    let w = sc(n, thick);
    let c = |a: f32, b: f32, d: f32| add(add(add(o, sc(u, a)), sc(v, b)), sc(w, d));
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        (
            n,
            [c(0., 0., 1.), c(1., 0., 1.), c(1., 1., 1.), c(0., 1., 1.)],
        ),
        (
            sc(n, -1.0),
            [c(0., 0., 0.), c(0., 1., 0.), c(1., 1., 0.), c(1., 0., 0.)],
        ),
        (
            norm(u),
            [c(1., 0., 0.), c(1., 1., 0.), c(1., 1., 1.), c(1., 0., 1.)],
        ),
        (
            sc(norm(u), -1.0),
            [c(0., 0., 0.), c(0., 0., 1.), c(0., 1., 1.), c(0., 1., 0.)],
        ),
        (
            norm(v),
            [c(0., 1., 0.), c(0., 1., 1.), c(1., 1., 1.), c(1., 1., 0.)],
        ),
        (
            sc(norm(v), -1.0),
            [c(0., 0., 0.), c(1., 0., 0.), c(1., 0., 1.), c(0., 0., 1.)],
        ),
    ];
    for (normal, q) in faces {
        let i: Vec<u32> = q
            .iter()
            .map(|&p| k.vertex(p, normal, colour, false))
            .collect();
        k.out
            .indices
            .extend_from_slice(&[i[0], i[1], i[2], i[0], i[2], i[3]]);
    }
}

const SKIN: [u8; 3] = [214, 164, 134];
const LEATHER: [u8; 3] = [64, 46, 34];
const LINEN: [u8; 3] = [196, 184, 156];
const HOSE: [u8; 3] = [80, 70, 60];
const WRAPS: [u8; 3] = [150, 138, 112];
const BRONZE: [u8; 3] = [150, 112, 58];
const BIRCH: [u8; 3] = [208, 202, 188];
const DEADWOOD: [u8; 3] = [128, 108, 84];
const WICKER: [u8; 3] = [124, 102, 72];
const POLE: [u8; 3] = [150, 120, 84];

fn c(rgb: [u8; 3]) -> [f32; 3] {
    lin(rgb[0], rgb[1], rgb[2])
}

/// The parts a person is built from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Layer {
    /// Head, hands and feet, and the main garment (dyed).
    Body,
    /// Trousers (dyed) and leg wraps.
    Legs,
    /// Cloak and hood (dyed).
    Wrap,
    /// Hair and beard (dyed), or a headcloth.
    Hair,
    /// What is in their hands.
    Held,
}

/// One mesh part of a person: a layer, and only what that layer's shape depends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Cut {
    layer: Layer,
    body: Body,
    pose: Pose,
    carry: Carry,
    wrap: Wrap,
    beard: bool,
    scarf: bool,
}

/// The parts one person needs, with the dye of each.
fn cuts(p: &Person) -> Vec<(Cut, [f32; 3])> {
    let base = Cut {
        layer: Layer::Body,
        body: p.body,
        pose: p.pose,
        carry: Carry::None,
        wrap: Wrap::None,
        beard: false,
        scarf: false,
    };
    let mut v = vec![(
        Cut {
            carry: p.carry,
            ..base
        },
        p.dress.garment,
    )];
    if !p.body.female() {
        v.push((
            Cut {
                layer: Layer::Legs,
                ..base
            },
            p.dress.legs,
        ));
    }
    if p.wrap != Wrap::None {
        v.push((
            Cut {
                layer: Layer::Wrap,
                carry: p.carry,
                wrap: p.wrap,
                ..base
            },
            p.dress.cloak,
        ));
    }
    let hooded = p.wrap == Wrap::Closed;
    if !hooded || p.beard {
        v.push((
            Cut {
                layer: Layer::Hair,
                wrap: if hooded { Wrap::Closed } else { Wrap::None },
                beard: p.beard,
                scarf: p.scarf && !hooded,
                ..base
            },
            p.dress.hair,
        ));
    }
    let holds = p.carry != Carry::None
        || matches!(p.pose, Pose::Fish | Pose::Hoe | Pose::Reach | Pose::Stoop);
    if holds {
        v.push((
            Cut {
                layer: Layer::Held,
                carry: p.carry,
                ..base
            },
            [1.0; 3],
        ));
    }
    v
}

/// Build one part of a person, standing height 1, facing +x.
fn person_shape(out: &mut Figures, part: u32, cut: Cut) {
    let r = rig(cut.body, cut.pose, cut.carry);
    let f = frame_of(cut.body);
    let mut k = Kit { out, part };
    let k = &mut k;
    let white = [1.0; 3];
    let l = f.limb;
    match cut.layer {
        Layer::Body => {
            let skin = c(SKIN);
            // Head, a nose to show which way it faces, neck.
            k.blob(
                r.head,
                [f.head * 0.86, f.head, f.head * 0.8],
                r.head_turn,
                skin,
                false,
            );
            k.blob(
                add(
                    r.head,
                    add(sc(r.face, f.head * 0.85), sc(r.up, -f.head * 0.1)),
                ),
                [f.head * 0.2; 3],
                r.head_turn,
                skin,
                false,
            );
            k.limb(r.chest, r.neck, f.head * 0.45, f.head * 0.42, skin, false);
            for i in 0..2 {
                k.blob(r.hands[i], [f.head * 0.38; 3], r.turn, skin, false);
            }
            let female = cut.body.female();
            // The garment takes the person's dye.
            let (cloth, cloth_dyed) = (white, true);
            // The chest, and the shoulders.
            let mid = lerp(r.pelvis, r.chest, 0.55);
            k.blob(
                mid,
                [f.chest_d, f.torso * 0.58, f.chest_w],
                r.turn,
                cloth,
                cloth_dyed,
            );
            for i in 0..2 {
                k.blob(
                    r.shoulders[i],
                    [f.chest_d * 0.75; 3],
                    r.turn,
                    if cut.body == Body::Woman {
                        c(LINEN)
                    } else {
                        cloth
                    },
                    cut.body != Body::Woman,
                );
            }
            // Sleeves to the wrist: the tunic's, or the underdress's linen.
            let (sleeve, sleeve_dyed) = if cut.body == Body::Woman {
                (c(LINEN), false)
            } else {
                (cloth, true)
            };
            for i in 0..2 {
                let wrist = lerp(r.elbows[i], r.hands[i], 0.78);
                k.limb(
                    r.shoulders[i],
                    r.elbows[i],
                    f.head * 0.54 * l,
                    f.head * 0.45 * l,
                    sleeve,
                    sleeve_dyed,
                );
                k.limb(
                    r.elbows[i],
                    wrist,
                    f.head * 0.44 * l,
                    f.head * 0.36 * l,
                    sleeve,
                    sleeve_dyed,
                );
            }
            // Shoes, and stockinged shins under a dress.
            for i in 0..2 {
                let foot = lerp(r.ankles[i], r.toes[i], 0.5);
                let along = norm(sub(r.toes[i], r.ankles[i]));
                let turn = foot_turn(along);
                k.blob(
                    sub(foot, [0.0, f.ankle * 0.25, 0.0]),
                    [
                        len(sub(r.toes[i], r.ankles[i])) * 0.62,
                        f.ankle * 0.9,
                        f.ankle * 1.05,
                    ],
                    turn,
                    c(LEATHER),
                    false,
                );
                if female {
                    k.limb(
                        lerp(r.knees[i], r.ankles[i], 0.2),
                        r.ankles[i],
                        f.head * 0.5,
                        f.head * 0.42,
                        c(HOSE),
                        false,
                    );
                    k.limb(
                        r.hips[i],
                        r.knees[i],
                        f.head * 0.72,
                        f.head * 0.6,
                        if cut.body == Body::Woman {
                            c(LINEN)
                        } else {
                            cloth
                        },
                        cut.body != Body::Woman,
                    );
                }
            }
            // The skirt: to the knee on a tunic, to the ankle on a dress.
            let waist = add(r.pelvis, sc(r.up, f.torso * 0.12));
            let knees = lerp(r.knees[0], r.knees[1], 0.5);
            let ankles = lerp(r.ankles[0], r.ankles[1], 0.5);
            let low = r.pelvis[1] < f.hip_y * 0.6;
            let hem = if female {
                if low {
                    lerp(knees, ankles, 0.55)
                } else {
                    add(ankles, [0.0, f.ankle * 1.3, 0.0])
                }
            } else {
                lerp(knees, add(r.pelvis, sc(r.up, -f.thigh)), 0.25)
            };
            let feet_apart = len(sub(
                lerp(r.knees[0], r.ankles[0], if female { 0.8 } else { 0.0 }),
                lerp(r.knees[1], r.ankles[1], if female { 0.8 } else { 0.0 }),
            ));
            let spread = (feet_apart * 0.5 + f.head * 0.9).max(f.hip + f.head * 0.9);
            let skirt_top = (f.hip + f.head * 0.75, f.chest_d * 1.05);
            let skirt_hem = (spread, spread.max(f.chest_d * 1.5));
            if cut.body == Body::Woman {
                // Linen underdress to the ankle, the wool apron dress over it a hand shorter.
                tube(k, waist, hem, r.left, skirt_top, skirt_hem, c(LINEN), false);
                let apron_hem = lerp(waist, hem, 0.86);
                tube(
                    k,
                    add(waist, sc(r.up, f.torso * 0.05)),
                    apron_hem,
                    r.left,
                    (skirt_top.0 * 1.08, skirt_top.1 * 1.08),
                    (skirt_hem.0 * 1.06, skirt_hem.1 * 1.06),
                    cloth,
                    true,
                );
                // Two oval brooches holding its straps.
                for side in [1.0f32, -1.0] {
                    let at = add(
                        add(r.chest, sc(r.up, -f.torso * 0.22)),
                        add(
                            sc(r.fwd, f.chest_d * 0.95),
                            sc(r.left, side * f.chest_w * 0.5),
                        ),
                    );
                    k.blob(
                        at,
                        [f.head * 0.18, f.head * 0.26, f.head * 0.22],
                        r.turn,
                        c(BRONZE),
                        false,
                    );
                }
            } else {
                tube(k, waist, hem, r.left, skirt_top, skirt_hem, cloth, true);
                if cut.body == Body::Man || cut.body == Body::Boy {
                    // A leather belt.
                    tube(
                        k,
                        add(waist, sc(r.up, f.torso * 0.02)),
                        add(waist, sc(r.up, f.torso * 0.1)),
                        r.left,
                        (skirt_top.0 * 1.04, skirt_top.1 * 1.06),
                        (skirt_top.0 * 1.02, skirt_top.1 * 1.04),
                        c(LEATHER),
                        false,
                    );
                }
            }
        }
        Layer::Legs => {
            for i in 0..2 {
                k.limb(
                    r.hips[i],
                    r.knees[i],
                    f.head * 0.78,
                    f.head * 0.62,
                    white,
                    true,
                );
                let wrap_top = lerp(r.knees[i], r.ankles[i], 0.15);
                k.limb(
                    r.knees[i],
                    wrap_top,
                    f.head * 0.6,
                    f.head * 0.58,
                    white,
                    true,
                );
                k.limb(
                    wrap_top,
                    r.ankles[i],
                    f.head * 0.58,
                    f.head * 0.46,
                    c(WRAPS),
                    false,
                );
            }
        }
        Layer::Wrap => {
            let back = sc(r.fwd, -1.0);
            if cut.pose == Pose::Lie {
                // The cloak spread over the sleeper as a blanket, head left out.
                let from = lerp(r.chest, r.neck, 0.3);
                let to = lerp(r.knees[0], r.ankles[0], 0.7);
                let mid = lerp(from, to, 0.5);
                let d = sub(to, from);
                let length = len(d) * 0.5 + f.head;
                let heading = d[2].atan2(d[0]);
                let lowest = 0.0f32;
                let top = r.chest[1].max(r.knees[0][1]) + f.chest_d * 0.6;
                let half_h = (top - lowest) * 0.5;
                k.blob(
                    [mid[0], lowest + half_h, mid[2]],
                    [length, half_h, f.shoulder * 1.5],
                    yaw(heading),
                    white,
                    true,
                );
                return;
            }
            let collar = add(r.chest, sc(r.up, -f.neck * 0.2));
            if cut.wrap == Wrap::Cape {
                // Over the shoulders, and down the back to the calf (or the ground).
                let top = add(collar, sc(back, f.chest_d * 0.55));
                let drop = (top[1] - 0.06).min(0.42);
                let trail = if matches!(cut.pose, Pose::Walk(_) | Pose::Run(_)) {
                    0.06
                } else {
                    0.02
                };
                let bottom = add(
                    add(top, [0.0, -drop, 0.0]),
                    sc(back, trail + f.chest_d * 0.2),
                );
                tube(
                    k,
                    top,
                    bottom,
                    r.left,
                    (f.shoulder * 0.75, f.chest_d * 0.4),
                    (f.shoulder + f.head * 0.3, f.chest_d * 0.55),
                    white,
                    true,
                );
                k.blob(
                    add(collar, sc(back, f.chest_d * 0.15)),
                    [f.chest_d * 1.25, f.head * 0.75, f.shoulder + f.head * 0.45],
                    r.turn,
                    white,
                    true,
                );
                // Pinned at the right shoulder.
                k.blob(
                    add(
                        r.shoulders[1],
                        add(sc(r.fwd, f.chest_d * 0.9), sc(r.up, f.head * 0.2)),
                    ),
                    [f.head * 0.22; 3],
                    r.turn,
                    c(BRONZE),
                    false,
                );
            } else {
                // Closed round the body to below the knee, and the hood up.
                let low = r.pelvis[1] < f.hip_y * 0.6;
                let bottom = if low {
                    let k2 = lerp(r.knees[0], r.knees[1], 0.5);
                    let m = lerp(r.pelvis, k2, 0.5);
                    [m[0], f.head * 0.6, m[2]]
                } else {
                    let m = lerp(r.pelvis, lerp(r.knees[0], r.knees[1], 0.5), 1.0);
                    [m[0], (m[1] - f.thigh * 0.35).max(f.head * 0.5), m[2]]
                };
                let reach = if low {
                    let k2 = lerp(r.knees[0], r.knees[1], 0.5);
                    len(sub(k2, r.pelvis)) * 0.65
                } else {
                    f.chest_d * 1.6
                };
                tube(
                    k,
                    collar,
                    bottom,
                    r.left,
                    (f.shoulder + f.head * 0.4, f.chest_d + f.head * 0.5),
                    (
                        f.shoulder + f.head * 1.0,
                        reach.max(f.chest_d + f.head * 0.9),
                    ),
                    white,
                    true,
                );
                k.blob(
                    collar,
                    [f.chest_d * 1.3, f.head * 0.8, f.shoulder + f.head * 0.5],
                    r.turn,
                    white,
                    true,
                );
                k.blob(
                    add(
                        add(r.head, sc(r.face, -f.head * 0.38)),
                        sc(r.up, f.head * 0.08),
                    ),
                    [f.head * 1.12, f.head * 1.18, f.head * 1.08],
                    r.head_turn,
                    white,
                    true,
                );
            }
        }
        Layer::Hair => {
            if cut.wrap != Wrap::Closed {
                if cut.scarf {
                    let linen = c(LINEN);
                    k.blob(
                        add(
                            add(r.head, sc(r.face, -f.head * 0.22)),
                            sc(r.up, f.head * 0.1),
                        ),
                        [f.head * 0.98, f.head * 1.02, f.head * 0.95],
                        r.head_turn,
                        linen,
                        false,
                    );
                    k.limb(
                        add(r.head, sc(r.face, -f.head * 0.8)),
                        add(
                            add(r.head, sc(r.face, -f.head * 1.0)),
                            sc(r.up, -f.head * 2.0),
                        ),
                        f.head * 0.4,
                        f.head * 0.3,
                        linen,
                        false,
                    );
                } else {
                    k.blob(
                        add(
                            add(r.head, sc(r.face, -f.head * 0.2)),
                            sc(r.up, f.head * 0.08),
                        ),
                        [f.head * 0.86, f.head * 0.98, f.head * 0.88],
                        r.head_turn,
                        white,
                        true,
                    );
                    if cut.body.female() {
                        // A braid down the back.
                        k.limb(
                            add(r.head, sc(r.face, -f.head * 0.75)),
                            add(
                                add(r.head, sc(r.face, -f.head * 1.0)),
                                sc(r.up, -f.head * 2.6),
                            ),
                            f.head * 0.28,
                            f.head * 0.18,
                            white,
                            true,
                        );
                    }
                }
            }
            if cut.beard {
                k.blob(
                    add(
                        add(r.head, sc(r.face, f.head * 0.55)),
                        sc(r.up, -f.head * 0.62),
                    ),
                    [f.head * 0.5, f.head * 0.62, f.head * 0.62],
                    r.head_turn,
                    white,
                    true,
                );
            }
        }
        Layer::Held => held(k, &r, &f, cut),
    }
}

/// A turn that lays a blob's long axis along `along`, keeping it level side to side.
fn foot_turn(along: [f32; 3]) -> M3 {
    let h = along[2].atan2(along[0]);
    let p = along[1].atan2(along[0].hypot(along[2]));
    mm(&yaw(h), &pitch(p))
}

/// What a person holds, by pose and what they carry.
fn held(k: &mut Kit, r: &Rig, f: &Frame, cut: Cut) {
    let hands = lerp(r.hands[0], r.hands[1], 0.5);
    match cut.pose {
        Pose::Fish => {
            // A rod held out over the water, the line down into it.
            let butt = add(r.hands[1], sc(sub(r.hands[1], r.hands[0]), 0.4));
            let dir = norm(add(r.fwd, [0.0, 0.55, 0.0]));
            let tip = add(butt, sc(dir, 1.7));
            rod(k, butt, tip, 0.011, 0.004, c(POLE), false);
            let water = [tip[0] + 0.1, -0.25, tip[2]];
            rod(k, tip, water, 0.0018, 0.0018, c(LINEN), false);
        }
        Pose::Hoe => {
            // A hoe: shaft through both hands, the blade in the ground ahead.
            let blade = [hands[0] + 0.32, 0.03, hands[2] * 0.5];
            let dir = norm(sub(blade, hands));
            let top = add(hands, sc(dir, -0.2));
            rod(k, top, blade, 0.012, 0.012, c(POLE), false);
            k.blob(
                add(blade, [-0.02, 0.0, 0.0]),
                [0.025, 0.06, 0.05],
                pitch(-0.5),
                c(HOSE),
                false,
            );
        }
        Pose::Reach => {
            // A cut sod of turf lifted up onto the roof.
            let hands = lerp(r.hands[0], r.hands[1], 0.5);
            let across = norm(sub(r.hands[0], r.hands[1]));
            slab(
                k,
                add(add(hands, sc(across, -0.17)), [-0.1, 0.0, 0.0]),
                sc(across, 0.34),
                [0.2, 0.02, 0.0],
                0.05,
                lin(92, 84, 50),
            );
        }
        Pose::Stoop if cut.carry == Carry::None => {
            // A stick just picked up.
            let h = r.hands[1];
            rod(
                k,
                add(h, [-0.05, 0.0, -0.25]),
                add(h, [0.05, 0.0, 0.25]),
                0.014,
                0.01,
                c(DEADWOOD),
                false,
            );
        }
        _ => {}
    }
    let on_body =
        cut.pose.upright() && !matches!(cut.pose, Pose::Fish | Pose::Reach | Pose::Huddle);
    match cut.carry {
        Carry::Wood => {
            // A bundle of sticks on the back, held by a cord over the right shoulder, or laid
            // down beside them.
            let (centre, along) = if on_body {
                (
                    add(
                        lerp(r.chest, r.pelvis, 0.3),
                        sc(r.fwd, -(f.chest_d + f.head * 0.75)),
                    ),
                    norm(add(sc(r.up, 0.8), sc(r.fwd, -0.3))),
                )
            } else {
                ([0.05, 0.05, -0.32], [1.0, 0.0, 0.0])
            };
            let across = if along[1].abs() > 0.9 {
                [0.0, 0.0, 1.0]
            } else {
                norm([-along[2], 0.0, along[0]])
            };
            let other = norm([
                along[1] * across[2] - along[2] * across[1],
                along[2] * across[0] - along[0] * across[2],
                along[0] * across[1] - along[1] * across[0],
            ]);
            for i in 0..9 {
                let a = i as f32 * 2.4;
                let rr = 0.022 + 0.018 * ((i % 3) as f32 / 2.0);
                let off = add(sc(across, a.cos() * rr * 1.6), sc(other, a.sin() * rr));
                let l = 0.24 + 0.035 * ((i * 7) % 4) as f32;
                let colour = match i % 3 {
                    0 => c(BIRCH),
                    1 => c(DEADWOOD),
                    _ => lin(96, 82, 66),
                };
                let shift = 0.03 * ((i * 5) % 3) as f32 - 0.03;
                rod(
                    k,
                    add(add(centre, off), sc(along, -l + shift)),
                    add(add(centre, off), sc(along, l + shift)),
                    0.014,
                    0.011,
                    colour,
                    false,
                );
            }
            // Two cords round it.
            for t in [-0.12f32, 0.12] {
                let at = add(centre, sc(along, t));
                tube(
                    k,
                    add(at, sc(along, -0.008)),
                    add(at, sc(along, 0.008)),
                    across,
                    (0.075, 0.05),
                    (0.075, 0.05),
                    c(LEATHER),
                    false,
                );
            }
        }
        Carry::Food => {
            // A birch-bark basket on the left arm, or set down beside them.
            let rim = if on_body {
                add(r.hands[0], [0.0, -0.01, 0.0])
            } else {
                [0.12, 0.13, 0.3]
            };
            let base = add(rim, [0.0, -0.12, 0.0]);
            tube(
                k,
                base,
                rim,
                [0.0, 0.0, 1.0],
                (0.06, 0.06),
                (0.075, 0.075),
                c(WICKER),
                false,
            );
            k.blob(
                add(rim, [0.0, 0.005, 0.0]),
                [0.068, 0.025, 0.068],
                yaw(0.0),
                lin(70, 46, 64),
                false,
            );
        }
        Carry::None => {}
    }
}

/// A day's spots by person, in hour order.
fn by_person(people: &PeopleDay) -> HashMap<u32, BTreeMap<u8, &PersonSpot>> {
    let mut m: HashMap<u32, BTreeMap<u8, &PersonSpot>> = HashMap::new();
    for s in &people.spots {
        m.entry(s.id).or_default().insert(s.hour, s);
    }
    m
}

/// Metres on the drawn land from the sim's decimetres from the north-west corner.
fn metres(scene: &Scene, x_dm: u16, y_dm: u16) -> (f32, f32) {
    let half = scene.cell_m as f32 / 2.0;
    (x_dm as f32 / 10.0 - half, y_dm as f32 / 10.0 - half)
}

/// Open water this month on the cell under a spot.
fn wet(scene: &Scene, day: &Day, frame: &[u8], x: f32, z: f32) -> bool {
    let cell = scene.cell_m as f32;
    let n = scene.size as i64;
    let (c, r) = ((x / cell).round() as i64, (z / cell).round() as i64);
    if c < 0 || r < 0 || c >= n || r >= n {
        return false;
    }
    let i = (r * n + c) as usize;
    let _ = day;
    frame[i * 4 + 1] >= water_class::OPEN
}

/// The way to the nearest open water within `reach` metres, if any.
fn towards_water(
    scene: &Scene,
    day: &Day,
    frame: &[u8],
    x: f32,
    z: f32,
    reach: f32,
) -> Option<(f32, f32)> {
    let cell = scene.cell_m as f32;
    let steps = (reach / cell).ceil() as i32;
    let mut best: Option<(f32, f32, f32)> = None;
    for dr in -steps..=steps {
        for dc in -steps..=steps {
            let (wx, wz) = (x + dc as f32 * cell, z + dr as f32 * cell);
            let (wx, wz) = ((wx / cell).round() * cell, (wz / cell).round() * cell);
            let d = (wx - x).hypot(wz - z);
            if d > reach || !wet(scene, day, frame, wx, wz) {
                continue;
            }
            if best.is_none_or(|b| d < b.2) {
                best = Some((wx - x, wz - z, d));
            }
        }
    }
    best.map(|(dx, dz, _)| (dx, dz))
}

/// Metres an hour's walk is drawn at: the same steady pace on screen as the animals, about
/// 1.5 m a second at speed 1; a longer way is spread over the whole hour.
const WALK_M_PER_HOUR: f32 = crate::live::PACE;
const RUN_M_PER_HOUR: f32 = 3.0 * crate::live::PACE;
/// A stride, metres, for which foot is forward.
const STRIDE_M: f32 = 0.7;

/// Where everyone was at `hour` (a fraction of the day's hours, 0..24), doing what, facing
/// where. `frame` is `scene.frame(day)`.
pub fn place_people(
    scene: &Scene,
    day: &Day,
    frame: &[u8],
    people: &PeopleDay,
    camp: &[CampThing],
    hour: f64,
) -> Vec<Person> {
    let h = (hour.floor() as i64).clamp(0, 23) as u8;
    let frac = (hour - h as f64).clamp(0.0, 1.0) as f32;
    let hours = by_person(people);
    // Hearths, burning or not: people tend them, eat and sit round them.
    let fires: Vec<(f32, f32)> = camp
        .iter()
        .filter(|c| matches!(c.kind, Kept::Hearth(_)))
        .map(|c| (c.x, c.z))
        .collect();
    let roofs: Vec<(f32, f32)> = camp
        .iter()
        .filter(|c| matches!(c.kind, Kept::Hut(_)))
        .map(|c| (c.x, c.z))
        .collect();
    let nearest = |list: &[(f32, f32)], x: f32, z: f32, reach: f32| {
        list.iter()
            .map(|&(fx, fz)| (fx - x, fz - z))
            .filter(|d| d.0.hypot(d.1) < reach)
            .min_by(|a, b| a.0.hypot(a.1).total_cmp(&b.0.hypot(b.1)))
    };
    let cool = day.temperature < 120 || day.rain > 0 || !(6..=21).contains(&h);
    let mut out: Vec<Person> = people
        .at(h)
        .map(|s| {
            let (x0, z0) = metres(scene, s.x_dm, s.y_dm);
            let (x1, z1) = metres(scene, s.to_x_dm, s.to_y_dm);
            let dist = (x1 - x0).hypot(z1 - z0);
            let pace = if s.running {
                RUN_M_PER_HOUR
            } else {
                WALK_M_PER_HOUR
            };
            let share = (dist / pace).clamp(0.05, 1.0);
            let moving = dist > 0.3 && frac < share && !s.lying;
            let t = (frac / share).min(1.0);
            let (x, z) = (x0 + (x1 - x0) * t, z0 + (z1 - z0) * t);
            let mine = &hours[&s.id];
            let last_move = || {
                let prev = mine.range(..h).next_back().map(|(_, p)| *p);
                prev.and_then(|p| {
                    let (a, b) = metres(scene, p.x_dm, p.y_dm);
                    let d = (x0 - a, z0 - b);
                    (d.0.hypot(d.1) > 0.3).then_some(d)
                })
            };
            let body = Body::of(s.female, s.age);
            let pose = if s.lying {
                Pose::Lie
            } else if moving {
                let left = (((dist * t) / STRIDE_M) as u32).is_multiple_of(2);
                if s.running {
                    Pose::Run(left)
                } else {
                    Pose::Walk(left)
                }
            } else {
                match s.task {
                    Task::Sleep | Task::Rest => Pose::Sit,
                    Task::Eat => Pose::Eat,
                    Task::Drink => Pose::Drink,
                    Task::Pick => Pose::Pick,
                    Task::Fish => Pose::Fish,
                    Task::Gather => Pose::Stoop,
                    Task::Fire => Pose::Crouch,
                    Task::Build => Pose::Reach,
                    Task::Drop => Pose::Tend,
                    Task::Take => Pose::Stand,
                    Task::Farm => Pose::Hoe,
                    // The asked chore: the body is at the asked spot, working it.
                    Task::Answer => Pose::Tend,
                }
            };
            let pose = match pose {
                Pose::Stand | Pose::Tend if s.cold => Pose::Huddle,
                // Small children don't fish, hoe or build: they sit by.
                Pose::Fish | Pose::Hoe | Pose::Reach if s.age < 6 => Pose::Sit,
                p => p,
            };
            let heading_to = |d: (f32, f32)| d.1.atan2(d.0);
            let heading = if moving {
                heading_to((x1 - x0, z1 - z0))
            } else {
                let aim = match s.task {
                    Task::Fish | Task::Drink => towards_water(scene, day, frame, x, z, 12.0),
                    Task::Fire => nearest(&fires, x, z, 6.0),
                    Task::Build => nearest(&roofs, x, z, 8.0),
                    _ => None,
                };
                match aim.filter(|d| d.0.hypot(d.1) > 0.05) {
                    Some(d) => heading_to(d),
                    None if dist > 0.3 => heading_to((x1 - x0, z1 - z0)),
                    None => match last_move() {
                        Some(d) => heading_to(d),
                        None => (hash(s.id as u64 ^ h as u64) % 360) as f32 / 180.0 * PI,
                    },
                }
            };
            let carry = if s.wood {
                Carry::Wood
            } else if s.food {
                Carry::Food
            } else {
                Carry::None
            };
            let wrap = if s.cold {
                Wrap::Closed
            } else if cool || s.lying {
                Wrap::Cape
            } else {
                Wrap::None
            };
            let grown = s.age >= 18;
            Person {
                id: s.id,
                x,
                y: 0.0,
                z,
                heading,
                stature: stature(s.id, s.female, s.age),
                body,
                pose,
                carry,
                wrap,
                beard: !s.female && s.age >= 18 && hash(s.id as u64 ^ 0xbea7d) % 10 < 7,
                scarf: s.female && grown && hash(s.id as u64 ^ 0x5ca7f) % 10 < 6,
                dress: dress_of(s.id, s.age),
            }
        })
        .collect();
    out.sort_by_key(|p| p.id);
    // Whoever works on a hut stands at its side, not inside it.
    for p in &mut out {
        if p.pose != Pose::Reach {
            continue;
        }
        if let Some(hut) = camp
            .iter()
            .filter(|c| matches!(c.kind, Kept::Hut(_)))
            .find(|c| (c.x - p.x).hypot(c.z - p.z) < 2.5)
        {
            let side = if p.id % 2 == 0 { 1.0 } else { -1.0 };
            let along = (hash(p.id as u64 ^ 0x417) % 100) as f32 / 100.0 * 2.4 - 1.2;
            let (c, s) = (hut.heading.cos(), hut.heading.sin());
            p.x = hut.x + c * along - s * side * 2.0;
            p.z = hut.z + s * along + c * side * 2.0;
            p.heading = (hut.z - p.z).atan2(hut.x - p.x);
        }
    }
    spread_out(&mut out, &fires);
    for p in &mut out {
        p.y = ground_y(scene, day, frame, p.x, p.z);
    }
    out
}

/// The sim may put several people on the same spot (at the fire, asleep in the hut): set them
/// side by side instead of inside each other. People at a fire sit round it, facing it.
fn spread_out(people: &mut [Person], fires: &[(f32, f32)]) {
    // Round each fire.
    for &(fx, fz) in fires {
        let ring: Vec<usize> = (0..people.len())
            .filter(|&i| {
                matches!(people[i].pose, Pose::Crouch | Pose::Eat | Pose::Sit)
                    && (people[i].x - fx).hypot(people[i].z - fz) < 1.6
            })
            .collect();
        let n = ring.len().max(1) as f32;
        let radius = (1.1f32).max(n * 0.78 / (2.0 * PI));
        for (k, &i) in ring.iter().enumerate() {
            let a = 2.0 * PI * k as f32 / n + (fx * 7.1 + fz * 3.3).sin();
            people[i].x = fx + radius * a.cos();
            people[i].z = fz + radius * a.sin();
            people[i].heading = (fz - people[i].z).atan2(fx - people[i].x);
        }
    }
    // Then anyone too close to someone placed before them steps aside: out along a spiral,
    // or for sleepers, side by side.
    let room = |p: &Person| -> f32 { if p.pose == Pose::Lie { 0.62 } else { 0.5 } };
    for i in 1..people.len() {
        let (x0, z0) = (people[i].x, people[i].z);
        for k in 1..=60u32 {
            let crowded = (0..i).any(|j| {
                (people[i].x - people[j].x).hypot(people[i].z - people[j].z)
                    < room(&people[i]).max(room(&people[j]))
            });
            if !crowded {
                break;
            }
            if people[i].pose == Pose::Lie {
                let side = people[i].heading + PI / 2.0;
                let step = (k as f32 / 2.0).ceil() * if k % 2 == 0 { 1.0 } else { -1.0 };
                people[i].x = x0 + side.cos() * 0.62 * step;
                people[i].z = z0 + side.sin() * 0.62 * step;
            } else {
                let a = k as f32 * 2.399_963 + people[i].id as f32;
                let r = 0.3 * (k as f32).sqrt();
                people[i].x = x0 + r * a.cos();
                people[i].z = z0 + r * a.sin();
            }
        }
    }
}

/// Something of the camp, where it stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CampThing {
    pub kind: Kept,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// Radians, +x towards +z.
    pub heading: f32,
    /// Lean along the heading, and to the side (radians).
    pub tilt: f32,
    pub heel: f32,
}

/// What the camp keeps, in a few sizes each so that one mesh serves many days.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kept {
    /// Stones and logs; burning or burnt out.
    Hearth(bool),
    /// So many logs.
    Pile(u8),
    /// So many baskets.
    Store(u8),
    /// A hut, its roof grown to so many tenths.
    Hut(u8),
    Boat,
    /// The sail spread over the boat as a tent.
    Sail,
}

const PILE_STEPS: [u8; 10] = [2, 4, 7, 11, 16, 22, 30, 40, 52, 66];
/// A metre of split birch round, kg.
const LOG_KG: f32 = 6.5;

/// The camp as it stood at `hour`. `frame` is `scene.frame(day)`.
pub fn place_camp(
    scene: &Scene,
    day: &Day,
    frame: &[u8],
    people: &PeopleDay,
    hour: f64,
) -> Vec<CampThing> {
    let h = (hour.floor() as i64).clamp(0, 23) as u32;
    let at = |c: &CampSpot| metres(scene, c.x_dm, c.y_dm);
    let fires: Vec<(f32, f32)> = people
        .camp
        .iter()
        .filter(|c| c.fire_hours != 0)
        .map(at)
        .collect();
    let mut out = Vec::new();
    for c in &people.camp {
        let (x, z) = at(c);
        let spin = (hash(c.x_dm as u64 * 65_536 + c.y_dm as u64) % 360) as f32 / 180.0 * PI;
        let ground = |x: f32, z: f32| ground_y(scene, day, frame, x, z);
        let mut put = |kind: Kept, dx: f32, dz: f32, heading: f32| {
            let (px, pz) = (x + dx, z + dz);
            out.push(CampThing {
                kind,
                x: px,
                y: ground(px, pz),
                z: pz,
                heading,
                tilt: 0.0,
                heel: 0.0,
            });
        };
        if c.fire_hours != 0 {
            put(Kept::Hearth(c.fire_hours & (1 << h) != 0), 0.0, 0.0, spin);
        }
        // Things that share a cell with a fire stand a little way off it.
        let off = if c.fire_hours != 0 { 2.2 } else { 0.0 };
        if c.pile_kg > 0 {
            let logs = (c.pile_kg as f32 / LOG_KG).ceil() as u32;
            let step = PILE_STEPS
                .iter()
                .position(|&n| n as u32 >= logs)
                .unwrap_or(PILE_STEPS.len() - 1);
            put(
                Kept::Pile(step as u8),
                off * spin.cos(),
                off * spin.sin(),
                spin,
            );
        }
        // A store under a roof stands by the door.
        let off = if c.roof > 0 && !c.boat { 2.4 } else { off };
        if c.store_kkcal > 0 {
            // A basket holds about ten kilos of dried fish or berries: 20 thousand kcal.
            let n = (c.store_kkcal as f32 / 20.0).ceil().clamp(1.0, 8.0) as u8;
            put(Kept::Store(n), -off * spin.sin(), off * spin.cos(), spin);
        }
        if c.boat {
            // Drawn up with its bow to the land, stern to the water.
            let w =
                towards_water(scene, day, frame, x, z, 16.0).unwrap_or((spin.cos(), spin.sin()));
            let heading = (-w.1).atan2(-w.0);
            let half = BOAT_LENGTH * 0.42;
            let (bx, bz) = (x + heading.cos() * half, z + heading.sin() * half);
            let (sx, sz) = (x - heading.cos() * half, z - heading.sin() * half);
            let (yb, ys) = (ground(bx, bz), ground(sx, sz));
            let y = ground(x, z).max((yb + ys) * 0.5);
            let tilt = ((yb - ys) / (2.0 * half)).atan().clamp(-0.25, 0.25);
            let heel = 0.08 + 0.04 * (spin.sin());
            out.push(CampThing {
                kind: Kept::Boat,
                x,
                y,
                z,
                heading,
                tilt,
                heel,
            });
            if c.roof > 0 {
                out.push(CampThing {
                    kind: Kept::Sail,
                    x,
                    y,
                    z,
                    heading,
                    tilt,
                    heel: 0.0,
                });
            }
        } else if c.roof > 0 {
            // The door towards the nearest fire, or to the south.
            let heading = fires
                .iter()
                .map(|&(fx, fz)| (fx - x, fz - z))
                .filter(|d| d.0.hypot(d.1) > 1.0 && d.0.hypot(d.1) < 20.0)
                .min_by(|a, b| a.0.hypot(a.1).total_cmp(&b.0.hypot(b.1)))
                .map(|d| d.1.atan2(d.0))
                .unwrap_or(PI / 2.0);
            let tenths = ((c.roof as f32 / 255.0) * 10.0).ceil().clamp(1.0, 10.0) as u8;
            put(Kept::Hut(tenths), 0.0, 0.0, heading);
        }
    }
    out
}

const BOAT_LENGTH: f32 = 8.0;

fn camp_shape(out: &mut Figures, part: u32, kind: Kept) {
    let mut k = Kit { out, part };
    let k = &mut k;
    match kind {
        Kept::Hearth(burning) => hearth(k, burning),
        Kept::Pile(step) => pile(k, PILE_STEPS[step as usize] as u32),
        Kept::Store(n) => store(k, n),
        Kept::Hut(tenths) => hut(k, tenths as f32 / 10.0),
        Kept::Boat => boat(k),
        Kept::Sail => sail(k),
    }
}

fn hearth(k: &mut Kit, burning: bool) {
    // A ring of stones.
    for i in 0..10 {
        let a = 2.0 * PI * i as f32 / 10.0;
        let h = hash(i as u64 ^ 0x57) % 1000;
        let r = 0.075 + 0.03 * (h as f32 / 1000.0);
        let grey = 100 + (h % 40) as u8;
        k.blob(
            [0.46 * a.cos(), r * 0.55, 0.46 * a.sin()],
            [r * 1.15, r * 0.75, r],
            yaw(a),
            lin(grey, grey - 4, grey - 10),
            false,
        );
    }
    // Ash, and logs: laid together while burning, burnt to stubs after.
    k.blob(
        [0.0, 0.0, 0.0],
        [0.36, 0.035, 0.36],
        yaw(0.0),
        lin(92, 88, 82),
        false,
    );
    let charred = lin(40, 32, 26);
    let wood = c(DEADWOOD);
    let n = if burning { 5 } else { 3 };
    for i in 0..n {
        let a = 2.0 * PI * i as f32 / n as f32 + 0.4;
        let (outer, inner) = if burning { (0.42, 0.05) } else { (0.3, 0.12) };
        let from = [outer * a.cos(), 0.04, outer * a.sin()];
        let to = [
            inner * a.cos(),
            if burning { 0.2 } else { 0.05 },
            inner * a.sin(),
        ];
        rod(k, from, lerp(from, to, 0.4), 0.035, 0.033, wood, false);
        rod(k, lerp(from, to, 0.4), to, 0.033, 0.028, charred, false);
    }
}

fn pile(k: &mut Kit, logs: u32) {
    // Logs a metre long laid crosswise in a stack that narrows as it rises, ranks of up to 28.
    let r = 0.06;
    let mut left = logs;
    let mut rank = 0;
    while left > 0 {
        let n = left.min(28);
        left -= n;
        let mut base = 1;
        while base * (base + 1) / 2 < n {
            base += 1;
        }
        let mut placed = 0;
        let z0 = rank as f32 * 1.06 - 0.5;
        'rows: for row in 0..base {
            let count = base - row;
            for j in 0..count {
                if placed == n {
                    break 'rows;
                }
                let x = (j as f32 - (count - 1) as f32 / 2.0) * 2.0 * r;
                let y = r + row as f32 * 2.0 * r * 0.87;
                let h = hash((rank * 100 + placed) as u64);
                let bark = if h.is_multiple_of(3) {
                    c(DEADWOOD)
                } else {
                    c(BIRCH)
                };
                let wobble = (h % 100) as f32 / 100.0 * 0.06;
                tube(
                    k,
                    [x, y, z0 + wobble],
                    [x, y, z0 + 1.0 - wobble],
                    [1.0, 0.0, 0.0],
                    (r, r),
                    (r * 0.95, r * 0.95),
                    bark,
                    false,
                );
                // The cut ends, pale.
                for zz in [z0 + wobble - 0.002, z0 + 1.0 - wobble + 0.002] {
                    rod(
                        k,
                        [x, y, zz - 0.002],
                        [x, y, zz + 0.002],
                        r * 0.85,
                        r * 0.85,
                        lin(196, 170, 128),
                        false,
                    );
                }
                placed += 1;
            }
        }
        rank += 1;
    }
}

fn store(k: &mut Kit, n: u8) {
    for i in 0..n as u32 {
        let a = i as f32 * 2.4;
        let r = if i == 0 {
            0.0
        } else {
            0.3 + 0.1 * (i as f32).sqrt()
        };
        let at = [r * a.cos(), 0.0, r * a.sin()];
        tube(
            k,
            at,
            add(at, [0.0, 0.32, 0.0]),
            [1.0, 0.0, 0.0],
            (0.13, 0.13),
            (0.15, 0.15),
            c(WICKER),
            false,
        );
        // A lid of birch bark.
        k.blob(
            add(at, [0.0, 0.33, 0.0]),
            [0.16, 0.03, 0.16],
            yaw(0.0),
            lin(170, 150, 120),
            false,
        );
    }
}

/// A turf hut on a frame of birch poles: forked posts and a ridge, rafters down to the ground
/// on both sides, then turf laid from the ground up. `grown` 0..1.
fn hut(k: &mut Kit, grown: f32) {
    let length = 3.4;
    let half_w = 1.45;
    let ridge = 2.0;
    let pole = c(BIRCH);
    // Door end at +x.
    for x in [-length / 2.0, length / 2.0] {
        for s in [1.0f32, -1.0] {
            rod(
                k,
                [x, 0.0, s * 0.4],
                [x, ridge + 0.1, s * 0.05],
                0.05,
                0.04,
                pole,
                false,
            );
        }
    }
    rod(
        k,
        [-length / 2.0 - 0.15, ridge, 0.0],
        [length / 2.0 + 0.15, ridge, 0.0],
        0.05,
        0.05,
        pole,
        false,
    );
    let pairs = 9;
    let shown = ((grown / 0.4).min(1.0) * pairs as f32).ceil() as usize;
    for i in 0..shown {
        let x = -length / 2.0 + length * i as f32 / (pairs - 1) as f32;
        for s in [1.0f32, -1.0] {
            rod(
                k,
                [x, ridge + 0.05, 0.0],
                [x, 0.0, s * half_w],
                0.035,
                0.03,
                pole,
                false,
            );
        }
    }
    // Turf from the ground up each side, then over the back end.
    if grown > 0.4 {
        let cover = ((grown - 0.4) / 0.5).min(1.0);
        let turf = lin(88, 86, 52);
        let rows = 6;
        let shown = (cover * rows as f32).ceil() as usize;
        for s in [1.0f32, -1.0] {
            for row in 0..shown {
                let a = row as f32 / rows as f32;
                let b = (row + 1) as f32 / rows as f32;
                let foot = |t: f32| [0.0, ridge * t, s * half_w * (1.0 - t)];
                let o = add(foot(a), [-length / 2.0 - 0.1, 0.0, 0.0]);
                let v = sub(foot(b + 0.03), foot(a));
                let shade = if row % 2 == 0 { 1.0 } else { 0.9 };
                slab(
                    k,
                    add(o, [0.0, 0.03, s * 0.03]),
                    [length + 0.2, 0.0, 0.0],
                    v,
                    0.09 * s,
                    sc(turf, shade),
                );
            }
        }
        if grown > 0.9 {
            // The back gable, closed with turf.
            for s in [1.0f32, -1.0] {
                slab(
                    k,
                    [-length / 2.0 - 0.1, 0.0, 0.0],
                    [0.0, 0.0, s * half_w],
                    [0.0, ridge, 0.0],
                    0.08,
                    sc(turf, 0.85),
                );
            }
        }
    }
}

/// A small clinker-built boat, keel on y = 0, bow towards +x.
fn boat(k: &mut Kit) {
    let l = BOAT_LENGTH;
    let beam = 2.1;
    let depth = 0.8;
    let tar = lin(58, 44, 34);
    let wood = lin(118, 92, 64);
    let stations = 19;
    let strakes = 5;
    // A point of the hull: `u` along it -1..1, `s` from the keel up to the gunwale 0..1.
    let hull = |u: f32, s: f32, side: f32| {
        let hb = beam / 2.0 * (1.0 - u * u).max(0.0).powf(0.55);
        let keel = 0.22 * u.powi(4);
        let sheer = depth + 0.45 * u.powi(4);
        let a = s * PI / 2.0;
        let z = side * hb * a.sin().powf(0.75);
        let y = keel + (sheer - keel) * (1.0 - a.cos()).powf(0.85);
        [u * l / 2.0, y, z]
    };
    for side in [1.0f32, -1.0] {
        for st in 0..strakes {
            let s0 = st as f32 / strakes as f32;
            let s1 = (st + 1) as f32 / strakes as f32;
            let first = k.out.vertices.len() as u32;
            for i in 0..stations {
                let u = -1.0 + 2.0 * i as f32 / (stations - 1) as f32;
                let u = u * 0.985;
                for (s, lap) in [(s0, 0.028f32), (s1, 0.0)] {
                    let p = hull(u, s, side);
                    let e = 0.01;
                    let ts = sub(
                        hull(u, (s + e).min(1.0), side),
                        hull(u, (s - e).max(0.0), side),
                    );
                    let tu = sub(hull(u + e, s, side), hull(u - e, s, side));
                    let n = norm([
                        tu[1] * ts[2] - tu[2] * ts[1],
                        tu[2] * ts[0] - tu[0] * ts[2],
                        tu[0] * ts[1] - tu[1] * ts[0],
                    ]);
                    let n = if n[2] * side < 0.0 { sc(n, -1.0) } else { n };
                    // Each plank's lower edge laps over the one below it.
                    let p = add(p, sc(n, lap));
                    k.vertex(p, n, tar, false);
                }
            }
            for i in 0..(stations - 1) as u32 {
                let a = first + i * 2;
                k.out
                    .indices
                    .extend_from_slice(&[a, a + 1, a + 2, a + 1, a + 3, a + 2]);
            }
        }
        // The gunwale.
        for i in 0..stations - 1 {
            let u0 = -1.0 + 2.0 * i as f32 / (stations - 1) as f32;
            let u1 = -1.0 + 2.0 * (i + 1) as f32 / (stations - 1) as f32;
            rod(
                k,
                hull(u0 * 0.985, 1.0, side),
                hull(u1 * 0.985, 1.0, side),
                0.03,
                0.03,
                wood,
                false,
            );
        }
    }
    // Keel, and stems rising at both ends.
    rod(
        k,
        hull(-0.98, 0.0, 1.0),
        hull(0.98, 0.0, 1.0),
        0.05,
        0.05,
        tar,
        false,
    );
    for end in [1.0f32, -1.0] {
        let mut prev = [end * l / 2.0 * 0.985, 0.22, 0.0];
        for j in 1..=5 {
            let t = j as f32 / 5.0;
            let p = [
                end * (l / 2.0 * 0.985 + 0.25 * t.powf(1.5)),
                0.22 + (depth + 0.45 + 0.35 - 0.22) * t,
                0.0,
            ];
            rod(k, prev, p, 0.05, 0.045, tar, false);
            prev = p;
        }
    }
    // Thwarts, the mast laid along them, a furled sail and two oars.
    for u in [-0.45f32, 0.0, 0.42] {
        let a = hull(u, 0.8, 1.0);
        let b = hull(u, 0.8, -1.0);
        slab(
            k,
            sub(a, [0.12, 0.0, 0.0]),
            sub(b, a),
            [0.24, 0.0, 0.0],
            0.04,
            wood,
        );
    }
    let y = hull(0.0, 0.8, 1.0)[1] + 0.08;
    rod(
        k,
        [-2.8, y, 0.15],
        [2.9, y, 0.15],
        0.06,
        0.05,
        c(POLE),
        false,
    );
    k.blob(
        [0.0, y + 0.12, 0.1],
        [2.3, 0.12, 0.13],
        yaw(0.0),
        lin(188, 172, 142),
        false,
    );
    for s in [1.0f32, -1.0] {
        rod(
            k,
            [-2.0, y + 0.02, -0.25 * s],
            [1.6, y + 0.05, -0.45 * s],
            0.025,
            0.025,
            c(POLE),
            false,
        );
    }
}

/// The sail spread as a tent over the boat on two pairs of crossed oars.
fn sail(k: &mut Kit) {
    let wool = lin(190, 174, 144);
    let pole = c(POLE);
    let ridge = 2.1;
    let half = 2.6;
    for x in [-half, half] {
        for s in [1.0f32, -1.0] {
            rod(
                k,
                [x, 0.75, s * 1.0],
                [x, ridge + 0.2, -s * 0.15],
                0.03,
                0.03,
                pole,
                false,
            );
        }
    }
    rod(
        k,
        [-half - 0.2, ridge, 0.0],
        [half + 0.2, ridge, 0.0],
        0.045,
        0.045,
        pole,
        false,
    );
    for s in [1.0f32, -1.0] {
        slab(
            k,
            [-half, ridge, 0.0],
            [2.0 * half, 0.0, 0.0],
            [0.0, -(ridge - 0.25), s * 1.35],
            0.025,
            wool,
        );
    }
}

fn piece(part: u32, at: [f32; 3], turn: &M3, size: f32, tint: [f32; 3]) -> Piece {
    let r = turn;
    Piece {
        transform: [
            r[0][0] * size,
            r[0][1] * size,
            r[0][2] * size,
            at[0],
            r[1][0] * size,
            r[1][1] * size,
            r[1][2] * size,
            at[1],
            r[2][0] * size,
            r[2][1] * size,
            r[2][2] * size,
            at[2],
        ],
        tint,
        joint: part,
    }
}

/// The fires burning at the hour, for the renderer to draw flames and light; burnt-out hearths
/// come with no flame, so the grass stays trodden round them. One small light at each burning
/// fire lights the people sitting at it.
pub fn lights(camp: &[CampThing]) -> (Vec<Fire>, Vec<Lamp>) {
    let mut fires: Vec<Fire> = Vec::new();
    let mut lamps = Vec::new();
    let mut hearths: Vec<&CampThing> = camp
        .iter()
        .filter(|c| matches!(c.kind, Kept::Hearth(_)))
        .collect();
    // Burning first, as the renderer takes only so many.
    hearths.sort_by_key(|c| !matches!(c.kind, Kept::Hearth(true)));
    for c in hearths {
        let burning = c.kind == Kept::Hearth(true);
        fires.push(Fire {
            position: [c.x, c.y + 0.02, c.z],
            strength: if burning { 0.8 } else { 0.0 },
        });
        if burning {
            lamps.push(Lamp {
                position: [c.x, c.y + 0.45, c.z],
                radius: 0.3,
                colour: [2.6, 1.0, 0.3],
            });
        }
    }
    (fires, lamps)
}

/// The people and their camp at a moment of the day, in the renderer's window metres, with
/// the camp's fires and lights at that hour.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Folk {
    pub people: Vec<Person>,
    pub camp: Vec<CampThing>,
    pub fires: Vec<Fire>,
    pub lamps: Vec<Lamp>,
}

/// The people and camp of `day` at `hour` (0..24; fractions walk people along), as the view
/// draws them: in window metres, without whatever stands on edge cells the view leaves out.
/// `frame` is `scene.frame(day)`.
pub fn folk_at(scene: &Scene, day: &Day, frame: &[u8], hour: f64, ground: &look::Ground) -> Folk {
    let Some(p) = &day.people else {
        return Folk::default();
    };
    let camp = place_camp(scene, day, frame, p, hour);
    let people = place_people(scene, day, frame, p, &camp, hour);
    let people: Vec<Person> = people
        .into_iter()
        .filter_map(|p| {
            let (x, z) = ground.onto(p.x, p.z)?;
            Some(Person { x, z, ..p })
        })
        .collect();
    let camp: Vec<CampThing> = camp
        .into_iter()
        .filter_map(|c| {
            let (x, z) = ground.onto(c.x, c.z)?;
            Some(CampThing { x, z, ..c })
        })
        .collect();
    let (fires, lamps) = lights(&camp);
    Folk {
        people,
        camp,
        fires,
        lamps,
    }
}

/// The mesh parts people and camp are drawn with, after the parts below `first` (the
/// animals'), as many as the renderer has room for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parts {
    first: u32,
    cuts: Vec<Cut>,
    kept: Vec<Kept>,
}

impl Parts {
    /// Parts for every cut and camp thing these moments need. A walker or runner gets both
    /// strides, so the stride can change without a new mesh.
    pub fn new<'a>(first: u32, folk: impl IntoIterator<Item = &'a Folk>) -> Self {
        let mut cuts = Vec::new();
        let mut kept = Vec::new();
        for f in folk {
            for p in &f.people {
                for (c, _) in self::cuts(p) {
                    cuts.push(c);
                    let other = match c.pose {
                        Pose::Walk(b) => Some(Pose::Walk(!b)),
                        Pose::Run(b) => Some(Pose::Run(!b)),
                        _ => None,
                    };
                    if let Some(pose) = other {
                        cuts.push(Cut { pose, ..c });
                    }
                }
            }
            kept.extend(f.camp.iter().map(|c| c.kind));
        }
        cuts.sort();
        cuts.dedup();
        kept.sort();
        kept.dedup();
        let room = FIGURE_PARTS.saturating_sub(first) as usize;
        cuts.truncate(room);
        kept.truncate(room - cuts.len());
        Parts { first, cuts, kept }
    }

    /// Add the parts' shapes to a mesh whose parts below `first` are taken.
    pub fn add_mesh(&self, out: &mut Figures) {
        for (i, &cut) in self.cuts.iter().enumerate() {
            person_shape(out, self.first + i as u32, cut);
        }
        let next = self.first + self.cuts.len() as u32;
        for (i, &kind) in self.kept.iter().enumerate() {
            camp_shape(out, next + i as u32, kind);
        }
    }

    fn cut_part(&self, cut: &Cut) -> Option<u32> {
        self.cuts
            .binary_search(cut)
            .ok()
            .map(|i| self.first + i as u32)
    }

    fn kept_part(&self, kind: &Kept) -> Option<u32> {
        self.kept
            .binary_search(kind)
            .ok()
            .map(|i| self.first + (self.cuts.len() + i) as u32)
    }

    /// No parts at all: nobody and nothing of a camp to draw.
    pub fn is_empty(&self) -> bool {
        self.cuts.is_empty() && self.kept.is_empty()
    }

    /// Whether these parts hold everything this moment needs.
    #[cfg(test)]
    pub fn covers(&self, folk: &Folk) -> bool {
        folk.people
            .iter()
            .all(|p| cuts(p).iter().all(|(c, _)| self.cut_part(c).is_some()))
            && folk.camp.iter().all(|c| self.kept_part(&c.kind).is_some())
    }

    /// The pieces that set these people and their camp down.
    pub fn pieces(&self, folk: &Folk) -> Vec<Piece> {
        let mut out = Vec::new();
        for p in &folk.people {
            let turn = yaw(p.heading);
            for (cut, dye) in cuts(p) {
                if let Some(part) = self.cut_part(&cut) {
                    out.push(piece(part, [p.x, p.y, p.z], &turn, p.stature, dye));
                }
            }
        }
        for c in &folk.camp {
            if let Some(part) = self.kept_part(&c.kind) {
                let turn = mm(&mm(&yaw(c.heading), &pitch(c.tilt)), &roll(c.heel));
                out.push(piece(part, [c.x, c.y, c.z], &turn, 1.0, [1.0; 3]));
            }
        }
        out
    }
}

/// Everything standing on the land at one moment, for a still: the animals, the people and
/// their camp as one set of figures (animals' parts first), with the camp's fires and lights.
pub struct OnLand {
    pub figures: Figures,
    pub folk: Folk,
    pub animals: Vec<figures::Placed>,
}

/// Everything on the land of `day` at `hour`, as the view draws it.
pub fn on_land(scene: &Scene, day: &Day, hour: f64, ground: &look::Ground) -> OnLand {
    on_land_with(scene, day, hour, ground, true)
}

/// As `on_land`, but with `people` false the people are left out of the figures (they are
/// drawn another way); `folk` still lists them.
pub fn on_land_with(
    scene: &Scene,
    day: &Day,
    hour: f64,
    ground: &look::Ground,
    people: bool,
) -> OnLand {
    let h = (hour.floor() as i64).clamp(0, 23) as u8;
    let animals = figures::onto(&figures::place(scene, day, h), ground);
    let mut out = figures::figures(&animals);
    // The animals take one part per form.
    let mut forms: Vec<figures::Form> = animals.iter().map(|p| p.form).collect();
    forms.sort();
    forms.dedup();
    let first = forms.len().min(FIGURE_PARTS as usize) as u32;
    let folk = folk_at(scene, day, &scene.frame(day), hour, ground);
    let mut drawn = folk.clone();
    if !people {
        drawn.people.clear();
    }
    let parts = Parts::new(first, [&drawn]);
    parts.add_mesh(&mut out);
    out.pieces.extend(parts.pieces(&drawn));
    OnLand {
        figures: out,
        folk,
        animals,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_poses() -> Vec<Pose> {
        let mut v = vec![
            Pose::Stand,
            Pose::Sit,
            Pose::Eat,
            Pose::Drink,
            Pose::Pick,
            Pose::Stoop,
            Pose::Fish,
            Pose::Crouch,
            Pose::Reach,
            Pose::Hoe,
            Pose::Tend,
            Pose::Huddle,
            Pose::Lie,
        ];
        for b in [false, true] {
            v.push(Pose::Walk(b));
            v.push(Pose::Run(b));
        }
        v
    }

    #[test]
    fn every_cut_is_a_sound_mesh_of_one_part_standing_on_the_ground() {
        for body in [Body::Man, Body::Woman, Body::Boy, Body::Girl] {
            for pose in all_poses() {
                for carry in [Carry::None, Carry::Wood, Carry::Food] {
                    for wrap in [Wrap::None, Wrap::Cape, Wrap::Closed] {
                        let p = Person {
                            id: 3,
                            x: 0.0,
                            y: 0.0,
                            z: 0.0,
                            heading: 0.0,
                            stature: 1.0,
                            body,
                            pose,
                            carry,
                            wrap,
                            beard: true,
                            scarf: true,
                            dress: dress_of(3, 30),
                        };
                        for (cut, _) in cuts(&p) {
                            let mut f = Figures::default();
                            person_shape(&mut f, 7, cut);
                            assert!(!f.indices.is_empty(), "{cut:?}");
                            assert_eq!(f.indices.len() % 3, 0);
                            assert!(f.vertices.iter().all(|v| v.joint == 7));
                            assert!(f.indices.iter().all(|&i| (i as usize) < f.vertices.len()));
                            assert!(
                                f.vertices
                                    .iter()
                                    .all(|v| v.position.iter().all(|c| c.is_finite())
                                        && v.normal.iter().all(|c| c.is_finite())),
                                "{cut:?}"
                            );
                            let ys = f.vertices.iter().map(|v| v.position[1]);
                            let lo = ys.clone().fold(f32::MAX, f32::min);
                            let hi = ys.fold(f32::MIN, f32::max);
                            // A fishing line runs down into the water; nothing else is sunk.
                            let floor = if cut.layer == Layer::Held {
                                -0.3
                            } else {
                                -0.06
                            };
                            assert!(lo > floor, "{cut:?} lowest {lo}");
                            assert!(hi < 2.2, "{cut:?} highest {hi}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn standing_people_are_their_height_and_lying_people_are_low() {
        let top = |pose| {
            let mut f = Figures::default();
            person_shape(
                &mut f,
                0,
                Cut {
                    layer: Layer::Body,
                    body: Body::Man,
                    pose,
                    carry: Carry::None,
                    wrap: Wrap::None,
                    beard: false,
                    scarf: false,
                },
            );
            f.vertices
                .iter()
                .map(|v| v.position[1])
                .fold(f32::MIN, f32::max)
        };
        let stand = top(Pose::Stand);
        assert!((0.95..1.05).contains(&stand), "standing top {stand}");
        assert!(top(Pose::Lie) < 0.45, "lying top {}", top(Pose::Lie));
        assert!(top(Pose::Sit) < 0.8);
        assert!(top(Pose::Crouch) < 0.8);
    }

    #[test]
    fn children_are_smaller_and_clothes_keep_to_the_person() {
        assert!(stature(1, false, 6) < 1.3);
        assert!(stature(1, false, 30) > 1.6);
        assert!(stature(2, true, 30) < stature(2, false, 30));
        assert_eq!(dress_of(9, 30), dress_of(9, 30));
        let colours: std::collections::BTreeSet<String> = (0..40)
            .map(|i| format!("{:?}", dress_of(i, 30).garment))
            .collect();
        assert!(colours.len() > 5, "clothes vary from person to person");
    }

    #[test]
    fn camp_shapes_are_sound() {
        let mut kinds = vec![
            Kept::Hearth(true),
            Kept::Hearth(false),
            Kept::Boat,
            Kept::Sail,
        ];
        kinds.extend((0..PILE_STEPS.len() as u8).map(Kept::Pile));
        kinds.extend((1..=8).map(Kept::Store));
        kinds.extend((1..=10).map(Kept::Hut));
        for kind in kinds {
            let mut f = Figures::default();
            camp_shape(&mut f, 2, kind);
            assert!(!f.indices.is_empty(), "{kind:?}");
            assert!(f.vertices.iter().all(|v| v.joint == 2));
            assert!(f.indices.iter().all(|&i| (i as usize) < f.vertices.len()));
            assert!(
                f.vertices
                    .iter()
                    .all(|v| v.position.iter().all(|c| c.is_finite()))
            );
        }
    }

    #[test]
    fn the_fixture_band_is_drawn_one_body_and_a_few_pieces_each() {
        let g = crate::world::grow(crate::world::WorldSpec {
            sandbox: true,
            days: 2,
            animals: false,
            ..Default::default()
        });
        let people = crate::people_fixture::band(&g.scene, &g.day);
        let mut day = g.day.clone();
        day.people = Some(std::sync::Arc::new(people));
        let ground = look::build(&g.scene, &day, 1).ground;
        let frame = g.scene.frame(&day);
        for hour in [3.0, 9.5, 14.25, 21.0] {
            let a = on_land(&g.scene, &day, hour, &ground);
            let b = on_land(&g.scene, &day, hour, &ground);
            assert_eq!(a.figures, b.figures, "same hour, same figures");
            // A fisher may stand out at the water past the land the view draws.
            let drawn = a.folk.people.len();
            assert!((9..=11).contains(&drawn), "{drawn} drawn");
            let n = a.figures.pieces.len();
            let camp = a.folk.camp.len();
            assert!(n >= drawn * 2 && n <= drawn * 5 + camp, "{n} pieces");
            let parts = a.figures.vertices.iter().map(|v| v.joint + 1).max();
            assert!(parts.unwrap_or(0) <= FIGURE_PARTS);
            for p in &a.folk.people {
                assert!(p.y.is_finite());
            }
            assert!(a.folk.camp.iter().any(|c| c.kind == Kept::Boat));
            // The parts made for the hour hold every moment of it, so only pieces move.
            let h = hour.floor();
            let moments: Vec<Folk> = (0..=12)
                .map(|k| folk_at(&g.scene, &day, &frame, h + k as f64 / 12.0, &ground))
                .collect();
            let parts = Parts::new(0, &moments);
            for m in &moments {
                assert!(parts.covers(m), "hour {h}");
                assert_eq!(parts.pieces(m).len(), {
                    let one = Parts::new(0, [m]);
                    one.pieces(m).len()
                });
            }
        }
    }
}
