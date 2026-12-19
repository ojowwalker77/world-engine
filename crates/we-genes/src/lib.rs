//! Inheritance for people (and later any kind that breeds): a small genome passed on from two
//! parents, the body, temperament and inclinations it shapes, the feelings temperament tunes,
//! and a small inherited tuning layer for a shared learned brain.
//!
//! - [`genome`]: genes in two copies, how a child gets them, mutation, hidden weaknesses and
//!   inbreeding.
//! - [`traits`]: what genes and growing up make of a person, and how temperament changes what
//!   they feel.
//! - [`band`]: a stand-in band living generation by generation, to test the gene pool alone.
//! - [`report`]: the gene pool report (`cargo run -p we-genes --release -- --report DIR`).

pub mod band;
pub mod genome;
pub mod report;
pub mod traits;

#[cfg(test)]
mod tests;
