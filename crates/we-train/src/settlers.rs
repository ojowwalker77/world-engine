//! The settlers' arena: a band of people landing in the sandbox valley, each driven by their own
//! copy of one brain ([`we_world::life::people::mind`]), living through the valley's own year.
//!
//! - [`Valley`] grows the sandbox the way the game does and records one year of it: the air hour
//!   by hour, wind, rain and snow, the bilberry and the fish in the water month by month, the
//!   dead wood lying about.
//! - [`live`] lets the band live on that record from the landing day. Their bodies are the
//!   world's ([`we_world::life::people::Body`]): they burn food, lose water, hold or lose their
//!   warmth, need sleep, fall ill and can carry children. What the people take (berries, fish,
//!   wood) comes off the valley's own stock and grows back slowly. What they make (fires, roofs,
//!   stores of food) stays where they make it.
//!
//! The brain only chooses where to go and what to do. Everything else is a rule of the world,
//! the same for every person, written below with the numbers it uses. One thing the body does on
//! its own: people put on and take off what they wear by how cold they feel, as everyone does
//! without thinking (the reflex the people bench uses), up to the clothes and furs they brought.
//!
//! The numbers are game numbers: sensible, chosen so a valley this size can feed a band that
//! works it well, not measured from a real lake or field.
//!
//! The score is how well the band lived: days alive, condition at the end for those still
//! alive, and children born; and, for the band that was asked to do something, the work done
//! toward the ask ([`Ask`]). That pull to answer is the one social drive: stronger in diligent
//! people, weaker than staying alive, so hunger or cold can win over it.
//!
//! Brains train on short lives ([`everyday`]): a few days from any day of the year, with the
//! camp in any state (a roof or not, wood laid or not, food stored or not), asked something or
//! not. That teaches everyday competence: drinking, eating, fishing, picking berries, keeping
//! warm, resting, and answering an ask. Nothing in training looks ahead to a winter; seeing a
//! band through one is the asker's part (see [`Asks::Player`]).

#![allow(clippy::needless_range_loop, clippy::collapsible_if)]

use we_core::prelude::*;
use we_core::rng::Rng as WorldRng;
use we_genes::band::{BABY, Band, ELDER};
use we_genes::traits::{BODY, MIND};

use crate::kin::{Census, Counted, Families, KEPT_YEARS, Kin, PAIR_EVERY, Pass, WEAN_YEARS};
use we_world::land::{Land, LandConfig, LandPlugin};
use we_world::life::animals::{self, Animals, AnimalsPlugin, Sex, drinkable};
use we_world::life::people::born::build_of;
use we_world::life::people::mind::{
    self, Choice, Go, INPUTS, Mind, PLACES, TASK_LIST, TASKS, Task,
};
use we_world::life::people::{Act, Body, Build, Death, Exposure, LifeEvent, Newborn};
use we_world::life::plants::{FULL, Kind, Plants, PlantsConfig, PlantsPlugin};
use we_world::weather::{Calendar, DAYS_PER_MONTH, Weather, WeatherPlugin};

/// Days in the world's year.
pub const YEAR_DAYS: u32 = 360;

// --- Food, as people eat it --------------------------------------------------------------

/// Energy in fresh fish, kcal/kg (whole trout and char, about 1,000-1,400 for the flesh).
pub const FISH_KCAL_KG: f32 = 1000.0;
/// Energy in bilberries, kcal/kg (about 43 kcal per 100 g).
pub const BERRY_KCAL_KG: f32 = 430.0;
/// Bilberries a season brings on ground fully covered by bilberry, kg/m² (a game number, about
/// twenty times a good Nordic year, so berries are a real harvest).
pub const BERRY_KG_M2: f32 = 0.4;
/// How many times more fish the lake holds for people than the world's fish field says (a game
/// number, so the lake can feed a band all year with work).
pub const FISH_GAME: f32 = 100.0;
/// Days of the 360-day year when bilberries begin to ripen, are all ripe, begin to fall and
/// are gone (late July to late September in southern Norway).
pub const BERRY_DAYS: [u32; 4] = [200, 215, 245, 270];
/// Berries a person picks in an hour by hand where they are thick, kg (Finnish pickers
/// manage 1-3 kg an hour; by hand without a rake, the low end).
pub const PICK_KG_H: f32 = 1.0;
/// Share of the fish within a cast that a person with a line or a small net takes in an hour.
pub const CATCH_SHARE_H: f32 = 0.08;
/// Most fish one person lands in an hour, kg.
pub const CATCH_MOST_KG_H: f32 = 3.0;
/// Cells either way that a cast or a net reaches from the shore.
pub const CAST_CELLS: i32 = 2;
/// Share of what people took out of the water that fish swimming in from the rest of the lake
/// make good in a day.
pub const FISH_BACK_DAY: f32 = 0.03;
/// Days of air over which the lake freezes, and how much of a summer catch fishing through the
/// ice brings.
pub const ICE_DAYS: usize = 14;
pub const ICE_CATCH: f32 = 0.15;
/// Dead wood a person picks up and breaks in an hour, kg.
pub const GATHER_KG_H: f32 = 25.0;
/// Least food a person carries, kg, and the most food and wood together, kg.
pub const CARRY_KG: f32 = 30.0;
/// Weight of food as carried, kcal/kg (fresh fish and berries; dried food weighs less).
pub const CARRIED_KCAL_KG: f32 = 1000.0;
/// Most a person eats in a quarter hour of eating, kcal.
pub const MEAL_KCAL: f32 = 1200.0;
/// Water in fresh food, L per kcal.
pub const FOOD_WATER_L_KCAL: f32 = 0.0005;
/// Share of food lost in a day: under a roof (dried, smoked, kept dry) and in the open or
/// carried (fresh fish keeps a few days, berries a week or two).
pub const SPOILS_ROOF_DAY: f32 = 0.003;
pub const SPOILS_OPEN_DAY: f32 = 0.03;

// --- Fields -------------------------------------------------------------------------------

/// Days of the year when the ground can be sown (late April to late June) and when the crop
/// stands ripe to reap (late August to early October); what is not reaped by the end is lost
/// to the frost.
pub const SOW_DAYS: [u32; 2] = [110, 175];
pub const REAP_DAYS: [u32; 2] = [235, 280];
/// Cells either way of where a person stands that they dig and sow when farming there.
pub const PLOT_CELLS: i32 = 4;
/// Person-hours to dig and sow a cell, and to reap it.
pub const SOW_H_CELL: f32 = 3.0;
pub const REAP_H_CELL: f32 = 2.0;
/// Grain a sown cell gives in a summer of usual warmth, kcal (barley, a game number: about
/// 7 t/ha, rich so that a band asked to sow and reap well can lay in a good part of its
/// winter's food; the lake alone cannot feed it through the ice).
pub const GRAIN_KCAL_CELL: f32 = 40_000.0;
/// Warmth above 5 °C a crop wants over the summer, degree-days: a warmer summer gives more, a
/// cold one less (from half up to one and a half times the usual).
pub const CROP_DEGREE_DAYS: f32 = 900.0;

// --- Fire and roofs ----------------------------------------------------------------------

/// Wood a fire burns in an hour, kg (a small open fire; a longhouse hearth in winter burned
/// 10-20 kg a day).
pub const FIRE_KG_H: f32 = 1.0;
/// Least wood it takes to start a fire, kg.
pub const FIRE_START_KG: f32 = 1.0;
/// Heat reaching a person sitting or lying by a fire, W.
pub const FIRE_W: f32 = 60.0;
/// How much warmer the air under a whole roof is, °C, with no fire and with one.
pub const ROOF_C: f32 = 2.0;
pub const ROOF_FIRE_C: f32 = 12.0;
/// Air inside a roof that a fire is kept to, °C, and above which no one sits by a fire.
pub const COMFORT_C: f32 = 18.0;
/// Wood and work a roof for the band takes: a small timber and turf hut, kg and hours.
pub const ROOF_WOOD_KG: f32 = 300.0;
pub const ROOF_WORK_H: f32 = 120.0;
/// What the sail and the boat give at the landing, as a share of a whole roof.
pub const BOAT_ROOF: f32 = 0.5;

// --- Bodies ------------------------------------------------------------------------------

/// Weight of a body kept well (fed, watered, warm, rested) in the score, against a whole
/// for a year alive.
pub const EASE_WEIGHT: f64 = 0.3;
/// Food each person carries off the boat: what is left from the crossing, a few days' worth.
pub const PROVISIONS_KCAL: f32 = 6000.0;
/// Weight in the score of answering an ask well all life long (a working day's worth of the
/// asked work each day, see [`ASK_H_DAY`]): below a life's whole, so needs win when it counts.
pub const ASK_WEIGHT: f64 = 0.8;
/// Share of its worth that asked work still in hand counts for while the ask stands: wood or
/// food carried, half at the spot, a quarter from across the valley. Laying it down at the spot
/// brings the rest; laying it down anywhere else, burning or eating it takes it back. So the
/// pull of an ask reaches the first step of its work (fetching), not only the last.
pub const CARRY_SHARE: f32 = 0.5;
/// Hours of asked work a day that count as answering fully.
pub const ASK_H_DAY: f64 = 6.0;
/// What an hour of asked work brings: wood to the spot, kg; food to the spot, kcal.
pub const ASK_WOOD_KG_H: f32 = 10.0;
pub const ASK_FOOD_KCAL_H: f32 = 1500.0;
/// Share of training lives that land in the cold half of the year (days 280 to 90).
pub const COLD_LIVES: f32 = 0.5;
/// Share of training lives in the cold half of the year whose camp was laid in for it (roof,
/// a big pile of wood, often a fire going).
pub const WINTER_CAMPS: f32 = 0.6;
/// Share of training lives that begin with people spread out from the camp, and how far, cells.
pub const SPREAD_LIVES: f32 = 0.5;
pub const SPREAD_CELLS: i32 = 15;
/// Days a training life lasts.
pub const LIFE_DAYS: u32 = 10;
/// Weight of the body's food balance in the score: food stored in the body at the end against
/// the start, per day of a day's need ([`DAY_NEED_KCAL`]); only a loss counts. Living off the
/// body's own stores is felt long before it kills, as hunger is.
pub const BALANCE_WEIGHT: f64 = 1.0;
pub const DAY_NEED_KCAL: f32 = 2000.0;
/// Walking and running speed on bare ground, m/s, and loaded (over 15 kg).
pub const WALK_MS: f32 = 1.25;
pub const RUN_MS: f32 = 2.5;
pub const LOADED_MS: f32 = 1.0;
/// Most a person wears awake (wool, cloak and furs) and lies under (with fur bedding), clo.
pub const DRESSED_CLO: f32 = 3.0;
pub const BEDDED_CLO: f32 = 5.0;
/// Water too deep to wade, cm.
pub const WADE_CM: u16 = 30;

/// How a run is set up.
#[derive(Clone, Debug)]
pub struct Setup {
    /// People in the band.
    pub people: usize,
    /// Day of the year they land (0 = 1 January; 140 = 20 May).
    pub landing_day: u32,
    pub days: u32,
    /// Hours a choice lasts.
    pub step_h: f32,
    /// What the camp at the landing spot holds when the run begins.
    pub start: Start,
    /// What the band is asked to do.
    pub asks: Asks,
    /// How strong people's whims are (see [`mind::WHIM`]).
    pub whim: f32,
    /// A generation pass during the run, if any (see [`crate::kin`]).
    pub pass: Option<Pass>,
    /// Each autumn the camp is laid in for the winter (see [`STOCK_DAY`]): a stand-in for
    /// what the player will do, until the player's cards do it.
    pub autumn_stock: bool,
}

