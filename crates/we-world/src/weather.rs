//! Weather, fire and hazards: the land's climate played out one day at a time.
//!
//! The climate says what a month is like on average; the weather is the day you actually get.
//! Each day the plugin draws whether it rains (a two-state chain, so wet days come in spells),
//! how much, how warm (the month's mean plus a drifting anomaly), the wind, and whether a storm
//! breaks. From those follow the slower things: dry spells that turn into drought, fire danger,
//! lightning that starts fires, fires that spread with the wind and uphill, floods when a heavy
//! day fills the streams, landslides where soaked soil sits on steep ground, and earthquakes on
//! the fault. Where a cell is at freezing, the day's rain falls as snow and lies until warm days
//! melt it (a degree-day melt, the usual first model of a snowpack).
//!
//! The valley is small enough to share one sky: the day's weather is one value for the whole
//! map, scaled per cell by the climate (wetter ridges get more of the same storm). Fire burns
//! the [`Fuel`] on each cell: what grows there, written by the plants when they are loaded, or
//! else the land's standing cover (what the soil and climate could carry).
//!
//! A year is 12 months of 30 days. Same determinism rule as the land: `+ - * / sqrt`, one seeded
//! stream, fixed order, integers stored.

use crate::ash::{self, Ash};
use crate::fault;
use crate::land::Land;
use crate::land::grid::Grid;
use crate::land::water::kind;
use crate::life::plants::{FULL, Layer, Plants};
use we_core::prelude::*;

pub const DAYS_PER_MONTH: u32 = 30;
pub const DAYS_PER_YEAR: u32 = 12 * DAYS_PER_MONTH;

/// Exponential quantiles at u = k/32 (k = 0..=32): `-ln(1 - u)`, with the last stop placed so
/// the tail keeps the right mean. Exact constants so every machine agrees.
const EXP_Q: [f64; 33] = [
    0.0,
    0.031749,
    0.064539,
    0.098440,
    0.133531,
    0.169899,
    0.207639,
    0.246860,
    0.287682,
    0.330242,
    0.374693,
    0.421213,
    0.470004,
    0.521297,
    0.575364,
    0.632523,
    std::f64::consts::LN_2,
    0.757686,
    0.826679,
    0.900787,
    0.980829,
    1.067841,
    1.163151,
    1.268511,
    1.386294,
    1.519826,
    1.673976,
    1.856298,
    2.079442,
    2.367124,
    2.772589,
    3.465736,
    5.465736,
];

/// A draw from an exponential distribution with mean 1.
fn exponential(rng: &mut Rng) -> f64 {
    let t = rng.unit_f32() as f64 * 32.0;
    let k = (t as usize).min(31);
    let f = t - k as f64;
    EXP_Q[k] + (EXP_Q[k + 1] - EXP_Q[k]) * f
}

/// A draw near a normal distribution with mean 0 and spread 1 (sum of four uniforms).
fn normalish(rng: &mut Rng) -> f64 {
    let s: f64 = (0..4).map(|_| rng.unit_f32() as f64).sum();
    (s - 2.0) * 1.732_050_807_568_877_2
}

/// How much one half year's rain swings against the climate's normal, beyond what the days'
/// own dice give: one standard deviation of the half year's wetness. Rain that falls day by day
/// with no memory past yesterday sums to years that are all much alike (a known failing of
/// daily weather generators: Katz and Parlange 1998, Climate Research 10: 1-9); real years are
/// wet or dry as a whole, because the oceans set whole seasons (in East Africa, El Niño and the
/// Indian Ocean dipole). Set so a year's rain varies about 28% at 550 mm, inside the 20-40%
/// that dry-country stations show (Le Houérou, Bingham and Skerbek 1988, J. Arid Environments
/// 15: 1-18), where the days alone gave 19%.
pub const SEASON_WET_SPREAD: f64 = 0.24;
/// How much of one half year's wetness carries into the next (correlation).
pub const SEASON_WET_CARRY: f64 = 0.25;
/// Days in a half year: wetness is drawn afresh on 1 January and 1 July.
const SEASON_DAYS: u32 = DAYS_PER_YEAR / 2;

/// How long a tick is. Weather changes once a day.
#[derive(Resource, Clone, Copy, Debug)]
pub struct Calendar {
    pub ticks_per_day: u32,
}

impl Default for Calendar {
    fn default() -> Self {
        Self { ticks_per_day: 24 }
    }
}

/// Something the weather did today.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeatherEvent {
    /// Lightning hit this cell.
    LightningStrike {
        cell: u32,
    },
    /// A fire started here (from lightning on dry ground).
    FireStarted {
        cell: u32,
    },
    /// A grass fire burning in the country beyond the map ran in across its upwind edge,
    /// catching this many edge cells.
    FireArrived {
        cells: u32,
    },
    /// Streams burst their banks: this many cells under water, rising this high (cm).
    Flood {
        cells: u32,
        rise_cm: u32,
    },
    /// Soaked or shaken soil slid from one cell to the next.
    Landslide {
        from: u32,
        to: u32,
    },
    /// The ground shook. Magnitude times ten.
    Quake {
        cell: u32,
        magnitude: u32,
    },
    DroughtBegan,
    DroughtEnded,
    /// The wind lifted dust off this many cells of dry, bare ground.
    DustStorm {
        cells: u32,
    },
    /// Ash from a volcano beyond the map fell on the land, this deep (tenths of mm). Card
    /// games know it as `ash_fall`.
    AshFall {
        tenths_mm: u32,
    },
    /// A quake broke the ground along the fault: the low side dropped this far against the
    /// high side (cm), and this many cells newly carry springs.
    FaultSlip {
        offset_cm: u32,
        new_springs: u32,
    },
}

impl WeatherEvent {
    /// The event's name as games and card sets know it.
    pub fn key(&self) -> &'static str {
        match self {
            WeatherEvent::LightningStrike { .. } => "lightning_strike",
            WeatherEvent::FireStarted { .. } => "fire_started",
            WeatherEvent::FireArrived { .. } => "fire_arrived",
            WeatherEvent::Flood { .. } => "flood",
            WeatherEvent::Landslide { .. } => "landslide",
            WeatherEvent::Quake { .. } => "quake",
            WeatherEvent::DroughtBegan => "drought_began",
            WeatherEvent::DroughtEnded => "drought_ended",
            WeatherEvent::AshFall { .. } => "ash_fall",
            WeatherEvent::FaultSlip { .. } => "fault_slip",
            WeatherEvent::DustStorm { .. } => "dust_storm",
        }
    }
}

/// What games can push on: shifts added to the day's odds. Zero is the land's own weather.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct WeatherBias {
    /// Rain amount, permille (+500 is half as much again).
    pub rain: i32,
    /// Chance a wet day turns stormy, permille points.
    pub storm_chance: i32,
    /// Wind speed, tenths of m/s.
    pub wind: i32,
    /// Temperature, tenths of °C.
    pub temperature: i32,
    /// How readily fire spreads, permille (+1000 is twice as fast).
    pub fire_spread: i32,
    /// Chance of an ash fall, permille (+1000 is twice as often). Only where there are
    /// volcanoes to send it.
    pub ash_fall: i32,
    /// Chance of a quake on the fault, permille (+1000 is twice as often). Only where there
    /// is a fault.
    pub quake: i32,
}

