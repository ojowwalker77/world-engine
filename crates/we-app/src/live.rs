//! The world kept running: the sim goes on day after day on its own thread a few days ahead of
//! what is shown, each new day is made ready for the renderer on a second thread, and a clock
//! moves the picture through the hours: the sun follows the hour, the animals walk from one
//! hour's spot to the next, the settlers go about their tasks and their fires burn and go out,
//! and when the day turns the new day's land, water, snow, plants and
//! animals take the old one's place.
//!
//! ```text
//! sim thread:     grow to the first day, then run day after day ──(day, complete)──┐
//! prepare thread: the day's view, new plant models, soils if they changed, animals ─┤
//! main thread:    clock ─ hand new models to the renderer ─ swap days ─ sun, figures ┘
//! ```
//!
//! At speed 1 one game day takes [`SECONDS_PER_DAY`] real seconds, and the dark hours of a night
//! pass [`NIGHT_HURRY`] times quicker. The clock never runs past a day that is not ready to show:
//! then it waits at the end of the day it is on.
//!
//! The light is kept calm however fast time runs: the sun never moves faster than
//! [`LIGHT_RATE`] across the sky, and when a day goes by quicker than [`STEADY_BELOW`] the light
//! stops following the hours and holds the day's afternoon sun.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::time::{Duration, Instant};

use we_core::prelude::*;
use we_iso::{Engine, Figures, Opening, Piece, SOILS, Soil, Water};
use we_play::Session;
use we_scene::people::{AskSpot, PeopleDay, Standing};
use we_scene::{Day, Scene};

use crate::figures::{self, Form, Placed};
use crate::game::Game;
use crate::iso::{self, Model, Shot};
use crate::look::{self, SoilPaint};
use crate::people_figures::{self, Folk, Parts};
use crate::world::{Growing, WorldSpec};

/// Real seconds one game day takes at speed 1.
pub const SECONDS_PER_DAY: f64 = 240.0;
/// How much quicker the clock runs while the sun is well under the horizon.
pub const NIGHT_HURRY: f64 = 4.0;
/// The sun counts as well under the horizon below this, radians (the end of dusk, 6 degrees).
const DARK: f32 = -6.0 * std::f32::consts::PI / 180.0;
/// Most the sun may move across the sky in one real second, radians (2 degrees): a dawn takes
/// the better part of a minute, never a flash.
pub const LIGHT_RATE: f32 = 2.0 * std::f32::consts::PI / 180.0;
/// When a day goes by in fewer real seconds than this, the light holds still at
/// [`STEADY_HOUR`] instead of racing round.
pub const STEADY_BELOW: f64 = 90.0;
/// The hour whose sun the light holds when time runs fast: just past noon, so even a northern
/// winter keeps what little daylight it has.
pub const STEADY_HOUR: f64 = 13.0;
/// How far an animal walks in one game hour, metres, before it stops and does what it came to
/// do: about 1.5 m a second on screen at speed 1. A longer way is walked over the whole hour.
pub const PACE: f32 = 1.5 * (SECONDS_PER_DAY / 24.0) as f32;
/// The speeds keys 1, 2 and 3 choose.
pub const SPEEDS: [u32; 3] = [1, 4, 16];
/// Days each thread may run ahead of the next one down the line.
const AHEAD: usize = 2;
/// Species the renderer may hold before its world is made anew to make room (it holds 256).
const ROOM: usize = 240;

/// Game time as the view shows it: which day (counted from the first day the sim recorded),
/// the hour of it, how fast it runs and whether it is stopped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clock {
    pub day: u32,
    /// Local sun time, 0..24.
    pub hour: f64,
    /// Game days per [`SECONDS_PER_DAY`] real seconds.
    pub speed: u32,
    pub paused: bool,
}

// Keys and `advance` drive the window, which is built on macOS and Windows only.
#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
impl Clock {
    pub fn new(day: u32, hour: f64) -> Self {
        Self {
            day,
            hour: hour.clamp(0.0, 24.0 - 1e-9),
            speed: SPEEDS[0],
            paused: false,
        }
    }

    /// Hours since the start of day 0.
    pub fn hours(&self) -> f64 {
        self.day as f64 * 24.0 + self.hour
    }

    pub fn set_hours(&mut self, hours: f64) {
        let hours = hours.max(0.0);
        self.day = (hours / 24.0).floor() as u32;
        self.hour = hours - self.day as f64 * 24.0;
    }

    /// Space stops and starts the clock, 1, 2 and 3 choose its speed. True if the key was one
    /// of these.
    pub fn key(&mut self, key: &str) -> bool {
        match key {
            " " => self.paused = !self.paused,
            "1" => self.speed = SPEEDS[0],
            "2" => self.speed = SPEEDS[1],
            "3" => self.speed = SPEEDS[2],
            _ => return false,
        }
        true
    }

    /// Real seconds a whole day takes at this speed, with the night hurried by `hurry`.
    pub fn day_seconds(&self, hurry: f64) -> f64 {
        SECONDS_PER_DAY / self.speed.max(1) as f64 / hurry.max(1.0)
    }

    /// Move on by `seconds` of real time, `hurry` times quicker than the speed alone (the dark
    /// of the night), but not past the end of day `last`, the last day ready to show. True if
    /// the clock moved.
    pub fn advance(&mut self, seconds: f64, hurry: f64, last: u32) -> bool {
        if self.paused || seconds <= 0.0 {
            return false;
        }
        let now = self.hours();
        let end = (last as f64 + 1.0) * 24.0 - 1e-6;
        let to = (now + seconds * 24.0 / self.day_seconds(hurry)).min(end);
        if to <= now {
            return false;
        }
        self.set_hours(to);
        true
    }
}

/// Fills in where the settlers were each hour of a day. Called once for each day, in order,
/// once the sim has run through it (the sim then stands at the start of the next day); what it
/// returns becomes that day's `people`.
pub type People = Box<dyn FnMut(u32, &Sim<NoGame>) -> Option<Arc<PeopleDay>> + Send>;

/// Makes up a day of people for a day that has none of its own: only to review how people are
/// drawn (`--people-fixture`, `--people-lineup`).
pub type Fill = fn(&Scene, &Day) -> PeopleDay;

/// The animals of one day: where each was at every hour, as figures, so they can be set down
/// between one hour's spot and the next at any moment of the day.
pub struct DayFigures {
    /// One mesh part per form any animal takes that day; no pieces.
    pub mesh: Figures,
    forms: Vec<Form>,
    /// The animals on the land at each hour 0..24, sorted by id; hour 24 is the next day's first.
    hours: Vec<Vec<Placed>>,
    /// `scene.frame(day)`, for the height of the ground under a moving animal.
    frame: Vec<u8>,
    ground: look::Ground,
}

