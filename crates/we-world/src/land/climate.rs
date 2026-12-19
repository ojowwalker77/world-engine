//! Climate and seasons: the long-run weather each place lives with, worked out from the land.
//!
//! - **Heat.** Warmer toward the equator, about 6.5 °C cooler per kilometre of height, and
//!   steadier near the sea: the coast is mild, the inland basin has hot summers and cold
//!   winters.
//! - **Rain.** Storms come in from the sea on the west wind. Air forced up a slope cools and
//!   drops rain, so the windward upland is wet; air that has crossed the ridge is spent and
//!   warms as it sinks, so the land beyond is dry (rain shadow). Moisture is carried cell by cell
//!   along the wind and wrung out as it climbs, the way mapgen4 does it.
//! - **Seasons.** Each cell keeps a yearly mean and swing; months follow a fixed curve with the
//!   warmest month in July. Away from the tropics rain falls mostly in winter. In the tropics
//!   rain follows the belt of rising air that trails the overhead sun north and south through
//!   the year: near the equator it passes twice, so there are two wet seasons and two dry ones;
//!   further out it passes once, so one wet summer and a long dry winter.
//!
//! Stored as integers. Months are 0 = January to 11 = December.

use super::Land;
use super::grid::Grid;

/// Where each month sits on the year's warm curve: -1 in January, +1 in July. Exact constants,
/// not `cos`, so every machine agrees.
pub const YEAR_CURVE: [f64; 12] = [
    -1.0,
    -0.866_025_403_784_438_6,
    -0.5,
    0.0,
    0.5,
    0.866_025_403_784_438_6,
    1.0,
    0.866_025_403_784_438_6,
    0.5,
    0.0,
    -0.5,
    -0.866_025_403_784_438_6,
];

pub const MONTH_NAMES: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Climate {
    /// Yearly mean air temperature, tenths of °C.
    pub temp: Vec<i16>,
    /// Half the gap between the warmest and coldest month, tenths of °C.
    pub swing: Vec<i16>,
    /// Rain in a year, mm.
    pub rain: Vec<u16>,
    /// How much of the rain falls in winter rather than summer, 0..=1000. 500 is even.
    pub winter_rain: Vec<u16>,
    /// Water the air could take back from wet ground in a year (potential evaporation), mm.
    pub pet: Vec<u16>,
    /// Steps to the nearest sea cell.
    pub sea_dist: Vec<u16>,
    /// Daylight at mid-month, minutes, same everywhere on the map.
    pub daylight: [u16; 12],
    /// How much the tropical rain belt rules the year's rain here, 0..=1000. 0 away from the
    /// tropics, where the winter rule alone decides.
    pub tropics: u16,
    /// Share of the year's rain the tropical rain belt brings in each month, thousandths.
    pub belt: [u16; 12],
}

impl Climate {
    /// Mean temperature of month `m` at cell `i`, tenths of °C.
    pub fn month_temp(&self, i: usize, m: usize) -> i32 {
        self.temp[i] as i32 + (self.swing[i] as f64 * YEAR_CURVE[m % 12]).round() as i32
    }

    /// Rain in month `m` at cell `i`, mm.
    pub fn month_rain(&self, i: usize, m: usize) -> u32 {
        // Share of the year's rain in this month: winter-heavy when winter_rain > 500.
        let tilt = (self.winter_rain[i] as f64 - 500.0) / 500.0;
        let mut share = (1.0 - tilt * YEAR_CURVE[m % 12]) / 12.0;
        if self.tropics > 0 {
            let t = self.tropics as f64 / 1000.0;
            share = (1.0 - t) * share + t * self.belt[m % 12] as f64 / 1000.0;
        }
        (self.rain[i] as f64 * share).round().max(0.0) as u32
    }

    /// Rain over potential evaporation, 0..=1000+ (thousandths). Under 200 is desert, under 500
    /// dry, over 650 humid.
    pub fn aridity(&self, i: usize) -> u32 {
        (self.rain[i] as u32 * 1000) / (self.pet[i] as u32).max(1)
    }

