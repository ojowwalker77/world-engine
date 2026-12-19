//! Life on the land, built on top of it: it reads the rock, soil, water, climate and weather,
//! and the land never reads it back (except for what fire has to burn).
//!
//! Plants ([`plants`]) and the animals that walk in to eat them and each other ([`animals`]);
//! [`tally`] counts what happens to them for the balance report.

pub mod animals;
pub mod people;
pub mod plants;
pub mod tally;
