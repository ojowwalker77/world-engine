//! People, animals and the camp drawn in code for the soft view, seen from the side as the view
//! sees them: a person is a small jointed figure whose limbs are set by the pose and, walking or
//! running, by where in the stride they are, so a walk is a smooth cycle of frames, never two
//! poses flipping. Everything faces right; the view mirrors what faces left.

use we_world::life::animals::Species;

use super::paint::{Canvas, Rgba, alpha, hash, mix, rgb, shade};
use crate::people_figures::{Carry, Pose, Wrap};

/// Atlas pixels per metre for people, animals and the camp (finer than plants: they are small
/// and looked at closely).
pub const PPM: f32 = 46.0;
/// Frames in a walk or run cycle.
pub const STRIDE_FRAMES: u32 = 8;

/// A person's sprite canvas, as shares of their stature: wide enough for a stride or lying down.
pub const PERSON_W: f32 = 1.5;
pub const PERSON_H: f32 = 1.2;

/// What a person's figure is doing in one frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Act {
    Still(Pose),
    /// Walking or running, at frame `n` of the cycle.
    Walk(u32),
    Run(u32),
}

impl Act {
    /// Every act drawn for each person.
    pub fn all() -> Vec<Act> {
        let mut v: Vec<Act> = [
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
        ]
        .into_iter()
        .map(Act::Still)
        .collect();
        v.extend((0..STRIDE_FRAMES).map(Act::Walk));
        v.extend((0..STRIDE_FRAMES).map(Act::Run));
        v
    }
}

/// How one person looks, whatever they are doing: from the sim's person, fixed for life.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub stature: f32,
    pub female: bool,
    pub child: bool,
    pub garment: Rgba,
    pub legs: Rgba,
    pub cloak: Rgba,
    pub hair: Rgba,
    pub beard: bool,
    pub scarf: bool,
    pub wrap: Wrap,
    pub carry: Carry,
}

/// Linear colour back to sRGB 0..1.
pub fn srgb(c: [f32; 3]) -> Rgba {
    let f = |v: f32| {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    };
    [f(c[0]), f(c[1]), f(c[2]), 1.0]
}

/// Joint angles of a side-on figure, radians from straight down (positive swings forward).
#[derive(Clone, Copy, Debug, Default)]
struct Rig {
    /// Height of the hip over the ground, as a share of a standing hip.
    hip: f32,
    /// Torso lean forward from upright.
    lean: f32,
    /// Front and back thigh, and the knee bend of each (shin back from the thigh).
    thigh: [f32; 2],
    knee: [f32; 2],
    /// Front and back upper arm, and the elbow bend of each (forearm forward of the arm).
    arm: [f32; 2],
    elbow: [f32; 2],
    /// Head tilt down.
    nod: f32,
    /// Lying on the ground.
    lying: bool,
}

fn rig(act: Act) -> Rig {
    use std::f32::consts::{PI, TAU};
    let stand = Rig {
        hip: 1.0,
        lean: 0.03,
        thigh: [0.04, -0.04],
        knee: [0.02, 0.02],
        arm: [0.06, -0.05],
        elbow: [0.12, 0.1],
        ..Default::default()
    };
    match act {
        Act::Walk(n) => {
            let p = n as f32 / STRIDE_FRAMES as f32 * TAU;
            let swing = |o: f32| 0.42 * (p + o).sin();
            // The knee bends as the leg swings through, straight while it bears weight.
            let bend = |o: f32| 0.55 * (((p + o) + 0.6).cos().max(0.0)).powf(1.5) + 0.05;
            Rig {
                hip: 1.0 - 0.025 * (2.0 * p).cos(),
                lean: 0.06,
                thigh: [swing(0.0), swing(PI)],
                knee: [bend(0.0), bend(PI)],
                arm: [-0.36 * p.sin(), 0.36 * p.sin()],
                elbow: [0.25, 0.25],
                ..Default::default()
            }
        }
        Act::Run(n) => {
            let p = n as f32 / STRIDE_FRAMES as f32 * TAU;
            let swing = |o: f32| 0.75 * (p + o).sin() + 0.1;
            let bend = |o: f32| 1.25 * (((p + o) + 0.8).cos().max(0.0)) + 0.25;
            Rig {
                hip: 0.96 + 0.05 * (2.0 * p).sin().abs(),
                lean: 0.28,
                thigh: [swing(0.0), swing(PI)],
                knee: [bend(0.0), bend(PI)],
                arm: [-0.75 * p.sin(), 0.75 * p.sin()],
                elbow: [1.3, 1.3],
                ..Default::default()
            }
        }
        Act::Still(pose) => match pose {
            Pose::Stand | Pose::Walk(_) | Pose::Run(_) => stand,
            Pose::Huddle => Rig {
                lean: 0.12,
                arm: [0.5, 0.45],
                elbow: [1.9, 1.9],
                nod: 0.3,
                ..stand
            },
            Pose::Sit | Pose::Eat => Rig {
                hip: 0.22,
                lean: -0.05,
                thigh: [1.45, 1.35],
                knee: [1.7, 1.9],
                arm: if pose == Pose::Eat {
                    [0.5, 0.3]
                } else {
                    [0.45, 0.3]
                },
                elbow: if pose == Pose::Eat {
                    [2.4, 0.6]
                } else {
                    [0.7, 0.6]
                },
                nod: 0.15,
                ..Default::default()
            },
            Pose::Drink => Rig {
                hip: 0.5,
                lean: 0.9,
                thigh: [1.5, 0.0],
                knee: [1.55, 1.55],
                arm: [1.1, 1.0],
                elbow: [1.2, 1.2],
                nod: 0.3,
                ..Default::default()
            },
            Pose::Pick | Pose::Crouch => Rig {
                hip: 0.45,
                lean: 0.45,
                thigh: [1.7, 1.5],
                knee: [2.5, 2.4],
                arm: if pose == Pose::Pick {
                    [1.2, 0.5]
                } else {
                    [1.25, 1.15]
                },
                elbow: [0.2, 0.6],
                nod: 0.25,
                ..Default::default()
            },
            Pose::Stoop | Pose::Tend => Rig {
                hip: 0.97,
                lean: if pose == Pose::Stoop { 1.35 } else { 0.95 },
                thigh: [0.2, -0.1],
                knee: [0.15, 0.1],
                arm: [-0.15, -0.3],
                elbow: [0.1, 0.1],
                nod: -0.4,
                ..Default::default()
            },
            Pose::Hoe => Rig {
                lean: 0.5,
                thigh: [0.25, -0.2],
                knee: [0.2, 0.1],
                arm: [0.75, 0.55],
                elbow: [0.3, 0.4],
                ..stand
            },
            Pose::Fish => Rig {
                arm: [1.25, 1.1],
                elbow: [0.2, 0.3],
                ..stand
            },
            Pose::Reach => Rig {
                lean: -0.05,
                arm: [2.9, 2.75],
                elbow: [0.1, 0.1],
                nod: -0.3,
                ..stand
            },
            Pose::Lie => Rig {
                lying: true,
                hip: 0.2,
                thigh: [0.6, 0.5],
                knee: [1.0, 1.1],
                arm: [0.9, 0.7],
                elbow: [1.2, 1.0],
                ..stand
            },
        },
    }
}

