//! Animals: every grazer, browser, hunter and scavenger on the land, each one a living body.
//!
//! The land is a small piece of a much larger country. The animals that use it range over tens
//! to thousands of square kilometres, so they come in across the map's edge in their groups,
//! stay hours to days, and go out again across an edge. Nothing appears in place: what is born
//! here is born to a mother who walked in.
//!
//! Each animal is one body with its own age, sex, weight, food in the body, water, sleep owed
//! and fear. Every hour it burns food and water (more when it runs, more in the heat, more when
//! it carries or suckles young) and owes more sleep the longer it stays awake. It dies when its
//! food or water runs out, when something kills it, of age, or caught by fire, and leaves a
//! carcass where it fell. Carcasses rot, and feed whatever finds them first and can hold them.
//!
//! An animal lives in a group (a herd, a pride, a troop, a flock; a leopard is a group of
//! one). The group decides together, from its members' needs: feed, drink, rest, run, hunt,
//! eat at a kill, go. The members follow it on their own legs ([`body`]): each walks or runs
//! the way the group went to its own spot of ground, never faster, tighter or cheaper than its
//! body allows, round what it cannot cross, and each eats from the plants under its own feet, so
//! the weak and the young are the first to go short. A group is where its members are, and goes
//! out over the edge only once they have walked there.
//! [`species`] holds each kind's numbers and the brain it shares with others like it; whatever
//! an animal knows of others comes through [`senses`].
//!
//! Same determinism rule as the rest of the world: one seeded stream, fixed order. Bodies are
//! kept in `f32` using only `+ - * /` and `sqrt`, which round the same on every machine.

pub mod body;
pub mod brain;
pub mod fields;
pub mod fish;
pub mod minds;
pub mod senses;
pub mod species;
pub mod think;

pub use species::{ALL_SPECIES, Active, Brain, Breeds, Hunt, SPECIES, Species, TRAITS, Traits};

use crate::land::Land;
use crate::land::grid::Grid;
use crate::land::water::kind as water;
use crate::life::plants::{self, CARRIED, FULL, Layer, Mouth, Plants};
use crate::life::tally::{Tally, What};
use crate::weather::{Calendar, DAYS_PER_MONTH, Fuel, Weather};
use body::{Body, Effort, Intent, Locomotion};
use fields::Fields;
use rayon::prelude::*;
use senses::{Percept, Senses, Thing};
use std::collections::VecDeque;
use we_core::prelude::*;
use we_core::stat::{Op, Stat};

/// Male or female.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sex {
    Female,
    Male,
}

/// What a group (and so each of its animals) is doing this hour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Doing {
    /// Lying up, sleeping, chewing the cud, in shade or water when it is hot.
    Resting,
    /// Grazing, browsing, foraging.
    Feeding,
    /// Going somewhere at a walk: to water, to shade, to a roost, to a carcass.
    Walking,
    Drinking,
    /// Running from a hunter or from fire.
    Fleeing,
    /// Walking off the land.
    Leaving,
    /// A hunter looking for prey.
    Hunting,
    /// A hunter creeping up on prey.
    Stalking,
    /// A hunter rushing or running prey down.
    Chasing,
    /// Eating at a carcass.
    Eating,
    /// A bird in the air.
    Flying,
}

pub const DOINGS: [&str; 11] = [
    "resting", "feeding", "walking", "drinking", "fleeing", "leaving", "hunting", "stalking",
    "chasing", "eating", "flying",
];

impl Doing {
    pub fn name(self) -> &'static str {
        DOINGS[self as usize]
    }
}

/// Why an animal died.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// Its body ran out of food.
    Starved,
    /// Its body ran out of water.
    Thirst,
    /// Killed by a hunter of this kind.
    Killed(Species),
    /// Killed by prey it hunted (a buffalo's horns, a giraffe's kick).
    Fought(Species),
    OldAge,
    /// Caught by fire.
    Fire,
}

impl Cause {
    /// Short fixed words for counting: "starved", "thirst", "killed by lion".
    pub fn key(self) -> &'static str {
        match self {
            Cause::Starved => "starved",
            Cause::Thirst => "thirst",
            Cause::OldAge => "old age",
            Cause::Fire => "fire",
            Cause::Killed(s) => KILLED_BY[s as usize],
            Cause::Fought(s) => FOUGHT[s as usize],
        }
    }

    /// Plain words for reports: "starved", "killed by lion".
    pub fn text(self) -> String {
        self.key().into()
    }
}

const KILLED_BY: [&str; SPECIES] = [
    "killed by zebra",
    "killed by wildebeest",
    "killed by buffalo",
    "killed by gazelle",
    "killed by impala",
    "killed by giraffe",
    "killed by warthog",
    "killed by elephant",
    "killed by hippo",
    "killed by lion",
    "killed by leopard",
    "killed by cheetah",
    "killed by wild dog",
    "killed by hyena",
    "killed by jackal",
    "killed by baboon",
    "killed by vulture",
    "killed by flamingo",
    "killed by crocodile",
    "killed by moose",
    "killed by roe deer",
    "killed by mountain hare",
    "killed by wolf",
];
const FOUGHT: [&str; SPECIES] = [
    "fought zebra",
    "fought wildebeest",
    "fought buffalo",
    "fought gazelle",
    "fought impala",
    "fought giraffe",
    "fought warthog",
    "fought elephant",
    "fought hippo",
    "fought lion",
    "fought leopard",
    "fought cheetah",
    "fought wild dog",
    "fought hyena",
    "fought jackal",
    "fought baboon",
    "fought vulture",
    "fought flamingo",
    "fought crocodile",
    "fought moose",
    "fought roe deer",
    "fought mountain hare",
    "fought wolf",
];

/// One animal.
#[derive(Clone, Debug, PartialEq)]
pub struct Animal {
    /// Never reused.
    pub id: u32,
    pub species: Species,
    pub sex: Sex,
    pub age_days: u32,
    /// The group it belongs to.
    pub group: u32,
    /// Its mother's id while she lives and it is young enough to follow her, else `u32::MAX`.
    pub mother: u32,
    /// Where it stands, m from the map's north-west corner (x east, y south).
    pub x: f32,
    pub y: f32,
    /// Way it faces (a unit vector) and its speed, m/s.
    pub dir: (f32, f32),
    pub speed: f32,
    /// Distance it has run above its critical speed and not yet got its breath back for, m
    /// (see [`body`]); [`Animal::breath`] gives it as a share.
    pub spent_m: f32,
    /// Food in the body, days of its needs (up to its kind's `store_days`).
    pub energy: f32,
    /// Water in the body, days before it dies of thirst (up to its kind's `dies_dry_days`).
    pub water: f32,
    /// Hours of rest owed.
    pub tired: f32,
    /// Days carrying young, 0 when not.
    pub carrying: u16,
    /// Day it last gave birth, if ever (`u32::MAX` never).
    pub last_birth: u32,
    /// Seed of each [`CARRIED`] plant kind in its gut, from fruit it ate, as a share of a fully
    /// seeded cell: passed in its dung over the next day or so, wherever it is by then.
    pub gut: [f32; CARRIED.len()],
}

impl Animal {
    pub fn traits(&self) -> &'static Traits {
        self.species.traits()
    }

    /// How much breath it has left for running flat out, 0 (spent) to 1 (fresh).
    pub fn breath(&self) -> f32 {
        let l = body::Locomotion::sized(self.species, self.mass_share());
        if l.reserve_m <= 0.0 {
            1.0
        } else {
            (1.0 - self.spent_m / l.reserve_m).clamp(0.0, 1.0)
        }
    }

    /// How far to grown weight it is, 0..1.
    pub fn mass_share(&self) -> f32 {
        let t = self.traits();
        let grown = t.grown_years * 365.0;
        let f = (self.age_days as f64 / grown).min(1.0);
        ((t.birth_kg + (t.kg - t.birth_kg) * f) / t.kg) as f32
    }

    /// Weight, kg.
    pub fn mass(&self) -> f64 {
        self.traits().kg * self.mass_share() as f64
    }

    /// Food it needs a day, kg.
    pub fn daily_kg(&self) -> f64 {
        // Small bodies burn more for their weight; young grow on top of that.
        self.mass() * self.traits().eats_share * (1.0 / self.mass_share().max(0.2) as f64).sqrt()
    }

    pub fn grown(&self) -> bool {
        self.age_days as f64 >= self.traits().grown_years * 365.0
    }

    /// Still on milk.
    pub fn suckling(&self) -> bool {
        (self.age_days as f64) < self.traits().weaning_days
    }

    /// How full its body's store of food is, 0..1: fat, then muscle.
    pub fn condition(&self) -> f32 {
        (self.energy / self.traits().store_days as f32).clamp(0.0, 1.0)
    }

    /// How much it wants food, 0..1.
    pub fn hunger(&self) -> f32 {
        let t = self.traits();
        let room = t.store_days as f32 - self.energy;
        // Plant-eaters top up all day; meat-eaters gorge and then can go days.
        let span = if t.flesh() >= 0.5 {
            t.gut_days as f32
        } else {
            1.0
        };
        (room / span).clamp(0.0, 1.0)
    }

    /// How much it wants water, 0..1.
    pub fn thirst(&self) -> f32 {
        let t = self.traits();
        ((t.dies_dry_days as f32 - self.water) / t.drink_days as f32).clamp(0.0, 1.0)
    }

    /// How much it wants rest, 0.. (1 = a good half of its day's sleep owed).
    pub fn sleepy(&self) -> f32 {
        self.tired / (self.traits().rest_h as f32 * 0.5).max(1.0)
    }
}

/// What a group is going for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    None,
    Animal(u32),
    Carcass(u32),
}

/// A group of animals of one kind that move and decide together.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub id: u32,
    pub species: Species,
    /// Where its middle is, m.
    pub x: f32,
    pub y: f32,
    pub doing: Doing,
    pub target: Target,
    /// Where it is heading, m.
    pub goal: Option<(f32, f32)>,
    /// Hours on the land, and how many it means to stay.
    pub hours: u32,
    pub stay_hours: u32,
    /// 0..1: how lately and how badly it was scared.
    pub fear: f32,
    /// Where the last scare came from.
    pub threat: (f32, f32),
    /// Ground its middle crossed this hour, cell by cell: the way its members walk.
    pub trail: Vec<(f32, f32)>,
}

/// A dead animal.
#[derive(Clone, Debug, PartialEq)]
pub struct Carcass {
    pub id: u32,
    /// What it was.
    pub species: Species,
    pub x: f32,
    pub y: f32,
    /// What is left to eat, kg.
    pub meat_kg: f32,
    pub bone_kg: f32,
    /// Its meat when it fell, kg.
    pub first_kg: f32,
    /// Hours since death.
    pub hours: u32,
    /// Hauled up a tree by a leopard: only leopards reach it, nothing sees it from the ground.
    pub cached: bool,
}

/// Something that happened to the animals today.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AnimalEvent {
    /// A group walked (or flew) in across the edge here.
    Arrived {
        species: Species,
        count: u16,
        cell: u32,
    },
    /// A group (or what is left of it) went off the land here.
    Left {
        species: Species,
        count: u16,
        cell: u32,
    },
    /// Young were born here.
    Born {
        species: Species,
        count: u16,
        cell: u32,
    },
    /// An animal died here.
    Died {
        species: Species,
        cause: Cause,
        age_days: u32,
        cell: u32,
    },
    /// A hunt was tried here, and whether it killed.
    Hunted {
        hunter: Species,
        prey: Species,
        killed: bool,
        cell: u32,
    },
}

impl AnimalEvent {
    /// The event's name as games and card sets know it.
    pub fn key(&self) -> &'static str {
        match self {
            AnimalEvent::Arrived { .. } => "animals_arrived",
            AnimalEvent::Left { .. } => "animals_left",
            AnimalEvent::Born { .. } => "animal_born",
            AnimalEvent::Died { .. } => "animal_died",
            AnimalEvent::Hunted { .. } => "hunt",
        }
    }

    /// The event as a count for the balance report (hunts are not counted; their kills show as
    /// deaths).
    pub fn tally(&self) -> Option<Tally> {
        let (who, what, cause, n) = match *self {
            AnimalEvent::Arrived { species, count, .. } => {
                (species, What::Arrived, "", count as u32)
            }
            AnimalEvent::Left { species, count, .. } => (species, What::Left, "", count as u32),
            AnimalEvent::Born { species, count, .. } => (species, What::Born, "", count as u32),
            AnimalEvent::Died { species, cause, .. } => (species, What::Died, cause.key(), 1),
            AnimalEvent::Hunted { .. } => return None,
        };
        Some(Tally {
            who: who.name(),
            what,
            cause,
            n,
        })
    }

    pub fn species(&self) -> Species {
        match *self {
            AnimalEvent::Arrived { species, .. }
            | AnimalEvent::Left { species, .. }
            | AnimalEvent::Born { species, .. }
            | AnimalEvent::Died { species, .. } => species,
            AnimalEvent::Hunted { hunter, .. } => hunter,
        }
    }
}

/// Where an animal was at one hour of the day, for views. 20 bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub id: u32,
    pub group: u32,
    /// Where it stood, decimetres from the map's north-west corner.
    pub x_dm: u16,
    pub y_dm: u16,
    pub species: Species,
    pub doing: Doing,
    pub hour: u8,
    /// How far to grown weight, 0..=255.
    pub size: u8,
    /// Body condition, 0..=255 (255 fat, near 0 starving).
    pub condition: u8,
    pub female: bool,
    /// Carrying young.
    pub carrying: bool,
}

/// A carcass at one hour of the day, for views.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarcassSpot {
    pub id: u32,
    pub x_dm: u16,
    pub y_dm: u16,
    pub species: Species,
    pub hour: u8,
    /// Meat left of what it had, 0..=255.
    pub meat: u8,
    pub cached: bool,
}

/// What games can push on. Zero is the land's own country.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct AnimalBias {
    /// How often groups come, permille (+1000 is twice as often).
    pub arrivals: i32,
}

