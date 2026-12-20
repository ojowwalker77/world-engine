//! The settlers' game session: a band lands on the sandbox lake shore and lives there hour by
//! hour, run by their brains, while the player watches and may ask them for one thing at a spot.
//!
//! The band lives in the settlers' arena ([`we_train::settlers`]): the same valley, rules and
//! bodies the brains were trained in. A [`Recorder`] watches the run and turns each hour into a
//! [`Hour`] record (where everyone stood, the camp, what happened), which views gather into the
//! day records of [`we_scene::people`].
//!
//! Two ways to run it:
//! - [`run`] lives a stretch of days straight through, with asks given up front at set hours.
//!   Stills, tests and replays use it.
//! - [`Session`] lives it on its own thread, a couple of hours ahead of what the player sees,
//!   and takes asks while it runs. Each ask lands at the start of a step and is recorded in the
//!   hour it landed ([`PeopleWhat::Asked`]), so a session replays exactly through [`run`].
//!
//! The arena's valley is grown from the same seed and the same land as the world a view draws:
//! the arena's year is the world's second year (day 0 of the arena's year is the world's day
//! [`YEAR_DAYS`]). The band does not change the world the view draws yet: the berries they pick
//! and the wood they gather are counted in the arena only.

use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread::JoinHandle;

use we_scene::people::{
    ASKS_MAX, AskKind, AskSpot, CampSpot, PeopleDay, PeopleEvent, PeopleWhat, PersonSpot, Standing,
    give,
};
use we_train::settlers::{
    self, Ask, AskSet, Asks, Did, Driver, Setup, Step, Valley, Watch, YEAR_DAYS,
};
use we_world::life::animals::Sex;
use we_world::life::people::LifeEvent;
use we_world::life::people::mind::{TASK_LIST, TASKS, Task};

/// Hours the session may live ahead of what the player has seen.
pub const HOURS_AHEAD: usize = 2;

/// How a game is set up.
#[derive(Clone, Debug)]
pub struct Config {
    /// The world's seed (the same seed grows the land the view draws).
    pub seed: u64,
    /// Years the plants grow before the world begins (the view's world must use the same).
    pub plant_years: u32,
    /// People in the band.
    pub people: usize,
    /// Day of the year they land (140 = 20 May).
    pub landing_day: u32,
    /// Days to live.
    pub days: u32,
    /// The brain every person starts with (see [`we_world::life::people::mind::from_file`]).
    pub brain: Vec<f32>,
}

impl Config {
    pub fn new(seed: u64, brain: Vec<f32>) -> Self {
        Config {
            seed,
            plant_years: 60,
            people: 11,
            landing_day: 140,
            days: YEAR_DAYS,
            brain,
        }
    }

    fn setup(&self) -> Setup {
        Setup {
            people: self.people,
            landing_day: self.landing_day,
            days: self.days,
            asks: Asks::Watched,
            ..Setup::default()
        }
    }

    /// The world day (counted from the day the view's world begins) of day `d` of the run.
    pub fn world_day(&self, d: u32) -> u32 {
        YEAR_DAYS + (self.landing_day + d) % YEAR_DAYS
    }
}

/// One hour of the band's life.
#[derive(Clone, Debug, PartialEq)]
pub struct Hour {
    /// Day of the run (0 = the landing day), and of the year.
    pub d: u32,
    pub day_of_year: u32,
    pub hour: u8,
    /// Everyone alive at the start of the hour.
    pub spots: Vec<PersonSpot>,
    /// The camp's cells that hold anything, as they stand at the end of the hour.
    pub camp: Vec<CampSpot>,
    /// The asks standing at the end of the hour.
    pub asks: Standing,
    pub events: Vec<PeopleEvent>,
    /// Alive at the end of the hour.
    pub alive: u32,
}

/// Gathers hours into days, in order.
#[derive(Default)]
pub struct Days {
    pub done: Vec<PeopleDay>,
    pub today: Option<(u32, PeopleDay)>,
}