/// Draw one person doing one thing. The canvas is `PERSON_W` by `PERSON_H` statures, the feet
/// on the bottom row, the middle of the stance at the middle.
pub fn person(look: &Look, act: Act) -> Canvas {
    let s = look.stature * PPM;
    let (w, h) = (
        (PERSON_W * s).ceil() as usize,
        (PERSON_H * s).ceil() as usize,
    );
    let mut c = Canvas::new(w, h);
    let r = rig(act);
    let ground = h as f32 - s * 0.02;
    // Proportions: a child's head is bigger for its height.
    let head_r = s * if look.child { 0.085 } else { 0.066 };
    let thigh_l = s * 0.25;
    let shin_l = s * 0.24;
    let torso_l = s * if look.child { 0.27 } else { 0.31 };
    let upper_l = s * 0.18;
    let fore_l = s * 0.17;
    let limb = s * 0.062;
    let mx = w as f32 / 2.0;

    // Points of the body, with the torso swung about the hip by the lean (or laid flat).
    let lean = if r.lying { 1.5 } else { r.lean };
    let hip_y = if r.lying {
        ground - s * 0.1
    } else {
        ground - (thigh_l + shin_l) * r.hip.min(1.0) * if r.hip < 0.3 { 0.45 } else { 1.0 }
    };
    let hip = [mx - if r.lying { s * 0.2 } else { 0.0 }, hip_y];
    let dir = |a: f32| [a.sin(), a.cos()];
    let at = |p: [f32; 2], a: f32, l: f32| [p[0] + dir(a)[0] * l, p[1] + dir(a)[1] * l];
    // The torso points up: angle pi minus the lean.
    let neck = at(hip, std::f32::consts::PI - lean, torso_l);
    let shoulder = at(hip, std::f32::consts::PI - lean, torso_l * 0.9);
    let head = at(
        neck,
        std::f32::consts::PI - lean * 0.8 + r.nod * 0.3,
        head_r * 1.1,
    );

    let legs = |c: &mut Canvas, k: usize, col: Rgba| {
        let a = r.thigh[k] + if r.lying { 1.5 } else { 0.0 };
        let knee = at(hip, a, thigh_l);
        let foot = at(knee, a - r.knee[k], shin_l);
        c.taper(hip, knee, limb * 1.25, limb, col);
        c.taper(knee, foot, limb, limb * 0.85, col);
        // A shoe, pointing forward.
        let toe = [foot[0] + limb * 1.1, foot[1]];
        c.line(foot, toe, limb * 0.9, shade(rgb(70, 52, 38), 1.0));
    };
    let arms = |c: &mut Canvas, k: usize, col: Rgba, skin: Rgba| {
        let a = r.arm[k] + lean * 0.3;
        let elbow = at(shoulder, a, upper_l);
        let hand = at(elbow, a + r.elbow[k], fore_l);
        c.taper(shoulder, elbow, limb * 1.05, limb * 0.9, col);
        c.taper(elbow, hand, limb * 0.9, limb * 0.75, col);
        c.ellipse(hand[0], hand[1], limb * 0.5, limb * 0.5, skin);
        hand
    };
    let skin = mix(rgb(222, 180, 150), rgb(200, 152, 120), look.stature.fract());
    let rim = |col: Rgba| shade(col, 0.62);

    // Back limbs first, in shade.
    let back_garment = shade(look.garment, 0.8);
    arms(&mut c, 1, back_garment, shade(skin, 0.85));
    legs(&mut c, 1, shade(look.legs, 0.75));
    // A cape hangs behind.
    if look.wrap != Wrap::None {
        let tail = at(shoulder, -0.25 - lean * 0.6, torso_l * 1.05);
        c.poly(
            &[
                [shoulder[0] - limb * 0.8, shoulder[1] - limb * 0.4],
                [shoulder[0] + limb * 0.6, shoulder[1]],
                [tail[0] + limb * 0.4, tail[1]],
                [tail[0] - limb * 2.4, tail[1] + limb * 0.4],
            ],
            shade(look.cloak, 0.85),
        );
    }
    // Torso: a tunic flaring to the hips (a long dress on women, over the legs).
    let skirt = if look.female && !look.child {
        0.9
    } else {
        0.45
    };
    let hem = at(
        hip,
        -lean.min(1.4) * 0.15 + if r.lying { 1.5 } else { 0.0 },
        thigh_l * skirt,
    );
    let body = [
        [shoulder[0] - limb * 1.3, shoulder[1]],
        [shoulder[0] + limb * 1.2, shoulder[1]],
        [hip[0] + limb * 1.5, hip[1]],
        [hem[0] + limb * 1.9, hem[1]],
        [hem[0] - limb * 1.9, hem[1]],
        [hip[0] - limb * 1.5, hip[1]],
    ];
    let outline: Vec<[f32; 2]> = body
        .iter()
        .map(|p| [mx + (p[0] - mx) * 1.0, p[1]])
        .collect();
    c.poly(&outline, rim(look.garment));
    c.poly_with(&body, |x, _| {
        if x < hip[0] {
            shade(look.garment, 1.1)
        } else {
            look.garment
        }
    });
    // A belt.
    c.line(
        [hip[0] - limb * 1.4, hip[1] - limb * 0.4],
        [hip[0] + limb * 1.4, hip[1] - limb * 0.4],
        limb * 0.35,
        rgb(84, 62, 44),
    );
    if look.wrap == Wrap::Closed {
        // Cloak closed round the shoulders.
        c.poly(
            &[
                [shoulder[0] - limb * 1.6, shoulder[1] - limb * 0.3],
                [shoulder[0] + limb * 1.5, shoulder[1] - limb * 0.3],
                [hip[0] + limb * 1.4, hip[1] - limb * 2.0],
                [hip[0] - limb * 1.6, hip[1] - limb * 2.0],
            ],
            look.cloak,
        );
    }
    legs(&mut c, 0, look.legs);
    // Head, hair, beard, headcloth.
    c.ellipse(head[0], head[1], head_r * 1.06, head_r * 1.1, rim(skin));
    c.ellipse_with(head[0], head[1], head_r, head_r * 1.04, |x, _| {
        if x < head[0] - head_r * 0.2 {
            shade(skin, 0.95)
        } else {
            skin
        }
    });
    if look.scarf {
        c.ellipse(
            head[0] - head_r * 0.2,
            head[1] - head_r * 0.25,
            head_r * 1.08,
            head_r * 0.85,
            rgb(226, 214, 186),
        );
        c.poly(
            &[
                [head[0] - head_r * 1.1, head[1] - head_r * 0.2],
                [head[0] - head_r * 0.2, head[1] + head_r * 0.2],
                [head[0] - head_r * 1.4, head[1] + head_r * 1.6],
            ],
            rgb(212, 198, 168),
        );
    } else {
        c.ellipse(
            head[0] - head_r * 0.25,
            head[1] - head_r * 0.35,
            head_r * 0.98,
            head_r * 0.75,
            look.hair,
        );
        if look.female {
            // Long hair down the back.
            c.taper(
                [head[0] - head_r * 0.6, head[1]],
                [head[0] - head_r * 0.9, head[1] + head_r * 2.2],
                head_r * 0.9,
                head_r * 0.5,
                look.hair,
            );
        }
    }
    if look.beard {
        c.ellipse(
            head[0] + head_r * 0.35,
            head[1] + head_r * 0.6,
            head_r * 0.55,
            head_r * 0.5,
            look.hair,
        );
    }
    // An eye.
    c.ellipse(
        head[0] + head_r * 0.55,
        head[1] - head_r * 0.05,
        head_r * 0.12,
        head_r * 0.14,
        rgb(40, 30, 26),
    );
    let hand = arms(&mut c, 0, look.garment, skin);
    // What they carry, and the tools of a pose.
    match (look.carry, act) {
        (Carry::Wood, _) => {
            for k in 0..3 {
                let y = hand[1] - limb * (0.4 + 0.9 * k as f32);
                c.line(
                    [hand[0] - limb * 2.6, y],
                    [hand[0] + limb * 1.8, y - limb * 0.3],
                    limb * 0.9,
                    rgb(122, 86, 56),
                );
                c.ellipse(
                    hand[0] + limb * 1.8,
                    y - limb * 0.3,
                    limb * 0.45,
                    limb * 0.45,
                    rgb(196, 164, 116),
                );
            }
        }
        (Carry::Food, _) => {
            c.ellipse(
                hand[0],
                hand[1] + limb * 0.4,
                limb * 1.6,
                limb * 1.2,
                rgb(150, 112, 66),
            );
            c.ellipse(
                hand[0],
                hand[1] - limb * 0.4,
                limb * 1.4,
                limb * 0.5,
                rgb(122, 40, 60),
            );
        }
        _ => {}
    }
    match act {
        Act::Still(Pose::Fish) => {
            let tip = [hand[0] + s * 0.55, hand[1] - s * 0.35];
            c.line(hand, tip, limb * 0.35, rgb(110, 80, 50));
            c.line(
                tip,
                [tip[0] + s * 0.05, ground],
                1.0,
                alpha(rgb(230, 230, 220), 0.6),
            );
        }
        Act::Still(Pose::Hoe) => {
            let end = [hand[0] + s * 0.28, ground - s * 0.02];
            c.line(
                [hand[0] - s * 0.15, hand[1] - s * 0.15],
                end,
                limb * 0.4,
                rgb(110, 80, 50),
            );
            c.line(
                end,
                [end[0] - s * 0.08, end[1]],
                limb * 0.6,
                rgb(90, 90, 96),
            );
        }
        _ => {}
    }
    c
}

