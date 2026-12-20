//! What an animal can tell is around it: by eye, by nose on the wind, by ear.
//!
//! This is the one place an animal learns about others. Whatever decides what it does (the
//! plain rules now, a small brain later) asks [`Senses::around`] and gets back what it saw,
//! smelled or heard, how far and which way, and by which sense. Nothing else peeks at the
//! world's lists.
//!
//! - **Sight** reaches the kind's range for an animal of its own weight, farther for bigger
//!   things and less for smaller, cut by darkness (each kind keeps its own share at night) and
//!   dust haze. Along the line, shrubs and tree crowns thin the view metre by metre; tall grass
//!   right around the target hides it if it is lower than the grass (a crouched stalker, a
//!   lying cub); higher ground in between blocks it outright.
//! - **Smell** travels downwind only: the observer must be within a 90° wedge downwind of the
//!   source; a stronger wind carries it farther, and in still air scent pools close around its
//!   source. A carcass smells stronger the longer it lies.
//! - **Sound** carries by how loud the thing is: a chase, a kill, hyenas at a carcass and a
//!   lion's roar at dusk carry kilometres; feeding and resting animals make little; farther
//!   downwind than up.

use super::{Animal, Animals, Doing, Species};
use crate::land::Land;
use crate::life::plants::{Layer, Plants};
use crate::weather::Weather;

/// Which senses picked something up.
pub const SIGHT: u8 = 1;
pub const SMELL: u8 = 2;
pub const SOUND: u8 = 4;

/// What was sensed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    /// An animal, by id.
    Animal(u32),
    /// A carcass, by id.
    Carcass(u32),
}

/// One thing sensed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Percept {
    pub thing: Thing,
    /// The animal's kind, or the kind the carcass was.
    pub species: Species,
    /// Where it is, m from the map's north-west corner (x east, y south).
    pub x: f32,
    pub y: f32,
    pub dist_m: f32,
    /// [`SIGHT`], [`SMELL`], [`SOUND`] or'd together.
    pub by: u8,
}

/// Everything the senses need to read.
pub struct Senses<'a> {
    pub land: &'a Land,
    pub plants: &'a Plants,
    pub weather: &'a Weather,
    pub animals: &'a Animals,
    /// Hour of the day, 0..24.
    pub hour: u32,
}

/// How bright it is, 0..1.
pub fn daylight(hour: u32) -> f32 {
    match hour {
        7..=17 => 1.0,
        6 | 18 => 0.5,
        _ => 0.0,
    }
}

/// Where the wind is blowing toward, as a unit step (x east, y south), from the compass index
/// it blows from (0 north, 2 east, 4 south, 6 west).
pub fn wind_to(from: u8) -> (f32, f32) {
    const D: f32 = std::f32::consts::FRAC_1_SQRT_2;
    match from % 8 {
        0 => (0.0, 1.0),
        1 => (-D, D),
        2 => (-1.0, 0.0),
        3 => (-D, -D),
        4 => (0.0, -1.0),
        5 => (D, -D),
        6 => (1.0, 0.0),
        _ => (D, D),
    }
}

/// How loud an animal is doing what it does, 0.. (1 is a running animal).
pub fn loudness(s: Species, doing: Doing, hour: u32) -> f32 {
    match doing {
        Doing::Fleeing | Doing::Chasing => 1.0,
        // Squabbling at a kill: hyenas whoop and giggle, lions snarl.
        Doing::Eating if s == Species::Hyena => 3.0,
        Doing::Eating if s == Species::Lion => 1.5,
        Doing::Eating => 0.3,
        // Lions roar at dusk and before dawn; heard 5 to 8 km off.
        Doing::Resting if s == Species::Lion && matches!(hour, 19..=21 | 4..=5) => 3.0,
        Doing::Walking | Doing::Leaving | Doing::Hunting => 0.15,
        Doing::Feeding | Doing::Drinking => 0.1,
        Doing::Stalking => 0.01,
        Doing::Resting | Doing::Flying => 0.03,
    }
}

