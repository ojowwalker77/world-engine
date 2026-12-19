//! A person's body: food, water, warmth and sleep, hour by hour.
//!
//! The body decides nothing. Whatever drives it (a learned brain, later) tells it what it is
//! doing ([`Act`]), puts food and water in it ([`Body::eat`], [`Body::drink`]) and puts it in
//! the air or water the world has there ([`Exposure`]). The body then does what a real body
//! does over that time: it burns food at the rate its size and work need, draws on sugar, fat
//! and in the end muscle, loses water through breath, skin, sweat and urine, gains or loses heat
//! to the air through its clothes, closes its vessels and shivers to stay warm, sweats to stay
//! cool, and builds up a need for sleep that sleep pays off. What it feels comes out as
//! [`Feel`]; what it can still do as [`Body::capacity`]. It dies when its water, its food or its
//! warmth runs out.
//!
//! The numbers come from people:
//!
//! - Resting burn. Schofield's equations by sex, age and weight (Schofield 1985, used by
//!   FAO/WHO/UNU 1985 and 2004). A smaller, starved body burns less because it weighs less.
//! - Work. Each [`Act`] costs a multiple of the resting burn (physical activity ratios, FAO/WHO/
//!   UNU 2004, Annex 5; Ainsworth et al. 2011). A forager's day comes to 1.8-2.3 times resting
//!   (Hadza: Pontzer et al. 2012).
//! - Food stores. About 500 g of sugar (glycogen) in muscle and liver, then fat at 9.4 kcal/g and
//!   lean tissue at 1.8 kcal/g (Hall 2008). Weight lost is part fat, part lean, the lean share
//!   10.4 / (10.4 + fat kg) (Forbes 1987): a lean body loses muscle sooner. Total fasting with
//!   water kills a lean adult in about 45-75 days (hunger strikers, Leiter and Marliss 1982;
//!   1981 Maze strike); death comes once lean tissue is down by about a third.
//! - Water. Breath, skin and the least urine the kidneys need lose about 1.5 L a day at rest in
//!   the cool, more in work, cold dry air and heat, plus sweat; burning food gives back
//!   0.12 mL/kcal. Thirst at 1-2% of weight lost, collapse past 10%, death at about 15%
//!   (Adolph 1947).
//! - Heat. Heat flows from the core through the tissue, the clothes and the still air around the
//!   body (clothing in clo, 1 clo = 0.155 m²K/W; air: convection 3.1 W/m²K still, 8.3√v in wind,
//!   radiation 4.7 W/m²K; ISO 9920, Mitchell 1974). Closing the skin's vessels raises the
//!   tissue's resistance from 0.03 to about 0.07 m²K/W, more with fat under the skin
//!   (0.005 m²K/W per mm, fat conducting 0.2 W/mK). A naked, resting body holds its warmth down
//!   to 27-29 °C without shivering. Shivering adds up to 2.5 times the resting burn, fuelled
//!   largely by sugar, and fades below a core of 32 °C. Breath loses heat as in Fanger 1970.
//!   Water carries heat away about 25 times faster than air: in 5 °C water a body is
//!   unconscious within one to two hours (US Coast Guard survival tables; Golden and Tipton
//!   2002). Wet clothes keep only part of their warmth, and drying them costs heat.
//! - Core. 37 °C held; confused below 34, unconscious below 30, dead at 25 (accidental
//!   hypothermia: Brown et al. 2012) or above 42.5 (heat stroke).
//! - Sleep. Sleep pressure rises while awake with a time constant of 18.2 h and falls asleep
//!   with 4.2 h (the two-process model: Borbély 1982; Daan, Beersma and Borbély 1984), gated by
//!   the body clock. Adults left to sleep when they can come to 7-9 hours (Hirshkowitz et al.
//!   2015; foragers 5.7-7.1, Yetish et al. 2015).
//!
//! Units: kcal, litres, watts, °C, hours. Determinism: only `+ - * /` and `sqrt` in `f32`, which
//! round the same on every machine.

use super::build::Build;
use super::life::{Illness, Pregnancy, vigour};
use crate::life::animals::Sex;

