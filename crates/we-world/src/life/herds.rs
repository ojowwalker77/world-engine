//! Herds: grazing and browsing animals that walk in across the map's edge, feed, drink and walk
//! out again.
//!
//! The land is one square kilometre of a much larger country. The animals that use it live over
//! hundreds of square kilometres, so none of them is born here or stays: a herd comes in at an
//! edge, drifts across the land feeding by day, goes down to water when it is thirsty, rests at
//! night, and leaves by the nearest edge when its time is up, its food runs out or fire comes.
//! Nothing appears in place.
//!
//! How often herds come follows from the country around the map: the weight of plant-eaters a
//! savanna carries for its rain (Coe, Cumming and Phillipson 1976: log10 B = 1.685 log10 R -
//! 1.095, kg per km²), each species' share of it, and how long a visit lasts. Herds that drink
//! every day come more in the dry months when the map has water and the country around has
//! little, and stay away when the map's water is gone or salt.
//!
//! A herd is one group, not each animal: where it stands, how many, what it does this hour.
//! Grazers crop the grass where they stand; browsers strip leaves within reach, and a sapling
//! browsed back again and again is slow to get past them, which is what keeps young thorn trees
//! down along with fire.
//!
//! Same determinism rule as the rest: one seeded stream, fixed order, integers stored.

use crate::land::Land;
use crate::land::grid::Grid;
use crate::land::water::kind as water;
use crate::life::plants::{self, ALL, Belt, FULL, Kind, Layer, Plants};
use crate::life::tally::{Tally, What};
use crate::weather::{Calendar, Fuel, Weather};
use std::collections::VecDeque;
use we_core::prelude::*;

/// The kinds of herd animal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Species {
    /// Plains zebra: a bulk grazer that takes tall, dry grass other grazers leave, and must
    /// drink every day.
    Zebra,
    /// Grant's gazelle: a mixed feeder, grass while it is green and leaves of shrubs and thorn
    /// saplings as it dries; it gets its water from what it eats and need not drink.
    Gazelle,
}

pub const SPECIES: usize = 2;
pub const ALL_SPECIES: [Species; SPECIES] = [Species::Zebra, Species::Gazelle];

/// What sets a species apart.
#[derive(Clone, Copy, Debug)]
pub struct SpeciesTraits {
    pub name: &'static str,
    /// Where it lives wild.
    pub belt: Belt,
    /// Weight of a grown animal, kg.
    pub kg: f64,
    /// Fewest and most animals in a herd.
    pub herd: (u16, u16),
    /// Its share of the plant-eaters' weight in the country around.
    pub share: f64,
    /// Whether it must drink every day.
    pub drinks: bool,
    /// Mean days a herd stays on the land.
    pub stay_days: f64,
    /// How far a feeding herd drifts in an hour, m.
    pub graze_m_h: f64,
    /// How fast it walks when it is going somewhere, m an hour.
    pub walk_m_h: f64,
    /// Share of its food it takes as leaves of shrubs and young trees: while the grass is
    /// green, and when it has dried.
    pub browse: (f64, f64),
    /// How high it reaches for leaves, m.
    pub reach_m: f64,
}

pub const TRAITS: [SpeciesTraits; SPECIES] = [
    SpeciesTraits {
        name: "zebra",
        belt: Belt::Tropics,
        kg: 220.0,
        herd: (5, 20),
        share: 0.15,
        drinks: true,
        stay_days: 2.0,
        graze_m_h: 150.0,
        walk_m_h: 3000.0,
        browse: (0.0, 0.05),
        reach_m: 1.5,
    },
    SpeciesTraits {
        name: "gazelle",
        belt: Belt::Tropics,
        kg: 50.0,
        herd: (8, 30),
        share: 0.05,
        drinks: false,
        stay_days: 5.0,
        graze_m_h: 80.0,
        walk_m_h: 2500.0,
        browse: (0.3, 0.7),
        reach_m: 1.2,
    },
];

