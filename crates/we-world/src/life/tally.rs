//! Counts for the balance report: who, what happened to them, why, and how many.
//!
//! Each kind of life turns its own events into tallies (for animals, [`AnimalEvent::tally`]), so a
//! runner can add them up by species and cause without knowing the species.
//!
//! [`AnimalEvent::tally`]: crate::life::animals::AnimalEvent::tally

/// What happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum What {
    /// Came onto the land from beyond it.
    Arrived,
    /// Went off the land, alive.
    Left,
    Born,
    Died,
}

impl What {
    pub fn name(self) -> &'static str {
        match self {
            What::Arrived => "arrived",
            What::Left => "left",
            What::Born => "born",
            What::Died => "died",
        }
    }
}

/// One count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tally {
    /// The species or kind, by its name in its traits table.
    pub who: &'static str,
    pub what: What,
    /// Why, in a word or two ("fire", "thirst", "stayed long enough"); empty when there is no
    /// reason to give.
    pub cause: &'static str,
    /// How many animals (or plants).
    pub n: u32,
}
