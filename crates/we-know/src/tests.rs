use we_genes::band::Rules;

use crate::band::{KnowingBand, LEADER_AGE, LINE_OF_MASTERS, Ways};
use crate::{CRAFTS, Craft, MASTER};

const NONE: Rules = Rules { strangers: 0.0 };
const CLOSED: Ways = Ways {
    watch: false,
    teach: false,
    find_alone: false,
};

#[test]
fn know_how_no_one_passes_on_dies_with_the_founders() {
    for seed in 0..20 {
        let mut b = KnowingBand::founders(11, seed, CLOSED, NONE);
        assert_eq!(b.crafts_known(), 4);
        b.live(110);
        assert!(b.band.people.iter().all(|p| p.age < 100), "founders gone");
        assert_eq!(b.crafts_known(), 0, "seed {seed}");
        for c in CRAFTS {
            assert!(b.lost_in[c as usize].is_some());
            assert_eq!(b.found_again[c as usize], 0);
        }
    }
}

#[test]
fn the_last_holder_takes_a_craft_with_them() {
    let mut b = KnowingBand::founders(11, 3, CLOSED, NONE);
    assert_eq!(b.knowers(Craft::Plant), 1);
    let planter = *b
        .know
        .iter()
        .find(|(_, k)| k.knows(Craft::Plant))
        .expect("a planter")
        .0;
    b.band.people.retain(|p| p.id != planter);
    b.live_year();
    assert_eq!(b.knowers(Craft::Plant), 0);
    assert_eq!(b.lost_in[Craft::Plant as usize], Some(1));
    assert_eq!(b.losses[Craft::Plant as usize], 1);
}

#[test]
fn teaching_keeps_the_everyday_crafts_for_generations() {
    for seed in 0..30 {
        let mut b = KnowingBand::founders(11, seed, Ways::ALL, NONE);
        b.live(150);
        if b.band.people.is_empty() {
            continue;
        }
        assert!(b.knowers(Craft::Fire) > 0, "seed {seed} lost fire");
        assert!(b.tradition(Craft::Fire), "seed {seed}");
    }
}

#[test]
fn taught_children_know_more_than_children_who_only_watch() {
    let mean_child_level = |ways: Ways| {
        let (mut s, mut n) = (0.0, 0.0);
        for seed in 0..20 {
            let mut b = KnowingBand::founders(11, seed, ways, NONE);
            b.live(30);
            for p in b.band.people.iter().filter(|p| (10..16).contains(&p.age)) {
                let k = b.of(p.id);
                s += CRAFTS.iter().map(|&c| k.level(c)).sum::<f32>();
                n += 1.0;
            }
        }
        s / n
    };
    let watched = mean_child_level(Ways {
        teach: false,
        ..Ways::ALL
    });
    let taught = mean_child_level(Ways::ALL);
    assert!(taught > watched * 1.5, "taught {taught} watched {watched}");
}

#[test]
fn leaders_take_a_line_of_masters() {
    let mut any = false;
    for seed in 0..30 {
        let mut b = KnowingBand::founders(11, seed, Ways::ALL, NONE);
        for _ in 0..150 {
            b.live_year();
            for (id, c) in b.leader_candidates() {
                // Three generations of masters cannot fit in the first forty years.
                assert!(b.year() >= 40, "seed {seed} year {}", b.year());
                assert_ne!(c, Craft::Fire);
                assert!(b.of(id).level(c) >= MASTER);
                assert!(b.masters_in_line(id, c) >= LINE_OF_MASTERS);
                let p = b.band.people.iter().find(|p| p.id == id).expect("alive");
                assert!(p.age >= LEADER_AGE);
                any = true;
            }
        }
    }
    assert!(any, "some band can put forward a leader within 150 years");
}

#[test]
fn the_band_lives_the_same_life_whatever_it_learns() {
    let mut a = KnowingBand::founders(11, 9, CLOSED, NONE);
    let mut b = KnowingBand::founders(11, 9, Ways::ALL, NONE);
    a.live(60);
    b.live(60);
    let ids = |k: &KnowingBand| k.band.people.iter().map(|p| p.id).collect::<Vec<_>>();
    assert_eq!(ids(&a), ids(&b));
}

#[test]
fn the_same_seed_gives_the_same_know_how() {
    let run = || {
        let mut b = KnowingBand::founders(11, 5, Ways::ALL, NONE);
        b.live(80);
        serde_json::to_string(&(&b.know, &b.trade)).expect("json")
    };
    assert_eq!(run(), run());
}
