//! A stand-in band, generation by generation, to test inheritance on its own.
//!
//! This is not how people will live: in the world, who pairs with whom, how many children are
//! born and who dies are the sim's business. Here a plain model of all three lets the gene pool
//! run for many generations in a blink, so the inheritance rules can be checked against
//! population genetics before anything is built on them.
//!
//! Each generation: adults pair at random, never with a parent or a brother or sister (the
//! near-universal taboo; cousins may pair); each couple has some children; each child lives to
//! grow up with the chance [`GROW_UP`] times what its hidden weaknesses allow; then the old
//! generation is gone and the children are the adults. Strangers may join.

use serde::{Deserialize, Serialize};
use we_core::rng::Rng;

use crate::genome::{Genome, Ids, odds};
use crate::traits::{BODY, Grown, MIND, Trait, Traits};

/// Share of children who live to grow up, before any hidden weakness: in societies before
/// modern medicine about half died before 15 (Volk and Atkinson 2013: 48.8% in historical
/// populations, 49.5% among hunter-gatherers).
pub const GROW_UP: f32 = 0.52;
/// Children a couple can have at most.
pub const MOST_CHILDREN: u32 = 9;

/// One person in the band.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Person {
    pub genome: Genome,
    pub grown: Grown,
    pub traits: Traits,
    pub female: bool,
    /// Index of mother and father in the previous generation, if born in the band.
    pub parents: Option<(usize, usize)>,
}

impl Person {
    pub(crate) fn new(
        genome: Genome,
        female: bool,
        parents: Option<(usize, usize)>,
        rng: &mut Rng,
    ) -> Self {
        let grown = Grown::by_chance(rng);
        let traits = Traits::of(&genome, &grown);
        Self {
            genome,
            grown,
            traits,
            female,
            parents,
        }
    }

    /// A newcomer from the wider people.
    pub fn stranger(female: bool, rng: &mut Rng, ids: &mut Ids) -> Self {
        let g = Genome::stranger(rng, ids);
        Self::new(g, female, None, rng)
    }
}

/// How the band lives.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Rules {
    /// Adults the valley can feed: past this, fewer children are born.
    pub room: usize,
    /// Strangers who join each generation.
    pub strangers: usize,
}

/// What one generation's births did.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Births {
    pub born: usize,
    /// Children who died young for any reason.
    pub died_young: usize,
    /// Children who died young because of matched hidden weaknesses (the share of deaths past
    /// the usual).
    pub died_of_weakness: f32,
    /// Mean inbreeding of the children born.
    pub inbreeding: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Band {
    pub adults: Vec<Person>,
    pub ids: Ids,
    pub rng: Rng,
}

impl Band {
    /// `n` founders from the wider people, alternating women and men.
    pub fn founders(n: usize, seed: u64) -> Self {
        let mut rng = Rng::from_seed(seed);
        let mut ids = Ids::default();
        let adults = (0..n)
            .map(|i| Person::stranger(i % 2 == 0, &mut rng, &mut ids))
            .collect();
        Self { adults, ids, rng }
    }

