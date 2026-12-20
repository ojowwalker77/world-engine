//! What a view needs to show the people living on the land: where each one is at each hour and
//! what they are doing, the camp they keep, the ask they were given, and what happened to them
//! that day, in the order it happened.
//!
//! This is only the record. The people themselves live elsewhere (their bodies and brains are in
//! `we_world::life::people`); whatever runs them fills a [`PeopleDay`] for each day it lives.

use we_world::life::people::Death;
use we_world::life::people::mind::Task;

/// Where one person was at one hour, and what they were doing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PersonSpot {
    /// Stable for the person's whole life.
    pub id: u32,
    /// Hour of the day, 0..24.
    pub hour: u8,
    /// Where they stood, decimetres from the map's north-west corner (x east, y south).
    pub x_dm: u16,
    pub y_dm: u16,
    /// Where they were going, in the same units (the same as where they stood when not moving).
    /// A view walks them from one to the other through the hour and faces them that way.
    pub to_x_dm: u16,
    pub to_y_dm: u16,
    /// What they did once there.
    pub task: Task,
    /// They walked (or ran) part of the hour.
    pub walking: bool,
    pub running: bool,
    pub female: bool,
    /// Whole years.
    pub age: u8,
    /// Carrying wood, carrying food (more than a meal's worth).
    pub wood: bool,
    pub food: bool,
    /// Body condition, 0..=255 (255 well fed, near 0 starving).
    pub condition: u8,
    /// Too cold: shivering or worse.
    pub cold: bool,
    /// Asleep or unconscious, lying down.
    pub lying: bool,
    /// Which of the standing asks ([`Standing`]) they were called to, if any.
    pub heard: Option<u8>,
}

/// What a player can ask the people to do at a spot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AskKind {
    /// Bring wood to it.
    Wood,
    /// Bring food to it.
    Food,
    /// Build a roof on it.
    Build,
    /// Sow the ground around it.
    Sow,
}

impl AskKind {
    pub const ALL: [AskKind; 4] = [AskKind::Wood, AskKind::Food, AskKind::Build, AskKind::Sow];

    /// In plain words, as the player would say it.
    pub fn words(self) -> &'static str {
        match self {
            AskKind::Wood => "bring wood",
            AskKind::Food => "bring food",
            AskKind::Build => "build a roof",
            AskKind::Sow => "sow",
        }
    }
}

/// An ask standing at a spot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AskSpot {
    pub kind: AskKind,
    pub x_dm: u16,
    pub y_dm: u16,
}

/// Asks that can stand at once.
pub const ASKS_MAX: usize = 2;

/// The asks standing, oldest first.
pub type Standing = [Option<AskSpot>; ASKS_MAX];

/// What a new word from the player does to the asks standing: an ask of a kind already standing
/// moves it to the new spot; another fills a free place, or, with both taken, the oldest gives
/// way to it. `None` calls everyone back.
pub fn give(standing: &mut Standing, new: Option<AskSpot>) {
    let Some(new) = new else {
        *standing = [None; ASKS_MAX];
        return;
    };
    if let Some(same) = standing.iter_mut().flatten().find(|a| a.kind == new.kind) {
        *same = new;
    } else if let Some(free) = standing.iter_mut().find(|a| a.is_none()) {
        *free = Some(new);
    } else {
        standing.rotate_left(1);
        standing[ASKS_MAX - 1] = Some(new);
    }
}

/// One cell of the camp that holds something people made or laid down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CampSpot {
    /// Centre of the cell, decimetres from the map's north-west corner.
    pub x_dm: u16,
    pub y_dm: u16,
    /// Hours of the day a fire burned here, one bit per hour (bit 0 = midnight).
    pub fire_hours: u32,
    /// How much of a roof stands, 0..=255 (the boat's sail counts as half).
    pub roof: u8,
    /// The boat is drawn up here.
    pub boat: bool,
    /// Wood piled, kg.
    pub pile_kg: u16,
    /// Food stored, thousands of kcal.
    pub store_kkcal: u16,
    /// Share of the cell sown, 0..=255, and the crop's growth, 0..=255 (255 ripe).
    pub sown: u8,
    pub crop: u8,
}