/// The animals on the land now, and what they did today.
#[derive(Resource, Clone, Debug, Default)]
pub struct Animals {
    /// In order of id.
    pub list: Vec<Animal>,
    /// In order of id.
    pub groups: Vec<Group>,
    /// In order of id.
    pub carcasses: Vec<Carcass>,
    next_animal: u32,
    next_group: u32,
    next_carcass: u32,
    /// Today's events so far.
    pub events: Vec<AnimalEvent>,
    /// Each animal at each hour of today so far.
    pub spots: Vec<Spot>,
    pub carcass_spots: Vec<CarcassSpot>,
    /// The same for the whole of yesterday, once it is over.
    pub yesterday_events: Vec<AnimalEvent>,
    pub yesterday_spots: Vec<Spot>,
    pub yesterday_carcass_spots: Vec<CarcassSpot>,
    /// Steps (cells) to the nearest water fit to drink this month, `u16::MAX` where none can be
    /// reached; to the nearest edge; to water deep enough to lie in; to a sleeping tree or
    /// cliff.
    to_water: Vec<u16>,
    to_edge: Vec<u16>,
    to_pool: Vec<u16>,
    to_roost: Vec<u16>,
    /// The month the fields above are for.
    month: u32,
    /// Animals of each kind the country around carries over an area the size of the map.
    pub regional: [f64; SPECIES],
    /// Plant-eater weight the country carries, kg per km².
    pub prey_kg_km2: f64,
    /// Animals of each kind ever born on the land, died on it, come and gone.
    pub born: [u32; SPECIES],
    pub died: [u32; SPECIES],
    pub came: [u32; SPECIES],
    pub went: [u32; SPECIES],
    /// Algae, fish and termites, kept per cell.
    pub fields: Fields,
    /// Which kinds live by trained brains, and each such animal's own copy.
    pub minds: minds::Minds,
}

impl Animals {
    /// Animals of a kind on the land now.
    pub fn animals(&self, s: Species) -> u32 {
        self.list.iter().filter(|a| a.species == s).count() as u32
    }

    /// Groups that have come since the world began.
    pub fn arrived(&self) -> u32 {
        self.next_group
    }

    pub fn animal(&self, id: u32) -> Option<&Animal> {
        self.list
            .binary_search_by_key(&id, |a| a.id)
            .ok()
            .map(|k| &self.list[k])
    }

    pub fn group(&self, id: u32) -> Option<&Group> {
        self.groups
            .binary_search_by_key(&id, |g| g.id)
            .ok()
            .map(|k| &self.groups[k])
    }

    pub fn carcass(&self, id: u32) -> Option<&Carcass> {
        self.carcasses
            .binary_search_by_key(&id, |c| c.id)
            .ok()
            .map(|k| &self.carcasses[k])
    }

    /// What an animal is doing: what its brain chose, or its group's doing.
    pub fn doing_of(&self, a: &Animal) -> Doing {
        if let Some(d) = self.minds.doing(a.id) {
            return d;
        }
        self.group(a.group).map_or(Doing::Resting, |g| g.doing)
    }

    /// Animals of kind `s` eating at a carcass now.
    pub fn feeders(&self, carcass: u32, s: Species) -> u32 {
        self.groups
            .iter()
            .filter(|g| {
                g.species == s && g.doing == Doing::Eating && g.target == Target::Carcass(carcass)
            })
            .map(|g| self.list.iter().filter(|a| a.group == g.id).count() as u32)
            .sum()
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        h.u64(self.list.len() as u64);
        for a in &self.list {
            h.u32(a.id);
            h.u8(a.species as u8);
            h.u8(a.sex as u8);
            h.u32(a.age_days);
            h.u32(a.group);
            h.u32(a.mother);
            for v in [
                a.x, a.y, a.dir.0, a.dir.1, a.speed, a.spent_m, a.energy, a.water, a.tired,
            ] {
                h.f32(v);
            }
            h.write(&a.carrying.to_le_bytes());
            h.u32(a.last_birth);
            for v in a.gut {
                h.f32(v);
            }
        }
        h.u64(self.groups.len() as u64);
        for g in &self.groups {
            h.u32(g.id);
            h.u8(g.species as u8);
            h.f32(g.x);
            h.f32(g.y);
            h.u8(g.doing as u8);
            match g.target {
                Target::None => h.u8(0),
                Target::Animal(i) => {
                    h.u8(1);
                    h.u32(i)
                }
                Target::Carcass(i) => {
                    h.u8(2);
                    h.u32(i)
                }
            }
            let (gx, gy) = g.goal.unwrap_or((-1.0, -1.0));
            h.f32(gx);
            h.f32(gy);
            h.u32(g.hours);
            h.u32(g.stay_hours);
            h.f32(g.fear);
        }
        h.u64(self.carcasses.len() as u64);
        for c in &self.carcasses {
            h.u32(c.id);
            h.f32(c.meat_kg);
            h.f32(c.bone_kg);
            h.u32(c.hours);
        }
        h.u32(self.next_animal);
        h.u32(self.next_group);
        h.u32(self.month);
        self.fields.hash_into(h);
        self.minds.hash_into(h);
    }
}

/// Plant-eaters a savanna with this much rain carries, kg per km² (Coe et al. 1976), rounded
/// to the kilogram so the answer is the same on every machine.
pub fn herbivore_kg_km2(rain_mm: f64) -> f64 {
    (10f64.powf(1.685 * rain_mm.max(1.0).log10() - 1.095)).round()
}

/// Hunter weight 10,000 kg of prey carries, kg (Carbone and Gittleman 2002).
const HUNTER_KG_PER_10T: f64 = 90.0;

/// Grass to eat that makes a cell as good to graze as it gets, kg of dry matter per m² (East
/// African savanna at the end of the rains). How much each plant offers, and what eating it does
/// to it, is the plants' to say ([`Plants::food`], [`Plants::eat`]).
const GRASS_KG_M2: f64 = 0.3;
/// Leaves within reach that make a cell as good to browse as it gets, kg per m².
const BROWSE_KG_M2: f64 = 0.1;
/// Most of what stands on a cell one animal takes in an hour.
const MOST_TAKEN: f64 = 0.5;
/// Water deeper than this, cm, stops a walking animal.
const WADE_CM: u16 = 80;
/// Water saltier than this, tenths of g/L, is not drunk.
const DRINK_SALT: u16 = 100;
/// Steeper than this (rise over run), a hoofed animal will not climb.
const STEEPEST: f64 = 0.8;
/// How far from where it lies a crocodile goes for prey or a carcass, m (along the water).
const AQUATIC_CARRION_M: f32 = 30.0;
/// Fire this close, m, sends a group running.
const FIRE_M: f32 = 60.0;
/// Edible meat and bone as shares of a body's weight.
pub const MEAT_SHARE: f32 = 0.55;
const BONE_SHARE: f32 = 0.25;
/// Nitrogen in what animals eat and are made of: plant dry matter, fresh meat, and the
/// nutrients of bone (phosphorus and calcium, counted as nitrogen's worth to the soil).
const PLANT_N: f64 = 0.012;
const MEAT_N: f64 = 0.032;
const BONE_N: f64 = 0.04;
/// Share of the nitrogen eaten that goes back out as dung and urine.
const EXCRETED: f64 = 0.8;
/// Share of a carcass's meat that rots away each hour in the warmth.
const ROT_PER_H: f32 = 0.012;
/// How warm the day runs above (+) or below its mean at each hour, tenths of °C.
const DAY_CURVE: [i32; 24] = [
    -60, -65, -70, -72, -75, -78, -70, -50, -25, 0, 25, 45, 60, 70, 75, 72, 60, 40, 20, 0, -15,
    -30, -40, -50,
];
/// Fraction of animals in an arriving group that are young.
const YOUNG_SHARE: u32 = 25;

/// Whether an animal of kind `s` can stand on cell `i` in month `m`.
pub fn walkable(land: &Land, s: Species, i: usize, m: usize) -> bool {
    if s.flies() {
        return true;
    }
    if land.is_sea(i) {
        return false;
    }
    let deep = land.water.level[i][m] >= WADE_CM;
    if deep && s.traits().pool_cm == 0 {
        return false;
    }
    land.slope(i) < STEEPEST || s.traits().roosts
}

/// Whether there is water to drink on cell `i` in month `m`.
pub fn drinkable(land: &Land, i: usize, m: usize) -> bool {
    !land.is_sea(i)
        && (land.water.is(i, water::SPRING)
            || (land.water.level[i][m] > 0 && land.water.salinity[i][m] <= DRINK_SALT))
}

/// Steps from every cell to the nearest source over ground a plain walker can cross.
fn steps_to(land: &Land, m: usize, source: impl Fn(usize) -> bool) -> Vec<u16> {
    let n = land.size();
    let g = Grid { n };
    let mut d = vec![u16::MAX; n * n];
    let mut q = VecDeque::new();
    for (i, s) in d.iter_mut().enumerate() {
        if source(i) {
            *s = 0;
            q.push_back(i);
        }
    }
    while let Some(i) = q.pop_front() {
        let next = d[i].saturating_add(1);
        for (j, _) in g.around(i) {
            if d[j] > next && walkable(land, Species::Zebra, j, m) {
                d[j] = next;
                q.push_back(j);
            }
        }
    }
    d
}

/// Grass a kind would eat on a cell, as a share of a full plate.
fn grass_here(p: &Plants, i: usize) -> f64 {
    (p.food(i, Mouth::Graze, 0.0).kg_m2 / GRASS_KG_M2).min(1.0)
}

/// How high a kind browses, m: its reach, or every crown for one that breaks trees down.
fn reach(t: &Traits) -> f64 {
    if t.breaks_trees { 1000.0 } else { t.reach_m }
}

/// Leaves within reach a kind would eat on a cell, as a share of a full plate.
fn browse_here(p: &Plants, i: usize, t: &Traits) -> f64 {
    (p.food(i, Mouth::Browse, reach(t)).kg_m2 / BROWSE_KG_M2).min(1.0)
}

/// Share of its plant food a kind takes as leaves on cell `i`, by how dry the grass is.
fn browse_share(t: &Traits, p: &Plants, i: usize) -> f64 {
    let dry = p.dry[i] as f64 / 255.0;
    t.browse.0 + (t.browse.1 - t.browse.0) * dry
}

/// How good cell `i` is to feed on for kind `t`, 0..1: plants, small things in cover (and
/// termites under it), fish and algae in the water.
fn food(t: &Traits, p: &Plants, f: &Fields, i: usize) -> f64 {
    let b = browse_share(t, p, i);
    let plant = (1.0 - b) * grass_here(p, i) * grass_quality(t, p, i) + b * browse_here(p, i, t);
    let found = if t.forage > 0.0 {
        (cover_to_search(p, i) + 0.5 * f.termites[i] as f64).min(1.0)
    } else {
        0.0
    };
    let fish = if t.fish > 0.0 {
        (f.fish_at(i) as f64 / FISH_RICH).min(1.0)
    } else {
        0.0
    };
    let algae = if t.algae > 0.0 {
        (fields::bloom(f.algae[i]) as f64 / ALGAE_RICH).min(1.0)
    } else {
        0.0
    };
    let plant_share = t.plant_share();
    (plant_share * plant + t.forage * found + t.fish * fish + t.algae * algae)
        / (plant_share + t.forage + t.fish + t.algae).max(1e-6)
}

/// Fish and algae a cell holds when it is good to feed on, kg per m².
const FISH_RICH: f64 = 0.01;
const ALGAE_RICH: f64 = 0.02;

/// What dry grass is worth to a kind against green, 0..1.
fn grass_quality(t: &Traits, p: &Plants, i: usize) -> f64 {
    let dry = p.dry[i] as f64 / 255.0;
    1.0 - dry * (0.55 - 0.4 * t.coarse_ok)
}

/// Cover where small food hides (insects, seeds, mice), 0..1.
fn cover_to_search(p: &Plants, i: usize) -> f64 {
    ((p.layer(Layer::Ground, i) as f64 + p.layer(Layer::Shrub, i) as f64) / FULL as f64).min(1.0)
}

fn plant_share(t: &Traits) -> f64 {
    t.plant_share()
}

/// Food standing on cell `i` for an animal reaching `reach_m` high, kg of dry matter per m² it
/// would eat: grass, and leaves within reach (the plants' own [`Plants::food`]).
pub fn forage_kg_m2(p: &Plants, i: usize, reach_m: f64) -> (f64, f64) {
    (
        p.food(i, Mouth::Graze, reach_m).kg_m2,
        p.food(i, Mouth::Browse, reach_m).kg_m2,
    )
}

/// Animal settings.
#[derive(Clone, Debug, Default)]
pub struct AnimalsPlugin;

impl AnimalsPlugin {
    pub const NAME: &'static str = "we.animals";
}

/// Marker for the animals' random stream.
pub struct AnimalsStream;

impl Plugin for AnimalsPlugin {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn build(&self, app: &mut SimApp) {
        let rng = app.stream(Self::NAME);
        let world = app.world_mut();
        let land = world
            .get_resource::<Land>()
            .expect("AnimalsPlugin needs LandPlugin added first");
        assert!(
            world.get_resource::<Plants>().is_some(),
            "AnimalsPlugin needs PlantsPlugin added first"
        );
        let mut animals = Animals {
            month: u32::MAX,
            fields: Fields::settled(land),
            ..Animals::default()
        };
        regional(&mut animals, land);
        // The plants were grown with nothing eating them: grow them on under the plant-eaters
        // of the country around until they have settled to their grazing and browsing.
        let mut rng = rng;
        let (eaters, land_ha) = (animals.regional, land_ha(land));
        let mut start = Rng::from_seed(rng.next_u64());
        let (fields, cell_m2) = (animals.fields.clone(), (land.config.cell_m as f64).powi(2));
        plants::settle(world, SETTLE_YEARS, &mut start, |p, month| {
            if month % SETTLE_MONTHS == SETTLE_MONTHS - 1 {
                country_grazes(p, &eaters, land_ha, SETTLE_MONTHS)
            }
            fields::termites_month(&fields, p, cell_m2, DAYS_PER_MONTH);
        });
        let land = world.resource::<Land>();
        refresh(&mut animals, land, &world.resource::<Plants>().clone(), 0);
        app.insert_resource(Stream::<AnimalsStream>::new(rng))
            .insert_resource(animals)
            .insert_resource(AnimalBias::default())
            .add_systems(Phase::Life, live.after(plants::live));
    }

    fn hash_state(&self, world: &mut World, h: &mut StateHasher) {
        for s in world.resource::<Stream<AnimalsStream>>().rng.state() {
            h.u64(s);
        }
        world.resource::<Animals>().hash_into(h);
    }
}

/// Years the plants grow on under the animals of the country around before the first day.
const SETTLE_YEARS: u32 = 10;
/// While settling, the animals' eating is taken this many months at a time (it is slow to
/// work out, and the plants grow only once a month in the spin-up anyway).
const SETTLE_MONTHS: usize = 3;

/// Land of the map (not sea), ha.
fn land_ha(land: &Land) -> f64 {
    let n = land.size() * land.size();
    let cell_ha = (land.config.cell_m as f64).powi(2) / 10_000.0;
    (0..n).filter(|&i| !land.is_sea(i)).count() as f64 * cell_ha
}