/// kcal per hour in one watt.
const W_PER_KCAL_H: f32 = 1.163;
/// Heat it takes to warm a kg of body by 1 °C, J.
const BODY_J_KG_C: f32 = 3490.0;
/// Heat carried off by evaporating a litre of water, W·h.
const EVAP_WH_L: f32 = 674.0;
/// Energy in a kg of fat and of lean tissue, kcal (Hall 2008).
const FAT_KCAL_KG: f32 = 9400.0;
const LEAN_KCAL_KG: f32 = 1800.0;
/// Forbes's constant: the fat mass, kg, at which weight is lost half as fat, half as lean.
const FORBES_KG: f32 = 10.4;
/// Sugar stored per kg of lean tissue when full, kcal (about 500 g in a 60 kg lean body).
const GLYCOGEN_KCAL_KG: f32 = 33.0;
/// Most food the gut passes on into the body in an hour, kcal.
const ABSORB_KCAL_H: f32 = 250.0;
/// Most water the gut passes on in an hour, L.
const ABSORB_L_H: f32 = 1.0;
/// Share of food energy spent digesting it, given off as heat.
const DIGEST_SHARE: f32 = 0.1;
/// Water given back by burning food, L per kcal.
const METABOLIC_L_KCAL: f32 = 0.000_12;
/// Heat-resistance of one clo of clothing, m²K/W.
const CLO: f32 = 0.155;
/// Tissue resistance with the vessels open (warm) and, before fat, shut (cold), m²K/W.
const TISSUE_OPEN: f32 = 0.03;
const TISSUE_SHUT: f32 = 0.07;
/// Extra tissue resistance per mm of fat under the skin, m²K/W.
const FAT_PER_MM: f32 = 0.005;
/// Share of body fat lying under the skin.
const FAT_UNDER_SKIN: f32 = 0.8;
/// Core temperature held, °C.
pub const SET_C: f32 = 37.0;
/// Core temperatures at which the body is confused, unconscious and dead of cold, and dead of
/// heat, °C.
pub const CONFUSED_C: f32 = 34.0;
pub const UNCONSCIOUS_C: f32 = 30.0;
pub const DIES_COLD_C: f32 = 25.0;
pub const DIES_HOT_C: f32 = 42.5;
/// Water lost, as a share of weight, at which it collapses and at which it dies.
const COLLAPSE_DRY: f32 = 0.10;
const DIES_DRY: f32 = 0.15;
/// Lean tissue left, as a share of a healthy body's, at which it dies of hunger.
const DIES_LEAN: f32 = 0.66;
/// Sleep pressure time constants, hours (Daan, Beersma and Borbély 1984).
const SLEEP_RISE_H: f32 = 18.2;
const SLEEP_FALL_H: f32 = 4.2;
/// Sleep thresholds: falls asleep (if lying down for it) once pressure is over the upper one,
/// less a margin; wakes once it is under the lower one. Both move with the body clock.
const SLEEP_UPPER: f32 = 0.60;
const SLEEP_LOWER: f32 = 0.17;
const SLEEP_ONSET_MARGIN: f32 = 0.06;
/// How far the body clock moves both thresholds.
const CLOCK_SWING: f32 = 0.10;
/// Sleep pressure past the upper threshold at which it falls asleep wherever it is.
const SLEEP_COLLAPSE: f32 = 0.20;
/// Length of one inner step, hours.
const STEP_H: f32 = 0.1;

/// What the body is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Lying down to sleep: it sleeps once it can, and lies awake until then.
    Sleep,
    /// Lying awake.
    Lie,
    /// Sitting: eating, talking, light hand work.
    Sit,
    /// Standing, light work on its feet.
    Stand,
    /// Walking at an easy pace with nothing to carry.
    Walk,
    /// Walking with a load (water, wood, game), or uphill.
    Carry,
    /// Heavy work: chopping, digging, hauling.
    Work,
    /// Running.
    Run,
    /// Swimming.
    Swim,
}

impl Act {
    /// Cost as a multiple of the resting burn (FAO/WHO/UNU 2004 physical activity ratios;
    /// Ainsworth et al. 2011).
    pub fn ratio(self) -> f32 {
        match self {
            Act::Sleep => 1.0,
            Act::Lie => 1.2,
            Act::Sit => 1.5,
            Act::Stand => 1.8,
            Act::Walk => 3.2,
            Act::Carry => 4.4,
            Act::Work => 4.6,
            Act::Run => 8.0,
            Act::Swim => 6.0,
        }
    }