/// Day of the year the autumn stock is laid in, and what it holds: a whole roof at the camp,
/// and wood and food for each person alive, about a winter's worth.
pub const STOCK_DAY: u32 = 280;
pub const STOCK_WOOD_KG: f32 = 3000.0;
pub const STOCK_FOOD_KCAL: f32 = 600_000.0;

impl Default for Setup {
    fn default() -> Self {
        Setup {
            people: 11,
            landing_day: 140,
            days: YEAR_DAYS,
            step_h: 0.25,
            start: Start::default(),
            asks: Asks::None,
            whim: mind::WHIM,
            pass: None,
            autumn_stock: false,
        }
    }
}

/// The camp at the landing spot when a run begins, and the food each person carries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    /// A whole roof stands there (the boat's sail gives half a roof anyway).
    pub roof: bool,
    /// Wood laid for a fire, kg.
    pub pile_kg: f32,
    /// That wood is burning.
    pub fire: bool,
    /// People begin spread out up to this many cells from the camp, out at their day's work
    /// (0: all at the camp).
    pub spread: i32,
    /// Food stored, kcal.
    pub store_kcal: f32,
    /// Food each person carries, kcal.
    pub provisions_kcal: f32,
    /// Dead wood each person carries, kg.
    pub wood_kg: f32,
    /// People come in worn by whatever came before: each drawn somewhere between fresh and
    /// hungry, thirsty, thin and tired.
    pub worn: bool,
}

impl Default for Start {
    fn default() -> Self {
        Start {
            roof: false,
            pile_kg: 0.0,
            fire: false,
            spread: 0,
            store_kcal: 0.0,
            provisions_kcal: PROVISIONS_KCAL,
            wood_kg: 0.0,
            worn: false,
        }
    }
}

/// What a band can be asked: bring wood to a spot, bring food to it, build a roof on it, or
/// sow the ground around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Wood,
    Food,
    Build,
    Sow,
}

pub const ASK_LIST: [Ask; mind::ASK_KINDS] = [Ask::Wood, Ask::Food, Ask::Build, Ask::Sow];

impl Ask {
    pub fn name(self) -> &'static str {
        match self {
            Ask::Wood => "bring wood",
            Ask::Food => "bring food",
            Ask::Build => "build a roof",
            Ask::Sow => "sow",
        }
    }
}

/// Who asks what.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Asks {
    /// Nobody asks anything: the band is left to itself.
    None,
    /// One ask all run long, at `cell` (the landing spot if `None`).
    Steady(Ask, Option<usize>),
    /// A sensible asker who looks ahead to winter, each morning, at the landing spot: sow in
    /// spring, then a roof, then wood and food laid in for the cold (see [`player_ask`]).
    Player,
    /// Whoever watches the run asks, at any step ([`Watch::ask`]): the game's player.
    Watched,
}

/// Wood and food the asker wants laid in at the camp before it stops asking, per person.
pub const PLAYER_WOOD_KG: f32 = 3000.0;
pub const PLAYER_FOOD_KCAL: f32 = 150_000.0;

/// Cells' worth the asker wants sown around the camp.
pub const PLAYER_SOW_CELLS: f32 = 40.0;

/// The asker's pick for today at the camp `at`: what a player looking ahead to winter would
/// ask: sow in spring, reap what is ripe, a roof, then wood and food laid in. Only the
/// yardstick for what asks can do; nothing trains on it.
/// `camp_sown`: cells' worth sown around the camp; `ripe_kcal`: ripe grain standing there.
#[allow(clippy::too_many_arguments)]
pub fn player_ask(
    camp_sown: f32,
    ripe_kcal: f32,
    roof: f32,
    pile_kg: f32,
    store_kcal: f32,
    people: usize,
    day: u32,
) -> Option<Ask> {
    let sowing = (SOW_DAYS[0]..SOW_DAYS[1]).contains(&day);
    if (sowing && camp_sown < PLAYER_SOW_CELLS) || ripe_kcal > 1000.0 {
        Some(Ask::Sow)
    } else if roof < 1.0 {
        Some(Ask::Build)
    } else if pile_kg < PLAYER_WOOD_KG
        && (day.is_multiple_of(2) || store_kcal >= PLAYER_FOOD_KCAL * people as f32)
    {
        Some(Ask::Wood)
    } else if store_kcal < PLAYER_FOOD_KCAL * people as f32 {
        Some(Ask::Food)
    } else {
        None
    }
}

/// A training life: `base` (its `days` long, [`LIFE_DAYS`] usually) with a landing day
/// anywhere in the year, the camp in a drawn state and maybe an ask, all drawn from `seed`.
pub fn everyday(base: &Setup, v: &Valley, seed: u64) -> Setup {
    let mut r = WorldRng::from_seed(seed ^ 0xE7E2_4DA7);
    let mut s = base.clone();
    s.landing_day = if r.unit_f32() < COLD_LIVES {
        (280 + (r.unit_f32() * 170.0) as u32) % YEAR_DAYS
    } else {
        ((r.unit_f32() * YEAR_DAYS as f32) as u32).min(YEAR_DAYS - 1)
    };
    let people = s.people as f32;
    s.start = Start {
        roof: r.unit_f32() < 0.5,
        pile_kg: if r.unit_f32() < 0.5 {
            10.0 + 70.0 * r.unit_f32()
        } else {
            0.0
        },
        store_kcal: if r.unit_f32() < 0.4 {
            people * 10_000.0 * r.unit_f32()
        } else {
            0.0
        },
        provisions_kcal: PROVISIONS_KCAL * r.unit_f32(),
        worn: r.unit_f32() < 0.7,
        wood_kg: 0.0,
        fire: false,
        spread: if r.unit_f32() < SPREAD_LIVES {
            SPREAD_CELLS
        } else {
            0
        },
    };
    // A camp laid in for the cold, as a band that was asked well has it: a roof, a big pile
    // of wood, often a fire going, often food stored.
    let cold = !(90..280).contains(&s.landing_day);
    if cold && r.unit_f32() < WINTER_CAMPS {
        s.start.roof = true;
        s.start.pile_kg = 200.0 + 1300.0 * r.unit_f32();
        s.start.fire = r.unit_f32() < 0.5;
        if r.unit_f32() < 0.5 {
            s.start.store_kcal = people * (5_000.0 + 35_000.0 * r.unit_f32());
        }
    }
    // Some lives begin with wood in hand, picked up on the way.
    if r.unit_f32() < 0.4 {
        s.start.wood_kg = 5.0 + 25.0 * r.unit_f32();
    }
    s.asks = if r.unit_f32() < 0.5 {
        Asks::None
    } else {
        let mut ask = ASK_LIST[((r.unit_f32() * 4.0) as usize).min(3)];
        let sowing = (SOW_DAYS[0]..SOW_DAYS[1]).contains(&s.landing_day);
        // Sowing is asked in its season: half the lives that drew it move there.
        if ask == Ask::Sow && !sowing {
            if r.unit_f32() < 0.5 {
                let span = SOW_DAYS[1] - SOW_DAYS[0];
                s.landing_day = SOW_DAYS[0] + ((r.unit_f32() * span as f32) as u32).min(span - 1);
            } else {
                ask = Ask::Wood;
            }
        }
        let at_camp = r.unit_f32() < 0.6;
        // A roof is asked for where none stands yet.
        if ask == Ask::Build && at_camp {
            s.start.roof = false;
        }
        let cell = if at_camp {
            None
        } else {
            let m = v.days[s.landing_day as usize].month;
            let spots: Vec<usize> = near(v.n, v.landing, 12).filter(|&j| v.walk[m][j]).collect();
            Some(spots[((r.unit_f32() * spots.len() as f32) as usize).min(spots.len() - 1)])
        };
        Asks::Steady(ask, cell)
    };
    s
}

/// One recorded day.
#[derive(Clone, Debug)]
pub struct Day {
    pub air: [f32; 24],
    pub wind_ms: f32,
    pub rain_mm: f32,
    pub month: usize,
}

/// The sandbox valley and one year of its weather, plants and fish, as people meet them.
#[derive(Clone)]
pub struct Valley {
    pub land: Land,
    pub n: usize,
    pub cell_m: f32,
    pub latitude: f32,
    /// Day 0 is 1 January.
    pub days: Vec<Day>,
    /// Snow lying on each cell each day, m deep.
    pub snow_m: Vec<Vec<f32>>,
    /// Bilberry cover per cell, 0..1.
    pub bilberry: Vec<f32>,
    /// Fish per cell in each month, kg/m².
    pub fish: Vec<Vec<f32>>,
    /// Dead wood lying per cell, kg/m².
    pub wood: Vec<f32>,
    /// Per month, per cell: can be walked on (no water deeper than a wade).
    pub walk: Vec<Vec<bool>>,
    /// Per month, per cell: water to drink on it or next to it.
    pub drink: Vec<Vec<bool>>,
    /// Where the band lands: walkable ground at the lake's sandy western shore.
    pub landing: usize,
    /// How well this year's summer ripens a crop: 1 is a usual summer.
    pub crop_warmth: f32,
    /// Days the lake is frozen over: the mean air of the last two weeks below freezing.
    pub ice: Vec<bool>,
}

impl Valley {
    /// Grow the sandbox (`seed`, plants grown `plant_years`), let it live a year, and record
    /// the next.
    pub fn grow(seed: u64, plant_years: u32) -> Valley {
        let mut sim: Sim<NoGame> = SimBuilder::new(seed)
            .add_plugin(LandPlugin {
                config: LandConfig::sandbox(),
            })
            .add_plugin(WeatherPlugin::default())
            .add_plugin(PlantsPlugin {
                config: PlantsConfig {
                    spin_up_years: plant_years,
                },
            })
            .add_plugin(AnimalsPlugin)
            .build();
        let per_day = sim.world().resource::<Calendar>().ticks_per_day.max(1) as u64;
        sim.run(YEAR_DAYS as u64 * per_day);
        let land = sim.world().resource::<Land>().clone();
        let n = land.size();
        let cells = n * n;
        let cell_m = land.config.cell_m as f32;
        let mut days = Vec::new();
        let mut snow_m = Vec::new();
        let mut fish = vec![vec![0.0; cells]; 12];
        let mut wood = Vec::new();
        let mut bilberry = Vec::new();
        for d in 0..YEAR_DAYS {
            sim.run(per_day);
            let w = sim.world().resource::<Weather>();
            let mut air = [0.0; 24];
            for (h, a) in air.iter_mut().enumerate() {
                *a = animals::temp_at(w, h as u32);
            }
            let month = (d / DAYS_PER_MONTH) as usize;
            days.push(Day {
                air,
                wind_ms: w.wind as f32 / 10.0,
                rain_mm: w.rain as f32 / 10.0,
                month,
            });
            snow_m.push(
                (0..cells)
                    .map(|i| animals::snow_depth_m(w.snow.get(i).copied().unwrap_or(0)))
                    .collect(),
            );
            if d % DAYS_PER_MONTH == DAYS_PER_MONTH / 2 {
                let a = sim.world().resource::<Animals>();
                fish[month] = (0..cells).map(|i| a.fields.fish_at(i)).collect();
            }
            if d == BERRY_DAYS[1] {
                let p = sim.world().resource::<Plants>();
                bilberry = (0..cells)
                    .map(|i| p.get(Kind::Bilberry, i) as f32 / FULL as f32)
                    .collect();
            }
            if d == 0 {
                wood = sim.world().resource::<Plants>().wood.clone();
            }
        }
        let walk: Vec<Vec<bool>> = (0..12)
            .map(|m| {
                (0..cells)
                    .map(|i| !land.is_sea(i) && land.water.level[i][m] < WADE_CM)
                    .collect()
            })
            .collect();
        let drink: Vec<Vec<bool>> = (0..12)
            .map(|m| {
                (0..cells)
                    .map(|i| near(n, i, 1).any(|j| drinkable(&land, j, m)))
                    .collect()
            })
            .collect();
        let landing = landing_cell(&land, &walk[4], &drink[4]);
        let degree_days: f32 = days[SOW_DAYS[1] as usize..REAP_DAYS[0] as usize]
            .iter()
            .map(|d| (d.air.iter().sum::<f32>() / 24.0 - 5.0).max(0.0))
            .sum();
        let crop_warmth = (degree_days / CROP_DEGREE_DAYS).clamp(0.5, 1.5);
        let means: Vec<f32> = days
            .iter()
            .map(|d| d.air.iter().sum::<f32>() / 24.0)
            .collect();
        let ice = (0..YEAR_DAYS as usize)
            .map(|d| {
                let last: f32 = (0..ICE_DAYS)
                    .map(|k| means[(d + YEAR_DAYS as usize - k) % YEAR_DAYS as usize])
                    .sum();
                last / (ICE_DAYS as f32) < 0.0
            })
            .collect();
        Valley {
            latitude: land.config.latitude as f32,
            land,
            n,
            cell_m,
            days,
            snow_m,
            bilberry,
            fish,
            wood,
            walk,
            drink,
            landing,
            crop_warmth,
            ice,
        }
    }

