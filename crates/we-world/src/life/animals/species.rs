//! Every kind of animal the rift country holds, with the numbers that make one kind live
//! differently from another.
//!
//! Kinds are grouped by the brain they will share ([`Brain`]): animals that solve the same
//! problems the same way (a herd of grazers watching for lions, a pack running prey down) use
//! one way of deciding, and the numbers below are each kind's own turn on it. For now the
//! deciding is a handful of plain rules in [`super`]; the numbers are what it reads.
//!
//! Numbers are for grown animals in East African savanna, from field studies: Kingdon's
//! *Mammals of Africa* (2013) and field guide (2015), Estes' *Behavior Guide to African
//! Mammals* (1991), Owen-Smith's *Megaherbivores* (1988), Hayward and Kerley (2005) and
//! Hayward et al. (2006) for what each hunter takes and how often it succeeds, Schaller's *The
//! Serengeti Lion* (1972), Kruuk's *The Spotted Hyena* (1972), Creel and Creel (2002) for wild
//! dogs, Coe, Cumming and Phillipson (1976) for how much plant-eater weight rain carries, and
//! Carbone and Gittleman (2002) for how much hunter weight that prey carries.

use crate::life::plants::Belt;

/// Which brain a kind shares with others like it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Brain {
    /// Hoofed plant-eaters in groups: feed, watch, bunch and run together.
    HerdPrey,
    /// Plant-eaters so big that little hunts a grown one, and that change the plants around
    /// them (elephant, hippo).
    Megaherbivore,
    /// Four-legged meat-eaters: find, stalk or run down, kill, eat, guard or lose a carcass.
    Hunter,
    /// Troops with a ranking, that eat nearly anything and sleep up high.
    Primate,
    /// Birds that come in from the sky.
    Bird,
    /// Life of the water: fish, and what hunts from the water's edge.
    Water,
    /// Colonies too many and too small to follow one by one, kept as a field.
    Colony,
}

impl Brain {
    pub fn name(self) -> &'static str {
        match self {
            Brain::HerdPrey => "herd prey",
            Brain::Megaherbivore => "megaherbivore",
            Brain::Hunter => "hunter",
            Brain::Primate => "primate",
            Brain::Bird => "bird",
            Brain::Water => "water",
            Brain::Colony => "colony",
        }
    }
}

/// Which hours an animal does its business in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Active {
    /// By day.
    Day,
    /// By night.
    Night,
    /// At dawn, dusk and through the night.
    Dusk,
    /// Any hour, resting in bouts.
    Any,
}

impl Active {
    /// Whether this is one of its hours (0..24).
    pub fn at(self, hour: u32) -> bool {
        let day = (6..19).contains(&hour);
        let dusk = (5..8).contains(&hour) || (17..21).contains(&hour);
        match self {
            Active::Day => day,
            Active::Night => !day || dusk,
            Active::Dusk => dusk || !day,
            Active::Any => true,
        }
    }
}

/// How a hunter gets its kill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hunt {
    /// Eats no meat it kills.
    None,
    /// Creeps up in cover and rushes the last few tens of metres; if it is seen first, the
    /// hunt is mostly lost (lion, leopard).
    Ambush,
    /// Walks up in the open, then sprints flat out for a few hundred metres (cheetah).
    Sprint,
    /// Runs prey down over kilometres; being seen does not matter (wild dog, hyena).
    Course,
    /// Snatches small young when it comes upon them (jackal, baboon).
    Snatch,
}

/// When young are born.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Breeds {
    /// Any month.
    AnyTime,
    /// In the rains: conceived so the young drop when the grass is green.
    Rains,
    /// Not on this land (birds nest far off).
    Elsewhere,
}

/// What sets a kind apart.
#[derive(Clone, Copy, Debug)]
pub struct Traits {
    pub name: &'static str,
    pub brain: Brain,
    /// Where on Earth it lives wild.
    pub belt: Belt,

    // Body.
    /// Weight of a grown animal, kg (between female and male).
    pub kg: f64,
    /// Weight at birth, kg.
    pub birth_kg: f64,
    /// Height at the shoulder, grown, m.
    pub shoulder_m: f64,
    /// Walking pace, km/h.
    pub walk_kmh: f64,
    /// Top speed, km/h.
    pub run_kmh: f64,
    /// How long it can keep close to top speed, s.
    pub run_s: f64,
    /// How hard it is to kill when cornered, 0..1: kicks, horns, tusks, size, mobbing.
    pub defence: f64,

    // Group and how long it stays.
    /// Fewest and most animals in a group that comes onto the land.
    pub group: (u16, u16),
    /// How common it is in the country around. Plant-eaters: its share of all plant-eater
    /// weight. Hunters: its share of the hunter weight the prey carries (one kind alone would
    /// take all of it; the rest are held down by the others).
    pub share: f64,
    /// Mean days a group stays on the land before going on.
    pub stay_days: f64,