    /// Air speed over the skin from moving, m/s.
    fn own_air_ms(self) -> f32 {
        match self {
            Act::Walk | Act::Carry => 1.3,
            Act::Run => 3.0,
            Act::Work => 0.5,
            Act::Swim => 1.0,
            _ => 0.0,
        }
    }

    /// Lying down.
    pub fn lying(self) -> bool {
        matches!(self, Act::Sleep | Act::Lie)
    }
}

/// The air (or water) around the body for one stretch of time, as the world has it there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Exposure {
    /// Air temperature, °C.
    pub air_c: f32,
    /// Wind at the body, m/s.
    pub wind_ms: f32,
    /// Rain falling on it, mm an hour (0 under a roof).
    pub rain_mm_h: f32,
    /// In water up to the neck, at this temperature, °C.
    pub water_c: Option<f32>,
    /// Heat reaching it from a fire or the sun, W.
    pub radiant_w: f32,
    /// Insulation of what it wears and lies under, clo (0 naked; a wool tunic and cloak about
    /// 1.5; furs about 3; furs and bedding lying down about 5).
    pub clo: f32,
    /// Share of that insulation kept when soaked: wool about 0.5, linen about 0.2.
    pub wet_keeps: f32,
    /// Hour of the day by the sun, 0..24.
    pub hour: f32,
}

impl Exposure {
    /// Naked in still, dry air at `air_c`, at noon.
    pub fn air(air_c: f32) -> Self {
        Self {
            air_c,
            wind_ms: 0.0,
            rain_mm_h: 0.0,
            water_c: None,
            radiant_w: 0.0,
            clo: 0.0,
            wet_keeps: 0.5,
            hour: 12.0,
        }
    }
}

/// Why a body died.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Death {
    Starved,
    Thirst,
    Cold,
    Heat,
    /// An illness.
    Sick,
    /// Old age.
    Age,
    /// Giving birth.
    Childbirth,
}

impl Death {
    pub fn key(self) -> &'static str {
        match self {
            Death::Starved => "starved",
            Death::Thirst => "thirst",
            Death::Cold => "cold",
            Death::Heat => "heat",
            Death::Sick => "sickness",
            Death::Age => "old age",
            Death::Childbirth => "childbirth",
        }
    }
}

/// What the body tells whatever drives it, each 0 (nothing) to 1 (as strong as it gets).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Feel {
    pub hunger: f32,
    pub thirst: f32,
    pub cold: f32,
    pub hot: f32,
    pub sleepy: f32,
    /// How wet the skin and clothes are.
    pub wet: f32,
    /// How full the stomach is.
    pub full: f32,
    /// How weak it is: 1 less [`Body::capacity`].
    pub weak: f32,
}

/// One person's body.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub sex: Sex,
    pub age_days: u32,
    pub height_m: f32,
    /// Lean tissue now, and what a healthy body of its frame carries, kg.
    pub lean_kg: f32,
    pub lean_full_kg: f32,
    pub fat_kg: f32,
    /// Sugar stored in muscle and liver, kcal.
    pub glycogen: f32,
    /// Food in the gut not yet taken up, kcal; and water, L.
    pub gut_kcal: f32,
    pub gut_l: f32,
    /// Water lost and not yet made up, L.
    pub dry_l: f32,
    /// Core temperature, °C.
    pub core_c: f32,
    /// How soaked skin and clothes are, 0..1.
    pub wet: f32,
    /// Sleep pressure, 0..1.
    pub sleep: f32,
    pub asleep: bool,
    /// What the last step burned and lost, for whatever reads it.
    pub last: Spent,
    pub dead: Option<Death>,
    /// Age at menarche, years, once it has come.
    pub menarche: Option<f32>,
    /// Age at which a woman's cycles stop, years.
    pub menopause_years: f32,
    pub pregnancy: Option<Pregnancy>,
    /// Days since the youngest child it nurses was born, while it nurses one.
    pub nursing_days: Option<u32>,
    /// Children born.
    pub births: u8,
    pub illness: Option<Illness>,
    /// Share of what it is exposed to that it has fought off before and keeps out, 0..1.
    pub immunity: f32,
    /// Sugar its muscles and liver hold per kg of lean tissue when full, kcal (set at birth
    /// from its endurance).
    pub sugar_kcal_kg: f32,
}