impl Species {
    pub fn traits(self) -> &'static SpeciesTraits {
        &TRAITS[self as usize]
    }

    pub fn name(self) -> &'static str {
        self.traits().name
    }

    pub fn from_name(name: &str) -> Option<Species> {
        ALL_SPECIES.into_iter().find(|s| s.name() == name)
    }
}

/// Dry food an animal eats a day, as a share of its weight.
pub const EATS_SHARE: f64 = 0.025;
/// Hours of the day a herd spends feeding.
const FEEDING_HOURS: f64 = 12.0;
/// Standing grass on a fully covered cell, kg of dry matter per m² (East African savanna at the
/// end of the rains).
pub const GRASS_KG_M2: f64 = 0.3;
/// Leaves within an animal's reach on a fully covered cell of shrubs or saplings, kg per m².
pub const BROWSE_KG_M2: f64 = 0.1;
/// Most of what stands on a cell that a herd takes in one hour.
const MOST_TAKEN: f64 = 0.5;
/// A browsed shoot dies back: share of a sapling's or shrub's cover lost per share of its
/// reachable leaves eaten.
const DIEBACK: f64 = 0.5;
/// Water deeper than this, cm, stops a herd.
const WADE_CM: u16 = 80;
/// Water saltier than this, tenths of g/L, is not drunk.
const DRINK_SALT: u16 = 100;
/// Steeper than this (rise over run), a herd will not climb.
const STEEPEST: f64 = 0.8;
/// Hours without water before a drinking herd goes down to it.
const THIRST_HOURS: u16 = 20;
/// Fire this close, cells, sends a herd off the land.
const FIRE_CELLS: i32 = 15;
/// Hours a herd rests: from this hour of the evening to [`WAKES`] in the morning.
const RESTS: u32 = 19;
const WAKES: u32 = 6;
/// Food left, as a share of a fully covered cell, under which a herd gives up on the land.
const POOR: f64 = 0.04;

/// What a herd is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    Resting,
    Feeding,
    /// Walking down to water.
    ToWater,
    Drinking,
    /// Walking off the land.
    Leaving,
    /// Running from fire.
    Fleeing,
}

/// One herd on the land.
#[derive(Clone, Debug, PartialEq)]
pub struct Herd {
    /// Never reused.
    pub id: u32,
    pub species: Species,
    pub count: u16,
    /// Where the herd's middle stands, cell index.
    pub cell: u32,
    /// Where it is feeding toward (cell index), if it has picked a spot.
    pub goal: Option<u32>,
    /// Hours on the land so far, and how many it means to stay.
    pub hours: u32,
    pub stay_hours: u32,
    /// Hours since it last drank.
    pub thirst: u16,
    pub doing: Doing,
}

/// Something that happened to a herd today.
#[derive(Clone, Debug, PartialEq)]
pub enum HerdEvent {
    /// A herd walked in across the edge here.
    Arrived {
        species: Species,
        count: u16,
        cell: u32,
    },
    /// A herd walked off the land here.
    Left {
        species: Species,
        count: u16,
        cell: u32,
    },
}

impl HerdEvent {
    /// The event's name as games and card sets know it.
    pub fn key(&self) -> &'static str {
        match self {
            HerdEvent::Arrived { .. } => "herd_arrived",
            HerdEvent::Left { .. } => "herd_left",
        }
    }

    /// The event as a count for the balance report.
    pub fn tally(&self) -> Tally {
        match *self {
            HerdEvent::Arrived { species, count, .. } => Tally {
                who: species.name(),
                what: What::Arrived,
                cause: "",
                n: count as u32,
            },
            HerdEvent::Left { species, count, .. } => Tally {
                who: species.name(),
                what: What::Left,
                cause: "",
                n: count as u32,
            },
        }
    }
}

/// Where a herd was at one hour of the day, for views.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub id: u32,
    pub species: Species,
    pub count: u16,
    pub hour: u8,
    pub cell: u32,
    pub doing: Doing,
}

/// What games can push on. Zero is the land's own country.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct HerdBias {
    /// How often herds come, permille (+1000 is twice as often).
    pub arrivals: i32,
}

