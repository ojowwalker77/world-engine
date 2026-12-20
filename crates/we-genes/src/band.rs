//! A stand-in band, year by year, to run the gene pool and the generation pass on their own.
//!
//! This is not how people will live: in the world, who pairs with whom, who is born and who
//! dies are the sim's business (the human bodies and their life course). Here a plain yearly
//! model of all three lets the gene pool run for centuries in a blink, so inheritance and the
//! generation pass can be tuned before anything is built on them. Its numbers are set for play,
//! close to the life course the bodies follow (about 70% of children reach 15, a woman has a
//! child every two to three years while she can), not measured.
//!
//! Each year: people die by their age (the old faster if their genes age them faster; a baby
//! with matched hidden weaknesses may die in its first year), grown people without a partner
//! pair up (never with a parent or a brother or sister; cousins may), couples have children, and
//! strangers may join.
//!
//! The generation pass ([`Band::pass`]) jumps [`PASS_YEARS`] years. Before it, the elders who
//! will raise the children pick which traits to raise them toward, one pick per elder; every
//! child under five at the pass and every child born during it is raised that way.

use serde::{Deserialize, Serialize};
use we_core::rng::Rng;

use crate::genome::{Genome, Ids, LOCI, odds};
use crate::traits::{BODY, GIFTS, Grown, MIND, Trait, Traits};

/// Years a generation pass jumps.
pub const PASS_YEARS: u32 = 15;
/// Age a person is grown.
pub const GROWN: u32 = 16;
/// Age from which a person is an elder who can raise children toward a trait.
pub const ELDER: u32 = 40;
/// Children under this age at a pass are raised toward the picks.
pub const BABY: u32 = 5;
/// Last age a woman has children.
pub const LAST_CHILD: u32 = 44;
/// Chance a woman with a partner has a child in a year, when two years have passed since the
/// last, the valley has room, and both are of usual fertility.
pub const BIRTH: f32 = 0.45;
/// People the valley feeds easily; past it fewer children are born.
pub const ROOM: usize = 40;

/// Chance of dying within the year at an age, for a body that ages at the usual rate.
pub fn yearly_death(age: u32, ageing: f32) -> f32 {
    match age {
        0 => 0.12,
        1..=4 => 0.025,
        5..=44 => 0.006,
        _ => {
            // Doubles about every eight years past 45, faster for a fast-ageing body.
            let mut q = 0.008;
            for _ in 45..age {
                q *= 1.0 + 0.09 * ageing;
            }
            q.min(1.0)
        }
    }
}

/// One person in the band.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Person {
    pub id: u32,
    pub genome: Genome,
    pub grown: Grown,
    pub traits: Traits,
    pub female: bool,
    pub age: u32,
    pub mother: Option<u32>,
    pub father: Option<u32>,
    pub partner: Option<u32>,
    /// Year of her last child.
    pub last_child: Option<u32>,
}

impl Person {
    fn new(id: u32, genome: Genome, female: bool, age: u32, rng: &mut Rng) -> Self {
        let grown = Grown::by_chance(rng);
        let traits = Traits::of(&genome, &grown);
        Self {
            id,
            genome,
            grown,
            traits,
            female,
            age,
            mother: None,
            father: None,
            partner: None,
            last_child: None,
        }
    }

    fn raise(&mut self, picks: &[Trait]) {
        for &t in picks {
            self.grown.raise(t);
        }
        self.traits = Traits::of(&self.genome, &self.grown);
    }

    fn ageing(&self) -> f32 {
        1.0 / self.traits.body(Trait::Lifespan)
    }
}

/// How the band lives.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Rules {
    /// Strangers who join in every [`PASS_YEARS`] years, on average.
    pub strangers: f32,
}

/// What happened over some years.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Tally {
    pub born: usize,
    /// Died before growing up.
    pub died_young: usize,
    /// Babies who died of matched hidden weaknesses.
    pub died_of_weakness: usize,
    pub died_grown: usize,
    /// Sum of the inbreeding of the children born.
    pub inbreeding: f32,
    pub strangers: usize,
}

