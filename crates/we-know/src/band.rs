//! Know-how living in a band, year by year.
//!
//! This rides on the stand-in band from `we-genes` (who is born, pairs and dies) and adds what
//! each person knows how to do. In the world, doing the work will be the sim's business (a
//! person fishes when their brain sends them to the shore); here every grown person who knows a
//! craft is taken to practise it, so know-how can be tuned for centuries in a blink before it is
//! wired into living bodies.
//!
//! Each year, after the band has lived it:
//!
//! - doing: a grown person who knows a craft gets better at it, faster with a gift for it and
//!   with diligence, slower the better they already are;
//! - finding out alone: a grown person who has never seen a craft may, rarely, work it out
//!   (more often if curious);
//! - watching: anyone from age three picks some up from the best grown hand at it, more with
//!   more hands to watch and with curiosity, never past the one they watch;
//! - being taught: a child from five to sixteen is taught by the better of their living
//!   parents, or, if neither knows, a little by the band's best; patient teachers and diligent
//!   children do better.
//!
//! All learning in a year reads what everyone knew at its start, so the order people are taken
//! in never matters. Know-how dies with the person; a craft whose last holder dies is lost.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use we_core::rng::Rng;
use we_genes::band::{Band, GROWN, Person, Rules};
use we_genes::genome::odds;
use we_genes::traits::{GIFTS, Trait};

use crate::{CRAFT_COUNT, CRAFTS, Craft, KNOWS, Know, MASTER, SKILLED};

/// Share of the way to their best a grown person closes in a year of doing a craft.
pub const DO_RATE: f32 = 0.12;
/// How good a person of usual make-up can get at a craft by doing it for life. A gift for it
/// and diligence raise it; mastery takes one or the other.
pub const REACH: f32 = 0.8;
/// Share of the way to the best hand's level a watcher closes in a year.
pub const WATCH_RATE: f32 = 0.06;
/// Watching gives the gist, not the craft: no one gets past this level by watching alone.
pub const WATCH_CAP: f32 = 0.3;
/// Share of their level a grown person loses each year at a craft they no longer do.
pub const FADE: f32 = 0.04;
/// Crafts a grown person can make their trade. Everyone keeps a fire.
pub const TRADES: [Craft; 3] = [Craft::Wood, Craft::Fish, Craft::Plant];
/// Share of the band's hands each trade wants.
pub fn need(c: Craft) -> f32 {
    match c {
        Craft::Fire => 0.0,
        Craft::Wood => 0.3,
        Craft::Fish => 0.45,
        Craft::Plant => 0.25,
    }
}
/// How much a trade short of hands pulls someone coming of age toward it, against what they
/// already know.
pub const NEED_PULL: f32 = 0.5;
/// Age from which a child watches and picks things up.
pub const WATCHES_FROM: u32 = 3;
/// Hands at a craft it takes to watch it fully; fewer give less to watch.
pub const HANDS_TO_WATCH: f32 = 3.0;
/// Share of the way to the teacher's level a child closes in a year.
pub const TEACH_RATE: f32 = 0.2;
/// Ages a child is taught.
pub const TAUGHT_FROM: u32 = 5;
/// How much of a parent's teaching a child gets from the band's best when no parent knows.
pub const FROM_THE_BAND: f32 = 0.4;
/// Years a craft must be held well by the band, without a break, to be a tradition: about
/// three generations.
pub const TRADITION_YEARS: u32 = 45;
/// Masters in a row in one family line, the person included, before they can be put forward
/// to lead.
pub const LINE_OF_MASTERS: u32 = 3;
/// Youngest age a master can be put forward to lead.
pub const LEADER_AGE: u32 = 25;

/// Which ways of learning are open.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Ways {
    pub watch: bool,
    pub teach: bool,
    pub find_alone: bool,
}

impl Ways {
    /// Every way open.
    pub const ALL: Ways = Ways {
        watch: true,
        teach: true,
        find_alone: true,
    };
    /// Only doing and finding out alone: know-how never passes from one head to another.
    pub const ALONE: Ways = Ways {
        watch: false,
        teach: false,
        find_alone: true,
    };
}

