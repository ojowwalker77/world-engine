//! Sim health: the numbers a run produced, held against what real savannas and real weather
//! do. Each check names its source. CI runs the rift floor for some years and fails on any
//! check that is out of range and not listed in [`KNOWN`].
//!
//! The ranges are wide on purpose: they catch a world that is wrong by a large factor (ten
//! times the lightning, half the rain, a kind gone), not one that differs from a single field
//! site.

use we_world::life::animals::{self, fish};
use we_world::life::tally::What;

use crate::report::Report;

/// Checks known to fail today, each with what has to change. Remove a line when its fix lands;
/// CI fails if a listed check starts to pass, so the list never goes stale.
pub const KNOWN: &[(&str, &str)] = &[(
    "life settles",
    "sodom apple only takes bare, trampled ground. Wild hooves step on each bit of this land \
         well under once a year, too little to break the sward; it waits on people and their \
         herds (cattle tracks, paths, kraals)",
)];

/// One check.
#[derive(Clone, Debug)]
pub struct Check {
    /// Short name, used in [`KNOWN`].
    pub name: &'static str,
    /// What was measured, in words.
    pub what: String,
    pub value: f64,
    pub low: f64,
    pub high: f64,
    pub unit: &'static str,
    pub source: &'static str,
    /// Set when the check does not apply to this land (too wet, too cold...).
    pub skipped: Option<String>,
}

impl Check {
    pub fn pass(&self) -> bool {
        self.skipped.is_some() || (self.value >= self.low && self.value <= self.high)
    }

    /// Why it is listed as known to fail, if it is.
    pub fn known(&self) -> Option<&'static str> {
        KNOWN
            .iter()
            .find(|(n, _)| *n == self.name)
            .map(|(_, why)| *why)
    }
}

fn mean(v: impl Iterator<Item = f64>) -> f64 {
    let (s, n) = v.fold((0.0, 0usize), |(s, n), x| (s + x, n + 1));
    if n == 0 { 0.0 } else { s / n as f64 }
}

