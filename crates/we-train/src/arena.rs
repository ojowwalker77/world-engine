//! The arena: animals of one or more kinds, each driven by its own brain, living on a frozen
//! world for a few days. What they sense, how their bodies move and tire, what they eat and
//! drink and what that costs them are the world's own rules (`we_world::life::animals`); the
//! arena only runs them at a finer step (seconds, not the world's hour) and keeps score.
//!
//! Hunting is bodies meeting: a hunter whose body reaches a prey's (within [`CONTACT_M`]) tries
//! to bring it down, with the world's own odds of a prey fighting back ([`fights_back`],
//! [`herd_stands`]). A downed prey becomes a carcass that hunters can eat from. Nothing tells
//! a hunter to chase or a prey to run.
//!
//! The score is only how well each animal lived: days alive, and for those alive at the end,
//! the food and water they carry. Nothing scores where they went, who they stood near or what
//! they did.

use we_world::life::animals::body::{Body, Locomotion};
use we_world::life::animals::brain::{
    self, GROUND, INPUTS, KIND, Mind, NEIGHBOURS, Out, PER_NEIGHBOUR,
};
use we_world::life::animals::senses::{self, Senses};
use we_world::life::animals::{
    self as an, Animal, Animals, Doing, MEAT_SHARE, Sex, Species, drinkable, feed, fights_back,
    ground_at, heat_load, herd_stands, meal_kg, temp_at, tire, upkeep_days, walkable, water_from,
    water_loss_days,
};
use we_world::life::plants::{FULL, Layer, Plants};

use crate::Rng;
use crate::world::Frozen;

/// How close a hunter's body must come to a prey's to try to bring it down, m.
pub const CONTACT_M: f32 = 2.0;
/// How long a hunter needs after a failed try before it can try again, s.
pub const RETRY_S: f32 = 30.0;
/// How close a hunter can stand to its carcass and still eat, m.
pub const EAT_M: f32 = 4.0;
/// Others of its kind within this of a prey count as the herd around it, m.
pub const HERD_M: f32 = 15.0;

/// How a run is set up.
#[derive(Clone, Debug)]
pub struct Setup {
    /// Kinds and how many of each.
    pub kinds: Vec<(Species, usize)>,
    pub days: f32,
    /// Seconds between choices while no hunter and prey are near each other.
    pub step_s: f32,
    /// Seconds between choices while they are.
    pub fine_s: f32,
    /// How near counts, m.
    pub near_m: f32,
    /// Hour of the day the run starts.
    pub start_hour: u32,
}

impl Default for Setup {
    fn default() -> Self {
        Setup {
            kinds: vec![(Species::Zebra, 20)],
            days: 3.0,
            step_s: 20.0,
            fine_s: 2.0,
            near_m: 80.0,
            start_hour: 6,
        }
    }
}

/// What drives the animals of a kind.
#[derive(Clone, Copy)]
pub enum Driver<'a> {
    /// Every animal starts with its own copy of these weights.
    Brain(&'a [f32]),
    /// Never moves, eats or drinks: the floor any brain has to beat.
    Still,
}

/// What came of a run for one kind.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    /// Mean score per animal: days alive, plus up to half a day for the food and water it
    /// carries if alive at the end.
    pub score: f64,
    pub count: u32,
    pub alive_end: u32,
    pub died_thirst: u32,
    pub died_hunger: u32,
    pub died_killed: u32,
    /// Animal-seconds alive, in daylight, feeding in daylight, around midday, lying at midday.
    pub alive_s: f64,
    pub day_s: f64,
    pub day_feed_s: f64,
    pub midday_s: f64,
    pub midday_lie_s: f64,
    /// Times an animal drank.
    pub drinks: u32,
    /// Ground covered, m.
    pub metres: f64,
    /// Sum and count of distances to the nearest other of its kind, sampled each minute.
    pub nn_m: f64,
    pub nn_n: u32,
    /// Sum and count of distances to the nearest water, by day and by night, each minute.
    pub water_day_m: f64,
    pub water_day_n: u32,
    pub water_night_m: f64,
    pub water_night_n: u32,
    /// Animal-seconds standing, walking, trotting, galloping.
    pub gait_s: [f64; 4],
    /// Tries to bring prey down, and how many worked.
    pub tries: u32,
    pub kills: u32,
    /// Meat eaten, kg.
    pub meat_kg: f64,
}

