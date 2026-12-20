//! Traits: what a genome and a person's growing up make of their body, temperament and
//! inclinations, and how temperament changes what they feel.
//!
//! A trait's value is its genetic push ([`Genome::push`]) plus how the person grew up
//! ([`Grown`]), weighed so the share of its spread that comes from genes is the trait's
//! heritability, as measured in twin and family studies:
//!
//! - stature about 0.8 (Silventoinen et al. 2003, twins in eight countries);
//! - muscle strength about 0.5 (Zempo et al. 2017, meta-analysis of grip and leg strength);
//! - endurance (VO2max) about 0.5 (Bouchard et al. 1999, HERITAGE family study);
//! - fertility about 0.2 and lifespan about 0.15 (Kaplanis et al. 2018, 86 million in one
//!   family tree, put lifespan at 0.16; fertility from Kosova et al. 2010);
//! - personality about 0.4 (Vukasović and Bratko 2015, meta-analysis of 62 twin and family
//!   studies);
//! - cold tolerance, resistance to fever and eyesight: no clean measure; set at 0.4, 0.3, 0.6.
//!
//! Body traits come out as a multiple of the usual for a person (1 is the usual), spread by
//! each trait's real spread from one person to the next (coefficient of variation). Stature
//! varies about 4% (adults of one sex), grip strength about 20%, VO2max about 15%.
//!
//! Temperament comes out between -1 and 1, 0 the usual. It is never only a label for a brain to
//! read: [`Feelings`] turns it into how strongly the body feels fear, anger, tiredness from
//! work and loneliness, so whatever drives the person cannot ignore it.
//!
//! An inclination is a head start at learning one kind of work: how many gift copies the
//! person carries. One copy shows.

use serde::{Deserialize, Serialize};
use we_core::rng::Rng;

use crate::genome::{BODY_LOCI, GIFT_LOCI, Genome, MIND_LOCI, bell};

/// Everything genes shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Trait {
    // Body.
    Strength,
    Endurance,
    Stature,
    ColdTolerance,
    FeverResistance,
    Fertility,
    Lifespan,
    Eyesight,
    Metabolism,
    FatStore,
    HeatTolerance,
    SleepNeed,
    Chronotype,
    // Temperament.
    Boldness,
    Curiosity,
    Sociability,
    Diligence,
    Empathy,
    Temper,
    Patience,
    // Inclinations: a head start at learning a kind of work.
    Sea,
    Hearth,
    Craft,
    Healing,
    Lore,
    Hunt,
}

/// Body traits: the first in [`TRAITS`].
pub const BODY: usize = 13;
/// Temperaments: next after the body traits.
pub const MIND: usize = 7;

/// Every trait, in genome order.
pub const TRAITS: [Trait; BODY + MIND + 6] = [
    Trait::Strength,
    Trait::Endurance,
    Trait::Stature,
    Trait::ColdTolerance,
    Trait::FeverResistance,
    Trait::Fertility,
    Trait::Lifespan,
    Trait::Eyesight,
    Trait::Metabolism,
    Trait::FatStore,
    Trait::HeatTolerance,
    Trait::SleepNeed,
    Trait::Chronotype,
    Trait::Boldness,
    Trait::Curiosity,
    Trait::Sociability,
    Trait::Diligence,
    Trait::Empathy,
    Trait::Temper,
    Trait::Patience,
    Trait::Sea,
    Trait::Hearth,
    Trait::Craft,
    Trait::Healing,
    Trait::Lore,
    Trait::Hunt,
];

/// The inclinations.
pub const GIFTS: [Trait; 6] = [
    Trait::Sea,
    Trait::Hearth,
    Trait::Craft,
    Trait::Healing,
    Trait::Lore,
    Trait::Hunt,
];