/// Today's weather and the state it carries from day to day.
#[derive(Resource, Clone, Debug, Default)]
pub struct Weather {
    /// Days since the world began.
    pub day: u32,
    /// 0 = January.
    pub month: u32,
    /// Mean temperature over the valley today, tenths of °C.
    pub temperature: i32,
    /// Rain over the valley today, tenths of mm (each cell gets this scaled by its climate).
    pub rain: u32,
    /// Where the wind blows from: 0 = north, 2 = east, 4 = south, 6 = west.
    pub wind_from: u8,
    /// Wind speed, tenths of m/s.
    pub wind: u32,
    /// Chance today's rain came with a storm, permille.
    pub storm_chance: u32,
    pub storm: bool,
    /// How readily fire would spread today, 0..=255.
    pub fire_spread: u32,
    /// Days in a row without rain.
    pub dry_days: u32,
    /// Rain over the last 90 days against normal, permille.
    pub rain_90: u32,
    pub drought: bool,
    /// Share of the sky under cloud today, permille. See [`clouds`].
    pub cloud: u32,
    /// How high the cloud base stands above the valley floor today, m: where air rising off
    /// the warm ground cools to its dew point.
    pub cloud_base: u32,
    /// Drifting temperature anomaly, tenths of °C.
    anomaly: i32,
    /// How wet this half year runs against the climate's normal, permille (1000 normal).
    /// See [`SEASON_WET_SPREAD`].
    pub season_wet: u32,
    /// The draw behind `season_wet`, thousandths of a standard deviation: it carries a little
    /// from one half year to the next.
    season_z: i32,
    wet: bool,
    recent: Vec<u32>,
    /// Per cell: 0 unburnt, 255 burning now, otherwise days since it burned, counting from 1
    /// on the day it burned (back to 0 after 240 days). A scar can burn again once something
    /// has grown back on it.
    pub burn: Vec<u8>,
    /// Per cell: snow lying on the ground, as the water it holds, mm.
    pub snow: Vec<u16>,
    /// Per cell: water reaching the ground today, tenths of mm: the rain that fell as rain,
    /// plus snowmelt. Snowfall waits in the snowpack instead.
    pub water_in: Vec<u16>,
    /// Per cell: ice on standing or running water, cm. Grows with frost (thicker ice grows
    /// slower), melts in the warmth. Only means something where there is water.
    pub ice: Vec<u8>,
    /// Snowmelt today, mm, averaged over the map.
    pub melt_mm: u32,
    /// Per cell: today's wind near the ground, tenths of m/s: the valley's wind, slowed in
    /// the lee of higher ground upwind and quickened on crests. It blows from `wind_from`.
    /// Whatever the wind moves (fire, dust, smoke, swaying plants) reads it from here.
    pub wind_here: Vec<u16>,
    /// Per cell: dust the wind lifts off the ground today, 0..=255. Needs dry, loose, fine
    /// soil that plants, snow or water don't cover, and wind past the speed that starts
    /// grains moving.
    pub dust: Vec<u8>,
    /// Dust hanging in the valley's air, 0..=1000: what today's wind lifts, settling out over
    /// a few calm days and washed down by rain.
    pub haze: u32,
    /// How high the streams stand over their normal level, cm: today's flood, or the last one
    /// draining away (about half each day).
    pub flood_rise: u32,
    /// Per cell: flood water standing on the ground, cm (0 dry). Reaches every cell standing
    /// less than [`Weather::flood_rise`] above its stream, scaled by the cell's share of the
    /// rain; the stream itself is not flood.
    pub flood: Vec<u16>,
    /// Volcanic ash in the air, on the ground and in the soil.
    pub ash: Ash,
    /// What happened today.
    pub events: Vec<WeatherEvent>,
}

impl Weather {
    pub fn is_burning(&self, i: usize) -> bool {
        self.burn[i] == 255
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        h.u32(self.day);
        h.i32(self.temperature);
        h.u32(self.rain);
        h.u8(self.wind_from);
        h.u32(self.wind);
        h.u32(self.storm_chance);
        h.u8(self.storm as u8);
        h.u32(self.fire_spread);
        h.u32(self.dry_days);
        h.u32(self.rain_90);
        h.u8(self.drought as u8);
        h.i32(self.anomaly);
        h.u32(self.season_wet);
        h.i32(self.season_z);
        h.u8(self.wet as u8);
        for r in &self.recent {
            h.u32(*r);
        }
        h.write(&self.burn);
        for d in &self.water_in {
            h.u32(*d as u32);
        }
        h.write(&self.ice);
        h.u32(self.melt_mm);
        for v in &self.wind_here {
            h.u32(*v as u32);
        }
        h.write(&self.dust);
        h.u32(self.haze);
        h.u32(self.flood_rise);
        for d in &self.flood {
            h.u32(*d as u32);
        }
        for d in &self.snow {
            h.u32(*d as u32);
        }
        self.ash.hash_into(h);
        h.u64(self.events.len() as u64);
        for e in &self.events {
            h.str(&format!("{e:?}"));
        }
    }
}

/// What there is to burn on each cell, 0..=255. Starts as the land's [`standing_cover`];
/// whatever grows on the land overwrites it as it grows, dries out and burns.
#[derive(Resource, Clone, Debug)]
pub struct Fuel(pub Vec<u8>);

/// What fire has to burn on each cell with nothing growing yet, 0..=255: the cover the soil and climate could carry
/// (grass and scrub burn best where it is neither wet nor desert).
pub fn standing_cover(land: &Land, i: usize) -> u32 {
    if land.is_sea(i) || land.water.is(i, kind::STREAM | kind::POND | kind::MARSH) {
        return 0;
    }
    let s = &land.soil;
    if s.depth[i] < 5 {
        return 0;
    }
    let aridity = land.climate.aridity(i) as f64 / 1000.0;
    // Too dry: sparse. Too wet: green and hard to light.
    let dryness = if aridity < 0.6 {
        aridity / 0.6
    } else {
        (1.6 - aridity).clamp(0.3, 1.0)
    };
    let grow = (s.fertility[i] as f64 / 120.0).min(1.0);
    (255.0 * dryness * (0.3 + 0.7 * grow)) as u32
}

/// Marker for the weather's random stream.
pub struct WeatherStream;

/// Marker for the dice that fires throw (whether a strike catches, how a fire spreads). Kept
/// apart from the sky's dice: fires draw more or fewer dice as the fuel changes, and on one
/// stream that would change the rain that follows.
#[derive(Clone, Copy, Debug, Default)]
pub struct FireStream;

/// Valley means of the climate, worked out once.
#[derive(Resource, Clone, Debug)]
struct ValleyClimate {
    /// Mean rain each month, tenths of mm.
    rain: [f64; 12],
    /// Mean temperature each month, tenths of °C.
    temp: [f64; 12],
    /// Each cell's rain against the valley mean.
    share: Vec<f64>,
    /// Each cell's temperature against the valley mean, each month, tenths of °C (height and
    /// slope: high ground is colder).
    warmth: Vec<[i16; 12]>,
    /// Cells on the fault, where quakes start.
    faults: Vec<usize>,
    /// Felt quakes (magnitude 4 and up) on the fault per 50 years: one, plus one for every
    /// 10 m the fault has already thrown the ground (a tall scarp is a fault that moves often).
    quakes_per_50_years: u32,
    /// Where the wind mostly comes from: the west (6) in the middle latitudes, the east (2)
    /// in the tropics, where the trade winds blow toward the equator's rising air.
    prevailing: u8,
}

/// How the ground shapes the wind: each cell's exposure to wind from each of the eight
/// directions, hundredths: under 100 in the lee of higher ground, over 100 on a crest. Fixed
/// for a land; the one place the valley's wind becomes a cell's wind.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct WindShape {
    pub exposure: Vec<[u8; 8]>,
}

impl WindShape {
    pub fn new(land: &Land) -> Self {
        Self {
            exposure: exposure(land),
        }
    }

    /// The wind near the ground at cell `i`, tenths of m/s, when the valley's wind is `wind`
    /// (tenths of m/s) from compass direction `from`.
    pub fn at(&self, i: usize, wind: u32, from: u8) -> u16 {
        (wind * self.exposure[i][from as usize % 8] as u32 / 100).min(u16::MAX as u32) as u16
    }
}

/// How exposed each cell is to wind from each direction (Winstral's upwind slope): look up to
/// about 100 m upwind for the steepest rise above the cell. Ground rising upwind shelters it;
/// a cell standing above everything upwind catches more.
fn exposure(land: &Land) -> Vec<[u8; 8]> {
    let n = land.size();
    let cell = land.config.cell_m as f64;
    let reach = ((100.0 / cell).round() as i32).clamp(2, 25);
    // Step toward where the wind comes from, by compass index (y grows southward).
    const STEP: [(i32, i32); 8] = [
        (0, -1),
        (1, -1),
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
    ];
    (0..n * n)
        .map(|i| {
            let (x, y) = ((i % n) as i32, (i / n) as i32);
            let h = land.height_m(i);
            std::array::from_fn(|d| {
                let (dx, dy) = STEP[d];
                let mut rise = f64::MIN;
                for k in 1..=reach {
                    let (ux, uy) = (x + dx * k, y + dy * k);
                    if ux < 0 || uy < 0 || ux >= n as i32 || uy >= n as i32 {
                        break;
                    }
                    let run = k as f64 * cell * if dx != 0 && dy != 0 { 1.414 } else { 1.0 };
                    rise = rise.max((land.height_m(uy as usize * n + ux as usize) - h) / run);
                }
                let e = if rise == f64::MIN {
                    1.0
                } else if rise > 0.0 {
                    (1.0 - 2.5 * rise).max(0.25)
                } else {
                    1.0 + (-rise).min(0.25) * 1.6
                };
                (e * 100.0).round() as u8
            })
        })
        .collect()
}