    // Food.
    /// Food a day, as a share of its weight: dry plant matter for plant-eaters, meat for
    /// meat-eaters.
    pub eats_share: f64,
    /// Share of its plant food that is leaves and shoots of shrubs and young trees: while the
    /// grass is green, and once it has dried. The rest is grass.
    pub browse: (f64, f64),
    /// How well it lives on dry, coarse grass, 0..1 (a zebra's gut does; a wildebeest wants
    /// short green grass).
    pub coarse_ok: f64,
    /// How high it reaches for leaves, m.
    pub reach_m: f64,
    /// Breaks trees and eats from grown crowns, not just young ones.
    pub breaks_trees: bool,
    /// Share of its food that is small things found while foraging (insects, seeds, roots,
    /// fruit, mice), taken where there is cover to search.
    pub forage: f64,
    /// Share of its food that is meat it kills.
    pub meat: f64,
    /// Share of its food that is fish, caught in the water it stands or lies in.
    pub fish: f64,
    /// Share of its food that is algae filtered from shallow water.
    pub algae: f64,
    /// Eats meat it did not kill, and how old: hours after death it still takes it.
    pub carrion_h: u32,
    /// Cracks and eats bone.
    pub bone: bool,
    /// Days of food its gut takes at one sitting.
    pub gut_days: f64,
    /// Days of food its body stores: how long it lives on nothing.
    pub store_days: f64,

    // Water.
    /// Days it goes between drinks when it can.
    pub drink_days: f64,
    /// Days without water before it dies.
    pub dies_dry_days: f64,
    /// Share of the water it needs that green food gives it.
    pub water_from_food: f64,
    /// Needs water this deep to lie in by day, cm (0: none).
    pub pool_cm: u16,
    /// Lives in the water and keeps to it: comes onto land only to bask, and hunts from it.
    pub aquatic: bool,

    // Day.
    pub active: Active,
    /// Hours of rest and sleep it needs a day.
    pub rest_h: f64,
    /// Above this, °C, it moves into shade (or water) and rests.
    pub heat_c: f64,
    /// Sleeps up high, in a tall tree or on a cliff.
    pub roosts: bool,

    // Senses.
    /// How far it makes out an animal its own size in open country by day, m.
    pub sight_m: f64,
    /// How much of that it keeps at night, 0..1.
    pub night_sight: f64,
    /// How far downwind it smells an animal, m (carcasses smell farther).
    pub smell_m: f64,
    /// How far it hears a running animal, m (calls and kills carry farther).
    pub hear_m: f64,
    /// How close it lets a hunter come before it runs, m.
    pub flight_m: f64,

    // Hunting.
    pub hunt: Hunt,
    /// Lightest and heaviest prey it goes for, kg.
    pub prey_kg: (f64, f64),
    /// Share of its hunts that end in a kill, all prey together.
    pub success: f64,
    /// From how far it makes its rush or starts its chase, m.
    pub attack_m: f64,

    // Life.
    /// Years to grown size and breeding.
    pub grown_years: f64,
    /// Years an animal lives at most in the wild.
    pub lifespan_years: f64,
    /// Days from mating to birth.
    pub gestation_days: f64,
    /// Fewest and most young at a birth.
    pub litter: (u16, u16),
    /// Days the young live on milk (or meat brought to them).
    pub weaning_days: f64,
    /// Years from one birth to the next for a mother whose young live.
    pub interbirth_years: f64,
    pub breeds: Breeds,
}

/// The kinds of animal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Species {
    Zebra,
    Wildebeest,
    Buffalo,
    Gazelle,
    Impala,
    Giraffe,
    Warthog,
    Elephant,
    Hippo,
    Lion,
    Leopard,
    Cheetah,
    WildDog,
    Hyena,
    Jackal,
    Baboon,
    Vulture,
    Flamingo,
    Crocodile,
}

pub const SPECIES: usize = 19;
pub const ALL_SPECIES: [Species; SPECIES] = [
    Species::Zebra,
    Species::Wildebeest,
    Species::Buffalo,
    Species::Gazelle,
    Species::Impala,
    Species::Giraffe,
    Species::Warthog,
    Species::Elephant,
    Species::Hippo,
    Species::Lion,
    Species::Leopard,
    Species::Cheetah,
    Species::WildDog,
    Species::Hyena,
    Species::Jackal,
    Species::Baboon,
    Species::Vulture,
    Species::Flamingo,
    Species::Crocodile,
];