/// One person in the band's memory of who was whose child and who mastered what.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Line {
    pub mother: Option<u32>,
    pub father: Option<u32>,
    pub mastered: [bool; CRAFT_COUNT],
}

/// A band and what its people know.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KnowingBand {
    pub band: Band,
    /// By person id; only the living.
    pub know: BTreeMap<u32, Know>,
    /// Each grown person's trade, by person id; only the living.
    pub trade: BTreeMap<u32, Craft>,
    /// Everyone who ever lived here, by id: parents and the crafts they mastered.
    pub line: BTreeMap<u32, Line>,
    pub ways: Ways,
    pub rules: Rules,
    /// Year since which someone alive has held each craft well, without a break.
    pub held_since: [Option<u32>; CRAFT_COUNT],
    /// Year each craft was last lost (no one alive knew it), if ever.
    pub lost_in: [Option<u32>; CRAFT_COUNT],
    /// Times each craft was lost.
    pub losses: [u32; CRAFT_COUNT],
    /// Times each craft was found again by someone alone after being lost.
    pub found_again: [u32; CRAFT_COUNT],
    /// Whether someone alive knew each craft at the last mark.
    known: [bool; CRAFT_COUNT],
    rng: Rng,
}

impl KnowingBand {
    /// `n` founders who arrive knowing what settlers would: everyone can make a fire and work
    /// wood, about half fish well, and one knows how to plant.
    pub fn founders(n: usize, seed: u64, ways: Ways, rules: Rules) -> Self {
        let band = Band::founders(n, seed);
        // A stream of its own, so the band lives the same life whatever its people learn.
        let mut rng = Rng::from_seed(seed ^ 0x6b6e_6f77_2d68_6f77);
        let mut know = BTreeMap::new();
        let planter = rng.below(n.max(1) as u32) as usize;
        for (i, p) in band.people.iter().enumerate() {
            let mut k = Know::default();
            k.0[Craft::Fire as usize] = 0.5 + 0.3 * rng.unit_f32();
            k.0[Craft::Wood as usize] = 0.4 + 0.3 * rng.unit_f32();
            if rng.below(2) == 0 {
                k.0[Craft::Fish as usize] = 0.6 + 0.25 * rng.unit_f32();
            }
            if i == planter {
                k.0[Craft::Plant as usize] = 0.5 + 0.2 * rng.unit_f32();
            }
            know.insert(p.id, k);
        }
        let planter_id = band.people.get(planter).map(|p| p.id);
        let mut b = Self {
            band,
            know,
            trade: BTreeMap::new(),
            line: BTreeMap::new(),
            ways,
            rules,
            held_since: [None; CRAFT_COUNT],
            lost_in: [None; CRAFT_COUNT],
            losses: [0; CRAFT_COUNT],
            found_again: [0; CRAFT_COUNT],
            known: [false; CRAFT_COUNT],
            rng,
        };
        // The one who knows how to plant came to plant.
        if let Some(id) = planter_id {
            b.trade.insert(id, Craft::Plant);
        }
        b.choose_trades();
        b.mark();
        b
    }

    pub fn year(&self) -> u32 {
        self.band.year
    }

    /// What a living person knows.
    pub fn of(&self, id: u32) -> Know {
        self.know.get(&id).copied().unwrap_or_default()
    }

    /// Live one year: the band's year, then what its people learned.
    pub fn live_year(&mut self) {
        self.band.live_year(self.rules);
        // The dead take what they knew; newcomers know nothing yet.
        let alive: Vec<u32> = self.band.people.iter().map(|p| p.id).collect();
        self.know.retain(|id, _| alive.binary_search(id).is_ok());
        self.trade.retain(|id, _| alive.binary_search(id).is_ok());
        for &id in &alive {
            self.know.entry(id).or_default();
        }
        self.learn();
        self.choose_trades();
        self.mark();
    }