impl Tally {
    fn add(&mut self, o: Tally) {
        self.born += o.born;
        self.died_young += o.died_young;
        self.died_of_weakness += o.died_of_weakness;
        self.died_grown += o.died_grown;
        self.inbreeding += o.inbreeding;
        self.strangers += o.strangers;
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Band {
    pub people: Vec<Person>,
    pub year: u32,
    pub ids: Ids,
    pub rng: Rng,
    next_person: u32,
    /// What children are being raised toward, while a pass runs.
    raising: Vec<Trait>,
}

impl Band {
    /// `n` founders from the wider people, grown, women and men in turn, aged 18 to 45.
    pub fn founders(n: usize, seed: u64) -> Self {
        let mut b = Self {
            people: Vec::new(),
            year: 0,
            ids: Ids::default(),
            rng: Rng::from_seed(seed),
            next_person: 0,
            raising: Vec::new(),
        };
        for i in 0..n {
            let age = 18 + b.rng.below(28);
            b.stranger(i % 2 == 0, age);
        }
        b
    }

    fn stranger(&mut self, female: bool, age: u32) {
        let g = Genome::stranger(&mut self.rng, &mut self.ids);
        let p = Person::new(self.next_person, g, female, age, &mut self.rng);
        self.next_person += 1;
        self.people.push(p);
    }

    /// Elders alive now: how many traits the children can be raised toward at a pass.
    pub fn elders(&self) -> usize {
        self.people.iter().filter(|p| p.age >= ELDER).count()
    }

    /// Jump [`PASS_YEARS`] years. The elders raise the small children, and those born during
    /// the jump, toward `picks`; only as many picks as there are elders take.
    pub fn pass(&mut self, picks: &[Trait], rules: Rules) -> Tally {
        let picks = &picks[..picks.len().min(self.elders())];
        self.raising = picks.to_vec();
        for p in &mut self.people {
            if p.age < BABY {
                p.raise(picks);
            }
        }
        let mut t = Tally::default();
        for _ in 0..PASS_YEARS {
            t.add(self.live_year(rules));
        }
        self.raising.clear();
        t
    }

    /// One year.
    pub fn live_year(&mut self, rules: Rules) -> Tally {
        let mut t = Tally::default();
        // Deaths.
        let rng = &mut self.rng;
        self.people.retain(|p| {
            if p.age == 0 && !odds(rng, p.genome.weak_survival()) {
                t.died_of_weakness += 1;
                t.died_young += 1;
                return false;
            }
            if odds(rng, yearly_death(p.age, p.ageing())) {
                if p.age < GROWN {
                    t.died_young += 1;
                } else {
                    t.died_grown += 1;
                }
                return false;
            }
            true
        });
        // Widows and widowers are free again.
        let alive: Vec<u32> = self.people.iter().map(|p| p.id).collect();
        for p in &mut self.people {
            if p.partner.is_some_and(|q| alive.binary_search(&q).is_err()) {
                p.partner = None;
            }
        }
        // A year older; babies born this year start at 0 and meet their first year next year.
        for p in &mut self.people {
            p.age += 1;
        }
        self.pair();
        self.births(&mut t);
        if odds(&mut self.rng, rules.strangers / PASS_YEARS as f32) {
            let female = self.rng.below(2) == 0;
            let age = GROWN + self.rng.below(15);
            self.stranger(female, age);
            t.strangers += 1;
        }
        self.year += 1;
        t
    }

    fn pair(&mut self) {
        let free =
            |p: &Person, female: bool| p.female == female && p.partner.is_none() && p.age >= GROWN;
        let mut women: Vec<usize> = (0..self.people.len())
            .filter(|&i| free(&self.people[i], true) && self.people[i].age <= LAST_CHILD)
            .collect();
        let mut men: Vec<usize> = (0..self.people.len())
            .filter(|&i| free(&self.people[i], false))
            .collect();
        shuffle(&mut women, &mut self.rng);
        shuffle(&mut men, &mut self.rng);
        for w in women {
            let pick = men
                .iter()
                .position(|&m| !close_kin(&self.people[w], &self.people[m]));
            if let Some(k) = pick {
                let m = men.remove(k);
                self.people[w].partner = Some(self.people[m].id);
                self.people[m].partner = Some(self.people[w].id);
            }
        }
    }

    fn births(&mut self, t: &mut Tally) {
        // Fewer children as the valley fills: none at twice its room.
        let crowd = (2.0 - self.people.len() as f32 / ROOM as f32).clamp(0.0, 1.3);
        let mut born = Vec::new();
        for w in 0..self.people.len() {
            let mo = &self.people[w];
            let ready = mo.female
                && (GROWN..=LAST_CHILD).contains(&mo.age)
                && mo.last_child.is_none_or(|y| self.year >= y + 2);
            let Some(fa) = mo.partner.filter(|_| ready) else {
                continue;
            };
            let Ok(f) = self.people.binary_search_by_key(&fa, |p| p.id) else {
                continue;
            };
            let fa = &self.people[f];
            let fert = 0.5 * (mo.traits.body(Trait::Fertility) + fa.traits.body(Trait::Fertility));
            if !odds(&mut self.rng, BIRTH * fert * crowd) {
                continue;
            }
            let g = Genome::child(&mo.genome, &fa.genome, &mut self.rng, &mut self.ids);
            t.inbreeding += g.inbreeding();
            t.born += 1;
            let female = self.rng.below(2) == 0;
            let mut c = Person::new(self.next_person, g, female, 0, &mut self.rng);
            self.next_person += 1;
            c.mother = Some(mo.id);
            c.father = Some(fa.id);
            c.raise(&self.raising);
            born.push((w, c));
        }
        for (w, c) in born {
            self.people[w].last_child = Some(self.year);
            self.people.push(c);
        }
    }

    pub fn grown(&self) -> impl Iterator<Item = &Person> {
        self.people.iter().filter(|p| p.age >= GROWN)
    }

    /// Distinct copies of each gene still alive, per locus: the band's variety.
    pub fn variety(&self) -> f32 {
        let mut n = 0;
        for l in 0..LOCI {
            let mut ids: Vec<u32> = self
                .people
                .iter()
                .flat_map(|p| [p.genome.loci[l][0].id, p.genome.loci[l][1].id])
                .collect();
            ids.sort_unstable();
            ids.dedup();
            n += ids.len();
        }
        n as f32 / LOCI as f32
    }

    pub fn heterozygosity(&self) -> f32 {
        heterozygosity(self.people.iter().map(|p| &p.genome))
    }

    /// Mean inbreeding of everyone alive.
    pub fn inbreeding(&self) -> f32 {
        let n = self.people.len().max(1) as f32;
        self.people
            .iter()
            .map(|p| p.genome.inbreeding())
            .sum::<f32>()
            / n
    }

    /// People carrying at least one gift copy of each inclination, in [`GIFTS`] order.
    pub fn gift_carriers(&self) -> [usize; 6] {
        std::array::from_fn(|i| self.people.iter().filter(|p| p.traits.gifts[i] > 0).count())
    }

    /// Mean temperament of grown people, in trait order after the body traits.
    pub fn mean_temperament(&self, t: Trait) -> f32 {
        assert!(!t.is_body() && !t.is_gift());
        let (mut s, mut n) = (0.0, 0.0);
        for p in self.grown() {
            s += p.traits.temperament[t as usize - BODY];
            n += 1.0;
        }
        if n > 0.0 { s / n } else { 0.0 }
    }
}

/// Mean over loci of the chance that two copies drawn from these genomes differ in where they
/// came from (expected heterozygosity). Small groups lose it at about 1/(2N) a generation.
pub fn heterozygosity<'a>(genomes: impl Iterator<Item = &'a Genome>) -> f32 {
    let gs: Vec<&Genome> = genomes.collect();
    let n = gs.len() * 2;
    if n < 2 {
        return 0.0;
    }
    let mut h = 0.0;
    for l in 0..LOCI {
        let mut ids: Vec<u32> = gs
            .iter()
            .flat_map(|g| [g.loci[l][0].id, g.loci[l][1].id])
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
    h / LOCI as f32
}

/// Parent and child, or brother and sister (one parent shared is enough).
fn close_kin(a: &Person, b: &Person) -> bool {
    let parent = |c: &Person, p: &Person| c.mother == Some(p.id) || c.father == Some(p.id);
    let shared = (a.mother.is_some() && a.mother == b.mother)
        || (a.father.is_some() && a.father == b.father);
    shared || parent(a, b) || parent(b, a)
}

fn shuffle(v: &mut [usize], rng: &mut Rng) {
    for i in (1..v.len()).rev() {
        let j = rng.below(i as u32 + 1) as usize;
        v.swap(i, j);
    }
}

/// The inclinations' count, for arrays.
pub const GIFT_COUNT: usize = GIFTS.len();
const _: () = assert!(BODY + MIND + GIFT_COUNT == crate::traits::TRAITS.len());