/// `months` of what the plant-eaters of the country around (`regional`, animals over an area the
/// size of the map) take from the plants, spread over the land by what stands on it: grass and
/// leaves in each kind's share for how dry the grass is, by the same [`Plants::eat`] the animals
/// use day by day, never more than [`MOST_TAKEN`] of what stands.
fn country_grazes(p: &mut Plants, regional: &[f64; SPECIES], land_ha: f64, months: usize) {
    let cells = p.dry.len();
    let m2 = land_ha * 10_000.0 / cells as f64;
    let dry = p.dry.iter().map(|&d| d as f64).sum::<f64>() / (255.0 * cells as f64);
    // What all of them want over the months, kg, by how they feed and how high they reach.
    let mut wants: Vec<(Mouth, f64, f64)> = Vec::new();
    for s in ALL_SPECIES {
        let t = s.traits();
        let plant = t.plant_share();
        if regional[s as usize] <= 0.0 || plant <= 0.0 {
            continue;
        }
        let all = (plant + t.forage + t.fish + t.algae).max(1e-6);
        let kg = regional[s as usize] * t.kg * t.eats_share * plant / all
            * (months as u32 * DAYS_PER_MONTH) as f64;
        let b = t.browse.0 + (t.browse.1 - t.browse.0) * dry;
        for (mouth, reach_m, want) in [
            (Mouth::Graze, 0.0, kg * (1.0 - b)),
            (Mouth::Browse, reach(t), kg * b),
        ] {
            if want <= 0.0 {
                continue;
            }
            match wants.iter_mut().find(|w| w.0 == mouth && w.1 == reach_m) {
                Some(w) => w.2 += want,
                None => wants.push((mouth, reach_m, want)),
            }
        }
    }
    for (mouth, reach_m, want) in wants {
        // Worked out side by side, added up in cell order (the same on every machine).
        let each: Vec<f64> = (0..cells)
            .into_par_iter()
            .map(|i| p.food(i, mouth, reach_m).kg_m2)
            .collect();
        let stand = each.iter().sum::<f64>() * m2;
        if stand <= 0.0 {
            continue;
        }
        let share = (want / stand).min(MOST_TAKEN);
        // The country's animals carry the fruit they eat about the land at large.
        let mut fruit = [0.0f64; CARRIED.len()];
        for i in 0..cells {
            for (f, got) in fruit.iter_mut().zip(p.eat(i, mouth, reach_m, share)) {
                *f += got as f64;
            }
        }
        for (c, f) in fruit.iter().enumerate() {
            let each = (f / cells as f64) as f32 * p.seed_lives;
            if each > 0.0 {
                p.dropped[c].iter_mut().for_each(|v| *v += each);
            }
        }
    }
}

/// How many of each kind the country around carries over an area the size of the map: the
/// plant-eaters from the rain (Coe) or, where counted, from their field numbers, the hunters
/// from the prey (Carbone and Gittleman).
fn regional(animals: &mut Animals, land: &Land) {
    let n = land.size() * land.size();
    let cells: Vec<usize> = (0..n).filter(|&i| !land.is_sea(i)).collect();
    let rain = cells
        .iter()
        .map(|&i| land.climate.rain[i] as f64)
        .sum::<f64>()
        / cells.len().max(1) as f64;
    let km = land.size() as f64 * land.config.cell_m as f64 / 1000.0;
    let lat = land.config.latitude;
    let here = |s: &Species| s.traits().lives_at(lat);
    // Prey: Coe's rain rule where its kinds live, plus the kinds counted per km².
    let by_rain = ALL_SPECIES
        .iter()
        .filter(|s| {
            here(s) && !s.is_hunter() && s.traits().per_km2 == 0.0 && s.traits().share > 0.0
        })
        .count()
        > 0;
    let counted: f64 = ALL_SPECIES
        .iter()
        .filter(|s| here(s) && !s.is_hunter())
        .map(|s| s.traits().per_km2 * s.traits().kg)
        .sum();
    let prey = if by_rain { herbivore_kg_km2(rain) } else { 0.0 } + counted;
    animals.prey_kg_km2 = prey;
    for s in ALL_SPECIES {
        let t = s.traits();
        if !here(&s) {
            continue;
        }
        let kg_km2 = if s.is_hunter() {
            prey / 10_000.0 * HUNTER_KG_PER_10T * t.share
        } else if t.per_km2 > 0.0 {
            t.per_km2 * t.kg
        } else if by_rain {
            prey * t.share
        } else {
            0.0
        };
        animals.regional[s as usize] = kg_km2 / t.kg * km * km;
    }
}

/// Crocodiles and flamingos the land's own water carries: crocodiles by the deep water that
/// holds fish (a fed lake keeps about one to three hectares of it), flamingos by the algae
/// they can crop off the standing crop each day (a lesser flamingo eats about 70 g a day).
fn water_regional(a: &mut Animals, h: &Hour) {
    let area = (h.cell_m * h.cell_m) as f64;
    let mut deep_ha = 0.0;
    let mut algae_kg = 0.0;
    for i in 0..h.n * h.n {
        if h.land.water.level[i][h.month] >= Species::Crocodile.traits().pool_cm
            && a.fields.fish_at(i) > 0.0
        {
            deep_ha += area / 10_000.0;
        }
        algae_kg += fields::bloom(a.fields.algae[i]) as f64 * area;
    }
    // Only where they live wild: no crocodiles in a Norwegian lake, however many fish it holds.
    let lat = h.land.config.latitude;
    let wild = |s: Species| if s.traits().lives_at(lat) { 1.0 } else { 0.0 };
    a.regional[Species::Crocodile as usize] =
        deep_ha * CROCODILES_PER_HA * wild(Species::Crocodile);
    let f = Species::Flamingo.traits();
    a.regional[Species::Flamingo as usize] =
        algae_kg * ALGAE_CROPPED / (f.kg * f.eats_share) * wild(Species::Flamingo);
}

/// Crocodiles a hectare of deep fish water carries.
const CROCODILES_PER_HA: f64 = 0.4;
/// Share of the standing algae the flamingos take in a day without running it down.
const ALGAE_CROPPED: f64 = 0.05;

/// Work out the month's ways to water, pools, roosts and off the land.
fn refresh(a: &mut Animals, land: &Land, p: &Plants, month: u32) {
    if a.month == month {
        return;
    }
    let m = month as usize % 12;
    let n = land.size();
    a.to_water = steps_to(land, m, |i| drinkable(land, i, m));
    a.to_edge = steps_to(land, m, |i| {
        let (x, y) = (i % n, i / n);
        (x == 0 || y == 0 || x == n - 1 || y == n - 1) && walkable(land, Species::Zebra, i, m)
    });
    a.to_pool = steps_to(land, m, |i| {
        !land.is_sea(i) && land.water.level[i][m] >= Species::Hippo.traits().pool_cm
    });
    a.to_roost = steps_to(land, m, |i| roost(land, p, i));
    a.month = month;
}

/// A place to sleep up high: a tall tree or a cliff.
fn roost(land: &Land, p: &Plants, i: usize) -> bool {
    if land.is_sea(i) {
        return false;
    }
    let tall = Layer::Canopy.kinds().iter().any(|&k| {
        k.traits().layer == Layer::Canopy
            && p.get(k, i) > FULL / 4
            && k.size_at(p.age_years(k, i)).0 >= 8.0
    });
    tall || land.slope(i) >= 1.2
}

/// Hour's temperature, °C.
/// Air temperature at an hour of today, °C.
pub fn temp_at(weather: &Weather, hour: u32) -> f32 {
    (weather.temperature + DAY_CURVE[hour as usize % 24]) as f32 / 10.0
}

/// What a prey's own strength leaves of a hunt's odds, 0.05..1: big prey against a light pack
/// fights back.
pub fn fights_back(prey: &Traits, prey_kg: f64, hunters_kg: f64) -> f64 {
    let size = (prey_kg / hunters_kg.max(1.0)).min(1.5);
    (1.0 - prey.defence * size).max(0.05)
}

/// Whether a herd of `herd` stands together against hunters (buffalo, elephants, hippos).
pub fn herd_stands(prey: &Traits, herd: usize) -> bool {
    prey.defence >= 0.9 || (prey.defence >= 0.5 && herd >= 6)
}

/// Meat an animal would eat from a carcass over `hours`, kg: as much as its gut holds and its
/// stores have room for, a gutful an hour.
pub fn meal_kg(an: &Animal, hours: f32) -> f32 {
    let t = an.traits();
    let room = (t.store_days as f32 - an.energy)
        .max(0.0)
        .min(t.gut_days as f32);
    room * an.daily_kg() as f32 * hours
}

/// The ground on cell `i` in month `m` as a body meets it: its height and the water on it.
pub fn ground_at(land: &Land, snow: &[u16], m: usize, i: usize) -> body::Ground {
    body::Ground {
        height_m: land.height_m(i) as f32,
        depth_m: land.water.level[i][m] as f32 / 100.0,
        snow_m: snow.get(i).map_or(0.0, |&mm| snow_depth_m(mm)),
    }
}

/// Snow lying `swe_mm` deep as water, m deep as snow: settled snow is about a third water.
pub fn snow_depth_m(swe_mm: u16) -> f32 {
    swe_mm as f32 / 1000.0 / SNOW_DENSITY
}

/// Snow this deep, m, hides all the grass under it: grazers paw down through less.
pub const SNOW_HIDES_GRASS_M: f64 = 0.5;

/// Share of settled snow that is water.
const SNOW_DENSITY: f32 = 0.3;

/// How far over its comfort the air pushes a kind, 0..1: nothing at its `heat_c`, all at 5 °C
/// above it.
pub fn heat_load(t: &Traits, temp_c: f32) -> f32 {
    ((temp_c - t.heat_c as f32) / 5.0).clamp(0.0, 1.0)
}

/// Food a body burns just staying alive, warm and digesting over `hours`, days of its needs:
/// a little less lying down. Moving is paid on top, by the body ([`body::Effort`]).
pub fn upkeep_days(resting: bool, hours: f32) -> f32 {
    let keep = if resting { 0.75 } else { 0.85 };
    keep / 24.0 * hours
}

/// Water a body loses over `hours`, days of its reserve: more the harder it works (`effort`,
/// 0.7 lying, 1 about, 2.5 running) and the hotter it is ([`heat_load`]).
pub fn water_loss_days(effort: f32, heat: f32, hours: f32) -> f32 {
    (0.7 + 0.3 * effort) * (1.0 + 0.8 * heat) / 24.0 * hours
}

/// Rest owed after `hours`: lying pays it off an hour an hour; being up runs it up at the
/// kind's rate, three times as fast when running.
pub fn tire(t: &Traits, tired: f32, resting: bool, effort: f32, hours: f32) -> f32 {
    if resting {
        (tired - hours).max(0.0)
    } else {
        let rate = t.rest_h as f32 / (24.0 - t.rest_h as f32);
        tired + rate * hours * if effort > 2.0 { 3.0 } else { 1.0 }
    }
}

/// Everything one hour of animal life reads, in one place.
struct Hour<'a> {
    land: &'a Land,
    weather: &'a Weather,
    hour: u32,
    month: usize,
    day: u32,
    wet_month: bool,
    n: usize,
    cell_m: f32,
}

impl Hour<'_> {
    fn cell(&self, x: f32, y: f32) -> usize {
        let cx = ((x / self.cell_m).max(0.0) as usize).min(self.n - 1);
        let cy = ((y / self.cell_m).max(0.0) as usize).min(self.n - 1);
        cy * self.n + cx
    }

    fn centre(&self, i: usize) -> (f32, f32) {
        (
            ((i % self.n) as f32 + 0.5) * self.cell_m,
            ((i / self.n) as f32 + 0.5) * self.cell_m,
        )
    }

    fn side_m(&self) -> f32 {
        self.n as f32 * self.cell_m
    }

    fn on_edge(&self, i: usize) -> bool {
        let (x, y) = (i % self.n, i / self.n);
        x == 0 || y == 0 || x == self.n - 1 || y == self.n - 1
    }
}

/// An edge cell a group can come in on: for plant-eaters the best fed of a few tried.
fn entry(h: &Hour, p: &Plants, f: &Fields, s: Species, rng: &mut Rng) -> Option<usize> {
    let n = h.n as u32;
    let mut best: Option<(f64, usize)> = None;
    for _ in 0..8 {
        let along = rng.below(n);
        let i = match rng.below(4) {
            0 => along,
            1 => (n - 1) * n + along,
            2 => along * n,
            _ => along * n + n - 1,
        } as usize;
        if !walkable(h.land, s, i, h.month) || h.land.water.level[i][h.month] >= WADE_CM {
            continue;
        }
        let v = food(s.traits(), p, f, i);
        if best.is_none_or(|(b, _)| v > b) {
            best = Some((v, i));
        }
    }
    best.map(|(_, i)| i)
}

/// Chance a group of `s` comes in today, millionths.
fn arrival_odds(
    a: &Animals,
    s: Species,
    wet_month: bool,
    has_water: bool,
    has_pool: bool,
    bias: i32,
) -> u32 {
    let t = s.traits();
    let mut animals = a.regional[s as usize];
    if t.pool_cm > 0 && !has_pool {
        return 0;
    }
    if t.drink_days <= 2.0 {
        // In the dry months drinkers crowd to whatever water lasts; in the rains they spread
        // out over the whole country. A land with no water sees them pass only.
        animals *= match (has_water, wet_month) {
            (false, _) => 0.1,
            (true, true) => 0.6,
            (true, false) => 1.5,
        };
    }
    let group = (t.group.0 + t.group.1) as f64 / 2.0;
    let per_day = animals / group / t.stay_days * (1.0 + bias as f64 / 1000.0).max(0.0);
    (per_day.min(1.0) * 1_000_000.0) as u32
}

