//! Families in the valley: who pairs with whom, children born with bodies built from their
//! parents' genes, small children kept by a carer, and the generation pass.
//!
//! Every settler carries their genes ([`Kin`]). Grown people pair up (never with a parent, a
//! brother or a sister), and a woman conceives only while her partner lives. A child born in
//! the valley gets a genome from both parents ([`Genome::child`]), the body those genes build
//! ([`build_of`]), the temperament they give (which the people's brain reads as input), and its
//! own copy of the people's brain.
//!
//! Small children don't choose anything yet: until [`KEPT_YEARS`] a child stays with its carer
//! (its mother while she lives, else the nearest grown person), sleeps when the carer sleeps,
//! is nursed until [`WEAN_YEARS`] and after that eats from what the carer holds or the store at
//! hand. From [`KEPT_YEARS`] on a child lives by the brain like everyone else, in its own
//! smaller, weaker body.
//!
//! The generation pass ([`Pass`]): on a chosen day the elders alive then (40 and over) each
//! pick one trait to raise the children toward. Every child under five then, and every child
//! born in the next [`PASS_YEARS`] years, is raised that way ([`Grown::raise`]): their
//! temperament and body are rebuilt from their genes and their raising. The world then lives
//! those years hour by hour, as it always does.

use we_core::rng::Rng;
use we_genes::band::{BABY, ELDER, GROWN, PASS_YEARS, heterozygosity};
use we_genes::genome::{Genome, Ids, odds};
use we_genes::traits::{BODY, GIFTS, Grown, MIND, TRAITS, Trait, Traits};

/// Years a child is kept by a carer before it lives by the brain.
pub const KEPT_YEARS: f32 = 8.0;
/// Years a child is nursed while its mother lives.
pub const WEAN_YEARS: f32 = 2.0;
/// Days between looks for a partner.
pub const PAIR_EVERY: u32 = 30;

/// One settler's genes and family.
#[derive(Clone, Debug)]
pub struct Kin {
    pub id: u32,
    pub genome: Genome,
    pub grown: Grown,
    pub traits: Traits,
    pub mother: Option<u32>,
    pub father: Option<u32>,
    pub partner: Option<u32>,
    /// Father of the child she carries.
    pub expecting_by: Option<u32>,
    /// Day of the run a baby with matched hidden weaknesses dies, if it does.
    pub weak_day: Option<u32>,
    /// Raised toward the pass's picks.
    pub raised: bool,
}

impl Kin {
    pub fn founder(id: u32, genome: Genome, grown: Grown) -> Kin {
        let traits = Traits::of(&genome, &grown);
        Kin {
            id,
            genome,
            grown,
            traits,
            mother: None,
            father: None,
            partner: None,
            expecting_by: None,
            weak_day: None,
            raised: false,
        }
    }

    /// Raise toward `picks`: the traits are rebuilt from the genes and the new raising.
    pub fn raise(&mut self, picks: &[Trait]) {
        for &t in picks {
            self.grown.raise(t);
        }
        self.traits = Traits::of(&self.genome, &self.grown);
        self.raised = !picks.is_empty();
    }

    /// Parent and child, or brother and sister (one parent shared is enough).
    pub fn close_kin(&self, o: &Kin) -> bool {
        let parent = |c: &Kin, p: &Kin| c.mother == Some(p.id) || c.father == Some(p.id);
        let shared = (self.mother.is_some() && self.mother == o.mother)
            || (self.father.is_some() && self.father == o.father);
        shared || parent(self, o) || parent(o, self)
    }
}

/// The families' own chances: who pairs, whose genes a child gets.
#[derive(Clone, Debug)]
pub struct Families {
    pub rng: Rng,
    pub ids: Ids,
    pub next_id: u32,
    /// What children are raised toward now, while a pass runs.
    pub raising: Vec<Trait>,
}