/// The herds on the land now, and what they did today.
#[derive(Resource, Clone, Debug, Default)]
pub struct Herds {
    /// In order of arrival.
    pub list: Vec<Herd>,
    next_id: u32,
    /// Today's arrivals and departures so far.
    pub events: Vec<HerdEvent>,
    /// Each herd at each hour of today so far.
    pub spots: Vec<Spot>,
    /// The same for the whole of yesterday, once it is over.
    pub yesterday_events: Vec<HerdEvent>,
    pub yesterday_spots: Vec<Spot>,
    /// Steps (cells) to the nearest water fit to drink this month; `u16::MAX` where none can
    /// be reached.
    to_water: Vec<u16>,
    /// Steps to the nearest edge of the map, over ground a herd can walk.
    to_edge: Vec<u16>,
    /// The month the two fields above are for.
    month: u32,
    /// Animals of each species the country around carries over an area the size of the map.
    pub regional: [f64; SPECIES],
}

impl Herds {
    /// Animals of a species on the land now.
    pub fn animals(&self, s: Species) -> u32 {
        self.list
            .iter()
            .filter(|h| h.species == s)
            .map(|h| h.count as u32)
            .sum()
    }

    /// Herds that have walked in since the world began.
    pub fn arrived(&self) -> u32 {
        self.next_id
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        h.u64(self.list.len() as u64);
        for d in &self.list {
            h.u32(d.id);
            h.u8(d.species as u8);
            h.write(&d.count.to_le_bytes());
            h.u32(d.cell);
            h.u32(d.goal.unwrap_or(u32::MAX));
            h.u32(d.hours);
            h.u32(d.stay_hours);
            h.write(&d.thirst.to_le_bytes());
            h.u8(d.doing as u8);
        }
        h.u32(self.next_id);
        h.u32(self.month);
        h.u64(self.events.len() as u64);
    }
}

/// Plant-eaters a savanna with this much rain carries, kg per km² (Coe et al. 1976), rounded
/// to the kilogram so the answer is the same on every machine.
pub fn herbivore_kg_km2(rain_mm: f64) -> f64 {
    (10f64.powf(1.685 * rain_mm.max(1.0).log10() - 1.095)).round()
}

/// Whether a herd can stand on cell `i` in month `m`.
fn walkable(land: &Land, i: usize, m: usize) -> bool {
    !land.is_sea(i) && land.water.level[i][m] < WADE_CM && land.slope(i) < STEEPEST
}

/// Whether there is water to drink on cell `i` in month `m`.
pub fn drinkable(land: &Land, i: usize, m: usize) -> bool {
    !land.is_sea(i)
        && (land.water.is(i, water::SPRING)
            || (land.water.level[i][m] > 0 && land.water.salinity[i][m] <= DRINK_SALT))
}

/// Steps from every cell to the nearest source over walkable ground (sources may be water a
/// herd only reaches the edge of).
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
            if d[j] > next && walkable(land, j, m) {
                d[j] = next;
                q.push_back(j);
            }
        }
    }
    d
}

/// Food standing on cell `i` for an animal reaching `reach_m` high, kg of dry matter per m²:
/// grass, and leaves within reach.
pub fn forage_kg_m2(p: &Plants, i: usize, reach_m: f64) -> (f64, f64) {
    (
        grass_here(p, i) * GRASS_KG_M2,
        browse_here(p, i, reach_m) * BROWSE_KG_M2,
    )
}

/// Grass a herd could eat on a cell, share of a fully covered cell.
fn grass_here(p: &Plants, i: usize) -> f64 {
    p.get(Kind::Grass, i) as f64 / FULL as f64
}

/// Leaves within reach on a cell, as a share of a fully covered cell: shrubs, and trees young
/// enough that their crowns are still low.
fn browse_here(p: &Plants, i: usize, reach_m: f64) -> f64 {
    let mut c = p.get(Kind::Shrub, i) as f64;
    for k in ALL {
        if k.traits().layer == Layer::Canopy {
            c += p.get(k, i) as f64 * low_share(p, k, i, reach_m);
        }
    }
    (c / FULL as f64).min(1.0)
}