impl Days {
    /// Add an hour; a new day closes the one before.
    pub fn push(&mut self, h: Hour) {
        if let Some((d, _)) = &self.today
            && *d != h.d
        {
            let (_, day) = self.today.take().unwrap();
            self.done.push(day);
        }
        let (_, day) = self
            .today
            .get_or_insert_with(|| (h.d, PeopleDay::default()));
        day.spots.extend(h.spots);
        day.camp = h.camp;
        day.asks = h.asks;
        day.events.extend(h.events);
        day.alive = h.alive;
    }

    /// Every day, the one still open last.
    pub fn all(mut self) -> Vec<PeopleDay> {
        if let Some((_, d)) = self.today.take() {
            self.done.push(d);
        }
        self.done
    }
}

/// An ask the player gave at a set hour of the run (for [`run`] and replays).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Asked {
    pub d: u32,
    pub hour: u8,
    pub ask: Option<AskSpot>,
}

/// Live `config` straight through, with `asks` landing at their hours, and return every day.
pub fn run(config: &Config, valley: &Valley, asks: &[Asked]) -> Vec<PeopleDay> {
    let mut days = Days::default();
    let mut given = asks.to_vec();
    given.sort_by_key(|a| (a.d, a.hour));
    let mut next = 0;
    let mut rec = Recorder::new(valley, |h: Hour| {
        days.push(h);
        true
    });
    rec.asks_from(move |d, hour| {
        let mut out = None;
        while next < given.len() && (given[next].d, given[next].hour as f32) <= (d, hour) {
            out = Some(given[next].ask);
            next += 1;
        }
        out
    });
    settlers::live_watched(
        valley,
        &config.setup(),
        Driver::Brain(&config.brain),
        config.seed,
        &mut rec,
    );
    drop(rec);
    days.all()
}

/// A game running on its own thread.
pub struct Session {
    hours: Receiver<Hour>,
    asks: mpsc::Sender<Option<AskSpot>>,
    thread: Option<JoinHandle<()>>,
}

impl Session {
    /// Grow the valley and start the band living. The valley takes a few seconds to grow; the
    /// first hour arrives once it has.
    pub fn start(config: Config) -> Session {
        let (hour_tx, hours) = mpsc::sync_channel::<Hour>(HOURS_AHEAD);
        let (asks, ask_rx) = mpsc::channel::<Option<AskSpot>>();
        let thread = std::thread::Builder::new()
            .name("settlers".into())
            .spawn(move || {
                let valley = Valley::grow(config.seed, config.plant_years);
                live_on(&config, &valley, hour_tx, ask_rx);
            })
            .expect("start the settlers' thread");
        Session {
            hours,
            asks,
            thread: Some(thread),
        }
    }

    /// The next hour lived, if it is ready.
    pub fn next_hour(&self) -> Option<Hour> {
        self.hours.try_recv().ok()
    }

