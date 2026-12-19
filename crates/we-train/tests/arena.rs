use we_train::arena::{self, Driver, Setup};
use we_train::world::{Ground, grow};
use we_world::life::animals::Species;
use we_world::life::animals::brain::WEIGHTS;

fn small() -> we_train::world::Frozen {
    grow(&Ground {
        seed: 85,
        cells: 48,
        plant_years: 5,
        month: None,
    })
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