    /// Warmth for growing: degree-days above 5 °C in a year.
    pub fn growing_degree_days(&self, i: usize) -> u32 {
        (0..12)
            .map(|m| ((self.month_temp(i, m) - 50).max(0) * 30 / 10) as u32)
            .sum()
    }

    /// Months whose mean is below freezing.
    pub fn frost_months(&self, i: usize) -> u32 {
        (0..12).filter(|&m| self.month_temp(i, m) < 0).count() as u32
    }

    /// Months with under 20 mm of rain.
    pub fn dry_months(&self, i: usize) -> u32 {
        (0..12).filter(|&m| self.month_rain(i, m) < 20).count() as u32
    }

    pub fn hash_into(&self, h: &mut we_core::hash::StateHasher) {
        for i in 0..self.temp.len() {
            h.write(&self.temp[i].to_le_bytes());
            h.write(&self.swing[i].to_le_bytes());
            h.write(&self.rain[i].to_le_bytes());
            h.write(&self.winter_rain[i].to_le_bytes());
            h.write(&self.pet[i].to_le_bytes());
            h.write(&self.sea_dist[i].to_le_bytes());
        }
        for d in self.daylight {
            h.write(&d.to_le_bytes());
        }
        if self.tropics > 0 {
            h.write(&self.tropics.to_le_bytes());
            for b in self.belt {
                h.write(&b.to_le_bytes());
            }
        }
    }
}

/// Steps from every cell to the nearest sea cell (multi-source breadth-first, 8 neighbours).
fn sea_distance(g: Grid, land: &Land) -> Vec<u16> {
    let mut dist = vec![u16::MAX; g.len()];
    let mut queue = std::collections::VecDeque::new();
    for (i, d) in dist.iter_mut().enumerate() {
        if land.is_sea(i) {
            *d = 0;
            queue.push_back(i);
        }
    }
    while let Some(i) = queue.pop_front() {
        let next = dist[i].saturating_add(1);
        for (j, _) in g.around(i) {
            if dist[j] == u16::MAX {
                dist[j] = next;
                queue.push_back(j);
            }
        }
    }
    dist
}

/// Box blur along rows then columns, `r` cells each way, edges clamped.
fn blur(g: Grid, v: &[f64], r: usize) -> Vec<f64> {
    let n = g.n;
    let pass = |src: &[f64], along_x: bool| {
        let mut out = vec![0.0; src.len()];
        for a in 0..n {
            for b in 0..n {
                let mut sum = 0.0;
                let mut cnt = 0.0;
                for k in b.saturating_sub(r)..=(b + r).min(n - 1) {
                    let i = if along_x { a * n + k } else { k * n + a };
                    sum += src[i];
                    cnt += 1.0;
                }
                out[if along_x { a * n + b } else { b * n + a }] = sum / cnt;
            }
        }
        out
    };
    pass(&pass(v, true), false)
}