impl DayFigures {
    pub fn new(scene: &Scene, day: &Day, next: Option<&Day>, ground: look::Ground) -> Self {
        let mut hours: Vec<Vec<Placed>> = (0..24).map(|h| figures::place(scene, day, h)).collect();
        hours.push(next.map_or_else(Vec::new, |n| figures::place(scene, n, 0)));
        let mut forms: Vec<Form> = hours[..24].iter().flatten().map(|p| p.form).collect();
        forms.sort();
        forms.dedup();
        let mesh = figures::mesh(&mut forms);
        Self {
            mesh,
            forms,
            hours,
            frame: scene.frame(day),
            ground,
        }
    }

    /// Where each animal on the land at this hour is: on its way from this hour's spot to the
    /// next hour's, facing the way it goes, its feet on the ground under it. In window metres,
    /// as the view draws them.
    pub fn at(&self, scene: &Scene, day: &Day, hour: f64) -> Vec<Placed> {
        figures::onto(&self.at_sim(scene, day, hour), &self.ground)
    }

    /// The same in the sim's metres, every animal on the sim's land.
    fn at_sim(&self, scene: &Scene, day: &Day, hour: f64) -> Vec<Placed> {
        let h = (hour.floor().max(0.0) as usize).min(23);
        let f = (hour - h as f64).clamp(0.0, 1.0) as f32;
        // It walks at the pace, then stands where it came; a long way takes the whole hour.
        let walked = |d: f32| {
            let takes = (d / PACE).clamp(1e-6, 1.0);
            (f / takes).min(1.0)
        };
        let (now, then) = (&self.hours[h], &self.hours[h + 1]);
        now.iter()
            .map(|a| {
                let mut p = *a;
                if let Ok(k) = then.binary_search_by_key(&a.id, |b| b.id) {
                    let b = &then[k];
                    let (dx, dz) = (b.x - a.x, b.z - a.z);
                    let f = walked(dx.hypot(dz));
                    p.x = a.x + dx * f;
                    p.z = a.z + dz * f;
                    if dx.hypot(dz) > 0.3 {
                        p.heading = dz.atan2(dx);
                    }
                    p.y = figures::ground_y(scene, day, &self.frame, p.x, p.z);
                }
                p
            })
            .collect()
    }

    /// Mesh parts the animals take; the people's come after them.
    pub fn parts(&self) -> u32 {
        self.forms.len() as u32
    }

    /// `scene.frame(day)` of this day.
    pub fn frame(&self) -> &[u8] {
        &self.frame
    }

    /// The pieces that set these animals down, for the mesh of this day.
    pub fn pieces(&self, placed: &[Placed]) -> Vec<Piece> {
        placed
            .iter()
            .filter_map(|p| {
                let part = self.forms.binary_search(&p.form).ok()?;
                Some(figures::piece(p, part as u32))
            })
            .collect()
    }
}

/// What each step of making a day ready took, in milliseconds.
#[derive(Clone, Copy, Debug, Default)]
pub struct Costs {
    /// On the prepare thread: the view (heights, water, soil shares, plants).
    pub view: f64,
    /// Painting the eight soils, when they changed.
    pub soils: f64,
    /// Growing the plant models the renderer did not have yet.
    pub grow: f64,
    /// How many models that was.
    pub models: usize,
    /// Where the animals are at each hour.
    pub figures: f64,
    /// On the main thread: handing new models to the renderer.
    pub add: f64,
    /// Waiting for the renderer to prepare them (only when its world is made anew).
    pub wait: f64,
    /// Numbering the plants and handing each chunk its own and its neighbours'.
    pub plant: f64,
    /// Handing the chunks and the animals' mesh to the renderer.
    pub show: f64,
}