    /// Ask the band for something at a spot (see [`we_scene::people::give`]: two asks can
    /// stand at once), or call everyone back (`None`). It lands at the start of the next step
    /// the band lives.
    pub fn ask(&self, ask: Option<AskSpot>) {
        let _ = self.asks.send(ask);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Closing the hours channel stops the thread at its next hour.
        let (_, dead) = mpsc::sync_channel(0);
        self.hours = dead;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn live_on(
    config: &Config,
    valley: &Valley,
    hours: SyncSender<Hour>,
    asks: Receiver<Option<AskSpot>>,
) {
    let mut rec = Recorder::new(valley, |h: Hour| hours.send(h).is_ok());
    rec.asks_from(move |_, _| {
        let mut out = None;
        while let Ok(a) = asks.try_recv() {
            out = Some(a);
        }
        out
    });
    settlers::live_watched(
        valley,
        &config.setup(),
        Driver::Brain(&config.brain),
        config.seed,
        &mut rec,
    );
}

/// Where a recorder's asks come from (see [`Recorder::asks_from`]).
type AskSource<'v> = Box<dyn FnMut(u32, f32) -> Option<Option<AskSpot>> + 'v>;

/// Watches a run and records it hour by hour.
pub struct Recorder<'v, F: FnMut(Hour) -> bool> {
    valley: &'v Valley,
    /// Takes each hour; `false` ends the run.
    sink: F,
    stopped: bool,
    /// Where new asks come from: `Some(new)` when the player changed the ask.
    asks: Option<AskSource<'v>>,
    /// The asks standing, oldest first.
    standing: Standing,
    /// The hour being gathered.
    hour: Option<Gather>,
    /// Morning events waiting for the first hour of their day.
    morning: Vec<PeopleEvent>,
    /// Who was dead, who felt hungry or cold today.
    dead: Vec<bool>,
    hungry_day: Vec<Option<u32>>,
    cold_day: Vec<Option<u32>>,
    /// The camp as it stood after the last step.
    fires: usize,
    roofs: usize,
    sown: f32,
    reaped: f32,
    /// A store worth telling stands; the first one has been told.
    store_full: bool,
    store_told: bool,
    landed: bool,
    sowed_year: Option<u32>,
    reaped_year: Option<u32>,
}

struct Gather {
    d: u32,
    day_of_year: u32,
    hour: u8,
    /// Per person: where the hour began, tasks done (with hours), walked, ran.
    people: Vec<Option<PersonHour>>,
    events: Vec<PeopleEvent>,
}

#[derive(Clone)]
struct PersonHour {
    from: usize,
    to: usize,
    task_h: [f32; TASKS],
    walked: bool,
    ran: bool,
    lying: bool,
    cold: bool,
    /// The ask they were called to, last step of the hour.
    heard: Option<u8>,
}

/// Food in store, kcal, that counts as a store laid in (a few days for the band).
const STORE_TOLD_KCAL: f32 = 30_000.0;
/// How cold a person must feel to count as too cold (shivering hard).
const COLD_FEEL: f32 = 0.6;
/// How hungry, with no food carried, to count as going hungry.
const HUNGRY_FEEL: f32 = 0.7;

impl<'v, F: FnMut(Hour) -> bool> Recorder<'v, F> {
    pub fn new(valley: &'v Valley, sink: F) -> Self {
        Recorder {
            valley,
            sink,
            stopped: false,
            asks: None,
            standing: [None; ASKS_MAX],
            hour: None,
            morning: Vec::new(),
            dead: Vec::new(),
            hungry_day: Vec::new(),
            cold_day: Vec::new(),
            fires: 0,
            roofs: 0,
            sown: 0.0,
            reaped: 0.0,
            store_full: false,
            store_told: false,
            landed: false,
            sowed_year: None,
            reaped_year: None,
        }
    }

    /// Take asks from `f`, called before every step with the day of the run and the hour:
    /// `Some(Some(ask))` gives an ask (see [`we_scene::people::give`]), `Some(None)` calls
    /// everyone back.
    pub fn asks_from(&mut self, f: impl FnMut(u32, f32) -> Option<Option<AskSpot>> + 'v) {
        self.asks = Some(Box::new(f));
    }

    fn dm(&self, cell: usize) -> (u16, u16) {
        let n = self.valley.n;
        let m = self.valley.cell_m;
        let x = ((cell % n) as f32 + 0.5) * m * 10.0;
        let y = ((cell / n) as f32 + 0.5) * m * 10.0;
        (x as u16, y as u16)
    }

    fn cell_of(&self, x_dm: u16, y_dm: u16) -> usize {
        let n = self.valley.n;
        let m = self.valley.cell_m * 10.0;
        let x = ((x_dm as f32 / m) as usize).min(n - 1);
        let y = ((y_dm as f32 / m) as usize).min(n - 1);
        y * n + x
    }

