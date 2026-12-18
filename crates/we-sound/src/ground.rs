//! What a foot meets on a cell. [`Ground`] is the cell in the sim's own terms; [`Surface`] is
//! what those terms mean to a foot. This is the only bridge between the world and footsteps:
//! a new rock, a wet year or a snowfall changes the sound with no sound work.

use we_world::cell::Cell;
use we_world::land::Land;
use we_world::land::rock::Rock;
use we_world::life::plants::Plants;
use we_world::weather::Weather;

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
    /// Water standing or running over the ground, flood included, cm.
    pub water_cm: f64,
    /// Ground-layer plant cover (grass, reed), 0..1.
    pub stems: f64,
}

impl Ground {
    /// Reads cell `i` through the shared cell reader, so a foot meets the same wet ground and
    /// water the view shows. Weather and plants are optional so a bare land can still be heard.
    pub fn at(land: &Land, weather: Option<&Weather>, plants: Option<&Plants>, i: usize) -> Self {
        Self::from(Cell::at(land, weather, plants, i))
    }
}

impl From<Cell> for Ground {
    fn from(c: Cell) -> Self {
        Ground {
            rock: c.rock,
            soil_cm: c.soil_cm,
            sand: c.sand,
            clay: c.clay,
            humus: c.humus,
            wet: c.surface_wet(),
            snow_mm: c.snow_mm,
            temp_c: c.temp_c,
            water_cm: c.water_over_cm(),
            stems: c.stems,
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
        // Welded ash: soft, crumbly, gritty.
        Rock::Tuff => (0.5, 0.55),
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