/// One day, ready to be handed to the renderer.
pub struct Prepared {
    pub index: u32,
    pub day: Day,
    pub view: look::View,
    /// The soils, painted, when they differ from the day before (or the renderer is full): the
    /// renderer's world is then made anew and every model of this day is in `models`.
    pub soils: Option<Vec<Soil>>,
    /// Models this day plants that were not grown for an earlier day.
    pub models: Vec<(Model, we_iso::Grown)>,
    /// The chunks that differ from the day before, by their place in `view.chunks`; none when
    /// the world is made anew and every chunk is shown.
    pub changed: Option<Vec<usize>>,
    pub figures: DayFigures,
    pub costs: Costs,
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

/// What the prepare thread remembers between days: the soils the renderer has and the models
/// it was given since.
#[derive(Default)]
struct Given {
    soils: Option<[SoilPaint; SOILS]>,
    models: HashSet<Model>,
    /// The last day's land: heights, soil shares and plants of each chunk.
    land: Vec<(Vec<f32>, Vec<u8>, Vec<look::Placed>)>,
}

impl Given {
    /// The chunks of this view that differ from the last one, and their neighbours where the
    /// plants changed (each chunk also holds the plants of the chunks around it).
    fn changed(&self, view: &look::View) -> Vec<usize> {
        let n = view.chunks.len();
        if self.land.len() != n {
            return (0..n).collect();
        }
        let side = (n as f64).sqrt() as i32;
        let mut out = vec![false; n];
        for (k, (c, last)) in view.chunks.iter().zip(&self.land).enumerate() {
            if c.heights != last.0 || c.soil != last.1 {
                out[k] = true;
            }
            if view.placed[k] != last.2 {
                let (ci, cj) = (k as i32 % side, k as i32 / side);
                for dj in -1..=1 {
                    for di in -1..=1 {
                        let (i, j) = (ci + di, cj + dj);
                        if i >= 0 && j >= 0 && i < side && j < side {
                            out[(j * side + i) as usize] = true;
                        }
                    }
                }
            }
        }
        (0..n).filter(|&k| out[k]).collect()
    }
}

fn prepare(
    scene: &Scene,
    seed: u64,
    (index, day): (u32, Day),
    next: Option<&Day>,
    given: &mut Given,
) -> Result<Prepared, String> {
    let mut costs = Costs::default();
    let t = Instant::now();
    let view = look::build(scene, &day, seed);
    costs.view = ms(t);
    let keys = iso::Model::all(&view);
    let fresh = keys.iter().filter(|k| !given.models.contains(k)).count();
    let soils = if given.soils != Some(view.soils) || given.models.len() + fresh > ROOM {
        let t = Instant::now();
        given.soils = Some(view.soils);
        given.models.clear();
        let painted = iso::paint_soils(&view.soils)?;
        costs.soils = ms(t);
        Some(painted)
    } else {
        None
    };
    let changed = if soils.is_some() {
        None
    } else {
        Some(given.changed(&view))
    };
    given.land = view
        .chunks
        .iter()
        .zip(&view.placed)
        .map(|(c, p)| (c.heights.clone(), c.soil.clone(), p.clone()))
        .collect();
    let new: Vec<Model> = keys
        .into_iter()
        .filter(|k| !given.models.contains(k))
        .collect();
    let t = Instant::now();
    let mut models = Vec::with_capacity(new.len());
    we_iso::set_threads_per_plant(1);
    iso::grow_models(&new, |k, m| {
        models.push((k, m));
        Ok(())
    })?;
    costs.models = new.len();
    given.models.extend(new);
    costs.grow = ms(t);
    let t = Instant::now();
    let figures = DayFigures::new(scene, &day, next, view.ground);
    costs.figures = ms(t);
    Ok(Prepared {
        index,
        day,
        view,
        soils,
        models,
        changed,
        figures,
        costs,
    })
}

/// Grow the world on its own thread and keep it running; days are handed on as they complete.
fn run_sim(
    spec: WorldSpec,
    mut people: Option<People>,
    fill: Option<Fill>,
    first: SyncSender<(Arc<Scene>, u64)>,
    days: SyncSender<(u32, Day)>,
) {
    let (scene, mut g) = Growing::new(spec);
    let scene = Arc::new(scene);
    g.skip_to(spec.days);
    let hash = g.sim.state_hash();
    if first.send((scene.clone(), hash)).is_err() {
        return;
    }
    loop {
        let (index, mut day) = g.next_day();
        if let Some(p) = people.as_mut() {
            day.people = p(index, &g.sim);
        }
        if let (None, Some(fill)) = (&day.people, fill) {
            day.people = Some(Arc::new(fill(&scene, &day)));
        }
        if days.send((index, day)).is_err() {
            return;
        }
    }
}

/// Make each day ready for the renderer. A day is held until the next one comes, so its
/// animals can walk on into the next day's first hour.
fn run_prepare(
    scene: Arc<Scene>,
    seed: u64,
    days: Receiver<(u32, Day)>,
    out: SyncSender<Result<Prepared, String>>,
) {
    let mut given = Given::default();
    let Ok(mut held) = days.recv() else { return };
    for next in days.iter() {
        let day = std::mem::replace(&mut held, next);
        let p = prepare(&scene, seed, day, Some(&held.1), &mut given);
        let failed = p.is_err();
        if out.send(p).is_err() || failed {
            return;
        }
    }
}

struct Waiting {
    p: Prepared,
    /// Its new models have been handed to the renderer.
    given: bool,
    ready: bool,
}

struct Shown {
    index: u32,
    day: Day,
    figures: DayFigures,
    /// The mesh parts of the people and camp for the hour they were made for, once the
    /// renderer has them.
    people: Option<(u8, Parts)>,
}

/// Moments of an hour the people's mesh parts are made for: every five minutes, so a walker's
/// strides and whatever anyone does in the hour are all there.
const MOMENTS: u32 = 12;

/// The settlers living on the land as the clock runs: their session, and the last world days
/// shown, for the chronicle.
struct Band {
    game: Game<Session>,
    /// Run day and the world's day for it, the last two shown.
    worlds: VecDeque<(u32, Day)>,
}

/// Longest wait for the band to live up to the clock in a still (the valley grows first).
const BAND_WAIT: Duration = Duration::from_secs(120);

/// The running world as the main thread sees it: the clock, the day on screen and the days
/// waiting to be shown.
pub struct Live {
    pub clock: Clock,
    pub scene: Arc<Scene>,
    rx: Receiver<Result<Prepared, String>>,
    queue: VecDeque<Waiting>,
    shown: Option<Shown>,
    species: HashMap<Model, u32>,
    follow: bool,
    /// Where the view starts: the land's middle and its width, metres.
    centre: [f64; 3],
    span: f64,
    ground: look::Ground,
    /// The first day shown: the landing day.
    start: u32,
    /// Where the light's sun stands now (elevation, azimuth), moving towards the clock's sun no
    /// faster than [`LIGHT_RATE`]; none until the first frame.
    light: Option<(f32, f32)>,
    /// Time spent setting the figures down each frame, ms, and frames counted.
    pub figure_ms: (f64, u32),
    /// Time spent making the people's mesh parts anew, ms, and how often.
    pub people_ms: (f64, u32),
    band: Option<Band>,
    /// The people on the land at the last frame, where they stand.
    seen: Vec<Seen>,
}

/// A person on the land as the picture shows them now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub id: u32,
    /// Their feet, in the renderer's metres.
    pub feet: [f64; 3],
    /// Metres, standing (less lying down).
    pub height: f64,
}

impl Live {
    /// Grow the world to its first day (`spec.days`) and start it running. Blocks while the
    /// world grows.
    /// `fill` makes up people for days the sim has none for, only to review how they are drawn.
    pub fn start(
        spec: WorldSpec,
        hour: f64,
        people: Option<People>,
        fill: Option<Fill>,
    ) -> Result<Self, String> {
        let t = Instant::now();
        let (first_tx, first_rx) = sync_channel(1);
        let (days_tx, days_rx) = sync_channel(AHEAD);
        let (out_tx, out_rx) = sync_channel(AHEAD);
        std::thread::Builder::new()
            .name("sim".into())
            .spawn(move || run_sim(spec, people, fill, first_tx, days_tx))
            .map_err(|e| e.to_string())?;
        let (scene, seed) = first_rx
            .recv()
            .map_err(|_| "the sim stopped while growing")?;
        eprintln!(
            "seed {} grown to day {} in {:.1} s, hash {seed:016x}",
            spec.seed,
            spec.days,
            t.elapsed().as_secs_f32()
        );
        let s = scene.clone();
        std::thread::Builder::new()
            .name("prepare".into())
            .spawn(move || run_prepare(s, seed, days_rx, out_tx))
            .map_err(|e| e.to_string())?;
        Ok(Self {
            clock: Clock::new(spec.days, hour),
            scene,
            rx: out_rx,
            queue: VecDeque::new(),
            shown: None,
            species: HashMap::new(),
            follow: false,
            centre: [0.0; 3],
            span: 1.0,
            ground: look::Ground {
                shown: (0.0, 0.0),
                shift: 0.0,
            },
            start: spec.days,
            light: None,
            figure_ms: (0.0, 0),
            people_ms: (0.0, 0),
            band: None,
            seen: Vec::new(),
        })
    }

    /// Let the settlers land and live, run by their brains, from the first day shown. The world
    /// must be the one the band's valley is grown from: the sandbox, the same seed, its first
    /// day the band's landing day.
    pub fn with_band(&mut self, config: we_play::Config) -> Result<(), String> {
        if config.world_day(0) != self.start {
            return Err(format!(
                "the band lands on world day {}, the world starts on day {}",
                config.world_day(0),
                self.start
            ));
        }
        let seed = config.seed;
        self.band = Some(Band {
            game: Game::new(Session::start(config), seed),
            worlds: VecDeque::new(),
        });
        Ok(())
    }

