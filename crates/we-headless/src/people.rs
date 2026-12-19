//! `--people DIR`: put human bodies through a year of the land's own weather and hold what
//! happens to them against what happens to real people.
//!
//! The world runs one year day by day and its weather is kept: air temperature hour by hour,
//! wind, rain. Then bodies live through it. Nothing here is how people behave on the land:
//! the bench feeds them, dresses them and sets their day by a fixed routine, the way a lab
//! would, to measure what the body costs in this climate.
//!
//! - A year outdoors: a grown man and woman work a forager's day out of doors all year (walking,
//!   carrying, heavy work) and sleep in a shelter that keeps off wind and rain but is as cold as
//!   the night outside, under furs and bedding. They dress for each hour's cold and wind, eat
//!   when hungry and drink when thirsty. Month by month: food burned,
//!   water lost, sleep, how often the core drops below 35.5 °C.
//! - The coldest night: standing out all night in it naked, in wool, in furs.
//! - In the lake: falling in, dressed, in the coldest and warmest month.
//!
//! The lake's water is taken as the last 30 days' mean air, never below 1 °C under ice: the
//! world does not keep water temperature yet.

use std::fmt::Write as _;

use we_core::prelude::*;
use we_world::life::animals::{self, Sex};
use we_world::life::people::{Act, Body, Build, Exposure};
use we_world::weather::{Calendar, Weather};

use crate::health::Check;

/// One day's weather, as bodies feel it.
#[derive(Clone, Copy, Debug)]
pub struct Day {
    /// Air at each hour, °C.
    pub air: [f32; 24],
    pub wind_ms: f32,
    pub rain_mm: f32,
}

/// The land's year.
pub fn year(sim: &mut Sim<NoGame>, days: u32) -> Vec<Day> {
    let per_day = sim.world().resource::<Calendar>().ticks_per_day.max(1) as u64;
    let mut out = Vec::new();
    for _ in 0..days {
        sim.run(per_day);
        let w = sim.world().resource::<Weather>();
        let mut air = [0.0; 24];
        for (h, a) in air.iter_mut().enumerate() {
            *a = animals::temp_at(w, h as u32);
        }
        out.push(Day {
            air,
            wind_ms: w.wind as f32 / 10.0,
            rain_mm: w.rain as f32 / 10.0,
        });
    }
    out
}

/// A month of a body's year outdoors.
#[derive(Clone, Copy, Debug, Default)]
pub struct Month {
    pub air_c: f32,
    pub kcal_day: f32,
    pub water_l_day: f32,
    pub sleep_h: f32,
    /// Hours a day with the core below 35.5 °C.
    pub chilled_h: f32,
    /// Hours a day shivering.
    pub shiver_h: f32,
    pub low_core: f32,
    pub kg: f32,
}

/// The routine of an outdoor working day, by hour from midnight.
fn routine(hour: u32) -> Act {
    match hour {
        0..=5 | 22..=23 => Act::Sleep,
        6 | 12 | 18 | 19 => Act::Sit,
        7..=9 => Act::Walk,
        10 | 11 => Act::Carry,
        13 | 14 => Act::Work,
        15..=17 => Act::Stand,
        20 | 21 => Act::Sit,
        _ => Act::Stand,
    }
}

