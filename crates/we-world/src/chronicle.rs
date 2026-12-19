//! The chronicle: a lasting record of what happened in the world, each entry with the entries
//! that led to it, and how rare it was in this world's own history.
//!
//! The chronicle sits outside the sim. A runner feeds it once a day ([`Chronicle::day`]) with the
//! weather and the animals; it never changes the world, so a run's hashes are the same with or
//! without one. Other layers add their own entries through [`Chronicle::open`],
//! [`Chronicle::close`] and [`Chronicle::note`], naming the entries that caused them.
//!
//! **Causes.** A link says how one entry led to another:
//! - [`How::Because`]: the rule that made this happen read that one (a fire caught the animals;
//!   a lightning strike lit the fire; a quake shook the slope that slid).
//! - [`How::During`]: that one was going on at the time and bears on it, but no single rule ties
//!   them (animals that died of thirst during a drought).
//!
//! **Rarity.** Each entry has a kind and a subject ("died", "zebra, thirst"). When an entry closes
//! it is scored against every earlier entry of the same kind and subject, in bits: how unlikely a
//! year with one is, plus how unlikely one this big is. 5 bits is 1 in 32, 10 bits 1 in a
//! thousand. The score is what was known when it happened, so it never changes afterwards; a run's
//! first years know little, and their entries score low.

use std::collections::BTreeMap;

use crate::land::Land;
use crate::life::animals::{self, AnimalEvent, Animals, Cause};
use crate::weather::{Weather, WeatherEvent};

/// Days in a sim year.
const YEAR_DAYS: f64 = 360.0;

/// Sizes within this share of each other count as the same size: a fire 1% bigger than the
/// biggest yet is no record.
const SAME_SIZE: f64 = 0.05;

/// Entries at or above this many bits stand out: 1 in 32. (A record among n earlier ones scores
/// about log2(2n + 2) bits, so a biggest-yet needs some fifteen before it.)
pub const NOTABLE_BITS: f64 = 5.0;

/// Ice over this share of the standing water counts as the water frozen over.
const FROZEN_SHARE: f64 = 0.5;

/// Snow lying on this share of the land (at least 10 mm of water in it) counts as the land under snow.
const SNOWED_SHARE: f64 = 0.5;

/// An entry's number in its chronicle, from 0, in the order entries opened.
pub type Id = u32;

/// How one entry led to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// The rule that made this happen read that entry.
    Because,
    /// That entry was going on at the time and bears on this one.
    During,
}

impl How {
    pub fn word(self) -> &'static str {
        match self {
            How::Because => "because",
            How::During => "during",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    pub to: Id,
    pub how: How,
}

/// How rare an entry was, against the entries of its kind and subject before it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rarity {
    /// How unlikely a year with one of these was, bits.
    pub often_bits: f64,
    /// How unlikely one this big was, bits.
    pub size_bits: f64,
    /// Entries of its kind and subject before it.
    pub before: u32,
    /// Bigger than every earlier one (with at least three before it).
    pub record: bool,
}

impl Rarity {
    pub fn bits(&self) -> f64 {
        self.often_bits + self.size_bits
    }

    /// "1 in N".
    pub fn one_in(&self) -> f64 {
        self.bits().exp2()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: Id,
    /// Day it began (days since the world began).
    pub day: u32,
    /// Day it ended; `None` while it is still going on.
    pub end: Option<u32>,
    /// What kind of thing it is: "fire", "flood", "died".
    pub kind: &'static str,
    /// What it happened to, when the kind needs one ("zebra, thirst"); rarity is counted per
    /// kind and subject.
    pub subject: String,
    /// How big: what `unit` says.
    pub size: f64,
    pub unit: &'static str,
    /// Where it began, if it began in one place.
    pub cell: Option<u32>,
    /// What led to it.
    pub causes: Vec<Link>,
    /// What happened, in plain words.
    pub text: String,
    /// Set when it closes.
    pub rarity: Option<Rarity>,
}

impl Entry {
    pub fn notable(&self) -> bool {
        self.rarity.is_some_and(|r| r.bits() >= NOTABLE_BITS)
    }
}

/// What has been seen of one kind and subject.
#[derive(Clone, Debug, Default)]
struct Seen {
    /// Sizes of the closed entries, in the order they closed.
    sizes: Vec<f64>,
}

/// Episodes the land and life feed keeps open from day to day.
#[derive(Clone, Debug, Default)]
struct Open {
    drought: Option<Id>,
    fire: Option<Id>,
    flood: Option<Spell>,
    cold: Option<Spell>,
    frozen: Option<Spell>,
    snow: Option<Spell>,
    /// Per species: the day its last animal went, and the entry that took it.
    gone: Vec<Option<(u32, Id)>>,
    /// Per species: the day it came onto the land, while it is on it.
    since: Vec<Option<u32>>,
    /// Per species: animals on the land yesterday.
    count: Vec<u32>,
    /// Rain over the last three days, tenths of mm.
    rain3: [u32; 3],
    /// Snowmelt over the last three days, mm.
    melt3: [u32; 3],
}

/// A run of days something holds (cold, ice, snow, flood), allowed short pauses.
#[derive(Clone, Copy, Debug)]
struct Spell {
    id: Id,
    /// The last day it held.
    last: u32,
    /// Days it held.
    held: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Flood,
    Cold,
    Frozen,
    Snow,
}

impl Slot {
    /// Days it may pause before it counts as over: a day of thaw doesn't end a winter.
    fn grace(self) -> u32 {
        match self {
            Slot::Flood => 3,
            Slot::Cold => 4,
            Slot::Frozen | Slot::Snow => 10,
        }
    }

