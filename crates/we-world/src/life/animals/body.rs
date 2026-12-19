//! Bodies: what an animal's body can do when something tells it where to go.
//!
//! A body does not decide anything. Whatever drives it (for now the plain rules in [`super`],
//! later a learned brain) gives it an [`Intent`]: a direction and a gait. The body then does
//! what a real body of its kind and weight could do in that time: it speeds up no faster than
//! its muscles and the grip of its feet allow, slows no faster than it can brake, turns no
//! tighter than its grip holds at that speed, never goes past its kind's top speed, and pays
//! for every metre and every burst in energy.
//!
//! The numbers come from field and treadmill measurements of real animals:
//!
//! - Gaits. A walk gives way to a trot (or an amble) at a Froude number of about 0.5, speed²
//!   over (g × leg length) (Alexander and Jayes 1983), and a trot to a gallop at
//!   1.53 × kg^0.24 m/s (Heglund, Taylor and McMahon 1974). Elephants and hippos never
//!   gallop; giraffes go straight from a walk to a gallop.
//! - Top speeds. From GPS-and-motion collars on wild animals where they exist (Wilson et al.
//!   2018: cheetah 23.8, lion 20.6, impala 17.7, zebra 13.8 m/s; Hutchinson et al. 2003:
//!   elephant 6.8 m/s), else from the field guides in [`super::species`]. Every kind is checked
//!   against the size-speed law of Hirt et al. 2017.
//! - Speeding up. Limited first by grip, then by the power the muscles put out per kg: about
//!   120 W/kg for the cats and dogs, about half that for their prey (Wilson et al. 2013 for
//!   the cheetah; Wilson et al. 2018 for the hunter-prey ratio, 89-100% more power).
//! - Turning and braking. Feet grip the ground up to a fixed pull, shared between speeding up
//!   or slowing and turning (a friction circle). A hunting cheetah turns at over 13 m/s²
//!   sideways (Wilson et al. 2013); prey turn 10-15% less hard and brake about 70% less hard
//!   than their hunters (Wilson et al. 2018).
//! - Cost. Energy per second, W/kg = 10.7 × kg^-0.316 × speed + 6.03 × kg^-0.303 (Taylor,
//!   Heglund and Maloiy 1982), plus the work of every burst of speed at a muscle efficiency
//!   of 25%. A day's budget is the field metabolic rate of mammals, 4.82 × grams^0.734 kJ
//!   (Nagy, Girard and Brown 1999).
//!
//! - Ground. Climbing costs the work of lifting the body, m × g × height gained, at the same 25%
//!   muscle efficiency: it costs the same to lift a kg a metre whatever the size (Taylor,
//!   Caldwell and Rowntree 1972), so hills tax small runners little and big ones much over their
//!   cost of going on the flat. Going down is not paid back. Water holds back the legs in it as
//!   drag on four upright cylinders, ½ × ρ × Cd × area × speed², area the depth up to the leg
//!   times the leg's width: wading slowly costs little more than walking, and faster costs
//!   steeply more (Halsey, Tyler and Kuliukas 2014, people wading to mid-thigh), and nothing
//!   gallops through deep water. Snow holds back a body by how deep it sinks against its leg
//!   (light-footed hares stay on top; deer sink nearly to the ground): a steady pull of
//!   [`SNOW_PULL`] × (sunk share)² of its weight, so belly-deep snow costs a walking deer two to
//!   five times bare ground, as Parker, Robbins and Hanley 1984 measured for deer and elk, and
//!   slows any run to a flounder.
//!
//! - Running out of breath. A body holds any speed up to its critical speed, the top of the
//!   gait it can keep up for hours (its trot, or its walk for kinds that never gallop), all day.
//!   Faster, it spends a store of distance it can only cover above that speed (the critical
//!   speed model: Monod and Scherrer 1965; in horses, Lauderdale and Hinchcliff 1999). The store
//!   is what lets it run flat out for its kind's `run_s` seconds. Once spent, the body can go no
//!   faster than its critical speed. Below it the store fills again, the faster the slower it
//!   goes: standing, spent distance halves in about four minutes (a time constant of six
//!   minutes, as in people: Skiba et al. 2012; no measure in wild animals yet).
//!
//! Numbers for elephants, hippos and crocodiles' speeding up and turning, and the width of legs,
//! have no field measurement yet; they are marked where set.
//!
//! Determinism: the per-kind numbers are worked out once with `powf` and rounded, and a body
//! moves using only `+ - * /` and `sqrt`, which round the same on every machine. Directions are
//! unit vectors, never angles, so no `sin` or `cos` is needed.

use super::species::{Brain, Species};

