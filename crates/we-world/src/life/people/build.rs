//! What a person is born with: the handful of numbers in which one body differs from another.
//!
//! Every field is a multiplier (or an offset) on the average person, so `Build::default()` is the
//! body the numbers in [`super::body`] describe. Whatever decides a person's make-up (inheritance
//! from two parents, chance) fills a `Build` once at birth; the body only reads it. Nothing in
//! the body ever writes it back.

/// One person's make-up. `Build::default()` is the average body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Build {
    /// Grown height against the average for the sex, ×. A taller body is heavier, has more
    /// skin to lose heat through and burns more.
    pub size: f32,
    /// Resting metabolic rate against what weight, sex and age predict, ×. People of the
    /// far north run 3-19% above the prediction (Leonard et al. 2002); within one population
    /// the spread is about ±8% (Johnstone et al. 2005).
    pub metabolism: f32,
    /// How much heat the skin and muscle hold in when the vessels close in the cold, ×
    /// (before fat is added on top).
    pub cold_skin: f32,
    /// How hard the body can shiver, ×.
    pub shiver: f32,
    /// How much it can sweat, ×.
    pub sweat: f32,
    /// How readily spare food is laid down as fat rather than burnt off, ×.
    pub fat_store: f32,
    /// How much sleep it needs, ×: above 1 sleep pressure builds faster while awake.
    pub sleep_need: f32,
    /// When in the day its body clock runs, hours: positive is a late riser, negative an
    /// early one. People spread over about ±2 hours (Roenneberg et al. 2007).
    pub chronotype_h: f32,
    /// How fast a child grows when fed, ×.
    pub growth: f32,
    /// How fast the body ages past its prime, ×: frailty, fading strength, death of old age.
    pub ageing: f32,
    /// How well it fights off illness, ×: divides the odds that an illness kills.
    pub immunity: f32,
    /// How readily a woman conceives, ×.
    pub fertility: f32,
    /// Muscle strength, ×.
    pub strength: f32,
    /// Endurance, ×: the sugar its muscles store for long work and shivering.
    pub endurance: f32,
}

impl Default for Build {
    fn default() -> Self {
        Self {
            size: 1.0,
            metabolism: 1.0,
            cold_skin: 1.0,
            shiver: 1.0,
            sweat: 1.0,
            fat_store: 1.0,
            sleep_need: 1.0,
            chronotype_h: 0.0,
            growth: 1.0,
            ageing: 1.0,
            immunity: 1.0,
            fertility: 1.0,
            strength: 1.0,
            endurance: 1.0,
        }
    }
}