/// A plant-eater's line: what differs between them, the rest filled in.
const PLANT_EATER: Traits = Traits {
    name: "",
    brain: Brain::HerdPrey,
    belt: Belt::Tropics,
    kg: 0.0,
    birth_kg: 0.0,
    shoulder_m: 0.0,
    walk_kmh: 4.0,
    run_kmh: 60.0,
    run_s: 60.0,
    defence: 0.0,
    group: (1, 1),
    share: 0.0,
    stay_days: 2.0,
    eats_share: 0.025,
    browse: (0.0, 0.0),
    coarse_ok: 0.5,
    reach_m: 1.5,
    breaks_trees: false,
    forage: 0.0,
    meat: 0.0,
    fish: 0.0,
    algae: 0.0,
    carrion_h: 0,
    bone: false,
    gut_days: 0.5,
    store_days: 25.0,
    drink_days: 1.0,
    dies_dry_days: 5.0,
    water_from_food: 0.1,
    pool_cm: 0,
    aquatic: false,
    active: Active::Day,
    rest_h: 8.0,
    heat_c: 33.0,
    roosts: false,
    sight_m: 500.0,
    night_sight: 0.3,
    smell_m: 300.0,
    hear_m: 500.0,
    flight_m: 60.0,
    hunt: Hunt::None,
    prey_kg: (0.0, 0.0),
    success: 0.0,
    attack_m: 0.0,
    grown_years: 2.0,
    lifespan_years: 15.0,
    gestation_days: 200.0,
    litter: (1, 1),
    weaning_days: 180.0,
    interbirth_years: 1.0,
    breeds: Breeds::AnyTime,
};

/// A meat-eater's line.
const MEAT_EATER: Traits = Traits {
    brain: Brain::Hunter,
    eats_share: 0.05,
    browse: (0.0, 0.0),
    coarse_ok: 0.0,
    reach_m: 0.0,
    meat: 1.0,
    gut_days: 3.0,
    store_days: 15.0,
    drink_days: 2.0,
    dies_dry_days: 7.0,
    water_from_food: 0.6,
    active: Active::Night,
    rest_h: 14.0,
    flight_m: 0.0,
    ..PLANT_EATER
};