    /// Live `years` years.
    pub fn live(&mut self, years: u32) {
        for _ in 0..years {
            self.live_year();
        }
    }

    fn learn(&mut self) {
        let before = self.know.clone();
        let people = &self.band.people;
        // The best grown hand at each craft and how many grown hands there are, at the start of
        // the year.
        let mut best = [0.0f32; CRAFT_COUNT];
        let mut best_who = [None::<u32>; CRAFT_COUNT];
        let mut hands = [0usize; CRAFT_COUNT];
        for p in people.iter().filter(|p| p.age >= GROWN) {
            let k = before[&p.id];
            for c in CRAFTS {
                let l = k.level(c);
                if l >= KNOWS {
                    hands[c as usize] += 1;
                }
                if l > best[c as usize] {
                    best[c as usize] = l;
                    best_who[c as usize] = Some(p.id);
                }
            }
        }
        let find = |id: u32| people.binary_search_by_key(&id, |p| p.id).ok();
        for p in people {
            let own = before[&p.id];
            let curious = p.traits.temperament(Trait::Curiosity);
            let diligent = p.traits.temperament(Trait::Diligence);
            let mut new = own;
            for c in CRAFTS {
                let i = c as usize;
                let l = own.level(c);
                let head = head_start(p, c);
                let mut gain = 0.0;
                let does =
                    p.age >= GROWN && (c == Craft::Fire || self.trade.get(&p.id) == Some(&c));
                if p.age >= GROWN && !does {
                    gain -= FADE * l;
                }
                if does {
                    if l >= KNOWS {
                        let reach = (REACH + 0.06 * gifts(p, c) + 0.06 * diligent).min(1.0);
                        gain += DO_RATE * (reach - l).max(0.0) * head * (1.0 + 0.3 * diligent);
                    } else if self.ways.find_alone
                        && odds(&mut self.rng, c.found_alone() * (1.0 + curious))
                    {
                        gain += KNOWS - l;
                    }
                }
                if self.ways.watch && p.age >= WATCHES_FROM && best_who[i] != Some(p.id) {
                    let seen = (hands[i] as f32 / HANDS_TO_WATCH).min(1.0);
                    gain += WATCH_RATE
                        * (best[i].min(WATCH_CAP) - l).max(0.0)
                        * seen
                        * (1.0 + 0.5 * curious)
                        * head;
                }
                if self.ways.teach && (TAUGHT_FROM..GROWN).contains(&p.age) {
                    // The better of the living parents who know it, else the band's best.
                    let parent = [p.mother, p.father]
                        .into_iter()
                        .flatten()
                        .filter_map(|id| find(id).map(|j| &people[j]))
                        .map(|t| (before[&t.id].level(c), t))
                        .filter(|(tl, _)| *tl >= KNOWS)
                        .max_by(|a, b| a.0.total_cmp(&b.0));
                    let teacher = match parent {
                        Some((tl, t)) => Some((tl, t, 1.0)),
                        None => best_who[i]
                            .filter(|_| best[i] >= SKILLED)
                            .and_then(find)
                            .map(|j| (best[i], &people[j], FROM_THE_BAND)),
                    };
                    if let Some((tl, t, share)) = teacher {
                        let patient = t.traits.temperament(Trait::Patience);
                        gain += TEACH_RATE
                            * share
                            * (tl - l).max(0.0)
                            * (1.0 + 0.3 * patient)
                            * (1.0 + 0.3 * diligent)
                            * head;
                    }
                }
                new.0[i] = (l + gain).clamp(0.0, 1.0);
            }
            self.know.insert(p.id, new);
        }
    }