/// Make up an arriving group of kind `s` at (x, y): mothers with young, grown animals of both
/// sexes, some carrying.
fn arrive(a: &mut Animals, h: &Hour, s: Species, x: f32, y: f32, count: u16, rng: &mut Rng) {
    let t = s.traits();
    let gid = a.next_group;
    a.next_group += 1;
    let stay = (t.stay_days * 24.0 * (0.5 + rng.unit_f32() as f64)).round() as u32;
    // It walked in over the edge, so it faces on into the land, toward the middle.
    let inward = {
        let mid = h.land.size() as f32 * h.cell_m / 2.0;
        let (dx, dy) = (mid - x, mid - y);
        let d = (dx * dx + dy * dy).sqrt();
        if d > 1e-3 {
            (dx / d, dy / d)
        } else {
            (1.0, 0.0)
        }
    };
    a.groups.push(Group {
        id: gid,
        species: s,
        x,
        y,
        doing: if s.flies() {
            Doing::Flying
        } else {
            Doing::Walking
        },
        target: Target::None,
        goal: None,
        hours: 0,
        stay_hours: stay.max(4),
        fear: 0.0,
        threat: (x, y),
        trail: Vec::new(),
    });
    let grown_d = t.grown_years * 365.0;
    let old_d = t.lifespan_years * 365.0 * 0.75;
    let first = a.list.len();
    for k in 0..count {
        let young = k > 0 && rng.below(100) < YOUNG_SHARE && !s.flies();
        let u = rng.unit_f32() as f64;
        let age = if young {
            u * grown_d
        } else {
            grown_d + u * (old_d - grown_d).max(1.0)
        };
        // Prides are mostly lionesses; elsewhere half and half.
        let females = if s == Species::Lion { 75 } else { 50 };
        let sex = if k == 0 || rng.below(100) < females {
            Sex::Female
        } else {
            Sex::Male
        };
        // A young one follows a grown female of the group if there is one.
        let mother = if young && age < t.weaning_days * 2.0 {
            a.list[first..]
                .iter()
                .filter(|m| m.sex == Sex::Female && m.grown())
                .map(|m| m.id)
                .nth(rng.below(4) as usize % (count as usize).max(1))
                .or_else(|| {
                    a.list[first..]
                        .iter()
                        .find(|m| m.sex == Sex::Female && m.grown())
                        .map(|m| m.id)
                })
                .unwrap_or(u32::MAX)
        } else {
            u32::MAX
        };
        let grown = !young;
        // A grown female walks in somewhere in her own round of births: carrying, or some
        // time after her last young, as often as her kind's spacing of births makes each.
        let (carrying, last_birth) = if grown && sex == Sex::Female && t.breeds != Breeds::Elsewhere
        {
            let cycle = (t.interbirth_years * 365.0).max(t.gestation_days + 30.0);
            let at = rng.unit_f32() as f64 * cycle;
            if at < t.gestation_days {
                ((at as u16).max(1), u32::MAX)
            } else {
                (0, h.day.saturating_sub((at - t.gestation_days) as u32))
            }
        } else {
            (0, u32::MAX)
        };
        let id = a.next_animal;
        a.next_animal += 1;
        a.list.push(Animal {
            id,
            species: s,
            sex,
            age_days: age as u32,
            group: gid,
            mother,
            x,
            y,
            dir: inward,
            speed: 0.0,
            spent_m: 0.0,
            energy: t.store_days as f32 * (0.55 + 0.35 * rng.unit_f32()),
            water: t.dies_dry_days as f32 * (0.6 + 0.3 * rng.unit_f32()),
            tired: rng.unit_f32() * t.rest_h as f32 * 0.5,
            carrying,
            last_birth,
            gut: [0.0; CARRIED.len()],
        });
    }
    a.came[s as usize] += count as u32;
    a.events.push(AnimalEvent::Arrived {
        species: s,
        count,
        cell: h.cell(x, y) as u32,
    });
}

/// One step from cell `i` down a steps field.
fn downhill(g: Grid, field: &[u16], i: usize) -> Option<usize> {
    g.around(i)
        .filter(|&(j, _)| field[j] < field[i])
        .min_by_key(|&(j, _)| (field[j], j))
        .map(|(j, _)| j)
}

/// Move a group up to `metres` toward `goal` over ground its kind can cross (straight for
/// birds). Returns whether it got there.
fn go_toward(h: &Hour, g: &mut Group, goal: (f32, f32), metres: f32) -> bool {
    let (dx, dy) = (goal.0 - g.x, goal.1 - g.y);
    let d = (dx * dx + dy * dy).sqrt();
    if g.species.flies() && d <= metres {
        g.x = goal.0;
        g.y = goal.1;
        return true;
    }
    if g.species.flies() {
        let f = metres / d.max(1e-3);
        g.x += dx * f;
        g.y += dy * f;
        return false;
    }
    // Cell by cell, each step to the walkable neighbour nearest the goal.
    let grid = Grid { n: h.n };
    let goal_c = h.cell(goal.0, goal.1);
    let (gx, gy) = ((goal_c % h.n) as i64, (goal_c / h.n) as i64);
    let dist = |j: usize| {
        let (x, y) = ((j % h.n) as i64, (j / h.n) as i64);
        (x - gx).pow(2) + (y - gy).pow(2)
    };
    let mut i = h.cell(g.x, g.y);
    let steps = (metres / h.cell_m) as u32;
    for _ in 0..steps {
        if i == goal_c {
            break;
        }
        let next = grid
            .around(i)
            .filter(|&(j, _)| walkable(h.land, g.species, j, h.month) && dist(j) < dist(i))
            .min_by_key(|&(j, _)| (dist(j), j))
            .map(|(j, _)| j);
        match next {
            Some(j) => {
                i = j;
                g.trail.push(h.centre(j));
            }
            None => break,
        }
    }
    // Walkers go cell by cell, never hopping over ground they cannot cross.
    if i == goal_c {
        g.x = goal.0;
        g.y = goal.1;
        return true;
    }
    let (cx, cy) = h.centre(i);
    g.x = cx;
    g.y = cy;
    false
}

/// Move a group up to `metres` down a steps field. Returns whether it reached the bottom.
fn go_down(h: &Hour, g: &mut Group, field: &[u16], metres: f32) -> bool {
    let grid = Grid { n: h.n };
    let mut i = h.cell(g.x, g.y);
    for _ in 0..(metres / h.cell_m) as u32 {
        if field[i] == 0 {
            break;
        }
        match downhill(grid, field, i) {
            Some(j) => {
                i = j;
                g.trail.push(h.centre(j));
            }
            None => break,
        }
    }
    let (cx, cy) = h.centre(i);
    g.x = cx;
    g.y = cy;
    field[i] == 0
}

/// A member's own spot around its group's middle: the same offset for the same animal, spread
/// wider for bigger groups and bodies, closer at rest and on the move.
fn spot(h: &Hour, g: &Group, a: &Animal, members: usize, hour: u32) -> (f32, f32) {
    let t = a.traits();
    let mut r = ((members as f32 * t.kg as f32 / 100.0).sqrt() * h.cell_m).clamp(2.0, 60.0);
    r *= match g.doing {
        Doing::Resting | Doing::Eating | Doing::Drinking => 0.5,
        Doing::Walking | Doing::Leaving | Doing::Fleeing | Doing::Chasing => 0.7,
        _ => 1.0,
    };
    let mut z = a.id.wrapping_mul(0x9E37_79B9) ^ (hour / 3).wrapping_mul(0x85eb_ca6b);
    let mut next = || {
        z ^= z >> 15;
        z = z.wrapping_mul(0x2c1b_3c6d);
        z ^= z >> 12;
        (z & 0xffff) as f32 / 65535.0 * 2.0 - 1.0
    };
    let (ox, oy) = (next() * r, next() * r);
    let side = h.side_m() - 0.1;
    let (x, y) = ((g.x + ox).clamp(0.0, side), (g.y + oy).clamp(0.0, side));
    let i = h.cell(x, y);
    let fits = if t.aquatic {
        // A kind of the water keeps its place in the water.
        h.land.water.level[i][h.month] >= fields::FISH_DEPTH_CM
    } else {
        walkable(h.land, a.species, i, h.month)
    };
    if a.species.flies() || fits {
        (x, y)
    } else {
        (g.x, g.y)
    }
}

/// Seconds in a tick.
const HOUR_S: f32 = 3600.0;
/// Farthest a member looks for a way round what blocks it, cells.
const DETOUR_CELLS: usize = 24;

/// A way round on foot from `from` to `to` for kind `s`, cell by cell (no corners cut), within
/// a few dozen cells: the centres of the cells to walk through, `to` last.
fn detour(h: &Hour, s: Species, from: (f32, f32), to: (f32, f32)) -> Option<Vec<(f32, f32)>> {
    let (a, b) = (h.cell(from.0, from.1), h.cell(to.0, to.1));
    if a == b {
        return Some(vec![to]);
    }
    let n = h.n;
    let (ax, ay) = ((a % n) as i64, (a / n) as i64);
    let near = |i: usize| {
        let (x, y) = ((i % n) as i64, (i / n) as i64);
        (x - ax).unsigned_abs() as usize <= DETOUR_CELLS
            && (y - ay).unsigned_abs() as usize <= DETOUR_CELLS
    };
    if !near(b) || !walkable(h.land, s, b, h.month) {
        return None;
    }
    let mut came: std::collections::BTreeMap<usize, usize> = Default::default();
    came.insert(a, a);
    let mut q = VecDeque::from([a]);
    while let Some(i) = q.pop_front() {
        if i == b {
            let mut way = vec![to];
            let mut c = came[&b];
            while c != a {
                way.push(h.centre(c));
                c = came[&c];
            }
            way.reverse();
            return Some(way);
        }
        let (x, y) = (i % n, i / n);
        let next = [
            (x > 0).then(|| i - 1),
            (x + 1 < n).then(|| i + 1),
            (y > 0).then(|| i - n),
            (y + 1 < n).then(|| i + n),
        ];
        for j in next.into_iter().flatten() {
            if near(j) && !came.contains_key(&j) && walkable(h.land, s, j, h.month) {
                came.insert(j, i);
                q.push_back(j);
            }
        }
    }
    None
}

/// A member's hour on its own legs: its body walks (or runs) the way its group's middle went,
/// kept to its own place in the group, and stops at its spot. Nothing moves faster, turns
/// tighter or costs less than its body allows, and it never steps onto ground its kind cannot
/// stand on. Birds still go straight to their spot. Returns what the moving cost.
fn walk(h: &Hour, g: &Group, a: &mut Animal, members: usize) -> Effort {
    let goal = spot(h, g, a, members, h.hour);
    if a.species.flies() {
        a.x = goal.0;
        a.y = goal.1;
        return Effort::default();
    }
    let l = Locomotion::sized(a.species, a.mass_share());
    let ok = |x: f32, y: f32| walkable(h.land, a.species, h.cell(x, y), h.month);
    // The ground under its feet: height, and water standing on it.
    let ground = |x: f32, y: f32| ground_at(h.land, &h.weather.snow, h.month, h.cell(x, y));
    let side = h.side_m() - 0.1;
    // Whether the straight way from one point to another stays on ground it can stand on.
    let clear = |from: (f32, f32), to: (f32, f32)| {
        if to.0 < 0.0 || to.1 < 0.0 || to.0 > side || to.1 > side {
            return false;
        }
        let d = ((to.0 - from.0).powi(2) + (to.1 - from.1).powi(2)).sqrt();
        let n = (d / (h.cell_m * 0.5)).ceil().max(1.0) as u32;
        (1..=n).all(|k| {
            let f = k as f32 / n as f32;
            ok(from.0 + (to.0 - from.0) * f, from.1 + (to.1 - from.1) * f)
        })
    };
    // At rest near its place, it stays put.
    let (dx, dy) = (goal.0 - a.x, goal.1 - a.y);
    let settled = matches!(g.doing, Doing::Resting | Doing::Eating)
        && (dx * dx + dy * dy).sqrt() < h.cell_m * 4.0;
    // The middle's way, shifted to its own side of the group where it can stand there.
    let off = (goal.0 - g.x, goal.1 - g.y);
    let mut way: Vec<(f32, f32)> = Vec::with_capacity(g.trail.len() + 1);
    let mut last_dir = (0.0f32, 0.0f32);
    let mut prev = (a.x, a.y);
    if !settled {
        for &(x, y) in &g.trail {
            let p = ((x + off.0).clamp(0.0, side), (y + off.1).clamp(0.0, side));
            let p = if ok(p.0, p.1) { p } else { (x, y) };
            // Straight runs of cells are one leg.
            let d = (p.0 - prev.0, p.1 - prev.1);
            if let Some(n) = way.last_mut()
                && (d.0 * last_dir.1 - d.1 * last_dir.0).abs() < 1e-3
                && d.0 * last_dir.0 + d.1 * last_dir.1 > 0.0
            {
                *n = p;
            } else {
                way.push(p);
            }
            last_dir = d;
            prev = p;
        }
        way.push(goal);
    }
    let length = {
        let mut at = (a.x, a.y);
        let mut sum = 0.0;
        for &p in &way {
            sum += ((p.0 - at.0).powi(2) + (p.1 - at.1).powi(2)).sqrt();
            at = p;
        }
        sum
    };
    let walk_ms = a.traits().walk_kmh as f32 / 3.6;
    // How fast it means to go: flat out from danger or after prey; its own walking pace to get
    // somewhere; slowly through the hour while it feeds.
    let pace = match g.doing {
        Doing::Fleeing | Doing::Chasing => l.top(),
        Doing::Walking
        | Doing::Leaving
        | Doing::Drinking
        | Doing::Hunting
        | Doing::Stalking
        | Doing::Eating => walk_ms.max(length / HOUR_S),
        Doing::Feeding | Doing::Resting | Doing::Flying => length / HOUR_S,
    }
    .min(l.top());
    let mut b = Body {
        x: a.x,
        y: a.y,
        dir: a.dir,
        speed: a.speed,
        spent_m: a.spent_m,
    };
    let mut e = Effort::default();
    let mut t = 0.0;
    let mut k = 0;
    let mut left = length;
    let mut detours = 4u32;
    while t < HOUR_S {
        // Pass the turns it has reached.
        while k < way.len() {
            let d = ((way[k].0 - b.x).powi(2) + (way[k].1 - b.y).powi(2)).sqrt();
            if d > (b.speed * 0.5).max(0.5) {
                break;
            }
            left = (left - d).max(0.0);
            k += 1;
        }
        let Some(&to) = way.get(k) else {
            // At its spot: it pulls up and stands.
            let before = (b.x, b.y);
            e.add(b.act(&l, &Intent::stand(), HOUR_S - t, &ground));
            if !clear(before, (b.x, b.y)) {
                (b.x, b.y, b.speed) = (before.0, before.1, 0.0);
            }
            break;
        };
        let (dx, dy) = (to.0 - b.x, to.1 - b.y);
        let d = (dx * dx + dy * dy).sqrt();
        // Slow in time to stop at its spot.
        let v = pace.min((2.0 * l.brake * left.max(d)).sqrt()).max(0.2);
        let dt = (d / v).clamp(1.0, 60.0).min(HOUR_S - t);
        let before = (b.x, b.y);
        let step = b.act(&l, &l.toward((dx, dy), v), dt, &ground);
        e.add(step);
        t += dt;
        if !clear(before, (b.x, b.y)) {
            // It will not step there: it stops, and finds a way round on foot, or else makes
            // for the next turn.
            b.x = before.0;
            b.y = before.1;
            b.speed = 0.0;
            match detours
                .checked_sub(1)
                .and_then(|_| detour(h, a.species, before, to))
            {
                Some(round) if round.len() > 1 => {
                    detours -= 1;
                    way.splice(k..k, round[..round.len() - 1].iter().copied());
                }
                _ => {
                    left = (left - d).max(0.0);
                    k += 1;
                }
            }
        }
    }
    a.x = b.x;
    a.y = b.y;
    a.dir = b.dir;
    a.speed = b.speed;
    a.spent_m = b.spent_m;
    e
}

/// Seed swallowed with fruit goes into the gut.
fn swallow(a: &mut Animal, fruit: [f32; CARRIED.len()]) {
    for (g, f) in a.gut.iter_mut().zip(fruit) {
        *g += f;
    }
}