/// Every check for a run.
pub fn checks(r: &Report) -> Vec<Check> {
    let years = (r.months.len() / 12).max(1) as f64;
    let km2 = r.land_ha / 100.0;
    let map = r.climate_rain;
    let mut out = Vec::new();

    // Rain: the weather plays out the land's climate.
    let rain = r.months.iter().map(|m| m.rain_mm).sum::<f64>() / years;
    out.push(Check {
        name: "rain",
        what: "rain a year against the land's climate".into(),
        value: rain / map.max(1.0) * 100.0,
        low: 85.0,
        high: 115.0,
        unit: "% of the climate's yearly rain",
        source: "the land's own climate; a long run of daily weather should give back its mean",
        skipped: None,
    });

    // Drought: about one day in six is in drought by the standard definition.
    let drought = r.months.iter().map(|m| m.drought_days as f64).sum::<f64>()
        / (r.months.len().max(1) as f64 * 30.0)
        * 100.0;
    out.push(Check {
        name: "drought",
        what: "days in drought".into(),
        value: drought,
        low: 5.0,
        high: 30.0,
        unit: "% of days",
        source: "McKee, Doesken & Kleist 1993 (standardized precipitation index): about 16% of the time is moderate drought or worse",
        skipped: None,
    });

    // Lightning: strikes to the ground.
    let strikes = r
        .months
        .iter()
        .map(|m| *m.events.get("lightning_strike").unwrap_or(&0) as f64)
        .sum::<f64>()
        / years
        / km2.max(1e-9);
    out.push(Check {
        name: "lightning",
        what: "lightning strikes to the ground".into(),
        value: strikes,
        low: 0.0,
        high: 40.0,
        unit: "strikes per km² a year",
        source: "LIS/OTD flash climatology (Cecil et al. 2014): East Africa away from Lake Victoria sees under ~40 flashes per km² a year, a quarter of them to ground; the wettest spot on Earth, Lake Maracaibo, 233 (Albrecht et al. 2016)",
        skipped: None,
    });

    // Fire.
    let burned = r.months.iter().map(|m| m.burned_ha).sum::<f64>() / years / r.land_ha * 100.0;
    out.push(Check {
        name: "fire",
        what: "land burned a year".into(),
        value: burned,
        low: 1.0,
        high: 40.0,
        unit: "% of the land",
        source: "Archibald et al. 2009 (Global Change Biology 15:613): southern African savannas with 400 to 900 mm of rain burn from a few percent up to about 40% a year",
        skipped: (!(300.0..=900.0).contains(&map))
            .then(|| format!("{map:.0} mm of rain is outside the 300 to 900 mm the range is for")),
    });

    // Termite mounds are fertile islands: the leaves on and by them carry more protein.
    let on = mean(r.months.iter().map(|m| m.mound.browse_protein));
    let off = mean(r.months.iter().map(|m| m.around_mound.browse_protein));
    out.push(Check {
        name: "termite mounds",
        what: "more protein in the leaves on termite mounds than around them".into(),
        value: (on / off.max(1e-9) - 1.0) * 100.0,
        low: 0.0,
        high: 60.0,
        unit: "% more",
        source: "Pringle et al. 2010 (PLoS Biology 8:e1000377): at Mpala, Kenya, mound soils hold 70% more nitrogen and 84% more phosphorus than the soil off them, and tree leaves within 5 m of a mound 19% more nitrogen",
        skipped: (r.mounds_ha == 0.0).then(|| "no termite mounds on this land".to_string()),
    });

    // Woody cover can't pass what the rain allows, where the rain is all the water there is.
    let woody = mean(r.months.iter().map(|m| m.rainfed_woody_pct));
    let woody_max = (0.14 * map - 14.2).clamp(0.0, 100.0);
    out.push(Check {
        name: "woody cover",
        what: format!(
            "trees and shrubs, mean cover on rain-fed ground ({:.0}% of the land: no water on it, \
             and the water table deeper than any tree or bush here roots)",
            r.rainfed_pct
        ),
        value: woody,
        low: 0.0,
        high: woody_max + 5.0,
        unit: "% of rain-fed ground",
        source: "Sankaran et al. 2005 (Nature 438:846): below 650 mm of rain, woody cover in African savannas is at most 0.14 × rain − 14.2 %; sites where trees reach groundwater, riparian or flooded ground were left out, since there the rain does not set the water",
        skipped: if map >= 650.0 {
            Some(format!("{map:.0} mm of rain: above 650 mm the rain sets no cap"))
        } else if r.rainfed_pct < 10.0 {
            Some(format!(
                "only {:.0}% of the land is rain-fed: roots reach groundwater nearly everywhere",
                r.rainfed_pct
            ))
        } else {
            None
        },
    });

    // Grass: the year's peak standing crop against the rain.
    let peak = mean(
        r.months
            .chunks(12)
            .map(|c| c.iter().map(|m| m.grass_t).fold(0.0, f64::max)),
    ) * 1e6
        / (r.land_ha * 1e4);
    out.push(Check {
        name: "grass",
        what: "peak standing grass, per mm of rain".into(),
        value: peak / map.max(1.0),
        low: 0.1,
        high: 1.5,
        unit: "g dry matter per m² per mm",
        source: "Deshmukh 1984 (J. Applied Ecology 21:651) and Le Houérou 1984 (J. Arid Environments 7:213): East and southern African grassland makes about 0.1 to 1.5 g/m² of grass per mm of rain",
        skipped: None,
    });

    // Plant-eaters on the land against what the country carries: by the rain where Coe's
    // savanna kinds live, by field counts where the kinds are counted per km².
    let here: Vec<animals::Species> = animals::ALL_SPECIES
        .iter()
        .copied()
        .filter(|s| s.traits().lives_at(r.latitude))
        .collect();
    let by_rain = here
        .iter()
        .any(|s| !s.is_hunter() && s.traits().per_km2 == 0.0 && s.traits().share > 0.0);
    let counted: f64 = here
        .iter()
        .filter(|s| !s.is_hunter())
        .map(|s| s.traits().per_km2 * s.traits().kg)
        .sum();
    let expected = if by_rain {
        animals::herbivore_kg_km2(map)
    } else {
        counted
    };
    let kg = mean(r.months.iter().map(|m| {
        animals::ALL_SPECIES
            .iter()
            .filter(|s| s.plant_share() >= 0.5)
            .map(|s| m.animals[*s as usize] * s.traits().kg)
            .sum::<f64>()
    })) / km2.max(1e-9);
    out.push(Check {
        name: "plant-eaters",
        what: "plant-eaters on the land, by weight".into(),
        value: kg / expected.max(1.0) * 100.0,
        low: 33.0,
        high: 300.0,
        unit: if by_rain {
            "% of what the rain carries"
        } else {
            "% of what the country carries"
        },
        source: if by_rain {
            "Coe, Cumming & Phillipson 1976 (Oecologia 22:341): large plant-eater biomass in African savannas follows rain, log10 kg/km² = 1.685 log10 mm − 1.095"
        } else {
            "field counts of each kind per km² (moose: Lavsund, Nygrén & Solberg 2003, Alces 39:109, 1-2 a km² in south-east and middle Norway; roe deer: Andersen et al. 1998; mountain hare: Lindlöf & Lemnell 1981, 3.3 a km²): animals that come and go across the land should, over the years, stand on it at the country's density"
        },
        skipped: (here.iter().all(|s| s.is_hunter() || (s.traits().per_km2 == 0.0 && s.traits().share == 0.0)))
            .then(|| "no plant-eater lives wild at this latitude".to_string()),
    });

    // Wolves the country's moose and deer carry, against Fuller's packs across North America.
    let deer_weights: f64 = here
        .iter()
        .filter(|s| !s.is_hunter() && s.traits().per_km2 > 0.0 && s.traits().kg >= 10.0)
        .map(|s| {
            let t = s.traits();
            // In deer-weights: a moose counts 6, smaller deer by weight against a 60 kg deer.
            let w = if t.kg >= 200.0 { 6.0 } else { t.kg / 60.0 };
            t.per_km2 * 1000.0 * w
        })
        .sum();
    let moose: f64 = here
        .iter()
        .filter(|s| s.traits().kg >= 200.0 && s.traits().per_km2 > 0.0)
        .map(|s| s.traits().per_km2 * 1000.0 * 6.0)
        .sum();
    let fuller = 3.93 + 0.0051 * (deer_weights - moose) + 0.0036 * moose;
    let wolves = animals::Species::Wolf;
    let wolf_1000 = r.regional[wolves as usize] / km2.max(1e-9) * 1000.0;
    out.push(Check {
        name: "wolves",
        what: "wolves the country carries, against what its moose and deer feed".into(),
        value: wolf_1000 / fuller.max(1e-9) * 100.0,
        low: 50.0,
        high: 200.0,
        unit: "% of Fuller's wolves per 1,000 km²",
        source: "Fuller 1989 (Wildl. Monogr. 105), refit in Person, Bowyer & Van Ballenberghe 2001 (Alces 37:253): wolves per 1,000 km² = 3.93 + 0.0051 × deer + 0.0036 × moose, prey in deer-weights per 1,000 km² (a moose = 6 deer)",
        skipped: (!wolves.traits().lives_at(r.latitude) || deer_weights <= 0.0)
            .then(|| "no wolves or no counted deer here".to_string()),
    });

    // Fish: what the land's water holds at the year's high, per hectare of water.
    let highs: Vec<f64> = r
        .months
        .chunks(12)
        .map(|c| {
            c.iter()
                .map(|m| m.fish_kg.iter().sum::<f64>() / m.water_ha.max(1e-9))
                .fold(0.0, f64::max)
        })
        .collect();
    let water = mean(r.months.iter().map(|m| m.water_ha));
    let fish_here = fish::ALL_FISH.iter().any(|k| k.lives_at(r.latitude));
    out.push(Check {
        name: "fish",
        what: "fish at the year's high, per hectare of water".into(),
        value: mean(highs.into_iter()),
        low: 2.0,
        high: 600.0,
        unit: "kg per ha of water",
        source: "cold, clear Norwegian brooks and lakes hold a few to some tens of kg a hectare (trout-and-char lakes in central Norway yield 3-4 kg/ha a year, EIFAC Tech. Pap. 29, 1977; brook trout 5-15 g/m², Elliott 1994); a productive tropical tilapia pond about 300",
        skipped: if !fish_here {
            Some("no fish kind lives wild at this latitude".into())
        } else if water <= 0.0 {
            Some("no water on the land".into())
        } else {
            None
        },
    });

    // Every animal is accounted for.
    let mut lost = 0.0;
    for (i, name) in r.species.iter().enumerate() {
        let sum = |what: What| -> f64 {
            r.tallies
                .iter()
                .filter(|((_, who, w, _), _)| who == name && *w == what)
                .map(|(_, n)| *n as f64)
                .sum()
        };
        let left_on = sum(What::Arrived) + sum(What::Born) - sum(What::Left) - sum(What::Died);
        lost += (left_on - r.final_animals[i] as f64).abs();
    }
    out.push(Check {
        name: "animal budget",
        what: "animals unaccounted for (came, born, left, died against those on the land)"
            .into(),
        value: lost,
        low: 0.0,
        high: 0.0,
        unit: "animals",
        source: "bookkeeping: every animal that comes or is born either is still here, left or died",
        skipped: None,
    });

    // Nobody eats food that isn't there.
    let over = r
        .months
        .iter()
        .filter(|m| m.eaten_t > m.grass_t + m.browse_t)
        .count();
    out.push(Check {
        name: "food budget",
        what: "months the animals ate more than all the food standing".into(),
        value: over as f64,
        low: 0.0,
        high: 0.0,
        unit: "months",
        source: "bookkeeping: a month's grazing can't pass the food on the land",
        skipped: None,
    });

    // Nothing that belongs dies out, explodes or swings wildly.
    out.push(Check {
        name: "life settles",
        what: "warnings about a plant kind or an animal species".into(),
        value: r
            .warnings
            .iter()
            .filter(|w| r.kinds.contains(&w.about.as_str()) || r.species.contains(&w.about.as_str()))
            .count() as f64,
        low: 0.0,
        high: 0.0,
        unit: "warnings",
        source: "a world left alone should settle: kinds that belong keep their ground, none takes it all",
        skipped: None,
    });
    out
}