/// Gravity, m/s².
const G: f32 = 9.81;
/// Froude number where a walk gives way to a trot (Alexander and Jayes 1983).
const WALK_FROUDE: f32 = 0.5;
/// Leg length (hip height) as a share of height at the shoulder.
const LEG_SHARE: f32 = 0.85;
/// Share of the chemical energy of food that muscle turns into work.
const MUSCLE_EFFICIENCY: f32 = 0.25;
/// How fast a standing or slow body can swing round, rad/s.
const SPIN_RAD_S: f32 = 3.0;
/// Time constant of getting breath back below critical speed, s (people: Skiba et al. 2012).
const RECOVER_S: f32 = 360.0;
/// Longest time step a body takes at once, s; longer steps are cut into these.
const STEP_S: f32 = 0.25;
/// Water, kg/m³.
const WATER_KG_M3: f32 = 1000.0;
/// Drag coefficient of a leg, an upright cylinder in a flow.
const LEG_DRAG: f32 = 1.0;
/// Pull of snow on a body sunk to the top of its legs, share of its weight.
pub const SNOW_PULL: f32 = 0.4;
/// Deepest it sinks, share of its leg: deeper still it lies on the snow and swims.
const SNOW_SUNK_MOST: f32 = 1.5;
/// Width of a leg as a share of its length (not measured: a horse's cannon bone is about 7%).
const LEG_WIDTH_SHARE: f32 = 0.08;

/// What the ground is like at a point, as the body meets it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ground {
    /// Height of the ground, m.
    pub height_m: f32,
    /// Water standing on it, m.
    pub depth_m: f32,
    /// Snow lying on it, m deep.
    pub snow_m: f32,
}

/// Level dry ground everywhere.
pub fn flat(_x: f32, _y: f32) -> Ground {
    Ground::default()
}

/// How a body moves its legs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Gait {
    Stand,
    Walk,
    /// A trot, or for elephants and hippos the fast amble they use instead.
    Trot,
    Gallop,
}

pub const GAITS: [Gait; 4] = [Gait::Stand, Gait::Walk, Gait::Trot, Gait::Gallop];

impl Gait {
    pub fn name(self) -> &'static str {
        match self {
            Gait::Stand => "stand",
            Gait::Walk => "walk",
            Gait::Trot => "trot",
            Gait::Gallop => "gallop",
        }
    }
}

/// What the body is told to do: the way to face and the gait to move in, and how hard within
/// that gait (0 its slowest, 1 its fastest). A gait the kind does not have is taken as the
/// nearest one it has below.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Intent {
    /// Direction to face, m east and m south; any length, zero to keep facing as it is.
    pub dir: (f32, f32),
    pub gait: Gait,
    pub pace: f32,
}

impl Intent {
    pub fn stand() -> Intent {
        Intent {
            dir: (0.0, 0.0),
            gait: Gait::Stand,
            pace: 0.0,
        }
    }
}

/// What a kind's body can do, worked out from its weight, height and kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Locomotion {
    /// Weight, kg.
    pub kg: f32,
    /// Leg length (hip height), m.
    pub leg_m: f32,
    /// Slowest and fastest speed of each gait, m/s; `None` for a gait it does not have.
    pub walk: (f32, f32),
    pub trot: Option<(f32, f32)>,
    pub gallop: Option<(f32, f32)>,
    /// Power the muscles put into speeding up, W per kg.
    pub power_w_kg: f32,
    /// Most pull the feet get on the ground, m/s², shared between speeding up and turning.
    pub grip: f32,
    /// Hardest it slows, m/s².
    pub brake: f32,
    /// Energy to move one kg one metre, on top of standing, J (Taylor et al. 1982).
    pub move_j_kg_m: f32,
    /// Energy to stand, W per kg.
    pub stand_w_kg: f32,
    /// A day's energy, J (field metabolic rate).
    pub day_j: f32,
    /// Fastest it can keep up for hours, m/s: the top of its trot or amble, or of its walk if
    /// it has neither below a gallop.
    pub critical: f32,
    /// Distance it can cover above its critical speed before it is out of breath, m.
    pub reserve_m: f32,
    /// Share of the snow's depth its feet sink through.
    pub sinks: f32,
}

/// Rounds a worked-out number so every machine keeps the same one.
fn keep(v: f64) -> f32 {
    ((v * 1000.0).round() / 1000.0) as f32
}

impl Locomotion {
    /// A grown animal of kind `s`.
    pub fn of(s: Species) -> Locomotion {
        Locomotion::sized(s, 1.0)
    }

    /// An animal of kind `s` at `share` of its grown weight. Young are shorter in the leg, so
    /// they change gait sooner, and their top speed falls with their size.
    pub fn sized(s: Species, share: f32) -> Locomotion {
        let t = s.traits();
        let share = share.clamp(0.05, 1.0) as f64;
        let kg = t.kg * share;
        // Height goes with the cube root of weight.
        let leg = t.shoulder_m * LEG_SHARE as f64 * share.cbrt();
        let top = top_speed_ms(s) * share.powf(0.25);
        let walk_top = (WALK_FROUDE as f64 * G as f64 * leg).sqrt().min(top);
        let walk = (keep(0.2), keep(walk_top));
        let gallop_from = (1.53 * kg.powf(0.24)).max(walk_top);
        let (trot, gallop) = match s {
            // Elephants and hippos amble faster and faster; they never gallop.
            Species::Elephant | Species::Hippo => (Some((walk.1, keep(top))), None),
            // Giraffes go from a walk straight to a gallop.
            Species::Giraffe => (None, Some((walk.1, keep(top)))),
            _ if gallop_from >= top => (Some((walk.1, keep(top))), None),
            _ => (
                Some((walk.1, keep(gallop_from))),
                Some((keep(gallop_from), keep(top))),
            ),
        };
        let (power, grip, brake) = drive(s);
        let critical = match (trot, gallop) {
            (Some(tr), Some(_)) => tr.1,
            _ => walk.1,
        };
        let reserve_m = keep((top - critical as f64).max(0.0) * t.run_s);
        Locomotion {
            critical,
            reserve_m,
            sinks: keep(t.sinks),
            kg: keep(kg),
            leg_m: keep(leg),
            walk,
            trot,
            gallop,
            power_w_kg: power,
            grip,
            brake,
            move_j_kg_m: keep(10.7 * kg.powf(-0.316)),
            stand_w_kg: keep(6.03 * kg.powf(-0.303)),
            day_j: keep(4.82 * (kg * 1000.0).powf(0.734) * 1000.0),
        }
    }