/// Ground an animal of `kg` presses per metre it walks, m²: four feet a stride. A foot of a
/// 450 kg cow presses about 0.01 m², scaled by mass to the three-quarter power; a stride is
/// about 1.2 m for her, scaled by mass to the quarter power (legs grow slower than the body).
fn hoofprints_m2(kg: f64) -> f64 {
    let s = kg / 450.0;
    let foot = 0.01 * s.sqrt() * s.sqrt().sqrt();
    let stride = 1.2 * s.sqrt().sqrt();
    4.0 * foot / stride
}

/// Metres an animal shifts about in an hour even when it does not travel: turning, stepping
/// between bites.
const SHUFFLE_M: f64 = 50.0;

/// Hours food takes through an elephant's gut (Campos-Arceiz et al. 2008 measured about 33 in
/// Asian elephants); smaller animals pass it faster, by mass to the quarter power.
const ELEPHANT_GUT_H: f64 = 33.0;

/// An hour of the seed in an animal's gut: the share that comes out in its dung where it
/// stands.
fn pass_seed(a: &mut Animal, p: &mut Plants, i: usize) {
    if a.gut.iter().all(|&g| g <= 0.0) {
        return;
    }
    let hours = ELEPHANT_GUT_H * (a.mass() / 3000.0).sqrt().sqrt();
    let out = (1.0 / hours.max(1.0)) as f32;
    for (c, g) in a.gut.iter_mut().enumerate() {
        let d = *g * out;
        *g -= d;
        p.dropped[c][i] += d * p.seed_lives;
    }
}

/// An animal eats plants for an hour where it stands: grass cropped, leaves stripped and shoots
/// browsed back, small things found in cover. Returns days of food gained.
fn graze(
    h: &Hour,
    p: &mut Plants,
    f: &mut Fields,
    a: &mut Animal,
    efficiency: f32,
    touched: &mut Vec<usize>,
) -> f32 {
    let i = h.cell(a.x, a.y);
    let snow = h.weather.snow.get(i).map_or(0.0, |&mm| snow_depth_m(mm));
    feed(p, f, a, i, h.cell_m, 1.0, efficiency, snow, touched)
}

/// An animal feeds on cell `i` for `hours` (a share of an hour is fine) at `efficiency`
/// (0..1: the share of the time its head is down). Returns the food it got, days of its needs.
/// The one rule for how much a plant-eater, forager, fisher or filterer gets from a cell; the
/// hourly step and the brain arena both use it.
#[allow(clippy::too_many_arguments)]
pub fn feed(
    p: &mut Plants,
    f: &mut Fields,
    a: &mut Animal,
    i: usize,
    cell_m: f32,
    hours: f32,
    efficiency: f32,
    snow_m: f32,
    touched: &mut Vec<usize>,
) -> f32 {
    let t = a.traits();
    let room = (t.store_days as f32 - a.energy).max(0.0);
    // At most a day and a half of food over its waking hours.
    let cap = 1.5 / (24.0 - t.rest_h as f32).max(4.0) * hours;
    let want_days = room.min(cap) * efficiency;
    if want_days <= 0.0 {
        return 0.0;
    }
    let daily = a.daily_kg();
    let area = (cell_m * cell_m) as f64;
    let plant = plant_share(t);
    let mut gained = 0.0f64;
    let all = (plant + t.forage + t.fish + t.algae).max(1e-6);
    let want_plant_kg = want_days as f64 * daily * plant / all;
    if want_plant_kg > 0.0 {
        // Snow hides the grass: what it cannot dig out it seeks in the shrubs and trees.
        let open = (1.0 - snow_m as f64 / SNOW_HIDES_GRASS_M).clamp(0.0, 1.0);
        let b = browse_share(t, p, i);
        let b = b + (1.0 - b) * (1.0 - open);
        // Grass.
        let all_grass = p.food(i, Mouth::Graze, 0.0).kg_m2 * area;
        let stand = all_grass * open;
        if stand > 0.0 && b < 1.0 {
            let take = (want_plant_kg * (1.0 - b)).min(stand * MOST_TAKEN);
            let quality = grass_quality(t, p, i);
            swallow(a, p.eat(i, Mouth::Graze, 0.0, take / all_grass));
            gained += take * quality;
        }
        // Leaves.
        let leaves = p.food(i, Mouth::Browse, reach(t)).kg_m2 * area;
        if leaves > 0.0 && b > 0.0 {
            let take = (want_plant_kg * b).min(leaves * MOST_TAKEN);
            swallow(a, p.eat(i, Mouth::Browse, reach(t), take / leaves));
            gained += take * 0.9;
        }
        touched.push(i);
    }
    // Insects, seeds, roots, mice: found in cover, not counted against the plants.
    // Termites dug out of their mounds count with them.
    if t.forage > 0.0 {
        let want = want_days as f64 * daily * t.forage / all;
        gained += want * (cover_to_search(p, i) + 0.5 * f.termites[i] as f64).min(1.0);
    }
    // Fish come out of the water's own stock; flamingos filter only the bloom of salt water,
    // not the thin green of fresh.
    let fish = f.fish_at(i);
    let bloom = fields::bloom(f.algae[i]);
    if t.fish > 0.0 && fish > 0.0 {
        let want = want_days as f64 * daily * t.fish / all;
        let take = want.min(fish as f64 * area * MOST_TAKEN);
        f.take_fish(i, (take / area) as f32);
        gained += take;
    }
    if t.algae > 0.0 && bloom > 0.0 {
        let want = want_days as f64 * daily * t.algae / all;
        let take = want.min(bloom as f64 * area * MOST_TAKEN);
        f.algae[i] -= (take / area) as f32;
        gained += take;
    }
    (gained / daily) as f32
}

/// Water a bite of green food gives, days.
pub fn water_from(t: &Traits, p: &Plants, i: usize, food_days: f32) -> f32 {
    let green = 1.0 - p.dry[i] as f32 / 255.0;
    let b = t.browse.0 as f32;
    // Leaves hold water longer than grass.
    let wet = (1.0 - b) * green + b * (0.4 + 0.5 * green);
    food_days * t.water_from_food as f32 * wet
}

/// How strong a group is at a carcass: what it can hold it against.
fn strength(s: Species, members: usize, kg: f64) -> f64 {
    let fight = match s {
        Species::Lion => 2.0,
        Species::Hyena => 1.5,
        Species::WildDog => 1.2,
        Species::Leopard => 1.0,
        Species::Baboon => 0.8,
        Species::Cheetah => 0.6,
        Species::Jackal => 0.5,
        Species::Vulture => 0.1,
        _ => 0.0,
    };
    members as f64 * kg * fight
}