pub const TRAITS: [Traits; SPECIES] = [
    // Plains zebra: a bulk grazer whose hindgut lives on tall dry grass others leave; grazes
    // day and night, must drink daily, families of a stallion, mares and foals.
    Traits {
        name: "zebra",
        kg: 250.0,
        birth_kg: 30.0,
        shoulder_m: 1.3,
        walk_kmh: 5.0,
        // Top speed: fastest of 7 collared wild zebras, 13.8 m/s (Wilson et al. 2018).
        run_kmh: 50.0,
        run_s: 120.0,
        defence: 0.2,
        group: (5, 20),
        share: 0.12,
        stay_days: 2.0,
        eats_share: 0.028,
        browse: (0.0, 0.05),
        coarse_ok: 1.0,
        store_days: 30.0,
        active: Active::Any,
        rest_h: 7.0,
        heat_c: 32.0,
        sight_m: 1000.0,
        flight_m: 70.0,
        grown_years: 2.5,
        lifespan_years: 22.0,
        gestation_days: 365.0,
        weaning_days: 330.0,
        interbirth_years: 1.2,
        ..PLANT_EATER
    },
    // White-bearded wildebeest: wants short green grass, drinks daily, calves dropped together
    // in a few weeks of the rains so lions cannot take many.
    Traits {
        name: "wildebeest",
        kg: 200.0,
        birth_kg: 20.0,
        shoulder_m: 1.3,
        walk_kmh: 5.0,
        run_kmh: 80.0,
        defence: 0.1,
        group: (10, 40),
        share: 0.18,
        coarse_ok: 0.3,
        reach_m: 1.0,
        sight_m: 600.0,
        smell_m: 400.0,
        flight_m: 60.0,
        lifespan_years: 20.0,
        gestation_days: 250.0,
        weaning_days: 270.0,
        interbirth_years: 1.0,
        breeds: Breeds::Rains,
        ..PLANT_EATER
    },
    // African buffalo: bulk roughage grazer, drinks twice a day, wallows; poor eyes, good nose;
    // a herd turns on lions and the old bulls kill some.
    Traits {
        name: "buffalo",
        kg: 600.0,
        birth_kg: 40.0,
        shoulder_m: 1.5,
        walk_kmh: 4.0,
        run_kmh: 57.0,
        defence: 0.55,
        group: (6, 50),
        share: 0.18,
        eats_share: 0.022,
        browse: (0.0, 0.05),
        coarse_ok: 0.8,
        dies_dry_days: 4.0,
        water_from_food: 0.05,
        active: Active::Any,
        heat_c: 30.0,
        sight_m: 300.0,
        smell_m: 800.0,
        flight_m: 40.0,
        grown_years: 4.0,
        lifespan_years: 20.0,
        gestation_days: 340.0,
        weaning_days: 360.0,
        interbirth_years: 1.5,
        breeds: Breeds::Rains,
        ..PLANT_EATER
    },
    // Grant's gazelle: grass while green, shrub leaves as it dries; gets its water from what it
    // eats and need not drink; lets its body run hot rather than sweat water away.
    Traits {
        name: "gazelle",
        kg: 55.0,
        birth_kg: 5.5,
        shoulder_m: 0.85,
        run_kmh: 80.0,
        group: (8, 30),
        share: 0.04,
        stay_days: 5.0,
        eats_share: 0.03,
        browse: (0.3, 0.7),
        coarse_ok: 0.0,
        reach_m: 1.2,
        gut_days: 0.4,
        store_days: 20.0,
        drink_days: 10.0,
        dies_dry_days: 40.0,
        water_from_food: 1.0,
        rest_h: 9.0,
        heat_c: 38.0,
        sight_m: 600.0,
        smell_m: 200.0,
        hear_m: 400.0,
        flight_m: 80.0,
        grown_years: 1.5,
        lifespan_years: 12.0,
        gestation_days: 198.0,
        weaning_days: 180.0,
        interbirth_years: 0.8,
        ..PLANT_EATER
    },
    // Impala: grass in the rains, leaves in the dry months, keeps near woodland edges and
    // water, drinks daily once the green is gone.
    Traits {
        name: "impala",
        kg: 50.0,
        birth_kg: 5.0,
        shoulder_m: 0.9,
        // Top speed: fastest of 7 collared wild impala, 17.7 m/s (Wilson et al. 2018).
        run_kmh: 64.0,
        run_s: 40.0,
        group: (10, 40),
        share: 0.05,
        stay_days: 3.0,
        eats_share: 0.03,
        browse: (0.3, 0.7),
        coarse_ok: 0.1,
        reach_m: 1.4,
        gut_days: 0.4,
        store_days: 20.0,
        dies_dry_days: 6.0,
        water_from_food: 0.3,
        rest_h: 9.0,
        heat_c: 35.0,
        flight_m: 60.0,
        grown_years: 1.5,
        lifespan_years: 13.0,
        gestation_days: 196.0,
        weaning_days: 150.0,
        interbirth_years: 1.0,
        breeds: Breeds::Rains,
        ..PLANT_EATER
    },
    // Masai giraffe: browses only, up to 5.5 m; drinks every few days, most water from leaves;
    // sees farther than anything on the plain; a kick kills lions.
    Traits {
        name: "giraffe",
        kg: 1000.0,
        birth_kg: 65.0,
        shoulder_m: 3.2,
        run_kmh: 55.0,
        run_s: 120.0,
        defence: 0.45,
        group: (3, 12),
        share: 0.06,
        stay_days: 3.0,
        eats_share: 0.017,
        browse: (1.0, 1.0),
        coarse_ok: 0.0,
        reach_m: 5.5,
        store_days: 30.0,
        drink_days: 3.0,
        dies_dry_days: 10.0,
        water_from_food: 0.7,
        active: Active::Any,
        rest_h: 5.0,
        heat_c: 38.0,
        sight_m: 2000.0,
        smell_m: 200.0,
        hear_m: 400.0,
        flight_m: 50.0,
        grown_years: 4.5,
        lifespan_years: 25.0,
        gestation_days: 457.0,
        weaning_days: 360.0,
        interbirth_years: 1.7,
        ..PLANT_EATER
    },
    // Warthog: short grass, rooting rhizomes once it dries; strictly by day, sleeping in old
    // burrows; can go months without drinking; litters of 2-4.
    Traits {
        name: "warthog",
        kg: 75.0,
        birth_kg: 0.6,
        shoulder_m: 0.7,
        walk_kmh: 3.0,
        run_kmh: 48.0,
        run_s: 30.0,
        defence: 0.25,
        group: (2, 6),
        share: 0.02,
        stay_days: 4.0,
        eats_share: 0.03,
        browse: (0.0, 0.1),
        coarse_ok: 0.6,
        reach_m: 0.4,
        gut_days: 0.4,
        store_days: 20.0,
        drink_days: 3.0,
        dies_dry_days: 60.0,
        water_from_food: 0.6,
        rest_h: 12.0,
        sight_m: 100.0,
        smell_m: 500.0,
        hear_m: 300.0,
        flight_m: 40.0,
        grown_years: 1.5,
        lifespan_years: 15.0,
        gestation_days: 172.0,
        litter: (2, 4),
        weaning_days: 150.0,
        interbirth_years: 1.0,
        breeds: Breeds::Rains,
        ..PLANT_EATER
    },
    // Savanna elephant: grass in the rains, bark and leaves in the dry months, up to 6 m, and
    // breaks grown trees to get them; drinks daily; sleeps two hours; hears and smells far.
    Traits {
        name: "elephant",
        brain: Brain::Megaherbivore,
        kg: 3500.0,
        birth_kg: 110.0,
        shoulder_m: 3.0,
        walk_kmh: 5.0,
        // Top speed: fastest measured, 6.8 m/s (Hutchinson et al. 2003).
        run_kmh: 25.0,
        run_s: 120.0,
        defence: 0.95,
        group: (4, 20),
        share: 0.25,
        stay_days: 1.5,
        eats_share: 0.015,
        browse: (0.4, 0.7),
        coarse_ok: 1.0,
        reach_m: 6.0,
        breaks_trees: true,
        gut_days: 0.4,
        store_days: 40.0,
        dies_dry_days: 4.0,
        active: Active::Any,
        rest_h: 3.0,
        sight_m: 50.0,
        night_sight: 0.5,
        smell_m: 3000.0,
        hear_m: 4000.0,
        flight_m: 20.0,
        grown_years: 12.0,
        lifespan_years: 60.0,
        gestation_days: 660.0,
        weaning_days: 1500.0,
        interbirth_years: 4.5,
        breeds: Breeds::Rains,
        ..PLANT_EATER
    },
    // Hippo: lies in water at least a metre deep by day; walks out at night to graze short
    // grass a few kilometres round; eats little for its size.
    Traits {
        name: "hippo",
        brain: Brain::Megaherbivore,
        kg: 1500.0,
        birth_kg: 40.0,
        shoulder_m: 1.5,
        walk_kmh: 5.0,
        run_kmh: 30.0,
        run_s: 30.0,
        defence: 0.9,
        group: (5, 30),
        share: 0.06,
        stay_days: 4.0,
        eats_share: 0.012,
        coarse_ok: 0.6,
        reach_m: 0.5,
        gut_days: 0.6,
        store_days: 30.0,
        dies_dry_days: 3.0,
        pool_cm: 100,
        active: Active::Night,
        rest_h: 12.0,
        heat_c: 25.0,
        sight_m: 100.0,
        smell_m: 400.0,
        hear_m: 400.0,
        flight_m: 20.0,
        grown_years: 5.0,
        lifespan_years: 40.0,
        gestation_days: 240.0,
        weaning_days: 360.0,
        interbirth_years: 2.0,
        breeds: Breeds::Rains,
        ..PLANT_EATER
    },
    // Lion: prides hunt by night from cover, a quarter of rushes ending in a kill; zebra,
    // wildebeest, buffalo first; gorges then lies up for days; scavenges as much as it kills.
    Traits {
        name: "lion",
        kg: 150.0,
        birth_kg: 1.5,
        shoulder_m: 1.1,
        walk_kmh: 4.0,
        // Top speed: fastest of 9 collared wild lions, 20.6 m/s (Wilson et al. 2018).
        run_kmh: 74.0,
        run_s: 15.0,
        group: (2, 8),
        share: 0.8,
        stay_days: 2.0,
        eats_share: 0.05,
        carrion_h: 36,
        gut_days: 4.0,
        store_days: 20.0,
        heat_c: 30.0,
        rest_h: 20.0,
        sight_m: 800.0,
        night_sight: 0.8,
        smell_m: 600.0,
        hear_m: 3000.0,
        hunt: Hunt::Ambush,
        prey_kg: (40.0, 700.0),
        success: 0.25,
        attack_m: 30.0,
        grown_years: 3.5,
        lifespan_years: 15.0,
        gestation_days: 110.0,
        litter: (1, 4),
        weaning_days: 200.0,
        interbirth_years: 2.0,
        ..MEAT_EATER
    },
    // Leopard: alone, by night, stalks to within metres; impala, gazelle, baboon, warthog;
    // hauls the kill up a tree where lions and hyenas cannot take it.
    Traits {
        name: "leopard",
        kg: 45.0,
        birth_kg: 0.5,
        shoulder_m: 0.65,
        walk_kmh: 3.0,
        run_kmh: 58.0,
        run_s: 10.0,
        group: (1, 1),
        share: 0.15,
        stay_days: 3.0,
        eats_share: 0.06,
        carrion_h: 24,
        store_days: 15.0,
        drink_days: 3.0,
        dies_dry_days: 14.0,
        water_from_food: 0.8,
        rest_h: 16.0,
        heat_c: 33.0,
        sight_m: 600.0,
        night_sight: 1.0,
        smell_m: 400.0,
        hear_m: 1000.0,
        flight_m: 80.0,
        hunt: Hunt::Ambush,
        prey_kg: (5.0, 70.0),
        success: 0.25,
        attack_m: 10.0,
        grown_years: 2.5,
        lifespan_years: 14.0,
        gestation_days: 96.0,
        litter: (1, 3),
        weaning_days: 100.0,
        interbirth_years: 1.5,
        ..MEAT_EATER
    },
    // Cheetah: hunts by day, walks up in the open and sprints from 60 m at over 100 km/h for
    // twenty seconds; half its chases kill; loses kills to lions and hyenas.
    Traits {
        name: "cheetah",
        kg: 45.0,
        birth_kg: 0.3,
        shoulder_m: 0.8,
        walk_kmh: 3.0,
        // Top speed: fastest of 5 collared wild cheetahs, 23.8 m/s (Wilson et al. 2018).
        run_kmh: 86.0,
        run_s: 20.0,
        group: (1, 3),
        share: 0.04,
        stay_days: 3.0,
        eats_share: 0.06,
        gut_days: 2.0,
        store_days: 12.0,
        drink_days: 3.0,
        dies_dry_days: 10.0,
        water_from_food: 0.8,
        active: Active::Day,
        rest_h: 12.0,
        heat_c: 36.0,
        sight_m: 1500.0,
        night_sight: 0.3,
        smell_m: 200.0,
        hear_m: 500.0,
        flight_m: 150.0,
        hunt: Hunt::Sprint,
        prey_kg: (10.0, 60.0),
        success: 0.5,
        attack_m: 60.0,
        grown_years: 2.0,
        lifespan_years: 12.0,
        gestation_days: 93.0,
        litter: (2, 5),
        weaning_days: 90.0,
        interbirth_years: 1.6,
        ..MEAT_EATER
    },
    // African wild dog: packs run prey down over kilometres at dawn and dusk; most chases
    // kill; impala, gazelle, wildebeest calves; range so wide they pass through in a day.
    Traits {
        name: "wild dog",
        kg: 25.0,
        birth_kg: 0.35,
        shoulder_m: 0.7,
        walk_kmh: 6.0,
        run_kmh: 66.0,
        run_s: 600.0,
        group: (6, 20),
        share: 0.02,
        stay_days: 1.0,
        eats_share: 0.14,
        gut_days: 1.0,
        store_days: 8.0,
        dies_dry_days: 6.0,
        active: Active::Dusk,
        rest_h: 14.0,
        heat_c: 33.0,
        sight_m: 1000.0,
        night_sight: 0.4,
        smell_m: 500.0,
        hear_m: 2000.0,
        flight_m: 150.0,
        hunt: Hunt::Course,
        prey_kg: (10.0, 220.0),
        success: 0.65,
        attack_m: 300.0,
        grown_years: 1.5,
        lifespan_years: 10.0,
        gestation_days: 70.0,
        litter: (6, 10),
        weaning_days: 70.0,
        interbirth_years: 1.0,
        ..MEAT_EATER
    },
    // Spotted hyena: hunts by night, often alone or in twos, running wildebeest and zebra down
    // over kilometres; hears a kill kilometres off and mobs lions off it; eats bone.
    Traits {
        name: "hyena",
        kg: 60.0,
        birth_kg: 1.5,
        shoulder_m: 0.8,
        walk_kmh: 5.0,
        run_kmh: 60.0,
        run_s: 300.0,
        group: (1, 8),
        share: 1.0,
        stay_days: 1.5,
        eats_share: 0.06,
        carrion_h: 96,
        bone: true,
        store_days: 14.0,
        rest_h: 12.0,
        heat_c: 32.0,
        sight_m: 500.0,
        night_sight: 1.0,
        smell_m: 4000.0,
        hear_m: 10000.0,
        flight_m: 30.0,
        hunt: Hunt::Course,
        prey_kg: (10.0, 300.0),
        success: 0.35,
        attack_m: 100.0,
        grown_years: 2.5,
        lifespan_years: 20.0,
        gestation_days: 110.0,
        litter: (1, 2),
        weaning_days: 400.0,
        interbirth_years: 1.5,
        ..MEAT_EATER
    },
    // Black-backed jackal: pairs; insects, mice and fruit, gazelle fawns, and scraps darted
    // from under bigger eaters at a kill.
    Traits {
        name: "jackal",
        kg: 9.0,
        birth_kg: 0.2,
        shoulder_m: 0.45,
        walk_kmh: 4.0,
        run_kmh: 60.0,
        run_s: 120.0,
        group: (1, 3),
        share: 0.15,
        stay_days: 3.0,
        eats_share: 0.1,
        forage: 0.5,
        meat: 0.5,
        carrion_h: 96,
        gut_days: 1.0,
        store_days: 8.0,
        drink_days: 3.0,
        dies_dry_days: 14.0,
        water_from_food: 0.8,
        active: Active::Dusk,
        rest_h: 12.0,
        heat_c: 35.0,
        sight_m: 400.0,
        night_sight: 0.8,
        smell_m: 2000.0,
        hear_m: 2000.0,
        flight_m: 60.0,
        hunt: Hunt::Snatch,
        prey_kg: (1.0, 8.0),
        success: 0.2,
        attack_m: 20.0,
        grown_years: 1.0,
        lifespan_years: 10.0,
        gestation_days: 60.0,
        litter: (3, 6),
        weaning_days: 60.0,
        interbirth_years: 1.0,
        ..MEAT_EATER
    },
    // Olive baboon: troops with a ranking; green grass, seeds, corms, acacia pods and gum,
    // insects, now and then a gazelle fawn; drinks daily; sleeps in tall trees or on cliffs;
    // the males turn on a leopard together.
    Traits {
        name: "baboon",
        brain: Brain::Primate,
        kg: 18.0,
        birth_kg: 1.0,
        shoulder_m: 0.6,
        walk_kmh: 3.0,
        run_kmh: 45.0,
        defence: 0.3,
        group: (15, 50),
        share: 0.01,
        stay_days: 3.0,
        eats_share: 0.04,
        browse: (0.3, 0.4),
        coarse_ok: 0.3,
        reach_m: 3.0,
        forage: 0.25,
        meat: 0.02,
        store_days: 15.0,
        dies_dry_days: 4.0,
        water_from_food: 0.4,
        rest_h: 12.0,
        heat_c: 35.0,
        roosts: true,
        sight_m: 1000.0,
        night_sight: 0.2,
        smell_m: 100.0,
        flight_m: 100.0,
        hunt: Hunt::Snatch,
        prey_kg: (1.0, 6.0),
        success: 0.1,
        attack_m: 20.0,
        grown_years: 6.0,
        lifespan_years: 25.0,
        gestation_days: 180.0,
        weaning_days: 360.0,
        interbirth_years: 2.0,
        ..PLANT_EATER
    },
    // White-backed vulture: soars from mid-morning on the day's warm air, spots a carcass (or
    // other vultures dropping to one) from kilometres up, and a flock strips it in an hour;
    // roosts and nests off the land.
    Traits {
        name: "vulture",
        brain: Brain::Bird,
        kg: 5.5,
        birth_kg: 0.2,
        shoulder_m: 0.5,
        walk_kmh: 40.0,
        run_kmh: 60.0,
        run_s: 60.0,
        group: (5, 40),
        share: 0.0,
        stay_days: 0.5,
        eats_share: 0.1,
        meat: 1.0,
        carrion_h: 96,
        gut_days: 3.0,
        store_days: 14.0,
        drink_days: 3.0,
        dies_dry_days: 30.0,
        water_from_food: 0.7,
        active: Active::Day,
        rest_h: 14.0,
        heat_c: 45.0,
        sight_m: 5000.0,
        night_sight: 0.1,
        smell_m: 0.0,
        hear_m: 200.0,
        flight_m: 30.0,
        grown_years: 5.0,
        lifespan_years: 30.0,
        gestation_days: 56.0,
        weaning_days: 120.0,
        interbirth_years: 1.0,
        breeds: Breeds::Elsewhere,
        ..MEAT_EATER
    },
    // Lesser flamingo: flocks drop onto shallow soda and salt lakes to filter the blue-green
    // algae that bloom in them, moving on when it thins; nests far off on the soda flats.
    Traits {
        name: "flamingo",
        brain: Brain::Bird,
        kg: 1.8,
        birth_kg: 0.08,
        shoulder_m: 0.9,
        walk_kmh: 2.0,
        run_kmh: 50.0,
        run_s: 600.0,
        group: (20, 300),
        share: 0.0,
        stay_days: 3.0,
        eats_share: 0.04,
        browse: (0.0, 0.0),
        coarse_ok: 0.0,
        reach_m: 0.0,
        algae: 1.0,
        gut_days: 0.5,
        store_days: 10.0,
        drink_days: 1.0,
        dies_dry_days: 4.0,
        water_from_food: 1.0,
        active: Active::Any,
        rest_h: 8.0,
        heat_c: 45.0,
        sight_m: 800.0,
        night_sight: 0.3,
        smell_m: 0.0,
        hear_m: 400.0,
        flight_m: 60.0,
        grown_years: 3.0,
        lifespan_years: 40.0,
        gestation_days: 28.0,
        weaning_days: 70.0,
        interbirth_years: 1.0,
        breeds: Breeds::Elsewhere,
        ..PLANT_EATER
    },
    // Nile crocodile: lies in water a metre deep or more and basks on its bank; lives mostly on
    // fish, and takes what comes down to drink with a lunge from the water; eats little and
    // can go months between meals; walks overland at night between waters.
    Traits {
        name: "crocodile",
        brain: Brain::Water,
        kg: 300.0,
        birth_kg: 0.1,
        shoulder_m: 0.4,
        walk_kmh: 2.0,
        run_kmh: 14.0,
        run_s: 10.0,
        defence: 0.6,
        group: (1, 2),
        share: 0.0,
        stay_days: 30.0,
        eats_share: 0.006,
        fish: 0.6,
        meat: 0.4,
        carrion_h: 96,
        gut_days: 20.0,
        store_days: 180.0,
        drink_days: 5.0,
        dies_dry_days: 60.0,
        water_from_food: 1.0,
        pool_cm: 100,
        aquatic: true,
        active: Active::Any,
        rest_h: 16.0,
        heat_c: 35.0,
        sight_m: 300.0,
        night_sight: 0.8,
        smell_m: 300.0,
        hear_m: 300.0,
        flight_m: 0.0,
        hunt: Hunt::Ambush,
        prey_kg: (5.0, 500.0),
        success: 0.15,
        attack_m: 5.0,
        grown_years: 12.0,
        lifespan_years: 70.0,
        gestation_days: 90.0,
        litter: (25, 60),
        weaning_days: 1.0,
        interbirth_years: 1.0,
        breeds: Breeds::Elsewhere,
        ..MEAT_EATER
    },
];