    /// The gait it would use: the one asked, or the nearest it has below.
    pub fn gait(&self, g: Gait) -> Gait {
        match g {
            Gait::Gallop if self.gallop.is_some() => Gait::Gallop,
            Gait::Gallop | Gait::Trot if self.trot.is_some() => Gait::Trot,
            Gait::Gallop | Gait::Trot | Gait::Walk => Gait::Walk,
            Gait::Stand => Gait::Stand,
        }
    }

    /// Slowest and fastest speed of a gait it has, m/s.
    pub fn range(&self, g: Gait) -> (f32, f32) {
        match self.gait(g) {
            Gait::Stand => (0.0, 0.0),
            Gait::Walk => self.walk,
            Gait::Trot => self.trot.unwrap_or(self.walk),
            Gait::Gallop => self.gallop.unwrap_or(self.walk),
        }
    }

    /// Fastest it can go, m/s.
    pub fn top(&self) -> f32 {
        self.range(Gait::Gallop).1
    }

    /// Hardest it can speed up at `speed`, m/s², with `side` m/s² of its grip spent turning.
    pub fn accel(&self, speed: f32, side: f32) -> f32 {
        let grip = (self.grip * self.grip - side * side).max(0.0).sqrt();
        (self.power_w_kg / speed.max(1.0)).min(grip)
    }

    /// What to ask for to go `way` at `speed` m/s: the slowest gait that reaches it.
    pub fn toward(&self, way: (f32, f32), speed: f32) -> Intent {
        let gait = if speed <= 0.0 {
            Gait::Stand
        } else if speed <= self.walk.1 {
            Gait::Walk
        } else if self.trot.is_some_and(|t| speed <= t.1) {
            Gait::Trot
        } else {
            Gait::Gallop
        };
        let (lo, hi) = self.range(gait);
        Intent {
            dir: way,
            gait,
            pace: if hi > lo {
                (speed - lo) / (hi - lo)
            } else {
                0.0
            },
        }
    }

    /// Pull of water `depth` m deep on its legs at `speed` m/s, N.
    pub fn drag(&self, depth: f32, speed: f32) -> f32 {
        let wet = depth.clamp(0.0, self.leg_m);
        let area = 4.0 * wet * self.leg_m * LEG_WIDTH_SHARE;
        0.5 * WATER_KG_M3 * LEG_DRAG * area * speed * speed
    }

    /// How deep in the snow it goes, as a share of its leg: past 1 it ploughs with its chest.
    pub fn sunk(&self, snow_m: f32) -> f32 {
        (snow_m * self.sinks / self.leg_m.max(0.05)).min(SNOW_SUNK_MOST)
    }

    /// Fastest it can go through the snow on `under`, m/s: all of its top speed on bare ground
    /// or on top of the snow, a fifth of it ploughing chest-deep.
    pub fn snow_top(&self, under: &Ground) -> f32 {
        let r = self.sunk(under.snow_m);
        self.top() * (1.0 - 0.6 * r).max(0.2)
    }

    /// What holds it back on `under` at `speed` m/s, N: water on its legs, and snow it has to
    /// lift its legs out of and push through.
    pub fn resist(&self, under: &Ground, speed: f32) -> f32 {
        let r = self.sunk(under.snow_m);
        let snow = if speed > 0.0 {
            SNOW_PULL * r * r * self.kg * G
        } else {
            0.0
        };
        self.drag(under.depth_m, speed) + snow
    }

    /// Energy to keep going at `speed` m/s for one second, J.
    pub fn cost_w(&self, speed: f32) -> f32 {
        (self.stand_w_kg + self.move_j_kg_m * speed) * self.kg
    }

    /// Energy to move one km at `speed`, J, standing cost included.
    pub fn cost_per_km(&self, speed: f32) -> f32 {
        self.cost_w(speed) * 1000.0 / speed.max(0.01)
    }
}

/// Top speed of a grown animal, m/s.
pub fn top_speed_ms(s: Species) -> f64 {
    s.traits().run_kmh / 3.6
}

/// Top speed the size-speed law of Hirt et al. 2017 gives for a runner of this weight, m/s:
/// 25.5 × kg^0.26 × (1 - e^(-22 × kg^-0.6)) km/h. Big animals run out of time to speed up
/// before they reach what their legs could do.
pub fn hirt_top_ms(kg: f64) -> f64 {
    25.5 * kg.powf(0.26) * (1.0 - (-22.0 * kg.powf(-0.6)).exp()) / 3.6
}