/// How tall something stands to an eye looking for it, m: a crouched stalker or a lying
/// animal shows a third of itself.
pub fn profile_m(s: Species, mass_share: f32, doing: Doing) -> f32 {
    let h = s.traits().shoulder_m as f32 * (0.4 + 0.6 * mass_share);
    match doing {
        Doing::Stalking | Doing::Resting => h * 0.35,
        _ => h,
    }
}

/// The cell under (x, y), m.
fn cell_of(land: &Land, x: f32, y: f32) -> usize {
    let n = land.size();
    let c = land.config.cell_m as f32;
    let cx = ((x.max(0.0) / c) as usize).min(n - 1);
    let cy = ((y.max(0.0) / c) as usize).min(n - 1);
    cy * n + cx
}

/// How much of the view gets through from (ax, ay, eye height) to (bx, by) of `tall` metres,
/// 0..1: shrubs and crowns thin it, ground in between blocks it, grass around the target hides
/// what is lower than it.
#[allow(clippy::too_many_arguments)]
pub fn view(
    land: &Land,
    plants: &Plants,
    ax: f32,
    ay: f32,
    eye_m: f32,
    bx: f32,
    by: f32,
    tall: f32,
) -> f32 {
    let c = land.config.cell_m as f32;
    let (dx, dy) = (bx - ax, by - ay);
    let d = (dx * dx + dy * dy).sqrt();
    let steps = ((d / c) as usize).clamp(1, 64);
    let a = cell_of(land, ax, ay);
    let b = cell_of(land, bx, by);
    let (ha, hb) = (
        land.height_m(a) as f32 + eye_m,
        land.height_m(b) as f32 + tall * 0.7,
    );
    let full = crate::life::plants::FULL as f32;
    let per = d / steps as f32;
    let mut through = 1.0f32;
    for k in 1..steps {
        let f = k as f32 / steps as f32;
        let i = cell_of(land, ax + dx * f, ay + dy * f);
        if i == a || i == b {
            continue;
        }
        // Ground standing above the line between eye and target.
        if land.height_m(i) as f32 > ha + (hb - ha) * f {
            return 0.0;
        }
        let shrub = plants.layer(Layer::Shrub, i) as f32 / full;
        let crown = plants.layer(Layer::Canopy, i) as f32 / full;
        through *= (1.0 - per * (0.012 * shrub.min(1.0) + 0.004 * crown.min(1.0))).max(0.0);
    }
    // Grass round the target: hides it in proportion to how far it stands below the tops.
    let grass = plants.ground_m(b) as f32;
    if grass > tall {
        through *= 1.0 - 0.95 * ((grass - tall) / (grass * 0.5)).min(1.0);
    }
    through
}