fn valley_climate(land: &Land) -> ValleyClimate {
    let n = land.size() * land.size();
    let cells: Vec<usize> = (0..n).filter(|&i| !land.is_sea(i)).collect();
    let k = cells.len().max(1) as f64;
    let mut rain = [0.0; 12];
    let mut temp = [0.0; 12];
    for m in 0..12 {
        rain[m] = cells
            .iter()
            .map(|&i| land.climate.month_rain(i, m) as f64)
            .sum::<f64>()
            * 10.0
            / k;
        temp[m] = cells
            .iter()
            .map(|&i| land.climate.month_temp(i, m) as f64)
            .sum::<f64>()
            / k;
    }
    let mean_rain = cells
        .iter()
        .map(|&i| land.climate.rain[i] as f64)
        .sum::<f64>()
        / k;
    ValleyClimate {
        rain,
        temp,
        share: (0..n)
            .map(|i| land.climate.rain[i] as f64 / mean_rain.max(1.0))
            .collect(),
        warmth: (0..n)
            .map(|i| {
                std::array::from_fn(|m| {
                    (land.climate.month_temp(i, m) as f64 - temp[m]).round() as i16
                })
            })
            .collect(),
        faults: (0..n)
            .filter(|&i| land.has(i, crate::land::flag::FAULT))
            .collect(),
        quakes_per_50_years: 1 + (fault::throw_m(land) / 10.0) as u32,
        prevailing: if land.config.latitude < 28 { 2 } else { 6 },
    }
}

/// The weather settings.
#[derive(Clone, Debug, Default)]
pub struct WeatherPlugin {
    pub calendar: Calendar,
}

impl WeatherPlugin {
    pub const NAME: &'static str = "we.weather";
}

impl Plugin for WeatherPlugin {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn build(&self, app: &mut SimApp) {
        let rng = app.stream(Self::NAME);
        let land = app
            .world_mut()
            .get_resource::<Land>()
            .expect("WeatherPlugin needs LandPlugin added first");
        let vc = valley_climate(land);
        let shape = WindShape::new(land);
        let n = land.size() * land.size();
        let fuel = Fuel(
            (0..n)
                .map(|i| standing_cover(land, i).min(255) as u8)
                .collect(),
        );
        let weather = Weather {
            burn: vec![0; n],
            snow: vec![0; n],
            water_in: vec![0; n],
            ice: vec![0; n],
            wind_here: vec![0; n],
            dust: vec![0; n],
            flood: vec![0; n],
            ash: Ash::new(land),
            rain_90: 1000,
            ..Default::default()
        };
        let fire_rng = app.stream("we.weather.fire");
        app.insert_resource(Stream::<WeatherStream>::new(rng))
            .insert_resource(Stream::<FireStream>::new(fire_rng))
            .insert_resource(vc)
            .insert_resource(shape)
            .insert_resource(fuel)
            .insert_resource(self.calendar)
            .insert_resource(WeatherBias::default())
            .insert_resource(weather)
            .add_systems(Phase::World, next_day);
    }

    fn hash_state(&self, world: &mut World, h: &mut StateHasher) {
        for s in world.resource::<Stream<WeatherStream>>().rng.state() {
            h.u64(s);
        }
        for s in world.resource::<Stream<FireStream>>().rng.state() {
            h.u64(s);
        }
        world.resource::<Weather>().hash_into(h);
    }
}

#[allow(clippy::too_many_arguments)]
fn next_day(
    tick: Res<Tick>,
    calendar: Res<Calendar>,
    bias: Res<WeatherBias>,
    vc: Res<ValleyClimate>,
    shape: Res<WindShape>,
    fuel: Res<Fuel>,
    plants: Option<Res<Plants>>,
    mut stream: ResMut<Stream<WeatherStream>>,
    mut fire_stream: ResMut<Stream<FireStream>>,
    mut weather: ResMut<Weather>,
    mut land: ResMut<Land>,
) {
    if !tick.0.is_multiple_of(calendar.ticks_per_day.max(1) as u64) {
        return;
    }
    let rng = &mut stream.rng;
    let fire_rng = &mut fire_stream.rng;
    let w = &mut *weather;
    let land = &mut *land;
    if tick.0 > 0 {
        w.day += 1;
    }
    w.events.clear();
    let month = (w.day / DAYS_PER_MONTH) % 12;
    w.month = month;
    let m = month as usize;

    // The half year's wetness: drawn at its start, partly carried from the last one.
    if w.day.is_multiple_of(SEASON_DAYS) {
        let carry = SEASON_WET_CARRY;
        let z = carry * w.season_z as f64 / 1000.0 + (1.0 - carry * carry).sqrt() * normalish(rng);
        w.season_z = (z * 1000.0).round() as i32;
        w.season_wet = ((1.0 + SEASON_WET_SPREAD * z).max(0.2) * 1000.0).round() as u32;
    }
    // A wet season brings both more wet days and more rain on each; half the swing each.
    let season = (w.season_wet.max(1) as f64 / 1000.0).sqrt();

    // Rain: wet days come in spells. A month with mean rain R has about R / 9 mm wet days.
    let mean = vc.rain[m] / 10.0;
    let wet_days = (mean / 9.0 * season).clamp(0.0, 26.0);
    let p = wet_days / DAYS_PER_MONTH as f64;
    let stick = 0.35;
    let p_wet = if w.wet {
        p + stick * (1.0 - p)
    } else {
        p * (1.0 - stick)
    };
    w.wet = (rng.unit_f32() as f64) < p_wet;
    let amount = if w.wet && wet_days > 0.0 {
        Stat::new(mean / wet_days * exponential(rng))
            .with("wet or dry season", Op::Times(season * season))
            .with("game", Op::Percent(bias.rain as f64 / 1000.0))
            .value()
    } else {
        0.0
    };
    w.rain = (amount * 10.0).round() as u32;

    // Ash from beyond the map: only where volcanoes are near enough to send it.
    if w.ash.province > 0.0 {
        let odds = Stat::new(w.ash.province * ash::FALLS_PER_YEAR / DAYS_PER_YEAR as f64)
            .with("game", Op::Percent(bias.ash_fall as f64 / 1000.0))
            .value();
        if (rng.unit_f32() as f64) < odds {
            let mm = ash::fall_mm(exponential(rng));
            ash::fall(&mut w.ash, land, mm);
            w.events.push(WeatherEvent::AshFall {
                tenths_mm: (mm * 10.0).round() as u32,
            });
        }
    }

    // Temperature: the month's mean, slid toward the next, plus a drifting anomaly.
    let f = (w.day % DAYS_PER_MONTH) as f64 / DAYS_PER_MONTH as f64;
    let base = vc.temp[m]
        + (vc.temp[(m + 1) % 12] - vc.temp[m]) * (f - 0.5).max(0.0)
        + (vc.temp[m] - vc.temp[(m + 11) % 12]) * (f - 0.5).min(0.0);
    w.anomaly = (w.anomaly as f64 * 0.7 + 20.0 * normalish(rng)).round() as i32;
    let wet_cool = if w.wet { 15.0 } else { 0.0 };
    w.temperature = Stat::new((base - wet_cool).round())
        .with("anomaly", Op::Add(w.anomaly as f64))
        // Ash in the air shades the ground: up to 4 °C cooler under a thick cloud.
        .with("ash veil", Op::Add((-(w.ash.sky as f64) * 0.04).round()))
        .with("game", Op::Add(bias.temperature as f64))
        .value() as i32;

    // Storms: summer heat with moisture builds thunderstorms; winter fronts bring gales.
    let heat = ((w.temperature as f64 / 10.0 - 18.0) * 25.0).max(0.0);
    let front = if vc.temp[m] < vc.temp.iter().sum::<f64>() / 12.0 {
        60.0
    } else {
        0.0
    };
    w.storm_chance = Stat::new((heat + front + 40.0).trunc())
        .with("game", Op::Add(bias.storm_chance as f64))
        .with("permille", Op::Clamp(0.0, 1000.0))
        .value() as u32;
    // Hot dry afternoons can still build a thunderhead that gives lightning but little rain.
    let roll = rng.below(1000);
    w.storm = if w.wet {
        roll < w.storm_chance
    } else {
        heat > 0.0 && roll < w.storm_chance / 5
    };

    // Clouds: from today's rain, storm, heat and how damp the air still is.
    let (cloud, base) = clouds(p, w.wet, w.rain, w.storm, w.temperature, w.dry_days);
    w.cloud = cloud;
    w.cloud_base = base;

    // Wind: mostly from the prevailing side, wandering, strong in storms.
    let turn = rng.below(5) as i32 - 2;
    let home = vc.prevailing as i32;
    let pull = if (w.wind_from as i32 - home).rem_euclid(8) <= 4 && w.wind_from as i32 != home {
        -1
    } else if w.wind_from as i32 != home {
        1
    } else {
        0
    };
    let shift = if rng.below(3) == 0 {
        pull
    } else {
        turn.signum()
    };
    w.wind_from = (w.wind_from as i32 + shift).rem_euclid(8) as u8;
    let gust = if w.storm { 80.0 } else { 0.0 };
    w.wind = Stat::new((25.0 + 20.0 * exponential(rng) + gust).trunc())
        .with("game", Op::Add(bias.wind as f64))
        .with("no negative wind", Op::Clamp(0.0, f64::MAX))
        .value() as u32;
    for (i, v) in w.wind_here.iter_mut().enumerate() {
        *v = shape.at(i, w.wind, w.wind_from);
    }

    // Dry spells and drought.
    if w.rain >= 10 {
        w.dry_days = 0;
    } else {
        w.dry_days += 1;
    }
    w.recent.push(w.rain);
    if w.recent.len() > 90 {
        w.recent.remove(0);
    }
    if w.recent.len() == 90 {
        let sum: u32 = w.recent.iter().sum();
        // Against what these three months normally bring.
        let normal = (0..3)
            .map(|k| vc.rain[(m + 12 - k) % 12])
            .sum::<f64>()
            .max(1.0) as u64;
        w.rain_90 = (sum as u64 * 1000 / normal) as u32;
        // Only a drought if the season is normally wet enough to notice (over 60 mm).
        if !w.drought && w.rain_90 < 330 && normal > 600 {
            w.drought = true;
            w.events.push(WeatherEvent::DroughtBegan);
        } else if w.drought && w.rain_90 > 800 {
            w.drought = false;
            w.events.push(WeatherEvent::DroughtEnded);
        }
    }

    // Fire danger: dry days (the fuel is as dry as it gets after about six weeks), heat and
    // wind, damped by today's rain.
    let danger = fire_danger(w.dry_days, w.temperature, w.wind, w.rain);
    w.fire_spread = Stat::new(danger)
        .with("game", Op::Percent(bias.fire_spread as f64 / 1000.0))
        .with("fire danger scale", Op::Clamp(0.0, 255.0))
        .value() as u32;

    let g = Grid { n: land.size() };
    let n = g.len();

    // Lightning: a storm sends strikes to the ground in proportion to the land's area, each to
    // the highest of a handful of spots. Many small maps see no strike at all on a storm day.
    if w.storm {
        let km2 = n as f64 * land.config.cell_m as f64 * land.config.cell_m as f64 / 1e6;
        let mean = (GROUND_STRIKES_KM2_STORM_DAY * km2 * 1000.0).round() as u32;
        // A binomial draw with this mean (permille), so only integer dice are thrown.
        let trials = mean / 250 + 1;
        let strikes = (0..trials)
            .filter(|_| rng.chance(mean, trials * 1000))
            .count();
        for _ in 0..strikes {
            let mut best = rng.below(n as u32) as usize;
            for _ in 0..7 {
                let c = rng.below(n as u32) as usize;
                if land.elevation[c] > land.elevation[best] {
                    best = c;
                }
            }
            if land.is_sea(best) {
                continue;
            }
            w.events
                .push(WeatherEvent::LightningStrike { cell: best as u32 });
            // Dry lightning: little rain with it, and something to burn.
            let local_rain = w.rain as f64 * vc.share[best];
            let cover = fuel.0[best] as u32;
            if local_rain < 50.0 && !matches!(w.burn[best], 1 | 255) && cover > 60 {
                let odds = cover * (40 + w.fire_spread) / 255;
                if fire_rng.below(1500) < odds {
                    w.burn[best] = 255;
                    w.events
                        .push(WeatherEvent::FireStarted { cell: best as u32 });
                }
            }
        }
    }

    snow(w, land, &vc, m);
    from_beyond(w, land, &fuel.0, fire_rng);
    burn(w, land, &fuel.0, fire_rng);
    flood(w, land, &vc);
    dust(w, land, plants.as_deref());
    slides_and_quakes(w, land, &vc, bias.quake, rng);
    fault::seal(land);
    let settled = ash::day(&mut w.ash, land, w.rain);
    if settled.new_tuff > 0 {
        land.reshaped();
    }
}