/// Power for speeding up (W/kg), grip (m/s²) and braking (m/s²) of a kind.
fn drive(s: Species) -> (f32, f32, f32) {
    // Cheetah: 120 W/kg, turns at 13 m/s² (Wilson et al. 2013).
    const HUNTER: (f32, f32, f32) = (120.0, 13.0, 13.0);
    // Prey: about half the power, 10-15% less grip in turns, about 70% less braking
    // (Wilson et al. 2018).
    const PREY: (f32, f32, f32) = (60.0, 11.5, 7.6);
    match s.traits().brain {
        Brain::Hunter => HUNTER,
        // Not yet measured: elephants, hippos and crocodiles are slow to start and turn wide.
        Brain::Megaherbivore | Brain::Water => (10.0, 4.0, 3.0),
        Brain::HerdPrey | Brain::Primate | Brain::Bird | Brain::Colony => PREY,
    }
}

/// Where a body is and how it is moving.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// m from the map's north-west corner (x east, y south).
    pub x: f32,
    pub y: f32,
    /// Way it faces, a unit vector.
    pub dir: (f32, f32),
    /// Speed, m/s.
    pub speed: f32,
    /// Distance run above critical speed and not yet got back, m (0 is fresh).
    pub spent_m: f32,
}

/// What a stretch of moving cost and did.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Effort {
    /// Energy burned, J (standing included).
    pub joules: f32,
    /// Ground covered, m.
    pub metres: f32,
}

impl Effort {
    pub fn add(&mut self, other: Effort) {
        self.joules += other.joules;
        self.metres += other.metres;
    }

    /// Energy burned as a share of a day's needs.
    pub fn days(&self, l: &Locomotion) -> f32 {
        self.joules / l.day_j
    }
}

/// Unit vector of `(x, y)`, or `None` for a zero one.
fn unit(v: (f32, f32)) -> Option<(f32, f32)> {
    let d = (v.0 * v.0 + v.1 * v.1).sqrt();
    (d > 1e-6).then(|| (v.0 / d, v.1 / d))
}

/// Turn unit vector `from` toward unit vector `to` by at most `most` radians (small: this is
/// used per short step). Rotation by tangent of the half angle needs no `sin` or `cos`.
fn turn(from: (f32, f32), to: (f32, f32), most: f32) -> (f32, f32) {
    let dot = from.0 * to.0 + from.1 * to.1;
    let cross = from.0 * to.1 - from.1 * to.0;
    // tan of half the angle between them: sin / (1 + cos).
    let half = if dot > -0.9999 {
        cross / (1.0 + dot)
    } else {
        1e6
    };
    let most_half = most * 0.5;
    if half.abs() <= most_half {
        return to;
    }
    // Turn the shorter way round; straight back, turn left.
    let t = if cross < 0.0 { -most_half } else { most_half };
    let (c, s) = ((1.0 - t * t) / (1.0 + t * t), 2.0 * t / (1.0 + t * t));
    let v = (from.0 * c - from.1 * s, from.0 * s + from.1 * c);
    unit(v).unwrap_or(from)
}

impl Body {
    pub fn new(x: f32, y: f32, dir: (f32, f32)) -> Body {
        Body {
            x,
            y,
            dir: unit(dir).unwrap_or((1.0, 0.0)),
            speed: 0.0,
            spent_m: 0.0,
        }
    }

