//! What a view needs to draw the land, worked out once from the [`Land`], plus a day-by-day
//! [`History`] of the weather so a view can scrub back and forth through time.
//!
//! Nothing here feeds back into the sim: it only reads. Colours and the greenness of the ground
//! through the seasons are drawing choices, not world state, so they live here and not in
//! `we-world`. What the world does (where flood water stands, what burns, where snow lies) comes
//! from the sim as it is; this crate never works it out again. With plants loaded, the ground cover and its
//! greenness are the grass and reeds the plants grew; without them, "cover" is what the soil and
//! water could carry, and its colour follows the season's warmth and rain.
//!
//! A view uploads [`Scene::frame`] as a small RGBA texture, one texel per cell:
//! - R: ground cover, 0 bare to 255 thick
//! - G: water, see [`water_class`]
//! - B: fire, 0 unburnt, 255 burning now, otherwise days since it burned (1..=240)
//! - A: how green the cover is today, 0 dry gold to 255 lush
//!
//! Scrub and trees stand up off the ground, so they come separately: [`Scene::stands`] lists
//! them for a day.

pub mod chronicle;
pub mod people;

use std::sync::Arc;

use we_world::land::soil::SoilKind;
use we_world::land::water::kind;
use we_world::land::{Land, Rock};
use we_world::life::animals::{AnimalEvent, Animals, CarcassSpot, Spot};
use we_world::life::plants::{ALL, FULL, KINDS, Kind, Layer, Plants};
use we_world::weather::{DAYS_PER_MONTH, DAYS_PER_YEAR, Weather, WeatherEvent, WindShape};

/// Ranges of the G channel of a frame.
pub mod water_class {
    /// Dry ground.
    pub const DRY: u8 = 0;
    /// A stream bed with no water this month.
    pub const DRY_BED: u8 = 16;
    /// Wet ground, reeds.
    pub const MARSH: u8 = 48;
    /// Salt flat or salt lake.
    pub const SALT: u8 = 80;
    /// Flood water over normally dry ground.
    pub const FLOOD: u8 = 112;
    /// Open water from here up to 255: more is deeper or flowing harder.
    pub const OPEN: u8 = 128;
}

/// Colour of a rock face.
pub fn rock_colour(r: Rock) -> [u8; 3] {
    match r {
        Rock::Granite => [200, 154, 128],
        Rock::Sandstone => [226, 152, 96],
        Rock::Shale => [158, 140, 150],
        Rock::Limestone => [238, 222, 180],
        // Weathered lava: dark brown-grey, light enough to show its columns.
        Rock::Basalt => [116, 102, 94],
        Rock::Alluvium => [186, 140, 98],
        Rock::Evaporite => [238, 232, 216],
        Rock::Tuff => [230, 194, 146],
    }
}

fn mix(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * t)
}

fn f3(c: [u8; 3]) -> [f64; 3] {
    c.map(|v| v as f64)
}

fn u3(c: [f64; 3]) -> [u8; 3] {
    c.map(|v| v.round().clamp(0.0, 255.0) as u8)
}