    fn of(self, o: &mut Open) -> &mut Option<Spell> {
        match self {
            Slot::Flood => &mut o.flood,
            Slot::Cold => &mut o.cold,
            Slot::Frozen => &mut o.frozen,
            Slot::Snow => &mut o.snow,
        }
    }
}

/// The record. See the module notes.
#[derive(Clone, Debug, Default)]
pub struct Chronicle {
    pub entries: Vec<Entry>,
    /// The first day the chronicle watched.
    pub first_day: Option<u32>,
    /// The last day the chronicle watched.
    pub last_day: u32,
    seen: BTreeMap<(&'static str, String), Seen>,
    open: Open,
}

impl Chronicle {
    pub fn new() -> Self {
        Self::default()
    }

    /// Start an entry that lasts (a fire, a drought). Close it with [`Chronicle::close`].
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        &mut self,
        day: u32,
        kind: &'static str,
        subject: impl Into<String>,
        unit: &'static str,
        cell: Option<u32>,
        causes: Vec<Link>,
        text: impl Into<String>,
    ) -> Id {
        let id = self.entries.len() as Id;
        self.entries.push(Entry {
            id,
            day,
            end: None,
            kind,
            subject: subject.into(),
            size: 0.0,
            unit,
            cell,
            causes,
            text: text.into(),
            rarity: None,
        });
        id
    }

    /// End an entry: set its size and score how rare it was.
    pub fn close(&mut self, id: Id, day: u32, size: f64) {
        let years = self.years_watched(day);
        let e = &mut self.entries[id as usize];
        if e.end.is_some() {
            return;
        }
        e.end = Some(day);
        e.size = size;
        let seen = self.seen.entry((e.kind, e.subject.clone())).or_default();
        e.rarity = Some(score(&seen.sizes, size, years));
        seen.sizes.push(size);
    }

    /// An entry that happens in one day: open and close at once.
    #[allow(clippy::too_many_arguments)]
    pub fn note(
        &mut self,
        day: u32,
        kind: &'static str,
        subject: impl Into<String>,
        size: f64,
        unit: &'static str,
        cell: Option<u32>,
        causes: Vec<Link>,
        text: impl Into<String>,
    ) -> Id {
        let id = self.open(day, kind, subject, unit, cell, causes, text);
        self.close(id, day, size);
        id
    }

    pub fn get(&self, id: Id) -> &Entry {
        &self.entries[id as usize]
    }

    /// Everything that led to `id`, nearest first, each once.
    pub fn trace(&self, id: Id) -> Vec<(Id, How, usize)> {
        let mut out = Vec::new();
        let mut stack: Vec<(Id, How, usize)> = self
            .get(id)
            .causes
            .iter()
            .rev()
            .map(|l| (l.to, l.how, 1))
            .collect();
        while let Some((c, how, depth)) = stack.pop() {
            if out.iter().any(|&(o, _, _)| o == c) {
                continue;
            }
            out.push((c, how, depth));
            for l in self.get(c).causes.iter().rev() {
                stack.push((l.to, l.how, depth + 1));
            }
        }
        out
    }

    /// Entries that stand out, in the order they began.
    pub fn notable(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| e.notable())
    }