    pub fn cells(&self) -> usize {
        self.n * self.n
    }

    pub fn cell_m2(&self) -> f32 {
        self.cell_m * self.cell_m
    }
}

/// Cells within `r` of `i` (a square), `i` included.
fn near(n: usize, i: usize, r: i32) -> impl Iterator<Item = usize> {
    let (x, y) = ((i % n) as i32, (i / n) as i32);
    (-r..=r).flat_map(move |dy| {
        (-r..=r).filter_map(move |dx| {
            let (a, b) = (x + dx, y + dy);
            (a >= 0 && b >= 0 && a < n as i32 && b < n as i32).then(|| b as usize * n + a as usize)
        })
    })
}

/// The landing: walkable ground beside the lake, nearest the middle of its western shore (the
/// sandy beach), where a boat can be pulled up.
fn landing_cell(land: &Land, walk: &[bool], drink: &[bool]) -> usize {
    let n = land.size();
    let target = (0.45 * n as f32, 0.72 * n as f32);
    (0..n * n)
        .filter(|&i| walk[i] && drink[i])
        .min_by(|&a, &b| {
            let da = dist2(n, a, target);
            let db = dist2(n, b, target);
            da.total_cmp(&db).then(a.cmp(&b))
        })
        .unwrap_or(n * n / 2)
}

fn dist2(n: usize, i: usize, t: (f32, f32)) -> f32 {
    let (x, y) = ((i % n) as f32, (i / n) as f32);
    (x - t.0) * (x - t.0) + (y - t.1) * (y - t.1)
}

/// Steps to the nearest source over walkable ground (4 neighbours), and the next cell toward
/// it from every cell.
#[derive(Clone, Debug)]
struct Paths {
    steps: Vec<u16>,
    next: Vec<u32>,
    /// The source each cell's nearest path ends at.
    end: Vec<u32>,
}

const FAR: u16 = u16::MAX;

impl Paths {
    fn new(cells: usize) -> Paths {
        Paths {
            steps: vec![FAR; cells],
            next: vec![u32::MAX; cells],
            end: vec![u32::MAX; cells],
        }
    }

    fn find(&mut self, n: usize, walk: &[bool], is_source: impl Fn(usize) -> bool) {
        self.steps.fill(FAR);
        self.next.fill(u32::MAX);
        self.end.fill(u32::MAX);
        let mut queue = std::collections::VecDeque::new();
        for i in 0..n * n {
            if walk[i] && is_source(i) {
                self.steps[i] = 0;
                self.next[i] = i as u32;
                self.end[i] = i as u32;
                queue.push_back(i);
            }
        }
        while let Some(i) = queue.pop_front() {
            let (x, y) = (i % n, i / n);
            let s = self.steps[i] + 1;
            let mut try_cell = |j: usize| {
                if walk[j] && self.steps[j] == FAR {
                    self.steps[j] = s;
                    self.next[j] = i as u32;
                    self.end[j] = self.end[i];
                    queue.push_back(j);
                }
            };
            if x > 0 {
                try_cell(i - 1);
            }
            if x + 1 < n {
                try_cell(i + 1);
            }
            if y > 0 {
                try_cell(i - n);
            }
            if y + 1 < n {
                try_cell(i + n);
            }
        }
    }
}

/// Things the band has made, per cell.
#[derive(Clone, Debug)]
/// What people made and laid down, per cell.
pub struct Camp {
    /// Wood laid by a fire or for one, kg.
    pub pile_kg: Vec<f32>,
    pub burning: Vec<bool>,
    /// Wood built into a roof, kg, and work put in, hours.
    pub roof_wood: Vec<f32>,
    pub roof_work: Vec<f32>,
    /// Roof share given by the boat and sail.
    pub boat: Vec<f32>,
    /// Food stored, kcal.
    pub store: Vec<f32>,
    /// Share of each cell sown, and share of what was sown already reaped.
    pub sown: Vec<f32>,
    pub reaped: Vec<f32>,
}

impl Camp {
    /// How much of a roof stands on a cell, 0..=1 (the boat's sail counts).
    pub fn roof(&self, i: usize) -> f32 {
        let built = (self.roof_wood[i] / ROOF_WOOD_KG).min(self.roof_work[i] / ROOF_WORK_H);
        built.max(self.boat[i]).min(1.0)
    }
}

/// One person in the arena.
#[derive(Clone, Debug)]
pub struct Settler {
    pub body: Body,
    pub build: Build,
    pub temperament: [f32; MIND],
    pub mind: Mind,
    pub cell: usize,
    pub food_kcal: f32,
    pub wood_kg: f32,
    pub born: u32,
    pub died_day: Option<u32>,
    /// Sum over its steps alive of how well its body was kept: fed, watered, warm, rested.
    pub ease: f64,
    /// Hours' worth of asked work it did, each day's counted up to [`ASK_H_DAY`].
    pub answered: f64,
    /// Hours' worth of asked work it did today.
    pub answered_today: f64,
    /// The ask it last sensed and what its asked work in hand was worth then (see
    /// [`CARRY_SHARE`]): only changes under one ask count.
    pub in_hand: Option<((Ask, usize), f32)>,
    /// Hours' worth of asked work in hand gained or lost while asks stood.
    pub carried: f64,
    /// Food stored in its body when the run began, kcal.
    pub stored0: f32,
    /// Genes and family.
    pub kin: Kin,
}

/// Food a body holds, kcal: fat, the part of lean tissue it can burn, sugar, food in the gut.
fn stored_kcal(b: &Body) -> f32 {
    b.fat_kg * 7700.0 + b.lean_kg * 1100.0 + b.glycogen + b.gut_kcal
}

/// What came of a run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    /// Mean score per person: days alive as a share of the run, half their condition if
    /// alive at the end, and a whole for each child born alive.
    pub score: f64,
    pub people: u32,
    pub alive_end: u32,
    /// Deaths by cause, as [`Death::key`].
    pub deaths: Vec<(&'static str, u32)>,
    /// First death, day of the run.
    pub first_death: Option<u32>,
    /// Alive at midwinter (day 350 of the year), if the run reached it.
    pub alive_midwinter: Option<u32>,
    pub births: u32,
    /// Food taken from the valley, kcal: berries, fish.
    pub berries_kcal: f64,
    pub fish_kcal: f64,
    /// Ground sown, m², and grain reaped, kcal.
    pub sown_m2: f64,
    pub grain_kcal: f64,
    /// Food eaten, all kinds, kcal.
    pub eaten_kcal: f64,
    pub wood_kg: f64,
    /// Fires lit, fire-hours, the best roof built (share).
    pub fires: u32,
    pub fire_h: f64,
    pub roof: f32,
    /// Person-hours by task, in [`TASK_LIST`] order, and walking.
    pub task_h: [f64; TASKS],
    pub walk_h: f64,
    /// Person-days alive.
    pub alive_days: f64,
    /// Mean distance to the nearest other person, m, sampled each hour.
    pub nn_m: f64,
    pub nn_n: u32,
    /// Mean condition at the end of those alive.
    pub condition: f64,
    /// Person-hours' worth of asked work done, and person-days something was asked.
    pub answered_h: f64,
    pub asked_days: f64,
    /// Person-hours spent answering the ask (walking to it not counted).
    pub answering_h: f64,
    /// Children born alive in the valley who were still alive at the end.
    pub children_alive: u32,
    /// The band when a generation pass began and when it ended (or the run did).
    pub pass: Option<(Census, Census)>,
}

impl Outcome {
    pub fn per_person_day(&self, v: f64) -> f64 {
        v / self.alive_days.max(1e-6)
    }
    pub fn nearest_m(&self) -> f64 {
        self.nn_m / self.nn_n.max(1) as f64
    }
}

/// What drives the people.
#[derive(Clone, Copy)]
pub enum Driver<'a> {
    /// Every person starts with their own copy of these weights.
    Brain(&'a [f32]),
    /// Stays where it lands and sleeps when it can: the floor any brain has to beat.
    Still,
    /// A fixed routine, the way a lab would run people (see [`routine`]): not a way anyone in
    /// the world behaves, only a yardstick of what the valley allows.
    Routine,
}

/// The band: `people` founders drawn from the wider people by the genes engine, women and men
/// in turn, 18 to 45, and the families' chances from here on.
fn band(setup: &Setup, valley: &Valley, d: Driver, seed: u64) -> (Vec<Settler>, Families) {
    let b = Band::founders(setup.people, seed);
    let people = b
        .people
        .iter()
        .map(|p| {
            let kin = Kin::founder(p.id, p.genome.clone(), p.grown.clone());
            let build = build_of(&kin.traits);
            let sex = if p.female { Sex::Female } else { Sex::Male };
            let mut body = Body::adult(sex, p.age as f32, &build);
            if setup.start.worn {
                let mut r = WorldRng::from_seed(seed ^ 0x3047_2E11 ^ p.id as u64);
                let kg = body.lean_kg + body.fat_kg;
                body.glycogen *= 0.1 + 0.9 * r.unit_f32();
                body.fat_kg *= 0.6 + 0.4 * r.unit_f32();
                body.dry_l = 0.03 * kg * r.unit_f32();
                body.sleep = 0.8 * r.unit_f32();
            }
            let mut s = settler(body, kin, d, valley.landing, 0);
            s.food_kcal = setup.start.provisions_kcal;
            s.wood_kg = setup.start.wood_kg;
            s
        })
        .collect();
    let next = b.people.iter().map(|p| p.id + 1).max().unwrap_or(0);
    (people, Families::new(b.ids.clone(), next, seed))
}

/// A settler with this body and these genes, on `cell`, born on day `born` of the run.
fn settler(body: Body, kin: Kin, d: Driver, cell: usize, born: u32) -> Settler {
    let build = build_of(&kin.traits);
    let temperament: [f32; MIND] = std::array::from_fn(|k| kin.traits.temperament[k]);
    let weights = match d {
        Driver::Brain(w) => w.to_vec(),
        Driver::Still | Driver::Routine => vec![0.0; mind::WEIGHTS],
    };
    let stored0 = stored_kcal(&body);
    Settler {
        body,
        build,
        temperament,
        mind: Mind::from_core(&weights),
        cell,
        food_kcal: 0.0,
        wood_kg: 0.0,
        born,
        died_day: None,
        ease: 0.0,
        answered: 0.0,
        answered_today: 0.0,
        in_hand: None,
        carried: 0.0,
        stored0,
        kin,
    }
}

