//! Shared world simulation plugins. Terrain, climate, ecology, people, minds and the rest land
//! here one plugin at a time. For now there is one placeholder, [`drift::Drift`], that exists to
//! exercise the tick loop, the random streams and the state hash.

pub mod ash;
pub mod cell;
pub mod chronicle;
pub mod drift;
pub mod fault;
pub mod land;
pub mod life;
pub mod weather;
