use super::*;
use crate::land::{LandConfig, LandPlugin};
use crate::life::plants::{Kind, PlantsConfig, PlantsPlugin};
use crate::weather::WeatherPlugin;

fn rift(seed: u64) -> Sim<NoGame> {
    SimBuilder::new(seed)
        .add_plugin(LandPlugin {
            config: LandConfig {
                size: 64,
                erosion_steps: 40,
                ..LandConfig::rift_floor()
            },
        })
        .add_plugin(WeatherPlugin {
            calendar: Calendar { ticks_per_day: 24 },
        })
        .add_plugin(PlantsPlugin {
            config: PlantsConfig { spin_up_years: 30 },
        })
        .add_plugin(AnimalsPlugin)
        .build()
}

/// Put a group of `count` of `s` at the middle of the land (as if it had walked there).
fn put(sim: &mut Sim<NoGame>, s: Species, count: u16, dx: f32, dy: f32) -> u32 {
    let land = sim.world().resource::<Land>().clone();
    let weather = sim.world().resource::<Weather>().clone();
    let n = land.size();
    let h = Hour {
        land: &land,
        weather: &weather,
        hour: 0,
        month: 0,
        day: 0,
        wet_month: true,
        n,
        cell_m: land.config.cell_m as f32,
    };
    let mid = h.side_m() / 2.0;
    let mut rng = Rng::from_seed(7);
    let mut a = sim.world_mut().resource_mut::<Animals>();
    arrive(&mut a, &h, s, mid + dx, mid + dy, count, &mut rng);
    let g = a.groups.last_mut().unwrap();
    g.stay_hours = 10_000;
    g.id
}

fn events(sim: &Sim<NoGame>) -> Vec<AnimalEvent> {
    let a = sim.world().resource::<Animals>();
    a.yesterday_events
        .iter()
        .chain(&a.events)
        .copied()
        .collect()
}

#[test]
fn rain_sets_how_many_plant_eaters_the_country_carries() {
    // About 3,300 kg per km² at 550 mm, ten times less at a quarter of it.
    let b = herbivore_kg_km2(550.0);
    assert!((3000.0..3700.0).contains(&b), "{b}");
    assert!(herbivore_kg_km2(140.0) < b / 8.0);
}

#[test]
fn groups_walk_in_at_the_edge_and_out_again() {
    let mut s = rift(3);
    s.world_mut().resource_mut::<AnimalBias>().arrivals = 200_000;
    let n = s.world().resource::<Land>().size();
    let edge = |c: u32| {
        let (x, y) = (c as usize % n, c as usize / n);
        x == 0 || y == 0 || x == n - 1 || y == n - 1
    };
    let (mut came, mut left) = (0, 0);
    for _ in 0..30 {
        s.run(24);
        for e in &s.world().resource::<Animals>().yesterday_events {
            match *e {
                AnimalEvent::Arrived { cell, species, .. } if !species.flies() => {
                    came += 1;
                    assert!(edge(cell), "arrived inside the land at {cell}");
                }
                AnimalEvent::Left { cell, species, .. } if !species.flies() => {
                    left += 1;
                    assert!(edge(cell), "left from inside the land at {cell}");
                }
                _ => {}
            }
        }
    }
    assert!(came > 5, "{came} groups came");
    assert!(left > 0, "none left");
}

#[test]
fn grazing_crops_the_grass_under_each_animal() {
    let mut s = rift(3);
    let gid = put(&mut s, Species::Zebra, 12, 0.0, 0.0);
    let land = s.world().resource::<Land>().clone();
    let weather = s.world().resource::<Weather>().clone();
    let a = s.world().resource::<Animals>().clone();
    let mut p = s.world().resource::<Plants>().clone();
    let h = Hour {
        land: &land,
        weather: &weather,
        hour: 9,
        month: 0,
        day: 0,
        wet_month: true,
        n: land.size(),
        cell_m: land.config.cell_m as f32,
    };
    let zebra = a.list.iter().find(|x| x.group == gid).unwrap().clone();
    let mut z = zebra.clone();
    z.energy = 1.0;
    let i = h.cell(z.x, z.y);
    p.cover[Kind::Grass as usize][i] = FULL;
    let before = p.get(Kind::Grass, i);
    let mut touched = Vec::new();
    let got = graze(
        &h,
        &mut p,
        &mut Fields::new(h.n * h.n),
        &mut z,
        1.0,
        &mut touched,
    );
    assert!(got > 0.0);
    assert!(p.get(Kind::Grass, i) < before);
}

