//! A short chronicle of the people's lives, in the voice of an old farm book: plain, past
//! tense, a few lines on a day when something happened and nothing on a quiet one.
//!
//! It only tells what the record holds: the weather [`Day`] and the people's [`PeopleDay`].
//! Feed it the days in order with [`Chronicle::push`]; it hands back the new lines, each with
//! the day and hour it is about and a weight, so a panel can show the latest few and keep the
//! ones that matter. Lines about the whole day (frost, snow, a storm) carry hour 6, the
//! morning, when they would be noticed.
//!
//! Phrasings vary with the seed and the day, never by chance at run time: the same world
//! always reads the same.

mod names;
mod words;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use we_world::life::animals::Species;
use we_world::life::people::Death;
use we_world::life::people::mind::Task;
use we_world::weather::WeatherEvent;

use crate::Day;
use crate::people::{
    self, ASKS_MAX, AskKind, AskSpot, CampSpot, PeopleDay, PeopleWhat, PersonSpot, Standing,
};

pub use names::{MEN, Names, WOMEN};
use words::{capital, day_of_year, list, pick, quarter};
pub use words::{date, number, part_of_month, season, when};

/// Most lines written for one day. Where more happened, the weightiest are kept; like things
/// are told together in one line.
pub const MOST_PER_DAY: usize = 3;
/// Hour given to lines about the whole day.
const MORNING: u8 = 6;
/// Under this age (years) a person is a child to the chronicle.
const CHILD: u8 = 14;
/// From this age (years) a person counts when the chronicle asks whether most of the band
/// is working on an ask.
const WORKS: u8 = 12;
/// How near an ask, decimetres, someone must be working or heading to count as working on it.
const ASK_NEAR_DM: i32 = 120;
/// How near anyone an animal must come, decimetres, to be told of.
const ANIMAL_NEAR_DM: i32 = 400;
/// Days before the same animal is told of again.
const ANIMAL_QUIET_DAYS: u32 = 10;
/// Days before hunger, cold or illness among the same number or fewer is told again.
const SUFFER_QUIET_DAYS: u32 = 4;
/// Hours an ask can stand before the chronicle says it was let lie.
const ASK_LIES_HOURS: u32 = 24;
/// The day of the year summer and the winter nights begin by the old northern reckoning
/// (about 19 April and 14 October), and midsummer.
const SUMMER_BEGINS: u32 = 108;
const MIDSUMMER: u32 = 171;
const WINTER_BEGINS: u32 = 283;

/// One line of the chronicle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// Days since the world began.
    pub day: u32,
    /// Hour of the day it is about, 0..24.
    pub hour: u8,
    /// How much it matters, 0..=100: a death or the landing is 100, the season turning 10.
    pub weight: u8,
    /// What it is about, in a word: "landed", "died", "cold", "storm" and so on.
    pub key: &'static str,
    pub text: String,
}

/// What the chronicle knows of a person from the record.
#[derive(Clone, Copy, Debug)]
struct Person {
    female: bool,
    age: u8,
    mother: Option<u32>,
}

/// An ask the band was given, while it stands.
#[derive(Clone, Copy, Debug)]
struct Ask {
    spot: AskSpot,
    /// Hours since the world began when it was given.
    at: u32,
    taken: bool,
    let_lie: bool,
}

/// The chronicle so far: what it has told and what it remembers to tell the rest.
#[derive(Clone, Debug)]
pub struct Chronicle {
    seed: u64,
    pub names: Names,
    people: BTreeMap<u32, Person>,
    landed: bool,
    all_dead: bool,
    fires: u32,
    roofs: u32,
    /// The asks standing, in the same places as the band's own ([`people::give`]).
    asks: [Option<Ask>; ASKS_MAX],
    /// The "winter" (1 July to 30 June) in which frost, snow and ice were first told.
    frost: Option<u32>,
    snow: Option<u32>,
    ice: Option<u32>,
    thaw: Option<u32>,
    berries: Option<u32>,
    ice_yesterday: bool,
    storm_yesterday: bool,
    /// Day each animal kind was last told of.
    animals: BTreeMap<Species, u32>,
    /// Day and number when hunger, cold or illness was last told of.
    suffered: BTreeMap<&'static str, (u32, u32)>,
}