/// How an animal is drawn: its body as shares of its height at the shoulder, and its coat.
struct Beast {
    /// Belly height, body length, body depth, neck length, head length.
    legs: f32,
    body: f32,
    depth: f32,
    neck: f32,
    head: f32,
    /// Neck held up from level when standing, radians.
    neck_up: f32,
    coat: Rgba,
    belly: Rgba,
    /// A white rump patch, ears length, short tail or a long one.
    rump: bool,
    ears: f32,
    tail: f32,
    hump: bool,
}

fn beast(species: Species, winter: bool) -> Beast {
    let base = Beast {
        legs: 0.55,
        body: 1.25,
        depth: 0.42,
        neck: 0.45,
        head: 0.32,
        neck_up: 0.7,
        coat: rgb(130, 100, 70),
        belly: rgb(190, 170, 140),
        rump: false,
        ears: 0.12,
        tail: 0.12,
        hump: false,
    };
    match species {
        Species::Moose => Beast {
            legs: 0.62,
            body: 1.2,
            depth: 0.45,
            neck: 0.3,
            head: 0.42,
            neck_up: 0.35,
            coat: if winter {
                rgb(70, 54, 44)
            } else {
                rgb(84, 62, 46)
            },
            belly: rgb(120, 102, 84),
            hump: true,
            ears: 0.14,
            tail: 0.05,
            ..base
        },
        Species::RoeDeer => Beast {
            legs: 0.6,
            body: 1.15,
            depth: 0.38,
            neck: 0.5,
            head: 0.3,
            neck_up: 0.9,
            coat: if winter {
                rgb(118, 108, 96)
            } else {
                rgb(170, 96, 52)
            },
            belly: rgb(214, 198, 172),
            rump: true,
            ears: 0.16,
            tail: 0.0,
            ..base
        },
        Species::MountainHare => Beast {
            legs: 0.25,
            body: 1.5,
            depth: 0.75,
            neck: 0.1,
            head: 0.45,
            neck_up: 0.9,
            coat: if winter {
                rgb(238, 240, 240)
            } else {
                rgb(140, 116, 88)
            },
            belly: rgb(230, 226, 214),
            ears: 0.5,
            tail: 0.1,
            ..base
        },
        Species::Wolf => Beast {
            legs: 0.55,
            body: 1.4,
            depth: 0.4,
            neck: 0.35,
            head: 0.42,
            neck_up: 0.35,
            coat: if winter {
                rgb(150, 146, 140)
            } else {
                rgb(130, 120, 106)
            },
            belly: rgb(206, 198, 184),
            ears: 0.16,
            tail: 0.55,
            ..base
        },
        _ => base,
    }
}