impl Senses<'_> {
    /// How much of the view gets through from (ax, ay, eye height) to (bx, by) of `tall`
    /// metres, 0..1 ([`view`]).
    pub fn view(&self, ax: f32, ay: f32, eye_m: f32, bx: f32, by: f32, tall: f32) -> f32 {
        view(self.land, self.plants, ax, ay, eye_m, bx, by, tall)
    }

    /// What `who` senses now. Its own group is left out.
    pub fn around(&self, who: &Animal) -> Vec<Percept> {
        let eye = profile_m(who.species, who.mass_share(), Doing::Walking) * 1.15;
        self.from(who.species, who.x, who.y, eye, 1, Some(who.group))
    }

    /// What an animal of kind `s` with its eyes `eye_m` up at (x, y) senses, with `eyes` pairs
    /// of eyes in its group looking (each more makes it likelier that one sees, with less and
    /// less added). `skip`: a group to leave out.
    pub fn from(
        &self,
        s: Species,
        x: f32,
        y: f32,
        eye_m: f32,
        eyes: u32,
        skip: Option<u32>,
    ) -> Vec<Percept> {
        let t = s.traits();
        let own_kg = t.kg as f32;
        let light = daylight(self.hour);
        let sight = t.sight_m as f32
            * (light + (1.0 - light) * t.night_sight as f32)
            * (1.0 - 0.5 * self.weather.haze.min(1000) as f32 / 1000.0)
            // More eyes: a group of 10 sees about half as far again as one.
            * (1.0 + 0.15 * (eyes.min(10) as f32 - 1.0).max(0.0)).min(2.0);
        let (wx, wy) = wind_to(self.weather.wind_from);
        let here = cell_of(self.land, x, y);
        let wind = self.weather.wind_here.get(here).copied().unwrap_or(0) as f32 / 10.0;
        let mut out = Vec::new();
        let mut sense =
            |thing, species, tx: f32, ty: f32, kg: f32, tall: f32, loud: f32, scent: f32| {
                let (dx, dy) = (tx - x, ty - y);
                let d = (dx * dx + dy * dy).sqrt();
                let mut by = 0;
                // Sight: farther for bigger things.
                let size = (kg / own_kg).clamp(0.05, 25.0).sqrt();
                let reach = sight * size.clamp(0.3, 3.0);
                if d <= reach && (d < 1.0 || d <= reach * self.view(x, y, eye_m, tx, ty, tall)) {
                    by |= SIGHT;
                }
                // Smell: from upwind only, or close by in still air.
                if t.smell_m > 0.0 && scent > 0.0 {
                    let reach = t.smell_m as f32 * scent;
                    let downwind = d < 1.0 || (-dx * wx - dy * wy) >= 0.7 * d;
                    let ok = if wind < 1.0 {
                        d <= reach * 0.3
                    } else {
                        downwind && d <= reach * (0.5 + wind / 6.0).min(1.5)
                    };
                    if ok {
                        by |= SMELL;
                    }
                }
                // Sound: carries farther downwind.
                if loud > 0.0 {
                    let along = if d < 1.0 {
                        0.0
                    } else {
                        (-dx * wx - dy * wy) / d
                    };
                    if d <= t.hear_m as f32 * loud * (1.0 + 0.3 * along) {
                        by |= SOUND;
                    }
                }
                if by != 0 {
                    out.push(Percept {
                        thing,
                        species,
                        x: tx,
                        y: ty,
                        dist_m: d,
                        by,
                    });
                }
            };
        for a in &self.animals.list {
            if Some(a.group) == skip {
                continue;
            }
            let doing = self.animals.doing_of(a);
            let share = a.mass_share();
            // A crocodile lying in deep water shows only its eyes and nostrils, makes no
            // sound and gives little scent.
            let t = a.species.traits();
            let m = self.weather.month as usize % 12;
            let under =
                t.aquatic && self.land.water.level[cell_of(self.land, a.x, a.y)][m] >= t.pool_cm;
            let (kg, tall, loud, scent) = if under {
                (a.mass() as f32 * 0.01, 0.1, 0.0, 0.3)
            } else if a.species.soars() {
                (
                    a.mass() as f32,
                    50.0,
                    loudness(a.species, doing, self.hour),
                    1.0,
                )
            } else {
                (
                    a.mass() as f32,
                    profile_m(a.species, share, doing),
                    loudness(a.species, doing, self.hour),
                    1.0,
                )
            };
            sense(
                Thing::Animal(a.id),
                a.species,
                a.x,
                a.y,
                kg,
                tall,
                loud,
                scent,
            );
        }
        for c in &self.animals.carcasses {
            if c.cached {
                continue;
            }
            // Vultures dropping onto a carcass are seen from far: the carcass shows as a big
            // thing in the sky.
            let birds = self.animals.feeders(c.id, Species::Vulture) as f32;
            let kg = c.meat_kg.max(c.bone_kg) + if birds > 0.0 { 2000.0 } else { 0.0 };
            let tall = if birds > 0.0 { 30.0 } else { 0.3 };
            let rot = 1.0 + c.hours as f32 / 24.0;
            let loud = if c.hours < 2 { 2.0 } else { 0.0 };
            sense(
                Thing::Carcass(c.id),
                c.species,
                c.x,
                c.y,
                kg,
                tall,
                loud,
                2.0 * rot.min(4.0),
            );
        }
        out
    }
}