impl Settler {
    /// Rebuild what genes and raising make of this person after raising changed.
    fn raise(&mut self, picks: &[we_genes::traits::Trait]) {
        self.kin.raise(picks);
        self.build = build_of(&self.kin.traits);
        self.temperament = std::array::from_fn(|k| self.kin.traits.temperament[k]);
    }

    /// Still kept by a carer: too young to live by the brain.
    pub fn kept(&self) -> bool {
        self.body.age_years() < KEPT_YEARS
    }
}

/// Pairs the free grown people: each free woman still young enough for children takes the
/// first free man in a shuffled line who is not close kin.
fn pair(people: &mut [Settler], rng: &mut WorldRng) {
    let alive_ids: Vec<u32> = people
        .iter()
        .filter(|p| p.body.dead.is_none())
        .map(|p| p.kin.id)
        .collect();
    for p in people.iter_mut() {
        if p.kin.partner.is_some_and(|q| !alive_ids.contains(&q)) {
            p.kin.partner = None;
        }
    }
    let free = |p: &Settler, female: bool| {
        let y = p.body.age_years();
        p.body.dead.is_none()
            && p.kin.partner.is_none()
            && matches!(p.body.sex, Sex::Female) == female
            && y >= we_genes::band::GROWN as f32
            && (!female || y <= we_genes::band::LAST_CHILD as f32)
    };
    let women: Vec<usize> = (0..people.len())
        .filter(|&i| free(&people[i], true))
        .collect();
    let mut men: Vec<usize> = (0..people.len())
        .filter(|&i| free(&people[i], false))
        .collect();
    if women.is_empty() || men.is_empty() {
        return;
    }
    for i in (1..men.len()).rev() {
        let j = rng.below(i as u32 + 1) as usize;
        men.swap(i, j);
    }
    for w in women {
        if let Some(k) = men
            .iter()
            .position(|&m| !people[w].kin.close_kin(&people[m].kin))
        {
            let m = men.remove(k);
            people[w].kin.partner = Some(people[m].kin.id);
            people[m].kin.partner = Some(people[w].kin.id);
        }
    }
}

/// The band as the census sees it now.
fn census(people: &[Settler], day: u32) -> Census {
    let counted: Vec<Counted> = people
        .iter()
        .filter(|p| p.body.dead.is_none())
        .map(|p| Counted {
            kin: &p.kin,
            years: p.body.age_years(),
        })
        .collect();
    Census::of(day, &counted)
}

const _GENES: () = assert!(BODY > 0 && MIND == mind::TEMPERAMENT);

/// The places a person can head for, in [`mind::GOES`] order after `Here`.
struct Sources {
    water: Paths,
    berries: Paths,
    shore: Paths,
    wood: Paths,
    fire: Paths,
    shelter: Paths,
    store: Paths,
    field: Paths,
}

/// What the valley's stock holds now, per cell.
struct Stock {
    /// Share of each cell's berries picked this season.
    picked: Vec<f32>,
    /// Share of each cell's fish taken and not yet made good.
    fished: Vec<f32>,
    /// Dead wood left, kg/m².
    wood: Vec<f32>,
}

fn ripe(day: u32) -> f32 {
    let [a, b, c, d] = BERRY_DAYS;
    if day < a || day >= d {
        0.0
    } else if day < b {
        (day - a) as f32 / (b - a) as f32
    } else if day < c {
        1.0
    } else {
        (d - day) as f32 / (d - c) as f32
    }
}

/// Grain standing ripe on cell `i` now, kcal: sown ground in the reaping days, less what was
/// reaped.
fn crop_kcal(v: &Valley, camp: &Camp, i: usize, day: u32) -> f32 {
    if !(REAP_DAYS[0]..REAP_DAYS[1]).contains(&day) {
        return 0.0;
    }
    camp.sown[i] * (1.0 - camp.reaped[i]) * GRAIN_KCAL_CELL * v.crop_warmth
}

/// Whether a crop is sown and growing on cell `i` (sown, not yet ripe).
fn growing(camp: &Camp, i: usize, day: u32) -> bool {
    camp.sown[i] > 0.0 && day >= SOW_DAYS[0] && day < REAP_DAYS[0]
}

/// Berries on cell `i` now, kg.
fn berries_kg(v: &Valley, s: &Stock, i: usize, day: u32) -> f32 {
    v.bilberry.get(i).copied().unwrap_or(0.0)
        * BERRY_KG_M2
        * v.cell_m2()
        * ripe(day)
        * (1.0 - s.picked[i])
}

/// Fish within a cast of cell `i` now, kg.
fn fish_reach_kg(v: &Valley, s: &Stock, i: usize, m: usize) -> f32 {
    if !v.walk[m][i] {
        return 0.0;
    }
    near(v.n, i, CAST_CELLS)
        .filter(|&j| !v.walk[m][j])
        .map(|j| v.fish[m][j] * FISH_GAME * (1.0 - s.fished[j]) * v.cell_m2())
        .sum()
}

/// Run one band through `setup.days` from the landing day. `seed` draws the founders and the
/// chances of their lives.
/// What one person did in a step.
#[derive(Clone, Copy, Debug)]
pub struct Did {
    /// The cell they started the step on (they now stand on [`Settler::cell`]).
    pub from: usize,
    pub choice: Choice,
    /// Hours of the step spent walking.
    pub walk_h: f32,
    /// What their body did for the rest of it.
    pub act: Act,
}

/// One step of a run, as it stands once everyone has moved and worked.
pub struct Step<'a> {
    /// Day of the run, and of the year.
    pub d: u32,
    pub day_of_year: u32,
    /// Hour the step began, and its length.
    pub hour: f32,
    pub step_h: f32,
    pub people: &'a [Settler],
    /// What each person did, in the same order; `None` for the dead and those who did nothing.
    pub did: &'a [Option<Did>],
    pub camp: &'a Camp,
    /// The ask standing in this step, at a cell.
    pub ask: Option<(Ask, usize)>,
}

/// Someone watching a run as it goes, and maybe asking: the game. Watching changes nothing
/// unless the setup's asks are [`Asks::Watched`].
pub trait Watch {
    /// The ask standing for the step about to begin (only read for [`Asks::Watched`]).
    fn ask(&mut self, _d: u32, _hour: f32) -> Option<(Ask, usize)> {
        None
    }
    /// A step has been lived.
    fn step(&mut self, _step: &Step) {}
    /// Something in a person's life happened this morning (`who` is their index).
    fn life(&mut self, _d: u32, _who: usize, _event: &LifeEvent) {}
    /// Whether the run should end now (checked before every step).
    fn stop(&mut self) -> bool {
        false
    }
}

/// Nobody watching.
impl Watch for () {}

pub fn live(valley: &Valley, setup: &Setup, driver: Driver, seed: u64) -> Outcome {
    live_watched(valley, setup, driver, seed, &mut ())
}

