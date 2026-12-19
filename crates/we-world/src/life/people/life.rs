//! A life, day by day: growing up, coming of age, carrying and nursing children, falling ill,
//! growing old and dying.
//!
//! [`Body::day`] moves a body one day along its life. It decides nothing anyone would choose:
//! who lies with whom, when a child is weaned, who is near the sick. The world says those
//! ([`Body::conceive`] when a couple lie together, [`Body::expose`] when something catches,
//! `nursing` when a child is put to the breast); the body answers with what a real one does.
//!
//! - Growing. Height by age follows children of a lean, pre-industrial people (WHO 2006 growth
//!   standard to age two, then the lower growth of 18th-19th century Norwegian and European
//!   children, Floud, Fogel, Harris and Hong 2011; grown men about 172 cm, women 160 cm, by
//!   about 20). The weight that goes with it comes from body mass index by age (WHO 2007). A
//!   child grows only if fed: lean tissue for its age has to be built from spare food (in
//!   [`super::body`]), and height follows only while lean tissue keeps up, so a hungry child is
//!   stunted and catches up only in part.
//! - Coming of age. Menarche once a girl is at least 13, close to grown height and carries
//!   enough fat (about 17% of weight: Frisch and McArthur 1974). Pre-industrial Norway: about 15
//!   to 16 years (Brudevoll, Liestøl and Walløe 1979).
//! - Conceiving. A month's chance of conceiving with regular intercourse ("fecundability")
//!   is about 0.2-0.25 in the twenties, low in the first years after menarche, falling from the
//!   thirties to none by about 45, with menopause near 50 (Wood 1994; Leridon 2004). Nursing
//!   keeps a woman from ovulating for months: fully for about 6, returning by about 2 years
//!   (lactational amenorrhoea; Konner and Worthman 1980; McNeilly 2001), and a thin woman
//!   ovulates less (Ellison 2003).
//! - Pregnancy. 266 days from conception; about 15% of known pregnancies are lost, most in the
//!   first months (Wilcox et al. 1988), more in a starving mother; twins about 1.2%. It costs
//!   about 85, 285 and 475 kcal a day by trimester, nursing about 500 (FAO/WHO/UNU 2004).
//! - Birth. About 3-4% stillborn, and before modern care about 1% of births killed the mother
//!   (Loudon 1992; Högberg and Wall 1986 for Sweden 1750-1800), more for the very young and the
//!   older mother.
//! - Sickness. Something catches when the world says the body was exposed. Whether it takes
//!   hold depends on what the body has fought off before (a child falls ill far more often than
//!   an adult), how bad it gets is chance, and whether it kills depends on how vulnerable the
//!   body is: newborns and the old most, the starving and the chilled more. A fever raises the
//!   core, burns about 13% more per °C (Du Bois 1921), takes the appetite and the strength.
//! - Ageing. From about 30 the body's frailty doubles every 8 years or so (the Gompertz law;
//!   foragers: Gurven and Kaplan 2007), which raises the odds that any illness kills and
//!   brings death of old age itself; strength and shivering fade.
//!
//! Determinism: only `+ - * /` in `f32` and draws from the world's seeded [`Rng`].

use super::body::{Body, Death, SET_C};
use super::build::Build;
use crate::life::animals::Sex;
use we_core::rng::Rng;

/// Days from conception to birth.
pub const PREGNANCY_DAYS: u16 = 266;

/// Height by age, m: (years, boys, girls).
const HEIGHT: [(f32, f32, f32); 14] = [
    (0.0, 0.50, 0.49),
    (0.5, 0.67, 0.66),
    (1.0, 0.75, 0.74),
    (2.0, 0.86, 0.85),
    (3.0, 0.94, 0.93),
    (5.0, 1.07, 1.06),
    (8.0, 1.23, 1.22),
    (10.0, 1.33, 1.33),
    (12.0, 1.43, 1.44),
    (14.0, 1.54, 1.52),
    (16.0, 1.64, 1.57),
    (18.0, 1.70, 1.59),
    (20.0, 1.72, 1.60),
    (99.0, 1.72, 1.60),
];