/// Everything about the land a view draws that does not change from day to day.
#[derive(Clone, Debug)]
pub struct Scene {
    /// Cells per side.
    pub size: usize,
    /// Metres per cell side.
    pub cell_m: u32,
    /// Degrees north and minutes of daylight for each month.
    pub latitude: i32,
    pub daylight: [u16; 12],
    /// Ground height per cell, metres.
    pub height: Vec<f32>,
    /// Colour of the bare ground on top of each cell (soil, or rock where there is none).
    pub top: Vec<[u8; 3]>,
    /// Kind of soil on each cell ([`SoilKind`] as a number), for the ground's texture.
    pub soil: Vec<u8>,
    /// Colour of the rock showing on each cell's sides.
    pub side: Vec<[u8; 3]>,
    /// How much could grow, 0..=255.
    pub cover: Vec<u8>,
    /// Bare bedrock at the surface (no soil, not river sediment, not under water): ledges and
    /// outcrops.
    pub outcrop: Vec<bool>,
    /// Where groundwater comes up: it ran into rock that will not pass it, or a fault.
    pub spring: Vec<bool>,
    /// On a fault line.
    pub fault: Vec<bool>,
    /// The rock beds under each cell, top down: each bed's base, metres, and its rock; below
    /// the last, [`Scene::basement`]. A cliff face shows the bed at each height.
    pub beds: Vec<Vec<(f32, Rock)>>,
    pub basement: Rock,
    /// How the ground shapes the wind (the same the weather uses): a day's wind per cell.
    pub wind: WindShape,
    /// Ground that stays green through the dry months (marsh, shallow water table, stream banks).
    pub wet: Vec<bool>,
    /// Water class per cell per month, before floods.
    pub water: Vec<[u8; 12]>,
    /// How high water stands over each cell's ground per month, cm (the land's water level).
    pub level: Vec<[u16; 12]>,
    /// Salt in that water per month, tenths of a g/L (the land's salinity).
    pub salinity: Vec<[u16; 12]>,
    /// The salt is soda (alkaline), not common salt.
    pub soda: Vec<bool>,
    /// Brook current by month, 0 for standing water or a dry bed, 255 at peak flow.
    pub current: Vec<[u8; 12]>,
    /// How green the valley's cover is in each month, 0..=255, lagging the rain and warmth.
    pub season_green: [u8; 12],
}