impl Outcome {
    /// Share of daylight spent feeding.
    pub fn feeding_share(&self) -> f64 {
        self.day_feed_s / self.day_s.max(1.0)
    }
    /// Drinks per animal per day alive.
    pub fn drinks_per_day(&self) -> f64 {
        self.drinks as f64 / (self.alive_s / 86_400.0).max(1e-6)
    }
    /// km walked per animal per day alive.
    pub fn km_per_day(&self) -> f64 {
        self.metres / 1000.0 / (self.alive_s / 86_400.0).max(1e-6)
    }
    /// Share of the hours around midday (11:00 to 15:00) spent lying.
    pub fn midday_lying_share(&self) -> f64 {
        self.midday_lie_s / self.midday_s.max(1.0)
    }
    /// Share of its time in each gait: standing, walking, trotting, galloping.
    pub fn gait_share(&self, g: usize) -> f64 {
        self.gait_s[g] / self.alive_s.max(1.0)
    }
    /// Mean distance to the nearest other of its kind, m.
    pub fn nearest_m(&self) -> f64 {
        self.nn_m / self.nn_n.max(1) as f64
    }
    /// Mean distance to water by day and by night, m.
    pub fn water_m(&self) -> (f64, f64) {
        (
            self.water_day_m / self.water_day_n.max(1) as f64,
            self.water_night_m / self.water_night_n.max(1) as f64,
        )
    }
    /// Kills per animal per day alive.
    pub fn kills_per_day(&self) -> f64 {
        self.kills as f64 / (self.alive_s / 86_400.0).max(1e-6)
    }

    /// Add another run's tallies (scores average over `runs`).
    pub fn add(&mut self, r: &Outcome, runs: f64) {
        self.score += r.score / runs;
        self.count += r.count;
        self.alive_end += r.alive_end;
        self.died_thirst += r.died_thirst;
        self.died_hunger += r.died_hunger;
        self.died_killed += r.died_killed;
        self.alive_s += r.alive_s;
        self.day_s += r.day_s;
        self.day_feed_s += r.day_feed_s;
        self.midday_s += r.midday_s;
        self.midday_lie_s += r.midday_lie_s;
        self.drinks += r.drinks;
        self.metres += r.metres;
        self.nn_m += r.nn_m;
        self.nn_n += r.nn_n;
        self.water_day_m += r.water_day_m;
        self.water_day_n += r.water_day_n;
        self.water_night_m += r.water_night_m;
        self.water_night_n += r.water_night_n;
        for g in 0..4 {
            self.gait_s[g] += r.gait_s[g];
        }
        self.tries += r.tries;
        self.kills += r.kills;
        self.meat_kg += r.meat_kg;
    }
}

/// How much of a hunter's odds a prey running at its top speed takes away.
const DODGE: f64 = 0.7;

/// How many of the nearest others an animal looks for in one choice.
const LOOKS: usize = 2 * NEIGHBOURS;

struct One {
    kind: usize,
    a: Animal,
    body: Body,
    /// How its body moves; its size does not change within a life.
    legs: Locomotion,
    mind: Option<Mind>,
    alive: bool,
    drinking: bool,
    lying: bool,
    /// Clock time of its last sip, s.
    last_drink_s: f32,
    /// Clock time it can next try to bring prey down, s.
    retry_at_s: f32,
    /// Clock time it has lived up to, s. Animals far from danger choose and move once a
    /// coarse step; those near it, every fine step.
    acted_to_s: f32,
}

struct Carcass {
    x: f32,
    y: f32,
    meat_kg: f32,
}

/// Whether `hunter` takes `prey` at all (it is in its range of prey weights).
pub fn hunts(hunter: Species, prey: &Animal) -> bool {
    let t = hunter.traits();
    let kg = prey.mass();
    // As in the world: hunters take plant-eaters in their size range, never other hunters
    // or birds of the sky.
    t.meat > 0.0
        && kg >= t.prey_kg.0
        && kg <= t.prey_kg.1
        && !prey.species.is_hunter()
        && !prey.species.soars()
}

