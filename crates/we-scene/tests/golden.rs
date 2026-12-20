//! Golden look: two years of what a view is handed (the scene, every day's frame and stands)
//! must hash the same on every machine and after every change that means to leave the look
//! alone. If a change is meant to move how something looks, update the constant in the same
//! commit and say why.

use we_core::prelude::*;
use we_scene::{History, Scene};
use we_world::land::{Land, LandConfig, LandPlugin};
use we_world::life::plants::{Plants, PlantsConfig, PlantsPlugin};
use we_world::weather::{Calendar, Weather, WeatherEvent, WeatherPlugin};

fn run(seed: u64, days: u32) -> (Scene, History) {
    let mut sim: Sim<NoGame> = SimBuilder::new(seed)
        .add_plugin(LandPlugin {
            config: LandConfig {
                size: 48,
                erosion_steps: 30,
                // Wet enough to flood, with dry summers that burn.
                rain_mm: 1100,
                ..LandConfig::default()
            },
        })
        .add_plugin(WeatherPlugin {
            calendar: Calendar { ticks_per_day: 1 },
        })
        .add_plugin(PlantsPlugin {
            config: PlantsConfig { spin_up_years: 10 },
        })
        .build();
    let scene = Scene::new(sim.world().resource::<Land>());
    let mut h = History::default();
    for _ in 0..days {
        sim.step();
        h.record(
            sim.world().resource::<Weather>(),
            sim.world().get_resource::<Plants>(),
        );
    }
    (scene, h)
}

fn hash(scene: &Scene, h: &History) -> String {
    let mut s = StateHasher::new();
    for v in &scene.height {
        s.write(&v.to_le_bytes());
    }
    for c in scene.top.iter().chain(&scene.side) {
        s.write(c);
    }
    s.write(&scene.cover);
    s.write(&scene.soil);
    for (&o, &w) in scene.outcrop.iter().zip(&scene.wet) {
        s.u8(o as u8 | (w as u8) << 1);
    }
    for (w, c) in scene.water.iter().zip(&scene.current) {
        s.write(w);
        s.write(c);
    }
    s.write(&scene.season_green);
    for d in &h.days {
        s.write(&scene.frame(d));
        for st in scene.stands(d) {
            s.u32(st.cell);
            s.u8(st.kind as u8);
            s.u8(st.size);
        }
        s.u32(d.flood_cm);
        s.write(&d.snow.iter().collect::<Vec<_>>());
        s.write(&d.dust.iter().collect::<Vec<_>>());
        s.u32(d.haze);
    }
    format!("{:016x}", s.finish())
}

#[test]
fn golden_look() {
    // Seed 1: its two years hold a flood, lightning, a fire and dust (seed 5 lost its fire when
    // fires began to run at their real speed, seed 6 its lightning when strikes began to follow
    // the land's area: this 190 m patch gets one about every other year; seed 14 its lightning
    // when fires got dice of their own, which reshuffled the sky's; seed 27 its lightning when
    // half years began to run wet or dry).
    let (scene, h) = run(1, 720);
    // The run has to hold the weather whose looks this guards.
    let has = |f: &dyn Fn(&WeatherEvent) -> bool| h.days.iter().any(|d| d.events.iter().any(f));
    assert!(
        has(&|e| matches!(e, WeatherEvent::Flood { .. })),
        "no flood"
    );
    assert!(
        has(&|e| matches!(e, WeatherEvent::LightningStrike { .. })),
        "no lightning"
    );
    assert!(h.days.iter().any(|d| d.burning > 0), "no fire");
    assert!(
        h.days.iter().any(|d| d.dust.iter().any(|v| v > 0)),
        "no dust"
    );
    assert_eq!(hash(&scene, &h), GOLDEN_LOOK);
}

// Moved when the land's water got a level per month, springs were drawn, and snow, ice and
// meltwater came (merged with floods per cell), and when fire began to spread by the wind on
// its own cell (the lee and crests change where it runs), when soils got kinds: the ground
// takes its colour from its kind, the scene hands each cell's kind to the view, and the plants
// drawn follow how each kind drains, and when each day began to carry the dust the wind lifts
// per cell and the haze it leaves, and when ponds took their depth month by month (a shrinking
// pond's bare floor is a dry bed) and a trickle that does not cover its bed is drawn as a dry
// bed, and when a thin skin of soil (under 25 cm) on ground steeper than one in two began to
// read as bare rock (cell::bare_rock), and when rock faces and red earth took warmer,
// brighter colours, and when two tropical trees joined the plant kinds (the growth step draws
// for them too, so the same seed grows a slightly different patch, though none of them grows
// in this temperate land).
// Then plants began to grow in fixed bands of cells, each band rolling its own dice, so a bigger
// map grows on every core (the same on any machine and any number of cores).
// Then grass fires began to run at a grass fire's speed (most of a day's fire is out by evening,
// so a day counts the cells fire ran through) and fronts began to come in from beyond the map;
// the run moved to seed 6 to keep a fire in it.
// Then the rift's plants came: the plant frame keeps every kind's cover (not scrub and four
// trees), the ground layer and its greenness count every ground kind, each cell stands its
// commonest bush and its commonest tree, and the plants' new fits and shading moved growth; a kind that
// is not on a cell and cannot take there skips its dice.
// Then lightning began to strike in proportion to the land's area, and the run moved to seed 14
// to keep a strike in it.
// Then the plants' spin-up began to take the weather's own rain spells and fires, plants to
// grow only as fast as the water they get, a sward to hold back bush and tree seedlings, and
// aloes to grow at a succulent's slow pace.
// Then dung, carcasses and the ash of fires began to give nutrients back to the soil, and
// grass on rich ground to carry more leaf.
// Then dead trees and bushes began to lie as dead wood that rots, feeds termites and fires,
// and gives its nutrients back to the soil.
// Then fires got dice of their own, apart from the sky's (and the guard moved to seed 27).
// Then whole half years began to run wet or dry, and the grass to carry a season's leaf grown
// with its water (so its fuel and food swing with the rain); the guard moved to seed 1.
// Then the grass leaf began to grow from the water each cell's soil takes in.
// Then shade-bearing tree seedlings began to take root under a closed canopy.
// Then gales began to throw trees as often as meant (the odds had been rounded down to none).
// Then gentle lake shores got a soil of their own: sand.
// Then the bog kinds came (bog sedge, peat moss), and only lakes deep enough to raise waves
// wash a sandy beach.
const GOLDEN_LOOK: &str = "045d749c20c45386";