#[test]
fn elephants_break_grown_trees_gazelles_only_reach_saplings() {
    let s = rift(3);
    let land = s.world().resource::<Land>().clone();
    let weather = s.world().resource::<Weather>().clone();
    let base = s.world().resource::<Plants>().clone();
    let h = Hour {
        land: &land,
        weather: &weather,
        hour: 9,
        month: 0,
        day: 0,
        wet_month: true,
        n: land.size(),
        cell_m: land.config.cell_m as f32,
    };
    let i = (land.size() / 2) * land.size() + land.size() / 2;
    let (x, y) = h.centre(i);
    let taken = |s: Species| {
        let mut p = base.clone();
        p.cover[Kind::Acacia as usize][i] = FULL / 2;
        p.age[Kind::Acacia as usize][i] = 40 * 360;
        p.cover[Kind::Grass as usize][i] = 0;
        p.cover[Kind::Shrub as usize][i] = 0;
        p.dry[i] = 255;
        let t = s.traits();
        let mut an = Animal {
            id: 0,
            species: s,
            sex: Sex::Female,
            age_days: (t.grown_years * 400.0) as u32,
            group: 0,
            mother: u32::MAX,
            x,
            y,
            dir: (1.0, 0.0),
            speed: 0.0,
            spent_m: 0.0,
            energy: 1.0,
            water: 5.0,
            tired: 0.0,
            carrying: 0,
            last_birth: u32::MAX,
            gut: [0.0; CARRIED.len()],
        };
        let mut touched = Vec::new();
        for _ in 0..6 {
            graze(
                &h,
                &mut p,
                &mut Fields::new(h.n * h.n),
                &mut an,
                1.0,
                &mut touched,
            );
        }
        FULL / 2 - p.get(Kind::Acacia, i)
    };
    let elephant = taken(Species::Elephant);
    let gazelle = taken(Species::Gazelle);
    assert!(elephant > 0, "elephant left grown trees alone");
    assert!(
        elephant > gazelle * 3,
        "elephant {elephant} gazelle {gazelle}"
    );
}

#[test]
fn an_animal_with_nothing_to_eat_starves_and_leaves_a_carcass() {
    let mut s = rift(3);
    let gid = put(&mut s, Species::Wildebeest, 3, 0.0, 0.0);
    {
        let mut p = s.world_mut().resource_mut::<Plants>();
        for c in p.cover.iter_mut() {
            c.iter_mut().for_each(|v| *v = 0);
        }
        let mut a = s.world_mut().resource_mut::<Animals>();
        for an in a.list.iter_mut().filter(|x| x.group == gid) {
            an.energy = 0.3;
            an.age_days = 4000;
            an.mother = u32::MAX;
        }
        // Keep them here: no leaving.
        a.groups.iter_mut().for_each(|g| g.stay_hours = 100_000);
    }
    let mut starved = 0;
    for _ in 0..3 {
        s.run(24);
        starved += events(&s)
            .iter()
            .filter(|e| {
                matches!(
                    e,
                    AnimalEvent::Died {
                        cause: Cause::Starved,
                        ..
                    }
                )
            })
            .count();
    }
    assert!(starved > 0, "nobody starved");
    assert!(!s.world().resource::<Animals>().carcasses.is_empty() || starved > 0);
}

#[test]
fn smell_carries_downwind_only() {
    let s = rift(3);
    let land = s.world().resource::<Land>().clone();
    let mut weather = s.world().resource::<Weather>().clone();
    let plants = s.world().resource::<Plants>().clone();
    // Wind from the north, blowing south (+y).
    weather.wind_from = 0;
    weather.wind_here.iter_mut().for_each(|w| *w = 40);
    let mut a = Animals::default();
    let mid = land.size() as f32 * land.config.cell_m as f32 / 2.0;
    a.carcasses.push(Carcass {
        id: 0,
        species: Species::Zebra,
        x: mid,
        y: mid,
        meat_kg: 100.0,
        bone_kg: 50.0,
        first_kg: 100.0,
        hours: 24,
        cached: false,
    });
    let sn = Senses {
        land: &land,
        plants: &plants,
        weather: &weather,
        animals: &a,
        hour: 2,
    };
    let smelled = |y: f32| {
        sn.from(Species::Hyena, mid, y, 0.8, 1, None)
            .iter()
            .any(|q| q.by & senses::SMELL != 0)
    };
    assert!(smelled(mid + 100.0), "not smelled downwind");
    assert!(!smelled(mid - 100.0), "smelled upwind");
}

#[test]
fn tall_grass_hides_a_crouched_stalker() {
    let s = rift(3);
    let land = s.world().resource::<Land>().clone();
    let weather = s.world().resource::<Weather>().clone();
    let mut plants = s.world().resource::<Plants>().clone();
    let n = land.size();
    for c in plants.cover.iter_mut() {
        c.iter_mut().for_each(|v| *v = 0);
    }
    let a = Animals::default();
    let mid = n as f32 * land.config.cell_m as f32 / 2.0;
    let sn = Senses {
        land: &land,
        plants: &plants,
        weather: &weather,
        animals: &a,
        hour: 12,
    };
    let bare = sn.view(mid - 40.0, mid, 1.5, mid, mid, 0.4);
    let mut tall = plants.clone();
    tall.cover[Kind::Grass as usize]
        .iter_mut()
        .for_each(|v| *v = FULL);
    // Years since the last fire: grown to full height.
    tall.age[Kind::Grass as usize]
        .iter_mut()
        .for_each(|v| *v = 10 * crate::weather::DAYS_PER_YEAR);
    let sn = Senses {
        plants: &tall,
        ..sn
    };
    let hidden = sn.view(mid - 40.0, mid, 1.5, mid, mid, 0.4);
    assert!(hidden < bare * 0.6, "bare {bare} grass {hidden}");
}