/// Today's clouds: (share of the sky covered, permille; cloud base above the valley, m).
///
/// The air's dampness comes from the season (`season_wet`, the chance of a wet day this month)
/// and how long ago it last rained: a wet day leaves the air near saturated, and it dries over
/// a few days. The cloud base is where rising air cools to its dew point: about 125 m for each
/// degree between the air and its dew point (the lifting condensation level), so dry air puts it
/// high and damp air low. Cover: a wet day is mostly overcast, more so the more it rains, and a
/// storm fills the sky. On a dry day only the warm ground lifting damp air makes clouds: fair-
/// weather cumulus, scattered, more on hot days in damp air, none in cool dry air. A hot dry
/// afternoon that builds a thunderhead covers about half the sky. Takes no dice, so it never
/// changes what else the day draws.
pub fn clouds(
    season_wet: f64,
    wet: bool,
    rain: u32,
    storm: bool,
    temperature: i32,
    dry_days: u32,
) -> (u32, u32) {
    let t = temperature as f64 / 10.0;
    let rh = if wet {
        0.95
    } else {
        Stat::new(0.30)
            .with("season", Op::Add(0.45 * season_wet.clamp(0.0, 1.0)))
            .with(
                "after rain",
                Op::Add(0.30 * (-(dry_days as f64) / 3.0).exp()),
            )
            .with("share", Op::Clamp(0.05, 0.95))
            .value()
    };
    // Dew point (Magnus) and the lifting condensation level.
    let g = rh.ln() + 17.62 * t / (243.12 + t);
    let dew = 243.12 * g / (17.62 - g);
    let base = Stat::new(125.0 * (t - dew))
        .with("cloud base", Op::Clamp(200.0, 4000.0))
        .value();
    let warm = ((t - 12.0) / 16.0).clamp(0.0, 1.0);
    let mut cover = Stat::new(if wet {
        0.55 + 0.45 * (rain as f64 / 100.0).min(1.0)
    } else {
        0.55 * warm * rh * rh
    });
    if storm && wet {
        cover = cover.with("storm", Op::Set(1.0));
    } else if storm {
        cover = cover.with("thunderhead", Op::Add(0.45));
    }
    let cover = cover.with("share", Op::Clamp(0.0, 1.0)).value();
    ((cover * 1000.0).round() as u32, base.round() as u32)
}

/// Wind near the ground, m/s, below which no grain moves even on the loosest dry soil.
const DUST_START: f64 = 4.5;

/// One day of dust. Ground gives dust when it is dry (two days without rain), bare (what
/// plants cover, yesterday's, holds it down; a burnt scar is bare), fine (silt and fine sand,
/// not clay that crusts or rock), and not under snow or water. The wind past the starting
/// speed lifts it as the cube of its speed (the way saltating grains knock dust loose).
fn dust(w: &mut Weather, land: &Land, plants: Option<&Plants>) {
    let dry = w.dry_days >= 2;
    let s = &land.soil;
    let mut lifted = 0u32;
    let mut sum = 0.0f64;
    let mut ground = 0.0f64;
    for i in 0..w.dust.len() {
        w.dust[i] = 0;
        if land.is_sea(i) || land.water.is(i, kind::STREAM | kind::POND | kind::MARSH) {
            continue;
        }
        ground += 1.0;
        if !dry || w.snow[i] > 0 || w.flood[i] > 0 || s.depth[i] < 5 {
            continue;
        }
        let u = w.wind_here[i] as f64 / 10.0;
        // Clay binds the surface: it needs more wind to start.
        let start = Stat::new(DUST_START)
            .with("clay crust", Op::Times(1.0 + s.clay[i] as f64 / 60.0))
            .value();
        if u <= start {
            continue;
        }
        let cover = match plants {
            Some(p) => {
                let c = (p.layer(Layer::Ground, i) + p.layer(Layer::Shrub, i)) as f64;
                (c / FULL as f64).min(1.0)
            }
            None => standing_cover(land, i) as f64 / 255.0,
        };
        let burnt = w.burn[i] >= 1 && w.burn[i] <= 120;
        let bare = if burnt { 0.9 } else { (1.0 - cover).powi(2) };
        let fine = (s.silt(i) as f64 + 0.5 * s.sand[i] as f64) / 100.0;
        let flux = u * u * u * (1.0 - (start * start) / (u * u)) / 1000.0;
        let d = Stat::new(510.0 * flux)
            .with("fine soil", Op::Times(fine))
            .with("bare ground", Op::Times(bare))
            .with("dust scale", Op::Clamp(0.0, 255.0))
            .value();
        w.dust[i] = d as u8;
        sum += d;
        if d >= 64.0 {
            lifted += 1;
        }
    }
    // The air: today's dust over the valley, plus what is still settling; rain washes it down.
    let today = 1000.0 * sum / (255.0 * ground.max(1.0));
    let settled = if w.rain >= 20 {
        0.0
    } else {
        w.haze as f64 * 0.55
    };
    w.haze = (settled + today * 4.0).min(1000.0) as u32;
    if lifted as f64 > ground * 0.05 {
        w.events.push(WeatherEvent::DustStorm { cells: lifted });
    }
}

