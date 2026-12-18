//! What a foot meets on a cell. [`Ground`] is the cell in the sim's own terms; [`Surface`] is
//! what those terms mean to a foot. This is the only bridge between the world and footsteps:
//! a new rock, a wet year or a snowfall changes the sound with no sound work.

use we_world::land::Land;
use we_world::land::rock::Rock;
use we_world::land::water::kind;
use we_world::life::plants::{self, Layer, Plants};
use we_world::weather::Weather;

/// What every cell is measured against: the valley's mean temperature each month, tenths of
/// °C. The weather keeps one temperature for the whole valley; a cell is that much warmer or
/// colder than it as its own climate is against the valley's (high ground is colder).
#[derive(Clone, Debug)]
pub struct Valley {
    mean_temp: [f64; 12],
}

impl Valley {
    pub fn of(land: &Land) -> Self {
        let cells: Vec<usize> = (0..land.rock.len()).filter(|&i| !land.is_sea(i)).collect();
        let k = cells.len().max(1) as f64;
        Valley {
            mean_temp: std::array::from_fn(|m| {
                cells
                    .iter()
                    .map(|&i| land.climate.month_temp(i, m) as f64)
                    .sum::<f64>()
                    / k
            }),
        }
    }

    /// Air temperature at cell `i` today, °C.
    pub fn temp_c(&self, land: &Land, w: &Weather, i: usize) -> f64 {
        let m = w.month as usize % 12;
        (w.temperature as f64 + land.climate.month_temp(i, m) as f64 - self.mean_temp[m]) / 10.0
    }
}

/// A cell as the sim describes it, at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    pub rock: Rock,
    /// Soil over the rock, cm.
    pub soil_cm: f64,
    /// Sand and clay shares of the soil, percent.
    pub sand: f64,
    pub clay: f64,
    /// Organic matter, percent.
    pub humus: f64,
    /// How wet the top of the ground is, 0 (dust dry) to 1 (soaked).
    pub wet: f64,
    /// Snow lying, as mm of water.
    pub snow_mm: f64,
    /// Air temperature, °C.
    pub temp_c: f64,
    /// Water standing or running over the ground, cm.
    pub water_cm: f64,
    /// Ground-layer plant cover (grass, reed), 0..1.
    pub stems: f64,
    /// Tree cover overhead (oak, willow), 0..1.
    pub canopy: f64,
}

impl Ground {
    /// Reads cell `i`. Weather and plants are optional so a bare land can still be heard.
    pub fn at(
        land: &Land,
        valley: &Valley,
        weather: Option<&Weather>,
        plants: Option<&Plants>,
        i: usize,
    ) -> Self {
        let soil = &land.soil;
        let water = &land.water;
        let month = weather.map_or(6, |w| w.month as usize % 12);
        // Wet at the surface where the water table is near, in marsh, or where the root zone
        // is full after rain.
        let table = (1.0 - water.table[i] as f64 / 120.0).clamp(0.0, 1.0);
        let marsh = if water.is(i, kind::MARSH) { 0.9 } else { 0.0 };
        let roots = plants.map_or(0.0, |p| p.wetness(i).clamp(0.0, 1.0) * 0.8);
        // Running water: depth grows with flow as rivers do, about flow^0.4 (Leopold and
        // Maddock's hydraulic geometry), about 10 cm for 50 l/s.
        let flow_m3 = water.flow[i][month] as f64 / 1000.0;
        let stream_cm = if flow_m3 > 0.002 {
            30.0 * flow_m3.powf(0.4)
        } else {
            0.0
        };
        Ground {
            rock: land.rock[i],
            soil_cm: soil.depth[i] as f64,
            sand: soil.sand[i] as f64,
            clay: soil.clay[i] as f64,
            humus: soil.humus[i] as f64 / 10.0,
            wet: table.max(marsh).max(roots),
            snow_mm: weather.map_or(0.0, |w| w.snow[i] as f64),
            temp_c: weather.map_or(15.0, |w| valley.temp_c(land, w, i)),
            water_cm: (water.depth[i] as f64).max(stream_cm),
            stems: plants.map_or(0.0, |p| {
                p.layer(Layer::Ground, i) as f64 / plants::FULL as f64
            }),
            canopy: plants.map_or(0.0, |p| {
                p.layer(Layer::Canopy, i) as f64 / plants::FULL as f64
            }),
        }
    }
}