impl Trait {
    pub fn name(self) -> &'static str {
        match self {
            Trait::Strength => "strength",
            Trait::Endurance => "endurance",
            Trait::Stature => "stature",
            Trait::ColdTolerance => "cold tolerance",
            Trait::FeverResistance => "fever resistance",
            Trait::Fertility => "fertility",
            Trait::Lifespan => "lifespan",
            Trait::Eyesight => "eyesight",
            Trait::Metabolism => "metabolism",
            Trait::FatStore => "fat store",
            Trait::HeatTolerance => "heat tolerance",
            Trait::SleepNeed => "sleep need",
            Trait::Chronotype => "body clock",
            Trait::Boldness => "boldness",
            Trait::Curiosity => "curiosity",
            Trait::Sociability => "sociability",
            Trait::Diligence => "diligence",
            Trait::Empathy => "empathy",
            Trait::Temper => "temper",
            Trait::Patience => "patience",
            Trait::Sea => "the sea",
            Trait::Hearth => "the hearth",
            Trait::Craft => "wood and iron",
            Trait::Healing => "healing",
            Trait::Lore => "song and lore",
            Trait::Hunt => "the hunt",
        }
    }

    pub fn is_body(self) -> bool {
        (self as usize) < BODY
    }

    pub fn is_gift(self) -> bool {
        (self as usize) >= BODY + MIND
    }

    /// Loci that push it.
    pub fn loci(self) -> usize {
        if self.is_body() {
            BODY_LOCI
        } else if self.is_gift() {
            GIFT_LOCI
        } else {
            MIND_LOCI
        }
    }

    /// Share of its spread that comes from genes (see the module notes for sources).
    pub fn heritability(self) -> f32 {
        match self {
            Trait::Stature => 0.8,
            Trait::Strength | Trait::Endurance => 0.5,
            Trait::Fertility => 0.2,
            Trait::Lifespan => 0.15,
            Trait::ColdTolerance => 0.4,
            Trait::FeverResistance => 0.3,
            Trait::Eyesight => 0.6,
            Trait::Metabolism | Trait::SleepNeed => 0.3,
            Trait::Chronotype => 0.5,
            _ => 0.4,
        }
    }

    /// For a body trait, how much it varies from person to person, as a share of the usual.
    pub fn body_spread(self) -> f32 {
        match self {
            Trait::Stature => 0.04,
            Trait::Strength => 0.2,
            Trait::Endurance => 0.15,
            Trait::Fertility => 0.2,
            Trait::Lifespan => 0.15,
            Trait::Metabolism => 0.08,
            Trait::SleepNeed => 0.1,
            _ => 0.15,
        }
    }
}

/// How a person grew up: the part of each trait that is not in their genes. Chance at birth,
/// then the elders' raising while small ([`Grown::raise`]). For an inclination it is how much
/// the child was raised to it (0 or 1), not chance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Grown(pub Vec<f32>);

/// How far raising a child to a body trait or temperament moves the part genes leave open, in
/// spreads of that part.
pub const RAISE: f32 = 1.0;

impl Grown {
    /// Chance alone, with the spread each trait's heritability leaves to it.
    pub fn by_chance(rng: &mut Rng) -> Self {
        Self(
            TRAITS
                .iter()
                .map(|&t| if t.is_gift() { 0.0 } else { bell(rng) })
                .collect(),
        )
    }

    /// Raise a child toward a trait. A body trait or temperament moves by [`RAISE`] whatever
    /// the genes, but the genes still set where it lands. An inclination only takes if the child
    /// carries a gift copy of it: no one can be raised into a gift they lack.
    pub fn raise(&mut self, t: Trait) {
        if t.is_gift() {
            self.0[t as usize] = 1.0;
        } else {
            self.0[t as usize] += RAISE;
        }
    }
}

/// A trait on a common scale: mean 0, spread 1 across people, its heritability from genes.
/// Inclinations are not on this scale; see [`Traits::gift`].
pub fn standard(g: &Genome, grown: &Grown, t: Trait) -> f32 {
    let h2 = t.heritability();
    // Genes have spread 1 by construction; the rest is weighed so genes are h2 of the whole.
    let rest = ((1.0 - h2) / h2).sqrt();
    (g.push(t) + grown.0[t as usize] * rest) * h2.sqrt()
}