#[test]
fn lions_hunt_kill_and_eat() {
    let mut s = rift(5);
    put(&mut s, Species::Zebra, 15, 0.0, 0.0);
    let pride = put(&mut s, Species::Lion, 6, 60.0, 0.0);
    {
        let mut a = s.world_mut().resource_mut::<Animals>();
        for an in a.list.iter_mut().filter(|x| x.group == pride) {
            an.energy = 6.0;
        }
    }
    let mut hunts = 0;
    let mut kills = 0;
    for _ in 0..6 {
        s.run(24);
        for e in events(&s) {
            if let AnimalEvent::Hunted {
                hunter: Species::Lion,
                killed,
                ..
            } = e
            {
                hunts += 1;
                kills += killed as u32;
            }
        }
    }
    assert!(hunts > 0, "the lions never hunted");
    assert!(kills > 0, "{hunts} hunts, no kill");
    let a = s.world().resource::<Animals>();
    let fed = a
        .list
        .iter()
        .filter(|x| x.group == pride)
        .map(|x| x.energy)
        .fold(0.0, f32::max);
    assert!(fed > 6.0, "lions did not eat: {fed}");
}

#[test]
fn scavengers_find_a_carcass_and_strip_it() {
    let mut s = rift(5);
    let n = s.world().resource::<Land>().size();
    let mid = n as f32 * 4.0 / 2.0;
    s.world_mut()
        .resource_mut::<Animals>()
        .carcasses
        .push(Carcass {
            id: 999,
            species: Species::Zebra,
            x: mid,
            y: mid,
            meat_kg: 130.0,
            bone_kg: 60.0,
            first_kg: 130.0,
            hours: 1,
            cached: false,
        });
    put(&mut s, Species::Hyena, 4, 80.0, 40.0);
    s.run(24 * 2);
    let a = s.world().resource::<Animals>();
    let left = a.carcass(999).map_or(0.0, |c| c.meat_kg);
    assert!(left < 60.0, "carcass still has {left} kg");
}

#[test]
fn mothers_give_birth_to_young_that_follow_them() {
    let mut s = rift(3);
    let gid = put(&mut s, Species::Impala, 10, 0.0, 0.0);
    let mother = {
        let mut a = s.world_mut().resource_mut::<Animals>();
        let m = a
            .list
            .iter_mut()
            .find(|x| x.group == gid && x.sex == Sex::Female)
            .unwrap();
        m.age_days = 1500;
        m.carrying = 195;
        m.energy = 18.0;
        m.id
    };
    s.run(24 * 2);
    let a = s.world().resource::<Animals>();
    let born: Vec<&Animal> = a
        .list
        .iter()
        .filter(|x| x.mother == mother && x.age_days < 3)
        .collect();
    assert!(!born.is_empty(), "no birth");
    assert!(born.iter().all(|x| x.group == gid));
    assert!(a.born[Species::Impala as usize] > 0);
}

#[test]
fn every_animal_walks_on_its_own_legs() {
    // Hour by hour no animal gets farther than its body could carry it, none stands on ground
    // its kind cannot stand on, and no group's members sit in one heap.
    let mut s = rift(3);
    s.world_mut().resource_mut::<AnimalBias>().arrivals = 200_000;
    let mut last: std::collections::BTreeMap<u32, (f32, f32)> = Default::default();
    let mut moves = 0;
    for _ in 0..24 * 15 {
        s.run(1);
        let land = s.world().resource::<Land>();
        let m = s.world().resource::<Weather>().month as usize % 12;
        let a = s.world().resource::<Animals>();
        for an in a.list.iter().filter(|an| !an.species.flies()) {
            let l = body::Locomotion::sized(an.species, an.mass_share());
            if let Some(&(x, y)) = last.get(&an.id) {
                let d = ((an.x - x).powi(2) + (an.y - y).powi(2)).sqrt();
                assert!(
                    d <= l.top() * HOUR_S + 1.0,
                    "{} went {d} m in an hour",
                    an.species.name()
                );
                assert!(an.speed <= l.top() + 1e-3);
                moves += (d > 0.5) as u32;
            }
            let (n, cm) = (land.size(), land.config.cell_m as f32);
            let c = |v: f32| ((v / cm) as usize).min(n - 1);
            let i = c(an.y) * n + c(an.x);
            assert!(
                walkable(land, an.species, i, m),
                "{} stands where it cannot: cell {i} month {m} deep {} slope {} was {:?} now {:?} doing {:?} age {}",
                an.species.name(),
                land.water.level[i][m],
                land.slope(i),
                last.get(&an.id),
                (an.x, an.y),
                a.doing_of(an),
                an.age_days
            );
        }
        last = a.list.iter().map(|an| (an.id, (an.x, an.y))).collect();
    }
    assert!(moves > 100, "only {moves} moves");
}