/// What a step cost the body, as rates.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spent {
    /// Food burned, kcal a day.
    pub kcal_day: f32,
    /// Heat made by shivering, W.
    pub shiver_w: f32,
    /// Heat lost to sweat, W.
    pub sweat_w: f32,
    /// Water lost, L a day.
    pub water_l_day: f32,
    /// How shut the skin's vessels are, 0 (open) to 1 (shut).
    pub vessels_shut: f32,
}

/// Average grown height by sex, m: Norwegian medieval skeletons (men about 172 cm, women about
/// 160 cm; Kjellström 2005, Steckel 2004).
fn grown_height(sex: Sex) -> f32 {
    match sex {
        Sex::Male => 1.72,
        Sex::Female => 1.60,
    }
}

/// Share of a healthy, active body's weight that is fat: foragers and farmers run lean
/// (Hadza men 10-14%, women 20-26%: Pontzer et al. 2012).
fn fat_share(sex: Sex) -> f32 {
    match sex {
        Sex::Male => 0.14,
        Sex::Female => 0.24,
    }
}

/// Resting burn, kcal a day (Schofield 1985).
pub fn resting_kcal_day(sex: Sex, age_years: f32, kg: f32) -> f32 {
    let (a, b) = match sex {
        Sex::Male => match age_years {
            y if y < 3.0 => (59.512, -30.4),
            y if y < 10.0 => (22.706, 504.3),
            y if y < 18.0 => (17.686, 658.2),
            y if y < 30.0 => (15.057, 692.2),
            y if y < 60.0 => (11.472, 873.1),
            _ => (11.711, 587.7),
        },
        Sex::Female => match age_years {
            y if y < 3.0 => (58.317, -31.1),
            y if y < 10.0 => (20.315, 485.9),
            y if y < 18.0 => (13.384, 692.6),
            y if y < 30.0 => (14.818, 486.6),
            y if y < 60.0 => (8.126, 845.6),
            _ => (9.082, 658.5),
        },
    };
    (a * kg + b).max(1.0)
}

/// How much faster sleep pressure builds at this age than in a grown adult: babies and
/// children need far more sleep (Hirshkowitz et al. 2015: 12-15 h at 4-11 months, 10-13 h at
/// 3-5 years, 9-11 h at 6-13, 8-10 h at 14-17, 7-9 h grown, 7-8 h past 65).
fn sleep_age(years: f32) -> f32 {
    let t: [(f32, f32); 7] = [
        (0.0, 2.6),
        (1.0, 2.2),
        (4.0, 1.8),
        (9.0, 1.5),
        (15.0, 1.25),
        (20.0, 1.0),
        (65.0, 0.9),
    ];
    if years >= t[6].0 {
        return t[6].1;
    }
    for w in t.windows(2) {
        if years <= w[1].0 {
            return w[0].1 + (w[1].1 - w[0].1) * (years - w[0].0) / (w[1].0 - w[0].0);
        }
    }
    1.0
}

/// Body clock, -1 (low, about 05:00) to 1 (high, about 17:00), as a straight-sided wave.
fn clock(hour: f32, build: &Build) -> f32 {
    let mut h = hour - build.chronotype_h - 5.0;
    while h < 0.0 {
        h += 24.0;
    }
    while h >= 24.0 {
        h -= 24.0;
    }
    if h < 12.0 {
        -1.0 + h / 6.0
    } else {
        1.0 - (h - 12.0) / 6.0
    }
}

impl Body {
    /// A healthy, rested, fed adult of average make for its sex, scaled by `build.size`.
    pub fn adult(sex: Sex, age_years: f32, build: &Build) -> Self {
        let height_m = grown_height(sex) * build.size;
        // Body mass index about 21.5 for a lean, active people.
        let kg = 21.5 * height_m * height_m;
        let fat_kg = kg * fat_share(sex);
        let lean_kg = kg - fat_kg;
        Self {
            sex,
            age_days: (age_years * 365.0) as u32,
            height_m,
            lean_kg,
            lean_full_kg: lean_kg,
            fat_kg,
            glycogen: lean_kg * GLYCOGEN_KCAL_KG * build.endurance,
            gut_kcal: 0.0,
            gut_l: 0.0,
            dry_l: 0.0,
            core_c: SET_C,
            wet: 0.0,
            sleep: 0.3,
            asleep: false,
            last: Spent::default(),
            dead: None,
            menarche: matches!(sex, Sex::Female).then_some(15.0),
            // Natural menopause at about 50 (Gold 2011).
            menopause_years: 50.0,
            pregnancy: None,
            nursing_days: None,
            births: 0,
            illness: None,
            // A grown body has met most of what goes round.
            immunity: 0.8,
            sugar_kcal_kg: GLYCOGEN_KCAL_KG * build.endurance,
        }
    }