/// A generation pass: on `day` of the run the elders pick, and the children of the next
/// [`PASS_YEARS`] years are raised toward the picks (as many picks as there are elders).
#[derive(Clone, Debug, PartialEq)]
pub struct Pass {
    pub day: u32,
    pub picks: Vec<Trait>,
}

impl Pass {
    pub fn end_day(&self) -> u32 {
        self.day + PASS_YEARS * crate::settlers::YEAR_DAYS
    }
}

/// One person as the census sees them.
pub struct Counted<'a> {
    pub kin: &'a Kin,
    pub years: f32,
}

/// The band on one day.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Census {
    pub day: u32,
    pub alive: usize,
    pub grown: usize,
    pub children: usize,
    pub elders: usize,
    /// Mean temperament of everyone alive, in [`TRAITS`] order after the body traits.
    pub temperament: [f32; MIND],
    /// The same, over those raised toward a pass's picks.
    pub raised: usize,
    pub raised_temperament: [f32; MIND],
    /// People carrying a gift copy of each inclination, in [`GIFTS`] order.
    pub gift_carriers: [usize; 6],
    pub heterozygosity: f32,
    pub inbreeding: f32,
    /// Mean of each body trait (× the usual), in [`TRAITS`] order.
    pub body: [f32; BODY],
    /// Mean temperament of the children (under 16).
    pub children_temperament: [f32; MIND],
}

impl Census {
    pub fn of(day: u32, people: &[Counted]) -> Census {
        let n = people.len().max(1) as f32;
        let mut c = Census {
            day,
            alive: people.len(),
            ..Default::default()
        };
        let add = |to: &mut [f32], from: &[f32], by: f32| {
            for (a, b) in to.iter_mut().zip(from) {
                *a += b * by;
            }
        };
        for p in people {
            let k = p.kin;
            if p.years >= GROWN as f32 {
                c.grown += 1;
            } else {
                c.children += 1;
                add(&mut c.children_temperament, &k.traits.temperament, 1.0);
            }
            if p.years >= ELDER as f32 {
                c.elders += 1;
            }
            add(&mut c.temperament, &k.traits.temperament, 1.0 / n);
            add(&mut c.body, &k.traits.body, 1.0 / n);
            for (carriers, &g) in c.gift_carriers.iter_mut().zip(&k.traits.gifts) {
                *carriers += (g > 0) as usize;
            }
            c.inbreeding += k.genome.inbreeding() / n;
            if k.raised {
                c.raised += 1;
                add(&mut c.raised_temperament, &k.traits.temperament, 1.0);
            }
        }
        if c.children > 0 {
            for t in c.children_temperament.iter_mut() {
                *t /= c.children as f32;
            }
        }
        if c.raised > 0 {
            for t in c.raised_temperament.iter_mut() {
                *t /= c.raised as f32;
            }
        }
        c.heterozygosity = heterozygosity(people.iter().map(|p| &p.kin.genome));
        c
    }

    pub fn temperament_of(&self, t: Trait) -> f32 {
        self.temperament[t as usize - BODY]
    }

    pub fn raised_temperament_of(&self, t: Trait) -> f32 {
        self.raised_temperament[t as usize - BODY]
    }

    pub fn children_temperament_of(&self, t: Trait) -> f32 {
        self.children_temperament[t as usize - BODY]
    }
}

impl Families {
    pub fn new(ids: Ids, next_id: u32, seed: u64) -> Families {
        Families {
            rng: Rng::from_seed(seed ^ 0x6E7E_5FA3),
            ids,
            next_id,
            raising: Vec::new(),
        }
    }

    /// A child of these two: genes from both, chance for the rest of its make-up, raised
    /// toward whatever a running pass picked. `day` is the day of the run it was born.
    pub fn child(&mut self, mother: &Kin, father: &Kin, day: u32) -> Kin {
        let genome = Genome::child(&mother.genome, &father.genome, &mut self.rng, &mut self.ids);
        let grown = Grown::by_chance(&mut self.rng);
        let mut k = Kin::founder(self.next_id, genome, grown);
        self.next_id += 1;
        k.mother = Some(mother.id);
        k.father = Some(father.id);
        // A baby with matched hidden weaknesses may die within its first year.
        if !odds(&mut self.rng, k.genome.weak_survival()) {
            k.weak_day = Some(day + 1 + self.rng.below(crate::settlers::YEAR_DAYS - 1));
        }
        if !self.raising.is_empty() {
            let picks = self.raising.clone();
            k.raise(&picks);
        }
        k
    }