impl Chronicle {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            names: Names::new(seed),
            people: BTreeMap::new(),
            landed: false,
            all_dead: false,
            fires: 0,
            roofs: 0,
            asks: [None; ASKS_MAX],
            frost: None,
            snow: None,
            ice: None,
            thaw: None,
            berries: None,
            ice_yesterday: false,
            storm_yesterday: false,
            animals: BTreeMap::new(),
            suffered: BTreeMap::new(),
        }
    }

    /// The name given to a person, if the chronicle has seen them.
    pub fn name(&self, id: u32) -> Option<&'static str> {
        self.names.get(id)
    }

    /// Read a recorded day and its people (if any), and return the new lines, in the order of
    /// the hours they are about. Days must come in order. Before the band lands nothing is
    /// told.
    pub fn push(&mut self, day: &Day, people: Option<&PeopleDay>) -> Vec<Line> {
        let mut out = Vec::new();
        if let Some(p) = people {
            self.meet(p);
            self.people_lines(day, p, &mut out);
        }
        if self.landed && !self.all_dead {
            self.weather_lines(day, &mut out);
            if let Some(p) = people {
                self.animal_lines(day, p, &mut out);
            }
        }
        self.ice_yesterday = ice_cells(day) > 0;
        self.storm_yesterday = day.storm;
        if out.is_empty() && self.landed && !self.all_dead {
            self.season_line(day, &mut out);
        }
        // Keep the weightiest, then tell them in the order they happened.
        out.sort_by(|a, b| b.weight.cmp(&a.weight).then(a.hour.cmp(&b.hour)));
        out.truncate(MOST_PER_DAY);
        out.sort_by(|a, b| a.hour.cmp(&b.hour).then(b.weight.cmp(&a.weight)));
        out
    }

    /// [`push`](Self::push) with the people the day carries.
    pub fn push_day(&mut self, day: &Day) -> Vec<Line> {
        self.push(day, day.people.as_deref())
    }

    /// Learn who is about: their sex and age, and give each a name.
    fn meet(&mut self, p: &PeopleDay) {
        for s in &p.spots {
            self.names.name(s.id, s.female);
            let e = self.people.entry(s.id).or_insert(Person {
                female: s.female,
                age: s.age,
                mother: None,
            });
            e.age = s.age;
        }
    }

    fn pick(&self, day: u32, key: &str, options: &[&'static str]) -> &'static str {
        pick(self.seed, day, key, options)
    }

    /// A name for the person, or "one of them" when the record never showed them.
    fn who(&self, id: Option<u32>) -> String {
        id.and_then(|i| self.names.get(i))
            .map(str::to_string)
            .unwrap_or_else(|| "one of them".to_string())
    }

    /// The person as a death or birth line names them: "Ulf", "the boy Ketil", "Ketil,
    /// Thora's son".
    fn named(&self, id: Option<u32>) -> String {
        let name = self.who(id);
        let Some(p) = id.and_then(|i| self.people.get(&i)) else {
            return name;
        };
        if p.age >= CHILD {
            return name;
        }
        let kin = if p.female { "daughter" } else { "son" };
        match p.mother.and_then(|m| self.names.get(m)) {
            Some(m) if p.age < 2 => format!("{name}, {m}'s little {kin}"),
            Some(m) => format!("{name}, {m}'s {kin}"),
            None if p.female => format!("the girl {name}"),
            None => format!("the boy {name}"),
        }
    }

    fn people_lines(&mut self, day: &Day, p: &PeopleDay, out: &mut Vec<Line>) {
        let d = day.day;
        let line = |hour, weight, key, text: String| Line {
            day: d,
            hour,
            weight,
            key,
            text: capital(&text),
        };
        let mut deaths: Vec<(u8, Option<u32>, Death)> = Vec::new();
        let mut hungry: BTreeSet<u32> = BTreeSet::new();
        let mut cold: BTreeSet<u32> = BTreeSet::new();
        let mut cold_night = false;
        let mut ill: Vec<(u8, Option<u32>)> = Vec::new();
        let mut well: Vec<(u8, Option<u32>)> = Vec::new();
        let mut fire_out_night: Option<u8> = None;
        let mut first_hour_hungry = 24;
        let mut first_hour_cold = 24;

        // Asks given and taken back are told hour by hour with how the band took them.
        let asks: Vec<(u8, Option<AskSpot>)> = p
            .events
            .iter()
            .filter_map(|e| match e.what {
                PeopleWhat::Asked(a) => Some((e.hour, a)),
                _ => None,
            })
            .collect();

        for e in &p.events {
            let h = e.hour;
            match e.what {
                PeopleWhat::Landed { people, .. } => {
                    self.landed = true;
                    out.push(line(h, 100, "landed", self.landing(d, h, people, p)));
                }
                PeopleWhat::Died(cause) => deaths.push((h, e.who, cause)),
                PeopleWhat::Born { child } => {
                    if let Some(c) = self.people.get_mut(&child) {
                        c.mother = e.who;
                    }
                    out.push(line(h, 90, "born", self.birth(d, e.who, child)));
                }
                PeopleWhat::FireLit if self.fires == 0 => {
                    self.fires += 1;
                    let w = self.who(e.who);
                    let t = if e.who.is_some() {
                        self.pick(
                            d,
                            "fire",
                            &[
                                "{w} lit the first fire.",
                                "{w} made the first fire on the shore.",
                                "The first fire was lit. {w} lit it.",
                            ],
                        )
                    } else {
                        "They lit the first fire."
                    };
                    out.push(line(h, 70, "fire", t.replace("{w}", &w)));
                }
                PeopleWhat::FireLit => self.fires += 1,
                PeopleWhat::FireOut if !(6..20).contains(&h) => fire_out_night = Some(h),
                PeopleWhat::RoofDone => {
                    self.roofs += 1;
                    let (w, t) = if self.roofs == 1 {
                        (
                            70,
                            self.pick(
                                d,
                                "roof",
                                &[
                                    "The first roof was finished.",
                                    "They got the first roof up.",
                                    "The first roof was done.",
                                ],
                            )
                            .to_string(),
                        )
                    } else {
                        (
                            50,
                            self.pick(
                                d,
                                "roof",
                                &["Another roof was finished.", "They got another roof up."],
                            )
                            .to_string(),
                        )
                    };
                    out.push(line(h, w, "roof", t));
                }
                PeopleWhat::Sowed => {
                    let t = self.pick(
                        d,
                        "sow",
                        &[
                            "They sowed the ground.",
                            "The ground was sown.",
                            "They put the seed in the ground.",
                        ],
                    );
                    out.push(line(h, 55, "sowed", t.to_string()));
                }
                PeopleWhat::Reaped => {
                    let t = self.pick(
                        d,
                        "reap",
                        &[
                            "They reaped.",
                            "The grain was cut.",
                            "They cut the grain and carried it in.",
                        ],
                    );
                    out.push(line(h, 60, "reaped", t.to_string()));
                }
                PeopleWhat::Stored => {
                    let t = self.pick(
                        d,
                        "stored",
                        &[
                            "The first food was put by in store.",
                            "They began to lay food by.",
                        ],
                    );
                    out.push(line(h, 45, "stored", t.to_string()));
                }
                PeopleWhat::StoreEmpty => {
                    let t = self.pick(
                        d,
                        "empty",
                        &[
                            "The store was empty.",
                            "Nothing was left in the store.",
                            "The last of the stored food was eaten.",
                        ],
                    );
                    out.push(line(h, 60, "store empty", t.to_string()));
                }
                PeopleWhat::Hungry => {
                    if let Some(w) = e.who {
                        hungry.insert(w);
                    }
                    first_hour_hungry = first_hour_hungry.min(h);
                }
                PeopleWhat::Cold => {
                    if let Some(w) = e.who {
                        cold.insert(w);
                    }
                    cold_night |= !(6..20).contains(&h);
                    first_hour_cold = first_hour_cold.min(h);
                }
                PeopleWhat::FellIll => ill.push((h, e.who)),
                PeopleWhat::Recovered => well.push((h, e.who)),
                PeopleWhat::Asked(_) | PeopleWhat::FireOut => {}
            }
        }

        if !deaths.is_empty() {
            let h = deaths[0].0;
            out.push(line(h, 100, "died", self.deaths(d, &deaths)));
        }

        // The fire going out on a cold night, told with those who lay cold.
        let cold_day = day.temperature < 50;
        let mut cold_told = false;
        if let Some(h) = fire_out_night
            && (cold_day || !cold.is_empty())
        {
            let mut t = self
                .pick(
                    d,
                    "fire out",
                    &[
                        "The fire went out in the night.",
                        "In the night the fire went out.",
                        "The fire died down in the night and went out.",
                    ],
                )
                .to_string();
            if cold.len() >= 2 {
                t.push_str(&format!(
                    " {} lay cold till morning.",
                    capital(&number(cold.len() as u32))
                ));
                cold_told = true;
                self.suffered.insert("cold", (d, cold.len() as u32));
            }
            out.push(line(h, 45, "fire out", t));
        }
        if !cold_told && self.suffer_news("cold", d, cold.len() as u32) {
            let n = cold.len() as u32;
            let w = if cold_night {
                "in the night"
            } else {
                when(first_hour_cold)
            };
            let t = if n == 1 {
                let name = self.who(cold.first().copied());
                self.pick(
                    d,
                    "cold1",
                    &["{a} was cold through {w}.", "{a} shivered {w}."],
                )
                .replace("{a}", &name)
            } else if n == p.alive.max(n) {
                self.pick(
                    d,
                    "coldall",
                    &["All of them were cold {w}.", "They were all cold {w}."],
                )
                .to_string()
            } else {
                self.pick(d, "coldn", &["{n} were cold {w}.", "{n} shivered {w}."])
                    .replace("{n}", &number(n))
            };
            out.push(line(
                first_hour_cold,
                20 + 5 * n.min(8) as u8,
                "cold",
                t.replace("{w}", w),
            ));
        }
        if self.suffer_news("hungry", d, hungry.len() as u32) {
            let n = hungry.len() as u32;
            let t = if n == 1 {
                let name = self.who(hungry.first().copied());
                self.pick(
                    d,
                    "hungry1",
                    &["{a} went to sleep hungry.", "{a} went hungry to bed."],
                )
                .replace("{a}", &name)
            } else if n == p.alive.max(n) {
                self.pick(
                    d,
                    "hungryall",
                    &[
                        "All of them went to sleep hungry.",
                        "No one ate their fill that day.",
                    ],
                )
                .to_string()
            } else {
                self.pick(
                    d,
                    "hungryn",
                    &["{n} went to sleep hungry.", "{n} went hungry to bed."],
                )
                .replace("{n}", &number(n))
            };
            out.push(line(
                first_hour_hungry,
                20 + 5 * n.min(8) as u8,
                "hungry",
                t,
            ));
        }
        if !ill.is_empty() {
            let n = ill.len() as u32;
            let t = if n == 1 {
                self.pick(d, "ill1", &["{a} fell ill.", "{a} took sick."])
                    .replace("{a}", &self.who(ill[0].1))
            } else {
                self.pick(
                    d,
                    "illn",
                    &[
                        "{n} fell ill.",
                        "{n} took sick.",
                        "Sickness came: {n} lay ill.",
                    ],
                )
                .replace("{n}", &number(n))
            };
            out.push(line(ill[0].0, 40 + 5 * n.min(6) as u8, "ill", t));
        }
        if !well.is_empty() {
            let n = well.len() as u32;
            let t = if n == 1 {
                self.pick(
                    d,
                    "well1",
                    &["{a} was well again.", "{a} got up from the sickness."],
                )
                .replace("{a}", &self.who(well[0].1))
            } else {
                format!("{} were well again.", number(n))
            };
            out.push(line(well[0].0, 15, "well", t));
        }

        self.ask_lines(d, p, &asks, out);

        // Berries: the first day this year that anyone picks.
        let year = d / 360;
        if self.landed && self.berries != Some(year) {
            let mut pickers: Vec<(u8, u32)> = p
                .spots
                .iter()
                .filter(|s| s.task == Task::Pick)
                .map(|s| (s.hour, s.id))
                .collect();
            pickers.sort();
            if let Some(&(h, _)) = pickers.first() {
                self.berries = Some(year);
                let mut ids: Vec<u32> = Vec::new();
                for &(_, id) in &pickers {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
                let names: Vec<String> = ids.iter().take(2).map(|&i| self.who(Some(i))).collect();
                let more = if ids.len() > 2 { " and others" } else { "" };
                let t = self
                    .pick(
                        d,
                        "berries",
                        &[
                            "The berries were ripe. {a}{m} went picking.",
                            "{a}{m} picked the first berries.",
                        ],
                    )
                    .replace("{a}", &list(&names))
                    .replace("{m}", more);
                out.push(line(h, 30, "berries", t));
            }
        }

        // Everyone gone.
        if self.landed && !self.all_dead && p.alive == 0 {
            self.all_dead = true;
            let h = deaths.last().map_or(23, |x| x.0);
            out.push(line(
                h,
                100,
                "none left",
                "None of them were left.".to_string(),
            ));
        }
    }

    /// Whether hunger, cold or illness among `n` is worth telling: two or more, or one when
    /// it has not been told lately; and not again within a few days unless more suffer.
    fn suffer_news(&mut self, key: &'static str, day: u32, n: u32) -> bool {
        if n == 0 {
            return false;
        }
        if let Some(&(last, was)) = self.suffered.get(key)
            && day < last + SUFFER_QUIET_DAYS
            && n <= was
        {
            return false;
        }
        self.suffered.insert(key, (day, n));
        true
    }

    fn landing(&self, d: u32, _h: u8, n: u32, p: &PeopleDay) -> String {
        // Who they were, from the first hour the record shows them.
        let first = p.spots.iter().map(|s| s.hour).min().unwrap_or(0);
        let (mut men, mut women, mut children) = (0, 0, 0);
        for s in p.at(first) {
            match (s.age >= CHILD, s.female) {
                (false, _) => children += 1,
                (true, true) => women += 1,
                (true, false) => men += 1,
            }
        }
        let mut parts = Vec::new();
        for (k, one, many) in [
            (men, "man", "men"),
            (women, "woman", "women"),
            (children, "child", "children"),
        ] {
            if k > 0 {
                parts.push(format!("{} {}", number(k), if k == 1 { one } else { many }));
            }
        }
        let when = part_of_month(d);
        let head = self
            .pick(
                d,
                "landed",
                &[
                    "{when} {n} people came ashore from the boat",
                    "{when} the boat came in to the shore with {n} aboard",
                    "{when} they landed on the shore, {n} in all",
                ],
            )
            .replace("{when}", &when)
            .replace("{n}", &number(n));
        if men + women + children == n && n > 0 {
            format!("{head}: {}.", list(&parts))
        } else {
            format!("{head}.")
        }
    }

    fn birth(&mut self, d: u32, mother: Option<u32>, child: u32) -> String {
        let m = self.who(mother);
        match self.people.get(&child).map(|c| c.female) {
            Some(female) => {
                let c = self.names.name(child, female);
                let (kin, he) = if female {
                    ("daughter", "She")
                } else {
                    ("son", "He")
                };
                self.pick(
                    d,
                    "born",
                    &[
                        "{m} bore a {kin}. {he} was named {c}.",
                        "{m} gave birth to a {kin}, {c}.",
                        "A {kin} was born to {m}, and named {c}.",
                    ],
                )
                .replace("{m}", &m)
                .replace("{kin}", kin)
                .replace("{he}", he)
                .replace("{c}", c)
            }
            None => format!("{m} gave birth."),
        }
    }

    fn deaths(&self, d: u32, deaths: &[(u8, Option<u32>, Death)]) -> String {
        if let [(h, who, cause)] = deaths {
            let a = self.named(*who);
            let options: &[&str] = match cause {
                Death::Cold => &[
                    "{a} died of the cold {w}.",
                    "The cold took {a} {w}.",
                    "{a} froze to death {w}.",
                ],
                Death::Starved => &["{a} starved to death.", "{a} died of hunger {w}."],
                Death::Thirst => &["{a} died of thirst."],
                Death::Heat => &["{a} died of the heat."],
                Death::Sick => &["{a} died of a sickness.", "Sickness took {a} {w}."],
                Death::Age => &["{a} died of old age.", "{a} died {w}, old and worn out."],
                Death::Childbirth => &["{a} died in childbirth.", "{a} died giving birth."],
            };
            return self
                .pick(d, "died", options)
                .replace("{a}", &a)
                .replace("{w}", when(*h));
        }
        let n = deaths.len() as u32;
        let all_one = deaths.iter().all(|x| x.2 == deaths[0].2);
        let names: Vec<String> = deaths.iter().map(|x| self.named(x.1)).collect();
        if all_one {
            format!("{} died {}: {}.", number(n), of(deaths[0].2), list(&names))
        } else {
            let parts: Vec<String> = deaths
                .iter()
                .zip(&names)
                .enumerate()
                .map(|(i, (x, a))| {
                    if i == 0 {
                        format!("{a} died {}", of(x.2))
                    } else {
                        format!("{a} {}", of(x.2))
                    }
                })
                .collect();
            format!("{} died that day. {}.", number(n), capital(&list(&parts)))
        }
    }

    /// The ask: when it was given, and the first hour most of the band worked on it, or that
    /// they let it lie a day.
    fn ask_lines(
        &mut self,
        d: u32,
        p: &PeopleDay,
        asks: &[(u8, Option<AskSpot>)],
        out: &mut Vec<Line>,
    ) {
        for hour in 0..24u8 {
            let now = d * 24 + hour as u32;
            for &(_, a) in asks.iter().filter(|x| x.0 == hour) {
                match a {
                    Some(spot) => {
                        let place = place(&p.camp, spot.x_dm, spot.y_dm);
                        let t = self
                            .pick(
                                d,
                                "asked",
                                &[
                                    "It was decided to {k}{p}.",
                                    "The word was to {k}{p}.",
                                    "They were to {k}{p}.",
                                ],
                            )
                            .replace("{k}", ask_words(spot.kind))
                            .replace("{p}", &place);
                        out.push(Line {
                            day: d,
                            hour,
                            weight: 55,
                            key: "asked",
                            text: t,
                        });
                        // The same places as the band's asks: see `people::give`.
                        let mut spots: Standing = self.asks.map(|a| a.map(|a| a.spot));
                        people::give(&mut spots, Some(spot));
                        let was = self.asks;
                        self.asks = spots.map(|s| {
                            s.map(|s| {
                                was.iter()
                                    .flatten()
                                    .find(|a| a.spot == s)
                                    .copied()
                                    .unwrap_or(Ask {
                                        spot,
                                        at: now,
                                        taken: false,
                                        let_lie: false,
                                    })
                            })
                        });
                    }
                    None => {
                        let begun = self.asks.iter().flatten().any(|a| a.taken || a.let_lie);
                        let any = self.asks.iter().any(|a| a.is_some());
                        self.asks = [None; ASKS_MAX];
                        if any && !begun {
                            out.push(Line {
                                day: d,
                                hour,
                                weight: 30,
                                key: "ask dropped",
                                text: "That was given up before it was begun.".to_string(),
                            });
                        }
                    }
                }
            }
            for i in 0..ASKS_MAX {
                self.ask_hour(d, hour, now, i, p, out);
            }
        }
    }

    /// How the band took ask `i` this hour: most of those called to it at work on it, or, a
    /// day on, few.
    fn ask_hour(
        &mut self,
        d: u32,
        hour: u8,
        now: u32,
        i: usize,
        p: &PeopleDay,
        out: &mut Vec<Line>,
    ) {
        {
            let Some(mut a) = self.asks[i] else { return };
            if a.taken || now <= a.at {
                return;
            }
            // Those called to it; a record that does not say who heard what counts everyone.
            let grownups = || p.at(hour).filter(|s| s.age >= WORKS);
            let told = grownups().any(|s| s.heard.is_some());
            let (working, grown) = grownups()
                .filter(|s| !told || s.heard == Some(i as u8))
                .fold((0, 0), |(w, g), s| (w + works_on(s, &a.spot) as u32, g + 1));
            if grown > 0 && working * 2 > grown {
                a.taken = true;
                let t = self
                    .pick(
                        d,
                        "taken",
                        &[
                            "{W}, most of them were at it.",
                            "Most of them turned to the work {w}.",
                            "{W}, most of them were {k}.",
                        ],
                    )
                    .replace("{W}", &capital(when(hour)))
                    .replace("{w}", when(hour))
                    .replace("{k}", at_work_words(a.spot.kind));
                out.push(Line {
                    day: d,
                    hour,
                    weight: 50,
                    key: "ask taken",
                    text: t,
                });
            } else if !a.let_lie && now >= a.at + ASK_LIES_HOURS {
                a.let_lie = true;
                let t = self.pick(
                    d,
                    "lie",
                    &[
                        "Few took it up, and the work lay.",
                        "The work lay. Few went to it.",
                        "Little came of it.",
                    ],
                );
                out.push(Line {
                    day: d,
                    hour,
                    weight: 40,
                    key: "ask lies",
                    text: t.to_string(),
                });
            }
            self.asks[i] = Some(a);
        }
    }

    fn weather_lines(&mut self, day: &Day, out: &mut Vec<Line>) {
        let d = day.day;
        let winter = (d + 180) / 360;
        let line = |weight, key, text: &str| Line {
            day: d,
            hour: MORNING,
            weight,
            key,
            text: text.to_string(),
        };
        let snowing = day.snow.iter().any(|v| v > 0);
        if snowing && self.snow != Some(winter) {
            self.snow = Some(winter);
            self.frost = Some(winter);
            let t = self.pick(
                d,
                "snow",
                &[
                    "The first snow fell.",
                    "Snow came, the first of the winter.",
                    "It snowed.",
                ],
            );
            out.push(line(45, "snow", t));
        } else if day.temperature < 0 && self.frost != Some(winter) {
            self.frost = Some(winter);
            let t = self.pick(
                d,
                "frost",
                &[
                    "The first frost came.",
                    "It froze for the first time.",
                    "There was frost.",
                ],
            );
            out.push(line(40, "frost", t));
        }
        let ice = ice_cells(day) > 0;
        if ice && !self.ice_yesterday && self.ice != Some(winter) {
            self.ice = Some(winter);
            let t = self.pick(
                d,
                "ice",
                &["Ice lay on the water.", "The water froze over."],
            );
            out.push(line(45, "ice", t));
        } else if !ice
            && self.ice_yesterday
            && self.ice == Some(winter)
            && self.thaw != Some(winter)
        {
            self.thaw = Some(winter);
            let t = self.pick(
                d,
                "thaw",
                &[
                    "The ice went off the water.",
                    "The ice broke up and was gone.",
                ],
            );
            out.push(line(40, "thaw", t));
        }
        if day.storm && !self.storm_yesterday {
            let t = self
                .pick(
                    d,
                    "storm",
                    &[
                        "A storm blew in from {q}.",
                        "A gale came from {q}.",
                        "There was a storm out of {q}.",
                    ],
                )
                .replace("{q}", quarter(day.wind_from));
            out.push(line(50, "storm", &t));
        }
        if day
            .events
            .iter()
            .any(|e| matches!(e, WeatherEvent::Flood { .. }))
        {
            let t = self.pick(
                d,
                "flood",
                &["The water rose over its banks.", "There was a flood."],
            );
            out.push(line(45, "flood", t));
        }
    }

    /// Moose and wolves that came near anyone.
    fn animal_lines(&mut self, day: &Day, p: &PeopleDay, out: &mut Vec<Line>) {
        let d = day.day;
        for species in [Species::Wolf, Species::Moose] {
            if self
                .animals
                .get(&species)
                .is_some_and(|&last| d < last + ANIMAL_QUIET_DAYS)
            {
                continue;
            }
            let mut ids = BTreeSet::new();
            let mut first = 24u8;
            for a in day.animals.iter().filter(|a| a.species == species) {
                let near = p.at(a.hour).any(|s| {
                    let dx = s.x_dm as i32 - a.x_dm as i32;
                    let dy = s.y_dm as i32 - a.y_dm as i32;
                    dx * dx + dy * dy <= ANIMAL_NEAR_DM * ANIMAL_NEAR_DM
                });
                if near {
                    ids.insert(a.id);
                    first = first.min(a.hour);
                }
            }
            if ids.is_empty() {
                continue;
            }
            self.animals.insert(species, d);
            let n = ids.len() as u32;
            let (weight, t) = match (species, n) {
                (Species::Wolf, 1) => (
                    45,
                    self.pick(
                        d,
                        "wolf",
                        &[
                            "A wolf came close to the camp {w}.",
                            "A wolf was about the camp {w}.",
                        ],
                    )
                    .to_string(),
                ),
                (Species::Wolf, _) => (
                    50,
                    self.pick(
                        d,
                        "wolves",
                        &[
                            "{n} wolves came close to the camp {w}.",
                            "Wolves came near {w}, {n} of them.",
                        ],
                    )
                    .replace("{n}", &number(n)),
                ),
                (_, 1) => (
                    30,
                    self.pick(
                        d,
                        "moose",
                        &[
                            "A moose came down near the camp {w}.",
                            "A moose was seen near the camp {w}.",
                        ],
                    )
                    .to_string(),
                ),
                _ => (
                    30,
                    self.pick(d, "moose", &["{n} moose came down near the camp {w}."])
                        .replace("{n}", &number(n)),
                ),
            };
            out.push(Line {
                day: d,
                hour: first,
                weight,
                key: if species == Species::Wolf {
                    "wolves"
                } else {
                    "moose"
                },
                text: capital(&t.replace("{w}", when(first))),
            });
        }
    }

    /// Summer, midsummer and the winter nights, on otherwise quiet days.
    fn season_line(&self, day: &Day, out: &mut Vec<Line>) {
        let d = day.day;
        let t = match day_of_year(d) {
            SUMMER_BEGINS => self.pick(
                d,
                "summer",
                &["Summer came in.", "It was the first day of summer."],
            ),
            MIDSUMMER => self.pick(
                d,
                "midsummer",
                &[
                    "It was midsummer.",
                    "Midsummer came, and the nights were light.",
                ],
            ),
            WINTER_BEGINS => self.pick(
                d,
                "winter",
                &["The winter nights began.", "Winter came in."],
            ),
            _ => return,
        };
        out.push(Line {
            day: d,
            hour: MORNING,
            weight: 10,
            key: "season",
            text: t.to_string(),
        });
    }
}

/// "of the cold", "in childbirth".
fn of(cause: Death) -> &'static str {
    match cause {
        Death::Starved => "of hunger",
        Death::Thirst => "of thirst",
        Death::Cold => "of the cold",
        Death::Heat => "of the heat",
        Death::Sick => "of a sickness",
        Death::Age => "of old age",
        Death::Childbirth => "in childbirth",
    }
}

fn ask_words(k: AskKind) -> &'static str {
    match k {
        AskKind::Wood => "bring wood",
        AskKind::Food => "bring food",
        AskKind::Build => "build a roof",
        AskKind::Sow => "sow the ground",
    }
}

