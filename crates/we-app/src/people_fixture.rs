//! A made-up day of a band of eleven settlers, only for looking at how people and their camp are
//! drawn (`--people-fixture`) before the sim's own people fill a day. Never part of the world:
//! nothing here is recorded, hashed or run by the sim.
//!
//! The band lands where the land says a boat could: the flattest dry ground beside the most
//! open water. Fishing spots are dry ground at the water's edge near it, berry spots are low
//! shrubs, wood spots are trees, all found in the drawn land.

use we_scene::people::{CampSpot, PeopleDay, PersonSpot};
use we_scene::{Day, Scene, water_class};
use we_world::life::people::mind::Task;

use crate::figures::hash;
use crate::mesh;

/// Who is in the band: (female, age).
const BAND: [(bool, u8); 11] = [
    (false, 34),
    (true, 31),
    (false, 52),
    (true, 45),
    (false, 28),
    (true, 26),
    (false, 19),
    (true, 17),
    (true, 12),
    (false, 8),
    (true, 5),
];

fn dm(m: f32) -> u16 {
    (m * 10.0).round().clamp(1.0, u16::MAX as f32) as u16
}

/// The band's whole day.
pub fn band(scene: &Scene, day: &Day) -> PeopleDay {
    let n = scene.size;
    let cell = scene.cell_m as f32;
    let frame = scene.frame(day);
    let open = |c: i64, r: i64| {
        c >= 0
            && r >= 0
            && (c as usize) < n
            && (r as usize) < n
            && frame[(r as usize * n + c as usize) * 4 + 1] >= water_class::OPEN
    };
    let dry = |c: i64, r: i64| {
        c >= 2
            && r >= 2
            && (c as usize) < n - 2
            && (r as usize) < n - 2
            && frame[(r as usize * n + c as usize) * 4 + 1] == water_class::DRY
    };
    let h = |c: i64, r: i64| scene.height[r as usize * n + c as usize];
    let slope = |c: i64, r: i64| {
        let mut s = 0.0f32;
        for (dc, dr) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            if dry(c + dc, r + dr) {
                s = s.max((h(c + dc, r + dr) - h(c, r)).abs());
            }
        }
        s
    };
    // The landing: dry, gentle shore with the most open water within 20 m.
    let mut best = (f32::MIN, 0i64, 0i64);
    for r in 0..n as i64 {
        for c in 0..n as i64 {
            if !dry(c, r) {
                continue;
            }
            let shore = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|&(dc, dr)| open(c + dc, r + dr));
            if !shore {
                continue;
            }
            // Plenty of water before it and dry land behind it.
            let reach = (20.0 / cell) as i64;
            let (mut water, mut land) = (0, 0);
            for dr in -reach..=reach {
                for dc in -reach..=reach {
                    water += open(c + dc, r + dr) as i32;
                    land += dry(c + dc, r + dr) as i32;
                }
            }
            let score = water.min(land) as f32 - slope(c, r) * 40.0;
            if score > best.0 {
                best = (score, c, r);
            }
        }
    }
    let (_, lc, lr) = best;
    let centre = |c: i64, r: i64| (c as f32 * cell + cell / 2.0, r as f32 * cell + cell / 2.0);
    // Away from the water: the mean way from the open cells near the landing.
    let (mut ax, mut az) = (0.0f32, 0.0f32);
    for dr in -4..=4i64 {
        for dc in -4..=4i64 {
            if open(lc + dc, lr + dr) {
                ax -= dc as f32;
                az -= dr as f32;
            }
        }
    }
    let l = ax.hypot(az).max(1e-3);
    let (ax, az) = (ax / l, az / l);
    let (sx, sz) = centre(lc, lr);
    // Camp: gentle dry ground with no water right beside it, 8 to 16 m from the landing,
    // inland first.
    let reach = (16.0 / cell) as i64;
    let mut camp_cell = (lc, lr);
    let mut camp_best = f32::MAX;
    for dr in -reach..=reach {
        for dc in -reach..=reach {
            let (c, r) = (lc + dc, lr + dr);
            let d = (dc as f32).hypot(dr as f32) * cell;
            let ring_dry = (-1..=1).all(|a| (-1..=1).all(|b| dry(c + a, r + b)));
            if !(8.0..=16.0).contains(&d) || !ring_dry {
                continue;
            }
            let towards = (dc as f32 * ax + dr as f32 * az) * cell / d;
            let cost = slope(c, r) * 10.0 - towards * 2.0 + (d - 10.0).abs() * 0.1;
            if cost < camp_best {
                camp_best = cost;
                camp_cell = (c, r);
            }
        }
    }
    let (fx, fz) = centre(camp_cell.0, camp_cell.1);
    // Across the slope, to the side of the camp: the hut and the pile.
    let (px, pz) = (-az, ax);
    let at = |x: f32, z: f32| (dm(x), dm(z));
    let hut = (fx + px * 4.0 + ax * 3.0, fz + pz * 4.0 + az * 3.0);
    let pile = (fx - px * 4.0, fz - pz * 4.0);
    let mut camp = vec![
        CampSpot {
            x_dm: at(fx, fz).0,
            y_dm: at(fx, fz).1,
            // Evening and night, and at breakfast.
            fire_hours: 0b1111_1100_0000_0001_1111_1111,
            roof: 0,
            boat: false,
            pile_kg: 0,
            store_kkcal: 0,
            sown: 0,
            crop: 0,
        },
        CampSpot {
            x_dm: at(hut.0, hut.1).0,
            y_dm: at(hut.0, hut.1).1,
            fire_hours: 0,
            roof: 150,
            boat: false,
            pile_kg: 0,
            store_kkcal: 90,
            sown: 0,
            crop: 0,
        },
        CampSpot {
            x_dm: at(pile.0, pile.1).0,
            y_dm: at(pile.0, pile.1).1,
            fire_hours: 0,
            roof: 0,
            boat: false,
            pile_kg: 140,
            store_kkcal: 0,
            sown: 0,
            crop: 0,
        },
        CampSpot {
            x_dm: at(sx, sz).0,
            y_dm: at(sx, sz).1,
            fire_hours: 0,
            roof: 128,
            boat: true,
            pile_kg: 0,
            store_kkcal: 0,
            sown: 0,
            crop: 0,
        },
    ];
    camp.sort_by_key(|c| (c.y_dm, c.x_dm));

    // Places to work, from the land: shore cells to fish from, shrubs to pick, trees to gather
    // under, nearest the camp first.
    let mut shore: Vec<(f32, f32)> = Vec::new();
    for r in 0..n as i64 {
        for c in 0..n as i64 {
            if dry(c, r)
                && [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .any(|&(dc, dr)| open(c + dc, r + dr))
            {
                shore.push(centre(c, r));
            }
        }
    }
    let near = |list: &mut Vec<(f32, f32)>, x: f32, z: f32, min: f32| {
        list.retain(|p| (p.0 - x).hypot(p.1 - z) > min);
        list.sort_by(|a, b| {
            (a.0 - x)
                .hypot(a.1 - z)
                .total_cmp(&(b.0 - x).hypot(b.1 - z))
        });
    };
    near(&mut shore, sx, sz, 5.0);
    let stems = mesh::stems(scene, day);
    let mut shrubs: Vec<(f32, f32)> = stems
        .iter()
        .filter(|s| s.tall_m < 1.2)
        .map(|s| (s.at[0] + cell / 2.0, s.at[2] + cell / 2.0))
        .collect();
    near(&mut shrubs, fx, fz, 12.0);
    let mut trees: Vec<(f32, f32)> = stems
        .iter()
        .filter(|s| s.tall_m > 4.0)
        .map(|s| (s.at[0] + cell / 2.0, s.at[2] + cell / 2.0))
        .collect();
    near(&mut trees, fx, fz, 10.0);
    let pick = |list: &[(f32, f32)], k: usize, fallback: (f32, f32)| {
        list.get(k * 3).copied().unwrap_or(fallback)
    };

    let mut spots = Vec::new();
    for hour in 0..24u8 {
        for (i, &(female, age)) in BAND.iter().enumerate() {
            let id = 101 + i as u32;
            let sleep = !(6..22).contains(&hour) && !(i == 2 && hour == 23);
            // Where each one sleeps: side by side in the hut, or under the sail.
            let bed = if i % 2 == 0 {
                (hut.0 + (i as f32 * 0.1), hut.1)
            } else {
                (sx + ax * 1.0, sz + az * 1.0)
            };
            let fire_ring = (fx, fz);
            // The day's work by who they are.
            let (work, task, carry_back): ((f32, f32), Task, (bool, bool)) = match i {
                0 | 4 => (pick(&shore, i, (sx, sz)), Task::Fish, (false, true)),
                1 | 7 | 8 => (pick(&shrubs, i, (fx, fz)), Task::Pick, (false, true)),
                2 | 6 => (pick(&trees, i, (fx, fz)), Task::Gather, (true, false)),
                3 => (hut, Task::Build, (false, false)),
                5 => (fire_ring, Task::Fire, (false, false)),
                9 => (pick(&shore, 7, (sx, sz)), Task::Drink, (false, false)),
                _ => (fire_ring, Task::Rest, (false, false)),
            };
            let (from, to, task, walking, wood, food, lying) = if sleep {
                (bed, bed, Task::Sleep, false, false, false, true)
            } else {
                match hour {
                    // Out to work.
                    6 | 7 => (bed, work, task, true, false, false, false),
                    // Breakfast at the fire, and supper.
                    8 | 19 => (fire_ring, fire_ring, Task::Eat, false, false, false, false),
                    // Back with what they got.
                    12 | 18 => {
                        let back = (fx + 1.5, fz + 1.5);
                        (
                            work,
                            back,
                            Task::Drop,
                            true,
                            carry_back.0,
                            carry_back.1,
                            false,
                        )
                    }
                    // Mid-afternoon at camp: everyone busy close by, each at something else,
                    // so one look shows every way of standing.
                    15 => {
                        let a = i as f32 * 0.57;
                        let r = 3.0 + (i % 3) as f32 * 1.6;
                        let spot = (fx + r * a.cos(), fz + r * a.sin());
                        let (t, walk, wood, food, lie) = match i {
                            0 => (Task::Gather, false, true, false, false),
                            1 => (Task::Eat, false, false, false, false),
                            2 => (Task::Drop, true, true, false, false),
                            3 => (Task::Build, false, false, false, false),
                            4 => (Task::Farm, false, false, false, false),
                            5 => (Task::Fire, false, false, false, false),
                            6 => (Task::Drink, true, false, true, false),
                            7 => (Task::Take, false, false, false, false),
                            8 => (Task::Pick, false, false, true, false),
                            9 => (Task::Rest, true, false, false, false),
                            _ => (Task::Sleep, false, false, false, true),
                        };
                        let spot = match t {
                            Task::Fire => (fx, fz),
                            Task::Build => hut,
                            _ => spot,
                        };
                        // Walkers cross the camp to the far side of it.
                        let to = if walk {
                            (2.0 * fx - spot.0, 2.0 * fz - spot.1)
                        } else {
                            spot
                        };
                        (spot, to, t, walk, wood, food, lie)
                    }
                    // Evening round the fire: one or two tend it, the rest sit by.
                    20 | 21 => {
                        let t = if i == 5 || (hour == 21 && i == 0) {
                            Task::Fire
                        } else {
                            Task::Rest
                        };
                        (fire_ring, fire_ring, t, false, false, false, false)
                    }
                    _ => {
                        // Late morning some are still on the way; others at it.
                        if hour == 9 && i % 4 == 1 {
                            ((fx, fz), work, task, true, false, false, false)
                        } else {
                            let w = hash(id as u64 * 31 + hour as u64) % 100;
                            let j = (w as f32 / 100.0 - 0.5) * 1.2;
                            let at = (work.0 + j, work.1 - j * 0.7);
                            (
                                at,
                                at,
                                task,
                                false,
                                task == Task::Gather && hour > 10,
                                task == Task::Pick && hour > 13,
                                false,
                            )
                        }
                    }
                }
            };
            spots.push(PersonSpot {
                id,
                hour,
                x_dm: dm(from.0),
                y_dm: dm(from.1),
                to_x_dm: dm(to.0),
                to_y_dm: dm(to.1),
                task,
                walking,
                running: walking && i == 9,
                female,
                age,
                wood,
                food,
                condition: 200,
                cold: sleep && i == 10,
                lying,
                heard: None,
            });
        }
    }
    spots.sort_by_key(|s| (s.hour, s.id));
    PeopleDay {
        spots,
        camp,
        asks: Default::default(),
        events: Vec::new(),
        alive: BAND.len() as u32,
    }
}

