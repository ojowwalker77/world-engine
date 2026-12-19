//! Checks of the inheritance rules against population genetics and family data.

use we_core::rng::Rng;

use crate::band::{Band, Rules, heterozygosity};
use crate::genome::{Genome, Ids, LOCI, TUNING};
use crate::traits::{Grown, Trait, Traits, standard};

fn pick_two(n: usize, rng: &mut Rng) -> (usize, usize) {
    let a = rng.below(n as u32) as usize;
    let mut b = rng.below(n as u32 - 1) as usize;
    if b >= a {
        b += 1;
    }
    (a, b)
}

#[test]
fn a_child_gets_one_copy_from_each_parent() {
    let mut rng = Rng::from_seed(1);
    let mut ids = Ids::default();
    let mo = Genome::stranger(&mut rng, &mut ids);
    let fa = Genome::stranger(&mut rng, &mut ids);
    let mut new = 0;
    for _ in 0..200 {
        let c = Genome::child(&mo, &fa, &mut rng, &mut ids);
        for l in 0..LOCI {
            let from = |a: &crate::genome::Allele, p: &Genome| p.loci[l].iter().any(|x| x == a);
            if !from(&c.loci[l][0], &mo) {
                new += 1;
            }
            if !from(&c.loci[l][1], &fa) {
                new += 1;
            }
        }
        assert_eq!(c.inbreeding(), 0.0);
    }
    // 200 children x 100 copies at 1 in 5000: about 4 new copies.
    assert!(new <= 15, "{new} mutations");
}

/// A closed group of N loses heterozygosity at 1/(2N) a generation (Wright 1931).
#[test]
fn small_groups_lose_variety_at_the_rate_drift_predicts() {
    const N: usize = 20;
    const GENS: usize = 10;
    let mut ratio = 0.0;
    let reps = 200;
    for seed in 0..reps {
        let mut rng = Rng::from_seed(seed);
        let mut ids = Ids::default();
        let mut gs: Vec<Genome> = (0..N)
            .map(|_| Genome::stranger(&mut rng, &mut ids))
            .collect();
        let h0 = heterozygosity(gs.iter());
        for _ in 0..GENS {
            gs = (0..N)
                .map(|_| {
                    let (a, b) = pick_two(N, &mut rng);
                    Genome::child(&gs[a], &gs[b], &mut rng, &mut ids)
                })
                .collect();
        }
        ratio += heterozygosity(gs.iter()) / h0;
    }
    ratio /= reps as f32;
    // Two distinct parents make the group behave as if a little bigger than N: Ne = N + 1/2.
    let law = (1.0 - 1.0 / (2.0 * (N as f32 + 0.5))).powi(GENS as i32);
    assert!(
        (ratio - law).abs() < 0.03,
        "kept {ratio:.3} of heterozygosity, law {law:.3}"
    );
}

/// First cousins' children are inbred 1/16, and die young about 3.5 points more often than an
/// unrelated couple's (Bittles and Black 2010).
#[test]
fn first_cousins_cost_lives() {
    let mut rng = Rng::from_seed(7);
    let mut ids = Ids::default();
    let (mut f, mut dead_cousin, mut dead_open) = (0.0, 0.0, 0.0);
    let reps = 20000;
    for _ in 0..reps {
        let mut s = || Genome::stranger(&mut rng, &mut ids);
        let (a, b, c, d, e, h) = (s(), s(), s(), s(), s(), s());
        let sib1 = Genome::child(&a, &b, &mut rng, &mut ids);
        let sib2 = Genome::child(&a, &b, &mut rng, &mut ids);
        let cousin1 = Genome::child(&sib1, &c, &mut rng, &mut ids);
        let cousin2 = Genome::child(&d, &sib2, &mut rng, &mut ids);
        let kid = Genome::child(&cousin1, &cousin2, &mut rng, &mut ids);
        let open = Genome::child(&e, &h, &mut rng, &mut ids);
        f += kid.inbreeding();
        // Weaknesses kill on top of the usual childhood deaths, about half of children.
        dead_cousin += 0.5 * (1.0 - kid.weak_survival());
        dead_open += 0.5 * (1.0 - open.weak_survival());
    }
    let n = reps as f32;
    let f = f / n;
    let excess = (dead_cousin - dead_open) / n;
    assert!((f - 1.0 / 16.0).abs() < 0.004, "inbreeding {f}");
    assert!((0.02..0.05).contains(&excess), "excess deaths {excess}");
}

/// The slope of children's trait on their parents' mean is the trait's heritability.
#[test]
fn children_resemble_parents_as_much_as_heritability_says() {
    let mut rng = Rng::from_seed(3);
    let mut ids = Ids::default();
    for t in [Trait::Stature, Trait::Boldness, Trait::Lifespan] {
        let (mut sxy, mut sxx, mut sx, mut sy) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let n = 20000;
        for _ in 0..n {
            let mo = Genome::stranger(&mut rng, &mut ids);
            let fa = Genome::stranger(&mut rng, &mut ids);
            let kid = Genome::child(&mo, &fa, &mut rng, &mut ids);
            let z = |g: &Genome, rng: &mut Rng| standard(g, &Grown::by_chance(rng), t) as f64;
            let x = 0.5 * (z(&mo, &mut rng) + z(&fa, &mut rng));
            let y = z(&kid, &mut rng);
            sx += x;
            sy += y;
            sxy += x * y;
            sxx += x * x;
        }
        let n = n as f64;
        let slope = (sxy - sx * sy / n) / (sxx - sx * sx / n);
        let h2 = t.heritability() as f64;
        assert!(
            (slope - h2).abs() < 0.07,
            "{}: slope {slope:.3}, heritability {h2}",
            t.name()
        );
    }
}

