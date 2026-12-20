//! The settlers' game in the window: the band's session (`we-play`) followed hour by hour as
//! the clock runs, its day so far for the figures, and the chronicle for the panel.
//!
//! The session lives a couple of hours ahead of the clock (see `we_play::HOURS_AHEAD`), so an
//! ask placed now reaches the band within a few game hours. Hours are taken from it only once
//! the clock has reached them; what the band does is never shown before it is lived.
//!
//! The chronicle is told a day at a time. Within a day it is told again each hour from where
//! the last whole day left it, with the day so far, and only lines for hours already shown
//! are put on screen; the day is fixed into it once it is whole.

use std::sync::Arc;

use we_play::{Hour, Session};
use we_scene::Day;
use we_scene::chronicle::{Chronicle, Line, date};
use we_scene::people::{AskSpot, PeopleDay, Standing};

/// Chronicle lines kept for the panel.
pub const LINES_KEPT: usize = 5;

/// Where the band's hours come from: a running session, or a list for tests and stills.
pub trait Hours {
    fn next_hour(&mut self) -> Option<Hour>;
    fn ask(&mut self, ask: Option<AskSpot>);
}

impl Hours for Session {
    fn next_hour(&mut self) -> Option<Hour> {
        Session::next_hour(self)
    }
    fn ask(&mut self, ask: Option<AskSpot>) {
        Session::ask(self, ask)
    }
}

/// Hours lived beforehand (asks are ignored).
impl Hours for std::collections::VecDeque<Hour> {
    fn next_hour(&mut self) -> Option<Hour> {
        self.pop_front()
    }
    fn ask(&mut self, _: Option<AskSpot>) {}
}

pub struct Game<H: Hours> {
    hours: H,
    /// The next hour lived, taken from the session but not yet reached by the clock.
    waiting: Option<Hour>,
    /// Run day of `today`, and the day so far.
    today_d: u32,
    today: PeopleDay,
    /// `today` as shared with the figures; remade when an hour is added.
    shared: Option<Arc<PeopleDay>>,
    /// The chronicle up to the end of the last whole day, and the lines it told.
    chronicle: Chronicle,
    told: Vec<Line>,
    /// Lines told so far today (from a copy of `chronicle`), shown up to the clock's hour.
    today_lines: Vec<Line>,
    /// Today's lines already put on screen: they stay, even if a later telling of the day
    /// would leave them out for a weightier one.
    kept: Vec<Line>,
    /// What the panel shows, oldest first.
    pub lines: Vec<String>,
}

impl<H: Hours> Game<H> {
    pub fn new(hours: H, seed: u64) -> Self {
        Game {
            hours,
            waiting: None,
            today_d: 0,
            today: PeopleDay::default(),
            shared: None,
            chronicle: Chronicle::new(seed),
            told: Vec::new(),
            today_lines: Vec::new(),
            kept: Vec::new(),
            lines: Vec::new(),
        }
    }

    pub fn ask(&mut self, ask: Option<AskSpot>) {
        self.hours.ask(ask);
    }

    /// Take in every hour lived up to run day `d`, hour `hour` (the hour under way included).
    /// `world(d)` gives the world's day for run day `d`, for the chronicle; while it is not
    /// ready, the chronicle waits. Returns whether anything changed.
    pub fn advance(&mut self, d: u32, hour: f64, world: impl Fn(u32) -> Option<Day>) -> bool {
        let now = (d, hour.floor().clamp(0.0, 23.0) as u8);
        let mut changed = false;
        loop {
            if self.waiting.is_none() {
                self.waiting = self.hours.next_hour();
            }
            let Some(h) = self.waiting.take() else { break };
            if (h.d, h.hour) > now {
                self.waiting = Some(h);
                break;
            }
            if h.d != self.today_d && !self.today.spots.is_empty() {
                self.close_day(&world);
            }
            self.today_d = h.d;
            self.today.spots.retain(|s| s.hour != h.hour);
            self.today.spots.extend(h.spots);
            self.today.camp = h.camp;
            self.today.asks = h.asks;
            self.today.events.extend(h.events);
            self.today.alive = h.alive;
            changed = true;
        }
        if changed {
            self.shared = Some(Arc::new(self.today.clone()));
            if let Some(w) = world(self.today_d) {
                let mut c = self.chronicle.clone();
                self.today_lines = c.push(&w, Some(&self.today));
            }
        }
        for l in self
            .today_lines
            .iter()
            .filter(|l| (self.today_d, l.hour) <= now)
        {
            // A line told again with more in it (two pickers now) takes the old one's place.
            match self
                .kept
                .iter_mut()
                .find(|k| k.key == l.key && k.hour == l.hour)
            {
                Some(k) => *k = l.clone(),
                None => self.kept.push(l.clone()),
            }
        }
        self.kept.sort_by_key(|l| l.hour);
        let lines = self.panel_lines();
        if lines != self.lines {
            self.lines = lines;
            changed = true;
        }
        changed
    }