/// Share of a tree kind's crowns on a cell low enough to reach.
fn low_share(p: &Plants, k: Kind, i: usize, reach_m: f64) -> f64 {
    let (tall, _) = k.size_at(p.age_years(k, i));
    (reach_m / tall.max(0.1)).min(1.0)
}

/// Share of a herd's food taken as leaves on cell `i`.
fn browse_share(t: &SpeciesTraits, p: &Plants, i: usize) -> f64 {
    let dry = p.dry[i] as f64 / 255.0;
    t.browse.0 + (t.browse.1 - t.browse.0) * dry
}

/// How good cell `i` is to feed on, 0..1.
fn food(t: &SpeciesTraits, p: &Plants, i: usize) -> f64 {
    let b = browse_share(t, p, i);
    (1.0 - b) * grass_here(p, i) + b * browse_here(p, i, t.reach_m)
}

/// Cells within `r` of `i` (a square), with their squared distance.
fn near(n: usize, i: usize, r: i32) -> impl Iterator<Item = (usize, i32)> {
    let (x, y) = ((i % n) as i32, (i / n) as i32);
    let n = n as i32;
    (-r..=r).flat_map(move |dy| {
        (-r..=r).filter_map(move |dx| {
            let (nx, ny) = (x + dx, y + dy);
            (nx >= 0 && ny >= 0 && nx < n && ny < n && dx * dx + dy * dy <= r * r)
                .then_some(((ny * n + nx) as usize, dx * dx + dy * dy))
        })
    })
}

/// One step from `i` down a steps field, or `None` where it does not lead anywhere.
fn downhill(g: Grid, field: &[u16], i: usize) -> Option<usize> {
    g.around(i)
        .filter(|&(j, _)| field[j] < field[i])
        .min_by_key(|&(j, _)| (field[j], j))
        .map(|(j, _)| j)
}

/// One step from `i` toward `goal` over walkable ground.
fn toward(land: &Land, m: usize, i: usize, goal: usize) -> Option<usize> {
    let n = land.size();
    let (gx, gy) = ((goal % n) as i64, (goal / n) as i64);
    let dist = |j: usize| {
        let (x, y) = ((j % n) as i64, (j / n) as i64);
        (x - gx).pow(2) + (y - gy).pow(2)
    };
    Grid { n }
        .around(i)
        .filter(|&(j, _)| walkable(land, j, m) && dist(j) < dist(i))
        .min_by_key(|&(j, _)| (dist(j), j))
        .map(|(j, _)| j)
}

/// Walk a herd up to `steps` cells: down a field when it has somewhere to go, toward its goal
/// otherwise. Returns false when it got stuck.
fn walk(land: &Land, m: usize, h: &mut Herd, steps: u32, field: Option<&[u16]>) -> bool {
    let g = Grid { n: land.size() };
    for _ in 0..steps {
        let i = h.cell as usize;
        let next = match field {
            Some(f) => {
                if f[i] == 0 {
                    return true;
                }
                downhill(g, f, i)
            }
            None => match h.goal {
                Some(goal) if goal as usize != i => toward(land, m, i, goal as usize),
                _ => return true,
            },
        };
        match next {
            Some(j) => h.cell = j as u32,
            None => return false,
        }
    }
    true
}