    fn years_watched(&self, day: u32) -> f64 {
        let first = self.first_day.unwrap_or(day);
        (day.saturating_sub(first) + 1) as f64 / YEAR_DAYS
    }

    /// Read one day of the land and its life: call after the sim has run the whole day, with
    /// that day's weather and animals (`Animals::events` then holds the whole day).
    pub fn day(&mut self, land: &Land, w: &Weather, a: Option<&Animals>) {
        let day = w.day;
        self.first_day.get_or_insert(day);
        self.last_day = day;
        let o = &mut self.open;
        o.rain3 = [w.rain, o.rain3[0], o.rain3[1]];
        o.melt3 = [w.melt_mm, o.melt3[0], o.melt3[1]];
        let rain3_mm = o.rain3.iter().sum::<u32>() as f64 / 10.0;
        let n = land.size() * land.size();
        let ground: Vec<usize> = (0..n).filter(|&i| !land.is_sea(i)).collect();
        let cell_ha = (land.config.cell_m as f64).powi(2) / 10_000.0;
        let at = |c: u32| {
            let s = land.size() as u32;
            format!("{},{}", c % s, c / s)
        };

        // Drought: from the day it begins to the day it ends.
        for e in &w.events {
            match *e {
                WeatherEvent::DroughtBegan if self.open.drought.is_none() => {
                    let text = format!(
                        "drought began ({} days without rain, rain over 90 days {}% of normal)",
                        w.dry_days,
                        w.rain_90 / 10
                    );
                    self.open.drought =
                        Some(self.open(day, "drought", "", "days", None, vec![], text));
                }
                WeatherEvent::DroughtEnded => {
                    if let Some(id) = self.open.drought.take() {
                        let len = (day - self.get(id).day) as f64;
                        self.close(id, day, len);
                        self.entries[id as usize].text = format!("drought, {} days", len as u32);
                    }
                }
                _ => {}
            }
        }
        // Fire: one entry for each spell of days with fire on the land, from every lightning
        // strike that lit one and every front that ran in.
        let mut lit = Vec::new();
        for e in &w.events {
            match *e {
                WeatherEvent::FireStarted { cell } => {
                    let causes = self.during(&[self.open.drought]);
                    let text = format!(
                        "lightning lit dry ground at {} ({} days without rain)",
                        at(cell),
                        w.dry_days
                    );
                    lit.push(self.note(
                        day,
                        "lightning fire",
                        "",
                        w.dry_days as f64,
                        "days dry",
                        Some(cell),
                        causes,
                        text,
                    ));
                }
                WeatherEvent::FireArrived { cells } => {
                    let causes = self.during(&[self.open.drought]);
                    let text = format!(
                        "fire ran in from beyond the edge on {}",
                        ha_text(cells as f64 * cell_ha)
                    );
                    lit.push(self.note(
                        day,
                        "fire arrived",
                        "",
                        cells as f64,
                        "cells",
                        None,
                        causes,
                        text,
                    ));
                }
                _ => {}
            }
        }
        let burning = ground.iter().filter(|&&i| w.burn[i] == 255).count();
        let burnt_today = ground.iter().filter(|&&i| w.burn[i] == 1).count();
        if self.open.fire.is_none() && (!lit.is_empty() || burning > 0) {
            let causes = lit
                .iter()
                .map(|&to| Link {
                    to,
                    how: How::Because,
                })
                .collect();
            self.open.fire = Some(self.open(day, "fire", "", "ha", None, causes, "fire"));
        } else if let Some(id) = self.open.fire {
            for &to in &lit {
                self.entries[id as usize].causes.push(Link {
                    to,
                    how: How::Because,
                });
            }
        }
        if let Some(id) = self.open.fire {
            self.entries[id as usize].size += burnt_today as f64 * cell_ha;
            if burning == 0 {
                self.open.fire = None;
                let e = &self.entries[id as usize];
                let (ha, days) = (e.size, day - e.day + 1);
                self.entries[id as usize].text =
                    format!("fire burned {} over {}", ha_text(ha), days_text(days));
                self.close(id, day, ha);
            }
        }

        // Flood: one entry per run of days the streams stand over their banks.
        let flood = w.events.iter().find_map(|e| match *e {
            WeatherEvent::Flood { cells, rise_cm } => Some((cells, rise_cm)),
            _ => None,
        });
        let (cells, rise) = flood.unwrap_or((0, 0));
        let melt3_mm = self.open.melt3.iter().sum::<u32>() as f64;
        self.spell(Slot::Flood, day, flood.is_some(), rise as f64, |c| {
            let causes = c.during(&[c.open.snow.map(|s| s.id)]);
            let melt = if melt3_mm >= 1.0 {
                format!(" and {melt3_mm:.0} mm of snowmelt")
            } else {
                String::new()
            };
            let text = format!(
                "streams burst their banks over {} after {rain3_mm:.0} mm of rain{melt} in three days",
                ha_text(cells as f64 * cell_ha)
            );
            c.open(day, "flood", "", "cm", None, causes, text)
        });

        // Quakes, the fault breaking, landslides, ash, dust.
        let mut quake = None;
        for e in &w.events {
            if let WeatherEvent::Quake { cell, magnitude } = *e {
                let m = magnitude as f64 / 10.0;
                let text = format!("the ground shook, magnitude {m:.1}, at {}", at(cell));
                quake = Some(self.note(day, "quake", "", m, "magnitude", Some(cell), vec![], text));
            }
        }
        let because_quake: Vec<Link> = quake
            .map(|to| Link {
                to,
                how: How::Because,
            })
            .into_iter()
            .collect();
        let mut slides = 0u32;
        let mut first_slide = None;
        for e in &w.events {
            match *e {
                WeatherEvent::FaultSlip {
                    offset_cm,
                    new_springs,
                } => {
                    let text = format!(
                        "the fault broke: the low side dropped {offset_cm} cm, {new_springs} new springs"
                    );
                    self.note(
                        day,
                        "fault slip",
                        "",
                        offset_cm as f64,
                        "cm",
                        None,
                        because_quake.clone(),
                        text,
                    );
                }
                WeatherEvent::Landslide { from, .. } => {
                    slides += 1;
                    first_slide.get_or_insert(from);
                }
                WeatherEvent::AshFall { tenths_mm } => {
                    let mm = tenths_mm as f64 / 10.0;
                    let text = format!("ash fell from a volcano beyond the land, {mm:.1} mm deep");
                    self.note(day, "ash fall", "", mm, "mm", None, vec![], text);
                }
                WeatherEvent::DustStorm { cells } => {
                    let causes = self.during(&[self.open.drought]);
                    let text = format!(
                        "the wind lifted dust off {} of bare ground",
                        ha_text(cells as f64 * cell_ha)
                    );
                    self.note(
                        day,
                        "dust storm",
                        "",
                        cells as f64 * cell_ha,
                        "ha",
                        None,
                        causes,
                        text,
                    );
                }
                _ => {}
            }
        }
        if slides > 0 {
            let text = if quake.is_some() {
                format!("{} slid, shaken by the quake", slopes_text(slides))
            } else {
                format!(
                    "{} slid, soaked by {rain3_mm:.0} mm of rain in three days",
                    slopes_text(slides)
                )
            };
            self.note(
                day,
                "landslide",
                "",
                slides as f64,
                "slides",
                first_slide,
                because_quake.clone(),
                text,
            );
        }

        // Cold: spells of days below freezing, the standing water frozen over, snow lying.
        let t = w.temperature as f64 / 10.0;
        self.spell(Slot::Cold, day, t < 0.0, -t, |c| {
            c.open(day, "cold spell", "", "°C below 0", None, vec![], "")
        });
        let water: Vec<usize> = ground
            .iter()
            .copied()
            .filter(|&i| land.water.kind[i] & crate::land::water::kind::POND != 0)
            .collect();
        if !water.is_empty() {
            let iced = water.iter().filter(|&&i| w.ice[i] > 0).count() as f64;
            let thick = water.iter().map(|&i| w.ice[i] as f64).fold(0.0, f64::max);
            let frozen = iced / water.len() as f64 >= FROZEN_SHARE;
            self.spell(Slot::Frozen, day, frozen, thick, |c| {
                let causes = c.during(&[c.open.cold.map(|s| s.id)]);
                c.open(day, "frozen over", "", "cm of ice", None, causes, "")
            });
        }
        let snowed =
            ground.iter().filter(|&&i| w.snow[i] >= 10).count() as f64 / ground.len().max(1) as f64;
        let snow_mm =
            ground.iter().map(|&i| w.snow[i] as f64).sum::<f64>() / ground.len().max(1) as f64;
        self.spell(Slot::Snow, day, snowed >= SNOWED_SHARE, snow_mm, |c| {
            c.open(day, "snow cover", "", "mm of water", None, vec![], "")
        });

        let Some(a) = a else { return };
        self.animals(day, a, &at);
    }