    /// Pair, bear, raise, and let the old generation go.
    pub fn generation(&mut self, rules: Rules) -> Births {
        let rng = &mut self.rng;
        let adults = &self.adults;
        let mut women: Vec<usize> = (0..adults.len()).filter(|&i| adults[i].female).collect();
        let mut men: Vec<usize> = (0..adults.len()).filter(|&i| !adults[i].female).collect();
        shuffle(&mut women, rng);
        shuffle(&mut men, rng);
        let mut couples = Vec::new();
        for &w in &women {
            let pick = men.iter().position(|&m| !close_kin(&adults[w], &adults[m]));
            if let Some(k) = pick {
                couples.push((w, men.remove(k)));
            }
        }
        // Fewer children when the valley is full, more when it has room.
        let crowd = (rules.room as f32 / adults.len().max(1) as f32).clamp(0.6, 1.5);
        let mut b = Births::default();
        let mut kids = Vec::new();
        let mut inbred = 0.0;
        for &(w, m) in &couples {
            let (mo, fa) = (&adults[w], &adults[m]);
            let fert = 0.5 * (mo.traits.body(Trait::Fertility) + fa.traits.body(Trait::Fertility));
            // Two grown children per couple on average when the valley is just full: 2 / GROW_UP
            // births spread over MOST_CHILDREN chances.
            let p = (2.0 / GROW_UP / MOST_CHILDREN as f32 * fert * crowd).min(1.0);
            for _ in 0..MOST_CHILDREN {
                if !odds(rng, p) {
                    continue;
                }
                let g = Genome::child(&mo.genome, &fa.genome, rng, &mut self.ids);
                b.born += 1;
                inbred += g.inbreeding();
                let weak = g.weak_survival();
                b.died_of_weakness += GROW_UP * (1.0 - weak);
                if odds(rng, GROW_UP * weak) {
                    let female = rng.below(2) == 0;
                    kids.push(Person::new(g, female, Some((w, m)), rng));
                } else {
                    b.died_young += 1;
                }
            }
        }
        for i in 0..rules.strangers {
            kids.push(Person::stranger(i % 2 == 0, rng, &mut self.ids));
        }
        if b.born > 0 {
            b.inbreeding = inbred / b.born as f32;
        }
        self.adults = kids;
        b
    }

    /// Distinct copies of each gene still alive, summed over loci: the band's variety.
    pub fn variety(&self) -> usize {
        let mut n = 0;
        for l in 0..crate::genome::LOCI {
            let mut ids: Vec<u32> = self
                .adults
                .iter()
                .flat_map(|p| [p.genome.loci[l][0].id, p.genome.loci[l][1].id])
                .collect();
            ids.sort_unstable();
            ids.dedup();
            n += ids.len();
        }
        n
    }

    /// Mean over loci of the chance that two copies drawn from the band differ in where they
    /// came from (expected heterozygosity). Small bands lose it at about 1/(2N) a generation.
    pub fn heterozygosity(&self) -> f32 {
        let n = self.adults.len() * 2;
        if n < 2 {
            return 0.0;
        }
        let mut h = 0.0;
        for l in 0..crate::genome::LOCI {
            let mut ids: Vec<u32> = self
                .adults
                .iter()
                .flat_map(|p| [p.genome.loci[l][0].id, p.genome.loci[l][1].id])
                .collect();
            ids.sort_unstable();
            let mut same = 0.0;
            let mut i = 0;
            while i < ids.len() {
                let mut j = i;
                while j < ids.len() && ids[j] == ids[i] {
                    j += 1;
                }
                let f = (j - i) as f32 / n as f32;
                same += f * f;
                i = j;
            }
            // Unbiased for a sample of n copies.
            h += (1.0 - same) * n as f32 / (n as f32 - 1.0);
        }
        h / crate::genome::LOCI as f32
    }

    /// Adults carrying at least one gift copy of each inclination, in [`crate::traits::GIFTS`] order.
    pub fn gift_carriers(&self) -> [usize; 6] {
        std::array::from_fn(|i| self.adults.iter().filter(|p| p.traits.gifts[i] > 0).count())
    }

    /// Mean of each body trait and temperament across the adults, in trait order.
    pub fn means(&self) -> [f32; BODY + MIND] {
        let n = self.adults.len().max(1) as f32;
        let mut m = [0.0; BODY + MIND];
        for p in &self.adults {
            for (i, v) in p
                .traits
                .body
                .iter()
                .chain(&p.traits.temperament)
                .enumerate()
            {
                m[i] += v / n;
            }
        }
        m
    }
}

/// Parent and child, or brother and sister (one parent shared is enough).
fn close_kin(a: &Person, b: &Person) -> bool {
    match (a.parents, b.parents) {
        (Some((am, af)), Some((bm, bf))) => am == bm || af == bf,
        _ => false,
    }
}

fn shuffle(v: &mut [usize], rng: &mut Rng) {
    for i in (1..v.len()).rev() {
        let j = rng.below(i as u32 + 1) as usize;
        v.swap(i, j);
    }
}
