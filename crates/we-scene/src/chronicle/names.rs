//! Given names for the people, drawn from Old Norse names as they are written in English
//! translations of the sagas. A name follows from the person's id, their sex and the world
//! seed, so the same world always names the same people the same way.

use std::collections::{BTreeMap, BTreeSet};

use super::words::mix;

pub const MEN: [&str; 40] = [
    "Ari",
    "Asbjorn",
    "Atli",
    "Bard",
    "Bjarni",
    "Bjorn",
    "Bolli",
    "Einar",
    "Eirik",
    "Eyvind",
    "Gizur",
    "Glum",
    "Grim",
    "Gunnar",
    "Halfdan",
    "Hall",
    "Harald",
    "Hrafn",
    "Hrolf",
    "Ingolf",
    "Ketil",
    "Kolbein",
    "Leif",
    "Odd",
    "Olaf",
    "Onund",
    "Orm",
    "Ragnar",
    "Sigurd",
    "Skeggi",
    "Snorri",
    "Stein",
    "Svein",
    "Thorbjorn",
    "Thord",
    "Thorgeir",
    "Thorkel",
    "Thorstein",
    "Ulf",
    "Vemund",
];

pub const WOMEN: [&str; 40] = [
    "Alfhild",
    "Arnora",
    "Asa",
    "Asgerd",
    "Astrid",
    "Aud",
    "Bergthora",
    "Dalla",
    "Freydis",
    "Geirrid",
    "Gro",
    "Gudrun",
    "Gunnhild",
    "Gyda",
    "Hallgerd",
    "Hallveig",
    "Helga",
    "Herdis",
    "Hild",
    "Ingibjorg",
    "Ingrid",
    "Jorunn",
    "Katla",
    "Oddny",
    "Ragnhild",
    "Rannveig",
    "Sigrid",
    "Signy",
    "Solveig",
    "Steinunn",
    "Thora",
    "Thordis",
    "Thorgerd",
    "Thorhild",
    "Thorunn",
    "Thurid",
    "Ulfhild",
    "Una",
    "Vigdis",
    "Yngvild",
];

/// The names given so far. No two people get the same name until a list runs out (forty of
/// each sex); after that names come round again.
#[derive(Clone, Debug)]
pub struct Names {
    seed: u64,
    given: BTreeMap<u32, &'static str>,
    used: BTreeSet<&'static str>,
}

impl Names {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            given: BTreeMap::new(),
            used: BTreeSet::new(),
        }
    }

    /// The person's name, giving one if they have none yet. Each id starts at a place in the
    /// list set by the seed and takes the first name there not yet given.
    pub fn name(&mut self, id: u32, female: bool) -> &'static str {
        if let Some(n) = self.given.get(&id) {
            return n;
        }
        let list: &[&'static str] = if female { &WOMEN } else { &MEN };
        let start = (mix(self.seed ^ mix(id as u64 + 1)) % list.len() as u64) as usize;
        let name = (0..list.len())
            .map(|k| list[(start + k) % list.len()])
            .find(|n| !self.used.contains(n))
            .unwrap_or(list[start]);
        self.used.insert(name);
        self.given.insert(id, name);
        name
    }

    /// The person's name, if they have been given one.
    pub fn get(&self, id: u32) -> Option<&'static str> {
        self.given.get(&id).copied()
    }

    /// Every name given, by id.
    pub fn all(&self) -> impl Iterator<Item = (u32, &'static str)> + '_ {
        self.given.iter().map(|(&id, &n)| (id, n))
    }
}