impl Scene {
    pub fn new(land: &Land) -> Self {
        let n = land.size();
        let cells = n * n;
        let s = &land.soil;
        let w = &land.water;

        let side: Vec<[u8; 3]> = land.rock.iter().map(|&r| rock_colour(r)).collect();
        let top = (0..cells)
            .map(|i| {
                let rock = f3(side[i]);
                let soil = match s.kind[i] {
                    SoilKind::SodaCrust => [226.0, 220.0, 204.0],
                    SoilKind::SaltCrust => [240.0, 236.0, 224.0],
                    _ if s.salt[i] >= 150 => [240.0, 236.0, 224.0],
                    SoilKind::Peat => [74.0, 56.0, 40.0],
                    // Iron rusted red; richer is deeper red.
                    SoilKind::RedEarth => mix(
                        [198.0, 92.0, 52.0],
                        [158.0, 60.0, 36.0],
                        s.fertility[i] as f64 / 200.0,
                    ),
                    // Black cotton soil: near black, a little warmer where it holds less clay.
                    SoilKind::BlackClay => mix(
                        [84.0, 72.0, 62.0],
                        [52.0, 46.0, 42.0],
                        s.clay[i] as f64 / 70.0,
                    ),
                    // Grey-brown silt the floods laid.
                    SoilKind::RiverSilt => [146.0, 128.0, 104.0],
                    // Pale lime showing through a thin soil.
                    SoilKind::Calcrete => [212.0, 198.0, 168.0],
                    SoilKind::Sand => [208.0, 192.0, 150.0],
                    SoilKind::Thin | SoilKind::Loam => {
                        // Sandy and poor is pale, rich loam is dark brown, clay is reddish.
                        let fert = s.fertility[i] as f64 / 200.0;
                        let base = mix([200.0, 184.0, 150.0], [118.0, 98.0, 76.0], fert);
                        mix(base, [160.0, 112.0, 88.0], s.clay[i] as f64 / 100.0 * 0.3)
                    }
                };
                // Thin soil lets the rock show through.
                u3(mix(rock, soil, s.depth[i] as f64 / 40.0))
            })
            .collect();

        let wet: Vec<bool> = (0..cells)
            .map(|i| we_world::cell::stays_green(land, i))
            .collect();

        let water: Vec<[u8; 12]> = (0..cells)
            .map(|i| {
                std::array::from_fn(|m| {
                    if w.is(i, kind::POND) && w.level[i][m] > 0 {
                        // Standing water as deep as it is this month: ponds shrink in the dry.
                        let d = (w.level[i][m] as u32 / 4).min(127) as u8;
                        water_class::OPEN + d
                    } else if w.is(i, kind::SALT) {
                        water_class::SALT
                    } else if w.is(i, kind::POND) {
                        // A pond's floor left bare as it shrank.
                        water_class::DRY_BED
                    } else if w.is(i, kind::STREAM) {
                        let f = w.flow[i][m];
                        if w.level[i][m] == 0 {
                            // No flow, or a trickle that sinks into its sand before it covers it.
                            water_class::DRY_BED
                        } else {
                            // Square root so small streams still show.
                            let v = ((f as f64).sqrt() * 6.0).min(127.0) as u8;
                            water_class::OPEN + v
                        }
                    } else if w.is(i, kind::MARSH) {
                        water_class::MARSH
                    } else {
                        water_class::DRY
                    }
                })
            })
            .collect();

        let cover = (0..cells)
            .map(|i| {
                if w.is(i, kind::POND | kind::SALT | kind::STREAM) || s.salt[i] >= 150 {
                    return 0;
                }
                if s.depth[i] < 5 {
                    return 0;
                }
                let depth = (s.depth[i] as f64 / 25.0).min(1.0);
                let fert = (s.fertility[i] as f64 / 120.0).min(1.0);
                let damp = if wet[i] { 1.0 } else { 0.85 };
                (255.0 * (0.3 + 0.7 * depth) * (0.45 + 0.55 * fert) * damp) as u8
            })
            .collect();

        let outcrop = (0..cells)
            .map(|i| we_world::cell::bare_rock(land, i))
            .collect();

        Self {
            size: n,
            cell_m: land.config.cell_m,
            latitude: land.config.latitude,
            daylight: land.climate.daylight,
            outcrop,
            spring: (0..cells).map(|i| w.is(i, kind::SPRING)).collect(),
            fault: (0..cells)
                .map(|i| land.has(i, we_world::land::flag::FAULT))
                .collect(),
            beds: land
                .beds
                .iter()
                .map(|b| b.iter().map(|&(cm, r)| (cm as f32 / 100.0, r)).collect())
                .collect(),
            basement: land.basement,
            wind: WindShape::new(land),
            level: w.level.clone(),
            salinity: w.salinity.clone(),
            soda: (0..cells).map(|i| w.is(i, kind::SODA)).collect(),
            height: land.elevation.iter().map(|&e| e as f32 / 100.0).collect(),
            top,
            soil: s.kind.iter().map(|&k| k as u8).collect(),
            side,
            cover,
            wet,
            water,
            // The frame packs both pond depth and discharge into one byte and clips
            // high flows. Keep a separate seasonal speed for the moving surface.
            current: (0..cells)
                .map(|i| {
                    if !w.is(i, kind::STREAM) || w.is(i, kind::POND) {
                        return [0; 12];
                    }
                    let peak = w.flow[i].iter().copied().max().unwrap_or(0).max(1);
                    w.flow[i].map(|f| (255.0 * (f as f64 / peak as f64).sqrt()).round() as u8)
                })
                .collect(),
            season_green: season_green(land),
        }
    }

    /// The RGBA texture for one recorded day (see the crate docs for the channels).
    pub fn frame(&self, day: &Day) -> Vec<u8> {
        let cells = self.size * self.size;
        let mut out = vec![0u8; cells * 4];
        let m = day.month as usize;
        // Blend this month's greenness into the next one's through the month.
        let t = (day.day % DAYS_PER_MONTH) as f64 / DAYS_PER_MONTH as f64;
        let g0 = self.season_green[m] as f64;
        let g1 = self.season_green[(m + 1) % 12] as f64;
        let mut season = g0 + (g1 - g0) * t;
        if day.drought {
            season *= 0.6;
        }
        let mut burn = day.burn.iter();
        let mut flood = day.flood.iter();
        let plants = day
            .plants
            .as_ref()
            .map(|p| (p.ground.iter(), p.green.iter()));
        let (mut ground, mut leaf) = match plants {
            Some((g, l)) => (Some(g), Some(l)),
            None => (None, None),
        };
        for i in 0..cells {
            let mut water = self.water[i][m];
            if flood.next().unwrap_or(0) > 0 && water < water_class::OPEN {
                water = water_class::FLOOD;
            }
            let green = if self.wet[i] {
                season.max(215.0)
            } else {
                season
            };
            let o = i * 4;
            out[o] = self.cover[i];
            out[o + 1] = water;
            out[o + 2] = burn.next().unwrap_or(0);
            out[o + 3] = green.clamp(0.0, 255.0) as u8;
            if let (Some(g), Some(l)) = (ground.as_mut(), leaf.as_mut()) {
                out[o] = g.next().unwrap_or(0);
                out[o + 3] = l.next().unwrap_or(0);
            }
        }
        out
    }
}