/// Animal canvas size, as shares of the shoulder height.
pub const BEAST_W: f32 = 2.6;
pub const BEAST_H: f32 = 1.9;

/// What an animal's figure is doing in one frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Gait {
    Stand,
    Feed,
    Lie,
    Walk(u32),
    Run(u32),
}

impl Gait {
    pub fn all() -> Vec<Gait> {
        let mut v = vec![Gait::Stand, Gait::Feed, Gait::Lie];
        v.extend((0..STRIDE_FRAMES).map(Gait::Walk));
        v.extend((0..STRIDE_FRAMES).map(Gait::Run));
        v
    }
}

/// Draw one animal, `shoulder` metres at the shoulder, facing right.
pub fn animal(species: Species, winter: bool, antlers: bool, shoulder: f32, gait: Gait) -> Canvas {
    use std::f32::consts::{PI, TAU};
    let b = beast(species, winter);
    let s = shoulder * PPM;
    let (w, h) = ((BEAST_W * s).ceil() as usize, (BEAST_H * s).ceil() as usize);
    let mut c = Canvas::new(w, h);
    let ground = h as f32 - s * 0.03;
    let (lying, run) = (gait == Gait::Lie, matches!(gait, Gait::Run(_)));
    let phase = match gait {
        Gait::Walk(n) | Gait::Run(n) => n as f32 / STRIDE_FRAMES as f32 * TAU,
        _ => 0.0,
    };
    let leg_l = s * b.legs;
    let bob = if run {
        s * 0.06 * (2.0 * phase).sin().abs()
    } else {
        0.0
    };
    let belly_y = if lying {
        ground - s * 0.08
    } else {
        ground - leg_l - bob
    };
    let len = s * b.body;
    let deep = s * b.depth;
    let x0 = w as f32 / 2.0 - len * 0.5;
    let x1 = w as f32 / 2.0 + len * 0.45;
    let top = belly_y - deep;
    let mid = (top + belly_y) / 2.0;
    let leg_w = s * 0.08 * if b.legs < 0.3 { 2.0 } else { 1.0 };
    // Legs: hind and fore pairs, each pair a near and a far leg half a stride apart.
    let reach = if run { 0.75 } else { 0.38 };
    let leg = |c: &mut Canvas, hip: [f32; 2], swing: f32, col: Rgba| {
        if lying {
            c.taper(
                hip,
                [hip[0] + leg_l * 0.7, ground - s * 0.02],
                leg_w,
                leg_w * 0.7,
                col,
            );
            return;
        }
        let a = swing * reach;
        let knee = [
            hip[0] + a.sin() * leg_l * 0.5,
            hip[1] + a.cos() * leg_l * 0.5,
        ];
        let lift = (swing.max(0.0) * 0.5).min(0.4);
        let foot = [
            knee[0] + (a - lift).sin() * leg_l * 0.55,
            (knee[1] + (a - lift).cos() * leg_l * 0.55).min(ground),
        ];
        c.taper(hip, knee, leg_w * 1.4, leg_w, col);
        c.taper(knee, foot, leg_w, leg_w * 0.8, col);
        c.ellipse(foot[0], foot[1], leg_w * 0.6, leg_w * 0.45, shade(col, 0.6));
    };
    let hind = [x0 + len * 0.12, mid];
    let fore = [x1 - len * 0.12, mid];
    // Diagonal pairs move together in a trot, near and far half a cycle apart.
    let far = shade(b.coat, 0.7);
    leg(&mut c, hind, (phase + PI).sin(), far);
    leg(&mut c, fore, phase.sin(), far);
    // Tail.
    if b.tail > 0.0 {
        let t0 = [x0 - s * 0.02, top + deep * 0.25];
        let droop: f32 = if run { 0.9 } else { 0.35 };
        c.taper(
            t0,
            [
                t0[0] - b.tail * s * droop.cos() * 0.8,
                t0[1] + b.tail * s * droop.sin() + s * 0.1,
            ],
            s * 0.09,
            s * 0.04,
            shade(b.coat, 0.9),
        );
    }
    // Body: an outline, then the coat lit from above and a paler belly.
    c.ellipse(
        w as f32 / 2.0 - len * 0.03,
        mid,
        len * 0.55,
        deep * 0.56,
        shade(b.coat, 0.5),
    );
    c.ellipse_with(
        w as f32 / 2.0 - len * 0.03,
        mid,
        len * 0.52,
        deep * 0.52,
        |_, y| {
            let t = ((y - top) / deep).clamp(0.0, 1.0);
            if t > 0.72 {
                mix(b.coat, b.belly, (t - 0.72) * 3.0)
            } else {
                shade(b.coat, 1.12 - 0.2 * t)
            }
        },
    );
    if b.hump {
        c.ellipse(
            x1 - len * 0.2,
            top + deep * 0.12,
            len * 0.22,
            deep * 0.32,
            b.coat,
        );
    }
    if b.rump {
        c.ellipse(
            x0 + len * 0.02,
            mid - deep * 0.05,
            len * 0.08,
            deep * 0.28,
            rgb(236, 230, 218),
        );
    }
    // Neck and head: up when standing, down to the grass when feeding.
    let up = match gait {
        Gait::Feed => -0.95,
        Gait::Lie => b.neck_up * 0.7,
        Gait::Run(_) => b.neck_up * 0.4,
        _ => b.neck_up,
    };
    let n0 = [x1 - len * 0.08, top + deep * 0.3];
    let neck_l = s * b.neck.max(0.08);
    let n1 = [n0[0] + up.cos() * neck_l, n0[1] - up.sin() * neck_l];
    c.taper(n0, n1, deep * 0.62, deep * 0.38, b.coat);
    let head_l = s * b.head;
    let hd: f32 = if gait == Gait::Feed { -1.25 } else { -0.35 };
    let snout = [n1[0] + hd.cos() * head_l, n1[1] - hd.sin() * head_l];
    c.taper(n1, snout, deep * 0.4, deep * 0.24, shade(b.coat, 1.05));
    if species == Species::Moose {
        // The overhanging nose and the bell under the throat.
        c.ellipse(
            snout[0],
            snout[1] + s * 0.02,
            deep * 0.16,
            deep * 0.14,
            shade(b.coat, 0.85),
        );
        c.taper(
            n1,
            [n1[0] + s * 0.02, n1[1] + s * 0.18],
            s * 0.05,
            s * 0.02,
            shade(b.coat, 0.8),
        );
    }
    let eye = [
        n1[0] + (snout[0] - n1[0]) * 0.3,
        n1[1] + (snout[1] - n1[1]) * 0.3 - deep * 0.06,
    ];
    c.ellipse(eye[0], eye[1], s * 0.022, s * 0.022, rgb(30, 24, 20));
    let ear = [n1[0] - s * 0.02, n1[1] - deep * 0.15];
    c.taper(
        ear,
        [ear[0] - s * 0.05, ear[1] - s * b.ears],
        s * 0.05,
        s * 0.02,
        shade(b.coat, 0.85),
    );
    if antlers {
        let base = [n1[0] + s * 0.01, n1[1] - deep * 0.18];
        let bone = rgb(206, 186, 150);
        if species == Species::Moose {
            c.poly(
                &[
                    base,
                    [base[0] - s * 0.2, base[1] - s * 0.1],
                    [base[0] - s * 0.18, base[1] - s * 0.18],
                    [base[0] + s * 0.03, base[1] - s * 0.07],
                    [base[0] + s * 0.17, base[1] - s * 0.18],
                    [base[0] + s * 0.15, base[1] - s * 0.07],
                ],
                bone,
            );
        } else {
            c.line(
                base,
                [base[0] - s * 0.02, base[1] - s * 0.22],
                s * 0.025,
                bone,
            );
            c.line(
                [base[0], base[1] - s * 0.1],
                [base[0] + s * 0.06, base[1] - s * 0.16],
                s * 0.02,
                bone,
            );
        }
    }
    // Near legs over the body.
    leg(&mut c, [hind[0] + s * 0.03, hind[1]], phase.sin(), b.coat);
    leg(
        &mut c,
        [fore[0] + s * 0.03, fore[1]],
        (phase + PI).sin(),
        b.coat,
    );
    c
}