/// Whether hunter `h` is a danger to animals of kind `s` weighing `kg`.
fn danger(h: Species, s: Species, kg: f64) -> bool {
    if h == s || !h.is_hunter() {
        return false;
    }
    let ht = h.traits();
    // Prey in its range, or a smaller hunter it kills as a rival.
    (kg <= ht.prey_kg.1 * 1.2 && kg >= ht.prey_kg.0 * 0.3)
        || (s.is_hunter() && ht.kg > s.traits().kg * 1.2)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn live(
    tick: Res<Tick>,
    calendar: Res<Calendar>,
    land: Res<Land>,
    weather: Res<Weather>,
    bias: Res<AnimalBias>,
    mut stream: ResMut<Stream<AnimalsStream>>,
    mut animals: ResMut<Animals>,
    mut plants: ResMut<Plants>,
    mut fuel: ResMut<Fuel>,
) {
    let per_day = calendar.ticks_per_day.max(1);
    let hours = (24 / per_day).max(1);
    let first_hour = (tick.0 % per_day as u64) as u32 * hours;
    let rng = &mut stream.rng;
    let a = &mut *animals;
    let p = &mut *plants;
    refresh(a, &land, p, weather.month);
    let n = land.size();
    let m = weather.month as usize % 12;
    let cells = n * n;
    let wet_month = {
        let mean: f64 = (0..12)
            .map(|mm| land.climate.month_rain(cells / 2, mm) as f64)
            .sum::<f64>()
            / 12.0;
        land.climate.month_rain(cells / 2, m) as f64 > mean
    };
    let mut touched = Vec::new();
    for hour in first_hour..first_hour + hours {
        let h = Hour {
            land: &land,
            weather: &weather,
            hour,
            month: m,
            day: weather.day,
            wet_month,
            n,
            cell_m: land.config.cell_m as f32,
        };
        if hour == 0 {
            a.yesterday_events = std::mem::take(&mut a.events);
            a.yesterday_spots = std::mem::take(&mut a.spots);
            a.yesterday_carcass_spots = std::mem::take(&mut a.carcass_spots);
            touched.extend(fields::day(&mut a.fields, &land, &weather, p, m, rng));
            water_regional(a, &h);
            arrivals(a, &h, p, bias.arrivals, rng);
            daily(a, &h, rng);
        }
        vultures(a, &h, p, rng);
        step(a, &h, p, rng, &mut touched);
        record(a, &h);
    }
    touched.sort_unstable();
    touched.dedup();
    for i in touched {
        fuel.0[i] = p.fuel(i);
    }
}

/// Groups walking in today.
fn arrivals(a: &mut Animals, h: &Hour, p: &Plants, bias: i32, rng: &mut Rng) {
    let has_water = a.to_water.contains(&0);
    let has_pool = a.to_pool.contains(&0);
    for s in ALL_SPECIES {
        if s.soars() {
            continue;
        }
        let odds = arrival_odds(a, s, h.wet_month, has_water, has_pool, bias);
        if odds == 0 || rng.below(1_000_000) >= odds {
            continue;
        }
        let t = s.traits();
        let count = t.group.0 + rng.below((t.group.1 - t.group.0 + 1) as u32) as u16;
        if s.flies() {
            // Water birds fly in over the edge nearest the water richest in their food.
            let Some(goal) = richest_water(&a.fields, h, t) else {
                continue;
            };
            let (x, y) = h.centre(goal);
            let side = h.side_m();
            let (ex, ey) = [(0.0, y), (side - 0.1, y), (x, 0.0), (x, side - 0.1)]
                .into_iter()
                .min_by(|a, b| {
                    let da = (a.0 - x).abs() + (a.1 - y).abs();
                    let db = (b.0 - x).abs() + (b.1 - y).abs();
                    da.total_cmp(&db)
                })
                .unwrap();
            arrive(a, h, s, ex, ey, count, rng);
            a.groups.last_mut().unwrap().goal = Some((x, y));
            continue;
        }
        let Some(cell) = entry(h, p, &a.fields, s, rng) else {
            continue;
        };
        let (x, y) = h.centre(cell);
        arrive(a, h, s, x, y, count, rng);
    }
}

/// The water cell holding the most of what a water bird eats, if any holds enough.
fn richest_water(f: &Fields, h: &Hour, t: &Traits) -> Option<usize> {
    let mut best: Option<(f32, usize)> = None;
    for i in 0..h.n * h.n {
        let v = fields::bloom(f.algae[i]) * t.algae as f32 + f.fish_at(i) * t.fish as f32;
        if v > 0.0 && best.is_none_or(|(b, _)| v > b) {
            best = Some((v, i));
        }
    }
    best.filter(|&(v, _)| v as f64 >= ALGAE_RICH * 0.1)
        .map(|(_, i)| i)
}

/// Once a day: ageing, carrying, births, death of age.
fn daily(a: &mut Animals, h: &Hour, rng: &mut Rng) {
    let mut born = Vec::new();
    let mut dead = Vec::new();
    for (k, an) in a.list.iter_mut().enumerate() {
        let t = an.species.traits();
        an.age_days += 1;
        // Old age: from three quarters of its span the odds climb to one in a hundred a day at
        // its full span, and keep climbing.
        let life = t.lifespan_years * 365.0;
        let late = (an.age_days as f64 / life - 0.75) / 0.25;
        if late > 0.0 && rng.below(1_000_000) < (late * late * 10_000.0).min(1e6) as u32 {
            dead.push((k, Cause::OldAge));
            continue;
        }
        if an.carrying > 0 {
            an.carrying += 1;
            if an.carrying as f64 >= t.gestation_days {
                an.carrying = 0;
                an.last_birth = h.day;
                let litter = t.litter.0 + rng.below((t.litter.1 - t.litter.0 + 1) as u32) as u16;
                // A mother in poor condition loses some of her young at birth.
                let keep = if an.condition() < 0.3 {
                    litter.div_ceil(2)
                } else {
                    litter
                };
                born.push((an.id, an.species, an.group, an.x, an.y, keep));
            }
            continue;
        }
        // Ready again once the last young are weaned and the next would come no sooner than
        // her kind's spacing of births.
        let since = h.day.saturating_sub(an.last_birth) as f64;
        let weaned = an.last_birth == u32::MAX
            || (since >= t.weaning_days && since + t.gestation_days >= t.interbirth_years * 365.0);
        let season = match t.breeds {
            Breeds::AnyTime => true,
            Breeds::Rains => h.wet_month,
            Breeds::Months(a, b) => {
                let m = if h.land.config.latitude < 0 {
                    (h.month + 6) % 12
                } else {
                    h.month
                } as u8;
                (a..=b).contains(&m)
            }
            Breeds::Elsewhere => false,
        };
        if an.sex == Sex::Female
            && an.grown()
            && weaned
            && season
            && an.condition() > 0.5
            && rng.below(30) == 0
        {
            an.carrying = 1;
        }
    }
    for (k, cause) in dead.into_iter().rev() {
        kill(a, h, k, cause);
    }
    for (mother, s, group, x, y, count) in born {
        let t = s.traits();
        for _ in 0..count {
            let id = a.next_animal;
            a.next_animal += 1;
            let sex = if rng.below(2) == 0 {
                Sex::Female
            } else {
                Sex::Male
            };
            a.list.push(Animal {
                id,
                species: s,
                sex,
                age_days: 0,
                group,
                mother,
                x,
                y,
                dir: (1.0, 0.0),
                speed: 0.0,
                spent_m: 0.0,
                energy: t.store_days as f32 * 0.5,
                water: t.dies_dry_days as f32,
                tired: 0.0,
                carrying: 0,
                last_birth: u32::MAX,
                gut: [0.0; CARRIED.len()],
            });
        }
        a.born[s as usize] += count as u32;
        a.events.push(AnimalEvent::Born {
            species: s,
            count,
            cell: h.cell(x, y) as u32,
        });
    }
}

/// Animal at `k` dies of `cause`: a carcass where it fell, and its young lose their mother.
fn kill(a: &mut Animals, h: &Hour, k: usize, cause: Cause) -> u32 {
    let an = a.list.remove(k);
    a.died[an.species as usize] += 1;
    a.events.push(AnimalEvent::Died {
        species: an.species,
        cause,
        age_days: an.age_days,
        cell: h.cell(an.x, an.y) as u32,
    });
    for o in a.list.iter_mut() {
        if o.mother == an.id {
            o.mother = u32::MAX;
        }
    }
    let kg = an.mass() as f32;
    let id = a.next_carcass;
    a.next_carcass += 1;
    // Fire burns the meat off.
    let meat = if cause == Cause::Fire { 0.2 } else { 1.0 } * kg * MEAT_SHARE;
    a.carcasses.push(Carcass {
        id,
        species: an.species,
        x: an.x,
        y: an.y,
        meat_kg: meat,
        bone_kg: kg * BONE_SHARE,
        first_kg: meat,
        hours: 0,
        cached: false,
    });
    id
}

/// Vultures soaring on the day's warm air spot carcasses from far up and drop in from beyond
/// the edge; at evening they go back to roost.
fn vultures(a: &mut Animals, h: &Hour, p: &Plants, rng: &mut Rng) {
    if !(8..=16).contains(&h.hour) {
        return;
    }
    let ids: Vec<(u32, f32, f32, f32)> = a
        .carcasses
        .iter()
        .filter(|c| !c.cached && c.meat_kg > 2.0 && c.hours <= Species::Vulture.traits().carrion_h)
        .map(|c| (c.id, c.x, c.y, c.meat_kg))
        .collect();
    for (id, x, y, meat) in ids {
        if a.groups
            .iter()
            .any(|g| g.species == Species::Vulture && g.target == Target::Carcass(id))
        {
            continue;
        }
        // Thick crowns over it hide it from the sky.
        let i = h.cell(x, y);
        let crowns = p.layer(Layer::Canopy, i) as f32 / FULL as f32;
        if crowns > 0.6 || rng.below(1000) >= ((1.0 - crowns) * 400.0) as u32 {
            continue;
        }
        let t = Species::Vulture.traits();
        let count = ((meat / 4.0) as u16 + t.group.0).min(t.group.1);
        // In over the nearest edge.
        let side = h.side_m();
        let (ex, ey) = [(0.0, y), (side - 0.1, y), (x, 0.0), (x, side - 0.1)]
            .into_iter()
            .min_by(|a, b| {
                let da = (a.0 - x).abs() + (a.1 - y).abs();
                let db = (b.0 - x).abs() + (b.1 - y).abs();
                da.total_cmp(&db)
            })
            .unwrap();
        arrive(a, h, Species::Vulture, ex, ey, count, rng);
        let g = a.groups.last_mut().unwrap();
        g.target = Target::Carcass(id);
        g.stay_hours = 24;
    }
}

/// What a group's members want, averaged; and the worst-off among them.
struct Needs {
    hunger: f32,
    thirst: f32,
    sleepy: f32,
    worst_thirst: f32,
    lightest_kg: f64,
    kg: f64,
}

fn needs(list: &[Animal], members: &[usize]) -> Needs {
    let k = members.len().max(1) as f32;
    let mut n = Needs {
        hunger: 0.0,
        thirst: 0.0,
        sleepy: 0.0,
        worst_thirst: 0.0,
        lightest_kg: f64::MAX,
        kg: 0.0,
    };
    for &i in members {
        let a = &list[i];
        // Sucklings live on their mothers.
        if !a.suckling() {
            n.hunger += a.hunger();
            n.thirst += a.thirst();
            n.worst_thirst = n.worst_thirst.max(a.thirst());
        }
        n.sleepy += a.sleepy();
        n.lightest_kg = n.lightest_kg.min(a.mass());
        n.kg += a.mass();
    }
    n.hunger /= k;
    n.thirst /= k;
    n.sleepy /= k;
    n
}

/// One hour for every group and animal.
fn step(a: &mut Animals, h: &Hour, p: &mut Plants, rng: &mut Rng, touched: &mut Vec<usize>) {
    // Members of each group, by index into the list.
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); a.groups.len()];
    for (k, an) in a.list.iter().enumerate() {
        if let Ok(g) = a.groups.binary_search_by_key(&an.group, |g| g.id) {
            members[g].push(k);
        }
    }
    let temp = temp_at(h.weather, h.hour);
    let mut deaths: Vec<(u32, Cause)> = Vec::new();
    // Prey killed this hour, and the group that killed it.
    let mut kills: Vec<(u32, u32)> = Vec::new();
    let mut gone: Vec<usize> = Vec::new();
    for gi in 0..a.groups.len() {
        if members[gi].is_empty() {
            gone.push(gi);
            continue;
        }
        let s = a.groups[gi].species;
        let t = s.traits();
        a.groups[gi].hours += 1;
        // Kinds with brains choose for themselves ([`minds`]).
        if a.minds.drives(s) {
            continue;
        }
        a.groups[gi].trail.clear();
        a.groups[gi].fear *= 0.6;
        let need = needs(&a.list, &members[gi]);
        let (gx, gy) = (a.groups[gi].x, a.groups[gi].y);
        let here = h.cell(gx, gy);
        // Look, sniff, listen, from the group's middle with all its eyes.
        let percepts = {
            let lead = &a.list[members[gi][0]];
            let senses = Senses {
                land: h.land,
                plants: p,
                weather: h.weather,
                animals: a,
                hour: h.hour,
            };
            let eye = senses::profile_m(s, lead.mass_share(), Doing::Walking) * 1.15;
            let eye = if s.flies() { 300.0 } else { eye };
            senses.from(
                s,
                gx,
                gy,
                eye,
                members[gi].len() as u32,
                Some(a.groups[gi].id),
            )
        };
        let active = t.active.at(h.hour);
        let walk_m = t.walk_kmh as f32 * 1000.0;
        let run_m = (t.run_kmh as f32 / 3.6 * t.run_s as f32).min(1500.0) + walk_m * 0.3;

        // Danger: a hunter that could take one of us, moving, or too close.
        let threat = percepts
            .iter()
            .filter(|q| {
                matches!(q.thing, Thing::Animal(_)) && danger(q.species, s, need.lightest_kg)
            })
            .filter(|q| {
                let busy = a
                    .animal(match q.thing {
                        Thing::Animal(id) => id,
                        _ => 0,
                    })
                    .map(|o| a.doing_of(o));
                let hunting = matches!(
                    busy,
                    Some(Doing::Hunting | Doing::Stalking | Doing::Chasing)
                );
                let near = t.flight_m as f32 * if hunting { 1.5 } else { 0.5 };
                q.dist_m < near
            })
            .min_by(|x, y| x.dist_m.total_cmp(&y.dist_m))
            .copied();
        // Strong enough together to stand: a grown buffalo herd, elephants, hippos.
        let stands = t.defence >= 0.9 || (t.defence >= 0.5 && members[gi].len() >= 6);
        let fire = (0..9).any(|k| {
            let (dx, dy) = ((k % 3) as f32 - 1.0, (k / 3) as f32 - 1.0);
            let i = h.cell(gx + dx * FIRE_M, gy + dy * FIRE_M);
            h.weather.burn[i] == 255
        });

        // A crocodile takes carrion only close by and where its water reaches it: it does not
        // cross land to a body.
        let in_reach = |c: &Carcass| {
            !t.aquatic
                || (at_water(h, h.cell(c.x, c.y))
                    && (c.x - gx).abs() + (c.y - gy).abs() <= AQUATIC_CARRION_M)
        };
        let carcass = a_carcass_ok(&a.carcasses, &a.groups, &members, gi, &percepts, in_reach);
        let to_water = a.to_water[here];
        // Its members are at the land's edge: the group can go out over it.
        let at_edge = a.to_edge[here] <= 2
            || members[gi]
                .iter()
                .any(|&k| h.on_edge(h.cell(a.list[k].x, a.list[k].y)));
        let g = &mut a.groups[gi];
        let mut doing = if fire && !s.flies() {
            g.fear = 1.0;
            g.threat = (gx, gy);
            Doing::Fleeing
        } else if let Some(q) = threat.filter(|_| !stands) {
            g.fear = 1.0;
            g.threat = (q.x, q.y);
            Doing::Fleeing
        } else if g.doing == Doing::Leaving {
            Doing::Leaving
        } else {
            decide(g, t, &need, active, temp, to_water, carcass)
        };
        // Birds circle over the land until they find food or the day's warm air fails.
        if s.soars() && !matches!(doing, Doing::Eating | Doing::Leaving) {
            doing = if g.hours >= g.stay_hours || h.hour >= 17 {
                Doing::Leaving
            } else {
                Doing::Flying
            };
        }
        if g.doing != doing && !matches!(doing, Doing::Stalking | Doing::Chasing | Doing::Eating) {
            g.goal = None;
        }
        g.doing = doing;

        // Act.
        let mut left = false;
        let mut hunt: Option<u32> = None;
        match doing {
            Doing::Fleeing => {
                let (dx, dy) = (gx - g.threat.0, gy - g.threat.1);
                let d = (dx * dx + dy * dy).sqrt().max(1.0);
                let goal = (gx + dx / d * run_m, gy + dy / d * run_m);
                let side = h.side_m();
                let out = goal.0 < 0.0 || goal.1 < 0.0 || goal.0 >= side || goal.1 >= side;
                go_toward(
                    h,
                    g,
                    (goal.0.clamp(0.0, side - 0.1), goal.1.clamp(0.0, side - 0.1)),
                    run_m,
                );
                // Out over the edge only once its members are there too.
                if out && h.on_edge(h.cell(g.x, g.y)) && (s.flies() || at_edge) {
                    left = true;
                }
            }
            Doing::Leaving => {
                if s.flies() {
                    let side = h.side_m();
                    let to = if g.x < side / 2.0 {
                        (0.0, g.y)
                    } else {
                        (side - 0.1, g.y)
                    };
                    left = go_toward(h, g, to, walk_m);
                } else {
                    // Its members walk to the edge; it is gone once they are there.
                    left = (go_down(h, g, &a.to_edge, walk_m) && at_edge)
                        || a.to_edge[h.cell(g.x, g.y)] == u16::MAX;
                }
            }
            Doing::Drinking => {
                // Walk to water first.
                if a.to_water[here] > 1 {
                    go_down(h, g, &a.to_water, walk_m);
                    if a.to_water[h.cell(g.x, g.y)] > 1 {
                        g.doing = Doing::Walking;
                    }
                }
            }
            Doing::Resting => {
                // Hippos lie in deep water; roosting kinds climb to a roost; the rest seek
                // shade when it is hot.
                if t.pool_cm > 0 && a.to_pool[here] > 0 && a.to_pool[here] != u16::MAX {
                    go_down(h, g, &a.to_pool, walk_m);
                    g.doing = Doing::Walking;
                } else if t.roosts
                    && !active
                    && a.to_roost[here] > 0
                    && a.to_roost[here] != u16::MAX
                {
                    go_down(h, g, &a.to_roost, walk_m);
                    if a.to_roost[h.cell(g.x, g.y)] > 0 {
                        g.doing = Doing::Walking;
                    }
                } else if temp > t.heat_c as f32 && !t.aquatic {
                    // (Crocodiles cool off in the water they lie in.)
                    let goal = *g.goal.get_or_insert_with(|| shade(h, p, gx, gy, rng));
                    if !go_toward(h, g, goal, walk_m * 0.3) {
                        g.doing = Doing::Walking;
                    }
                }
            }
            Doing::Feeding if t.aquatic && a.to_pool[here] > 0 => {
                // Out of the water: back to it first.
                go_down(h, g, &a.to_pool, walk_m);
            }
            Doing::Feeding => {
                let at = g
                    .goal
                    .is_none_or(|(x, y)| (x - gx).abs() + (y - gy).abs() < h.cell_m);
                if at || g.hours.is_multiple_of(4) {
                    g.goal = Some(pasture(
                        h,
                        p,
                        &a.fields,
                        t,
                        gx,
                        gy,
                        &a.to_water,
                        g.fear,
                        g.threat,
                        rng,
                    ));
                }
                let mut drift = (walk_m * 0.04).max(h.cell_m * 2.0);
                // Water birds with nothing near fly to the richest water.
                if s.flies() {
                    let goal = g.goal.unwrap();
                    if food(t, p, &a.fields, h.cell(goal.0, goal.1)) < 0.05
                        && let Some(w) = richest_water(&a.fields, h, t)
                    {
                        g.goal = Some(h.centre(w));
                        drift = walk_m;
                    }
                }
                go_toward(h, g, g.goal.unwrap(), drift);
            }
            Doing::Hunting | Doing::Stalking | Doing::Chasing => {
                hunt = hunt_step(g, t, h, &percepts, &a.list, rng, walk_m, need.hunger);
            }
            Doing::Eating => {
                if let Target::Carcass(id) = g.target {
                    if let Some(c) = a.carcasses.iter_mut().find(|c| c.id == id) {
                        if t.aquatic {
                            // A crocodile drags what it eats into its water.
                            (c.x, c.y) = (gx, gy);
                        }
                        let (cx, cy) = (c.x, c.y);
                        if !go_toward(h, g, (cx, cy), walk_m.max(5000.0)) {
                            g.doing = Doing::Walking;
                        }
                    } else {
                        g.target = Target::None;
                        g.doing = Doing::Resting;
                    }
                }
            }
            Doing::Walking | Doing::Flying => {
                if let Some(goal) = g.goal {
                    go_toward(h, g, goal, walk_m);
                }
            }
        }
        if g.hours >= g.stay_hours.saturating_mul(3) {
            g.doing = Doing::Leaving;
        }
        if left {
            gone.push(gi);
        }
        if let Some(prey) = hunt
            && strike(a, h, p, gi, &members[gi], prey, rng, &mut deaths)
        {
            kills.push((prey, a.groups[gi].id));
        }
    }

    let cell_m2 = (h.cell_m * h.cell_m) as f64;
    // Each animal: walk, eat, drink, burn, tire. One struck down this hour stays where it fell,
    // so its carcass lies at the kill and not wherever its group walks on to.
    let doing: Vec<Doing> = a.groups.iter().map(|g| g.doing).collect();
    let fear: Vec<f32> = a.groups.iter().map(|g| g.fear).collect();
    // Food each animal's moving cost this hour on top of standing, days.
    let mut moved = vec![0.0f32; a.list.len()];
    for gi in 0..a.groups.len() {
        if a.minds.drives(a.groups[gi].species) {
            continue;
        }
        let g = a.groups[gi].clone();
        let count = members[gi].len();
        let mut middle = (0.0f32, 0.0f32, 0u32);
        for &k in &members[gi] {
            if deaths.iter().any(|&(id, _)| id == a.list[k].id) {
                continue;
            }
            let an = &mut a.list[k];
            let from = (an.x, an.y);
            let e = walk(h, &g, an, count);
            if !an.species.flies() {
                let l = Locomotion::sized(an.species, an.mass_share());
                moved[k] = (e.joules - l.stand_w_kg * l.kg * HOUR_S).max(0.0) / l.day_j;
                middle = (middle.0 + an.x, middle.1 + an.y, middle.2 + 1);
            }
            let t = an.traits();
            let i = h.cell(an.x, an.y);
            let d = doing[gi];
            match d {
                Doing::Feeding if !an.suckling() => {
                    let vigil = 0.3 / (count as f32).sqrt() + 0.3 * fear[gi];
                    let got = graze(h, p, &mut a.fields, an, 1.0 - vigil.min(0.8), touched);
                    an.energy += got;
                    an.water += water_from(t, p, i, got);
                }
                Doing::Drinking => an.water = t.dies_dry_days as f32,
                _ => {}
            }
            // Dung and urine where it stands: most of the nitrogen it eats goes back (Frank and
            // McNaughton 1992), where it feeds, rests and drinks.
            let n_eaten = t.plant_share() * PLANT_N + t.flesh() * MEAT_N;
            p.enrich(
                i,
                an.daily_kg() * n_eaten * EXCRETED * 1000.0 / 24.0 / cell_m2,
            );
            // And the seed of the fruit it ate a day or so ago.
            pass_seed(an, p, i);
            // Its hooves on the ground, over the way it walked this hour.
            if !an.species.flies() && !h.land.is_sea(i) {
                let (dx, dy) = (an.x - from.0, an.y - from.1);
                let walked = (dx * dx + dy * dy).sqrt() as f64;
                p.tread(i, walked.max(SHUFFLE_M) * hoofprints_m2(an.mass()), cell_m2);
            }
            // Hippos in their pool and anything standing in water keep wet.
            if t.pool_cm > 0 && h.land.water.level[i][h.month] >= t.pool_cm {
                an.water = t.dies_dry_days as f32;
            }
        }
        // The group is where its members are: their middle, or the member nearest it when the
        // middle falls on ground they cannot stand on or cannot walk out of (two sides of a pool,
        // a pocket among crags).
        if middle.2 > 0 && !gone.contains(&gi) {
            let n = middle.2 as f32;
            let (mut mx, mut my) = (middle.0 / n, middle.1 / n);
            let open = |x: f32, y: f32| {
                let i = h.cell(x, y);
                walkable(h.land, g.species, i, h.month) && a.to_edge[i] != u16::MAX
            };
            if !open(mx, my) {
                let near = members[gi]
                    .iter()
                    .map(|&k| (a.list[k].x, a.list[k].y))
                    .filter(|&(x, y)| open(x, y))
                    .min_by(|p, q| {
                        let d = |p: &(f32, f32)| (p.0 - mx).powi(2) + (p.1 - my).powi(2);
                        d(p).total_cmp(&d(q))
                    });
                (mx, my) = near.unwrap_or((g.x, g.y));
            }
            a.groups[gi].x = mx;
            a.groups[gi].y = my;
        }
    }
    // Eating at carcasses: the strongest group at each one eats; the rest wait or go.
    feast(a, &members);
    // Animals with brains live their hour (after `members` is done with: some walk off the
    // land).
    minds::hour(a, h, p, rng, touched, &mut deaths);

    let mut dead: Vec<(u32, Cause)> = deaths;
    for k in 0..a.list.len() {
        let gi = a
            .groups
            .binary_search_by_key(&a.list[k].group, |g| g.id)
            .unwrap_or(0);
        let d = doing.get(gi).copied().unwrap_or(Doing::Resting);
        let mother = a.list[k].mother;
        let mother_ok = mother != u32::MAX && a.animal(mother).is_some_and(|m| m.condition() > 0.2);
        // A brain-led animal paid for its hour as it lived it.
        let led = a.minds.drives(a.list[k].species);
        let an = &mut a.list[k];
        let t = an.traits();
        let effort: f32 = match d {
            Doing::Resting => 0.7,
            Doing::Fleeing | Doing::Chasing => 2.5,
            Doing::Walking | Doing::Leaving | Doing::Hunting => 1.2,
            Doing::Flying => 0.8,
            _ => 1.0,
        };
        let carrying = if an.carrying as f64 > t.gestation_days * 0.66 {
            1.15
        } else {
            1.0
        };
        let heat = heat_load(t, temp);
        if an.suckling() && mother_ok {
            // Milk: the mother pays for it.
            an.energy = an.energy.max(t.store_days as f32 * 0.5);
            an.water = t.dies_dry_days as f32;
        } else if !led {
            // Staying alive, warm and digesting is most of a day's energy; moving is the rest,
            // paid by the body for what it did (Karasov 1992: moving is typically under 15% of
            // a wild mammal's daily energy).
            let moving = if an.species.flies() {
                (effort - 1.0).max(0.0) / 24.0
            } else {
                moved.get(k).copied().unwrap_or(0.0)
            };
            an.energy -= (upkeep_days(d == Doing::Resting, 1.0) + moving) * carrying;
            an.water -= water_loss_days(effort, heat, 1.0);
        }
        if !led {
            an.tired = tire(t, an.tired, d == Doing::Resting, effort, 1.0);
        }
        let cell = h.cell(an.x, an.y);
        if h.weather.burn[cell] == 255 && !an.species.flies() {
            let odds = if an.grown() { 200 } else { 600 };
            if rng.below(1000) < odds {
                dead.push((an.id, Cause::Fire));
                continue;
            }
        }
        if an.energy <= 0.0 {
            dead.push((an.id, Cause::Starved));
        } else if an.water <= 0.0 {
            dead.push((an.id, Cause::Thirst));
        }
    }
    // Mothers pay for milk.
    for k in 0..a.list.len() {
        let mother = a.list[k].mother;
        if mother != u32::MAX
            && a.list[k].suckling()
            && let Ok(mi) = a.list.binary_search_by_key(&mother, |m| m.id)
        {
            let share = (a.list[k].mass() / a.list[mi].mass()) as f32;
            a.list[mi].energy -= share.min(0.5) * 1.5 / 24.0;
        }
    }
    dead.sort_by_key(|d| d.0);
    dead.dedup_by_key(|d| d.0);
    for (id, cause) in dead.into_iter().rev() {
        if let Ok(k) = a.list.binary_search_by_key(&id, |x| x.id) {
            let cid = kill(a, h, k, cause);
            // The killers turn to their kill; a leopard hauls its kill up a tree if one stands
            // near.
            if let Some(&(_, gid)) = kills.iter().find(|k| k.0 == id)
                && let Ok(gi) = a.groups.binary_search_by_key(&gid, |g| g.id)
            {
                let g = &mut a.groups[gi];
                g.target = Target::Carcass(cid);
                g.doing = Doing::Eating;
                if g.species == Species::Leopard {
                    let c = a.carcasses.last_mut().unwrap();
                    c.cached = a.to_roost.get(h.cell(c.x, c.y)).is_some_and(|&d| d <= 5);
                }
            }
        }
    }
    // Groups that went off the land take their members with them.
    gone.sort_unstable();
    gone.dedup();
    for gi in gone.into_iter().rev() {
        let g = a.groups.remove(gi);
        let before = a.list.len();
        a.list.retain(|x| x.group != g.id);
        let count = (before - a.list.len()) as u16;
        if count > 0 {
            a.went[g.species as usize] += count as u32;
            a.events.push(AnimalEvent::Left {
                species: g.species,
                count,
                cell: h.cell(g.x, g.y) as u32,
            });
        }
    }
    // Carcasses rot, and what rots goes into the ground under them; bones left lying give
    // theirs back as they crumble.
    let cell_m2 = (h.cell_m * h.cell_m) as f64;
    for c in a.carcasses.iter_mut() {
        c.hours += 1;
        let before = c.meat_kg;
        c.meat_kg -= c.meat_kg * ROT_PER_H * (1.0 + (temp - 20.0).max(0.0) / 10.0);
        if c.hours > 24 * 5 {
            c.meat_kg = 0.0;
        }
        let rotted = (before - c.meat_kg) as f64;
        p.enrich(h.cell(c.x, c.y), rotted * MEAT_N * 1000.0 / cell_m2);
        c.bone_kg -= c.bone_kg * 0.0005;
    }
    for c in &a.carcasses {
        if !(c.meat_kg > 0.5 || (c.bone_kg > 1.0 && c.hours < 24 * 30)) {
            p.enrich(
                h.cell(c.x, c.y),
                c.bone_kg as f64 * BONE_N * 1000.0 / cell_m2,
            );
        }
    }
    a.carcasses
        .retain(|c| c.meat_kg > 0.5 || (c.bone_kg > 1.0 && c.hours < 24 * 30));
}