    /// Where a person stands within a cell, so a band on one cell does not stand in one spot:
    /// an offset of up to a third of a cell, fixed per person.
    fn place(&self, cell: usize, id: usize) -> (u16, u16) {
        let (x, y) = self.dm(cell);
        let span = self.valley.cell_m * 10.0 / 3.0;
        let h = (id as u32).wrapping_mul(2_654_435_761);
        let fx = ((h >> 8) & 0xff) as f32 / 255.0 - 0.5;
        let fy = ((h >> 16) & 0xff) as f32 / 255.0 - 0.5;
        (
            (x as f32 + 2.0 * fx * span).max(0.0) as u16,
            (y as f32 + 2.0 * fy * span).max(0.0) as u16,
        )
    }

    fn close_hour(&mut self, people: &[settlers::Settler], camp: &settlers::Camp) {
        let Some(g) = self.hour.take() else { return };
        let mut spots = Vec::new();
        for (k, ph) in g.people.iter().enumerate() {
            let Some(ph) = ph else { continue };
            let p = &people[k];
            let (x, y) = self.place(ph.from, k);
            let (tx, ty) = self.place(ph.to, k);
            let mut task = 0;
            for t in 0..TASKS {
                if ph.task_h[t] >= ph.task_h[task] {
                    task = t;
                }
            }
            let task = if ph.task_h[task] > 0.0 {
                TASK_LIST[task]
            } else {
                Task::Rest
            };
            spots.push(PersonSpot {
                id: k as u32,
                hour: g.hour,
                x_dm: x,
                y_dm: y,
                to_x_dm: tx,
                to_y_dm: ty,
                task,
                walking: ph.walked,
                running: ph.ran,
                female: matches!(p.body.sex, Sex::Female),
                age: (p.body.age_days / 365).min(255) as u8,
                wood: p.wood_kg >= 1.0,
                food: p.food_kcal >= settlers::MEAL_KCAL,
                condition: (p.body.condition().clamp(0.0, 1.0) * 255.0) as u8,
                cold: ph.cold,
                lying: ph.lying,
                heard: ph.heard,
            });
        }
        let camp_spots = self.camp_spots(camp);
        let alive = people.iter().filter(|p| p.body.dead.is_none()).count() as u32;
        self.stopped |= !(self.sink)(Hour {
            d: g.d,
            day_of_year: g.day_of_year,
            hour: g.hour,
            spots,
            camp: camp_spots,
            asks: self.standing,
            events: g.events,
            alive,
        });
    }

    fn camp_spots(&self, camp: &settlers::Camp) -> Vec<CampSpot> {
        let mut out = Vec::new();
        for i in 0..self.valley.cells() {
            let roof = camp.roof(i);
            if roof <= 0.0
                && !camp.burning[i]
                && camp.pile_kg[i] <= 0.0
                && camp.store[i] <= 0.0
                && camp.sown[i] <= 0.0
            {
                continue;
            }
            let (x, y) = self.dm(i);
            out.push(CampSpot {
                x_dm: x,
                y_dm: y,
                fire_hours: if camp.burning[i] { u32::MAX } else { 0 },
                roof: (roof.clamp(0.0, 1.0) * 255.0) as u8,
                boat: camp.boat[i] > 0.0,
                pile_kg: camp.pile_kg[i].clamp(0.0, 65_535.0) as u16,
                store_kkcal: (camp.store[i] / 1000.0).clamp(0.0, 65_535.0) as u16,
                sown: (camp.sown[i].clamp(0.0, 1.0) * 255.0) as u8,
                crop: 0,
            });
        }
        out
    }

