//! A genome: two copies of every gene, one from each parent, and the small tuning layer.
//!
//! Each [`Locus`] stands for a block of real genes that push one trait. A trait is shaped by
//! several loci added together (it is polygenic, as height or temper really are), so traits
//! blend and drift across generations instead of flipping on and off.
//!
//! Every copy of a gene is an [`Allele`] with:
//! - an `id`, unique to where it came from: each founder's copies get their own ids, and every
//!   mutation makes a new one. Two copies with the same id are identical by descent (they are
//!   copies of one ancestor's copy), which is how inbreeding is measured without a family tree:
//!   a person's inbreeding is the share of their loci whose two copies share an id.
//! - an `effect` on its trait.
//! - `weak`: a hidden weakness that only shows when both copies at a locus are weak (it is
//!   recessive). One weak copy does nothing; two make a sickly child that may not live to grow
//!   up. Inbreeding pairs such copies up, so it costs lives, as it does in real families.
//!
//! The tuning layer ([`Tuning`]) is a few numbers that will tune a shared learned brain for
//! this one person, like a small adapter in fine-tuning. It is inherited the same way as genes,
//! in diploid chunks, never as a plain average of the parents: averaging would halve the
//! variety every generation (the old blending problem), and the quirks it carries would wash
//! out within a few generations.
//!
//! Determinism: only `+ - * /` and `sqrt`, in a fixed order, and the dice from [`we_core::rng`].

use serde::{Deserialize, Serialize};
use we_core::rng::Rng;

use crate::traits::{BODY, MIND, TRAITS, Trait};

/// Loci for each body trait.
pub const BODY_LOCI: usize = 3;
/// Loci for each temperament.
pub const MIND_LOCI: usize = 2;
/// Loci for each inclination.
pub const GIFT_LOCI: usize = 2;
/// Every locus in a genome.
pub const LOCI: usize = BODY * BODY_LOCI + MIND * MIND_LOCI + 6 * GIFT_LOCI;

/// Chance that a founder's copy of a gene carries a hidden weakness. With [`WEAK_COST`] this is
/// set so a first cousins' child is about 3.5 points more likely to die before growing up than
/// an unrelated couple's child, the excess Bittles and Black (2010) found over four decades of
/// family data. The check is `first_cousins_cost_lives` in the tests.
pub const WEAK_SHARE: f32 = 0.05;
/// Chance that a child with a matched pair of weak copies at one locus dies before growing up.
pub const WEAK_COST: f32 = 0.45;

/// Chance that one copy of one gene changes on its way to a child. Each locus here stands for a
/// block of real genes, so this is far above the real rate per base or per gene (about 1e-8
/// and 1e-5); it is the rate for the whole block, set, not measured.
pub const MUTATION: f32 = 1.0 / 5000.0;
/// Share of new mutations that carry a hidden weakness (most new changes harm or do nothing).
pub const MUTATION_WEAK: f32 = 0.3;
/// Share of new mutations at an inclination's locus that make a gift.
pub const MUTATION_GIFT: f32 = 0.1;
/// Spread of a new mutation's push on a body or temperament trait, as a share of the push
/// spread of a founder's copy.
pub const MUTATION_SPREAD: f32 = 0.5;

/// Chance that a founder's copy at an inclination's locus is a gift. With 22 founder copies of
/// each of two loci, an inclination is carried on about four copies across the band: often
/// in one or two people only.
pub const GIFT_SHARE: f32 = 0.1;

/// Chunks of the tuning layer, each inherited whole.
pub const TUNE_GENES: usize = 8;
/// Numbers in a chunk.
pub const TUNE_WIDTH: usize = 4;
/// Numbers in the tuning layer.
pub const TUNING: usize = TUNE_GENES * TUNE_WIDTH;
/// Spread of a founder's tuning numbers.
pub const TUNE_SPREAD: f32 = 0.05;
/// Spread of a mutation's change to a tuning chunk.
pub const TUNE_MUTATION_SPREAD: f32 = 0.02;
/// No tuning number goes past this, so no child is born acting broken.
pub const TUNE_MAX: f32 = 0.15;

/// What a locus pushes.
pub fn locus_trait(locus: usize) -> Trait {
    let mut at = 0;
    for t in TRAITS {
        let n = t.loci();
        if locus < at + n {
            return t;
        }
        at += n;
    }
    panic!("locus {locus} is past the genome");
}

/// The loci that push a trait.
pub fn loci_of(t: Trait) -> std::ops::Range<usize> {
    let mut at = 0;
    for u in TRAITS {
        if u == t {
            return at..at + u.loci();
        }
        at += u.loci();
    }
    unreachable!()
}

/// One copy of one gene.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Allele {
    /// Where this copy came from. Same id, same ancestor's copy.
    pub id: u32,
    /// Its push on the locus's trait. For an inclination, 1 is a gift and 0 none.
    pub effect: f32,
    /// A hidden weakness that shows only when both copies at the locus carry one.
    pub weak: bool,
}

/// Two copies of one tuning chunk.
pub type TuneChunk = [f32; TUNE_WIDTH];