fn at_work_words(k: AskKind) -> &'static str {
    match k {
        AskKind::Wood => "hauling wood",
        AskKind::Food => "bringing in food",
        AskKind::Build => "at work on the roof",
        AskKind::Sow => "out sowing",
    }
}

/// Where an ask stands, by the nearest thing in the camp: " by the boat", " by the fire".
fn place(camp: &[CampSpot], x: u16, y: u16) -> String {
    let d2 = |c: &CampSpot| {
        let dx = c.x_dm as i32 - x as i32;
        let dy = c.y_dm as i32 - y as i32;
        dx * dx + dy * dy
    };
    let near = camp
        .iter()
        .filter_map(|c| {
            let what = if c.roof >= 128 {
                "the house"
            } else if c.fire_hours != 0 {
                "the fire"
            } else if c.boat {
                "the boat"
            } else if c.store_kkcal > 0 {
                "the store"
            } else if c.pile_kg > 0 {
                "the woodpile"
            } else {
                return None;
            };
            Some((d2(c), what))
        })
        .min();
    match near {
        Some((d, what)) if d <= 300 * 300 => format!(" by {what}"),
        Some(_) => " a little way from the camp".to_string(),
        None => String::new(),
    }
}

/// Whether a person spent the hour on the ask: heading to it or at it with the right load or
/// work, or out getting what it needs (wood for wood and roofs, food for food).
fn works_on(s: &PersonSpot, a: &AskSpot) -> bool {
    let near = |x: u16, y: u16| {
        let dx = x as i32 - a.x_dm as i32;
        let dy = y as i32 - a.y_dm as i32;
        dx * dx + dy * dy <= ASK_NEAR_DM * ASK_NEAR_DM
    };
    let there = near(s.to_x_dm, s.to_y_dm) || near(s.x_dm, s.y_dm);
    match a.kind {
        AskKind::Wood => s.task == Task::Gather || (there && (s.wood || s.task == Task::Drop)),
        AskKind::Food => {
            matches!(s.task, Task::Pick | Task::Fish) || (there && (s.food || s.task == Task::Drop))
        }
        AskKind::Build => s.task == Task::Gather || (there && (s.wood || s.task == Task::Build)),
        AskKind::Sow => there && s.task == Task::Farm,
    }
}

fn ice_cells(day: &Day) -> usize {
    day.ice.iter().filter(|&v| v > 0).count()
}