    fn event(&mut self, who: Option<u32>, what: PeopleWhat) {
        if let Some(g) = &mut self.hour {
            g.events.push(PeopleEvent {
                hour: g.hour,
                who,
                what,
            });
        } else {
            self.morning.push(PeopleEvent { hour: 0, who, what });
        }
    }
}

fn ask_of(kind: AskKind) -> Ask {
    match kind {
        AskKind::Wood => Ask::Wood,
        AskKind::Food => Ask::Food,
        AskKind::Build => Ask::Build,
        AskKind::Sow => Ask::Sow,
    }
}

impl<F: FnMut(Hour) -> bool> Watch for Recorder<'_, F> {
    fn asks(&mut self, d: u32, hour: f32) -> AskSet {
        let mut now = self.standing;
        if let Some(f) = self.asks.as_mut()
            && let Some(new) = f(d, hour)
            && {
                give(&mut now, new);
                now != self.standing
            }
        {
            self.standing = now;
            // It belongs to the step about to begin, which may open a new hour.
            let current = self.hour.as_ref().map(|g| (g.d, g.hour));
            if current == Some((d, hour.floor() as u8)) {
                self.event(None, PeopleWhat::Asked(new));
            } else {
                self.morning.push(PeopleEvent {
                    hour: hour.floor() as u8,
                    who: None,
                    what: PeopleWhat::Asked(new),
                });
            }
        }
        self.standing
            .map(|a| a.map(|a| (ask_of(a.kind), self.cell_of(a.x_dm, a.y_dm))))
    }

    fn stop(&mut self) -> bool {
        self.stopped
    }

    fn life(&mut self, _d: u32, who: usize, event: &LifeEvent) {
        let what = match event {
            LifeEvent::GaveBirth { alive, .. } if *alive > 0 => PeopleWhat::Born { child: 0 },
            LifeEvent::FellIll => PeopleWhat::FellIll,
            LifeEvent::Recovered => PeopleWhat::Recovered,
            _ => return,
        };
        self.event(Some(who as u32), what);
    }

    fn step(&mut self, s: &Step) {
        let hour = s.hour.floor() as u8;
        // A new hour: close the last, open this one.
        if self.hour.as_ref().map(|g| (g.d, g.hour)) != Some((s.d, hour)) {
            if self.hour.is_some() {
                // Closed with the camp as it stood before this step: near enough.
                self.close_hour(s.people, s.camp);
            }
            self.hour = Some(Gather {
                d: s.d,
                day_of_year: s.day_of_year,
                hour,
                people: vec![None; s.people.len()],
                events: std::mem::take(&mut self.morning)
                    .into_iter()
                    .map(|e| PeopleEvent { hour, ..e })
                    .collect(),
            });
            if !self.landed {
                self.landed = true;
                let (x, y) = self.dm(self.valley.landing);
                self.event(
                    None,
                    PeopleWhat::Landed {
                        x_dm: x,
                        y_dm: y,
                        people: s.people.len() as u32,
                    },
                );
            }
        }
        if self.dead.len() < s.people.len() {
            self.dead.resize(s.people.len(), false);
            self.hungry_day.resize(s.people.len(), None);
            self.cold_day.resize(s.people.len(), None);
        }
        // Each person's step.
        let mut new_events = Vec::new();
        for (k, p) in s.people.iter().enumerate() {
            if let Some(death) = p.body.dead {
                if !self.dead[k] {
                    self.dead[k] = true;
                    new_events.push((Some(k as u32), PeopleWhat::Died(death)));
                }
                continue;
            }
            let Some(did) = s.did[k] else { continue };
            let g = self.hour.as_mut().unwrap();
            let ph = g.people[k].get_or_insert(PersonHour {
                from: did.from,
                to: p.cell,
                task_h: [0.0; TASKS],
                walked: false,
                ran: false,
                lying: false,
                cold: false,
                heard: None,
            });
            ph.to = p.cell;
            ph.heard = s.heard.get(k).copied().flatten();
            record_did(ph, &did, s.step_h);
            let f = p.body.feel(&p.build);
            if f.cold >= COLD_FEEL {
                ph.cold = true;
                if self.cold_day[k] != Some(s.d) {
                    self.cold_day[k] = Some(s.d);
                    new_events.push((Some(k as u32), PeopleWhat::Cold));
                }
            }
            if f.hunger >= HUNGRY_FEEL
                && p.food_kcal < settlers::MEAL_KCAL
                && self.hungry_day[k] != Some(s.d)
            {
                self.hungry_day[k] = Some(s.d);
                new_events.push((Some(k as u32), PeopleWhat::Hungry));
            }
        }
        // The camp.
        let c = s.camp;
        let fires = c.burning.iter().filter(|&&b| b).count();
        if fires > 0 && self.fires == 0 {
            new_events.push((None, PeopleWhat::FireLit));
        } else if fires == 0 && self.fires > 0 {
            new_events.push((None, PeopleWhat::FireOut));
        }
        self.fires = fires;
        let roofs = (0..c.roof_wood.len())
            .filter(|&i| {
                (c.roof_wood[i] / settlers::ROOF_WOOD_KG)
                    .min(c.roof_work[i] / settlers::ROOF_WORK_H)
                    >= 1.0
            })
            .count();
        if roofs > self.roofs {
            new_events.push((None, PeopleWhat::RoofDone));
        }
        self.roofs = roofs;
        // Which calendar year of the run this is (the landing year is 0).
        let landing = (s.day_of_year + YEAR_DAYS - s.d % YEAR_DAYS) % YEAR_DAYS;
        let year = (landing + s.d) / YEAR_DAYS;
        let sown: f32 = c.sown.iter().sum();
        if sown > self.sown && self.sowed_year != Some(year) {
            self.sowed_year = Some(year);
            new_events.push((None, PeopleWhat::Sowed));
        }
        self.sown = sown;
        let reaped: f32 = c.reaped.iter().sum();
        if reaped > self.reaped && self.reaped_year != Some(year) {
            self.reaped_year = Some(year);
            new_events.push((None, PeopleWhat::Reaped));
        }
        self.reaped = reaped;
        // Told only past a few days' food, so food put down and taken up again within the
        // hour does not read as a store filled and emptied.
        let stored: f32 = c.store.iter().sum();
        if stored >= STORE_TOLD_KCAL && !self.store_full {
            self.store_full = true;
            if !self.store_told {
                self.store_told = true;
                new_events.push((None, PeopleWhat::Stored));
            }
        } else if stored <= 1.0 && self.store_full {
            self.store_full = false;
            new_events.push((None, PeopleWhat::StoreEmpty));
        }
        for (who, what) in new_events {
            self.event(who, what);
        }
    }
}