/// Body mass index by age (WHO 2006 and 2007, about the median).
const BMI: [(f32, f32); 11] = [
    (0.0, 13.3),
    (0.5, 17.0),
    (1.0, 17.0),
    (2.0, 16.3),
    (5.0, 15.3),
    (8.0, 15.5),
    (10.0, 16.4),
    (12.0, 17.5),
    (15.0, 19.5),
    (20.0, 21.5),
    (99.0, 21.5),
];

/// Share of weight that is fat by age: babies carry a lot, children little, and girls more
/// from puberty on (Fomon et al. 1982; Ellis 2000).
fn fat_share_at(sex: Sex, years: f32) -> f32 {
    let girl = matches!(sex, Sex::Female);
    let grown = if girl { 0.24 } else { 0.14 };
    let table: [(f32, f32); 6] = [
        (0.0, 0.14),
        (0.5, 0.25),
        (2.0, 0.20),
        (6.0, 0.15),
        (11.0, 0.16),
        (18.0, grown),
    ];
    interp(&table, years)
}

fn interp(t: &[(f32, f32)], x: f32) -> f32 {
    if x <= t[0].0 {
        return t[0].1;
    }
    for w in t.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        if x <= x1 {
            return y0 + (y1 - y0) * (x - x0) / (x1 - x0);
        }
    }
    t[t.len() - 1].1
}

/// Height a well-fed child of this sex reaches at this age, m, before its make-up.
pub fn height_at(sex: Sex, years: f32) -> f32 {
    let pick = |r: &(f32, f32, f32)| if matches!(sex, Sex::Male) { r.1 } else { r.2 };
    if years <= HEIGHT[0].0 {
        return pick(&HEIGHT[0]);
    }
    for w in HEIGHT.windows(2) {
        if years <= w[1].0 {
            let (y0, y1) = (pick(&w[0]), pick(&w[1]));
            return y0 + (y1 - y0) * (years - w[0].0) / (w[1].0 - w[0].0);
        }
    }
    pick(&HEIGHT[HEIGHT.len() - 1])
}

/// Healthy weight at this height and age, kg.
pub fn weight_at(height_m: f32, years: f32) -> f32 {
    interp(&BMI, years) * height_m * height_m
}

/// How strong and hardy the body is for its age, 0..1: rising through childhood, full from 20
/// to about 40, then fading about 1% a year, faster with a quicker `ageing` (Metter et al. 1997;
/// grip strength by age).
pub fn vigour(years: f32, build: &Build) -> f32 {
    if years < 20.0 {
        0.15 + 0.85 * years / 20.0
    } else {
        let past = (years - 40.0).max(0.0) * build.ageing;
        (1.0 - 0.01 * past - 0.0002 * past * past).max(0.1)
    }
}

/// Frailty against a 30-year-old, doubling about every 8 years past 30 (×1.09 a year), for
/// babies high and falling over the first years of life.
pub fn frailty(years: f32, build: &Build) -> f32 {
    if years < 30.0 {
        // Newborns are about 40 times as likely as a young adult to die of the same illness,
        // a five-year-old a few times (Gurven and Kaplan 2007: forager death rates by age).
        let young = interp(
            &[
                (0.0, 50.0),
                (1.0, 20.0),
                (3.0, 8.0),
                (5.0, 3.0),
                (12.0, 1.0),
            ],
            years,
        );
        young.max(1.0)
    } else {
        let mut f = 1.0;
        let mut y = 30.0;
        let step = 1.09_f32;
        let years = 30.0 + (years - 30.0) * build.ageing;
        while y + 1.0 <= years {
            f *= step;
            y += 1.0;
        }
        f * (1.0 + (step - 1.0) * (years - y))
    }
}

/// A child carried.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pregnancy {
    pub days: u16,
    pub twins: bool,
}

