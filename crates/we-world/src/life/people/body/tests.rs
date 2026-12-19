use super::*;

fn man() -> Body {
    Body::adult(Sex::Male, 30.0, &Build::default())
}

/// Lives `act` in `e` hour by hour, `care` first each hour, until `stop` or `cap` hours.
fn live_until(
    b: &mut Body,
    build: &Build,
    e: &Exposure,
    act: Act,
    cap: f32,
    care: impl Fn(&mut Body),
    stop: impl Fn(&Body) -> bool,
) -> f32 {
    let mut h = 0.0;
    while !stop(b) && h < cap {
        care(b);
        b.live(build, e, act, 0.1);
        h += 0.1;
    }
    h
}

fn dead(b: &Body) -> bool {
    b.dead.is_some()
}

#[test]
fn a_naked_body_at_rest_starts_to_shiver_between_25_and_29_c() {
    let build = Build::default();
    let shivers = |t: f32| {
        let mut b = man();
        b.live(&build, &Exposure::air(t), Act::Lie, 3.0);
        b.last.shiver_w > 1.0
    };
    assert!(!shivers(29.5));
    assert!(shivers(25.0));
}

#[test]
fn cold_water_takes_a_body_down_as_fast_as_the_survival_tables_say() {
    // US Coast Guard: expected time to exhaustion or unconsciousness, and to death, in water.
    for (water_c, lo, hi) in [
        (2.0, 0.25, 1.5),
        (7.0, 0.5, 3.0),
        (13.0, 1.0, 6.0),
        (18.0, 2.0, 40.0),
    ] {
        let build = Build::default();
        let mut b = man();
        let e = Exposure {
            water_c: Some(water_c),
            clo: 1.5,
            ..Exposure::air(water_c)
        };
        let h = live_until(
            &mut b,
            &build,
            &e,
            Act::Lie,
            60.0,
            |_| {},
            |b| !b.conscious(),
        );
        assert!(
            h >= lo && h <= hi,
            "{water_c} °C: unconscious after {h:.1} h"
        );
    }
}

#[test]
fn fasting_with_water_kills_a_lean_adult_in_about_two_months() {
    let build = Build::default();
    let mut b = man();
    let e = Exposure {
        clo: 1.0,
        ..Exposure::air(18.0)
    };
    let h = live_until(
        &mut b,
        &build,
        &e,
        Act::Sit,
        24.0 * 150.0,
        |b| {
            b.drink(0.1);
        },
        dead,
    );
    let days = h / 24.0;
    assert_eq!(b.dead, Some(Death::Starved));
    assert!((40.0..=75.0).contains(&days), "{days:.1} days");
    // Death comes with a body mass index near 13 (Leiter and Marliss 1982).
    let bmi = b.kg() / (b.height_m * b.height_m);
    assert!((11.0..=15.0).contains(&bmi), "body mass index {bmi:.1}");
}

#[test]
fn without_water_a_resting_body_lasts_days_and_less_in_the_heat() {
    let build = Build::default();
    let days = |t: f32, act: Act| {
        let mut b = man();
        let e = Exposure {
            clo: 0.5,
            ..Exposure::air(t)
        };
        let h = live_until(
            &mut b,
            &build,
            &e,
            act,
            24.0 * 30.0,
            |b| {
                if b.gut_kcal < 100.0 {
                    b.eat(600.0, 0.0);
                }
            },
            dead,
        );
        assert_eq!(b.dead, Some(Death::Thirst), "{t} °C");
        h / 24.0
    };
    // Adolph 1947: resting in the shade without water, about a week and a half in the cool,
    // two to three days in desert heat.
    let cool = days(15.0, Act::Sit);
    let hot = days(38.0, Act::Walk);
    assert!((5.0..=13.0).contains(&cool), "cool {cool:.1} days");
    assert!(hot < 3.5, "hot {hot:.1} days");
}

#[test]
fn sweat_in_hard_work_in_the_heat_is_half_to_two_litres_an_hour() {
    let build = Build::default();
    let mut b = man();
    let e = Exposure {
        clo: 0.3,
        ..Exposure::air(30.0)
    };
    for _ in 0..10 {
        b.drink(1.0);
        b.live(&build, &e, Act::Run, 0.1);
    }
    let l_h = b.last.sweat_w / EVAP_WH_L;
    // Sawka et al. 2007 (ACSM): 0.5-2 L/h.
    assert!((0.5..=2.0).contains(&l_h), "{l_h:.2} L/h");
    assert!(b.core_c > 37.3 && b.core_c < 39.5, "{}", b.core_c);
}

#[test]
fn a_forager_s_day_costs_about_twice_the_resting_burn() {
    let build = Build::default();
    let mut b = man();
    let day = [
        (Act::Sleep, 8.0),
        (Act::Sit, 6.0),
        (Act::Stand, 3.0),
        (Act::Walk, 4.0),
        (Act::Carry, 2.0),
        (Act::Work, 1.0),
    ];
    let e = Exposure {
        clo: 1.0,
        ..Exposure::air(22.0)
    };
    let mut kcal = 0.0;
    for (act, h) in day {
        // Three meals a day, about what such a day burns.
        if matches!(act, Act::Sit | Act::Walk | Act::Work) {
            b.eat(1100.0, 0.3);
        }
        let mut left = h;
        while left > 0.0 {
            b.drink(0.2);
            b.live(&build, &e, act, 0.5);
            kcal += b.last.kcal_day / 24.0 * 0.5;
            left -= 0.5;
        }
    }
    let ratio = kcal / b.resting_kcal_day(&build);
    // Pontzer et al. 2012, Hadza: 1.8-2.3; FAO/WHO/UNU 2004 "vigorous": 2.0-2.4.
    assert!(
        (1.8..=2.4).contains(&ratio),
        "{ratio:.2}× resting, {kcal:.0} kcal"
    );
}