    /// Weight, kg (water lost counts against it).
    pub fn kg(&self) -> f32 {
        self.lean_kg + self.fat_kg - self.dry_l
    }

    pub fn age_years(&self) -> f32 {
        self.age_days as f32 / 365.0
    }

    /// Skin area, m² (Mosteller 1987).
    pub fn skin_m2(&self) -> f32 {
        (self.height_m * 100.0 * self.kg() / 3600.0).sqrt()
    }

    /// Resting burn now, kcal a day.
    pub fn resting_kcal_day(&self, build: &Build) -> f32 {
        resting_kcal_day(self.sex, self.age_years(), self.kg()) * build.metabolism
    }

    fn glycogen_max(&self) -> f32 {
        self.lean_kg * self.sugar_kcal_kg
    }

    /// Strength against a grown young adult of average make, for lifting, hauling and
    /// fighting: its make-up, its age, the muscle it has left and what it has in it now.
    pub fn strength(&self, build: &Build) -> f32 {
        build.strength
            * vigour(self.age_years(), build)
            * (self.lean_kg / self.lean_full_kg.max(0.1)).min(1.0)
            * self.capacity()
    }

    /// Most food the stomach takes at once, kcal.
    fn gut_max(&self) -> f32 {
        50.0 * self.kg()
    }

    /// Fat under the skin, mm.
    pub fn fat_mm(&self) -> f32 {
        self.fat_kg * FAT_UNDER_SKIN / (0.9 * self.skin_m2())
    }

    fn tissue_shut(&self, build: &Build) -> f32 {
        TISSUE_SHUT * build.cold_skin + FAT_PER_MM * self.fat_mm()
    }

    /// Puts food in the stomach; returns what it took, kcal (no more than it holds), and the
    /// water in the food goes in with it.
    pub fn eat(&mut self, kcal: f32, water_l: f32) -> f32 {
        if self.dead.is_some() {
            return 0.0;
        }
        let took = kcal.min(self.gut_max() - self.gut_kcal).max(0.0);
        let share = if kcal > 0.0 { took / kcal } else { 1.0 };
        self.gut_kcal += took;
        self.gut_l += water_l * share;
        took
    }

    /// Drinks up to `litres`; returns what it took (it stops once its loss is made up and the
    /// stomach holds a litre more).
    pub fn drink(&mut self, litres: f32) -> f32 {
        if self.dead.is_some() {
            return 0.0;
        }
        let took = litres.min(self.dry_l + 1.0 - self.gut_l).max(0.0);
        self.gut_l += took;
        took
    }

    /// Core temperature keeps it awake and moving.
    pub fn conscious(&self) -> bool {
        self.dead.is_none()
            && self.core_c > UNCONSCIOUS_C
            && self.core_c < 41.0
            && self.dry_l < COLLAPSE_DRY * (self.lean_kg + self.fat_kg)
    }

    /// Share of its full strength and wits it has now, 0..1.
    pub fn capacity(&self) -> f32 {
        if !self.conscious() {
            return 0.0;
        }
        let ramp = |v: f32, zero: f32, one: f32| ((v - zero) / (one - zero)).clamp(0.0, 1.0);
        let kg = self.lean_kg + self.fat_kg;
        let cold = ramp(self.core_c, UNCONSCIOUS_C, 35.5);
        let hot = ramp(-self.core_c, -41.0, -39.0);
        let dry = ramp(-self.dry_l / kg, -COLLAPSE_DRY, -0.03);
        let lean = ramp(self.lean_kg / self.lean_full_kg, DIES_LEAN, 0.9);
        // Out of sugar, a body goes on at half pace on fat alone ("hitting the wall").
        let sugar = 0.5 + 0.5 * ramp(self.glycogen / self.glycogen_max().max(1.0), 0.0, 0.2);
        let awake = 1.0 - 0.5 * ramp(self.sleep, SLEEP_UPPER, SLEEP_UPPER + SLEEP_COLLAPSE);
        let sick = 1.0 - 0.6 * self.illness.map(|i| i.severity).unwrap_or(0.0);
        cold.min(hot).min(dry).min(lean) * sugar * awake * sick
    }