/// An illness the body is fighting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Illness {
    /// How bad it is, 0..1.
    pub severity: f32,
    pub days_left: u16,
}

/// What a day brought.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LifeEvent {
    CameOfAge,
    Conceived,
    Miscarried,
    /// Gave birth: how many, and how many alive.
    GaveBirth {
        born: u8,
        alive: u8,
    },
    FellIll,
    Recovered,
    Died(Death),
}

/// How a newborn starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Newborn {
    pub sex: Sex,
    pub alive: bool,
}

impl Body {
    /// A newborn of this make-up.
    pub fn born(sex: Sex, build: &Build) -> Self {
        let mut b = Body::adult(sex, 30.0, build);
        b.age_days = 0;
        b.fit_to_age(build);
        b.lean_kg = b.lean_full_kg;
        b.fat_kg = b.fat_full_kg();
        b.glycogen = b.lean_kg * b.sugar_kcal_kg;
        b.sleep = 0.2;
        b.menarche = None;
        b.immunity = 0.0;
        b
    }

    /// Sets the healthy frame for its age and make-up: height grows toward it while the body
    /// keeps up, lean and fat targets follow the height it has.
    fn fit_to_age(&mut self, build: &Build) {
        let years = self.age_years();
        let target = height_at(self.sex, years) * build.size;
        if self.age_days == 0 {
            self.height_m = target;
        } else if self.height_m < target {
            // A day's growth, held back while lean tissue lags (stunting); some catch-up later.
            let behind = self.lean_kg / self.lean_full_kg.max(0.1);
            let pace = ((behind - 0.9) / 0.08).clamp(0.0, 1.0) * build.growth;
            let year_gain = height_at(self.sex, years + 1.0) - height_at(self.sex, years);
            let daily = year_gain.max(0.0) * build.size / 365.0;
            // Behind its age, a fed child grows up to half again as fast.
            let catch_up = if target - self.height_m > 0.01 {
                1.5
            } else {
                1.0
            };
            self.height_m = (self.height_m + daily * pace * catch_up).min(target);
        }
        let kg = weight_at(self.height_m, years);
        self.lean_full_kg = kg * (1.0 - fat_share_at(self.sex, years));
    }

    /// The fat a healthy body of its age and frame carries, kg.
    pub fn fat_full_kg(&self) -> f32 {
        let share = fat_share_at(self.sex, self.age_years());
        self.lean_full_kg * share / (1.0 - share)
    }

    /// Fat as a share of weight.
    pub fn fat_share(&self) -> f32 {
        self.fat_kg / (self.lean_kg + self.fat_kg).max(0.1)
    }

    /// How well fed it is, 0 (wasted) to 1: fat and lean against a healthy body's.
    pub fn condition(&self) -> f32 {
        let fat = (self.fat_kg / self.fat_full_kg().max(0.1)).min(1.0);
        let lean = ((self.lean_kg / self.lean_full_kg.max(0.1) - 0.66) / 0.3).clamp(0.0, 1.0);
        (0.5 * fat + 0.5 * lean)
            .min(lean.max(0.1) * 2.0)
            .clamp(0.0, 1.0)
    }

    /// Can conceive: a woman past menarche, not carrying, not past menopause.
    pub fn fertile(&self) -> bool {
        self.menarche.is_some()
            && self.pregnancy.is_none()
            && self.age_years() < self.menopause_years
    }

    /// Chance that a month of regular lying together leaves her with child, 0..1.
    pub fn fecundability(&self, build: &Build) -> f32 {
        let Some(m) = self.menarche else {
            return 0.0;
        };
        if self.pregnancy.is_some() || self.dead.is_some() {
            return 0.0;
        }
        let years = self.age_years();
        let since = years - m;
        // Few cycles release an egg in the first years after menarche.
        let young = (0.3 + 0.7 * since / 4.0).clamp(0.3, 1.0);
        let by_age = interp(
            &[
                (15.0, 0.2),
                (25.0, 0.2),
                (30.0, 0.18),
                (35.0, 0.12),
                (40.0, 0.05),
                (45.0, 0.0),
            ],
            years,
        );
        let menopause = if years >= self.menopause_years {
            0.0
        } else {
            1.0
        };
        let nursing = match self.nursing_days {
            Some(d) => ((d as f32 - 365.0) / 730.0).clamp(0.0, 1.0),
            None => 1.0,
        };
        let fat = ((self.fat_share() - 0.15) / 0.07).clamp(0.0, 1.0);
        (by_age * young * menopause * nursing * fat * build.fertility).clamp(0.0, 1.0)
    }