/// Snow at or below this, tenths of °C: around 0 °C rain turns to snow.
const SNOW_BELOW: i32 = 5;
/// Snow melted per degree above freezing per day, mm of water (degree-day factor).
const MELT_PER_DEGREE: f64 = 3.0;

/// One day of snow: the day's rain falls as snow on cells at freezing and adds to what lies;
/// on warmer cells what lies melts, faster the warmer it is.
fn snow(w: &mut Weather, land: &Land, vc: &ValleyClimate, m: usize) {
    let mut melted = 0.0f64;
    let mut cells = 0.0f64;
    for i in 0..w.snow.len() {
        if land.is_sea(i) {
            continue;
        }
        cells += 1.0;
        let t = w.temperature + vc.warmth[i][m] as i32;
        let lying = w.snow[i] as f64;
        let rain = w.rain as f64 * vc.share[i];
        let (after, reaches) = if t <= SNOW_BELOW {
            (lying + rain / 10.0, 0.0)
        } else {
            let melt = (MELT_PER_DEGREE * t as f64 / 10.0).min(lying);
            melted += melt;
            (lying - melt, rain + melt * 10.0)
        };
        w.snow[i] = after.round().clamp(0.0, u16::MAX as f64) as u16;
        w.water_in[i] = reaches.round().clamp(0.0, u16::MAX as f64) as u16;
        w.ice[i] = ice(w.ice[i], t);
    }
    w.melt_mm = (melted / cells.max(1.0)).round() as u32;
}

/// Ice on water after a day at `t` tenths of °C. Frost thickens it by Stefan's law (growth
/// slows as it thickens: about 2.7 cm × √(frost degree-days)); warmth melts about 1 cm per
/// degree-day.
fn ice(cm: u8, t: i32) -> u8 {
    let h = cm as f64;
    let deg = t as f64 / 10.0;
    let next = if deg < 0.0 {
        let k = 2.7f64 * 2.7;
        (h * h + k * -deg).sqrt()
    } else {
        h - deg * 1.0
    };
    next.round().clamp(0.0, 100.0) as u8
}

/// How readily fire would spread on a day, before a game's bias (about 0..255): the dry days
/// in a row (fuel is as dry as it gets after about six weeks), the heat and the wind (tenths
/// of °C and of m/s), damped by the day's rain (tenths of mm).
pub fn fire_danger(dry_days: u32, temperature: i32, wind: u32, rain: u32) -> f64 {
    dry_days.min(40) as f64 * 4.0
        + (temperature as f64 / 10.0 - 12.0).max(0.0) * 4.0
        + wind as f64 / 10.0 * 4.0
        - rain as f64 / 2.0
}

/// Lightning reaching the ground on a storm day, strikes per km². Ground flash density runs
/// about 0.04 × Td^1.25 a year for Td thunder days (Anderson & Eriksson 1980), so about 0.1 a
/// storm day where storms come 40 to 80 days a year, as in the East African rift.
pub const GROUND_STRIKES_KM2_STORM_DAY: f64 = 0.1;

/// Fire fronts that reach one km of a map's edge on a day of full danger with the edge's
/// fuel full and dry. The country beyond the map burns like the map: savanna grass carries a
/// front every year or few, and it is fronts from outside, far more than lightning inside a
/// small map, that keep grassland open.
pub const FRONTS_PER_KM_DAY: f64 = 0.03;

/// Chance a fire front from beyond the map runs in across `edge_km` of upwind edge today:
/// more with drier, windier weather (`danger`, 0..=255) and more fuel along that edge
/// (`edge_fuel`, 0..1), since thin grass beyond carries no front either.
pub fn front_odds(danger: f64, edge_fuel: f64, edge_km: f64) -> f64 {
    let d = (danger / 255.0).clamp(0.0, 1.0);
    (FRONTS_PER_KM_DAY * edge_km * edge_fuel * edge_fuel * d * d).min(1.0)
}

/// Weather for a world grown on its climate's average year (the plants' spin-up), by the same
/// rules as in play: each day of the month the rain comes in the same spells as the weather's,
/// so the grass dries in the dry spells and greens after rain; the danger is worked out from
/// the dry days, warmth and wind as on a day in play ([`fire_danger`]); a front may run in
/// across the upwind edge ([`front_odds`]) and, if it does, it spreads cell to cell with the
/// wind until it dies down, as any fire does. The month is the climate's own; only the days'
/// dice differ.
pub struct SpinUpWeather<'a> {
    land: &'a Land,
    vc: &'a ValleyClimate,
    shape: &'a WindShape,
    wet: bool,
    dry_days: u32,
    month: usize,
    /// This month's days: rain (tenths of mm over the valley), wind (tenths of m/s), danger.
    days: Vec<(u32, u32, u32)>,
}

impl<'a> SpinUpWeather<'a> {
    /// Needs [`WeatherPlugin`] built.
    pub fn new(world: &'a World) -> Self {
        Self {
            land: world.resource::<Land>(),
            vc: world.resource::<ValleyClimate>(),
            shape: world.resource::<WindShape>(),
            wet: false,
            dry_days: 0,
            month: 0,
            days: Vec::new(),
        }
    }

    /// Draw the days of month `month` (0 = January).
    pub fn month(&mut self, month: usize, rng: &mut Rng) {
        self.month = month;
        self.days.clear();
        let mean = self.vc.rain[month] / 10.0;
        let wet_days = (mean / 9.0).clamp(0.0, 26.0);
        let p = wet_days / DAYS_PER_MONTH as f64;
        let temperature = self.vc.temp[month].round() as i32;
        for _ in 0..DAYS_PER_MONTH {
            // Rain in spells, as in the weather's own day.
            let p_wet = if self.wet {
                p + 0.35 * (1.0 - p)
            } else {
                p * 0.65
            };
            self.wet = (rng.unit_f32() as f64) < p_wet;
            let rain = if self.wet && wet_days > 0.0 {
                (mean / wet_days * exponential(rng) * 10.0).round() as u32
            } else {
                0
            };
            self.dry_days = if rain >= 10 { 0 } else { self.dry_days + 1 };
            let wind = (25.0 + 20.0 * exponential(rng)) as u32;
            let danger = fire_danger(self.dry_days, temperature, wind, rain).clamp(0.0, 255.0);
            self.days.push((rain, wind, danger as u32));
        }
    }

    /// Rain over the valley on days `from..from + n` of the month drawn last, tenths of mm.
    pub fn rain(&self, from: usize, n: usize) -> f64 {
        self.days
            .iter()
            .skip(from)
            .take(n)
            .map(|d| d.0 as f64)
            .sum()
    }

    /// The month drawn last, as fire, on land with `fuel` (one value per cell, 0..=255): the
    /// cells that burnt (255), or nothing if no fire came.
    pub fn fire(&self, fuel: &[u8], rng: &mut Rng) -> Option<Vec<u8>> {
        let land = self.land;
        let mut w: Option<Weather> = None;
        for &(rain, wind, danger) in &self.days {
            let burning = w.as_ref().is_some_and(|w| w.burn.contains(&255));
            if !burning && rain >= 50 {
                continue;
            }
            let day = w.get_or_insert_with(|| Weather {
                burn: vec![0; fuel.len()],
                wind_here: vec![0; fuel.len()],
                ..Weather::default()
            });
            day.rain = rain;
            day.wind = wind;
            day.wind_from = self.vc.prevailing;
            day.fire_spread = danger;
            for (i, v) in day.wind_here.iter_mut().enumerate() {
                *v = self.shape.at(i, wind, day.wind_from);
            }
            if !burning {
                from_beyond(day, land, fuel, rng);
            }
            burn(day, land, fuel, rng);
        }
        let w = w?;
        let burnt: Vec<u8> = w
            .burn
            .iter()
            .map(|&b| if b > 0 { 255 } else { 0 })
            .collect();
        burnt.contains(&255).then_some(burnt)
    }
}