    fn animals(&mut self, day: u32, a: &Animals, at: &dyn Fn(u32) -> String) {
        let k = animals::SPECIES;
        if self.open.count.len() != k {
            self.open.count = vec![0; k];
            self.open.gone = vec![None; k];
            self.open.since = vec![None; k];
        }
        // The day's events, summed by species (and cause).
        let mut born = vec![(0u32, None); k];
        let mut died: BTreeMap<(usize, &'static str), (u32, Cause, u32)> = BTreeMap::new();
        let mut last_out = vec![None::<Id>; k];
        for e in &a.events {
            match *e {
                AnimalEvent::Arrived {
                    species,
                    count,
                    cell,
                } => {
                    let s = species as usize;
                    let causes = match self.open.gone[s] {
                        Some((_, id)) => vec![Link {
                            to: id,
                            how: How::Because,
                        }],
                        None => vec![],
                    };
                    match self.open.gone[s].take() {
                        Some((gone, _)) if self.open.count[s] == 0 => {
                            let away = day - gone;
                            let text = format!(
                                "{} came back after {} away: {count} walked in at {}",
                                species.name(),
                                days_text(away),
                                at(cell)
                            );
                            self.note(
                                day,
                                "came back",
                                species.name(),
                                away as f64,
                                "days away",
                                Some(cell),
                                causes,
                                text,
                            );
                        }
                        _ => {
                            let text =
                                format!("{count} {} walked in at {}", species.name(), at(cell));
                            self.note(
                                day,
                                "arrived",
                                species.name(),
                                count as f64,
                                "animals",
                                Some(cell),
                                vec![],
                                text,
                            );
                        }
                    }
                }
                AnimalEvent::Left {
                    species,
                    count,
                    cell,
                } => {
                    let text = format!(
                        "{count} {} went off the land at {}",
                        species.name(),
                        at(cell)
                    );
                    let id = self.note(
                        day,
                        "left",
                        species.name(),
                        count as f64,
                        "animals",
                        Some(cell),
                        vec![],
                        text,
                    );
                    last_out[species as usize] = Some(id);
                }
                AnimalEvent::Born {
                    species,
                    count,
                    cell,
                } => {
                    let b = &mut born[species as usize];
                    b.0 += count as u32;
                    b.1.get_or_insert(cell);
                }
                AnimalEvent::Died {
                    species,
                    cause,
                    cell,
                    ..
                } => {
                    let d = died
                        .entry((species as usize, cause.key()))
                        .or_insert((0, cause, cell));
                    d.0 += 1;
                }
                AnimalEvent::Hunted { .. } => {}
            }
        }
        for (s, &(n, cell)) in born.iter().enumerate() {
            if n > 0 {
                let name = animals::ALL_SPECIES[s].name();
                let causes = self.hard_times();
                self.note(
                    day,
                    "born",
                    name,
                    n as f64,
                    "young",
                    cell,
                    causes,
                    format!("{n} {name} born"),
                );
            }
        }
        for (&(s, why), &(n, cause, cell)) in &died {
            let name = animals::ALL_SPECIES[s].name();
            let causes = match cause {
                Cause::Fire => self
                    .open
                    .fire
                    .or_else(|| self.last_of("fire", day))
                    .map(|to| Link {
                        to,
                        how: How::Because,
                    })
                    .into_iter()
                    .collect(),
                Cause::Starved | Cause::Thirst => self.hard_times(),
                _ => vec![],
            };
            let id = self.note(
                day,
                "died",
                format!("{name}, {why}"),
                n as f64,
                "animals",
                Some(cell),
                causes,
                format!("{n} {name} died: {why} (first at {})", at(cell)),
            );
            last_out[s] = Some(id);
        }
        // A species gone from the land, or back on it.
        for (s, &species) in animals::ALL_SPECIES.iter().enumerate() {
            let now = a.animals(species);
            let was = self.open.count[s];
            if was == 0 && now > 0 {
                self.open.since[s] = Some(day);
            }
            if was > 0 && now == 0 {
                let stayed = day - self.open.since[s].take().unwrap_or(day);
                let causes = last_out[s]
                    .map(|to| Link {
                        to,
                        how: How::Because,
                    })
                    .into_iter()
                    .collect();
                let id = self.note(
                    day,
                    "gone",
                    species.name(),
                    stayed as f64,
                    "days on the land",
                    None,
                    causes,
                    format!(
                        "the last {} were gone from the land, after {} on it",
                        species.name(),
                        days_text(stayed)
                    ),
                );
                self.open.gone[s] = Some((day, id));
            }
            self.open.count[s] = now;
        }
    }

    /// The hard times going on now: drought, snow, a cold spell.
    fn hard_times(&self) -> Vec<Link> {
        self.during(&[
            self.open.drought,
            self.open.snow.map(|s| s.id),
            self.open.cold.map(|s| s.id),
        ])
    }

    /// Links to those of `ids` still going on.
    fn during(&self, ids: &[Option<Id>]) -> Vec<Link> {
        ids.iter()
            .flatten()
            .filter(|&&to| self.get(to).end.is_none())
            .map(|&to| Link {
                to,
                how: How::During,
            })
            .collect()
    }

    /// One day of a spell: `holds` says whether it holds today, `size` how big it is today (the
    /// spell keeps its biggest). `start` opens its entry on the first day.
    fn spell(
        &mut self,
        slot: Slot,
        day: u32,
        holds: bool,
        size: f64,
        start: impl FnOnce(&mut Self) -> Id,
    ) {
        match (*slot.of(&mut self.open), holds) {
            (None, true) => {
                let id = start(self);
                self.entries[id as usize].size = size;
                *slot.of(&mut self.open) = Some(Spell {
                    id,
                    last: day,
                    held: 1,
                });
            }
            (Some(mut s), true) => {
                let e = &mut self.entries[s.id as usize];
                e.size = e.size.max(size);
                s.last = day;
                s.held += 1;
                *slot.of(&mut self.open) = Some(s);
            }
            (Some(s), false) if day - s.last >= slot.grace() => {
                *slot.of(&mut self.open) = None;
                self.end_spell(s, "");
            }
            _ => {}
        }
    }

    fn end_spell(&mut self, s: Spell, more: &str) {
        let size = self.get(s.id).size;
        let e = self.get(s.id);
        let (days, held) = (s.last - e.day + 1, s.held);
        let text = match e.kind {
            "flood" => format!(
                "{}, rising up to {size:.0} cm; over the banks {held} of {}",
                e.text,
                days_text(days)
            ),
            "cold spell" => format!(
                "cold spell of {}, {held} of them below freezing, the coldest {:.1} °C",
                days_text(days),
                -size
            ),
            "frozen over" => {
                format!(
                    "the standing water lay frozen over for {}, ice up to {size:.0} cm",
                    days_text(days)
                )
            }
            "snow cover" => format!(
                "snow lay on the land for {}, at most {size:.0} mm of water in it",
                days_text(days)
            ),
            _ => e.text.clone(),
        };
        self.close(s.id, s.last, size);
        self.entries[s.id as usize].text = format!("{text}{more}");
    }

    /// The latest entry of `kind` that ended on `day` (an episode that closed today).
    fn last_of(&self, kind: &str, day: u32) -> Option<Id> {
        self.entries
            .iter()
            .rev()
            .take_while(|e| e.day + 30 >= day)
            .find(|e| e.kind == kind && e.end == Some(day))
            .map(|e| e.id)
    }

    /// Close whatever is still going on, as of the last day watched (at the end of a run).
    pub fn finish(&mut self) {
        const STILL: &str = " (still going at the end)";
        let day = self.last_day;
        let open = std::mem::take(&mut self.open);
        for s in [open.flood, open.cold, open.frozen, open.snow]
            .into_iter()
            .flatten()
        {
            self.end_spell(s, STILL);
        }
        if let Some(id) = open.drought {
            let days = day - self.get(id).day;
            self.close(id, day, days as f64);
            self.entries[id as usize].text = format!("drought, {days} days{STILL}");
        }
        if let Some(id) = open.fire {
            let e = self.get(id);
            let (ha, days) = (e.size, day - e.day + 1);
            self.close(id, day, ha);
            self.entries[id as usize].text = format!(
                "fire burned {} over {}{STILL}",
                ha_text(ha),
                days_text(days)
            );
        }
        self.open = Open {
            count: open.count,
            gone: open.gone,
            since: open.since,
            ..Default::default()
        };
    }

    /// The chronicle as plain text: the entries that stand out, each with what led to it.
    pub fn text(&self, title: &str) -> String {
        use std::fmt::Write;
        let mut s = String::new();
        let first = self.first_day.unwrap_or(0);
        let days = self.last_day.saturating_sub(first) + 1;
        // A notable entry shown as the cause of a later notable one that same day is shown there
        // only.
        let all: Vec<&Entry> = self.notable().collect();
        let shown_below: std::collections::BTreeSet<Id> = all
            .iter()
            .flat_map(|e| {
                self.trace(e.id)
                    .into_iter()
                    .filter(move |&(c, _, _)| self.get(c).day == e.day)
                    .map(|(c, _, _)| c)
            })
            .collect();
        let notable: Vec<&Entry> = all
            .iter()
            .copied()
            .filter(|e| !shown_below.contains(&e.id))
            .collect();
        let _ = writeln!(s, "{title}");
        let _ = writeln!(
            s,
            "{} days watched ({:.1} years). {} things recorded; {} stand out (rarer than 1 in {}).",
            days,
            days as f64 / YEAR_DAYS,
            self.entries.len(),
            all.len(),
            NOTABLE_BITS.exp2() as u32
        );
        let _ = writeln!(
            s,
            "Rarity is counted against this world's own history up to that day, so the first years score low.\n"
        );
        for e in notable {
            let r = e.rarity.unwrap_or_default();
            let record = if r.record { ", the biggest yet" } else { "" };
            let _ = writeln!(
                s,
                "{}  1 in {}{record}  {}",
                when(e.day),
                one_in_text(r.one_in()),
                e.text
            );
            for (c, how, depth) in self.trace(e.id) {
                let ce = self.get(c);
                let _ = writeln!(
                    s,
                    "{:indent$}{:<8} {}  {}",
                    "",
                    how.word(),
                    when(ce.day),
                    ce.text,
                    indent = 4 * depth
                );
            }
        }
        let mut kinds: BTreeMap<&str, (u32, u32)> = BTreeMap::new();
        for e in &self.entries {
            let k = kinds.entry(e.kind).or_default();
            k.0 += 1;
            k.1 += e.notable() as u32;
        }
        let _ = writeln!(s, "\nAll entries by kind (recorded, standing out):");
        for (k, (n, m)) in kinds {
            let _ = writeln!(s, "  {k:<16} {n:>6} {m:>4}");
        }
        s
    }

    /// One entry per line, as JSON.
    pub fn json_lines(&self) -> String {
        let mut s = String::new();
        for e in &self.entries {
            let r = e.rarity.unwrap_or_default();
            let causes: Vec<String> = e
                .causes
                .iter()
                .map(|l| format!("{{\"to\":{},\"how\":\"{}\"}}", l.to, l.how.word()))
                .collect();
            s.push_str(&format!(
                "{{\"id\":{},\"day\":{},\"end\":{},\"kind\":{},\"subject\":{},\"size\":{:.3},\"unit\":{},\"cell\":{},\"causes\":[{}],\"bits\":{:.3},\"before\":{},\"record\":{},\"text\":{}}}\n",
                e.id,
                e.day,
                e.end.map_or("null".into(), |d| d.to_string()),
                json_str(e.kind),
                json_str(&e.subject),
                e.size,
                json_str(e.unit),
                e.cell.map_or("null".into(), |c| c.to_string()),
                causes.join(","),
                r.bits(),
                r.before,
                r.record,
                json_str(&e.text),
            ));
        }
        s
    }
}

/// How rare one entry of size `size` is, given the sizes of the same kind before it and the years
/// watched so far.
///
/// How often: the yearly rate is (past + 1/2) / (years + 1) (half an event in a year before
/// anything is seen), and a year with at least one is 1 - e^-rate likely. How big: the share of
/// past ones at least this big (within [`SAME_SIZE`]), (k + 1/2) / (past + 1).
fn score(past: &[f64], size: f64, years: f64) -> Rarity {
    let n = past.len() as f64;
    let rate = (n + 0.5) / (years + 1.0);
    let p_year = 1.0 - (-rate).exp();
    let k = past
        .iter()
        .filter(|&&s| s >= size - SAME_SIZE * size.abs())
        .count() as f64;
    let p_size = (k + 0.5) / (n + 1.0);
    Rarity {
        often_bits: -p_year.log2(),
        size_bits: -p_size.log2(),
        before: past.len() as u32,
        record: past.len() >= 3 && k == 0.0,
    }
}

/// "Year 3, day 140".
pub fn when(day: u32) -> String {
    let y = day / YEAR_DAYS as u32;
    format!("year {:>2} day {:>3}", y + 1, day % YEAR_DAYS as u32 + 1)
}

fn slopes_text(n: u32) -> String {
    if n == 1 {
        "a slope".into()
    } else {
        format!("{n} slopes")
    }
}

fn days_text(days: u32) -> String {
    if days == 1 {
        "1 day".into()
    } else {
        format!("{days} days")
    }
}

fn ha_text(ha: f64) -> String {
    if ha >= 10.0 {
        format!("{ha:.0} ha")
    } else {
        format!("{ha:.2} ha")
    }
}

fn one_in_text(v: f64) -> String {
    if v >= 1e6 {
        format!("{:.1}M", v / 1e6)
    } else if v >= 1e4 {
        format!("{:.0}k", v / 1e3)
    } else {
        format!("{v:.0}")
    }
}

fn json_str(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rarer_and_bigger_score_higher() {
        // A first one scores low: nothing is known yet.
        let first = score(&[], 10.0, 1.0);
        assert!(first.bits() < NOTABLE_BITS);
        // Common, ordinary size: almost nothing.
        let past: Vec<f64> = (0..200).map(|i| (i % 10) as f64).collect();
        let common = score(&past, 5.0, 10.0);
        assert!(common.bits() < 2.0, "{common:?}");
        // Common kind, but bigger than all 200 before it: stands out, and is a record.
        let big = score(&past, 50.0, 10.0);
        assert!(big.bits() > 7.0 && big.record, "{big:?}");
        // Seen once in 30 years: rare by how often alone.
        let rare = score(&[3.0], 3.0, 30.0);
        assert!(rare.often_bits > 4.0, "{rare:?}");
    }

    #[test]
    fn traces_causes_nearest_first() {
        let mut c = Chronicle::new();
        let drought = c.open(0, "drought", "", "days", None, vec![], "drought");
        let strike = c.note(
            5,
            "lightning fire",
            "",
            30.0,
            "days dry",
            None,
            vec![Link {
                to: drought,
                how: How::During,
            }],
            "lightning",
        );
        let fire = c.note(
            6,
            "fire",
            "",
            40.0,
            "ha",
            None,
            vec![Link {
                to: strike,
                how: How::Because,
            }],
            "fire",
        );
        let dead = c.note(
            6,
            "died",
            "zebra, fire",
            3.0,
            "animals",
            None,
            vec![
                Link {
                    to: fire,
                    how: How::Because,
                },
                Link {
                    to: drought,
                    how: How::During,
                },
            ],
            "3 zebra died",
        );
        let t = c.trace(dead);
        let ids: Vec<Id> = t.iter().map(|x| x.0).collect();
        assert_eq!(ids, vec![fire, strike, drought]);
        assert_eq!(t[0].2, 1);
        assert_eq!(t[1].2, 2);
        c.close(drought, 20, 20.0);
        assert!(c.get(drought).rarity.is_some());
    }

    fn cold_land(seed: u64) -> we_core::prelude::Sim<we_core::prelude::NoGame> {
        use crate::land::{LandConfig, LandPlugin};
        use crate::weather::{Calendar, WeatherPlugin};
        we_core::prelude::SimBuilder::new(seed)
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
            .build()
    }

    #[test]
    fn a_cold_land_keeps_its_winters_and_watching_changes_nothing() {
        let years = 4;
        let mut watched = cold_land(3);
        let mut c = Chronicle::new();
        for _ in 0..crate::weather::DAYS_PER_YEAR * years {
            watched.step();
            let w = watched.world();
            c.day(w.resource::<Land>(), w.resource::<Weather>(), None);
        }
        c.finish();
        let mut alone = cold_land(3);
        for _ in 0..crate::weather::DAYS_PER_YEAR * years {
            alone.step();
        }
        assert_eq!(watched.state_hash(), alone.state_hash());

        let spells = c.entries.iter().filter(|e| e.kind == "cold spell").count();
        assert!(
            spells >= years as usize,
            "{spells} cold spells in {years} years"
        );
        assert!(c.entries.iter().any(|e| e.kind == "snow cover"));
        for e in &c.entries {
            assert!(e.end.is_some() && e.rarity.is_some(), "left open: {e:?}");
            assert!(!e.text.is_empty(), "no words: {e:?}");
            for l in &e.causes {
                assert!(
                    l.to < e.id && c.get(l.to).day <= e.day,
                    "cause after: {e:?}"
                );
            }
        }
        let text = c.text("test");
        assert!(text.contains("cold spell"), "{text}");
    }
}