impl Scene {
    /// Bushes and trees standing on the land on a recorded day: on each cell, the commonest
    /// kind of the bush layer and of the canopy, where it covers at least a sixth of the cell.
    /// Empty without plants.
    pub fn stands(&self, day: &Day) -> Vec<Stand> {
        let Some(p) = &day.plants else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let min = 255 / 6;
        let cover: Vec<Vec<u8>> = p.cover.iter().map(|r| r.iter().collect()).collect();
        #[allow(clippy::needless_range_loop)] // `i` indexes every kind's field
        for i in 0..self.size * self.size {
            for layer in [Layer::Shrub, Layer::Canopy] {
                // The commonest kind of the layer; on a tie, the first in kind order.
                let (kind, size) = ALL.iter().filter(|k| k.traits().layer == layer).fold(
                    (None, 0u8),
                    |best, &k| {
                        let v = cover[k as usize][i];
                        if v > best.1 { (Some(k), v) } else { best }
                    },
                );
                if let Some(kind) = kind.filter(|_| size >= min) {
                    out.push(Stand {
                        cell: i as u32,
                        kind,
                        size,
                    });
                }
            }
        }
        out
    }
}

/// A bush or a tree on a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stand {
    pub cell: u32,
    pub kind: Kind,
    /// How much of the cell it covers, 0..=255.
    pub size: u8,
}

/// The plants of one recorded day, one byte per cell per field. Days in a row with the same
/// plants share one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlantFrame {
    /// The whole ground layer (grasses, sedges, reeds, herbs), 0..=255.
    pub ground: Rle,
    /// How green the ground layer is, 0 dry gold to 255 lush: curing grasses by how dry they
    /// stand, the rest green.
    pub green: Rle,
    /// Reeds alone (also counted in `ground`), 0..=255: they stand taller than grass.
    pub reed: Rle,
    /// Share of each kind's leaves on (0..=255) and whether they are turning, by kind order.
    pub leafing: [u8; KINDS],
    pub turning: [bool; KINDS],
    /// Cover of each kind, 0..=255, by kind order.
    pub cover: [Rle; KINDS],
    /// Mean age of each kind's plants per cell, whole years (255 and more read as 255), by
    /// kind order.
    pub age: [Rle; KINDS],
}

// Arrays this long have no derived `Default`.
impl Default for PlantFrame {
    fn default() -> Self {
        Self {
            ground: Rle::default(),
            green: Rle::default(),
            reed: Rle::default(),
            leafing: [0; KINDS],
            turning: [false; KINDS],
            cover: std::array::from_fn(|_| Rle::default()),
            age: std::array::from_fn(|_| Rle::default()),
        }
    }
}

impl PlantFrame {
    pub fn new(p: &Plants) -> Self {
        let n = p.water.len();
        let b = |v: u32| (v * 255 / FULL as u32).min(255) as u8;
        let ground: Vec<u8> = (0..n)
            .map(|i| b(p.layer(Layer::Ground, i) as u32))
            .collect();
        let green: Vec<u8> = (0..n)
            .map(|i| {
                let (mut all, mut fresh) = (0u32, 0u32);
                for k in ALL.iter().filter(|k| k.traits().layer == Layer::Ground) {
                    let c = p.get(*k, i) as u32;
                    all += c;
                    fresh += if k.traits().cures {
                        c * (255 - p.dry[i] as u32)
                    } else {
                        c * 255
                    };
                }
                fresh.checked_div(all).unwrap_or(255 - p.dry[i] as u32) as u8
            })
            .collect();
        let kind =
            |k: Kind| Rle::encode(&(0..n).map(|i| b(p.get(k, i) as u32)).collect::<Vec<_>>());
        Self {
            ground: Rle::encode(&ground),
            green: Rle::encode(&green),
            reed: kind(Kind::Reed),
            leafing: p.leafing,
            turning: p.turning,
            cover: ALL.map(kind),
            age: std::array::from_fn(|k| {
                Rle::encode(
                    &(0..n)
                        .map(|i| (p.age[k][i] / DAYS_PER_YEAR).min(255) as u8)
                        .collect::<Vec<_>>(),
                )
            }),
        }
    }
}