/// What a person is, as far as genes and growing up go.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Traits {
    /// Body traits as a multiple of the usual (1), in [`TRAITS`] order (the first [`BODY`]).
    /// The body clock is not a multiple; see `clock_h`.
    pub body: [f32; BODY],
    /// When in the day the body clock runs, hours from the usual: positive a late riser.
    pub clock_h: f32,
    /// Temperament from -1 to 1, 0 the usual, in [`TRAITS`] order (the next [`MIND`]).
    pub temperament: [f32; MIND],
    /// Gift copies of each inclination, in [`GIFTS`] order.
    pub gifts: [u8; 6],
    /// Raised to each inclination as a child, in [`GIFTS`] order.
    pub raised: [bool; 6],
}

impl Traits {
    pub fn of(g: &Genome, grown: &Grown) -> Self {
        let body = std::array::from_fn(|i| {
            let t = TRAITS[i];
            (1.0 + standard(g, grown, t) * t.body_spread()).max(0.3)
        });
        let temperament = std::array::from_fn(|i| {
            let z = standard(g, grown, TRAITS[BODY + i]);
            z / (1.0 + z.abs())
        });
        let gifts = std::array::from_fn(|i| g.push(GIFTS[i]) as u8);
        let raised = std::array::from_fn(|i| grown.0[GIFTS[i] as usize] > 0.0);
        // A spread of 1: people spread over about two hours either way.
        let clock_h = standard(g, grown, Trait::Chronotype);
        Self {
            body,
            clock_h,
            temperament,
            gifts,
            raised,
        }
    }

    pub fn body(&self, t: Trait) -> f32 {
        assert!(t.is_body());
        self.body[t as usize]
    }

    pub fn temperament(&self, t: Trait) -> f32 {
        assert!(!t.is_body() && !t.is_gift());
        self.temperament[t as usize - BODY]
    }

    /// How much faster than usual this person learns a kind of work: a quarter faster for each
    /// gift copy, and a quarter more if they carry one and were raised to it.
    pub fn gift(&self, t: Trait) -> f32 {
        assert!(t.is_gift());
        let i = t as usize - BODY - MIND;
        let raised = if self.gifts[i] > 0 && self.raised[i] {
            0.25
        } else {
            0.0
        };
        1.0 + 0.25 * self.gifts[i] as f32 + raised
    }

    pub fn feelings(&self) -> Feelings {
        Feelings::of(self)
    }
}

/// How strongly a person feels each pull, as a multiple of the usual (1). Whatever drives the
/// person reads these feelings, so temperament always shows in what they do.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Feelings {
    /// Boldness dulls fear.
    pub fear: f32,
    /// Temper sharpens anger at a slight; patience softens it.
    pub anger: f32,
    /// Diligence makes work tire less.
    pub work_tires: f32,
    /// Sociability makes being alone hurt more.
    pub lonely: f32,
    /// Curiosity makes the new and unknown pull harder.
    pub novelty: f32,
    /// Empathy makes others' pain felt more.
    pub others_pain: f32,
    /// Patience makes waiting cost less.
    pub waiting: f32,
}

/// How far a temperament at its extreme moves a feeling: at -1 or 1, half as much again or half.
const FEEL: f32 = 0.5;

impl Feelings {
    pub fn of(t: &Traits) -> Self {
        let m = |x: f32| 1.0 + FEEL * x;
        let bold = t.temperament(Trait::Boldness);
        let temper = t.temperament(Trait::Temper);
        let patience = t.temperament(Trait::Patience);
        Self {
            fear: m(-bold),
            anger: m(temper) * m(-patience * 0.5),
            work_tires: m(-t.temperament(Trait::Diligence)),
            lonely: m(t.temperament(Trait::Sociability)),
            novelty: m(t.temperament(Trait::Curiosity)),
            others_pain: m(t.temperament(Trait::Empathy)),
            waiting: m(-patience),
        }
    }
}