/// A herd feeds for an hour around where it stands: grass cropped, leaves stripped, shoots
/// browsed back. Returns the cells it ate from.
fn feed(land: &Land, plants: &mut Plants, h: &Herd, touched: &mut Vec<usize>) {
    let t = h.species.traits();
    let n = land.size();
    let area = (land.config.cell_m * land.config.cell_m) as f64;
    let want = h.count as f64 * t.kg * EATS_SHARE / FEEDING_HOURS;
    // A herd spreads out as it feeds: a few metres between animals.
    let r = (h.count as f64 * t.kg / 100.0).sqrt().ceil().max(1.0) as i32;
    let cells: Vec<usize> = near(n, h.cell as usize, r).map(|(j, _)| j).collect();
    let b = browse_share(t, plants, h.cell as usize);
    // Grass: what stands on each cell, eaten in proportion to it.
    let grass_kg: f64 = cells
        .iter()
        .map(|&j| grass_here(plants, j) * GRASS_KG_M2 * area)
        .sum();
    if grass_kg > 0.0 {
        let share = (want * (1.0 - b) / grass_kg).min(MOST_TAKEN);
        for &j in &cells {
            let c = &mut plants.cover[Kind::Grass as usize][j];
            *c -= (*c as f64 * share).round() as u16;
        }
    }
    // Leaves: shrubs and low crowns, each losing shoots in proportion to what is stripped.
    let leaf_kg: f64 = cells
        .iter()
        .map(|&j| browse_here(plants, j, t.reach_m) * BROWSE_KG_M2 * area)
        .sum();
    if leaf_kg > 0.0 && b > 0.0 {
        let share = (want * b / leaf_kg).min(MOST_TAKEN);
        for &j in &cells {
            let shrub = &mut plants.cover[Kind::Shrub as usize][j];
            *shrub -= (*shrub as f64 * share * DIEBACK).round() as u16;
            for k in ALL {
                if k.traits().layer == Layer::Canopy {
                    let low = low_share(plants, k, j, t.reach_m);
                    let c = &mut plants.cover[k as usize][j];
                    *c -= (*c as f64 * share * low * DIEBACK).round() as u16;
                }
            }
        }
    }
    touched.extend(cells);
}

/// An edge cell a herd can walk in on, with food near it: the best of a few tried.
fn entry(land: &Land, p: &Plants, s: Species, m: usize, rng: &mut Rng) -> Option<usize> {
    let n = land.size() as u32;
    let mut best: Option<(f64, usize)> = None;
    for _ in 0..8 {
        let along = rng.below(n);
        let i = match rng.below(4) {
            0 => along,
            1 => (n - 1) * n + along,
            2 => along * n,
            _ => along * n + n - 1,
        } as usize;
        if !walkable(land, i, m) {
            continue;
        }
        let f = food(s.traits(), p, i);
        if best.is_none_or(|(b, _)| f > b) {
            best = Some((f, i));
        }
    }
    best.map(|(_, i)| i)
}

/// Chance a herd of `s` walks in today, millionths.
fn arrival_odds(herds: &Herds, s: Species, wet_month: bool, has_water: bool, bias: i32) -> u32 {
    let t = s.traits();
    let mut animals = herds.regional[s as usize];
    if t.drinks {
        // In the dry months drinkers crowd to whatever water lasts; in the rains they spread
        // out over the whole country. A land with no water to drink sees them pass only.
        animals *= match (has_water, wet_month) {
            (false, _) => 0.1,
            (true, true) => 0.6,
            (true, false) => 1.5,
        };
    }
    let herd = (t.herd.0 + t.herd.1) as f64 / 2.0;
    let per_day = animals / herd / t.stay_days * (1.0 + bias as f64 / 1000.0).max(0.0);
    (per_day.min(1.0) * 1_000_000.0) as u32
}

/// Herd settings.
#[derive(Clone, Debug, Default)]
pub struct HerdsPlugin;

impl HerdsPlugin {
    pub const NAME: &'static str = "we.herds";
}

/// Marker for the herds' random stream.
pub struct HerdsStream;

impl Plugin for HerdsPlugin {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn build(&self, app: &mut SimApp) {
        let rng = app.stream(Self::NAME);
        let world = app.world_mut();
        let land = world
            .get_resource::<Land>()
            .expect("HerdsPlugin needs LandPlugin added first");
        assert!(
            world.get_resource::<Plants>().is_some(),
            "HerdsPlugin needs PlantsPlugin added first"
        );
        let n = land.size() * land.size();
        let cells: Vec<usize> = (0..n).filter(|&i| !land.is_sea(i)).collect();
        let rain = cells
            .iter()
            .map(|&i| land.climate.rain[i] as f64)
            .sum::<f64>()
            / cells.len().max(1) as f64;
        let km = land.size() as f64 * land.config.cell_m as f64 / 1000.0;
        let kg = herbivore_kg_km2(rain);
        let mut regional = [0.0; SPECIES];
        for s in ALL_SPECIES {
            let t = s.traits();
            if t.belt.holds(land.config.latitude) {
                regional[s as usize] = kg * t.share / t.kg * km * km;
            }
        }
        let mut herds = Herds {
            regional,
            month: u32::MAX,
            ..Herds::default()
        };
        refresh(&mut herds, land, 0);
        app.insert_resource(Stream::<HerdsStream>::new(rng))
            .insert_resource(herds)
            .insert_resource(HerdBias::default())
            .add_systems(Phase::Life, live.after(plants::live));
    }

