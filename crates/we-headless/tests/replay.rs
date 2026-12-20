//! Seed + command log must reproduce the same world, tick for tick.
//!
//! The test game here is a stand-in for a real one: it defines its own command type and a plugin
//! that reads it, without the engine knowing about it.

use serde::{Deserialize, Serialize};
use we_core::prelude::*;
use we_world::drift::{Cell, Drift, Drifter};
use we_world::land::{LandConfig, LandPlugin};
use we_world::life::plants::{PlantsConfig, PlantsPlugin};
use we_world::weather::{Calendar, WeatherPlugin};

/// Weather with short days, so the tests see many of them.
fn weather() -> WeatherPlugin {
    WeatherPlugin {
        calendar: Calendar { ticks_per_day: 4 },
    }
}

fn small_land() -> LandPlugin {
    LandPlugin {
        config: LandConfig {
            size: 48,
            erosion_steps: 30,
            ..Default::default()
        },
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum TestCmd {
    /// Put a walker at a cell.
    Place { x: i32, y: i32 },
    /// Remove the walker with this id, if it exists.
    Remove { id: u64 },
}

struct TestGame;

fn apply_test_commands(
    inbox: Res<Inbox<TestCmd>>,
    mut ids: ResMut<IdAllocator>,
    q: Query<(Entity, &StableId), With<Drifter>>,
    mut commands: Commands,
) {
    for (_, cmd) in inbox.iter() {
        match cmd {
            TestCmd::Place { x, y } => {
                commands.spawn((ids.alloc(), Drifter, Cell { x: *x, y: *y }));
            }
            TestCmd::Remove { id } => {
                if let Some((e, _)) = q.iter().find(|(_, s)| s.0 == *id) {
                    commands.entity(e).despawn();
                }
            }
        }
    }
}

impl Plugin for TestGame {
    fn name(&self) -> &'static str {
        "test.game"
    }
    fn build(&self, app: &mut SimApp) {
        app.add_systems(Phase::Input, apply_test_commands);
    }
}

fn build(seed: u64) -> Sim<TestCmd> {
    SimBuilder::new(seed)
        .add_plugin(small_land())
        .add_plugin(weather())
        .add_plugin(PlantsPlugin {
            config: PlantsConfig { spin_up_years: 3 },
        })
        .add_plugin(Drift {
            initial: 32,
            half_extent: 16,
        })
        .add_plugin(TestGame)
        .build()
}

/// A scripted "player": commands at a few ticks, plus engine commands that must not touch state.
fn play(sim: &mut Sim<TestCmd>, ticks: u64) -> Vec<u64> {
    let mut hashes = Vec::new();
    for t in 0..ticks {
        if t % 7 == 3 {
            sim.submit_game(
                Source::Player(0),
                TestCmd::Place {
                    x: t as i32 % 5,
                    y: -2,
                },
            );
        }
        if t == 40 {
            sim.submit_game(Source::Player(1), TestCmd::Remove { id: 3 });
            sim.submit(Source::Engine, Body::Engine(EngineCmd::SetSpeed(4)));
        }
        if t == 41 {
            sim.submit_game(Source::Dreamer(9), TestCmd::Place { x: 0, y: 0 });
        }
        sim.step();
        hashes.push(sim.state_hash());
    }
    hashes
}

#[test]
fn replay_reproduces_every_tick() {
    let mut live = build(2026);
    let live_hashes = play(&mut live, 200);

    let bytes = live.log().to_bytes().unwrap();
    let log = CommandLog::<TestCmd>::from_bytes(&bytes).unwrap();
    assert_eq!(&log, live.log());
    assert_eq!(log.end_tick, 200);

    // Replay tick by tick and compare each hash, so a failure says which tick drifted.
    let mut replayed = build(2026);
    for t in 0..log.end_tick {
        for c in log.at(t) {
            replayed.submit(c.from, c.body.clone());
        }
        replayed.step();
        assert_eq!(
            replayed.state_hash(),
            live_hashes[t as usize],
            "drift at tick {t}"
        );
    }
    assert_eq!(replayed.plugin_hashes(), live.plugin_hashes());
    assert_eq!(replayed.speed(), 4);

    // And the one-call path.
    let mut again = build(2026);
    again.replay(&log).unwrap();
    assert_eq!(again.state_hash(), live.state_hash());
    assert_eq!(again.log(), live.log());
}

#[test]
fn commands_change_the_world_and_seeds_matter() {
    let mut a = build(1);
    let mut b = build(1);
    a.run(50);
    play(&mut b, 50);
    assert_ne!(a.state_hash(), b.state_hash(), "commands had no effect");

    let mut c = build(2);
    c.run(50);
    assert_ne!(a.state_hash(), c.state_hash(), "seed had no effect");
}

#[test]
fn engine_commands_do_not_touch_world_state() {
    let mut a = build(5);
    let mut b = build(5);
    b.submit(Source::Engine, Body::Engine(EngineCmd::Pause));
    b.submit(Source::Engine, Body::Engine(EngineCmd::SetSpeed(8)));
    a.run(30);
    b.run(30);
    assert_eq!(a.state_hash(), b.state_hash());
    assert!(b.paused());
}

#[test]
fn replay_refuses_a_different_world() {
    let mut live = build(3);
    play(&mut live, 20);

    let mut other_seed = build(4);
    assert!(other_seed.replay(live.log()).is_err());

    let mut other_plugins: Sim<TestCmd> = SimBuilder::new(3).add_plugin(TestGame).build();
    assert!(other_plugins.replay(live.log()).is_err());
}

fn build_with_dice(seed: u64, dice: u64) -> Sim<TestCmd> {
    SimBuilder::new(seed)
        .dice(dice)
        .add_plugin(small_land())
        .add_plugin(weather())
        .add_plugin(Drift::default())
        .add_plugin(TestGame)
        .build()
}

#[test]
fn other_dice_keep_the_land_and_change_its_history() {
    let mut none = build_default_drift_with_game(9);
    let mut one = build_with_dice(9, 1);
    let mut two = build_with_dice(9, 2);
    for s in [&mut none, &mut one, &mut two] {
        s.run(24 * 40);
    }
    let land = |s: &mut Sim<TestCmd>| s.plugin_hashes()[0];
    let weather = |s: &mut Sim<TestCmd>| s.plugin_hashes()[1];
    assert_eq!(land(&mut none).0, "we.land");
    assert_eq!(land(&mut none), land(&mut one), "the dice moved the land");
    assert_eq!(land(&mut one), land(&mut two), "the dice moved the land");
    assert_ne!(
        weather(&mut none),
        weather(&mut one),
        "the dice did nothing"
    );
    assert_ne!(weather(&mut one), weather(&mut two), "the dice did nothing");

    // Dice 0 is no dice: the same world as one built without them.
    let mut zero = build_with_dice(9, 0);
    zero.run(24 * 40);
    assert_eq!(zero.state_hash(), none.state_hash());
}

#[test]
fn replay_keeps_the_dice() {
    let mut live = build_with_dice(4, 6);
    play(&mut live, 60);
    let log = CommandLog::<TestCmd>::from_bytes(&live.log().to_bytes().unwrap()).unwrap();
    assert_eq!(log.header.dice, 6);

    let mut again = build_with_dice(4, 6);
    again.replay(&log).unwrap();
    assert_eq!(again.state_hash(), live.state_hash());

    let mut other_dice = build_with_dice(4, 7);
    assert!(other_dice.replay(&log).is_err());
}

#[test]
fn adding_a_plugin_does_not_shift_world_dice() {
    // The drift plugin's own state must not depend on whether a game plugin is loaded.
    let mut alone: Sim<TestCmd> = SimBuilder::new(11)
        .add_plugin(small_land())
        .add_plugin(weather())
        .add_plugin(Drift::default())
        .build();
    let mut with_game = build_default_drift_with_game(11);
    alone.run(100);
    with_game.run(100);
    assert_eq!(alone.plugin_hashes()[..2], with_game.plugin_hashes()[..2]);
}

fn build_default_drift_with_game(seed: u64) -> Sim<TestCmd> {
    SimBuilder::new(seed)
        .add_plugin(small_land())
        .add_plugin(weather())
        .add_plugin(Drift::default())
        .add_plugin(TestGame)
        .build()
}

/// Golden hash: the same seed must give this exact world on every machine (CI runs this on
/// Apple silicon and x86). If an intended change moves it, update the constant in the same commit
/// and say why; old replays will no longer match.
#[test]
fn golden_world_hash() {
    let mut sim = build(2026);
    play(&mut sim, 500);
    assert_eq!(format!("{:016x}", sim.state_hash()), GOLDEN);
}
// Moved when snow came (the weather keeps the snow lying on each cell), and again when
// meltwater and ice came (water reaching the ground, ice on water), and when trees began to
// drop their leaves in the cold, when the land's water got a level per month (how high it
// stands over each cell's ground), when floods became water standing on each cell (the
// weather keeps the flood draining away), and when the wind got a field per cell (slower in
// the lee, faster on crests) that fire spreads by, when plants got an age (each kind's mean
// age per cell, which sets how big its plants are drawn), when every cell's soil got a kind
// from its parent rock and history (river silt, red earth, calcrete...) that sets how rain
// soaks in and drains away, and when the wind began raising dust off dry bare ground (the
// weather keeps the dust and the haze it leaves), and when the weather began to keep volcanic
// ash and the land to count its reshapings and open cracks (this land has no volcanoes and no
// quake in the run: only the newly hashed fields moved it), and when water went month by
// month: groundwater drains out at its rock's pace, dry-country streams lose water into their
// beds, ponds rise and fall and carry salt (salinity per cell per month), and when the land
// began to keep the rock beds under each cell (hashed; nothing else moved), and when two
// tropical trees joined the plant kinds (thorn tree and fever tree: their cover and age are
// hashed and the growth step draws for them, though in this temperate land none grows).
// Then plants began to grow in fixed bands of cells, each band rolling its own dice, so a bigger
// map grows on every core (the same on any machine and any number of cores).
// Then grass fires began to run at a grass fire's speed, fronts to come in across the upwind
// edge from beyond the map, and the plants' spin-up to burn with the same fronts.
// Then the rift's plants came (twenty kinds more, hashed and diced though none grows in this
// temperate land), each kind with a temperature, clay, standing-water and soil-hunger fit;
// within a layer the taller kinds shade the shorter; cured grass fuels a fire by how much of it
// stands; and salt began to bite harder; a kind that
// is not on a cell and cannot take there skips its dice.
// Then a storm's lightning began to strike in proportion to the land's area (about 0.1 strikes
// per km² a storm day) instead of 1 to 4 strikes on any map.
// Then the plants' spin-up began to take the weather's own rain spells and fires (the day's
// danger, a front that spreads cell to cell with the wind) instead of even rain and a monthly
// sweep; plants grow only as fast as the water they get; a sward holds back bush and tree
// seedlings; aloes grow at a succulent's slow pace.
// Then dung, carcasses and the ash of fires began to give nutrients back to the soil (hashed),
// and grass on rich ground to carry more leaf.
// Then dead trees and bushes began to lie as dead wood (hashed) that rots, feeds termites and
// fires, and gives its nutrients back to the soil.
// Then fruit began to hang on the plants whose seed animals carry (hashed), and the seed
// they swallow to lie in their dung (hashed).
// Then fires got dice of their own (hashed), so what burns no longer reshuffles the rain.
// Then hooves began to wear the ground they tread (hashed).
// Then whole half years began to run wet or dry (the weather keeps each half year's wetness,
// hashed), and the grass to carry a season's leaf (hashed per cell): grown with the water,
// cropped, burnt, weathering away when cured.
// Then the grass leaf began to grow from the water each cell's soil takes in (hashed per cell).
// Then the northern kinds came (Scots pine, Norway spruce, birch, heather, bilberry, moss):
// six more kinds of cover per cell (hashed), able to seed in wherever it is cool enough.
// Then gentle lake shores got a soil of their own: sand.
// Then the bog kinds came (bog sedge, peat moss): two more kinds of cover per cell (hashed),
// and only lakes deep enough to raise waves wash a sandy beach.
// Then browsers began to use up the leaf they eat: the bitten share per cell is hashed.
const GOLDEN: &str = "df927a5e3a179e4f";