/// A body living the routine out of doors every day of `year`.
pub fn outdoors(sex: Sex, year: &[Day]) -> (Vec<Month>, Option<String>) {
    let build = Build::default();
    let mut b = Body::adult(sex, 30.0, &build);
    let mut months = vec![Month::default(); year.len().div_ceil(30)];
    let mut died = None;
    for (d, day) in year.iter().enumerate() {
        let mean = day.air.iter().sum::<f32>() / 24.0;
        let m = &mut months[d / 30];
        m.air_c += mean / 30.0;
        for hour in 0..24u32 {
            let act = routine(hour);
            // Dressed for the hour's cold, as people do: what keeps skin comfortable at this
            // work (ISO 9920 / ISO 11079: (33.5 °C - air) / (0.155 × heat given off per m²),
            // less the air's own layer), from a linen shift to wool and furs at 4.5 clo; to
            // sleep, furs and bedding up to reindeer-skin bags of about 7 clo.
            let air = day.air[hour as usize];
            let given_w_m2 = 0.75 * 45.0 * act.ratio();
            let wind = if act.lying() { 0.0 } else { day.wind_ms };
            let hc = if wind < 0.15 {
                3.1
            } else {
                (8.3 * wind.sqrt()).max(3.1)
            };
            let air_layer = 1.0 / (hc + 4.7);
            // Wind presses clothes thin (the body uses the same 1 / (1 + 0.08 v)).
            let want = ((33.5 - air) / given_w_m2 - air_layer) / 0.155 * (1.0 + 0.08 * wind);
            let clo = want.clamp(0.3, if act.lying() { 7.0 } else { 4.5 });
            let e = Exposure {
                air_c: air,
                wind_ms: wind,
                rain_mm_h: if act.lying() { 0.0 } else { day.rain_mm / 24.0 },
                water_c: None,
                radiant_w: 0.0,
                clo,
                wet_keeps: 0.5,
                hour: hour as f32,
            };
            let f = b.feel(&build);
            if !act.lying() && (f.hunger > 0.3 || hour == 6 || hour == 18) {
                b.eat(1000.0, 0.3);
            }
            if f.thirst > 0.2 || hour == 12 {
                b.drink(0.7);
            }
            let core0 = b.core_c;
            b.live(&build, &e, act, 1.0);
            m.kcal_day += b.last.kcal_day / 24.0 / 30.0;
            m.water_l_day += b.last.water_l_day / 24.0 / 30.0;
            m.sleep_h += if b.asleep { 1.0 / 30.0 } else { 0.0 };
            m.chilled_h += if b.core_c < 35.5 { 1.0 / 30.0 } else { 0.0 };
            m.shiver_h += if b.last.shiver_w > 20.0 {
                1.0 / 30.0
            } else {
                0.0
            };
            m.low_core = if m.low_core == 0.0 {
                b.core_c.min(core0)
            } else {
                m.low_core.min(b.core_c)
            };
            if let Some(dd) = b.dead {
                died = Some(format!(
                    "{} on day {} at {hour}:00, {act:?} in {air:.1} °C, wind {:.1} m/s, {clo:.1} clo, \
                     wet {:.2}, sugar {:.0} kcal, fat {:.1} kg",
                    dd.key(),
                    d + 1,
                    e.wind_ms,
                    b.wet,
                    b.glycogen,
                    b.fat_kg
                ));
                break;
            }
        }
        m.kg = b.kg();
        if died.is_some() {
            break;
        }
    }
    (months, died)
}

/// Hours until a body standing out from dusk in this air goes down (or `cap`).
pub fn night_out(air_c: f32, wind_ms: f32, clo: f32, cap: f32) -> f32 {
    let build = Build::default();
    let mut b = Body::adult(Sex::Male, 30.0, &build);
    b.eat(1000.0, 0.3);
    let e = Exposure {
        wind_ms,
        clo,
        hour: 18.0,
        ..Exposure::air(air_c)
    };
    let mut h = 0.0;
    while b.conscious() && h < cap {
        b.live(&build, &e, Act::Stand, 0.1);
        h += 0.1;
    }
    h
}

/// Hours until a dressed body that falls into water at `water_c` and keeps still (as survival
/// advice says) loses consciousness.
pub fn in_the_lake(water_c: f32) -> f32 {
    let build = Build::default();
    let mut b = Body::adult(Sex::Male, 30.0, &build);
    let e = Exposure {
        water_c: Some(water_c),
        clo: 1.5,
        ..Exposure::air(water_c)
    };
    let mut h = 0.0;
    while b.conscious() && h < 48.0 {
        b.live(&build, &e, Act::Lie, 0.05);
        h += 0.05;
    }
    h
}

/// Everything the bench found.
pub struct Bench {
    pub land: &'static str,
    pub man: Vec<Month>,
    pub woman: Vec<Month>,
    pub man_died: Option<String>,
    pub woman_died: Option<String>,
    pub coldest_c: f32,
    pub coldest_wind: f32,
    pub night: [(f32, f32); 3],
    pub lake: [(f32, f32); 2],
}

