use we_train::arena::{self, Driver, Setup};
use we_train::world::{Ground, Map, grow};
use we_world::life::animals::Species;
use we_world::life::animals::brain::WEIGHTS;

fn small() -> we_train::world::Frozen {
    grow(&Ground {
        map: Map::RiftFloor,
        seed: 85,
        cells: 48,
        plant_years: 5,
        months: Vec::new(),
    })
    .remove(0)
}

#[test]
fn the_sandbox_is_held_in_winter_and_summer() {
    let w = grow(&Ground {
        map: Map::Sandbox,
        seed: 5,
        cells: 0,
        plant_years: 5,
        months: vec![0, 6],
    });
    assert_eq!(w.len(), 2);
    assert_eq!((w[0].month, w[1].month), (0, 6));
    let snow = |f: &we_train::world::Frozen| f.weather.snow.iter().map(|&s| s as u64).sum::<u64>();
    assert!(snow(&w[0]) > 0, "snow lies in January");
    assert_eq!(snow(&w[1]), 0, "none in July");
    // Northern animals live a winter day in the arena.
    let setup = Setup {
        kinds: vec![(Species::Moose, 2), (Species::Wolf, 2)],
        days: 0.5,
        step_s: 30.0,
        ..Setup::default()
    };
    let core = vec![0.01f32; WEIGHTS];
    let d = [Driver::Brain(&core), Driver::Brain(&core)];
    let out = arena::run(&w[0], &setup, &d, 1);
    assert_eq!(out[0].count, 2);
    assert_eq!(out[1].count, 2);
}

#[test]
fn a_life_is_the_same_every_time() {
    let w = small();
    let setup = Setup {
        kinds: vec![(Species::Zebra, 6), (Species::Lion, 2)],
        days: 0.5,
        step_s: 30.0,
        ..Setup::default()
    };
    let core: Vec<f32> = (0..WEIGHTS)
        .map(|k| ((k * 7919) % 200) as f32 / 1000.0 - 0.1)
        .collect();
    let d = [Driver::Brain(&core), Driver::Brain(&core)];
    let a = arena::run(&w, &setup, &d, 3);
    let b = arena::run(&w, &setup, &d, 3);
    assert_eq!(a, b);
    assert!(a[0].alive_s > 0.0 && a[1].alive_s > 0.0);
}

#[test]
fn an_animal_that_never_drinks_dies_of_thirst() {
    let w = small();
    let setup = Setup {
        kinds: vec![(Species::Zebra, 4)],
        days: 4.0,
        step_s: 60.0,
        ..Setup::default()
    };
    let o = &arena::run(&w, &setup, &[Driver::Still], 1)[0];
    assert_eq!(o.died_thirst, 4, "{o:?}");
    assert!(o.score < 4.0);
}

#[test]
fn a_hunter_that_reaches_its_prey_can_bring_it_down() {
    use we_world::life::animals::{TRAITS, fights_back};
    // A lone lion on a grown zebra: the zebra's own strength leaves the lion fair odds.
    let zebra = &TRAITS[Species::Zebra as usize];
    let odds = fights_back(zebra, 250.0, 150.0);
    assert!(odds > 0.5 && odds < 1.0, "{odds}");
}

#[test]
fn hunters_take_plant_eaters_but_never_other_hunters() {
    use we_world::life::animals::{Animal, Sex};
    let grown = |s: Species| Animal {
        id: 0,
        species: s,
        sex: Sex::Female,
        age_days: (s.traits().grown_years * 365.0) as u32 + 365,
        group: 0,
        mother: u32::MAX,
        x: 0.0,
        y: 0.0,
        dir: (1.0, 0.0),
        speed: 0.0,
        spent_m: 0.0,
        energy: 1.0,
        water: 1.0,
        tired: 0.0,
        carrying: 0,
        last_birth: u32::MAX,
        gut: Default::default(),
    };
    assert!(arena::hunts(Species::Lion, &grown(Species::Zebra)));
    assert!(arena::hunts(Species::Cheetah, &grown(Species::Gazelle)));
    for prey in [
        Species::Cheetah,
        Species::Jackal,
        Species::Hyena,
        Species::Leopard,
    ] {
        assert!(!arena::hunts(Species::Lion, &grown(prey)), "{prey:?}");
    }
}