/// Cells along the map's upwind edges: the side or two sides the wind comes from.
fn upwind_edge(n: usize, from: u8) -> Vec<usize> {
    let mut out = Vec::new();
    let f = from % 8;
    if matches!(f, 7 | 0 | 1) {
        out.extend(0..n);
    }
    if matches!(f, 3..=5) {
        out.extend((0..n).map(|x| (n - 1) * n + x));
    }
    if matches!(f, 1..=3) {
        out.extend((0..n).map(|y| y * n + n - 1));
    }
    if matches!(f, 5..=7) {
        out.extend((0..n).map(|y| y * n));
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// A fire front from beyond the map: on a dangerous day it may run in across the upwind edge,
/// catching the edge cells that have fuel to carry it.
fn from_beyond(w: &mut Weather, land: &Land, fuel: &[u8], rng: &mut Rng) {
    if w.rain >= 50 {
        return;
    }
    let edge: Vec<usize> = upwind_edge(land.size(), w.wind_from)
        .into_iter()
        .filter(|&i| !land.is_sea(i))
        .collect();
    if edge.is_empty() {
        return;
    }
    let edge_fuel = edge.iter().map(|&i| fuel[i] as f64).sum::<f64>() / (255.0 * edge.len() as f64);
    let km = edge.len() as f64 * land.config.cell_m as f64 / 1000.0;
    if (rng.unit_f32() as f64) >= front_odds(w.fire_spread as f64, edge_fuel, km) {
        return;
    }
    let mut caught = 0;
    for &i in &edge {
        if !matches!(w.burn[i], 1 | 255) && fuel[i] > 60 && rng.below(255) < fuel[i] as u32 {
            w.burn[i] = 255;
            caught += 1;
        }
    }
    if caught > 0 {
        w.events.push(WeatherEvent::FireArrived { cells: caught });
    }
}

/// One day of fire: burning cells light their neighbours (more downwind and uphill, on more
/// fuel, on a dangerous day), then burn out. Thin fuel barely carries a fire; a fire runs
/// through the day and mostly dies down in the cool of the night, smouldering on into the next
/// day only when the danger is high. Rain puts fires out.
fn burn(w: &mut Weather, land: &Land, fuel: &[u8], rng: &mut Rng) {
    let g = Grid { n: land.size() };
    // Burnt ground grows back over about eight months.
    for b in w.burn.iter_mut() {
        if *b > 0 && *b < 255 {
            *b = if *b >= 240 { 0 } else { *b + 1 };
        }
    }
    let soaked = w.rain >= 50;
    // Downwind is the way the wind blows to: opposite of where it comes from.
    let to = (w.wind_from as usize + 4) % 8;
    // Compass index of a step (y grows southward).
    let compass = |dx: i32, dy: i32| -> usize {
        match (dx, dy) {
            (0, -1) => 0,
            (1, -1) => 1,
            (1, 0) => 2,
            (1, 1) => 3,
            (0, 1) => 4,
            (-1, 1) => 5,
            (-1, 0) => 6,
            _ => 7,
        }
    };
    // A grass fire's head runs at about (0.054 + 0.269 U) km/h in a wind of U km/h on full,
    // cured grass (the CSIRO grassland fire model), so within an hour it crosses many small
    // cells: each hour is cut into as many passes as the head could cross cells, and in each
    // pass a burning cell lights a neighbour with the odds the fuel, the day's danger and the
    // wind's direction give, then burns out.
    let wind_kmh = w.wind as f64 / 10.0 * 3.6;
    let head_m_h = (0.054 + 0.269 * wind_kmh.max(5.0)) * 1000.0;
    let passes = (head_m_h / land.config.cell_m.max(1) as f64)
        .ceil()
        .clamp(1.0, 2000.0) as usize;
    let mut burning: Vec<usize> = (0..g.len()).filter(|&i| w.burn[i] == 255).collect();
    'day: for _hour in 0..24 {
        for _pass in 0..passes {
            if burning.is_empty() || soaked {
                break 'day;
            }
            let mut lit = Vec::new();
            for &i in &burning {
                let (x, y) = g.xy(i);
                for (j, dist) in g.around(i) {
                    // Not what is burning or burnt out today; old scars burn if regrown.
                    if matches!(w.burn[j], 1 | 255) || fuel[j] == 0 {
                        continue;
                    }
                    let (jx, jy) = g.xy(j);
                    let dir = compass(jx as i32 - x as i32, jy as i32 - y as i32);
                    let off = (dir as i32 - to as i32)
                        .rem_euclid(8)
                        .min((to as i32 - dir as i32).rem_euclid(8));
                    // Share of the head's speed on each heading: full downwind, a crawl back.
                    let heading = match off {
                        0 => 1.0,
                        1 => 0.6,
                        2 => 0.3,
                        _ => 0.1,
                    };
                    let f = fuel[j] as f64 / 255.0;
                    let mut odds = Stat::new(f * f * w.fire_spread as f64 / 255.0).with(
                        "wind",
                        Op::Times(heading * (0.5 + w.wind_here[i] as f64 / 60.0).min(1.5)),
                    );
                    if land.elevation[j] > land.elevation[i] {
                        odds.push("uphill", Op::Times(1.5));
                    }
                    let odds = odds.value() / dist;
                    if (rng.unit_f32() as f64) < odds {
                        w.burn[j] = 255;
                        lit.push(j);
                    }
                }
            }
            // Cells burning at the start of this pass burn out.
            for &i in &burning {
                w.burn[i] = 1;
            }
            burning = lit;
        }
    }
    // Overnight: rain puts every fire out; otherwise each front smoulders on with a chance
    // that grows with the danger.
    for b in w.burn.iter_mut() {
        if *b == 255 && (soaked || rng.below(255) >= w.fire_spread / 3) {
            *b = 1;
        }
    }
}

/// A heavy day raises the streams; land standing less than the rise above them goes under.
/// An earlier flood drains away, about half its height a day.
fn flood(w: &mut Weather, land: &Land, vc: &ValleyClimate) {
    let rain_mm = w.rain as f64 / 10.0;
    let two_days = w.recent.iter().rev().take(2).sum::<u32>() as f64 / 10.0;
    // Snowmelt runs off into the streams too: a fast thaw on a deep pack floods like a storm.
    let heavy = rain_mm.max(two_days * 0.75) + w.melt_mm as f64;
    let today = if heavy < 35.0 {
        0
    } else {
        ((heavy - 30.0) * 6.0).min(400.0) as u32
    };
    let draining = w.flood_rise * 55 / 100;
    let draining = if draining < 10 { 0 } else { draining };
    w.flood_rise = today.max(draining);
    let mut under = 0;
    for i in 0..w.flood.len() {
        w.flood[i] = if land.is_sea(i) {
            0
        } else {
            flood_depth(land.water.rise[i], vc.share[i], w.flood_rise)
        };
        if w.flood[i] > 0 {
            under += 1;
        }
    }
    if today > 0 && under > 0 {
        w.events.push(WeatherEvent::Flood {
            cells: under,
            rise_cm: today,
        });
    }
}

/// Flood water over a cell standing `rise` cm above its stream, when the streams stand
/// `level` cm high, cm. A wetter cell (more of the rain, `share` of the valley mean) runs
/// more water off its own slopes, so it floods as if the rise were higher, up to half again.
fn flood_depth(rise: u16, share: f64, level: u32) -> u16 {
    if rise == 0 || level == 0 {
        return 0;
    }
    let share = share.clamp(0.1, 1.5);
    let reach = (rise as f64 / share).min(u16::MAX as f64) as u16;
    // A cell barely above its stream counts as the stream's own bank, not flooded ground.
    if reach == 0 || reach as u32 > level {
        return 0;
    }
    (level as f64 * share - rise as f64)
        .round()
        .clamp(1.0, u16::MAX as f64) as u16
}

/// Soaked soil on steep ground can slide; the fault sometimes slips, shaking slopes loose.
fn slides_and_quakes(
    w: &mut Weather,
    land: &mut Land,
    vc: &ValleyClimate,
    push: i32,
    rng: &mut Rng,
) {
    let g = Grid { n: land.size() };
    let mut shaken: Option<(usize, f64)> = None;
    let rate = Stat::new(vc.quakes_per_50_years as f64)
        .with("game", Op::Percent(push as f64 / 1000.0))
        .value();
    if !vc.faults.is_empty() && (rng.below(DAYS_PER_YEAR * 50) as f64) < rate {
        let cell = vc.faults[rng.below(vc.faults.len() as u32) as usize];
        // Gutenberg-Richter: each step up in magnitude is ten times rarer.
        let mag = 4.0 + exponential(rng) / std::f64::consts::LN_10;
        w.events.push(WeatherEvent::Quake {
            cell: cell as u32,
            magnitude: (mag * 10.0).round() as u32,
        });
        shaken = Some((cell, mag));
        if let Some(slip) = fault::slip(land, cell, mag) {
            w.events.push(WeatherEvent::FaultSlip {
                offset_cm: slip.offset_cm,
                new_springs: slip.new_springs,
            });
        }
    }
    let rain_mm = w.rain as f64 / 10.0;
    if rain_mm < 50.0 && shaken.is_none() {
        return;
    }
    for i in 0..g.len() {
        if land.is_sea(i) || land.soil.depth[i] < 30 {
            continue;
        }
        let slope = land.slope(i);
        if slope < 0.45 {
            continue;
        }
        let clay = land.soil.clay[i] as f64 / 100.0;
        let mut odds = (rain_mm - 40.0).max(0.0) / 2000.0 * slope * (0.5 + clay);
        if let Some((c, mag)) = shaken {
            let (cx, cy) = g.xy(c);
            let (x, y) = g.xy(i);
            let dx = cx as f64 - x as f64;
            let dy = cy as f64 - y as f64;
            let reach = (mag - 3.0) * 20.0;
            if dx * dx + dy * dy < reach * reach {
                odds += 0.02 * (mag - 3.5) * slope;
            }
        }
        if (rng.unit_f32() as f64) < odds {
            // The soil goes to the steepest neighbour below.
            let to = g
                .around(i)
                .min_by_key(|&(j, _)| (land.elevation[j], j))
                .map(|(j, _)| j)
                .unwrap_or(i);
            if to != i && land.elevation[to] < land.elevation[i] {
                let moved = land.soil.depth[i];
                land.soil.depth[i] = 0;
                land.soil.depth[to] = land.soil.depth[to].saturating_add(moved);
                land.soil.fertility[i] /= 4;
                w.events.push(WeatherEvent::Landslide {
                    from: i as u32,
                    to: to as u32,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::land::{LandConfig, LandPlugin};

    fn sim(seed: u64) -> Sim<NoGame> {
        SimBuilder::new(seed)
            .add_plugin(LandPlugin {
                config: LandConfig {
                    size: 48,
                    erosion_steps: 30,
                    ..LandConfig::default()
                },
            })
            .add_plugin(WeatherPlugin {
                calendar: Calendar { ticks_per_day: 1 },
            })
            .build()
    }

    #[test]
    fn fronts_come_on_dry_windy_days_over_thick_grass() {
        assert_eq!(front_odds(255.0, 0.0, 1.0), 0.0, "no fuel, no front");
        assert_eq!(front_odds(0.0, 1.0, 1.0), 0.0, "no danger, no front");
        assert!(front_odds(255.0, 0.8, 1.0) > front_odds(150.0, 0.8, 1.0));
        assert!(front_odds(255.0, 0.8, 1.0) > front_odds(255.0, 0.4, 1.0));
        assert!(front_odds(255.0, 0.8, 2.0) > front_odds(255.0, 0.8, 1.0));
        // A wind from the west brings them over the west edge; from the north-east, over the
        // north and east edges.
        let n = 4;
        assert_eq!(upwind_edge(n, 6), vec![0, 4, 8, 12]);
        assert_eq!(upwind_edge(n, 1), vec![0, 1, 2, 3, 7, 11, 15]);
    }

    #[test]
    fn a_grass_fire_runs_across_the_land_in_a_day() {
        let s = sim(4);
        let land = s.world().resource::<Land>().clone();
        let mut w = s.world().resource::<Weather>().clone();
        let n = land.size();
        // A dry, windy day from the west over thick, cured grass.
        w.rain = 0;
        w.wind = 60;
        w.wind_from = 6;
        w.fire_spread = 230;
        w.wind_here.fill(60);
        w.burn.fill(0);
        let fuel = vec![230u8; n * n];
        let mid = n / 2;
        w.burn[mid * n] = 255;
        let mut rng = Rng::from_seed(9);
        burn(&mut w, &land, &fuel, &mut rng);
        // About 1.7 km/h downwind: across the 48 cells (of 4 m) well inside the day.
        let far = (0..n).filter(|&y| w.burn[y * n + n - 1] != 0).count();
        assert!(far > 0, "never reached the east edge");
        let burnt = w.burn.iter().filter(|&&b| b != 0).count();
        assert!(burnt > n * n / 2, "{burnt} of {}", n * n);
    }

    #[test]
    fn clouds_follow_rain_heat_and_damp_air() {
        // A storm fills the sky; steady rain is mostly overcast with a low base.
        assert_eq!(clouds(0.5, true, 300, true, 220, 0).0, 1000);
        let (rain_cover, rain_base) = clouds(0.5, true, 80, false, 200, 0);
        assert!(
            rain_cover > 800 && rain_base < 400,
            "{rain_cover} {rain_base}"
        );
        // A hot day just after the rains builds scattered cumulus; weeks into the dry season
        // the sky is nearly clear and the base climbs.
        let (damp, damp_base) = clouds(0.4, false, 0, false, 280, 1);
        let (dry, dry_base) = clouds(0.02, false, 0, false, 280, 40);
        assert!(damp > 150 && damp < 450, "{damp}");
        assert!(dry < 60, "{dry}");
        assert!(dry_base > damp_base + 800, "{dry_base} {damp_base}");
        // Cool dry air makes no cumulus.
        assert_eq!(clouds(0.1, false, 0, false, 80, 20).0, 0);
        // A dry thunderhead covers about half.
        let (head, _) = clouds(0.02, false, 0, true, 320, 30);
        assert!((400..700).contains(&head), "{head}");
    }

    /// Whole years run wet or dry: a year's rain varies about as much as at real dry-country
    /// stations (Le Houérou et al. 1988: 20-40%), not the ~15-19% that days with no memory past
    /// yesterday sum to.
    #[test]
    fn years_run_wet_or_dry() {
        let years = 60;
        let mut cvs = Vec::new();
        for seed in [3, 85] {
            let mut s = sim(seed);
            let mut totals = vec![0.0f64; years];
            for total in totals.iter_mut() {
                for _ in 0..DAYS_PER_YEAR {
                    s.step();
                    *total += s.world().resource::<Weather>().rain as f64 / 10.0;
                }
            }
            let mean = totals.iter().sum::<f64>() / years as f64;
            let var = totals.iter().map(|t| (t - mean).powi(2)).sum::<f64>() / (years - 1) as f64;
            cvs.push(var.sqrt() / mean * 100.0);
        }
        eprintln!("yearly rain CV {cvs:?}");
        for cv in cvs {
            assert!((20.0..=40.0).contains(&cv), "yearly rain CV {cv:.1}%");
        }
    }

    #[test]
    fn exponential_draws_average_one() {
        let mut rng = Rng::from_seed(1);
        let n = 20_000;
        let mean: f64 = (0..n).map(|_| exponential(&mut rng)).sum::<f64>() / n as f64;
        assert!((mean - 1.0).abs() < 0.03, "{mean}");
    }

    #[test]
    fn a_year_of_weather_follows_the_climate() {
        let mut s = sim(4);
        let mut rain = [0u64; 12];
        let mut temp = [0i64; 12];
        for _ in 0..DAYS_PER_YEAR {
            s.step();
            let w = s.world().resource::<Weather>();
            rain[w.month as usize] += w.rain as u64;
            temp[w.month as usize] += w.temperature as i64;
        }
        // Winter-rain climate: January wetter than July, July warmer than January.
        assert!(rain[0] > rain[6], "{rain:?}");
        assert!(temp[6] > temp[0], "{temp:?}");
        let year_mm = rain.iter().sum::<u64>() / 10;
        assert!((250..1300).contains(&year_mm), "{year_mm} mm");
    }

    #[test]
    fn same_seed_same_weather() {
        let hash = |seed| {
            let mut s = sim(seed);
            for _ in 0..200 {
                s.step();
            }
            s.state_hash()
        };
        assert_eq!(hash(8), hash(8));
        assert_ne!(hash(8), hash(9));
    }

    #[test]
    fn snow_lies_in_a_cold_winter_and_melts_by_summer() {
        let mut s: Sim<NoGame> = SimBuilder::new(3)
            .add_plugin(LandPlugin {
                config: LandConfig {
                    size: 48,
                    erosion_steps: 30,
                    latitude: 68,
                    ..LandConfig::default()
                },
            })
            .add_plugin(WeatherPlugin {
                calendar: Calendar { ticks_per_day: 1 },
            })
            .build();
        let mut deepest = [0u32; 12];
        for _ in 0..DAYS_PER_YEAR * 2 {
            s.step();
            let w = s.world().resource::<Weather>();
            let most = w.snow.iter().copied().max().unwrap_or(0) as u32;
            let m = w.month as usize;
            deepest[m] = deepest[m].max(most);
        }
        assert!(deepest[1] > 10, "no winter snow: {deepest:?}");
        assert_eq!(deepest[7], 0, "snow through August: {deepest:?}");
    }

    #[test]
    fn a_cold_winter_freezes_water_and_its_thaw_reaches_the_ground() {
        let mut s: Sim<NoGame> = SimBuilder::new(3)
            .add_plugin(LandPlugin {
                config: LandConfig {
                    size: 48,
                    erosion_steps: 30,
                    latitude: 68,
                    ..LandConfig::default()
                },
            })
            .add_plugin(WeatherPlugin {
                calendar: Calendar { ticks_per_day: 1 },
            })
            .build();
        let mut thickest = [0u8; 12];
        let mut melt = [0u32; 12];
        let mut snowing_reaches = 0u64;
        for _ in 0..DAYS_PER_YEAR * 2 {
            s.step();
            let w = s.world().resource::<Weather>();
            let m = w.month as usize;
            thickest[m] = thickest[m].max(w.ice.iter().copied().max().unwrap_or(0));
            melt[m] += w.melt_mm;
            // On a day cold enough that every cell gets snow, nothing reaches the soil.
            if w.temperature < -100 && w.rain > 0 {
                snowing_reaches += w.water_in.iter().map(|&v| v as u64).sum::<u64>();
            }
        }
        assert!(thickest[1] > 20, "no winter ice: {thickest:?}");
        assert_eq!(thickest[7], 0, "ice through August: {thickest:?}");
        assert!(melt.iter().sum::<u32>() > 0, "snow never melted: {melt:?}");
        assert_eq!(snowing_reaches, 0, "snowfall reached the soil as rain");
    }

    #[test]
    fn stefan_ice_grows_slower_as_it_thickens() {
        let mut h = 0u8;
        let mut steps = vec![];
        for _ in 0..30 {
            let next = ice(h, -100);
            steps.push(next - h);
            h = next;
        }
        assert!(steps[0] > steps[29], "{steps:?}");
        assert_eq!(ice(10, 50), 5);
    }

    #[test]
    fn flood_water_stands_on_low_ground_and_drains_away() {
        // Low and wet floods first; the bank of the stream itself and high ground never.
        assert_eq!(flood_depth(0, 1.0, 200), 0);
        assert_eq!(flood_depth(300, 1.0, 200), 0);
        assert_eq!(flood_depth(100, 1.0, 200), 100);
        assert_eq!(flood_depth(100, 1.5, 100), 50);
        assert_eq!(flood_depth(100, 0.5, 150), 0);
        let mut s = sim(5);
        let mut flooded = false;
        for _ in 0..DAYS_PER_YEAR * 3 {
            s.step();
            let w = s.world().resource::<Weather>();
            let under = w.flood.iter().filter(|&&d| d > 0).count() as u32;
            if let Some(&WeatherEvent::Flood { cells, .. }) = w
                .events
                .iter()
                .find(|e| matches!(e, WeatherEvent::Flood { .. }))
            {
                assert_eq!(cells, under);
                flooded = true;
            }
            if w.flood_rise == 0 {
                assert_eq!(under, 0);
            }
        }
        assert!(flooded, "no flood in three years");
    }

    fn rift(seed: u64) -> Sim<NoGame> {
        SimBuilder::new(seed)
            .add_plugin(LandPlugin {
                config: LandConfig {
                    size: 64,
                    erosion_steps: 60,
                    ..LandConfig::rift_floor()
                },
            })
            .add_plugin(WeatherPlugin {
                calendar: Calendar { ticks_per_day: 1 },
            })
            .build()
    }

    #[test]
    fn ash_falls_on_the_rift_dims_the_sun_and_is_known_as_ash_fall() {
        let mut s = rift(3);
        // A game pushes the odds hard, so a fall comes soon.
        s.world_mut().resource_mut::<WeatherBias>().ash_fall = 2_000_000;
        let mut fell = None;
        for _ in 0..DAYS_PER_YEAR {
            s.step();
            let w = s.world().resource::<Weather>();
            if let Some(e) = w.events.iter().find(|e| e.key() == "ash_fall") {
                fell = Some((*e, w.ash.sky));
                break;
            }
        }
        let (e, sky) = fell.expect("an ash fall");
        assert!(matches!(e, WeatherEvent::AshFall { tenths_mm } if tenths_mm >= 5));
        // A fall darkens the sky by at least 30 %; a wet day washes some of it out at once.
        assert!(sky >= 100, "{sky}");
        let w = s.world().resource::<Weather>();
        let land = s.world().resource::<Land>();
        let lying = (0..land.size() * land.size())
            .filter(|&i| w.ash.lying[i] > 0)
            .count();
        assert!(lying > land.size() * land.size() / 2);
    }

    #[test]
    fn no_ash_where_there_are_no_volcanoes() {
        let mut s = sim(4);
        s.world_mut().resource_mut::<WeatherBias>().ash_fall = 2_000_000;
        for _ in 0..DAYS_PER_YEAR {
            s.step();
            let w = s.world().resource::<Weather>();
            assert!(!w.events.iter().any(|e| e.key() == "ash_fall"));
        }
    }

    #[test]
    fn the_rift_fault_slips_and_steps_the_ground() {
        let mut s = rift(5);
        s.world_mut().resource_mut::<WeatherBias>().quake = 5_000_000;
        let before = s.world().resource::<Land>().elevation.clone();
        let mut slipped = false;
        for _ in 0..DAYS_PER_YEAR * 2 {
            s.step();
            let w = s.world().resource::<Weather>();
            if w.events.iter().any(|e| e.key() == "fault_slip") {
                slipped = true;
            }
        }
        assert!(slipped, "no quake broke the surface");
        let land = s.world().resource::<Land>();
        assert!(land.reshaped > 0);
        assert_ne!(land.elevation, before);
    }

    #[test]
    fn no_snow_in_a_warm_climate() {
        let mut s = sim(4);
        for _ in 0..DAYS_PER_YEAR {
            s.step();
        }
        assert!(s.world().resource::<Weather>().snow.iter().all(|&d| d == 0));
    }

    #[test]
    fn the_wind_is_slower_in_the_lee_and_faster_on_crests() {
        let s = sim(4);
        let land = s.world().resource::<Land>();
        let vc = s.world().resource::<WindShape>();
        let n = land.size();
        // Somewhere on the map, wind from some side is slowed by ground rising upwind, and
        // somewhere a cell above all its upwind ground catches more.
        let lee = vc.exposure.iter().flatten().filter(|&&e| e < 80).count();
        let crest = vc.exposure.iter().flatten().filter(|&&e| e > 105).count();
        assert!(
            lee > n * n / 50 && crest > n * n / 50,
            "lee {lee} crest {crest}"
        );
        // The day's field is the valley wind scaled by exposure to where it comes from.
        let w = s.world().resource::<Weather>();
        let i = n * n / 2 + n / 2;
        assert_eq!(w.wind_here[i], vc.at(i, w.wind, w.wind_from));
    }

    #[test]
    fn the_wind_raises_dust_off_dry_bare_ground_and_never_in_the_rain() {
        use crate::life::plants::{PlantsConfig, PlantsPlugin};
        let mut s: Sim<NoGame> = SimBuilder::new(2)
            .add_plugin(LandPlugin {
                config: LandConfig {
                    size: 64,
                    erosion_steps: 40,
                    ..LandConfig::rift_floor()
                },
            })
            .add_plugin(WeatherPlugin {
                calendar: Calendar { ticks_per_day: 1 },
            })
            .add_plugin(PlantsPlugin {
                config: PlantsConfig { spin_up_years: 10 },
            })
            .build();
        // Keep a quarter of the land bare (as a trampled, overgrazed or cleared patch would be):
        // the rift floor's own ground is mostly grassed, so its dust storms are rare.
        let bare_patch = |s: &mut Sim<NoGame>| {
            let mut p = s.world_mut().resource_mut::<crate::life::plants::Plants>();
            for c in p.cover.iter_mut() {
                for y in 0..32 {
                    for x in 0..32 {
                        c[y * 64 + x] = 0;
                    }
                }
            }
        };
        let mut storms = 0;
        for _ in 0..3 * DAYS_PER_YEAR {
            bare_patch(&mut s);
            s.step();
            let w = s.world().resource::<Weather>();
            storms += w
                .events
                .iter()
                .filter(|e| matches!(e, WeatherEvent::DustStorm { .. }))
                .count();
            if w.dry_days < 2 {
                assert!(w.dust.iter().all(|&d| d == 0), "dust on a wet day");
            }
            if w.rain >= 20 {
                assert!(w.haze <= 1000);
            }
        }
        assert!(
            storms > 0,
            "three dry rift years with no dust off the bare patch"
        );
    }
}