/// Something that happened to the people, at an hour of a day.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PeopleEvent {
    pub hour: u8,
    /// Who it happened to, if one person.
    pub who: Option<u32>,
    pub what: PeopleWhat,
}

/// What happened.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PeopleWhat {
    /// The band came ashore at a spot (decimetres), this many of them.
    Landed {
        x_dm: u16,
        y_dm: u16,
        people: u32,
    },
    /// The player asked for something at a spot, or took the ask back (`None`).
    Asked(Option<AskSpot>),
    /// Someone died, and of what.
    Died(Death),
    /// A child was born to `who`.
    Born {
        child: u32,
    },
    /// A fire was lit where none burned that day.
    FireLit,
    /// The last fire went out.
    FireOut,
    /// A roof was finished.
    RoofDone,
    /// The first sowing of the year, and the first reaping.
    Sowed,
    Reaped,
    /// The first food put into a store.
    Stored,
    /// The store ran empty.
    StoreEmpty,
    /// Someone went to sleep hungry with no food left in reach (once a day at most per person).
    Hungry,
    /// Someone is too cold: shivering hard or worse (once a day at most per person).
    Cold,
    /// Someone fell ill, and got better.
    FellIll,
    Recovered,
}

/// One day of the people's lives, for views.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PeopleDay {
    /// Every person alive at each hour of the day, by hour then id.
    pub spots: Vec<PersonSpot>,
    /// The camp's cells, as they stood at the end of the day.
    pub camp: Vec<CampSpot>,
    /// The asks standing at the end of the day.
    pub asks: Standing,
    /// What happened, in order.
    pub events: Vec<PeopleEvent>,
    /// People alive at the end of the day.
    pub alive: u32,
}

impl PeopleDay {
    /// The spots of one hour.
    pub fn at(&self, hour: u8) -> impl Iterator<Item = &PersonSpot> {
        self.spots.iter().filter(move |s| s.hour == hour)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spots_of_one_hour() {
        let s = |id, hour| PersonSpot {
            id,
            hour,
            x_dm: 10,
            y_dm: 10,
            to_x_dm: 10,
            to_y_dm: 10,
            task: Task::Rest,
            walking: false,
            running: false,
            female: id % 2 == 0,
            age: 30,
            wood: false,
            food: false,
            condition: 200,
            cold: false,
            lying: false,
            heard: None,
        };
        let day = PeopleDay {
            spots: vec![s(0, 0), s(1, 0), s(0, 1)],
            ..Default::default()
        };
        assert_eq!(day.at(0).count(), 2);
        assert_eq!(day.at(1).count(), 1);
        assert_eq!(day.at(2).count(), 0);
    }

    #[test]
    fn a_new_ask_moves_fills_or_gives_way() {
        let a = |kind, x_dm| AskSpot {
            kind,
            x_dm,
            y_dm: 0,
        };
        let mut s: Standing = [None; ASKS_MAX];
        give(&mut s, Some(a(AskKind::Wood, 1)));
        assert_eq!(s, [Some(a(AskKind::Wood, 1)), None]);
        give(&mut s, Some(a(AskKind::Food, 2)));
        assert_eq!(s, [Some(a(AskKind::Wood, 1)), Some(a(AskKind::Food, 2))]);
        // The same kind moves.
        give(&mut s, Some(a(AskKind::Wood, 3)));
        assert_eq!(s, [Some(a(AskKind::Wood, 3)), Some(a(AskKind::Food, 2))]);
        // A third kind: the oldest gives way.
        give(&mut s, Some(a(AskKind::Sow, 4)));
        assert_eq!(s, [Some(a(AskKind::Food, 2)), Some(a(AskKind::Sow, 4))]);
        give(&mut s, None);
        assert_eq!(s, [None, None]);
    }
}