pub fn climate(land: &Land) -> Climate {
    let n = land.size();
    let g = Grid { n };
    let cfg = &land.config;
    let cell_m = cfg.cell_m as f64;
    let lat = cfg.latitude as f64;
    let sea_dist = sea_distance(g, land);
    // With no sea on the map, the coast is `coast_km` away in every direction.
    let km = |i: usize| match sea_dist[i] {
        u16::MAX => cfg.coast_km as f64,
        d => d as f64 * cell_m / 1000.0 + cfg.coast_km as f64,
    };
    // How far the sea's hold on the weather reaches. Up to 40° the inland heat builds within
    // about 20 km. Further north the westerlies carry sea air far inland, so the change is
    // spread over about 100 km by 60° (western Norway: Bergen on the coast, Voss 80 km up the
    // fjords and Lillehammer behind the mountains run from a 6 °C to a 12 °C swing).
    let north = ((lat.abs() - 40.0) / 20.0).clamp(0.0, 1.0);
    let reach_km = 20.0 + 80.0 * north;
    let inland = |i: usize| (km(i) / reach_km).min(1.0);

    // Heat. Sea-level yearly mean by latitude: about 29 °C less a third of a degree per degree
    // up to 40°, then cooling faster toward the pole (Naples 16 °C at 41°, Brussels 10.5 °C at
    // 51°, Bergen 7.6 °C and Oslo 6.3 °C at 60°; WMO 1991-2020 normals). Inland ground runs a
    // degree warmer in the warm belt, but in the north its long winters make it colder
    // (Voss 5.6 °C, Lillehammer 3.6 °C, both near 61°).
    let sea_level_mean = if lat.abs() <= 40.0 {
        29.0 - 0.33 * lat
    } else {
        29.0 - 0.33 * 40.0 - 0.52 * (lat.abs() - 40.0)
    };
    let inland_warmth = 1.0 - 1.5 * north;
    let mut temp = vec![0.0; g.len()];
    let mut swing = vec![0.0; g.len()];
    for i in 0..g.len() {
        let h = if land.is_sea(i) {
            0.0
        } else {
            land.height_m(i)
        };
        temp[i] = sea_level_mean - 0.0065 * h + inland_warmth * inland(i);
        // Inland summers and winters drift apart, but only where the sun's height changes much
        // through the year: on the equator the months stay alike even far from the sea.
        swing[i] = 0.12 * lat + 1.8 + 5.0 * inland(i) * (lat / 30.0).min(1.0);
    }

    // Rain: carry moisture east along each row on the west wind.
    let mut rain = vec![0.0; g.len()];
    // Moisture spent per mm of rain per metre travelled; about 30 km of wet upland uses up half.
    let spend = 1.0 / 0.8e7;
    let q0 = cfg.rain_mm as f64 / 420.0;
    for y in 0..n {
        let mut q: f64 = q0;
        let mut prev_h = if land.is_sea(y * n) {
            0.0
        } else {
            land.height_m(y * n)
        };
        for x in 0..n {
            let i = y * n + x;
            if land.is_sea(i) {
                q = (q + 0.1 * q0).min(q0);
                rain[i] = 380.0 * q;
                prev_h = 0.0;
                continue;
            }
            let h = land.height_m(i);
            let climb = h - prev_h;
            prev_h = h;
            // Rain from air forced up the slope, plus a little that falls anyway.
            let lifted = if climb > 0.0 {
                climb * 9.0
            } else {
                climb * 3.0
            };
            let r = (q * (420.0 + lifted)).max(q * 140.0 + 40.0);
            rain[i] = r;
            q = (q - r * cell_m * spend).max(0.05 * q0);
        }
    }
    let rain = blur(g, &rain, (n / 40).max(1));

    // Rain falls mostly in winter in the subtropics' edge (Mediterranean, about 30-40°), a bit
    // less so inland. Poleward of about 45° the westerlies' storms come all year: on a west
    // coast at 60° (Bergen) a little over half the year's rain falls October to March, and
    // inland (Oslo) a little under half, as summer showers take over.
    let winter = if lat <= 40.0 {
        (0.6 + 0.012 * lat).min(0.95)
    } else {
        0.95 - 0.4 * ((lat - 40.0) / 10.0).min(1.0)
    };

    let mut out = Climate {
        temp: temp.iter().map(|&t| (t * 10.0).round() as i16).collect(),
        swing: swing.iter().map(|&s| (s * 10.0).round() as i16).collect(),
        rain: rain
            .iter()
            .map(|&r| r.round().clamp(0.0, 9_999.0) as u16)
            .collect(),
        winter_rain: (0..g.len())
            .map(|i| ((winter - 0.15 * inland(i)) * 1000.0).round() as u16)
            .collect(),
        pet: vec![0; g.len()],
        sea_dist,
        daylight: [0; 12],
        tropics: 0,
        belt: [0; 12],
    };
    // The tropical rain belt: where the air rises, about 12° north in July and 12° south in
    // January, trailing the sun by a month. Rain falls while it is within a few degrees.
    // It rules the year inside about 18°, fades out by 28°.
    if lat < 28.0 {
        let t = if lat <= 18.0 {
            1.0
        } else {
            (28.0 - lat) / 10.0
        };
        out.tropics = (t * 1000.0).round() as u16;
        let near: Vec<f64> = YEAR_CURVE
            .iter()
            .map(|&c| {
                let d = (lat - 12.0 * c) / 6.0;
                1.0 / ((1.0 + d * d) * (1.0 + d * d))
            })
            .collect();
        let sum: f64 = near.iter().sum();
        for (b, v) in out.belt.iter_mut().zip(&near) {
            *b = (1000.0 * v / sum).round() as u16;
        }
    }
    // Potential evaporation from monthly warmth (a simple Thornthwaite-style rule).
    for i in 0..g.len() {
        let warm: i32 = (0..12).map(|m| out.month_temp(i, m).max(0)).sum();
        out.pet[i] = (150 + warm / 2).min(u16::MAX as i32) as u16;
    }
    // Day length swings more the further from the equator: about 2.2 hours each way at 32°.
    let amp_min = 4.1 * lat;
    for (m, d) in out.daylight.iter_mut().enumerate() {
        *d = (720.0 + amp_min * YEAR_CURVE[m]).round() as u16;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::{LandConfig, Rock};
    use super::*;
    use we_core::rng::Rng;

    fn land() -> Land {
        let config = LandConfig {
            size: 128,
            erosion_steps: 100,
            ..LandConfig::rift_coast()
        };
        Land::generate(config, &mut Rng::from_seed(5))
    }

    #[test]
    fn upland_is_wet_and_the_rift_is_in_its_rain_shadow() {
        let l = land();
        let c = &l.climate;
        let n = l.size();
        // Mean rain by fifths of the map, west to east, over land only.
        let mut band = [(0.0f64, 0.0f64); 5];
        for (i, r) in c.rain.iter().enumerate() {
            if !l.is_sea(i) {
                let b = (i % n) * 5 / n;
                band[b].0 += *r as f64;
                band[b].1 += 1.0;
            }
        }
        let mean: Vec<f64> = band.iter().map(|(s, k)| s / k.max(1.0)).collect();
        let wettest = mean.iter().cloned().fold(0.0, f64::max);
        assert!(
            mean[4] < wettest * 0.5,
            "east not in a rain shadow: {mean:?}"
        );
        assert!(mean[4] < 300.0, "{mean:?}");
        assert!(wettest > 500.0, "{mean:?}");
    }

    #[test]
    fn high_ground_is_colder_and_winters_are_wet() {
        let l = land();
        let c = &l.climate;
        let top = (0..l.size() * l.size())
            .max_by_key(|&i| l.elevation[i])
            .unwrap();
        let shore = (0..l.size() * l.size())
            .find(|&i| !l.is_sea(i) && c.sea_dist[i] == 1 && l.elevation[i] < 5_000)
            .unwrap();
        assert!(
            c.temp[top] < c.temp[shore] - 40,
            "{} vs {}",
            c.temp[top],
            c.temp[shore]
        );
        assert!(c.month_temp(shore, 6) > c.month_temp(shore, 0) + 80);
        assert!(c.month_rain(shore, 0) > c.month_rain(shore, 6) * 3);
        assert!(c.daylight[5] > c.daylight[11] + 200);
        let _ = Rock::Granite;
    }

    #[test]
    fn on_the_equator_there_are_two_wet_seasons_and_two_dry_ones() {
        let l = Land::generate(LandConfig::rift_floor(), &mut Rng::from_seed(2));
        let c = &l.climate;
        let i = l.index(l.size() * 3 / 4, l.size() / 2);
        let r: Vec<u32> = (0..12).map(|m| c.month_rain(i, m)).collect();
        // Wet months: above the year's mean. They come in two runs, with dry months between.
        let mean = r.iter().sum::<u32>() / 12;
        let starts = (0..12)
            .filter(|&m| r[m] > mean && r[(m + 11) % 12] <= mean)
            .count();
        assert_eq!(starts, 2, "{r:?}");
        assert!(c.dry_months(i) >= 4, "{r:?}");
        // The months hardly differ in warmth.
        assert!(c.swing[i] < 40, "swing {}", c.swing[i]);
    }
}