/// [`live`], shown step by step to `watch`.
pub fn live_watched(
    valley: &Valley,
    setup: &Setup,
    driver: Driver,
    seed: u64,
    watch: &mut dyn Watch,
) -> Outcome {
    let cells = valley.cells();
    let n = valley.n;
    let (mut people, mut fam) = band(setup, valley, driver, seed);
    let founders = people.len();
    let mut rng = WorldRng::from_seed(seed ^ 0x5E77_1E25);
    if setup.start.spread > 0 {
        let m = valley.days[setup.landing_day as usize % YEAR_DAYS as usize].month;
        let spots: Vec<usize> = near(valley.n, valley.landing, setup.start.spread)
            .filter(|&j| valley.walk[m][j])
            .collect();
        for p in people.iter_mut() {
            let k = (rng.unit_f32() * spots.len() as f32) as usize;
            p.cell = spots[k.min(spots.len() - 1)];
        }
    }
    let mut camp = Camp {
        pile_kg: vec![0.0; cells],
        burning: vec![false; cells],
        roof_wood: vec![0.0; cells],
        roof_work: vec![0.0; cells],
        boat: vec![0.0; cells],
        store: vec![0.0; cells],
        sown: vec![0.0; cells],
        reaped: vec![0.0; cells],
    };
    let camp_at = valley.landing;
    camp.boat[camp_at] = BOAT_ROOF;
    if setup.start.roof {
        camp.roof_wood[camp_at] = ROOF_WOOD_KG;
        camp.roof_work[camp_at] = ROOF_WORK_H;
    }
    camp.pile_kg[camp_at] = setup.start.pile_kg;
    camp.burning[camp_at] = setup.start.fire && setup.start.pile_kg >= FIRE_START_KG;
    camp.store[camp_at] = setup.start.store_kcal;
    let mut asked_paths = Paths::new(cells);
    let mut stock = Stock {
        picked: vec![0.0; cells],
        fished: vec![0.0; cells],
        wood: valley.wood.clone(),
    };
    let mut src = Sources {
        water: Paths::new(cells),
        berries: Paths::new(cells),
        shore: Paths::new(cells),
        wood: Paths::new(cells),
        fire: Paths::new(cells),
        shelter: Paths::new(cells),
        store: Paths::new(cells),
        field: Paths::new(cells),
    };
    let mut out = Outcome {
        people: people.len() as u32,
        ..Default::default()
    };
    let mut camp_dirty = true;
    let steps_per_day = (24.0 / setup.step_h).round() as u32;
    let mut events = Vec::new();
    let mut newborns: Vec<Newborn> = Vec::new();
    let mut deaths: Vec<(&'static str, u32)> = Vec::new();
    let mut did: Vec<Option<Did>> = Vec::new();

    let mut last_day = 0;
    'days: for d in 0..setup.days {
        let day_of_year = (setup.landing_day + d) % YEAR_DAYS;
        let today = &valley.days[day_of_year as usize];
        let m = today.month;
        let walk = &valley.walk[m];
        let day_h = mind::day_length_h(valley.latitude, day_of_year);
        if day_of_year == BERRY_DAYS[0] {
            stock.picked.fill(0.0);
        }
        for f in stock.fished.iter_mut() {
            *f *= 1.0 - FISH_BACK_DAY;
        }
        // The valley's stock, as it stands this morning.
        src.water.find(n, walk, |i| valley.drink[m][i]);
        // Places worth going to: at least a quarter as good as the best in the valley today.
        let berries: Vec<f32> = (0..cells)
            .map(|i| berries_kg(valley, &stock, i, day_of_year))
            .collect();
        let fish: Vec<f32> = (0..cells)
            .map(|i| fish_reach_kg(valley, &stock, i, m))
            .collect();
        let worth =
            |v: &[f32], least: f32| (v.iter().copied().fold(0.0, f32::max) * 0.25).max(least);
        let (b_least, f_least) = (worth(&berries, 0.1), worth(&fish, 0.2));
        src.berries.find(n, walk, |i| berries[i] >= b_least);
        src.shore.find(n, walk, |i| fish[i] >= f_least);
        src.wood
            .find(n, walk, |i| stock.wood[i] * valley.cell_m2() > 10.0);
        // Today's ask, and the way to its spot.
        let ask: Option<(Ask, usize)> = match setup.asks {
            Asks::None => None,
            Asks::Steady(a, at) => Some((a, at.unwrap_or(camp_at))),
            Asks::Player => {
                let sown: f32 = near(n, camp_at, PLOT_CELLS).map(|j| camp.sown[j]).sum();
                let alive = people.iter().filter(|p| p.body.dead.is_none()).count();
                let ripe: f32 = near(n, camp_at, PLOT_CELLS)
                    .map(|j| crop_kcal(valley, &camp, j, day_of_year))
                    .sum();
                player_ask(
                    sown,
                    ripe,
                    camp.roof(camp_at),
                    camp.pile_kg[camp_at],
                    camp.store[camp_at],
                    alive,
                    day_of_year,
                )
                .map(|a| (a, camp_at))
            }
            Asks::Watched => None,
        };
        let mut ask = ask;
        if let Some((_, at)) = ask {
            asked_paths.find(n, walk, |i| i == at);
            out.asked_days += people.iter().filter(|p| p.body.dead.is_none()).count() as f64;
        }
        // A generation pass begins: the elders pick, the small children are raised; it ends
        // [`PASS_YEARS`] years on.
        if let Some(pass) = setup.pass.as_ref() {
            if pass.day == d {
                out.pass = Some((census(&people, d), Census::default()));
                let elders = people
                    .iter()
                    .filter(|p| p.body.dead.is_none() && p.body.age_years() >= ELDER as f32)
                    .count();
                let picks = pass.picks[..pass.picks.len().min(elders)].to_vec();
                for p in people.iter_mut() {
                    if p.body.dead.is_none() && p.body.age_years() < BABY as f32 {
                        p.raise(&picks);
                    }
                }
                fam.raising = picks;
            }
            if pass.end_day() == d {
                if let Some((_, after)) = out.pass.as_mut() {
                    *after = census(&people, d);
                }
                fam.raising.clear();
            }
        }
        if setup.autumn_stock && day_of_year == STOCK_DAY {
            let alive = people.iter().filter(|p| p.body.dead.is_none()).count() as f32;
            camp.roof_wood[camp_at] = ROOF_WOOD_KG;
            camp.roof_work[camp_at] = ROOF_WORK_H;
            camp.pile_kg[camp_at] += STOCK_WOOD_KG * alive;
            camp.store[camp_at] += STOCK_FOOD_KCAL * alive;
            camp_dirty = true;
        }
        // Grown people without a partner look for one.
        if d % PAIR_EVERY == 0 {
            pair(&mut people, &mut fam.rng);
        }
        // A day of a life: illness, pregnancy, growing older; couples lie together.
        let alive_ids: Vec<u32> = people
            .iter()
            .filter(|p| p.body.dead.is_none())
            .map(|p| p.kin.id)
            .collect();
        let mut born: Vec<(usize, Newborn)> = Vec::new();
        for (k, p) in people.iter_mut().enumerate() {
            if p.body.dead.is_some() {
                continue;
            }
            if p.kin.weak_day == Some(d) {
                // Matched hidden weaknesses: the baby sickens and dies.
                p.body.dead = Some(Death::Sick);
                continue;
            }
            p.body.day(&p.build, &mut rng, &mut events, &mut newborns);
            born.extend(newborns.drain(..).map(|b| (k, b)));
            let partner = p.kin.partner.filter(|q| alive_ids.contains(q));
            if matches!(p.body.sex, Sex::Female) && partner.is_some() {
                if p.body.conceive(&p.build, &mut rng).is_some() {
                    p.kin.expecting_by = partner;
                }
            }
            for e in events.drain(..) {
                watch.life(d, k, &e);
                if let LifeEvent::GaveBirth { alive, .. } = e {
                    out.births += alive as u32;
                }
            }
        }
        // Children born alive join the band, with the body their parents' genes build.
        for (k, b) in born {
            if !b.alive {
                continue;
            }
            let mother = &people[k];
            let father = mother
                .kin
                .expecting_by
                .and_then(|f| people.iter().find(|p| p.kin.id == f))
                .unwrap_or(mother);
            let kin = fam.child(&mother.kin, &father.kin, d);
            let body = Body::born(b.sex, &build_of(&kin.traits));
            let child = settler(body, kin, driver, mother.cell, d);
            people.push(child);
        }
        // A mother nurses while she has a living child under [`WEAN_YEARS`].
        for k in 0..people.len() {
            if people[k].body.nursing_days.is_none() || people[k].body.dead.is_some() {
                continue;
            }
            let id = people[k].kin.id;
            let suckling = people.iter().any(|c| {
                c.kin.mother == Some(id) && c.body.dead.is_none() && c.body.age_years() < WEAN_YEARS
            });
            if !suckling {
                people[k].body.nursing_days = None;
            }
        }
        // Food spoils.
        for i in 0..cells {
            if camp.store[i] > 0.0 {
                let keep = if camp.roof(i) >= 0.5 {
                    1.0 - SPOILS_ROOF_DAY
                } else {
                    1.0 - SPOILS_OPEN_DAY
                };
                camp.store[i] *= keep;
            }
        }
        for p in people.iter_mut() {
            p.food_kcal *= 1.0 - SPOILS_OPEN_DAY;
        }

        for s in 0..steps_per_day {
            if watch.stop() {
                break 'days;
            }
            let hour = s as f32 * setup.step_h;
            let h = hour as usize;
            let light = mind::light_at(hour + setup.step_h / 2.0, day_h);

            if camp_dirty {
                src.fire
                    .find(n, walk, |i| camp.burning[i] || camp.pile_kg[i] > 0.0);
                src.shelter.find(n, walk, |i| camp.roof(i) > 0.0);
                src.store.find(n, walk, |i| camp.store[i] > 0.0);
                src.field.find(n, walk, |i| {
                    crop_kcal(valley, &camp, i, day_of_year) > 0.0 || growing(&camp, i, day_of_year)
                });
                camp_dirty = false;
            }
            // Fires burn their wood.
            for i in 0..cells {
                if camp.burning[i] {
                    camp.pile_kg[i] -= FIRE_KG_H * setup.step_h;
                    out.fire_h += setup.step_h as f64;
                    if camp.pile_kg[i] <= 0.0 {
                        camp.pile_kg[i] = 0.0;
                        camp.burning[i] = false;
                        camp_dirty = true;
                    }
                }
            }
            if setup.asks == Asks::Watched {
                let now = watch.ask(d, hour);
                if now != ask {
                    if let Some((_, at)) = now {
                        asked_paths.find(n, walk, |i| i == at);
                    }
                    ask = now;
                }
            }
            let alive: Vec<(usize, f32)> = people
                .iter()
                .filter(|p| p.body.dead.is_none())
                .map(|p| (p.cell, p.body.feel(&p.build).hunger))
                .collect();
            did.clear();
            did.resize(people.len(), None);
            for k in 0..people.len() {
                if people[k].body.dead.is_some() {
                    continue;
                }
                if people[k].kept() {
                    did[k] = Some(keep_child(
                        valley,
                        &mut people,
                        &mut camp,
                        &did,
                        k,
                        today,
                        hour,
                        light,
                        setup.step_h,
                    ));
                    continue;
                }
                let here = people[k].cell;
                let input = senses(
                    valley,
                    &stock,
                    &camp,
                    &src,
                    &people[k],
                    &alive,
                    day_of_year,
                    hour,
                    light,
                    day_h,
                    ask.map(|(a, _)| (a, &asked_paths)),
                );
                let choice = match driver {
                    Driver::Brain(_) => {
                        let whim = mind::whim_of(setup.whim, || rng.unit_f32());
                        people[k].mind.step_with(&input, &whim)
                    }
                    Driver::Still => Choice {
                        go: Go::Here,
                        task: if light > 0.0 { Task::Rest } else { Task::Sleep },
                        hurry: false,
                    },
                    Driver::Routine => routine(&people[k], k, &input, light, day_of_year),
                };
                // Answering is done the way the asked work is done.
                let answering = choice.task == Task::Answer;
                let choice = if answering {
                    let (go, task) = chore(ask, &people[k], &camp, day_of_year);
                    Choice { go, task, ..choice }
                } else {
                    choice
                };
                // Walk.
                let loaded = people[k].food_kcal / CARRIED_KCAL_KG + people[k].wood_kg > 15.0;
                let snow = valley.snow_m[day_of_year as usize][here];
                let speed = if choice.hurry && !loaded {
                    RUN_MS
                } else if loaded {
                    LOADED_MS
                } else {
                    WALK_MS
                } / (1.0 + 2.0 * snow);
                let budget_cells = (speed * setup.step_h * 3600.0 / valley.cell_m) as u32;
                let mut moved = 0u32;
                // Staying put means doing the task where it is done: a person who sets out to
                // fish walks to the nearest fishing shore unless they can fish where they stand.
                let go = if choice.go == Go::Here {
                    task_place(
                        valley,
                        &stock,
                        &camp,
                        &people[k],
                        choice.task,
                        here,
                        m,
                        day_of_year,
                    )
                } else {
                    choice.go
                };
                // The ways to dead wood, berries and fish were found this morning: if one ends
                // here and this spot has been used up since, head for the nearest good spot
                // close by instead (or find the ways again, if none is close).
                let wood_ok = |i: usize| stock.wood[i] * valley.cell_m2() > 10.0;
                let berries_ok = |i: usize| berries_kg(valley, &stock, i, day_of_year) >= b_least;
                let shore_ok = |i: usize| fish_reach_kg(valley, &stock, i, m) >= f_least;
                let used_up: Option<&dyn Fn(usize) -> bool> = match go {
                    Go::Wood if src.wood.steps[here] == 0 && !wood_ok(here) => Some(&wood_ok),
                    Go::Berries if src.berries.steps[here] == 0 && !berries_ok(here) => {
                        Some(&berries_ok)
                    }
                    Go::Shore if src.shore.steps[here] == 0 && !shore_ok(here) => Some(&shore_ok),
                    _ => None,
                };
                let mut detour = None;
                if let Some(ok) = used_up {
                    detour = near(n, here, DETOUR_CELLS)
                        .filter(|&j| j != here && walk[j] && ok(j))
                        .min_by(|&a, &b| {
                            cell_dist(n, here, a)
                                .total_cmp(&cell_dist(n, here, b))
                                .then(a.cmp(&b))
                        });
                    if detour.is_none() {
                        let path = match go {
                            Go::Wood => &mut src.wood,
                            Go::Berries => &mut src.berries,
                            _ => &mut src.shore,
                        };
                        path.find(n, walk, ok);
                    }
                }
                let p = &mut people[k];
                let paths = match go {
                    Go::Here => None,
                    Go::Water => Some(&src.water),
                    Go::Berries => Some(&src.berries),
                    Go::Shore => Some(&src.shore),
                    Go::Wood => Some(&src.wood),
                    Go::Fire => Some(&src.fire),
                    Go::Shelter => Some(&src.shelter),
                    Go::Store => Some(&src.store),
                    Go::Field => Some(&src.field),
                    Go::Person => None,
                    Go::Asked => ask.map(|_| &asked_paths),
                };
                let mut cell = here;
                if let Some(to) = detour {
                    while moved < budget_cells && cell != to {
                        match step_toward(n, walk, cell, to) {
                            Some(c) => {
                                cell = c;
                                moved += 1;
                            }
                            None => break,
                        }
                    }
                } else if let Some(path) = paths {
                    while moved < budget_cells && path.steps[cell] != FAR && path.steps[cell] > 0 {
                        cell = path.next[cell] as usize;
                        moved += 1;
                    }
                } else if go == Go::Person {
                    if let Some(&(other, _)) = alive
                        .iter()
                        .filter(|(c, _)| *c != here)
                        .min_by(|a, b| cell_dist(n, here, a.0).total_cmp(&cell_dist(n, here, b.0)))
                    {
                        while moved < budget_cells && cell != other {
                            match step_toward(n, walk, cell, other) {
                                Some(c) => {
                                    cell = c;
                                    moved += 1;
                                }
                                None => break,
                            }
                        }
                    }
                }
                p.cell = cell;
                let walk_h = (moved as f32 * valley.cell_m / speed / 3600.0).min(setup.step_h);
                let task_h = setup.step_h - walk_h;
                let ex = exposure(valley, &camp, today, cell, hour, false);
                let walk_act = if choice.hurry && !loaded {
                    Act::Run
                } else if loaded {
                    Act::Carry
                } else {
                    Act::Walk
                };
                if walk_h > 0.0 {
                    let act = walk_act;
                    p.body
                        .live(&p.build, &dress(&ex, act, p.body.core_c), act, walk_h);
                    out.walk_h += walk_h as f64;
                }
                did[k] = Some(Did {
                    from: here,
                    choice,
                    walk_h,
                    act: walk_act,
                });
                if task_h <= 0.0 || p.body.dead.is_some() {
                    continue;
                }
                // Do, and what it did for the ask.
                let before = ask.map(|(a, at)| asked_work(valley, &camp, &out, a, at));
                let act = do_task(
                    valley,
                    &mut stock,
                    &mut camp,
                    &mut camp_dirty,
                    p,
                    choice.task,
                    task_h,
                    light,
                    m,
                    day_of_year,
                    &mut out,
                );

                if let (Some((a, at)), Some(b)) = (ask, before) {
                    let near_enough = match a {
                        Ask::Sow => cell_dist(n, cell, at) <= PLOT_CELLS as f32,
                        _ => cell == at,
                    };
                    if near_enough {
                        let done = (asked_work(valley, &camp, &out, a, at) - b) as f64;
                        p.answered_today += done;
                        out.answered_h += done;
                    }
                }
                let worth =
                    ask.map(|(a, at)| ((a, at), in_hand_worth(p, a, asked_paths.steps[cell], n)));
                if let (Some((now, w)), Some((then, w0))) = (worth, p.in_hand) {
                    if now == then {
                        p.carried += (w - w0) as f64;
                    }
                }
                p.in_hand = worth;
                let ex = exposure(valley, &camp, today, cell, hour, act.lying());
                p.body
                    .live(&p.build, &dress(&ex, act, p.body.core_c), act, task_h);
                out.task_h[choice.task as usize] += task_h as f64;
                if answering {
                    out.answering_h += task_h as f64;
                }
                if let Some(x) = did[k].as_mut() {
                    x.act = act;
                }
                let f = p.body.feel(&p.build);
                p.ease += ((1.0 - f.hunger) * (1.0 - f.thirst) * (1.0 - f.cold) * (1.0 - f.sleepy))
                    as f64;
            }
            watch.step(&Step {
                d,
                day_of_year,
                hour,
                step_h: setup.step_h,
                people: &people,
                did: &did,
                camp: &camp,
                ask,
            });
            // Deaths and the hourly sample.
            for p in people.iter_mut() {
                if let (Some(dd), None) = (p.body.dead, p.died_day) {
                    p.died_day = Some(d);
                    out.first_death.get_or_insert(d);
                    match deaths.iter_mut().find(|(k, _)| *k == dd.key()) {
                        Some((_, c)) => *c += 1,
                        None => deaths.push((dd.key(), 1)),
                    }
                }
            }
            if s as f32 * setup.step_h == h as f32 {
                let cells_alive: Vec<usize> = people
                    .iter()
                    .filter(|p| p.body.dead.is_none())
                    .map(|p| p.cell)
                    .collect();
                for (a, &c) in cells_alive.iter().enumerate() {
                    if let Some(nn) = cells_alive
                        .iter()
                        .enumerate()
                        .filter(|&(b, _)| b != a)
                        .map(|(_, &o)| cell_dist(n, c, o))
                        .min_by(|x, y| x.total_cmp(y))
                    {
                        out.nn_m += (nn * valley.cell_m) as f64;
                        out.nn_n += 1;
                    }
                }
            }
        }
        // A day's asked work counts up to a working day's worth: answering past it is felt
        // only as lost sleep and food.
        for p in people.iter_mut() {
            p.answered += p.answered_today.min(ASK_H_DAY);
            p.answered_today = 0.0;
        }
        if day_of_year == 350 && out.alive_midwinter.is_none() {
            out.alive_midwinter = Some(
                people[..founders]
                    .iter()
                    .filter(|p| p.body.dead.is_none())
                    .count() as u32,
            );
        }
        out.alive_days += people[..founders]
            .iter()
            .filter(|p| p.body.dead.is_none())
            .count() as f64;
        last_day = d;
        if people.iter().all(|p| p.body.dead.is_some()) {
            break;
        }
    }
    out.alive_end = people[..founders]
        .iter()
        .filter(|p| p.body.dead.is_none())
        .count() as u32;
    out.children_alive = people[founders..]
        .iter()
        .filter(|p| p.body.dead.is_none())
        .count() as u32;
    if let Some((_, after)) = out.pass.as_mut() {
        if after.day == 0 {
            *after = census(&people, last_day + 1);
        }
    }
    out.roof = (0..cells)
        .map(|i| (camp.roof_wood[i] / ROOF_WOOD_KG).min(camp.roof_work[i] / ROOF_WORK_H))
        .fold(0.0, f32::max);
    deaths.sort();
    out.deaths = deaths;
    let mut score = 0.0;
    let mut cond = 0.0;
    for p in &people[..founders] {
        let lived = p.died_day.unwrap_or(setup.days) as f64 / setup.days.max(1) as f64;
        score += lived;
        // A fading nudge toward a body kept well (hunger, thirst, cold and sleep relieved):
        // the homeostatic drives the body already feels, not any way of living.
        score += EASE_WEIGHT * p.ease / (setup.days as f64 * steps_per_day as f64);
        // The body's food balance over the run: a loss counts against.
        let lost = (stored_kcal(&p.body) - p.stored0) / (setup.days as f32 * DAY_NEED_KCAL);
        score += BALANCE_WEIGHT * lost.clamp(-1.0, 0.0) as f64;
        // The pull to answer an ask: work done toward it, as a share of a working day's worth
        // each day, felt more by the diligent.
        if setup.asks != Asks::None {
            let pull = 0.75 + 0.25 * p.temperament[DILIGENCE] as f64;
            // Below nought too: eating or burning what was asked for, or taking it back from
            // the spot, is felt.
            let share =
                ((p.answered + p.carried) / (setup.days as f64 * ASK_H_DAY)).clamp(-1.0, 1.0);
            score += ASK_WEIGHT * pull * share;
        }
        if p.body.dead.is_none() {
            let c = p.body.condition() as f64;
            score += 0.5 * c;
            cond += c;
        }
    }
    score += out.births as f64;
    out.score = score / founders.max(1) as f64;
    out.condition = cond / out.alive_end.max(1) as f64;
    out
}