/// How hard a rock face is to a foot, 0..1, and how much loose grit weathering leaves on it.
fn rock_face(rock: Rock) -> (f64, f64) {
    match rock {
        Rock::Granite => (0.95, 0.25),
        Rock::Basalt => (0.95, 0.3),
        Rock::Limestone => (0.8, 0.15),
        Rock::Sandstone => (0.6, 0.45),
        Rock::Shale => (0.45, 0.5),
        Rock::Evaporite => (0.5, 0.35),
        Rock::Alluvium => (0.3, 0.6),
    }
}

/// What a foot meets, each 0..1 unless it says otherwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    /// Stiffness: short sharp contact when high, long soft contact when low.
    pub hard: f64,
    /// Loose grains that slide and crack underfoot.
    pub loose: f64,
    /// Typical grain size, mm: fine sand hisses, grit clicks.
    pub grain_mm: f64,
    /// Sticky wet clay or peat: the foot sinks, sucks and lets out bubbles.
    pub mud: f64,
    /// How much snow covers it, and how deep, cm.
    pub snow: f64,
    pub snow_cm: f64,
    /// How far below the squeak point (−5 °C) the snow is.
    pub cold: f64,
    /// Water over the ground, as a share of a deep ford, and its depth in cm.
    pub water: f64,
    pub water_cm: f64,
    /// Stems that brush the leg.
    pub stems: f64,
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

impl Surface {
    pub fn of(g: &Ground) -> Self {
        let (rock_hard, grit) = rock_face(g.rock);
        let sand = g.sand / 100.0;
        let clay = g.clay / 100.0;
        let hum = (g.humus / 20.0).clamp(0.0, 1.0);
        let wet = g.wet.clamp(0.0, 1.0);
        // Dry clay packs hard; damp sand packs firm (wettest-but-not-soaked is firmest);
        // humus is soft.
        let soil_hard =
            (0.12 + 0.55 * clay * (1.0 - wet).powi(2) + 1.44 * sand * wet * (1.0 - wet)
                - 0.1 * hum)
                .clamp(0.0, 1.0);
        // How much soil hides the rock: 25 cm hides it fully.
        let cover = (g.soil_cm / 25.0).clamp(0.0, 1.0);
        let silt = (1.0 - sand - clay).max(0.0);
        let loose_soil = sand * (1.0 - wet).powf(1.5) + 0.15 * hum;
        let snow_cm = g.snow_mm * 0.4; // lying snow is about a quarter as dense as water
        // Wet ground freezes hard below about -2 °C: no mud, and it rings like rock.
        let freeze = ((-2.0 - g.temp_c) / 4.0).clamp(0.0, 1.0);
        let frozen = freeze * wet;
        // Under running or standing water the bed is washed gravel, not mud.
        let under = (g.water_cm / 3.0).clamp(0.0, 1.0);
        let mud = (cover * clay * 2.2 * ((wet - 0.35) / 0.55).clamp(0.0, 1.0)
            + cover * hum * wet * 0.5)
            .clamp(0.0, 1.0);
        Surface {
            hard: lerp(lerp(rock_hard, soil_hard, cover), 0.85, frozen),
            loose: lerp(grit, loose_soil, cover).clamp(0.0, 1.0),
            grain_mm: if g.water_cm > 2.0 {
                8.0 // stream and pond beds are gravel the water has washed clean
            } else {
                lerp(4.0, 0.05 + 0.45 * sand + 0.05 * silt, cover)
            },
            mud: mud * (1.0 - freeze) * (1.0 - under),
            snow: (snow_cm / 8.0).clamp(0.0, 1.0),
            snow_cm,
            cold: if g.temp_c < -5.0 {
                ((-5.0 - g.temp_c) / 10.0).clamp(0.0, 1.0)
            } else {
                0.0
            },
            water: (g.water_cm / 30.0).clamp(0.0, 1.0),
            water_cm: g.water_cm,
            stems: g.stems.clamp(0.0, 1.0),
        }
    }
}