#[test]
fn left_to_sleep_when_it_can_an_adult_sleeps_seven_to_nine_hours() {
    let build = Build::default();
    let mut b = man();
    let mut slept = 0.0;
    for d in 0..20 {
        for t in 0..240 {
            let hour = t as f32 / 10.0;
            let e = Exposure {
                clo: 3.0,
                hour,
                ..Exposure::air(18.0)
            };
            let act = if !(9.0..21.0).contains(&hour) {
                Act::Sleep
            } else {
                Act::Sit
            };
            if b.gut_kcal < 200.0 {
                b.eat(800.0, 0.3);
            }
            b.drink(0.2);
            b.live(&build, &e, act, 0.1);
            if d >= 10 && b.asleep {
                slept += 0.1;
            }
        }
    }
    let h = slept / 10.0;
    assert!((7.0..=9.0).contains(&h), "{h:.1} h a night");
}

#[test]
fn kept_awake_it_falls_asleep_on_its_feet_within_two_days() {
    let build = Build::default();
    let mut b = man();
    let mut h = 0.0;
    while !b.asleep && h < 100.0 {
        b.drink(0.1);
        if b.gut_kcal < 200.0 {
            b.eat(500.0, 0.1);
        }
        b.live(
            &build,
            &Exposure {
                clo: 1.0,
                hour: h % 24.0,
                ..Exposure::air(18.0)
            },
            Act::Stand,
            0.1,
        );
        h += 0.1;
    }
    assert!((20.0..=48.0).contains(&h), "awake {h:.1} h");
}

#[test]
fn clothes_decide_a_norwegian_winter_night() {
    // A night at -5 °C with a light wind, standing about: furs hold the core, wool alone leaves
    // it shivering, naked is deadly within the night.
    let build = Build::default();
    let night = |clo: f32| {
        let mut b = man();
        let e = Exposure {
            wind_ms: 3.0,
            clo,
            ..Exposure::air(-5.0)
        };
        b.eat(1500.0, 0.3);
        let h = live_until(
            &mut b,
            &build,
            &e,
            Act::Stand,
            12.0,
            |_| {},
            |b| !b.conscious(),
        );
        (h, b.core_c, b.feel(&build).cold)
    };
    let (_, furs, furs_cold) = night(3.5);
    let (_, _, wool_cold) = night(1.5);
    let (naked_h, _, _) = night(0.0);
    assert!(furs > 36.5, "furs: core {furs:.1}");
    assert!(
        wool_cold > furs_cold,
        "wool {wool_cold:.2} furs {furs_cold:.2}"
    );
    assert!(naked_h < 8.0, "naked: unconscious after {naked_h:.1} h");
}

#[test]
fn rain_soaks_clothes_and_wet_clothes_keep_less_warmth() {
    let build = Build::default();
    let walk = |rain: f32| {
        let mut b = man();
        let e = Exposure {
            wind_ms: 4.0,
            rain_mm_h: rain,
            clo: 1.5,
            ..Exposure::air(4.0)
        };
        b.eat(1000.0, 0.2);
        b.live(&build, &e, Act::Stand, 4.0);
        b
    };
    let dry = walk(0.0);
    let wet = walk(3.0);
    assert!(wet.wet > 0.9 && dry.wet == 0.0);
    assert!(wet.core_c < dry.core_c || wet.last.shiver_w > dry.last.shiver_w);
}

#[test]
fn make_up_changes_the_body() {
    let base = Build::default();
    let cold_hardy = Build {
        cold_skin: 1.4,
        shiver: 1.2,
        ..base
    };
    let cool = |build: &Build| {
        let mut b = Body::adult(Sex::Male, 30.0, build);
        let e = Exposure {
            water_c: Some(8.0),
            clo: 1.0,
            ..Exposure::air(8.0)
        };
        b.live(build, &e, Act::Lie, 1.0);
        b.core_c
    };
    assert!(cool(&cold_hardy) > cool(&base));
    let tall = Build { size: 1.1, ..base };
    let t = Body::adult(Sex::Male, 30.0, &tall);
    let m = man();
    assert!(t.kg() > m.kg() && t.resting_kcal_day(&tall) > m.resting_kcal_day(&base));
}

#[test]
fn a_stomach_holds_only_so_much_and_the_dead_take_nothing() {
    let mut b = man();
    let took = b.eat(10_000.0, 1.0);
    assert!(took < 4000.0 && took > 2000.0, "{took}");
    assert_eq!(b.eat(100.0, 0.0), 0.0);
    let mut c = man();
    c.dead = Some(Death::Cold);
    assert_eq!(c.eat(100.0, 0.0), 0.0);
    assert_eq!(c.drink(1.0), 0.0);
}

#[test]
fn a_woman_is_smaller_burns_less_and_carries_more_fat() {
    let build = Build::default();
    let w = Body::adult(Sex::Female, 30.0, &build);
    let m = man();
    assert!(w.kg() < m.kg());
    assert!(w.fat_kg / w.kg() > m.fat_kg / m.kg());
    let (wk, mk) = (w.resting_kcal_day(&build), m.resting_kcal_day(&build));
    // Schofield 1985 at these weights: about 1,290 and 1,600 kcal a day.
    assert!(
        (1200.0..1400.0).contains(&wk) && (1500.0..1700.0).contains(&mk),
        "{wk} {mk}"
    );
}