    /// A couple lay together today: she may conceive. With a couple who lie together every
    /// day, a month of these comes to her [`Body::fecundability`].
    pub fn conceive(&mut self, build: &Build, rng: &mut Rng) -> Option<LifeEvent> {
        if !matches!(self.sex, Sex::Female) || !self.fertile() || self.dead.is_some() {
            return None;
        }
        let p = self.fecundability(build) / 28.0;
        if rng.unit_f32() < p {
            self.pregnancy = Some(Pregnancy {
                days: 0,
                // Twins about 1.2% of births in Norway before fertility treatment.
                twins: rng.unit_f32() < 0.012,
            });
            Some(LifeEvent::Conceived)
        } else {
            None
        }
    }

    /// Something caught: it may take hold, as badly as chance has it.
    pub fn expose(&mut self, build: &Build, rng: &mut Rng) -> Option<LifeEvent> {
        if self.dead.is_some() || self.illness.is_some() {
            return None;
        }
        // What it has fought off before keeps most things out; a baby has little but what
        // its mother's milk lends it.
        let milk = if self.age_days < 180 { 0.5 } else { 0.0 };
        let guard = (self.immunity + milk).min(0.95);
        if rng.unit_f32() >= 1.0 - guard {
            return None;
        }
        let r = rng.unit_f32();
        let severity = r * r;
        self.illness = Some(Illness {
            severity,
            days_left: 3 + (severity * 14.0) as u16,
        });
        let _ = build;
        Some(LifeEvent::FellIll)
    }

    /// How far a fever lifts the core it holds, °C.
    pub fn fever_c(&self) -> f32 {
        self.illness.map(|i| 0.5 + 2.0 * i.severity).unwrap_or(0.0)
    }

    /// Core temperature the body holds now, °C.
    pub fn set_c(&self) -> f32 {
        SET_C + self.fever_c()
    }

    /// Food a day its body needs on top of its own upkeep for a child carried or nursed, kcal.
    pub fn child_kcal_day(&self) -> f32 {
        let carrying = match self.pregnancy {
            Some(p) if p.days < 90 => 85.0,
            Some(p) if p.days < 180 => 285.0,
            Some(_) => 475.0,
            None => 0.0,
        };
        let nursing = match self.nursing_days {
            Some(d) if d < 180 => 500.0,
            Some(d) if d < 720 => 400.0,
            Some(_) => 250.0,
            None => 0.0,
        };
        carrying + nursing
    }