/// A camp thing's sprite.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CampKey {
    /// Stones and logs, burnt black or not.
    Hearth(bool),
    /// One frame of the flames.
    Flame(u32),
    /// So many logs stacked.
    Pile(u8),
    /// So many baskets.
    Store(u8),
    /// A hut with its roof grown to so many tenths.
    Hut(u8),
    Boat,
    Sail,
}

/// Frames of the flame loop.
pub const FLAME_FRAMES: u32 = 6;

impl CampKey {
    /// Drawn size, metres (width, height).
    pub fn size(self) -> (f32, f32) {
        match self {
            CampKey::Hearth(_) => (1.6, 0.7),
            CampKey::Flame(_) => (1.3, 1.6),
            CampKey::Pile(_) => (2.0, 1.2),
            CampKey::Store(_) => (1.8, 1.0),
            CampKey::Hut(_) => (4.6, 3.4),
            CampKey::Boat => (8.4, 3.6),
            CampKey::Sail => (5.0, 2.6),
        }
    }

    /// Every camp sprite.
    pub fn all() -> Vec<CampKey> {
        let mut v = vec![
            CampKey::Hearth(false),
            CampKey::Hearth(true),
            CampKey::Boat,
            CampKey::Sail,
        ];
        v.extend((0..FLAME_FRAMES).map(CampKey::Flame));
        v.extend((1..=10).map(CampKey::Pile));
        v.extend((1..=6).map(CampKey::Store));
        v.extend((0..=10).map(CampKey::Hut));
        v
    }
}

