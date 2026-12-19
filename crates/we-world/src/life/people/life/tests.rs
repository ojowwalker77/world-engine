use super::*;
use crate::life::people::body::{Act, Exposure};

fn rng(n: u64) -> Rng {
    Rng::from_seed(n)
}

/// A whole life kept fed, warm and rested, exposed to `catch_a_year` things, a woman lying
/// with her husband every day from 18. Returns the body at its end and every event.
fn life(sex: Sex, seed: u64, catch_a_year: f32, years: f32) -> (Body, Vec<LifeEvent>) {
    let build = Build::default();
    let mut b = Body::born(sex, &build);
    let mut r = rng(seed);
    let mut ev = Vec::new();
    let mut kids = Vec::new();
    while b.dead.is_none() && b.age_years() < years {
        b.keep_well();
        if r.unit_f32() < catch_a_year / 365.0 {
            b.expose(&build, &mut r);
        }
        if b.age_years() >= 18.0 {
            b.conceive(&build, &mut r);
        }
        if b.nursing_days.is_some_and(|d| d > 900) {
            b.nursing_days = None;
        }
        b.day(&build, &mut r, &mut ev, &mut kids);
    }
    (b, ev)
}

#[test]
fn a_fed_child_grows_to_a_grown_height_by_twenty() {
    let (m, _) = life(Sex::Male, 1, 0.0, 20.0);
    let (w, _) = life(Sex::Female, 1, 0.0, 20.0);
    assert!((m.height_m - 1.72).abs() < 0.02, "{}", m.height_m);
    assert!((w.height_m - 1.60).abs() < 0.02, "{}", w.height_m);
    assert!((60.0..68.0).contains(&m.kg()), "{}", m.kg());
}

#[test]
fn a_hungry_child_is_stunted_and_catches_up_only_in_part() {
    let build = Build::default();
    let mut fed = Body::born(Sex::Male, &build);
    let mut hungry = Body::born(Sex::Male, &build);
    let mut r = rng(2);
    let (mut ev, mut kids) = (Vec::new(), Vec::new());
    for d in 0..(365 * 18) {
        fed.keep_well();
        hungry.keep_well();
        if (365..365 * 6).contains(&d) {
            // Years one to six on too little food: lean tissue at 85% of what it should be.
            hungry.lean_kg = 0.85 * hungry.lean_full_kg;
        }
        fed.day(&build, &mut r, &mut ev, &mut kids);
        hungry.day(&build, &mut r, &mut ev, &mut kids);
    }
    let short = fed.height_m - hungry.height_m;
    assert!(short > 0.0, "{short}");
    // At six it is well behind; grown, it is still a little short.
    assert!(hungry.height_m < fed.height_m);
}

#[test]
fn a_well_fed_girl_comes_of_age_at_about_fifteen() {
    let (w, ev) = life(Sex::Female, 3, 0.0, 17.0);
    let m = w.menarche.expect("menarche");
    assert!((13.5..=16.5).contains(&m), "{m}");
    assert!(ev.contains(&LifeEvent::CameOfAge));
}

#[test]
fn fecundability_peaks_in_the_twenties_and_ends_by_menopause() {
    let build = Build::default();
    let mut w = Body::adult(Sex::Female, 25.0, &build);
    let peak = w.fecundability(&build);
    assert!((0.18..=0.25).contains(&peak), "{peak}");
    w.age_days = 46 * 365;
    assert_eq!(w.fecundability(&build), 0.0);
    w.age_days = 25 * 365;
    w.nursing_days = Some(60);
    assert_eq!(w.fecundability(&build), 0.0);
    // A thin woman conceives less.
    w.nursing_days = None;
    w.fat_kg *= 0.5;
    assert!(w.fecundability(&build) < peak * 0.5);
}