    /// One day of its life. Returns what happened and, on a birth, the newborns.
    pub fn day(
        &mut self,
        build: &Build,
        rng: &mut Rng,
        events: &mut Vec<LifeEvent>,
        newborns: &mut Vec<Newborn>,
    ) {
        if self.dead.is_some() {
            return;
        }
        self.age_days += 1;
        let years = self.age_years();
        self.fit_to_age(build);
        if let Some(d) = self.nursing_days.as_mut() {
            *d += 1;
        }

        // Coming of age.
        if matches!(self.sex, Sex::Female)
            && self.menarche.is_none()
            && years >= 13.0
            && self.height_m >= 0.97 * height_at(Sex::Female, 30.0) * build.size
            && self.fat_share() >= 0.17
        {
            self.menarche = Some(years);
            events.push(LifeEvent::CameOfAge);
        }

        let frail = frailty(years, build);
        // Hunger and cold leave the body less able to fight (Scrimshaw, Taylor and Gordon 1968).
        let weak = 1.0
            + 3.0 * (1.0 - self.condition())
            + 2.0 * ((36.0 - self.core_c) / 2.0).clamp(0.0, 1.0);
        let vulnerable = frail * weak / build.immunity.max(0.1);

        // Carrying a child.
        if let Some(mut p) = self.pregnancy {
            p.days += 1;
            // About 15% of known pregnancies are lost, most in the first 20 weeks, more in a
            // starving mother.
            let loss = if p.days < 140 {
                0.15 / 140.0
            } else {
                0.01 / 126.0
            };
            if rng.unit_f32() < loss * (1.0 + 2.0 * (1.0 - self.condition())) {
                self.pregnancy = None;
                events.push(LifeEvent::Miscarried);
            } else if p.days >= PREGNANCY_DAYS {
                self.pregnancy = None;
                let born = if p.twins { 2 } else { 1 };
                let mut alive = 0;
                for _ in 0..born {
                    // Stillbirth 3-4%, twice that for twins.
                    let still = if p.twins { 0.07 } else { 0.035 };
                    let ok = rng.unit_f32() >= still * (1.0 + (1.0 - self.condition()));
                    // 105 boys to 100 girls.
                    let sex = if rng.unit_f32() < 105.0 / 205.0 {
                        Sex::Male
                    } else {
                        Sex::Female
                    };
                    newborns.push(Newborn { sex, alive: ok });
                    alive += ok as u8;
                }
                self.births = self.births.saturating_add(1);
                self.nursing_days = if alive > 0 { Some(0) } else { None };
                events.push(LifeEvent::GaveBirth { born, alive });
                // About 1% of births killed the mother; more under 18 and over 35, and with
                // twins.
                let risk =
                    0.01 * if years < 18.0 {
                        1.8
                    } else if years > 35.0 {
                        1.6
                    } else {
                        1.0
                    } * if p.twins { 2.0 } else { 1.0 }
                        * (1.0 + (1.0 - self.condition()));
                if rng.unit_f32() < risk {
                    self.dead = Some(Death::Childbirth);
                    events.push(LifeEvent::Died(Death::Childbirth));
                    return;
                }
            } else {
                self.pregnancy = Some(p);
            }
        }

        // Fighting an illness.
        if let Some(mut ill) = self.illness {
            // The worst illnesses kill the vulnerable: odds a day from how bad it is, scaled by
            // frailty, hunger and cold.
            let p = 0.0008 * ill.severity * ill.severity * ill.severity * vulnerable;
            if rng.unit_f32() < p {
                self.dead = Some(Death::Sick);
                events.push(LifeEvent::Died(Death::Sick));
                return;
            }
            if ill.days_left <= 1 {
                self.illness = None;
                self.immunity = (self.immunity + 0.12 * (1.0 - self.immunity)).min(0.95);
                events.push(LifeEvent::Recovered);
            } else {
                ill.days_left -= 1;
                self.illness = Some(ill);
            }
        }

        // Old age: wear alone (the heart, the brain, a fall) takes about 0.23% a year at 30,
        // growing with frailty, so that left to itself the commonest age of death comes in the
        // early seventies (foragers: 68-78, Gurven and Kaplan 2007).
        if years >= 30.0 && rng.unit_f32() < 0.0023 / 365.0 * frail {
            self.dead = Some(Death::Age);
            events.push(LifeEvent::Died(Death::Age));
        }
    }

    /// Sets the stores to a healthy body's for its age: a body kept fed, warm and rested, for
    /// benches that follow whole lives a day at a time.
    pub fn keep_well(&mut self) {
        self.lean_kg = self.lean_full_kg;
        self.fat_kg = self.fat_full_kg();
        self.glycogen = self.lean_kg * self.sugar_kcal_kg;
        self.dry_l = 0.0;
        self.core_c = self.set_c().min(SET_C + 0.5);
    }
}

#[cfg(test)]
mod tests;