/// Greenness of the cover in each month: plants grow where it is both warm and wet enough,
/// and green up or brown off over a couple of months, not overnight.
fn season_green(land: &Land) -> [u8; 12] {
    let n = land.size() * land.size();
    let k = n as f64;
    let mut grow = [0.0f64; 12];
    let pet_year = (0..n).map(|i| land.climate.pet[i] as f64).sum::<f64>() / k;
    for (m, g) in grow.iter_mut().enumerate() {
        let temp = (0..n)
            .map(|i| land.climate.month_temp(i, m) as f64)
            .sum::<f64>()
            / k
            / 10.0;
        let rain = (0..n)
            .map(|i| land.climate.month_rain(i, m) as f64)
            .sum::<f64>()
            / k;
        let warmth = ((temp - 3.0) / 12.0).clamp(0.0, 1.0);
        let pet = pet_year / 12.0 * (0.3 + 1.4 * warmth);
        let moist = (rain / pet.max(1.0)).clamp(0.0, 1.0);
        *g = warmth.max(0.15) * moist;
    }
    // Lag: run the year round a few times so December feeds January.
    let mut g = [0.5f64; 12];
    for _ in 0..4 {
        for m in 0..12 {
            let prev = g[(m + 11) % 12];
            g[m] = prev * 0.45 + grow[m] * 0.55;
        }
    }
    let lo = g.iter().cloned().fold(f64::MAX, f64::min);
    let hi = g.iter().cloned().fold(f64::MIN, f64::max);
    std::array::from_fn(|m| {
        let t = if hi - lo < 1e-6 {
            0.5
        } else {
            (g[m] - lo) / (hi - lo)
        };
        (40.0 + 210.0 * t) as u8
    })
}

/// Runs of equal bytes: `(count, value)`. Burn maps are mostly zeros.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rle(pub Vec<(u16, u8)>);

impl Rle {
    pub fn encode(bytes: &[u8]) -> Self {
        let mut runs: Vec<(u16, u8)> = Vec::new();
        for &b in bytes {
            match runs.last_mut() {
                Some((c, v)) if *v == b && *c < u16::MAX => *c += 1,
                _ => runs.push((1, b)),
            }
        }
        Self(runs)
    }

    pub fn iter(&self) -> impl Iterator<Item = u8> + '_ {
        self.0
            .iter()
            .flat_map(|&(c, v)| std::iter::repeat_n(v, c as usize))
    }
}