fn dist(a: &Animal, b: &Animal) -> f32 {
    ((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)).sqrt()
}

/// Whether an animal chooses and moves in the step from `clock_s` to `clock_s + dt`: always
/// when it is near danger or a meal, else once its coarse step is up.
fn due(one: &One, close: bool, clock_s: f32, dt: f32, coarse_s: f32) -> bool {
    close || clock_s + dt >= one.acted_to_s + coarse_s - 1e-3
}

/// How close two animals came during the last step, moving in straight lines from where they
/// were (`before`) to where they are, m.
fn closest(before: &[(f32, f32)], herd: &[One], a: usize, b: usize) -> f32 {
    let (ax, ay) = (before[a].0 - before[b].0, before[a].1 - before[b].1);
    let (bx, by) = (herd[a].a.x - herd[b].a.x, herd[a].a.y - herd[b].a.y);
    let (dx, dy) = (bx - ax, by - ay);
    let len = dx * dx + dy * dy;
    let t = if len > 1e-9 {
        (-(ax * dx + ay * dy) / len).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (x, y) = (ax + dx * t, ay + dy * t);
    (x * x + y * y).sqrt()
}

/// Run one arena life with one driver per kind in `setup.kinds`; `seed` places the animals
/// and sets their starting state. Returns an outcome per kind, in the same order.
pub fn run(world: &Frozen, setup: &Setup, drivers: &[Driver], seed: u64) -> Vec<Outcome> {
    assert_eq!(drivers.len(), setup.kinds.len(), "one driver per kind");
    let mut rng = Rng::new(seed);
    let mut grow_rng = we_core::prelude::Rng::from_seed(seed);
    let land = &world.land;
    let n = land.size();
    let cell_m = land.config.cell_m as f32;
    let side = n as f32 * cell_m;
    let month = world.month;
    let mut plants: Plants = world.plants.clone();
    let mut fields = world.fields.clone();
    let none = Animals::default();
    let cell = |x: f32, y: f32| -> usize {
        let cx = ((x.max(0.0) / cell_m) as usize).min(n - 1);
        let cy = ((y.max(0.0) / cell_m) as usize).min(n - 1);
        cy * n + cx
    };
    let ground = |x: f32, y: f32| ground_at(land, &world.weather.snow, month, cell(x, y));

    // Arrive scattered along the edges, each facing into the land.
    let mut herd: Vec<One> = Vec::new();
    for (kind, &(s, count)) in setup.kinds.iter().enumerate() {
        let t = s.traits();
        let mut placed = 0;
        let mut tries = 0;
        while placed < count && tries < 100_000 {
            tries += 1;
            let along = rng.unit() * side;
            let (x, y) = match rng.below(4) {
                0 => (along, cell_m * 0.5),
                1 => (along, side - cell_m * 0.5),
                2 => (cell_m * 0.5, along),
                _ => (side - cell_m * 0.5, along),
            };
            if !walkable(land, s, cell(x, y), month) {
                continue;
            }
            let id = herd.len() as u32;
            let a = Animal {
                id,
                species: s,
                sex: if rng.below(2) == 0 {
                    Sex::Female
                } else {
                    Sex::Male
                },
                age_days: (t.grown_years * 365.0) as u32 + rng.below(5 * 365) as u32,
                group: id,
                mother: u32::MAX,
                x,
                y,
                dir: (1.0, 0.0),
                speed: 0.0,
                spent_m: 0.0,
                // Some arrive hungry, so that finding food matters even in a short life.
                energy: t.store_days as f32 * (0.1 + 0.6 * rng.unit()),
                water: t.dies_dry_days as f32 * (0.3 + 0.3 * rng.unit()),
                tired: t.rest_h as f32 * 0.5 * rng.unit(),
                carrying: 0,
                last_birth: u32::MAX,
                gut: Default::default(),
            };
            let inward = (side * 0.5 - x, side * 0.5 - y);
            herd.push(One {
                kind,
                body: Body::new(x, y, inward),
                legs: Locomotion::sized(s, a.mass_share()),
                a,
                mind: match drivers[kind] {
                    Driver::Brain(w) => Some(Mind::from_core(w)),
                    Driver::Still => None,
                },
                alive: true,
                drinking: false,
                lying: false,
                last_drink_s: f32::MIN,
                retry_at_s: 0.0,
                acted_to_s: setup.start_hour as f32 * 3600.0,
            });
            placed += 1;
        }
    }

    let mut out = vec![Outcome::default(); setup.kinds.len()];
    for one in &herd {
        out[one.kind].count += 1;
    }
    let mut carcasses: Vec<Carcass> = Vec::new();
    let mut touched = Vec::new();
    let mut input = [0.0f32; INPUTS];
    let end_s = setup.days * 86_400.0;
    let mut clock_s = setup.start_hour as f32 * 3600.0;
    let start_s = clock_s;
    let mut next_minute = clock_s;
    while clock_s - start_s < end_s {
        // Who is close to danger or to a meal: a hunter near anything it hunts, and that prey.
        // They choose every fine step; the rest keep their last choice for the coarse one.
        let close: Vec<bool> = (0..herd.len())
            .map(|k| {
                let me = &herd[k];
                me.alive
                    && herd.iter().any(|o| {
                        o.alive
                            && (hunts(me.a.species, &o.a) || hunts(o.a.species, &me.a))
                            && dist(&me.a, &o.a) < setup.near_m
                    })
            })
            .collect();
        let near = close.iter().any(|&c| c);
        let dt = if near { setup.fine_s } else { setup.step_s };
        let hour = (clock_s / 3600.0) as u32 % 24;
        let light = senses::daylight(hour);
        let temp = temp_at(&world.weather, hour);

        // Everyone senses first, from where things stand now; then everyone acts.
        let mut outs: Vec<Option<Out>> = vec![None; herd.len()];
        {
            let sn = Senses {
                land,
                plants: &plants,
                weather: &world.weather,
                animals: &none,
                hour,
            };
            for k in 0..herd.len() {
                if !herd[k].alive || herd[k].mind.is_none() {
                    continue;
                }
                if !due(&herd[k], close[k], clock_s, dt, setup.step_s) {
                    continue;
                }
                encode(
                    &mut input, world, &sn, &herd, &carcasses, k, light, temp, cell_m, month,
                );
                outs[k] = herd[k].mind.as_mut().map(|m| m.step(&input));
            }
        }
        let before: Vec<(f32, f32)> = herd.iter().map(|o| (o.a.x, o.a.y)).collect();
        for (k, o) in outs.into_iter().enumerate() {
            let one = &mut herd[k];
            if !one.alive || !due(one, close[k], clock_s, dt, setup.step_s) {
                continue;
            }
            // Its own step: from where it last acted to the end of this one.
            let step_end = clock_s + dt;
            let dt = step_end - one.acted_to_s;
            let hours = dt / 3600.0;
            one.acted_to_s = step_end;
            let s = one.a.species;
            let t = s.traits();
            let heat = heat_load(t, temp);
            let l = one.legs;
            let o_ = &mut out[one.kind];
            let (feeding, drink, lie) = match o {
                Some(o) => {
                    let intent = o.intent(one.body.dir);
                    let before = one.body;
                    let e = one.body.act(&l, &intent, dt, &ground);
                    let inside = one.body.x >= 0.0
                        && one.body.y >= 0.0
                        && one.body.x < side
                        && one.body.y < side;
                    if !inside || !walkable(land, s, cell(one.body.x, one.body.y), month) {
                        // Ground it cannot stand on stops it where it was, and a step not taken
                        // costs nothing more than standing.
                        one.body = Body {
                            speed: 0.0,
                            ..before
                        };
                    } else {
                        let (dx, dy) = (one.body.x - before.x, one.body.y - before.y);
                        o_.metres += (dx * dx + dy * dy).sqrt() as f64;
                        one.a.energy -= (e.joules - l.stand_w_kg * l.kg * dt).max(0.0) / l.day_j;
                    }
                    let slow = one.body.speed <= l.walk.1;
                    (
                        // Meat is eaten lying down as well as standing; grazing and browsing
                        // take an animal on its feet (below).
                        o.feed && slow,
                        o.drink && one.body.speed < 0.5,
                        o.lie && one.body.speed < 0.3,
                    )
                }
                None => (false, false, false),
            };
            one.a.x = one.body.x;
            one.a.y = one.body.y;
            one.a.dir = one.body.dir;
            one.a.speed = one.body.speed;
            one.a.spent_m = one.body.spent_m;
            let i = cell(one.a.x, one.a.y);
            if feeding {
                let mut got = if lie {
                    0.0
                } else {
                    feed(
                        &mut plants,
                        &mut fields,
                        &mut one.a,
                        i,
                        cell_m,
                        hours,
                        1.0,
                        world
                            .weather
                            .snow
                            .get(i)
                            .map_or(0.0, |&mm| we_world::life::animals::snow_depth_m(mm)),
                        &mut touched,
                    )
                };
                if (t.meat > 0.0 || t.carrion_h > 0)
                    && let Some(c) = carcasses.iter_mut().find(|c| {
                        c.meat_kg > 0.0
                            && (c.x - one.a.x).abs() + (c.y - one.a.y).abs() < EAT_M * 1.4
                    })
                {
                    let take = meal_kg(&one.a, hours).min(c.meat_kg);
                    c.meat_kg -= take;
                    o_.meat_kg += take as f64;
                    got += take / one.a.daily_kg() as f32;
                }
                one.a.energy += got;
                one.a.water =
                    (one.a.water + water_from(t, &plants, i, got)).min(t.dies_dry_days as f32);
                if light >= 1.0 && got > 0.0 {
                    o_.day_feed_s += dt as f64;
                }
            }
            let at_water = drink && near_water(land, i, n, month);
            if at_water {
                // A drink counts when it starts after an hour or more away from water.
                if !one.drinking && clock_s - one.last_drink_s >= 3600.0 {
                    o_.drinks += 1;
                }
                one.last_drink_s = clock_s;
                // A full drink takes about a minute.
                one.a.water =
                    (one.a.water + t.dies_dry_days as f32 * dt / 60.0).min(t.dies_dry_days as f32);
            }
            one.drinking = at_water;
            one.lying = lie;
            let effort = if lie {
                0.7
            } else if one.body.speed > l.trot.map_or(l.walk.1, |tr| tr.1) {
                2.5
            } else if one.body.speed > l.walk.1 {
                1.8
            } else if one.body.speed > 0.3 {
                1.2
            } else {
                1.0
            };
            one.a.energy -= upkeep_days(lie, hours);
            one.a.water -= water_loss_days(effort, heat, hours);
            one.a.tired = tire(t, one.a.tired, lie, effort, hours);

            o_.alive_s += dt as f64;
            let gait = if one.body.speed < 0.3 {
                0
            } else if one.body.speed <= l.walk.1 {
                1
            } else if one.body.speed <= l.trot.map_or(l.walk.1, |tr| tr.1) {
                2
            } else {
                3
            };
            o_.gait_s[gait] += dt as f64;
            if light >= 1.0 {
                o_.day_s += dt as f64;
            }
            if (11..15).contains(&hour) {
                o_.midday_s += dt as f64;
                if lie {
                    o_.midday_lie_s += dt as f64;
                }
            }
            if one.a.water <= 0.0 {
                one.alive = false;
                o_.died_thirst += 1;
            } else if one.a.energy <= 0.0 {
                one.alive = false;
                o_.died_hunger += 1;
            }
        }

        // Hunters whose bodies reach prey try to bring it down.
        for h in 0..herd.len() {
            if !herd[h].alive || herd[h].a.traits().meat <= 0.0 || clock_s < herd[h].retry_at_s {
                continue;
            }
            let hs = herd[h].a.species;
            let target = (0..herd.len())
                .filter(|&p| {
                    herd[p].alive
                        && hunts(hs, &herd[p].a)
                        && closest(&before, &herd, h, p) <= CONTACT_M
                })
                .min_by(|&x, &y| {
                    closest(&before, &herd, h, x)
                        .total_cmp(&closest(&before, &herd, h, y))
                        .then(x.cmp(&y))
                });
            let Some(p) = target else { continue };
            // Every hunter of its kind at the prey pulls together.
            let pack_kg: f64 = herd
                .iter()
                .filter(|o| {
                    o.alive && o.a.species == hs && dist(&o.a, &herd[p].a) <= CONTACT_M * 2.0
                })
                .map(|o| o.a.mass())
                .sum();
            let prey = &herd[p].a;
            let pt = prey.traits();
            let around = herd
                .iter()
                .filter(|o| o.alive && o.a.species == prey.species && dist(&o.a, prey) <= HERD_M)
                .count();
            let mut odds = fights_back(pt, prey.mass(), pack_kg);
            // Prey already running hard when the hunter reaches it can still dodge and turn
            // away; one caught standing or grazing cannot (Wilson et al. 2018: prey survive
            // chases by turning at speed). Full tilt cuts the hunter's odds by DODGE.
            let flat_out = (herd[p].body.speed / herd[p].legs.top()).clamp(0.0, 1.0);
            odds *= 1.0 - DODGE * (flat_out * flat_out) as f64;
            if herd_stands(pt, around) {
                odds *= 1.0 - 0.8 * pt.defence;
            }
            let odds = odds.clamp(0.02, 0.9);
            let kind = herd[h].kind;
            out[kind].tries += 1;
            if (rng.unit() as f64) < odds {
                out[kind].kills += 1;
                let (x, y, kg) = (prey.x, prey.y, prey.mass() as f32);
                let pk = herd[p].kind;
                herd[p].alive = false;
                out[pk].died_killed += 1;
                carcasses.push(Carcass {
                    x,
                    y,
                    meat_kg: kg * MEAT_SHARE,
                });
            } else {
                herd[h].retry_at_s = clock_s + RETRY_S;
            }
        }

        if clock_s >= next_minute {
            next_minute += 60.0;
            let dark = light <= 0.0;
            for k in 0..herd.len() {
                if !herd[k].alive {
                    continue;
                }
                let mut best = f32::MAX;
                for j in 0..herd.len() {
                    if j != k && herd[j].alive && herd[j].a.species == herd[k].a.species {
                        best = best.min(dist(&herd[k].a, &herd[j].a));
                    }
                }
                let o_ = &mut out[herd[k].kind];
                if best < f32::MAX {
                    o_.nn_m += best as f64;
                    o_.nn_n += 1;
                }
                let w = world.nearest_water[cell(herd[k].a.x, herd[k].a.y)];
                if w != usize::MAX {
                    let (wx, wy) = (
                        (w % n) as f32 * cell_m + cell_m * 0.5,
                        (w / n) as f32 * cell_m + cell_m * 0.5,
                    );
                    let d = ((wx - herd[k].a.x).powi(2) + (wy - herd[k].a.y).powi(2)).sqrt();
                    if dark {
                        o_.water_night_m += d as f64;
                        o_.water_night_n += 1;
                    } else if light >= 1.0 {
                        o_.water_day_m += d as f64;
                        o_.water_day_n += 1;
                    }
                }
            }
        }
        // A new day: the plants grow (and are eaten) by the world's own daily rule.
        if ((clock_s + dt) / 86_400.0) as u32 > (clock_s / 86_400.0) as u32 {
            world.growth.day(&mut plants, &world.weather, &mut grow_rng);
        }
        clock_s += dt;
    }
    let mut totals: Vec<f64> = out.iter().map(|o| o.alive_s / 86_400.0).collect();
    for one in &herd {
        if one.alive {
            let t = one.a.traits();
            out[one.kind].alive_end += 1;
            let stores = one.a.condition() + (one.a.water / t.dies_dry_days as f32).clamp(0.0, 1.0);
            // Up to half a day more for carrying full stores of food and water.
            totals[one.kind] += 0.25 * stores as f64;
        }
    }
    for (o, total) in out.iter_mut().zip(totals) {
        o.score = total / o.count.max(1) as f64;
    }
    out
}

/// Water to drink on this cell or one touching it.
fn near_water(land: &we_world::land::Land, i: usize, n: usize, m: usize) -> bool {
    let (x, y) = ((i % n) as i64, (i / n) as i64);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (cx, cy) = (x + dx, y + dy);
            if cx >= 0
                && cy >= 0
                && (cx as usize) < n
                && (cy as usize) < n
                && drinkable(land, cy as usize * n + cx as usize, m)
            {
                return true;
            }
        }
    }
    false
}