/// A person's inherited makeup.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Genome {
    /// Two copies of each locus: `[from mother, from father]`.
    pub loci: Vec<[Allele; 2]>,
    /// Two copies of each tuning chunk.
    pub tune: Vec<[TuneChunk; 2]>,
}

/// Hands out allele ids, so every founder copy and every mutation is its own.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Ids {
    next: u32,
}

impl Ids {
    pub fn take(&mut self) -> u32 {
        let id = self.next;
        self.next += 1;
        id
    }
}

/// A number from a bell curve of mean 0 and spread 1, with only `+ - *`: the sum of four
/// uniform draws, which is near enough a bell curve for traits.
pub fn bell(rng: &mut Rng) -> f32 {
    let s = rng.unit_f32() + rng.unit_f32() + rng.unit_f32() + rng.unit_f32();
    (s - 2.0) * 1.732_050_8
}

/// True with chance `p`.
pub fn odds(rng: &mut Rng, p: f32) -> bool {
    rng.unit_f32() < p
}

/// Spread of one founder copy's push on a body or temperament trait with `n` loci, so that the
/// sum over both copies of every locus has spread 1.
fn copy_spread(n: usize) -> f32 {
    (1.0 / (2.0 * n as f32)).sqrt()
}

impl Genome {
    /// A person from outside the band's family: every copy is new to the band, drawn from the
    /// wider people's gene pool. Founders and strangers who join are made this way.
    pub fn stranger(rng: &mut Rng, ids: &mut Ids) -> Self {
        let loci = (0..LOCI)
            .map(|l| {
                let t = locus_trait(l);
                [0, 1].map(|_| {
                    let effect = if t.is_gift() {
                        if odds(rng, GIFT_SHARE) { 1.0 } else { 0.0 }
                    } else {
                        bell(rng) * copy_spread(t.loci())
                    };
                    Allele {
                        id: ids.take(),
                        effect,
                        weak: odds(rng, WEAK_SHARE),
                    }
                })
            })
            .collect();
        let tune = (0..TUNE_GENES)
            .map(|_| [0, 1].map(|_| std::array::from_fn(|_| bell(rng) * TUNE_SPREAD)))
            .collect();
        Self { loci, tune }
    }

    /// A child of `mother` and `father`: one copy of each locus and each tuning chunk from each
    /// parent, picked at random, each with a small chance to change on the way.
    pub fn child(mother: &Genome, father: &Genome, rng: &mut Rng, ids: &mut Ids) -> Self {
        let loci = (0..LOCI)
            .map(|l| {
                let t = locus_trait(l);
                [mother, father].map(|p| {
                    let a = p.loci[l][rng.below(2) as usize];
                    if odds(rng, MUTATION) {
                        mutate(a, t, rng, ids)
                    } else {
                        a
                    }
                })
            })
            .collect();
        let tune = (0..TUNE_GENES)
            .map(|g| {
                [mother, father].map(|p| {
                    let mut c = p.tune[g][rng.below(2) as usize];
                    if odds(rng, MUTATION) {
                        for v in &mut c {
                            *v = (*v + bell(rng) * TUNE_MUTATION_SPREAD).clamp(-TUNE_MAX, TUNE_MAX);
                        }
                    }
                    c
                })
            })
            .collect();
        Self { loci, tune }
    }

    /// The genetic push on a trait: every copy at its loci added up. For an inclination, the
    /// number of gift copies.
    pub fn push(&self, t: Trait) -> f32 {
        let mut s = 0.0;
        for l in loci_of(t) {
            s += self.loci[l][0].effect + self.loci[l][1].effect;
        }
        s
    }

    /// Share of loci whose two copies came from one ancestor's copy: the person's inbreeding.
    pub fn inbreeding(&self) -> f32 {
        let same = self.loci.iter().filter(|p| p[0].id == p[1].id).count();
        same as f32 / LOCI as f32
    }

    /// Loci where both copies are weak: hidden weaknesses that show.
    pub fn weak_pairs(&self) -> usize {
        self.loci.iter().filter(|p| p[0].weak && p[1].weak).count()
    }

    /// The tuning layer this person's brain will use: the two copies of each chunk averaged.
    pub fn tuning(&self) -> [f32; TUNING] {
        let mut out = [0.0; TUNING];
        for (g, pair) in self.tune.iter().enumerate() {
            for i in 0..TUNE_WIDTH {
                out[g * TUNE_WIDTH + i] = (pair[0][i] + pair[1][i]) * 0.5;
            }
        }
        out
    }

    /// Chance this person lives to grow up, as far as their hidden weaknesses go.
    pub fn weak_survival(&self) -> f32 {
        let mut s = 1.0;
        for _ in 0..self.weak_pairs() {
            s *= 1.0 - WEAK_COST;
        }
        s
    }
}

fn mutate(a: Allele, t: Trait, rng: &mut Rng, ids: &mut Ids) -> Allele {
    let effect = if t.is_gift() {
        if odds(rng, MUTATION_GIFT) { 1.0 } else { 0.0 }
    } else {
        a.effect + bell(rng) * copy_spread(t.loci()) * MUTATION_SPREAD
    };
    Allele {
        id: ids.take(),
        effect,
        weak: odds(rng, MUTATION_WEAK),
    }
}