    /// Ask the band for something at a spot, or take the ask back.
    pub fn ask(&mut self, ask: Option<AskSpot>) {
        if let Some(b) = &mut self.band {
            b.game.ask(ask);
        }
    }

    /// The chronicle lines the panel shows, oldest first, and the asks standing, if the band
    /// is on the land.
    pub fn band_panel(&self) -> Option<(&[String], Standing)> {
        let b = self.band.as_ref()?;
        Some((&b.game.lines, b.game.standing()))
    }

    /// Where the camp is on the day shown, decimetres (before there is one, where the band is).
    pub fn camp(&self) -> Option<(u16, u16)> {
        let p = self.shown.as_ref()?.day.people.as_ref()?;
        match p.camp.first() {
            Some(c) => Some((c.x_dm, c.y_dm)),
            // No camp yet: where the first of them stands.
            None => p.spots.first().map(|s| (s.x_dm, s.y_dm)),
        }
    }

    /// The people on the land as last placed.
    pub fn seen(&self) -> &[Seen] {
        &self.seen
    }

    /// A spot of the land (decimetres, the sim's way) in the renderer's metres, on the ground.
    pub fn spot_point(&self, x_dm: u16, y_dm: u16) -> Option<[f64; 3]> {
        let shown = self.shown.as_ref()?;
        let cell = self.scene.cell_m as f64;
        let (x, z) = (
            x_dm as f64 / 10.0 - cell / 2.0,
            y_dm as f64 / 10.0 - cell / 2.0,
        );
        let y = crate::figures::ground_y(
            &self.scene,
            &shown.day,
            shown.figures.frame(),
            x as f32,
            z as f32,
        ) as f64;
        let shift = self.ground.shift;
        Some([x + shift, y, z + shift])
    }

    /// What the ask wheel needs to know of a spot: water there, a roof, the time of year for
    /// the fields, and whether anything is asked now.
    pub fn place_at(&self, x_dm: u16, y_dm: u16) -> crate::orders::Place {
        use crate::orders::{Field, Place};
        use we_train::settlers::{REAP_DAYS, SOW_DAYS};
        let size = self.scene.size;
        let cell_dm = self.scene.cell_m as usize * 10;
        let (c, r) = (
            (x_dm as usize / cell_dm).min(size - 1),
            (y_dm as usize / cell_dm).min(size - 1),
        );
        let shown = self.shown.as_ref();
        let month = shown.map_or(0, |s| s.day.month as usize % 12);
        let water = self
            .scene
            .level
            .get(r * size + c)
            .is_some_and(|l| l[month] > 0);
        let roof = shown.and_then(|s| s.day.people.as_ref()).is_some_and(|p| {
            p.camp.iter().any(|k| {
                k.roof == u8::MAX
                    && (k.x_dm as usize / cell_dm, k.y_dm as usize / cell_dm) == (c, r)
            })
        });
        let of_year = self.panel_clock().day_of_year;
        let field = if (SOW_DAYS[0]..SOW_DAYS[1]).contains(&of_year) {
            Field::Sow
        } else if (REAP_DAYS[0]..REAP_DAYS[1]).contains(&of_year) {
            Field::Reap
        } else {
            Field::Rest
        };
        let asked = self
            .band
            .as_ref()
            .is_some_and(|b| b.game.standing().iter().any(|a| a.is_some()));
        Place {
            water,
            roof,
            field,
            asked,
        }
    }

    /// A person as listened to: their name, if the chronicle knows it, and how they are, in a
    /// few words.
    pub fn listen(&self, id: u32) -> Option<String> {
        use we_world::life::people::mind::Task;
        let shown = self.shown.as_ref()?;
        let h = (self.clock.hour.floor().max(0.0) as u8).min(23);
        let day = shown.day.people.as_ref()?;
        let p = day.at(h).find(|s| s.id == id).copied()?;
        let called = p
            .heard
            .and_then(|i| day.asks.get(i as usize).copied().flatten());
        let doing = match p.task {
            Task::Sleep => "asleep",
            Task::Rest => "resting",
            Task::Eat => "eating",
            Task::Drink => "drinking",
            Task::Pick => "picking berries",
            Task::Fish => "fishing",
            Task::Gather => "gathering wood",
            Task::Fire => "tending the fire",
            Task::Build => "building",
            Task::Drop => "laying things down",
            Task::Take => "taking food",
            Task::Farm => "working the field",
            Task::Answer => "doing what you asked",
        };
        let mut feel = Vec::new();
        if p.cold {
            feel.push("cold");
        }
        if p.condition < 90 {
            feel.push("hungry");
        }
        let mut how = if feel.is_empty() {
            doing.to_string()
        } else {
            format!("{doing}, {}", feel.join(" and "))
        };
        if let Some(a) = called {
            how = format!("{how} · called to {}", a.kind.words());
        }
        let name = self.band.as_ref().and_then(|b| b.game.name(id));
        Some(match name {
            Some(n) => format!("{n}: {how}"),
            None => how,
        })
    }