    /// Move for `seconds` doing what `want` asks, as far as body `l` allows over `ground`.
    pub fn act(
        &mut self,
        l: &Locomotion,
        want: &Intent,
        seconds: f32,
        ground: &impl Fn(f32, f32) -> Ground,
    ) -> Effort {
        let mut e = Effort::default();
        let gait = l.gait(want.gait);
        let (lo, hi) = l.range(gait);
        let target = if gait == Gait::Stand {
            0.0
        } else {
            lo + (hi - lo) * want.pace.clamp(0.0, 1.0)
        };
        // Sunk in snow it flounders: no faster than a share of its top speed.
        let target = target.min(l.snow_top(&ground(self.x, self.y)));
        let to = unit(want.dir);
        let mut left = seconds.max(0.0);
        let spare = |spent: f32| (l.reserve_m - spent).max(0.0);
        let mut under = ground(self.x, self.y);
        // Lifting the body: paid for what it climbs, not paid back going down.
        let climb = |from: &Ground, to: &Ground| {
            (to.height_m - from.height_m).max(0.0) * l.kg * G / MUSCLE_EFFICIENCY
        };
        while left > 1e-6 {
            // Steady, facing the way and strong enough to hold its speed against any water: the
            // rest is one stretch at even speed.
            let facing =
                to.is_none_or(|d| (d.0 - self.dir.0).abs() + (d.1 - self.dir.1).abs() < 1e-4);
            let v = self.speed;
            let drag = l.resist(&under, v);
            // Above critical speed, only while its breath lasts the whole stretch.
            let lasts = v <= l.critical || spare(self.spent_m) >= (v - l.critical) * left;
            if facing && (v - target).abs() < 1e-4 && l.accel(v, 0.0) * l.kg >= drag && lasts {
                let end = ground(
                    self.x + self.dir.0 * v * left,
                    self.y + self.dir.1 * v * left,
                );
                self.x += self.dir.0 * v * left;
                self.y += self.dir.1 * v * left;
                e.metres += v * left;
                e.joules +=
                    (l.cost_w(v) + drag * v / MUSCLE_EFFICIENCY) * left + climb(&under, &end);
                self.breathe(l, v, left);
                break;
            }
            let dt = left.min(STEP_S);
            left -= dt;
            // Turn: as tight as the grip holds at this speed.
            let mut side = 0.0;
            if let Some(to) = to {
                let rate = (l.grip / self.speed.max(1e-3)).min(SPIN_RAD_S);
                let before = self.dir;
                self.dir = turn(self.dir, to, rate * dt);
                let dot = (before.0 * self.dir.0 + before.1 * self.dir.1).clamp(-1.0, 1.0);
                // Angle turned, near enough for small steps: chord length.
                let chord = ((1.0 - dot) * 2.0).max(0.0).sqrt();
                side = (chord / dt * self.speed).min(l.grip);
            }
            // Speed up or slow toward the target; water holds the legs back.
            let v0 = self.speed;
            let drag = l.resist(&under, v0);
            // Out of breath: no faster than it can keep up.
            let target = if spare(self.spent_m) <= 0.0 {
                target.min(l.critical)
            } else {
                target
            };
            if target >= v0 {
                let a = l.accel(v0, side) - drag / l.kg;
                self.speed = (v0 + a * dt).min(target).max(0.0);
            } else {
                self.speed = (v0 - (l.brake + drag / l.kg) * dt).max(target);
            }
            let v = 0.5 * (v0 + self.speed);
            self.breathe(l, v, dt);
            self.x += self.dir.0 * v * dt;
            self.y += self.dir.1 * v * dt;
            e.metres += v * dt;
            let next = ground(self.x, self.y);
            e.joules += l.cost_w(v) * dt + climb(&under, &next) + drag * v * dt / MUSCLE_EFFICIENCY;
            under = next;
            if self.speed > v0 {
                let work = 0.5 * l.kg * (self.speed * self.speed - v0 * v0);
                e.joules += work / MUSCLE_EFFICIENCY;
            }
        }
        e
    }

    /// Spend breath running `seconds` at `v` above critical speed, or get it back below.
    fn breathe(&mut self, l: &Locomotion, v: f32, seconds: f32) {
        if v > l.critical {
            self.spent_m = (self.spent_m + (v - l.critical) * seconds).min(l.reserve_m);
        } else {
            // Refills fastest standing and not at all at critical speed itself (recovery is
            // quicker the further below it: Skiba et al. 2012). Stepped so a long stretch
            // never overshoots.
            let below = 1.0 - v / l.critical.max(1e-3);
            self.spent_m /= 1.0 + below * seconds / RECOVER_S;
        }
    }

    /// How much breath it has left, 0 (spent) to 1 (fresh).
    pub fn breath(&self, l: &Locomotion) -> f32 {
        if l.reserve_m <= 0.0 {
            1.0
        } else {
            1.0 - self.spent_m / l.reserve_m
        }
    }
}