impl Traits {
    /// Share of its food that is plants (grass and leaves): what is not meat, fish, algae or
    /// small things.
    pub fn plant_share(&self) -> f64 {
        (1.0 - self.forage - self.meat - self.fish - self.algae).max(0.0)
    }

    /// Share of its food that is animals it kills or finds: meat and fish.
    pub fn flesh(&self) -> f64 {
        self.meat + self.fish
    }
}

impl Species {
    pub fn traits(self) -> &'static Traits {
        &TRAITS[self as usize]
    }

    pub fn name(self) -> &'static str {
        self.traits().name
    }

    pub fn from_name(name: &str) -> Option<Species> {
        ALL_SPECIES.into_iter().find(|s| s.name() == name)
    }

    /// Whether it ever kills or takes meat.
    pub fn eats_meat(self) -> bool {
        let t = self.traits();
        t.meat > 0.0 || t.carrion_h > 0
    }

    /// Whether it lives mostly on meat: a hunter that the plant-eaters fear.
    pub fn is_hunter(self) -> bool {
        self.traits().hunt != Hunt::None && self.traits().flesh() >= 0.5
    }

    /// Share of its food that is plants (grass and leaves).
    pub fn plant_share(self) -> f64 {
        self.traits().plant_share()
    }

    /// A bird that comes for carcasses: soars by day, leaves at evening.
    pub fn soars(self) -> bool {
        self.flies() && self.traits().carrion_h > 0
    }

    /// Whether it flies.
    pub fn flies(self) -> bool {
        self.traits().brain == Brain::Bird
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_in_order_and_sane() {
        for (k, s) in ALL_SPECIES.iter().enumerate() {
            assert_eq!(*s as usize, k);
            let t = s.traits();
            assert!(!t.name.is_empty());
            assert!(t.kg > t.birth_kg && t.birth_kg > 0.0, "{}", t.name);
            assert!(t.group.0 >= 1 && t.group.0 <= t.group.1, "{}", t.name);
            assert!(t.store_days > t.gut_days, "{}", t.name);
            assert!(t.dies_dry_days > t.drink_days.min(5.0) * 0.5, "{}", t.name);
            assert!(t.run_kmh >= t.walk_kmh, "{}", t.name);
            assert!(t.rest_h > 0.0 && t.rest_h < 24.0, "{}", t.name);
            assert!(t.lifespan_years > t.grown_years, "{}", t.name);
            let food = t.browse.1.max(t.browse.0) + t.forage + t.meat + t.fish + t.algae;
            assert!(food > 0.0 || t.browse.0 == 0.0, "{} eats nothing", t.name);
            assert!(t.forage + t.meat + t.fish + t.algae <= 1.0, "{}", t.name);
            if t.hunt != Hunt::None {
                assert!(t.prey_kg.0 < t.prey_kg.1 && t.success > 0.0, "{}", t.name);
            }
        }
    }

    #[test]
    fn hunters_and_their_prey_overlap() {
        // Every hunter has something on the land in its weight range, grown or young.
        for h in ALL_SPECIES.iter().filter(|s| s.is_hunter()) {
            let t = h.traits();
            assert!(
                ALL_SPECIES.iter().any(|p| {
                    let pt = p.traits();
                    !p.is_hunter() && pt.birth_kg <= t.prey_kg.1 && pt.kg >= t.prey_kg.0
                }),
                "{} has no prey",
                t.name
            );
        }
    }
}