    /// Take in what the band has lived up to the clock and give the day shown its people.
    /// With `wait`, wait for the band to live that far (for stills).
    fn follow_band(&mut self, wait: bool) {
        let Some(b) = &mut self.band else { return };
        let Some(shown) = &mut self.shown else { return };
        let d = self.clock.day.saturating_sub(self.start);
        if shown.index == self.start + d && !b.worlds.iter().any(|(i, _)| *i == d) {
            b.worlds.push_back((d, shown.day.clone()));
            while b.worlds.len() > 2 {
                b.worlds.pop_front();
            }
        }
        let worlds = &b.worlds;
        let world = |i: u32| worlds.iter().find(|(k, _)| *k == i).map(|(_, w)| w.clone());
        let t = Instant::now();
        loop {
            b.game.advance(d, self.clock.hour, world);
            if !wait || b.game.caught_up(d, self.clock.hour) || t.elapsed() > BAND_WAIT {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if shown.index != self.start + d {
            return;
        }
        let people = b.game.people(d);
        let same = match (&people, &shown.day.people) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            shown.day.people = people;
            // The mesh is made again for the people now on the land.
            shown.people = None;
        }
    }

    /// Open the renderer (into `window`, or off screen when null) and show the first day.
    ///
    /// # Safety
    /// `window`, when not null, must be a live CAMetalLayer that outlives the returned scene.
    pub unsafe fn open(
        &mut self,
        shot: &Shot,
        window: *mut std::ffi::c_void,
    ) -> Result<iso::Scene, String> {
        let mut engine = unsafe { iso::new_engine(shot, window) }?;
        self.follow = shot.follow;
        let first = self.rx.recv().map_err(|_| "the world stopped")??;
        self.apply(&mut engine, first)?;
        // With a band, look for it on the land before choosing where to look.
        self.follow_band(self.follow);
        let busiest = iso::busiest(&self.spots(self.clock.hour)?);
        let camera = iso::camera_at(self.centre, self.span, shot, busiest);
        let camera = engine.snap(&camera);
        let mut s = iso::Scene {
            engine,
            ground: self.ground,
            frame: we_iso::Frame {
                camera,
                time: 0.0,
                sun_elevation: 0.0,
                sun_azimuth: 0.0,
                opening: None,
            },
        };
        self.place(&mut s, None)?;
        Ok(s)
    }

    /// Keep the opening view no farther out than `farthest` metres top to bottom. A view that
    /// was farther out showed the whole land; held in close, it looks at the busiest group (the
    /// band, or else the animals) rather than at the middle of the land.
    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    pub fn hold_within(&mut self, s: &mut iso::Scene, farthest: f32) -> Result<(), String> {
        let c = &mut s.frame.camera;
        if c.view_height <= farthest {
            return Ok(());
        }
        c.view_height = farthest;
        if let Some(b) = iso::busiest(&self.spots(self.clock.hour)?) {
            c.target = b;
        }
        s.frame.camera = s.engine.snap(&s.frame.camera);
        Ok(())
    }

    /// The clock as the panel shows it: days since the landing (the first day shown is day 1),
    /// the day of the year, the hour, the speed and whether time is stopped.
    pub fn panel_clock(&self) -> crate::panel::Clock {
        let of_year = self
            .shown
            .as_ref()
            .map_or(0, |s| s.day.day + self.clock.day.saturating_sub(s.index));
        crate::panel::Clock {
            day: 1 + self.clock.day.saturating_sub(self.start),
            day_of_year: of_year % we_world::weather::DAYS_PER_YEAR,
            hour: self.clock.hour,
            speed: self.clock.speed as f32,
            paused: self.clock.paused,
        }
    }

    /// Index of the day on screen.
    pub fn day_shown(&self) -> Option<u32> {
        self.shown.as_ref().map(|s| s.index)
    }

    /// The day on screen.
    #[allow(dead_code)]
    pub fn day(&self) -> Option<&Day> {
        self.shown.as_ref().map(|s| &s.day)
    }

    /// Take in the days made ready since the last call and hand their new models to the
    /// renderer, one a call, which prepares them in the background. A day whose world is made anew takes
    /// its models when it is shown, and the days after it wait for it.
    fn pump(&mut self, engine: &mut Engine) -> Result<(), String> {
        loop {
            match self.rx.try_recv() {
                Ok(p) => self.queue.push_back(Waiting {
                    p: p?,
                    given: false,
                    ready: false,
                }),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return Err("the world stopped".into()),
            }
        }
        // One model a call: handing one over copies its mesh and pictures, a few milliseconds.
        for w in self.queue.iter_mut() {
            if w.p.soils.is_some() {
                break;
            }
            if !w.given {
                let t = Instant::now();
                if let Some((k, m)) = w.p.models.pop() {
                    self.species.insert(k, k.add(engine, &m)?);
                }
                w.p.costs.add += ms(t);
                w.given = w.p.models.is_empty();
                break;
            }
        }
        Ok(())
    }

    /// Whether the next day in line can be shown without waiting.
    fn next_ready(&mut self, engine: &mut Engine) -> Result<bool, String> {
        let Some(w) = self.queue.front_mut() else {
            return Ok(false);
        };
        if !w.ready {
            w.ready = if w.p.soils.is_some() {
                // Shown at once; the renderer then waits for its models.
                true
            } else if !w.given {
                false
            } else {
                let mut all = true;
                for k in Model::all(&w.p.view) {
                    match self.species.get(&k) {
                        Some(&s) if engine.species_ready(s).map_err(|e| e.to_string())? => {}
                        _ => {
                            all = false;
                            break;
                        }
                    }
                }
                all
            };
        }
        Ok(w.ready)
    }

    /// Put this day on screen: its soils (and every model again) if they changed, its plants
    /// and land, and its animals.
    fn apply(&mut self, engine: &mut Engine, p: Prepared) -> Result<(), String> {
        let err = |e: we_iso::Error| e.to_string();
        let Prepared {
            index,
            day,
            mut view,
            soils,
            models,
            changed,
            figures,
            mut costs,
        } = p;
        let new_world = soils.is_some();
        if let Some(soils) = soils {
            engine.world(&soils, &Water::default()).map_err(err)?;
            self.species.clear();
            let t = Instant::now();
            for (k, m) in models {
                self.species.insert(k, k.add(engine, &m)?);
            }
            costs.add = ms(t);
            let t = Instant::now();
            for &s in self.species.values() {
                while !engine.species_ready(s).map_err(err)? {
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
            costs.wait = ms(t);
        }
        let t = Instant::now();
        let (looks, turfs) = iso::numbers(&view, |k| self.species.get(&k).copied());
        view.plant(&looks, &turfs);
        costs.plant = ms(t);
        let t = Instant::now();
        // Chunks the renderer already holds stay as they are.
        let chunks = match &changed {
            None => view.chunks,
            Some(list) => view
                .chunks
                .into_iter()
                .enumerate()
                .filter(|(k, _)| list.binary_search(k).is_ok())
                .map(|(_, c)| c)
                .collect(),
        };
        if !chunks.is_empty() {
            engine
                .show(view.origin.0, view.origin.1, &chunks)
                .map_err(err)?;
        }
        costs.show = ms(t);
        eprintln!(
            "day {index} (year day {}) on screen{}: view {:.0} ms, soils {:.0} ms, {} models grown in {:.0} ms, animals {:.0} ms; on the main thread: models in {:.0} ms, waited {:.0} ms, plants numbered in {:.0} ms, {} chunks in {:.0} ms",
            day.day,
            if new_world { ", world made anew" } else { "" },
            costs.view,
            costs.soils,
            costs.models,
            costs.grow,
            costs.figures,
            costs.add,
            costs.wait,
            costs.plant,
            chunks.len(),
            costs.show,
        );
        self.centre = view.centre;
        self.span = view.span;
        self.ground = view.ground;
        // Their mesh, with the people's, goes to the renderer when the day is first placed.
        self.shown = Some(Shown {
            index,
            day,
            figures,
            people: None,
        });
        Ok(())
    }

    /// Show the next day in line.
    fn swap(&mut self, engine: &mut Engine) -> Result<(), String> {
        let w = self.queue.pop_front().ok_or("no day ready to show")?;
        if w.p.soils.is_none() && !w.given {
            return Err("a day was shown before its models were given".into());
        }
        self.apply(engine, w.p)
    }

    /// Where the sun truly stands at the clock's hour.
    fn true_sun(&self) -> Option<(f32, f32)> {
        let shown = self.shown.as_ref()?;
        let of_year = shown.day.day + self.clock.day.saturating_sub(shown.index);
        Some(look::sun(
            self.scene.latitude as f64,
            of_year,
            self.clock.hour,
        ))
    }

    /// How much quicker than its speed the clock runs now: in the dark of the night, quicker.
    fn hurry(&self) -> f64 {
        match self.true_sun() {
            Some((elevation, _)) if elevation < DARK => NIGHT_HURRY,
            _ => 1.0,
        }
    }

    /// The sun the light heads for: the clock's, or when days go by too fast to follow, the
    /// afternoon's.
    fn sun_wanted(&self) -> Option<(f32, f32)> {
        let shown = self.shown.as_ref()?;
        if self.clock.day_seconds(1.0) < STEADY_BELOW {
            let of_year = shown.day.day + self.clock.day.saturating_sub(shown.index);
            Some(look::sun(self.scene.latitude as f64, of_year, STEADY_HOUR))
        } else {
            self.true_sun()
        }
    }

    /// The people and camp of the day shown at this hour, in window metres.
    fn folk(&self, hour: f64) -> Result<Folk, String> {
        let shown = self.shown.as_ref().ok_or("no day shown")?;
        let frame = shown.figures.frame();
        Ok(people_figures::folk_at(
            &self.scene,
            &shown.day,
            frame,
            hour,
            &self.ground,
        ))
    }

    /// Where to look for the busiest group at this hour: the people, or else the animals.
    fn spots(&self, hour: f64) -> Result<Vec<[f32; 3]>, String> {
        let shown = self.shown.as_ref().ok_or("no day shown")?;
        let animals = shown.figures.at(&self.scene, &shown.day, hour);
        Ok(iso::spots(&self.folk(hour)?.people, &animals))
    }

    /// The light's sun; the animals, the people and their camp where they are at the clock's
    /// hour, and the camp's fires. `seconds` is the real time since the last frame: the light
    /// moves towards the sun it wants by no more than [`LIGHT_RATE`] a second; with none it
    /// goes straight there. The mesh goes to the renderer again only when the day or the hour
    /// turns (with people on the land); between, only the pieces move.
    fn place(&mut self, s: &mut iso::Scene, seconds: Option<f64>) -> Result<(), String> {
        let want = self.sun_wanted().ok_or("no day shown")?;
        let light = match (self.light, seconds) {
            (Some(now), Some(dt)) => calm(now, want, LIGHT_RATE * dt as f32),
            _ => want,
        };
        self.light = Some(light);
        self.follow_band(false);
        let hour = self.clock.hour;
        let h = (hour.floor().max(0.0) as u8).min(23);
        let folk = self.folk(hour)?;
        self.seen = folk
            .people
            .iter()
            .map(|p| Seen {
                id: p.id,
                feet: [p.x as f64, p.y as f64, p.z as f64],
                height: p.stature as f64,
            })
            .collect();
        let shown = self.shown.as_mut().ok_or("no day shown")?;
        s.frame.sun_elevation = light.0;
        s.frame.sun_azimuth = light.1;
        s.ground = self.ground;
        let err = |e: we_iso::Error| e.to_string();
        let t = Instant::now();
        // With nobody on the land before or now, the animals' mesh stands as it is.
        let nobody = |p: &Parts| p.is_empty() && folk.people.is_empty() && folk.camp.is_empty();
        let fresh = match &shown.people {
            None => true,
            Some((at, parts)) => *at != h && !nobody(parts),
        };
        if fresh {
            // Every moment of the hour, so the strides and tasks of the whole hour are there.
            let moments: Vec<Folk> = (0..=MOMENTS)
                .map(|k| h as f64 + k as f64 / MOMENTS as f64)
                .map(|at| {
                    people_figures::folk_at(
                        &self.scene,
                        &shown.day,
                        shown.figures.frame(),
                        at.min(24.0 - 1e-6),
                        &self.ground,
                    )
                })
                .chain([folk.clone()])
                .collect();
            let parts = Parts::new(shown.figures.parts(), &moments);
            let mut mesh = shown.figures.mesh.clone();
            parts.add_mesh(&mut mesh);
            s.engine.set_figures(Some(mesh)).map_err(err)?;
            shown.people = Some((h, parts));
            self.people_ms.0 += ms(t);
            self.people_ms.1 += 1;
        }
        let t = Instant::now();
        let placed = shown.figures.at(&self.scene, &shown.day, hour);
        if self.follow {
            s.frame.opening = iso::busiest(&iso::spots(&folk.people, &placed)).map(|c| Opening {
                feet: [c[0] as f32, c[1] as f32, c[2] as f32],
                radius: 9.0,
            });
        }
        let mut pieces = shown.figures.pieces(&placed);
        if let Some((_, parts)) = &shown.people {
            pieces.extend(parts.pieces(&folk));
        }
        s.engine.move_figures(pieces).map_err(err)?;
        s.engine.set_lights(folk.fires, folk.lamps);
        self.figure_ms.0 += ms(t);
        self.figure_ms.1 += 1;
        Ok(())
    }

    /// Move the clock on by `seconds` of real time and bring the picture up to it. Never waits:
    /// a day not yet ready holds the clock at the end of the day before. True if anything moved.
    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    pub fn update(&mut self, s: &mut iso::Scene, seconds: f64) -> Result<bool, String> {
        self.pump(&mut s.engine)?;
        let shown = self.day_shown().ok_or("no day shown")?;
        let last = if self.next_ready(&mut s.engine)? {
            shown + 1
        } else {
            shown
        };
        let hurry = self.hurry();
        let ticked = self.clock.advance(seconds, hurry, last);
        while self.clock.day > self.day_shown().unwrap_or(u32::MAX) {
            self.swap(&mut s.engine)?;
        }
        // The light may still be on its way when the clock stands.
        let settled = self.light == self.sun_wanted();
        if !ticked && settled {
            return Ok(false);
        }
        self.place(s, Some(seconds))?;
        Ok(true)
    }

    /// Bring the picture to this many hours since day 0, waiting for days that are not ready
    /// yet. For stills; the window uses [`Live::update`].
    pub fn seek(&mut self, s: &mut iso::Scene, hours: f64) -> Result<(), String> {
        let shown = self.day_shown().ok_or("no day shown")?;
        let hours = hours.max(shown as f64 * 24.0);
        let want = (hours / 24.0).floor() as u32;
        while self.day_shown().unwrap_or(0) < want {
            self.pump(&mut s.engine)?;
            if self.next_ready(&mut s.engine)? {
                self.swap(&mut s.engine)?;
            } else {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        self.clock.set_hours(hours);
        self.follow_band(true);
        self.place(s, None)
    }
}

/// Move the light's sun from `now` towards `want` by at most `step` radians in each of its
/// elevation and azimuth, the azimuth the short way round.
fn calm(now: (f32, f32), want: (f32, f32), step: f32) -> (f32, f32) {
    use std::f32::consts::{PI, TAU};
    // Close enough is there, exactly, so the light settles.
    let toward = |a: f32, d: f32, to: f32| {
        if d.abs() <= step {
            to
        } else {
            a + d.signum() * step
        }
    };
    let turn = (want.1 - now.1 + PI).rem_euclid(TAU) - PI;
    let az = toward(now.1, turn, want.1);
    let az = if az == want.1 {
        az
    } else {
        (az + PI).rem_euclid(TAU) - PI
    };
    (toward(now.0, want.0 - now.0, want.0), az)
}

/// A sequence of stills across time, as the window would show it running: for each still the
/// clock runs `shot.frames` frames at 60 a second and `speed` up to its time, and the last frame
/// is kept. `save` gets the still's number, the running world and its view, what the panel
/// shows and the picture.
/// With `band`, the settlers live on the land, and each ask in `asks` (run day, hour, what) is
/// given at their camp once the clock reaches it.
#[allow(clippy::too_many_arguments)]
pub fn clip(
    spec: WorldSpec,
    fill: Option<Fill>,
    band: Option<we_play::Config>,
    mut asks: Vec<(u32, f64, we_scene::people::AskKind)>,
    shot: &Shot,
    every: f64,
    hours: f64,
    speed: u32,
    mut save: impl FnMut(
        u32,
        &Live,
        &iso::Scene,
        crate::panel::PanelState,
        &mut [u8],
    ) -> Result<(), String>,
) -> Result<(), String> {
    let mut live = Live::start(spec, shot.hour, None, fill)?;
    if let Some(c) = band {
        live.with_band(c)?;
    }
    asks.sort_by(|a, b| {
        (a.0, a.1)
            .partial_cmp(&(b.0, b.1))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut asks: VecDeque<_> = asks.into();
    // SAFETY: off screen, no window.
    let mut s = unsafe { live.open(shot, std::ptr::null_mut()) }?;
    let start = live.clock.hours();
    let per_frame = speed.max(1) as f64 * 24.0 / SECONDS_PER_DAY / 60.0;
    let stills = (hours / every.max(1e-3)).floor() as u32 + 1;
    let frames = shot.frames.max(1);
    let mut gpu = Vec::new();
    let t = Instant::now();
    for k in 0..stills {
        let at = start + k as f64 * every;
        for f in 0..frames {
            let h = at - (frames - 1 - f) as f64 * per_frame;
            live.seek(&mut s, h)?;
            let now = (live.clock.day - live.start, live.clock.hour);
            while asks.front().is_some_and(|a| (a.0, a.1) <= now) {
                let (_, _, kind) = asks.pop_front().expect("an ask");
                if let Some((x_dm, y_dm)) = live.camp() {
                    live.ask(Some(AskSpot { kind, x_dm, y_dm }));
                }
            }
            // Water moves with real time.
            s.frame.time = (h - start) * SECONDS_PER_DAY / 24.0 / speed.max(1) as f64;
            s.engine.render(&s.frame).map_err(|e| e.to_string())?;
            gpu.push(s.engine.stats().gpu_ms);
        }
        let mut rgba = s
            .engine
            .pixels(shot.width, shot.height)
            .map_err(|e| e.to_string())?;
        let mut state = crate::panel::PanelState {
            clock: live.panel_clock(),
            ..Default::default()
        };
        if let Some((lines, standing)) = live.band_panel() {
            state.chronicle = lines.to_vec();
            state.standing = standing.iter().rev().flatten().next().map(|a| a.kind);
        }
        save(k, &live, &s, state, &mut rgba)?;
    }
    gpu.sort_by(f32::total_cmp);
    eprintln!(
        "{} frames in {:.1} s; gpu median {:.1} ms, worst {:.1} ms; figures set down in {:.2} ms a frame; people's mesh made {} times, {:.1} ms each",
        gpu.len(),
        t.elapsed().as_secs_f32(),
        gpu[gpu.len() / 2],
        gpu[gpu.len() - 1],
        live.figure_ms.0 / live.figure_ms.1.max(1) as f64,
        live.people_ms.1,
        live.people_ms.0 / live.people_ms.1.max(1) as f64,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_takes_four_minutes_at_speed_one() {
        let mut c = Clock::new(140, 6.0);
        assert!(c.advance(SECONDS_PER_DAY / 4.0, 1.0, 200));
        assert_eq!(c.day, 140);
        assert!((c.hour - 12.0).abs() < 1e-9);
        c.key("2");
        assert_eq!(c.speed, 4);
        c.advance(SECONDS_PER_DAY / 4.0, 1.0, 200);
        assert_eq!(c.day, 141);
        assert!((c.hour - 12.0).abs() < 1e-9);
        c.key("3");
        c.advance(SECONDS_PER_DAY, 1.0, 200);
        assert_eq!((c.day, c.hour.round() as u32), (157, 12));
    }

    #[test]
    fn space_stops_the_clock_and_starts_it_again() {
        let mut c = Clock::new(3, 10.0);
        assert!(c.key(" "));
        assert!(c.paused);
        assert!(!c.advance(5.0, 1.0, 10));
        assert_eq!(
            c,
            Clock {
                paused: true,
                ..Clock::new(3, 10.0)
            }
        );
        c.key(" ");
        assert!(c.advance(1.0, 1.0, 10));
        assert!(!c.key("x"));
    }

    #[test]
    fn the_clock_waits_at_the_end_of_the_last_day_ready() {
        let mut c = Clock::new(5, 20.0);
        c.key("3");
        assert!(c.advance(30.0, 1.0, 5));
        assert_eq!(c.day, 5);
        assert!(c.hour > 23.99 && c.hour < 24.0);
        // Nothing more to move until the next day is ready.
        assert!(!c.advance(1.0, 1.0, 5));
        assert!(c.advance(0.01, 1.0, 6));
        assert_eq!(c.day, 6);
    }

    #[test]
    fn the_night_hurries_and_fast_time_runs_the_days_by() {
        let mut c = Clock::new(10, 0.0);
        c.advance(SECONDS_PER_DAY / 24.0, NIGHT_HURRY, 20);
        assert!(
            (c.hour - NIGHT_HURRY).abs() < 1e-9,
            "four night hours in one day hour"
        );
        assert!(
            c.day_seconds(1.0) >= STEADY_BELOW,
            "the light follows the hours at speed 1"
        );
        c.key("3");
        assert!(
            c.day_seconds(1.0) < STEADY_BELOW,
            "and holds still at the top speed"
        );
    }

    #[test]
    fn the_light_never_jumps() {
        use std::f32::consts::PI;
        let step = LIGHT_RATE / 60.0;
        // From deep night to noon, frame by frame.
        let mut now = (-0.5, -2.5);
        let want = (0.6, 3.0);
        let mut frames = 0;
        while now != want {
            let next = calm(now, want, step);
            assert!((next.0 - now.0).abs() <= step + 1e-6);
            let turn = ((next.1 - now.1 + PI).rem_euclid(2.0 * PI) - PI).abs();
            assert!(turn <= step + 1e-6, "the short way round, {turn}");
            now = next;
            frames += 1;
            assert!(frames < 100_000);
        }
        // Over a minute of frames for that swing: a slow dawn, not a flash.
        assert!(frames as f32 / 60.0 > 30.0, "{frames}");
    }

    fn spec(days: u32) -> WorldSpec {
        WorldSpec {
            sandbox: true,
            days,
            ..Default::default()
        }
    }

    #[test]
    fn the_running_world_hands_out_the_same_days_as_growing_it() {
        let (first_tx, first_rx) = sync_channel(1);
        let (days_tx, days_rx) = sync_channel(AHEAD);
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = asked.clone();
        let people: People = Box::new(move |i, _sim| {
            seen.lock().unwrap().push(i);
            None
        });
        std::thread::spawn(move || run_sim(spec(6), Some(people), None, first_tx, days_tx));
        let (_, hash) = first_rx.recv().unwrap();
        let days: Vec<(u32, Day)> = days_rx.iter().take(3).collect();
        // The first day out is the one `grow` would draw, with every animal hour in it.
        let grown = crate::world::grow(spec(6));
        assert_eq!(hash, grown.hash);
        assert_eq!(days[0].0, 6);
        assert_eq!(days[0].1.day, grown.day.day);
        assert_eq!(days[0].1.animals, grown.day.animals);
        assert_eq!(days[1].0, 7);
        let seventh = crate::world::grow(spec(7)).day;
        assert_eq!(days[1].1.day, seventh.day);
        assert_eq!(days[1].1.animals, seventh.animals);
        assert_eq!(days[1].1.plants, seventh.plants);
        assert_eq!(days[2].0, 8);
        // Asked once per day, in order. The sim runs no more than a few days ahead of what
        // was taken.
        std::thread::sleep(Duration::from_millis(500));
        let asked = asked.lock().unwrap().clone();
        assert_eq!(asked[..3], [6, 7, 8]);
        assert!(asked.len() <= 3 + AHEAD + 1, "ran ahead to {asked:?}");
    }

    #[test]
    fn animals_walk_from_one_hour_to_the_next() {
        let (scene, mut g) = Growing::new(spec(10));
        g.skip_to(10);
        let (_, day) = g.next_day();
        let (_, next) = g.next_day();
        assert!(!day.animals.is_empty());
        let ground = look::build(&scene, &day, 1).ground;
        let f = DayFigures::new(&scene, &day, Some(&next), ground);
        let mut moved = 0;
        for h in 0..24u8 {
            let at = f.at_sim(&scene, &day, h as f64);
            let recorded = figures::place(&scene, &day, h);
            assert_eq!(at.len(), recorded.len());
            for (a, r) in at.iter().zip(&recorded) {
                assert_eq!(
                    (a.id, a.x, a.y, a.z),
                    (r.id, r.x, r.y, r.z),
                    "on the hour, as recorded"
                );
            }
            let half = f.at_sim(&scene, &day, h as f64 + 0.5);
            let later = if h < 23 {
                figures::place(&scene, &day, h + 1)
            } else {
                figures::place(&scene, &next, 0)
            };
            for (a, m) in at.iter().zip(&half) {
                assert_eq!(a.id, m.id);
                if let Some(b) = later.iter().find(|b| b.id == a.id) {
                    // Half an hour in, a short way is walked to its end; a long one at least
                    // half, never past its end.
                    let way = (b.x - a.x).hypot(b.z - a.z);
                    let gone = (m.x - a.x).hypot(m.z - a.z);
                    if way <= PACE / 2.0 {
                        assert!((gone - way).abs() < 1e-3, "{gone} of {way}");
                    } else {
                        assert!(gone >= way / 2.0 - 1e-3 && gone <= way + 1e-3);
                    }
                    if way > 1.0 {
                        moved += 1;
                    }
                }
                assert!(m.y.is_finite());
            }
            assert_eq!(f.pieces(&half).len(), half.len());
            // Drawn in the window, only on the land shown.
            for p in f.at(&scene, &day, h as f64 + 0.5) {
                let (a, b) = ground.shown;
                let (x, z) = (p.x as f64 - ground.shift, p.z as f64 - ground.shift);
                assert!(x >= a && x <= b && z >= a && z <= b);
            }
        }
        assert!(moved > 0, "some animal walks somewhere in a day");
    }

    #[test]
    fn only_chunks_that_changed_go_to_the_renderer_again() {
        let g = crate::world::grow(spec(10));
        let view = look::build(&g.scene, &g.day, g.hash);
        let mut given = Given::default();
        let n = view.chunks.len();
        assert_eq!(given.changed(&view).len(), n, "everything at first");
        given.land = view
            .chunks
            .iter()
            .zip(&view.placed)
            .map(|(c, p)| (c.heights.clone(), c.soil.clone(), p.clone()))
            .collect();
        assert!(given.changed(&view).is_empty(), "the same day again");
        // One chunk in the middle loses a plant: it and the eight around it, which hold its
        // plants too.
        let side = (n as f64).sqrt() as usize;
        let k = (side / 2) * side + side / 2;
        let mut other = look::build(&g.scene, &g.day, g.hash);
        let at = (0..n)
            .min_by_key(|&j| (j as i64 - k as i64).abs() + 1000 * other.placed[j].is_empty() as i64)
            .unwrap();
        other.placed[at].pop();
        let changed = given.changed(&other);
        assert!(changed.contains(&at));
        assert!(changed.len() <= 9 && changed.len() >= 4, "{changed:?}");
        // Water rising in one chunk changes that chunk alone.
        let mut wet = look::build(&g.scene, &g.day, g.hash);
        wet.chunks[0].heights[1] += 0.1;
        assert_eq!(given.changed(&wet), vec![0]);
    }
}