    fn hash_state(&self, world: &mut World, h: &mut StateHasher) {
        for s in world.resource::<Stream<HerdsStream>>().rng.state() {
            h.u64(s);
        }
        world.resource::<Herds>().hash_into(h);
    }
}

/// Work out the month's ways to water and off the land.
fn refresh(herds: &mut Herds, land: &Land, month: u32) {
    if herds.month == month {
        return;
    }
    let m = month as usize % 12;
    let n = land.size();
    herds.to_water = steps_to(land, m, |i| drinkable(land, i, m));
    herds.to_edge = steps_to(land, m, |i| {
        let (x, y) = (i % n, i / n);
        (x == 0 || y == 0 || x == n - 1 || y == n - 1) && walkable(land, i, m)
    });
    herds.month = month;
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn live(
    tick: Res<Tick>,
    calendar: Res<Calendar>,
    land: Res<Land>,
    weather: Res<Weather>,
    bias: Res<HerdBias>,
    mut stream: ResMut<Stream<HerdsStream>>,
    mut herds: ResMut<Herds>,
    mut plants: ResMut<Plants>,
    mut fuel: ResMut<Fuel>,
) {
    let per_day = calendar.ticks_per_day.max(1);
    let hours = (24 / per_day).max(1);
    let first_hour = (tick.0 % per_day as u64) as u32 * hours;
    let rng = &mut stream.rng;
    let herds = &mut *herds;
    let m = weather.month as usize % 12;
    refresh(herds, &land, weather.month);

    if first_hour == 0 {
        herds.yesterday_events = std::mem::take(&mut herds.events);
        herds.yesterday_spots = std::mem::take(&mut herds.spots);
        // Newcomers, walking in across the edge.
        let cells = land.size() * land.size();
        let has_water = herds.to_water.contains(&0);
        let wet_month = {
            let mean: f64 = (0..12)
                .map(|mm| land.climate.month_rain(cells / 2, mm) as f64)
                .sum::<f64>()
                / 12.0;
            land.climate.month_rain(cells / 2, m) as f64 > mean
        };
        for s in ALL_SPECIES {
            let odds = arrival_odds(herds, s, wet_month, has_water, bias.arrivals);
            if odds == 0 || rng.below(1_000_000) >= odds {
                continue;
            }
            let Some(cell) = entry(&land, &plants, s, m, rng) else {
                continue;
            };
            let t = s.traits();
            let count = t.herd.0 + rng.below((t.herd.1 - t.herd.0 + 1) as u32) as u16;
            let stay = (t.stay_days * 24.0 * (0.5 + rng.unit_f32() as f64)).round() as u32;
            herds.list.push(Herd {
                id: herds.next_id,
                species: s,
                count,
                cell: cell as u32,
                goal: None,
                hours: 0,
                stay_hours: stay.max(6),
                thirst: 0,
                doing: Doing::Feeding,
            });
            herds.next_id += 1;
            herds.events.push(HerdEvent::Arrived {
                species: s,
                count,
                cell: cell as u32,
            });
        }
    }

    let n = land.size();
    let cell_m = land.config.cell_m as f64;
    let mut touched = Vec::new();
    for hour in first_hour..first_hour + hours {
        let awake = (WAKES..RESTS).contains(&hour);
        let mut gone = Vec::new();
        for (k, h) in herds.list.iter_mut().enumerate() {
            let t = h.species.traits();
            h.hours += 1;
            h.thirst = h.thirst.saturating_add(1);
            let fire_near =
                near(n, h.cell as usize, FIRE_CELLS).any(|(j, _)| weather.burn[j] == 255);
            let walk_steps = (t.walk_m_h / cell_m).round() as u32;
            if fire_near {
                h.doing = Doing::Fleeing;
            } else if h.doing != Doing::Fleeing && h.doing != Doing::Leaving {
                let stuck_dry = t.drinks && herds.to_water[h.cell as usize] == u16::MAX;
                let tired = h.hours >= h.stay_hours;
                let hungry = awake
                    && near(n, h.cell as usize, 20)
                        .step_by(7)
                        .map(|(j, _)| food(t, &plants, j))
                        .fold(0.0, f64::max)
                        < POOR;
                if stuck_dry || tired || hungry {
                    h.doing = Doing::Leaving;
                } else if !awake {
                    h.doing = Doing::Resting;
                } else if t.drinks && h.thirst >= THIRST_HOURS {
                    h.doing = Doing::ToWater;
                } else {
                    h.doing = Doing::Feeding;
                }
            }
            match h.doing {
                Doing::Fleeing | Doing::Leaving => {
                    let steps = if h.doing == Doing::Fleeing {
                        walk_steps * 2
                    } else {
                        walk_steps
                    };
                    let ok = walk(&land, m, h, steps, Some(&herds.to_edge));
                    if herds.to_edge[h.cell as usize] == 0 || !ok {
                        gone.push(k);
                    }
                }
                Doing::ToWater => {
                    walk(&land, m, h, walk_steps, Some(&herds.to_water));
                    if herds.to_water[h.cell as usize] <= 1 {
                        h.doing = Doing::Drinking;
                        h.thirst = 0;
                    }
                }
                Doing::Feeding => {
                    let i = h.cell as usize;
                    let at_goal = h.goal.is_none_or(|g| g as usize == i);
                    if at_goal || h.hours.is_multiple_of(4) {
                        // Look over a few spots within a few hours' drift and head for the best.
                        let r = (t.graze_m_h * 3.0 / cell_m) as u32;
                        let mut best = (food(t, &plants, i), i);
                        for _ in 0..12 {
                            let dx = rng.below(2 * r + 1) as i32 - r as i32;
                            let dy = rng.below(2 * r + 1) as i32 - r as i32;
                            let (x, y) = ((i % n) as i32 + dx, (i / n) as i32 + dy);
                            if x < 0 || y < 0 || x >= n as i32 || y >= n as i32 {
                                continue;
                            }
                            let j = y as usize * n + x as usize;
                            if !walkable(&land, j, m) {
                                continue;
                            }
                            let mut f = food(t, &plants, j);
                            if t.drinks {
                                // Drinkers keep within a walk of water.
                                f -= herds.to_water[j].min(1000) as f64 * cell_m / 20_000.0;
                            }
                            if f > best.0 {
                                best = (f, j);
                            }
                        }
                        h.goal = Some(best.1 as u32);
                    }
                    let steps = (t.graze_m_h / cell_m).round() as u32;
                    if !walk(&land, m, h, steps, None) {
                        h.goal = None;
                    }
                    feed(&land, &mut plants, h, &mut touched);
                }
                Doing::Resting | Doing::Drinking => {}
            }
            herds.spots.push(Spot {
                id: h.id,
                species: h.species,
                count: h.count,
                hour: hour as u8,
                cell: h.cell,
                doing: h.doing,
            });
        }
        for k in gone.into_iter().rev() {
            let h = herds.list.remove(k);
            herds.events.push(HerdEvent::Left {
                species: h.species,
                count: h.count,
                cell: h.cell,
            });
        }
    }
    touched.sort_unstable();
    touched.dedup();
    for i in touched {
        fuel.0[i] = plants.fuel(i);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::land::{LandConfig, LandPlugin};
    use crate::life::plants::{PlantsConfig, PlantsPlugin};
    use crate::weather::WeatherPlugin;

    fn rift(seed: u64) -> Sim<NoGame> {
        SimBuilder::new(seed)
            .add_plugin(LandPlugin {
                config: LandConfig {
                    size: 64,
                    erosion_steps: 40,
                    ..LandConfig::rift_floor()
                },
            })
            .add_plugin(WeatherPlugin {
                calendar: Calendar { ticks_per_day: 24 },
            })
            .add_plugin(PlantsPlugin {
                config: PlantsConfig { spin_up_years: 30 },
            })
            .add_plugin(HerdsPlugin)
            .build()
    }

    #[test]
    fn rain_sets_how_many_plant_eaters_the_country_carries() {
        // About 3,300 kg per km² at 550 mm, ten times less at a quarter of it.
        let b = herbivore_kg_km2(550.0);
        assert!((3000.0..3700.0).contains(&b), "{b}");
        assert!(herbivore_kg_km2(140.0) < b / 8.0);
    }

    #[test]
    fn herds_walk_in_at_the_edge_and_out_again() {
        let mut s = rift(3);
        s.world_mut().resource_mut::<HerdBias>().arrivals = 100_000;
        let n = s.world().resource::<Land>().size();
        let edge = |c: u32| {
            let (x, y) = (c as usize % n, c as usize / n);
            x == 0 || y == 0 || x == n - 1 || y == n - 1
        };
        let (mut came, mut left) = (0, 0);
        for _ in 0..40 {
            s.run(24);
            let h = s.world().resource::<Herds>();
            for e in &h.events {
                match *e {
                    HerdEvent::Arrived { cell, .. } => {
                        came += 1;
                        assert!(edge(cell), "arrived inside the land at {cell}");
                    }
                    HerdEvent::Left { cell, .. } => {
                        left += 1;
                        assert!(edge(cell), "left from inside the land at {cell}");
                    }
                }
            }
        }
        assert!(came > 5, "{came} herds came");
        assert!(left > 0, "no herd left");
    }

    #[test]
    fn grazing_crops_the_grass_where_a_herd_feeds() {
        let s = rift(3);
        let n = s.world().resource::<Land>().size();
        let mid = (n / 2) * n + n / 2;
        let land = s.world().resource::<Land>().clone();
        let mut p = s.world().resource::<Plants>().clone();
        let before = p.get(Kind::Grass, mid);
        let h = Herd {
            id: 0,
            species: Species::Zebra,
            count: 40,
            cell: mid as u32,
            goal: None,
            hours: 0,
            stay_hours: 100,
            thirst: 0,
            doing: Doing::Feeding,
        };
        let mut touched = Vec::new();
        for _ in 0..12 {
            feed(&land, &mut p, &h, &mut touched);
        }
        let after = p.get(Kind::Grass, mid);
        assert!(after < before, "{after} vs {before}");
    }

    #[test]
    fn gazelles_browse_thorn_saplings_back_but_not_grown_trees() {
        let s = rift(3);
        let land = s.world().resource::<Land>().clone();
        let mut p = s.world().resource::<Plants>().clone();
        let n = land.size();
        let mid = (n / 2) * n + n / 2;
        for j in near(n, mid, 3).map(|(j, _)| j) {
            p.cover[Kind::Acacia as usize][j] = FULL / 2;
            p.age[Kind::Acacia as usize][j] = 360;
            p.dry[j] = 255;
        }
        let old = mid + 1;
        p.age[Kind::Acacia as usize][old] = 40 * 360;
        let h = Herd {
            id: 0,
            species: Species::Gazelle,
            count: 30,
            cell: mid as u32,
            goal: None,
            hours: 0,
            stay_hours: 100,
            thirst: 0,
            doing: Doing::Feeding,
        };
        let mut touched = Vec::new();
        for _ in 0..24 {
            feed(&land, &mut p, &h, &mut touched);
        }
        let young = p.get(Kind::Acacia, mid);
        let grown = p.get(Kind::Acacia, old);
        assert!(young < FULL / 4, "sapling kept {young}");
        assert!(grown > young * 2, "grown tree {grown} vs sapling {young}");
    }

    #[test]
    fn same_seed_same_herds() {
        let run = |seed| {
            let mut s = rift(seed);
            s.world_mut().resource_mut::<HerdBias>().arrivals = 20_000;
            s.run(24 * 20);
            s.state_hash()
        };
        assert_eq!(run(2), run(2));
    }
}