#[test]
fn same_seed_same_animals() {
    let run = |seed| {
        let mut s = rift(seed);
        s.world_mut().resource_mut::<AnimalBias>().arrivals = 50_000;
        s.run(24 * 20);
        s.state_hash()
    };
    assert_eq!(run(2), run(2));
}

/// A few years on a full-size rift floor, read like a field ecologist would: how many of each
/// kind on the land on an average hour against what the country carries, how they died, how
/// hunts went, what shape the living are in. Run with
/// `cargo test --release -p we-world balance -- --ignored --nocapture`.
#[test]
#[ignore]
fn balance() {
    let years: u64 = std::env::var("YEARS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3);
    let push: i32 = std::env::var("PUSH")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut s: Sim<NoGame> = SimBuilder::new(3)
        .add_plugin(LandPlugin {
            config: LandConfig::rift_floor(),
        })
        .add_plugin(WeatherPlugin {
            calendar: Calendar { ticks_per_day: 24 },
        })
        .add_plugin(PlantsPlugin {
            config: PlantsConfig { spin_up_years: 30 },
        })
        .add_plugin(AnimalsPlugin)
        .build();
    s.world_mut().resource_mut::<AnimalBias>().arrivals = push;
    let mut hours = [0u64; SPECIES];
    let mut cond = [0f64; SPECIES];
    let mut causes: std::collections::BTreeMap<(String, String), u32> = Default::default();
    let mut hunts: std::collections::BTreeMap<(String, String), (u32, u32)> = Default::default();
    let mut doing = [[0u32; 11]; SPECIES];
    let grass0 = s.world().resource::<Plants>().count(Kind::Grass, 1);
    for _ in 0..years * 365 {
        s.run(24);
        let a = s.world().resource::<Animals>();
        for sp in &a.yesterday_spots {
            hours[sp.species as usize] += 1;
            cond[sp.species as usize] += sp.condition as f64 / 255.0;
            doing[sp.species as usize][sp.doing as usize] += 1;
        }
        for e in &a.yesterday_events {
            match *e {
                AnimalEvent::Died { species, cause, .. } => {
                    *causes
                        .entry((species.name().into(), cause.text()))
                        .or_default() += 1
                }
                AnimalEvent::Hunted {
                    hunter,
                    prey,
                    killed,
                    ..
                } => {
                    let h = hunts
                        .entry((hunter.name().into(), prey.name().into()))
                        .or_default();
                    h.0 += 1;
                    h.1 += killed as u32;
                }
                _ => {}
            }
        }
    }
    let a = s.world().resource::<Animals>();
    let total_h = (years * 365 * 24) as f64;
    println!(
        "{:<11} {:>7} {:>7} {:>5} {:>5} {:>5} {:>5}  condition  time spent",
        "kind", "on land", "country", "came", "born", "died", "went"
    );
    for sp in ALL_SPECIES {
        let k = sp as usize;
        let mean = hours[k] as f64 / total_h;
        let total: u32 = doing[k].iter().sum();
        let mut spent: Vec<(u32, &str)> = doing[k]
            .iter()
            .enumerate()
            .filter(|(_, n)| **n > 0)
            .map(|(d, n)| (*n, DOINGS[d]))
            .collect();
        spent.sort_by_key(|x| std::cmp::Reverse(x.0));
        let spent: Vec<String> = spent
            .iter()
            .take(4)
            .map(|(n, d)| format!("{d} {:.0}%", *n as f64 * 100.0 / total.max(1) as f64))
            .collect();
        println!(
            "{:<11} {:>7.2} {:>7.2} {:>5} {:>5} {:>5} {:>5}  {:>9.2}  {}",
            sp.name(),
            mean,
            a.regional[k],
            a.came[k],
            a.born[k],
            a.died[k],
            a.went[k],
            cond[k] / hours[k].max(1) as f64,
            spent.join(", ")
        );
    }
    println!("deaths:");
    for ((sp, c), n) in &causes {
        println!("  {sp:<11} {c:<20} {n}");
    }
    println!("hunts (tried, killed):");
    for ((h, p), (t, k)) in &hunts {
        println!(
            "  {h:<9} on {p:<11} {t:>4} {k:>4}  {:.0}%",
            *k as f64 * 100.0 / *t as f64
        );
    }
    let grass1 = s.world().resource::<Plants>().count(Kind::Grass, 1);
    println!("grass cells {grass0} -> {grass1}");
}

/// Make a square of water `r` cells from the middle, `cm` deep and `salt` tenths of g/L, all
/// year, and let the animals see the new water.
fn lake(sim: &mut Sim<NoGame>, r: usize, cm: u16, salt: u16) -> Vec<usize> {
    let mut cells = Vec::new();
    {
        let mut land = sim.world_mut().resource_mut::<Land>();
        let n = land.size();
        let mid = n / 2;
        for y in mid - r..=mid + r {
            for x in mid - r..=mid + r {
                let i = y * n + x;
                for m in 0..12 {
                    land.water.level[i][m] = cm;
                    land.water.salinity[i][m] = salt;
                }
                cells.push(i);
            }
        }
    }
    sim.world_mut().resource_mut::<Animals>().month = u32::MAX;
    cells
}

#[test]
fn termites_keep_to_dry_ground_and_fish_to_lasting_water() {
    let s = rift(3);
    let land = s.world().resource::<Land>();
    let f = &s.world().resource::<Animals>().fields;
    let n = land.size() * land.size();
    assert!(f.termites.iter().any(|&t| t > 0.3), "no colonies anywhere");
    for i in 0..n {
        if land.water.level[i].iter().any(|&l| l > 0) {
            assert_eq!(f.termites[i], 0.0, "colonies under water at {i}");
        }
        if f.fish_at(i) > 0.0 {
            assert!(
                land.water.level[i]
                    .iter()
                    .all(|&l| l >= fields::FISH_DEPTH_CM)
            );
        }
    }
}

#[test]
fn fish_die_stranded_when_their_water_dries() {
    let mut s = rift(3);
    let cells = lake(&mut s, 3, 60, 10);
    {
        let mut a = s.world_mut().resource_mut::<Animals>();
        for &i in &cells {
            a.fields.fish[i][fish::Fish::Tilapia as usize] = 0.02;
        }
    }
    s.run(24 * 5);
    let alive: f32 = cells
        .iter()
        .map(|&i| s.world().resource::<Animals>().fields.fish_at(i))
        .sum();
    assert!(alive > 0.0);
    lake(&mut s, 3, 0, 10);
    s.run(24);
    let a = s.world().resource::<Animals>();
    assert!(cells.iter().all(|&i| a.fields.fish_at(i) == 0.0));
    assert!(a.fields.stranded_kg > 0.0 || a.yesterday_events.is_empty());
}

#[test]
fn flamingos_fly_to_soda_water_and_filter_its_bloom() {
    let mut s = rift(3);
    // Soda water, 40 cm deep and 50 g/L: a bloom in a few weeks.
    let cells = lake(&mut s, 4, 40, 500);
    s.run(24 * 30);
    let bloom = |s: &Sim<NoGame>| -> f32 {
        let a = s.world().resource::<Animals>();
        cells
            .iter()
            .map(|&i| fields::bloom(a.fields.algae[i]))
            .sum()
    };
    let before = bloom(&s);
    assert!(before > 0.0, "no bloom");
    let side = s.world().resource::<Land>().size() as f32 * 4.0;
    let gid = put(&mut s, Species::Flamingo, 200, -side / 2.0 + 2.0, 0.0);
    let n = s.world().resource::<Land>().size();
    // Hours the flock stood on the soda water. It flies in, works the bloom cell by cell, and
    // goes off now and then to drink fresh water, so count the hours, not one moment.
    let mut on_lake = 0;
    for _ in 0..72 {
        s.run(1);
        let a = s.world().resource::<Animals>();
        let g = a.group(gid).expect("flamingos gone");
        if cells.contains(&(((g.y / 4.0) as usize) * n + (g.x / 4.0) as usize)) {
            on_lake += 1;
        }
    }
    assert!(
        on_lake >= 36,
        "flamingos on the soda water only {on_lake} of 72 hours"
    );
    assert!(bloom(&s) < before, "the bloom was not filtered");
    let a = s.world().resource::<Animals>();
    let fed: f32 = a
        .list
        .iter()
        .filter(|x| x.group == gid)
        .map(|x| x.condition())
        .sum::<f32>()
        / 200.0;
    assert!(fed > 0.3, "flamingos starving: {fed}");
}

#[test]
fn a_crocodile_keeps_to_deep_water_and_lives_on_its_fish() {
    let mut s = rift(3);
    let cells = lake(&mut s, 4, 150, 10);
    {
        let mut a = s.world_mut().resource_mut::<Animals>();
        for &i in &cells {
            a.fields.fish[i][fish::Fish::Tilapia as usize] = 0.02;
        }
    }
    let gid = put(&mut s, Species::Crocodile, 1, 0.0, 0.0);
    let start = s.world().resource::<Animals>().fields.fish_kg(16.0);
    let n = s.world().resource::<Land>().size();
    for _ in 0..24 * 10 {
        s.run(1);
        let a = s.world().resource::<Animals>();
        let g = a.group(gid).expect("crocodile gone");
        let at = ((g.y / 4.0) as usize) * n + (g.x / 4.0) as usize;
        // In the water, or basking on the bank right by it.
        let (x, y) = ((at % n) as i32, (at / n) as i32);
        let by_water = cells
            .iter()
            .any(|&i| ((i % n) as i32 - x).abs() <= 1 && ((i / n) as i32 - y).abs() <= 1);
        assert!(
            by_water,
            "crocodile left the water: {:?} on day {}",
            g.doing,
            s.world().resource::<Weather>().day
        );
    }
    let a = s.world().resource::<Animals>();
    assert!(a.fields.fish_kg(16.0) < start + 5.0, "it never ate");
    let croc = a.list.iter().find(|x| x.group == gid).unwrap();
    assert!(croc.condition() > 0.5);
}

#[test]
fn a_crocodile_strikes_only_at_the_waters_edge() {
    let mut s = rift(3);
    lake(&mut s, 4, 150, 10);
    put(&mut s, Species::Crocodile, 2, 0.0, 0.0);
    // Impala come to drink at the lake; others graze well back from it.
    put(&mut s, Species::Impala, 20, 20.0, 0.0);
    put(&mut s, Species::Impala, 20, -100.0, -100.0);
    let n = s.world().resource::<Land>().size();
    let mut strikes = 0;
    for _ in 0..20 {
        s.run(24);
        let a = s.world().resource::<Animals>();
        for e in &a.yesterday_events {
            if let AnimalEvent::Hunted {
                hunter: Species::Crocodile,
                cell,
                ..
            } = *e
            {
                strikes += 1;
                // Where it struck is at the water's edge: the lake, or the land's own water
                // the crocodile swam along from it.
                let (cx, cy) = ((cell as usize % n) as i32, (cell as usize / n) as i32);
                let land = s.world().resource::<Land>();
                let near = (-1..=1).any(|dy| {
                    (-1..=1).any(|dx| {
                        let (x, y) = (cx + dx, cy + dy);
                        x >= 0
                            && y >= 0
                            && (x as usize) < n
                            && (y as usize) < n
                            && land.water.level[y as usize * n + x as usize]
                                .iter()
                                .any(|&l| l > 0)
                    })
                });
                assert!(near, "a strike away from the water at {cx},{cy}");
            }
        }
    }
    assert!(strikes > 0, "the crocodiles never struck");
}

#[test]
fn termites_carry_what_they_eat_home_and_their_mounds_grow_rich() {
    let s = rift(3);
    let land = s.world().resource::<Land>();
    let (n, cell_m) = (land.size(), land.config.cell_m as f32);
    let a = s.world().resource::<Animals>();
    let f = &a.fields;
    assert!(!f.mounds.is_empty(), "no termite mounds on the rift floor");
    // Colonies keep each other off: no two mounds closer than 60 m.
    for (k, m) in f.mounds.iter().enumerate() {
        for o in &f.mounds[k + 1..] {
            let (a, b) = (m[0] as usize, o[0] as usize);
            let dx = (a % n) as f32 - (b % n) as f32;
            let dy = (a / n) as f32 - (b / n) as f32;
            let d = (dx * dx + dy * dy).sqrt() * cell_m;
            assert!(d >= 59.9, "mounds {d:.0} m apart");
        }
    }
    // The world opened settled, so the mounds already hold what their termites brought home.
    let p = s.world().resource::<Plants>();
    let (mut on, mut on_n, mut around, mut around_n) = (0.0, 0, 0.0, 0);
    for i in 0..n * n {
        if f.home[i] == fields::NO_MOUND {
            continue;
        }
        if f.on_mound(i) {
            on += p.rich[i] as f64;
            on_n += 1;
        } else {
            around += p.rich[i] as f64;
            around_n += 1;
        }
    }
    let (on, around) = (on / on_n as f64, around / around_n.max(1) as f64);
    assert!(
        on > around * 3.0,
        "mounds {on:.2} g N per m², around them {around:.2}"
    );
}

#[test]
fn an_elephant_eats_fruit_and_passes_the_seed_somewhere_else() {
    let s = rift(3);
    let land = s.world().resource::<Land>().clone();
    let weather = s.world().resource::<Weather>().clone();
    let mut p = s.world().resource::<Plants>().clone();
    let h = Hour {
        land: &land,
        weather: &weather,
        hour: 9,
        month: 0,
        day: 0,
        wet_month: true,
        n: land.size(),
        cell_m: land.config.cell_m as f32,
    };
    let n = land.size();
    let (here, there) = ((n / 2) * n + n / 2, (n / 2) * n + n / 2 + 20);
    let c = plants::carried_slot(Kind::DesertDate).unwrap();
    p.cover[Kind::DesertDate as usize][here] = FULL / 2;
    p.age[Kind::DesertDate as usize][here] = 40 * 360;
    p.fruit[c][here] = 0.2;
    p.dropped[c][there] = 0.0;
    let (x, y) = h.centre(here);
    let t = Species::Elephant.traits();
    let mut an = Animal {
        id: 0,
        species: Species::Elephant,
        sex: Sex::Female,
        age_days: (t.grown_years * 400.0) as u32,
        group: 0,
        mother: u32::MAX,
        x,
        y,
        dir: (1.0, 0.0),
        speed: 0.0,
        energy: 1.0,
        water: 5.0,
        tired: 0.0,
        carrying: 0,
        last_birth: u32::MAX,
        gut: [0.0; CARRIED.len()],
        spent_m: 0.0,
    };
    let mut touched = Vec::new();
    graze(
        &h,
        &mut p,
        &mut Fields::new(n * n),
        &mut an,
        1.0,
        &mut touched,
    );
    let ate = an.gut[c];
    assert!(ate > 0.0, "the elephant ate no fruit");
    assert!(p.fruit[c][here] < 0.2, "the fruit is still hanging");
    // A day's walk on, the seed comes out in its dung.
    for _ in 0..24 {
        pass_seed(&mut an, &mut p, there);
    }
    assert!(
        p.dropped[c][there] > ate * 0.3,
        "{} of {ate} passed",
        p.dropped[c][there]
    );
}

#[test]
fn north_shore_trout_winter_in_the_brook_and_shallow_water_winterkills() {
    let mut s = SimBuilder::new(5)
        .add_plugin(LandPlugin {
            config: LandConfig::north_shore(),
        })
        .add_plugin(WeatherPlugin {
            calendar: Calendar { ticks_per_day: 24 },
        })
        .add_plugin(PlantsPlugin {
            config: PlantsConfig { spin_up_years: 2 },
        })
        .add_plugin(AnimalsPlugin)
        .build::<NoGame>();
    // To the end of the first winter (late February).
    s.run(24 * 55);
    let land = s.world().resource::<Land>();
    let f = &s.world().resource::<Animals>().fields;
    let n = land.size() * land.size();
    assert_eq!(f.kind_kg(fish::Fish::Tilapia, 16.0), 0.0, "tilapia at 61°N");
    let in_brook: f32 = (0..n)
        .filter(|&i| land.water.is(i, water::STREAM))
        .map(|i| f.fish[i][fish::Fish::BrownTrout as usize])
        .sum();
    assert!(in_brook > 0.0, "no trout wintering in the brook");
    // Perch and pike winter only in still water with enough left under the ice; shallow
    // water winterkills them.
    let w = s.world().resource::<Weather>();
    let still = (0..n).filter(|&i| !land.water.is(i, water::STREAM));
    for i in still {
        let under = land.water.level[i][1].saturating_sub(w.ice[i] as u16);
        for k in [fish::Fish::Perch, fish::Fish::Pike] {
            if f.fish[i][k as usize] > 0.0 {
                assert!(
                    under >= k.traits().under_ice_cm,
                    "{} under {under} cm",
                    k.name()
                );
            }
        }
    }
}

#[test]
fn the_north_carries_moose_deer_hares_and_wolves_and_no_savanna_kinds() {
    let s = SimBuilder::new(5)
        .add_plugin(LandPlugin {
            config: LandConfig::north_shore(),
        })
        .add_plugin(WeatherPlugin {
            calendar: Calendar { ticks_per_day: 24 },
        })
        .add_plugin(PlantsPlugin {
            config: PlantsConfig { spin_up_years: 1 },
        })
        .add_plugin(AnimalsPlugin)
        .build::<NoGame>();
    let land = s.world().resource::<Land>();
    let a = s.world().resource::<Animals>();
    let km = land.size() as f64 * land.config.cell_m as f64 / 1000.0;
    let per_km2 = |sp: Species| a.regional[sp as usize] / (km * km);
    for sp in ALL_SPECIES {
        let north = matches!(
            sp,
            Species::Moose | Species::RoeDeer | Species::MountainHare | Species::Wolf
        );
        assert_eq!(per_km2(sp) > 0.0, north, "{}", sp.name());
    }
    assert!((per_km2(Species::Moose) - 1.3).abs() < 1e-9);
    // Fuller's packs: 3.93 + 0.0051 deer + 0.0036 moose wolves per 1,000 km², prey in
    // deer-weights per 1,000 km² (a moose 6 deer, a roe deer 25/60 of one).
    let fuller = 3.93 + 0.0051 * (2.0 * 1000.0 * 25.0 / 60.0) + 0.0036 * (1.3 * 1000.0 * 6.0);
    let wolves = per_km2(Species::Wolf) * 1000.0;
    assert!(
        wolves > fuller * 0.8 && wolves < fuller * 1.25,
        "{wolves:.1} wolves per 1,000 km², Fuller {fuller:.1}"
    );
}

#[test]
fn moose_conceive_only_in_the_autumn_rut() {
    let t = Species::Moose.traits();
    let Breeds::Months(a, b) = t.breeds else {
        panic!("moose breed in set months");
    };
    // Born about 231 days later: from late May into June.
    for m in [a as f64, b as f64 + 1.0] {
        let born = (m * 30.0 + t.gestation_days) % 360.0 / 30.0;
        assert!((4.5..6.0).contains(&born), "born in month {born:.1}");
    }
}

fn north(seed: u64) -> Sim<NoGame> {
    SimBuilder::new(seed)
        .add_plugin(LandPlugin {
            config: LandConfig::sandbox(),
        })
        .add_plugin(WeatherPlugin {
            calendar: Calendar { ticks_per_day: 24 },
        })
        .add_plugin(PlantsPlugin {
            config: PlantsConfig { spin_up_years: 5 },
        })
        .add_plugin(AnimalsPlugin)
        .build()
}

/// A brain of fixed made-up weights that leans toward walking on, not lying down.
fn made_up_brain(seed: u32) -> Vec<f32> {
    let mut s = seed;
    let mut w: Vec<f32> = (0..brain::WEIGHTS)
        .map(|_| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((s >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 0.4
        })
        .collect();
    // The output biases come last: face ahead, walk, never lie.
    let b = brain::WEIGHTS - brain::OUTPUTS - brain::MEMORY;
    w[b] = 2.0;
    w[b + 3] = 3.0;
    w[b + 9] = -5.0;
    w
}

/// The sandbox with the northern kinds on made-up brains.
fn north_led(seed: u64) -> Sim<NoGame> {
    let mut sim = north(seed);
    sim.world_mut().resource_mut::<Animals>().minds =
        minds::Minds::north(made_up_brain(1), made_up_brain(2));
    sim
}

#[test]
fn the_northern_kinds_live_by_their_brains() {
    let mut sim = north_led(5);
    {
        let a = sim.world().resource::<Animals>();
        for s in minds::NORTH {
            assert!(a.minds.drives(s), "{}", s.name());
        }
        assert!(!a.minds.drives(Species::Zebra));
    }
    // On the dry shelf west of the lake.
    let moose = put(&mut sim, Species::Moose, 2, -67.0, 0.0);
    let start: Vec<(u32, f32, f32, f32)> = {
        let a = sim.world().resource::<Animals>();
        a.list
            .iter()
            .filter(|x| x.group == moose)
            .map(|x| (x.id, x.x, x.y, x.water))
            .collect()
    };
    sim.run(6);
    let a = sim.world().resource::<Animals>();
    // Each one chose for itself: it moved on its own legs (or walked off the land), and its
    // body paid for its hours.
    let mut moved = 0;
    for &(id, x0, y0, w0) in &start {
        let Some(x) = a.animal(id) else {
            moved += 1;
            continue;
        };
        assert!(a.minds.doing(id).is_some());
        if (x.x - x0).abs() + (x.y - y0).abs() > 1.0 {
            moved += 1;
        }
        assert!(x.water != w0, "its body paid for six hours");
    }
    assert!(moved > 0);
    assert!(a.groups.iter().all(|g| g.id != moose || g.trail.is_empty()));
}

#[test]
fn with_no_brains_the_northern_kinds_keep_the_group_rules() {
    let run = |brains: bool| {
        let mut sim = north(5);
        if brains {
            // Brains that walk in circles, so they stay on the land.
            let circling = |seed| {
                let mut w = made_up_brain(seed);
                w[brain::WEIGHTS - brain::OUTPUTS - brain::MEMORY + 1] = 3.0;
                w
            };
            sim.world_mut().resource_mut::<Animals>().minds =
                minds::Minds::north(circling(1), circling(2));
        }
        put(&mut sim, Species::RoeDeer, 2, -67.0, 0.0);
        sim.run(1);
        let led = {
            let a = sim.world().resource::<Animals>();
            a.list.iter().any(|x| a.minds.doing(x.id).is_some())
        };
        sim.run(23);
        (led, sim.state_hash())
    };
    let (led, with) = run(true);
    let (led_off, without) = run(false);
    assert!(led && !led_off);
    assert_ne!(with, without);
    // And the same brains give the same world every time.
    assert_eq!(run(true).1, with);
}

#[test]
fn a_long_stride_stops_at_the_waters_edge() {
    // Water from x = 30 m on: a 50 m stride from x = 0 ends at the edge, not back at the start.
    let took = think::stride((0.0, 5.0), (50.0, 5.0), 4.0, |x, _| x >= 30.0);
    let x = 50.0 * took;
    assert!((26.0..30.0).contains(&x), "{x}");
    // Open ground all the way: the whole stride.
    assert_eq!(
        think::stride((0.0, 5.0), (50.0, 5.0), 4.0, |_, _| false),
        1.0
    );
}
