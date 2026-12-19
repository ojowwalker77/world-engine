//! A newborn's make-up from its genes: the one place inherited traits ([`we_genes::traits`])
//! become the body's [`Build`].
//!
//! Each trait is a multiple of the usual, as each `Build` field is, so most pass straight
//! through. Shivering is muscle work driven by the cold, so it follows cold tolerance and
//! strength together. A child who will grow tall grows fast. A long life is slow ageing. The
//! body clock comes as hours from the usual.

use we_genes::traits::{Trait, Traits};

use super::build::Build;

/// The `Build` a person with these traits is born with. Fields genes don't set yet keep the
/// average.
#[allow(clippy::needless_update)]
pub fn build_of(t: &Traits) -> Build {
    Build {
        size: t.body(Trait::Stature),
        metabolism: t.body(Trait::Metabolism),
        cold_skin: t.body(Trait::ColdTolerance),
        shiver: 0.5 * (t.body(Trait::ColdTolerance) + t.body(Trait::Strength)),
        sweat: t.body(Trait::HeatTolerance),
        fat_store: t.body(Trait::FatStore),
        sleep_need: t.body(Trait::SleepNeed),
        chronotype_h: t.clock_h,
        growth: t.body(Trait::Stature),
        ageing: 1.0 / t.body(Trait::Lifespan),
        immunity: t.body(Trait::FeverResistance),
        fertility: t.body(Trait::Fertility),
        strength: t.body(Trait::Strength),
        endurance: t.body(Trait::Endurance),
        ..Build::default()
    }
}

#[cfg(test)]
mod tests {
    use we_core::rng::Rng;
    use we_genes::genome::{Genome, Ids};
    use we_genes::traits::{Grown, Traits};

    use super::super::body::Body;
    use super::*;
    use crate::life::animals::Sex;

    fn people(n: usize) -> Vec<Build> {
        let mut rng = Rng::from_seed(9);
        let mut ids = Ids::default();
        (0..n)
            .map(|_| {
                let g = Genome::stranger(&mut rng, &mut ids);
                build_of(&Traits::of(&g, &Grown::by_chance(&mut rng)))
            })
            .collect()
    }

    /// Born from genes, people centre on the average body and differ from one another.
    #[test]
    fn genes_spread_bodies_around_the_average() {
        let b = people(4000);
        let n = b.len() as f32;
        let mean = |f: fn(&Build) -> f32| b.iter().map(f).sum::<f32>() / n;
        let sd = |f: fn(&Build) -> f32| {
            let m = mean(f);
            (b.iter().map(|x| (f(x) - m) * (f(x) - m)).sum::<f32>() / n).sqrt()
        };
        assert!((mean(|x| x.size) - 1.0).abs() < 0.01);
        assert!(
            (sd(|x| x.size) - 0.04).abs() < 0.01,
            "stature spread {}",
            sd(|x| x.size)
        );
        assert!((sd(|x| x.metabolism) - 0.08).abs() < 0.015);
        assert!((mean(|x| x.ageing) - 1.0).abs() < 0.05);
        assert!((sd(|x| x.strength) - 0.2).abs() < 0.03);
        assert!(mean(|x| x.chronotype_h).abs() < 0.1);
        assert!((0.8..1.2).contains(&sd(|x| x.chronotype_h)));
    }

    /// A body built from genes burns what its build says: a high-metabolism person burns more
    /// at rest than a low one.
    #[test]
    fn a_gene_built_body_burns_by_its_build() {
        let b = people(400);
        let hot = b
            .iter()
            .max_by(|a, c| a.metabolism.total_cmp(&c.metabolism))
            .unwrap();
        let cold = b
            .iter()
            .min_by(|a, c| a.metabolism.total_cmp(&c.metabolism))
            .unwrap();
        let kcal = |x: &Build| Body::adult(Sex::Male, 30.0, x).resting_kcal_day(x);
        assert!(
            kcal(hot) > kcal(cold) * 1.1,
            "{} vs {}",
            kcal(hot),
            kcal(cold)
        );
    }
}