/// Every way of standing, for every cut of body, in rows on the band's camp ground with the
/// camp left out: one row per body (man, woman, boy, girl), one column per task, then walking,
/// running, cold and asleep. The same at every hour.
pub fn lineup(scene: &Scene, day: &Day) -> PeopleDay {
    let band = band(scene, day);
    let fire = band
        .camp
        .iter()
        .find(|c| c.fire_hours != 0)
        .map(|c| (c.x_dm as f32 / 10.0, c.y_dm as f32 / 10.0))
        .unwrap_or((scene.size as f32 * scene.cell_m as f32 / 2.0, 100.0));
    let tasks = [
        Task::Rest,
        Task::Eat,
        Task::Drink,
        Task::Pick,
        Task::Fish,
        Task::Gather,
        Task::Fire,
        Task::Build,
        Task::Drop,
        Task::Farm,
    ];
    let bodies = [(false, 34u8), (true, 30), (false, 8), (true, 6)];
    let mut spots = Vec::new();
    let columns = tasks.len() + 5;
    for hour in 0..24u8 {
        for (row, &(female, age)) in bodies.iter().enumerate() {
            for col in 0..columns {
                let id = 1000 + (row * columns + col) as u32;
                let x = fire.0 + (col as f32 - columns as f32 / 2.0) * 1.5;
                let z = fire.1 + (row as f32 - 1.5) * 2.2;
                let (task, walking, running, wood, food, cold, lying) = match col {
                    c if c < tasks.len() => (tasks[c], false, false, false, false, false, false),
                    10 => (Task::Drop, true, false, true, false, false, false),
                    11 => (Task::Drop, true, false, false, true, false, false),
                    12 => (Task::Drop, true, true, false, false, false, false),
                    13 => (Task::Drop, false, false, false, false, true, false),
                    _ => (Task::Sleep, false, false, false, false, false, true),
                };
                // Walkers cross their own spot a little after the hour (say at 12:01).
                let (from, to) = if walking {
                    ((x, z - 1.2), (x, z + 1.2))
                } else {
                    ((x, z), (x, z))
                };
                spots.push(PersonSpot {
                    id,
                    hour,
                    x_dm: dm(from.0),
                    y_dm: dm(from.1),
                    to_x_dm: dm(to.0),
                    to_y_dm: dm(to.1),
                    task,
                    walking,
                    running,
                    female,
                    age,
                    wood,
                    food,
                    condition: 200,
                    cold,
                    lying,
                    heard: None,
                });
            }
        }
    }
    PeopleDay {
        spots,
        camp: Vec::new(),
        asks: Default::default(),
        events: Vec::new(),
        alive: (bodies.len() * columns) as u32,
    }
}