pub fn bench(sim: &mut Sim<NoGame>, land: &'static str) -> Bench {
    let y = year(sim, 360);
    let (man, man_died) = outdoors(Sex::Male, &y);
    let (woman, woman_died) = outdoors(Sex::Female, &y);
    let cold = y
        .iter()
        .min_by(|a, b| a.air[5].total_cmp(&b.air[5]))
        .copied()
        .unwrap_or(Day {
            air: [0.0; 24],
            wind_ms: 0.0,
            rain_mm: 0.0,
        });
    let night = [0.0, 1.5, 3.5].map(|clo| (clo, night_out(cold.air[5], cold.wind_ms, clo, 14.0)));
    let month_air: Vec<f32> = (0..12)
        .map(|m| {
            y[m * 30..m * 30 + 30]
                .iter()
                .map(|d| d.air.iter().sum::<f32>() / 24.0)
                .sum::<f32>()
                / 30.0
        })
        .collect();
    let (cold_m, warm_m) = (0..12).fold((0, 0), |(c, w), m| {
        (
            if month_air[m] < month_air[c] { m } else { c },
            if month_air[m] > month_air[w] { m } else { w },
        )
    });
    let lake = [cold_m, warm_m].map(|m| {
        let water = month_air[m].max(1.0);
        (water, in_the_lake(water))
    });
    Bench {
        land,
        man,
        woman,
        man_died,
        woman_died,
        coldest_c: cold.air[5],
        coldest_wind: cold.wind_ms,
        night,
        lake,
    }
}

fn coldest_warmest(m: &[Month]) -> (Month, Month) {
    let mut c = m[0];
    let mut w = m[0];
    for x in m {
        if x.air_c < c.air_c {
            c = *x;
        }
        if x.air_c > w.air_c {
            w = *x;
        }
    }
    (c, w)
}

pub fn checks(b: &Bench) -> Vec<Check> {
    let mut out = Vec::new();
    let (mc, mw) = coldest_warmest(&b.man);
    let (wc, _) = coldest_warmest(&b.woman);
    let alive = (b.man_died.is_none() && b.woman_died.is_none()) as u8 as f64;
    out.push(Check {
        name: "dressed bodies live the year",
        what: "a man and a woman working out of doors all year, dressed, fed and sleeping under furs, \
               are alive at its end"
            .into(),
        value: alive,
        low: 1.0,
        high: 1.0,
        unit: "yes",
        source: "people have lived through Norwegian winters out of doors in wool and furs since the \
                 Stone Age; a body that dies here is a body that is wrong",
        skipped: None,
    });
    out.push(Check {
        name: "winter food",
        what: "food an outdoor working man burns a day in the coldest month".into(),
        value: mc.kcal_day as f64,
        low: 3000.0,
        high: 5000.0,
        unit: "kcal a day",
        source: "cold-weather field rations 4,000-4,500 kcal (US Army MCW); Inuit and Saami hunters \
                 3,000-4,500 (Leonard et al. 2002)",
        skipped: None,
    });
    out.push(Check {
        name: "cold costs more",
        what: "food burned in the coldest month against the warmest".into(),
        value: (mc.kcal_day / mw.kcal_day.max(1.0)) as f64,
        low: 1.0,
        high: 1.35,
        unit: "×",
        source: "energy needs rise a few percent to about a quarter in the cold, mostly from \
                 shivering and heavy clothing (Institute of Medicine 1996, Nutritional Needs in \
                 Cold and High-Altitude Environments)",
        skipped: None,
    });
    out.push(Check {
        name: "woman burns less",
        what: "food the woman burns against the man, coldest month".into(),
        value: (wc.kcal_day / mc.kcal_day.max(1.0)) as f64,
        low: 0.7,
        high: 0.9,
        unit: "×",
        source: "Hadza women burn 71% of the men's daily energy (Pontzer et al. 2012); \
                 FAO/WHO/UNU 2004 tables give about 75-85% at the same activity",
        skipped: None,
    });
    out.push(Check {
        name: "water a day",
        what: "water an outdoor working man loses a day, warmest month".into(),
        value: mw.water_l_day as f64,
        low: 2.0,
        high: 6.0,
        unit: "L a day",
        source: "2.5-3.7 L in temperate climates for moderately active adults, more with hard work \
                 (Institute of Medicine 2005; Sawka et al. 2007)",
        skipped: None,
    });
    let sleep = b.man.iter().map(|m| m.sleep_h).sum::<f32>() / b.man.len().max(1) as f32;
    out.push(Check {
        name: "sleep",
        what: "hours a night the man sleeps across the year".into(),
        value: sleep as f64,
        low: 5.7,
        high: 9.0,
        unit: "h",
        source: "7-9 h for adults (Hirshkowitz et al. 2015); 5.7-7.1 h in three pre-industrial \
                 peoples (Yetish et al. 2015)",
        skipped: None,
    });
    let naked = b.night[0].1;
    out.push(Check {
        name: "naked night",
        what: format!(
            "hours until a naked man standing out on the coldest night ({:.1} °C, wind {:.1} m/s) \
             can no longer move",
            b.coldest_c, b.coldest_wind
        ),
        value: naked as f64,
        low: 0.5,
        high: 12.0,
        unit: "h",
        source: "cold exposure: below about 0 °C an unclothed body cannot make enough heat and \
                 cools to collapse within hours (Brown et al. 2012; Castellani et al. 2006)",
        skipped: (b.coldest_c > 2.0).then(|| "the coldest night is above 2 °C".to_string()),
    });
    out.push(Check {
        name: "furs hold",
        what:
            "hours a man in furs stands out on the coldest night before going down (14 = all night)"
                .into(),
        value: b.night[2].1 as f64,
        low: 13.9,
        high: 14.1,
        unit: "h",
        source: "about 3.5 clo is enough for standing about at -10 °C (ISO 11079 required \
                 insulation)",
        skipped: None,
    });
    let (water_c, h) = b.lake[0];
    out.push(Check {
        name: "lake in winter",
        what: format!(
            "hours until a dressed man in the lake in the coldest month ({water_c:.1} °C) goes down"
        ),
        value: h as f64,
        low: 0.25,
        high: 3.0,
        unit: "h",
        source: "US Coast Guard survival tables: 0.3-4.5 °C water, exhaustion or unconsciousness \
                 in 15-30 min, survival 30-90 min; 4.5-10 °C, 30-60 min and 1-3 h",
        skipped: None,
    });
    out
}