    /// What it feels now.
    pub fn feel(&self, build: &Build) -> Feel {
        let kg = self.lean_kg + self.fat_kg;
        let shiver_max = 2.5 * self.resting_kcal_day(build) * W_PER_KCAL_H / 24.0;
        let cold = (0.5 * self.last.vessels_shut + 0.5 * self.last.shiver_w / shiver_max.max(1.0))
            .max(((self.set_c() - self.core_c) / 3.0).clamp(0.0, 1.0));
        let hot = (self.last.sweat_w / 400.0).max((self.core_c - self.set_c()) / 2.0);
        Feel {
            // An empty stomach and low sugar make it hungry within hours; fat run down below
            // its usual store keeps it hungry for weeks (the fat signal, leptin), and lost
            // muscle more so.
            hunger: (1.0 - self.glycogen / self.glycogen_max().max(1.0) - self.gut_kcal / 800.0)
                .max(1.0 - self.fat_kg / self.fat_full_kg().max(0.1))
                .max(3.0 * (1.0 - self.lean_kg / self.lean_full_kg))
                .clamp(0.0, 1.0)
                * (1.0 - 0.7 * self.illness.map(|i| i.severity).unwrap_or(0.0)),
            thirst: (self.dry_l / (0.02 * kg)).clamp(0.0, 1.0),
            cold: cold.clamp(0.0, 1.0),
            hot: hot.clamp(0.0, 1.0),
            sleepy: (self.sleep / (SLEEP_UPPER + SLEEP_COLLAPSE)).clamp(0.0, 1.0),
            wet: self.wet,
            full: (self.gut_kcal / self.gut_max()).clamp(0.0, 1.0),
            weak: 1.0 - self.capacity(),
        }
    }

    /// Lives `hours` doing `act` in `e`.
    pub fn live(&mut self, build: &Build, e: &Exposure, act: Act, hours: f32) {
        let mut left = hours;
        let mut hour = e.hour;
        let mut spent = Spent::default();
        let mut n = 0.0;
        while left > 1e-4 && self.dead.is_none() {
            let dt = left.min(STEP_H);
            let mut here = *e;
            here.hour = hour;
            let s = self.step(build, &here, act, dt);
            spent.kcal_day += s.kcal_day * dt;
            spent.shiver_w += s.shiver_w * dt;
            spent.sweat_w += s.sweat_w * dt;
            spent.water_l_day += s.water_l_day * dt;
            spent.vessels_shut += s.vessels_shut * dt;
            n += dt;
            left -= dt;
            hour += dt;
            if hour >= 24.0 {
                hour -= 24.0;
            }
        }
        if n > 0.0 {
            self.last = Spent {
                kcal_day: spent.kcal_day / n,
                shiver_w: spent.shiver_w / n,
                sweat_w: spent.sweat_w / n,
                water_l_day: spent.water_l_day / n,
                vessels_shut: spent.vessels_shut / n,
            };
        }
    }