/// Whether there is a carcass worth going for among what a group senses, and which.
fn a_carcass_ok(
    carcasses: &[Carcass],
    groups: &[Group],
    members: &[Vec<usize>],
    gi: usize,
    percepts: &[Percept],
    in_reach: impl Fn(&Carcass) -> bool,
) -> Option<u32> {
    let g = &groups[gi];
    let t = g.species.traits();
    if t.carrion_h == 0 && t.meat < 0.5 {
        return None;
    }
    // Still eating its own kill.
    if let Target::Carcass(id) = g.target
        && carcasses
            .iter()
            .any(|c| c.id == id && (c.meat_kg > 0.5 || (t.bone && c.bone_kg > 1.0)))
    {
        return Some(id);
    }
    if t.carrion_h == 0 {
        return None;
    }
    let mine = strength(g.species, members[gi].len(), t.kg);
    percepts
        .iter()
        .filter_map(|q| match q.thing {
            Thing::Carcass(id) => carcasses.iter().find(|c| c.id == id).map(|c| (q, c)),
            _ => None,
        })
        .filter(|(_, c)| {
            c.hours <= t.carrion_h
                && !c.cached
                && (c.meat_kg > 2.0 || (t.bone && c.bone_kg > 5.0))
                && in_reach(c)
        })
        .filter(|(_, c)| {
            // Not if something much stronger holds it.
            let held = groups
                .iter()
                .enumerate()
                .filter(|(_, o)| o.doing == Doing::Eating && o.target == Target::Carcass(c.id))
                .map(|(oi, o)| {
                    strength(
                        o.species,
                        members.get(oi).map_or(0, |v| v.len()),
                        o.species.traits().kg,
                    )
                })
                .fold(0.0, f64::max);
            held <= mine * 1.25
        })
        .min_by(|a, b| a.0.dist_m.total_cmp(&b.0.dist_m))
        .map(|(_, c)| c.id)
}

/// Pick what a group does this hour, from its members' needs.
#[allow(clippy::too_many_arguments)]
fn decide(
    g: &mut Group,
    t: &Traits,
    need: &Needs,
    active: bool,
    temp: f32,
    to_water: u16,
    carcass: Option<u32>,
) -> Doing {
    if g.hours >= g.stay_hours && active {
        return Doing::Leaving;
    }
    let heat = ((temp - t.heat_c as f32) / 5.0).clamp(0.0, 1.0);
    let off_hours = if active { 0.0 } else { 0.8 };
    // However tired, the urge to rest tops out: a hungry animal at food still eats.
    let mut best = (
        Doing::Resting,
        need.sleepy.min(1.0) + off_hours + heat * 0.8,
    );
    let consider = |best: &mut (Doing, f32), d: Doing, score: f32| {
        if score > best.1 {
            *best = (d, score);
        }
    };
    // Water: drinkers go when the group is dry; one badly dry member pulls them.
    if to_water != u16::MAX {
        consider(
            &mut best,
            Doing::Drinking,
            1.2 * need.thirst.max(need.worst_thirst * 0.8),
        );
    } else if need.worst_thirst > 0.6 {
        // No water here: go and find it elsewhere.
        return Doing::Leaving;
    }
    let plants = plant_share(t) + t.forage + t.fish + t.algae > 0.0;
    if plants {
        let when = if active { 1.0 } else { 0.5 };
        consider(
            &mut best,
            Doing::Feeding,
            need.hunger * when * (1.0 - 0.5 * heat),
        );
    }
    if let Some(id) = carcass {
        // Meat does not wait: what is not eaten now, others take or it rots.
        consider(&mut best, Doing::Eating, need.hunger * 1.4 + 0.6);
        if best.0 == Doing::Eating {
            g.target = Target::Carcass(id);
        }
    }
    if t.hunt != Hunt::None && t.flesh() >= 0.5 && active && need.hunger >= 0.4 {
        let keep = matches!(g.doing, Doing::Stalking | Doing::Chasing)
            && matches!(g.target, Target::Animal(_));
        consider(
            &mut best,
            if keep { g.doing } else { Doing::Hunting },
            need.hunger * 1.1,
        );
    }
    // Hippos keep to their pool by day.
    if t.pool_cm > 0 && !active {
        return Doing::Resting;
    }
    best.0
}

/// Where to feed next: the best of a few spots within a few hours' drift; drinkers keep near
/// water, a scared group keeps away from where the scare came from.
#[allow(clippy::too_many_arguments)]
fn pasture(
    h: &Hour,
    p: &Plants,
    f: &Fields,
    t: &Traits,
    x: f32,
    y: f32,
    to_water: &[u16],
    fear: f32,
    threat: (f32, f32),
    rng: &mut Rng,
) -> (f32, f32) {
    let i = h.cell(x, y);
    let r = ((t.walk_kmh * 1000.0 * 0.15) as f32 / h.cell_m).max(3.0) as i32;
    let score = |j: usize| {
        let mut v = food(t, p, f, j) as f32;
        if t.drink_days <= 2.0 && to_water[j] != u16::MAX {
            v -= to_water[j].min(1000) as f32 * h.cell_m / 20_000.0;
        }
        if fear > 0.1 {
            let (cx, cy) = h.centre(j);
            let d = ((cx - threat.0).powi(2) + (cy - threat.1).powi(2)).sqrt();
            v -= fear * (300.0 - d).max(0.0) / 300.0;
        }
        v
    };
    let mut best = (score(i), i);
    for _ in 0..12 {
        let dx = rng.range_i32(-r, r);
        let dy = rng.range_i32(-r, r);
        let (cx, cy) = ((i % h.n) as i32 + dx, (i / h.n) as i32 + dy);
        if cx < 0 || cy < 0 || cx >= h.n as i32 || cy >= h.n as i32 {
            continue;
        }
        let j = cy as usize * h.n + cx as usize;
        let ok = if t.brain == Brain::Bird {
            true
        } else if t.aquatic {
            h.land.water.level[j][h.month] >= fields::FISH_DEPTH_CM
        } else {
            walkable(h.land, Species::Zebra, j, h.month)
        };
        if !ok {
            continue;
        }
        let f = score(j);
        if f > best.0 {
            best = (f, j);
        }
    }
    h.centre(best.1)
}