pub fn write(dir: &str, b: &Bench, checks: &[Check]) -> std::io::Result<()> {
    let mut s = String::new();
    let _ = writeln!(s, "# Human bodies in a year of the {} weather\n", b.land);
    let _ = writeln!(
        s,
        "A grown man (172 cm) and woman (160 cm) work out of doors every day and sleep in an \
         unheated shelter under furs. The bench feeds, dresses and sets their day; nothing here is how people behave.\n"
    );
    for (who, months, died) in [
        ("Man", &b.man, &b.man_died),
        ("Woman", &b.woman, &b.woman_died),
    ] {
        let _ = writeln!(
            s,
            "## {who}{}\n",
            died.as_ref()
                .map(|d| format!(" (died: {d})"))
                .unwrap_or_default()
        );
        let _ = writeln!(
            s,
            "| month | air °C | kcal a day | water L a day | sleep h | shivering h a day | core under 35.5 °C, h a day | lowest core °C | kg |\n|---|---|---|---|---|---|---|---|---|"
        );
        for (i, m) in months.iter().enumerate() {
            let _ = writeln!(
                s,
                "| {} | {:.1} | {:.0} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} |",
                i + 1,
                m.air_c,
                m.kcal_day,
                m.water_l_day,
                m.sleep_h,
                m.shiver_h,
                m.chilled_h,
                m.low_core,
                m.kg
            );
        }
        s.push('\n');
    }
    let _ = writeln!(
        s,
        "## The coldest night ({:.1} °C, wind {:.1} m/s)\n",
        b.coldest_c, b.coldest_wind
    );
    for (clo, h) in b.night {
        let _ = writeln!(
            s,
            "- {clo} clo: {}",
            if h >= 14.0 {
                "on their feet at dawn".to_string()
            } else {
                format!("down after {h:.1} h")
            }
        );
    }
    let _ = writeln!(s, "\n## In the lake, dressed\n");
    for (c, h) in b.lake {
        let _ = writeln!(s, "- water {c:.1} °C: unconscious after {h:.1} h");
    }
    let _ = writeln!(s, "\n## Checks\n");
    for c in checks {
        let mark = if c.skipped.is_some() {
            "skip"
        } else if c.pass() {
            "ok"
        } else {
            "FAIL"
        };
        let _ = writeln!(
            s,
            "- **{mark}** {}: {:.2} {} (real {} to {}). {}. Source: {}",
            c.name, c.value, c.unit, c.low, c.high, c.what, c.source
        );
    }
    std::fs::create_dir_all(dir)?;
    std::fs::write(std::path::Path::new(dir).join("report.md"), s)?;
    std::fs::write(
        std::path::Path::new(dir).join("checks.json"),
        crate::health::json(checks),
    )
}