    /// Whether a person this old at a pass is raised toward its picks.
    pub fn raised_at_pass(years: f32) -> bool {
        years < BABY as f32
    }
}

const _: () = assert!(TRAITS.len() == BODY + MIND + GIFTS.len());

#[cfg(test)]
mod tests {
    use we_genes::genome::LOCI;

    use super::*;

    fn founders(n: u32, seed: u64) -> (Vec<Kin>, Families) {
        let mut rng = Rng::from_seed(seed);
        let mut ids = Ids::default();
        let people = (0..n)
            .map(|i| {
                let g = Genome::stranger(&mut rng, &mut ids);
                Kin::founder(i, g, Grown::by_chance(&mut rng))
            })
            .collect();
        (people, Families::new(ids, n, seed))
    }

    /// Every copy a child carries came from its mother at that locus on one side and its
    /// father on the other (or is a fresh mutation).
    #[test]
    fn a_child_takes_one_copy_from_each_parent() {
        let (p, mut f) = founders(2, 3);
        let c = f.child(&p[0], &p[1], 0);
        assert_eq!((c.mother, c.father), (Some(0), Some(1)));
        let from = |k: &Kin, l: usize, id: u32| k.genome.loci[l].iter().any(|a| a.id == id);
        let inherited = (0..LOCI)
            .filter(|&l| {
                from(&p[0], l, c.genome.loci[l][0].id) && from(&p[1], l, c.genome.loci[l][1].id)
            })
            .count();
        assert!(inherited >= LOCI - 2, "{inherited} of {LOCI}");
        assert_eq!(c.id, 2);
        assert!(p[0].close_kin(&c) && c.close_kin(&p[1]) && !p[0].close_kin(&p[1]));
    }

    /// Children born while a pass runs are raised toward its picks: across many children the
    /// picked temperament sits well above the usual, the others stay put.
    #[test]
    fn children_of_a_pass_are_raised_toward_the_picks() {
        let (p, mut f) = founders(2, 5);
        let mean = |f: &mut Families, t: Trait| {
            (0..300)
                .map(|_| f.child(&p[0], &p[1], 0).traits.temperament(t))
                .sum::<f32>()
                / 300.0
        };
        let bold0 = mean(&mut f, Trait::Boldness);
        f.raising = vec![Trait::Boldness];
        let bold1 = mean(&mut f, Trait::Boldness);
        let kind1 = mean(&mut f, Trait::Empathy);
        f.raising.clear();
        let kind0 = mean(&mut f, Trait::Empathy);
        assert!(bold1 > bold0 + 0.2, "{bold0} -> {bold1}");
        assert!((kind1 - kind0).abs() < 0.1, "{kind0} vs {kind1}");
        assert!(!f.child(&p[0], &p[1], 0).raised);
    }

    #[test]
    fn the_census_counts_children_elders_and_the_raised() {
        let (mut p, _) = founders(4, 7);
        p[3].raise(&[Trait::Boldness]);
        let counted: Vec<Counted> = p
            .iter()
            .zip([30.0, 45.0, 10.0, 2.0])
            .map(|(kin, years)| Counted { kin, years })
            .collect();
        let c = Census::of(9, &counted);
        assert_eq!(
            (c.alive, c.grown, c.children, c.elders, c.raised),
            (4, 2, 2, 1, 1)
        );
        assert_eq!(
            c.raised_temperament_of(Trait::Boldness),
            p[3].traits.temperament(Trait::Boldness)
        );
    }
}