fn log(c: &mut Canvas, a: [f32; 2], b: [f32; 2], r: f32, k: u64) {
    let bark = mix(rgb(110, 78, 52), rgb(132, 96, 64), hash(k));
    c.line(a, b, r * 2.0 + 1.5, shade(bark, 0.55));
    c.line(a, b, r * 2.0, bark);
    c.line(
        [a[0], a[1] - r * 0.4],
        [b[0], b[1] - r * 0.4],
        r * 0.6,
        shade(bark, 1.25),
    );
    // The cut end, pale wood with rings.
    c.ellipse(b[0], b[1], r * 0.95, r, rgb(214, 182, 132));
    c.ellipse(b[0], b[1], r * 0.45, r * 0.5, rgb(190, 152, 104));
}

/// Draw a camp thing, its foot at the bottom middle.
pub fn camp(key: CampKey) -> Canvas {
    let (wm, hm) = key.size();
    let (w, h) = ((wm * PPM).ceil() as usize, (hm * PPM).ceil() as usize);
    let mut c = Canvas::new(w, h);
    let (wf, hf) = (w as f32, h as f32);
    let m = PPM;
    match key {
        CampKey::Hearth(burnt) => {
            // The fire bed, then a ring of stones seen at a slant.
            c.ellipse(
                wf / 2.0,
                hf * 0.62,
                wf * 0.34,
                hf * 0.24,
                if burnt {
                    rgb(46, 38, 34)
                } else {
                    rgb(70, 56, 44)
                },
            );
            for k in 0..9u64 {
                let a = k as f32 / 9.0 * std::f32::consts::TAU + hash(k) * 0.3;
                let (x, y) = (
                    wf / 2.0 + a.cos() * wf * 0.38,
                    hf * 0.6 + a.sin() * hf * 0.27,
                );
                let g = mix(rgb(128, 122, 114), rgb(160, 152, 140), hash(k + 9));
                c.ellipse(x, y + 1.5, m * 0.17, m * 0.12, shade(g, 0.5));
                c.ellipse(x, y, m * 0.16, m * 0.11, g);
            }
            if !burnt {
                log(
                    &mut c,
                    [wf * 0.3, hf * 0.66],
                    [wf * 0.62, hf * 0.5],
                    m * 0.07,
                    1,
                );
                log(
                    &mut c,
                    [wf * 0.7, hf * 0.68],
                    [wf * 0.4, hf * 0.52],
                    m * 0.07,
                    2,
                );
            } else {
                c.line(
                    [wf * 0.35, hf * 0.62],
                    [wf * 0.6, hf * 0.55],
                    m * 0.1,
                    rgb(30, 26, 24),
                );
            }
        }
        CampKey::Flame(n) => {
            let t = n as f32 / FLAME_FRAMES as f32 * std::f32::consts::TAU;
            // A soft glow, then tongues of flame from red at the edge to yellow-white inside.
            c.ellipse(
                wf / 2.0,
                hf * 0.72,
                wf * 0.48,
                hf * 0.3,
                alpha(rgb(255, 150, 60), 0.16),
            );
            let tongues = [
                (-0.16, 0.55, 0.0),
                (0.14, 0.6, 1.7),
                (0.0, 0.85, 3.1),
                (-0.06, 0.45, 4.4),
            ];
            for (layer, col) in [
                (1.0, rgb(214, 74, 30)),
                (0.72, rgb(246, 146, 44)),
                (0.42, rgb(255, 226, 140)),
            ] {
                for &(dx, tall, ph) in &tongues {
                    let flick = 1.0 + 0.18 * (t * 2.0 + ph).sin();
                    let sway = 0.06 * (t + ph).sin();
                    let base = [wf * (0.5 + dx * layer), hf * 0.86];
                    let top = [
                        wf * (0.5 + dx * 0.5 + sway),
                        hf * 0.86 - hf * tall * flick * layer,
                    ];
                    let r = wf * 0.13 * layer;
                    c.poly(
                        &[
                            [base[0] - r, base[1]],
                            [base[0] - r * 0.6, base[1] - (base[1] - top[1]) * 0.45],
                            top,
                            [base[0] + r * 0.6, base[1] - (base[1] - top[1]) * 0.5],
                            [base[0] + r, base[1]],
                        ],
                        alpha(col, 0.92),
                    );
                    c.ellipse(base[0], base[1] - r * 0.2, r, r * 0.7, alpha(col, 0.92));
                }
            }
            // Sparks.
            for k in 0..3u64 {
                let y = hf * (0.1 + ((hash(k) + n as f32 / FLAME_FRAMES as f32) % 1.0) * 0.4);
                c.ellipse(
                    wf * (0.35 + 0.3 * hash(k + 5)),
                    y,
                    1.6,
                    1.6,
                    rgb(255, 210, 120),
                );
            }
        }
        CampKey::Pile(n) => {
            let n = n as usize;
            let per_row = 6usize;
            let r = m * 0.08;
            for k in 0..(n * 3).min(30) {
                let row = k / per_row;
                let col = k % per_row;
                let x = wf * 0.14 + col as f32 * r * 2.4 + (row % 2) as f32 * r * 1.2;
                let y = hf - r * 1.4 - row as f32 * r * 1.9;
                if y < r * 2.0 {
                    break;
                }
                log(&mut c, [x - r * 0.8, y - r * 0.6], [x, y], r, k as u64);
            }
        }
        CampKey::Store(n) => {
            for k in 0..n as u64 {
                let x = wf * (0.18 + 0.13 * k as f32);
                let y = hf * (0.78 - 0.1 * (k % 2) as f32);
                let wick = mix(rgb(176, 134, 78), rgb(196, 156, 96), hash(k));
                c.ellipse(x, y, m * 0.2, m * 0.24, shade(wick, 0.55));
                c.ellipse(x, y, m * 0.18, m * 0.22, wick);
                for j in 0..3 {
                    c.line(
                        [x - m * 0.16, y - m * 0.12 + j as f32 * m * 0.1],
                        [x + m * 0.16, y - m * 0.12 + j as f32 * m * 0.1],
                        1.2,
                        shade(wick, 0.75),
                    );
                }
                c.ellipse(
                    x,
                    y - m * 0.2,
                    m * 0.15,
                    m * 0.06,
                    mix(rgb(122, 40, 60), rgb(190, 140, 70), hash(k + 3)),
                );
            }
        }
        CampKey::Hut(tenths) => {
            // An A-frame of poles, covered from the ground up with bark and turf.
            let (apex, foot_l, foot_r) = (
                [wf * 0.5, hf * 0.08],
                [wf * 0.08, hf * 0.96],
                [wf * 0.92, hf * 0.96],
            );
            let pole = rgb(120, 86, 56);
            let cover = tenths as f32 / 10.0;
            if cover > 0.0 {
                let y = foot_l[1] - (foot_l[1] - apex[1]) * cover;
                let at = |f: [f32; 2]| f[0] + (apex[0] - f[0]) * cover;
                let roof = [
                    [foot_l[0], foot_l[1]],
                    [at(foot_l), y],
                    [at(foot_r), y],
                    [foot_r[0], foot_r[1]],
                ];
                c.poly(&roof.map(|p| [p[0], p[1] + 2.0]), rgb(52, 40, 30));
                c.poly_with(&roof, |x, yy| {
                    let band = ((yy / (m * 0.22)).floor() as u64) * 31 + (x / (m * 0.5)) as u64;
                    let base = if x < wf * 0.5 {
                        rgb(132, 104, 70)
                    } else {
                        rgb(104, 82, 58)
                    };
                    shade(base, 0.92 + 0.14 * hash(band))
                });
                // Turf on top as it nears the ridge.
                if cover > 0.6 {
                    c.poly(
                        &[
                            [at(foot_l) - 2.0, y],
                            [apex[0], apex[1] + hf * 0.04],
                            [at(foot_r) + 2.0, y],
                            [apex[0], y + hf * 0.08],
                        ],
                        rgb(98, 118, 58),
                    );
                }
                // The dark door.
                c.poly(
                    &[
                        [wf * 0.42, hf * 0.96],
                        [wf * 0.5, hf * 0.6],
                        [wf * 0.58, hf * 0.96],
                    ],
                    rgb(30, 22, 18),
                );
            }
            for f in [foot_l, foot_r, [wf * 0.3, hf * 0.97], [wf * 0.7, hf * 0.97]] {
                c.line(
                    f,
                    [apex[0] + (f[0] - apex[0]) * -0.08, apex[1] - hf * 0.05],
                    m * 0.08,
                    pole,
                );
            }
        }
        CampKey::Boat => {
            // A clinker boat drawn up on the shore, prow to the right, mast unstepped.
            let hull = [
                [wf * 0.04, hf * 0.42],
                [wf * 0.12, hf * 0.62],
                [wf * 0.3, hf * 0.78],
                [wf * 0.7, hf * 0.78],
                [wf * 0.88, hf * 0.62],
                [wf * 0.96, hf * 0.38],
                [wf * 0.9, hf * 0.5],
                [wf * 0.1, hf * 0.5],
            ];
            c.poly(&hull.map(|p| [p[0], p[1] + 2.5]), rgb(40, 30, 22));
            c.poly_with(&hull, |_, y| {
                let strake = ((y - hf * 0.5) / (hf * 0.07)).floor();
                shade(rgb(124, 88, 56), 0.86 + 0.08 * (strake as i32 % 2) as f32)
            });
            c.line(
                [wf * 0.1, hf * 0.5],
                [wf * 0.9, hf * 0.5],
                m * 0.09,
                rgb(150, 112, 72),
            );
            c.line(
                [wf * 0.2, hf * 0.47],
                [wf * 0.8, hf * 0.47],
                m * 0.05,
                rgb(90, 64, 42),
            );
            c.line(
                [wf * 0.3, hf * 0.46],
                [wf * 0.62, hf * 0.12],
                m * 0.08,
                rgb(140, 104, 66),
            );
            c.line(
                [wf * 0.12, hf * 0.5],
                [wf * 0.04, hf * 0.36],
                m * 0.09,
                rgb(110, 78, 50),
            );
            c.line(
                [wf * 0.9, hf * 0.5],
                [wf * 0.97, hf * 0.3],
                m * 0.09,
                rgb(110, 78, 50),
            );
        }
        CampKey::Sail => {
            // The sail spread over a ridge pole as a tent.
            let pts = [
                [wf * 0.04, hf * 0.96],
                [wf * 0.3, hf * 0.12],
                [wf * 0.72, hf * 0.1],
                [wf * 0.96, hf * 0.96],
            ];
            c.poly(&pts.map(|p| [p[0], p[1] + 2.0]), rgb(70, 60, 50));
            c.poly_with(&pts, |x, _| {
                let stripe = ((x / (m * 0.55)) as i32) % 2 == 0;
                let cloth = if stripe {
                    rgb(214, 196, 160)
                } else {
                    rgb(164, 70, 52)
                };
                if x > wf * 0.55 {
                    shade(cloth, 0.82)
                } else {
                    cloth
                }
            });
            c.poly(
                &[
                    [wf * 0.42, hf * 0.96],
                    [wf * 0.5, hf * 0.4],
                    [wf * 0.58, hf * 0.96],
                ],
                rgb(40, 30, 24),
            );
        }
    }
    c
}