/// Air a small child held against its carer feels at least, °C.
pub const HELD_C: f32 = 33.0;

/// A step for a small child: it stays with its carer (its mother while she lives, else the
/// nearest grown person), sleeps when the carer lies down or the night is dark, is nursed
/// while small and its mother lives, and otherwise eats from what the carer holds or the store
/// where they are. Carers give it water.
#[allow(clippy::too_many_arguments)]
fn keep_child(
    v: &Valley,
    people: &mut [Settler],
    camp: &mut Camp,
    did: &[Option<Did>],
    k: usize,
    today: &Day,
    hour: f32,
    light: f32,
    h: f32,
) -> Did {
    let here = people[k].cell;
    let mother = people[k].kin.mother.and_then(|m| {
        people
            .iter()
            .position(|p| p.kin.id == m && p.body.dead.is_none())
    });
    let carer = mother.filter(|&m| !people[m].kept()).or_else(|| {
        (0..people.len())
            .filter(|&j| j != k && people[j].body.dead.is_none() && !people[j].kept())
            .min_by(|&a, &b| {
                cell_dist(v.n, here, people[a].cell)
                    .total_cmp(&cell_dist(v.n, here, people[b].cell))
                    .then(a.cmp(&b))
            })
    });
    let (cell, lying) = match carer {
        Some(c) => (
            people[c].cell,
            did[c].map_or(light <= 0.0, |x| x.act.lying()),
        ),
        None => (here, light <= 0.0),
    };
    people[k].cell = cell;
    let nursed = mother.is_some() && people[k].body.age_years() < WEAN_YEARS;
    // Fed whenever it has room, until it carries a little more than a healthy child's fat.
    let c = &people[k].body;
    if c.fat_kg < 1.3 * c.fat_full_kg() || c.lean_kg < 0.97 * c.lean_full_kg {
        let want = MEAL_KCAL * h / 0.25;
        if nursed {
            people[k].body.eat(want, want * FOOD_WATER_L_KCAL);
        } else if let Some(c) = carer {
            let from_hand = want.min(people[c].food_kcal);
            let took = people[k].body.eat(from_hand, from_hand * FOOD_WATER_L_KCAL);
            people[c].food_kcal -= took;
            let more = (want - took).min(camp.store[cell]);
            if more > 0.0 {
                camp.store[cell] -= people[k].body.eat(more, more * FOOD_WATER_L_KCAL);
            }
        }
    }
    if carer.is_some() {
        people[k].body.drink(1.0 * h / 0.25);
    }
    let act = if lying { Act::Sleep } else { Act::Sit };
    let mut ex = exposure(v, camp, today, cell, hour, act.lying());
    // A child too warm is moved back from the fire; a small one is held against its carer
    // under the furs, warm whatever the night.
    if carer.is_some() && people[k].body.age_years() < WEAN_YEARS {
        ex.air_c = ex.air_c.max(HELD_C);
        ex.wind_ms = 0.0;
        ex.radiant_w = 0.0;
    } else if people[k].body.core_c > 37.3 {
        ex.radiant_w = 0.0;
    }
    let p = &mut people[k];
    p.body
        .live(&p.build, &dress(&ex, act, p.body.core_c), act, h);
    Did {
        from: here,
        choice: Choice {
            go: Go::Person,
            task: if lying { Task::Sleep } else { Task::Rest },
            hurry: false,
        },
        walk_h: 0.0,
        act,
    }
}

/// Where a task is done, for a person who chose to stay put: here if it can be done here,
/// otherwise the nearest place for it.
#[allow(clippy::too_many_arguments)]
fn task_place(
    v: &Valley,
    stock: &Stock,
    camp: &Camp,
    p: &Settler,
    task: Task,
    i: usize,
    m: usize,
    day: u32,
) -> Go {
    let here = match task {
        Task::Sleep | Task::Rest | Task::Build | Task::Drop | Task::Answer => true,
        Task::Eat => p.food_kcal > 0.0 || camp.store[i] > 0.0,
        Task::Drink => v.drink[m][i],
        Task::Pick => berries_kg(v, stock, i, day) > 0.0,
        Task::Fish => fish_reach_kg(v, stock, i, m) > 0.0,
        Task::Gather => stock.wood[i] * v.cell_m2() > 10.0,
        Task::Fire => camp.burning[i] || camp.pile_kg[i] > 0.0 || p.wood_kg > 0.0,
        Task::Take => camp.store[i] > 0.0,
        Task::Farm => (SOW_DAYS[0]..SOW_DAYS[1]).contains(&day) || crop_kcal(v, camp, i, day) > 0.0,
    };
    if here {
        return Go::Here;
    }
    match task {
        Task::Eat | Task::Take => Go::Store,
        Task::Drink => Go::Water,
        Task::Pick => Go::Berries,
        Task::Fish => Go::Shore,
        Task::Gather => Go::Wood,
        Task::Fire => Go::Fire,
        Task::Farm => Go::Field,
        _ => Go::Here,
    }
}

/// Wood or food in hand that is worth carrying to the asked spot, kg and kcal.
const CHORE_WOOD_KG: f32 = 20.0;
const CHORE_FOOD_KCAL: f32 = 4000.0;