/// One recorded day.
#[derive(Clone, Debug, Default)]
pub struct Day {
    /// Days since the world began.
    pub day: u32,
    /// 0 = January.
    pub month: u32,
    /// Tenths of °C.
    pub temperature: i32,
    /// Tenths of mm.
    pub rain: u32,
    /// Tenths of m/s.
    pub wind: u32,
    /// 0 = north, 2 = east, 4 = south, 6 = west.
    pub wind_from: u8,
    pub storm: bool,
    pub drought: bool,
    pub dry_days: u32,
    /// How high the streams stand over their normal level, cm: today's flood, or the last one
    /// draining away.
    pub flood_cm: u32,
    /// Flood water standing on each cell, cm (255 and more read as 255).
    pub flood: Rle,
    /// Cells fire ran through today: still burning (255) or burnt out today (1). A grass fire's
    /// head crosses a small map within hours, so most of a day's fire is already out by its end.
    pub burning: u32,
    pub burn: Rle,
    /// Snow lying on each cell, mm of water (255 and more read as 255).
    pub snow: Rle,
    /// Ice on water per cell, cm (capped at 255).
    pub ice: Rle,
    /// Dust the wind lifts off each cell, 0..=255.
    pub dust: Rle,
    /// Dust hanging in the valley's air, 0..=1000.
    pub haze: u32,
    /// Volcanic ash lying on each cell, mm (255 and more read as 255).
    pub ash: Rle,
    /// Sunlight the ash in the air takes, permille.
    pub ash_sky: u32,
    /// Share of the sky under cloud, permille.
    pub cloud: u32,
    /// Cloud base above the valley floor, m.
    pub cloud_base: u32,
    pub events: Vec<WeatherEvent>,
    /// The plants that day, if the world has them.
    pub plants: Option<Arc<PlantFrame>>,
    /// Where each animal on the land was at each hour of the day.
    pub animals: Vec<Spot>,
    /// Each carcass at each hour of the day.
    pub carcasses: Vec<CarcassSpot>,
    /// What happened to the animals that day: arrivals, departures, births, deaths, hunts.
    pub animal_events: Vec<AnimalEvent>,
    /// The people that day, if the world has them (see [`people`]).
    pub people: Option<Arc<people::PeopleDay>>,
}

/// Every day the sim has run, in order, so a view can show any of them.
#[derive(Clone, Debug, Default)]
pub struct History {
    pub days: Vec<Day>,
}

impl History {
    /// Record the weather's current day (and the plants, if any). Call once per new day.
    pub fn record(&mut self, w: &Weather, plants: Option<&Plants>) {
        let plants = plants.map(|p| {
            let f = PlantFrame::new(p);
            match self.days.last().and_then(|d| d.plants.clone()) {
                Some(last) if *last == f => last,
                _ => Arc::new(f),
            }
        });
        self.days.push(Day {
            day: w.day,
            month: w.month,
            temperature: w.temperature,
            rain: w.rain,
            wind: w.wind,
            wind_from: w.wind_from,
            storm: w.storm,
            drought: w.drought,
            dry_days: w.dry_days,
            flood_cm: w.flood_rise,
            flood: Rle::encode(
                &w.flood
                    .iter()
                    .map(|&d| d.min(255) as u8)
                    .collect::<Vec<_>>(),
            ),
            burning: w.burn.iter().filter(|&&b| b == 255 || b == 1).count() as u32,
            burn: Rle::encode(&w.burn),
            snow: Rle::encode(&w.snow.iter().map(|&d| d.min(255) as u8).collect::<Vec<_>>()),
            ice: Rle::encode(&w.ice),
            dust: Rle::encode(&w.dust),
            haze: w.haze,
            ash: Rle::encode(
                &(0..w.ash.lying.len())
                    .map(|i| w.ash.lying_mm(i).round().min(255.0) as u8)
                    .collect::<Vec<_>>(),
            ),
            ash_sky: w.ash.sky,
            cloud: w.cloud,
            cloud_base: w.cloud_base,
            events: w.events.clone(),
            plants,
            animals: Vec::new(),
            carcasses: Vec::new(),
            animal_events: Vec::new(),
            people: None,
        });
    }

    /// Add the animals to the days just recorded. A day is recorded as it begins, so its
    /// animals so far are only its first hour; the whole of it goes on with the next day's
    /// record, onto the day before. Views copying days out should copy the last one again.
    pub fn record_animals(&mut self, a: &Animals) {
        let n = self.days.len();
        if n >= 2 {
            let d = &mut self.days[n - 2];
            d.animals = a.yesterday_spots.clone();
            d.carcasses = a.yesterday_carcass_spots.clone();
            d.animal_events = a.yesterday_events.clone();
        }
        if let Some(d) = self.days.last_mut() {
            d.animals = a.spots.clone();
            d.carcasses = a.carcass_spots.clone();
            d.animal_events = a.events.clone();
        }
    }

    pub fn len(&self) -> usize {
        self.days.len()
    }

