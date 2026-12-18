//! How the world sounds. Recordings are supplied from outside; this crate decides which ones
//! play and how, from the sim. Nothing is picked per surface: sim values become each layer's
//! volume and pitch through the rules in `data/sounds.json`.
//!
//! - [`ground`]: what a foot meets on a cell, read from the land, the weather and the plants.
//! - [`walker`]: what is stepping: weight, how hard its feet are, how its gait falls.
//! - [`mix`]: the rules, and the mix of a sound's layers for a set of inputs.
//!
//! Sound only reads the world. It never writes back, so it cannot change a run or its replay.

pub mod ground;
pub mod mix;
pub mod walker;