fn record_did(ph: &mut PersonHour, did: &Did, step_h: f32) {
    if did.walk_h > 0.0 {
        ph.walked = true;
        if did.act == we_world::life::people::Act::Run {
            ph.ran = true;
        }
    }
    let task_h = step_h - did.walk_h;
    if task_h > 0.0 {
        ph.task_h[did.choice.task as usize] += task_h;
        ph.lying = did.act.lying();
    }
}

#[cfg(test)]
mod tests;

/// The world the band lives in, grown the same way the arena's valley is, recorded day by day
/// from the landing day for `days` days, for views and the chronicle (no people in it).
pub fn world_days(config: &Config, days: u32) -> Vec<we_scene::Day> {
    use we_core::prelude::*;
    use we_world::land::{LandConfig, LandPlugin};
    use we_world::life::animals::{Animals, AnimalsPlugin};
    use we_world::life::plants::{Plants, PlantsConfig, PlantsPlugin};
    use we_world::weather::{Calendar, Weather, WeatherPlugin};
    let mut sim: Sim<NoGame> = SimBuilder::new(config.seed)
        .add_plugin(LandPlugin {
            config: LandConfig::sandbox(),
        })
        .add_plugin(WeatherPlugin::default())
        .add_plugin(PlantsPlugin {
            config: PlantsConfig {
                spin_up_years: config.plant_years,
            },
        })
        .add_plugin(AnimalsPlugin)
        .build();
    let per_day = sim.world().resource::<Calendar>().ticks_per_day.max(1) as u64;
    let first = config.world_day(0);
    // The arena's valley records its year after `run(per_day)` once more, the way this does.
    sim.run(first as u64 * per_day);
    let mut hist = we_scene::History::default();
    for _ in 0..=days {
        sim.run(per_day);
        hist.record(
            sim.world().resource::<Weather>(),
            sim.world().get_resource::<Plants>(),
        );
        hist.record_animals(sim.world().resource::<Animals>());
    }
    hist.days.truncate(days as usize);
    hist.days
}