    /// Everyone grown without a trade takes one: what they know best, pulled toward the trade
    /// the band is shortest of hands at. Kept for life.
    fn choose_trades(&mut self) {
        let grown: Vec<u32> = self
            .band
            .people
            .iter()
            .filter(|p| p.age >= GROWN)
            .map(|p| p.id)
            .collect();
        for id in grown {
            if self.trade.contains_key(&id) {
                continue;
            }
            let hands = (self.trade.len() + 1) as f32;
            let k = self.of(id);
            let p = &self.band.people[self
                .band
                .people
                .binary_search_by_key(&id, |p| p.id)
                .expect("alive")];
            let score = |c: Craft| {
                let have = self.trade.values().filter(|&&t| t == c).count() as f32 / hands;
                k.level(c) * head_start(p, c) + NEED_PULL * (need(c) - have)
            };
            let pick = TRADES
                .into_iter()
                .max_by(|&a, &b| score(a).total_cmp(&score(b)))
                .expect("trades");
            self.trade.insert(id, pick);
        }
    }

    /// Note which crafts are held well, which are gone, and which came back.
    fn mark(&mut self) {
        let year = self.band.year;
        for p in &self.band.people {
            let k = self.know[&p.id];
            let l = self.line.entry(p.id).or_insert(Line {
                mother: p.mother,
                father: p.father,
                mastered: [false; CRAFT_COUNT],
            });
            for c in CRAFTS {
                l.mastered[c as usize] |= k.level(c) >= MASTER;
            }
        }
        for c in CRAFTS {
            let i = c as usize;
            if self.skilled(c) == 0 {
                self.held_since[i] = None;
            } else if self.held_since[i].is_none() {
                self.held_since[i] = Some(year);
            }
            let known = self.knowers(c) > 0;
            if self.known[i] && !known {
                self.lost_in[i] = Some(year);
                self.losses[i] += 1;
            } else if !self.known[i] && known && self.lost_in[i].is_some() {
                // Nobody was left to learn it from: someone worked it out alone.
                self.found_again[i] += 1;
            }
            self.known[i] = known;
        }
    }

    /// Living people who can do a craft at all.
    pub fn knowers(&self, c: Craft) -> usize {
        self.know.values().filter(|k| k.knows(c)).count()
    }

    /// Living people who do a craft well.
    pub fn skilled(&self, c: Craft) -> usize {
        self.know.values().filter(|k| k.level(c) >= SKILLED).count()
    }

    /// Crafts someone alive can still do.
    pub fn crafts_known(&self) -> usize {
        CRAFTS.iter().filter(|&&c| self.knowers(c) > 0).count()
    }

    /// Whether a craft has been held well for [`TRADITION_YEARS`] without a break.
    pub fn tradition(&self, c: Craft) -> bool {
        self.held_since[c as usize].is_some_and(|y| self.band.year - y >= TRADITION_YEARS)
    }

    /// Masters in a row up one family line ending with this person (the person included),
    /// following whichever parent mastered the craft.
    pub fn masters_in_line(&self, id: u32, c: Craft) -> u32 {
        let Some(l) = self.line.get(&id) else {
            return 0;
        };
        if !l.mastered[c as usize] {
            return 0;
        }
        let up = [l.mother, l.father]
            .into_iter()
            .flatten()
            .map(|p| self.masters_in_line(p, c))
            .max()
            .unwrap_or(0);
        1 + up
    }

    /// Living people who could be put forward to lead: masters of a trade, old enough, whose
    /// family has mastered it [`LINE_OF_MASTERS`] generations in a row.
    pub fn leader_candidates(&self) -> Vec<(u32, Craft)> {
        let mut v = Vec::new();
        for p in self.band.people.iter().filter(|p| p.age >= LEADER_AGE) {
            for c in TRADES {
                if self.of(p.id).level(c) >= MASTER
                    && self.masters_in_line(p.id, c) >= LINE_OF_MASTERS
                {
                    v.push((p.id, c));
                }
            }
        }
        v
    }
}

/// Gift copies a person carries for the craft's inclination.
fn gifts(p: &Person, c: Craft) -> f32 {
    let g = GIFTS.iter().position(|&t| t == c.gift()).expect("a gift");
    p.traits.gifts[g] as f32
}

/// A head start from a gift for the craft: half again per gift copy.
fn head_start(p: &Person, c: Craft) -> f32 {
    1.0 + 0.5 * gifts(p, c)
}