/// Checks that failed and aren't known to, and known ones that now pass.
pub fn verdict(checks: &[Check]) -> (Vec<&Check>, Vec<&Check>) {
    let failed = checks
        .iter()
        .filter(|c| !c.pass() && c.known().is_none())
        .collect();
    let fixed = checks
        .iter()
        .filter(|c| c.pass() && c.skipped.is_none() && c.known().is_some())
        .collect();
    (failed, fixed)
}

/// The checks as JSON (`checks.json` beside the report), so a run's verdict can be kept and
/// compared with later runs. `status` is ok, known (fails, and listed in [`KNOWN`]), fail or skip.
pub fn json(checks: &[Check]) -> String {
    let list: Vec<_> = checks
        .iter()
        .map(|c| {
            let status = if c.skipped.is_some() {
                "skip"
            } else if c.pass() {
                "ok"
            } else if c.known().is_some() {
                "known"
            } else {
                "fail"
            };
            serde_json::json!({
                "name": c.name,
                "value": c.value,
                "unit": c.unit,
                "low": c.low,
                "high": c.high,
                "status": status,
            })
        })
        .collect();
    serde_json::to_string_pretty(&list).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_names_are_real_checks() {
        let names = [
            "rain",
            "drought",
            "lightning",
            "fire",
            "woody cover",
            "grass",
            "plant-eaters",
            "wolves",
            "fish",
            "animal budget",
            "food budget",
            "life settles",
        ];
        for (n, _) in KNOWN {
            assert!(names.contains(n), "{n} is not a check");
        }
    }

    #[test]
    fn sankaran_cap_at_500_mm_is_56_percent() {
        assert!((0.14 * 500.0 - 14.2 - 55.8_f64).abs() < 1e-9);
    }
}