/// Turn a map offset into the animal's own frame: (ahead, to the right).
fn frame(facing: (f32, f32), dx: f32, dy: f32) -> (f32, f32) {
    (
        dx * facing.0 + dy * facing.1,
        -dx * facing.1 + dy * facing.0,
    )
}

/// Food on a cell for this animal as a number about 0..1: plants it can reach, and for a
/// meat-eater, meat it can see lying there.
fn food_at(p: &Plants, i: usize, t: &an::Traits) -> f32 {
    if t.plant_share() <= 0.0 {
        return 0.0;
    }
    let (graze, browse) = an::forage_kg_m2(p, i, t.reach_m);
    brain::squash(((graze + browse) / 0.2) as f32)
}

/// Fill the senses an animal's brain reads: only what it can see from where it stands, the
/// ground under and around it, its own body, and the light and heat.
#[allow(clippy::too_many_arguments)]
fn encode(
    input: &mut [f32; INPUTS],
    world: &Frozen,
    sn: &Senses,
    herd: &[One],
    carcasses: &[Carcass],
    k: usize,
    light: f32,
    temp: f32,
    cell_m: f32,
    month: usize,
) {
    input.fill(0.0);
    let me = &herd[k].a;
    let t = me.traits();
    let land = &world.land;
    let n = land.size();
    let facing = herd[k].body.dir;
    let share = me.mass_share();
    let eye = senses::profile_m(me.species, share, Doing::Walking) * 1.15;
    let sight = t.sight_m as f32
        * (light + (1.0 - light) * t.night_sight as f32)
        * (1.0 - 0.5 * world.weather.haze.min(1000) as f32 / 1000.0);
    let cell = |x: f32, y: f32| -> usize {
        let cx = ((x.max(0.0) / cell_m) as usize).min(n - 1);
        let cy = ((y.max(0.0) / cell_m) as usize).min(n - 1);
        cy * n + cx
    };

    // Others it can see, nearest first, of any kind: candidates in range by distance, then
    // line of sight checked in that order until enough are seen.
    let mut near: Vec<(f32, usize)> = herd
        .iter()
        .enumerate()
        .filter(|&(j, o)| j != k && o.alive)
        .map(|(j, o)| (dist(me, &o.a), j))
        .filter(|&(d, _)| d <= sight)
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut seen: Vec<(f32, usize)> = Vec::with_capacity(NEIGHBOURS);
    // It looks at no more than the nearest few: what is hidden behind them goes unnoticed.
    for (d, j) in near.into_iter().take(LOOKS) {
        if seen.len() == NEIGHBOURS {
            break;
        }
        let o = &herd[j];
        let doing = if o.lying {
            Doing::Resting
        } else {
            Doing::Walking
        };
        let tall = senses::profile_m(o.a.species, o.a.mass_share(), doing);
        if sn.view(me.x, me.y, eye, o.a.x, o.a.y, tall) >= 0.3 {
            seen.push((d, j));
        }
    }
    for (slot, &(d, j)) in seen.iter().take(NEIGHBOURS).enumerate() {
        let o = &herd[j].a;
        let v = &mut input[slot * PER_NEIGHBOUR..(slot + 1) * PER_NEIGHBOUR];
        let (ahead, right) = frame(facing, o.x - me.x, o.y - me.y);
        let dd = d.max(0.01);
        let (h_ahead, h_right) = frame(facing, o.dir.0, o.dir.1);
        let ot = o.traits();
        v[0] = 1.0;
        v[1] = ahead / dd;
        v[2] = right / dd;
        v[3] = d / sight.max(1.0);
        v[4] = if o.species == me.species { 1.0 } else { 0.0 };
        v[5] = ot.flesh() as f32;
        v[6] = (o.mass() / (o.mass() + me.mass())) as f32;
        v[7] = brain::squash(o.speed / 5.0);
        v[8] = h_ahead;
        v[9] = h_right;
        v[10] = 1.0;
    }

    // Ground.
    let g0 = NEIGHBOURS * PER_NEIGHBOUR;
    let g = &mut input[g0..g0 + GROUND];
    let here = cell(me.x, me.y);
    // A meat-eater reads meat lying in sight as its food.
    let meat = if t.flesh() > 0.0 {
        carcasses
            .iter()
            .filter(|c| c.meat_kg > 0.0)
            .map(|c| (((c.x - me.x).powi(2) + (c.y - me.y).powi(2)).sqrt(), c))
            .filter(|(d, c)| *d <= sight && sn.view(me.x, me.y, eye, c.x, c.y, 0.5) > 0.3)
            .min_by(|a, b| a.0.total_cmp(&b.0))
    } else {
        None
    };
    g[0] = match meat {
        Some((d, _)) if d <= EAT_M => 1.0,
        _ => food_at(sn.plants, here, t),
    };
    let r = 20.0;
    let around = [
        (facing.0, facing.1),
        (facing.1, -facing.0),
        (-facing.1, facing.0),
        (-facing.0, -facing.1),
    ];
    for (q, (dx, dy)) in around.iter().enumerate() {
        g[1 + q] = food_at(sn.plants, cell(me.x + dx * r, me.y + dy * r), t);
    }
    if let Some((d, c)) = meat {
        // Meat in sight shows on the side it lies.
        let (ahead, right) = frame(facing, c.x - me.x, c.y - me.y);
        let near = 1.0 - (d / sight.max(1.0)).min(1.0);
        let q = if ahead.abs() >= right.abs() {
            if ahead >= 0.0 { 0 } else { 3 }
        } else if right < 0.0 {
            1
        } else {
            2
        };
        g[1 + q] = g[1 + q].max(near);
    }
    let w = world.nearest_water[here];
    if w != usize::MAX {
        let (wx, wy) = (
            (w % n) as f32 * cell_m + cell_m * 0.5,
            (w / n) as f32 * cell_m + cell_m * 0.5,
        );
        let d = ((wx - me.x) * (wx - me.x) + (wy - me.y) * (wy - me.y)).sqrt();
        if d <= sight && (d < cell_m * 2.0 || sn.view(me.x, me.y, eye, wx, wy, 0.2) > 0.3) {
            let (ahead, right) = frame(facing, wx - me.x, wy - me.y);
            let dd = d.max(0.01);
            g[5] = 1.0;
            g[6] = ahead / dd;
            g[7] = right / dd;
            g[8] = d / sight.max(1.0);
        }
    }
    g[9] = if near_water(land, here, n, month) {
        1.0
    } else {
        0.0
    };
    let ahead_cell = cell(me.x + facing.0 * 8.0, me.y + facing.1 * 8.0);
    let rise = (land.height_m(ahead_cell) - land.height_m(here)) as f32 / 8.0;
    g[10] = brain::squash(rise * 5.0);
    let cover = (sn.plants.layer(Layer::Shrub, here) as f32
        + sn.plants.layer(Layer::Canopy, here) as f32)
        / FULL as f32;
    g[11] = cover.min(1.0);

    // Body.
    let b0 = g0 + GROUND;
    let l = herd[k].legs;
    let b = &mut input[b0..b0 + brain::BODY];
    b[0] = me.hunger();
    b[1] = me.thirst();
    b[2] = me.sleepy().min(2.0) * 0.5;
    b[3] = heat_load(t, temp);
    b[4] = me.condition();
    b[5] = me.speed / l.top().max(0.1);
    b[6] = me.breath();
    b[7] = if me.grown() { 0.0 } else { 1.0 };
    b[8] = if me.grown() { 1.0 } else { 0.0 };

    // The hour as felt.
    let d0 = b0 + brain::BODY;
    input[d0] = light;
    input[d0 + 1] = brain::squash((temp - 25.0) / 10.0);

    // Its kind.
    let k0 = d0 + brain::DAY;
    let kind = &mut input[k0..k0 + KIND];
    kind[0] = (t.kg / 1000.0) as f32;
    kind[1] = t.flesh() as f32;
    kind[2] = l.top() / 30.0;
}
