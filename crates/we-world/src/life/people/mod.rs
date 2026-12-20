//! People: human bodies, and nothing that decides for them.
//!
//! A person is a body ([`body`]) with a make-up it was born with ([`build`]), living its life
//! from birth to death a day at a time ([`life`]). The body keeps
//! itself alive the way a real one does (burning food, losing water, holding its warmth,
//! needing sleep) and says what it feels and what it can still do. Where it goes, what it eats
//! and when it lies down are for whatever drives it: a learned brain ([`mind`]).

pub mod body;
pub mod born;
pub mod build;
pub mod life;
pub mod mind;

pub use body::{Act, Body, Death, Exposure, Feel};
pub use build::Build;
pub use life::{Illness, LifeEvent, Newborn, Pregnancy};