    fn close_day(&mut self, world: &impl Fn(u32) -> Option<Day>) {
        let mut lines = std::mem::take(&mut self.kept);
        if let Some(w) = world(self.today_d) {
            for l in self.chronicle.push(&w, Some(&self.today)) {
                match lines
                    .iter_mut()
                    .find(|k| k.key == l.key && k.hour == l.hour)
                {
                    Some(k) => *k = l,
                    None => lines.push(l),
                }
            }
        }
        lines.sort_by_key(|l| l.hour);
        self.told.extend(lines);
        self.today = PeopleDay::default();
        self.today_lines.clear();
    }

    fn panel_lines(&self) -> Vec<String> {
        let all: Vec<&Line> = self.told.iter().chain(&self.kept).collect();
        let from = all.len().saturating_sub(LINES_KEPT);
        all[from..]
            .iter()
            .map(|l| format!("{}. {}", date(l.day), l.text))
            .collect()
    }

    /// Whether the session has already lived past run day `d`, hour `hour`: every hour up to
    /// the clock is then in.
    pub fn caught_up(&self, d: u32, hour: f64) -> bool {
        let now = (d, hour.floor().clamp(0.0, 23.0) as u8);
        self.waiting.as_ref().is_some_and(|h| (h.d, h.hour) > now)
    }

    /// The name the chronicle gave a person, if it has seen them.
    pub fn name(&self, id: u32) -> Option<&'static str> {
        self.chronicle.name(id)
    }

    /// The asks standing now, as the band last heard them, oldest first.
    pub fn standing(&self) -> Standing {
        self.today.asks
    }

    /// The band's day so far, for the figures (none before the landing).
    pub fn people(&self, d: u32) -> Option<Arc<PeopleDay>> {
        (d == self.today_d).then(|| self.shared.clone()).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use we_play::{Config, run, world_days};
    use we_train::settlers::Valley;
    use we_world::life::people::mind;

    fn hours_of(days: &[PeopleDay]) -> VecDeque<Hour> {
        let mut out = VecDeque::new();
        for (d, day) in days.iter().enumerate() {
            for h in 0..24u8 {
                let spots: Vec<_> = day.at(h).copied().collect();
                if spots.is_empty() {
                    continue;
                }
                out.push_back(Hour {
                    d: d as u32,
                    day_of_year: 0,
                    hour: h,
                    spots,
                    camp: day.camp.clone(),
                    asks: day.asks,
                    events: day.events.iter().filter(|e| e.hour == h).copied().collect(),
                    alive: day.alive,
                });
            }
        }
        out
    }

    #[test]
    fn the_band_is_shown_only_as_far_as_the_clock_and_the_landing_is_told() {
        let c = Config {
            plant_years: 1,
            days: 3,
            ..Config::new(5, vec![0.0; mind::WEIGHTS])
        };
        let valley = Valley::grow(c.seed, c.plant_years);
        let days = run(&c, &valley, &[]);
        let world = world_days(&c, 3);
        let mut g = Game::new(hours_of(&days), c.seed);
        let w = |d: u32| world.get(d as usize).cloned();
        assert!(g.advance(0, 5.5, w));
        let today = g.people(0).expect("the first day so far");
        assert!(today.spots.iter().all(|s| s.hour <= 5));
        assert_eq!(today.at(5).count(), c.people);
        assert!(g.lines.iter().any(|l| l.contains("boat")), "{:?}", g.lines);
        // Nothing new until the clock moves on.
        assert!(!g.advance(0, 5.9, w));
        // The next day closes the first one.
        g.advance(1, 2.0, w);
        assert!(g.people(0).is_none());
        assert!(g.people(1).unwrap().spots.iter().all(|s| s.hour <= 2));
        assert!(
            g.lines.iter().any(|l| l.contains("boat")),
            "{:?} told {:?}",
            g.lines,
            g.told
        );
    }
}