/// What every walking kind's body can do, as a Markdown table: gaits, top speed, seconds from
/// a stand to 95% of top, tightest circle at top speed, and the cost of a km.
pub fn table() -> String {
    let mut s = String::from(
        "| kind | kg | walks to | trots to | top | 0 to top | circle at top | km walking | km flat out | law |\n\
         |---|---|---|---|---|---|---|---|---|---|\n",
    );
    for sp in super::species::ALL_SPECIES
        .into_iter()
        .filter(|s| !s.flies())
    {
        let l = Locomotion::of(sp);
        let mut b = Body::new(0.0, 0.0, (1.0, 0.0));
        let flat_out = Intent {
            dir: (1.0, 0.0),
            gait: Gait::Gallop,
            pace: 1.0,
        };
        let mut t = 0.0;
        while b.speed < l.top() * 0.95 && t < 60.0 {
            b.act(&l, &flat_out, 0.05, &flat);
            t += 0.05;
        }
        let trot = match (l.trot, l.gallop) {
            (Some(tr), Some(_)) => format!("{:.1} m/s", tr.1),
            (Some(_), None) => "ambles on".to_string(),
            (None, _) => "gallops".to_string(),
        };
        let walk = sp.traits().walk_kmh as f32 / 3.6;
        s.push_str(&format!(
            "| {} | {:.0} | {:.1} m/s | {} | {:.1} m/s ({:.0} km/h) | {:.1} s | {:.0} m | {:.0} kJ ({:.1}% of a day) | {:.0} kJ | {:.2} |\n",
            sp.name(),
            l.kg,
            l.walk.1,
            trot,
            l.top(),
            l.top() * 3.6,
            t,
            l.top() * l.top() / l.grip,
            l.cost_per_km(walk) / 1000.0,
            l.cost_per_km(walk) / l.day_j * 100.0,
            l.cost_per_km(l.top()) / 1000.0,
            top_speed_ms(sp) / hirt_top_ms(sp.traits().kg),
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::animals::species::ALL_SPECIES;

    fn walkers() -> impl Iterator<Item = Species> {
        ALL_SPECIES.into_iter().filter(|s| !s.flies())
    }

    /// Walkers the size-speed law is fitted on: mammals that run (a crocodile's legs are
    /// built for the water).
    fn runners() -> impl Iterator<Item = Species> {
        walkers().filter(|s| s.traits().brain != Brain::Water)
    }

    /// Run flat out from a stand in a straight line; seconds to 95% of top speed.
    fn time_to_top(s: Species) -> f32 {
        let l = Locomotion::of(s);
        let mut b = Body::new(0.0, 0.0, (1.0, 0.0));
        let flat_out = Intent {
            dir: (1.0, 0.0),
            gait: Gait::Gallop,
            pace: 1.0,
        };
        let mut t = 0.0;
        while b.speed < l.top() * 0.95 && t < 60.0 {
            b.act(&l, &flat_out, 0.05, &flat);
            t += 0.05;
        }
        t
    }

    #[test]
    fn gaits_are_in_order() {
        for s in walkers() {
            let l = Locomotion::of(s);
            let mut last = 0.0;
            for g in [Gait::Walk, Gait::Trot, Gait::Gallop] {
                let (lo, hi) = l.range(g);
                assert!(lo <= hi && hi >= last, "{} {:?}", s.name(), g);
                last = hi;
            }
            assert!(
                (l.top() as f64 - top_speed_ms(s)).abs() < 0.01,
                "{}",
                s.name()
            );
        }
    }

    #[test]
    fn walk_and_gallop_change_where_real_animals_change() {
        // Zebra and horse-sized: walk to trot near 2-2.5 m/s, trot to gallop near 5-6 m/s.
        let z = Locomotion::of(Species::Zebra);
        assert!(
            (2.0..2.6).contains(&z.walk.1),
            "zebra walks to {}",
            z.walk.1
        );
        let g = z.gallop.unwrap().0;
        assert!((5.0..6.5).contains(&g), "zebra gallops from {g}");
        // The kind's own walking pace sits inside its walk.
        for s in walkers() {
            let l = Locomotion::of(s);
            let pace = s.traits().walk_kmh as f32 / 3.6;
            assert!(
                pace <= l.walk.1 * 1.15,
                "{} walks at {pace} past {}",
                s.name(),
                l.walk.1
            );
        }
    }

    #[test]
    fn top_speeds_follow_the_size_speed_law() {
        // Hirt et al. 2017 fits 474 species; kinds sit within about half to one and a half
        // times its line, fast specialists high, the heaviest low. Hares are the far outlier:
        // 56-72 km/h at 3-5 kg (Garland 1983, J. Zool. 199:157), near twice the line.
        for s in runners() {
            let t = s.traits();
            let r = top_speed_ms(s) / hirt_top_ms(t.kg);
            let most = if s == Species::MountainHare { 1.9 } else { 1.6 };
            assert!(
                (0.5..most).contains(&r),
                "{} runs {r:.2} of the law",
                t.name
            );
        }
    }

    #[test]
    fn nothing_runs_past_its_top_speed() {
        for s in walkers() {
            let l = Locomotion::of(s);
            let mut b = Body::new(0.0, 0.0, (1.0, 0.0));
            let want = Intent {
                dir: (1.0, 0.3),
                gait: Gait::Gallop,
                pace: 5.0,
            };
            for _ in 0..200 {
                b.act(&l, &want, 0.5, &flat);
                assert!(b.speed <= l.top() + 1e-4, "{}", s.name());
            }
        }
    }

    #[test]
    fn a_cheetah_reaches_top_speed_in_seconds_and_a_zebra_sooner() {
        // A cheetah reaches its top in about three seconds; prey with lower top speeds get
        // there in under two; an elephant takes longer than either.
        let c = time_to_top(Species::Cheetah);
        assert!((2.0..4.5).contains(&c), "cheetah {c}");
        let z = time_to_top(Species::Zebra);
        assert!(z < c, "zebra {z}");
        let e = time_to_top(Species::Elephant);
        assert!(e > z, "elephant {e}");
    }

    #[test]
    fn turns_are_wider_at_speed() {
        // At top speed the tightest circle is speed² / grip: a cheetah at 24 m/s needs about
        // 44 m, at a trot only a few.
        let l = Locomotion::of(Species::Cheetah);
        let r = l.top() * l.top() / l.grip;
        assert!((35.0..55.0).contains(&r), "{r}");
        // A galloping body asked to go back the way it came cannot do it on the spot.
        let mut b = Body::new(0.0, 0.0, (1.0, 0.0));
        b.speed = l.top();
        b.act(
            &l,
            &Intent {
                dir: (-1.0, 0.0),
                gait: Gait::Gallop,
                pace: 1.0,
            },
            0.5,
            &flat,
        );
        assert!(b.dir.0 > -0.5, "turned to {:?}", b.dir);
        // A standing one swings round in about a second.
        let mut b = Body::new(0.0, 0.0, (1.0, 0.0));
        b.act(
            &l,
            &Intent {
                dir: (-1.0, 0.0),
                gait: Gait::Stand,
                pace: 0.0,
            },
            1.1,
            &flat,
        );
        assert!(b.dir.0 < -0.99, "turned to {:?}", b.dir);
    }

    #[test]
    fn moving_costs_what_it_costs_real_animals() {
        // Taylor et al. 1982: the cost of moving a kg a km falls with size, about 2.9 kJ for
        // a 60 kg animal and 0.9 kJ for a 2.5 t one.
        let c = Locomotion::of(Species::Cheetah);
        assert!((2.4..3.4).contains(&(c.move_j_kg_m * 1000.0 / 1000.0)));
        let e = Locomotion::of(Species::Elephant);
        assert!(e.move_j_kg_m < c.move_j_kg_m * 0.5);
        // A zebra walking 10 km spends a small part of its day's energy, well under half.
        let z = Locomotion::of(Species::Zebra);
        let mut b = Body::new(0.0, 0.0, (1.0, 0.0));
        let walk = Intent {
            dir: (1.0, 0.0),
            gait: Gait::Walk,
            pace: 0.6,
        };
        let mut e = Effort::default();
        while e.metres < 10_000.0 {
            let d = b.act(&z, &walk, 60.0, &flat);
            e.joules += d.joules - z.stand_w_kg * z.kg * 60.0;
            e.metres += d.metres;
        }
        let share = e.days(&z);
        assert!(
            (0.05..0.3).contains(&share),
            "zebra walks 10 km for {share} of a day"
        );
        // A day's energy for a zebra is in the tens of MJ.
        assert!((30e6..80e6).contains(&z.day_j), "{}", z.day_j);
    }

    /// Energy to cover `metres` straight east at `gait`/`pace` over `ground`, J, starting at
    /// that speed.
    fn cost_over(
        s: Species,
        gait: Gait,
        pace: f32,
        metres: f32,
        ground: &impl Fn(f32, f32) -> Ground,
    ) -> (f32, f32) {
        let l = Locomotion::of(s);
        let want = Intent {
            dir: (1.0, 0.0),
            gait,
            pace,
        };
        let mut b = Body::new(0.0, 0.0, (1.0, 0.0));
        let (lo, hi) = l.range(gait);
        b.speed = lo + (hi - lo) * pace;
        let mut e = Effort::default();
        let mut t = 0.0;
        while b.x < metres && t < 3600.0 {
            e.add(b.act(&l, &want, 0.5, ground));
            t += 0.5;
        }
        (e.joules, t)
    }

    #[test]
    fn climbing_costs_the_work_of_lifting_the_body() {
        // A 10% grade: 100 m up over a km.
        let hill = |x: f32, _y: f32| Ground {
            height_m: x * 0.1,
            ..Ground::default()
        };
        let mut extra = Vec::new();
        for s in [Species::Jackal, Species::Zebra, Species::Elephant] {
            let (flat_j, _) = cost_over(s, Gait::Walk, 0.6, 1000.0, &flat);
            let (up_j, _) = cost_over(s, Gait::Walk, 0.6, 1000.0, &hill);
            let l = Locomotion::of(s);
            let lift = l.kg * G * 100.0 / MUSCLE_EFFICIENCY;
            assert!(
                ((up_j - flat_j) / lift - 1.0).abs() < 0.05,
                "{} pays {} for {lift}",
                s.name(),
                up_j - flat_j
            );
            extra.push(up_j / flat_j);
        }
        // The same lift is a bigger share of a big body's cost of walking (Taylor et al. 1972).
        assert!(extra[0] < extra[1] && extra[1] < extra[2], "{extra:?}");
        // Going down is not paid back, and costs no more than the flat.
        let down = |x: f32, _y: f32| Ground {
            height_m: -x * 0.1,
            ..Ground::default()
        };
        let (flat_j, _) = cost_over(Species::Zebra, Gait::Walk, 0.6, 1000.0, &flat);
        let (down_j, _) = cost_over(Species::Zebra, Gait::Walk, 0.6, 1000.0, &down);
        assert!((down_j - flat_j).abs() / flat_j < 0.01);
    }

    #[test]
    fn deep_snow_tires_a_deer_and_barely_a_hare() {
        // Half a metre of snow.
        let snow = |_x: f32, _y: f32| Ground {
            snow_m: 0.5,
            ..Ground::default()
        };
        let ratio = |s: Species| {
            let (bare, _) = cost_over(s, Gait::Walk, 0.6, 200.0, &flat);
            let (deep, _) = cost_over(s, Gait::Walk, 0.6, 200.0, &snow);
            deep / bare
        };
        let roe = ratio(Species::RoeDeer);
        let moose = ratio(Species::Moose);
        let hare = ratio(Species::MountainHare);
        // Parker et al. 1984: belly-deep snow costs a deer two to five times bare ground.
        assert!((2.0..6.0).contains(&roe), "roe deer {roe:.2}");
        // Long legs: the moose pays less than the roe deer.
        assert!(moose < roe && moose > 1.1, "moose {moose:.2}");
        assert!(hare < 1.3, "hare {hare:.2}");
        // And nothing gallops through it but the hare.
        let run = |s: Species| {
            let l = Locomotion::of(s);
            let mut b = Body::new(0.0, 0.0, (1.0, 0.0));
            for _ in 0..60 {
                b.act(
                    &l,
                    &Intent {
                        dir: (1.0, 0.0),
                        gait: Gait::Gallop,
                        pace: 1.0,
                    },
                    0.5,
                    &snow,
                );
            }
            b.speed / l.top()
        };
        assert!(
            run(Species::RoeDeer) < 0.7,
            "roe deer {:.2}",
            run(Species::RoeDeer)
        );
        assert!(
            run(Species::MountainHare) > 0.8,
            "hare {:.2}",
            run(Species::MountainHare)
        );
    }

    #[test]
    fn water_holds_the_legs_back() {
        let z = Locomotion::of(Species::Zebra);
        let knee = |_x: f32, _y: f32| Ground {
            depth_m: 0.4,
            ..Ground::default()
        };
        // Wading slowly costs little more than walking (Halsey et al. 2014); trotting through
        // the same water costs far more.
        let (walk_dry, _) = cost_over(Species::Zebra, Gait::Walk, 0.2, 200.0, &flat);
        let (walk_wet, _) = cost_over(Species::Zebra, Gait::Walk, 0.2, 200.0, &knee);
        assert!(walk_wet / walk_dry < 1.25, "wading {}", walk_wet / walk_dry);
        let (trot_dry, _) = cost_over(Species::Zebra, Gait::Trot, 0.5, 200.0, &flat);
        let (trot_wet, _) = cost_over(Species::Zebra, Gait::Trot, 0.5, 200.0, &knee);
        assert!(
            trot_wet / trot_dry > 2.0,
            "trotting {}",
            trot_wet / trot_dry
        );
        // Nothing gallops through water up to its knees.
        let mut b = Body::new(0.0, 0.0, (1.0, 0.0));
        for _ in 0..40 {
            b.act(
                &z,
                &Intent {
                    dir: (1.0, 0.0),
                    gait: Gait::Gallop,
                    pace: 1.0,
                },
                0.5,
                &knee,
            );
        }
        assert!(b.speed < z.top() * 0.5, "galloped at {} in water", b.speed);
    }

    #[test]
    fn young_are_slower() {
        let grown = Locomotion::of(Species::Gazelle);
        let calf = Locomotion::sized(Species::Gazelle, 0.2);
        assert!(calf.top() < grown.top() && calf.walk.1 < grown.walk.1);
    }

    #[test]
    fn same_moves_same_place() {
        let l = Locomotion::of(Species::Impala);
        let run = |seed: u32| {
            let mut b = Body::new(10.0, 10.0, (0.0, 1.0));
            let mut z = seed;
            for _ in 0..500 {
                z = z.wrapping_mul(1_103_515_245).wrapping_add(12345);
                let a = (z >> 16) as f32 / 65536.0 * 2.0 - 1.0;
                let want = Intent {
                    dir: (a, 1.0 - a.abs()),
                    gait: GAITS[(z % 4) as usize],
                    pace: 0.5,
                };
                b.act(&l, &want, 0.7, &flat);
            }
            (b.x.to_bits(), b.y.to_bits(), b.speed.to_bits())
        };
        assert_eq!(run(7), run(7));
    }

    #[test]
    fn running_flat_out_spends_the_breath_and_rest_brings_it_back() {
        let flat_out = |dir| Intent {
            dir,
            gait: Gait::Gallop,
            pace: 1.0,
        };
        for s in walkers() {
            let l = Locomotion::of(s);
            let run_s = s.traits().run_s as f32;
            let mut b = Body::new(0.0, 0.0, (1.0, 0.0));
            // Flat out until it can no longer go faster than it can keep up.
            let mut fast = 0.0;
            for _ in 0..(4.0 * run_s / 0.25) as usize {
                b.act(&l, &flat_out((1.0, 0.0)), 0.25, &flat);
                if b.speed > l.critical + 0.01 {
                    fast += 0.25;
                }
            }
            assert!(
                b.speed <= l.critical + 1e-3,
                "{} still above its critical speed after {} s",
                s.name(),
                4.0 * run_s
            );
            if l.reserve_m > 0.0 {
                assert!(b.breath(&l) < 0.01, "{} kept its breath", s.name());
                // Near top speed for about its kind's run time (the time to get up to speed
                // and to slow costs a little of the store).
                assert!(
                    fast > 0.7 * run_s && fast < 1.6 * run_s,
                    "{}: {fast} s above critical, run_s {run_s}",
                    s.name()
                );
            }
            // Six minutes of standing gets most of it back.
            for _ in 0..360 {
                b.act(&l, &Intent::stand(), 1.0, &flat);
            }
            assert!(b.breath(&l) > 0.6, "{}: {}", s.name(), b.breath(&l));
        }
    }

    #[test]
    fn the_gait_below_a_gallop_can_be_kept_up_all_day() {
        for s in walkers() {
            let l = Locomotion::of(s);
            let mut b = Body::new(0.0, 0.0, (1.0, 0.0));
            // A trot, or a walk for kinds whose faster gait is an amble or a gallop.
            let trot = Intent {
                dir: (1.0, 0.0),
                gait: if l.gallop.is_some() && l.trot.is_some() {
                    Gait::Trot
                } else {
                    Gait::Walk
                },
                pace: 1.0,
            };
            for _ in 0..12 {
                b.act(&l, &trot, 3600.0, &flat);
            }
            assert_eq!(b.breath(&l), 1.0, "{}", s.name());
            assert!((b.speed - l.critical).abs() < 1e-3, "{}", s.name());
        }
    }
}