    pub fn is_empty(&self) -> bool {
        self.days.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use we_core::prelude::*;
    use we_world::land::LandPlugin;
    use we_world::weather::WeatherPlugin;

    #[test]
    fn rle_round_trips() {
        let mut v = vec![0u8; 5000];
        v[10] = 255;
        v[11] = 255;
        v[4000..4100].fill(7);
        let r = Rle::encode(&v);
        assert!(r.0.len() < 10);
        assert_eq!(r.iter().collect::<Vec<_>>(), v);
    }

    #[test]
    fn a_year_of_frames() {
        let mut sim: Sim<NoGame> = SimBuilder::new(3)
            .add_plugin(LandPlugin::default())
            .add_plugin(WeatherPlugin::default())
            .build();
        let land = sim.world().resource::<Land>();
        let scene = Scene::new(land);
        assert_eq!(scene.latitude, land.config.latitude);
        assert_eq!(scene.daylight, land.climate.daylight);
        let n = scene.size;
        assert_eq!(scene.height.len(), n * n);
        // The stream shows as open water in the wettest month.
        assert!(
            scene
                .water
                .iter()
                .any(|w| w.iter().any(|&c| c >= water_class::OPEN))
        );
        let mut h = History::default();
        let per_day = 24;
        for _ in 0..360 {
            sim.run(per_day);
            h.record(sim.world().resource::<Weather>(), None);
        }
        assert_eq!(h.len(), 360);
        let f = scene.frame(&h.days[100]);
        assert_eq!(f.len(), n * n * 4);
        // The ground is greener in some months than others.
        let lo = scene.season_green.iter().min().unwrap();
        let hi = scene.season_green.iter().max().unwrap();
        assert!(hi - lo > 100, "{:?}", scene.season_green);
    }

    #[test]
    fn brook_slows_in_dry_months_and_ponds_stay_still() {
        let sim: Sim<NoGame> = SimBuilder::new(3).add_plugin(LandPlugin::default()).build();
        let mut land = sim.world().resource::<Land>().clone();
        land.water.kind[0] = kind::STREAM;
        land.water.kind[1] = kind::POND;
        land.water.flow[0] = [0; 12];
        land.water.flow[0][1] = 500;
        land.water.flow[0][2] = 2000;
        land.water.flow[1] = [500; 12];
        let scene = Scene::new(&land);
        assert_eq!(&scene.current[0][..3], &[0, 128, 255]);
        assert_eq!(scene.current[1], [0; 12]);
    }

    #[test]
    fn plants_show_as_ground_cover_and_stands() {
        use we_world::life::plants::{PlantsConfig, PlantsPlugin};
        let mut sim: Sim<NoGame> = SimBuilder::new(3)
            .add_plugin(LandPlugin {
                config: we_world::land::LandConfig {
                    size: 48,
                    erosion_steps: 30,
                    ..Default::default()
                },
            })
            .add_plugin(WeatherPlugin::default())
            .add_plugin(PlantsPlugin {
                config: PlantsConfig { spin_up_years: 30 },
            })
            .build();
        let scene = Scene::new(sim.world().resource::<Land>());
        let mut h = History::default();
        for _ in 0..30 {
            sim.run(24);
            let w = sim.world().resource::<Weather>();
            h.record(w, sim.world().get_resource::<Plants>());
        }
        // Plants grow every few days; leaves turn day by day while a season changes. A day
        // with nothing new shares the day before's frame.
        let pairs = || {
            h.days
                .windows(2)
                .map(|d| (d[0].plants.clone().unwrap(), d[1].plants.clone().unwrap()))
        };
        for (a, b) in pairs() {
            assert_eq!(*a == *b, Arc::ptr_eq(&a, &b));
        }
        let grew = pairs().filter(|(a, b)| a.cover != b.cover).count();
        assert!((3..15).contains(&grew), "{grew}");
        let stands = scene.stands(&h.days[29]);
        assert!(stands.iter().any(|s| s.kind == Kind::Oak), "oaks");
        assert!(stands.iter().any(|s| s.kind == Kind::Shrub), "scrub");
        let f = scene.frame(&h.days[29]);
        let covered = f.chunks(4).filter(|t| t[0] > 128).count();
        assert!(covered > scene.size * scene.size / 3, "{covered}");
    }
}