/// The shadiest spot of a few within a short walk.
fn shade(h: &Hour, p: &Plants, x: f32, y: f32, rng: &mut Rng) -> (f32, f32) {
    let i = h.cell(x, y);
    let r = (100.0 / h.cell_m) as i32;
    let mut best = (p.layer(Layer::Canopy, i), i);
    for _ in 0..16 {
        let (cx, cy) = (
            (i % h.n) as i32 + rng.range_i32(-r, r),
            (i / h.n) as i32 + rng.range_i32(-r, r),
        );
        if cx < 0 || cy < 0 || cx >= h.n as i32 || cy >= h.n as i32 {
            continue;
        }
        let j = cy as usize * h.n + cx as usize;
        if walkable(h.land, Species::Zebra, j, h.month) && p.layer(Layer::Canopy, j) > best.0 {
            best = (p.layer(Layer::Canopy, j), j);
        }
    }
    h.centre(best.1)
}

/// A hunting group's hour: pick the likeliest prey it senses, close in, and when near enough
/// make its rush. Returns the prey's id when it strikes this hour.
#[allow(clippy::too_many_arguments)]
fn hunt_step(
    g: &mut Group,
    t: &Traits,
    h: &Hour,
    percepts: &[Percept],
    list: &[Animal],
    rng: &mut Rng,
    walk_m: f32,
    hunger: f32,
) -> Option<u32> {
    let find = |id: u32| {
        list.binary_search_by_key(&id, |a| a.id)
            .ok()
            .map(|k| &list[k])
    };
    // Keep after the same one while it is still sensed.
    let current = match g.target {
        Target::Animal(id) => percepts
            .iter()
            .find(|q| q.thing == Thing::Animal(id))
            .filter(|q| !t.aquatic || ambush_from_water(h, (g.x, g.y), q, find(id)))
            .copied(),
        _ => None,
    };
    let pick = current.or_else(|| {
        percepts
            .iter()
            .filter_map(|q| match q.thing {
                Thing::Animal(id) => find(id).map(|a| (q, a)),
                _ => None,
            })
            .filter(|(_, a)| !a.species.is_hunter() && !a.species.soars())
            // A hunter of the water takes only what comes to the edge of its own water.
            .filter(|(q, a)| !t.aquatic || ambush_from_water(h, (g.x, g.y), q, Some(a)))
            .filter(|(_, a)| {
                let kg = a.mass();
                kg >= t.prey_kg.0 && kg <= t.prey_kg.1
            })
            .map(|(q, a)| {
                // Likeliest: young, weak, old, near.
                let mut v = 1.0f32;
                if !a.grown() {
                    v *= 2.0;
                }
                v *= 1.0 + (1.0 - a.condition());
                if a.age_days as f64 > a.traits().lifespan_years * 365.0 * 0.8 {
                    v *= 1.5;
                }
                // Prey that turns and fights is a poor bet.
                v *= 1.0 - 0.8 * a.traits().defence as f32;
                (v / (50.0 + q.dist_m), q)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, q)| *q)
    });
    let Some(q) = pick else {
        g.target = Target::None;
        g.doing = Doing::Hunting;
        // A hunter of the water lies still and waits, taking fish meanwhile.
        if t.aquatic {
            g.doing = Doing::Feeding;
            return None;
        }
        // Nothing sensed: roam.
        let side = h.side_m();
        let goal = *g
            .goal
            .get_or_insert_with(|| (rng.unit_f32() * (side - 1.0), rng.unit_f32() * (side - 1.0)));
        // Hungrier, wider.
        if go_toward(h, g, goal, walk_m * (0.3 + 0.4 * hunger)) {
            g.goal = None;
        }
        return None;
    };
    let Thing::Animal(id) = q.thing else {
        return None;
    };
    g.target = Target::Animal(id);
    // Close in: stalkers creep at a fraction of their walk; coursers trot up in the open.
    let pace = match t.hunt {
        Hunt::Ambush => walk_m * 0.3,
        _ => walk_m * 0.6,
    };
    let to = q.dist_m - t.attack_m as f32;
    if to > pace {
        g.doing = Doing::Stalking;
        let f = (to - pace).max(0.0) / q.dist_m.max(1.0);
        let goal = (q.x - (q.x - g.x) * f, q.y - (q.y - g.y) * f);
        // A hunter of the water lies still in it and lets prey come.
        if !t.aquatic {
            go_toward(h, g, goal, pace);
        }
        return None;
    }
    g.doing = Doing::Chasing;
    // It lunges from the water; what it takes it drags back in.
    if !t.aquatic {
        go_toward(h, g, (q.x, q.y), walk_m);
    }
    Some(id)
}

/// Whether prey sensed as `q` is at the water's edge close enough for a hunter of the water at
/// `from`: near enough, and the hunter can swim to it (water all the way but for the cell the
/// prey stands on), so a pool across dry ground is not its water.
fn ambush_from_water(h: &Hour, from: (f32, f32), q: &Percept, prey: Option<&Animal>) -> bool {
    if q.dist_m > AQUATIC_CARRION_M || !prey.is_some_and(|a| at_water(h, h.cell(a.x, a.y))) {
        return false;
    }
    let wet = |i: usize| h.land.water.level[i][h.month] > 0;
    let steps = (q.dist_m / h.cell_m).ceil().max(1.0) as usize;
    let end = h.cell(q.x, q.y);
    (0..steps).all(|k| {
        let f = k as f32 / steps as f32;
        let i = h.cell(from.0 + (q.x - from.0) * f, from.1 + (q.y - from.1) * f);
        wet(i) || i == end
    })
}

/// Whether cell `i` is water or touches it: where a drinker stands.
fn at_water(h: &Hour, i: usize) -> bool {
    let wet = |j: usize| h.land.water.level[j][h.month] > 0;
    wet(i) || Grid { n: h.n }.around(i).any(|(j, _)| wet(j))
}

/// A group of hunters makes its rush at `prey`. Whether it kills follows from the hunter's own
/// rate, turned up or down by labelled conditions; a failed rush leaves the prey running.
/// Returns whether it killed (the prey dies at the hour's end).
#[allow(clippy::too_many_arguments)]
fn strike(
    a: &mut Animals,
    h: &Hour,
    p: &Plants,
    gi: usize,
    members: &[usize],
    prey: u32,
    rng: &mut Rng,
    deaths: &mut Vec<(u32, Cause)>,
) -> bool {
    let s = a.groups[gi].species;
    let t = s.traits();
    let (gx, gy) = (a.groups[gi].x, a.groups[gi].y);
    let Ok(pk) = a.list.binary_search_by_key(&prey, |x| x.id) else {
        return false;
    };
    let target = a.list[pk].clone();
    let pt = target.traits();
    let Ok(prey_group) = a.groups.binary_search_by_key(&target.group, |g| g.id) else {
        return false;
    };
    let herd: Vec<usize> = (0..a.list.len())
        .filter(|&k| a.list[k].group == target.group)
        .collect();
    let hunters: Vec<usize> = members
        .iter()
        .copied()
        .filter(|&k| a.list[k].grown())
        .collect();
    if hunters.is_empty() {
        return false;
    }
    let pack_kg: f64 = hunters.iter().map(|&k| a.list[k].mass()).sum();

    // Did the prey see it coming? Its whole group's eyes, from where the rush starts, against
    // a crouched stalker in whatever cover there is.
    let seen = {
        let light = senses::daylight(h.hour);
        let sight = pt.sight_m as f32 * (light + (1.0 - light) * pt.night_sight as f32);
        let eyes = (1.0 + 0.15 * (herd.len().min(10) as f32 - 1.0)).min(2.0);
        let crouch = if t.hunt == Hunt::Ambush { 0.35 } else { 1.0 };
        let hide = 1.0 - 0.7 * cover_to_search(p, h.cell(gx, gy)) as f32;
        // Seen for sure at a tenth of its sight range, rarely past it.
        let reach = sight * eyes * crouch * hide;
        let d = t.attack_m as f32 * 4.0;
        rng.unit_f32() < (reach / (reach + d * 10.0)).clamp(0.0, 0.95)
    };

    let mut odds = Stat::new(t.success);
    if seen {
        match t.hunt {
            Hunt::Ambush => odds.push("seen coming", Op::Times(0.2)),
            Hunt::Sprint | Hunt::Snatch => odds.push("seen coming", Op::Times(0.6)),
            _ => {}
        }
    }
    // The field rate is an average over the prey hunters pick, which already leans to the
    // young and weak; these only tilt it around that.
    if !target.grown() {
        odds.push("young", Op::Times(1.4));
    }
    if target.condition() < 0.4 {
        odds.push(
            "weak",
            Op::Times(1.0 + (0.4 - target.condition()) as f64 * 2.0),
        );
    }
    if target.age_days as f64 > pt.lifespan_years * 365.0 * 0.8 {
        odds.push("old", Op::Times(1.3));
    }
    if matches!(t.hunt, Hunt::Ambush | Hunt::Course) && hunters.len() > 1 {
        odds.push(
            "pack",
            Op::Times((1.0 + 0.05 * (hunters.len() - 1) as f64).min(1.3)),
        );
    }
    if t.hunt == Hunt::Ambush {
        let cover = cover_to_search(p, h.cell(gx, gy));
        odds.push("cover", Op::Times(0.6 + 0.8 * cover));
        if senses::daylight(h.hour) < 0.5 && t.night_sight >= 0.8 {
            odds.push("dark", Op::Times(1.15));
        }
    }
    // Big prey fights back; a herd that stands together guards its young.
    odds.push(
        "fights back",
        Op::Times(fights_back(pt, target.mass(), pack_kg)),
    );
    if herd_stands(pt, herd.len()) {
        odds.push("herd stands", Op::Times(1.0 - 0.8 * pt.defence));
    } else if !target.grown() && target.mother != u32::MAX {
        odds.push("mother guards", Op::Times(0.7));
    }
    odds.push("bounds", Op::Clamp(0.02, 0.9));
    let killed = rng.unit_f32() < odds.value() as f32;
    a.events.push(AnimalEvent::Hunted {
        hunter: s,
        prey: target.species,
        killed,
        cell: h.cell(target.x, target.y) as u32,
    });
    for &k in &hunters {
        a.list[k].tired += 2.0;
        a.list[k].energy -= 0.05;
    }
    // The prey may hurt a hunter.
    if target.grown() && pt.defence >= 0.4 && rng.below(1000) < (pt.defence * 30.0) as u32 {
        let k = hunters[rng.below(hunters.len() as u32) as usize];
        deaths.push((a.list[k].id, Cause::Fought(target.species)));
    }
    {
        let pg = &mut a.groups[prey_group];
        pg.fear = 1.0;
        pg.threat = (gx, gy);
    }
    if !killed {
        let g = &mut a.groups[gi];
        g.target = Target::None;
        g.doing = Doing::Resting;
        return false;
    }
    if s.traits().aquatic {
        // A crocodile drags what it takes into the water: the body lies where it lies.
        if let Some(p) = a.list.iter_mut().find(|x| x.id == prey) {
            (p.x, p.y) = (gx, gy);
        }
    }
    deaths.push((prey, Cause::Killed(s)));
    true
}

/// Every group eating at a carcass: the strongest at each one eats, the others wait or go.
fn feast(a: &mut Animals, members: &[Vec<usize>]) {
    let mut at: Vec<(u32, usize, f64)> = Vec::new();
    for (gi, g) in a.groups.iter().enumerate() {
        if g.doing != Doing::Eating {
            continue;
        }
        if let Target::Carcass(id) = g.target {
            let k = members.get(gi).map_or(0, |v| v.len());
            at.push((id, gi, strength(g.species, k, g.species.traits().kg)));
        }
    }
    at.sort_by(|x, y| x.0.cmp(&y.0).then(y.2.total_cmp(&x.2)).then(x.1.cmp(&y.1)));
    let mut k = 0;
    while k < at.len() {
        let id = at[k].0;
        let mut j = k;
        while j < at.len() && at[j].0 == id {
            j += 1;
        }
        let Ok(ci) = a.carcasses.binary_search_by_key(&id, |c| c.id) else {
            for &(_, gi, _) in &at[k..j] {
                a.groups[gi].target = Target::None;
                a.groups[gi].doing = Doing::Resting;
            }
            k = j;
            continue;
        };
        let top = at[k].2;
        for &(_, gi, st) in &at[k..j] {
            let s = a.groups[gi].species;
            let t = s.traits();
            let c = &a.carcasses[ci];
            // Close to the strongest, both eat; well below, it waits (scavengers) or gives up.
            if st < top * 0.7 {
                if t.carrion_h > 0 && s != Species::Lion {
                    a.groups[gi].doing = Doing::Resting;
                } else {
                    a.groups[gi].target = Target::None;
                    a.groups[gi].doing = Doing::Resting;
                }
                continue;
            }
            if c.cached && s != Species::Leopard {
                a.groups[gi].target = Target::None;
                continue;
            }
            // Biggest first in the group.
            let mut eaters: Vec<usize> = members[gi].clone();
            eaters.sort_by(|&x, &y| {
                a.list[y]
                    .mass()
                    .total_cmp(&a.list[x].mass())
                    .then(x.cmp(&y))
            });
            for e in eaters {
                let an = &mut a.list[e];
                let t = an.traits();
                let want_kg = meal_kg(an, 1.0);
                let c = &mut a.carcasses[ci];
                let take = want_kg.min(c.meat_kg);
                c.meat_kg -= take;
                let mut got = take;
                if t.bone && c.meat_kg < 1.0 {
                    let b = (want_kg - take).min(c.bone_kg);
                    c.bone_kg -= b;
                    got += b * 0.5;
                }
                an.energy += got / an.daily_kg() as f32;
                an.water += got / an.daily_kg() as f32 * t.water_from_food as f32;
                an.water = an.water.min(t.dies_dry_days as f32);
            }
            let c = &a.carcasses[ci];
            if c.meat_kg <= 0.5 && !(t.bone && c.bone_kg > 1.0) {
                a.groups[gi].target = Target::None;
                a.groups[gi].doing = Doing::Resting;
            }
        }
        k = j;
    }
}

/// Note where everyone and every carcass is this hour.
fn record(a: &mut Animals, h: &Hour) {
    let dm = |v: f32| (v * 10.0).clamp(0.0, u16::MAX as f32) as u16;
    for an in &a.list {
        let doing = a.doing_of(an);
        a.spots.push(Spot {
            id: an.id,
            group: an.group,
            x_dm: dm(an.x),
            y_dm: dm(an.y),
            species: an.species,
            doing,
            hour: h.hour as u8,
            size: (an.mass_share() * 255.0) as u8,
            condition: (an.condition() * 255.0) as u8,
            female: an.sex == Sex::Female,
            carrying: an.carrying > 0,
        });
    }
    for c in &a.carcasses {
        a.carcass_spots.push(CarcassSpot {
            id: c.id,
            x_dm: dm(c.x),
            y_dm: dm(c.y),
            species: c.species,
            hour: h.hour as u8,
            meat: (c.meat_kg / c.first_kg.max(0.01) * 255.0).clamp(0.0, 255.0) as u8,
            cached: c.cached,
        });
    }
}

#[cfg(test)]
mod tests;