    fn step(&mut self, build: &Build, e: &Exposure, act: Act, dt: f32) -> Spent {
        // Sleep. A body lying down to sleep drops off once pressure is high enough for the
        // hour; anyone drops off once it is far past it; a sleeper wakes once it is paid off.
        let c = clock(e.hour, build);
        let upper = SLEEP_UPPER + CLOCK_SWING * c;
        let lower = SLEEP_LOWER + CLOCK_SWING * c;
        if self.asleep {
            if self.sleep <= lower || !act.lying() && self.sleep < upper {
                self.asleep = false;
            }
        } else if act == Act::Sleep && self.sleep >= upper - SLEEP_ONSET_MARGIN
            || self.sleep >= upper + SLEEP_COLLAPSE
            || !self.conscious()
        {
            self.asleep = true;
        }
        if self.asleep {
            self.sleep -= self.sleep * dt / SLEEP_FALL_H;
        } else {
            self.sleep += (1.0 - self.sleep) * dt * build.sleep_need * sleep_age(self.age_years())
                / SLEEP_RISE_H;
        }
        let act = if self.asleep || !self.conscious() {
            Act::Sleep
        } else if act == Act::Sleep {
            Act::Lie
        } else {
            act
        };

        // Take up food and water from the gut.
        let food = self.gut_kcal.min(ABSORB_KCAL_H * dt);
        self.gut_kcal -= food;
        let digest_w = food * DIGEST_SHARE / dt * W_PER_KCAL_H;
        let mut spare = food * (1.0 - DIGEST_SHARE);
        let room = (self.glycogen_max() - self.glycogen).max(0.0);
        let to_sugar = spare.min(room);
        self.glycogen += to_sugar;
        spare -= to_sugar;
        if spare > 0.0 {
            // Spare food rebuilds lost muscle first, then is laid down as fat (at a cost).
            let rebuild = (self.lean_full_kg - self.lean_kg).max(0.0) * LEAN_KCAL_KG;
            let to_lean = (spare * 0.3).min(rebuild);
            self.lean_kg += to_lean / LEAN_KCAL_KG;
            spare -= to_lean;
            self.fat_kg += spare * 0.85 * build.fat_store.min(1.2) / FAT_KCAL_KG;
        }
        let water = self.gut_l.min(ABSORB_L_H * dt);
        self.gut_l -= water;
        self.dry_l -= water;

        // Heat.
        // A fever burns about 13% more per °C (Du Bois 1921); a child carried or nursed costs
        // its mother on top.
        let set = self.set_c();
        let resting_w = self.resting_kcal_day(build) * W_PER_KCAL_H / 24.0;
        let work_w = resting_w * act.ratio() * (1.0 + 0.13 * self.fever_c())
            + self.child_kcal_day() * W_PER_KCAL_H / 24.0;
        let made_w = work_w + digest_w + e.radiant_w;
        let area = self.skin_m2();
        let in_water = e.water_c.is_some();
        let around_c = e.water_c.unwrap_or(e.air_c);
        let v = e.wind_ms.max(0.0) + act.own_air_ms();
        let air_r = if in_water {
            // Water still or stirred: about 25 times air's pull.
            1.0 / (200.0 + 100.0 * v.sqrt())
        } else {
            let hc = if v < 0.15 {
                3.1
            } else {
                (8.3 * v.sqrt()).max(3.1)
            };
            1.0 / (hc + 4.7)
        };
        if in_water {
            self.wet = 1.0;
        } else {
            let holds_l = 0.3 + 0.3 * e.clo;
            self.wet = (self.wet + e.rain_mm_h * 0.3 * dt / holds_l).min(1.0);
        }
        let keeps = 1.0 - self.wet * (1.0 - e.wet_keeps.clamp(0.0, 1.0));
        let squeeze = if in_water {
            0.1
        } else {
            1.0 / (1.0 + 0.08 * v)
        };
        let clo_r = e.clo.max(0.0) * keeps * squeeze * CLO;
        // Breath warms and wets the air it takes in (Fanger 1970); skin loses a little water
        // through itself; wet clothes and skin dry and take their heat.
        let breath_w = made_w.min(work_w + digest_w) * (0.0014 * (34.0 - e.air_c) + 0.084);
        let skin_w = 10.0;
        let drying_l_h = if in_water {
            0.0
        } else {
            self.wet * (0.06 + 0.03 * v) * area / 1.8 / (1.0 + e.clo)
        };
        let drying_w = drying_l_h * EVAP_WH_L;
        if !in_water && drying_l_h > 0.0 {
            let holds_l = 0.3 + 0.3 * e.clo;
            self.wet = (self.wet - drying_l_h * dt / holds_l).max(0.0);
        }
        let fixed_w = breath_w + skin_w + drying_w;
        let lost_through =
            |tissue: f32, core: f32| (core - around_c) * area / (tissue + clo_r + air_r);
        // In cold water the limbs cool through and lose their part of the shell (Veicsteinas,
        // Ferretti and Rennie 1982 measured lower body insulation in water than in air).
        // Swimming pumps blood through the cooling limbs and loses heat faster than it makes
        // it (Keatinge 1969; Hayward, Eckerson and Collis 1975).
        let shut = self.tissue_shut(build)
            * match (in_water, act) {
                (true, Act::Swim) => 0.45,
                (true, _) => 0.75,
                _ => 1.0,
            };
        let (tissue, mut shiver_w, mut sweat_w) = if self.core_c >= set {
            // Warm: vessels open, sweat as the core rises.
            let sweat_max = if in_water {
                0.0
            } else {
                let hc = if v < 0.15 { 3.1 } else { 8.3 * v.sqrt() };
                build.sweat * area * 16.5 * hc * 3.5 / (1.0 + 2.0 * e.clo * keeps)
            };
            // Sweat follows how far the core has risen, so hard work runs it warmer
            // (about 38-39 °C running: Nielsen 1938, Saltin and Hermansen 1966).
            let drive = (self.core_c - set) * 400.0;
            (TISSUE_OPEN, 0.0, drive.min(sweat_max))
        } else {
            // Cool: close the vessels as far as it takes, then shiver.
            let spare_w = made_w - fixed_w;
            let need_r = if spare_w > 1.0 {
                (self.core_c - around_c) * area / spare_w - clo_r - air_r
            } else {
                shut
            };
            // Well below what it holds (a fever's rising set point, or real cold), it shuts
            // the vessels and shivers whatever the air.
            let chilled = set - self.core_c > 0.3;
            let tissue = if chilled {
                shut
            } else {
                need_r.clamp(TISSUE_OPEN, shut)
            };
            let short = fixed_w + lost_through(shut, self.core_c) - made_w;
            let drive = (set - self.core_c) * 300.0;
            let fuel = 0.5 + 0.5 * (self.glycogen / (0.1 * self.glycogen_max()).max(1.0)).min(1.0);
            let fade = ((self.core_c - UNCONSCIOUS_C) / 2.0).clamp(0.0, 1.0);
            let age = self.age_years();
            let old = if age > 40.0 { vigour(age, build) } else { 1.0 };
            let most = 2.5 * resting_w * build.shiver * fuel * fade * old;
            let shiver = if chilled || tissue >= shut || short > 0.0 {
                (short.max(0.0) + drive).min(most)
            } else {
                0.0
            };
            (tissue, shiver, 0.0)
        };
        if !self.conscious() {
            shiver_w = shiver_w.min(0.0);
        }
        if self.core_c < set {
            sweat_w = 0.0;
        }
        let net_w = made_w + shiver_w - fixed_w - sweat_w - lost_through(tissue, self.core_c);
        self.core_c += net_w * dt * 3600.0 / ((self.lean_kg + self.fat_kg) * BODY_J_KG_C);

        // Burn: work, shivering and digestion, drawn from sugar first as hard as the work is,
        // then from fat and lean as Forbes found.
        let burn = (work_w + shiver_w) / W_PER_KCAL_H * dt;
        let sugar_share = if shiver_w > 0.0 || act.ratio() > 4.0 {
            0.6
        } else {
            0.3
        };
        let from_sugar = (burn * sugar_share).min(self.glycogen);
        self.glycogen -= from_sugar;
        let rest = burn - from_sugar;
        if rest > 0.0 {
            let lean_share = FORBES_KG / (FORBES_KG + self.fat_kg.max(0.0));
            let per_kg = lean_share * LEAN_KCAL_KG + (1.0 - lean_share) * FAT_KCAL_KG;
            let kg = rest / per_kg;
            self.lean_kg -= kg * lean_share;
            self.fat_kg = (self.fat_kg - kg * (1.0 - lean_share)).max(0.0);
        }

        // Water: breath and skin, the least urine (0.5 L a day), sweat, drying; burning food
        // gives a little back. A well-watered body passes what it does not need.
        let lost_l_h = (breath_w + skin_w + sweat_w) / EVAP_WH_L + 0.5 / 24.0;
        self.dry_l += lost_l_h * dt - burn * METABOLIC_L_KCAL;
        self.dry_l = self.dry_l.max(0.0);

        let kg = self.lean_kg + self.fat_kg;
        self.dead = if self.core_c <= DIES_COLD_C {
            Some(Death::Cold)
        } else if self.core_c >= DIES_HOT_C {
            Some(Death::Heat)
        } else if self.dry_l >= DIES_DRY * kg {
            Some(Death::Thirst)
        } else if self.lean_kg <= DIES_LEAN * self.lean_full_kg {
            Some(Death::Starved)
        } else {
            None
        };
        Spent {
            kcal_day: (burn + food * DIGEST_SHARE) / dt * 24.0,
            shiver_w,
            sweat_w,
            water_l_day: lost_l_h * 24.0,
            vessels_shut: (tissue - TISSUE_OPEN) / (shut - TISSUE_OPEN).max(1e-3),
        }
    }
}

#[cfg(test)]
mod tests;
