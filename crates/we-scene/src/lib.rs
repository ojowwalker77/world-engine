//! What a view needs to draw the land, worked out once from the [`Land`], plus a day-by-day
//! [`History`] of the weather so a view can scrub back and forth through time.
//!
//! Nothing here feeds back into the sim: it only reads. Colours, the greenness of the ground
//! through the seasons and how long a flood stays visible are drawing choices, not world state,
//! so they live here and not in `we-world`. Until the life layer adds plants, "cover" is what the
//! soil and water could carry, and its colour follows the season's warmth and rain.
//!
//! A view uploads [`Scene::frame`] as a small RGBA texture, one texel per cell:
//! - R: ground cover, 0 bare to 255 thick
//! - G: water, see [`water_class`]
//! - B: fire, 0 unburnt, 255 burning now, otherwise days since it burned (1..=240)
//! - A: how green the cover is today, 0 dry gold to 255 lush

use we_world::land::water::kind;
use we_world::land::{Land, Rock};
use we_world::weather::{DAYS_PER_MONTH, Weather, WeatherEvent};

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
        Rock::Granite => [176, 152, 148],
        Rock::Sandstone => [200, 158, 116],
        Rock::Shale => [150, 146, 150],
        Rock::Limestone => [222, 212, 186],
        Rock::Basalt => [84, 78, 82],
        Rock::Alluvium => [164, 138, 108],
        Rock::Evaporite => [238, 232, 216],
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
    /// Ground height per cell, metres.
    pub height: Vec<f32>,
    /// Colour of the bare ground on top of each cell (soil, or rock where there is none).
    pub top: Vec<[u8; 3]>,
    /// Colour of the rock showing on each cell's sides.
    pub side: Vec<[u8; 3]>,
    /// How much could grow, 0..=255.
    pub cover: Vec<u8>,
    /// Bare bedrock at the surface (no soil, not river sediment, not under water): ledges and
    /// outcrops.
    pub outcrop: Vec<bool>,
    /// Ground that stays green through the dry months (marsh, shallow water table, stream banks).
    pub wet: Vec<bool>,
    /// Water class per cell per month, before floods.
    pub water: Vec<[u8; 12]>,
    /// How high a flood must rise to cover the cell, cm. 0: never floods (or is the stream).
    pub flood_at: Vec<u16>,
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
                let soil = if s.salt[i] >= 150 {
                    [240.0, 236.0, 224.0]
                } else if s.is_peat(i) {
                    [74.0, 56.0, 40.0]
                } else {
                    // Sandy and poor is pale, rich loam is dark brown, clay is reddish.
                    let fert = s.fertility[i] as f64 / 200.0;
                    let base = mix([200.0, 184.0, 150.0], [118.0, 98.0, 76.0], fert);
                    mix(base, [160.0, 112.0, 88.0], s.clay[i] as f64 / 100.0 * 0.3)
                };
                // Thin soil lets the rock show through.
                u3(mix(rock, soil, s.depth[i] as f64 / 40.0))
            })
            .collect();

        let wet: Vec<bool> = (0..cells)
            .map(|i| w.table[i] < 120 || w.is(i, kind::MARSH | kind::SPRING))
            .collect();

        let water: Vec<[u8; 12]> = (0..cells)
            .map(|i| {
                std::array::from_fn(|m| {
                    if w.is(i, kind::POND) {
                        let d = (w.depth[i] as u32 / 4).min(127) as u8;
                        water_class::OPEN + d
                    } else if w.is(i, kind::SALT) {
                        water_class::SALT
                    } else if w.is(i, kind::STREAM) {
                        let f = w.flow[i][m];
                        if f == 0 {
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

        // Same rule as the weather's floods: rise[i] under the flood's rise times the cell's
        // share of the rain (at most 1.5).
        let mean_rain = (0..cells).map(|i| land.climate.rain[i] as f64).sum::<f64>() / cells as f64;
        let flood_at = (0..cells)
            .map(|i| {
                let rise = w.rise[i];
                if rise == 0 {
                    return 0;
                }
                let share = (land.climate.rain[i] as f64 / mean_rain.max(1.0)).min(1.5);
                (rise as f64 / share.max(0.1)).min(u16::MAX as f64) as u16
            })
            .collect();

        let outcrop = (0..cells)
            .map(|i| {
                s.depth[i] < 5
                    && land.rock[i] != Rock::Alluvium
                    && !w.is(i, kind::STREAM | kind::POND | kind::MARSH | kind::SALT)
            })
            .collect();

        Self {
            size: n,
            cell_m: land.config.cell_m,
            outcrop,
            height: land.elevation.iter().map(|&e| e as f32 / 100.0).collect(),
            top,
            side,
            cover,
            wet,
            water,
            flood_at,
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
        for i in 0..cells {
            let mut water = self.water[i][m];
            if day.flood_cm > 0
                && water < water_class::OPEN
                && self.flood_at[i] > 0
                && (self.flood_at[i] as u32) <= day.flood_cm
            {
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
        }
        out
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
    /// How high flood water stands for drawing, cm: today's flood, fading over the next days.
    pub flood_cm: u32,
    /// Cells on fire.
    pub burning: u32,
    pub burn: Rle,
    pub events: Vec<WeatherEvent>,
}

/// Every day the sim has run, in order, so a view can show any of them.
#[derive(Clone, Debug, Default)]
pub struct History {
    pub days: Vec<Day>,
}

impl History {
    /// Record the weather's current day. Call once per new day.
    pub fn record(&mut self, w: &Weather) {
        let today_flood = w
            .events
            .iter()
            .filter_map(|e| match e {
                WeatherEvent::Flood { rise_cm, .. } => Some(*rise_cm),
                _ => None,
            })
            .max()
            .unwrap_or(0);
        // Water drains off over a few days.
        let fading = self.days.last().map_or(0, |d| d.flood_cm * 55 / 100);
        let fading = if fading < 10 { 0 } else { fading };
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
            flood_cm: today_flood.max(fading),
            burning: w.burn.iter().filter(|&&b| b == 255).count() as u32,
            burn: Rle::encode(&w.burn),
            events: w.events.clone(),
        });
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
        let scene = Scene::new(sim.world().resource::<Land>());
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
            h.record(sim.world().resource::<Weather>());
        }
        assert_eq!(h.len(), 360);
        let f = scene.frame(&h.days[100]);
        assert_eq!(f.len(), n * n * 4);
        // The ground is greener in some months than others.
        let lo = scene.season_green.iter().min().unwrap();
        let hi = scene.season_green.iter().max().unwrap();
        assert!(hi - lo > 100, "{:?}", scene.season_green);
    }
}
