use we_train::arena::{self, Driver, Setup};
use we_train::world::{Ground, grow};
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
        count: 6,
        days: 0.5,
        step_s: 30.0,
        ..Setup::default()
    };
    let core: Vec<f32> = (0..WEIGHTS)
        .map(|k| ((k * 7919) % 200) as f32 / 1000.0 - 0.1)
        .collect();
    let a = arena::run(&w, &setup, Driver::Brain(&core), 3);
    let b = arena::run(&w, &setup, Driver::Brain(&core), 3);
    assert_eq!(a, b);
    assert!(a.alive_s > 0.0);
}

#[test]
fn an_animal_that_never_drinks_dies_of_thirst() {
    let w = small();
    let setup = Setup {
        count: 4,
        days: 4.0,
        step_s: 60.0,
        ..Setup::default()
    };
    let o = arena::run(&w, &setup, Driver::Still, 1);
    assert_eq!(o.died_thirst, 4, "{o:?}");
    assert!(o.score < 4.0);
}