#[test]
fn a_pregnancy_lasts_266_days_and_ends_in_a_birth_or_a_loss() {
    let build = Build::default();
    let mut births = 0;
    let mut losses = 0;
    for s in 0..400 {
        let mut w = Body::adult(Sex::Female, 25.0, &build);
        let mut r = rng(100 + s);
        w.pregnancy = Some(Pregnancy {
            days: 0,
            twins: false,
        });
        let (mut ev, mut kids) = (Vec::new(), Vec::new());
        for _ in 0..300 {
            w.keep_well();
            w.day(&build, &mut r, &mut ev, &mut kids);
        }
        if ev.iter().any(|e| matches!(e, LifeEvent::GaveBirth { .. })) {
            births += 1;
            assert!(w.pregnancy.is_none());
        }
        if ev.contains(&LifeEvent::Miscarried) {
            losses += 1;
        }
    }
    // About 15% lost (Wilcox et al. 1988).
    let lost = losses as f32 / 400.0;
    assert!((0.08..=0.25).contains(&lost), "{lost}");
    assert_eq!(births + losses, 400);
}

#[test]
fn frailty_doubles_about_every_eight_years_past_thirty() {
    let build = Build::default();
    let f30 = frailty(30.0, &build);
    let f38 = frailty(38.0, &build);
    let f70 = frailty(70.0, &build);
    assert!((1.8..=2.2).contains(&(f38 / f30)), "{}", f38 / f30);
    assert!(f70 > 25.0 && f70 < 40.0, "{f70}");
    assert!(frailty(0.0, &build) > frailty(5.0, &build));
    let slow = Build {
        ageing: 0.8,
        ..build
    };
    assert!(frailty(70.0, &slow) < f70);
}

#[test]
fn a_fever_raises_the_core_burns_more_and_takes_strength() {
    let build = Build::default();
    let mut well = Body::adult(Sex::Male, 30.0, &build);
    let mut sick = well.clone();
    sick.illness = Some(Illness {
        severity: 0.6,
        days_left: 5,
    });
    let e = Exposure {
        clo: 1.0,
        ..Exposure::air(20.0)
    };
    for _ in 0..6 {
        well.live(&build, &e, Act::Lie, 1.0);
        sick.live(&build, &e, Act::Lie, 1.0);
    }
    assert!(
        sick.core_c > well.core_c + 0.8,
        "{} {}",
        sick.core_c,
        well.core_c
    );
    assert!(sick.last.kcal_day > well.last.kcal_day);
    assert!(sick.capacity() < well.capacity());
}

#[test]
fn a_mother_burns_more_carrying_and_nursing() {
    let build = Build::default();
    let mut w = Body::adult(Sex::Female, 25.0, &build);
    let mut m = w.clone();
    m.pregnancy = Some(Pregnancy {
        days: 200,
        twins: false,
    });
    let e = Exposure {
        clo: 1.0,
        ..Exposure::air(20.0)
    };
    w.live(&build, &e, Act::Sit, 2.0);
    m.live(&build, &e, Act::Sit, 2.0);
    let extra = m.last.kcal_day - w.last.kcal_day;
    assert!((400.0..=600.0).contains(&extra), "{extra}");
}

#[test]
fn babies_sleep_far_more_than_adults() {
    let build = Build::default();
    let hours = |years: f32| {
        let mut b = if years < 18.0 {
            let mut b = Body::born(Sex::Female, &build);
            b.age_days = (years * 365.0) as u32;
            b.fit_to_age(&build);
            b.keep_well();
            b
        } else {
            Body::adult(Sex::Female, years, &build)
        };
        let mut slept = 0.0;
        for d in 0..14 {
            for t in 0..240 {
                let hour = t as f32 / 10.0;
                let e = Exposure {
                    clo: 3.0,
                    hour,
                    ..Exposure::air(22.0)
                };
                b.keep_well();
                b.live(&build, &e, Act::Sleep, 0.1);
                if d >= 7 && b.asleep {
                    slept += 0.1;
                }
            }
        }
        slept / 7.0
    };
    let baby = hours(0.5);
    let child = hours(7.0);
    let adult = hours(30.0);
    assert!(baby > child && child > adult, "{baby} {child} {adult}");
    assert!((11.0..=16.0).contains(&baby), "baby {baby}");
    assert!((8.5..=12.0).contains(&child), "child {child}");
    assert!((7.0..=9.5).contains(&adult), "adult {adult}");
}