/// How the asked work is done, for a person who chose to answer: where to head and what to do
/// there. Bring wood: gather dead wood until the arms are full, carry it to the spot, lay it
/// down. Build: the same, and once the spot has the wood, work on the roof there. Bring food:
/// fish until carrying enough, then lay it in at the spot. Sow: work the ground at the spot in
/// spring; later in the year, reap the nearest ripe field and lay the grain in at the spot.
/// With nothing asked, rest.
fn chore(ask: Option<(Ask, usize)>, p: &Settler, camp: &Camp, day: u32) -> (Go, Task) {
    let Some((a, at)) = ask else {
        return (Go::Here, Task::Rest);
    };
    let room = (CARRY_KG - p.food_kcal / CARRIED_KCAL_KG - p.wood_kg).max(0.0);
    let wood_full = p.wood_kg >= CHORE_WOOD_KG || (p.wood_kg > 0.0 && room < 2.0);
    match a {
        Ask::Wood if wood_full => (Go::Asked, Task::Drop),
        Ask::Build if camp.roof_wood[at] >= ROOF_WOOD_KG || wood_full => (Go::Asked, Task::Build),
        Ask::Wood | Ask::Build => (Go::Here, Task::Gather),
        Ask::Food if p.food_kcal >= CHORE_FOOD_KCAL || (p.food_kcal > 0.0 && room < 2.0) => {
            (Go::Asked, Task::Drop)
        }
        Ask::Food => (Go::Here, Task::Fish),
        // Out of the sowing season, working the ground is reaping: fill the arms at the
        // ripe field, lay the grain in at the spot.
        Ask::Sow if !(SOW_DAYS[0]..SOW_DAYS[1]).contains(&day) => {
            if p.food_kcal >= CHORE_FOOD_KCAL || (p.food_kcal > 0.0 && room < 2.0) {
                (Go::Asked, Task::Drop)
            } else {
                (Go::Field, Task::Farm)
            }
        }
        Ask::Sow => (Go::Asked, Task::Farm),
    }
}

/// How far around a used-up spot a person looks for the next one, cells.
const DETOUR_CELLS: i32 = 6;

/// Where diligence sits in the temperament.
const DILIGENCE: usize = 3;

/// Asked work standing at the spot `at`, in hours' worth: wood laid there, food stored there,
/// the roof's wood and work, ground sown (counted from the band's whole sowing). Taking wood or
/// food back from the spot counts against it.
fn asked_work(v: &Valley, camp: &Camp, out: &Outcome, a: Ask, at: usize) -> f32 {
    match a {
        Ask::Wood => camp.pile_kg[at] / ASK_WOOD_KG_H,
        Ask::Food => camp.store[at] / ASK_FOOD_KCAL_H,
        Ask::Build => camp.roof_wood[at] / ASK_WOOD_KG_H + camp.roof_work[at],
        Ask::Sow => {
            out.sown_m2 as f32 / v.cell_m2() * SOW_H_CELL
                + out.grain_kcal as f32 / GRAIN_KCAL_CELL * REAP_H_CELL
        }
    }
}

/// What the asked work a person carries is worth while ask `a` stands, in hours' worth: wood for
/// wood or a roof, food for food, a share of it by how near the spot is (`steps` away on the
/// ask's paths, `n` cells across the valley). See [`CARRY_SHARE`].
fn in_hand_worth(p: &Settler, a: Ask, steps: u16, n: usize) -> f32 {
    let held = match a {
        Ask::Wood | Ask::Build => p.wood_kg / ASK_WOOD_KG_H,
        Ask::Food => p.food_kcal / ASK_FOOD_KCAL_H,
        Ask::Sow => 0.0,
    };
    let far = if steps == FAR {
        1.0
    } else {
        (steps as f32 / n as f32).min(1.0)
    };
    held * CARRY_SHARE * (1.0 - 0.5 * far)
}

fn cell_dist(n: usize, a: usize, b: usize) -> f32 {
    let (ax, ay) = ((a % n) as f32, (a / n) as f32);
    let (bx, by) = ((b % n) as f32, (b / n) as f32);
    ((ax - bx) * (ax - bx) + (ay - by) * (ay - by)).sqrt()
}

/// The walkable neighbour of `from` nearest `to`, if it is nearer than `from`.
fn step_toward(n: usize, walk: &[bool], from: usize, to: usize) -> Option<usize> {
    let here = cell_dist(n, from, to);
    near(n, from, 1)
        .filter(|&c| c != from && walk[c])
        .map(|c| (cell_dist(n, c, to), c))
        .filter(|&(dd, _)| dd < here)
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
        .map(|(_, c)| c)
}

/// The air around a person on `cell` at `hour`: a roof keeps off wind and rain and holds the
/// warmth of a fire under it; a fire beside it warms whoever sits or lies by it.
fn exposure(v: &Valley, camp: &Camp, day: &Day, cell: usize, hour: f32, lying: bool) -> Exposure {
    let roof = camp.roof(cell);
    let fire = camp.burning[cell];
    let outside = day.air[(hour as usize).min(23)];
    // A roof and a fire under it warm the air inside, but no one keeps a hut hotter than
    // comfortable: on warm days the door stands open.
    let warmed = outside + roof * (ROOF_C + if fire { ROOF_FIRE_C } else { 0.0 });
    let air = if outside >= COMFORT_C {
        outside
    } else {
        warmed.min(COMFORT_C)
    };
    let _ = v;
    Exposure {
        air_c: air,
        wind_ms: if lying {
            0.0
        } else {
            day.wind_ms * (1.0 - roof)
        },
        rain_mm_h: day.rain_mm / 24.0 * (1.0 - roof),
        water_c: None,
        // People keep back from a fire when the air is warm.
        radiant_w: if fire && outside < COMFORT_C {
            FIRE_W
        } else {
            0.0
        },
        clo: 0.0,
        wet_keeps: 0.5,
        hour,
    }
}

/// What a person puts on for the air and the work: what keeps the skin comfortable (ISO 9920 /
/// ISO 11079, as the people bench dresses), no more than they own.
fn dress(e: &Exposure, act: Act, core_c: f32) -> Exposure {
    let given_w_m2 = 0.75 * 45.0 * act.ratio();
    let hc = if e.wind_ms < 0.15 {
        3.1
    } else {
        (8.3 * e.wind_ms.sqrt()).max(3.1)
    };
    let air_layer = 1.0 / (hc + 4.7);
    // A fire's warmth counts as warmer air: what it gives over the skin turned to degrees.
    let felt = e.air_c + e.radiant_w / (1.8 * (hc + 4.7));
    let want = ((33.5 - felt) / given_w_m2 - air_layer) / 0.155 * (1.0 + 0.08 * e.wind_ms);
    // Too hot (a fever, a warm night by the fire): throw off the furs.
    let most = if core_c > 37.8 {
        1.0
    } else if act.lying() {
        BEDDED_CLO
    } else {
        DRESSED_CLO
    };
    Exposure {
        clo: want.clamp(0.3, most),
        ..*e
    }
}

#[allow(clippy::too_many_arguments)]
fn do_task(
    v: &Valley,
    stock: &mut Stock,
    camp: &mut Camp,
    camp_dirty: &mut bool,
    p: &mut Settler,
    task: Task,
    h: f32,
    light: f32,
    m: usize,
    day: u32,
    out: &mut Outcome,
) -> Act {
    let i = p.cell;
    let room = (CARRY_KG - p.food_kcal / CARRIED_KCAL_KG - p.wood_kg).max(0.0);
    match task {
        Task::Sleep => Act::Sleep,
        Task::Rest | Task::Answer => Act::Lie,
        Task::Eat => {
            let want = MEAL_KCAL * h / 0.25;
            let from_hand = want.min(p.food_kcal);
            let took = p.body.eat(from_hand, from_hand * FOOD_WATER_L_KCAL);
            p.food_kcal -= took;
            let mut eaten = took;
            let more = (want - took).min(camp.store[i]);
            if more > 0.0 {
                let t = p.body.eat(more, more * FOOD_WATER_L_KCAL);
                camp.store[i] -= t;
                if camp.store[i] <= 0.0 {
                    *camp_dirty = true;
                }
                eaten += t;
            }
            out.eaten_kcal += eaten as f64;
            Act::Sit
        }
        Task::Drink => {
            if v.drink[m][i] {
                p.body.drink(1.0 * h / 0.25);
            }
            Act::Stand
        }
        Task::Pick => {
            let have = berries_kg(v, stock, i, day);
            let kg = have
                .min(PICK_KG_H * h * light)
                .min(room * CARRIED_KCAL_KG / BERRY_KCAL_KG);
            if kg > 0.0 {
                let full = v.bilberry[i] * BERRY_KG_M2 * v.cell_m2() * ripe(day);
                stock.picked[i] = (stock.picked[i] + kg / full.max(1e-6)).min(1.0);
                p.food_kcal += kg * BERRY_KCAL_KG;
                out.berries_kcal += (kg * BERRY_KCAL_KG) as f64;
            }
            Act::Stand
        }
        Task::Fish => {
            let reach = fish_reach_kg(v, stock, i, m);
            let ice = if v.ice[day as usize] { ICE_CATCH } else { 1.0 };
            let kg = (reach * CATCH_SHARE_H * ice * h * light.max(0.2))
                .min(CATCH_MOST_KG_H * h)
                .min(room);
            if kg > 0.0 && reach > 0.0 {
                let share = kg / reach;
                for j in near(v.n, i, CAST_CELLS) {
                    if !v.walk[m][j] {
                        stock.fished[j] =
                            (stock.fished[j] + share * (1.0 - stock.fished[j])).min(1.0);
                    }
                }
                p.food_kcal += kg * FISH_KCAL_KG;
                out.fish_kcal += (kg * FISH_KCAL_KG) as f64;
            }
            Act::Stand
        }
        Task::Gather => {
            let have = stock.wood[i] * v.cell_m2();
            let kg = have.min(GATHER_KG_H * h * light.max(0.3)).min(room);
            if kg > 0.0 {
                stock.wood[i] -= kg / v.cell_m2();
                p.wood_kg += kg;
                out.wood_kg += kg as f64;
            }
            Act::Work
        }
        Task::Fire => {
            if p.wood_kg > 0.0 {
                camp.pile_kg[i] += p.wood_kg;
                p.wood_kg = 0.0;
                *camp_dirty = true;
            }
            if !camp.burning[i] && camp.pile_kg[i] >= FIRE_START_KG {
                camp.burning[i] = true;
                out.fires += 1;
                *camp_dirty = true;
            }
            Act::Sit
        }
        Task::Build => {
            let need = (ROOF_WOOD_KG - camp.roof_wood[i]).max(0.0);
            let put = need.min(p.wood_kg);
            if put > 0.0 {
                camp.roof_wood[i] += put;
                p.wood_kg -= put;
                *camp_dirty = true;
            }
            if camp.roof_wood[i] > 0.0 && camp.roof_work[i] < ROOF_WORK_H {
                camp.roof_work[i] += h * light.max(0.3);
                *camp_dirty = true;
            }
            Act::Work
        }
        Task::Drop => {
            if p.food_kcal > 0.0 {
                camp.store[i] += p.food_kcal;
                p.food_kcal = 0.0;
                *camp_dirty = true;
            }
            if p.wood_kg > 0.0 {
                camp.pile_kg[i] += p.wood_kg;
                p.wood_kg = 0.0;
                *camp_dirty = true;
            }
            Act::Stand
        }
        Task::Farm => {
            if (SOW_DAYS[0]..SOW_DAYS[1]).contains(&day) {
                // Dig the plot around where it stands: the nearest ground not yet sown.
                let spot = near(v.n, i, PLOT_CELLS)
                    .filter(|&j| v.walk[m][j] && camp.sown[j] < 1.0)
                    .min_by(|&a, &b| {
                        cell_dist(v.n, i, a)
                            .total_cmp(&cell_dist(v.n, i, b))
                            .then(a.cmp(&b))
                    });
                if let Some(j) = spot {
                    let more = (h * light.max(0.3) / SOW_H_CELL).min(1.0 - camp.sown[j]);
                    camp.sown[j] += more;
                    out.sown_m2 += (more * v.cell_m2()) as f64;
                    *camp_dirty = true;
                }
            } else {
                let ripe = crop_kcal(v, camp, i, day);
                if ripe > 0.0 {
                    let share_left = camp.sown[i] * (1.0 - camp.reaped[i]);
                    let can = (h * light.max(0.3) / REAP_H_CELL).min(share_left);
                    let kcal = (ripe * can / share_left.max(1e-6)).min(room * CARRIED_KCAL_KG);
                    if kcal > 0.0 {
                        camp.reaped[i] += kcal / ripe * share_left / camp.sown[i].max(1e-6);
                        p.food_kcal += kcal;
                        out.grain_kcal += kcal as f64;
                        *camp_dirty = true;
                    }
                }
            }
            Act::Work
        }
        Task::Take => {
            let kcal = camp.store[i].min(room * CARRIED_KCAL_KG).min(3000.0);
            if kcal > 0.0 {
                camp.store[i] -= kcal;
                p.food_kcal += kcal;
                if camp.store[i] <= 0.0 {
                    *camp_dirty = true;
                }
            }
            Act::Stand
        }
    }
}