#[test]
fn boldness_dulls_fear_and_temper_sharpens_anger() {
    let mut rng = Rng::from_seed(5);
    let mut ids = Ids::default();
    let people: Vec<Traits> = (0..2000)
        .map(|_| {
            Traits::of(
                &Genome::stranger(&mut rng, &mut ids),
                &Grown::by_chance(&mut rng),
            )
        })
        .collect();
    for p in &people {
        let f = p.feelings();
        assert_eq!(f.fear < 1.0, p.temperament(Trait::Boldness) > 0.0);
        assert!(f.fear > 0.4 && f.fear < 1.6);
    }
    let (calm, hot): (Vec<&Traits>, Vec<&Traits>) = people
        .iter()
        .partition(|p| p.temperament(Trait::Temper) < 0.0);
    let mean = |v: &[&Traits]| v.iter().map(|p| p.feelings().anger).sum::<f32>() / v.len() as f32;
    assert!(mean(&hot) > mean(&calm) + 0.2);
}

/// Inherited in chunks, the tuning layer keeps its spread; a plain average of the parents
/// would halve it every generation.
#[test]
fn the_tuning_layer_does_not_wash_out() {
    const N: usize = 300;
    let mut rng = Rng::from_seed(11);
    let mut ids = Ids::default();
    let mut gs: Vec<Genome> = (0..N)
        .map(|_| Genome::stranger(&mut rng, &mut ids))
        .collect();
    let spread = |gs: &[Genome]| {
        let mut s = 0.0;
        for i in 0..TUNING {
            let v: Vec<f32> = gs.iter().map(|g| g.tuning()[i]).collect();
            let m = v.iter().sum::<f32>() / v.len() as f32;
            s += v.iter().map(|x| (x - m) * (x - m)).sum::<f32>() / v.len() as f32;
        }
        s / TUNING as f32
    };
    let before = spread(&gs);
    for _ in 0..10 {
        gs = (0..N)
            .map(|_| {
                let (a, b) = pick_two(N, &mut rng);
                Genome::child(&gs[a], &gs[b], &mut rng, &mut ids)
            })
            .collect();
    }
    let after = spread(&gs);
    assert!(after > before * 0.8, "tuning spread {before} -> {after}");
}

#[test]
fn the_same_seed_lives_the_same_band() {
    let rules = Rules { strangers: 1.0 };
    let run = || {
        let mut b = Band::founders(11, 42);
        for _ in 0..4 {
            b.pass(&[Trait::Patience], rules);
        }
        serde_json::to_string(&b.people).unwrap()
    };
    assert_eq!(run(), run());
}

/// A lone band of eleven mostly lives through 150 years: losing it should be rare bad luck,
/// not the usual end.
#[test]
fn a_lone_band_mostly_lives() {
    let rules = Rules { strangers: 0.0 };
    let mut alive = 0;
    for seed in 0..100 {
        let mut b = Band::founders(11, seed);
        for _ in 0..10 {
            b.pass(&[], rules);
        }
        alive += !b.people.is_empty() as u32;
    }
    assert!(alive >= 85, "{alive} of 100 bands alive after 150 years");
}

/// Children raised bold grow up bolder than children of the same band raised with no pick.
#[test]
fn raising_children_toward_a_trait_moves_them() {
    let rules = Rules { strangers: 0.0 };
    let (mut raised, mut plain) = (0.0, 0.0);
    for seed in 0..60 {
        let mut a = Band::founders(11, seed);
        let mut b = Band::founders(11, seed);
        for _ in 0..3 {
            a.pass(&[Trait::Boldness], rules);
            b.pass(&[], rules);
        }
        raised += a.mean_temperament(Trait::Boldness);
        plain += b.mean_temperament(Trait::Boldness);
    }
    assert!(
        raised > plain + 0.1 * 60.0,
        "raised {raised:.2}, plain {plain:.2} over 60 runs"
    );
}

/// A child can be raised only toward a gift it carries.
#[test]
fn no_one_is_raised_into_a_gift_they_lack() {
    let mut rng = Rng::from_seed(2);
    let mut ids = Ids::default();
    for _ in 0..500 {
        let g = Genome::stranger(&mut rng, &mut ids);
        let mut grown = Grown::by_chance(&mut rng);
        grown.raise(Trait::Sea);
        let t = Traits::of(&g, &grown);
        let copies = g.push(Trait::Sea);
        if copies == 0.0 {
            assert_eq!(t.gift(Trait::Sea), 1.0);
        } else {
            assert_eq!(t.gift(Trait::Sea), 1.25 + 0.25 * copies);
        }
    }
}

/// Picks beyond the number of elders do nothing: with no elders, a band given a pick lives
/// exactly as one given none.
#[test]
fn one_pick_per_elder() {
    let young = |seed| {
        let mut b = Band::founders(11, seed);
        b.people
            .retain(|p| p.age < crate::band::ELDER - crate::band::PASS_YEARS);
        b
    };
    let rules = Rules { strangers: 0.0 };
    let mut births = 0;
    for seed in 0..10 {
        let (mut a, mut b) = (young(seed), young(seed));
        a.pass(&[Trait::Boldness], rules);
        b.pass(&[], rules);
        assert_eq!(
            serde_json::to_string(&a.people).unwrap(),
            serde_json::to_string(&b.people).unwrap()
        );
        births += a.people.iter().filter(|p| p.mother.is_some()).count();
    }
    assert!(births > 0);
}