/// What a person senses: the [`INPUTS`] numbers its brain reads.
#[allow(clippy::too_many_arguments)]
fn senses(
    v: &Valley,
    stock: &Stock,
    camp: &Camp,
    src: &Sources,
    p: &Settler,
    alive: &[(usize, f32)],
    day: u32,
    hour: f32,
    light: f32,
    day_h: f32,
    ask: Option<(Ask, &Paths)>,
) -> [f32; INPUTS] {
    let mut x = [0.0f32; INPUTS];
    let i = p.cell;
    let n = v.n;
    let dd = &v.days[day as usize];
    let m = dd.month;
    let f = p.body.feel(&p.build);
    let mut k = 0;
    let mut put = |val: f32| {
        x[k] = val;
        k += 1;
    };
    // Body.
    put(f.hunger);
    put(f.thirst);
    put(f.cold);
    put(f.hot);
    put(f.sleepy);
    put(f.wet);
    put(f.full);
    put(f.weak);
    put(((37.0 - p.body.core_c) / 3.0).clamp(-1.0, 1.0));
    put(p.food_kcal / 5000.0);
    put(p.wood_kg / CARRY_KG);
    // Here.
    put(berries_kg(v, stock, i, day) / 2.0);
    put(fish_reach_kg(v, stock, i, m) / 2.0);
    put(stock.wood[i] * v.cell_m2() / 100.0);
    put(if v.drink[m][i] { 1.0 } else { 0.0 });
    put(if camp.burning[i] {
        1.0
    } else {
        (camp.pile_kg[i] / 20.0).min(0.5)
    });
    put(camp.roof(i));
    put(camp.store[i] / 50_000.0);
    // A field here: growing counts below nought (how much is sown), ripe above (how much).
    put(if growing(camp, i, day) {
        -camp.sown[i]
    } else {
        crop_kcal(v, camp, i, day) / GRAIN_KCAL_CELL
    });
    put(alive
        .iter()
        .filter(|(c, _)| *c == i)
        .count()
        .saturating_sub(1) as f32
        / 10.0);
    // Places: how far (1 = none to be found), and how much is there.
    let far = |path: &Paths| {
        if path.steps[i] == FAR {
            1.0
        } else {
            (path.steps[i] as f32 / n as f32).min(1.0)
        }
    };
    let end = |path: &Paths| (path.steps[i] != FAR).then(|| path.end[i] as usize);
    put(far(&src.water));
    put(if end(&src.water).is_some() { 1.0 } else { 0.0 });
    put(far(&src.berries));
    put(end(&src.berries).map_or(0.0, |j| berries_kg(v, stock, j, day) / 2.0));
    put(far(&src.shore));
    put(end(&src.shore).map_or(0.0, |j| fish_reach_kg(v, stock, j, m) / 2.0));
    put(far(&src.wood));
    put(end(&src.wood).map_or(0.0, |j| stock.wood[j] * v.cell_m2() / 100.0));
    put(far(&src.fire));
    put(end(&src.fire).map_or(0.0, |j| if camp.burning[j] { 1.0 } else { 0.5 }));
    put(far(&src.shelter));
    put(end(&src.shelter).map_or(0.0, |j| camp.roof(j)));
    put(far(&src.store));
    put(end(&src.store).map_or(0.0, |j| camp.store[j] / 50_000.0));
    put(far(&src.field));
    put(end(&src.field).map_or(0.0, |j| {
        if growing(camp, j, day) {
            -camp.sown[j]
        } else {
            crop_kcal(v, camp, j, day) / GRAIN_KCAL_CELL
        }
    }));
    let nearest = alive
        .iter()
        .filter(|(c, _)| *c != i)
        .map(|&(c, _)| cell_dist(n, i, c))
        .fold(f32::MAX, f32::min);
    let others = alive.len().saturating_sub(1);
    put(if others == 0 {
        1.0
    } else {
        (nearest / n as f32).min(1.0)
    });
    put(others as f32 / 10.0);
    // Time.
    put(light);
    put(day_h / 24.0);
    put(mind::year_wave((day as f32 - 170.0) / 360.0));
    put(mind::year_wave((day as f32 - 80.0) / 360.0));
    // Weather.
    put(dd.air[(hour as usize).min(23)] / 20.0);
    put(dd.wind_ms / 10.0);
    put(dd.rain_mm / 24.0 / 2.0);
    put(v.snow_m[day as usize][i]);
    // Others.
    let close: Vec<f32> = alive
        .iter()
        .filter(|(c, _)| *c != i && cell_dist(n, i, *c) <= 2.0)
        .map(|&(_, h)| h)
        .collect();
    put((if nearest == f32::MAX {
        n as f32
    } else {
        nearest
    }) * v.cell_m
        / 64.0
        / 4.0);
    put(if close.is_empty() {
        0.0
    } else {
        close.iter().sum::<f32>() / close.len() as f32
    });
    // Temperament.
    for t in p.temperament {
        put(t);
    }
    // The ask: what, and how far its spot is.
    for a in ASK_LIST {
        put(if ask.is_some_and(|(x, _)| x == a) {
            1.0
        } else {
            0.0
        });
    }
    put(match ask {
        Some((Ask::Wood | Ask::Build, _)) => p.wood_kg / CARRY_KG,
        Some((Ask::Food, _)) => p.food_kcal / 5000.0,
        _ => 0.0,
    });
    put(match ask {
        Some((_, path)) if path.steps[i] != FAR => (path.steps[i] as f32 / n as f32).min(1.0),
        _ => 1.0,
    });
    debug_assert_eq!(k, INPUTS);
    let _ = PLACES;
    x
}

/// The lab's fixed routine: drink when thirsty, eat when hungry, sleep by the fire under a
/// roof in the dark; by day half the band fishes or picks berries and brings the food to the
/// store, the other half fetches wood for the fire and the roof. Reads only what a brain reads.
pub fn routine(p: &Settler, k: usize, x: &[f32; INPUTS], light: f32, day: u32) -> Choice {
    let f = p.body.feel(&p.build);
    let at = |go, task| Choice {
        go,
        task,
        hurry: false,
    };
    // Where the senses put each place's distance (see `senses`): after body and here.
    let place = |n: usize| x[mind::BODY + mind::HERE + 2 * n];
    let (store_far, roof_far, berries_far) = (place(6), place(5), place(1));
    let here_fire = x[mind::BODY + 4];
    if f.thirst > 0.3 {
        return at(Go::Water, Task::Drink);
    }
    if f.hunger > 0.4 {
        if p.food_kcal > 0.0 {
            return at(Go::Here, Task::Eat);
        }
        if store_far < 1.0 {
            return at(Go::Store, Task::Eat);
        }
    }
    if light <= 0.0 || f.sleepy > 0.7 {
        if p.wood_kg > 0.0 && here_fire < 1.0 && roof_far == 0.0 {
            return at(Go::Here, Task::Fire);
        }
        return at(Go::Shelter, Task::Sleep);
    }
    if p.food_kcal > 2000.0 {
        return at(Go::Shelter, Task::Drop);
    }
    if p.wood_kg > 20.0 {
        let roof = x[mind::BODY + 5];
        return if roof_far == 0.0 && roof < 1.0 {
            at(Go::Here, Task::Build)
        } else if roof_far == 0.0 {
            at(Go::Here, Task::Fire)
        } else {
            at(Go::Shelter, Task::Build)
        };
    }
    let field_far = place(7);
    let field_ripe = x[mind::BODY + mind::HERE + 2 * 7 + 1];
    let sowing = (SOW_DAYS[0]..SOW_DAYS[1]).contains(&day);
    let reaping = field_ripe > 0.0 && field_far < 1.0;
    match k % 4 {
        // Wood for the roof and the fire.
        3 => at(Go::Wood, Task::Gather),
        // The field hand: sow by the camp in spring, reap when ripe, fish otherwise.
        2 if sowing => at(Go::Shelter, Task::Farm),
        _ if reaping => at(Go::Field, Task::Farm),
        _ if berries_far < 1.0 && k % 4 == 1 => at(Go::Berries, Task::Pick),
        _ => at(Go::Shore, Task::Fish),
    }
}

/// Task names in output order, for reports.
pub fn task_names() -> [&'static str; TASKS] {
    std::array::from_fn(|k| TASK_LIST[k].name())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_asker_sows_then_roofs_then_lays_in() {
        let sown = PLAYER_SOW_CELLS;
        assert_eq!(player_ask(0.0, 0.0, 0.5, 0.0, 0.0, 11, 120), Some(Ask::Sow));
        assert_eq!(
            player_ask(0.0, 0.0, 0.5, 0.0, 0.0, 11, 200),
            Some(Ask::Build)
        );
        assert_eq!(
            player_ask(sown, 0.0, 1.0, 0.0, 0.0, 11, 200),
            Some(Ask::Wood)
        );
        assert_eq!(
            player_ask(sown, 0.0, 1.0, 0.0, 0.0, 11, 201),
            Some(Ask::Food)
        );
        assert_eq!(
            player_ask(sown, 5e5, 1.0, 0.0, 0.0, 11, 250),
            Some(Ask::Sow)
        );
        let food = PLAYER_FOOD_KCAL * 11.0;
        assert_eq!(
            player_ask(sown, 0.0, 1.0, 0.0, food, 11, 201),
            Some(Ask::Wood)
        );
        assert_eq!(
            player_ask(sown, 0.0, 1.0, PLAYER_WOOD_KG, food, 11, 201),
            None
        );
    }

    #[test]
    fn berries_ripen_and_go() {
        assert_eq!(ripe(100), 0.0);
        assert_eq!(ripe(230), 1.0);
        assert!(ripe(207) > 0.0 && ripe(207) < 1.0);
        assert_eq!(ripe(300), 0.0);
    }

    #[test]
    fn a_roof_needs_both_wood_and_work() {
        let mut c = Camp {
            pile_kg: vec![0.0],
            burning: vec![false],
            roof_wood: vec![ROOF_WOOD_KG],
            roof_work: vec![0.0],
            boat: vec![0.0],
            store: vec![0.0],
            sown: vec![0.0],
            reaped: vec![0.0],
        };
        assert_eq!(c.roof(0), 0.0);
        c.roof_work[0] = ROOF_WORK_H / 2.0;
        assert_eq!(c.roof(0), 0.5);
        c.roof_work[0] = ROOF_WORK_H;
        assert_eq!(c.roof(0), 1.0);
    }

    #[test]
    fn paths_lead_to_the_nearest_source() {
        let n = 5;
        let walk = vec![true; n * n];
        let mut p = Paths::new(n * n);
        p.find(n, &walk, |i| i == 24);
        assert_eq!(p.steps[0], 8);
        let mut c = 0;
        while p.steps[c] > 0 {
            c = p.next[c] as usize;
        }
        assert_eq!(c, 24);
    }
}
